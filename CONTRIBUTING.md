# Contributing to Veysh

Thank you for your interest in contributing to **Veysh**! Contributions of all kinds are welcome — bug reports, documentation improvements, cross-platform testing, benchmarks, packaging manifests, and code pull requests.

## Principles

1. **Zero `unsafe` Rust:** The entire crate enforces `#![forbid(unsafe_code)]`.
2. **Zero unnecessary dependencies:** Keep runtime `[dependencies]` empty unless a change has a compelling, documented reason approved in an issue first.
3. **Cross-platform by default:** Changes should work cleanly on Linux, Windows, macOS, and Termux (Android) wherever applicable.
4. **Honest & safe defaults:** Never silently overwrite files, elevate privileges, or execute untrusted manifest commands. Do not weaken tests or suppress warnings to make CI pass.

## Getting Started

Requirements: Rust 1.81 or newer (stable).

```sh
git clone https://github.com/kershell/veysh.git
cd veysh
cargo test
```

## Local Validation Checklist

Run these checks before opening a pull request:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
cargo run -- --check examples/setup.vey
cargo run -- --check examples/project_bootstrap.vey
cargo run -- task verify --preview
```

If you modified `scripts/install.sh`, verify POSIX compatibility (`sh -n scripts/install.sh`) and ShellCheck (`shellcheck --severity=style scripts/install.sh`). If you modified `scripts/install.ps1`, check PSScriptAnalyzer (`Invoke-ScriptAnalyzer -Path scripts/install.ps1 -Severity Error,Warning`).

## Submitting Changes

1. Open an issue first for larger design changes, new language syntax, or new dependencies.
2. Create a topic branch from `main`.
3. Add regression tests for every bug fix or new feature.
4. Open a pull request filling out the PR template and describing the platforms you tested.
5. Wait for all required CI and Security checks to pass.

## Finding Work

Look for issues labeled [`good first issue`](https://github.com/kershell/veysh/labels/good%20first%20issue) or [`help wanted`](https://github.com/kershell/veysh/labels/help%20wanted). Questions and design discussions are welcome in [GitHub Discussions](https://github.com/kershell/veysh/discussions).

## Security

Please **do not** open public issues for security vulnerabilities. Follow [SECURITY.md](SECURITY.md) instead.

## License

By contributing to Veysh, you agree that your contributions will be licensed under the [MIT License](LICENSE).
