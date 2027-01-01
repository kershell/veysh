# FAQ and Troubleshooting

---

## Installation & Launch

### `veysh: command not found` after installing
- **Linux/macOS:** Restart your terminal (or run `source ~/.bashrc` / `source ~/.zshrc` / `source ~/.bash_profile`). Check that `~/.local/bin` appears in `echo $PATH`.
- **Windows:** Open a **new** PowerShell/Windows Terminal window so User `PATH` reloads.
- **Termux:** Confirm `/data/data/com.termux/files/usr/bin/veysh` exists (`ls -l "$PREFIX/bin/veysh"`).

### `staged binary failed to execute on Termux`
You likely downloaded a Linux glibc archive (`*-unknown-linux-gnu.tar.gz`) instead of the native Android/Termux archive (`*-linux-android.tar.gz`). Use the `aarch64-linux-android` release archive or run `sh scripts/install.sh --from-source .` in Termux.

### PowerShell blocks `scripts/install.ps1`
Run for the current process only without changing system-wide policy:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\install.ps1 -ReleaseDir .\downloads
```

---

## Terminal UI & Colors

### Colors look wrong or terminal doesn't support 24-bit RGB
Set `NO_COLOR=1` for a clean monochrome fallback:

```sh
NO_COLOR=1 veysh
```

### Welcome banner does not appear on launch
The welcome screen prints **only on your first interactive TTY launch** and is suppressed in CI (`CI=1`), scripts, `-c`, and piped stdout. Replay it anytime with:
- `veysh --banner` (one-time launch override)
- `banner` inside Veysh
- `banner reset` to show it automatically on next launch

### Windows lacks live syntax highlighting / Tab completion
Known limitation in `v0.4.0-beta.1` — tracked in [#6](https://github.com/kershell/veysh/issues/6). Persistent history and multi-line editing work normally.

---

## Language & Workspace Errors

### `a-b` or `a/b` isn't treated as subtraction/division
Put spaces around `-` and `/` (`set x to count - 1`, `set half to total / 2`), because hyphens and slashes are valid in bare paths, flags, and URLs.

### `destination already exists` / overwrite refused
By design, Veysh never overwrites silently. Use `--apply` where supported (`write`, `replace`, `remove file`, `init`), or choose a new destination filename.

### `manifest is not trusted` when running a task or installing tools
Inspect `veysh task NAME --preview` and `veysh.toml` first. Once you trust the file, run `veysh trust` (or pass `--trust`). Editing `veysh.toml` invalidates trust automatically.

### `circular dependency detected` in `veysh.toml`
Check the printed cycle chain (e.g., `a -> b -> a`) and remove the loop from `depends_on`.

### HTTPS download fails with `curl` error
HTTPS downloads delegate to system `curl` (`--proto =https --tlsv1.2 --`) to keep Veysh zero-dependency. Install `curl` or use `which curl` to verify it's on `PATH`.
