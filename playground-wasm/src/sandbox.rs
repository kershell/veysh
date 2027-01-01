#![forbid(unsafe_code)]

use crate::ast::{
    Arg, BannerAction, BinOp, Cmd, CountMode, Expr, FilterMode, PathOp, PkgOp, Program, Stmt,
    StmtKind, UnOp,
};
use crate::crypto::sha256_hex;
use crate::error::{Result, VeyshError};
use crate::help::{contextual_help, HELP};
use crate::lexer::StrPart;
use crate::parser::parse_program;
use crate::toml_lite::parse_toml;
use crate::value::Value;
use crate::vfs::{file_name, json_str, normalize_any, parent_dir, Vfs, MAX_VFS_BYTES};
use std::collections::{BTreeMap, HashSet};

pub const MAX_CALL_DEPTH: usize = 32;
pub const MAX_LOOP_STEPS: usize = 50_000;
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024;
pub const SANDBOX_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
struct UserFn {
    params: Vec<String>,
    body: Vec<Stmt>,
}

enum Flow {
    Next,
    Break,
    Continue,
    Return(Value),
    Exit,
}

#[derive(Debug, Clone)]
pub struct EvalResponse {
    pub ok: bool,
    pub output: String,
    pub error: String,
    pub cwd: String,
}

impl EvalResponse {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"ok\":{},\"output\":{},\"error\":{},\"cwd\":{}}}",
            self.ok,
            json_str(&self.output),
            json_str(&self.error),
            json_str(&self.cwd)
        )
    }
}

pub struct PlaygroundSession {
    pub vfs: Vfs,
    vars: BTreeMap<String, Value>,
    scopes: Vec<BTreeMap<String, Value>>,
    env: BTreeMap<String, String>,
    functions: BTreeMap<String, UserFn>,
    history: Vec<String>,
    active_loads: HashSet<String>,
    loop_steps: usize,
    call_depth: usize,
}

impl Default for PlaygroundSession {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaygroundSession {
    pub fn new() -> Self {
        let mut env = BTreeMap::new();
        env.insert("HOME".into(), "/project".into());
        env.insert("VEYSH_SANDBOX".into(), "wasm".into());
        env.insert("TERM".into(), "xterm-256color".into());
        Self {
            vfs: Vfs::starter(),
            vars: BTreeMap::new(),
            scopes: Vec::new(),
            env,
            functions: BTreeMap::new(),
            history: Vec::new(),
            active_loads: HashSet::new(),
            loop_steps: 0,
            call_depth: 0,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn check_syntax(&self, src: &str) -> EvalResponse {
        match parse_program(src) {
            Ok(prog) => EvalResponse {
                ok: true,
                output: format!("OK: {} top-level statement(s)\n", prog.statements.len()),
                error: String::new(),
                cwd: self.vfs.cwd().to_string(),
            },
            Err(e) => EvalResponse {
                ok: false,
                output: String::new(),
                error: e.to_string(),
                cwd: self.vfs.cwd().to_string(),
            },
        }
    }

    pub fn eval(&mut self, src: &str) -> EvalResponse {
        let trimmed = src.trim();
        if !trimmed.is_empty() && !trimmed.contains('\n') {
            self.history.push(trimmed.to_string());
            if self.history.len() > 200 {
                let drop_n = self.history.len() - 200;
                self.history.drain(..drop_n);
            }
        }
        let prog = match parse_program(src) {
            Ok(p) => p,
            Err(e) => {
                return EvalResponse {
                    ok: false,
                    output: String::new(),
                    error: e.to_string(),
                    cwd: self.vfs.cwd().to_string(),
                };
            }
        };
        self.loop_steps = 0;
        let mut out = String::new();
        match self.run_program(&prog, &mut out) {
            Ok(_) => EvalResponse {
                ok: true,
                output: out,
                error: String::new(),
                cwd: self.vfs.cwd().to_string(),
            },
            Err(e) => EvalResponse {
                ok: false,
                output: out,
                error: e.to_string(),
                cwd: self.vfs.cwd().to_string(),
            },
        }
    }

    fn emit(&self, out: &mut String, text: &str) -> Result<()> {
        if out.len() + text.len() > MAX_OUTPUT_BYTES {
            return Err(VeyshError::runtime(
                "output limit reached (64 KiB max in browser sandbox)",
            ));
        }
        out.push_str(text);
        Ok(())
    }

    fn emitln(&self, out: &mut String, text: &str) -> Result<()> {
        self.emit(out, text)?;
        self.emit(out, "\n")
    }

    fn tick_loop(&mut self) -> Result<()> {
        self.loop_steps += 1;
        if self.loop_steps > MAX_LOOP_STEPS {
            return Err(VeyshError::runtime(format!(
                "loop iteration limit exceeded ({MAX_LOOP_STEPS} max in browser sandbox)"
            )));
        }
        Ok(())
    }

    fn get_var(&self, name: &str) -> Option<Value> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(name) {
                return Some(v.clone());
            }
        }
        self.vars.get(name).cloned()
    }

