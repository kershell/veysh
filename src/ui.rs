//! Responsive terminal UI helpers: embedded true-color ANSI logo, dedicated mobile
//! ANSI logo, safe SGR escape sanitizer, adaptive welcome screen, compact prompt
//! formatting, Unicode display-width math, terminal size detection, and first-launch
//! banner preferences. Zero `unsafe` code, zero external deps.

use crate::error::{Result, VeyshError};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::iter::Peekable;
use std::path::{Path, PathBuf};
use std::str::Chars;

/// Exact true-color ANSI emblem imported from the user's export (common dead margins trimmed only).
pub const EMBEDDED_LOGO_ANSI: &str = include_str!("../assets/logo.ansi");

/// Dedicated mobile true-color ANSI logo sized for narrow Termux portrait terminals (`32x16`).
pub const EMBEDDED_LOGO_MOBILE_ANSI: &str = include_str!("../assets/logo-mobile.ansi");

pub const COMPACT_FALLBACK_LOGO: &str = "[ VEYSH ]";

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const BOLD_CYAN: &str = "\x1b[1;36m";
const CYAN: &str = "\x1b[36m";
const BRIGHT_CYAN: &str = "\x1b[96m";
const BOLD_BLUE: &str = "\x1b[1;34m";
const BRAND_ORANGE: &str = "\x1b[38;2;237;151;15m";
const GREEN: &str = "\x1b[32m";
const BOLD_RED: &str = "\x1b[1;31m";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermSize {
    pub cols: usize,
    pub rows: usize,
}

impl Default for TermSize {
    fn default() -> Self {
        Self { cols: 80, rows: 24 }
    }
}

/// Detects current terminal dimensions safely without `unsafe` code.
/// Queries `stty size` on Unix TTYs, then `COLUMNS`/`LINES`, defaulting to `80x24`.
pub fn detect_term_size() -> TermSize {
    #[cfg(unix)]
    {
        use std::process::{Command, Stdio};
        if let Ok(out) = Command::new("stty")
            .arg("size")
            .stdin(Stdio::inherit())
            .stderr(Stdio::null())
            .output()
        {
            if out.status.success() {
                if let Some(size) = parse_stty_size(&String::from_utf8_lossy(&out.stdout)) {
                    return size;
                }
            }
        }
    }
    let cols = env::var("COLUMNS")
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .filter(|&n| n >= 10)
        .unwrap_or(80);
    let rows = env::var("LINES")
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .filter(|&n| n >= 5)
        .unwrap_or(24);
    TermSize { cols, rows }
}

pub fn parse_stty_size(output: &str) -> Option<TermSize> {
    let mut parts = output.split_whitespace();
    let rows = parts.next()?.parse::<usize>().ok()?;
    let cols = parts.next()?.parse::<usize>().ok()?;
    if cols >= 10 && rows >= 4 {
        Some(TermSize { cols, rows })
    } else {
        None
    }
}

fn consume_st_terminated(chars: &mut Peekable<Chars<'_>>) {
    while let Some(c) = chars.next() {
        if c == '\x07' {
            break;
        }
        if c == '\x1b' && chars.peek() == Some(&'\\') {
            chars.next();
            break;
        }
    }
}

/// Returns `true` only when `params` represents safe SGR reset or color sequences:
/// - empty or `0` (reset)
/// - standard/bright foreground & background codes (`30..=37`, `39`, `40..=47`, `49`, `90..=97`, `100..=107`)
/// - 256-color (`38;5;N` / `48;5;N`) and 24-bit RGB (`38;2;R;G;B` / `48;2;R;G;B`) with valid `0..=255` values.
pub fn is_safe_sgr_params(params: &str) -> bool {
    if params.is_empty() {
        return true;
    }
    if params.len() > 64 || !params.bytes().all(|b| b.is_ascii_digit() || b == b';') {
        return false;
    }
    let parts: Vec<&str> = params.split(';').collect();
    let mut nums = Vec::with_capacity(parts.len());
    for part in parts {
        let Ok(n) = part.parse::<u8>() else {
            return false;
        };
        nums.push(n);
    }
    let mut i = 0;
    while i < nums.len() {
        match nums[i] {
            0 | 30..=37 | 39 | 40..=47 | 49 | 90..=97 | 100..=107 => i += 1,
            38 | 48 => match nums.get(i + 1) {
                Some(5) if i + 2 < nums.len() => i += 3,
                Some(2) if i + 4 < nums.len() => i += 5,
                _ => return false,
            },
            _ => return false,
        }
    }
    true
}

