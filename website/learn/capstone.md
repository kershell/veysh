# Capstone Project: Cross-Platform Developer Workspace


---

## Project Goal

Build and automate a portable `starter-kit` project workspace that initializes identically on Windows, Linux, macOS, and Termux using one `veysh.toml` manifest and two reusable `.vey` scripts.

## Requirements

1. Folder structure: `src/`, `docs/`, `scripts/`.
2. `veysh.toml` declaring:
   - `[workspace]` name, description, and folders (`["src", "docs", "scripts"]`).
   - `[env]` with `APP_ENV = "development"`.
   - `[tools]` requiring `git >= 2.20` (and optional `jq` or `python3`).
   - Two tasks: `prepare` (runs `scripts/report.vey`) and `verify` (depends on `prepare`, runs `doctor`).
3. `scripts/helpers.vey`: defines a `section(title)` formatting function.
4. `scripts/report.vey`: loads `helpers.vey`, prints OS/arch, counts files in `src`, checks `README.md`, and prints the SHA-256 hash of `veysh.toml`.
5. Run end-to-end safely: preview first (`setup`, `task verify --preview`), apply folders (`setup --apply`), trust (`trust`), and execute (`task verify`).

---

## Complete Solution

### `scripts/helpers.vey`

```text
fn section(title)
    return "--- " + upper title + " ---"
end
```

### `scripts/report.vey`

```text
load "scripts/helpers.vey"

print section("workspace report")
print "Platform: $os ($arch)"
print "Location: $location"

if file "README.md" exists
    say README status: OK
else
    say README status: missing
end

set src_files to files in "src"
print "Files in src:", length of src_files
hash veysh.toml
```

### `veysh.toml`

```toml
[workspace]
name = "starter-kit"
description = "Cross-platform Veysh capstone workspace"
folders = ["src", "docs", "scripts"]

[env]
APP_ENV = "development"

[tools]
git = ">=2.20"

[tasks.prepare]
description = "Print workspace report"
commands = ["load \"scripts/report.vey\""]

[tasks.verify]
description = "Run full workspace verification"
depends_on = ["prepare"]
commands = ["doctor"]
```

### Run & Verify

```sh
veysh setup                # Preview folders, env, and tool checks
veysh setup --apply        # Create missing folders safely & idempotently
veysh task verify --preview
veysh trust
veysh task verify
```

---

## Verification Checklist

- [ ] `veysh --check scripts/helpers.vey` and `veysh --check scripts/report.vey` print `OK`
- [ ] `veysh setup` performs zero writes in preview mode
- [ ] `veysh setup --apply` creates `src`, `docs`, and `scripts` cleanly and is idempotent on repeat runs
- [ ] `veysh task verify --preview` prints execution order `prepare -> verify`
- [ ] `veysh task verify` refuses to run before `veysh trust` and succeeds after `veysh trust`
- [ ] `veysh doctor` reports healthy status (exit code `0`)

---

## What's Next?

- Explore [Developer Workflows](/guide/workflows) for Rust, Python, Node.js, and Git recipes.
- Browse [Good First Issues](https://github.com/kershell/veysh/labels/good%20first%20issue) to contribute to Veysh!
- Share what you built in [GitHub Discussions](https://github.com/kershell/veysh/discussions).
