use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use veysh::{
    crypto::{sha256_file_hex, sha256_hex},
    toml_lite::{parse_toml, MAX_TOML_BYTES},
    workspace::{
        check_tool, extract_version, is_manifest_trusted, trust_manifest, untrust_manifest,
        Manifest, SemVer, ToolSpec, ToolState, VersionReq,
    },
    Shell,
};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "veysh-ws-{}-{}-{seq}",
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
fn sha256_matches_nist_vectors_and_sha256sum() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    // Multi-block streaming check (>64 bytes).
    let dir = TestDir::new();
    let sample = dir.0.join("sample.bin");
    let data = b"Veysh universal workspace checksum test payload!\n".repeat(120);
    fs::write(&sample, &data).unwrap();
    let digest = sha256_file_hex(&sample).unwrap();
    assert_eq!(digest, sha256_hex(&data));

    if veysh::executable_on_path("sha256sum").is_some() {
        let out = Command::new("sha256sum").arg(&sample).output().unwrap();
        // GNU sha256sum prefixes the line with '\' when escaping backslashes in Windows paths.
        let sys_hex = String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .next()
            .unwrap()
            .trim_start_matches('\\')
            .to_string();
        assert_eq!(digest, sys_hex);
    }
}

#[test]
fn toml_parser_features_errors_and_limits() {
    let doc = parse_toml(
        r#"
# Comment
[workspace]
name = "demo"
folders = [
    "src",
    'win\sub',
]
[tools]
git = ">=2.30"
python = { min = "3.11", optional = true }
[tasks.build]
env.MODE = "release"
commands = ["say \"hi\u0021\""]
"#,
    )
    .unwrap();
    let ws = doc["workspace"].as_table().unwrap();
    assert_eq!(ws["name"].as_str(), Some("demo"));
    assert_eq!(
        ws["folders"].as_array().unwrap()[1].as_str(),
        Some(r"win\sub")
    );
    let py = doc["tools"].as_table().unwrap()["python"]
        .as_table()
        .unwrap();
    assert_eq!(py["optional"].as_bool(), Some(true));
    let cmd = doc["tasks"].as_table().unwrap()["build"]
        .as_table()
        .unwrap()["commands"]
        .as_array()
        .unwrap()[0]
        .as_str()
        .unwrap();
    assert_eq!(cmd, "say \"hi!\"");

    // Errors & limits
    assert!(parse_toml("[a]\nx = 1\nx = 2\n").is_err()); // duplicate key
    assert!(parse_toml("[a]\n[a]\n").is_err()); // duplicate table
    assert!(parse_toml("[[items]]\n").is_err()); // unsupported array-of-tables
    assert!(parse_toml("x = \"unclosed").is_err());
    assert!(parse_toml("arr = [1, 2").is_err());
    assert!(parse_toml("x = \"bad\\q\"").is_err());
    let huge = "a".repeat(MAX_TOML_BYTES + 1);
    assert!(parse_toml(&huge).is_err());
}

#[test]
fn version_extraction_and_constraints() {
    assert_eq!(
        extract_version("git version 2.43.0"),
        Some(SemVer {
            major: 2,
            minor: 43,
            patch: 0
        })
    );
    assert_eq!(
        extract_version("git version 2.43.0.windows.1"),
        Some(SemVer {
            major: 2,
            minor: 43,
            patch: 0
        })
    );
    assert_eq!(
        extract_version("Python 3.12.3"),
        Some(SemVer {
            major: 3,
            minor: 12,
            patch: 3
        })
    );
    assert_eq!(
        extract_version("go version go1.23.2 linux/amd64"),
        Some(SemVer {
            major: 1,
            minor: 23,
            patch: 2
        })
    );
    assert_eq!(
        extract_version("v20.11.1"),
        Some(SemVer {
            major: 20,
            minor: 11,
            patch: 1
        })
    );
    assert_eq!(
        extract_version("jq-1.7.1"),
        Some(SemVer {
            major: 1,
            minor: 7,
            patch: 1
        })
    );
    assert_eq!(extract_version("no version here"), None);

    let v = SemVer {
        major: 3,
        minor: 12,
        patch: 1,
    };
    assert!(VersionReq::parse("*").unwrap().matches(v));
    assert!(VersionReq::parse("3.11").unwrap().matches(v));
    assert!(VersionReq::parse(">=3.12.1").unwrap().matches(v));
    assert!(!VersionReq::parse(">3.12.1").unwrap().matches(v));
    assert!(VersionReq::parse("<=3.12.1").unwrap().matches(v));
    assert!(VersionReq::parse("=3.12.1").unwrap().matches(v));
    assert!(VersionReq::parse("^3.11").unwrap().matches(v));
    assert!(!VersionReq::parse("^4.0").unwrap().matches(v));
    assert!(VersionReq::parse("^0.2.3").unwrap().matches(SemVer {
        major: 0,
        minor: 2,
        patch: 9
    }));
    assert!(!VersionReq::parse("^0.2.3").unwrap().matches(SemVer {
        major: 0,
        minor: 3,
        patch: 0
    }));
    assert!(VersionReq::parse("abc").is_err());
}

