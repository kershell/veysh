//! Universal Workspace manifest (`veysh.toml`), version constraint matching,
//! task dependency resolution (with cycle detection), manifest trust store,
//! `init`, `doctor`, and `setup`.

use crate::crypto::sha256_file_hex;
use crate::error::{format_did_you_mean, Result, VeyshError};
use crate::fs_ops::has_windows_drive_prefix;
use crate::packages::{
    detect_backend, executable_on_path, install_plan, lookup_package, Backend, Plan,
};
use crate::parser::parse_program;
use crate::toml_lite::{escape_toml_string, parse_toml, TomlValue};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MANIFEST_FILE: &str = "veysh.toml";
const MAX_FOLDERS: usize = 64;
const MAX_TOOLS: usize = 64;
const MAX_ENV_VARS: usize = 64;
const MAX_TASKS: usize = 64;
const MAX_TASK_CMDS: usize = 64;
const MAX_TASK_DEPS: usize = 32;

// ---------------------------------------------------------------------------
// Semantic Version & Constraints
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl std::fmt::Display for SemVer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Extracts the first semantic version (`X.Y` or `X.Y.Z`) from typical tool `--version` output.
pub fn extract_version(output: &str) -> Option<SemVer> {
    let bytes = output.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            // Avoid matching mid-token hex hashes like "eeb90cda1" or dates "2026-11-25".
            let prev_ok = i == 0
                || matches!(
                    bytes[i - 1],
                    b' ' | b'\t' | b'\n' | b'\r' | b'v' | b'V' | b'o' | b'-' | b'/' | b'('
                );
            let start = i;
            let mut j = i;
            let mut nums = Vec::new();
            while j < bytes.len() && nums.len() < 3 {
                let ns = j;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j == ns {
                    break;
                }
                nums.push(output[ns..j].parse::<u64>().ok()?);
                if j < bytes.len() && bytes[j] == b'.' && nums.len() < 3 {
                    j += 1;
                } else {
                    break;
                }
            }
            let after_ok = j == bytes.len()
                || !bytes[j].is_ascii_alphanumeric()
                || bytes[j] == b'-'
                || bytes[j] == b'+';
            if prev_ok && after_ok && nums.len() >= 2 && nums[0] < 10_000 {
                // Skip YYYY.MM dates only if minor is unreasonable? No, tools like ripgrep/pip use year versions.
                return Some(SemVer {
                    major: nums[0],
                    minor: nums[1],
                    patch: *nums.get(2).unwrap_or(&0),
                });
            }
            i = j.max(start + 1);
        } else {
            i += 1;
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionReq {
    Any,
    Gte(SemVer),
    Gt(SemVer),
    Lte(SemVer),
    Lt(SemVer),
    Eq(SemVer),
    Caret(SemVer),
}

impl VersionReq {
    pub fn parse(raw: &str) -> Result<Self> {
        let s = raw.trim();
        if s.is_empty() || s == "*" || s.eq_ignore_ascii_case("any") {
            return Ok(Self::Any);
        }
        let (op, rest) = if let Some(r) = s.strip_prefix(">=") {
            (">=", r)
        } else if let Some(r) = s.strip_prefix("<=") {
            ("<=", r)
        } else if let Some(r) = s.strip_prefix("==") {
            ("==", r)
        } else if let Some(r) = s.strip_prefix('>') {
            (">", r)
        } else if let Some(r) = s.strip_prefix('<') {
            ("<", r)
        } else if let Some(r) = s.strip_prefix('=') {
            ("=", r)
        } else if let Some(r) = s.strip_prefix('^') {
            ("^", r)
        } else {
            (">=", s)
        };
        let ver_str = rest.trim().trim_start_matches(['v', 'V']);
        let parts: Vec<&str> = ver_str.split('.').collect();
        if parts.is_empty() || parts.len() > 3 {
            return Err(
                VeyshError::syntax(format!("invalid version constraint '{raw}'"))
                    .with_hint("examples: \"*\", \"3.11\", \">=2.30\", \"^1.81\", \"=1.7.1\""),
            );
        }
        let parse_num = |p: &str| {
            p.parse::<u64>()
                .map_err(|_| VeyshError::syntax(format!("invalid version number '{p}' in '{raw}'")))
        };
        let major = parse_num(parts[0])?;
        let minor = if parts.len() >= 2 {
            parse_num(parts[1])?
        } else {
            0
        };
        let patch = if parts.len() >= 3 {
            parse_num(parts[2])?
        } else {
            0
        };
        let ver = SemVer {
            major,
            minor,
            patch,
        };
        Ok(match op {
            ">=" => Self::Gte(ver),
            ">" => Self::Gt(ver),
            "<=" => Self::Lte(ver),
            "<" => Self::Lt(ver),
            "=" | "==" => Self::Eq(ver),
            "^" => Self::Caret(ver),
            _ => unreachable!(),
        })
    }

    pub fn matches(&self, v: SemVer) -> bool {
        match *self {
            Self::Any => true,
            Self::Gte(req) => v >= req,
            Self::Gt(req) => v > req,
            Self::Lte(req) => v <= req,
            Self::Lt(req) => v < req,
            Self::Eq(req) => v == req,
            Self::Caret(req) => {
                if v < req {
                    return false;
                }
                if req.major > 0 {
                    v.major == req.major
                } else if req.minor > 0 {
                    v.major == 0 && v.minor == req.minor
                } else {
                    v == req
                }
            }
        }
    }
}

impl std::fmt::Display for VersionReq {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Any => write!(f, "any"),
            Self::Gte(v) => write!(f, ">={v}"),
            Self::Gt(v) => write!(f, ">{v}"),
            Self::Lte(v) => write!(f, "<={v}"),
            Self::Lt(v) => write!(f, "<{v}"),
            Self::Eq(v) => write!(f, "={v}"),
            Self::Caret(v) => write!(f, "^{v}"),
        }
    }
}

