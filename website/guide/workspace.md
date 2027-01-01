# Universal Workspace (`veysh.toml`)

A single `veysh.toml` manifest describes your project's folders, environment variables, required developer tools, minimum versions, and portable tasks — working identically on Windows, Linux, macOS, and Termux.

---

## 1. Complete Manifest Schema

```toml
[workspace]
name = "my-app"
description = "Cross-platform workspace"
folders = ["src", "tests", "docs"]

[env]
APP_ENV = "development"
LOG_LEVEL = "info"

[tools]
git = ">=2.30"
python = { min = "3.11", package = "python" }
jq = { min = "1.6", optional = true }

[tasks.check]
description = "Inspect source files"
commands = ["list files in src", "list files in tests"]

[tasks.verify]
description = "Verify workspace health"
depends_on = ["check"]
cwd = "."
env = { VERIFY_MODE = "strict" }
commands = ["print env \"VERIFY_MODE\"", "doctor"]
```

### Version Constraint Syntax
- `"*"` or `"any"` — any installed version
- `"3.11"` or `">=3.11"` — greater than or equal
- `">3.11"`, `"<=3.11"`, `"<3.11"`, `"=3.11.0"`, `"==3.11.0"` — exact or bound comparison
- `"^1.81"` — semver-compatible caret (`>=1.81.0` and `<2.0.0`)

### Parser & Validation Limits (`src/toml_lite.rs`, `src/workspace.rs`)
- Pure-Rust strict TOML subset parser — zero external crates.
- Limits: **256 KiB** max manifest size, **128** tables, **512** keys, **256** array elements.
- Relative paths only in `folders` and task `cwd` — rejects `..`, absolute paths, and Windows drive letters.
- Safe env var and package name validation.
- All task commands are pre-parsed before execution; dependencies use 3-color DFS cycle detection reporting the exact cycle chain.

---

## 2. Workspace Commands

| Command | Mutates Disk? | Description |
| --- | :---: | --- |
| `veysh init [--name N]` | Preview | Prints starter `veysh.toml` plan |
| `veysh init [--name N] --apply` | Creates file | Writes `veysh.toml` (refuses overwrite if present) |
| `veysh doctor` | No | Checks manifest validity, required tools/versions, folders, trust state, and tasks (exits non-zero on issues) |
| `veysh setup` | No | Preview mode (default): shows folders, env, tool checks, and native install plans |
| `veysh setup --apply` | Folders + env | Creates missing folders and loads `[env]` idempotently; skips package installs |
| `veysh trust` | Trust store | Pins current `veysh.toml` SHA-256 digest in `~/.veysh_trusted_manifests` |
| `veysh setup --apply --trust --install` | Yes | Trusts manifest and explicitly installs missing required tools via native package manager |
| `veysh untrust` | Trust store | Removes trust entry for current `veysh.toml` |
| `veysh tasks` | No | Lists all tasks and dependencies |
| `veysh task NAME --preview` | No | Prints topological execution order and commands without running or requiring trust |
| `veysh task NAME [--trust]` | Runs task | Executes task (requires trusted manifest; restores parent `cwd` and `env` afterwards) |
| `veysh hash FILE` | No | Computes pure-Rust SHA-256 digest |

---

## 3. Trust Model (Why `trust` Matters)

Editing even a single byte of `veysh.toml` changes its SHA-256 digest and **automatically invalidates trust** — ensuring a `git pull` that sneaks malicious commands into `[tasks]` can never execute automatically.

- Trust records are stored in `~/.veysh_trusted_manifests` (overridable via `VEYSH_TRUST_FILE`).
- `doctor`, `tasks`, `setup` (preview), and `task NAME --preview` never require trust and never execute task commands.

---

## 4. Using Workspace Checks Inside Scripts

```text
if tool "git" meets ">=2.20"
    say "Git version OK"
end

check tool git ">=2.20"
load env
run task verify --preview
```
