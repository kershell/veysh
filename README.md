# Veysh

<p align="center">
  <img src="assets/veysh-wordmark.png" alt="Veysh — One shell. Every OS." width="640">
</p>

<p align="center">
  <a href="https://github.com/kershell/veysh/actions/workflows/ci.yml"><img src="https://github.com/kershell/veysh/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/kershell/veysh/actions/workflows/security.yml"><img src="https://github.com/kershell/veysh/actions/workflows/security.yml/badge.svg" alt="Security"></a>
  <a href="https://kershell.github.io/veysh/"><img src="https://img.shields.io/badge/docs-kershell.github.io%2Fveysh-a85d00.svg" alt="Documentation Website"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a>
  <a href="https://github.com/kershell/veysh/releases/tag/v0.4.0-beta.1"><img src="https://img.shields.io/badge/release-v0.4.0--beta.1-orange.svg" alt="Pre-release: v0.4.0-beta.1"></a>
</p>

<p align="center">
  <a href="https://kershell.github.io/veysh/"><b>Documentation Website</b></a> ·
  <a href="https://kershell.github.io/veysh/learn/"><b>Learn Veysh (Free Mini-Course)</b></a> ·
  <a href="https://kershell.github.io/veysh/guide/installation"><b>Installation</b></a> ·
  <a href="https://kershell.github.io/veysh/guide/commands"><b>Command Reference</b></a> ·
  <a href="https://github.com/kershell/veysh/wiki"><b>Wiki</b></a>
</p>

**One shell. One workspace. Every OS.** A fast, secure, English-like native command language and universal workspace manager written in pure Rust (`#![forbid(unsafe_code)]`, zero external runtime crate dependencies) for Windows, Linux, macOS, and Termux — no WSL, virtual machines, or AI services required.

> **Status: v0.4.0-beta.1 (first public beta — not yet 1.0 production-ready).** Veysh is a portable command interpreter and workspace tool under active development, not a kernel, full Bash interpreter, or OS sandbox. Expect rough edges and breaking refinements before 1.0.

## Highlights

- **Interactive terminal UI:** Embedded true-color RGB ANSI emblem (`assets/logo.ansi`), dedicated mobile Termux logo (`assets/logo-mobile.ansi`), strict SGR-only color sanitization, `NO_COLOR` fallback, compact path prompt (`veysh ~/Projects >`), wrap-safe redraw for mobile terminals, live syntax highlighting, columned Tab completion, persistent history, and `Ctrl+R` reverse search.
- **Readable English-like language:** Variables, strings, integers, booleans, lists, conditions, loops, functions, `load`, clear line-numbered errors with hints, and `.vey` scripts.
- **Universal workspace (`veysh.toml`):** Cross-platform manifest for folders, env vars, minimum tool versions, SHA-256 trust pinning, dry-run-by-default setup, and dependency-ordered tasks with cycle detection.
- **Built-in utilities (zero runtime crates):** File lifecycle ops, search/replace, pure-Rust `.tar`/`.tar.gz`/`.gz`/`.zip` (RFC 1951 DEFLATE, zip-slip protected), SHA-256 hashing, HTTP/HTTPS download, system info, scoped env/path ops, structured pipelines, and direct OS pipes.
- **Safe installation:** Zero-elevation installers for Windows, Linux, macOS, and native Termux with SHA-256 verification, staged `--version` smoke testing, idempotent `PATH` setup, and clean uninstall.

## Quick start

After a one-time install, open any terminal and type `veysh` to launch the interactive shell and welcome screen immediately (no need to `cd` into the repository or run Cargo). No `sudo` or administrator privileges are required.

| Platform | Default user executable directory | PATH behavior |
| --- | --- | --- |
| **Linux / macOS** | `~/.local/bin/veysh` | Safely appends a marked block to `.zshrc` / `.bashrc` / `.bash_profile` / `config.fish` / `.profile` only if missing |
| **Termux (Android)** | `$PREFIX/bin/veysh` (`/data/data/com.termux/files/usr/bin/veysh`) | Already on Termux's default `PATH`; no shell config edits needed |
| **Windows** | `%LOCALAPPDATA%\Programs\veysh\bin\veysh.exe` | Safely adds to User `PATH` (never Machine `PATH`), preserving `%VAR%` entries and preventing duplicates |

### Install from the `v0.4.0-beta.1` pre-release

