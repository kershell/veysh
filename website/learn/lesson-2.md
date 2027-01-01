# Lesson 2: Variables, Strings and Data Types


---

## Learning Objective

Declare variables, choose between single and double quotes, interpolate values, and work with all five Veysh data types.

## Key Concepts

Veysh has five types: `string`, `integer`, `boolean` (`true`/`false`), `list`, and `null`.

- **Double quotes (`"..."`)** expand `$var` and `${var}`; `$$` yields a literal `$`. Backslashes are **literal** (great for Windows paths!).
- **Single quotes (`'...'`)** are raw literals — no variable expansion.
- **Lists** are zero-indexed and support negative indexing (`items[-1]`).

## Examples

```text
set name to "Veysh"
set version to 4
set active to true
set tags to ["fast", "safe"]
append "portable" to tags

print "Welcome to $name (cost $$0)"
print 'Raw literal: $name'
print "Path: C:\Users\Dev\notes.txt"
print tags[0], tags[-1], length of tags
print type of version, type of active, type of null
```

**Expected output:**

```text
Welcome to Veysh (cost $0)
Raw literal: $name
Path: C:\Users\Dev\notes.txt
fast portable 3
integer boolean null
```

## Practice Exercises

1. Store your name and current year in variables and print `"Hi <name>, year <year>"`.
2. Create a list of 3 languages, append a 4th, and print its length and last item.
3. Print a Windows path containing backslashes inside double quotes without escaping.

<details>
<summary>Show Solutions</summary>

```text
set learner to "Alex"
set year to 2027
print "Hi $learner, year $year"

set langs to ["Rust", "Python", "JS"]
append "Veysh" to langs
print length of langs, langs[-1]

print "C:\Projects\veysh\README.md"
```

</details>

## Common Mistakes

- **Escaping backslashes unnecessarily:** `"C:\\Users"` produces *two* backslashes in Veysh because backslashes inside quotes are literal.
- **Expecting `$var` inside `'...'`:** Single quotes never interpolate variables.
