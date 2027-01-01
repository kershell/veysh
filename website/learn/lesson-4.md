# Lesson 4: If Statements, Conditions and Loops


---

## Learning Objective

Control script flow with `if`/`elif`/`else`/`end`, system/file existence predicates, `for` loops, `while` loops, `break`, and `continue`.

## Key Concepts

- Every block (`if`, `for`, `while`, `fn`) closes with **`end`**.
- Existence predicates: `file PATH exists`, `file PATH is missing`, `folder PATH exists`, `tool NAME meets ">=VER"`, `PROG is missing`.
- `for i in 1 to 5` loops inclusively from `1` through `5`.
- `break` stops the loop; `continue` skips to the next iteration.

## Examples

```text
set score to 85
if score >= 90
    print "Grade: A"
elif score >= 80
    print "Grade: B"
else
    print "Grade: C"
end

set total to 0
for i in 1 to 5
    if i == 3
        continue
    end
    set total to total + i
end
print "Sum skipping 3:", total

set n to 3
while n > 0
    print "countdown:", n
    set n to n - 1
end
```

**Expected output:**

```text
Grade: B
Sum skipping 3: 12
countdown: 3
countdown: 2
countdown: 1
```

## Practice Exercises

1. Print `"even"` or `"odd"` for each number from `1` to `4` using `% 2`.
2. Sum integers from `1` to `10` using a `while` loop, stopping early with `break` if the running sum exceeds `15`.
3. Check whether `file "README.md" exists` and print a message.

<details>
<summary>Show Solutions</summary>

```text
for i in 1 to 4
    if i % 2 == 0
        print i, "even"
    else
        print i, "odd"
    end
end

set s to 0
set k to 1
while k <= 10
    set s to s + k
    if s > 15
        break
    end
    set k to k + 1
end
print "stopped at:", s

if file "README.md" exists
    say "README found"
else
    say "README missing"
end
```

</details>

## Common Mistakes

- **Forgetting `end`:** Veysh reports the opening line and column so you can close the matching block cleanly.
- **Infinite `while` loop:** Make sure the loop variable changes each pass (`set n to n - 1`).