// ---------------------------------------------------------------------------
// Manifest Schema & Validation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSpec {
    pub name: String,
    pub package: String,
    pub version_req: VersionReq,
    pub optional: bool,
    pub probe_cmd: Option<String>,
    pub probe_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSpec {
    pub name: String,
    pub description: String,
    pub depends_on: Vec<String>,
    pub cwd: Option<String>,
    pub env: BTreeMap<String, String>,
    pub commands: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub description: String,
    pub folders: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub tools: BTreeMap<String, ToolSpec>,
    pub tasks: BTreeMap<String, TaskSpec>,
}

fn is_safe_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {
            chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        _ => false,
    }
}

fn is_safe_ident_or_dash(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':' | b'.' | b'+'))
}

pub fn validate_relative_workspace_path(raw: &str, field: &str) -> Result<String> {
    if raw.is_empty() || raw.contains('\0') || raw.chars().any(char::is_control) {
        return Err(VeyshError::security(format!(
            "invalid {field} '{raw}': empty or contains control characters"
        )));
    }
    if raw.starts_with('/') || raw.starts_with('\\') || has_windows_drive_prefix(raw) {
        return Err(VeyshError::security(format!(
            "invalid {field} '{raw}': absolute paths are not allowed in veysh.toml"
        )));
    }
    let normalized = raw.replace('\\', "/");
    for seg in normalized.split('/') {
        if seg == ".." {
            return Err(VeyshError::security(format!(
                "invalid {field} '{raw}': parent traversal '..' is not allowed in veysh.toml"
            )));
        }
    }
    Ok(raw.to_string())
}

impl Manifest {
    pub fn load(dir: &Path) -> Result<(Self, PathBuf, String)> {
        let path = dir.join(MANIFEST_FILE);
        if !path.is_file() {
            return Err(VeyshError::io(format!(
                "manifest '{}' not found in {}",
                MANIFEST_FILE,
                dir.display()
            ))
            .with_hint("run 'veysh init' to create a starter veysh.toml"));
        }
        let content = fs::read_to_string(&path)?;
        let manifest = Self::parse(&content)?;
        let digest = sha256_file_hex(&path)?;
        Ok((manifest, path, digest))
    }

