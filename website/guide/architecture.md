# Architecture

Veysh is a clean, modular pure-Rust crate (`#![forbid(unsafe_code)]`, Rust 2021 edition, MSRV `1.81`, zero external runtime dependencies).

---

## Execution Pipeline

```text
Input line / .vey script
  -> src/lexer.rs      (Tokenizer)
  -> src/parser.rs     (Recursive Descent, max depth 64)
  -> src/ast.rs        (Program / Stmt / Expr / Cmd)
  -> src/interp.rs     (Tree-Walking Interpreter)
  -> Native OS modules (fs_ops, archive, net, sysinfo, packages, workspace, crypto)
  -> Stdout / Stderr / ExitCode
```

Scripts are lexed and parsed **completely before execution**, so syntax errors report exact line/column numbers and suggestions with zero partial side effects.

---

## Module Breakdown (`src/`)

| Module | Responsibility |
| --- | --- |
| `main.rs` | CLI entrypoint, flags (`--banner`, `--no-banner`, `--check`, `--highlight`, `init`, `doctor`, `setup`, `trust`, `tasks`, `task`, `hash`) |
| `lib.rs` | Crate root re-exports and `#![forbid(unsafe_code)]` enforcement |
| `lexer.rs` | Tokenizer, single/double quote parsing, `$var` / `${var}` interpolation parts, comments |
| `ast.rs` | AST definitions (`Program`, `Stmt`, `StmtKind`, `Expr`, `Cmd`, `PkgOp`, `PathOp`, `BannerAction`) |
| `parser.rs` | Recursive-descent parser with `MAX_PARSE_DEPTH = 64`, contextual block-end errors, and hints |
| `value.rs` | Runtime value types (`Str`, `Int`, `Bool`, `List`, `Null`) and truthiness/display rules |
| `error.rs` | Structured syntax/runtime/IO errors with optional line, column, and hint |
| `interp.rs` | Tree-walking interpreter, local function scopes (`MAX_CALL_DEPTH = 32`), pipelines, direct OS pipes, `load` cycle guard |
| `compat.rs` | v0.1 compatibility layer (`Action` enum and `parse`) |
| `fs_ops.rs` | Safe file ops, non-overwrite copy/move/rename, preview/apply remove & replace, recursive search |
| `archive.rs` | Pure-Rust `.tar` (`ustar` + `LongLink`), `.gz` / `.tar.gz` (RFC 1951 DEFLATE/inflate), `.zip` with zip-slip/bomb guards |
| `net.rs` | Native HTTP/1.1 TCP downloads (timeouts, chunked decoding, ≤ 5 redirects) + `curl --proto =https --tlsv1.2` HTTPS |
| `sysinfo.rs` | Disk usage, memory usage, and process inspection (native `/proc` on Linux/Android, OS adapters on macOS/Windows) |
| `packages.rs` | 24-package validated registry and preview/apply adapters (`apt-get`, `dnf`, `pacman`, `apk`, Homebrew, WinGet) |
| `crypto.rs` | Pure-Rust FIPS 180-4 SHA-256 implementation |
| `toml_lite.rs` | Strict pure-Rust TOML subset parser with size/count limits |
| `workspace.rs` | `veysh.toml` schema validation, semver constraints, SHA-256 trust store, 3-color DFS task cycle detection, setup/doctor/task runner |
| `ui.rs` | Embedded `logo.ansi` + `logo-mobile.ansi`, safe SGR sanitizer, `strip_ansi`, Unicode display width, compact prompt, banner state |
| `repl.rs` | Interactive REPL with RAII `stty` guard on Unix TTYs, wrap-safe `LineRenderer`, `Ctrl+R`, line-buffered Windows fallback |
| `highlight.rs` | Token-based syntax highlighter (`NO_COLOR`-aware) |
| `completion.rs` | Contextual Tab completion (commands, paths, flags, packages) |
| `history.rs` | Persistent command history (`~/.veysh_history`) |
| `help.rs` | Built-in `HELP` summary and 15 contextual help topics |

---

## Test Suites & Fuzz Targets

- **Integration tests (`tests/`):** `cli.rs`, `commands.rs`, `fuzz_regressions.rs`, `language.rs`, `packages.rs`, `ui.rs`, `workspace.rs` (`48` tests passing on Linux, Windows, macOS, and Termux).
- **Fuzz targets (`fuzz/`, isolated workspace):** `lexer_parser`, `toml_manifest`, `archive_parsers`, `url_and_version`.
- **Installer end-to-end checks:** Executed in `.github/workflows/ci.yml` on Ubuntu, macOS, and Windows (plus native Termux verification).
