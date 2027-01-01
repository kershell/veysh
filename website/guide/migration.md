# Migration Guide

Quick translations for developers coming from **Bash**, **PowerShell**, or **Nushell**.

> **Honest Scope:** Veysh is **not** a full Bash, PowerShell, or Nushell replacement. Familiar aliases (`ls`, `pwd`, `cd`, `cp`, `mv`, `rm`, `cat`, `grep`, `wc`, `du`, `free`, `ps`, `source`) cover everyday navigation and scripting, while Bashisms like `$(...)`, `&&`/`||` command chaining, heredocs, job control (`&`, `fg`), and glob expansion are intentionally not implemented.

---

## Side-by-Side Command Comparison

| Task | Veysh | Bash | PowerShell | Nushell |
| --- | --- | --- | --- | --- |
| Print text | `say Hello $name` / `print expr` | `echo "Hello $name"` | `Write-Output "Hello $name"` | `print $"Hello ($name)"` |
| Current dir | `show location` / `pwd` | `pwd` | `Get-Location` | `pwd` |
| Change dir | `enter src` / `cd src` | `cd src` | `Set-Location src` | `cd src` |
| List files | `list files` / `ls -la` | `ls -la` | `Get-ChildItem -Force` | `ls -a` |
| Make folder | `create folder a/b` / `mkdir a/b` | `mkdir -p a/b` | `New-Item -ItemType Directory a\b` | `mkdir a/b` |
| Read file | `read notes.txt` / `cat notes.txt` | `cat notes.txt` | `Get-Content notes.txt` | `open notes.txt` |
| Copy (safe) | `copy a.txt to b.txt` | `cp -n a.txt b.txt` | `Copy-Item a.txt b.txt` | `cp a.txt b.txt` |
| Move (safe) | `move a.txt to dir/` | `mv -n a.txt dir/` | `Move-Item a.txt dir\` | `mv a.txt dir/` |
| Rename | `rename a.txt to b.txt` | `mv -n a.txt b.txt` | `Rename-Item a.txt b.txt` | `mv a.txt b.txt` |
| Delete (preview first) | `remove file a.txt` (`--apply`) | `rm a.txt` | `Remove-Item a.txt -WhatIf` | `rm a.txt` |
| Find by suffix | `find files in src ending with ".rs"` | `find src -name '*.rs'` | `Get-ChildItem src -Recurse -Filter *.rs` | `glob src/**/*.rs` |
| Search text | `search -i "todo" in src` | `grep -ri todo src` | `Select-String todo -Path src\*` | `rg -i todo src` |
| Archive / extract | `compress src to out.tar.gz` / `extract out.tar.gz to dir` | `tar -czf out.tar.gz src` | `Compress-Archive` / `Expand-Archive` | `tar` external |
| Disk usage | `show disk usage` / `du` | `du -sh *` | `Get-PSDrive` | `du` |
| Memory | `show memory usage` / `free` | `free -h` | `Get-CimInstance Win32_OperatingSystem` | `sys mem` |
| Processes | `show running processes` / `ps` | `ps aux` | `Get-Process` | `ps` |
| Env variable | `set env FOO to "bar"` / `env FOO` | `export FOO=bar` / `echo $FOO` | `$env:FOO = "bar"` | `$env.FOO = "bar"` |
| SHA-256 | `hash Cargo.toml` | `sha256sum Cargo.toml` | `Get-FileHash Cargo.toml` | `open --raw Cargo.toml \| hash sha256` |
| External binary | `run git status` | `git status` | `& git status` | `^git status` |

---

## Key Mental Shifts

1. **Arithmetic needs spaces around `-` and `/`:** Write `count - 1`, not `count-1`, because hyphens and slashes are valid in paths, flags, and URLs.
2. **Non-overwrite is always on:** `copy`, `move`, `rename`, `create file`, `write`, `compress`, `extract`, `download`, and `init` refuse to overwrite existing targets by default.
3. **Preview before mutate:** `remove file`, `replace`, `install`, `uninstall`, `update packages`, and `setup` preview changes first. Add `--apply` only when ready.
4. **No shell-string execution:** External commands require `run PROGRAM ARGS...` and never pass through `/bin/sh` or `cmd.exe`.
5. **Backslashes are literal inside quotes:** Windows paths like `"C:\Users\Dev\notes.txt"` need no double-escaping.