    pub fn parse(source: &str) -> Result<Self> {
        let table = parse_toml(source)?;
        for key in table.keys() {
            if !matches!(key.as_str(), "workspace" | "env" | "tools" | "tasks") {
                let mut err = VeyshError::syntax(format!(
                    "unknown top-level section '[{key}]' in veysh.toml"
                ));
                if let Some(hint) =
                    format_did_you_mean(key, &["workspace", "env", "tools", "tasks"])
                {
                    err = err.with_hint(hint);
                } else {
                    err = err.with_hint("allowed sections: [workspace], [env], [tools], [tasks]");
                }
                return Err(err);
            }
        }

        // [workspace]
        let mut name = String::new();
        let mut description = String::new();
        let mut folders = Vec::new();
        if let Some(ws_val) = table.get("workspace") {
            let ws = ws_val
                .as_table()
                .ok_or_else(|| VeyshError::syntax("[workspace] must be a table"))?;
            for (k, v) in ws {
                match k.as_str() {
                    "name" => {
                        name = v
                            .as_str()
                            .ok_or_else(|| VeyshError::syntax("workspace.name must be a string"))?
                            .to_string();
                    }
                    "description" => {
                        description = v
                            .as_str()
                            .ok_or_else(|| {
                                VeyshError::syntax("workspace.description must be a string")
                            })?
                            .to_string();
                    }
                    "folders" => {
                        let arr = v.as_array().ok_or_else(|| {
                            VeyshError::syntax("workspace.folders must be an array of strings")
                        })?;
                        if arr.len() > MAX_FOLDERS {
                            return Err(VeyshError::security(format!(
                                "workspace.folders exceeds limit ({MAX_FOLDERS})"
                            )));
                        }
                        for item in arr {
                            let s = item.as_str().ok_or_else(|| {
                                VeyshError::syntax("workspace.folders entries must be strings")
                            })?;
                            folders.push(validate_relative_workspace_path(s, "workspace folder")?);
                        }
                    }
                    other => {
                        return Err(VeyshError::syntax(format!(
                            "unknown field 'workspace.{other}' in veysh.toml"
                        )));
                    }
                }
            }
        }

        // [env]
        let mut env = BTreeMap::new();
        if let Some(env_val) = table.get("env") {
            let env_tbl = env_val
                .as_table()
                .ok_or_else(|| VeyshError::syntax("[env] must be a table"))?;
            if env_tbl.len() > MAX_ENV_VARS {
                return Err(VeyshError::security(format!(
                    "[env] exceeds maximum variable limit ({MAX_ENV_VARS})"
                )));
            }
            for (k, v) in env_tbl {
                if !is_safe_env_name(k) {
                    return Err(VeyshError::security(format!(
                        "invalid environment variable name '{k}' in [env]"
                    )));
                }
                let val_str = v
                    .as_str()
                    .ok_or_else(|| VeyshError::syntax(format!("env.{k} must be a string value")))?;
                if val_str.contains('\0') {
                    return Err(VeyshError::security(format!(
                        "env.{k} cannot contain NUL bytes"
                    )));
                }
                env.insert(k.clone(), val_str.to_string());
            }
        }

        // [tools]
        let mut tools = BTreeMap::new();
        if let Some(tools_val) = table.get("tools") {
            let tools_tbl = tools_val
                .as_table()
                .ok_or_else(|| VeyshError::syntax("[tools] must be a table"))?;
            if tools_tbl.len() > MAX_TOOLS {
                return Err(VeyshError::security(format!(
                    "[tools] exceeds maximum limit ({MAX_TOOLS})"
                )));
            }
            for (tool_name, spec_val) in tools_tbl {
                if !is_safe_ident_or_dash(tool_name) {
                    return Err(VeyshError::security(format!(
                        "invalid tool name '{tool_name}' in [tools]"
                    )));
                }
                let spec = parse_tool_spec(tool_name, spec_val)?;
                tools.insert(tool_name.clone(), spec);
            }
        }

        // [tasks]
        let mut tasks = BTreeMap::new();
        if let Some(tasks_val) = table.get("tasks") {
            let tasks_tbl = tasks_val
                .as_table()
                .ok_or_else(|| VeyshError::syntax("[tasks] must be a table"))?;
            if tasks_tbl.len() > MAX_TASKS {
                return Err(VeyshError::security(format!(
                    "[tasks] exceeds maximum limit ({MAX_TASKS})"
                )));
            }
            for (task_name, task_val) in tasks_tbl {
                if !is_safe_ident_or_dash(task_name) {
                    return Err(VeyshError::security(format!(
                        "invalid task name '{task_name}' in [tasks]"
                    )));
                }
                let task = parse_task_spec(task_name, task_val)?;
                tasks.insert(task_name.clone(), task);
            }
        }

        let manifest = Self {
            name,
            description,
            folders,
            env,
            tools,
            tasks,
        };
        manifest.validate_tasks()?;
        Ok(manifest)
    }

