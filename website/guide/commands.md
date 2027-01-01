# Complete Command Reference

This reference covers every implemented CLI flag and command in Veysh `v0.4.0-beta.1` (cross-checked directly against `src/ast.rs`, `src/main.rs`, `src/help.rs`, and `src/packages.rs`).

> **Note:** Commands that modify existing files, delete files, install/remove packages, or execute untrusted manifests run in **preview mode** or refuse overwrite by default. Explicit `--apply` (or `--trust` / `--install`) is required.

---

## CLI Entrypoint Flags & Subcommands

| Invocation | Description |
| --- | --- |
| `veysh` | Start interactive shell (first-launch welcome banner on TTY only) |
| `veysh --banner` | Force-show welcome banner |
| `veysh --no-banner` | Suppress welcome banner |
| `veysh -c COMMAND` / `--command COMMAND` | Run command string (or `;`-separated sequence) |
| `veysh FILE.vey [ARGS...]` | Run script file (`ARGS` list receives extra arguments) |
| `veysh --check FILE.vey` | Parse and validate syntax without executing |
| `veysh --highlight FILE.vey` | Print syntax-highlighted source |
| `veysh --help [TOPIC]` / `-h [TOPIC]` | Show general or topic-specific help |
| `veysh --version` / `-V` | Print `veysh 0.4.0-beta.1 (<os>/<arch>)` |
| `veysh init [--name N] [--apply]` | Create starter `veysh.toml` (non-overwrite without `--apply`) |
| `veysh doctor` | Read-only check of manifest, tools, versions, folders, env, trust, tasks |
| `veysh setup [--apply] [--trust] [--install]` | Preview or apply idempotent workspace setup |
| `veysh trust` / `veysh untrust` | Record or revoke SHA-256 trust for current `veysh.toml` |
| `veysh tasks` | List named tasks and dependencies from `veysh.toml` |
| `veysh task NAME [--preview] [--trust]` | Preview or run named task |
| `veysh hash FILE` | Compute pure-Rust FIPS 180-4 SHA-256 digest |

---

## Language & Control Flow

| Syntax | Description | Example |
| --- | --- | --- |
| `set NAME to EXPR` | Assign variable (`string`, `integer`, `boolean`, `list`, `null`) | `set count to 10 + 2` |
| `append EXPR to LIST` | Append item to a list variable | `append "docs" to dirs` |
| `print EXPR [, EXPR...]` | Evaluate and print expressions | `print "sum:", 2 + 3` |
| `say TEXT...` / `echo TEXT...` | Print words with `$var` / `${var}` interpolation | `say Hello $name` |
| `if COND ... [elif COND ...] [else ...] end` | Conditional branch | `if file "a.txt" exists ... end` |
| `for VAR in ITER ... end` | Loop over list, string lines, `files`, `folders`, or `1 to N` | `for i in 1 to 3 ... end` |
| `while COND ... end` | Conditional loop (supports `break` and `continue`) | `while n > 0 ... end` |
| `fn NAME(a, b) ... [return X] end` | Define reusable function (local scope, max depth `32`) | `fn add(a, b) ... return a + b ... end` |
| `load FILE.vey` / `source FILE.vey` | Load reusable script (detects circular loads) | `load "examples/helpers.vey"` |

---

## Files & Directories

| Command | Alias | Behavior & Safety |
| --- | --- | --- |
| `show location` | `pwd` | Print current working directory |
| `enter PATH` | `cd PATH` | Change working directory |
| `list files [in PATH]` | `ls [-a\|-l\|-la] [PATH]` | List entries (sorted; `-a` shows dotfiles; `-l` shows details) |
| `create folder PATH` | `mkdir [-p] PATH` | Create directory and missing parents |
| `create file PATH [with TEXT]` | `touch PATH` | Create new file (refuses to overwrite existing file) |
| `write EXPR to PATH [--apply]` | — | Write content to file (refuses overwrite unless `--apply`) |
| `append EXPR to file PATH` | — | Append line to file (inserts leading `\n` if missing) |
| `read FILE` | `cat FILE` | Print UTF-8 file contents |
| `copy SRC to DEST` | `cp SRC DEST` | Copy regular file (never overwrites) |
| `move SRC to DEST` | `mv SRC DEST` | Move file or folder (never overwrites) |
| `rename SRC to NEW_NAME` | — | Rename within the same folder only (never overwrites) |
| `remove file PATH [--apply]` | `rm PATH [--apply]` | Preview deletion by default; removes regular file only with `--apply` (no recursion, no symlinks) |
| `find files [in PATH] ending with SFX` | — | Recursive filename suffix search (skips symlinks) |
| `find files [in PATH] containing TEXT` | — | Recursive substring filename search (skips symlinks) |

---

## Text Search & Replace

| Command | Alias | Description |
| --- | --- | --- |
| `search [-i] TEXT [in PATH]` | `grep [-i] TEXT [PATH]` | Recursive UTF-8 text search (skips binary files); also works in pipelines |
| `replace OLD with NEW [in FILE] [--apply]` | — | Previews match count and sample lines; applies atomic literal rewrite only with `--apply` |

---

## Archives & Network

