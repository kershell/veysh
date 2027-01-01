//! Native cross-platform system inspection (`disk usage`, `memory usage`, `processes`).
//! Reads `/proc` directly on Linux with safe subprocess fallbacks on macOS and Windows.
//! Zero `unsafe` code, zero shell-string command execution.

use crate::error::{Result, VeyshError};
use crate::fs_ops::format_bytes;
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskReport {
    pub path: String,
    pub total_bytes: u64,
    pub files: u64,
    pub dirs: u64,
    pub top_entries: Vec<(String, u64)>,
    pub fs_total_bytes: Option<u64>,
    pub fs_used_bytes: Option<u64>,
    pub fs_free_bytes: Option<u64>,
}

impl DiskReport {
    pub fn format_lines(&self) -> Vec<String> {
        let mut lines = vec![
            format!("Path: {}", self.path),
            format!(
                "Size: {} ({} files, {} folders)",
                format_bytes(self.total_bytes),
                self.files,
                self.dirs
            ),
        ];
        if let (Some(total), Some(used), Some(free)) =
            (self.fs_total_bytes, self.fs_used_bytes, self.fs_free_bytes)
        {
            lines.push(format!(
                "Filesystem: {} total, {} used, {} free",
                format_bytes(total),
                format_bytes(used),
                format_bytes(free)
            ));
        }
        if !self.top_entries.is_empty() {
            lines.push("Largest entries:".into());
            for (name, bytes) in self.top_entries.iter().take(10) {
                lines.push(format!("  {:>10}  {name}", format_bytes(*bytes)));
            }
        }
        lines
    }
}

fn dir_size(root: &Path) -> Result<(u64, u64, u64)> {
    let meta = fs::symlink_metadata(root)?;
    if meta.file_type().is_symlink() {
        return Ok((0, 0, 0));
    }
    if meta.is_file() {
        return Ok((meta.len(), 1, 0));
    }
    let mut total = 0u64;
    let mut files = 0u64;
    let mut dirs = 1u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read_dir) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in read_dir.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                dirs += 1;
                stack.push(entry.path());
            } else if kind.is_file() {
                files += 1;
                if let Ok(m) = entry.metadata() {
                    total = total.saturating_add(m.len());
                }
            }
        }
    }
    Ok((total, files, dirs))
}

pub fn disk_usage(path: &Path) -> Result<DiskReport> {
    let meta = fs::symlink_metadata(path)?;
    let (total_bytes, files, dirs) = dir_size(path)?;
    let mut top_entries = Vec::new();
    if meta.is_dir() {
        if let Ok(read_dir) = fs::read_dir(path) {
            for entry in read_dir.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if let Ok((bytes, _, _)) = dir_size(&entry.path()) {
                    top_entries.push((name, bytes));
                }
            }
        }
        top_entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    }
    let (fs_total_bytes, fs_used_bytes, fs_free_bytes) = filesystem_space(path);
    Ok(DiskReport {
        path: path.display().to_string(),
        total_bytes,
        files,
        dirs,
        top_entries,
        fs_total_bytes,
        fs_used_bytes,
        fs_free_bytes,
    })
}

fn filesystem_space(path: &Path) -> (Option<u64>, Option<u64>, Option<u64>) {
    #[cfg(unix)]
    {
        let Ok(out) = Command::new("df").args(["-k", "--"]).arg(path).output() else {
            return (None, None, None);
        };
        if !out.status.success() {
            return (None, None, None);
        }
        let text = String::from_utf8_lossy(&out.stdout);
        parse_df_k(&text)
    }
    #[cfg(windows)]
    {
        let raw_path = path.to_string_lossy();
        let trimmed = raw_path.strip_prefix(r"\\?\").unwrap_or(&raw_path);
        let drive = trimmed
            .chars()
            .next()
            .filter(|c| c.is_ascii_alphabetic())
            .map(|c| c.to_ascii_uppercase().to_string());
        let Some(letter) = drive else {
            return (None, None, None);
        };
        let Ok(out) = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "$d = [System.IO.DriveInfo]::new($env:VEYSH_DRIVE); Write-Output \"$($d.TotalSize) $($d.AvailableFreeSpace)\"",
            ])
            .env("VEYSH_DRIVE", format!("{letter}:"))
            .output()
        else {
            return (None, None, None);
        };
        if !out.status.success() {
            return (None, None, None);
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut parts = text.split_whitespace();
        let total = parts.next().and_then(|s| s.parse::<u64>().ok());
        let free = parts.next().and_then(|s| s.parse::<u64>().ok());
        let used = match (total, free) {
            (Some(t), Some(f)) => Some(t.saturating_sub(f)),
            _ => None,
        };
        (total, used, free)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        (None, None, None)
    }
}

