use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use veysh::{install_plan, parse, words, Action, Backend, Shell};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "veysh-test-{}-{}-{seq}",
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

#[test]
fn parsing_quotes_paths_and_comments() {
    assert_eq!(
        words(r#"copy "A B.txt" to "C:\Users\file.txt" # test"#).unwrap(),
        vec!["copy", "A B.txt", "to", r"C:\Users\file.txt"]
    );
    assert_eq!(words(r#"say "a""b" ''"#).unwrap(), vec!["say", "a\"b", ""]);
    assert!(words("say 'unfinished").is_err());
    assert_eq!(
        parse(&words("create folder Projects").unwrap()).unwrap(),
        Action::Mkdir("Projects".into())
    );
    assert!(parse(&words("remove file x --force").unwrap()).is_err());
}
#[test]
fn native_plans() {
    assert_eq!(
        install_plan(Backend::Pacman, "python").unwrap().args,
        vec!["-S", "python"]
    );
    assert_eq!(
        install_plan(Backend::Apt, "python").unwrap().args,
        vec!["install", "python3"]
    );
    assert_eq!(
        install_plan(Backend::Brew, "nodejs").unwrap().args,
        vec!["install", "node"]
    );
    assert_eq!(
        install_plan(Backend::Winget, "git").unwrap().args,
        vec!["install", "--id", "Git.Git", "--exact", "--source", "winget"]
    );
    for backend in [
        Backend::Apt,
        Backend::Dnf,
        Backend::Pacman,
        Backend::Apk,
        Backend::Brew,
        Backend::Winget,
    ] {
        assert!(install_plan(backend, "git; bad").is_err());
    }
}
#[test]
fn script_directory_and_copy() {
    let dir = TestDir::new();
    fs::write(dir.0.join("notes.txt"), "hello").unwrap();
    let mut sh = Shell::new(dir.0.clone()).unwrap();
    let mut out = Vec::new();
    sh.script("create folder Projects\ncopy notes.txt to Projects/notes.txt\nenter Projects\nread notes.txt\nfind files ending with .txt",&mut out).unwrap();
    assert_eq!(
        fs::read_to_string(dir.0.join("Projects/notes.txt")).unwrap(),
        "hello"
    );
    assert!(String::from_utf8(out).unwrap().contains("notes.txt"));
    assert!(sh
        .line("copy notes.txt to notes.txt", &mut Vec::new())
        .is_err());
}
#[test]
fn preview_removal_and_apply() {
    let dir = TestDir::new();
    fs::write(dir.0.join("sample"), "data").unwrap();
    let mut sh = Shell::new(dir.0.clone()).unwrap();
    sh.line("remove file sample", &mut Vec::new()).unwrap();
    assert!(dir.0.join("sample").exists());
    sh.line("remove file sample --apply", &mut Vec::new())
        .unwrap();
    assert!(!dir.0.join("sample").exists());
}
#[test]
fn script_parses_before_acting() {
    let dir = TestDir::new();
    let mut sh = Shell::new(dir.0.clone()).unwrap();
    assert!(sh
        .script("create folder unexpected\nnot-a-command", &mut Vec::new())
        .is_err());
    assert!(!dir.0.join("unexpected").exists());
}
#[test]
fn stop_on_runtime_error() {
    let dir = TestDir::new();
    let mut sh = Shell::new(dir.0.clone()).unwrap();
    assert!(sh
        .script("read missing\ncreate folder unexpected", &mut Vec::new())
        .is_err());
    assert!(!dir.0.join("unexpected").exists());
}
#[test]
fn cli_entrypoint() {
    let bin = env!("CARGO_BIN_EXE_veysh");

    let output = Command::new(bin)
        .args(["-c", "say hello"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "hello");

    let version = Command::new(bin).arg("--version").output().unwrap();
    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains("veysh 0.4.0-beta.1"));

    let topic = Command::new(bin)
        .args(["--help", "packages"])
        .output()
        .unwrap();
    assert!(topic.status.success());
    assert!(String::from_utf8_lossy(&topic.stdout).contains("WinGet"));

    let bad = Command::new(bin)
        .args(["-c", "not-a-command"])
        .output()
        .unwrap();
    assert!(!bad.status.success());

    let dir = TestDir::new();
    let script = dir.0.join("greet.vey");
    fs::write(&script, "set target to ARGS[0]\nsay \"Hello, $target!\"\n").unwrap();
    let check = Command::new(bin)
        .arg("--check")
        .arg(&script)
        .output()
        .unwrap();
    assert!(check.status.success());
    assert!(String::from_utf8_lossy(&check.stdout).contains("OK:"));

    let hl = Command::new(bin)
        .env("NO_COLOR", "1")
        .arg("--highlight")
        .arg(&script)
        .output()
        .unwrap();
    assert!(hl.status.success());
    assert!(String::from_utf8_lossy(&hl.stdout).contains("set target to ARGS[0]"));

    let run_script = Command::new(bin)
        .arg(&script)
        .arg("Junaid")
        .output()
        .unwrap();
    assert!(run_script.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run_script.stdout).trim(),
        "Hello, Junaid!"
    );

    // Piped multi-line stdin executes as blocks cleanly.
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"set x to 2\nif x == 2\n  print x * 10\nend\n")
        .unwrap();
    let piped = child.wait_with_output().unwrap();
    assert!(piped.status.success());
    assert_eq!(String::from_utf8_lossy(&piped.stdout).trim(), "20");

    // Verify existing example scripts pass syntax check.
    let ex1 = Command::new(bin)
        .args(["--check", "examples/setup.vey"])
        .output()
        .unwrap();
    assert!(
        ex1.status.success(),
        "{}",
        String::from_utf8_lossy(&ex1.stderr)
    );
}

#[test]
fn cli_check_fails_on_bad_script_and_does_not_run() {
    let dir = TestDir::new();
    let script = dir.0.join("bad.vey");
    fs::write(&script, "create folder oops\nif true\n  say hi\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_veysh"))
        .arg("--check")
        .arg(&script)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unclosed 'if'"));
    assert!(!dir.0.join("oops").exists());
}