#[test]
fn manifest_validation_rejects_bad_paths_cycles_and_injection() {
    // Unknown section with suggestion
    let err = Manifest::parse("[tool]\ngit = \"*\"\n").unwrap_err();
    assert!(
        err.to_string().contains("did you mean 'tools'"),
        "got: {err}"
    );

    // Path traversal / absolute / Windows drive prefix
    for bad in ["../escape", "a/../b", "/etc/passwd", r"C:\Windows\System32"] {
        let src = format!("[workspace]\nfolders = [\"{bad}\"]\n");
        let e = Manifest::parse(&src.replace('\\', "\\\\")).unwrap_err();
        assert!(
            e.to_string().contains("security error"),
            "expected security error for {bad}: {e}"
        );
    }

    // Bad env name and bad package token
    assert!(Manifest::parse("[env]\n\"BAD=NAME\" = \"1\"\n").is_err());
    assert!(Manifest::parse("[tools]\ngit = { package = \"git; id\" }\n").is_err());
    assert!(Manifest::parse("[tools]\n\"--flag\" = \"*\"\n").is_err());

    // Undefined dependency with typo hint
    let undef = Manifest::parse(
        "[tasks.build]\ndepends_on = [\"chekc\"]\n[tasks.check]\ncommands = [\"say ok\"]\n",
    )
    .unwrap_err();
    assert!(
        undef.to_string().contains("did you mean 'check'"),
        "got: {undef}"
    );

    // 3-node circular dependency detected cleanly with chain
    let cycle = Manifest::parse(
        r#"
[tasks.build]
depends_on = ["test"]
commands = ["say b"]
[tasks.test]
depends_on = ["lint"]
commands = ["say t"]
[tasks.lint]
depends_on = ["build"]
commands = ["say l"]
"#,
    )
    .unwrap_err();
    assert!(
        cycle.to_string().contains("circular task dependency"),
        "got: {cycle}"
    );
    assert!(cycle.to_string().contains("->"), "got: {cycle}");

    // Invalid Veysh syntax inside task commands caught during manifest parse
    assert!(Manifest::parse("[tasks.bad]\ncommands = [\"say \\\"unclosed\"]\n").is_err());
}

#[test]
fn version_conflict_and_missing_tool_detection() {
    let bin = env!("CARGO_BIN_EXE_veysh");
    // Incompatible minimum version against the real compiled veysh binary.
    let spec = ToolSpec {
        name: "veysh".into(),
        package: "veysh".into(),
        version_req: VersionReq::parse(">=99.0.0").unwrap(),
        optional: false,
        probe_cmd: Some(bin.to_string()),
        probe_args: vec!["--version".into()],
    };
    let chk = check_tool(&spec, None);
    assert_eq!(chk.state, ToolState::Outdated);

    // Compatible requirement passes.
    let ok_spec = ToolSpec {
        version_req: VersionReq::parse(">=0.1.0").unwrap(),
        ..spec.clone()
    };
    assert_eq!(check_tool(&ok_spec, None).state, ToolState::Ok);

    // Missing tool detected cleanly.
    let missing_spec = ToolSpec {
        name: "definitely_missing_veysh_tool_999".into(),
        package: "definitely_missing_veysh_tool_999".into(),
        version_req: VersionReq::Any,
        optional: false,
        probe_cmd: None,
        probe_args: Vec::new(),
    };
    assert_eq!(check_tool(&missing_spec, None).state, ToolState::Missing);
}