/// Filters `s` to keep only safe SGR color/reset escape sequences, dropping cursor moves,
/// OSC titles/hyperlinks, DCS/APC/PM/SOS payloads, C1 CSI, unsafe SGR modes, and control chars.
/// Always terminates colored output with `\x1b[0m`.
pub fn sanitize_ansi_sgr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    let mut saw_sgr = false;

    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    let mut params = String::new();
                    let mut final_ch = None;
                    for nc in chars.by_ref() {
                        if ('@'..='~').contains(&nc) {
                            final_ch = Some(nc);
                            break;
                        }
                        if params.len() <= 64 {
                            params.push(nc);
                        }
                    }
                    if final_ch == Some('m') && is_safe_sgr_params(&params) {
                        out.push_str("\x1b[");
                        out.push_str(&params);
                        out.push('m');
                        saw_sgr = true;
                    }
                }
                Some(']' | 'P' | '_' | '^' | 'X') => {
                    chars.next();
                    consume_st_terminated(&mut chars);
                }
                Some(next) if ('@'..='_').contains(&next) => {
                    chars.next();
                }
                _ => {}
            }
        } else if c == '\u{9B}' {
            for nc in chars.by_ref() {
                if ('@'..='~').contains(&nc) {
                    break;
                }
            }
        } else if !c.is_control() {
            out.push(c);
        }
    }

    if saw_sgr && !out.ends_with(RESET) {
        out.push_str(RESET);
    }
    out
}

/// Removes ANSI escape sequences (CSI, OSC, DCS/APC/PM/SOS, C1 CSI) and control chars
/// so visible width calculations stay exact and safe.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for nc in chars.by_ref() {
                        if ('@'..='~').contains(&nc) {
                            break;
                        }
                    }
                }
                Some(']' | 'P' | '_' | '^' | 'X') => {
                    chars.next();
                    consume_st_terminated(&mut chars);
                }
                Some(next) if ('@'..='_').contains(&next) => {
                    chars.next();
                }
                _ => {}
            }
        } else if c == '\u{9B}' {
            for nc in chars.by_ref() {
                if ('@'..='~').contains(&nc) {
                    break;
                }
            }
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out
}

/// Approximates terminal display column width for a single Unicode scalar.
pub fn unicode_char_width(c: char) -> usize {
    let u = c as u32;
    if c.is_control() {
        return 0;
    }
    // Zero-width combining marks and format characters.
    if matches!(
        u,
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0xFEFF
    ) {
        return 0;
    }
    // Wide CJK, Hangul, Fullwidth, and Emoji blocks.
    if matches!(
        u,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3040..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x2FFFD
            | 0x30000..=0x3FFFD
    ) {
        return 2;
    }
    1
}

/// Computes visible terminal display columns (ignoring ANSI escape sequences).
pub fn display_width(s: &str) -> usize {
    if !s.contains('\x1b') {
        return s.chars().map(unicode_char_width).sum();
    }
    strip_ansi(s).chars().map(unicode_char_width).sum()
}

/// Formats `cwd` compactly using `~` for the home directory and eliding middle segments
/// when narrower than `max_cols`.
pub fn compact_prompt_path(cwd: &Path, home: Option<&Path>, max_cols: usize) -> String {
    let raw = cwd.to_string_lossy();
    let mut display = raw.replace('\\', "/");
    if let Some(h) = home {
        let h_norm = h.to_string_lossy().replace('\\', "/");
        let h_trim = h_norm.trim_end_matches('/');
        if !h_trim.is_empty() {
            if display == h_trim {
                display = "~".into();
            } else if let Some(rest) = display.strip_prefix(&format!("{h_trim}/")) {
                display = format!("~/{rest}");
            }
        }
    }
    // Strip Windows verbatim prefix `//?/` if present after slash normalization.
    if let Some(rest) = display.strip_prefix("//?/") {
        display = rest.to_string();
    }

    if display_width(&display) <= max_cols || max_cols == 0 {
        return display;
    }

    let is_home = display.starts_with("~/");
    let parts: Vec<&str> = display.split('/').filter(|s| !s.is_empty()).collect();
    let Some(&leaf) = parts.last() else {
        return display;
    };

    if is_home && parts.len() >= 3 {
        let parent = parts[parts.len() - 2];
        let cand2 = format!("~/.../{parent}/{leaf}");
        if display_width(&cand2) <= max_cols {
            return cand2;
        }
        let cand1 = format!("~/.../{leaf}");
        if display_width(&cand1) <= max_cols {
            return cand1;
        }
    } else if parts.len() >= 2 {
        let cand = format!(".../{leaf}");
        if display_width(&cand) <= max_cols {
            return cand;
        }
    }

    if display_width(leaf) <= max_cols {
        leaf.to_string()
    } else {
        truncate_display(leaf, max_cols)
    }
}