pub fn parse_df_k(output: &str) -> (Option<u64>, Option<u64>, Option<u64>) {
    // Handles wrapped lines when device path is long.
    let mut nums = Vec::new();
    for line in output.lines().skip(1) {
        for field in line.split_whitespace() {
            if let Ok(n) = field.parse::<u64>() {
                nums.push(n);
            }
            if nums.len() >= 3 {
                break;
            }
        }
        if nums.len() >= 3 {
            break;
        }
    }
    if nums.len() >= 3 {
        (
            Some(nums[0].saturating_mul(1024)),
            Some(nums[1].saturating_mul(1024)),
            Some(nums[2].saturating_mul(1024)),
        )
    } else {
        (None, None, None)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryReport {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub swap_total_bytes: Option<u64>,
    pub swap_free_bytes: Option<u64>,
}

impl MemoryReport {
    pub fn format_lines(&self) -> Vec<String> {
        let pct = if self.total_bytes > 0 {
            (self.used_bytes as f64 / self.total_bytes as f64) * 100.0
        } else {
            0.0
        };
        let mut lines = vec![
            format!("Total:     {}", format_bytes(self.total_bytes)),
            format!("Used:      {} ({pct:.1}%)", format_bytes(self.used_bytes)),
            format!("Available: {}", format_bytes(self.available_bytes)),
        ];
        if let (Some(st), Some(sf)) = (self.swap_total_bytes, self.swap_free_bytes) {
            if st > 0 {
                lines.push(format!(
                    "Swap:      {} used / {} total",
                    format_bytes(st.saturating_sub(sf)),
                    format_bytes(st)
                ));
            }
        }
        lines
    }
}

pub fn parse_proc_meminfo(content: &str) -> Result<MemoryReport> {
    let mut mem_total_kb = None;
    let mut mem_avail_kb = None;
    let mut mem_free_kb = None;
    let mut swap_total_kb = None;
    let mut swap_free_kb = None;

    for line in content.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let val = rest
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<u64>().ok());
        match key.trim() {
            "MemTotal" => mem_total_kb = val,
            "MemAvailable" => mem_avail_kb = val,
            "MemFree" => mem_free_kb = val,
            "SwapTotal" => swap_total_kb = val,
            "SwapFree" => swap_free_kb = val,
            _ => {}
        }
    }
    let total = mem_total_kb
        .ok_or_else(|| VeyshError::runtime("MemTotal missing from /proc/meminfo"))?
        .saturating_mul(1024);
    let avail = mem_avail_kb
        .or(mem_free_kb)
        .unwrap_or(0)
        .saturating_mul(1024);
    let used = total.saturating_sub(avail);
    Ok(MemoryReport {
        total_bytes: total,
        available_bytes: avail,
        used_bytes: used,
        swap_total_bytes: swap_total_kb.map(|v| v.saturating_mul(1024)),
        swap_free_bytes: swap_free_kb.map(|v| v.saturating_mul(1024)),
    })
}

