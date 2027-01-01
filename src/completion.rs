//! Context-aware autocomplete for commands, subcommands, registry packages,
//! variables, functions, and filesystem paths.

use crate::packages::all_registry_names;
use crate::parser::KNOWN_COMMANDS;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionResult {
    /// Byte index in input where replacement begins.
    pub start: usize,
    pub candidates: Vec<String>,
}

impl CompletionResult {
    pub fn longest_common_prefix(&self) -> String {
        let Some(first) = self.candidates.first() else {
            return String::new();
        };
        let mut prefix: Vec<char> = first.chars().collect();
        for cand in &self.candidates[1..] {
            let mut match_len = 0;
            for (a, b) in prefix.iter().zip(cand.chars()) {
                if *a == b {
                    match_len += 1;
                } else {
                    break;
                }
            }
            prefix.truncate(match_len);
        }
        prefix.into_iter().collect()
    }
}

pub fn complete(
    input: &str,
    cursor: usize,
    cwd: &Path,
    vars: &[String],
    functions: &[String],
) -> CompletionResult {
    let cursor = cursor.min(input.len());
    let before = &input[..cursor];

    // Determine segment after the last '|' or ';'.
    let seg_offset = before.rfind(['|', ';']).map(|i| i + 1).unwrap_or(0);
    let seg = &before[seg_offset..];
    let trimmed_seg = seg.trim_start();
    let leading_ws = seg.len() - trimmed_seg.len();

    // Find start of current word (handling quotes).
    let (word_start_in_seg, prefix, in_quote) = find_active_word(seg);
    let start = seg_offset + word_start_in_seg;

    // Variable completion with `$`.
    if let Some(var_prefix) = prefix.strip_prefix('$') {
        let mut cands: Vec<String> = vars
            .iter()
            .filter(|v| v.starts_with(var_prefix))
            .map(|v| format!("${v}"))
            .collect();
        cands.sort();
        cands.dedup();
        return CompletionResult {
            start,
            candidates: cands,
        };
    }

    let words_before: Vec<&str> = seg[..word_start_in_seg].split_whitespace().collect();

    // First word of segment: commands + user functions.
    if words_before.is_empty() && !in_quote {
        let mut cands: Vec<String> = KNOWN_COMMANDS
            .iter()
            .copied()
            .chain(functions.iter().map(String::as_str))
            .filter(|c| c.starts_with(prefix))
            .map(str::to_string)
            .collect();
        cands.sort();
        cands.dedup();
        let start = if prefix.is_empty() {
            seg_offset + leading_ws + trimmed_seg.len()
        } else {
            start
        };
        return CompletionResult {
            start,
            candidates: cands,
        };
    }

    // Contextual subcommands and package names.
    if let Some(sub_cands) = contextual_subcommands(&words_before, prefix) {
        return CompletionResult {
            start,
            candidates: sub_cands,
        };
    }

    // Default: filesystem path completion (plus bound vars when appropriate).
    let mut cands = complete_paths(cwd, prefix, in_quote);
    if !in_quote && !prefix.contains('/') && !prefix.contains('\\') {
        for v in vars {
            if v.starts_with(prefix) && !cands.contains(v) {
                cands.push(v.clone());
            }
        }
        cands.sort();
    }
    CompletionResult {
        start,
        candidates: cands,
    }
}

fn find_active_word(seg: &str) -> (usize, &str, bool) {
    let mut quote: Option<char> = None;
    let mut word_start = 0usize;
    let mut chars = seg.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if let Some(q) = quote {
            if ch == q {
                if chars.peek().is_some_and(|(_, nc)| *nc == q) {
                    chars.next();
                } else {
                    quote = None;
                }
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            word_start = idx + 1;
        } else if ch.is_whitespace() {
            word_start = idx + ch.len_utf8();
        }
    }
    (word_start, &seg[word_start..], quote.is_some())
}