fn truncate_display(s: &str, max_cols: usize) -> String {
    if max_cols == 0 {
        return String::new();
    }
    if max_cols <= 3 {
        return s.chars().take(max_cols).collect();
    }
    let mut out = String::new();
    let mut used = 0usize;
    let target = max_cols - 3;
    for c in s.chars() {
        let w = unicode_char_width(c);
        if used + w > target {
            break;
        }
        out.push(c);
        used += w;
    }
    out.push_str("...");
    out
}

/// Returns `(plain_prompt, styled_prompt)` tuned to the current terminal width.
pub fn build_prompt(
    cwd: &Path,
    home: Option<&Path>,
    term_cols: usize,
    use_color: bool,
    last_ok: bool,
) -> (String, String) {
    // Keep at least ~14 columns free for typing on narrow mobile screens.
    let reserve = 14usize;
    let prefix = "veysh ";
    let suffix = " > ";
    let fixed_w = prefix.len() + suffix.len();
    let max_path_cols = term_cols.saturating_sub(fixed_w + reserve).clamp(6, 36);

    if term_cols < 26 {
        let plain = "veysh > ".to_string();
        let styled = if use_color {
            let arrow_col = if last_ok { BRIGHT_CYAN } else { BOLD_RED };
            format!("{BOLD_CYAN}veysh{RESET} {arrow_col}>{RESET} ")
        } else {
            plain.clone()
        };
        return (plain, styled);
    }

    let path = compact_prompt_path(cwd, home, max_path_cols);
    let plain = format!("veysh {path} > ");
    let styled = if use_color {
        let arrow_col = if last_ok { BRIGHT_CYAN } else { BOLD_RED };
        format!("{BOLD_CYAN}veysh{RESET} {BOLD_BLUE}{path}{RESET} {arrow_col}>{RESET} ")
    } else {
        plain.clone()
    };
    (plain, styled)
}

pub fn continuation_prompt(use_color: bool) -> (&'static str, String) {
    if use_color {
        ("... ", format!("{DIM}...{RESET} "))
    } else {
        ("... ", "... ".to_string())
    }
}

type RgbCell = (char, Option<(u8, u8, u8)>);

fn parse_sgr_rgb_update(params: &str, current: &mut Option<(u8, u8, u8)>) {
    if params.is_empty() {
        *current = None;
        return;
    }
    let nums: Vec<u8> = params
        .split(';')
        .filter_map(|p| p.parse::<u8>().ok())
        .collect();
    let mut i = 0;
    while i < nums.len() {
        match nums[i] {
            0 | 39 => {
                *current = None;
                i += 1;
            }
            38 if nums.get(i + 1) == Some(&2) && i + 4 < nums.len() => {
                *current = Some((nums[i + 2], nums[i + 3], nums[i + 4]));
                i += 5;
            }
            38 | 48 if nums.get(i + 1) == Some(&5) && i + 2 < nums.len() => i += 3,
            48 if nums.get(i + 1) == Some(&2) && i + 4 < nums.len() => i += 5,
            _ => i += 1,
        }
    }
}

fn parse_ansi_grid(src: &str) -> Vec<Vec<RgbCell>> {
    src.lines()
        .map(|raw_line| {
            let safe = sanitize_ansi_sgr(raw_line);
            let mut row = Vec::new();
            let mut cur: Option<(u8, u8, u8)> = None;
            let mut chars = safe.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '\x1b' && chars.peek() == Some(&'[') {
                    chars.next();
                    let mut params = String::new();
                    for nc in chars.by_ref() {
                        if nc == 'm' {
                            break;
                        }
                        params.push(nc);
                    }
                    parse_sgr_rgb_update(&params, &mut cur);
                } else {
                    row.push((c, if c == ' ' { None } else { cur }));
                }
            }
            row
        })
        .collect()
}

