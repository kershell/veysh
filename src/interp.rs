use crate::archive;
use crate::ast::{
    Arg, BannerAction, BinOp, Cmd, CountMode, Expr, FilterMode, PkgOp, Program, Stmt, StmtKind,
    UnOp,
};
use crate::compat::Action;
use crate::crypto::sha256_file_hex;
use crate::error::{format_did_you_mean, Result, VeyshError};
use crate::fs_ops::{
    copy_file_no_overwrite, eval_path_op, find_files, format_bytes, move_no_overwrite,
    rename_in_place, replace_in_file, resolve_path, search_in_text, search_path, write_atomic,
};
use crate::help::{contextual_help, HELP};
use crate::history::History;
use crate::lexer::StrPart;
use crate::net::download_file;
use crate::packages::{
    detect_backend, executable_on_path, install_plan, list_installed_plan, lookup_package,
    search_plan, uninstall_plan, update_plan, version_plan, Plan, REGISTRY,
};
use crate::parser::parse_program;
use crate::sysinfo::{disk_usage, list_processes, memory_usage};
use crate::value::Value;
use crate::workspace::{
    check_tool, is_manifest_trusted, render_starter_manifest, run_doctor, trust_manifest,
    untrust_manifest, Manifest, ToolSpec, ToolState, VersionReq, MANIFEST_FILE,
};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MAX_CALL_DEPTH: usize = 32;

#[derive(Debug, Clone)]
struct UserFn {
    params: Vec<String>,
    body: Vec<Stmt>,
}

enum Flow {
    Next,
    Exit,
    Break,
    Continue,
    Return(Value),
}

enum StreamData {
    None,
    Text(String),
}

pub struct Shell {
    cwd: PathBuf,
    scopes: Vec<HashMap<String, Value>>,
    functions: HashMap<String, UserFn>,
    env_overrides: HashMap<String, Option<String>>,
    history: History,
    load_stack: Vec<PathBuf>,
    call_depth: usize,
    capture_external: bool,
}

impl Shell {
    pub fn new(cwd: PathBuf) -> Result<Self> {
        let cwd = cwd.canonicalize()?;
        if !cwd.is_dir() {
            return Err(VeyshError::runtime("working directory is not a directory"));
        }
        Ok(Self {
            cwd,
            scopes: vec![HashMap::new()],
            functions: HashMap::new(),
            env_overrides: HashMap::new(),
            history: History::in_memory(),
            load_stack: Vec::new(),
            call_depth: 0,
            capture_external: false,
        })
    }

