# Lesson 7: Pipelines, Native Commands and Environment Variables


---

## Learning Objective

Filter and transform text with portable pipelines, invoke native binaries safely with `run`, manage scoped environment variables, and manipulate file paths across OSes.

## Key Concepts

- Structured pipelines run inside Veysh (no Bash or `cmd` needed).
- `run PROGRAM ARGS...` executes native binaries directly via argv (zero shell injection). Chaining two `run` commands connects direct OS pipes.
- `set env NAME to VALUE` scopes environment variables to your session and child `run` processes.
- `path` helpers handle both `/` and `\` cleanly across Linux, macOS, Windows, and Termux.

## Examples

```text
# Environment variables
set env COURSE_MODE to "practice"
print env "COURSE_MODE"

# Portable paths
print path join "src" "main.rs"
print path stem "report.tar.gz"
print path ext "main.rs"
print path normalize "C:\Users\Dev\Docs\..\notes.txt"

# Structured pipeline over a file (backslashes are literal in quotes, so use lines in a file)
create file fruits.txt with "pear"
append "apple" to file fruits.txt
append "banana" to file fruits.txt
append "apple" to file fruits.txt
read fruits.txt | sort | unique | head 2

# Native command
run git --version
```

**Expected output (Linux/Android example):**

```text
practice
src/main.rs
report.tar
rs
C:\Users\Dev\notes.txt
Created .../fruits.txt
Appended to .../fruits.txt
Appended to .../fruits.txt
Appended to .../fruits.txt
apple
banana
git version 2.56.1
```

## Practice Exercises

1. List files in your current directory, keep only entries ending with `.md`, and sort them.
2. Count lines in `README.md` using `read README.md | count lines`.
3. Set `set env GREETING to "hi"` and inspect it with `env GREETING`.

<details>
<summary>Show Solutions</summary>

```text
list files | where ends with ".md" | sort
read README.md | count lines
set env GREETING to "hi"
env GREETING
```

</details>

## Common Mistakes

- **Calling external commands without `run`:** Use `run git status` (not bare `git status`) so built-ins and external execution stay clearly separated.
- **Putting quotes around flags incorrectly:** Pass flags as separate argv tokens (`run git log --oneline`).
