use std::{
    fs::{self, File},
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};
use veysh::{
    archive, completion, contextual_help,
    fs_ops::normalize_lexical,
    highlight::highlight_line,
    history::History,
    net::validate_url,
    sysinfo::{parse_df_k, parse_proc_meminfo},
    Shell,
};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "veysh-cmd-{}-{}-{seq}",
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

fn run(dir: &Path, script: &str) -> String {
    let mut sh = Shell::new(dir.to_path_buf()).unwrap();
    let mut out = Vec::new();
    sh.script(script, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn file_lifecycle_move_rename_write_non_overwrite() {
    let dir = TestDir::new();
    let mut sh = Shell::new(dir.0.clone()).unwrap();
    sh.script(
        r#"
create file "draft.txt" with "hello"
append "world" to file "draft.txt"
rename "draft.txt" to "notes.txt"
create folder "archive"
move "notes.txt" to "archive"
"#,
        &mut Vec::new(),
    )
    .unwrap();
    let moved = dir.0.join("archive/notes.txt");
    assert_eq!(fs::read_to_string(&moved).unwrap(), "hello\nworld\n");

    // Non-overwrite defaults.
    assert!(sh
        .line("create file \"archive/notes.txt\"", &mut Vec::new())
        .is_err());
    assert!(sh
        .line("write \"x\" to \"archive/notes.txt\"", &mut Vec::new())
        .is_err());
    sh.line(
        "write \"updated\" to \"archive/notes.txt\" --apply",
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(&moved).unwrap(), "updated\n");

    // Invalid rename targets rejected.
    assert!(sh
        .line(
            "rename \"archive/notes.txt\" to \"../evil\"",
            &mut Vec::new()
        )
        .is_err());
    assert!(sh
        .line("rename \"archive/notes.txt\" to \"a/b\"", &mut Vec::new())
        .is_err());

    // Cannot move folder into itself.
    assert!(sh
        .line("move \"archive\" to \"archive/sub\"", &mut Vec::new())
        .is_err());
}

#[test]
fn search_and_replace_preview_and_apply() {
    let dir = TestDir::new();
    let file = dir.0.join("app.txt");
    fs::write(&file, "TODO: first\nDone item\ntodo: second\n").unwrap();
    fs::write(dir.0.join("bin.dat"), b"abc\0TODO\0xyz").unwrap();

    let found = run(&dir.0, "search -i \"todo\" in \".\"");
    assert!(found.contains("TODO: first"));
    assert!(found.contains("todo: second"));
    assert!(!found.contains("bin.dat"), "binary files should be skipped");

    let preview = run(&dir.0, "replace \"TODO\" with \"DONE\" in \"app.txt\"");
    assert!(preview.contains("Preview: 1 occurrence"));
    assert!(fs::read_to_string(&file).unwrap().contains("TODO: first"));

    let applied = run(
        &dir.0,
        "replace \"TODO\" with \"DONE\" in \"app.txt\" --apply",
    );
    assert!(applied.contains("Replaced 1 occurrence"));
    assert!(fs::read_to_string(&file).unwrap().contains("DONE: first"));

    let mut sh = Shell::new(dir.0.clone()).unwrap();
    assert!(sh
        .line(
            "replace \"TODO\" with \"X\" in \"bin.dat\" --apply",
            &mut Vec::new()
        )
        .is_err());
}

#[test]
fn archives_roundtrip_and_system_interop() {
    let dir = TestDir::new();
    let src = dir.0.join("bundle");
    fs::create_dir_all(src.join("nested")).unwrap();
    let repetitive = "Veysh cross-platform archive payload!\n".repeat(200);
    fs::write(src.join("repeat.txt"), &repetitive).unwrap();
    fs::write(src.join("empty.txt"), "").unwrap();
    fs::write(src.join("nested/héllo_世界.txt"), "Unicode content ✓").unwrap();
    // Create a >100-byte filename path for GNU LongLink tar coverage.
    let long_dir = src.join("a".repeat(60)).join("b".repeat(55));
    fs::create_dir_all(&long_dir).unwrap();
    fs::write(long_dir.join("deep.txt"), "deep data").unwrap();

    // Test .tar, .tar.gz, and .zip via Veysh commands.
    for ext in ["tar", "tar.gz", "zip"] {
        let arch = dir.0.join(format!("out.{ext}"));
        let extract_dir = dir.0.join(format!("extracted_{ext}"));
        let preview_out = run(
            &dir.0,
            &format!("compress \"bundle\" to \"out.{ext}\" --preview"),
        );
        assert!(preview_out.contains("Preview archive"));
        assert!(!arch.exists());

        run(&dir.0, &format!("compress \"bundle\" to \"out.{ext}\""));
        assert!(arch.exists());
        // Verify non-overwrite on compress.
        assert!(Shell::new(dir.0.clone())
            .unwrap()
            .line(
                &format!("compress \"bundle\" to \"out.{ext}\""),
                &mut Vec::new()
            )
            .is_err());

        // Verify real compression occurred for .tar.gz and .zip.
        if ext != "tar" {
            let arch_len = fs::metadata(&arch).unwrap().len();
            assert!(
                arch_len < repetitive.len() as u64,
                "{ext} archive ({arch_len}) should compress smaller than raw ({})",
                repetitive.len()
            );
        }

        let ext_preview = run(
            &dir.0,
            &format!("extract \"out.{ext}\" to \"extracted_{ext}\" --preview"),
        );
        assert!(ext_preview.contains("repeat.txt"));
        assert!(!extract_dir.exists());

        run(
            &dir.0,
            &format!("extract \"out.{ext}\" to \"extracted_{ext}\""),
        );
        assert_eq!(
            fs::read_to_string(extract_dir.join("bundle/repeat.txt")).unwrap(),
            repetitive
        );
        assert_eq!(
            fs::read_to_string(extract_dir.join("bundle/empty.txt")).unwrap(),
            ""
        );
        assert_eq!(
            fs::read_to_string(extract_dir.join("bundle/nested/héllo_世界.txt")).unwrap(),
            "Unicode content ✓"
        );
        assert_eq!(
            fs::read_to_string(
                extract_dir
                    .join("bundle")
                    .join("a".repeat(60))
                    .join("b".repeat(55))
                    .join("deep.txt")
            )
            .unwrap(),
            "deep data"
        );

        // Verify non-overwrite on extract.
        assert!(Shell::new(dir.0.clone())
            .unwrap()
            .line(
                &format!("extract \"out.{ext}\" to \"extracted_{ext}\""),
                &mut Vec::new()
            )
            .is_err());
    }

    // Single-file .gz roundtrip.
    run(
        &dir.0,
        "compress \"bundle/repeat.txt\" to \"repeat.txt.gz\"",
    );
    run(&dir.0, "extract \"repeat.txt.gz\" to \"gz_out\"");
    assert_eq!(
        fs::read_to_string(dir.0.join("gz_out/repeat.txt")).unwrap(),
        repetitive
    );

    // Optional interoperability checks against system tools if installed.
    if veysh::executable_on_path("tar").is_some() {
        let status = Command::new("tar")
            .args(["-tzf"])
            .arg(dir.0.join("out.tar.gz"))
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "system tar failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );
    }
    if veysh::executable_on_path("unzip").is_some() {
        let status = Command::new("unzip")
            .args(["-t"])
            .arg(dir.0.join("out.zip"))
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "system unzip failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );
    }
}

#[test]
fn archive_blocks_zip_slip_and_symlinks() {
    let dir = TestDir::new();
    // Craft a malicious tar with "../escape.txt".
    let mut hdr = [0u8; 512];
    let bad_name = b"../escape.txt";
    hdr[..bad_name.len()].copy_from_slice(bad_name);
    hdr[100..108].copy_from_slice(b"0000644\0");
    hdr[108..116].copy_from_slice(b"0000000\0");
    hdr[116..124].copy_from_slice(b"0000000\0");
    hdr[124..136].copy_from_slice(b"00000000004\0");
    hdr[136..148].copy_from_slice(b"00000000000\0");
    hdr[148..156].copy_from_slice(b"        ");
    hdr[156] = b'0';
    hdr[257..263].copy_from_slice(b"ustar\0");
    hdr[263..265].copy_from_slice(b"00");
    let sum: u32 = hdr.iter().map(|&b| u32::from(b)).sum();
    hdr[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    let mut tar = hdr.to_vec();
    let mut payload = [0u8; 512];
    payload[..4].copy_from_slice(b"evil");
    tar.extend_from_slice(&payload);
    tar.resize(tar.len() + 1024, 0);

    let mal_tar = dir.0.join("evil.tar");
    fs::write(&mal_tar, &tar).unwrap();
    let dest = dir.0.join("safe");
    let err = archive::extract(&mal_tar, &dest, false).unwrap_err();
    assert!(err.to_string().contains(".."), "got: {err}");
    assert!(!dir.0.join("escape.txt").exists());

    // Craft a malicious tar with symlink entry (typeflag '2').
    let mut shdr = [0u8; 512];
    shdr[..4].copy_from_slice(b"link");
    shdr[100..108].copy_from_slice(b"0000777\0");
    shdr[124..136].copy_from_slice(b"00000000000\0");
    shdr[148..156].copy_from_slice(b"        ");
    shdr[156] = b'2';
    shdr[257..263].copy_from_slice(b"ustar\0");
    let ssum: u32 = shdr.iter().map(|&b| u32::from(b)).sum();
    shdr[148..156].copy_from_slice(format!("{ssum:06o}\0 ").as_bytes());
    let mut star = shdr.to_vec();
    star.resize(star.len() + 1024, 0);
    let sym_tar = dir.0.join("sym.tar");
    fs::write(&sym_tar, &star).unwrap();
    let err2 = archive::extract(&sym_tar, &dest, false).unwrap_err();
    assert!(err2.to_string().contains("link"), "got: {err2}");

    // Test deflate/inflate edge case: incompressible & empty bytes.
    let empty_comp = archive::deflate_compress(&[]);
    assert_eq!(
        archive::inflate_decompress(&empty_comp, 1024).unwrap(),
        Vec::<u8>::new()
    );
    let pseudo: Vec<u8> = (0..1024u32)
        .map(|i| (i.wrapping_mul(1103515245).wrapping_add(12345) >> 16) as u8)
        .collect();
    let pc = archive::deflate_compress(&pseudo);
    assert_eq!(archive::inflate_decompress(&pc, 4096).unwrap(), pseudo);

    // Craft a malicious tar with Windows drive prefix and absolute Unix path.
    for bad in [
        b"C:\\Windows\\evil.txt".as_slice(),
        b"/etc/passwd".as_slice(),
    ] {
        let mut h = [0u8; 512];
        h[..bad.len()].copy_from_slice(bad);
        h[100..108].copy_from_slice(b"0000644\0");
        h[124..136].copy_from_slice(b"00000000001\0");
        h[148..156].copy_from_slice(b"        ");
        h[156] = b'0';
        h[257..263].copy_from_slice(b"ustar\0");
        let s: u32 = h.iter().map(|&b| u32::from(b)).sum();
        h[148..156].copy_from_slice(format!("{s:06o}\0 ").as_bytes());
        let mut raw = h.to_vec();
        let mut p = [0u8; 512];
        p[0] = b'x';
        raw.extend_from_slice(&p);
        raw.resize(raw.len() + 1024, 0);
        let path = dir.0.join("abs.tar");
        fs::write(&path, &raw).unwrap();
        assert!(archive::extract(&path, &dest, false).is_err());
    }

    // Craft a zip with "../zip_escape.txt" and verify zip-slip protection.
    let bad_zip = make_test_zip("../zip_escape.txt", b"boom", 0, 0);
    let zip_path = dir.0.join("evil.zip");
    fs::write(&zip_path, &bad_zip).unwrap();
    assert!(archive::extract(&zip_path, &dest, false).is_err());
    assert!(!dir.0.join("zip_escape.txt").exists());

    // Craft a zip with Unix symlink external attribute and verify rejection.
    let sym_zip = make_test_zip("sym", b"/etc/passwd", 0o120777u32 << 16, 0x0314);
    let sym_zip_path = dir.0.join("sym.zip");
    fs::write(&sym_zip_path, &sym_zip).unwrap();
    assert!(archive::extract(&sym_zip_path, &dest, false).is_err());

    // Verify CRC32 mismatch detection on gzip.
    let mut gz = archive::gzip_compress(b"integrity check payload");
    let last = gz.len() - 5;
    gz[last] ^= 0xFF;
    assert!(archive::gzip_decompress(&gz, 1024).is_err());
}

fn make_test_zip(name: &str, data: &[u8], ext_attr: u32, version_made_by: u16) -> Vec<u8> {
    let nb = name.as_bytes();
    let crc = archive::crc32(data);
    let size = data.len() as u32;
    let mut out = Vec::new();
    out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&0x0800u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(nb);
    out.extend_from_slice(data);

    let cd_off = out.len() as u32;
    let mut cd = Vec::new();
    cd.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
    cd.extend_from_slice(&version_made_by.to_le_bytes());
    cd.extend_from_slice(&20u16.to_le_bytes());
    cd.extend_from_slice(&0x0800u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&crc.to_le_bytes());
    cd.extend_from_slice(&size.to_le_bytes());
    cd.extend_from_slice(&size.to_le_bytes());
    cd.extend_from_slice(&(nb.len() as u16).to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&ext_attr.to_le_bytes());
    cd.extend_from_slice(&0u32.to_le_bytes());
    cd.extend_from_slice(nb);

    let cd_size = cd.len() as u32;
    out.extend_from_slice(&cd);
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[test]
fn download_http_chunked_redirect_and_validation() {
    assert!(validate_url("file:///etc/passwd").is_err());
    assert!(validate_url("ftp://example.com/a").is_err());
    assert!(validate_url("http://user:pass@example.com/").is_err());
    assert!(validate_url("http://example.com/bad url").is_err());
    assert!(validate_url("https://example.com/ok?a=1&b=2").is_ok());

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        for _ in 0..3 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut req_buf = [0u8; 1024];
            let n = stream.read(&mut req_buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&req_buf[..n]);
            if req.starts_with("GET /redir ") {
                let _ = stream.write_all(
                    b"HTTP/1.1 302 Found\r\nLocation: /chunked\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            } else if req.starts_with("GET /chunked ") {
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n6\r\n veysh\r\n0\r\n\r\n",
                );
            } else {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 3\r\nConnection: close\r\n\r\nnop",
                );
            }
        }
    });

    let dir = TestDir::new();
    let prev = run(
        &dir.0,
        &format!("download http://127.0.0.1:{port}/redir to out.txt --preview"),
    );
    assert!(prev.contains("Preview: download"));
    assert!(!dir.0.join("out.txt").exists());

    run(
        &dir.0,
        &format!("download http://127.0.0.1:{port}/redir to out.txt"),
    );
    assert_eq!(
        fs::read_to_string(dir.0.join("out.txt")).unwrap(),
        "hello veysh"
    );

    // Non-overwrite refusal.
    assert!(Shell::new(dir.0.clone())
        .unwrap()
        .line(
            &format!("download http://127.0.0.1:{port}/chunked to out.txt"),
            &mut Vec::new()
        )
        .is_err());

    // HTTP 404 fails cleanly without creating file.
    assert!(Shell::new(dir.0.clone())
        .unwrap()
        .line(
            &format!("download http://127.0.0.1:{port}/missing to nope.txt"),
            &mut Vec::new()
        )
        .is_err());
    assert!(!dir.0.join("nope.txt").exists());

    let _ = server.join();
}

