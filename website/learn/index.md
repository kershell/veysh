<p align="center">
  <img src="/assets/veysh-symbol.png" alt="Veysh emblem" width="90">
</p>

# Learn Veysh Script

A **free, hands-on mini-course** teaching Veysh (`v0.4.0-beta.1`) from your very first command to automating a real cross-platform developer workspace.

Every code example in this course has been executed against the real `veysh 0.4.0-beta.1` interpreter.

---

## Who This Course Is For

- Beginners learning readable command-line scripting for the first time.
- Developers tired of maintaining separate Bash and PowerShell scripts for Windows, Linux, macOS, and Termux.

## Prerequisites

Install Veysh first (see [Installation](/guide/installation)). Verify it works from any directory:

```sh
veysh --version
```

---

## Course Syllabus

| Lesson | Topic | What You Build / Practice |
| --- | --- | --- |
| [Lesson 1 First Command](/learn/lesson-1) | Introduction & your first command | Run `say`, `print`, `show location`, `-c`, and `.vey` files |
| [Lesson 2 Variables and Types](/learn/lesson-2) | Variables, strings & data types | Quotes, interpolation, integers, booleans, lists, `null` |
| [Lesson 3 Arithmetic and Operators](/learn/lesson-3) | Arithmetic, expressions & operators | Math precedence, spacing rule, comparisons, `and`/`or`/`not` |
| [Lesson 4 Conditions and Loops](/learn/lesson-4) | `if` statements, conditions & loops | Existence checks, `for in`, `1 to N`, `while`, `break`/`continue` |
| [Lesson 5 Functions and Scripts](/learn/lesson-5) | Functions & reusable `.vey` scripts | `fn`, local scope, `load`, `ARGS`, `--check` |
| [Lesson 6 File and Directory Automation](/learn/lesson-6) | File & directory automation | Safe create/copy/move/rename/remove, search/replace, archives, `hash` |
| [Lesson 7 Pipelines Native Commands and Env](/learn/lesson-7) | Pipelines, native commands & env vars | Structured filters, `run` pipes, `env`/`set env`, `path` helpers |
| [Lesson 8 Universal Developer Workspace](/learn/lesson-8) | Building a universal developer workspace | `veysh.toml`, `init`, `doctor`, `setup`, `trust`, tasks |
| [Capstone Cross Platform Workspace](/learn/capstone) | **Capstone Project** | Build and automate a complete portable `starter-kit` workspace |

---

## How to Run Lesson Examples

- **Interactively:** Launch `veysh` and type each line at the `veysh >` prompt.
- **One-liner:** `veysh -c 'say Hello, Veysh!'`
- **Script file:** Save to `lesson.vey`, syntax-check with `veysh --check lesson.vey`, then run `veysh lesson.vey`.
