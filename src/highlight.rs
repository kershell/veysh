//! Token-based ANSI syntax highlighter honoring `NO_COLOR`.

use crate::lexer::{tokenize, TokenKind};
use std::env;

const RESET: &str = "\x1b[0m";
const BOLD_BLUE: &str = "\x1b[1;96m";
const CYAN: &str = "\x1b[36m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const MAGENTA: &str = "\x1b[35m";
const DIM: &str = "\x1b[90m";
const RED: &str = "\x1b[1;31m";

const CONTROL_KEYWORDS: &[&str] = &[
    "if",
    "elif",
    "else",
    "end",
    "for",
    "in",
    "while",
    "fn",
    "function",
    "return",
    "break",
    "continue",
    "set",
    "to",
    "append",
    "and",
    "or",
    "not",
    "is",
    "with",
    "ending",
    "starting",
    "containing",
    "by",
    "range",
    "of",
];

const COMMAND_WORDS: &[&str] = &[
    "say",
    "echo",
    "print",
    "call",
    "load",
    "source",
    "show",
    "list",
    "enter",
    "cd",
    "pwd",
    "ls",
    "mkdir",
    "create",
    "touch",
    "write",
    "read",
    "cat",
    "copy",
    "cp",
    "move",
    "mv",
    "rename",
    "remove",
    "rm",
    "find",
    "search",
    "grep",
    "replace",
    "compress",
    "extract",
    "download",
    "disk",
    "usage",
    "du",
    "memory",
    "free",
    "ps",
    "env",
    "unset",
    "path",
    "which",
    "install",
    "uninstall",
    "update",
    "version",
    "package",
    "history",
    "vars",
    "functions",
    "where",
    "filter",
    "sort",
    "reverse",
    "unique",
    "uniq",
    "count",
    "wc",
    "head",
    "tail",
    "upper",
    "lower",
    "trim",
    "run",
    "init",
    "doctor",
    "setup",
    "trust",
    "untrust",
    "tasks",
    "task",
    "check",
    "tool",
    "meets",
    "hash",
    "banner",
    "welcome",
    "help",
    "exit",
    "quit",
    "files",
    "folder",
    "file",
    "missing",
    "exists",
    "installed",
];

const LITERAL_WORDS: &[&str] = &["true", "false", "yes", "no", "null", "none", "os", "arch"];

pub fn colors_enabled() -> bool {
    env::var_os("NO_COLOR").is_none() && env::var("TERM").map(|t| t != "dumb").unwrap_or(true)
}

pub fn highlight_line(line: &str, use_color: bool) -> String {
    if !use_color || line.is_empty() {
        return line.to_string();
    }
    let Ok(tokens) = tokenize(line) else {
        // Fallback: highlight valid prefix or mark unclosed quote clearly.
        return format!("{RED}{line}{RESET}");
    };

    let mut out = String::with_capacity(line.len() + 32);
    let mut cursor = 0usize;
    let mut at_cmd = true;

    for tok in tokens {
        if matches!(tok.kind, TokenKind::Eof) {
            break;
        }
        let start = tok.span.offset.min(line.len());
        let end = (tok.span.offset + tok.span.len).min(line.len());
        if start > cursor {
            let gap = &line[cursor..start];
            if let Some(hash_pos) = gap.find('#') {
                out.push_str(&gap[..hash_pos]);
                out.push_str(DIM);
                out.push_str(&gap[hash_pos..]);
                out.push_str(RESET);
            } else {
                out.push_str(gap);
            }
        }
        let slice = &line[start..end];
        let color = match &tok.kind {
            TokenKind::SingleQuoted(_) | TokenKind::DoubleQuoted(_) => {
                at_cmd = false;
                Some(GREEN)
            }
            TokenKind::VarRef(_) => {
                at_cmd = false;
                Some(CYAN)
            }
            TokenKind::Newline | TokenKind::Semi | TokenKind::Pipe => {
                at_cmd = true;
                Some(MAGENTA)
            }
            TokenKind::Word(w)
                if w.starts_with("--")
                    || (w.starts_with('-')
                        && w.len() > 1
                        && w.chars().nth(1).is_some_and(|c| c.is_ascii_alphabetic())) =>
            {
                at_cmd = false;
                Some(YELLOW)
            }
            TokenKind::Word(w) if w.parse::<i64>().is_ok() => {
                at_cmd = false;
                Some(YELLOW)
            }
            TokenKind::Word(w) if CONTROL_KEYWORDS.contains(&w.as_str()) => {
                at_cmd = false;
                Some(MAGENTA)
            }
            TokenKind::Word(w) if LITERAL_WORDS.contains(&w.as_str()) => {
                at_cmd = false;
                Some(YELLOW)
            }
            TokenKind::Word(w) if at_cmd || COMMAND_WORDS.contains(&w.as_str()) => {
                at_cmd = false;
                Some(BOLD_BLUE)
            }
            TokenKind::Plus
            | TokenKind::Minus
            | TokenKind::Star
            | TokenKind::Slash
            | TokenKind::Percent
            | TokenKind::EqEq
            | TokenKind::NotEq
            | TokenKind::Lt
            | TokenKind::LtEq
            | TokenKind::Gt
            | TokenKind::GtEq
            | TokenKind::AndAnd
            | TokenKind::OrOr => {
                at_cmd = false;
                Some(MAGENTA)
            }
            _ => {
                at_cmd = false;
                None
            }
        };
        if let Some(c) = color {
            out.push_str(c);
            out.push_str(slice);
            out.push_str(RESET);
        } else {
            out.push_str(slice);
        }
        cursor = end;
    }

    if cursor < line.len() {
        let rest = &line[cursor..];
        if let Some(hash_pos) = rest.find('#') {
            out.push_str(&rest[..hash_pos]);
            out.push_str(DIM);
            out.push_str(&rest[hash_pos..]);
            out.push_str(RESET);
        } else {
            out.push_str(rest);
        }
    }
    out
}

pub fn highlight_script(source: &str, use_color: bool) -> String {
    source
        .split('\n')
        .map(|l| highlight_line(l, use_color))
        .collect::<Vec<_>>()
        .join("\n")
}
