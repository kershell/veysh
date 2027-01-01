use veysh_playground::PlaygroundSession;

#[test]
fn language_vfs_pipelines_and_crypto_work() {
    let mut s = PlaygroundSession::new();

    // Starter workspace & load
    let r = s.eval("load \"src/main.vey\"");
    assert!(r.ok, "err: {}", r.error);
    assert!(r.output.contains("=== PLAYGROUND ==="));
    assert!(r.output.contains("Running on wasm (browser)"));

    // Variables, math, loops, functions
    let r2 = s.eval(
        "fn sq(x)\n  return x * x\nend\nset sum to 0\nfor i in 1 to 4\n  set sum to sum + sq(i)\nend\nprint sum",
    );
    assert!(r2.ok, "err: {}", r2.error);
    assert_eq!(r2.output.trim(), "30");

    // Non-overwrite safety & preview/apply
    assert!(!s.eval("create file notes.txt with \"x\"").ok);
    let prev = s.eval("remove file notes.txt");
    assert!(prev.ok && prev.output.contains("Preview:"));
    assert!(s.vfs.is_file("notes.txt"));
    assert!(s.eval("remove file notes.txt --apply").ok);
    assert!(!s.vfs.is_file("notes.txt"));

    // Pipelines & SHA-256 & TOML doctor
    let r3 = s.eval("find files ending with \".md\" | sort");
    assert!(r3.ok && r3.output.contains("README.md"));
    let h = s.eval("hash README.md");
    assert!(h.ok && h.output.len() > 64);
    let doc = s.eval("doctor");
    assert!(
        doc.ok && doc.output.contains("playground"),
        "{}",
        doc.output
    );

    // Sandbox security blocks
    assert!(!s.eval("run git status").ok);
    assert!(!s.eval("install python").ok);
    assert!(!s.eval("download https://example.com/a to a").ok);

    // Infinite loop budget protection
    let inf = s.eval("set x to 1\nwhile x > 0\n  set x to x + 1\nend");
    assert!(!inf.ok && inf.error.contains("limit"));
}

#[test]
fn syntax_check_and_reset() {
    let mut s = PlaygroundSession::new();
    assert!(s.check_syntax("say hello").ok);
    assert!(!s.check_syntax("if true\n  say oops").ok);
    assert!(s.eval("create file temp.txt with \"hi\"").ok);
    assert!(s.vfs.is_file("temp.txt"));
    s.reset();
    assert!(!s.vfs.is_file("temp.txt"));
    assert!(s.vfs.is_file("notes.txt"));
}