fn contextual_subcommands(words_before: &[&str], prefix: &str) -> Option<Vec<String>> {
    let list: Vec<String> = match words_before {
        ["install" | "uninstall" | "version"]
        | ["remove", "package"]
        | ["package", "info" | "version"] => all_registry_names()
            .into_iter()
            .filter(|n| n.starts_with(prefix))
            .map(str::to_string)
            .collect(),
        ["show"] => [
            "location", "running", "disk", "memory", "env", "version", "history", "help",
        ]
        .into_iter()
        .filter(|s| s.starts_with(prefix))
        .map(str::to_string)
        .collect(),
        ["list"] => [
            "files",
            "installed",
            "packages",
            "registry",
            "env",
            "variables",
            "functions",
            "tasks",
        ]
        .into_iter()
        .filter(|s| s.starts_with(prefix))
        .map(str::to_string)
        .collect(),
        ["create"] => ["folder", "file"]
            .into_iter()
            .filter(|s| s.starts_with(prefix))
            .map(str::to_string)
            .collect(),
        ["remove"] => ["file", "package", "env"]
            .into_iter()
            .filter(|s| s.starts_with(prefix))
            .map(str::to_string)
            .collect(),
        ["path"] => [
            "join",
            "parent",
            "name",
            "stem",
            "ext",
            "normalize",
            "abs",
            "exists",
        ]
        .into_iter()
        .filter(|s| s.starts_with(prefix))
        .map(str::to_string)
        .collect(),
        ["package"] => ["info", "version", "search", "list"]
            .into_iter()
            .filter(|s| s.starts_with(prefix))
            .map(str::to_string)
            .collect(),
        ["where"] => ["contains", "starts", "ends"]
            .into_iter()
            .filter(|s| s.starts_with(prefix))
            .map(str::to_string)
            .collect(),
        ["help"] => [
            "language",
            "workspace",
            "tasks",
            "files",
            "text",
            "archives",
            "network",
            "system",
            "packages",
            "env",
            "paths",
            "pipelines",
            "scripts",
            "aliases",
            "safety",
        ]
        .into_iter()
        .filter(|s| s.starts_with(prefix))
        .map(str::to_string)
        .collect(),
        ["disk"] | ["memory"] | ["show", "disk"] | ["show", "memory"] => {
            if "usage".starts_with(prefix) {
                vec!["usage".into()]
            } else {
                vec![]
            }
        }
        ["history"] => ["clear"]
            .into_iter()
            .filter(|s| s.starts_with(prefix))
            .map(str::to_string)
            .collect(),
        ["banner"] => ["show", "reset", "on", "off", "enable", "disable"]
            .into_iter()
            .filter(|s| s.starts_with(prefix))
            .map(str::to_string)
            .collect(),
        _ => return None,
    };
    let mut sorted = list;
    sorted.sort();
    sorted.dedup();
    Some(sorted)
}

fn complete_paths(cwd: &Path, prefix: &str, in_quote: bool) -> Vec<String> {
    let (dir_prefix, name_prefix) = match prefix.rfind(['/', '\\']) {
        Some(idx) => (&prefix[..=idx], &prefix[idx + 1..]),
        None => ("", prefix),
    };
    let search_dir = if dir_prefix.is_empty() {
        cwd.to_path_buf()
    } else if dir_prefix == "~/" || dir_prefix == "~\\" {
        let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        match std::env::var_os(home_var) {
            Some(h) => h.into(),
            None => cwd.join(dir_prefix),
        }
    } else {
        let p = Path::new(dir_prefix);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            cwd.join(p)
        }
    };

    let Ok(entries) = fs::read_dir(search_dir) else {
        return Vec::new();
    };
    let mut results = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name_prefix.starts_with('.') && name.starts_with('.') {
            continue;
        }
        if !name.starts_with(name_prefix) {
            continue;
        }
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let mut candidate = format!("{dir_prefix}{name}");
        if is_dir {
            candidate.push('/');
        }
        if !in_quote && candidate.contains(' ') {
            candidate = format!("\"{candidate}\"");
        }
        results.push(candidate);
    }
    results.sort();
    results
}
