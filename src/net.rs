//! Safe native HTTP/HTTPS download helper.
//! - `http://` uses pure `std::net::TcpStream` with timeouts, chunked decoding,
//!   bounded redirects, and max download size.
//! - `https://` delegates directly to system `curl` (`curl.exe` on Windows) with
//!   TLS 1.2+ enforced, `--proto =https`, and `--` before the URL (no shell string).
//! - Always refuses to overwrite existing destination files.

use crate::error::{Result, VeyshError};
use crate::fs_ops::write_atomic;
use crate::packages::executable_on_path;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static DL_COUNTER: AtomicU64 = AtomicU64::new(0);

pub const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub path: String,
}

pub fn validate_url(url: &str) -> Result<ParsedUrl> {
    if url.is_empty() || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(VeyshError::security(
            "URL cannot be empty or contain whitespace/control characters",
        ));
    }
    let (scheme, rest) = url.split_once("://").ok_or_else(|| {
        VeyshError::network(format!("invalid URL '{url}'")).with_hint("use http:// or https://")
    })?;
    let scheme_lower = scheme.to_lowercase();
    let default_port = match scheme_lower.as_str() {
        "http" => 80,
        "https" => 443,
        other => {
            return Err(VeyshError::security(format!(
                "unsupported URL scheme '{other}://' (only http:// and https:// are permitted)"
            )));
        }
    };
    let (authority, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => match rest.find('?') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        },
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(VeyshError::security(
            "invalid URL authority (empty host or embedded credentials not allowed)",
        ));
    }
    let (host, port) = if authority.starts_with('[') {
        let end = authority
            .find(']')
            .ok_or_else(|| VeyshError::network("unclosed IPv6 host bracket in URL"))?;
        let h = &authority[..=end];
        let after = &authority[end + 1..];
        let p = if let Some(ps) = after.strip_prefix(':') {
            ps.parse::<u16>()
                .map_err(|_| VeyshError::network("invalid port number in URL"))?
        } else if after.is_empty() {
            default_port
        } else {
            return Err(VeyshError::network("invalid IPv6 URL authority"));
        };
        (h.to_string(), p)
    } else if let Some((h, ps)) = authority.rsplit_once(':') {
        let p = ps
            .parse::<u16>()
            .map_err(|_| VeyshError::network("invalid port number in URL"))?;
        (h.to_string(), p)
    } else {
        (authority.to_string(), default_port)
    };
    if host.is_empty() {
        return Err(VeyshError::network("URL host cannot be empty"));
    }
    let path = if path_part.starts_with('?') {
        format!("/{path_part}")
    } else {
        path_part.to_string()
    };
    Ok(ParsedUrl {
        scheme: scheme_lower,
        host,
        port,
        path,
    })
}

pub fn download_file(url: &str, dest: &Path, preview: bool) -> Result<u64> {
    let parsed = validate_url(url)?;
    if fs::symlink_metadata(dest).is_ok() {
        return Err(VeyshError::security(format!(
            "refusing to overwrite existing destination: {}",
            dest.display()
        )));
    }
    if preview {
        return Ok(0);
    }
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    if parsed.scheme == "https" {
        return download_via_curl(url, dest);
    }

    let mut current_url = url.to_string();
    let mut current_parsed = parsed;
    for _ in 0..=MAX_REDIRECTS {
        match http_get(&current_parsed)? {
            HttpOutcome::Body(bytes) => {
                let len = bytes.len() as u64;
                write_atomic(dest, &bytes, false)?;
                return Ok(len);
            }
            HttpOutcome::Redirect(location) => {
                let next_url = resolve_redirect(&current_parsed, &location)?;
                let next_parsed = validate_url(&next_url)?;
                if next_parsed.scheme == "https" {
                    return download_via_curl(&next_url, dest);
                }
                current_url = next_url;
                current_parsed = next_parsed;
            }
        }
    }
    Err(VeyshError::network(format!(
        "too many redirects while downloading {current_url}"
    )))
}

enum HttpOutcome {
    Body(Vec<u8>),
    Redirect(String),
}

fn resolve_redirect(base: &ParsedUrl, location: &str) -> Result<String> {
    if location.starts_with("http://") || location.starts_with("https://") {
        return Ok(location.to_string());
    }
    let port_suffix = match (base.scheme.as_str(), base.port) {
        ("http", 80) | ("https", 443) => String::new(),
        (_, p) => format!(":{p}"),
    };
    if location.starts_with('/') {
        Ok(format!(
            "{}://{}{port_suffix}{location}",
            base.scheme, base.host
        ))
    } else {
        Ok(format!(
            "{}://{}{port_suffix}/{location}",
            base.scheme, base.host
        ))
    }
}

