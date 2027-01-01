//! Interactive REPL with responsive welcome screen, compact prompt, wrapped-line
//! cursor tracking (fixes repeated-prompt bugs on narrow mobile Termux screens),
//! syntax highlighting, columned autocomplete, history navigation, reverse search
//! (`Ctrl+R`), and multi-line block editing.
//! Uses an RAII `stty` guard on Unix TTYs (zero `unsafe` code) and falls back
//! gracefully to line-buffered stdin on Windows or non-TTY streams.

#[cfg(unix)]
use crate::completion::complete;
use crate::error::Result;
#[cfg(unix)]
use crate::error::VeyshError;
use crate::highlight::colors_enabled;
#[cfg(unix)]
use crate::highlight::highlight_line;
use crate::interp::Shell;
use crate::parser::block_depth;
use crate::ui::{
    banner_state_path, build_prompt, continuation_prompt, detect_term_size, format_error_message,
    mark_banner_seen, render_welcome_screen, should_show_welcome, BannerMode,
};
#[cfg(unix)]
use crate::ui::{display_width, format_candidates};
#[cfg(unix)]
use std::io::Read;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;
#[cfg(unix)]
use std::time::{Duration, Instant};

fn home_dir() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(PathBuf::from)
}

pub fn run_repl(shell: &mut Shell) -> Result<()> {
    run_repl_with_banner(shell, BannerMode::AutoFirstLaunch)
}

pub fn run_repl_with_banner(shell: &mut Shell, banner_mode: BannerMode) -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let interactive = stdin.is_terminal() && stdout.is_terminal();

    if !interactive {
        return run_piped(shell);
    }

    #[cfg(unix)]
    {
        if let Some(guard) = SttyGuard::enter() {
            let res = run_unix_raw(shell, banner_mode, &guard);
            drop(guard);
            return res;
        }
    }

    run_line_buffered(shell, banner_mode)
}

fn emit_launch_header(
    banner_mode: BannerMode,
    use_color: bool,
    out: &mut impl Write,
) -> Result<()> {
    let state_file = banner_state_path();
    let size = detect_term_size();
    if should_show_welcome(banner_mode, true, state_file.as_deref()) {
        write!(
            out,
            "{}",
            render_welcome_screen(
                size,
                use_color,
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH
            )
        )?;
        mark_banner_seen(state_file.as_deref());
    } else if banner_mode != BannerMode::Disable {
        writeln!(
            out,
            "Veysh v{} ({}/{}) — type help to get started, Tab to complete.",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        )?;
    }
    out.flush()?;
    Ok(())
}

fn run_piped(shell: &mut Shell) -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut reader = stdin.lock();
    let mut buf = String::new();
    let mut pending = String::new();

    loop {
        buf.clear();
        if reader.read_line(&mut buf)? == 0 {
            if !pending.trim().is_empty() {
                shell.script(&pending, &mut out)?;
            }
            break;
        }
        pending.push_str(&buf);
        if block_depth(&pending) == 0 {
            let chunk = std::mem::take(&mut pending);
            if !shell.line(&chunk, &mut out)? {
                break;
            }
        }
    }
    Ok(())
}

