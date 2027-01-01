# Security Policy

## Supported Versions

Veysh is currently in **public beta (`v0.4.0-beta.1`)** and is **not yet 1.0 production-ready**. Security fixes target the latest beta release on `main`:

| Version | Supported |
| --- | --- |
| `0.4.x-beta` | Yes |
| `< 0.4.0-beta.1` | No |

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues, pull requests, or discussions.**

Use GitHub's private vulnerability reporting form:

- https://github.com/kershell/veysh/security/advisories/new

When reporting, please include:

- Affected version and platform (OS, architecture, terminal)
- Minimal reproduction steps or proof-of-concept input
- Expected vs actual security behavior and impact

We aim to acknowledge reports within **72 hours** and share an initial assessment or remediation plan within **7 days**. Coordinated disclosure is appreciated so users receive fixes before public details are published.

## Security Model & Scope

Veysh enforces the following safeguards:

- `#![forbid(unsafe_code)]` across the entire crate and zero external runtime dependencies.
- Strict argv-only execution (`Command::new`) isolated from built-in commands — no shell-string interpolation or injection.
- SHA-256 manifest trust pinning (`~/.veysh_trusted_manifests`) — untrusted `veysh.toml` manifests never install packages or run tasks.
- Non-overwrite defaults across file, archive, init, and download operations.
- Safe ANSI SGR color sanitizer (`src/ui.rs`) blocking cursor control, OSC titles/hyperlinks, DCS/APC/PM/SOS payloads, unsafe SGR modes, and raw control characters.
- Path traversal (`..`), symlink/hardlink, and size/depth limits in archive extraction, manifest parsing, and parser recursion.
- Checksum-verified installers (`scripts/install.sh` and `scripts/install.ps1`) with zero silent privilege elevation and safe staging checks.

## Known Non-Goals

- External programs invoked via `run` or trusted tasks execute with the user's normal OS privileges; Veysh is **not** a container or OS sandbox.
- HTTPS downloads currently delegate to system `curl --proto =https --tlsv1.2` rather than bundling a TLS stack.

## Automated Security Checks

Every push and pull request runs `.github/workflows/security.yml` using SHA-pinned GitHub Actions and checksum-verified tools: `cargo-audit`, `cargo-deny`, `cargo-fuzz`, `gitleaks`, `zizmor`, `shellcheck`, and `PSScriptAnalyzer`. See [docs/security.md](docs/security.md) for details.