    fn set_var(&mut self, name: String, value: Value) {
        if let Some(scope) = self.scopes.last_mut() {
            if scope.contains_key(&name) || !self.vars.contains_key(&name) {
                scope.insert(name, value);
                return;
            }
        }
        self.vars.insert(name, value);
    }

    fn run_program(&mut self, prog: &Program, out: &mut String) -> Result<Flow> {
        self.run_stmts(&prog.statements, out)
    }

    fn run_stmts(&mut self, stmts: &[Stmt], out: &mut String) -> Result<Flow> {
        for s in stmts {
            match self.run_stmt(s, out)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    fn run_stmt(&mut self, stmt: &Stmt, out: &mut String) -> Result<Flow> {
        match &stmt.kind {
            StmtKind::Empty => Ok(Flow::Next),
            StmtKind::Set { name, value } => {
                let val = self.eval_expr(value)?;
                self.set_var(name.clone(), val);
                Ok(Flow::Next)
            }
            StmtKind::AppendList { name, value } => {
                let item = self.eval_expr(value)?;
                let mut list = match self.get_var(name) {
                    Some(Value::List(l)) => l,
                    Some(other) => {
                        return Err(VeyshError::runtime(format!(
                            "cannot append to {} variable '{name}'; expected list",
                            other.type_name()
                        ))
                        .at(stmt.line, stmt.col));
                    }
                    None => Vec::new(),
                };
                list.push(item);
                self.set_var(name.clone(), Value::List(list));
                Ok(Flow::Next)
            }
            StmtKind::If {
                condition,
                then_body,
                else_ifs,
                else_body,
            } => {
                if self.eval_expr(condition)?.is_truthy() {
                    return self.run_stmts(then_body, out);
                }
                for (cond, body) in else_ifs {
                    if self.eval_expr(cond)?.is_truthy() {
                        return self.run_stmts(body, out);
                    }
                }
                if !else_body.is_empty() {
                    return self.run_stmts(else_body, out);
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
                            "cannot iterate over {} value",
                            other.type_name()
                        )));
                    }
                };
                for item in items {
                    self.tick_loop()?;
                    self.set_var(var.clone(), item);
                    match self.run_stmts(body, out)? {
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
                    self.tick_loop()?;
                    match self.run_stmts(body, out)? {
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
                let _ = self.call_fn(name, args, out)?;
                Ok(Flow::Next)
            }
            StmtKind::Say(args) => {
                let mut parts = Vec::with_capacity(args.len());
                for a in args {
                    parts.push(self.eval_arg(a)?);
                }
                self.emitln(out, &parts.join(" "))?;
                Ok(Flow::Next)
            }
            StmtKind::Print(exprs) => {
                let mut parts = Vec::with_capacity(exprs.len());
                for e in exprs {
                    parts.push(self.eval_expr(e)?.display_text());
                }
                self.emitln(out, &parts.join(" "))?;
                Ok(Flow::Next)
            }
            StmtKind::Load(arg) => {
                let path = self.eval_arg(arg)?;
                let abs = self.vfs.resolve(&path);
                if self.active_loads.contains(&abs) {
                    return Err(VeyshError::runtime(format!(
                        "circular load detected: {abs}"
                    )));
                }
                let src = self.vfs.read_file(&abs)?.to_string();
                let prog = parse_program(&src)?;
                self.active_loads.insert(abs.clone());
                let res = self.run_program(&prog, out);
                self.active_loads.remove(&abs);
                match res? {
                    Flow::Exit => Ok(Flow::Exit),
                    _ => Ok(Flow::Next),
                }
            }
            StmtKind::Pipeline(stages) => {
                let text = self.run_pipeline(stages)?;
                if !text.is_empty() {
                    self.emit(out, &text)?;
                    if !text.ends_with('\n') {
                        self.emit(out, "\n")?;
                    }
                }
                Ok(Flow::Next)
            }
            StmtKind::Command(cmd) => {
                let (flow, text) = self.run_cmd(cmd, None)?;
                if !text.is_empty() {
                    self.emit(out, &text)?;
                    if !text.ends_with('\n') {
                        self.emit(out, "\n")?;
                    }
                }
                Ok(flow)
            }
        }
    }

    fn call_fn(&mut self, name: &str, args: &[Expr], out: &mut String) -> Result<Value> {
        let Some(def) = self.functions.get(name).cloned() else {
            return Err(VeyshError::runtime(format!("unknown function '{name}'")));
        };
        if args.len() != def.params.len() {
            return Err(VeyshError::runtime(format!(
                "function '{name}' expects {} argument(s), got {}",
                def.params.len(),
                args.len()
            )));
        }
        if self.call_depth >= MAX_CALL_DEPTH {
            return Err(VeyshError::runtime(format!(
                "maximum recursion depth ({MAX_CALL_DEPTH}) exceeded"
            )));
        }
        let mut frame = BTreeMap::new();
        for (p, a) in def.params.iter().zip(args.iter()) {
            frame.insert(p.clone(), self.eval_expr(a)?);
        }
        self.scopes.push(frame);
        self.call_depth += 1;
        let res = self.run_stmts(&def.body, out);
        self.call_depth -= 1;
        self.scopes.pop();
        match res? {
            Flow::Return(v) => Ok(v),
            _ => Ok(Value::Null),
        }
    }

    fn eval_arg(&self, arg: &Arg) -> Result<String> {
        match arg {
            Arg::Literal(s) => Ok(s.clone()),
            Arg::Interp(parts) => Ok(self.eval_interp(parts)),
            Arg::Var(name) => self.get_var(name).map(|v| v.display_text()).ok_or_else(|| {
                VeyshError::runtime(format!("undefined variable '{name}'"))
                    .with_hint(format!("define it first with: set {name} to VALUE"))
            }),
            Arg::Bare(word) => Ok(self
                .get_var(word)
                .map_or_else(|| word.clone(), |v| v.display_text())),
        }
    }

    fn eval_interp(&self, parts: &[StrPart]) -> String {
        let mut out = String::new();
        for part in parts {
            match part {
                StrPart::Literal(s) => out.push_str(s),
                StrPart::Var(name) => {
                    if let Some(val) = self.get_var(name) {
                        out.push_str(&val.display_text());
                    } else {
                        match name.as_str() {
                            "os" => out.push_str("wasm"),
                            "arch" => out.push_str("browser"),
                            "location" => out.push_str(self.vfs.cwd()),
                            _ => {}
                        }
                    }
                }
            }
        }
        out
    }

    fn eval_expr(&mut self, expr: &Expr) -> Result<Value> {
        Ok(match expr {
            Expr::Str(s) => Value::Str(s.clone()),
            Expr::InterpStr(parts) => Value::Str(self.eval_interp(parts)),
            Expr::Int(n) => Value::Int(*n),
            Expr::Bool(b) => Value::Bool(*b),
            Expr::Null => Value::Null,
            Expr::Var(name) => self.get_var(name).ok_or_else(|| {
                VeyshError::runtime(format!("undefined variable '{name}'"))
                    .with_hint(format!("define it first with: set {name} to VALUE"))
            })?,
            Expr::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.eval_expr(item)?);
                }
                Value::List(out)
            }
            Expr::Index { target, index } => {
                let t = self.eval_expr(target)?;
                let idx = self.eval_expr(index)?.as_int()?;
                match t {
                    Value::List(list) => {
                        let resolved = resolve_index(idx, list.len())?;
                        list[resolved].clone()
                    }
                    Value::Str(s) => {
                        let chars: Vec<char> = s.chars().collect();
                        let resolved = resolve_index(idx, chars.len())?;
                        Value::Str(chars[resolved].to_string())
                    }
                    other => {
                        return Err(VeyshError::runtime(format!(
                            "cannot index {} value",
                            other.type_name()
                        )));
                    }
                }
            }
            Expr::Unary { op, expr } => {
                let v = self.eval_expr(expr)?;
                match op {
                    UnOp::Not => Value::Bool(!v.is_truthy()),
                    UnOp::Neg => Value::Int(
                        v.as_int()?
                            .checked_neg()
                            .ok_or_else(|| VeyshError::runtime("integer overflow"))?,
                    ),
                }
            }
            Expr::Binary { op, left, right } => self.eval_binary(*op, left, right)?,
            Expr::Range { start, end } => {
                let a = self.eval_expr(start)?.as_int()?;
                let b = self.eval_expr(end)?.as_int()?;
                let mut out = Vec::new();
                if a <= b {
                    let count = (b - a).saturating_add(1);
                    if count > MAX_LOOP_STEPS as i64 {
                        return Err(VeyshError::runtime("range exceeds browser sandbox limit"));
                    }
                    for n in a..=b {
                        out.push(Value::Int(n));
                    }
                } else {
                    let count = (a - b).saturating_add(1);
                    if count > MAX_LOOP_STEPS as i64 {
                        return Err(VeyshError::runtime("range exceeds browser sandbox limit"));
                    }
                    for n in (b..=a).rev() {
                        out.push(Value::Int(n));
                    }
                }
                Value::List(out)
            }
            Expr::Call { name, args } => {
                let mut scratch = String::new();
                self.call_fn(name, args, &mut scratch)?
            }
            Expr::FilesIn {
                dir,
                suffix,
                contains,
            } => {
                let d = match dir {
                    Some(a) => self.eval_arg(a)?,
                    None => ".".into(),
                };
                let sfx = match suffix {
                    Some(a) => Some(self.eval_arg(a)?),
                    None => None,
                };
                let sub = match contains {
                    Some(a) => Some(self.eval_arg(a)?),
                    None => None,
                };
                let list = self.vfs.find_files(&d, sfx.as_deref(), sub.as_deref())?;
                Value::List(list.into_iter().map(Value::Str).collect())
            }
            Expr::FoldersIn(dir) => {
                let d = match dir {
                    Some(a) => self.eval_arg(a)?,
                    None => ".".into(),
                };
                let list = self
                    .vfs
                    .list_dir(&d, false)?
                    .into_iter()
                    .filter(|(_, is_d, _)| *is_d)
                    .map(|(n, _, _)| Value::Str(n))
                    .collect();
                Value::List(list)
            }
            Expr::FileExists(a) => Value::Bool(self.vfs.is_file(&self.eval_arg(a)?)),
            Expr::FileMissing(a) => Value::Bool(!self.vfs.is_file(&self.eval_arg(a)?)),
            Expr::FolderExists(a) => Value::Bool(self.vfs.is_dir(&self.eval_arg(a)?)),
            Expr::FolderMissing(a) => Value::Bool(!self.vfs.is_dir(&self.eval_arg(a)?)),
            Expr::PathExists(a) => Value::Bool(self.vfs.exists(&self.eval_arg(a)?)),
            Expr::PathMissing(a) => Value::Bool(!self.vfs.exists(&self.eval_arg(a)?)),
            Expr::ProgramExists(a) => {
                let name = self.eval_arg(a)?;
                Value::Bool(name == "veysh")
            }
            Expr::ProgramMissing(a) => {
                let name = self.eval_arg(a)?;
                Value::Bool(name != "veysh")
            }
            Expr::ToolMeets { tool, .. } => {
                let name = self.eval_arg(tool)?;
                Value::Bool(name == "veysh")
            }
            Expr::EnvGet(a) => {
                let name = self.eval_arg(a)?;
                self.env.get(&name).cloned().map_or(Value::Null, Value::Str)
            }
            Expr::PathEval { op, args } => Value::Str(self.eval_path_op(*op, args)?),
            Expr::Len(e) => match self.eval_expr(e)? {
                Value::Str(s) => Value::Int(s.chars().count() as i64),
                Value::List(l) => Value::Int(l.len() as i64),
                other => {
                    return Err(VeyshError::runtime(format!(
                        "length of expects string or list, got {}",
                        other.type_name()
                    )));
                }
            },
            Expr::TypeOf(e) => Value::Str(self.eval_expr(e)?.type_name().into()),
            Expr::Upper(e) => Value::Str(self.eval_expr(e)?.display_text().to_uppercase()),
            Expr::Lower(e) => Value::Str(self.eval_expr(e)?.display_text().to_lowercase()),
            Expr::Trim(e) => Value::Str(self.eval_expr(e)?.display_text().trim().to_string()),
            Expr::Split { text, delim } => {
                let t = self.eval_expr(text)?.display_text();
                let d = self.eval_expr(delim)?.display_text();
                Value::List(t.split(&d).map(|s| Value::Str(s.to_string())).collect())
            }
            Expr::Join { list, delim } => {
                let l = self.eval_expr(list)?;
                let d = self.eval_expr(delim)?.display_text();
                match l {
                    Value::List(items) => {
                        let s: Vec<String> = items.into_iter().map(|i| i.display_text()).collect();
                        Value::Str(s.join(&d))
                    }
                    other => Value::Str(other.display_text()),
                }
            }
            Expr::OsName => Value::Str("wasm".into()),
            Expr::ArchName => Value::Str("browser".into()),
            Expr::Cwd => Value::Str(self.vfs.cwd().into()),
            Expr::Capture(stmt) => {
                let mut buf = String::new();
                let _ = self.run_stmt(stmt, &mut buf)?;
                Value::Str(buf.trim_end_matches('\n').to_string())
            }
        })
    }

    fn eval_binary(&mut self, op: BinOp, left: &Expr, right: &Expr) -> Result<Value> {
        match op {
            BinOp::And => {
                let l = self.eval_expr(left)?;
                if !l.is_truthy() {
                    return Ok(Value::Bool(false));
                }
                return Ok(Value::Bool(self.eval_expr(right)?.is_truthy()));
            }
            BinOp::Or => {
                let l = self.eval_expr(left)?;
                if l.is_truthy() {
                    return Ok(Value::Bool(true));
                }
                return Ok(Value::Bool(self.eval_expr(right)?.is_truthy()));
            }
            _ => {}
        }
        let l = self.eval_expr(left)?;
        let r = self.eval_expr(right)?;
        Ok(match op {
            BinOp::Add => match (l, r) {
                (Value::Int(a), Value::Int(b)) => Value::Int(
                    a.checked_add(b)
                        .ok_or_else(|| VeyshError::runtime("integer overflow"))?,
                ),
                (Value::List(mut a), Value::List(b)) => {
                    a.extend(b);
                    Value::List(a)
                }
                (a, b) => Value::Str(format!("{}{}", a.display_text(), b.display_text())),
            },
            BinOp::Sub => Value::Int(
                l.as_int()?
                    .checked_sub(r.as_int()?)
                    .ok_or_else(|| VeyshError::runtime("integer overflow"))?,
            ),
            BinOp::Mul => Value::Int(
                l.as_int()?
                    .checked_mul(r.as_int()?)
                    .ok_or_else(|| VeyshError::runtime("integer overflow"))?,
            ),
            BinOp::Div => {
                let b = r.as_int()?;
                if b == 0 {
                    return Err(VeyshError::runtime("division by zero"));
                }
                Value::Int(
                    l.as_int()?
                        .checked_div(b)
                        .ok_or_else(|| VeyshError::runtime("integer overflow"))?,
                )
            }
            BinOp::Rem => {
                let b = r.as_int()?;
                if b == 0 {
                    return Err(VeyshError::runtime("modulo by zero"));
                }
                Value::Int(l.as_int()? % b)
            }
            BinOp::Eq => Value::Bool(l == r),
            BinOp::NotEq => Value::Bool(l != r),
            BinOp::Lt => Value::Bool(l.as_int()? < r.as_int()?),
            BinOp::LtEq => Value::Bool(l.as_int()? <= r.as_int()?),
            BinOp::Gt => Value::Bool(l.as_int()? > r.as_int()?),
            BinOp::GtEq => Value::Bool(l.as_int()? >= r.as_int()?),
            BinOp::Contains => match l {
                Value::Str(s) => Value::Bool(s.contains(&r.display_text())),
                Value::List(items) => Value::Bool(items.contains(&r)),
                _ => Value::Bool(false),
            },
            BinOp::StartsWith => Value::Bool(l.display_text().starts_with(&r.display_text())),
            BinOp::EndsWith => Value::Bool(l.display_text().ends_with(&r.display_text())),
            BinOp::And | BinOp::Or => unreachable!(),
        })
    }

    fn eval_path_op(&self, op: PathOp, args: &[Arg]) -> Result<String> {
        let vals: Vec<String> = args
            .iter()
            .map(|a| self.eval_arg(a))
            .collect::<Result<_>>()?;
        let first = vals.first().map(String::as_str).unwrap_or("");
        Ok(match op {
            PathOp::Join => normalize_any(&vals.join("/")),
            PathOp::Parent => parent_dir(first),
            PathOp::Name => file_name(first).to_string(),
            PathOp::Stem => {
                let n = file_name(first);
                match n.rsplit_once('.') {
                    Some((s, _)) if !s.is_empty() => s.to_string(),
                    _ => n.to_string(),
                }
            }
            PathOp::Ext => {
                let n = file_name(first);
                match n.rsplit_once('.') {
                    Some((s, e)) if !s.is_empty() => e.to_string(),
                    _ => String::new(),
                }
            }
            PathOp::Normalize => normalize_any(first),
            PathOp::Abs => self.vfs.resolve(first),
            PathOp::Exists => self.vfs.exists(first).to_string(),
        })
    }

    fn run_pipeline(&mut self, stages: &[Stmt]) -> Result<String> {
        let mut data: Option<String> = None;
        for stage in stages {
            let chunk = match &stage.kind {
                StmtKind::Command(cmd) => self.run_cmd(cmd, data.as_deref())?.1,
                StmtKind::Print(exprs) => exprs
                    .iter()
                    .map(|e| self.eval_expr(e).map(|v| v.display_text()))
                    .collect::<Result<Vec<_>>>()?
                    .join(" "),
                StmtKind::Say(args) => args
                    .iter()
                    .map(|a| self.eval_arg(a))
                    .collect::<Result<Vec<_>>>()?
                    .join(" "),
                _ => {
                    let mut buf = String::new();
                    let _ = self.run_stmt(stage, &mut buf)?;
                    buf
                }
            };
            data = Some(chunk);
        }
        Ok(data.unwrap_or_default())
    }

    fn run_cmd(&mut self, cmd: &Cmd, input: Option<&str>) -> Result<(Flow, String)> {
        let out = match cmd {
            Cmd::Exit => return Ok((Flow::Exit, "Use Reset FS to restart the browser session.".into())),
            Cmd::Help(topic) => match topic {
                Some(t) => contextual_help(t),
                None => HELP.to_string(),
            },
            Cmd::Version => format!("veysh {SANDBOX_VERSION} (wasm/browser sandbox)"),
            Cmd::Pwd => self.vfs.cwd().to_string(),
            Cmd::Cd(arg) => {
                let p = self.eval_arg(arg)?;
                self.vfs.set_cwd(&p)?;
                String::new()
            }
            Cmd::List { path, hidden, long } => {
                let p = self.eval_arg(path)?;
                let entries = self.vfs.list_dir(&p, *hidden)?;
                let mut lines = Vec::with_capacity(entries.len());
                for (name, is_d, sz) in entries {
                    if *long {
                        let kind = if is_d { "d" } else { "-" };
                        lines.push(format!("{kind}  {sz:>7} B  {name}{}", if is_d { "/" } else { "" }));
                    } else {
                        lines.push(format!("{name}{}", if is_d { "/" } else { "" }));
                    }
                }
                lines.join("\n")
            }
            Cmd::Mkdir(arg) => {
                let p = self.vfs.mkdir(&self.eval_arg(arg)?)?;
                format!("Created folder {p}")
            }
            Cmd::CreateFile { path, content } => {
                let p = self.eval_arg(path)?;
                let body = match content {
                    Some(c) => format!("{}\n", self.eval_arg(c)?),
                    None => String::new(),
                };
                let full = self.vfs.write_file(&p, &body, false)?;
                format!("Created {full}")
            }
            Cmd::WriteFile {
                path,
                content,
                append,
                apply,
            } => {
                let p = self.eval_arg(path)?;
                let val = self.eval_expr(content)?.display_text();
                if *append {
                    let full = self.vfs.append_line(&p, &val)?;
                    format!("Appended to {full}")
                } else {
                    let full = self.vfs.write_file(&p, &format!("{val}\n"), *apply)?;
                    format!("Wrote {full}")
                }
            }
            Cmd::Read(arg) => self.vfs.read_file(&self.eval_arg(arg)?)?.to_string(),
            Cmd::Copy { from, to } => {
                let f = self.eval_arg(from)?;
                let t = self.eval_arg(to)?;
                let full = self.vfs.copy_file(&f, &t)?;
                format!("Copied to {full}")
            }
            Cmd::Move { from, to } => {
                let f = self.eval_arg(from)?;
                let t = self.eval_arg(to)?;
                let full = self.vfs.move_path(&f, &t)?;
                format!("Moved to {full}")
            }
            Cmd::Rename { from, to } => {
                let f = self.eval_arg(from)?;
                let t = self.eval_arg(to)?;
                let full = self.vfs.rename_in_place(&f, &t)?;
                format!("Renamed to {full}")
            }
            Cmd::Remove { path, apply } => {
                let p = self.eval_arg(path)?;
                let full = self.vfs.resolve(&p);
                let sz = self.vfs.read_file(&full)?.len();
                if !*apply {
                    format!("Preview: remove {full} ({sz} bytes); add --apply to execute")
                } else {
                    self.vfs.remove_file(&full)?;
                    format!("Removed {full}")
                }
            }
            Cmd::Find {
                path,
                suffix,
                contains,
            } => {
                let p = self.eval_arg(path)?;
                let sfx = match suffix {
                    Some(a) => Some(self.eval_arg(a)?),
                    None => None,
                };
                let sub = match contains {
                    Some(a) => Some(self.eval_arg(a)?),
                    None => None,
                };
                self.vfs
                    .find_files(&p, sfx.as_deref(), sub.as_deref())?
                    .join("\n")
            }
            Cmd::Search {
                pattern,
                path,
                ignore_case,
            } => {
                let pat = self.eval_arg(pattern)?;
                let needle = if *ignore_case {
                    pat.to_lowercase()
                } else {
                    pat.clone()
                };
                let mut hits = Vec::new();
                if let (None, Some(inp)) = (path, input) {
                    for line in inp.lines() {
                        let hay = if *ignore_case {
                            line.to_lowercase()
                        } else {
                            line.to_string()
                        };
                        if hay.contains(&needle) {
                            hits.push(line.to_string());
                        }
                    }
                } else {
                    let target = match path {
                        Some(a) => self.eval_arg(a)?,
                        None => ".".into(),
                    };
                    let abs = self.vfs.resolve(&target);
                    let candidates: Vec<String> = if self.vfs.is_file(&abs) {
                        vec![abs]
                    } else {
                        let prefix = if abs == "/" {
                            "/".into()
                        } else {
                            format!("{abs}/")
                        };
                        self.vfs
                            .all_files()
                            .keys()
                            .filter(|k| k.starts_with(&prefix))
                            .cloned()
                            .collect()
                    };
                    for f in candidates {
                        if let Ok(body) = self.vfs.read_file(&f) {
                            for (idx, line) in body.lines().enumerate() {
                                let hay = if *ignore_case {
                                    line.to_lowercase()
                                } else {
                                    line.to_string()
                                };
                                if hay.contains(&needle) {
                                    hits.push(format!("{f}:{}: {line}", idx + 1));
                                }
                            }
                        }
                    }
                }
                hits.join("\n")
            }
            Cmd::Replace {
                old,
                new,
                path,
                apply,
            } => {
                let o = self.eval_arg(old)?;
                let n = self.eval_arg(new)?;
                if o.is_empty() {
                    return Err(VeyshError::runtime("replace pattern cannot be empty"));
                }
                if let (None, Some(inp)) = (path, input) {
                    inp.replace(&o, &n)
                } else {
                    let target = path
                        .as_ref()
                        .ok_or_else(|| VeyshError::syntax("specify 'in FILE' for replace"))?;
                    let full = self.vfs.resolve(&self.eval_arg(target)?);
                    let body = self.vfs.read_file(&full)?.to_string();
                    let count = body.matches(&o).count();
                    if !*apply {
                        let mut preview = vec![format!(
                            "Preview: {count} occurrence(s) in {full} (add --apply to write)"
                        )];
                        for (i, line) in body.lines().enumerate() {
                            if line.contains(&o) && preview.len() <= 6 {
                                preview.push(format!("  line {}: {line}", i + 1));
                                preview.push(format!("       -> {}", line.replace(&o, &n)));
                            }
                        }
                        preview.join("\n")
                    } else {
                        let updated = body.replace(&o, &n);
                        self.vfs.write_file(&full, &updated, true)?;
                        format!("Replaced {count} occurrence(s) in {full}")
                    }
                }
            }
            Cmd::HashFile(arg) => {
                let p = self.eval_arg(arg)?;
                let body = self.vfs.read_file(&p)?;
                let hex = sha256_hex(body.as_bytes());
                format!("{hex}  {p}")
            }
            Cmd::PathInspect { op, args } => self.eval_path_op(*op, args)?,
            Cmd::EnvList => self
                .env
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("\n"),
            Cmd::EnvGet(arg) => {
                let k = self.eval_arg(arg)?;
                self.env.get(&k).cloned().unwrap_or_default()
            }
            Cmd::EnvSet { name, value } => {
                let k = self.eval_arg(name)?;
                let v = self.eval_expr(value)?.display_text();
                self.env.insert(k.clone(), v.clone());
                format!("Set env {k}={v}")
            }
            Cmd::EnvUnset(arg) => {
                let k = self.eval_arg(arg)?;
                self.env.remove(&k);
                format!("Unset env {k}")
            }
            Cmd::History { limit, clear } => {
                if *clear {
                    self.history.clear();
                    "History cleared.".into()
                } else {
                    let take = limit.unwrap_or(self.history.len());
                    let start = self.history.len().saturating_sub(take);
                    self.history[start..]
                        .iter()
                        .enumerate()
                        .map(|(i, h)| format!("{:>3}  {h}", start + i + 1))
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            }
            Cmd::ListVars => {
                if self.vars.is_empty() {
                    "(no variables bound)".into()
                } else {
                    self.vars
                        .iter()
                        .map(|(k, v)| format!("{k} ({}) = {}", v.type_name(), v.display_text()))
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            }
            Cmd::ListFns => {
                if self.functions.is_empty() {
                    "(no functions defined)".into()
                } else {
                    self.functions
                        .iter()
                        .map(|(k, f)| format!("fn {k}({})", f.params.join(", ")))
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            }
            Cmd::Filter {
                mode,
                value,
                ignore_case,
            } => {
                let v = self.eval_arg(value)?;
                let needle = if *ignore_case { v.to_lowercase() } else { v };
                input
                    .unwrap_or("")
                    .lines()
                    .filter(|l| {
                        let hay = if *ignore_case {
                            l.to_lowercase()
                        } else {
                            (*l).to_string()
                        };
                        match mode {
                            FilterMode::Contains => hay.contains(&needle),
                            FilterMode::StartsWith => hay.starts_with(&needle),
                            FilterMode::EndsWith => hay.ends_with(&needle),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            Cmd::Sort { reverse } => {
                let mut lines: Vec<&str> = input.unwrap_or("").lines().collect();
                lines.sort();
                if *reverse {
                    lines.reverse();
                }
                lines.join("\n")
            }
            Cmd::Reverse => {
                let mut lines: Vec<&str> = input.unwrap_or("").lines().collect();
                lines.reverse();
                lines.join("\n")
            }
            Cmd::Unique => {
                let mut seen = HashSet::new();
                let mut out = Vec::new();
                for l in input.unwrap_or("").lines() {
                    if seen.insert(l) {
                        out.push(l);
                    }
                }
                out.join("\n")
            }
            Cmd::Count { mode } => {
                let txt = input.unwrap_or("");
                match mode {
                    CountMode::Items | CountMode::Lines => txt.lines().count().to_string(),
                    CountMode::Words => txt.split_whitespace().count().to_string(),
                    CountMode::Chars => txt.chars().count().to_string(),
                }
            }
            Cmd::Head(n) => input
                .unwrap_or("")
                .lines()
                .take(*n)
                .collect::<Vec<_>>()
                .join("\n"),
            Cmd::Tail(n) => {
                let lines: Vec<&str> = input.unwrap_or("").lines().collect();
                let start = lines.len().saturating_sub(*n);
                lines[start..].join("\n")
            }
            Cmd::Upper => input.unwrap_or("").to_uppercase(),
            Cmd::Lower => input.unwrap_or("").to_lowercase(),
            Cmd::Trim => input
                .unwrap_or("")
                .lines()
                .map(str::trim)
                .collect::<Vec<_>>()
                .join("\n"),
            Cmd::Doctor => {
                let body = self.vfs.read_file("veysh.toml")?;
                let parsed = parse_toml(body)?;
                let name = parsed
                    .get("workspace")
                    .and_then(|v| v.as_table())
                    .and_then(|t| t.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("unnamed");
                let digest = sha256_hex(body.as_bytes());
                let mut lines = vec![
                    format!("Workspace: {name} (virtual veysh.toml)"),
                    "Platform:  wasm/browser (sandboxed VFS)".into(),
                    format!("Manifest:  sha256:{}", &digest[..16]),
                ];
                if let Some(folders) = parsed
                    .get("workspace")
                    .and_then(|v| v.as_table())
                    .and_then(|t| t.get("folders"))
                    .and_then(|v| v.as_array())
                {
                    lines.push("Folders:".into());
                    for f in folders {
                        if let Some(p) = f.as_str() {
                            let tag = if self.vfs.is_dir(p) { "[OK]     " } else { "[MISSING]" };
                            lines.push(format!("  {tag} {p}"));
                        }
                    }
                }
                lines.push("Status:    sandbox manifest parsed cleanly.".into());
                lines.join("\n")
            }
            Cmd::DiskUsage(_) => {
                let used = self.vfs.total_bytes();
                let files = self.vfs.all_files().len();
                format!("Virtual filesystem: {files} file(s), {used} / {MAX_VFS_BYTES} bytes used")
            }
            Cmd::MemoryUsage => "Browser sandbox memory: managed by WebAssembly runtime.".into(),
            Cmd::Processes => "PID  CMD\n  1  veysh-playground (wasm sandbox)".into(),
            Cmd::Which(arg) => {
                let p = self.eval_arg(arg)?;
                if p == "veysh" {
                    "/bin/veysh (wasm)".into()
                } else {
                    return Err(VeyshError::runtime(format!(
                        "'{p}' is not available inside the browser WebAssembly sandbox"
                    )));
                }
            }
            Cmd::Banner(BannerAction::Show) => format!(
                "Veysh v{SANDBOX_VERSION} (wasm/browser)\nOne shell. Every OS.\nType help to get started."
            ),
            Cmd::Banner(_) => "Banner preferences are disabled inside the browser sandbox.".into(),
            Cmd::Package {
                op: PkgOp::Registry, ..
            } => "git python nodejs rust go curl wget jq ripgrep fd bat fzf sqlite cmake make vim neovim tmux ffmpeg gh htop tree zip unzip".into(),
            Cmd::Package { .. }
            | Cmd::Run { .. }
            | Cmd::Download { .. }
            | Cmd::Compress { .. }
            | Cmd::Extract { .. }
            | Cmd::Init { .. }
            | Cmd::Setup { .. }
            | Cmd::Trust
            | Cmd::Untrust
            | Cmd::ListTasks
            | Cmd::RunTask { .. }
            | Cmd::CheckTool { .. }
            | Cmd::LoadEnv => {
                return Err(VeyshError::runtime(
                    "blocked in browser sandbox: external OS execution, host package managers, archives, and network access are disabled in WebAssembly",
                )
                .with_hint("install Veysh locally (see Guide -> Installation) to run this command natively"));
            }
        };
        Ok((Flow::Next, out))
    }
}

fn resolve_index(idx: i64, len: usize) -> Result<usize> {
    let i = if idx < 0 { len as i64 + idx } else { idx };
    if i < 0 || i as usize >= len {
        return Err(VeyshError::runtime(format!(
            "index {idx} out of bounds for length {len}"
        )));
    }
    Ok(i as usize)
}