    /// Validates all task dependencies exist and detects circular dependencies across the graph.
    pub fn validate_tasks(&self) -> Result<()> {
        for task in self.tasks.values() {
            for dep in &task.depends_on {
                if !self.tasks.contains_key(dep) {
                    let known: Vec<&str> = self.tasks.keys().map(String::as_str).collect();
                    let mut err = VeyshError::syntax(format!(
                        "task '{}' depends on undefined task '{dep}'",
                        task.name
                    ));
                    if let Some(hint) = format_did_you_mean(dep, &known) {
                        err = err.with_hint(hint);
                    }
                    return Err(err);
                }
            }
        }
        // Validate no cycles anywhere in the task graph.
        let mut visited = HashSet::new();
        let mut stack = Vec::new();
        for name in self.tasks.keys() {
            if !visited.contains(name.as_str()) {
                self.dfs_check_cycle(name, &mut visited, &mut stack)?;
            }
        }
        Ok(())
    }

    fn dfs_check_cycle(
        &self,
        name: &str,
        visited: &mut HashSet<String>,
        stack: &mut Vec<String>,
    ) -> Result<()> {
        if let Some(pos) = stack.iter().position(|s| s == name) {
            let mut cycle = stack[pos..].to_vec();
            cycle.push(name.to_string());
            return Err(VeyshError::runtime(format!(
                "circular task dependency detected: {}",
                cycle.join(" -> ")
            ))
            .with_hint("break the cycle by removing one dependency in veysh.toml"));
        }
        if visited.contains(name) {
            return Ok(());
        }
        stack.push(name.to_string());
        if let Some(task) = self.tasks.get(name) {
            for dep in &task.depends_on {
                self.dfs_check_cycle(dep, visited, stack)?;
            }
        }
        stack.pop();
        visited.insert(name.to_string());
        Ok(())
    }

    /// Returns topological execution order for `target` (dependencies first, target last).
    pub fn resolve_task_order(&self, target: &str) -> Result<Vec<&TaskSpec>> {
        let Some(_) = self.tasks.get(target) else {
            let known: Vec<&str> = self.tasks.keys().map(String::as_str).collect();
            let mut err =
                VeyshError::runtime(format!("task '{target}' is not defined in veysh.toml"));
            if let Some(hint) = format_did_you_mean(target, &known) {
                err = err.with_hint(format!("{hint} (run 'tasks' to list available tasks)"));
            } else {
                err = err.with_hint("run 'tasks' to list available tasks");
            }
            return Err(err);
        };
        let mut visited = HashSet::new();
        let mut stack = Vec::new();
        let mut order = Vec::new();
        self.topo_visit(target, &mut visited, &mut stack, &mut order)?;
        Ok(order
            .into_iter()
            .filter_map(|n| self.tasks.get(&n))
            .collect())
    }

    fn topo_visit(
        &self,
        name: &str,
        visited: &mut HashSet<String>,
        stack: &mut Vec<String>,
        order: &mut Vec<String>,
    ) -> Result<()> {
        if let Some(pos) = stack.iter().position(|s| s == name) {
            let mut cycle = stack[pos..].to_vec();
            cycle.push(name.to_string());
            return Err(VeyshError::runtime(format!(
                "circular task dependency detected: {}",
                cycle.join(" -> ")
            )));
        }
        if visited.contains(name) {
            return Ok(());
        }
        stack.push(name.to_string());
        if let Some(task) = self.tasks.get(name) {
            for dep in &task.depends_on {
                self.topo_visit(dep, visited, stack, order)?;
            }
        }
        stack.pop();
        visited.insert(name.to_string());
        order.push(name.to_string());
        Ok(())
    }
}

