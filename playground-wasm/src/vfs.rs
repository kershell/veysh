#![forbid(unsafe_code)]

use crate::error::{Result, VeyshError};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_VFS_FILES: usize = 128;
pub const MAX_VFS_BYTES: usize = 1024 * 1024; // 1 MiB total virtual disk

#[derive(Debug, Clone)]
pub struct Vfs {
    files: BTreeMap<String, String>,
    dirs: BTreeSet<String>,
    cwd: String,
}

impl Default for Vfs {
    fn default() -> Self {
        Self::starter()
    }
}

impl Vfs {
    pub fn starter() -> Self {
        let mut vfs = Self {
            files: BTreeMap::new(),
            dirs: BTreeSet::new(),
            cwd: "/project".into(),
        };
        for d in ["/", "/project", "/project/src", "/project/docs"] {
            vfs.dirs.insert(d.into());
        }
        vfs.files.insert(
            "/project/README.md".into(),
            "# Starter Workspace\n\nWelcome to the Veysh browser playground!\nTry `list files`, `read notes.txt`, or `doctor`.\n".into(),
        );
        vfs.files.insert(
            "/project/notes.txt".into(),
            "pear\napple\nbanana\napple\nTODO: try search and replace\n".into(),
        );
        vfs.files.insert(
            "/project/src/helpers.vey".into(),
            "fn banner_line(label)\n    return \"=== \" + upper label + \" ===\"\nend\n".into(),
        );
        vfs.files.insert(
            "/project/src/main.vey".into(),
            "load \"src/helpers.vey\"\n\nprint banner_line(\"playground\")\nprint \"Running on $os ($arch)\"\nprint \"Location: $location\"\n".into(),
        );
        vfs.files.insert(
            "/project/docs/intro.md".into(),
            "# Intro\n\nEdit files or create new ones inside the virtual filesystem.\n".into(),
        );
        vfs.files.insert(
            "/project/veysh.toml".into(),
            "[workspace]\nname = \"playground\"\ndescription = \"Browser sandbox workspace\"\nfolders = [\"src\", \"docs\"]\n\n[env]\nAPP_ENV = \"playground\"\n\n[tools]\nveysh = \">=0.4.0-beta.1\"\n".into(),
        );
        vfs
    }

    pub fn cwd(&self) -> &str {
        &self.cwd
    }

    pub fn total_bytes(&self) -> usize {
        self.files.values().map(String::len).sum()
    }

    pub fn resolve(&self, raw: &str) -> String {
        let norm_input = raw.replace('\\', "/");
        let base = if norm_input.starts_with('/') {
            norm_input
        } else if self.cwd == "/" {
            format!("/{norm_input}")
        } else {
            format!("{}/{norm_input}", self.cwd)
        };
        normalize_abs(&base)
    }

    pub fn is_dir(&self, path: &str) -> bool {
        let p = self.resolve(path);
        self.dirs.contains(&p)
    }

    pub fn is_file(&self, path: &str) -> bool {
        let p = self.resolve(path);
        self.files.contains_key(&p)
    }

    pub fn exists(&self, path: &str) -> bool {
        self.is_dir(path) || self.is_file(path)
    }

    pub fn set_cwd(&mut self, path: &str) -> Result<String> {
        let p = self.resolve(path);
        if !self.dirs.contains(&p) {
            return Err(VeyshError::runtime(format!("folder not found: {path}")));
        }
        self.cwd = p.clone();
        Ok(p)
    }

    pub fn mkdir(&mut self, path: &str) -> Result<String> {
        let p = self.resolve(path);
        if self.files.contains_key(&p) {
            return Err(VeyshError::runtime(format!("a file already exists at {p}")));
        }
        let mut acc = String::new();
        self.dirs.insert("/".into());
        for seg in p.split('/').filter(|s| !s.is_empty()) {
            acc.push('/');
            acc.push_str(seg);
            if self.files.contains_key(&acc) {
                return Err(VeyshError::runtime(format!("parent is a file: {acc}")));
            }
            self.dirs.insert(acc.clone());
        }
        Ok(p)
    }

    pub fn read_file(&self, path: &str) -> Result<&str> {
        let p = self.resolve(path);
        self.files
            .get(&p)
            .map(String::as_str)
            .ok_or_else(|| VeyshError::runtime(format!("file not found: {path}")))
    }