fn encode_ansi_row(row: &[RgbCell], use_color: bool) -> String {
    let Some(last) = row.iter().rposition(|(ch, _)| *ch != ' ') else {
        return String::new();
    };
    let mut out = String::new();
    let mut cur: Option<(u8, u8, u8)> = None;
    for &(ch, fg) in &row[..=last] {
        if !use_color {
            out.push(ch);
            continue;
        }
        if ch == ' ' {
            if cur.is_some() {
                out.push_str(RESET);
                cur = None;
            }
            out.push(' ');
        } else {
            if fg != cur {
                if let Some((r, g, b)) = fg {
                    out.push_str(&format!("\x1b[38;2;{r};{g};{b}m"));
                } else {
                    out.push_str(RESET);
                }
                cur = fg;
            }
            out.push(ch);
        }
    }
    if use_color && !out.ends_with(RESET) {
        out.push_str(RESET);
    }
    out
}

fn avg_rgb(pixels: &[(u8, u8, u8)]) -> (u8, u8, u8) {
    let len = pixels.len().max(1);
    let (mut sr, mut sg, mut sb) = (0usize, 0usize, 0usize);
    for &(r, g, b) in pixels {
        sr += r as usize;
        sg += g as usize;
        sb += b as usize;
    }
    ((sr / len) as u8, (sg / len) as u8, (sb / len) as u8)
}

fn scale_ansi_logo(
    src_ansi: &str,
    target_w: usize,
    target_h: usize,
    use_color: bool,
) -> Vec<String> {
    let mut grid = parse_ansi_grid(src_ansi);
    let src_h = grid.len();
    let src_w = grid.iter().map(Vec::len).max().unwrap_or(0);
    if src_h == 0 || src_w == 0 {
        return vec![COMPACT_FALLBACK_LOGO.into()];
    }
    for row in &mut grid {
        row.resize(src_w, (' ', None));
    }

    let motif: &[char] = &['V', 'E', 'Y', 'S', 'H'];
    let mut out = Vec::with_capacity(target_h);
    for r in 0..target_h {
        let sy0 = r * src_h / target_h;
        let sy1 = ((r + 1) * src_h / target_h).max(sy0 + 1).min(src_h);
        let mut row_cells = Vec::with_capacity(target_w);
        for c in 0..target_w {
            let sx0 = c * src_w / target_w;
            let sx1 = ((c + 1) * src_w / target_w).max(sx0 + 1).min(src_w);
            let mut nonspace = Vec::new();
            let mut total = 0usize;
            for src_row in grid.iter().take(sy1).skip(sy0) {
                for &(ch, fg) in src_row.iter().take(sx1).skip(sx0) {
                    total += 1;
                    if ch != ' ' {
                        if let Some(rgb) = fg {
                            nonspace.push(rgb);
                        }
                    }
                }
            }
            if total == 0 || nonspace.len() * 100 < total * 45 {
                row_cells.push((' ', None));
                continue;
            }
            let oranges: Vec<(u8, u8, u8)> = nonspace
                .iter()
                .copied()
                .filter(|&(rv, gv, bv)| rv > 170 && gv > 95 && bv < 60)
                .collect();
            let whites: Vec<(u8, u8, u8)> = nonspace
                .iter()
                .copied()
                .filter(|&(rv, gv, bv)| rv > 210 && gv > 210 && bv > 210)
                .collect();
            let color = if oranges.len() * 100 >= nonspace.len() * 30 {
                avg_rgb(&oranges)
            } else if whites.len() * 100 >= nonspace.len() * 35 {
                avg_rgb(&whites)
            } else {
                avg_rgb(&nonspace)
            };
            row_cells.push((motif[(r * 2 + c) % motif.len()], Some(color)));
        }
        let encoded = encode_ansi_row(&row_cells, use_color);
        if !encoded.is_empty() {
            out.push(encoded);
        }
    }
    if out.is_empty() {
        vec![COMPACT_FALLBACK_LOGO.into()]
    } else {
        out
    }
}

fn sanitize_logo_lines(src: &str, use_color: bool) -> Vec<String> {
    src.lines()
        .map(|line| {
            if use_color {
                let safe = sanitize_ansi_sgr(line);
                if safe.is_empty() || safe.ends_with(RESET) {
                    safe
                } else {
                    format!("{safe}{RESET}")
                }
            } else {
                strip_ansi(line).trim_end().to_string()
            }
        })
        .collect()
}

