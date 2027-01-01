# Lesson 8: Building a Universal Developer Workspace


---

## Learning Objective

Create, validate, trust, and automate a portable `veysh.toml` workspace manifest with required tools, folders, environment variables, and dependency-ordered tasks.

## Key Concepts

- `veysh.toml` works identically on Windows, Linux, macOS, and Termux.
- `setup` and `task --preview` are **read-only previews** by default.
- Untrusted manifests **never** install software or execute tasks; trust is pinned by SHA-256 (`veysh trust`).
- Circular task dependencies are rejected automatically with the exact cycle chain.

## Examples

Generate a starter manifest:

```sh
veysh init --name "my-workspace" --apply
```

Or write your own `veysh.toml`:

```toml
[workspace]
name = "hello-ws"
description = "Starter cross-platform workspace"
folders = ["src", "docs"]

[env]
WS_ENV = "dev"

[tools]
git = ">=2.20"

[tasks.check]
description = "List source files"
commands = ["list files in src"]

[tasks.verify]
description = "Verify workspace"
depends_on = ["check"]
env = { MODE = "demo" }
commands = ["print env \"MODE\"", "doctor"]
```

Run the workspace workflow:

```sh
veysh doctor
veysh setup
veysh setup --apply
veysh task verify --preview
veysh trust
veysh task verify
```

## Practice Exercises

1. Add a `[tasks.docs]` task that depends on `check` and lists files in `docs`.
2. Preview its execution order with `veysh task docs --preview`.
3. Temporarily make `check` depend on `docs` and run `veysh doctor` to see Veysh's circular dependency error — then revert it!

<details>
<summary>Show Solutions</summary>

```toml
[tasks.docs]
description = "Inspect documentation"
depends_on = ["check"]
commands = ["list files in docs"]
```

After editing `veysh.toml`, run `veysh task docs --preview` (no trust needed for preview). To run it, run `veysh trust` then `veysh task docs`.

</details>

## Common Mistakes

- **Editing `veysh.toml` and forgetting to re-trust:** Every edit changes the SHA-256 digest and invalidates trust automatically as a security safeguard.
- **Using absolute paths or `..` in `folders` / `cwd`:** Manifests allow relative paths only.