#[test]
fn pipelines_env_paths_and_sysinfo() {
    let dir = TestDir::new();
    fs::write(
        dir.0.join("log.txt"),
        "INFO start\nERROR disk\nWARN temp\nERROR net\nERROR disk\n",
    )
    .unwrap();

    let out = run(
        &dir.0,
        r#"
set hits to read "log.txt" | search "ERROR" | sort | unique
print hits
read "log.txt" | where contains "ERROR" | unique | count lines
read "log.txt" | head 2 | upper
read "log.txt" | tail 1 | lower | trim
set env MY_VEYSH_TEST to "portable-123"
print env "MY_VEYSH_TEST"
unset MY_VEYSH_TEST
print env "MY_VEYSH_TEST"
path normalize "a/b/../c/./file.txt"
path normalize "C:\Users\Junaid\Docs\..\notes.txt"
path name "foo/bar/baz.rs"
path ext "foo/bar/baz.rs"
path stem "foo/bar/baz.rs"
"#,
    );
    let sep = std::path::MAIN_SEPARATOR;
    let expected_norm = format!("a{sep}c{sep}file.txt");
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        vec![
            "ERROR disk",
            "ERROR net",
            "2",
            "INFO START",
            "ERROR DISK",
            "error disk",
            "portable-123",
            "",
            expected_norm.as_str(),
            r"C:\Users\Junaid\notes.txt",
            "baz.rs",
            "rs",
            "baz",
        ]
    );

    assert_eq!(
        normalize_lexical(r"\\server\share\a\..\b"),
        r"\\server\share\b"
    );

    // Live system inspection commands succeed cleanly.
    let du = run(&dir.0, "disk usage \".\"");
    assert!(du.contains("Size:"));
    let mem = run(&dir.0, "memory usage");
    assert!(mem.contains("Total:"));
    let procs = run(&dir.0, "show running processes | head 3");
    assert!(!procs.trim().is_empty());

    // Parsers for Linux /proc/meminfo and df -k.
    let parsed_mem = parse_proc_meminfo(
        "MemTotal:       16384000 kB\nMemAvailable:   8192000 kB\nSwapTotal:      1024 kB\nSwapFree:       512 kB\n",
    )
    .unwrap();
    assert_eq!(parsed_mem.total_bytes, 16_384_000 * 1024);
    assert_eq!(parsed_mem.used_bytes, 8_192_000 * 1024);
    assert_eq!(
        parse_df_k(
            "Filesystem 1K-blocks Used Available Use% Mounted\n/dev/sda1 1000 400 600 40% /\n"
        ),
        (Some(1000 * 1024), Some(400 * 1024), Some(600 * 1024))
    );
}