fn run_line_buffered(shell: &mut Shell, banner_mode: BannerMode) -> Result<()> {
    let use_color = colors_enabled();
    let home = home_dir();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut reader = stdin.lock();
    let mut line = String::new();
    let mut pending = String::new();
    let mut last_ok = true;

    emit_launch_header(banner_mode, use_color, &mut out)?;

    loop {
        let size = detect_term_size();
        if pending.is_empty() {
            let (_, styled) =
                build_prompt(shell.cwd(), home.as_deref(), size.cols, use_color, last_ok);
            write!(out, "{styled}")?;
        } else {
            let (_, styled) = continuation_prompt(use_color);
            write!(out, "{styled}")?;
        }
        out.flush()?;
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            writeln!(out)?;
            break;
        }
        pending.push_str(&line);
        if block_depth(&pending) > 0 {
            continue;
        }
        let chunk = std::mem::take(&mut pending);
        let trimmed = chunk.trim();
        if !trimmed.is_empty() {
            shell.history_mut().record(trimmed);
            let _ = shell.history().save();
        }
        match shell.line(&chunk, &mut out) {
            Ok(true) => last_ok = true,
            Ok(false) => break,
            Err(e) => {
                last_ok = false;
                eprintln!("{}", format_error_message(&e, use_color));
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
struct SttyGuard {
    saved_state: String,
}

#[cfg(unix)]
impl SttyGuard {
    fn enter() -> Option<Self> {
        use std::process::{Command, Stdio};
        let saved = Command::new("stty")
            .arg("-g")
            .stdin(Stdio::inherit())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !saved.status.success() {
            return None;
        }
        let saved_state = String::from_utf8(saved.stdout).ok()?.trim().to_string();
        if saved_state.is_empty() {
            return None;
        }
        let ok = Command::new("stty")
            .args(["-echo", "-icanon", "-isig", "min", "1", "time", "0"])
            .stdin(Stdio::inherit())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .ok()?;
        if !ok.success() {
            return None;
        }
        Some(Self { saved_state })
    }
}

#[cfg(unix)]
impl Drop for SttyGuard {
    fn drop(&mut self) {
        use std::process::{Command, Stdio};
        let _ = Command::new("stty")
            .arg(&self.saved_state)
            .stdin(Stdio::inherit())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(unix)]
enum LineOutcome {
    Submit(String),
    Cancel,
    Eof,
}

/// Tracks multi-row wrapped line geometry so every redraw clears ALL prior rows
/// instead of only the current row (eliminating repeated prompts on narrow terminals).
#[cfg(unix)]
struct LineRenderer {
    term_cols: usize,
    last_cursor_row: usize,
    last_end_row: usize,
    last_cursor_cols: usize,
    last_size_check: Instant,
}

#[cfg(unix)]
impl LineRenderer {
    fn new(term_cols: usize) -> Self {
        Self {
            term_cols: term_cols.max(10),
            last_cursor_row: 0,
            last_end_row: 0,
            last_cursor_cols: 0,
            last_size_check: Instant::now(),
        }
    }

    fn reset(&mut self) {
        self.last_cursor_row = 0;
        self.last_end_row = 0;
        self.last_cursor_cols = 0;
    }

    fn refresh_size_if_due(&mut self, force: bool) -> bool {
        if !force && self.last_size_check.elapsed() < Duration::from_millis(350) {
            return false;
        }
        self.last_size_check = Instant::now();
        let new_cols = detect_term_size().cols.max(10);
        if new_cols != self.term_cols {
            // When terminal width changes (e.g., Termux rotation / split screen),
            // estimate cursor's reflowed row using the new column width.
            self.last_cursor_row = self.last_cursor_cols / new_cols;
            self.term_cols = new_cols;
            return true;
        }
        false
    }

    fn move_to_start_and_clear(&mut self, out: &mut impl Write) -> Result<()> {
        if self.last_cursor_row > 0 {
            write!(out, "\x1b[{}A", self.last_cursor_row)?;
        }
        write!(out, "\r\x1b[J")?;
        Ok(())
    }

    fn move_to_end(&self, out: &mut impl Write) -> Result<()> {
        if self.last_end_row > self.last_cursor_row {
            write!(out, "\x1b[{}B", self.last_end_row - self.last_cursor_row)?;
        }
        write!(out, "\r")?;
        Ok(())
    }

    fn redraw(
        &mut self,
        plain_prompt: &str,
        styled_prompt: &str,
        buf: &str,
        cursor: usize,
        use_color: bool,
        out: &mut impl Write,
    ) -> Result<()> {
        self.move_to_start_and_clear(out)?;

        let rendered = highlight_line(buf, use_color);
        write!(out, "{styled_prompt}{rendered}")?;

        let cols = self.term_cols.max(10);
        let prompt_w = display_width(plain_prompt);
        let total_w = prompt_w + display_width(buf);
        let cursor_total_w = prompt_w + display_width(&buf[..cursor]);

        // Deterministic exact-edge wrap: emitting " \x08" advances out of VT100 pending-wrap.
        let end_row = if total_w > 0 && total_w % cols == 0 {
            write!(out, " \x08")?;
            total_w / cols
        } else {
            total_w / cols
        };

        let cursor_row = cursor_total_w / cols;
        let cursor_col = cursor_total_w % cols;

        if end_row > cursor_row {
            write!(out, "\x1b[{}A", end_row - cursor_row)?;
        }
        write!(out, "\r")?;
        if cursor_col > 0 {
            write!(out, "\x1b[{cursor_col}C")?;
        }

        self.last_cursor_row = cursor_row;
        self.last_end_row = end_row;
        self.last_cursor_cols = cursor_total_w;

        out.flush().map_err(|e| VeyshError::io(e.to_string()))
    }
}

#[cfg(unix)]
fn run_unix_raw(shell: &mut Shell, banner_mode: BannerMode, _guard: &SttyGuard) -> Result<()> {
    let use_color = colors_enabled();
    let home = home_dir();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut pending = String::new();
    let mut last_ok = true;

    emit_launch_header(banner_mode, use_color, &mut out)?;

    loop {
        let size = detect_term_size();
        let outcome = read_raw_line(
            shell,
            home.as_deref(),
            size.cols,
            !pending.is_empty(),
            last_ok,
            use_color,
            &mut out,
        )?;
        match outcome {
            LineOutcome::Eof => {
                writeln!(out)?;
                break;
            }
            LineOutcome::Cancel => {
                pending.clear();
                last_ok = false;
                writeln!(out, "^C")?;
            }
            LineOutcome::Submit(line) => {
                writeln!(out)?;
                if !pending.is_empty() {
                    pending.push('\n');
                }
                pending.push_str(&line);
                if block_depth(&pending) > 0 {
                    continue;
                }
                let chunk = std::mem::take(&mut pending);
                let trimmed = chunk.trim();
                if !trimmed.is_empty() {
                    shell.history_mut().record(trimmed);
                    let _ = shell.history().save();
                }
                out.flush()?;
                match shell.line(&chunk, &mut out) {
                    Ok(true) => last_ok = true,
                    Ok(false) => break,
                    Err(e) => {
                        last_ok = false;
                        eprintln!("{}", format_error_message(&e, use_color));
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
fn read_raw_line(
    shell: &Shell,
    home: Option<&std::path::Path>,
    initial_cols: usize,
    is_continuation: bool,
    last_ok: bool,
    use_color: bool,
    out: &mut impl Write,
) -> Result<LineOutcome> {
    let mut stdin = io::stdin().lock();
    let mut buf = String::new();
    let mut cursor = 0usize; // byte index at UTF-8 char boundary
    let mut hist_pos: Option<usize> = None;
    let mut draft = String::new();
    let mut renderer = LineRenderer::new(initial_cols);

    let make_prompt = |cols: usize| -> (String, String) {
        if is_continuation {
            let (p, s) = continuation_prompt(use_color);
            (p.to_string(), s)
        } else {
            build_prompt(shell.cwd(), home, cols, use_color, last_ok)
        }
    };

    let (mut plain_prompt, mut styled_prompt) = make_prompt(renderer.term_cols);
    renderer.redraw(&plain_prompt, &styled_prompt, &buf, cursor, use_color, out)?;

    loop {
        let Some(b) = read_byte(&mut stdin)? else {
            renderer.move_to_end(out)?;
            return Ok(if buf.is_empty() {
                LineOutcome::Eof
            } else {
                LineOutcome::Submit(buf)
            });
        };
        if renderer.refresh_size_if_due(false) {
            let (p, s) = make_prompt(renderer.term_cols);
            plain_prompt = p;
            styled_prompt = s;
        }
        match b {
            b'\r' | b'\n' => {
                renderer.move_to_end(out)?;
                return Ok(LineOutcome::Submit(buf));
            }
            3 => {
                // Ctrl+C
                renderer.move_to_end(out)?;
                return Ok(LineOutcome::Cancel);
            }
            4 => {
                // Ctrl+D
                if buf.is_empty() {
                    renderer.move_to_end(out)?;
                    return Ok(LineOutcome::Eof);
                }
                delete_char_at(&mut buf, cursor);
            }
            1 => cursor = 0,            // Ctrl+A
            5 => cursor = buf.len(),    // Ctrl+E
            11 => buf.truncate(cursor), // Ctrl+K
            21 => {
                // Ctrl+U
                buf.drain(0..cursor);
                cursor = 0;
            }
            23 => {
                // Ctrl+W (delete previous word)
                let start = prev_word_boundary(&buf, cursor);
                buf.drain(start..cursor);
                cursor = start;
            }
            12 => {
                // Ctrl+L (clear screen & refresh terminal size)
                renderer.refresh_size_if_due(true);
                let (p, s) = make_prompt(renderer.term_cols);
                plain_prompt = p;
                styled_prompt = s;
                write!(out, "\x1b[2J\x1b[H")?;
                renderer.reset();
            }
            18 => {
                // Ctrl+R reverse search
                renderer.move_to_start_and_clear(out)?;
                renderer.reset();
                if let Some(found) = reverse_search(&mut stdin, shell, out)? {
                    buf = found;
                    cursor = buf.len();
                }
                write!(out, "\r\x1b[J")?;
                renderer.reset();
            }
            b'\t' => {
                let vars = shell.var_names();
                let fns = shell.function_names();
                let res = complete(&buf, cursor, shell.cwd(), &vars, &fns);
                if res.candidates.len() == 1 {
                    let cand = &res.candidates[0];
                    buf.replace_range(res.start..cursor, cand);
                    cursor = res.start + cand.len();
                    if !cand.ends_with('/') && !cand.ends_with('\\') && cursor == buf.len() {
                        buf.push(' ');
                        cursor += 1;
                    }
                } else if res.candidates.len() > 1 {
                    let lcp = res.longest_common_prefix();
                    if lcp.len() > cursor.saturating_sub(res.start) {
                        buf.replace_range(res.start..cursor, &lcp);
                        cursor = res.start + lcp.len();
                    } else {
                        renderer.move_to_end(out)?;
                        writeln!(out)?;
                        write!(
                            out,
                            "{}",
                            format_candidates(&res.candidates, renderer.term_cols, use_color)
                        )?;
                        renderer.reset();
                    }
                }
            }
            127 | 8 => {
                // Backspace
                if cursor > 0 {
                    let prev = prev_char_boundary(&buf, cursor);
                    buf.drain(prev..cursor);
                    cursor = prev;
                }
            }
            27 => {
                // ANSI escape sequence (CSI '[' and application-mode 'O')
                if let Some(next) = read_byte(&mut stdin)? {
                    if next == b'[' {
                        if let Some(code) = read_byte(&mut stdin)? {
                            match code {
                                b'A' => {
                                    let len = shell.history().len();
                                    if len > 0 {
                                        let next_pos = match hist_pos {
                                            None => {
                                                draft = buf.clone();
                                                len - 1
                                            }
                                            Some(p) => p.saturating_sub(1),
                                        };
                                        if let Some(h) = shell.history().get(next_pos) {
                                            buf = h.to_string();
                                            cursor = buf.len();
                                            hist_pos = Some(next_pos);
                                        }
                                    }
                                }
                                b'B' => {
                                    if let Some(p) = hist_pos {
                                        let len = shell.history().len();
                                        if p + 1 < len {
                                            if let Some(h) = shell.history().get(p + 1) {
                                                buf = h.to_string();
                                                cursor = buf.len();
                                                hist_pos = Some(p + 1);
                                            }
                                        } else {
                                            buf = draft.clone();
                                            cursor = buf.len();
                                            hist_pos = None;
                                        }
                                    }
                                }
                                b'C' => cursor = next_char_boundary(&buf, cursor),
                                b'D' => cursor = prev_char_boundary(&buf, cursor),
                                b'H' => cursor = 0,
                                b'F' => cursor = buf.len(),
                                b'1' => {
                                    if let Some(sep) = read_byte(&mut stdin)? {
                                        if sep == b';' {
                                            let _modifier = read_byte(&mut stdin);
                                            if let Some(dir) = read_byte(&mut stdin)? {
                                                match dir {
                                                    b'C' => {
                                                        cursor = next_word_boundary(&buf, cursor)
                                                    }
                                                    b'D' => {
                                                        cursor = prev_word_boundary(&buf, cursor)
                                                    }
                                                    _ => {}
                                                }
                                            }
                                        } else if sep == b'~' {
                                            cursor = 0;
                                        }
                                    }
                                }
                                b'3' | b'4' => {
                                    let _ = read_byte(&mut stdin);
                                    if code == b'3' {
                                        delete_char_at(&mut buf, cursor);
                                    } else {
                                        cursor = buf.len();
                                    }
                                }
                                _ => {}
                            }
                        }
                    } else if next == b'O' {
                        if let Some(code) = read_byte(&mut stdin)? {
                            match code {
                                b'H' => cursor = 0,
                                b'F' => cursor = buf.len(),
                                _ => {}
                            }
                        }
                    }
                }
            }
            byte if byte >= 0x20 => {
                // UTF-8 safe read.
                let width = utf8_char_width(byte);
                let mut bytes = vec![byte];
                for _ in 1..width {
                    if let Some(cb) = read_byte(&mut stdin)? {
                        bytes.push(cb);
                    }
                }
                if let Ok(s) = std::str::from_utf8(&bytes) {
                    buf.insert_str(cursor, s);
                    cursor += s.len();
                }
            }
            _ => {}
        }
        renderer.redraw(&plain_prompt, &styled_prompt, &buf, cursor, use_color, out)?;
    }
}

#[cfg(unix)]
fn reverse_search(
    stdin: &mut impl Read,
    shell: &Shell,
    out: &mut impl Write,
) -> Result<Option<String>> {
    let mut query = String::new();
    loop {
        let matched = if query.is_empty() {
            None
        } else {
            shell.history().search_reverse(&query).map(|(_, s)| s)
        };
        write!(
            out,
            "\r\x1b[J(reverse-i-search)`{query}': {}",
            matched.unwrap_or("")
        )?;
        out.flush()?;
        let Some(b) = read_byte(stdin)? else {
            return Ok(None);
        };
        match b {
            b'\r' | b'\n' => return Ok(matched.map(str::to_string)),
            3 | 7 | 27 => return Ok(None),
            127 | 8 => {
                query.pop();
            }
            byte if byte >= 0x20 => {
                let width = utf8_char_width(byte);
                let mut bytes = vec![byte];
                for _ in 1..width {
                    if let Some(cb) = read_byte(stdin)? {
                        bytes.push(cb);
                    }
                }
                if let Ok(s) = std::str::from_utf8(&bytes) {
                    query.push_str(s);
                }
            }
            _ => {}
        }
    }
}

#[cfg(unix)]
fn read_byte(stdin: &mut impl Read) -> Result<Option<u8>> {
    let mut b = [0u8; 1];
    match stdin.read(&mut b) {
        Ok(0) => Ok(None),
        Ok(_) => Ok(Some(b[0])),
        Err(e) => Err(VeyshError::io(e.to_string())),
    }
}

#[cfg(unix)]
fn utf8_char_width(first: u8) -> usize {
    if first & 0b1000_0000 == 0 {
        1
    } else if first & 0b1110_0000 == 0b1100_0000 {
        2
    } else if first & 0b1111_0000 == 0b1110_0000 {
        3
    } else {
        4
    }
}

#[cfg(unix)]
fn prev_char_boundary(s: &str, cursor: usize) -> usize {
    let mut pos = cursor.saturating_sub(1);
    while pos > 0 && !s.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

#[cfg(unix)]
fn next_char_boundary(s: &str, cursor: usize) -> usize {
    let mut pos = (cursor + 1).min(s.len());
    while pos < s.len() && !s.is_char_boundary(pos) {
        pos += 1;
    }
    pos
}

#[cfg(unix)]
fn delete_char_at(s: &mut String, cursor: usize) {
    if cursor < s.len() {
        let next = next_char_boundary(s, cursor);
        s.drain(cursor..next);
    }
}

#[cfg(unix)]
fn prev_word_boundary(s: &str, cursor: usize) -> usize {
    let mut pos = prev_char_boundary(s, cursor);
    while pos > 0 && s[pos..].chars().next().is_some_and(char::is_whitespace) {
        pos = prev_char_boundary(s, pos);
    }
    while pos > 0 {
        let prev = prev_char_boundary(s, pos);
        if s[prev..].chars().next().is_some_and(char::is_whitespace) {
            break;
        }
        pos = prev;
    }
    pos
}

#[cfg(unix)]
fn next_word_boundary(s: &str, cursor: usize) -> usize {
    let mut pos = cursor;
    while pos < s.len() && s[pos..].chars().next().is_some_and(|c| !c.is_whitespace()) {
        pos = next_char_boundary(s, pos);
    }
    while pos < s.len() && s[pos..].chars().next().is_some_and(char::is_whitespace) {
        pos = next_char_boundary(s, pos);
    }
    pos
}

/// Exposed for deterministic unit testing of wrapped-line cursor math.
#[cfg(unix)]
pub fn render_line_for_test(
    plain_prompt: &str,
    styled_prompt: &str,
    buf: &str,
    cursor: usize,
    term_cols: usize,
    use_color: bool,
) -> (String, usize, usize) {
    let mut r = LineRenderer::new(term_cols);
    let mut out = Vec::new();
    let _ = r.redraw(
        plain_prompt,
        styled_prompt,
        buf,
        cursor,
        use_color,
        &mut out,
    );
    (
        String::from_utf8_lossy(&out).into_owned(),
        r.last_cursor_row,
        r.last_end_row,
    )
}
