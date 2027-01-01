//! Persistent command history with deduplication, search, and safe Unix permissions.

use crate::error::Result;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

const MAX_HISTORY_ENTRIES: usize = 1000;
const MAX_ENTRY_BYTES: usize = 8192;

#[derive(Debug, Clone)]
pub struct History {
    entries: Vec<String>,
    file: Option<PathBuf>,
}

impl Default for History {
    fn default() -> Self {
        Self::in_memory()
    }
}

impl History {
    pub fn in_memory() -> Self {
        Self {
            entries: Vec::new(),
            file: None,
        }
    }

    pub fn default_path() -> Option<PathBuf> {
        if let Some(custom) = env::var_os("VEYSH_HISTORY") {
            if !custom.is_empty() {
                return Some(PathBuf::from(custom));
            }
        }
        let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        env::var_os(home_var).map(|h| PathBuf::from(h).join(".veysh_history"))
    }

    pub fn load(path: PathBuf) -> Self {
        let mut entries = Vec::new();
        if let Ok(content) = fs::read_to_string(&path) {
            for line in content.lines() {
                let trimmed = line.trim_end();
                if !trimmed.is_empty() && trimmed.len() <= MAX_ENTRY_BYTES {
                    entries.push(trimmed.to_string());
                }
            }
        }
        if entries.len() > MAX_HISTORY_ENTRIES {
            let drain = entries.len() - MAX_HISTORY_ENTRIES;
            entries.drain(0..drain);
        }
        Self {
            entries,
            file: Some(path),
        }
    }

    pub fn record(&mut self, entry: &str) {
        let clean = entry.trim().replace(['\r', '\n'], " ");
        if clean.is_empty() || clean.len() > MAX_ENTRY_BYTES {
            return;
        }
        if self.entries.last().is_some_and(|last| last == &clean) {
            return;
        }
        self.entries.push(clean);
        if self.entries.len() > MAX_HISTORY_ENTRIES {
            let drain = self.entries.len() - MAX_HISTORY_ENTRIES;
            self.entries.drain(0..drain);
        }
    }

    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    pub fn get(&self, index: usize) -> Option<&str> {
        self.entries.get(index).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn search_reverse(&self, query: &str) -> Option<(usize, &str)> {
        let lower = query.to_lowercase();
        self.entries
            .iter()
            .enumerate()
            .rev()
            .find(|(_, line)| line.to_lowercase().contains(&lower))
            .map(|(idx, line)| (idx, line.as_str()))
    }

    pub fn clear(&mut self) -> Result<()> {
        self.entries.clear();
        if let Some(path) = self.file.clone() {
            if path.exists() {
                fs::write(&path, "")?;
            }
        }
        Ok(())
    }

    pub fn save(&self) -> Result<()> {
        let Some(path) = &self.file else {
            return Ok(());
        };
        save_entries(path, &self.entries)
    }
}

fn save_entries(path: &Path, entries: &[String]) -> Result<()> {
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
    for line in entries {
        writeln!(file, "{line}")?;
    }
    file.sync_all()?;
    Ok(())
}