/// Returns the embedded colored ANSI logo (or plain `NO_COLOR` fallback) sized for `(cols, rows)`.
/// Preserves original per-character RGB colors with zero synthetic gradient, always resets colors
/// at row end, and uses the dedicated mobile ANSI logo on narrow Termux screens.
pub fn render_logo_for_size_styled(cols: usize, rows: usize, use_color: bool) -> Vec<String> {
    let full_h = EMBEDDED_LOGO_ANSI.lines().count();
    let full_w = EMBEDDED_LOGO_ANSI
        .lines()
        .map(display_width)
        .max()
        .unwrap_or(0);
    if full_h == 0 || full_w == 0 {
        return vec![COMPACT_FALLBACK_LOGO.into()];
    }

    // Ultra-large terminals: verbatim original exported `logo.ansi` artwork.
    if cols >= full_w && rows >= full_h + 6 {
        return sanitize_logo_lines(EMBEDDED_LOGO_ANSI, use_color);
    }

    // Large desktop terminals: RGB-preserving scaled render side-by-side with welcome text.
    if cols >= 84 && rows >= 30 {
        return scale_ansi_logo(EMBEDDED_LOGO_ANSI, 46, 24, use_color);
    }

    // Standard desktops and mobile Termux screens: dedicated `logo-mobile.ansi` (32x16).
    let mob_h = EMBEDDED_LOGO_MOBILE_ANSI.lines().count();
    let mob_w = EMBEDDED_LOGO_MOBILE_ANSI
        .lines()
        .map(display_width)
        .max()
        .unwrap_or(0);
    if cols >= mob_w && rows >= mob_h + 6 {
        return sanitize_logo_lines(EMBEDDED_LOGO_MOBILE_ANSI, use_color);
    }

    // Compact split-screen mobile terminals.
    if cols >= 24 && rows >= 17 {
        return scale_ansi_logo(EMBEDDED_LOGO_ANSI, 22, 11, use_color);
    }

    vec![COMPACT_FALLBACK_LOGO.into()]
}

/// Returns the plain-text (`NO_COLOR`) emblem sized cleanly to fit `(cols, rows)`.
pub fn render_logo_for_size(cols: usize, rows: usize) -> Vec<String> {
    render_logo_for_size_styled(cols, rows, false)
}

/// Renders the responsive welcome screen with the colored ANSI logo (or plain `NO_COLOR`
/// fallback), version, OS, and welcome message.
pub fn render_welcome_screen(
    size: TermSize,
    use_color: bool,
    version: &str,
    os: &str,
    arch: &str,
) -> String {
    let logo = render_logo_for_size_styled(size.cols, size.rows, use_color);
    let logo_w = logo.iter().map(|l| display_width(l)).max().unwrap_or(0);
    let total_logo = logo.len();

    let info_plain = [
        "Welcome to Veysh".to_string(),
        "One shell. Every OS.".to_string(),
        format!("v{version} · {os}/{arch}"),
        "Type help to get started.".to_string(),
    ];
    let info_styled = if use_color {
        [
            format!("{BOLD}Welcome to Veysh{RESET}"),
            format!("{DIM}One shell. Every OS.{RESET}"),
            format!("{DIM}v{version} · {os}/{arch}{RESET}"),
            format!("{BRAND_ORANGE}Type help to get started.{RESET}"),
        ]
    } else {
        info_plain.clone()
    };

    let info_w = info_plain
        .iter()
        .map(|s| display_width(s))
        .max()
        .unwrap_or(0);
    let mut out = String::new();

    // Wide screens: crisp side-by-side layout when logo + gap + text fit comfortably.
    let use_side_by_side = (8..=24).contains(&total_logo) && size.cols >= logo_w + info_w + 4;
    if use_side_by_side {
        let info_start = total_logo.saturating_sub(info_styled.len()) / 2;
        for (i, line) in logo.iter().enumerate() {
            let pad = logo_w.saturating_sub(display_width(line));
            out.push_str(line);
            if i >= info_start && i < info_start + info_styled.len() {
                for _ in 0..(pad + 4) {
                    out.push(' ');
                }
                out.push_str(&info_styled[i - info_start]);
            }
            out.push('\n');
        }
        return out;
    }

    // Stacked responsive layout for mobile Termux or ultra-large full-logo displays.
    out.push('\n');
    for line in &logo {
        let pad = if size.cols > logo_w {
            (size.cols - logo_w) / 2
        } else {
            0
        };
        for _ in 0..pad {
            out.push(' ');
        }
        out.push_str(line);
        out.push('\n');
    }
    out.push('\n');
    for (plain, styled) in info_plain.iter().zip(info_styled.iter()) {
        let pw = display_width(plain);
        let pad = if size.cols > pw {
            (size.cols - pw) / 2
        } else {
            0
        };
        for _ in 0..pad {
            out.push(' ');
        }
        out.push_str(styled);
        out.push('\n');
    }
    out.push('\n');
    out
}

