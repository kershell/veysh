# Roadmap

Current release: **`v0.4.0-beta.1`** (first public beta under `kershell/veysh`, MIT License).

> **Honest Status:** Veysh is **not** yet 1.0 production-ready. This page strictly separates **implemented features** from **tracked upcoming work**.

---

## Implemented (in `v0.4.0-beta.1`)

- Pure-Rust lexer, recursive-descent parser (`MAX_PARSE_DEPTH = 64`), AST, and tree-walking interpreter (`#![forbid(unsafe_code)]`, zero runtime crates).
- Universal commands (files, search/replace, pure-Rust `.tar`/`.tar.gz`/`.gz`/`.zip`, HTTP/HTTPS download, disk/memory/processes, env, portable paths, pipelines, direct OS pipes).
- Validated 24-package registry across `apt-get`, `dnf`, `pacman`, `apk`, Homebrew, and WinGet.
- Universal Workspace (`veysh.toml`), SHA-256 trust pinning, `init`, `doctor`, `setup`, `tasks`, cycle detection, `hash`.
- True-color embedded ANSI logo (`logo.ansi`), dedicated Termux mobile logo (`logo-mobile.ansi`), safe SGR sanitizer, `NO_COLOR` fallback, wrap-safe mobile redraw.
- Simplified zero-elevation installers (`install.sh` with native Termux support + `install.ps1`) with SHA-256 verification, atomic updates, and idempotent `PATH` management.
- Full CI (`ubuntu`, `windows`, `macos`) + 7-tool Security CI (`cargo-audit`, `cargo-deny`, `cargo-fuzz`, `gitleaks`, `zizmor`, `shellcheck`, `PSScriptAnalyzer`) + Dependabot.

---

## Tracked Upcoming Goals (Open Issues)

| Issue | Goal | Labels |
| --- | --- | --- |
| [#1](https://github.com/kershell/veysh/issues/1) | Native Termux/Android package management backend (`pkg` / `apt`) | `enhancement`, `help wanted`, `termux` |
| [#2](https://github.com/kershell/veysh/issues/2) | Reflow contextual help output for narrow mobile terminals | `good first issue`, `enhancement`, `termux` |
| [#3](https://github.com/kershell/veysh/issues/3) | Expand cross-platform installer verification and Termux release packaging | `enhancement`, `help wanted`, `packaging` |
| [#4](https://github.com/kershell/veysh/issues/4) | Benchmark Veysh against Nushell and PowerShell across desktop OSes | `good first issue`, `benchmarks`, `help wanted` |
| [#5](https://github.com/kershell/veysh/issues/5) | Add WinGet and Homebrew packaging manifests | `enhancement`, `packaging`, `help wanted` |
| [#6](https://github.com/kershell/veysh/issues/6) | Implement native Windows interactive raw-mode line editing | `enhancement`, `help wanted`, `cross-platform` |

---

## How to Help

Pick any issue above, share ideas in [GitHub Discussions](https://github.com/kershell/veysh/discussions), or read [Contributing](/guide/contributing) to submit your first PR.