#[test]
fn shell_injection_safety_and_quoted_paths() {
    let dir = TestDir::new();
    let weird_name = "file; echo injected";
    fs::write(dir.0.join(weird_name), "safe data").unwrap();

    let out = run(
        &dir.0,
        &format!("read \"{weird_name}\"\ncopy \"{weird_name}\" to \"copy name.txt\""),
    );
    assert!(out.starts_with("safe data"), "got: {out}");
    assert_eq!(
        fs::read_to_string(dir.0.join("copy name.txt")).unwrap(),
        "safe data"
    );

    // Confirm remove refuses symlinks on Unix.
    #[cfg(unix)]
    {
        let link = dir.0.join("sym_to_copy");
        std::os::unix::fs::symlink(dir.0.join("copy name.txt"), &link).unwrap();
        let mut sh = Shell::new(dir.0.clone()).unwrap();
        assert!(sh
            .line("remove file \"sym_to_copy\" --apply", &mut Vec::new())
            .is_err());
        assert!(dir.0.join("copy name.txt").exists());
    }
}

#[test]
fn developer_experience_completion_highlight_history_and_help() {
    let dir = TestDir::new();
    fs::create_dir(dir.0.join("My Folder")).unwrap();
    fs::write(dir.0.join("alpha.txt"), "a").unwrap();

    let cmd_comp = completion::complete("inst", 4, &dir.0, &[], &[]);
    assert_eq!(cmd_comp.candidates, vec!["install"]);

    let pkg_comp = completion::complete("install py", 10, &dir.0, &[], &[]);
    assert!(pkg_comp.candidates.contains(&"python".to_string()));

    let var_comp = completion::complete(
        "print $na",
        9,
        &dir.0,
        &["name".into(), "notes".into()],
        &[],
    );
    assert_eq!(var_comp.candidates, vec!["$name"]);

    let path_comp = completion::complete("read My", 7, &dir.0, &[], &[]);
    assert_eq!(path_comp.candidates, vec!["\"My Folder/\""]);

    let highlighted = highlight_line("set name to \"Junaid\" # comment", true);
    assert!(highlighted.contains("\x1b["));
    assert_eq!(
        highlight_line("set name to \"Junaid\"", false),
        "set name to \"Junaid\""
    );

    let hist_file = dir.0.join("hist.txt");
    let mut h = History::load(hist_file.clone());
    h.record("say hello");
    h.record("say hello"); // deduplicated
    h.record("install python");
    assert_eq!(h.len(), 2);
    assert_eq!(h.search_reverse("py").unwrap().1, "install python");
    h.save().unwrap();
    let loaded = History::load(hist_file);
    assert_eq!(loaded.entries(), &["say hello", "install python"]);

    assert!(contextual_help("packages").contains("WinGet"));
    assert!(contextual_help("archives").contains("zip-slip"));
    assert!(contextual_help("unknown_topic").contains("Available topics"));
    let mut f = File::open(dir.0.join("alpha.txt")).unwrap();
    let mut buf = String::new();
    f.read_to_string(&mut buf).unwrap();
    assert_eq!(buf, "a");
}

