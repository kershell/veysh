//! Strict, zero-dependency, `#![forbid(unsafe_code)]` TOML subset parser for `veysh.toml`.
//! Supports tables, dotted keys, inline tables, arrays (including multi-line), basic and
//! literal strings, integers, booleans, and `#` comments, with strict resource limits.

use crate::error::{Result, VeyshError};
use std::collections::BTreeMap;

pub const MAX_TOML_BYTES: usize = 256 * 1024;
pub const MAX_TOML_TABLES: usize = 128;
pub const MAX_TOML_KEYS: usize = 512;
pub const MAX_TOML_ARRAY_LEN: usize = 256;
pub const MAX_TOML_STRING_LEN: usize = 16_384;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TomlValue {
    Str(String),
    Int(i64),
    Bool(bool),
    Array(Vec<TomlValue>),
    Table(BTreeMap<String, TomlValue>),
}

impl TomlValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[TomlValue]> {
        match self {
            Self::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    pub fn as_table(&self) -> Option<&BTreeMap<String, TomlValue>> {
        match self {
            Self::Table(t) => Some(t),
            _ => None,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Str(_) => "string",
            Self::Int(_) => "integer",
            Self::Bool(_) => "boolean",
            Self::Array(_) => "array",
            Self::Table(_) => "table",
        }
    }
}

pub fn parse_toml(input: &str) -> Result<BTreeMap<String, TomlValue>> {
    if input.len() > MAX_TOML_BYTES {
        return Err(VeyshError::security(format!(
            "manifest exceeds maximum permitted size ({} bytes > {MAX_TOML_BYTES} bytes)",
            input.len()
        )));
    }
    let mut parser = TomlParser {
        src: input,
        pos: 0,
        line: 1,
        col: 1,
        root: BTreeMap::new(),
        current_path: Vec::new(),
        defined_tables: Vec::new(),
        key_count: 0,
        table_count: 0,
    };
    parser.parse_document()?;
    Ok(parser.root)
}

struct TomlParser<'a> {
    src: &'a str,
    pos: usize,
    line: usize,
    col: usize,
    root: BTreeMap<String, TomlValue>,
    current_path: Vec<String>,
    defined_tables: Vec<Vec<String>>,
    key_count: usize,
    table_count: usize,
}

impl<'a> TomlParser<'a> {
    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn err(&self, msg: impl Into<String>) -> VeyshError {
        VeyshError::syntax(msg).at(self.line, self.col)
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\t' {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn skip_comment_and_eol(&mut self) -> Result<()> {
        self.skip_ws();
        if self.peek() == Some('#') {
            while let Some(c) = self.advance() {
                if c == '\n' {
                    return Ok(());
                }
            }
            return Ok(());
        }
        match self.peek() {
            None => Ok(()),
            Some('\n') => {
                self.advance();
                Ok(())
            }
            Some('\r') => {
                self.advance();
                if self.peek() == Some('\n') {
                    self.advance();
                }
                Ok(())
            }
            Some(other) => Err(self.err(format!("unexpected character '{other}' at end of line"))),
        }
    }