pub fn memory_usage() -> Result<MemoryReport> {
    if cfg!(target_os = "linux") || cfg!(target_os = "android") {
        let content = fs::read_to_string("/proc/meminfo")?;
        return parse_proc_meminfo(&content);
    }
    if cfg!(target_os = "macos") {
        let total_out = Command::new("sysctl").args(["-n", "hw.memsize"]).output()?;
        if !total_out.status.success() {
            return Err(VeyshError::runtime("failed to query hw.memsize via sysctl"));
        }
        let total_bytes = String::from_utf8_lossy(&total_out.stdout)
            .trim()
            .parse::<u64>()
            .map_err(|_| VeyshError::runtime("invalid hw.memsize output"))?;
        let vm_out = Command::new("vm_stat").output()?;
        let vm_text = String::from_utf8_lossy(&vm_out.stdout);
        let page_size = vm_text
            .lines()
            .next()
            .and_then(|l| l.split("page size of ").nth(1))
            .and_then(|r| r.split_whitespace().next())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(4096);
        let parse_pages = |label: &str| -> u64 {
            vm_text
                .lines()
                .find(|l| l.starts_with(label))
                .and_then(|l| l.split(':').nth(1))
                .and_then(|r| r.trim().trim_end_matches('.').parse::<u64>().ok())
                .unwrap_or(0)
        };
        let free_pages = parse_pages("Pages free")
            + parse_pages("Pages inactive")
            + parse_pages("Pages speculative");
        let avail = free_pages.saturating_mul(page_size).min(total_bytes);
        return Ok(MemoryReport {
            total_bytes,
            available_bytes: avail,
            used_bytes: total_bytes.saturating_sub(avail),
            swap_total_bytes: None,
            swap_free_bytes: None,
        });
    }
    if cfg!(windows) {
        let out = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "$os = Get-CimInstance Win32_OperatingSystem; Write-Output \"$($os.TotalVisibleMemorySize) $($os.FreePhysicalMemory)\"",
            ])
            .output()?;
        if !out.status.success() {
            return Err(VeyshError::runtime("failed to query Windows memory info"));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut parts = text.split_whitespace();
        let total_kb = parts
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| VeyshError::runtime("invalid Windows memory output"))?;
        let free_kb = parts
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let total = total_kb.saturating_mul(1024);
        let avail = free_kb.saturating_mul(1024);
        return Ok(MemoryReport {
            total_bytes: total,
            available_bytes: avail,
            used_bytes: total.saturating_sub(avail),
            swap_total_bytes: None,
            swap_free_bytes: None,
        });
    }
    Err(VeyshError::runtime(
        "memory usage inspection is not supported on this OS",
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub rss_kb: Option<u64>,
}

impl ProcessEntry {
    pub fn format_line(&self) -> String {
        match self.rss_kb {
            Some(kb) => format!(
                "{:>7}  {:>10}  {}",
                self.pid,
                format_bytes(kb * 1024),
                self.name
            ),
            None => format!("{:>7}  {:>10}  {}", self.pid, "-", self.name),
        }
    }
}

pub fn list_processes() -> Result<Vec<ProcessEntry>> {
    if cfg!(target_os = "linux") || cfg!(target_os = "android") {
        if let Ok(entries) = read_proc_processes() {
            if !entries.is_empty() {
                return Ok(entries);
            }
        }
    }
    #[cfg(windows)]
    {
        let out = Command::new("tasklist")
            .args(["/FO", "CSV", "/NH"])
            .output()?;
        if !out.status.success() {
            return Err(VeyshError::runtime("tasklist failed"));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut list = Vec::new();
        for line in text.lines() {
            let fields: Vec<&str> = line.split("\",\"").map(|s| s.trim_matches('"')).collect();
            if fields.len() >= 2 {
                if let Ok(pid) = fields[1].parse::<u32>() {
                    let rss_kb = fields.get(4).and_then(|s| {
                        let digits: String = s.chars().filter(char::is_ascii_digit).collect();
                        digits.parse::<u64>().ok()
                    });
                    list.push(ProcessEntry {
                        pid,
                        name: fields[0].to_string(),
                        rss_kb,
                    });
                }
            }
        }
        list.sort_by_key(|p| p.pid);
        Ok(list)
    }
    #[cfg(not(windows))]
    {
        let out = Command::new("ps")
            .args(["-e", "-o", "pid=,rss=,comm="])
            .output()?;
        if !out.status.success() {
            let fallback = Command::new("ps").args(["-e"]).output()?;
            let text = String::from_utf8_lossy(&fallback.stdout);
            let list = text
                .lines()
                .skip(1)
                .filter_map(|l| {
                    let mut p = l.split_whitespace();
                    let pid = p.next()?.parse::<u32>().ok()?;
                    let name = p.last()?.to_string();
                    Some(ProcessEntry {
                        pid,
                        name,
                        rss_kb: None,
                    })
                })
                .collect();
            return Ok(list);
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut list = Vec::new();
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let Some(pid) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            let rss_kb = parts.next().and_then(|s| s.parse::<u64>().ok());
            let name = parts.collect::<Vec<_>>().join(" ");
            if !name.is_empty() {
                list.push(ProcessEntry { pid, name, rss_kb });
            }
        }
        list.sort_by_key(|p| p.pid);
        Ok(list)
    }
}

fn read_proc_processes() -> Result<Vec<ProcessEntry>> {
    let mut list = Vec::new();
    for entry in fs::read_dir("/proc")? {
        let Ok(entry) = entry else {
            continue;
        };
        let fname = entry.file_name();
        let Ok(pid) = fname.to_string_lossy().parse::<u32>() else {
            continue;
        };
        let comm_path = entry.path().join("comm");
        let name = match fs::read_to_string(comm_path) {
            Ok(s) => s.trim().to_string(),
            Err(_) => continue,
        };
        let rss_kb = fs::read_to_string(entry.path().join("status"))
            .ok()
            .and_then(|status| {
                status
                    .lines()
                    .find(|l| l.starts_with("VmRSS:"))
                    .and_then(|l| l.split_whitespace().nth(1))
                    .and_then(|s| s.parse::<u64>().ok())
            });
        list.push(ProcessEntry { pid, name, rss_kb });
    }
    list.sort_by_key(|p| p.pid);
    Ok(list)
}
