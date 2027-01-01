# Installation

Veysh installs into a **user-level executable directory** with **zero `sudo` or administrator privileges**. After a one-time installation, open any terminal and type `veysh` — no need to navigate to a repository or run Cargo.

> **Important:** Always verify release downloads with SHA-256 checksums. Both installers enforce checksum verification for archives and URLs and smoke-test the staged binary with `--version` before replacing an existing installation.

---

## Default User Install Directories

| Platform | Default Binary Path | `PATH` Handling |
| --- | --- | --- |
| **Linux** | `~/.local/bin/veysh` | Appends a marked block to `.zshrc` / `.bashrc` / `config.fish` / `.profile` only if missing |
| **macOS** | `~/.local/bin/veysh` | Appends a marked block to `.zshrc` / `.bash_profile` / `config.fish` / `.profile` only if missing |
| **Termux (Android)** | `$PREFIX/bin/veysh` (`/data/data/com.termux/files/usr/bin/veysh`) | Already on Termux's default `PATH`; no shell rc edits needed |
| **Windows** | `%LOCALAPPDATA%\Programs\veysh\bin\veysh.exe` | Adds to **User** `PATH` only (never Machine `PATH`), preserving `REG_EXPAND_SZ` `%VAR%` entries |

---

## 1. Check Detected OS & Architecture

From a repository clone or extracted release archive:

```sh
# Linux / macOS / Termux
sh scripts/install.sh --print-target
```

```powershell
# Windows PowerShell
.\scripts\install.ps1 -PrintTarget
```

Example output on Termux `aarch64`:

```text
os=termux arch=aarch64 target=aarch64-linux-android prefix=/data/data/com.termux/files/usr bin_dir=/data/data/com.termux/files/usr/bin
```

---

## 2. Install from a Verified Release Archive

Download the archive for your platform plus `SHA256SUMS.txt` (or `<archive>.sha256`) from [GitHub Releases](https://github.com/kershell/veysh/releases/tag/v0.4.0-beta.1), then run:

### Linux & macOS (POSIX `sh`)

```sh
# Auto-detect matching archive & checksum inside ./downloads
sh scripts/install.sh --release-dir ./downloads

# Or specify archive and checksum explicitly
sh scripts/install.sh \
  --archive veysh-v0.4.0-beta.1-x86_64-unknown-linux-gnu.tar.gz \
  --sha256 veysh-v0.4.0-beta.1-x86_64-unknown-linux-gnu.tar.gz.sha256
```

### Termux (Android)

> **Warning:** Standard `*-unknown-linux-gnu` Linux binaries link against glibc and **will not run** on Android/Termux (Bionic libc). Always use the `*-linux-android` archive or build natively on Termux.

```sh
# With the native Termux release archive + checksum in ./downloads
sh scripts/install.sh --release-dir ./downloads

# Or build natively from a repo clone (requires Rust via `pkg install rust`)
git clone https://github.com/kershell/veysh.git
cd veysh
sh scripts/install.sh --from-source .
```

### Windows (PowerShell)

```powershell
# Auto-detect x86_64 / ARM64 archive & checksum inside .\downloads
.\scripts\install.ps1 -ReleaseDir .\downloads

# Or specify archive and checksum explicitly
.\scripts\install.ps1 `
  -Archive .\veysh-v0.4.0-beta.1-x86_64-pc-windows-msvc.zip `
  -Sha256File .\veysh-v0.4.0-beta.1-x86_64-pc-windows-msvc.zip.sha256
```

---

## 3. Alternative Modes

| Goal | Linux / macOS / Termux | Windows PowerShell |
| --- | --- | --- |
| Install local binary | `sh scripts/install.sh --binary path/to/veysh` | `.\scripts\install.ps1 -Binary .\path\to\veysh.exe` |
| Install from HTTPS URL | `sh scripts/install.sh --url https://... --sha256-url https://...` | `.\scripts\install.ps1 -Url https://... -Sha256Url https://...` |
| Custom directory | `--prefix /path/to/dir` | `-InstallDir "C:\path\to\bin"` |
| Do not edit `PATH` | `--no-modify-path` | `-NoModifyPath` |
| Build from local source | `sh scripts/install.sh --from-source .` | `cargo build --release --locked` then `-Binary` |

Developers with Rust 1.81+ may also run `cargo install --path .` from a clone (installs into Cargo's bin directory).

---

## 4. Verify Installation

Open a **new** terminal (in any directory such as `$HOME`) and run:

```sh
veysh --version
# veysh 0.4.0-beta.1 (linux/x86_64)  # matches your OS/arch

veysh -c "say Installation works!"
# Installation works!
```

---

## 5. Updating Veysh

Re-run the same installer command with the newer release archive or binary:

- Stages the new binary to a temporary executable path on the same filesystem.
- Runs `--version` against the staged binary **before** replacing the old binary (a bad checksum, wrong architecture, or glibc-on-Termux binary never breaks an existing installation).
- Replaces the binary atomically without duplicating `PATH` entries.

---

## 6. Uninstalling Veysh

```sh
# Linux / macOS / Termux
sh scripts/install.sh --uninstall
# (Add --prefix DIR if you used a custom prefix)
```

```powershell
# Windows PowerShell
.\scripts\install.ps1 -Uninstall
# (Add -InstallDir "DIR" if you used a custom directory)
```

Uninstall removes:
- The `veysh` / `veysh.exe` binary.
- **Only** Veysh's managed `PATH` block (`# >>> veysh path >>>` ... `# <<< veysh path <<<`) or exact User `PATH` entry — leaving every other shell setting intact.
- Empty install directories on Windows.

Your scripts, `veysh.toml` manifests, history (`~/.veysh_history`), and trust store (`~/.veysh_trusted_manifests`) are **not** deleted automatically.
