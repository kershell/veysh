# Lesson 1: Introduction and Your First Command


---

## Learning Objective

Launch Veysh, run commands interactively and as a `.vey` script, and understand the difference between `say` and `print`.

## Key Concepts

- **`say`** prints literal words (great for quick messages and `$var` interpolation).
- **`print`** evaluates full expressions (strings, math, lists, function calls).
- **`#`** starts a comment outside quotes.
- **`veysh --check FILE.vey`** validates syntax without running anything.

## Examples

```text
# hello.vey
say Hello from Veysh!
print "2 + 3 =", 2 + 3
print "Running on $os ($arch)"
```

Save as `hello.vey` and run:

```sh
veysh --check hello.vey
veysh hello.vey
```

**Expected output (Linux/Android example; `$os`/`$arch` match your machine):**

```text
OK: hello.vey (3 top-level statement(s))
Hello from Veysh!
2 + 3 = 5
Running on android (aarch64)
```

## Practice Exercises

1. Print your favorite greeting using `say`.
2. Use `print` to display the result of `10 * 4`.
3. Create a `greet.vey` script that checks cleanly with `veysh --check greet.vey` and prints your OS and architecture.

<details>
<summary>Show Solutions</summary>

```text
# greet.vey
say Welcome to Veysh!
print 10 * 4
print "Platform: $os / $arch"
```

Run `veysh --check greet.vey` then `veysh greet.vey`.

</details>

## Common Mistakes

- **Using `say 2 + 3` expecting `5`:** `say` prints literal words (`2 + 3`). Use `print 2 + 3` to evaluate math.
- **Missing quotes on `print Hello`:** `print` treats unquoted names as variables; write `print "Hello"` or `say Hello`.