fn parse_tool_spec(name: &str, val: &TomlValue) -> Result<ToolSpec> {
    match val {
        TomlValue::Str(req) => Ok(ToolSpec {
            name: name.to_string(),
            package: name.to_string(),
            version_req: VersionReq::parse(req)?,
            optional: false,
            probe_cmd: None,
            probe_args: Vec::new(),
        }),
        TomlValue::Table(tbl) => {
            let mut package = name.to_string();
            let mut version_req = VersionReq::Any;
            let mut optional = false;
            let mut probe_cmd = None;
            let mut probe_args = Vec::new();
            for (k, v) in tbl {
                match k.as_str() {
                    "min" | "version" => {
                        let s = v.as_str().ok_or_else(|| {
                            VeyshError::syntax(format!("tools.{name}.{k} must be a string"))
                        })?;
                        version_req = VersionReq::parse(s)?;
                    }
                    "package" => {
                        let s = v.as_str().ok_or_else(|| {
                            VeyshError::syntax(format!("tools.{name}.package must be a string"))
                        })?;
                        if !is_safe_ident_or_dash(s) {
                            return Err(VeyshError::security(format!(
                                "invalid package name '{s}' in tools.{name}.package"
                            )));
                        }
                        package = s.to_string();
                    }
                    "optional" => {
                        optional = v.as_bool().ok_or_else(|| {
                            VeyshError::syntax(format!("tools.{name}.optional must be a boolean"))
                        })?;
                    }
                    "command" => {
                        let s = v.as_str().ok_or_else(|| {
                            VeyshError::syntax(format!("tools.{name}.command must be a string"))
                        })?;
                        if !is_safe_ident_or_dash(s) {
                            return Err(VeyshError::security(format!(
                                "invalid probe command '{s}' in tools.{name}.command"
                            )));
                        }
                        probe_cmd = Some(s.to_string());
                    }
                    "args" => {
                        let arr = v.as_array().ok_or_else(|| {
                            VeyshError::syntax(format!(
                                "tools.{name}.args must be an array of strings"
                            ))
                        })?;
                        for item in arr {
                            let s = item.as_str().ok_or_else(|| {
                                VeyshError::syntax(format!(
                                    "tools.{name}.args entries must be strings"
                                ))
                            })?;
                            probe_args.push(s.to_string());
                        }
                    }
                    other => {
                        return Err(VeyshError::syntax(format!(
                            "unknown field 'tools.{name}.{other}'"
                        )));
                    }
                }
            }
            Ok(ToolSpec {
                name: name.to_string(),
                package,
                version_req,
                optional,
                probe_cmd,
                probe_args,
            })
        }
        other => Err(VeyshError::syntax(format!(
            "tools.{name} must be a version string or table, got {}",
            other.type_name()
        ))),
    }
}

fn parse_task_spec(name: &str, val: &TomlValue) -> Result<TaskSpec> {
    let tbl = val
        .as_table()
        .ok_or_else(|| VeyshError::syntax(format!("tasks.{name} must be a table")))?;
    let mut description = String::new();
    let mut depends_on = Vec::new();
    let mut cwd = None;
    let mut env = BTreeMap::new();
    let mut commands = Vec::new();

    for (k, v) in tbl {
        match k.as_str() {
            "description" => {
                description = v
                    .as_str()
                    .ok_or_else(|| {
                        VeyshError::syntax(format!("tasks.{name}.description must be a string"))
                    })?
                    .to_string();
            }
            "depends_on" => {
                let arr = v.as_array().ok_or_else(|| {
                    VeyshError::syntax(format!(
                        "tasks.{name}.depends_on must be an array of strings"
                    ))
                })?;
                if arr.len() > MAX_TASK_DEPS {
                    return Err(VeyshError::security(format!(
                        "tasks.{name}.depends_on exceeds limit ({MAX_TASK_DEPS})"
                    )));
                }
                for item in arr {
                    let s = item.as_str().ok_or_else(|| {
                        VeyshError::syntax(format!(
                            "tasks.{name}.depends_on entries must be strings"
                        ))
                    })?;
                    depends_on.push(s.to_string());
                }
            }
            "cwd" => {
                let s = v.as_str().ok_or_else(|| {
                    VeyshError::syntax(format!("tasks.{name}.cwd must be a string"))
                })?;
                cwd = Some(validate_relative_workspace_path(
                    s,
                    &format!("tasks.{name}.cwd"),
                )?);
            }
            "env" => {
                let et = v.as_table().ok_or_else(|| {
                    VeyshError::syntax(format!("tasks.{name}.env must be a table"))
                })?;
                for (ek, ev) in et {
                    if !is_safe_env_name(ek) {
                        return Err(VeyshError::security(format!(
                            "invalid env name '{ek}' in tasks.{name}.env"
                        )));
                    }
                    let vs = ev.as_str().ok_or_else(|| {
                        VeyshError::syntax(format!("tasks.{name}.env.{ek} must be a string"))
                    })?;
                    env.insert(ek.clone(), vs.to_string());
                }
            }
            "commands" => {
                let arr = v.as_array().ok_or_else(|| {
                    VeyshError::syntax(format!("tasks.{name}.commands must be an array of strings"))
                })?;
                if arr.len() > MAX_TASK_CMDS {
                    return Err(VeyshError::security(format!(
                        "tasks.{name}.commands exceeds limit ({MAX_TASK_CMDS})"
                    )));
                }
                for item in arr {
                    let cmd = item.as_str().ok_or_else(|| {
                        VeyshError::syntax(format!("tasks.{name}.commands entries must be strings"))
                    })?;
                    // Pre-validate every task command parses cleanly as Veysh syntax.
                    parse_program(cmd).map_err(|e| {
                        VeyshError::syntax(format!("invalid command in task '{name}': {e}"))
                    })?;
                    commands.push(cmd.to_string());
                }
            }
            other => {
                return Err(VeyshError::syntax(format!(
                    "unknown field 'tasks.{name}.{other}'"
                )));
            }
        }
    }

    Ok(TaskSpec {
        name: name.to_string(),
        description,
        depends_on,
        cwd,
        env,
        commands,
    })
}

