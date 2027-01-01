# Getting Started

Once installed, launch Veysh from any directory:

```sh
veysh
```

---

## 1. Welcome Screen & Banner Controls

On your **first interactive TTY launch**, Veysh displays:

- Its true-color RGB ANSI emblem (`assets/logo.ansi`, `105×57` on large screens).
- A separately sized mobile emblem (`assets/logo-mobile.ansi`, `32×16`) on standard desktop and narrow Termux portrait terminals.
- A compact `[ VEYSH ]` fallback on ultra-tiny split screens (`< 24×17`).
- Version, OS/architecture, and `Type help to get started.`

The welcome screen **never** prints in non-interactive scripts, `-c` commands, piped stdin, or CI (`CI=1`).

| Command / Flag | Effect |
| --- | --- |
| `veysh --banner` | Force-show welcome screen on launch (respects `NO_COLOR` and terminal width) |
| `veysh --no-banner` | Suppress welcome screen for this session |
| `banner` or `welcome` | Display the welcome screen on demand inside Veysh |
| `banner reset` | Reset `~/.veysh_seen_banner` so it shows again on next interactive launch |
| `banner off` / `banner disable` | Disable welcome screen on future launches |
| `banner on` / `banner enable` | Re-enable welcome screen |
| `NO_COLOR=1 veysh` | Disable all ANSI colors (plain readable `VEYSH` silhouette fallback) |
| `VEYSH_NO_BANNER=1 veysh` | Suppress welcome screen via environment variable |

---

## 2. Prompt & Terminal Interface

Veysh uses a compact, mobile-friendly prompt:

```text
veysh ~/Projects >
```

- Home directory paths shorten to `~`.
- Deep paths elide middle segments (e.g., `~/.../d/very-deep`) to keep typing space clear on narrow mobile screens.
- Screens narrower than `26` columns fall back to `veysh > `.
- On color terminals, `>` is bright cyan after a successful command and bold red after an error.
- On Unix/Termux TTYs, `LineRenderer` tracks multi-row wrapped lines and clears the full wrapped block (`\x1b[{row}A\r\x1b[J`) before redrawing — preventing repeated-prompt stacking when typing long lines on Termux.

---

## 3. Editing, Autocomplete & History

| Feature | Unix / macOS / Termux TTY | Windows |
| --- | --- | --- |
| **Syntax highlighting** | Live while typing (`NO_COLOR`-aware) | `veysh --highlight FILE.vey` |
| **Autocomplete** | `Tab` — columned completions for commands, files, flags, and packages | Not yet supported (tracked in [#6](https://github.com/kershell/veysh/issues/6)) |
| **History navigation** | `Up` / `Down` arrows + `history [N \| clear]` | Persistent `~/.veysh_history` + `history [N \| clear]` |
| **Reverse history search** | `Ctrl+R` | — |
| **Word / line movement** | `Ctrl+Left`/`Ctrl+Right`, `Home`/`End`, `Ctrl+L` (redraw/clear) | Standard console editing |
| **Multi-line blocks** | Automatic `... ` continuation prompt until `end` | Automatic `... ` continuation prompt until `end` |

---

## 4. Your First Five Commands

Try these inside the interactive prompt:

```text
veysh ~ > print "Hello from Veysh on $os ($arch)"
Hello from Veysh on android (aarch64)

veysh ~ > show location
/data/data/com.termux/files/home

veysh ~ > list files
...

veysh ~ > help files
Files & Directories (help files):
...

veysh ~ > exit
```

---

## 5. Other CLI Modes

```sh
veysh -c "say one-liner"          # Run a single command string
veysh script.vey arg1 arg2        # Execute a .vey script (ARGS holds CLI args)
veysh --check script.vey          # Syntax-check without running
veysh --highlight script.vey      # Print syntax-highlighted script
veysh --help workspace            # Print contextual help for a topic
veysh --version                   # Print version, OS, and architecture
```
