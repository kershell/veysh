# Developer Workflows

Practical cross-platform recipes using real Veysh `v0.4.0-beta.1` commands — identical across Linux, macOS, Windows, and Termux.

---

## 1. Rust Project Workspace (`veysh.toml`)

```toml
[workspace]
name = "my-rust-app"
folders = ["src", "tests"]

[env]
RUST_BACKTRACE = "1"

[tools]
git = ">=2.20"
cargo = ">=1.81"

[tasks.fmt]
description = "Check formatting"
commands = ["run cargo fmt --check"]

[tasks.lint]
description = "Strict Clippy lints"
depends_on = ["fmt"]
commands = ["run cargo clippy --all-targets -- -D warnings"]

[tasks.check]
description = "Format, lint, and test"
depends_on = ["lint"]
commands = ["run cargo test"]
```

Run `veysh task check --preview` to verify execution order, then `veysh trust` and `veysh task check`.

---

## 2. Python Project Setup Script (`setup_py.vey`)

```text
if tool "python3" meets ">=3.11"
    say "Python 3.11+ is installed on $os ($arch)"
elif python is missing
    say "Run: install python --apply"
end

create folder src
create folder tests
if file "README.md" is missing
    write "# Python Project\n" to README.md
end

list files | where ends with ".py" | sort
```

---

## 3. Node.js Repository Hygiene

```text
check tool git ">=2.20"
if folder "node_modules" exists
    show disk usage node_modules
end

search "TODO" in src | count lines
```

In `veysh.toml`:

```toml
[tools]
node = { min = "20.0", package = "nodejs" }

[tasks.verify]
description = "Run npm checks"
commands = ["run npm test"]
```

---

## 4. Git Inspection with Safe Pipelines

```text
run git status --short
run git log --oneline | head 10
search "FIXME" in src
```

Notice there is no shell string: `run git log --oneline` passes exact argv tokens via `Command::new`, and `head 10` filters output cleanly inside Veysh.

---

## 5. Safe File Cleanup & Backup Automation

```text
# 1. Create a dated backup archive (never overwrites)
compress src to src-backup.tar.gz --preview
compress src to src-backup.tar.gz
hash src-backup.tar.gz

# 2. Preview safe literal replacement before modifying files
replace "http://" with "https://" in config.txt
# Review count & sample lines, then re-run with --apply:
# replace "http://" with "https://" in config.txt --apply

# 3. Preview deletion before removing a regular file
remove file old-notes.txt
# remove file old-notes.txt --apply
```
