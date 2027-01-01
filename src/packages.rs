use crate::error::{format_did_you_mean, Result, VeyshError};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Apt,
    Dnf,
    Pacman,
    Apk,
    Brew,
    Winget,
}

impl Backend {
    pub fn name(self) -> &'static str {
        match self {
            Self::Apt => "apt",
            Self::Dnf => "dnf",
            Self::Pacman => "pacman",
            Self::Apk => "apk",
            Self::Brew => "Homebrew",
            Self::Winget => "WinGet",
        }
    }

    pub fn executable(self) -> &'static str {
        match self {
            Self::Apt => "apt-get",
            Self::Dnf => "dnf",
            Self::Pacman => "pacman",
            Self::Apk => "apk",
            Self::Brew => "brew",
            Self::Winget => "winget",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub executable: &'static str,
    pub args: Vec<String>,
    pub requires_privilege_note: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct PackageEntry {
    pub canonical: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub aliases: &'static [&'static str],
    pub apt: Option<&'static str>,
    pub dnf: Option<&'static str>,
    pub pacman: Option<&'static str>,
    pub apk: Option<&'static str>,
    pub brew: Option<&'static str>,
    pub winget: Option<&'static str>,
    pub version_probe: Option<(&'static str, &'static [&'static str])>,
}

impl PackageEntry {
    pub fn package_for(self, backend: Backend) -> Option<&'static str> {
        match backend {
            Backend::Apt => self.apt,
            Backend::Dnf => self.dnf,
            Backend::Pacman => self.pacman,
            Backend::Apk => self.apk,
            Backend::Brew => self.brew,
            Backend::Winget => self.winget,
        }
    }

    pub fn supported_backends(self) -> Vec<&'static str> {
        let mut list = Vec::new();
        if self.apt.is_some() {
            list.push("apt");
        }
        if self.dnf.is_some() {
            list.push("dnf");
        }
        if self.pacman.is_some() {
            list.push("pacman");
        }
        if self.apk.is_some() {
            list.push("apk");
        }
        if self.brew.is_some() {
            list.push("brew");
        }
        if self.winget.is_some() {
            list.push("winget");
        }
        list
    }
}