#[test]
fn env_override_and_external_pipeline() {
    let bin = env!("CARGO_BIN_EXE_veysh");
    // Verify scoped `set env` propagates to child `run` command without mutating parent env.
    let script = format!(
        "set env VEYSH_CHILD_KEY to \"scoped-ok\"\nrun \"{bin}\" -c \"print env VEYSH_CHILD_KEY\"\n"
    );
    let out = Command::new(bin).args(["-c", &script]).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "scoped-ok");
    assert!(std::env::var_os("VEYSH_CHILD_KEY").is_none());

    // Verify capturing `run` output into a variable.
    let cap_script = format!("set got to run \"{bin}\" -c \"say captured-ok\"\nprint got");
    let cap_out = Command::new(bin)
        .args(["-c", &cap_script])
        .output()
        .unwrap();
    assert!(cap_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&cap_out.stdout).trim(),
        "captured-ok"
    );

    // Verify `run` output feeding into a portable Veysh pipeline stage.
    let veysh_pipe = format!("run \"{bin}\" -c \"say zebra; say apple; say banana\" | sort");
    let piped = Command::new(bin)
        .args(["-c", &veysh_pipe])
        .output()
        .unwrap();
    assert!(
        piped.status.success(),
        "{}",
        String::from_utf8_lossy(&piped.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&piped.stdout)
            .lines()
            .collect::<Vec<_>>(),
        vec!["apple", "banana", "zebra"]
    );

    // Verify direct native OS pipe between two `run` commands when `sort` is on PATH.
    // Use multi-character words (odd total byte length) so Windows `sort.exe` does not
    // misclassify single-character LF lines ("z\na\nm\n") as UTF-16LE via IsTextUnicode.
    if veysh::executable_on_path("sort").is_some() {
        let os_pipe = format!("run \"{bin}\" -c \"say zebra; say apple; say banana\" | run sort");
        let os_piped = Command::new(bin).args(["-c", &os_pipe]).output().unwrap();
        assert!(
            os_piped.status.success(),
            "{}",
            String::from_utf8_lossy(&os_piped.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&os_piped.stdout)
                .lines()
                .collect::<Vec<_>>(),
            vec!["apple", "banana", "zebra"]
        );
    }
}
