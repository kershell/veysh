//! v0.1 API compatibility layer (`Action` and `parse`).

use crate::ast::{Arg, Cmd, PkgOp};
use crate::error::{Result, VeyshError};

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Nothing,
    Help,
    Exit,
    Print(String),
    Pwd,
    Cd(String),
    List(String, bool),
    Mkdir(String),
    Read(String),
    Copy(String, String),
    Remove(String, bool),
    Find(String, String),
    Which(String),
    Processes,
    Install(String, bool),
    Run(String, Vec<String>),
}

pub fn parse(t: &[String]) -> Result<Action> {
    let s: Vec<&str> = t.iter().map(String::as_str).collect();
    use Action::*;
    Ok(match s.as_slice() {
        [] => Nothing,
        ["help"] | ["?"] => Help,
        ["exit"] | ["quit"] => Exit,
        ["say" | "echo", text @ ..] => Print(text.join(" ")),
        ["pwd"] | ["show", "location"] => Pwd,
        ["cd" | "enter", path] => Cd((*path).into()),
        ["ls"] | ["list", "files"] => List(".".into(), false),
        ["ls", "-a" | "-la"] => List(".".into(), true),
        ["ls", "-a" | "-la", path] => List((*path).into(), true),
        ["ls", path] | ["list", "files", "in", path] => List((*path).into(), false),
        ["mkdir", path] | ["create", "folder", path] => Mkdir((*path).into()),
        ["cat" | "read", path] => Read((*path).into()),
        ["cp", from, to] | ["copy", from, "to", to] => Copy((*from).into(), (*to).into()),
        ["remove", "file", path] => Remove((*path).into(), false),
        ["remove", "file", path, "--apply"] => Remove((*path).into(), true),
        ["find", "files", "ending", "with", suffix] => Find(".".into(), (*suffix).into()),
        ["find", "files", "in", path, "ending", "with", suffix] => {
            Find((*path).into(), (*suffix).into())
        }
        ["which", program] => Which((*program).into()),
        ["show", "running", "processes"] => Processes,
        ["install", package] => Install((*package).into(), false),
        ["install", package, "--apply"] => Install((*package).into(), true),
        ["run", program, args @ ..] => Run(
            (*program).into(),
            args.iter().map(|x| (*x).into()).collect(),
        ),
        _ => {
            return Err(VeyshError::syntax(
                "unknown command or invalid arguments; type help",
            ));
        }
    })
}

impl Action {
    pub(crate) fn into_cmd(self) -> Option<Cmd> {
        match self {
            Action::Nothing => None,
            Action::Help => Some(Cmd::Help(None)),
            Action::Exit => Some(Cmd::Exit),
            Action::Print(_) => None,
            Action::Pwd => Some(Cmd::Pwd),
            Action::Cd(p) => Some(Cmd::Cd(Arg::Literal(p))),
            Action::List(p, hidden) => Some(Cmd::List {
                path: Arg::Literal(p),
                hidden,
                long: false,
            }),
            Action::Mkdir(p) => Some(Cmd::Mkdir(Arg::Literal(p))),
            Action::Read(p) => Some(Cmd::Read(Arg::Literal(p))),
            Action::Copy(from, to) => Some(Cmd::Copy {
                from: Arg::Literal(from),
                to: Arg::Literal(to),
            }),
            Action::Remove(p, apply) => Some(Cmd::Remove {
                path: Arg::Literal(p),
                apply,
            }),
            Action::Find(p, suffix) => Some(Cmd::Find {
                path: Arg::Literal(p),
                suffix: Some(Arg::Literal(suffix)),
                contains: None,
            }),
            Action::Which(p) => Some(Cmd::Which(Arg::Literal(p))),
            Action::Processes => Some(Cmd::Processes),
            Action::Install(pkg, apply) => Some(Cmd::Package {
                op: PkgOp::Install,
                target: Some(Arg::Literal(pkg)),
                apply,
            }),
            Action::Run(program, args) => Some(Cmd::Run {
                program: Arg::Literal(program),
                args: args.into_iter().map(Arg::Literal).collect(),
            }),
        }
    }
}