pub const REGISTRY: &[PackageEntry] = &[
    PackageEntry {
        canonical: "git",
        description: "Distributed version control system",
        category: "vcs",
        aliases: &[],
        apt: Some("git"),
        dnf: Some("git"),
        pacman: Some("git"),
        apk: Some("git"),
        brew: Some("git"),
        winget: Some("Git.Git"),
        version_probe: Some(("git", &["--version"])),
    },
    PackageEntry {
        canonical: "python",
        description: "Python programming language runtime",
        category: "language",
        aliases: &["python3", "py"],
        apt: Some("python3"),
        dnf: Some("python3"),
        pacman: Some("python"),
        apk: Some("python3"),
        brew: Some("python"),
        winget: Some("Python.Python.3.13"),
        version_probe: Some(("python3", &["--version"])),
    },
    PackageEntry {
        canonical: "nodejs",
        description: "Node.js JavaScript runtime (LTS)",
        category: "language",
        aliases: &["node"],
        apt: Some("nodejs"),
        dnf: Some("nodejs"),
        pacman: Some("nodejs"),
        apk: Some("nodejs"),
        brew: Some("node"),
        winget: Some("OpenJS.NodeJS.LTS"),
        version_probe: Some(("node", &["--version"])),
    },
    PackageEntry {
        canonical: "rust",
        description: "Rust compiler and toolchain",
        category: "language",
        aliases: &["rustc"],
        apt: Some("rustc"),
        dnf: Some("rust"),
        pacman: Some("rust"),
        apk: Some("rust"),
        brew: Some("rust"),
        winget: Some("Rustlang.Rustup"),
        version_probe: Some(("rustc", &["--version"])),
    },
    PackageEntry {
        canonical: "go",
        description: "Go programming language toolchain",
        category: "language",
        aliases: &["golang"],
        apt: Some("golang-go"),
        dnf: Some("golang"),
        pacman: Some("go"),
        apk: Some("go"),
        brew: Some("go"),
        winget: Some("GoLang.Go"),
        version_probe: Some(("go", &["version"])),
    },
    PackageEntry {
        canonical: "curl",
        description: "Command-line HTTP/HTTPS transfer tool",
        category: "network",
        aliases: &[],
        apt: Some("curl"),
        dnf: Some("curl"),
        pacman: Some("curl"),
        apk: Some("curl"),
        brew: Some("curl"),
        winget: Some("cURL.cURL"),
        version_probe: Some(("curl", &["--version"])),
    },
    PackageEntry {
        canonical: "wget",
        description: "Non-interactive network file downloader",
        category: "network",
        aliases: &[],
        apt: Some("wget"),
        dnf: Some("wget"),
        pacman: Some("wget"),
        apk: Some("wget"),
        brew: Some("wget"),
        winget: None,
        version_probe: Some(("wget", &["--version"])),
    },
    PackageEntry {
        canonical: "jq",
        description: "Command-line JSON processor",
        category: "data",
        aliases: &[],
        apt: Some("jq"),
        dnf: Some("jq"),
        pacman: Some("jq"),
        apk: Some("jq"),
        brew: Some("jq"),
        winget: Some("jqlang.jq"),
        version_probe: Some(("jq", &["--version"])),
    },
    PackageEntry {
        canonical: "ripgrep",
        description: "Fast recursive text search tool",
        category: "cli",
        aliases: &["rg"],
        apt: Some("ripgrep"),
        dnf: Some("ripgrep"),
        pacman: Some("ripgrep"),
        apk: Some("ripgrep"),
        brew: Some("ripgrep"),
        winget: Some("BurntSushi.ripgrep.MSVC"),
        version_probe: Some(("rg", &["--version"])),
    },
    PackageEntry {
        canonical: "fd",
        description: "Fast and friendly alternative to find",
        category: "cli",
        aliases: &[],
        apt: Some("fd-find"),
        dnf: Some("fd-find"),
        pacman: Some("fd"),
        apk: Some("fd"),
        brew: Some("fd"),
        winget: Some("sharkdp.fd"),
        version_probe: Some(("fd", &["--version"])),
    },
    PackageEntry {
        canonical: "bat",
        description: "Cat clone with syntax highlighting",
        category: "cli",
        aliases: &[],
        apt: Some("bat"),
        dnf: Some("bat"),
        pacman: Some("bat"),
        apk: Some("bat"),
        brew: Some("bat"),
        winget: Some("sharkdp.bat"),
        version_probe: Some(("bat", &["--version"])),
    },
    PackageEntry {
        canonical: "fzf",
        description: "Interactive fuzzy finder",
        category: "cli",
        aliases: &[],
        apt: Some("fzf"),
        dnf: Some("fzf"),
        pacman: Some("fzf"),
        apk: Some("fzf"),
        brew: Some("fzf"),
        winget: Some("junegunn.fzf"),
        version_probe: Some(("fzf", &["--version"])),
    },
    PackageEntry {
        canonical: "sqlite",
        description: "Embedded SQL database engine and CLI",
        category: "data",
        aliases: &["sqlite3"],
        apt: Some("sqlite3"),
        dnf: Some("sqlite"),
        pacman: Some("sqlite"),
        apk: Some("sqlite"),
        brew: Some("sqlite"),
        winget: Some("SQLite.SQLite"),
        version_probe: Some(("sqlite3", &["--version"])),
    },
    PackageEntry {
        canonical: "cmake",
        description: "Cross-platform build system generator",
        category: "build",
        aliases: &[],
        apt: Some("cmake"),
        dnf: Some("cmake"),
        pacman: Some("cmake"),
        apk: Some("cmake"),
        brew: Some("cmake"),
        winget: Some("Kitware.CMake"),
        version_probe: Some(("cmake", &["--version"])),
    },
    PackageEntry {
        canonical: "make",
        description: "GNU Make build automation tool",
        category: "build",
        aliases: &[],
        apt: Some("make"),
        dnf: Some("make"),
        pacman: Some("make"),
        apk: Some("make"),
        brew: Some("make"),
        winget: Some("GnuWin32.Make"),
        version_probe: Some(("make", &["--version"])),
    },
    PackageEntry {
        canonical: "vim",
        description: "Vi IMproved terminal text editor",
        category: "editor",
        aliases: &[],
        apt: Some("vim"),
        dnf: Some("vim"),
        pacman: Some("vim"),
        apk: Some("vim"),
        brew: Some("vim"),
        winget: Some("vim.vim"),
        version_probe: Some(("vim", &["--version"])),
    },
    PackageEntry {
        canonical: "neovim",
        description: "Hyperextensible Vim-based text editor",
        category: "editor",
        aliases: &["nvim"],
        apt: Some("neovim"),
        dnf: Some("neovim"),
        pacman: Some("neovim"),
        apk: Some("neovim"),
        brew: Some("neovim"),
        winget: Some("Neovim.Neovim"),
        version_probe: Some(("nvim", &["--version"])),
    },
    PackageEntry {
        canonical: "tmux",
        description: "Terminal multiplexer (Unix)",
        category: "cli",
        aliases: &[],
        apt: Some("tmux"),
        dnf: Some("tmux"),
        pacman: Some("tmux"),
        apk: Some("tmux"),
        brew: Some("tmux"),
        winget: None,
        version_probe: Some(("tmux", &["-V"])),
    },
    PackageEntry {
        canonical: "ffmpeg",
        description: "Audio and video processing toolkit",
        category: "media",
        aliases: &[],
        apt: Some("ffmpeg"),
        dnf: Some("ffmpeg"),
        pacman: Some("ffmpeg"),
        apk: Some("ffmpeg"),
        brew: Some("ffmpeg"),
        winget: Some("Gyan.FFmpeg"),
        version_probe: Some(("ffmpeg", &["-version"])),
    },
    PackageEntry {
        canonical: "gh",
        description: "GitHub command-line tool",
        category: "vcs",
        aliases: &["github-cli"],
        apt: Some("gh"),
        dnf: Some("gh"),
        pacman: Some("github-cli"),
        apk: Some("github-cli"),
        brew: Some("gh"),
        winget: Some("GitHub.cli"),
        version_probe: Some(("gh", &["--version"])),
    },
    PackageEntry {
        canonical: "htop",
        description: "Interactive process viewer (Unix)",
        category: "system",
        aliases: &[],
        apt: Some("htop"),
        dnf: Some("htop"),
        pacman: Some("htop"),
        apk: Some("htop"),
        brew: Some("htop"),
        winget: None,
        version_probe: Some(("htop", &["--version"])),
    },
    PackageEntry {
        canonical: "tree",
        description: "Recursive directory listing utility",
        category: "cli",
        aliases: &[],
        apt: Some("tree"),
        dnf: Some("tree"),
        pacman: Some("tree"),
        apk: Some("tree"),
        brew: Some("tree"),
        winget: None,
        version_probe: Some(("tree", &["--version"])),
    },
    PackageEntry {
        canonical: "zip",
        description: "ZIP archive creator",
        category: "archive",
        aliases: &[],
        apt: Some("zip"),
        dnf: Some("zip"),
        pacman: Some("zip"),
        apk: Some("zip"),
        brew: Some("zip"),
        winget: None,
        version_probe: Some(("zip", &["-v"])),
    },
    PackageEntry {
        canonical: "unzip",
        description: "ZIP archive extractor",
        category: "archive",
        aliases: &[],
        apt: Some("unzip"),
        dnf: Some("unzip"),
        pacman: Some("unzip"),
        apk: Some("unzip"),
        brew: Some("unzip"),
        winget: None,
        version_probe: Some(("unzip", &["-v"])),
    },
];