fn http_get(parsed: &ParsedUrl) -> Result<HttpOutcome> {
    let connect_host = parsed.host.trim_start_matches('[').trim_end_matches(']');
    let addr = (connect_host, parsed.port)
        .to_socket_addrs()
        .map_err(|e| VeyshError::network(format!("failed to resolve '{}': {e}", parsed.host)))?
        .next()
        .ok_or_else(|| VeyshError::network(format!("no address found for '{}'", parsed.host)))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(15))
        .map_err(|e| VeyshError::network(format!("connection failed: {e}")))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let host_header = if (parsed.scheme == "http" && parsed.port == 80)
        || (parsed.scheme == "https" && parsed.port == 443)
    {
        parsed.host.clone()
    } else {
        format!("{}:{}", parsed.host, parsed.port)
    };
    let req = format!(
        "GET {} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: veysh/{}\r\nAccept: */*\r\nConnection: close\r\n\r\n",
        parsed.path,
        env!("CARGO_PKG_VERSION")
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| VeyshError::network(format!("failed to send request: {e}")))?;

    let mut raw = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = stream
            .read(&mut chunk)
            .map_err(|e| VeyshError::network(format!("failed reading response: {e}")))?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&chunk[..n]);
        if raw.len() as u64 > MAX_DOWNLOAD_BYTES + 65_536 {
            return Err(VeyshError::security(
                "download exceeds maximum permitted size",
            ));
        }
    }

    let header_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| {
            VeyshError::network("malformed HTTP response (missing header terminator)")
        })?;
    let header_text = std::str::from_utf8(&raw[..header_end])
        .map_err(|_| VeyshError::network("HTTP response headers are not valid UTF-8"))?;
    let body_raw = &raw[header_end + 4..];

    let mut lines = header_text.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| VeyshError::network("empty HTTP status line"))?;
    let status_code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| VeyshError::network(format!("invalid HTTP status line: '{status_line}'")))?;

    let mut location: Option<String> = None;
    let mut is_chunked = false;
    let mut content_length: Option<u64> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "location" => location = Some(val.to_string()),
                "transfer-encoding" if val.to_ascii_lowercase().contains("chunked") => {
                    is_chunked = true;
                }
                "content-length" => {
                    content_length = val.parse::<u64>().ok();
                }
                _ => {}
            }
        }
    }

    if matches!(status_code, 301 | 302 | 303 | 307 | 308) {
        let loc = location
            .ok_or_else(|| VeyshError::network("redirect response missing Location header"))?;
        return Ok(HttpOutcome::Redirect(loc));
    }
    if !(200..300).contains(&status_code) {
        return Err(VeyshError::network(format!(
            "server returned HTTP {status_code}"
        )));
    }

    let body = if is_chunked {
        decode_chunked(body_raw)?
    } else if let Some(expected) = content_length {
        if expected > MAX_DOWNLOAD_BYTES {
            return Err(VeyshError::security(
                "download exceeds maximum permitted size",
            ));
        }
        if (body_raw.len() as u64) < expected {
            return Err(VeyshError::network("incomplete HTTP response body"));
        }
        body_raw[..expected as usize].to_vec()
    } else {
        body_raw.to_vec()
    };

    if body.len() as u64 > MAX_DOWNLOAD_BYTES {
        return Err(VeyshError::security(
            "download exceeds maximum permitted size",
        ));
    }
    Ok(HttpOutcome::Body(body))
}

fn decode_chunked(input: &[u8]) -> Result<Vec<u8>> {
    let mut pos = 0usize;
    let mut out = Vec::new();
    loop {
        let line_end = input[pos..]
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| VeyshError::network("malformed chunked transfer encoding"))?;
        let size_str = std::str::from_utf8(&input[pos..pos + line_end])
            .map_err(|_| VeyshError::network("invalid chunk size line"))?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|_| VeyshError::network(format!("invalid hex chunk size '{size_str}'")))?;
        pos += line_end + 2;
        if size == 0 {
            break;
        }
        if out.len() as u64 + size as u64 > MAX_DOWNLOAD_BYTES {
            return Err(VeyshError::security(
                "download exceeds maximum permitted size",
            ));
        }
        if pos + size + 2 > input.len() {
            return Err(VeyshError::network("truncated HTTP chunk"));
        }
        out.extend_from_slice(&input[pos..pos + size]);
        pos += size + 2;
    }
    Ok(out)
}

fn download_via_curl(url: &str, dest: &Path) -> Result<u64> {
    let curl_name = if cfg!(windows) { "curl.exe" } else { "curl" };
    let curl = executable_on_path(curl_name).ok_or_else(|| {
        VeyshError::network("HTTPS downloads require 'curl' on PATH (pure-std build omits TLS)")
            .with_hint("install curl or use an HTTP endpoint for direct native download")
    })?;
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = DL_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".veysh-dl-{}-{nanos}-{seq}", std::process::id()));

    let output = Command::new(curl)
        .args([
            "--fail",
            "--location",
            "--max-redirs",
            "5",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--tlsv1.2",
            "--output",
        ])
        .arg(&tmp)
        .args(["--", url])
        .output()
        .map_err(|e| VeyshError::network(format!("failed to invoke curl: {e}")))?;

    if !output.status.success() {
        let _ = fs::remove_file(&tmp);
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(VeyshError::network(format!(
            "HTTPS download failed ({}): {stderr}",
            output.status
        )));
    }
    let bytes = fs::metadata(&tmp)?.len();
    if bytes > MAX_DOWNLOAD_BYTES {
        let _ = fs::remove_file(&tmp);
        return Err(VeyshError::security(
            "download exceeds maximum permitted size",
        ));
    }
    let res = match fs::hard_link(&tmp, dest) {
        Ok(()) => fs::remove_file(&tmp).map_err(|e| VeyshError::io(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(VeyshError::security(format!(
                "refusing to overwrite existing destination: {}",
                dest.display()
            )))
        }
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::Unsupported
            ) =>
        {
            let mut src_f = fs::File::open(&tmp)?;
            let mut dst_f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dest)
                .map_err(|oe| {
                    if oe.kind() == std::io::ErrorKind::AlreadyExists {
                        VeyshError::security(format!(
                            "refusing to overwrite existing destination: {}",
                            dest.display()
                        ))
                    } else {
                        VeyshError::io(oe.to_string())
                    }
                })?;
            if let Err(ce) = std::io::copy(&mut src_f, &mut dst_f).and_then(|_| dst_f.sync_all()) {
                drop(dst_f);
                let _ = fs::remove_file(dest);
                return Err(VeyshError::io(ce.to_string()));
            }
            let _ = fs::remove_file(&tmp);
            Ok(())
        }
        Err(e) => Err(VeyshError::io(e.to_string())),
    };
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res?;
    Ok(bytes)
}