#[test]
fn init_doctor_setup_idempotency_trust_and_tasks() {
    let dir = TestDir::new();
    let trust_file = dir.0.join("trust_store.txt");
    let bin = env!("CARGO_BIN_EXE_veysh");

    // 1. `veysh init --name "My App"` creates manifest without overwriting.
    let init = Command::new(bin)
        .current_dir(&dir.0)
        .env("VEYSH_TRUST_FILE", &trust_file)
        .args(["init", "--name", "My App"])
        .output()
        .unwrap();
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    assert!(dir.0.join("veysh.toml").is_file());
    assert!(fs::read_to_string(dir.0.join("veysh.toml"))
        .unwrap()
        .contains("name = \"My App\""));

    // Second `init` without --apply must fail (non-overwrite).
    let init2 = Command::new(bin)
        .current_dir(&dir.0)
        .args(["init"])
        .output()
        .unwrap();
    assert!(!init2.status.success());

    // 2. Write a controlled manifest with folders, env, optional missing tool, and chained tasks.
    let manifest_path = dir.0.join("veysh.toml");
    fs::write(
        &manifest_path,
        r#"
[workspace]
name = "ws-test"
folders = ["src", "docs"]

[env]
WS_MODE = "portable"

[tools]
no_such_opt_tool_xyz = { min = "1.0", optional = true }

[tasks.prepare]
description = "Step 1"
commands = ["say step-1"]

[tasks.build]
description = "Step 2"
depends_on = ["prepare"]
cwd = "src"
env = { TASK_KEY = "from-task" }
commands = [
    "print env \"WS_MODE\"",
    "print env \"TASK_KEY\"",
    "show location",
]
"#,
    )
    .unwrap();

    // 3. `setup` preview makes NO changes (no folders created).
    let mut sh = Shell::new(dir.0.clone()).unwrap();
    let mut prev_out = Vec::new();
    sh.exec_setup(false, false, false, &mut prev_out).unwrap();
    let prev_txt = String::from_utf8(prev_out).unwrap();
    assert!(prev_txt.contains("Preview only"));
    assert!(!dir.0.join("src").exists());
    assert!(!dir.0.join("docs").exists());

    // 4. `setup --apply` creates folders and loads [env]; repeating is idempotent.
    let mut apply1 = Vec::new();
    sh.exec_setup(true, false, false, &mut apply1).unwrap();
    assert!(dir.0.join("src").is_dir());
    assert!(dir.0.join("docs").is_dir());
    assert_eq!(sh.env_get("WS_MODE").as_deref(), Some("portable"));
    let mut apply2 = Vec::new();
    sh.exec_setup(true, false, false, &mut apply2).unwrap();
    let apply2_txt = String::from_utf8(apply2).unwrap();
    assert!(apply2_txt.contains("already exists"));
    assert!(apply2_txt.contains("already set"));

    // 5. `doctor` reports healthy (optional missing tool does not cause failure).
    let mut doc_out = Vec::new();
    let healthy = sh.run_doctor_report(&mut doc_out).unwrap();
    assert!(healthy, "{}", String::from_utf8_lossy(&doc_out));

    // 6. Task preview works without trust; execution is blocked until trusted.
    let mut tprev = Vec::new();
    sh.exec_task("build", true, false, &mut tprev).unwrap();
    assert!(String::from_utf8(tprev)
        .unwrap()
        .contains("prepare -> build"));

    let blocked = Command::new(bin)
        .current_dir(&dir.0)
        .env("VEYSH_TRUST_FILE", &trust_file)
        .args(["task", "build"])
        .output()
        .unwrap();
    assert!(!blocked.status.success());
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("untrusted manifest"));

    // 7. Trust via CLI (`veysh trust`), run task, verify output & cwd/env isolation.
    let trusted_cmd = Command::new(bin)
        .current_dir(&dir.0)
        .env("VEYSH_TRUST_FILE", &trust_file)
        .args(["trust"])
        .output()
        .unwrap();
    assert!(trusted_cmd.status.success());

    let run_task = Command::new(bin)
        .current_dir(&dir.0)
        .env("VEYSH_TRUST_FILE", &trust_file)
        .args(["task", "build"])
        .output()
        .unwrap();
    assert!(
        run_task.status.success(),
        "{}",
        String::from_utf8_lossy(&run_task.stderr)
    );
    let task_stdout = String::from_utf8_lossy(&run_task.stdout);
    assert!(task_stdout.contains("step-1"));
    assert!(task_stdout.contains("portable"));
    assert!(task_stdout.contains("from-task"));
    assert!(task_stdout.contains("src"));

    // 8. Modifying manifest invalidates trust automatically (SHA-256 mismatch).
    let mut modified = fs::read_to_string(&manifest_path).unwrap();
    modified.push_str("\n# modified\n");
    fs::write(&manifest_path, modified).unwrap();
    let after_edit = Command::new(bin)
        .current_dir(&dir.0)
        .env("VEYSH_TRUST_FILE", &trust_file)
        .args(["task", "build"])
        .output()
        .unwrap();
    assert!(!after_edit.status.success());
    assert!(String::from_utf8_lossy(&after_edit.stderr).contains("untrusted manifest"));

    // 9. Required missing tool causes `veysh doctor` to exit non-zero and `setup --apply` skips install.
    fs::write(
        &manifest_path,
        "[tools]\nmissing_req_tool_xyz = { min = \"1.0\", package = \"tmux\" }\n",
    )
    .unwrap();
    // Use a package name that is not installed (or absent from PATH) for the check:
    // if tmux happens to exist locally, fall back to verifying with a nonexistent tool name.
    let probe_pkg = if veysh::executable_on_path("tmux").is_none() {
        "tmux"
    } else {
        "no_such_required_tool_xyz"
    };
    fs::write(
        &manifest_path,
        format!("[tools]\nmissing_req_tool_xyz = {{ min = \"1.0\", package = \"{probe_pkg}\" }}\n"),
    )
    .unwrap();
    let bad_doc = Command::new(bin)
        .current_dir(&dir.0)
        .env("VEYSH_TRUST_FILE", &trust_file)
        .args(["doctor"])
        .output()
        .unwrap();
    assert!(!bad_doc.status.success());
    assert!(String::from_utf8_lossy(&bad_doc.stdout).contains("[MISSING]"));

    let mut no_inst = Vec::new();
    sh.exec_setup(true, false, false, &mut no_inst).unwrap();
    let no_inst_txt = String::from_utf8(no_inst).unwrap();
    assert!(
        no_inst_txt.contains("Skipping 1 package install")
            || no_inst_txt.contains("[MANUAL]")
            || no_inst_txt.contains("[PLAN]"),
        "unexpected output: {no_inst_txt}"
    );

    // Verify `trust_manifest` / `untrust_manifest` with `VEYSH_TRUST_FILE` via CLI untrust.
    let untrust_cmd = Command::new(bin)
        .current_dir(&dir.0)
        .env("VEYSH_TRUST_FILE", &trust_file)
        .args(["untrust"])
        .output()
        .unwrap();
    assert!(untrust_cmd.status.success());
    let _ = (is_manifest_trusted, trust_manifest, untrust_manifest);
}

#[test]
fn language_workspace_commands_and_hash() {
    let dir = TestDir::new();
    fs::write(dir.0.join("data.txt"), "hello world").unwrap();
    let bin = env!("CARGO_BIN_EXE_veysh");

    let out = Command::new(bin)
        .current_dir(&dir.0)
        .args([
            "-c",
            "hash data.txt; check tool \"git\"; if tool \"definitely_missing_xyz\" meets \">=1.0\"; say nope; else; say missing-ok; end",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let txt = String::from_utf8_lossy(&out.stdout);
    assert!(txt.contains(&sha256_hex(b"hello world")));
    assert!(txt.contains("missing-ok"));
}