pub fn all_registry_names() -> Vec<&'static str> {
    let mut names = Vec::with_capacity(REGISTRY.len() * 2);
    for entry in REGISTRY {
        names.push(entry.canonical);
        for alias in entry.aliases {
            names.push(*alias);
        }
    }
    names
}

pub fn lookup_package(name: &str) -> Option<&'static PackageEntry> {
    let lower = name.to_lowercase();
    REGISTRY.iter().find(|entry| {
        entry.canonical.eq_ignore_ascii_case(&lower)
            || entry.aliases.iter().any(|a| a.eq_ignore_ascii_case(&lower))
    })
}

fn is_safe_pkg_token(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
}

/// Validates internal registry consistency and security invariants.
pub fn validate_registry() -> Result<()> {
    let mut seen = HashSet::new();
    for entry in REGISTRY {
        if !is_safe_pkg_token(entry.canonical) {
            return Err(VeyshError::package(format!(
                "invalid canonical package name: '{}'",
                entry.canonical
            )));
        }
        if !seen.insert(entry.canonical.to_lowercase()) {
            return Err(VeyshError::package(format!(
                "duplicate registry name: '{}'",
                entry.canonical
            )));
        }
        for alias in entry.aliases {
            if !is_safe_pkg_token(alias) {
                return Err(VeyshError::package(format!(
                    "invalid alias '{alias}' for '{}'",
                    entry.canonical
                )));
            }
            if !seen.insert(alias.to_lowercase()) {
                return Err(VeyshError::package(format!(
                    "duplicate alias '{alias}' in registry"
                )));
            }
        }
        for backend in [
            Backend::Apt,
            Backend::Dnf,
            Backend::Pacman,
            Backend::Apk,
            Backend::Brew,
            Backend::Winget,
        ] {
            if let Some(native_id) = entry.package_for(backend) {
                if !is_safe_pkg_token(native_id) {
                    return Err(VeyshError::package(format!(
                        "unsafe native package id '{native_id}' for {} on {}",
                        entry.canonical,
                        backend.name()
                    )));
                }
            }
        }
    }
    Ok(())
}

