# Contributing

Contributions of all kinds are welcome — bug reports, docs, benchmarks, cross-platform testing, packaging manifests, and pull requests!

---

## 1. Development Setup

Requires **Rust 1.81+** (stable).

```sh
git clone https://github.com/kershell/veysh.git
cd veysh
cargo test
```

## 2. Core Design Rules

1. **Zero `unsafe` Rust** (`#![forbid(unsafe_code)]`).
2. **Zero unnecessary runtime dependencies** — open an issue before adding any crate to `[dependencies]`.
3. **Cross-platform by default** — keep Linux, Windows, macOS, and Termux working.
4. **Safe defaults** — non-overwrite behavior, preview-before-apply, no silent privilege elevation.
5. **No warning suppression or skipped tests** to make CI pass.

## 3. Local Validation Checklist

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
cargo run -- --check examples/setup.vey
cargo run -- --check examples/project_bootstrap.vey
cargo run -- task verify --preview
```

If you touch `scripts/install.sh`: run `sh -n scripts/install.sh` (and `shellcheck --severity=style scripts/install.sh` if installed).
If you touch `scripts/install.ps1`: run `Invoke-ScriptAnalyzer -Path scripts/install.ps1 -Severity Error,Warning` if installed.

## 4. Pull Request Flow

1. Fork or branch from `main`.
2. Add regression tests for every bug fix or new feature.
3. Fill out the PR template (summary, type of change, platforms tested, checklist).
4. Wait for all **10 required CI & Security checks** (`ubuntu`, `windows`, `macos`, `cargo-audit`, `cargo-deny`, `gitleaks`, `zizmor`, `shellcheck`, `psscriptanalyzer`, `cargo-fuzz`) and review.

## 5. Community Links

- [`CONTRIBUTING.md`](https://github.com/kershell/veysh/blob/main/CONTRIBUTING.md)
- [`CODE_OF_CONDUCT.md`](https://github.com/kershell/veysh/blob/main/CODE_OF_CONDUCT.md)
- [`SECURITY.md`](https://github.com/kershell/veysh/blob/main/SECURITY.md)
- [Good first issues](https://github.com/kershell/veysh/labels/good%20first%20issue)
- [GitHub Discussions](https://github.com/kershell/veysh/discussions)
- [MIT License](https://github.com/kershell/veysh/blob/main/LICENSE)