// ---------------------------------------------------------------------------
// Tool Inspection
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolState {
    Ok,
    Missing,
    Outdated,
    UnknownVersion,
}

#[derive(Debug, Clone)]
pub struct ToolCheck {
    pub spec: ToolSpec,
    pub path: Option<PathBuf>,
    pub raw_version: Option<String>,
    pub version: Option<SemVer>,
    pub state: ToolState,
    pub install_plan: Option<Plan>,
    pub install_note: Option<String>,
}

pub fn check_tool(spec: &ToolSpec, backend: Option<Backend>) -> ToolCheck {
    let (exe_candidates, default_args): (Vec<&str>, Vec<&str>) =
        if let Some(cmd) = spec.probe_cmd.as_deref() {
            let args = if spec.probe_args.is_empty() {
                vec!["--version"]
            } else {
                spec.probe_args.iter().map(String::as_str).collect()
            };
            (vec![cmd], args)
        } else if let Some(entry) = lookup_package(&spec.package) {
            if let Some((exe, args)) = entry.version_probe {
                (
                    vec![exe, entry.canonical, spec.name.as_str()],
                    args.to_vec(),
                )
            } else {
                (vec![entry.canonical, spec.name.as_str()], vec!["--version"])
            }
        } else {
            (vec![spec.name.as_str()], vec!["--version"])
        };

    let mut found_path = None;
    for candidate in exe_candidates {
        if let Some(p) = executable_on_path(candidate) {
            found_path = Some(p);
            break;
        }
    }

    let (install_plan_opt, install_note) = match backend {
        Some(b) => match install_plan(b, &spec.package) {
            Ok(plan) => (Some(plan), None),
            Err(e) => (None, Some(e.message)),
        },
        None => (
            None,
            Some("no supported native package manager detected on PATH".into()),
        ),
    };

    let Some(path) = found_path else {
        return ToolCheck {
            spec: spec.clone(),
            path: None,
            raw_version: None,
            version: None,
            state: ToolState::Missing,
            install_plan: install_plan_opt,
            install_note,
        };
    };

    let probe_args: Vec<&str> = if !spec.probe_args.is_empty() {
        spec.probe_args.iter().map(String::as_str).collect()
    } else {
        default_args
    };
    let raw_version = Command::new(&path)
        .args(&probe_args)
        .output()
        .ok()
        .and_then(|o| {
            let stdout = String::from_utf8_lossy(&o.stdout);
            let stderr = String::from_utf8_lossy(&o.stderr);
            let first_out = stdout.lines().find(|l| !l.trim().is_empty());
            let first_err = stderr.lines().find(|l| !l.trim().is_empty());
            first_out.or(first_err).map(|l| l.trim().to_string())
        });

    let version = raw_version.as_deref().and_then(extract_version);
    let state = match (&spec.version_req, version) {
        (VersionReq::Any, _) => ToolState::Ok,
        (_, Some(v)) if spec.version_req.matches(v) => ToolState::Ok,
        (_, Some(_)) => ToolState::Outdated,
        (_, None) => ToolState::UnknownVersion,
    };

    ToolCheck {
        spec: spec.clone(),
        path: Some(path),
        raw_version,
        version,
        state,
        install_plan: install_plan_opt,
        install_note,
    }
}

// ---------------------------------------------------------------------------
// Manifest Trust Store (SHA-256 based; never auto-trusts)
// ---------------------------------------------------------------------------