    pub fn with_history(mut self, history: History) -> Self {
        self.history = history;
        self
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn history_mut(&mut self) -> &mut History {
        &mut self.history
    }

    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    pub fn set_var(&mut self, name: impl Into<String>, value: Value) {
        let name = name.into();
        if let Some(frame) = self.scopes.last_mut() {
            frame.insert(name, value);
        }
    }

    pub fn get_var(&self, name: &str) -> Option<&Value> {
        for frame in self.scopes.iter().rev() {
            if let Some(v) = frame.get(name) {
                return Some(v);
            }
        }
        None
    }

    pub fn var_names(&self) -> Vec<String> {
        let mut names = HashSet::new();
        for frame in &self.scopes {
            for k in frame.keys() {
                names.insert(k.clone());
            }
        }
        let mut sorted: Vec<String> = names.into_iter().collect();
        sorted.sort();
        sorted
    }

    pub fn function_names(&self) -> Vec<String> {
        let mut sorted: Vec<String> = self.functions.keys().cloned().collect();
        sorted.sort();
        sorted
    }

    pub fn env_get(&self, key: &str) -> Option<String> {
        if let Some(override_val) = self.env_overrides.get(key) {
            return override_val.clone();
        }
        env::var(key).ok()
    }

    fn path(&self, p: &str) -> PathBuf {
        resolve_path(&self.cwd, p)
    }

    /// Parses and runs a single line (or `;`-separated statement sequence).
    /// Returns `Ok(false)` on an explicit `exit` / `quit`.
    pub fn line(&mut self, line: &str, out: &mut impl Write) -> Result<bool> {
        let program = parse_program(line)?;
        match self.run_statements(&program.statements, out)? {
            Flow::Exit => Ok(false),
            Flow::Next => Ok(true),
            Flow::Break => Err(VeyshError::runtime("'break' used outside a loop")),
            Flow::Continue => Err(VeyshError::runtime("'continue' used outside a loop")),
            Flow::Return(_) => Err(VeyshError::runtime("'return' used outside a function")),
        }
    }

    /// Parses the entire script into an AST first, then executes it.
    /// Stops at the first error with line numbers preserved.
    pub fn script(&mut self, source: &str, out: &mut impl Write) -> Result<()> {
        let program = parse_program(source)?;
        self.exec_program(&program, out)
    }

    pub fn exec_program(&mut self, program: &Program, out: &mut impl Write) -> Result<()> {
        match self.run_statements(&program.statements, out)? {
            Flow::Exit | Flow::Next => Ok(()),
            Flow::Break => Err(VeyshError::runtime("'break' used outside a loop")),
            Flow::Continue => Err(VeyshError::runtime("'continue' used outside a loop")),
            Flow::Return(_) => Err(VeyshError::runtime("'return' used outside a function")),
        }
    }

    /// Legacy v0.1 `Action` executor preserved for backward compatibility.
    pub fn execute(&mut self, action: Action, out: &mut impl Write) -> Result<bool> {
        if let Action::Print(s) = action {
            writeln!(out, "{s}")?;
            return Ok(true);
        }
        let Some(cmd) = action.into_cmd() else {
            return Ok(true);
        };
        let mut flow = Flow::Next;
        let _ = self.exec_cmd(cmd, StreamData::None, out, &mut flow)?;
        Ok(!matches!(flow, Flow::Exit))
    }

    fn run_statements(&mut self, stmts: &[Stmt], out: &mut impl Write) -> Result<Flow> {
        for stmt in stmts {
            let flow = self
                .exec_stmt(stmt, out)
                .map_err(|e| e.at_line(stmt.line))?;
            if !matches!(flow, Flow::Next) {
                return Ok(flow);
            }
        }
        Ok(Flow::Next)
    }

    fn exec_stmt(&mut self, stmt: &Stmt, out: &mut impl Write) -> Result<Flow> {
        match &stmt.kind {
            StmtKind::Empty => Ok(Flow::Next),
            StmtKind::Set { name, value } => {
                let val = self.eval_expr(value)?;
                self.set_var(name.clone(), val);
                Ok(Flow::Next)
            }
            StmtKind::AppendList { name, value } => {
                let item = self.eval_expr(value)?;
                let mut found = false;
                for frame in self.scopes.iter_mut().rev() {
                    if let Some(slot) = frame.get_mut(name) {
                        match slot {
                            Value::List(items) => {
                                items.push(item.clone());
                                found = true;
                                break;
                            }
                            other => {
                                return Err(VeyshError::runtime(format!(
                                    "cannot append to variable '{name}' of type {}",
                                    other.type_name()
                                )));
                            }
                        }
                    }
                }
                if !found {
                    return Err(
                        VeyshError::runtime(format!("undefined list variable '{name}'"))
                            .with_hint(format!("initialize first with: set {name} to []")),
                    );
                }
                Ok(Flow::Next)
            }
            StmtKind::If {
                condition,
                then_body,
                else_ifs,
                else_body,
            } => {
                if self.eval_expr(condition)?.is_truthy() {
                    return self.run_statements(then_body, out);
                }
                for (cond, body) in else_ifs {
                    if self.eval_expr(cond)?.is_truthy() {
                        return self.run_statements(body, out);
                    }
                }
                if !else_body.is_empty() {
                    return self.run_statements(else_body, out);
                }
                Ok(Flow::Next)
            }
            StmtKind::ForIn {
                var,
                iterable,
                body,
            } => {
                let items = match self.eval_expr(iterable)? {
                    Value::List(list) => list,
                    Value::Str(s) => s.lines().map(|l| Value::Str(l.to_string())).collect(),
                    other => {
                        return Err(VeyshError::runtime(format!(
                            "cannot iterate over {} value; expected list, string, files, or range",
                            other.type_name()
                        )));
                    }
                };
                for item in items {
                    self.set_var(var.clone(), item);
                    match self.run_statements(body, out)? {
                        Flow::Next | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Exit => return Ok(Flow::Exit),
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::Next)
            }
            StmtKind::While { condition, body } => {
                while self.eval_expr(condition)?.is_truthy() {
                    match self.run_statements(body, out)? {
                        Flow::Next | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Exit => return Ok(Flow::Exit),
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::Next)
            }
            StmtKind::FnDef { name, params, body } => {
                self.functions.insert(
                    name.clone(),
                    UserFn {
                        params: params.clone(),
                        body: body.clone(),
                    },
                );
                Ok(Flow::Next)
            }
            StmtKind::Return(expr) => {
                let val = match expr {
                    Some(e) => self.eval_expr(e)?,
                    None => Value::Null,
                };
                Ok(Flow::Return(val))
            }
            StmtKind::Break => Ok(Flow::Break),
            StmtKind::Continue => Ok(Flow::Continue),
            StmtKind::CallStmt { name, args } => {
                let _ = self.call_function(name, args, out)?;
                Ok(Flow::Next)
            }
            StmtKind::Say(args) => {
                let mut parts = Vec::with_capacity(args.len());
                for a in args {
                    parts.push(self.eval_arg(a)?);
                }
                writeln!(out, "{}", parts.join(" "))?;
                Ok(Flow::Next)
            }
            StmtKind::Print(exprs) => {
                let mut parts = Vec::with_capacity(exprs.len());
                for e in exprs {
                    parts.push(self.eval_expr(e)?.display_text());
                }
                writeln!(out, "{}", parts.join(" "))?;
                Ok(Flow::Next)
            }
            StmtKind::Load(arg) => {
                let raw_path = self.eval_arg(arg)?;
                let target = self.path(&raw_path).canonicalize().map_err(|e| {
                    VeyshError::io(format!("failed to load script '{raw_path}': {e}"))
                })?;
                if self.load_stack.contains(&target) {
                    return Err(VeyshError::runtime(format!(
                        "circular load detected for '{}'",
                        target.display()
                    )));
                }
                let source = fs::read_to_string(&target)?;
                let program = parse_program(&source)?;
                self.load_stack.push(target);
                let result = self.exec_program(&program, out);
                self.load_stack.pop();
                result?;
                Ok(Flow::Next)
            }
            StmtKind::Pipeline(stages) => {
                let (flow, produced) = self.exec_pipeline(stages, out)?;
                if let Some(text) = produced {
                    write!(out, "{text}")?;
                }
                Ok(flow)
            }
            StmtKind::Command(cmd) => {
                let mut flow = Flow::Next;
                if let Some(text) = self.exec_cmd(cmd.clone(), StreamData::None, out, &mut flow)? {
                    write!(out, "{text}")?;
                }
                Ok(flow)
            }
        }
    }

    fn exec_pipeline(
        &mut self,
        stages: &[Stmt],
        out: &mut impl Write,
    ) -> Result<(Flow, Option<String>)> {
        if stages.is_empty() {
            return Ok((Flow::Next, None));
        }

        // Fast path: pure chain of external `run` commands uses native OS pipes directly.
        if stages.len() >= 2
            && stages
                .iter()
                .all(|s| matches!(s.kind, StmtKind::Command(Cmd::Run { .. })))
        {
            let mut cmds = Vec::with_capacity(stages.len());
            for s in stages {
                if let StmtKind::Command(Cmd::Run { program, args }) = &s.kind {
                    let p = self.eval_arg(program)?;
                    let mut a = Vec::with_capacity(args.len());
                    for arg in args {
                        a.push(self.eval_arg(arg)?);
                    }
                    cmds.push((p, a));
                }
            }
            let captured = self.exec_external_pipeline(&cmds, self.capture_external)?;
            return Ok((Flow::Next, captured));
        }

        let mut stream = StreamData::None;
        let last_idx = stages.len() - 1;
        for (idx, stage) in stages.iter().enumerate() {
            let is_last = idx == last_idx;
            let mut buf = Vec::new();
            let mut flow = Flow::Next;
            let prev_cap = self.capture_external;
            if !is_last {
                self.capture_external = true;
            }
            let exec_res = match &stage.kind {
                StmtKind::Command(cmd) => {
                    if is_last && matches!(stream, StreamData::None) {
                        self.exec_cmd(cmd.clone(), StreamData::None, out, &mut flow)
                            .map(|_| None)
                    } else {
                        self.exec_cmd(cmd.clone(), stream, &mut buf, &mut flow)
                    }
                }
                _ => self.exec_stmt(stage, &mut buf).map(|f| {
                    flow = f;
                    Some(String::from_utf8_lossy(&buf).into_owned())
                }),
            };
            self.capture_external = prev_cap;
            let captured = exec_res?;
            if !matches!(flow, Flow::Next) {
                return Ok((flow, None));
            }
            let text = match captured {
                Some(t) => t,
                None => String::from_utf8_lossy(&buf).into_owned(),
            };
            if is_last {
                return Ok((Flow::Next, Some(text)));
            }
            stream = StreamData::Text(text);
        }
        Ok((Flow::Next, None))
    }

    fn exec_cmd(
        &mut self,
        cmd: Cmd,
        stdin_data: StreamData,
        out: &mut impl Write,
        flow: &mut Flow,
    ) -> Result<Option<String>> {
        match cmd {
            Cmd::Help(topic) => match topic {
                Some(t) => write!(out, "{}", contextual_help(&t))?,
                None => write!(out, "{HELP}")?,
            },
            Cmd::Exit => {
                *flow = Flow::Exit;
            }
            Cmd::Version => {
                writeln!(
                    out,
                    "veysh {} ({}/{})",
                    env!("CARGO_PKG_VERSION"),
                    env::consts::OS,
                    env::consts::ARCH
                )?;
            }
            Cmd::Pwd => {
                writeln!(out, "{}", self.cwd.display())?;
            }
            Cmd::Cd(arg) => {
                let target = self.eval_arg(&arg)?;
                let next = self.path(&target).canonicalize()?;
                if !next.is_dir() {
                    return Err(VeyshError::runtime(format!("not a directory: {target}")));
                }
                self.cwd = next;
            }
            Cmd::List { path, hidden, long } => {
                let p = self.eval_arg(&path)?;
                let dir = self.path(&p);
                let mut entries = fs::read_dir(&dir)?.collect::<io::Result<Vec<_>>>()?;
                entries.sort_by_key(|e| e.file_name());
                for entry in entries {
                    let name = entry.file_name();
                    let name_str = name.to_string_lossy();
                    if !hidden && name_str.starts_with('.') {
                        continue;
                    }
                    let ft = entry.file_type()?;
                    if long {
                        let kind = if ft.is_dir() {
                            "d"
                        } else if ft.is_symlink() {
                            "l"
                        } else {
                            "f"
                        };
                        let size = fs::symlink_metadata(entry.path())
                            .map(|m| m.len())
                            .unwrap_or(0);
                        let suffix = if ft.is_dir() { "/" } else { "" };
                        writeln!(
                            out,
                            "{kind}  {:>10}  {name_str}{suffix}",
                            format_bytes(size)
                        )?;
                    } else {
                        let suffix = if ft.is_dir() { "/" } else { "" };
                        writeln!(out, "{name_str}{suffix}")?;
                    }
                }
            }
            Cmd::Mkdir(arg) => {
                let p = self.eval_arg(&arg)?;
                fs::create_dir_all(self.path(&p))?;
            }
            Cmd::CreateFile { path, content } => {
                let p = self.eval_arg(&path)?;
                let target = self.path(&p);
                let data = match content {
                    Some(c) => self.eval_arg(&c)?,
                    None => String::new(),
                };
                if let Some(parent) = target.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent)?;
                    }
                }
                let mut f = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&target)
                    .map_err(|e| {
                        if e.kind() == io::ErrorKind::AlreadyExists {
                            VeyshError::security(format!(
                                "refusing to overwrite existing file: {}",
                                target.display()
                            ))
                        } else {
                            VeyshError::io(e.to_string())
                        }
                    })?;
                if !data.is_empty() {
                    f.write_all(data.as_bytes())?;
                    f.sync_all()?;
                }
                writeln!(out, "Created {}", target.display())?;
            }
            Cmd::WriteFile {
                path,
                content,
                append,
                apply,
            } => {
                let p = self.eval_arg(&path)?;
                let target = self.path(&p);
                let text = self.eval_expr(&content)?.display_text();
                if append {
                    let needs_nl = fs::metadata(&target)
                        .ok()
                        .filter(|m| m.len() > 0)
                        .and_then(|_| {
                            use std::io::{Read, Seek, SeekFrom};
                            let mut rf = File::open(&target).ok()?;
                            rf.seek(SeekFrom::End(-1)).ok()?;
                            let mut b = [0u8; 1];
                            rf.read_exact(&mut b).ok()?;
                            Some(b[0] != b'\n')
                        })
                        .unwrap_or(false);
                    let mut opts = OpenOptions::new();
                    opts.create(true).append(true);
                    let mut f = opts.open(&target)?;
                    if needs_nl {
                        f.write_all(b"\n")?;
                    }
                    writeln!(f, "{text}")?;
                    f.sync_all()?;
                    writeln!(out, "Appended to {}", target.display())?;
                } else if target.exists() && !apply {
                    return Err(VeyshError::security(format!(
                        "refusing to overwrite existing file: {}",
                        target.display()
                    ))
                    .with_hint("add --apply to overwrite explicitly"));
                } else {
                    if let Some(parent) = target.parent() {
                        if !parent.as_os_str().is_empty() {
                            fs::create_dir_all(parent)?;
                        }
                    }
                    let mut payload = text;
                    if !payload.ends_with('\n') {
                        payload.push('\n');
                    }
                    write_atomic(&target, payload.as_bytes(), apply)?;
                    writeln!(out, "Wrote {}", target.display())?;
                }
            }
            Cmd::Read(arg) => {
                let p = self.eval_arg(&arg)?;
                let mut f = File::open(self.path(&p))?;
                io::copy(&mut f, out)?;
            }
            Cmd::Copy { from, to } => {
                let src = self.path(&self.eval_arg(&from)?);
                let dest = self.path(&self.eval_arg(&to)?);
                copy_file_no_overwrite(&src, &dest)?;
                writeln!(out, "Copied to {}", dest.display())?;
            }
            Cmd::Move { from, to } => {
                let src = self.path(&self.eval_arg(&from)?);
                let dest = self.path(&self.eval_arg(&to)?);
                let moved = move_no_overwrite(&src, &dest)?;
                writeln!(out, "Moved to {}", moved.display())?;
            }
            Cmd::Rename { from, to } => {
                let src = self.path(&self.eval_arg(&from)?);
                let new_name = self.eval_arg(&to)?;
                let dest = rename_in_place(&src, &new_name)?;
                writeln!(out, "Renamed to {}", dest.display())?;
            }
            Cmd::Remove { path, apply } => {
                let target = self.path(&self.eval_arg(&path)?);
                let meta = fs::symlink_metadata(&target)?;
                if !meta.is_file() || meta.file_type().is_symlink() {
                    return Err(VeyshError::security(
                        "only regular files may be removed (no directories or symlinks)",
                    ));
                }
                if apply {
                    fs::remove_file(&target)?;
                    writeln!(out, "Removed {}", target.display())?;
                } else {
                    writeln!(
                        out,
                        "Preview: remove {} ({} bytes); add --apply to execute",
                        target.display(),
                        meta.len()
                    )?;
                }
            }
            Cmd::Find {
                path,
                suffix,
                contains,
            } => {
                let root_raw = self.eval_arg(&path)?;
                let root = self.path(&root_raw);
                let sfx = match suffix {
                    Some(s) => Some(self.eval_arg(&s)?),
                    None => None,
                };
                let needle = match contains {
                    Some(c) => Some(self.eval_arg(&c)?),
                    None => None,
                };
                let matches = find_files(&root, sfx.as_deref(), needle.as_deref())?;
                for m in matches {
                    writeln!(out, "{}", self.display_rel_or_abs(&root_raw, &m))?;
                }
            }
            Cmd::Search {
                pattern,
                path,
                ignore_case,
            } => {
                let pat = self.eval_arg(&pattern)?;
                match (path, stdin_data) {
                    (None, StreamData::Text(text)) => {
                        for m in search_in_text(&text, &pat, ignore_case) {
                            writeln!(out, "{}", m.text)?;
                        }
                    }
                    (Some(p_arg), _) => {
                        let target = self.path(&self.eval_arg(&p_arg)?);
                        let matches = search_path(&target, &pat, ignore_case)?;
                        for m in matches {
                            match m.path {
                                Some(fp) => {
                                    writeln!(out, "{}:{}: {}", fp.display(), m.line, m.text)?;
                                }
                                None => writeln!(out, "{}: {}", m.line, m.text)?,
                            }
                        }
                    }
                    (None, StreamData::None) => {
                        let cwd = self.cwd.clone();
                        let matches = search_path(&cwd, &pat, ignore_case)?;
                        for m in matches {
                            match m.path {
                                Some(fp) => {
                                    writeln!(out, "{}:{}: {}", fp.display(), m.line, m.text)?;
                                }
                                None => writeln!(out, "{}: {}", m.line, m.text)?,
                            }
                        }
                    }
                }
            }
            Cmd::Replace {
                old,
                new,
                path,
                apply,
            } => {
                let old_s = self.eval_arg(&old)?;
                let new_s = self.eval_arg(&new)?;
                match (path, stdin_data) {
                    (None, StreamData::Text(text)) => {
                        if old_s.is_empty() {
                            return Err(VeyshError::runtime("text to replace cannot be empty"));
                        }
                        write!(out, "{}", text.replace(&old_s, &new_s))?;
                    }
                    (Some(p_arg), _) => {
                        let target = self.path(&self.eval_arg(&p_arg)?);
                        let report = replace_in_file(&target, &old_s, &new_s, apply)?;
                        if report.occurrences == 0 {
                            writeln!(out, "No occurrences of '{old_s}' in {}", target.display())?;
                        } else if report.applied {
                            writeln!(
                                out,
                                "Replaced {} occurrence(s) in {}",
                                report.occurrences,
                                target.display()
                            )?;
                        } else {
                            writeln!(
                                out,
                                "Preview: {} occurrence(s) in {} (add --apply to write)",
                                report.occurrences,
                                target.display()
                            )?;
                            for (ln, before, after) in &report.sample_lines {
                                writeln!(out, "  line {ln}: {before}")?;
                                writeln!(out, "       -> {after}")?;
                            }
                        }
                    }
                    (None, StreamData::None) => {
                        return Err(VeyshError::syntax(
                            "'replace' requires 'in FILE' when not used inside a pipeline",
                        ));
                    }
                }
            }
            Cmd::Compress {
                source,
                archive: arch_arg,
                preview,
            } => {
                let src = self.path(&self.eval_arg(&source)?);
                let arch = self.path(&self.eval_arg(&arch_arg)?);
                let entries = archive::compress(&src, &arch, preview)?;
                if preview {
                    writeln!(
                        out,
                        "Preview archive {}: {} entries",
                        arch.display(),
                        entries.len()
                    )?;
                    for e in entries {
                        writeln!(out, "  {:>10}  {}", format_bytes(e.size), e.name)?;
                    }
                } else {
                    let size = fs::metadata(&arch).map(|m| m.len()).unwrap_or(0);
                    writeln!(
                        out,
                        "Compressed {} entries to {} ({})",
                        entries.len(),
                        arch.display(),
                        format_bytes(size)
                    )?;
                }
            }
            Cmd::Extract {
                archive: arch_arg,
                dest,
                preview,
            } => {
                let arch = self.path(&self.eval_arg(&arch_arg)?);
                let dst = self.path(&self.eval_arg(&dest)?);
                let entries = archive::extract(&arch, &dst, preview)?;
                if preview {
                    writeln!(
                        out,
                        "Preview extract {}: {} entries",
                        arch.display(),
                        entries.len()
                    )?;
                    for e in entries {
                        writeln!(out, "  {:>10}  {}", format_bytes(e.size), e.name)?;
                    }
                } else {
                    writeln!(
                        out,
                        "Extracted {} entries to {}",
                        entries.len(),
                        dst.display()
                    )?;
                }
            }
            Cmd::Download { url, dest, preview } => {
                let url_s = self.eval_arg(&url)?;
                let dst = self.path(&self.eval_arg(&dest)?);
                let bytes = download_file(&url_s, &dst, preview)?;
                if preview {
                    writeln!(out, "Preview: download {url_s} -> {}", dst.display())?;
                } else {
                    writeln!(
                        out,
                        "Downloaded {} ({}) to {}",
                        url_s,
                        format_bytes(bytes),
                        dst.display()
                    )?;
                }
            }
            Cmd::DiskUsage(arg) => {
                let target = self.path(&self.eval_arg(&arg)?);
                let report = disk_usage(&target)?;
                for line in report.format_lines() {
                    writeln!(out, "{line}")?;
                }
            }
            Cmd::MemoryUsage => {
                let report = memory_usage()?;
                for line in report.format_lines() {
                    writeln!(out, "{line}")?;
                }
            }
            Cmd::Processes => {
                let procs = list_processes()?;
                for p in procs {
                    writeln!(out, "{}", p.format_line())?;
                }
            }
            Cmd::EnvList => {
                let mut map: HashMap<String, String> = env::vars().collect();
                for (k, v) in &self.env_overrides {
                    match v {
                        Some(val) => {
                            map.insert(k.clone(), val.clone());
                        }
                        None => {
                            map.remove(k);
                        }
                    }
                }
                let mut keys: Vec<String> = map.keys().cloned().collect();
                keys.sort();
                for k in keys {
                    if let Some(v) = map.get(&k) {
                        writeln!(out, "{k}={v}")?;
                    }
                }
            }
            Cmd::EnvGet(arg) => {
                let name = self.eval_arg(&arg)?;
                match self.env_get(&name) {
                    Some(v) => writeln!(out, "{v}")?,
                    None => {
                        return Err(VeyshError::runtime(format!(
                            "environment variable '{name}' is not set"
                        )));
                    }
                }
            }
            Cmd::EnvSet { name, value } => {
                let key = self.eval_arg(&name)?;
                if key.is_empty() || key.contains('=') || key.contains('\0') {
                    return Err(VeyshError::security(format!(
                        "invalid environment variable name: '{key}'"
                    )));
                }
                let val = self.eval_expr(&value)?.display_text();
                self.env_overrides.insert(key, Some(val));
            }
            Cmd::EnvUnset(arg) => {
                let key = self.eval_arg(&arg)?;
                self.env_overrides.insert(key, None);
            }
            Cmd::PathInspect { op, args } => {
                let mut vals = Vec::with_capacity(args.len());
                for a in &args {
                    vals.push(self.eval_arg(a)?);
                }
                let result = eval_path_op(&self.cwd, op, &vals)?;
                writeln!(out, "{result}")?;
            }
            Cmd::Which(arg) => {
                let p = self.eval_arg(&arg)?;
                let lookup = if Path::new(&p).components().count() > 1 {
                    self.path(&p).to_string_lossy().into_owned()
                } else {
                    p.clone()
                };
                let found = executable_on_path(&lookup)
                    .ok_or_else(|| VeyshError::runtime(format!("program not found: {p}")))?;
                writeln!(out, "{}", found.display())?;
            }
            Cmd::History { limit, clear } => {
                if clear {
                    self.history.clear()?;
                    writeln!(out, "History cleared.")?;
                } else {
                    let entries = self.history.entries();
                    let start = match limit {
                        Some(n) => entries.len().saturating_sub(n),
                        None => 0,
                    };
                    for (i, line) in entries[start..].iter().enumerate() {
                        writeln!(out, "{:>4}  {line}", start + i + 1)?;
                    }
                }
            }
            Cmd::ListVars => {
                let names = self.var_names();
                if names.is_empty() {
                    writeln!(out, "(no variables defined)")?;
                } else {
                    for n in names {
                        if let Some(v) = self.get_var(&n) {
                            writeln!(out, "{n} ({}) = {}", v.type_name(), v.repr())?;
                        }
                    }
                }
            }
            Cmd::ListFns => {
                let names = self.function_names();
                if names.is_empty() {
                    writeln!(out, "(no functions defined)")?;
                } else {
                    for n in names {
                        if let Some(f) = self.functions.get(&n) {
                            writeln!(out, "fn {n}({})", f.params.join(", "))?;
                        }
                    }
                }
            }
            Cmd::Package { op, target, apply } => {
                self.exec_package_cmd(op, target.as_ref(), apply, out)?;
            }
            Cmd::Filter {
                mode,
                value,
                ignore_case,
            } => {
                let needle = self.eval_arg(&value)?;
                let needle_cmp = if ignore_case {
                    needle.to_lowercase()
                } else {
                    needle.clone()
                };
                for line in stream_lines(stdin_data) {
                    let hay = if ignore_case {
                        line.to_lowercase()
                    } else {
                        line.clone()
                    };
                    let ok = match mode {
                        FilterMode::Contains => hay.contains(&needle_cmp),
                        FilterMode::StartsWith => hay.starts_with(&needle_cmp),
                        FilterMode::EndsWith => hay.ends_with(&needle_cmp),
                    };
                    if ok {
                        writeln!(out, "{line}")?;
                    }
                }
            }
            Cmd::Sort { reverse } => {
                let mut lines = stream_lines(stdin_data);
                lines.sort();
                if reverse {
                    lines.reverse();
                }
                for l in lines {
                    writeln!(out, "{l}")?;
                }
            }
            Cmd::Reverse => {
                let mut lines = stream_lines(stdin_data);
                lines.reverse();
                for l in lines {
                    writeln!(out, "{l}")?;
                }
            }
            Cmd::Unique => {
                let mut seen = HashSet::new();
                for l in stream_lines(stdin_data) {
                    if seen.insert(l.clone()) {
                        writeln!(out, "{l}")?;
                    }
                }
            }
            Cmd::Count { mode } => {
                let text = match stdin_data {
                    StreamData::Text(t) => t,
                    StreamData::None => String::new(),
                };
                let n = match mode {
                    CountMode::Items | CountMode::Lines => text.lines().count(),
                    CountMode::Words => text.split_whitespace().count(),
                    CountMode::Chars => text.chars().count(),
                };
                writeln!(out, "{n}")?;
            }
            Cmd::Head(n) => {
                for l in stream_lines(stdin_data).into_iter().take(n) {
                    writeln!(out, "{l}")?;
                }
            }
            Cmd::Tail(n) => {
                let lines = stream_lines(stdin_data);
                let start = lines.len().saturating_sub(n);
                for l in lines.into_iter().skip(start) {
                    writeln!(out, "{l}")?;
                }
            }
            Cmd::Upper => {
                for l in stream_lines(stdin_data) {
                    writeln!(out, "{}", l.to_uppercase())?;
                }
            }
            Cmd::Lower => {
                for l in stream_lines(stdin_data) {
                    writeln!(out, "{}", l.to_lowercase())?;
                }
            }
            Cmd::Trim => {
                for l in stream_lines(stdin_data) {
                    writeln!(out, "{}", l.trim())?;
                }
            }
            Cmd::Run { program, args } => {
                let prog = self.eval_arg(&program)?;
                let mut argv = Vec::with_capacity(args.len());
                for a in &args {
                    argv.push(self.eval_arg(a)?);
                }
                match stdin_data {
                    StreamData::Text(input) => {
                        let captured =
                            self.exec_external_io(&prog, &argv, Some(input.as_bytes()), true)?;
                        return Ok(Some(captured));
                    }
                    StreamData::None if self.capture_external => {
                        let captured = self.exec_external_io(&prog, &argv, None, true)?;
                        return Ok(Some(captured));
                    }
                    StreamData::None => {
                        self.exec_external_io(&prog, &argv, None, false)?;
                    }
                }
            }
            Cmd::Init { name, apply } => {
                let proj_name = match name {
                    Some(n) => Some(self.eval_arg(&n)?),
                    None => None,
                };
                self.exec_init(proj_name.as_deref(), apply, out)?;
            }
            Cmd::Doctor => {
                let _ = self.run_doctor_report(out)?;
            }
            Cmd::Setup {
                apply,
                trust,
                install,
            } => {
                self.exec_setup(apply, trust, install, out)?;
            }
            Cmd::Trust => {
                let (_, path, sha) = Manifest::load(&self.cwd)?;
                let store = trust_manifest(&path, &sha)?;
                writeln!(
                    out,
                    "Trusted {} (sha256:{}) in {}",
                    path.display(),
                    &sha[..16],
                    store.display()
                )?;
            }
            Cmd::Untrust => {
                let path = self.cwd.join(MANIFEST_FILE);
                if untrust_manifest(&path)? {
                    writeln!(out, "Removed trust for {}", path.display())?;
                } else {
                    writeln!(out, "Manifest was not in trust store: {}", path.display())?;
                }
            }
            Cmd::ListTasks => {
                let (manifest, _, _) = Manifest::load(&self.cwd)?;
                if manifest.tasks.is_empty() {
                    writeln!(out, "(no tasks defined in {MANIFEST_FILE})")?;
                } else {
                    for task in manifest.tasks.values() {
                        let deps = if task.depends_on.is_empty() {
                            String::new()
                        } else {
                            format!(" [depends on: {}]", task.depends_on.join(", "))
                        };
                        let desc = if task.description.is_empty() {
                            String::new()
                        } else {
                            format!(" — {}", task.description)
                        };
                        writeln!(out, "  {}{desc}{deps}", task.name)?;
                    }
                }
            }
            Cmd::RunTask {
                name,
                preview,
                trust,
            } => {
                let task_name = self.eval_arg(&name)?;
                self.exec_task(&task_name, preview, trust, out)?;
            }
            Cmd::CheckTool { name, version } => {
                let tool_name = self.eval_arg(&name)?;
                let req = match version {
                    Some(v) => VersionReq::parse(&self.eval_arg(&v)?)?,
                    None => VersionReq::Any,
                };
                let spec = ToolSpec {
                    name: tool_name.clone(),
                    package: tool_name,
                    version_req: req,
                    optional: false,
                    probe_cmd: None,
                    probe_args: Vec::new(),
                };
                let chk = check_tool(&spec, detect_backend().ok());
                match chk.state {
                    ToolState::Ok => {
                        let ver = chk
                            .version
                            .map(|v| v.to_string())
                            .or(chk.raw_version)
                            .unwrap_or_else(|| "found".into());
                        writeln!(
                            out,
                            "[OK] {} {ver} (requires {})",
                            spec.name, spec.version_req
                        )?;
                    }
                    ToolState::Missing => {
                        return Err(VeyshError::runtime(format!(
                            "tool '{}' is missing (requires {})",
                            spec.name, spec.version_req
                        )));
                    }
                    ToolState::Outdated => {
                        let found = chk
                            .version
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "unknown".into());
                        return Err(VeyshError::runtime(format!(
                            "tool '{}' version {found} does not satisfy {}",
                            spec.name, spec.version_req
                        )));
                    }
                    ToolState::UnknownVersion => {
                        writeln!(
                            out,
                            "[WARN] {} is installed, could not parse version (requires {})",
                            spec.name, spec.version_req
                        )?;
                    }
                }
            }
            Cmd::LoadEnv => {
                let (manifest, _, _) = Manifest::load(&self.cwd)?;
                let count = manifest.env.len();
                for (k, v) in manifest.env {
                    self.env_overrides.insert(k, Some(v));
                }
                writeln!(
                    out,
                    "Loaded {count} environment variable(s) from {MANIFEST_FILE}"
                )?;
            }
            Cmd::HashFile(arg) => {
                let p = self.eval_arg(&arg)?;
                let full = self.path(&p);
                let hex = sha256_file_hex(&full)?;
                writeln!(out, "{hex}  {p}")?;
            }
            Cmd::Banner(action) => {
                use crate::highlight::colors_enabled;
                use crate::ui::{
                    banner_state_path, detect_term_size, render_welcome_screen, reset_banner_state,
                    set_banner_disabled,
                };
                let state = banner_state_path();
                match action {
                    BannerAction::Show => {
                        use std::io::IsTerminal;
                        let size = detect_term_size();
                        let use_color = colors_enabled() && io::stdout().is_terminal();
                        write!(
                            out,
                            "{}",
                            render_welcome_screen(
                                size,
                                use_color,
                                env!("CARGO_PKG_VERSION"),
                                env::consts::OS,
                                env::consts::ARCH
                            )
                        )?;
                    }
                    BannerAction::Reset => {
                        reset_banner_state(state.as_deref())?;
                        writeln!(
                            out,
                            "Welcome banner reset — it will show again on next interactive launch."
                        )?;
                    }
                    BannerAction::Disable => {
                        set_banner_disabled(state.as_deref(), true)?;
                        writeln!(
                            out,
                            "Welcome banner disabled on launch (run 'banner' anytime to view it)."
                        )?;
                    }
                    BannerAction::Enable => {
                        set_banner_disabled(state.as_deref(), false)?;
                        writeln!(
                            out,
                            "Welcome banner enabled (run 'banner reset' to show on next launch)."
                        )?;
                    }
                }
            }
        }
        Ok(None)
    }

    pub fn exec_init(&self, name: Option<&str>, apply: bool, out: &mut impl Write) -> Result<()> {
        let target = self.cwd.join(MANIFEST_FILE);
        if target.exists() && !apply {
            return Err(VeyshError::security(format!(
                "refusing to overwrite existing {}",
                target.display()
            ))
            .with_hint("add --apply to overwrite explicitly"));
        }
        let proj_name = match name {
            Some(n) => n.to_string(),
            None => self
                .cwd
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "my-workspace".into()),
        };
        let content = render_starter_manifest(&proj_name);
        write_atomic(&target, content.as_bytes(), apply)?;
        writeln!(out, "Initialized {}", target.display())?;
        writeln!(
            out,
            "Next steps: veysh doctor  |  veysh setup  |  veysh setup --apply"
        )?;
        Ok(())
    }

    pub fn run_doctor_report(&self, out: &mut impl Write) -> Result<bool> {
        let overrides = &self.env_overrides;
        let report = run_doctor(&self.cwd, &|k| crate::workspace::make_env_map(overrides, k))?;
        for line in &report.lines {
            writeln!(out, "{line}")?;
        }
        Ok(!report.has_errors)
    }

    pub fn exec_setup(
        &mut self,
        apply: bool,
        trust_flag: bool,
        install_flag: bool,
        out: &mut impl Write,
    ) -> Result<()> {
        let (manifest, manifest_path, sha) = Manifest::load(&self.cwd)?;
        let trusted = trust_flag || is_manifest_trusted(&manifest_path, &sha);
        let backend = detect_backend().ok();

        writeln!(
            out,
            "{} workspace setup for {} (sha256:{}, {})",
            if apply { "Applying" } else { "Previewing" },
            if manifest.name.is_empty() {
                manifest_path.display().to_string()
            } else {
                manifest.name.clone()
            },
            &sha[..16],
            if trusted { "trusted" } else { "untrusted" }
        )?;

        // 1. Workspace folders (relative, traversal-checked, idempotent).
        if !manifest.folders.is_empty() {
            writeln!(out, "Folders:")?;
            for folder in &manifest.folders {
                let full = self.cwd.join(folder);
                if full.is_dir() {
                    writeln!(out, "  [OK]     {folder} (already exists)")?;
                } else if apply {
                    fs::create_dir_all(&full)?;
                    writeln!(out, "  [CREATE] {folder}")?;
                } else {
                    writeln!(out, "  [PLAN]   create folder {folder}")?;
                }
            }
        }

        // 2. Environment variables (scoped session overrides, idempotent).
        if !manifest.env.is_empty() {
            writeln!(out, "Environment:")?;
            for (k, v) in &manifest.env {
                let cur = self.env_get(k);
                if cur.as_deref() == Some(v.as_str()) {
                    writeln!(out, "  [OK]     {k}={v} (already set)")?;
                } else if apply {
                    self.env_overrides.insert(k.clone(), Some(v.clone()));
                    writeln!(out, "  [SET]    {k}={v}")?;
                } else {
                    writeln!(out, "  [PLAN]   set env {k}={v}")?;
                }
            }
        }

        // 3. Tools check and optional native package manager installation.
        let mut pending_installs = Vec::new();
        if !manifest.tools.is_empty() {
            writeln!(out, "Tools:")?;
            for spec in manifest.tools.values() {
                let chk = check_tool(spec, backend);
                match chk.state {
                    ToolState::Ok => {
                        let ver = chk
                            .version
                            .map(|v| v.to_string())
                            .or(chk.raw_version)
                            .unwrap_or_else(|| "found".into());
                        writeln!(out, "  [OK]     {} {ver} (skipped)", spec.name)?;
                    }
                    ToolState::UnknownVersion => {
                        writeln!(
                            out,
                            "  [WARN]   {} installed, version unparsed (requires {})",
                            spec.name, spec.version_req
                        )?;
                    }
                    ToolState::Missing | ToolState::Outdated => {
                        let status = if chk.state == ToolState::Missing {
                            "missing"
                        } else {
                            "outdated"
                        };
                        let opt = if spec.optional { " (optional)" } else { "" };
                        match &chk.install_plan {
                            Some(plan) => {
                                writeln!(
                                    out,
                                    "  [PLAN]   {} ({status}{opt}): {} {}",
                                    spec.name,
                                    plan.executable,
                                    plan.args.join(" ")
                                )?;
                                if !spec.optional {
                                    pending_installs.push((spec.name.clone(), plan.clone()));
                                }
                            }
                            None => {
                                writeln!(
                                    out,
                                    "  [MANUAL] {} ({status}{opt}): {}",
                                    spec.name,
                                    chk.install_note.as_deref().unwrap_or("install manually")
                                )?;
                            }
                        }
                    }
                }
            }
        }

        if !pending_installs.is_empty() {
            if !apply {
                writeln!(
                    out,
                    "Preview only: no folders created and no packages installed. Run 'veysh setup --apply' to apply workspace changes."
                )?;
            } else if !trusted {
                writeln!(
                    out,
                    "Skipping {} package install(s): manifest is untrusted. Review {} then run 'veysh trust' (or pass --trust --install).",
                    pending_installs.len(),
                    MANIFEST_FILE
                )?;
            } else if !install_flag {
                writeln!(
                    out,
                    "Skipping {} package install(s): pass --install explicitly to invoke your native package manager (Veysh never elevates privileges automatically).",
                    pending_installs.len()
                )?;
            } else {
                for (name, plan) in pending_installs {
                    writeln!(
                        out,
                        "Installing {name}: {} {}",
                        plan.executable,
                        plan.args.join(" ")
                    )?;
                    out.flush()?;
                    self.exec_external_io(plan.executable, &plan.args, None, false)?;
                }
            }
        } else if !apply {
            writeln!(
                out,
                "Preview only: no changes made. Run 'veysh setup --apply' to apply workspace changes."
            )?;
        } else {
            writeln!(out, "Workspace setup complete (idempotent).")?;
        }
        Ok(())
    }

    pub fn exec_task(
        &mut self,
        task_name: &str,
        preview: bool,
        trust_flag: bool,
        out: &mut impl Write,
    ) -> Result<()> {
        let (manifest, manifest_path, sha) = Manifest::load(&self.cwd)?;
        let order = manifest.resolve_task_order(task_name)?;
        let trusted = trust_flag || is_manifest_trusted(&manifest_path, &sha);

        if preview {
            writeln!(
                out,
                "Preview task '{task_name}' (execution order: {}):",
                order
                    .iter()
                    .map(|t| t.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" -> ")
            )?;
            for task in order {
                writeln!(out, "  [{}]", task.name)?;
                for cmd in &task.commands {
                    writeln!(out, "    $ {cmd}")?;
                }
            }
            return Ok(());
        }

        if !trusted {
            return Err(VeyshError::security(format!(
                "refusing to run task '{task_name}' from untrusted manifest {} (sha256:{})",
                manifest_path.display(),
                &sha[..16]
            ))
            .with_hint(
                "review veysh.toml, then run 'veysh trust' or pass '--trust' (or use '--preview')",
            ));
        }

        let orig_cwd = self.cwd.clone();
        let orig_env = self.env_overrides.clone();
        let order_owned: Vec<_> = order.into_iter().cloned().collect();
        let ws_env = manifest.env;

        let exec_res = (|| -> Result<()> {
            for task in order_owned {
                writeln!(out, "==> task: {}", task.name)?;
                self.cwd = orig_cwd.clone();
                if let Some(sub) = &task.cwd {
                    let next = orig_cwd.join(sub).canonicalize()?;
                    if !next.starts_with(&orig_cwd) {
                        return Err(VeyshError::security(format!(
                            "task '{}' cwd escapes workspace root",
                            task.name
                        )));
                    }
                    self.cwd = next;
                }
                self.env_overrides = orig_env.clone();
                for (k, v) in &ws_env {
                    self.env_overrides.insert(k.clone(), Some(v.clone()));
                }
                for (k, v) in &task.env {
                    self.env_overrides.insert(k.clone(), Some(v.clone()));
                }
                for cmd in &task.commands {
                    self.script(cmd, out).map_err(|e| {
                        VeyshError::new(
                            e.kind,
                            format!(
                                "task '{}' failed running '{}': {}",
                                task.name, cmd, e.message
                            ),
                        )
                    })?;
                }
            }
            Ok(())
        })();

        self.cwd = orig_cwd;
        self.env_overrides = orig_env;
        exec_res
    }

    fn exec_package_cmd(
        &self,
        op: PkgOp,
        target: Option<&Arg>,
        apply: bool,
        out: &mut impl Write,
    ) -> Result<()> {
        match op {
            PkgOp::Registry => {
                writeln!(
                    out,
                    "Validated Veysh Package Registry ({} packages):",
                    REGISTRY.len()
                )?;
                for entry in REGISTRY {
                    writeln!(
                        out,
                        "  {:<10}  [{:<8}]  {}  ({})",
                        entry.canonical,
                        entry.category,
                        entry.description,
                        entry.supported_backends().join(", ")
                    )?;
                }
                Ok(())
            }
            PkgOp::Info => {
                let name = self.eval_arg(target.expect("target required"))?;
                let Some(entry) = lookup_package(&name) else {
                    return Err(VeyshError::package(format!(
                        "package '{name}' is not in the validated registry"
                    )));
                };
                writeln!(out, "Package:     {}", entry.canonical)?;
                writeln!(out, "Description: {}", entry.description)?;
                writeln!(out, "Category:    {}", entry.category)?;
                if !entry.aliases.is_empty() {
                    writeln!(out, "Aliases:     {}", entry.aliases.join(", "))?;
                }
                writeln!(out, "Mappings:")?;
                writeln!(out, "  apt:     {}", entry.apt.unwrap_or("(unavailable)"))?;
                writeln!(out, "  dnf:     {}", entry.dnf.unwrap_or("(unavailable)"))?;
                writeln!(
                    out,
                    "  pacman:  {}",
                    entry.pacman.unwrap_or("(unavailable)")
                )?;
                writeln!(out, "  apk:     {}", entry.apk.unwrap_or("(unavailable)"))?;
                writeln!(out, "  brew:    {}", entry.brew.unwrap_or("(unavailable)"))?;
                writeln!(
                    out,
                    "  winget:  {}",
                    entry.winget.unwrap_or("(unavailable)")
                )?;
                Ok(())
            }
            PkgOp::Install => {
                let pkg = self.eval_arg(target.expect("package required"))?;
                let plan = install_plan(detect_backend()?, &pkg)?;
                self.run_mutating_plan(&plan, apply, out)
            }
            PkgOp::Uninstall => {
                let pkg = self.eval_arg(target.expect("package required"))?;
                let plan = uninstall_plan(detect_backend()?, &pkg)?;
                self.run_mutating_plan(&plan, apply, out)
            }
            PkgOp::Update => {
                let plan = update_plan(detect_backend()?);
                self.run_mutating_plan(&plan, apply, out)
            }
            PkgOp::Search => {
                let query = self.eval_arg(target.expect("query required"))?;
                let plan = search_plan(detect_backend()?, &query)?;
                self.exec_external_io(plan.executable, &plan.args, None, false)?;
                Ok(())
            }
            PkgOp::ListInstalled => {
                let plan = list_installed_plan(detect_backend()?);
                self.exec_external_io(plan.executable, &plan.args, None, false)?;
                Ok(())
            }
            PkgOp::Version => {
                let pkg = self.eval_arg(target.expect("package required"))?;
                if let Some(entry) = lookup_package(&pkg) {
                    if let Some((exe, args)) = entry.version_probe {
                        if executable_on_path(exe).is_some() {
                            let arg_vec: Vec<String> =
                                args.iter().map(|s| (*s).to_string()).collect();
                            if let Ok(text) = self.exec_external_io(exe, &arg_vec, None, true) {
                                let first = text.lines().next().unwrap_or("").trim();
                                if !first.is_empty() {
                                    writeln!(out, "{first}")?;
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
                let plan = version_plan(detect_backend()?, &pkg)?;
                self.exec_external_io(plan.executable, &plan.args, None, false)?;
                Ok(())
            }
        }
    }

    fn run_mutating_plan(&self, plan: &Plan, apply: bool, out: &mut impl Write) -> Result<()> {
        writeln!(
            out,
            "{}: {} {}",
            if apply { "Executing" } else { "Preview" },
            plan.executable,
            plan.args.join(" ")
        )?;
        out.flush()?;
        if apply {
            self.exec_external_io(plan.executable, &plan.args, None, false)?;
        } else if plan.requires_privilege_note {
            writeln!(
                out,
                "Add --apply to execute; administrator permissions may be needed (Veysh never elevates automatically)."
            )?;
        } else {
            writeln!(out, "Add --apply to execute.")?;
        }
        Ok(())
    }

    /// Isolated external process execution (never invokes a shell string).
    fn exec_external_io(
        &self,
        program: &str,
        args: &[String],
        stdin_bytes: Option<&[u8]>,
        capture_stdout: bool,
    ) -> Result<String> {
        let exe = self.resolve_executable(program)?;
        let mut cmd = Command::new(exe);
        cmd.args(args).current_dir(&self.cwd);
        for (k, v) in &self.env_overrides {
            match v {
                Some(val) => {
                    cmd.env(k, val);
                }
                None => {
                    cmd.env_remove(k);
                }
            }
        }
        if stdin_bytes.is_some() {
            cmd.stdin(Stdio::piped());
        }
        if capture_stdout {
            cmd.stdout(Stdio::piped());
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| VeyshError::runtime(format!("failed to start '{program}': {e}")))?;

        let mut stdout_buf = Vec::new();
        if let Some(input) = stdin_bytes {
            let child_stdin = child.stdin.take();
            let child_stdout = child.stdout.take();
            std::thread::scope(|scope| {
                let writer = scope.spawn(move || {
                    if let Some(mut si) = child_stdin {
                        let _ = si.write_all(input);
                    }
                });
                if let Some(mut so) = child_stdout {
                    let _ = so.read_to_end(&mut stdout_buf);
                }
                let _ = writer.join();
            });
        } else if let Some(mut so) = child.stdout.take() {
            so.read_to_end(&mut stdout_buf)?;
        }

        let status = child.wait()?;
        if !status.success() {
            return Err(VeyshError::runtime(format!(
                "program '{program}' exited with {status}"
            )));
        }
        Ok(String::from_utf8_lossy(&stdout_buf).into_owned())
    }

    fn exec_external_pipeline(
        &self,
        chain: &[(String, Vec<String>)],
        capture_last: bool,
    ) -> Result<Option<String>> {
        let mut children = Vec::with_capacity(chain.len());
        let mut prev_stdout: Option<Stdio> = None;

        for (idx, (program, args)) in chain.iter().enumerate() {
            let exe = self.resolve_executable(program)?;
            let mut cmd = Command::new(exe);
            cmd.args(args).current_dir(&self.cwd);
            for (k, v) in &self.env_overrides {
                match v {
                    Some(val) => {
                        cmd.env(k, val);
                    }
                    None => {
                        cmd.env_remove(k);
                    }
                }
            }
            if let Some(stdin) = prev_stdout.take() {
                cmd.stdin(stdin);
            }
            let is_last = idx + 1 == chain.len();
            if !is_last || capture_last {
                cmd.stdout(Stdio::piped());
            }
            let mut child = cmd
                .spawn()
                .map_err(|e| VeyshError::runtime(format!("failed to start '{program}': {e}")))?;
            if !is_last {
                prev_stdout = child.stdout.take().map(Stdio::from);
            }
            children.push((program.clone(), child));
        }

        let mut captured_output = None;
        if capture_last {
            if let Some((_, last_child)) = children.last_mut() {
                if let Some(mut so) = last_child.stdout.take() {
                    let mut buf = Vec::new();
                    so.read_to_end(&mut buf)?;
                    captured_output = Some(String::from_utf8_lossy(&buf).into_owned());
                }
            }
        }

        let mut first_err = None;
        for (prog, mut child) in children {
            let status = child.wait()?;
            if !status.success() && first_err.is_none() {
                first_err = Some(VeyshError::runtime(format!(
                    "program '{prog}' exited with {status}"
                )));
            }
        }
        match first_err {
            Some(e) => Err(e),
            None => Ok(captured_output),
        }
    }

    fn resolve_executable(&self, program: &str) -> Result<PathBuf> {
        let lookup = if Path::new(program).components().count() > 1 {
            self.path(program).to_string_lossy().into_owned()
        } else {
            program.to_string()
        };
        let exe = executable_on_path(&lookup).ok_or_else(|| {
            VeyshError::runtime(format!("native executable not found: {program}"))
        })?;
        Ok(env::current_dir()?.join(exe))
    }

    fn call_function(&mut self, name: &str, args: &[Expr], out: &mut impl Write) -> Result<Value> {
        if self.call_depth >= MAX_CALL_DEPTH {
            return Err(VeyshError::runtime(format!(
                "maximum function recursion depth exceeded ({MAX_CALL_DEPTH})"
            )));
        }
        let func = self.functions.get(name).cloned().ok_or_else(|| {
            let fns: Vec<&str> = self.functions.keys().map(String::as_str).collect();
            let mut err = VeyshError::runtime(format!("undefined function '{name}'"));
            if let Some(hint) = format_did_you_mean(name, &fns) {
                err = err.with_hint(hint);
            }
            err
        })?;
        if args.len() != func.params.len() {
            return Err(VeyshError::runtime(format!(
                "function '{name}' expects {} argument(s), got {}",
                func.params.len(),
                args.len()
            )));
        }
        let mut evaluated = Vec::with_capacity(args.len());
        for a in args {
            evaluated.push(self.eval_expr(a)?);
        }
        let mut frame = HashMap::new();
        for (p, v) in func.params.iter().zip(evaluated) {
            frame.insert(p.clone(), v);
        }
        self.scopes.push(frame);
        self.call_depth += 1;
        let flow = self.run_statements(&func.body, out);
        self.call_depth -= 1;
        self.scopes.pop();

        match flow? {
            Flow::Return(val) => Ok(val),
            Flow::Next => Ok(Value::Null),
            Flow::Exit => Ok(Value::Null),
            Flow::Break => Err(VeyshError::runtime("'break' used outside a loop")),
            Flow::Continue => Err(VeyshError::runtime("'continue' used outside a loop")),
        }
    }

    fn eval_arg(&self, arg: &Arg) -> Result<String> {
        match arg {
            Arg::Literal(s) => Ok(s.clone()),
            Arg::Interp(parts) => self.eval_interp(parts),
            Arg::Var(name) => self
                .get_var(name)
                .map(Value::as_arg_string)
                .ok_or_else(|| self.undefined_var_err(name)),
            Arg::Bare(name) => Ok(self
                .get_var(name)
                .map(Value::as_arg_string)
                .unwrap_or_else(|| name.clone())),
        }
    }

    fn eval_interp(&self, parts: &[StrPart]) -> Result<String> {
        let mut out = String::new();
        for part in parts {
            match part {
                StrPart::Literal(s) => out.push_str(s),
                StrPart::Var(name) => {
                    if let Some(v) = self.get_var(name) {
                        out.push_str(&v.display_text());
                    } else {
                        match name.as_str() {
                            "os" => out.push_str(env::consts::OS),
                            "arch" => out.push_str(env::consts::ARCH),
                            "location" => out.push_str(&self.cwd.display().to_string()),
                            _ => return Err(self.undefined_var_err(name)),
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    fn undefined_var_err(&self, name: &str) -> VeyshError {
        let names = self.var_names();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut err = VeyshError::runtime(format!("undefined variable '{name}'"));
        if let Some(hint) = format_did_you_mean(name, &refs) {
            err = err.with_hint(hint);
        } else {
            err = err.with_hint(format!("define it first with: set {name} to VALUE"));
        }
        err
    }

    fn eval_expr(&mut self, expr: &Expr) -> Result<Value> {
        match expr {
            Expr::Str(s) => Ok(Value::Str(s.clone())),
            Expr::InterpStr(parts) => Ok(Value::Str(self.eval_interp(parts)?)),
            Expr::Int(n) => Ok(Value::Int(*n)),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Null => Ok(Value::Null),
            Expr::Var(name) => self
                .get_var(name)
                .cloned()
                .ok_or_else(|| self.undefined_var_err(name)),
            Expr::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    out.push(self.eval_expr(it)?);
                }
                Ok(Value::List(out))
            }
            Expr::Index { target, index } => {
                let t = self.eval_expr(target)?;
                let idx = self.eval_expr(index)?.as_int()?;
                match t {
                    Value::List(items) => {
                        let actual = if idx < 0 {
                            items.len() as i64 + idx
                        } else {
                            idx
                        };
                        if actual < 0 || actual as usize >= items.len() {
                            return Err(VeyshError::runtime(format!(
                                "list index {idx} out of bounds (length {})",
                                items.len()
                            )));
                        }
                        Ok(items[actual as usize].clone())
                    }
                    Value::Str(s) => {
                        let chars: Vec<char> = s.chars().collect();
                        let actual = if idx < 0 {
                            chars.len() as i64 + idx
                        } else {
                            idx
                        };
                        if actual < 0 || actual as usize >= chars.len() {
                            return Err(VeyshError::runtime(format!(
                                "string index {idx} out of bounds (length {})",
                                chars.len()
                            )));
                        }
                        Ok(Value::Str(chars[actual as usize].to_string()))
                    }
                    other => Err(VeyshError::runtime(format!(
                        "cannot index into {} value",
                        other.type_name()
                    ))),
                }
            }
            Expr::Unary { op, expr } => {
                let v = self.eval_expr(expr)?;
                match op {
                    UnOp::Not => Ok(Value::Bool(!v.is_truthy())),
                    UnOp::Neg => {
                        let n = v.as_int()?;
                        n.checked_neg()
                            .map(Value::Int)
                            .ok_or_else(|| VeyshError::runtime("integer overflow on negation"))
                    }
                }
            }
            Expr::Binary { op, left, right } => self.eval_binary(*op, left, right),
            Expr::Range { start, end } => {
                let a = self.eval_expr(start)?.as_int()?;
                let b = self.eval_expr(end)?.as_int()?;
                let mut list = Vec::new();
                if a <= b {
                    let count = b.saturating_sub(a).saturating_add(1);
                    if count > 1_000_000 {
                        return Err(VeyshError::runtime(
                            "range exceeds maximum of 1,000,000 items",
                        ));
                    }
                    for n in a..=b {
                        list.push(Value::Int(n));
                    }
                } else {
                    let count = a.saturating_sub(b).saturating_add(1);
                    if count > 1_000_000 {
                        return Err(VeyshError::runtime(
                            "range exceeds maximum of 1,000,000 items",
                        ));
                    }
                    let mut n = a;
                    while n >= b {
                        list.push(Value::Int(n));
                        if n == i64::MIN {
                            break;
                        }
                        n -= 1;
                    }
                }
                Ok(Value::List(list))
            }
            Expr::Call { name, args } => {
                let mut sink = Vec::new();
                let val = self.call_function(name, args, &mut sink)?;
                if !sink.is_empty() {
                    let mut out = io::stdout().lock();
                    let _ = out.write_all(&sink);
                    let _ = out.flush();
                }
                Ok(val)
            }
            Expr::FilesIn {
                dir,
                suffix,
                contains,
            } => {
                let dir_raw = match dir {
                    Some(d) => self.eval_arg(d)?,
                    None => ".".into(),
                };
                let root = self.path(&dir_raw);
                let sfx = match suffix {
                    Some(s) => Some(self.eval_arg(s)?),
                    None => None,
                };
                let needle = match contains {
                    Some(c) => Some(self.eval_arg(c)?),
                    None => None,
                };
                let found = find_files(&root, sfx.as_deref(), needle.as_deref())?;
                Ok(Value::List(
                    found
                        .into_iter()
                        .map(|p| Value::Str(self.display_rel_or_abs(&dir_raw, &p)))
                        .collect(),
                ))
            }
            Expr::FoldersIn(dir) => {
                let dir_raw = match dir {
                    Some(d) => self.eval_arg(d)?,
                    None => ".".into(),
                };
                let root = self.path(&dir_raw);
                let mut entries = fs::read_dir(&root)?.collect::<io::Result<Vec<_>>>()?;
                entries.sort_by_key(|e| e.file_name());
                let mut out = Vec::new();
                for entry in entries {
                    if entry.file_type()?.is_dir() {
                        out.push(Value::Str(self.display_rel_or_abs(&dir_raw, &entry.path())));
                    }
                }
                Ok(Value::List(out))
            }
            Expr::FileExists(arg) => {
                let p = self.path(&self.eval_arg(arg)?);
                Ok(Value::Bool(p.is_file()))
            }
            Expr::FileMissing(arg) => {
                let p = self.path(&self.eval_arg(arg)?);
                Ok(Value::Bool(!p.is_file()))
            }
            Expr::FolderExists(arg) => {
                let p = self.path(&self.eval_arg(arg)?);
                Ok(Value::Bool(p.is_dir()))
            }
            Expr::FolderMissing(arg) => {
                let p = self.path(&self.eval_arg(arg)?);
                Ok(Value::Bool(!p.is_dir()))
            }
            Expr::PathExists(arg) => {
                let p = self.path(&self.eval_arg(arg)?);
                Ok(Value::Bool(p.exists()))
            }
            Expr::PathMissing(arg) => {
                let p = self.path(&self.eval_arg(arg)?);
                Ok(Value::Bool(!p.exists()))
            }
            Expr::ProgramExists(arg) => {
                let name = self.eval_arg(arg)?;
                Ok(Value::Bool(self.program_available(&name)))
            }
            Expr::ProgramMissing(arg) => {
                let name = self.eval_arg(arg)?;
                Ok(Value::Bool(!self.program_available(&name)))
            }
            Expr::ToolMeets { tool, version } => {
                let name = self.eval_arg(tool)?;
                let req = VersionReq::parse(&self.eval_arg(version)?)?;
                let spec = ToolSpec {
                    name: name.clone(),
                    package: name,
                    version_req: req,
                    optional: false,
                    probe_cmd: None,
                    probe_args: Vec::new(),
                };
                let chk = check_tool(&spec, None);
                Ok(Value::Bool(chk.state == ToolState::Ok))
            }
            Expr::EnvGet(arg) => {
                let key = self.eval_arg(arg)?;
                Ok(Value::Str(self.env_get(&key).unwrap_or_default()))
            }
            Expr::PathEval { op, args } => {
                let mut vals = Vec::with_capacity(args.len());
                for a in args {
                    vals.push(self.eval_arg(a)?);
                }
                Ok(Value::Str(eval_path_op(&self.cwd, *op, &vals)?))
            }
            Expr::Len(inner) => match self.eval_expr(inner)? {
                Value::Str(s) => Ok(Value::Int(s.chars().count() as i64)),
                Value::List(items) => Ok(Value::Int(items.len() as i64)),
                other => Err(VeyshError::runtime(format!(
                    "cannot take length of {} value",
                    other.type_name()
                ))),
            },
            Expr::TypeOf(inner) => Ok(Value::Str(self.eval_expr(inner)?.type_name().into())),
            Expr::Upper(inner) => Ok(Value::Str(
                self.eval_expr(inner)?.display_text().to_uppercase(),
            )),
            Expr::Lower(inner) => Ok(Value::Str(
                self.eval_expr(inner)?.display_text().to_lowercase(),
            )),
            Expr::Trim(inner) => Ok(Value::Str(
                self.eval_expr(inner)?.display_text().trim().into(),
            )),
            Expr::Split { text, delim } => {
                let t = self.eval_expr(text)?.display_text();
                let d = self.eval_expr(delim)?.display_text();
                if d.is_empty() {
                    return Ok(Value::List(
                        t.chars().map(|c| Value::Str(c.to_string())).collect(),
                    ));
                }
                Ok(Value::List(
                    t.split(&d).map(|s| Value::Str(s.to_string())).collect(),
                ))
            }
            Expr::Join { list, delim } => {
                let items = match self.eval_expr(list)? {
                    Value::List(l) => l,
                    other => {
                        return Err(VeyshError::runtime(format!(
                            "'join' expects a list, got {}",
                            other.type_name()
                        )));
                    }
                };
                let d = self.eval_expr(delim)?.display_text();
                Ok(Value::Str(
                    items
                        .iter()
                        .map(Value::display_text)
                        .collect::<Vec<_>>()
                        .join(&d),
                ))
            }
            Expr::OsName => Ok(Value::Str(env::consts::OS.into())),
            Expr::ArchName => Ok(Value::Str(env::consts::ARCH.into())),
            Expr::Cwd => Ok(Value::Str(self.cwd.display().to_string())),
            Expr::Capture(stmt) => {
                let mut buf = Vec::new();
                let prev = self.capture_external;
                self.capture_external = true;
                let res = self.exec_stmt(stmt, &mut buf);
                self.capture_external = prev;
                let _ = res?;
                let text = String::from_utf8_lossy(&buf)
                    .trim_end_matches(['\r', '\n'])
                    .to_string();
                Ok(Value::Str(text))
            }
        }
    }

    fn eval_binary(&mut self, op: BinOp, left: &Expr, right: &Expr) -> Result<Value> {
        // Short-circuit logical ops.
        if op == BinOp::And {
            let lv = self.eval_expr(left)?;
            if !lv.is_truthy() {
                return Ok(Value::Bool(false));
            }
            return Ok(Value::Bool(self.eval_expr(right)?.is_truthy()));
        }
        if op == BinOp::Or {
            let lv = self.eval_expr(left)?;
            if lv.is_truthy() {
                return Ok(Value::Bool(true));
            }
            return Ok(Value::Bool(self.eval_expr(right)?.is_truthy()));
        }

        let lv = self.eval_expr(left)?;
        let rv = self.eval_expr(right)?;
        match op {
            BinOp::Add => match (lv, rv) {
                (Value::Int(a), Value::Int(b)) => a
                    .checked_add(b)
                    .map(Value::Int)
                    .ok_or_else(|| VeyshError::runtime("integer overflow on addition")),
                (Value::List(mut a), Value::List(b)) => {
                    a.extend(b);
                    Ok(Value::List(a))
                }
                (a, b) => Ok(Value::Str(format!(
                    "{}{}",
                    a.display_text(),
                    b.display_text()
                ))),
            },
            BinOp::Sub => lv
                .as_int()?
                .checked_sub(rv.as_int()?)
                .map(Value::Int)
                .ok_or_else(|| VeyshError::runtime("integer overflow on subtraction")),
            BinOp::Mul => lv
                .as_int()?
                .checked_mul(rv.as_int()?)
                .map(Value::Int)
                .ok_or_else(|| VeyshError::runtime("integer overflow on multiplication")),
            BinOp::Div => {
                let d = rv.as_int()?;
                if d == 0 {
                    return Err(VeyshError::runtime("division by zero"));
                }
                lv.as_int()?
                    .checked_div(d)
                    .map(Value::Int)
                    .ok_or_else(|| VeyshError::runtime("integer overflow on division"))
            }
            BinOp::Rem => {
                let d = rv.as_int()?;
                if d == 0 {
                    return Err(VeyshError::runtime("modulo by zero"));
                }
                lv.as_int()?
                    .checked_rem(d)
                    .map(Value::Int)
                    .ok_or_else(|| VeyshError::runtime("integer overflow on modulo"))
            }
            BinOp::Eq => Ok(Value::Bool(lv == rv)),
            BinOp::NotEq => Ok(Value::Bool(lv != rv)),
            BinOp::Lt => Ok(Value::Bool(compare_values(&lv, &rv)? < 0)),
            BinOp::LtEq => Ok(Value::Bool(compare_values(&lv, &rv)? <= 0)),
            BinOp::Gt => Ok(Value::Bool(compare_values(&lv, &rv)? > 0)),
            BinOp::GtEq => Ok(Value::Bool(compare_values(&lv, &rv)? >= 0)),
            BinOp::Contains => match lv {
                Value::List(items) => Ok(Value::Bool(items.contains(&rv))),
                other => Ok(Value::Bool(
                    other.display_text().contains(&rv.display_text()),
                )),
            },
            BinOp::StartsWith => Ok(Value::Bool(
                lv.display_text().starts_with(&rv.display_text()),
            )),
            BinOp::EndsWith => Ok(Value::Bool(lv.display_text().ends_with(&rv.display_text()))),
            BinOp::And | BinOp::Or => unreachable!(),
        }
    }

    fn program_available(&self, name: &str) -> bool {
        if executable_on_path(name).is_some() {
            return true;
        }
        if let Some(entry) = lookup_package(name) {
            if let Some((exe, _)) = entry.version_probe {
                if executable_on_path(exe).is_some() {
                    return true;
                }
            }
            if executable_on_path(entry.canonical).is_some() {
                return true;
            }
        }
        false
    }

    fn display_rel_or_abs(&self, requested_root: &str, full_path: &Path) -> String {
        if requested_root == "." {
            if let Ok(rel) = full_path.strip_prefix(&self.cwd) {
                return rel.display().to_string();
            }
        }
        full_path.display().to_string()
    }
}

fn compare_values(a: &Value, b: &Value) -> Result<i8> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => Ok(x.cmp(y) as i8),
        (Value::Str(x), Value::Str(y)) => Ok(x.cmp(y) as i8),
        _ => Err(VeyshError::runtime(format!(
            "cannot compare {} and {}",
            a.type_name(),
            b.type_name()
        ))),
    }
}

fn stream_lines(stream: StreamData) -> Vec<String> {
    match stream {
        StreamData::None => Vec::new(),
        StreamData::Text(t) => t.lines().map(str::to_string).collect(),
    }
}