pub fn resolve_native_id(
    backend: Backend,
    package: &str,
) -> Result<(&'static PackageEntry, &'static str)> {
    if !is_safe_pkg_token(package) {
        return Err(VeyshError::security(format!(
            "invalid package name '{package}'; only letters, digits, '.', '_', '+', and '-' are allowed"
        )));
    }
    let Some(entry) = lookup_package(package) else {
        let names = all_registry_names();
        let mut err = VeyshError::package(format!(
            "package '{package}' is not in the validated Veysh registry"
        ));
        if let Some(hint) = format_did_you_mean(package, &names) {
            err = err.with_hint(format!(
                "{hint} (run 'list registry' to see all supported packages)"
            ));
        } else {
            err = err.with_hint(
                "run 'list registry' to see supported packages or 'search package QUERY'",
            );
        }
        return Err(err);
    };
    let Some(native_id) = entry.package_for(backend) else {
        let supported = entry.supported_backends().join(", ");
        return Err(VeyshError::package(format!(
            "package '{}' is not mapped for {} (available on: {supported})",
            entry.canonical,
            backend.name()
        )));
    };
    Ok((entry, native_id))
}

pub fn install_plan(backend: Backend, package: &str) -> Result<Plan> {
    let (_, native_id) = resolve_native_id(backend, package)?;
    let (executable, args, priv_note) = match backend {
        Backend::Apt => ("apt-get", vec!["install", native_id], true),
        Backend::Dnf => ("dnf", vec!["install", native_id], true),
        Backend::Pacman => ("pacman", vec!["-S", native_id], true),
        Backend::Apk => ("apk", vec!["add", native_id], true),
        Backend::Brew => ("brew", vec!["install", native_id], false),
        Backend::Winget => (
            "winget",
            vec![
                "install", "--id", native_id, "--exact", "--source", "winget",
            ],
            true,
        ),
    };
    Ok(Plan {
        executable,
        args: args.into_iter().map(str::to_string).collect(),
        requires_privilege_note: priv_note,
    })
}

pub fn uninstall_plan(backend: Backend, package: &str) -> Result<Plan> {
    let (_, native_id) = resolve_native_id(backend, package)?;
    let (executable, args, priv_note) = match backend {
        Backend::Apt => ("apt-get", vec!["remove", native_id], true),
        Backend::Dnf => ("dnf", vec!["remove", native_id], true),
        Backend::Pacman => ("pacman", vec!["-R", native_id], true),
        Backend::Apk => ("apk", vec!["del", native_id], true),
        Backend::Brew => ("brew", vec!["uninstall", native_id], false),
        Backend::Winget => (
            "winget",
            vec![
                "uninstall",
                "--id",
                native_id,
                "--exact",
                "--source",
                "winget",
            ],
            true,
        ),
    };
    Ok(Plan {
        executable,
        args: args.into_iter().map(str::to_string).collect(),
        requires_privilege_note: priv_note,
    })
}

pub fn search_plan(backend: Backend, query: &str) -> Result<Plan> {
    if query.is_empty() || query.starts_with('-') || query.chars().any(char::is_control) {
        return Err(VeyshError::security(format!(
            "invalid search query '{query}'"
        )));
    }
    if !query
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '+' | '-' | ' '))
    {
        return Err(VeyshError::security(format!(
            "search query contains unsupported characters: '{query}'"
        )));
    }
    let (executable, args): (&'static str, Vec<String>) = match backend {
        Backend::Apt => (
            "apt-cache",
            vec!["search".into(), "--".into(), query.into()],
        ),
        Backend::Dnf => ("dnf", vec!["search".into(), query.into()]),
        Backend::Pacman => ("pacman", vec!["-Ss".into(), "--".into(), query.into()]),
        Backend::Apk => ("apk", vec!["search".into(), query.into()]),
        Backend::Brew => ("brew", vec!["search".into(), query.into()]),
        Backend::Winget => ("winget", vec!["search".into(), query.into()]),
    };
    Ok(Plan {
        executable,
        args,
        requires_privilege_note: false,
    })
}