pub fn trust_store_path() -> Option<PathBuf> {
    if let Some(custom) = env::var_os("VEYSH_TRUST_FILE") {
        if !custom.is_empty() {
            return Some(PathBuf::from(custom));
        }
    }
    let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env::var_os(home_var).map(|h| PathBuf::from(h).join(".veysh_trusted_manifests"))
}

pub fn is_manifest_trusted(manifest_path: &Path, sha256: &str) -> bool {
    let Some(store) = trust_store_path() else {
        return false;
    };
    let Ok(canon) = manifest_path.canonicalize() else {
        return false;
    };
    let target_key = format!("{}  {}", sha256, canon.display());
    fs::read_to_string(store)
        .ok()
        .is_some_and(|text| text.lines().any(|line| line.trim() == target_key))
}

pub fn trust_manifest(manifest_path: &Path, sha256: &str) -> Result<PathBuf> {
    let store = trust_store_path()
        .ok_or_else(|| VeyshError::io("could not locate user home directory for trust store"))?;
    let canon = manifest_path.canonicalize()?;
    let entry = format!("{}  {}", sha256, canon.display());

    let mut lines: Vec<String> = fs::read_to_string(&store)
        .ok()
        .map(|text| {
            text.lines()
                .filter(|l| {
                    let trimmed = l.trim();
                    !trimmed.is_empty()
                        && !trimmed
                            .split_once("  ")
                            .is_some_and(|(_, p)| p == canon.to_string_lossy().as_ref())
                })
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    lines.push(entry);
    write_trust_file(&store, &lines)?;
    Ok(store)
}

pub fn untrust_manifest(manifest_path: &Path) -> Result<bool> {
    let store = trust_store_path()
        .ok_or_else(|| VeyshError::io("could not locate user home directory for trust store"))?;
    if !store.exists() {
        return Ok(false);
    }
    let canon = manifest_path.canonicalize()?;
    let text = fs::read_to_string(&store)?;
    let before = text.lines().filter(|l| !l.trim().is_empty()).count();
    let kept: Vec<String> = text
        .lines()
        .filter(|l| {
            let trimmed = l.trim();
            !trimmed.is_empty()
                && !trimmed
                    .split_once("  ")
                    .is_some_and(|(_, p)| p == canon.to_string_lossy().as_ref())
        })
        .map(str::to_string)
        .collect();
    let removed = kept.len() < before;
    if removed {
        write_trust_file(&store, &kept)?;
    }
    Ok(removed)
}

fn write_trust_file(path: &Path, lines: &[String]) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    for line in lines {
        writeln!(file, "{line}")?;
    }
    file.sync_all()?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Init Manifest Generator
// ---------------------------------------------------------------------------

pub fn render_starter_manifest(project_name: &str) -> String {
    let safe_name = escape_toml_string(project_name);
    format!(
        r#"# Veysh universal workspace manifest (veysh.toml)
# Preview setup: veysh setup
# Check health:  veysh doctor
# Apply setup:   veysh setup --apply

[workspace]
name = {safe_name}
description = "Cross-platform development workspace"
folders = ["src", "tests", "docs", "scripts"]

[env]
PROJECT_ENV = "development"

[tools]
git = ">=2.30"
# python = {{ min = "3.11", package = "python" }}
# nodejs = {{ min = "18.0", package = "nodejs", optional = true }}

[tasks.check]
description = "Verify workspace files"
commands = [
    "say Checking workspace...",
    "list files",
]

[tasks.status]
description = "Show workspace health"
depends_on = ["check"]
commands = [
    "doctor",
]
"#
    )
}

// ---------------------------------------------------------------------------
// Doctor Report
// ---------------------------------------------------------------------------

pub struct DoctorReport {
    pub lines: Vec<String>,
    pub has_errors: bool,
    pub tool_checks: Vec<ToolCheck>,
    pub missing_folders: Vec<String>,
    pub env_diffs: Vec<(String, String, Option<String>)>,
}

pub fn run_doctor(dir: &Path, env_lookup: &dyn Fn(&str) -> Option<String>) -> Result<DoctorReport> {
    let (manifest, manifest_path, sha) = Manifest::load(dir)?;
    let trusted = is_manifest_trusted(&manifest_path, &sha);
    let backend = detect_backend().ok();
    let mut lines = Vec::new();
    let mut has_errors = false;

    lines.push(format!(
        "Workspace: {} ({})",
        if manifest.name.is_empty() {
            dir.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| ".".into())
        } else {
            manifest.name.clone()
        },
        manifest_path.display()
    ));
    lines.push(format!(
        "Platform:  {}/{} (package manager: {})",
        env::consts::OS,
        env::consts::ARCH,
        backend.map(Backend::name).unwrap_or("none detected")
    ));
    lines.push(format!(
        "Manifest:  sha256:{} ({})",
        &sha[..16],
        if trusted { "trusted" } else { "untrusted" }
    ));

    // Folders
    let mut missing_folders = Vec::new();
    if !manifest.folders.is_empty() {
        lines.push("Folders:".into());
        for folder in &manifest.folders {
            let full = dir.join(folder);
            if full.is_dir() {
                lines.push(format!("  [OK]      {folder}"));
            } else {
                lines.push(format!("  [MISSING] {folder}"));
                missing_folders.push(folder.clone());
                has_errors = true;
            }
        }
    }

    // Env vars
    let mut env_diffs = Vec::new();
    if !manifest.env.is_empty() {
        lines.push("Environment:".into());
        for (k, expected) in &manifest.env {
            let actual = env_lookup(k);
            if actual.as_deref() == Some(expected.as_str()) {
                lines.push(format!("  [OK]      {k}={expected}"));
            } else {
                match &actual {
                    Some(cur) => {
                        lines.push(format!(
                            "  [DIFF]    {k} is '{cur}' (manifest sets '{expected}')"
                        ));
                    }
                    None => {
                        lines.push(format!("  [UNSET]   {k} (manifest sets '{expected}')"));
                    }
                }
                env_diffs.push((k.clone(), expected.clone(), actual));
            }
        }
    }

    // Tools
    let mut tool_checks = Vec::new();
    if !manifest.tools.is_empty() {
        lines.push("Tools:".into());
        for spec in manifest.tools.values() {
            let chk = check_tool(spec, backend);
            let opt_tag = if spec.optional { " (optional)" } else { "" };
            match chk.state {
                ToolState::Ok => {
                    let ver_label = chk
                        .version
                        .map(|v| v.to_string())
                        .or_else(|| chk.raw_version.clone())
                        .unwrap_or_else(|| "found".into());
                    lines.push(format!(
                        "  [OK]      {:<12} {ver_label} (requires {}){opt_tag}",
                        spec.name, spec.version_req
                    ));
                }
                ToolState::Missing => {
                    let label = if spec.optional {
                        "[OPT]"
                    } else {
                        has_errors = true;
                        "[MISSING]"
                    };
                    let install_hint = match (&chk.install_plan, &chk.install_note) {
                        (Some(plan), _) => {
                            format!(" -> install: {} {}", plan.executable, plan.args.join(" "))
                        }
                        (None, Some(note)) => format!(" -> {note}"),
                        (None, None) => String::new(),
                    };
                    lines.push(format!(
                        "  {label:<9} {:<12} requires {}{opt_tag}{install_hint}",
                        spec.name, spec.version_req
                    ));
                }
                ToolState::Outdated => {
                    let label = if spec.optional {
                        "[OPT-OLD]"
                    } else {
                        has_errors = true;
                        "[OLD]"
                    };
                    let ver_label = chk
                        .version
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "unknown".into());
                    lines.push(format!(
                        "  {label:<9} {:<12} found {ver_label}, requires {}{opt_tag}",
                        spec.name, spec.version_req
                    ));
                }
                ToolState::UnknownVersion => {
                    let label = if spec.optional { "[OPT?]" } else { "[WARN]" };
                    lines.push(format!(
                        "  {label:<9} {:<12} installed at {}, could not parse version (requires {}){opt_tag}",
                        spec.name,
                        chk.path
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default(),
                        spec.version_req
                    ));
                }
            }
            tool_checks.push(chk);
        }
    }

    // Tasks
    if !manifest.tasks.is_empty() {
        lines.push(format!(
            "Tasks:     {} valid task(s) (no dependency cycles)",
            manifest.tasks.len()
        ));
    }

    if has_errors {
        lines.push("Status:    issues found — run 'veysh setup' to preview remediation.".into());
    } else {
        lines.push("Status:    workspace healthy.".into());
    }

    Ok(DoctorReport {
        lines,
        has_errors,
        tool_checks,
        missing_folders,
        env_diffs,
    })
}

pub fn make_env_map(base: &HashMap<String, Option<String>>, key: &str) -> Option<String> {
    if let Some(ov) = base.get(key) {
        return ov.clone();
    }
    env::var(key).ok()
}
