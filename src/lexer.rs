use crate::error::{Result, VeyshError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub col: usize,
    pub offset: usize,
    pub len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    /// Unquoted word (identifier, number, path, flag, URL, etc.).
    Word(String),
    /// Single-quoted literal string (no interpolation, literal backslashes, doubled `''` escape).
    SingleQuoted(String),
    /// Double-quoted string (literal backslashes, doubled `""` escape, may contain `$var`/`${var}`).
    DoubleQuoted(String),
    /// Explicit variable reference `$name` or `${name}`.
    VarRef(String),
    /// Integer literal token (only emitted when pure ASCII digits? Wait: stored as Word/Int).
    Newline,
    Semi,
    Pipe,
    AndAnd,
    OrOr,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    EqEq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    Eof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    /// Raw source text for highlighting and diagnostics.
    pub raw: String,
    /// True if there was no whitespace between the previous token and this one.
    pub glued: bool,
}

/// Legacy v0.1 word splitter preserved for compatibility and simple tokenization.
/// Quotes group words; a backslash is literal (including Windows paths).
/// Double the matching quote inside a quoted word to include it.
pub fn words(line: &str) -> Result<Vec<String>> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == q {
                if chars.peek() == Some(&q) {
                    chars.next();
                    word.push(c);
                } else {
                    quote = None;
                }
            } else {
                word.push(c);
            }
        } else if c == '#' && !started {
            break;
        } else if c == '"' || c == '\'' {
            quote = Some(c);
            started = true;
        } else if c.is_whitespace() {
            if started {
                tokens.push(std::mem::take(&mut word));
                started = false;
            }
        } else {
            word.push(c);
            started = true;
        }
    }
    if quote.is_some() {
        return Err(VeyshError::syntax("unclosed quote").with_hint("close the quote with \" or '"));
    }
    if started {
        tokens.push(word);
    }
    Ok(tokens)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StrPart {
    Literal(String),
    Var(String),
}

/// Splits a double-quoted string into literal segments and `$var`/`${var}` interpolations.
/// `$$` produces a literal `$`. Backslashes remain literal so Windows paths work naturally.
pub fn parse_interpolation(input: &str) -> Vec<StrPart> {
    let mut parts = Vec::new();
    let mut literal = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '$' {
            if i + 1 < chars.len() && chars[i + 1] == '$' {
                literal.push('$');
                i += 2;
                continue;
            }
            if i + 1 < chars.len() && chars[i + 1] == '{' {
                if let Some(rel_end) = chars[i + 2..].iter().position(|&c| c == '}') {
                    let name: String = chars[i + 2..i + 2 + rel_end].iter().collect();
                    if is_valid_ident(&name) {
                        if !literal.is_empty() {
                            parts.push(StrPart::Literal(std::mem::take(&mut literal)));
                        }
                        parts.push(StrPart::Var(name));
                        i += rel_end + 3;
                        continue;
                    }
                }
            } else if i + 1 < chars.len() && is_ident_start(chars[i + 1]) {
                let start = i + 1;
                let mut end = start;
                while end < chars.len() && is_ident_continue(chars[end]) {
                    end += 1;
                }
                let name: String = chars[start..end].iter().collect();
                if !literal.is_empty() {
                    parts.push(StrPart::Literal(std::mem::take(&mut literal)));
                }
                parts.push(StrPart::Var(name));
                i = end;
                continue;
            }
        }
        literal.push(chars[i]);
        i += 1;
    }

    if !literal.is_empty() || parts.is_empty() {
        parts.push(StrPart::Literal(literal));
    }
    parts
}

pub fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

pub fn is_ident_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

pub fn is_valid_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) if is_ident_start(first) => chars.all(is_ident_continue),
        _ => false,
    }
}