pub fn update_plan(backend: Backend) -> Plan {
    let (executable, args, priv_note): (&'static str, Vec<&'static str>, bool) = match backend {
        Backend::Apt => ("apt-get", vec!["update"], true),
        Backend::Dnf => ("dnf", vec!["check-update"], false),
        Backend::Pacman => ("pacman", vec!["-Sy"], true),
        Backend::Apk => ("apk", vec!["update"], true),
        Backend::Brew => ("brew", vec!["update"], false),
        Backend::Winget => ("winget", vec!["source", "update"], true),
    };
    Plan {
        executable,
        args: args.into_iter().map(str::to_string).collect(),
        requires_privilege_note: priv_note,
    }
}

pub fn list_installed_plan(backend: Backend) -> Plan {
    let (executable, args): (&'static str, Vec<&'static str>) = match backend {
        Backend::Apt => ("dpkg-query", vec!["-W", "-f=${Package}\t${Version}\n"]),
        Backend::Dnf => ("rpm", vec!["-qa"]),
        Backend::Pacman => ("pacman", vec!["-Q"]),
        Backend::Apk => ("apk", vec!["info", "-v"]),
        Backend::Brew => ("brew", vec!["list", "--versions"]),
        Backend::Winget => ("winget", vec!["list"]),
    };
    Plan {
        executable,
        args: args.into_iter().map(str::to_string).collect(),
        requires_privilege_note: false,
    }
}

pub fn version_plan(backend: Backend, package: &str) -> Result<Plan> {
    let (_, native_id) = resolve_native_id(backend, package)?;
    let (executable, args): (&'static str, Vec<String>) = match backend {
        Backend::Apt => (
            "dpkg-query",
            vec![
                "-W".into(),
                "-f=${Package} ${Version}\n".into(),
                native_id.into(),
            ],
        ),
        Backend::Dnf => ("rpm", vec!["-q".into(), native_id.into()]),
        Backend::Pacman => ("pacman", vec!["-Q".into(), native_id.into()]),
        Backend::Apk => ("apk", vec!["info".into(), "-v".into(), native_id.into()]),
        Backend::Brew => (
            "brew",
            vec!["list".into(), "--versions".into(), native_id.into()],
        ),
        Backend::Winget => (
            "winget",
            vec![
                "list".into(),
                "--id".into(),
                native_id.into(),
                "--exact".into(),
                "--source".into(),
                "winget".into(),
            ],
        ),
    };
    Ok(Plan {
        executable,
        args,
        requires_privilege_note: false,
    })
}

pub fn executable_on_path(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    fn is_executable(p: &Path) -> bool {
        let Ok(m) = fs::metadata(p) else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            m.is_file() && m.permissions().mode() & 0o111 != 0
        }
        #[cfg(not(unix))]
        {
            m.is_file()
        }
    }
    let p = Path::new(name);
    let candidates: Vec<PathBuf> = if p.components().count() > 1 || p.is_absolute() {
        vec![p.to_path_buf()]
    } else {
        env::split_paths(&env::var_os("PATH")?)
            .map(|dir| dir.join(p))
            .collect()
    };
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        candidates
            .into_iter()
            .map(|candidate| {
                if candidate.extension().is_none() {
                    candidate.with_extension("exe")
                } else {
                    candidate
                }
            })
            .find(|exe| {
                exe.extension()
                    .and_then(OsStr::to_str)
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                    && is_executable(exe)
            })
    }
    #[cfg(not(windows))]
    {
        candidates
            .into_iter()
            .find(|candidate| is_executable(candidate))
    }
}

pub fn detect_backend() -> Result<Backend> {
    let choices: &[(Backend, &str)] = match env::consts::OS {
        "windows" => &[(Backend::Winget, "winget")],
        "macos" => &[(Backend::Brew, "brew")],
        "linux" => &[
            (Backend::Apt, "apt-get"),
            (Backend::Dnf, "dnf"),
            (Backend::Pacman, "pacman"),
            (Backend::Apk, "apk"),
        ],
        _ => &[],
    };
    choices
        .iter()
        .find(|(_, prog)| executable_on_path(prog).is_some())
        .map(|(backend, _)| *backend)
        .ok_or_else(|| {
            VeyshError::package("no supported native package manager found on PATH").with_hint(
                "supported backends: apt-get, dnf, pacman, apk (Linux), brew (macOS), winget (Windows)",
            )
        })
}
