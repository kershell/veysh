use crate::ast::PathOp;
use crate::error::{Result, VeyshError};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Resolves a user-supplied path relative to `cwd`, expanding `~`, `~/`, and `~\`.
pub fn resolve_path(cwd: &Path, input: &str) -> PathBuf {
    if input == "~" || input.starts_with("~/") || input.starts_with("~\\") {
        let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        if let Some(home) = env::var_os(home_var) {
            let rest = input
                .strip_prefix("~/")
                .or_else(|| input.strip_prefix("~\\"))
                .unwrap_or("");
            if rest.is_empty() {
                return PathBuf::from(home);
            }
            return PathBuf::from(home).join(rest);
        }
    }
    let p = Path::new(input);
    if p.is_absolute() || has_windows_drive_prefix(input) {
        p.to_path_buf()
    } else {
        cwd.join(p)
    }
}

/// Checks for Windows drive-letter prefix such as `C:\` or `C:/` or `C:file`.
pub fn has_windows_drive_prefix(p: &str) -> bool {
    let bytes = p.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Lexically normalizes a path (collapsing `.` and `..` where possible) without touching disk.
/// Handles both `/` and `\` separators cleanly for cross-platform scripts.
pub fn normalize_lexical(input: &str) -> String {
    let is_win = has_windows_drive_prefix(input) || input.starts_with("\\\\");
    if is_win {
        let prefix = if let Some(rest) = input.strip_prefix("\\\\") {
            let mut parts: Vec<&str> = Vec::new();
            let norm = rest.replace('/', "\\");
            for seg in norm.split('\\') {
                if seg.is_empty() || seg == "." {
                    continue;
                }
                if seg == ".." {
                    if parts.len() > 2 {
                        parts.pop();
                    }
                } else {
                    parts.push(seg);
                }
            }
            return format!("\\\\{}", parts.join("\\"));
        } else {
            &input[..2]
        };
        let rest = &input[2..];
        let rooted = rest.starts_with('\\') || rest.starts_with('/');
        let norm = rest.replace('/', "\\");
        let mut parts: Vec<&str> = Vec::new();
        for seg in norm.split('\\') {
            if seg.is_empty() || seg == "." {
                continue;
            }
            if seg == ".." {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else if !rooted {
                    parts.push("..");
                }
            } else {
                parts.push(seg);
            }
        }
        if rooted {
            format!("{prefix}\\{}", parts.join("\\"))
        } else if parts.is_empty() {
            format!("{prefix}.")
        } else {
            format!("{prefix}{}", parts.join("\\"))
        }
    } else {
        let p = Path::new(input);
        let mut out = PathBuf::new();
        for comp in p.components() {
            match comp {
                Component::Prefix(pre) => out.push(pre.as_os_str()),
                Component::RootDir => out.push(comp.as_os_str()),
                Component::CurDir => {}
                Component::ParentDir => {
                    if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                        out.pop();
                    } else if !out.is_absolute() {
                        out.push("..");
                    }
                }
                Component::Normal(seg) => out.push(seg),
            }
        }
        if out.as_os_str().is_empty() {
            ".".into()
        } else {
            out.to_string_lossy().into_owned()
        }
    }
}

pub fn eval_path_op(cwd: &Path, op: PathOp, args: &[String]) -> Result<String> {
    match op {
        PathOp::Join => {
            if args.is_empty() {
                return Err(VeyshError::runtime(
                    "'path join' requires at least one segment",
                ));
            }
            let mut out = PathBuf::from(&args[0]);
            for seg in &args[1..] {
                out.push(seg);
            }
            Ok(out.to_string_lossy().into_owned())
        }
        PathOp::Parent => {
            let p = Path::new(&args[0]);
            Ok(p.parent()
                .map(|par| {
                    if par.as_os_str().is_empty() {
                        ".".into()
                    } else {
                        par.to_string_lossy().into_owned()
                    }
                })
                .unwrap_or_else(|| ".".into()))
        }
        PathOp::Name => Ok(Path::new(&args[0])
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()),
        PathOp::Stem => Ok(Path::new(&args[0])
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()),
        PathOp::Ext => Ok(Path::new(&args[0])
            .extension()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()),
        PathOp::Normalize => Ok(normalize_lexical(&args[0])),
        PathOp::Abs => {
            let resolved = resolve_path(cwd, &args[0]);
            match resolved.canonicalize() {
                Ok(c) => Ok(c.to_string_lossy().into_owned()),
                Err(_) => Ok(normalize_lexical(&resolved.to_string_lossy())),
            }
        }
        PathOp::Exists => Ok(resolve_path(cwd, &args[0]).exists().to_string()),
    }
}

/// Copies a regular file without overwriting an existing destination.
/// Removes any partial destination file if copying fails mid-stream.
pub fn copy_file_no_overwrite(src: &Path, dest: &Path) -> Result<u64> {
    let src_meta = fs::symlink_metadata(src)?;
    if !src_meta.is_file() || src_meta.file_type().is_symlink() {
        return Err(VeyshError::runtime(format!(
            "copy requires a regular source file: {}",
            src.display()
        )));
    }
    let mut input = File::open(src)?;
    if !input.metadata()?.is_file() {
        return Err(VeyshError::runtime("copy requires a regular source file"));
    }
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                VeyshError::security(format!(
                    "refusing to overwrite existing destination: {}",
                    dest.display()
                ))
            } else {
                VeyshError::io(e.to_string())
            }
        })?;
    match io::copy(&mut input, &mut output).and_then(|bytes| {
        output.sync_all()?;
        Ok(bytes)
    }) {
        Ok(bytes) => Ok(bytes),
        Err(e) => {
            drop(output);
            let _ = fs::remove_file(dest);
            Err(VeyshError::io(format!(
                "copy failed for {}: {e}",
                dest.display()
            )))
        }
    }
}

/// Moves a file or directory without overwriting an existing destination.
/// Falls back to safe copy + remove for regular files across filesystems.
pub fn move_no_overwrite(src: &Path, dest: &Path) -> Result<PathBuf> {
    let src_meta = fs::symlink_metadata(src)?;
    let final_dest = if dest.is_dir() {
        let name = src
            .file_name()
            .ok_or_else(|| VeyshError::runtime("source has no file name"))?;
        dest.join(name)
    } else {
        dest.to_path_buf()
    };

    if fs::symlink_metadata(&final_dest).is_ok() {
        return Err(VeyshError::security(format!(
            "refusing to overwrite existing destination: {}",
            final_dest.display()
        )));
    }

    if src_meta.is_dir() {
        if let (Ok(canon_src), Ok(canon_parent)) = (
            src.canonicalize(),
            final_dest
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."))
                .canonicalize(),
        ) {
            if canon_parent.starts_with(&canon_src) {
                return Err(VeyshError::security(
                    "cannot move a directory inside itself",
                ));
            }
        }
    }

    match fs::rename(src, &final_dest) {
        Ok(()) => Ok(final_dest),
        Err(rename_err) => {
            // Cross-device fallback for regular files only (never recursive delete on dirs).
            if src_meta.is_file() && !src_meta.file_type().is_symlink() {
                copy_file_no_overwrite(src, &final_dest)?;
                fs::remove_file(src).map_err(|e| {
                    VeyshError::io(format!(
                        "copied to {} but failed to remove source {}: {e}",
                        final_dest.display(),
                        src.display()
                    ))
                })?;
                Ok(final_dest)
            } else {
                Err(VeyshError::io(format!(
                    "failed to move {} to {}: {rename_err}",
                    src.display(),
                    final_dest.display()
                )))
            }
        }
    }
}

/// Renames a file or directory within its current parent directory without overwriting.
pub fn rename_in_place(src: &Path, new_name: &str) -> Result<PathBuf> {
    if new_name.is_empty()
        || new_name == "."
        || new_name == ".."
        || new_name.contains('/')
        || new_name.contains('\\')
        || new_name.contains('\0')
        || has_windows_drive_prefix(new_name)
    {
        return Err(VeyshError::security(format!(
            "invalid rename target '{new_name}': provide a single file or folder name without path separators"
        ))
        .with_hint("use 'move SRC to DEST' to move across directories"));
    }
    let _ = fs::symlink_metadata(src)?;
    let parent = src
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let dest = parent.join(new_name);
    if fs::symlink_metadata(&dest).is_ok() {
        return Err(VeyshError::security(format!(
            "refusing to overwrite existing path: {}",
            dest.display()
        )));
    }
    fs::rename(src, &dest)?;
    Ok(dest)
}

/// Iteratively collects regular files beneath `root` without following symlink directories.
pub fn find_files(
    root: &Path,
    suffix: Option<&str>,
    contains: Option<&str>,
) -> Result<Vec<PathBuf>> {
    let meta = fs::symlink_metadata(root)?;
    if meta.file_type().is_symlink() {
        return Err(VeyshError::security("find root cannot be a symlink"));
    }
    if meta.is_file() {
        return Ok(vec![root.to_path_buf()]);
    }
    let mut results = Vec::new();
    let mut queue = vec![root.to_path_buf()];
    while let Some(dir) = queue.pop() {
        let mut entries = fs::read_dir(&dir)?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());
        let mut subdirs = Vec::new();
        for entry in entries {
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                subdirs.push(entry.path());
            } else if kind.is_file() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let ok_suffix = suffix.is_none() || suffix.is_some_and(|s| name.ends_with(s));
                let ok_contains = contains.is_none() || contains.is_some_and(|c| name.contains(c));
                if ok_suffix && ok_contains {
                    results.push(entry.path());
                }
            }
        }
        // Reverse push so DFS traversal preserves sorted directory order.
        for sub in subdirs.into_iter().rev() {
            queue.push(sub);
        }
    }
    Ok(results)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    pub path: Option<PathBuf>,
    pub line: usize,
    pub text: String,
}

fn is_probably_binary(bytes: &[u8]) -> bool {
    let sample_len = bytes.len().min(8192);
    bytes[..sample_len].contains(&0)
}

pub fn search_in_text(text: &str, pattern: &str, ignore_case: bool) -> Vec<SearchMatch> {
    if pattern.is_empty() {
        return Vec::new();
    }
    let needle_lower = if ignore_case {
        pattern.to_lowercase()
    } else {
        String::new()
    };
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            if ignore_case {
                line.to_lowercase().contains(&needle_lower)
            } else {
                line.contains(pattern)
            }
        })
        .map(|(idx, line)| SearchMatch {
            path: None,
            line: idx + 1,
            text: line.to_string(),
        })
        .collect()
}

pub fn search_path(path: &Path, pattern: &str, ignore_case: bool) -> Result<Vec<SearchMatch>> {
    if pattern.is_empty() {
        return Err(VeyshError::runtime("search pattern cannot be empty"));
    }
    let files = find_files(path, None, None)?;
    let mut all_matches = Vec::new();

    for file_path in files {
        let mut raw = Vec::new();
        let Ok(mut f) = File::open(&file_path) else {
            continue;
        };
        if f.read_to_end(&mut raw).is_err() || is_probably_binary(&raw) {
            continue;
        }
        let Ok(text) = String::from_utf8(raw) else {
            continue;
        };
        for mut m in search_in_text(&text, pattern, ignore_case) {
            m.path = Some(file_path.clone());
            all_matches.push(m);
        }
    }
    Ok(all_matches)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplaceReport {
    pub occurrences: usize,
    pub sample_lines: Vec<(usize, String, String)>,
    pub applied: bool,
}

/// Previews or atomically applies literal text replacement in a regular UTF-8 file.
pub fn replace_in_file(path: &Path, old: &str, new: &str, apply: bool) -> Result<ReplaceReport> {
    if old.is_empty() {
        return Err(VeyshError::runtime("text to replace cannot be empty"));
    }
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return Err(VeyshError::security(
            "replace only operates on regular files (not directories or symlinks)",
        ));
    }
    let raw = fs::read(path)?;
    if is_probably_binary(&raw) {
        return Err(VeyshError::runtime(format!(
            "refusing to run text replace on binary file: {}",
            path.display()
        )));
    }
    let original = String::from_utf8(raw).map_err(|_| {
        VeyshError::runtime(format!("file is not valid UTF-8 text: {}", path.display()))
    })?;

    let occurrences = original.matches(old).count();
    let mut sample_lines = Vec::new();
    for (idx, line) in original.lines().enumerate() {
        if line.contains(old) && sample_lines.len() < 10 {
            sample_lines.push((idx + 1, line.to_string(), line.replace(old, new)));
        }
    }

    if apply && occurrences > 0 {
        let updated = original.replace(old, new);
        write_atomic(path, updated.as_bytes(), true)?;
    }

    Ok(ReplaceReport {
        occurrences,
        sample_lines,
        applied: apply && occurrences > 0,
    })
}

/// Writes bytes safely via a unique temporary file in the target's parent directory.
pub fn write_atomic(dest: &Path, bytes: &[u8], allow_overwrite: bool) -> Result<()> {
    if !allow_overwrite && fs::symlink_metadata(dest).is_ok() {
        return Err(VeyshError::security(format!(
            "refusing to overwrite existing file: {}",
            dest.display()
        )));
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".veysh-tmp-{}-{nanos}-{seq}", std::process::id()));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&tmp);
        return Err(VeyshError::io(e.to_string()));
    }
    drop(file);

    let res = if allow_overwrite {
        fs::rename(&tmp, dest).map_err(|e| VeyshError::io(e.to_string()))
    } else {
        // Prefer atomic hard-link (fails if `dest` appeared concurrently).
        // Some platforms (e.g., Android SELinux) forbid link(2); fall back to create_new(true).
        match fs::hard_link(&tmp, dest) {
            Ok(()) => fs::remove_file(&tmp).map_err(|e| VeyshError::io(e.to_string())),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(VeyshError::security(
                format!("refusing to overwrite existing file: {}", dest.display()),
            )),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::PermissionDenied | io::ErrorKind::Unsupported
                ) =>
            {
                let mut out = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(dest)
                    .map_err(|oe| {
                        if oe.kind() == io::ErrorKind::AlreadyExists {
                            VeyshError::security(format!(
                                "refusing to overwrite existing file: {}",
                                dest.display()
                            ))
                        } else {
                            VeyshError::io(oe.to_string())
                        }
                    })?;
                if let Err(we) = out.write_all(bytes).and_then(|_| out.sync_all()) {
                    drop(out);
                    let _ = fs::remove_file(dest);
                    return Err(VeyshError::io(we.to_string()));
                }
                let _ = fs::remove_file(&tmp);
                Ok(())
            }
            Err(e) => Err(VeyshError::io(e.to_string())),
        }
    };
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

/// Formats byte sizes in human-readable binary units.
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    const TIB: f64 = GIB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MIB {
        format!("{:.1} KiB", b / KIB)
    } else if b < GIB {
        format!("{:.1} MiB", b / MIB)
    } else if b < TIB {
        format!("{:.2} GiB", b / GIB)
    } else {
        format!("{:.2} TiB", b / TIB)
    }
}
