# Lesson 3: Arithmetic, Expressions and Operators


---

## Learning Objective

Write accurate arithmetic, comparison, boolean, and string-matching expressions — and avoid the `-`/`/` spacing trap.

## Key Concepts

- Arithmetic operators: `+`, `-`, `*`, `/`, `%` (standard precedence; parentheses override).
- **Spacing rule:** Put spaces around `-` and `/` in math (`a - b`, `a / b`), because hyphens and slashes appear in filenames, flags, and URLs.
- Comparisons: `==`, `!=`, `<`, `<=`, `>`, `>=`, `is`, `is not`, `equals`.
- String/list checks: `contains`, `starts with`, `ends with`.
- Boolean logic: `and` (`&&`), `or` (`||`), `not`.

## Examples

```text
set a to 20
set b to 6
print a + b, a - b, a * b, a / b, a % b
print (2 + 3) * 4

set title to "veysh-setup.vey"
print title starts with "veysh", title ends with ".vey", title contains "setup"
print (a > 10) and not (b == 0)
```

**Expected output:**

```text
26 14 120 3 2
20
true true true
true
```

## Practice Exercises

1. Compute the remainder when `47` is divided by `5`.
2. Check whether `"README.md"` ends with `".md"` and does not start with `"temp"`.
3. Evaluate `100 - 25 / 5` and verify operator precedence.

<details>
<summary>Show Solutions</summary>

```text
print 47 % 5
set doc to "README.md"
print (doc ends with ".md") and not (doc starts with "temp")
print 100 - 25 / 5
```

Expected output: `2`, `true`, `95`.

</details>

## Common Mistakes

- **Writing `a-b` without spaces:** Veysh reads `a-b` as a single identifier/word, not subtraction. Always write `a - b`.
- **Expecting floating-point division:** Integers are `i64`, so `20 / 6` returns `3`.