/// Formats multi-column completion candidates fitting within `term_cols`.
pub fn format_candidates(candidates: &[String], term_cols: usize, use_color: bool) -> String {
    if candidates.is_empty() {
        return String::new();
    }
    let max_w = candidates
        .iter()
        .map(|c| display_width(c))
        .max()
        .unwrap_or(1);
    let col_w = (max_w + 2).max(4);
    let cols = (term_cols / col_w).max(1);
    let mut out = String::new();
    for (i, cand) in candidates.iter().enumerate() {
        if i > 0 && i % cols == 0 {
            out.push('\n');
        }
        let is_dir = cand.ends_with('/') || cand.ends_with('\\');
        if use_color && is_dir {
            out.push_str(BOLD_BLUE);
            out.push_str(cand);
            out.push_str(RESET);
        } else {
            out.push_str(cand);
        }
        let pad = col_w.saturating_sub(display_width(cand));
        if (i + 1) % cols != 0 && i + 1 < candidates.len() {
            for _ in 0..pad {
                out.push(' ');
            }
        }
    }
    out.push('\n');
    out
}

pub fn format_error_message(err: &VeyshError, use_color: bool) -> String {
    let text = err.to_string();
    if !use_color {
        return format!("veysh: {text}");
    }
    if let Some((head, hint)) = text.split_once("\n  hint: ") {
        format!("{BOLD_RED}veysh:{RESET} {head}\n  {CYAN}hint:{RESET} {hint}")
    } else {
        format!("{BOLD_RED}veysh:{RESET} {text}")
    }
}

pub fn format_status_ok(msg: &str, use_color: bool) -> String {
    if use_color {
        format!("{GREEN}{msg}{RESET}")
    } else {
        msg.to_string()
    }
}

// ---------------------------------------------------------------------------
// First-launch banner state (~/.veysh_seen_banner, overridable via VEYSH_BANNER_FILE)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerMode {
    /// Show welcome screen only on first interactive launch (respecting CI/env/disable).
    AutoFirstLaunch,
    /// Force welcome screen on launch (`--banner`).
    ForceShow,
    /// Suppress welcome screen (`--no-banner`).
    Disable,
}

pub fn banner_state_path() -> Option<PathBuf> {
    if let Some(custom) = env::var_os("VEYSH_BANNER_FILE") {
        if !custom.is_empty() {
            return Some(PathBuf::from(custom));
        }
    }
    let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env::var_os(home_var).map(|h| PathBuf::from(h).join(".veysh_seen_banner"))
}

pub fn banner_disabled_by_env() -> bool {
    let ci_set = env::var_os("CI").is_some_and(|v| !v.is_empty() && v != "0" && v != "false");
    let no_banner =
        env::var_os("VEYSH_NO_BANNER").is_some_and(|v| !v.is_empty() && v != "0" && v != "false");
    ci_set || no_banner
}

pub fn read_banner_state(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

pub fn write_banner_state(path: &Path, state: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    writeln!(f, "{state}")?;
    f.sync_all()?;
    Ok(())
}

pub fn should_show_welcome(mode: BannerMode, interactive: bool, state_file: Option<&Path>) -> bool {
    match mode {
        BannerMode::Disable => return false,
        BannerMode::ForceShow => return true,
        BannerMode::AutoFirstLaunch => {}
    }
    if !interactive || banner_disabled_by_env() {
        return false;
    }
    !matches!(
        state_file.and_then(read_banner_state).as_deref(),
        Some("seen") | Some("disabled")
    )
}

pub fn mark_banner_seen(state_file: Option<&Path>) {
    if let Some(p) = state_file {
        if read_banner_state(p).as_deref() != Some("disabled") {
            let _ = write_banner_state(p, "seen");
        }
    }
}

pub fn set_banner_disabled(state_file: Option<&Path>, disabled: bool) -> Result<()> {
    let p = state_file
        .ok_or_else(|| VeyshError::io("could not determine banner state file location"))?;
    write_banner_state(p, if disabled { "disabled" } else { "seen" })
}

pub fn reset_banner_state(state_file: Option<&Path>) -> Result<()> {
    let Some(p) = state_file else {
        return Ok(());
    };
    if p.exists() {
        fs::remove_file(p)?;
    }
    Ok(())
}
