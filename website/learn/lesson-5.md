# Lesson 5: Functions and Reusable `.vey` Scripts


---

## Learning Objective

Encapsulate reusable logic in functions with `fn`/`return`, organize helpers into separate `.vey` files with `load`, and read CLI arguments via `ARGS`.

## Key Concepts

- Functions create a **local scope** and enforce a maximum recursion depth of **`32`**.
- `load "path/to/helpers.vey"` (alias `source`) executes a file in the current session and detects circular loads automatically.
- Arguments passed after a script path (`veysh app.vey alpha beta`) populate the `ARGS` list.

## Examples

### `helpers.vey`

```text
fn banner_line(label)
    return "=== " + upper label + " ==="
end
```

### `main.vey`

```text
load "helpers.vey"

fn double(n)
    return n * 2
end

print banner_line("demo")
print "double(7) =", double(7)
print "args count:", length of ARGS
```

Run:

```sh
veysh main.vey first second
```

**Expected output:**

```text
=== DEMO ===
double(7) = 14
args count: 2
```

## Practice Exercises

1. Write a function `square(x)` that returns `x * x`, then print `square(9)`.
2. Move `square` into `math_helpers.vey` and load it from `run_math.vey`.
3. Read `ARGS[0]` safely only when `length of ARGS > 0`.

<details>
<summary>Show Solutions</summary>

```text
# math_helpers.vey
fn square(x)
    return x * x
end

# run_math.vey
load "math_helpers.vey"
print square(9)
if length of ARGS > 0
    print "first arg:", ARGS[0]
end
```

</details>

## Common Mistakes

- **Circular `load`:** If `a.vey` loads `b.vey` and `b.vey` loads `a.vey`, Veysh stops with a clear circular-load error.
- **Unbounded recursion:** Recursive calls stop cleanly at depth `32`.
