## Summary

<!-- Briefly describe what this PR changes and why. Link any related issue (`Fixes #...`). -->

## Type of change

- [ ] Bug fix
- [ ] Enhancement / new feature
- [ ] Documentation
- [ ] Installer / packaging / CI
- [ ] Security hardening

## Platforms tested

- [ ] Linux
- [ ] Windows
- [ ] macOS
- [ ] Termux (Android)

## Checklist

- [ ] `cargo fmt --check` passes
- [ ] `cargo clippy --all-targets -- -D warnings` passes
- [ ] `cargo test` passes with regression tests for the change
- [ ] No `unsafe` Rust introduced (`#![forbid(unsafe_code)]`)
- [ ] No unnecessary runtime dependencies added
- [ ] No secrets, tokens, or personal paths included
- [ ] Documentation / CHANGELOG updated if user-facing behavior changed
