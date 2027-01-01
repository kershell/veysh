use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use veysh::{
    ui::{
        build_prompt, compact_prompt_path, display_width, format_candidates, format_error_message,
        is_safe_sgr_params, mark_banner_seen, parse_stty_size, render_logo_for_size,
        render_logo_for_size_styled, render_welcome_screen, reset_banner_state, sanitize_ansi_sgr,
        set_banner_disabled, should_show_welcome, strip_ansi, BannerMode, TermSize,
        COMPACT_FALLBACK_LOGO, EMBEDDED_LOGO_ANSI, EMBEDDED_LOGO_MOBILE_ANSI,
    },
    VeyshError,
};

static UI_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempFile(PathBuf);
impl TempFile {
    fn new(name: &str) -> Self {
        let seq = UI_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "veysh-ui-{}-{}-{seq}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir.join(name))
    }
}
impl Drop for TempFile {
    fn drop(&mut self) {
        if let Some(p) = self.0.parent() {
            let _ = fs::remove_dir_all(p);
        }
    }
}

#[test]
fn embedded_ansi_logo_preserves_rgb_and_responsive_tiers() {
    // Full exported artwork (`logo.ansi`): 57 rows, max visible width 105, exact RGB palette.
    assert_eq!(EMBEDDED_LOGO_ANSI.lines().count(), 57);
    assert_eq!(
        EMBEDDED_LOGO_ANSI
            .lines()
            .map(display_width)
            .max()
            .unwrap_or(0),
        105
    );
    assert!(EMBEDDED_LOGO_ANSI.contains("\x1b[38;2;255;255;255m")); // white chevron
    assert!(EMBEDDED_LOGO_ANSI.contains("\x1b[38;2;24;27;31m")); // dark navy core
    assert!(EMBEDDED_LOGO_ANSI.contains("\x1b[38;2;88;96;109m")); // slate outer shell
    assert!(EMBEDDED_LOGO_ANSI.contains("\x1b[38;2;237;151;15m")); // orange cursor bar
    for row in EMBEDDED_LOGO_ANSI.lines() {
        assert!(row.ends_with("\x1b[0m"), "missing row-end reset: {row:?}");
        assert_eq!(sanitize_ansi_sgr(row), row);
    }

    // Dedicated mobile artwork (`logo-mobile.ansi`): 16 rows, max visible width 32, RGB intact.
    assert_eq!(EMBEDDED_LOGO_MOBILE_ANSI.lines().count(), 16);
    assert_eq!(
        EMBEDDED_LOGO_MOBILE_ANSI
            .lines()
            .map(display_width)
            .max()
            .unwrap_or(0),
        32
    );
    assert!(EMBEDDED_LOGO_MOBILE_ANSI.contains("38;2;255;255;255m"));
    assert!(EMBEDDED_LOGO_MOBILE_ANSI.contains("38;2;23")); // orange accent preserved
    for row in EMBEDDED_LOGO_MOBILE_ANSI.lines() {
        assert!(row.ends_with("\x1b[0m"), "missing mobile reset: {row:?}");
        assert_eq!(sanitize_ansi_sgr(row), row);
    }

    // Tiny screen falls back to compact text header.
    let tiny = render_logo_for_size(20, 10);
    assert_eq!(tiny, vec![COMPACT_FALLBACK_LOGO]);

    // Mobile Termux portrait (40x24): monochrome NO_COLOR fallback omits all ANSI bytes.
    let mobile_plain = render_welcome_screen(
        TermSize { cols: 40, rows: 24 },
        false,
        "0.3.0",
        "android",
        "aarch64",
    );
    assert!(
        !mobile_plain.contains('\x1b'),
        "NO_COLOR fallback must omit all ANSI escapes"
    );
    assert!(mobile_plain.contains("VEYSH"));
    assert!(mobile_plain.contains("Welcome to Veysh"));
    assert!(mobile_plain.contains("One shell. Every OS."));
    assert!(mobile_plain.contains("Type help to get started."));
    assert!(mobile_plain.contains("v0.3.0"));
    for line in mobile_plain.lines() {
        assert!(
            display_width(line) <= 40,
            "mobile plain line overflows 40 cols ({}): {line:?}",
            display_width(line)
        );
    }

    // Mobile Termux portrait (40x24) with color: uses dedicated mobile ANSI logo verbatim.
    let mobile_color = render_logo_for_size_styled(40, 24, true);
    assert_eq!(
        mobile_color,
        EMBEDDED_LOGO_MOBILE_ANSI.lines().collect::<Vec<_>>()
    );
    let mobile_screen = render_welcome_screen(
        TermSize { cols: 40, rows: 24 },
        true,
        "0.3.0",
        "android",
        "aarch64",
    );
    assert!(mobile_screen.lines().count() <= 24);
    for line in mobile_screen.lines() {
        assert!(
            display_width(line) <= 40,
            "mobile color line overflows 40 cols ({}): {line:?}",
            display_width(line)
        );
    }

    // Compact split-screen mobile (28x18) fits cleanly.
    let split = render_logo_for_size_styled(28, 18, true);
    assert!(!split.is_empty());
    for line in &split {
        assert!(display_width(line) <= 22);
        assert!(line.ends_with("\x1b[0m"));
    }

    // Desktop (90x32): RGB-preserving side-by-side layout fits within 90 cols (no cyan gradient).
    let desktop = render_welcome_screen(
        TermSize { cols: 90, rows: 32 },
        true,
        "0.3.0",
        "linux",
        "x86_64",
    );
    assert!(desktop.contains("\x1b[38;2;"));
    assert!(
        !desktop.contains("\x1b[1;96m"),
        "must not apply automatic cyan gradient"
    );
    assert!(
        !desktop.contains("\x1b[1;36m"),
        "must not apply automatic cyan gradient"
    );
    assert!(
        !desktop.contains("\x1b[1;94m"),
        "must not apply automatic blue/purple gradient"
    );
    assert!(desktop.contains("Welcome to Veysh"));
    for line in desktop.lines() {
        assert!(
            display_width(line) <= 90,
            "desktop line overflows 90 cols ({}): {line:?}",
            display_width(line)
        );
    }

    // Ultra-large screen preserves exact full 57-line colored ANSI artwork verbatim (CRLF-safe).
    let full_color = render_logo_for_size_styled(120, 70, true);
    assert_eq!(full_color.len(), 57);
    assert_eq!(full_color, EMBEDDED_LOGO_ANSI.lines().collect::<Vec<_>>());

    // NO_COLOR full screen matches stripped ANSI artwork identically.
    let full_plain = render_logo_for_size(120, 70);
    assert_eq!(
        full_plain,
        EMBEDDED_LOGO_ANSI
            .lines()
            .map(strip_ansi)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ansi_sanitizer_allows_only_safe_colors_and_resets() {
    // Safe color/reset SGR codes pass through.
    assert!(is_safe_sgr_params(""));
    assert!(is_safe_sgr_params("0"));
    assert!(is_safe_sgr_params("38;2;237;151;15"));
    assert!(is_safe_sgr_params("48;2;10;20;30"));
    assert!(is_safe_sgr_params("38;5;208"));
    assert!(is_safe_sgr_params("31;42"));

    // Unsafe SGR modes and malformed sequences are rejected.
    assert!(!is_safe_sgr_params("5")); // blink
    assert!(!is_safe_sgr_params("7")); // reverse
    assert!(!is_safe_sgr_params("8")); // conceal
    assert!(!is_safe_sgr_params("38;2;999;0;0")); // out-of-range byte
    assert!(!is_safe_sgr_params("38;2;1;2")); // truncated RGB
    assert!(!is_safe_sgr_params("38;5")); // truncated 256-color
    assert!(!is_safe_sgr_params("38;2;a;b;c")); // non-numeric

    // Strips cursor moves, OSC titles/hyperlinks, DCS, C1 CSI, control chars, and unsafe SGR.
    let hostile = "\x1b[2J\x1b[H\x1b]0;pwned\x07\x1b]8;;https://evil.example\x07\x1bP1$r\x1b\\\u{9B}2K\x1b[5m\x07\r\x1b[38;2;237;151;15mV";
    let safe = sanitize_ansi_sgr(hostile);
    assert_eq!(safe, "\x1b[38;2;237;151;15mV\x1b[0m");
    assert_eq!(display_width(hostile), 1);
    assert_eq!(strip_ansi(hostile), "V");
}

#[test]
fn compact_prompt_and_unicode_width() {
    let unix_home = Path::new("/data/data/com.termux/files/home");
    assert_eq!(
        compact_prompt_path(
            Path::new("/data/data/com.termux/files/home/Projects"),
            Some(unix_home),
            30
        ),
        "~/Projects"
    );
    assert_eq!(compact_prompt_path(unix_home, Some(unix_home), 30), "~");
    assert_eq!(
        compact_prompt_path(
            Path::new("/data/data/com.termux/files/home/a/b/c/d/very-deep"),
            Some(unix_home),
            18
        ),
        "~/.../d/very-deep"
    );

    // Windows path shortening.
    assert_eq!(
        compact_prompt_path(
            Path::new(r"C:\Users\Junaid\Projects"),
            Some(Path::new(r"C:\Users\Junaid")),
            30
        ),
        "~/Projects"
    );

    // Styled and plain prompts must have identical visible width.
    let (plain_ok, styled_ok) = build_prompt(
        Path::new("/data/data/com.termux/files/home/Projects"),
        Some(unix_home),
        42,
        true,
        true,
    );
    let (plain_err, styled_err) = build_prompt(
        Path::new("/data/data/com.termux/files/home/Projects"),
        Some(unix_home),
        42,
        true,
        false,
    );
    assert_eq!(plain_ok, "veysh ~/Projects > ");
    assert_eq!(plain_ok, strip_ansi(&styled_ok));
    assert_eq!(plain_err, strip_ansi(&styled_err));
    assert_ne!(styled_ok, styled_err);

    // Narrow mobile screen falls back to ultra-compact prompt.
    let (narrow, _) = build_prompt(Path::new("/a/b/c/d"), None, 22, false, true);
    assert_eq!(narrow, "veysh > ");

    // Display width handles ANSI, CJK, emoji, and combining marks.
    assert_eq!(display_width("\x1b[1;36mveysh\x1b[0m"), 5);
    assert_eq!(display_width("世界"), 4);
    assert_eq!(display_width("🚀"), 2);
    assert_eq!(display_width("e\u{0301}"), 1);

    assert_eq!(
        parse_stty_size("24 80\n"),
        Some(TermSize { cols: 80, rows: 24 })
    );
    assert_eq!(parse_stty_size("0 0\n"), None);
}

#[cfg(unix)]
#[test]
fn wrapped_line_redraw_prevents_repeated_prompts() {
    use veysh::repl::render_line_for_test;

    let prompt = "veysh ~/veysh > "; // 16 cols
                                     // 1. Fits on single row at 40 cols.
    let (seq1, crow1, erow1) = render_line_for_test(prompt, prompt, "help", 4, 40, false);
    assert!(seq1.starts_with("\r\x1b[J"));
    assert!(!seq1.contains("\x1b[2K"));
    assert!(!seq1.contains("\x1b[0C"));
    assert_eq!((crow1, erow1), (0, 0));

    // 2. Exact right-edge wrap (16 + 24 = 40 cols on 40-col screen) uses deterministic wrap.
    let (seq2, crow2, erow2) = render_line_for_test(prompt, prompt, &"a".repeat(24), 24, 40, false);
    assert!(seq2.contains(" \x08"));
    assert_eq!((crow2, erow2), (1, 1));

    // 3. Multi-row wrap (16 + 60 = 76 cols on 40-col screen -> 2 rows; cursor at start of input).
    let input = "b".repeat(60);
    let (seq3, crow3, erow3) = render_line_for_test(prompt, prompt, &input, 0, 40, false);
    assert!(seq3.contains("\x1b[1A"));
    assert_eq!((crow3, erow3), (0, 1));

    // 4. Cursor at end of 3-row wrap (16 + 80 = 96 cols on 40-col screen -> row 2).
    let input3 = "c".repeat(80);
    let (_seq4, crow4, erow4) = render_line_for_test(prompt, prompt, &input3, 80, 40, false);
    assert_eq!((crow4, erow4), (2, 2));
}

#[test]
fn banner_state_and_non_interactive_suppression() {
    let tf = TempFile::new("seen_banner");
    // Ensure clean state first.
    reset_banner_state(Some(&tf.0)).unwrap();

    // Non-interactive never shows banner in AutoFirstLaunch.
    assert!(!should_show_welcome(
        BannerMode::AutoFirstLaunch,
        false,
        Some(&tf.0)
    ));
    assert!(!should_show_welcome(BannerMode::Disable, true, Some(&tf.0)));
    assert!(should_show_welcome(
        BannerMode::ForceShow,
        false,
        Some(&tf.0)
    ));

    // Mark seen suppresses auto launch; reset re-enables; disable persists.
    mark_banner_seen(Some(&tf.0));
    assert!(!should_show_welcome(
        BannerMode::AutoFirstLaunch,
        true,
        Some(&tf.0)
    ));
    reset_banner_state(Some(&tf.0)).unwrap();
    assert!(
        should_show_welcome(BannerMode::AutoFirstLaunch, true, Some(&tf.0))
            || veysh::ui::banner_disabled_by_env()
    );
    set_banner_disabled(Some(&tf.0), true).unwrap();
    mark_banner_seen(Some(&tf.0)); // must not overwrite explicit "disabled"
    assert!(!should_show_welcome(
        BannerMode::AutoFirstLaunch,
        true,
        Some(&tf.0)
    ));

    // CLI checks: -c and piped stdin never emit banner; --banner respects NO_COLOR & width.
    let bin = env!("CARGO_BIN_EXE_veysh");
    let c_out = Command::new(bin)
        .args(["-c", "say clean"])
        .env("VEYSH_BANNER_FILE", &tf.0)
        .output()
        .unwrap();
    assert!(c_out.status.success());
    assert_eq!(String::from_utf8_lossy(&c_out.stdout).trim(), "clean");

    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .env("VEYSH_BANNER_FILE", &tf.0)
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"say piped-ok\n")
        .unwrap();
    let piped = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&piped.stdout).trim(), "piped-ok");

    let banner_out = Command::new(bin)
        .arg("--banner")
        .env("NO_COLOR", "1")
        .env("COLUMNS", "42")
        .env("LINES", "24")
        .output()
        .unwrap();
    assert!(banner_out.status.success());
    let btxt = String::from_utf8_lossy(&banner_out.stdout);
    assert!(!btxt.contains("\x1b["));
    assert!(btxt.contains("Welcome to Veysh"));
    assert!(btxt.contains("One shell. Every OS."));
    assert!(btxt.contains("Type help to get started."));
}

#[test]
fn candidates_and_error_formatting() {
    let cands = vec![
        "install".into(),
        "init".into(),
        "history".into(),
        "src/".into(),
    ];
    let grid = format_candidates(&cands, 40, false);
    for line in grid.lines() {
        assert!(display_width(line) <= 40, "line too wide: {line:?}");
    }
    let err = VeyshError::syntax("bad command")
        .at(2, 1)
        .with_hint("try 'help'");
    assert!(!format_error_message(&err, false).contains("\x1b["));
    assert!(format_error_message(&err, true).contains("\x1b["));
}