    pub fn write_file(&mut self, path: &str, content: &str, overwrite: bool) -> Result<String> {
        let p = self.resolve(path);
        if self.dirs.contains(&p) {
            return Err(VeyshError::runtime(format!("{p} is a folder")));
        }
        let existed = self.files.contains_key(&p);
        if existed && !overwrite {
            return Err(VeyshError::runtime(format!(
                "refusing to overwrite existing file {p} (add --apply to overwrite)"
            )));
        }
        if !existed && self.files.len() >= MAX_VFS_FILES {
            return Err(VeyshError::runtime("virtual filesystem file limit reached"));
        }
        let old_len = self.files.get(&p).map_or(0, String::len);
        let new_total = self.total_bytes().saturating_sub(old_len) + content.len();
        if new_total > MAX_VFS_BYTES {
            return Err(VeyshError::runtime(
                "virtual filesystem 1 MiB limit reached",
            ));
        }
        ensure_parent_dir(self, &p)?;
        self.files.insert(p.clone(), content.to_string());
        Ok(p)
    }

    pub fn append_line(&mut self, path: &str, line: &str) -> Result<String> {
        let p = self.resolve(path);
        if self.dirs.contains(&p) {
            return Err(VeyshError::runtime(format!("{p} is a folder")));
        }
        let mut content = self.files.get(&p).cloned().unwrap_or_default();
        if !content.is_empty() && !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(line);
        content.push('\n');
        self.write_file(&p, &content, true)
    }

    pub fn copy_file(&mut self, from: &str, to: &str) -> Result<String> {
        let src = self.resolve(from);
        let body = self
            .files
            .get(&src)
            .cloned()
            .ok_or_else(|| VeyshError::runtime(format!("file not found: {from}")))?;
        let mut dst = self.resolve(to);
        if self.dirs.contains(&dst) {
            let name = file_name(&src);
            dst = normalize_abs(&format!("{dst}/{name}"));
        }
        self.write_file(&dst, &body, false)
    }

    pub fn move_path(&mut self, from: &str, to: &str) -> Result<String> {
        let src = self.resolve(from);
        if !self.files.contains_key(&src) && !self.dirs.contains(&src) {
            return Err(VeyshError::runtime(format!("path not found: {from}")));
        }
        if src == "/" {
            return Err(VeyshError::runtime("cannot move root folder"));
        }
        let mut dst = self.resolve(to);
        if self.dirs.contains(&dst) {
            dst = normalize_abs(&format!("{dst}/{}", file_name(&src)));
        }
        if self.exists(&dst) {
            return Err(VeyshError::runtime(format!(
                "destination already exists: {dst}"
            )));
        }
        if let Some(body) = self.files.remove(&src) {
            ensure_parent_dir(self, &dst)?;
            self.files.insert(dst.clone(), body);
            return Ok(dst);
        }
        if dst.starts_with(&format!("{src}/")) {
            return Err(VeyshError::runtime("cannot move a folder into itself"));
        }
        ensure_parent_dir(self, &dst)?;
        let prefix = format!("{src}/");
        let moved_dirs: Vec<String> = self
            .dirs
            .iter()
            .filter(|d| *d == &src || d.starts_with(&prefix))
            .cloned()
            .collect();
        for d in &moved_dirs {
            self.dirs.remove(d);
            let nd = if d == &src {
                dst.clone()
            } else {
                format!("{dst}/{}", &d[prefix.len()..])
            };
            self.dirs.insert(nd);
        }
        let moved_files: Vec<(String, String)> = self
            .files
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (k, v) in moved_files {
            self.files.remove(&k);
            let nk = format!("{dst}/{}", &k[prefix.len()..]);
            self.files.insert(nk, v);
        }
        Ok(dst)
    }

    pub fn rename_in_place(&mut self, from: &str, new_name: &str) -> Result<String> {
        if new_name.contains('/') || new_name.contains('\\') || new_name == "." || new_name == ".."
        {
            return Err(VeyshError::runtime(
                "rename expects a single filename in the same folder (use move across folders)",
            ));
        }
        let src = self.resolve(from);
        let parent = parent_dir(&src);
        let dst = if parent == "/" {
            format!("/{new_name}")
        } else {
            format!("{parent}/{new_name}")
        };
        self.move_path(&src, &dst)
    }

    pub fn remove_file(&mut self, path: &str) -> Result<String> {
        let p = self.resolve(path);
        if self.dirs.contains(&p) {
            return Err(VeyshError::runtime(format!(
                "{p} is a folder; remove file deletes regular files only"
            )));
        }
        if self.files.remove(&p).is_none() {
            return Err(VeyshError::runtime(format!("file not found: {path}")));
        }
        Ok(p)
    }

