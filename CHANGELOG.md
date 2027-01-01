# Changelog

All notable changes to Veysh are documented in this file.

## [0.4.0-beta.1] - 2027-01-01

First public beta release under [`kershell/veysh`](https://github.com/kershell/veysh) (MIT license). **Pre-release beta — not yet 1.0 production-ready.**

### Added
- **True-color ANSI Terminal UI**:
  - Embedded exact RGB artwork (`assets/logo.ansi`, `105×57`) and dedicated mobile Termux emblem (`assets/logo-mobile.ansi`, `32×16`), replacing the synthetic cyan-blue gradient.
  - Strict SGR-only ANSI sanitizer (`is_safe_sgr_params`, `sanitize_ansi_sgr`) blocking cursor moves, OSC titles/hyperlinks, DCS/APC/PM/SOS payloads, C1 CSI, unsafe SGR modes, and raw control chars, with guaranteed `\x1b[0m` row resets.
  - Responsive layout tiers, readable `NO_COLOR` fallback, compact path prompt (`veysh ~/Projects >`), wrap-safe multi-row redraw (`LineRenderer`), and interactive-startup-only banner controls (`--banner`, `--no-banner`, `banner [show|reset|off|on]`).
- **Simplified Cross-Platform & Native Termux Installers**:
  - Native Termux/Android detection (`$PREFIX/bin`, `aarch64-linux-android` / `armv7` / `x86_64` / `i686`) alongside Linux (`~/.local/bin`), macOS (`~/.local/bin`), and Windows (`%LOCALAPPDATA%\Programs\veysh\bin`).
  - Safe, idempotent `PATH` management (marked blocks for `bash`, `zsh`, `fish`, `.profile`; User-only `PATH` preserving `REG_EXPAND_SZ` on Windows), atomic staged `--version` smoke testing before replacing installs, and clean uninstall removing only Veysh's managed entries.
  - Added `--print-target`, `--release-dir`, `--binary`, `--from-source`, and `--no-modify-path` flags, plus end-to-end installer tests in CI on Linux, Windows, and macOS.
- **Security CI & Open-Source Community**:
  - Added SHA-pinned `.github/workflows/security.yml` running `cargo-audit`, `cargo-deny`, `cargo-fuzz`, `gitleaks`, `zizmor`, `shellcheck`, and `PSScriptAnalyzer`, plus isolated `fuzz/` targets and parser/archive hardening.
  - Added MIT `LICENSE`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, issue forms (bug report & feature request), PR template, and clean README branding.

### Known Limitations
- Windows interactive raw-mode line editing falls back to line-buffered input.
- Native Termux `pkg`/`apt` package manager backend mapping is not implemented yet.
- HTTPS downloads delegate to system `curl --proto =https --tlsv1.2`.
- WinGet and Homebrew community packaging manifests are not yet published.

## [0.3.0] - 2027-01-01

### Added
- **Universal Workspace (`veysh.toml`)**:
  - Pure-Rust strict TOML subset parser (`src/toml_lite.rs`) with line/column errors and resource limits (256 KiB, 128 tables, 512 keys, 256 array elements).
  - Pure-Rust FIPS 180-4 SHA-256 (`src/crypto.rs`) and `hash FILE` / `veysh hash FILE` command.
  - Workspace manifest engine (`src/workspace.rs`) supporting `[workspace]`, `[env]`, `[tools]` (minimum/semver constraints & optional tools), and `[tasks.<name>]` (`depends_on`, `cwd`, `env`, `commands`).
  - CLI & language commands: `init [--name N] [--apply]`, `doctor`, `setup [--apply] [--trust] [--install]`, `trust`/`untrust`, `tasks`/`list tasks`, `task`/`run task NAME [--preview] [--trust]`, `check tool NAME [VERSION_REQ]`, `load env`, and `tool "NAME" meets ">=VER"` predicates.
  - SHA-256 manifest trust store (`~/.veysh_trusted_manifests`, overridable via `VEYSH_TRUST_FILE`): editing a manifest invalidates trust automatically; preview is default; package installs and task execution require explicit approval; no silent elevation.
  - 3-color DFS task dependency cycle detection with exact cycle chains and topological ordering; task `cwd` confinement and parent `cwd`/`env` restoration.
- **Distribution & Installation**:
  - Manual (`workflow_dispatch`) `.github/workflows/release.yml` building native release binaries and `SHA256SUMS.txt` for Linux, macOS, and Windows (x86_64 and ARM64) as workflow artifacts without auto-publishing or changing visibility.
  - Checksum-verified POSIX installer (`scripts/install.sh`) and PowerShell installer (`scripts/install.ps1`) with safe archive path validation and uninstall support.
- **Benchmarks, Docs & Tests**:
  - Added `benchmarks/bench.py` and real measured results in `benchmarks/RESULTS.md` comparing Veysh vs GNU Bash 5.3.20 (including true per-process `VmHWM`/`VmRSS`).
  - Added `docs/language.md`, self-hosted `examples/veysh.toml`, and `tests/workspace.rs`.

## [0.2.0] - 2027-01-01

### Added
- Dedicated lexer, AST parser, and tree-walking interpreter with variables, strings, integers, booleans, lists, conditions, loops, functions, `load`, and readable errors with suggestions.
- Universal commands (`create file`, `write`, `append`, `move`, `rename`, `search`/`grep`, `replace`, pure-Rust `.tar`/`.tar.gz`/`.gz`/`.zip`, `download`, `disk usage`, `memory usage`, `processes`, scoped `env`, `path`, structured pipelines + direct OS pipes).
- Validated 24-package cross-platform registry across `apt-get`, `dnf`, `pacman`, `apk`, Homebrew, and WinGet.
- Autocomplete, ANSI syntax highlighting (`NO_COLOR`-aware), persistent history, contextual help, and Unix raw-mode REPL.
- Verified green GitHub Actions CI across `ubuntu-latest`, `windows-latest`, and `macos-latest` (`c38d63b`).

## [0.1.0] - 2027-01-01

### Added
- Initial native prototype in Rust with basic English-like commands and native `install` preview/apply adapter.