    fn skip_ws_and_newlines(&mut self) {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r' | '\n') => {
                    self.advance();
                }
                Some('#') => {
                    while let Some(c) = self.advance() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
                _ => break,
            }
        }
    }

    fn parse_document(&mut self) -> Result<()> {
        loop {
            self.skip_ws_and_newlines();
            let Some(ch) = self.peek() else {
                break;
            };
            if ch == '[' {
                self.parse_table_header()?;
            } else {
                let key_path = self.parse_key_path()?;
                self.skip_ws();
                if self.advance() != Some('=') {
                    return Err(self.err("expected '=' after key"));
                }
                self.skip_ws();
                let value = self.parse_value(0)?;
                self.skip_comment_and_eol()?;
                let mut full_path = self.current_path.clone();
                full_path.extend(key_path);
                self.insert_value(&full_path, value)?;
            }
        }
        Ok(())
    }

    fn parse_table_header(&mut self) -> Result<()> {
        self.advance(); // '['
        if self.peek() == Some('[') {
            return Err(self.err("array-of-tables syntax '[[...]]' is not supported in veysh.toml"));
        }
        let path = self.parse_key_path()?;
        self.skip_ws();
        if self.advance() != Some(']') {
            return Err(self.err("expected ']' to close table header"));
        }
        self.skip_comment_and_eol()?;
        if self.defined_tables.contains(&path) {
            return Err(self.err(format!("duplicate table '[{}]'", path.join("."))));
        }
        self.table_count += 1;
        if self.table_count > MAX_TOML_TABLES {
            return Err(VeyshError::security(format!(
                "manifest exceeds maximum table limit ({MAX_TOML_TABLES})"
            )));
        }
        self.ensure_table(&path)?;
        self.defined_tables.push(path.clone());
        self.current_path = path;
        Ok(())
    }

    fn parse_key_path(&mut self) -> Result<Vec<String>> {
        let mut path = Vec::new();
        loop {
            self.skip_ws();
            let key = self.parse_key_segment()?;
            path.push(key);
            self.skip_ws();
            if self.peek() == Some('.') {
                self.advance();
            } else {
                break;
            }
        }
        if path.is_empty() {
            return Err(self.err("expected key name"));
        }
        Ok(path)
    }

    fn parse_key_segment(&mut self) -> Result<String> {
        match self.peek() {
            Some('"') => self.parse_basic_string(),
            Some('\'') => self.parse_literal_string(),
            Some(_) => {
                let mut key = String::new();
                while let Some(c) = self.peek() {
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        key.push(c);
                        self.advance();
                    } else {
                        break;
                    }
                }
                if key.is_empty() {
                    return Err(self.err("invalid or empty key"));
                }
                Ok(key)
            }
            None => Err(self.err("unexpected end of manifest while reading key")),
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<TomlValue> {
        if depth > 8 {
            return Err(VeyshError::security("manifest nesting depth exceeds limit"));
        }
        match self.peek() {
            Some('"') => Ok(TomlValue::Str(self.parse_basic_string()?)),
            Some('\'') => Ok(TomlValue::Str(self.parse_literal_string()?)),
            Some('[') => self.parse_array(depth + 1),
            Some('{') => self.parse_inline_table(depth + 1),
            Some('t') | Some('f') => self.parse_bool(),
            Some(c) if c.is_ascii_digit() || c == '-' || c == '+' => self.parse_int(),
            Some(other) => Err(self.err(format!("unexpected value starting with '{other}'"))),
            None => Err(self.err("expected value, found end of manifest")),
        }
    }

    fn parse_basic_string(&mut self) -> Result<String> {
        let start_line = self.line;
        let start_col = self.col;
        self.advance(); // '"'
        let mut out = String::new();
        while let Some(c) = self.advance() {
            if c == '"' {
                return Ok(out);
            }
            if c == '\n' || c == '\r' {
                return Err(VeyshError::syntax("unclosed basic string")
                    .at(start_line, start_col)
                    .with_hint("close the string with '\"' on the same line"));
            }
            if c == '\\' {
                let esc = self
                    .advance()
                    .ok_or_else(|| VeyshError::syntax("truncated escape sequence"))?;
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000C}'),
                    'u' => {
                        let ch = self.parse_unicode_escape(4)?;
                        out.push(ch);
                    }
                    'U' => {
                        let ch = self.parse_unicode_escape(8)?;
                        out.push(ch);
                    }
                    other => {
                        return Err(self
                            .err(format!("invalid escape sequence '\\{other}'"))
                            .with_hint("use single quotes '...' for literal Windows paths"));
                    }
                }
            } else if c.is_control() && c != '\t' {
                return Err(self.err("control character inside string literal"));
            } else {
                out.push(c);
            }
            if out.len() > MAX_TOML_STRING_LEN {
                return Err(VeyshError::security(format!(
                    "string exceeds maximum length ({MAX_TOML_STRING_LEN} bytes)"
                )));
            }
        }
        Err(VeyshError::syntax("unclosed basic string").at(start_line, start_col))
    }

    fn parse_unicode_escape(&mut self, digits: usize) -> Result<char> {
        let mut hex = String::with_capacity(digits);
        for _ in 0..digits {
            let c = self
                .advance()
                .ok_or_else(|| self.err("truncated unicode escape"))?;
            hex.push(c);
        }
        let code = u32::from_str_radix(&hex, 16)
            .map_err(|_| self.err(format!("invalid unicode escape '\\u{hex}'")))?;
        char::from_u32(code).ok_or_else(|| self.err(format!("invalid unicode scalar U+{code:X}")))
    }

    fn parse_literal_string(&mut self) -> Result<String> {
        let start_line = self.line;
        let start_col = self.col;
        self.advance(); // '\''
        let mut out = String::new();
        while let Some(c) = self.advance() {
            if c == '\'' {
                return Ok(out);
            }
            if c == '\n' || c == '\r' {
                return Err(VeyshError::syntax("unclosed literal string").at(start_line, start_col));
            }
            if c.is_control() && c != '\t' {
                return Err(self.err("control character inside literal string"));
            }
            out.push(c);
            if out.len() > MAX_TOML_STRING_LEN {
                return Err(VeyshError::security(format!(
                    "string exceeds maximum length ({MAX_TOML_STRING_LEN} bytes)"
                )));
            }
        }
        Err(VeyshError::syntax("unclosed literal string").at(start_line, start_col))
    }

    fn parse_array(&mut self, depth: usize) -> Result<TomlValue> {
        let start_line = self.line;
        let start_col = self.col;
        self.advance(); // '['
        let mut items = Vec::new();
        loop {
            self.skip_ws_and_newlines();
            if self.peek() == Some(']') {
                self.advance();
                return Ok(TomlValue::Array(items));
            }
            if self.peek().is_none() {
                return Err(VeyshError::syntax("unclosed array").at(start_line, start_col));
            }
            if items.len() >= MAX_TOML_ARRAY_LEN {
                return Err(VeyshError::security(format!(
                    "array exceeds maximum length ({MAX_TOML_ARRAY_LEN})"
                )));
            }
            items.push(self.parse_value(depth)?);
            self.skip_ws_and_newlines();
            match self.peek() {
                Some(',') => {
                    self.advance();
                }
                Some(']') => {
                    self.advance();
                    return Ok(TomlValue::Array(items));
                }
                Some(other) => {
                    return Err(self.err(format!("expected ',' or ']' in array, found '{other}'")));
                }
                None => {
                    return Err(VeyshError::syntax("unclosed array").at(start_line, start_col));
                }
            }
        }
    }

    fn parse_inline_table(&mut self, depth: usize) -> Result<TomlValue> {
        let start_line = self.line;
        let start_col = self.col;
        self.advance(); // '{'
        let mut table = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.advance();
            return Ok(TomlValue::Table(table));
        }
        loop {
            self.skip_ws();
            let key_path = self.parse_key_path()?;
            self.skip_ws();
            if self.advance() != Some('=') {
                return Err(self.err("expected '=' in inline table"));
            }
            self.skip_ws();
            let val = self.parse_value(depth)?;
            self.key_count += 1;
            if self.key_count > MAX_TOML_KEYS {
                return Err(VeyshError::security(format!(
                    "manifest exceeds maximum key limit ({MAX_TOML_KEYS})"
                )));
            }
            insert_into_map(&mut table, &key_path, val, self.line, self.col)?;
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.advance();
                }
                Some('}') => {
                    self.advance();
                    return Ok(TomlValue::Table(table));
                }
                Some(other) => {
                    return Err(self.err(format!(
                        "expected ',' or '}}' in inline table, found '{other}'"
                    )));
                }
                None => {
                    return Err(
                        VeyshError::syntax("unclosed inline table").at(start_line, start_col)
                    );
                }
            }
        }
    }

    fn parse_bool(&mut self) -> Result<TomlValue> {
        let rest = &self.src[self.pos..];
        if rest.starts_with("true") {
            for _ in 0..4 {
                self.advance();
            }
            Ok(TomlValue::Bool(true))
        } else if rest.starts_with("false") {
            for _ in 0..5 {
                self.advance();
            }
            Ok(TomlValue::Bool(false))
        } else {
            Err(self.err("invalid boolean literal (expected 'true' or 'false')"))
        }
    }

    fn parse_int(&mut self) -> Result<TomlValue> {
        let mut raw = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '_' || (raw.is_empty() && (c == '-' || c == '+')) {
                if c != '_' {
                    raw.push(c);
                }
                self.advance();
            } else {
                break;
            }
        }
        let n = raw
            .parse::<i64>()
            .map_err(|_| self.err(format!("invalid integer '{raw}'")))?;
        Ok(TomlValue::Int(n))
    }

    fn ensure_table(&mut self, path: &[String]) -> Result<()> {
        let line = self.line;
        let col = self.col;
        let mut cur = &mut self.root;
        for seg in path {
            let entry = cur
                .entry(seg.clone())
                .or_insert_with(|| TomlValue::Table(BTreeMap::new()));
            cur = match entry {
                TomlValue::Table(m) => m,
                other => {
                    return Err(VeyshError::syntax(format!(
                        "cannot define table '[{}]': '{seg}' is already a {}",
                        path.join("."),
                        other.type_name()
                    ))
                    .at(line, col));
                }
            };
        }
        Ok(())
    }

    fn insert_value(&mut self, full_path: &[String], value: TomlValue) -> Result<()> {
        self.key_count += 1;
        if self.key_count > MAX_TOML_KEYS {
            return Err(VeyshError::security(format!(
                "manifest exceeds maximum key limit ({MAX_TOML_KEYS})"
            )));
        }
        insert_into_map(&mut self.root, full_path, value, self.line, self.col)
    }
}

fn insert_into_map(
    root: &mut BTreeMap<String, TomlValue>,
    path: &[String],
    value: TomlValue,
    line: usize,
    col: usize,
) -> Result<()> {
    let mut cur = root;
    for seg in &path[..path.len() - 1] {
        let entry = cur
            .entry(seg.clone())
            .or_insert_with(|| TomlValue::Table(BTreeMap::new()));
        cur = match entry {
            TomlValue::Table(m) => m,
            other => {
                return Err(VeyshError::syntax(format!(
                    "key conflict at '{}': already defined as {}",
                    path.join("."),
                    other.type_name()
                ))
                .at(line, col));
            }
        };
    }
    let last = &path[path.len() - 1];
    if cur.contains_key(last) {
        return Err(
            VeyshError::syntax(format!("duplicate key '{}'", path.join("."))).at(line, col),
        );
    }
    cur.insert(last.clone(), value);
    Ok(())
}

/// Escapes a string safely as a TOML basic string literal.
pub fn escape_toml_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