pub fn tokenize(source: &str) -> Result<Vec<Token>> {
    let mut tokens = Vec::new();
    let bytes = source.as_bytes();
    let mut idx = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut saw_space = true;

    let peek_char = |pos: usize| -> Option<char> { source[pos..].chars().next() };
    let advance = |pos: &mut usize, ln: &mut usize, cl: &mut usize| -> Option<char> {
        let ch = source[*pos..].chars().next()?;
        *pos += ch.len_utf8();
        if ch == '\n' {
            *ln += 1;
            *cl = 1;
        } else {
            *cl += 1;
        }
        Some(ch)
    };

    while idx < bytes.len() {
        let ch = match peek_char(idx) {
            Some(c) => c,
            None => break,
        };

        // Handle CRLF and LF newlines.
        if ch == '\r' {
            let start_line = line;
            let start_col = col;
            let start_off = idx;
            idx += 1;
            if idx < bytes.len() && bytes[idx] == b'\n' {
                idx += 1;
            }
            line += 1;
            col = 1;
            tokens.push(Token {
                kind: TokenKind::Newline,
                span: Span {
                    line: start_line,
                    col: start_col,
                    offset: start_off,
                    len: idx - start_off,
                },
                raw: "\n".into(),
                glued: false,
            });
            saw_space = true;
            continue;
        }
        if ch == '\n' {
            let span = Span {
                line,
                col,
                offset: idx,
                len: 1,
            };
            advance(&mut idx, &mut line, &mut col);
            tokens.push(Token {
                kind: TokenKind::Newline,
                span,
                raw: "\n".into(),
                glued: false,
            });
            saw_space = true;
            continue;
        }

        // Skip horizontal whitespace.
        if ch.is_whitespace() {
            advance(&mut idx, &mut line, &mut col);
            saw_space = true;
            continue;
        }

        // Comments begin with '#' at a word boundary outside quotes.
        if ch == '#' && saw_space {
            while let Some(c) = peek_char(idx) {
                if c == '\n' || c == '\r' {
                    break;
                }
                advance(&mut idx, &mut line, &mut col);
            }
            saw_space = true;
            continue;
        }

        let start_line = line;
        let start_col = col;
        let start_off = idx;
        let glued = !saw_space;

        // Quoted strings.
        if ch == '"' || ch == '\'' {
            let quote = ch;
            advance(&mut idx, &mut line, &mut col);
            let mut value = String::new();
            let mut closed = false;
            while let Some(c) = advance(&mut idx, &mut line, &mut col) {
                if c == quote {
                    if peek_char(idx) == Some(quote) {
                        advance(&mut idx, &mut line, &mut col);
                        value.push(quote);
                    } else {
                        closed = true;
                        break;
                    }
                } else {
                    value.push(c);
                }
            }
            if !closed {
                return Err(VeyshError::syntax(format!("unclosed {quote} quote"))
                    .at(start_line, start_col)
                    .with_hint(format!("add a closing {quote} before the end of the line")));
            }
            let raw = source[start_off..idx].to_string();
            let kind = if quote == '\'' {
                TokenKind::SingleQuoted(value)
            } else {
                TokenKind::DoubleQuoted(value)
            };
            tokens.push(Token {
                kind,
                span: Span {
                    line: start_line,
                    col: start_col,
                    offset: start_off,
                    len: idx - start_off,
                },
                raw,
                glued,
            });
            saw_space = false;
            continue;
        }

        // Explicit variable references: $name or ${name}.
        if ch == '$' {
            let rest = &source[idx + 1..];
            if let Some(after_brace) = rest.strip_prefix('{') {
                if let Some(end_brace) = after_brace.find('}') {
                    let name = &after_brace[..end_brace];
                    if is_valid_ident(name) {
                        let total = 2 + end_brace + 1;
                        let name_owned = name.to_string();
                        for _ in source[idx..idx + total].chars() {
                            advance(&mut idx, &mut line, &mut col);
                        }
                        let raw = source[start_off..idx].to_string();
                        tokens.push(Token {
                            kind: TokenKind::VarRef(name_owned),
                            span: Span {
                                line: start_line,
                                col: start_col,
                                offset: start_off,
                                len: idx - start_off,
                            },
                            raw,
                            glued,
                        });
                        saw_space = false;
                        continue;
                    }
                }
                return Err(
                    VeyshError::syntax("invalid variable interpolation '${...}'")
                        .at(start_line, start_col)
                        .with_hint("use ${name} with letters, digits, or underscores"),
                );
            } else if let Some(next_c) = rest.chars().next() {
                if is_ident_start(next_c) {
                    advance(&mut idx, &mut line, &mut col); // '$'
                    let mut name = String::new();
                    while let Some(c) = peek_char(idx) {
                        if is_ident_continue(c) {
                            name.push(c);
                            advance(&mut idx, &mut line, &mut col);
                        } else {
                            break;
                        }
                    }
                    let raw = source[start_off..idx].to_string();
                    tokens.push(Token {
                        kind: TokenKind::VarRef(name),
                        span: Span {
                            line: start_line,
                            col: start_col,
                            offset: start_off,
                            len: idx - start_off,
                        },
                        raw,
                        glued,
                    });
                    saw_space = false;
                    continue;
                }
            }
        }

        // URL literal (unquoted http:// or https:// or ftp:// etc.) stays intact until whitespace/pipe/semi.
        if source[idx..].starts_with("http://") || source[idx..].starts_with("https://") {
            let mut url = String::new();
            while let Some(c) = peek_char(idx) {
                if c.is_whitespace() || matches!(c, ';' | '|' | '"' | '\'') {
                    break;
                }
                url.push(c);
                advance(&mut idx, &mut line, &mut col);
            }
            tokens.push(Token {
                kind: TokenKind::Word(url.clone()),
                span: Span {
                    line: start_line,
                    col: start_col,
                    offset: start_off,
                    len: idx - start_off,
                },
                raw: url,
                glued,
            });
            saw_space = false;
            continue;
        }

        // Two-character operators.
        let two_char = if source[idx..].len() >= 2 {
            let mut chars = source[idx..].chars();
            match (chars.next(), chars.next()) {
                (Some('='), Some('=')) => Some(TokenKind::EqEq),
                (Some('!'), Some('=')) => Some(TokenKind::NotEq),
                (Some('<'), Some('=')) => Some(TokenKind::LtEq),
                (Some('>'), Some('=')) => Some(TokenKind::GtEq),
                (Some('&'), Some('&')) => Some(TokenKind::AndAnd),
                (Some('|'), Some('|')) => Some(TokenKind::OrOr),
                _ => None,
            }
        } else {
            None
        };
        if let Some(kind) = two_char {
            advance(&mut idx, &mut line, &mut col);
            advance(&mut idx, &mut line, &mut col);
            let raw = source[start_off..idx].to_string();
            tokens.push(Token {
                kind,
                span: Span {
                    line: start_line,
                    col: start_col,
                    offset: start_off,
                    len: idx - start_off,
                },
                raw,
                glued,
            });
            saw_space = true;
            continue;
        }

        // Single-character delimiters/operators.
        let single = match ch {
            ';' => Some(TokenKind::Semi),
            '|' => Some(TokenKind::Pipe),
            '(' => Some(TokenKind::LParen),
            ')' => Some(TokenKind::RParen),
            '[' => Some(TokenKind::LBracket),
            ']' => Some(TokenKind::RBracket),
            ',' => Some(TokenKind::Comma),
            '+' => Some(TokenKind::Plus),
            '*' => Some(TokenKind::Star),
            '%' => Some(TokenKind::Percent),
            '<' => Some(TokenKind::Lt),
            '>' => Some(TokenKind::Gt),
            _ => None,
        };
        if let Some(kind) = single {
            advance(&mut idx, &mut line, &mut col);
            let raw = source[start_off..idx].to_string();
            tokens.push(Token {
                kind,
                span: Span {
                    line: start_line,
                    col: start_col,
                    offset: start_off,
                    len: idx - start_off,
                },
                raw,
                glued,
            });
            saw_space = true;
            continue;
        }

        // Standalone '-' or '/' is treated as arithmetic operator; otherwise part of a path/flag/word.
        if ch == '-' || ch == '/' {
            let next_c = source[idx + ch.len_utf8()..].chars().next();
            let standalone = match next_c {
                None => true,
                Some(nc) => {
                    nc.is_whitespace() || matches!(nc, ';' | '|' | ')' | ']' | ',' | '(' | '[')
                }
            };
            if saw_space && standalone {
                advance(&mut idx, &mut line, &mut col);
                let kind = if ch == '-' {
                    TokenKind::Minus
                } else {
                    TokenKind::Slash
                };
                let raw = ch.to_string();
                tokens.push(Token {
                    kind,
                    span: Span {
                        line: start_line,
                        col: start_col,
                        offset: start_off,
                        len: 1,
                    },
                    raw,
                    glued,
                });
                saw_space = true;
                continue;
            }
        }

        // Regular bareword (identifiers, integers, paths, flags, Windows paths, Unicode names).
        let mut word = String::new();
        while let Some(c) = peek_char(idx) {
            if c.is_whitespace()
                || matches!(
                    c,
                    ';' | '|'
                        | '('
                        | ')'
                        | '['
                        | ']'
                        | ','
                        | '+'
                        | '*'
                        | '%'
                        | '<'
                        | '>'
                        | '"'
                        | '\''
                )
            {
                break;
            }
            if source[idx..].starts_with("==")
                || source[idx..].starts_with("!=")
                || source[idx..].starts_with("<=")
                || source[idx..].starts_with(">=")
                || source[idx..].starts_with("&&")
                || source[idx..].starts_with("||")
            {
                break;
            }
            if c == '$' && !word.is_empty() {
                break;
            }
            word.push(c);
            advance(&mut idx, &mut line, &mut col);
        }
        if !word.is_empty() {
            tokens.push(Token {
                kind: TokenKind::Word(word.clone()),
                span: Span {
                    line: start_line,
                    col: start_col,
                    offset: start_off,
                    len: idx - start_off,
                },
                raw: word,
                glued,
            });
            saw_space = false;
        }
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span {
            line,
            col,
            offset: idx,
            len: 0,
        },
        raw: String::new(),
        glued: false,
    });
    Ok(tokens)
}
