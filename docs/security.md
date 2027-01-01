# Security Pipeline & Audit Results

All security tools are **development/CI-only** — none are bundled into the `veysh` executable or added to root runtime dependencies (`Cargo.toml` `[dependencies]` remains empty, `#![forbid(unsafe_code)]`).

## Integrated Tools (Pinned & Checksum-Verified)

Workflow: [`.github/workflows/security.yml`](../.github/workflows/security.yml) (runs on `push` to `main`, `pull_request`, weekly cron, and `workflow_dispatch`). Every downloaded binary archive is verified against a pinned SHA-256 digest before extraction or execution, and every GitHub Action is pinned to a full 40-char commit SHA with `persist-credentials: false`.

| Tool | Pinned Version | Verification | Config / Target |
| --- | --- | --- | --- |
| `cargo-audit` | `v0.23.0` | SHA-256 verified (`musl` binary) | RustSec Advisory DB (`--deny warnings`) |
| `cargo-deny` | `0.22.3` | SHA-256 verified (`musl` binary) | [`deny.toml`](../deny.toml) (`advisories licenses bans sources`) |
| `cargo-fuzz` | `0.13.2` | SHA-256 verified + Rust `nightly` | Isolated [`fuzz/`](../fuzz/Cargo.toml) workspace (`--target x86_64-unknown-linux-gnu`) |
| `Gitleaks` | `v8.30.1` | SHA-256 verified | [`.gitleaks.toml`](../.gitleaks.toml) (`gitleaks git --redact --verbose .`) |
| `Zizmor` | `v1.34.0` | SHA-256 verified | `zizmor --offline --min-severity low .github/workflows` |
| `ShellCheck` | `v0.12.0` | SHA-256 verified | `shellcheck --severity=style scripts/install.sh` |
| `PSScriptAnalyzer` | `1.25.0` | PowerShell Gallery pinned version | `scripts/install.ps1` (`Error`, `Warning`) |
| `Dependabot` | GitHub native | [`.github/dependabot.yml`](../.github/dependabot.yml) | Weekly PRs for `cargo` (`/` and `/fuzz`) and `github-actions` |

## Verified Actions Pins

- `actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1` (`v7.0.1`)
- `actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9` (`v7.0.2`)
- `actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333` (`v8.0.2`)

## Hardening & Bugs Fixed During Security Audit

1. **Parser stack-overflow hardening (`src/parser.rs`)**: Added `MAX_PARSE_DEPTH = 64` across `parse_block`, `parse_not`, `parse_unary`, and `parse_primary` (`(...)` and `[...]`) to reject deeply nested expressions cleanly instead of overflowing the stack.
2. **Archive parser overflow & memory bounds (`src/archive.rs`)**:
   - Checked integer additions/conversions in `gzip_decompress`, `parse_tar`, `read_u16_le`, `read_u32_le`, and `parse_zip`.
   - Capped GNU `././@LongLink` payloads in `parse_tar` at `4,096` bytes.
   - Bounded initial `Vec::with_capacity` in `parse_zip` to `total_entries.min(cd_size / 46).min(1024)` so a crafted 22-byte header claiming `50,000` entries cannot trigger upfront OOM allocation.
   - Added `tests/fuzz_regressions.rs` covering all four cases plus a 3,000-iteration deterministic PRNG fuzz smoke test.
3. **Workflow & script hardening**:
   - Moved `${{ matrix.* }}` expressions out of `run:` scripts into `env:` variables in `release.yml`, set explicit job `permissions`, pinned all actions by SHA, and set `persist-credentials: false`.
   - Resolved `shellcheck` `SC2016` in `scripts/install.sh` (keeping literal `$PATH` output).
   - Resolved 5 `PSScriptAnalyzer` `PSAvoidUsingWriteHost` warnings in `scripts/install.ps1` by switching to `Write-Output`.
   - Configured `deny.toml` `[licenses.private] ignore = true` and `unused-allowed-license = "allow"` so the private unlicensed root crate passes while any future external dependency must match the license allowlist.
   - Passed `--target x86_64-unknown-linux-gnu` to `cargo +nightly fuzz run` so the `musl`-built `cargo-fuzz` binary runs libFuzzer targets with ASan properly.

## Verified CI Results (commit `b4a6f6d`)

- **Security run:** `53130397457` — **completed / success** (7/7 jobs passed):
  - `cargo-audit`: Loaded `1,726` RustSec advisories; scanned `Cargo.lock` (`1` crate) — **0 vulnerabilities, 0 warnings**.
  - `cargo-deny`: **`advisories ok, bans ok, licenses ok, sources ok`**.
  - `Gitleaks` (`--redact`): `10` commits scanned (`622.82 KB` in `223ms`) — **`no leaks found`**.
  - `Zizmor`: Audited `ci.yml`, `release.yml`, and `security.yml` — **`No findings to report`** (default built-in persona suppressions: `13`; zero inline ignore comments added).
  - `ShellCheck`: **`0` findings** at `--severity=style` on `scripts/install.sh`.
  - `PSScriptAnalyzer`: **`0` Error/Warning findings** on `scripts/install.ps1`.
  - `cargo-fuzz` (libFuzzer + ASan, 15s cap per target — **1,749,906 total executions, 0 crashes**):
    - `lexer_parser`: `72,151` runs (`16s`)
    - `toml_manifest`: `518,291` runs (`16s`)
    - `archive_parsers`: `295,251` runs (`16s`)
    - `url_and_version`: `864,213` runs (`16s`)
- **CI run:** `53130397424` — **completed / success** (`ubuntu-latest`, `windows-latest`, `macos-latest`; 42/42 tests passing locally & in CI).
- **Dependabot:** All 3 configured ecosystems (`cargo` `/`, `cargo` `/fuzz`, `github-actions` `/`) executed cleanly.
