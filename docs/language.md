# Veysh Language & Manifest Reference (v0.3.0)

Veysh uses a deterministic lexer, recursive-descent AST parser, and tree-walking interpreter with `#![forbid(unsafe_code)]` and zero external crate dependencies.

## 1. Lexing, Quoting & Comments

- **Comments:** `#` begins a comment at a word boundary outside quotes.
- **Single quotes (`'...'`):** Raw literal strings. Backslashes are literal; doubled `''` encodes `'`. No variable expansion.
- **Double quotes (`"..."`):** Backslashes are literal (Windows paths like `"C:\Users\Junaid\notes.txt"` work without escaping). Doubled `""` encodes `"`. `$var` and `${var}` expand variables; `$$` yields a literal `$`.
- **Built-in interpolation names:** `$os`, `$arch`, and `$location` resolve dynamically if not shadowed by a user variable.
- **Operators & paths:** Put spaces around `-` and `/` in arithmetic (e.g., `count - 1`, `total / 2`) because hyphens and slashes are valid in bare paths, flags, and URLs.

## 2. Values, Variables & Expressions

Types: `string`, `integer` (`i64`), `boolean` (`true`/`false`, aliases `yes`/`no`), `list`, `null` (alias `none`).

```text
set name to "Junaid"
set count to 10 + 2 * 3
set items to ["alpha", "beta"]
append "gamma" to items
print items[0], items[-1], length of items, type of count
```

Operators (lowest to highest precedence):
1. `or` / `||`
2. `and` / `&&`
3. `not`
4. `==`, `!=`, `<`, `<=`, `>`, `>=`, `is`, `is not`, `equals`, `contains`, `starts with`, `ends with`
5. `+`, `-`
6. `*`, `/`, `%`
7. unary `-`
8. indexing `x[i]`

String & list helpers: `upper EXPR`, `lower EXPR`, `trim EXPR`, `split TEXT by DELIM`, `join LIST with DELIM`, `length of EXPR`, `type of EXPR`.

Environment & path helpers: `env "NAME"`, `path join A B`, `path parent P`, `path name P`, `path stem P`, `path ext P`, `path normalize P`, `path abs P`, `path exists P`.

## 3. Conditions, Predicates & Loops

```text
if python is missing
    install python
elif tool "python" meets ">=3.11"
    say "Python ready"
elif file "README.md" exists
    say "Found README"
else
    say "Fallback"
end

for file in files in "src" ending with ".rs"
    print file
end

for i in 1 to 5
    if i == 3
        continue
    end
    print i
end

while count > 0
    set count to count - 1
end
```

Supported existence predicates: `file PATH exists | is missing`, `folder PATH exists | is missing`, `path PATH exists | is missing`, `tool NAME exists | is missing | is installed`, `tool NAME meets ">=1.2.3"`, `PROG is missing | is installed`.

## 4. Functions & Reusable Scripts

```text
fn greet(person)
    return "Hello, " + person
end

print greet("Junaid")
load "examples/helpers.vey"
```

- Functions push a local scope and enforce a recursion depth limit (`32`).
- `load "path.vey"` (alias `source`) tracks active files and rejects circular loads.
- Script CLI arguments are passed in the `ARGS` list variable (`veysh script.vey arg1 arg2`).

## 5. Pipelines

```text
list files | where ends with ".rs" | sort
read app.log | search -i "error" | unique | head 10
show running processes | search "veysh"
set hits to read app.log | search "ERROR"
run git log | head 5
```

Pipeline stages: `where contains|starts with|ends with`, `filter [-i]`, `sort [-r]`, `reverse`, `unique`/`uniq`, `count [lines|words|chars]`, `wc [-l|-w|-c]`, `head N`, `tail N`, `upper`, `lower`, `trim`, `search [-i]`/`grep`, `replace OLD with NEW`. Chaining two or more `run` commands connects direct native OS pipes (never a shell string).

## 6. Universal Workspace Manifest (`veysh.toml`)

```toml
[workspace]
name = "my-app"
description = "Cross-platform workspace"
folders = ["src", "tests", "docs"]

[env]
APP_ENV = "development"

[tools]
git = ">=2.30"
python = { min = "3.11", package = "python" }
jq = { min = "1.6", optional = true }

[tasks.check]
description = "Check files"
commands = ["list files"]

[tasks.verify]
description = "Verify workspace"
depends_on = ["check"]
cwd = "."
env = { VERIFY_MODE = "strict" }
commands = ["print env \"VERIFY_MODE\"", "doctor"]
```

### Version constraint syntax
- `"*"` or `"any"`: any installed version
- `"3.11"` or `">=3.11"`: greater than or equal
- `">3.11"`, `"<=3.11"`, `"<3.11"`, `"=3.11.0"`, `"==3.11.0"`
- `"^1.81"`: semver-compatible caret (`>=1.81.0` and `<2.0.0`)

### Workspace CLI & language commands
- `veysh init [--name N] [--apply]` — generate starter `veysh.toml` (refuses overwrite without `--apply`)
- `veysh doctor` — read-only health check (exits non-zero on missing required folders/tools or version conflicts)
- `veysh setup` — preview folders, env vars, tool checks, and native package install plans (no changes)
- `veysh setup --apply` — create missing folders and load `[env]` idempotently; skips package installs unless trusted and explicitly passed `--install`
- `veysh trust` / `veysh untrust` — manage SHA-256 trust records in `~/.veysh_trusted_manifests` (overridable via `VEYSH_TRUST_FILE`)
- `veysh tasks` / `list tasks` — list manifest tasks and dependencies
- `veysh task NAME --preview` — inspect topological execution order and commands without running or requiring trust
- `veysh task NAME [--trust]` / `run task NAME [--preview] [--trust]` — run task (requires trusted manifest; enforces `cwd` confinement and restores parent `cwd`/`env`)
- `check tool NAME [VERSION_REQ]` — assert tool availability and optional version constraint
- `load env` — load `[env]` from `veysh.toml` into the current session
- `hash FILE` / `veysh hash FILE` — compute SHA-256 checksum