| Command | Description & Security |
| --- | --- |
| `compress SRC to ARCHIVE [--preview]` | Pure-Rust `.tar`, `.tar.gz`, `.tgz`, `.gz` (single file), `.zip` (RFC 1951 DEFLATE). Never overwrites. |
| `extract ARCHIVE [to DEST] [--preview]` | Safe extract blocking `..` (zip-slip), absolute paths, Windows drive letters, symlinks, overwrites, and archive bombs. |
| `download URL to DEST [--preview]` | `http://` via native Rust TCP (timeouts, chunked decoding, ≤ 5 redirects); `https://` via system `curl --proto =https --tlsv1.2 --`. Atomic temp-file write; refuses existing destination and unknown schemes. |

---

## System Inspection, Environment & Paths

| Command | Alias | Description |
| --- | --- | --- |
| `show disk usage [PATH]` | `du [PATH]` | Directory size, file counts, largest entries, and filesystem free space |
| `show memory usage` | `free` | RAM & swap usage (`/proc/meminfo` on Linux/Android, `sysctl`/`vm_stat` on macOS, `Get-CimInstance` on Windows) |
| `show running processes` | `ps` | Process list (`/proc` on Linux/Android, `ps` on macOS, `tasklist` on Windows; pipeable) |
| `env [NAME]` / `show env [NAME]` | — | List all sorted env vars or print a single variable |
| `set env NAME to VALUE` | — | Set scoped env var inherited by `run` commands |
| `unset NAME` / `remove env NAME` | — | Remove scoped env var |
| `path join A B` | — | Native OS path join |
| `path parent P` / `name P` / `stem P` / `ext P` | — | Extract path components |
| `path normalize P` | — | Clean `.`/`..` lexically (handles Windows `C:\...` paths) |
| `path abs P` | — | Absolute/canonical path |
| `path exists P` | — | Prints `true` or `false` |
| `which PROGRAM` | — | Locate executable on `PATH` |

---

## Universal Package Manager

Supported backends: `apt-get`, `dnf`, `pacman`, `apk` (Linux), Homebrew (macOS), WinGet (Windows). *(Android/Termux backend is tracked in [#1](https://github.com/kershell/veysh/issues/1).)*

| Command | Description |
| --- | --- |
| `install PKG [--apply]` | Preview or install from validated 24-package registry |
| `uninstall PKG [--apply]` | Preview or uninstall package |
| `update packages [--apply]` | Preview or refresh package index |
| `search package QUERY` | Search native package manager |
| `list installed` | List installed native packages |
| `list registry` | Print all 24 validated cross-platform packages |
| `package info PKG` | Inspect package mappings across all 6 backends |
| `version [PKG]` | Print Veysh version or inspect tool/package version |

**Validated registry (24 packages):** `git`, `python`, `nodejs`, `rust`, `go`, `curl`, `wget`, `jq`, `ripgrep`, `fd`, `bat`, `fzf`, `sqlite`, `cmake`, `make`, `vim`, `neovim`, `tmux`, `ffmpeg`, `gh`, `htop`, `tree`, `zip`, `unzip`.

---

## Pipelines

| Stage | Alias | Description |
| --- | --- | --- |
| `where contains\|starts with\|ends with TEXT` | — | Filter lines by predicate |
| `filter [-i] TEXT` | — | Filter lines containing text |
| `search [-i] TEXT` | `grep [-i] TEXT` | Search pipeline lines |
| `replace OLD with NEW` | — | Literal text substitution per line |
| `sort [-r]` | — | Sort ascending (or descending with `-r`) |
| `reverse` | — | Reverse line order |
| `unique` | `uniq` | Deduplicate consecutive/unique lines |
| `count [lines\|words\|chars]` | `wc [-l\|-w\|-c]` | Count items, lines, words, or characters |
| `head N` / `tail N` | — | First or last `N` lines |
| `upper` / `lower` / `trim` | — | Transform line casing or trim whitespace |
| `run PROGRAM [ARGS...]` | — | Direct argv execution; chaining two `run` stages connects native OS pipes |

---

## Workspace & Tasks (`veysh.toml`)

| Command | Description |
| --- | --- |
| `init [NAME] [--apply]` | Generate starter `veysh.toml` (refuses overwrite without `--apply`) |
| `doctor` | Read-only workspace health report |
| `setup [--apply] [--trust] [--install]` | Preview or apply folders & `[env]`; installs require `--trust --install` |
| `trust` / `untrust` | Record or revoke SHA-256 trust digest in `~/.veysh_trusted_manifests` |
| `tasks` / `list tasks` | List tasks and dependencies |
| `task NAME [--preview] [--trust]` / `run task NAME ...` | Preview topological order or execute trusted task |
| `check tool NAME [VERSION_REQ]` | Assert tool availability and optional version constraint |
| `load env` | Load `[env]` from `veysh.toml` into current session |
| `hash FILE` | Compute SHA-256 hex digest |

---

## Utilities & REPL

| Command | Description |
| --- | --- |
| `run PROGRAM [ARGS...]` | Execute external binary directly via `Command::new` (no shell string) |
| `history [N \| clear]` | Show last `N` history lines or clear `~/.veysh_history` |
| `vars` | List bound variables |
| `functions` | List defined functions |
| `banner [show\|reset\|off\|on]` / `welcome` | Manage first-launch welcome banner |
| `help [TOPIC]` / `?` | Show help (`language`, `workspace`, `tasks`, `files`, `text`, `archives`, `network`, `system`, `packages`, `env`, `paths`, `pipelines`, `scripts`, `aliases`, `safety`) |
| `exit` / `quit` | Exit interactive shell |
