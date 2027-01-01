# Security

Security is a core design constraint of Veysh — enforced in Rust source, runtime defaults, installers, and CI.

---

## 1. Core Safeguards

- **`#![forbid(unsafe_code)]`:** Zero `unsafe` blocks anywhere in the crate.
- **Zero external runtime crate dependencies:** Root `Cargo.toml` `[dependencies]` is empty — dramatically shrinking the supply-chain attack surface.
- **No shell-string command injection:** Built-ins execute natively in Rust; external binaries run via `Command::new(program).args(args)` directly (never `/bin/sh -c` or `cmd /C`).
- **Non-overwrite defaults:** `init`, `copy`, `move`, `rename`, `create file`, `write`, `compress`, `extract`, and `download` refuse to overwrite existing files by default.
- **Explicit approval (`--apply`):** Destructive or system-changing commands (`remove file`, `replace`, `write`, `install`, `uninstall`, `update packages`) default to preview or refuse overwrite.
- **Zero silent privilege elevation:** Veysh never calls `sudo`, `doas`, `gsudo`, or `runas`.
- **SHA-256 manifest trust pinning:** Untrusted `veysh.toml` files cannot install packages or execute `[tasks]`. Trust is stored by SHA-256 in `~/.veysh_trusted_manifests` (overridable via `VEYSH_TRUST_FILE`), and any edit automatically invalidates trust.
- **Safe ANSI sanitizer (`src/ui.rs`):** `sanitize_ansi_sgr` allows only reset and safe color SGR codes (`0`, standard/bright fg/bg, 256-color, 24-bit RGB `0..=255`), strips cursor control, OSC titles/hyperlinks, DCS/APC/PM/SOS payloads, C1 `\u{9B}`, unsafe SGR modes, and control chars, and guarantees `\x1b[0m` at row end.
- **Hardened parsers & archives:**
  - `MAX_PARSE_DEPTH = 64` in `src/parser.rs`.
  - `MAX_CALL_DEPTH = 32` in `src/interp.rs`.
  - Archive extraction blocks `..` (zip-slip), absolute paths, Windows drive letters, symlinks, hardlinks, device nodes, and bombs (`MAX_TAR_LONG_NAME = 4096`, bounded upfront ZIP allocation, checked arithmetic).
  - `src/toml_lite.rs` enforces 256 KiB, 128 tables, 512 keys, and 256 array element limits.
- **Checksum-verified installers:** `scripts/install.sh` and `scripts/install.ps1` enforce mandatory SHA-256 verification for archives/URLs, HTTPS/TLS 1.2+ only, archive traversal/symlink rejection, and staged `--version` smoke testing before atomic replacement.

---

## 2. Threat Model & Known Non-Goals

- **In scope:** Malicious archives (zip-slip/bombs), untrusted `veysh.toml` repositories, crafted `.vey` scripts (stack/memory DoS), shell-metacharacter injection in arguments, hostile ANSI escape sequences in logo assets, tampered release archives.
- **Not in scope / non-goals:** External programs invoked via `run` or **trusted** manifest tasks run with your normal OS user permissions. Veysh is **not** a container, VM, or OS sandbox. HTTPS downloads delegate to system `curl --proto =https --tlsv1.2 --` to keep TLS out of Veysh's dependency graph.

---

## 3. Automated Security CI Pipeline

Workflow: `.github/workflows/security.yml` (SHA-pinned GitHub Actions, `persist-credentials: false`, checksum-verified CLI binaries):

| Tool | Pinned Version | Checks |
| --- | --- | --- |
| `cargo-audit` | `v0.23.0` | RustSec Advisory DB (`--deny warnings`) |
| `cargo-deny` | `0.22.3` | `advisories`, `licenses`, `bans`, `sources` (`deny.toml`) |
| `cargo-fuzz` | `0.13.2` | 4 isolated libFuzzer + ASan targets (`lexer_parser`, `toml_manifest`, `archive_parsers`, `url_and_version`) |
| `Gitleaks` | `v8.30.1` | Redacted secret scan across full git history |
| `Zizmor` | `v1.34.0` | GitHub Actions workflow security audit |
| `ShellCheck` | `v0.12.0` | `--severity=style` on `scripts/install.sh` |
| `PSScriptAnalyzer` | `1.25.0` | `Error`/`Warning` analysis on `scripts/install.ps1` |
| `Dependabot` | GitHub native | Weekly updates for `cargo` (`/` and `/fuzz`) and `github-actions` |

---

## 4. Reporting a Vulnerability

Never report vulnerabilities in public issues or discussions. Use GitHub's private advisory form:

- https://github.com/kershell/veysh/security/advisories/new

See [`SECURITY.md`](https://github.com/kershell/veysh/blob/main/SECURITY.md) for response targets and scope.
