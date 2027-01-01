# Lesson 6: File and Directory Automation


---

## Learning Objective

Automate files, directories, literal search/replace, SHA-256 verification, and pure-Rust `.tar.gz`/`.zip` archives safely without accidental overwrites or deletions.

## Key Concepts

- `copy`, `move`, `rename`, `create file`, `write`, `compress`, and `extract` **never overwrite** by default.
- `remove file` and `replace` **preview first**; pass `--apply` only after inspecting.
- `compress` and `extract` are pure Rust (`.tar`, `.tar.gz`, `.tgz`, `.gz`, `.zip`) and block zip-slip, absolute paths, and symlinks.

## Examples

```text
# Create workspace folders and files safely
create folder demo_lab
create file demo_lab/notes.txt with "hello veysh"
append "line two" to file demo_lab/notes.txt
read demo_lab/notes.txt

# Copy, rename, search, and preview replace
copy demo_lab/notes.txt to demo_lab/copy.txt
rename demo_lab/copy.txt to archive.txt
search -i "veysh" in demo_lab/notes.txt
replace "two" with "2" in demo_lab/notes.txt
replace "two" with "2" in demo_lab/notes.txt --apply

# Archive and inspect checksum
compress demo_lab to demo_lab.tar.gz
extract demo_lab.tar.gz --preview
hash demo_lab.tar.gz

# Preview deletion before applying
remove file demo_lab/archive.txt
```

## Practice Exercises

1. Create folder `scratch_ex`, write `"alpha"` to `scratch_ex/a.txt`, and copy it to `scratch_ex/b.txt`.
2. Try copying `scratch_ex/a.txt` to `scratch_ex/b.txt` again and observe Veysh's non-overwrite protection.
3. Compress `scratch_ex` into `scratch_ex.zip` and verify its entries with `--preview`.

<details>
<summary>Show Solutions</summary>

```text
create folder scratch_ex
create file scratch_ex/a.txt with "alpha"
copy scratch_ex/a.txt to scratch_ex/b.txt
compress scratch_ex to scratch_ex.zip
extract scratch_ex.zip --preview
```

</details>

## Common Mistakes

- **Expecting `remove file` to delete immediately:** Without `--apply`, it only previews the file size and path.
- **Using `rename` to move between folders:** `rename` stays inside the same directory; use `move` across directories.
