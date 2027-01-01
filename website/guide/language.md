# Language Reference

Veysh `v0.4.0-beta.1` is parsed by a dedicated lexer (`src/lexer.rs`) and recursive-descent parser (`src/parser.rs`, max nesting depth `64`) into an AST (`src/ast.rs`), then executed by a tree-walking interpreter (`src/interp.rs`).

---

## 1. Comments & Quoting

- **Comments:** `#` begins a comment at a word boundary outside quotes.
- **Single quotes (`'...'`):** Raw literal strings. No variable expansion. Backslashes are literal; doubled `''` yields `'`.
- **Double quotes (`"..."`):** Backslashes are literal (so `"C:\Users\Dev\file.txt"` needs no escaping). Doubled `""` yields `"`. `$var` and `${var}` expand variables; `$$` yields literal `$`.
- **Built-in interpolation variables:** Inside double-quoted strings (`"..."`), `$os`, `$arch`, and `$location` resolve dynamically when not shadowed by a user variable. Outside quotes, use `print "Running on $os ($arch)"` (unquoted `$os` in `say` looks up user variables only).
- **Spacing rule for arithmetic:** Always put spaces around `-` and `/` in math (e.g., `count - 1`, `total / 2`) because hyphens and slashes are valid inside bare paths, flags, and URLs.

---

## 2. Data Types & Variables

| Type | Examples | Notes |
| --- | --- | --- |
| `string` | `"hello"`, `'raw'` | UTF-8; supports Unicode and emoji |
| `integer` | `0`, `42`, `-7` | Signed 64-bit (`i64`) |
| `boolean` | `true`, `false` (`yes`, `no`) | Truthiness used in `if` and `while` |
| `list` | `["a", "b", "c"]` | Zero-indexed; supports negative indexing (`items[-1]`) |
| `null` | `null` (`none`) | Returned by functions without `return EXPR` |

```text
set name to "Veysh"
set count to 10 + 2 * 3
set items to ["alpha", "beta"]
append "gamma" to items
print items[0], items[-1], length of items, type of count
```

---

## 3. Operators (Lowest → Highest Precedence)

| Precedence | Operators |
| --- | --- |
| 1 | `or`, `\|\|` |
| 2 | `and`, `&&` |
| 3 | `not` |
| 4 | `==`, `!=`, `<`, `<=`, `>`, `>=`, `is`, `is not`, `equals`, `contains`, `starts with`, `ends with` |
| 5 | `+`, `-` |
| 6 | `*`, `/`, `%` |
| 7 | unary `-` |
| 8 | indexing `x[i]` |

---

## 4. Built-In Expression Helpers

| Helper | Example | Result |
| --- | --- | --- |
| `upper EXPR` | `upper "veysh"` | `"VEYSH"` |
| `lower EXPR` | `lower "VEYSH"` | `"veysh"` |
| `trim EXPR` | `trim "  hi  "` | `"hi"` |
| `split TEXT by DELIM` | `split "a,b,c" by ","` | `["a", "b", "c"]` |
| `join LIST with DELIM` | `join ["a", "b"] with "-"` | `"a-b"` |
| `length of EXPR` | `length of "hello"` | `5` |
| `type of EXPR` | `type of 42` | `"integer"` |
| `env "NAME"` | `env "HOME"` | Value or `null`/empty |
| `path join A B` | `path join "src" "main.rs"` | `"src/main.rs"` (or `\` on Windows) |
| `path parent/name/stem/ext/normalize/abs/exists P` | `path ext "app.vey"` | `"vey"` |

---

## 5. Conditions & Existence Predicates

```text
if tool "git" meets ">=2.0"
    say "Git is ready on $os ($arch)"
elif file "README.md" exists
    say "Found README"
else
    say "Fallback"
end
```

Supported predicates:
- `file PATH exists` / `file PATH is missing`
- `folder PATH exists` / `folder PATH is missing`
- `path PATH exists` / `path PATH is missing`
- `tool NAME exists` / `tool NAME is missing` / `tool NAME is installed`
- `tool NAME meets ">=1.2.3"`
- `PROG is missing` / `PROG is installed`

---

## 6. Loops

```text
# Range loop (inclusive)
for i in 1 to 5
    if i == 3
        continue
    end
    print i
end

# Directory iteration
for file in files in "src" ending with ".rs"
    print file
end

# While loop
set n to 3
while n > 0
    print n
    set n to n - 1
end
```

`break` exits the innermost loop; `continue` advances to the next iteration.

---

## 7. Functions, Modules & Script Arguments

```text
fn greet(person)
    return "Hello, " + person + "!"
end

print greet("world")
load "examples/helpers.vey"
```

- Functions push a local scope and enforce a recursion limit of **`32`** to prevent stack overflows.
- `load "path.vey"` (alias `source`) detects and rejects circular loads.
- Command-line arguments passed after a script filename (`veysh run.vey alpha beta`) are available in the `ARGS` list variable.
- Use `veysh --check script.vey` to parse the entire file before running anything.

---

## 8. Pipelines & Capturing Output

```text
list files | where ends with ".rs" | sort
read app.log | search -i "error" | unique | head 10
show running processes | search "veysh"
set hits to read app.log | search "ERROR"
run git log | head 5
```

- Safe built-in pipeline stages pass structured lines in-memory — never via Bash or `cmd`.
- Chaining two or more `run` commands connects direct OS pipes via `Stdio::piped()`.
- Scripts are parsed completely **before** execution starts, so syntax errors abort cleanly with line numbers and hints without partial side effects.
