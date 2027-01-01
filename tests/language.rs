use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use veysh::{block_depth, parse_program, Shell, Value};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "veysh-lang-{}-{}-{seq}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run_script(dir: &Path, src: &str) -> String {
    let mut sh = Shell::new(dir.to_path_buf()).unwrap();
    let mut out = Vec::new();
    sh.script(src, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn variables_types_and_arithmetic() {
    let dir = TestDir::new();
    let out = run_script(
        &dir.0,
        r#"
set name to "Junaid"
set count to 10 + 2 * 3
set neg to -7
set flag to true
set empty_val to null
set items to ["alpha", "beta", "gamma"]
append "delta" to items
print name
print count
print neg
print flag
print type of name, type of count, type of flag, type of items, type of empty_val
print items[0], items[-1], length of items
print (10 - 3) * 2
print 15 / 3, 17 % 5
print "Hello, " + name + "!"
say "Hi $name and ${name} (cost $$5)"
say 'Literal $name stays untouched'
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        vec![
            "Junaid",
            "16",
            "-7",
            "true",
            "string integer boolean list null",
            "alpha delta 4",
            "14",
            "5 2",
            "Hello, Junaid!",
            "Hi Junaid and Junaid (cost $5)",
            "Literal $name stays untouched",
        ]
    );
}

#[test]
fn string_and_list_helpers() {
    let dir = TestDir::new();
    let out = run_script(
        &dir.0,
        r#"
set raw to "  hello,world,veysh  "
set clean to trim raw
set parts to split clean by ","
print upper parts[0]
print lower "VEYSH"
print join parts with " | "
print length of clean
print parts contains "world"
print clean starts with "hello"
print clean ends with "veysh"
"#,
    );
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        vec![
            "HELLO",
            "veysh",
            "hello | world | veysh",
            "17",
            "true",
            "true",
            "true",
        ]
    );
}

#[test]
fn conditions_and_existence_predicates() {
    let dir = TestDir::new();
    fs::write(dir.0.join("present.txt"), "ok").unwrap();
    fs::create_dir(dir.0.join("sub")).unwrap();
    let out = run_script(
        &dir.0,
        r#"
set score to 75
if score >= 90
    say "A"
elif score >= 70 and not false
    say "B"
else
    say "C"
end
if definitely_not_a_real_veysh_tool_xyz is missing
    say "missing-tool"
end
if file "present.txt" exists
    say "file-ok"
end
if file "absent.txt" is missing
    say "file-absent"
end
if folder "sub" exists
    say "folder-ok"
end
if path "present.txt" exists
    say "path-ok"
end
set file to "present.txt"
if file is "present.txt"
    say "var-comparison-ok"
end
"#,
    );
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        vec![
            "B",
            "missing-tool",
            "file-ok",
            "file-absent",
            "folder-ok",
            "path-ok",
            "var-comparison-ok",
        ]
    );
}

#[test]
fn loops_files_range_while_break_continue() {
    let dir = TestDir::new();
    fs::write(dir.0.join("a.txt"), "one").unwrap();
    fs::write(dir.0.join("b.txt"), "two").unwrap();
    fs::write(dir.0.join("c.md"), "skip").unwrap();
    let out = run_script(
        &dir.0,
        r#"
for file in files ending with ".txt"
    print file
end
set sum to 0
for i in 1 to 5
    if i == 3
        continue
    end
    set sum to sum + i
end
print sum
set n to 5
while n > 0
    if n == 2
        break
    end
    set n to n - 1
end
print n
"#,
    );
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        vec!["a.txt", "b.txt", "12", "2"]
    );
}

#[test]
fn functions_recursion_and_scoping() {
    let dir = TestDir::new();
    let out = run_script(
        &dir.0,
        r#"
set outer to "global"
fn greet(person)
    set outer to "local"
    return "Hello, " + person + " (" + outer + ")"
end
fn factorial(n)
    if n <= 1
        return 1
    end
    return n * factorial(n - 1)
end
print greet("Junaid")
print outer
print factorial(6)
call greet("World")
"#,
    );
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        vec!["Hello, Junaid (local)", "global", "720"]
    );
}