Download the archive matching your platform and `SHA256SUMS.txt` (or `<archive>.sha256`) from [GitHub Releases](https://github.com/kershell/veysh/releases/tag/v0.4.0-beta.1), then run:

```sh
# Linux / macOS / Termux (auto-detects OS & arch, verifies SHA-256)
sh scripts/install.sh --release-dir ./downloads
```

```powershell
# Windows PowerShell (auto-detects x86_64/ARM64, verifies SHA-256)
.\scripts\install.ps1 -ReleaseDir .\downloads
```

Or install a specific archive, local binary, or build from source:

```sh
# Verified archive (Linux / macOS / Termux)
sh scripts/install.sh --archive veysh-v0.4.0-beta.1-<target>.tar.gz --sha256 veysh-v0.4.0-beta.1-<target>.tar.gz.sha256

# Local precompiled binary
sh scripts/install.sh --binary path/to/veysh

# Native build & install from a local clone (Rust 1.81+)
sh scripts/install.sh --from-source .
```

```powershell
# Windows verified archive or local binary
.\scripts\install.ps1 -Archive .\veysh-v0.4.0-beta.1-<target>.zip -Sha256File .\veysh-v0.4.0-beta.1-<target>.zip.sha256
.\scripts\install.ps1 -Binary .\target\release\veysh.exe
```

### Update or uninstall cleanly

- **Update:** Re-run the installer command. It verifies the staged binary runs (`--version`) before atomically replacing the old binary, and never duplicates `PATH` entries.
- **Uninstall:** `sh scripts/install.sh --uninstall` (Linux/macOS/Termux) or `.\scripts\install.ps1 -Uninstall` (Windows). Removes the binary and only Veysh's managed `PATH` entry, leaving all other shell settings untouched.
- **Inspect detected target:** `sh scripts/install.sh --print-target` or `.\scripts\install.ps1 -PrintTarget`.
- **Opt out of PATH edits:** pass `--no-modify-path` (POSIX/Termux) or `-NoModifyPath` (Windows).

*(Interactive banner controls: `veysh --banner`, `veysh --no-banner`, `banner reset`, `banner off`, `banner on`. Banners are never emitted in `-c`, scripts, piped output, or CI.)*

## Universal Workspace (`veysh.toml`)

Configure the same project on Windows, Linux, macOS, and Termux with one manifest:

```sh
veysh init --name "my-app"    # Create starter veysh.toml (non-overwrite)
veysh doctor                  # Check manifest, tools, versions, folders, env & tasks
veysh setup                   # Preview folders, env & native install plans (no changes)
veysh setup --apply           # Create folders & load [env] idempotently
veysh trust                   # Record SHA-256 trust for current veysh.toml
veysh setup --apply --install # Explicitly install missing required tools
veysh tasks                   # List named tasks and dependencies
veysh task verify --preview   # Preview dependency order & commands without running
veysh task verify             # Run trusted task (with cycle detection)
veysh hash Cargo.toml         # Compute pure-Rust SHA-256 checksum
```

See [examples/veysh.toml](examples/veysh.toml) for a self-hosted manifest and [docs/language.md](docs/language.md) for the complete language and manifest specification.

## Language & Commands

```text
set name to "Junaid"
if tool "python" meets ">=3.11"
    say "Python is ready on $os ($arch)"
elif python is missing
    install python
end

for file in files ending with ".txt"
    print file
end

load "examples/helpers.vey"
run task verify --preview
```

Other CLI modes: `veysh`, `veysh -c COMMAND`, `veysh FILE.vey [ARGS...]`, `veysh --check FILE.vey`, `veysh --highlight FILE.vey`, `veysh --help [TOPIC]`, `veysh --version`.

| Area | Highlights |
| --- | --- |
| Workspace | `init`, `doctor`, `setup [--apply] [--trust] [--install]`, `trust`/`untrust`, `tasks`, `task`/`run task`, `check tool`, `load env`, `hash` |
| Files & Text | `create folder/file`, `write [--apply]`, `append ... to file`, `read`, `copy`, `move`, `rename`, `remove file [--apply]`, `find files`, `search`/`grep`, `replace [--apply]` |
| Archives (pure Rust) | `compress` / `extract` for `.tar`, `.tar.gz`, `.tgz`, `.gz`, `.zip` (RFC 1951 DEFLATE, zip-slip protected) |
| Network | `download URL to DEST [--preview]` (`http://` native TCP; `https://` via system `curl --proto =https --tlsv1.2`) |
| System & Env | `disk usage`/`du`, `memory usage`/`free`, `show running processes`/`ps`, scoped `env`/`set env`/`unset`, `path` helpers |
| Packages | `install`, `uninstall`, `update packages`, `search package`, `list installed`, `list registry`, `package info`, `version` across `apt-get`, `dnf`, `pacman`, `apk`, Homebrew, and WinGet |
| Pipelines | `where`, `filter`, `sort [-r]`, `reverse`, `unique`, `count`/`wc`, `head`, `tail`, `upper`, `lower`, `trim`, plus direct OS pipes between `run` commands |

Familiar Bash alias subset: `echo`, `pwd`, `cd`, `ls [-a|-l|-la]`, `mkdir [-p]`, `touch`, `cat`, `cp`, `mv`, `rm`, `grep [-i]`, `wc [-l|-w|-c]`, `du`, `free`, `ps`, `uniq`, `source`. This is **not** full Bash compatibility.

## Performance (Real Measured Results)

Measured on `aarch64` Android 13 (Termux, kernel `4.19.191+`, `rustc 1.100.1`, binary size `2.20 MiB` on v0.3.0) against `GNU bash 5.3.20` (`nu` is not installed on this host). Full methodology and caveats in [benchmarks/RESULTS.md](benchmarks/RESULTS.md):

| Workload | Veysh (median) | Bash (median) |
| --- | ---: | ---: |
| Cold startup (`-c "say ok"` / `-c "echo ok"`) | 10.38 ms | 12.44 ms |
| Loop 1..1000 sum | 11.70 ms | 19.92 ms |
| File ops (50x create/find/copy/remove) | 34.40 ms | 1399.03 ms |
| Search + count (5,000 lines) | 11.66 ms | 19.20 ms (`grep -c`) |
| True per-process `VmHWM` / `VmRSS` | 2,948 kB | 3,360 kB |

## Safety & Security

- `#![forbid(unsafe_code)]` across the entire crate; **zero external runtime crate dependencies**.
- Untrusted `veysh.toml` manifests never install software or execute task commands; trust is pinned by SHA-256 in `~/.veysh_trusted_manifests` (editing the manifest automatically invalidates trust).
- Manifest validation enforces relative paths only (rejects `..`, absolute paths, Windows drive letters), strict resource limits, safe env/package names, pre-parsed task commands, and 3-color DFS cycle detection.
- Non-overwrite defaults across `init`, `copy`, `move`, `rename`, `create file`, `write`, `compress`, `extract`, and `download`.
- Strict SGR-only ANSI color sanitizer protecting terminal output from escape injection.
- Direct `Command::new` argv execution isolated from built-ins — zero shell-string command injection, zero silent privilege elevation.
- Security CI (`.github/workflows/security.yml`) runs SHA-pinned, checksum-verified `cargo-audit`, `cargo-deny`, `cargo-fuzz`, `gitleaks`, `zizmor`, `shellcheck`, and `PSScriptAnalyzer`. See [SECURITY.md](SECURITY.md) and [docs/security.md](docs/security.md).

## Known Limitations

- **Windows interactive line editing:** Unix TTYs get live syntax highlighting, Tab completion, and `Ctrl+R` via a safe `stty` RAII guard; Windows and non-TTY streams fall back to line-buffered input with persistent history and multi-line blocks.
- **Android/Termux package backend:** `detect_backend()` maps `linux`, `macos`, and `windows`; native Termux `pkg`/`apt` mapping is tracked as an open issue.
- **HTTPS downloads:** Delegate to system `curl` (`--proto =https --tlsv1.2`) to preserve zero TLS dependencies.
- **Nushell / PowerShell / desktop benchmarks:** Currently only Termux `aarch64` vs GNU Bash is recorded.
- **WinGet / Homebrew packaging:** Community packaging manifests are not yet published.
- **Unsandboxed `run`:** External executables and commands in trusted tasks are not sandboxed.

## Community & Contributing

<p align="center">
  <img src="assets/veysh-symbol.png" alt="Veysh emblem" width="96">
</p>

Everyone is welcome to contribute to Veysh!

- [Contributing Guide](CONTRIBUTING.md) — build/test workflow, design rules, and pull request checklist
- [Code of Conduct](CODE_OF_CONDUCT.md) — Contributor Covenant v2.1
- [Security Policy](SECURITY.md) — private vulnerability reporting & security model
- [Issues](https://github.com/kershell/veysh/issues) — bug reports, feature requests, `good first issue` tasks
- [Discussions](https://github.com/kershell/veysh/discussions) — questions, ideas, and design feedback

## Documentation

- **[Documentation Website (GitHub Pages)](https://kershell.github.io/veysh/)** — Searchable VitePress docs, dark/light modes, interactive command preview, benchmarks, and security reference
- **[Learn Veysh Mini-Course](https://kershell.github.io/veysh/learn/)** — 8 hands-on lessons + cross-platform capstone project
- **[GitHub Wiki](https://github.com/kershell/veysh/wiki)** — Mirror of the documentation and course in Wiki format
- [docs/language.md](docs/language.md) — Language & `veysh.toml` manifest reference
- [docs/security.md](docs/security.md) — Security CI pipeline, pinned tool versions & audit details
- [benchmarks/RESULTS.md](benchmarks/RESULTS.md) — Reproducible benchmark results
- [CHANGELOG.md](CHANGELOG.md) — Release history

## License

Veysh is released under the [MIT License](LICENSE).

---

<p align="center">
  <sub>by</sub><br>
  <a href="https://github.com/kershell">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="assets/kershell-logo-dark.png">
      <source media="(prefers-color-scheme: light)" srcset="assets/kershell-logo.png">
      <img src="assets/kershell-logo.png" alt="Kershell" width="180">
    </picture>
  </a>
</p>