    pub fn list_dir(&self, path: &str, hidden: bool) -> Result<Vec<(String, bool, usize)>> {
        let dir = self.resolve(path);
        if !self.dirs.contains(&dir) {
            return Err(VeyshError::runtime(format!("folder not found: {path}")));
        }
        let prefix = if dir == "/" {
            "/".to_string()
        } else {
            format!("{dir}/")
        };
        let mut entries: BTreeMap<String, (bool, usize)> = BTreeMap::new();
        for d in &self.dirs {
            if d == &dir {
                continue;
            }
            if let Some(rest) = d.strip_prefix(&prefix) {
                if !rest.contains('/') && (hidden || !rest.starts_with('.')) {
                    entries.insert(rest.to_string(), (true, 0));
                }
            }
        }
        for (f, body) in &self.files {
            if let Some(rest) = f.strip_prefix(&prefix) {
                if !rest.contains('/') && (hidden || !rest.starts_with('.')) {
                    entries.insert(rest.to_string(), (false, body.len()));
                }
            }
        }
        Ok(entries
            .into_iter()
            .map(|(name, (is_d, sz))| (name, is_d, sz))
            .collect())
    }

    pub fn find_files(
        &self,
        path: &str,
        suffix: Option<&str>,
        contains: Option<&str>,
    ) -> Result<Vec<String>> {
        let dir = self.resolve(path);
        if !self.dirs.contains(&dir) {
            return Err(VeyshError::runtime(format!("folder not found: {path}")));
        }
        let prefix = if dir == "/" {
            "/".to_string()
        } else {
            format!("{dir}/")
        };
        let mut out = Vec::new();
        for f in self.files.keys() {
            if let Some(rest) = f.strip_prefix(&prefix) {
                let name = file_name(f);
                let ok_sfx = suffix.is_none_or(|s| name.ends_with(s));
                let ok_sub = contains.is_none_or(|s| name.contains(s));
                if ok_sfx && ok_sub {
                    out.push(rest.to_string());
                }
            }
        }
        Ok(out)
    }

    pub fn all_entries_json(&self) -> String {
        let mut items = Vec::new();
        for d in &self.dirs {
            if d != "/" {
                items.push(format!(
                    "{{\"path\":{},\"dir\":true,\"size\":0}}",
                    json_str(d)
                ));
            }
        }
        for (f, body) in &self.files {
            items.push(format!(
                "{{\"path\":{},\"dir\":false,\"size\":{}}}",
                json_str(f),
                body.len()
            ));
        }
        format!(
            "{{\"cwd\":{},\"entries\":[{}]}}",
            json_str(&self.cwd),
            items.join(",")
        )
    }

    pub fn all_files(&self) -> &BTreeMap<String, String> {
        &self.files
    }
}

fn ensure_parent_dir(vfs: &mut Vfs, abs_path: &str) -> Result<()> {
    let parent = parent_dir(abs_path);
    if !vfs.dirs.contains(&parent) {
        vfs.mkdir(&parent)?;
    }
    Ok(())
}

pub fn normalize_abs(path: &str) -> String {
    let norm = path.replace('\\', "/");
    let mut stack: Vec<&str> = Vec::new();
    for seg in norm.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    if stack.is_empty() {
        "/".into()
    } else {
        format!("/{}", stack.join("/"))
    }
}

pub fn normalize_any(path: &str) -> String {
    let norm = path.replace('\\', "/");
    let is_win =
        norm.len() >= 2 && norm.as_bytes()[1] == b':' && norm.as_bytes()[0].is_ascii_alphabetic();
    let (prefix, rest) = if is_win {
        (&norm[..2], &norm[2..])
    } else {
        ("", norm.as_str())
    };
    let abs = is_win || norm.starts_with('/');
    let mut stack: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if let Some(last) = stack.last() {
                    if *last != ".." {
                        stack.pop();
                    } else if !abs {
                        stack.push("..");
                    }
                } else if !abs {
                    stack.push("..");
                }
            }
            other => stack.push(other),
        }
    }
    if is_win {
        format!("{}\\{}", prefix, stack.join("\\"))
    } else if abs {
        if stack.is_empty() {
            "/".into()
        } else {
            format!("/{}", stack.join("/"))
        }
    } else if stack.is_empty() {
        ".".into()
    } else {
        stack.join("/")
    }
}

pub fn parent_dir(path: &str) -> String {
    let norm = path.replace('\\', "/");
    let trimmed = norm.trim_end_matches('/');
    if trimmed.is_empty() {
        return "/".into();
    }
    match trimmed.rsplit_once('/') {
        Some(("", _)) => "/".into(),
        Some((p, _)) => p.into(),
        None => ".".into(),
    }
}

pub fn file_name(path: &str) -> &str {
    let norm = path.trim_end_matches(['/', '\\']);
    match norm.rsplit_once(['/', '\\']) {
        Some((_, n)) => n,
        None => norm,
    }
}

pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}