#[test]
fn reusable_script_loading_and_circular_detection() {
    let dir = TestDir::new();
    fs::write(
        dir.0.join("helpers.vey"),
        "fn double(x)\n    return x * 2\nend\nset banner to \"ready\"\n",
    )
    .unwrap();
    fs::write(dir.0.join("a.vey"), "load \"b.vey\"\n").unwrap();
    fs::write(dir.0.join("b.vey"), "load \"a.vey\"\n").unwrap();

    let out = run_script(
        &dir.0,
        "load \"helpers.vey\"\nprint banner\nprint double(21)\n",
    );
    assert_eq!(out.lines().collect::<Vec<_>>(), vec!["ready", "42"]);

    let mut sh = Shell::new(dir.0.clone()).unwrap();
    let err = sh.script("load \"a.vey\"\n", &mut Vec::new()).unwrap_err();
    assert!(err.to_string().contains("circular load"), "got: {err}");
}

#[test]
fn syntax_errors_include_lines_and_suggestions() {
    let e1 = parse_program("say \"unclosed").unwrap_err();
    assert_eq!(e1.line, Some(1));
    assert!(e1.suggestion.is_some());

    let e2 = parse_program("if true\n  say ok\n").unwrap_err();
    assert_eq!(e2.line, Some(1));
    assert!(e2.to_string().contains("unclosed 'if'"));

    let e3 = parse_program("say hi\nend\n").unwrap_err();
    assert_eq!(e3.line, Some(2));
    assert!(e3.to_string().contains("unexpected 'end'"));

    let e4 = parse_program("else\n").unwrap_err();
    assert!(e4.to_string().contains("unexpected 'else'"));

    let e5 = parse_program("set x 5\n").unwrap_err();
    assert!(e5.to_string().contains("expected 'to'"));

    let e6 = parse_program("craete folder x\n").unwrap_err();
    assert!(
        e6.to_string().contains("did you mean 'create'"),
        "got: {e6}"
    );

    let e7 = parse_program("set if to 1\n").unwrap_err();
    assert!(e7.to_string().contains("reserved keyword"));

    let e8 = parse_program("remove file x --force\n").unwrap_err();
    assert!(e8.to_string().contains("--apply"));
}

#[test]
fn runtime_errors_and_limits() {
    let dir = TestDir::new();
    let mut sh = Shell::new(dir.0.clone()).unwrap();

    assert!(sh.line("print 10 / 0", &mut Vec::new()).is_err());
    assert!(sh.line("print 10 % 0", &mut Vec::new()).is_err());
    assert!(sh.line("break", &mut Vec::new()).is_err());
    assert!(sh.line("continue", &mut Vec::new()).is_err());
    assert!(sh.line("return 1", &mut Vec::new()).is_err());
    assert!(sh
        .line("set a to [1, 2]; print a[5]", &mut Vec::new())
        .is_err());
    assert!(sh
        .script("fn boom()\n  return boom()\nend\nboom()\n", &mut Vec::new())
        .unwrap_err()
        .to_string()
        .contains("recursion depth"));
    assert!(sh
        .script("fn f(x)\n  return x\nend\nf(1, 2)\n", &mut Vec::new())
        .unwrap_err()
        .to_string()
        .contains("expects 1 argument"));
}

#[test]
fn unicode_crlf_and_windows_paths() {
    let dir = TestDir::new();
    let out = run_script(
        &dir.0,
        "set greeting to \"नमस्ते 🚀 مرحبا\"\r\nset win to \"C:\\Users\\Junaid\\My Docs\\file.txt\"\r\nprint greeting\r\nprint win\r\n",
    );
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        vec!["नमस्ते 🚀 مرحبا", r"C:\Users\Junaid\My Docs\file.txt"]
    );
    // Verify block_depth handles CRLF and nested blocks properly.
    assert_eq!(block_depth("if true\r\n  for i in 1 to 3\r\n"), 2);
    assert_eq!(block_depth("if true\r\n  say ok\r\nend\r\n"), 0);
}

#[test]
fn script_parses_entire_file_before_running() {
    let dir = TestDir::new();
    let mut sh = Shell::new(dir.0.clone()).unwrap();
    let err = sh
        .script(
            "create folder should_not_exist\nset x to 1\nunknown_cmd_xyz\n",
            &mut Vec::new(),
        )
        .unwrap_err();
    assert_eq!(err.line, Some(3));
    assert!(!dir.0.join("should_not_exist").exists());

    // Pre-seeded variables work properly.
    sh.set_var("greeting", Value::Str("preset".into()));
    let mut out = Vec::new();
    sh.line("print greeting", &mut out).unwrap();
    assert_eq!(String::from_utf8(out).unwrap().trim(), "preset");
}
