use crate::ast::{
    Arg, BannerAction, BinOp, Cmd, CountMode, Expr, FilterMode, PathOp, PkgOp, Program, Stmt,
    StmtKind, UnOp,
};
use crate::error::{format_did_you_mean, Result, VeyshError};
use crate::lexer::{is_valid_ident, parse_interpolation, tokenize, Token, TokenKind};

pub const KNOWN_COMMANDS: &[&str] = &[
    "say",
    "echo",
    "print",
    "set",
    "append",
    "if",
    "for",
    "while",
    "fn",
    "function",
    "return",
    "break",
    "continue",
    "call",
    "load",
    "source",
    "show",
    "list",
    "enter",
    "cd",
    "pwd",
    "ls",
    "mkdir",
    "create",
    "touch",
    "write",
    "read",
    "cat",
    "copy",
    "cp",
    "move",
    "mv",
    "rename",
    "remove",
    "rm",
    "find",
    "search",
    "grep",
    "replace",
    "compress",
    "extract",
    "download",
    "disk",
    "du",
    "memory",
    "free",
    "ps",
    "env",
    "unset",
    "path",
    "which",
    "install",
    "uninstall",
    "update",
    "version",
    "package",
    "history",
    "vars",
    "functions",
    "where",
    "filter",
    "sort",
    "reverse",
    "unique",
    "uniq",
    "count",
    "wc",
    "head",
    "tail",
    "upper",
    "lower",
    "trim",
    "run",
    "init",
    "doctor",
    "setup",
    "trust",
    "untrust",
    "tasks",
    "task",
    "check",
    "hash",
    "banner",
    "welcome",
    "help",
    "exit",
    "quit",
];

const RESERVED_VARS: &[&str] = &[
    "if", "else", "elif", "end", "for", "while", "fn", "function", "return", "break", "continue",
    "true", "false", "yes", "no", "null", "none", "and", "or", "not",
];

const MAX_PARSE_DEPTH: usize = 64;

pub fn parse_program(source: &str) -> Result<Program> {
    let tokens = tokenize(source)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        depth: 0,
    };
    let statements = parser.parse_block(BlockEnd::Eof)?;
    Ok(Program { statements })
}

/// Counts net unclosed block depth (`if`, `for`, `while`, `fn` minus `end`) for REPL multi-line input.
pub fn block_depth(source: &str) -> isize {
    let Ok(tokens) = tokenize(source) else {
        return 0;
    };
    let mut depth = 0isize;
    let mut at_stmt_start = true;
    for tok in &tokens {
        match &tok.kind {
            TokenKind::Newline | TokenKind::Semi => {
                at_stmt_start = true;
            }
            TokenKind::Word(w) if at_stmt_start => {
                match w.as_str() {
                    "if" | "for" | "while" | "fn" | "function" => depth += 1,
                    "end" => depth -= 1,
                    _ => {}
                }
                at_stmt_start = false;
            }
            TokenKind::Eof => break,
            _ => {
                at_stmt_start = false;
            }
        }
    }
    depth.max(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockEnd {
    Eof,
    IfBranch(usize, usize),
    Block(&'static str, usize, usize),
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn enter_depth(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > MAX_PARSE_DEPTH {
            return Err(VeyshError::security(format!(
                "syntax nesting depth exceeds maximum limit ({MAX_PARSE_DEPTH})"
            ))
            .at(self.peek().span.line, self.peek().span.col));
        }
        Ok(())
    }

    fn leave_depth(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }
    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("eof token present"))
    }

    fn peek_at(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.pos + offset)
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn is_eof(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
    }

    fn is_stmt_end(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Newline | TokenKind::Semi | TokenKind::Eof
        )
    }

    fn is_segment_end(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Newline | TokenKind::Semi | TokenKind::Pipe | TokenKind::Eof
        )
    }

    fn skip_separators(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline | TokenKind::Semi) {
            self.advance();
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn peek_word(&self) -> Option<&str> {
        match &self.peek().kind {
            TokenKind::Word(w) => Some(w.as_str()),
            _ => None,
        }
    }

    fn peek_word_at(&self, offset: usize) -> Option<&str> {
        match &self.peek_at(offset)?.kind {
            TokenKind::Word(w) => Some(w.as_str()),
            _ => None,
        }
    }

    fn match_word(&mut self, expected: &str) -> bool {
        if self.peek_word() == Some(expected) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect_word(&mut self, expected: &str) -> Result<Token> {
        if self.peek_word() == Some(expected) {
            Ok(self.advance())
        } else {
            let tok = self.peek();
            Err(VeyshError::syntax(format!(
                "expected '{expected}', found {}",
                describe_tok(tok)
            ))
            .at(tok.span.line, tok.span.col))
        }
    }

    fn expect_kind(
        &mut self,
        check: impl FnOnce(&TokenKind) -> bool,
        expected: &str,
    ) -> Result<Token> {
        if check(&self.peek().kind) {
            Ok(self.advance())
        } else {
            let tok = self.peek();
            Err(
                VeyshError::syntax(format!("expected {expected}, found {}", describe_tok(tok)))
                    .at(tok.span.line, tok.span.col),
            )
        }
    }

    fn expect_stmt_end(&mut self, context: &str) -> Result<()> {
        if self.is_stmt_end() {
            Ok(())
        } else {
            let tok = self.peek();
            Err(
                VeyshError::syntax(format!("unexpected {} after {context}", describe_tok(tok)))
                    .at(tok.span.line, tok.span.col)
                    .with_hint(
                        "check the number of arguments or wrap paths containing spaces in quotes",
                    ),
            )
        }
    }

    fn expect_segment_end(&mut self, context: &str) -> Result<()> {
        if self.is_segment_end() {
            Ok(())
        } else {
            let tok = self.peek();
            Err(
                VeyshError::syntax(format!("unexpected {} after {context}", describe_tok(tok)))
                    .at(tok.span.line, tok.span.col)
                    .with_hint("check command arguments or quote text containing spaces"),
            )
        }
    }

    fn syntax_err(&self, msg: impl Into<String>) -> VeyshError {
        let tok = self.peek();
        VeyshError::syntax(msg).at(tok.span.line, tok.span.col)
    }

    fn parse_block(&mut self, end: BlockEnd) -> Result<Vec<Stmt>> {
        self.enter_depth()?;
        let res = self.parse_block_inner(end);
        self.leave_depth();
        res
    }

    fn parse_block_inner(&mut self, end: BlockEnd) -> Result<Vec<Stmt>> {
        let mut stmts = Vec::new();
        loop {
            self.skip_separators();
            if self.is_eof() {
                return Err(match end {
                    BlockEnd::Eof => break,
                    BlockEnd::IfBranch(ol, oc) => {
                        VeyshError::syntax(format!("unclosed 'if' block opened at line {ol}"))
                            .at(ol, oc)
                            .with_hint("add 'end' to close the 'if' block")
                    }
                    BlockEnd::Block(kind, ol, oc) => {
                        VeyshError::syntax(format!("unclosed '{kind}' block opened at line {ol}"))
                            .at(ol, oc)
                            .with_hint(format!("add 'end' to close the '{kind}' block"))
                    }
                });
            }
            if let Some(w) = self.peek_word() {
                match w {
                    "end" => match end {
                        BlockEnd::Eof => {
                            return Err(self.syntax_err(
                                "unexpected 'end' without matching if, for, while, or fn",
                            ));
                        }
                        BlockEnd::IfBranch(..) | BlockEnd::Block(..) => break,
                    },
                    "else" | "elif" => match end {
                        BlockEnd::IfBranch(..) => break,
                        BlockEnd::Eof | BlockEnd::Block(..) => {
                            return Err(self
                                .syntax_err(format!("unexpected '{w}' outside an 'if' block"))
                                .with_hint("'else' and 'elif' may only follow an 'if' condition"));
                        }
                    },
                    _ => {}
                }
            }
            let stmt = self.parse_statement()?;
            if !matches!(stmt.kind, StmtKind::Empty) {
                stmts.push(stmt);
            }
        }
        Ok(stmts)
    }

    fn parse_statement(&mut self) -> Result<Stmt> {
        let tok = self.peek().clone();
        let line = tok.span.line;
        let col = tok.span.col;

        let kind = match self.peek_word() {
            Some("if") => self.parse_if(line, col)?,
            Some("for") => self.parse_for(line, col)?,
            Some("while") => self.parse_while(line, col)?,
            Some("fn") | Some("function") => self.parse_fn(line, col)?,
            Some("set") => self.parse_set()?,
            Some("append") => self.parse_append()?,
            Some("return") => self.parse_return()?,
            Some("break") => {
                self.advance();
                self.expect_stmt_end("'break'")?;
                StmtKind::Break
            }
            Some("continue") => {
                self.advance();
                self.expect_stmt_end("'continue'")?;
                StmtKind::Continue
            }
            _ => {
                let first = self.parse_simple_stmt()?;
                if matches!(self.peek().kind, TokenKind::Pipe) {
                    let mut stages = vec![first];
                    while matches!(self.peek().kind, TokenKind::Pipe) {
                        self.advance();
                        let next = self.parse_simple_stmt()?;
                        stages.push(next);
                    }
                    self.expect_stmt_end("pipeline")?;
                    StmtKind::Pipeline(stages)
                } else {
                    self.expect_stmt_end("command")?;
                    first.kind
                }
            }
        };

        Ok(Stmt { kind, line, col })
    }

    fn parse_if(&mut self, open_line: usize, open_col: usize) -> Result<StmtKind> {
        self.advance(); // 'if'
        let condition = self.parse_expr()?;
        if !self.is_stmt_end() {
            return Err(self
                .syntax_err(format!(
                    "unexpected {} in 'if' condition",
                    describe_tok(self.peek())
                ))
                .with_hint("put the body of the 'if' block on the next line or after ';'"));
        }
        let then_body = self.parse_block(BlockEnd::IfBranch(open_line, open_col))?;
        let mut else_ifs = Vec::new();
        let mut else_body = Vec::new();

        loop {
            if self.is_eof() {
                return Err(VeyshError::syntax(format!(
                    "unclosed 'if' block opened at line {open_line}"
                ))
                .at(open_line, open_col)
                .with_hint("add 'end' to close the 'if' block"));
            }
            if self.match_word("elif") {
                let cond = self.parse_expr()?;
                self.expect_stmt_end("'elif' condition")?;
                let body = self.parse_block(BlockEnd::IfBranch(open_line, open_col))?;
                else_ifs.push((cond, body));
            } else if self.match_word("else") {
                if self.match_word("if") {
                    let cond = self.parse_expr()?;
                    self.expect_stmt_end("'else if' condition")?;
                    let body = self.parse_block(BlockEnd::IfBranch(open_line, open_col))?;
                    else_ifs.push((cond, body));
                } else {
                    self.expect_stmt_end("'else'")?;
                    else_body = self.parse_block(BlockEnd::Block("if", open_line, open_col))?;
                    self.expect_word("end").map_err(|_| {
                        VeyshError::syntax(format!(
                            "unclosed 'if' block opened at line {open_line}"
                        ))
                        .at(open_line, open_col)
                        .with_hint("add 'end' to close the 'if' block")
                    })?;
                    break;
                }
            } else if self.match_word("end") {
                break;
            } else {
                return Err(self.syntax_err("expected 'else', 'elif', or 'end'"));
            }
        }
        self.expect_stmt_end("'end'")?;
        Ok(StmtKind::If {
            condition,
            then_body,
            else_ifs,
            else_body,
        })
    }

    fn parse_for(&mut self, open_line: usize, open_col: usize) -> Result<StmtKind> {
        self.advance(); // 'for'
        let var = self.parse_ident_name("loop variable")?;
        self.expect_word("in")?;
        let iterable = self.parse_for_iterable()?;
        self.expect_stmt_end("'for' header")?;
        let body = self.parse_block(BlockEnd::Block("for", open_line, open_col))?;
        self.expect_word("end")?;
        self.expect_stmt_end("'end'")?;
        Ok(StmtKind::ForIn {
            var,
            iterable,
            body,
        })
    }

    fn parse_for_iterable(&mut self) -> Result<Expr> {
        if self.match_word("range") {
            let start = self.parse_additive()?;
            self.expect_word("to")?;
            let end = self.parse_additive()?;
            return Ok(Expr::Range {
                start: Box::new(start),
                end: Box::new(end),
            });
        }
        let expr = self.parse_expr()?;
        if self.match_word("to") {
            let end = self.parse_additive()?;
            return Ok(Expr::Range {
                start: Box::new(expr),
                end: Box::new(end),
            });
        }
        Ok(expr)
    }

    fn parse_while(&mut self, open_line: usize, open_col: usize) -> Result<StmtKind> {
        self.advance(); // 'while'
        let condition = self.parse_expr()?;
        self.expect_stmt_end("'while' condition")?;
        let body = self.parse_block(BlockEnd::Block("while", open_line, open_col))?;
        self.expect_word("end")?;
        self.expect_stmt_end("'end'")?;
        Ok(StmtKind::While { condition, body })
    }

    fn parse_fn(&mut self, open_line: usize, open_col: usize) -> Result<StmtKind> {
        self.advance(); // 'fn' | 'function'
        let name = self.parse_ident_name("function name")?;
        let mut params = Vec::new();
        if matches!(self.peek().kind, TokenKind::LParen) {
            self.advance();
            if !matches!(self.peek().kind, TokenKind::RParen) {
                loop {
                    params.push(self.parse_ident_name("parameter name")?);
                    if matches!(self.peek().kind, TokenKind::Comma) {
                        self.advance();
                    } else {
                        break;
                    }
                }
            }
            self.expect_kind(|k| matches!(k, TokenKind::RParen), "')'")?;
        }
        self.expect_stmt_end("function header")?;
        let body = self.parse_block(BlockEnd::Block("fn", open_line, open_col))?;
        self.expect_word("end")?;
        self.expect_stmt_end("'end'")?;
        Ok(StmtKind::FnDef { name, params, body })
    }

    fn parse_set(&mut self) -> Result<StmtKind> {
        self.advance(); // 'set'
        if self.match_word("env") {
            let name = self.parse_arg("environment variable name")?;
            self.expect_word("to")?;
            let value = self.parse_expr()?;
            self.expect_stmt_end("'set env'")?;
            return Ok(StmtKind::Command(Cmd::EnvSet { name, value }));
        }
        let name = self.parse_ident_name("variable name")?;
        if !self.match_word("to") {
            return Err(self
                .syntax_err("expected 'to' after variable name in 'set'")
                .with_hint(format!("write: set {name} to VALUE")));
        }
        let value = self.parse_rhs_value_or_pipeline()?;
        self.expect_stmt_end("'set'")?;
        Ok(StmtKind::Set { name, value })
    }

    fn parse_append(&mut self) -> Result<StmtKind> {
        self.advance(); // 'append'
        let value = self.parse_expr()?;
        self.expect_word("to")?;
        if self.match_word("file") {
            let path = self.parse_arg("file path")?;
            self.expect_stmt_end("'append to file'")?;
            return Ok(StmtKind::Command(Cmd::WriteFile {
                path,
                content: value,
                append: true,
                apply: true,
            }));
        }
        let name = self.parse_ident_name("list variable name")?;
        self.expect_stmt_end("'append'")?;
        Ok(StmtKind::AppendList { name, value })
    }

    fn parse_return(&mut self) -> Result<StmtKind> {
        self.advance(); // 'return'
        if self.is_stmt_end() {
            return Ok(StmtKind::Return(None));
        }
        let val = self.parse_expr()?;
        self.expect_stmt_end("'return'")?;
        Ok(StmtKind::Return(Some(val)))
    }

    fn parse_rhs_value_or_pipeline(&mut self) -> Result<Expr> {
        if let Some(cmd_word) = self.peek_word() {
            if matches!(
                cmd_word,
                "read"
                    | "cat"
                    | "list"
                    | "ls"
                    | "find"
                    | "search"
                    | "grep"
                    | "show"
                    | "run"
                    | "which"
                    | "disk"
                    | "memory"
                    | "version"
            ) {
                // Disambiguate `list files` / `list installed` from a variable named `list`!
                let is_cmd = match cmd_word {
                    "list" => matches!(
                        self.peek_word_at(1),
                        Some(
                            "files"
                                | "installed"
                                | "packages"
                                | "env"
                                | "variables"
                                | "functions"
                                | "registry"
                                | "supported"
                        )
                    ),
                    "show" => matches!(
                        self.peek_word_at(1),
                        Some(
                            "location"
                                | "running"
                                | "disk"
                                | "memory"
                                | "env"
                                | "version"
                                | "history"
                                | "help"
                        )
                    ),
                    "version" => !self.is_stmt_end(),
                    "disk" | "memory" => matches!(self.peek_word_at(1), Some("usage")),
                    "find" => matches!(self.peek_word_at(1), Some("files")),
                    "read" | "cat" | "which" | "run" | "search" | "grep" | "ls" => {
                        !self.is_stmt_end()
                            && !matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::LParen))
                    }
                    _ => false,
                };
                if is_cmd {
                    let first = self.parse_simple_stmt()?;
                    if matches!(self.peek().kind, TokenKind::Pipe) {
                        let mut stages = vec![first];
                        while matches!(self.peek().kind, TokenKind::Pipe) {
                            self.advance();
                            stages.push(self.parse_simple_stmt()?);
                        }
                        let line = stages[0].line;
                        let col = stages[0].col;
                        return Ok(Expr::Capture(Box::new(Stmt {
                            kind: StmtKind::Pipeline(stages),
                            line,
                            col,
                        })));
                    }
                    return Ok(Expr::Capture(Box::new(first)));
                }
            }
        }
        self.parse_expr()
    }

    fn parse_simple_stmt(&mut self) -> Result<Stmt> {
        let tok = self.peek().clone();
        let line = tok.span.line;
        let col = tok.span.col;

        let word = match &tok.kind {
            TokenKind::Word(w) => w.clone(),
            _ => {
                return Err(self
                    .syntax_err(format!("expected command, found {}", describe_tok(&tok)))
                    .with_hint("type 'help' to see available commands"));
            }
        };

        let kind = match word.as_str() {
            "help" | "?" => {
                self.advance();
                let topic = if self.is_segment_end() {
                    None
                } else {
                    Some(self.parse_plain_word("help topic")?)
                };
                self.expect_segment_end("'help'")?;
                StmtKind::Command(Cmd::Help(topic))
            }
            "exit" | "quit" => {
                self.advance();
                self.expect_segment_end("'exit'")?;
                StmtKind::Command(Cmd::Exit)
            }
            "say" | "echo" => {
                self.advance();
                let mut args = Vec::new();
                while !self.is_segment_end() {
                    args.push(self.parse_literal_arg()?);
                }
                StmtKind::Say(args)
            }
            "print" => {
                self.advance();
                let mut args = Vec::new();
                if !self.is_segment_end() {
                    args.push(self.parse_expr()?);
                    while matches!(self.peek().kind, TokenKind::Comma) {
                        self.advance();
                        args.push(self.parse_expr()?);
                    }
                }
                self.expect_segment_end("'print'")?;
                StmtKind::Print(args)
            }
            "call" => {
                self.advance();
                let name = self.parse_ident_name("function name")?;
                let args = self.parse_call_args()?;
                self.expect_segment_end("'call'")?;
                StmtKind::CallStmt { name, args }
            }
            "load" | "source" => {
                self.advance();
                if self.match_word("env") {
                    self.expect_segment_end("'load env'")?;
                    StmtKind::Command(Cmd::LoadEnv)
                } else {
                    let path = self.parse_arg("script path")?;
                    self.expect_segment_end("'load'")?;
                    StmtKind::Load(path)
                }
            }
            "pwd" => {
                self.advance();
                self.expect_segment_end("'pwd'")?;
                StmtKind::Command(Cmd::Pwd)
            }
            "cd" | "enter" => {
                self.advance();
                let path = if self.is_segment_end() {
                    Arg::Literal("~".into())
                } else {
                    self.parse_arg("directory path")?
                };
                self.expect_segment_end("'enter'")?;
                StmtKind::Command(Cmd::Cd(path))
            }
            "ls" => {
                self.advance();
                let mut hidden = false;
                let mut long = false;
                while let Some(flag) = self.peek_word() {
                    if flag.starts_with('-') && flag.len() > 1 && !flag.starts_with("--") {
                        let f = flag.to_string();
                        self.advance();
                        for ch in f[1..].chars() {
                            match ch {
                                'a' => hidden = true,
                                'l' => long = true,
                                other => {
                                    return Err(self
                                        .syntax_err(format!("unsupported ls flag '-{other}'"))
                                        .with_hint("supported flags: -a, -l, -la, -al"));
                                }
                            }
                        }
                    } else {
                        break;
                    }
                }
                let path = if self.is_segment_end() {
                    Arg::Literal(".".into())
                } else {
                    self.parse_arg("directory path")?
                };
                self.expect_segment_end("'ls'")?;
                StmtKind::Command(Cmd::List { path, hidden, long })
            }
            "list" => {
                self.advance();
                if self.match_word("files") {
                    let path = if self.match_word("in") {
                        self.parse_arg("directory path")?
                    } else {
                        Arg::Literal(".".into())
                    };
                    self.expect_segment_end("'list files'")?;
                    StmtKind::Command(Cmd::List {
                        path,
                        hidden: false,
                        long: false,
                    })
                } else if self.match_word("installed") || self.match_word("packages") {
                    self.expect_segment_end("'list installed'")?;
                    StmtKind::Command(Cmd::Package {
                        op: PkgOp::ListInstalled,
                        target: None,
                        apply: false,
                    })
                } else if self.match_word("registry") {
                    self.expect_segment_end("'list registry'")?;
                    StmtKind::Command(Cmd::Package {
                        op: PkgOp::Registry,
                        target: None,
                        apply: false,
                    })
                } else if self.match_word("supported") {
                    self.expect_word("packages")?;
                    self.expect_segment_end("'list supported packages'")?;
                    StmtKind::Command(Cmd::Package {
                        op: PkgOp::Registry,
                        target: None,
                        apply: false,
                    })
                } else if self.match_word("env") {
                    self.expect_segment_end("'list env'")?;
                    StmtKind::Command(Cmd::EnvList)
                } else if self.match_word("variables") || self.match_word("vars") {
                    self.expect_segment_end("'list variables'")?;
                    StmtKind::Command(Cmd::ListVars)
                } else if self.match_word("functions") {
                    self.expect_segment_end("'list functions'")?;
                    StmtKind::Command(Cmd::ListFns)
                } else if self.match_word("tasks") {
                    self.expect_segment_end("'list tasks'")?;
                    StmtKind::Command(Cmd::ListTasks)
                } else {
                    return Err(self
                        .syntax_err("expected 'files', 'installed', 'registry', 'env', 'variables', 'functions', or 'tasks' after 'list'"));
                }
            }
            "show" => {
                self.advance();
                if self.match_word("location") {
                    self.expect_segment_end("'show location'")?;
                    StmtKind::Command(Cmd::Pwd)
                } else if self.match_word("running") {
                    self.expect_word("processes")?;
                    self.expect_segment_end("'show running processes'")?;
                    StmtKind::Command(Cmd::Processes)
                } else if self.match_word("disk") {
                    self.expect_word("usage")?;
                    let path = if self.is_segment_end() {
                        Arg::Literal(".".into())
                    } else {
                        self.parse_arg("path")?
                    };
                    self.expect_segment_end("'show disk usage'")?;
                    StmtKind::Command(Cmd::DiskUsage(path))
                } else if self.match_word("memory") {
                    self.expect_word("usage")?;
                    self.expect_segment_end("'show memory usage'")?;
                    StmtKind::Command(Cmd::MemoryUsage)
                } else if self.match_word("env") {
                    if self.is_segment_end() {
                        StmtKind::Command(Cmd::EnvList)
                    } else {
                        let name = self.parse_arg("environment variable name")?;
                        self.expect_segment_end("'show env'")?;
                        StmtKind::Command(Cmd::EnvGet(name))
                    }
                } else if self.match_word("version") {
                    if self.is_segment_end() {
                        StmtKind::Command(Cmd::Version)
                    } else {
                        let pkg = self.parse_arg("package name")?;
                        self.expect_segment_end("'show version'")?;
                        StmtKind::Command(Cmd::Package {
                            op: PkgOp::Version,
                            target: Some(pkg),
                            apply: false,
                        })
                    }
                } else if self.match_word("history") {
                    let limit = if self.is_segment_end() {
                        None
                    } else {
                        Some(self.parse_usize("history limit")?)
                    };
                    self.expect_segment_end("'show history'")?;
                    StmtKind::Command(Cmd::History {
                        limit,
                        clear: false,
                    })
                } else if self.match_word("help") {
                    let topic = if self.is_segment_end() {
                        None
                    } else {
                        Some(self.parse_plain_word("help topic")?)
                    };
                    self.expect_segment_end("'show help'")?;
                    StmtKind::Command(Cmd::Help(topic))
                } else {
                    return Err(self.syntax_err(
                        "expected 'location', 'running processes', 'disk usage', 'memory usage', 'env', 'version', or 'history' after 'show'",
                    ));
                }
            }
            "mkdir" => {
                self.advance();
                let _ = self.match_word("-p");
                let path = self.parse_arg("folder path")?;
                self.expect_segment_end("'mkdir'")?;
                StmtKind::Command(Cmd::Mkdir(path))
            }
            "create" => {
                self.advance();
                if self.match_word("folder") {
                    let path = self.parse_arg("folder path")?;
                    self.expect_segment_end("'create folder'")?;
                    StmtKind::Command(Cmd::Mkdir(path))
                } else if self.match_word("file") {
                    let path = self.parse_arg("file path")?;
                    let content = if self.match_word("with") {
                        Some(self.parse_arg("file content")?)
                    } else {
                        None
                    };
                    self.expect_segment_end("'create file'")?;
                    StmtKind::Command(Cmd::CreateFile { path, content })
                } else {
                    return Err(self
                        .syntax_err("expected 'folder' or 'file' after 'create'")
                        .with_hint("write: create folder NAME  or  create file NAME [with TEXT]"));
                }
            }
            "touch" => {
                self.advance();
                let path = self.parse_arg("file path")?;
                self.expect_segment_end("'touch'")?;
                StmtKind::Command(Cmd::CreateFile {
                    path,
                    content: None,
                })
            }
            "write" => {
                self.advance();
                let content = self.parse_expr()?;
                self.expect_word("to")?;
                let path = self.parse_arg("destination file path")?;
                let apply = self.parse_optional_apply()?;
                self.expect_segment_end("'write'")?;
                StmtKind::Command(Cmd::WriteFile {
                    path,
                    content,
                    append: false,
                    apply,
                })
            }
            "read" | "cat" => {
                self.advance();
                let path = self.parse_arg("file path")?;
                self.expect_segment_end("'read'")?;
                StmtKind::Command(Cmd::Read(path))
            }
            "copy" => {
                self.advance();
                let from = self.parse_arg("source path")?;
                self.expect_word("to")?;
                let to = self.parse_arg("destination path")?;
                self.expect_segment_end("'copy'")?;
                StmtKind::Command(Cmd::Copy { from, to })
            }
            "cp" => {
                self.advance();
                let from = self.parse_arg("source path")?;
                let to = self.parse_arg("destination path")?;
                self.expect_segment_end("'cp'")?;
                StmtKind::Command(Cmd::Copy { from, to })
            }
            "move" => {
                self.advance();
                let from = self.parse_arg("source path")?;
                self.expect_word("to")?;
                let to = self.parse_arg("destination path")?;
                self.expect_segment_end("'move'")?;
                StmtKind::Command(Cmd::Move { from, to })
            }
            "mv" => {
                self.advance();
                let from = self.parse_arg("source path")?;
                let to = self.parse_arg("destination path")?;
                self.expect_segment_end("'mv'")?;
                StmtKind::Command(Cmd::Move { from, to })
            }
            "rename" => {
                self.advance();
                let from = self.parse_arg("source path")?;
                self.expect_word("to")?;
                let to = self.parse_arg("new name")?;
                self.expect_segment_end("'rename'")?;
                StmtKind::Command(Cmd::Rename { from, to })
            }
            "remove" => {
                self.advance();
                if self.match_word("file") {
                    let path = self.parse_arg("file path")?;
                    let apply = self.parse_optional_apply()?;
                    self.expect_segment_end("'remove file'")?;
                    StmtKind::Command(Cmd::Remove { path, apply })
                } else if self.match_word("package") {
                    let pkg = self.parse_arg("package name")?;
                    let apply = self.parse_optional_apply()?;
                    self.expect_segment_end("'remove package'")?;
                    StmtKind::Command(Cmd::Package {
                        op: PkgOp::Uninstall,
                        target: Some(pkg),
                        apply,
                    })
                } else if self.match_word("env") {
                    let name = self.parse_arg("environment variable name")?;
                    self.expect_segment_end("'remove env'")?;
                    StmtKind::Command(Cmd::EnvUnset(name))
                } else {
                    return Err(self
                        .syntax_err("expected 'file', 'package', or 'env' after 'remove'")
                        .with_hint("write: remove file PATH [--apply]"));
                }
            }
            "rm" => {
                self.advance();
                let path = self.parse_arg("file path")?;
                let apply = self.parse_optional_apply()?;
                self.expect_segment_end("'rm'")?;
                StmtKind::Command(Cmd::Remove { path, apply })
            }
            "find" => {
                self.advance();
                self.expect_word("files")?;
                let path = if self.match_word("in") {
                    self.parse_arg("directory path")?
                } else {
                    Arg::Literal(".".into())
                };
                if self.match_word("ending") {
                    self.expect_word("with")?;
                    let suffix = self.parse_arg("file suffix")?;
                    self.expect_segment_end("'find'")?;
                    StmtKind::Command(Cmd::Find {
                        path,
                        suffix: Some(suffix),
                        contains: None,
                    })
                } else if self.match_word("containing") {
                    let needle = self.parse_arg("name substring")?;
                    self.expect_segment_end("'find'")?;
                    StmtKind::Command(Cmd::Find {
                        path,
                        suffix: None,
                        contains: Some(needle),
                    })
                } else {
                    self.expect_segment_end("'find'")?;
                    StmtKind::Command(Cmd::Find {
                        path,
                        suffix: None,
                        contains: None,
                    })
                }
            }
            "search" => {
                self.advance();
                if self.match_word("package") || self.match_word("packages") {
                    let query = self.parse_arg("search query")?;
                    self.expect_segment_end("'search package'")?;
                    StmtKind::Command(Cmd::Package {
                        op: PkgOp::Search,
                        target: Some(query),
                        apply: false,
                    })
                } else {
                    let ignore_case = self.match_word("-i");
                    let pattern = self.parse_arg("search text")?;
                    let path = if self.match_word("in") {
                        Some(self.parse_arg("path")?)
                    } else {
                        None
                    };
                    self.expect_segment_end("'search'")?;
                    StmtKind::Command(Cmd::Search {
                        pattern,
                        path,
                        ignore_case,
                    })
                }
            }
            "grep" => {
                self.advance();
                let ignore_case = self.match_word("-i");
                let pattern = self.parse_arg("search text")?;
                let path = if self.is_segment_end() {
                    None
                } else {
                    Some(self.parse_arg("path")?)
                };
                self.expect_segment_end("'grep'")?;
                StmtKind::Command(Cmd::Search {
                    pattern,
                    path,
                    ignore_case,
                })
            }
            "replace" => {
                self.advance();
                let old = self.parse_arg("text to replace")?;
                self.expect_word("with")?;
                let new = self.parse_arg("replacement text")?;
                let path = if self.match_word("in") {
                    Some(self.parse_arg("file path")?)
                } else {
                    None
                };
                let apply = self.parse_optional_apply()?;
                self.expect_segment_end("'replace'")?;
                StmtKind::Command(Cmd::Replace {
                    old,
                    new,
                    path,
                    apply,
                })
            }
            "compress" => {
                self.advance();
                let source = self.parse_arg("source path")?;
                self.expect_word("to")?;
                let archive = self.parse_arg("archive path")?;
                let preview = self.parse_optional_preview()?;
                self.expect_segment_end("'compress'")?;
                StmtKind::Command(Cmd::Compress {
                    source,
                    archive,
                    preview,
                })
            }
            "extract" => {
                self.advance();
                let archive = self.parse_arg("archive path")?;
                let dest = if self.match_word("to") {
                    self.parse_arg("destination folder")?
                } else {
                    Arg::Literal(".".into())
                };
                let preview = self.parse_optional_preview()?;
                self.expect_segment_end("'extract'")?;
                StmtKind::Command(Cmd::Extract {
                    archive,
                    dest,
                    preview,
                })
            }
            "download" => {
                self.advance();
                let url = self.parse_arg("URL")?;
                self.expect_word("to")?;
                let dest = self.parse_arg("destination file path")?;
                let preview = self.parse_optional_preview()?;
                self.expect_segment_end("'download'")?;
                StmtKind::Command(Cmd::Download { url, dest, preview })
            }
            "disk" => {
                self.advance();
                self.expect_word("usage")?;
                let path = if self.is_segment_end() {
                    Arg::Literal(".".into())
                } else {
                    self.parse_arg("path")?
                };
                self.expect_segment_end("'disk usage'")?;
                StmtKind::Command(Cmd::DiskUsage(path))
            }
            "du" => {
                self.advance();
                let path = if self.is_segment_end() {
                    Arg::Literal(".".into())
                } else {
                    self.parse_arg("path")?
                };
                self.expect_segment_end("'du'")?;
                StmtKind::Command(Cmd::DiskUsage(path))
            }
            "memory" => {
                self.advance();
                self.expect_word("usage")?;
                self.expect_segment_end("'memory usage'")?;
                StmtKind::Command(Cmd::MemoryUsage)
            }
            "free" => {
                self.advance();
                self.expect_segment_end("'free'")?;
                StmtKind::Command(Cmd::MemoryUsage)
            }
            "ps" => {
                self.advance();
                self.expect_segment_end("'ps'")?;
                StmtKind::Command(Cmd::Processes)
            }
            "env" => {
                self.advance();
                if self.is_segment_end() {
                    StmtKind::Command(Cmd::EnvList)
                } else {
                    let name = self.parse_arg("environment variable name")?;
                    self.expect_segment_end("'env'")?;
                    StmtKind::Command(Cmd::EnvGet(name))
                }
            }
            "unset" => {
                self.advance();
                let _ = self.match_word("env");
                let name = self.parse_arg("environment variable name")?;
                self.expect_segment_end("'unset'")?;
                StmtKind::Command(Cmd::EnvUnset(name))
            }
            "path" => {
                self.advance();
                let (op, args) = self.parse_path_op()?;
                self.expect_segment_end("'path'")?;
                StmtKind::Command(Cmd::PathInspect { op, args })
            }
            "which" => {
                self.advance();
                let program = self.parse_arg("program name")?;
                self.expect_segment_end("'which'")?;
                StmtKind::Command(Cmd::Which(program))
            }
            "history" => {
                self.advance();
                if self.match_word("clear") {
                    self.expect_segment_end("'history clear'")?;
                    StmtKind::Command(Cmd::History {
                        limit: None,
                        clear: true,
                    })
                } else if self.is_segment_end() {
                    StmtKind::Command(Cmd::History {
                        limit: None,
                        clear: false,
                    })
                } else {
                    let limit = self.parse_usize("history count")?;
                    self.expect_segment_end("'history'")?;
                    StmtKind::Command(Cmd::History {
                        limit: Some(limit),
                        clear: false,
                    })
                }
            }
            "vars" => {
                self.advance();
                self.expect_segment_end("'vars'")?;
                StmtKind::Command(Cmd::ListVars)
            }
            "functions" => {
                self.advance();
                self.expect_segment_end("'functions'")?;
                StmtKind::Command(Cmd::ListFns)
            }
            "install" => {
                self.advance();
                let pkg = self.parse_arg("package name")?;
                let apply = self.parse_optional_apply()?;
                self.expect_segment_end("'install'")?;
                StmtKind::Command(Cmd::Package {
                    op: PkgOp::Install,
                    target: Some(pkg),
                    apply,
                })
            }
            "uninstall" => {
                self.advance();
                let pkg = self.parse_arg("package name")?;
                let apply = self.parse_optional_apply()?;
                self.expect_segment_end("'uninstall'")?;
                StmtKind::Command(Cmd::Package {
                    op: PkgOp::Uninstall,
                    target: Some(pkg),
                    apply,
                })
            }
            "update" => {
                self.advance();
                let _ = self.match_word("packages");
                let apply = self.parse_optional_apply()?;
                self.expect_segment_end("'update'")?;
                StmtKind::Command(Cmd::Package {
                    op: PkgOp::Update,
                    target: None,
                    apply,
                })
            }
            "version" => {
                self.advance();
                if self.is_segment_end() {
                    StmtKind::Command(Cmd::Version)
                } else {
                    let pkg = self.parse_arg("package name")?;
                    self.expect_segment_end("'version'")?;
                    StmtKind::Command(Cmd::Package {
                        op: PkgOp::Version,
                        target: Some(pkg),
                        apply: false,
                    })
                }
            }
            "package" => {
                self.advance();
                if self.match_word("info") {
                    let pkg = self.parse_arg("package name")?;
                    self.expect_segment_end("'package info'")?;
                    StmtKind::Command(Cmd::Package {
                        op: PkgOp::Info,
                        target: Some(pkg),
                        apply: false,
                    })
                } else if self.match_word("version") {
                    let pkg = self.parse_arg("package name")?;
                    self.expect_segment_end("'package version'")?;
                    StmtKind::Command(Cmd::Package {
                        op: PkgOp::Version,
                        target: Some(pkg),
                        apply: false,
                    })
                } else if self.match_word("search") {
                    let q = self.parse_arg("search query")?;
                    self.expect_segment_end("'package search'")?;
                    StmtKind::Command(Cmd::Package {
                        op: PkgOp::Search,
                        target: Some(q),
                        apply: false,
                    })
                } else if self.match_word("list") {
                    self.expect_segment_end("'package list'")?;
                    StmtKind::Command(Cmd::Package {
                        op: PkgOp::ListInstalled,
                        target: None,
                        apply: false,
                    })
                } else {
                    return Err(self.syntax_err(
                        "expected 'info', 'version', 'search', or 'list' after 'package'",
                    ));
                }
            }
            "where" => {
                self.advance();
                let ignore_case = self.match_word("-i");
                let mode = if self.match_word("contains") {
                    FilterMode::Contains
                } else if self.match_word("starts") {
                    self.expect_word("with")?;
                    FilterMode::StartsWith
                } else if self.match_word("ends") {
                    self.expect_word("with")?;
                    FilterMode::EndsWith
                } else {
                    return Err(self.syntax_err(
                        "expected 'contains', 'starts with', or 'ends with' after 'where'",
                    ));
                };
                let value = self.parse_arg("filter value")?;
                self.expect_segment_end("'where'")?;
                StmtKind::Command(Cmd::Filter {
                    mode,
                    value,
                    ignore_case,
                })
            }
            "filter" => {
                self.advance();
                let ignore_case = self.match_word("-i");
                let value = self.parse_arg("filter text")?;
                self.expect_segment_end("'filter'")?;
                StmtKind::Command(Cmd::Filter {
                    mode: FilterMode::Contains,
                    value,
                    ignore_case,
                })
            }
            "sort" => {
                self.advance();
                let reverse = self.match_word("-r") || self.match_word("desc");
                self.expect_segment_end("'sort'")?;
                StmtKind::Command(Cmd::Sort { reverse })
            }
            "reverse" => {
                self.advance();
                self.expect_segment_end("'reverse'")?;
                StmtKind::Command(Cmd::Reverse)
            }
            "unique" | "uniq" => {
                self.advance();
                self.expect_segment_end("'unique'")?;
                StmtKind::Command(Cmd::Unique)
            }
            "count" => {
                self.advance();
                let mode = if self.match_word("lines") {
                    CountMode::Lines
                } else if self.match_word("words") {
                    CountMode::Words
                } else if self.match_word("chars") || self.match_word("characters") {
                    CountMode::Chars
                } else {
                    CountMode::Items
                };
                self.expect_segment_end("'count'")?;
                StmtKind::Command(Cmd::Count { mode })
            }
            "wc" => {
                self.advance();
                let mode = if self.match_word("-l") {
                    CountMode::Lines
                } else if self.match_word("-w") {
                    CountMode::Words
                } else if self.match_word("-c") || self.match_word("-m") {
                    CountMode::Chars
                } else {
                    CountMode::Lines
                };
                self.expect_segment_end("'wc'")?;
                StmtKind::Command(Cmd::Count { mode })
            }
            "head" => {
                self.advance();
                let n = if self.is_segment_end() {
                    10
                } else {
                    self.parse_usize("line count")?
                };
                self.expect_segment_end("'head'")?;
                StmtKind::Command(Cmd::Head(n))
            }
            "tail" => {
                self.advance();
                let n = if self.is_segment_end() {
                    10
                } else {
                    self.parse_usize("line count")?
                };
                self.expect_segment_end("'tail'")?;
                StmtKind::Command(Cmd::Tail(n))
            }
            "upper" => {
                self.advance();
                self.expect_segment_end("'upper'")?;
                StmtKind::Command(Cmd::Upper)
            }
            "lower" => {
                self.advance();
                self.expect_segment_end("'lower'")?;
                StmtKind::Command(Cmd::Lower)
            }
            "trim" => {
                self.advance();
                self.expect_segment_end("'trim'")?;
                StmtKind::Command(Cmd::Trim)
            }
            "run" => {
                self.advance();
                if self.match_word("task") {
                    let name = self.parse_arg("task name")?;
                    let mut preview = false;
                    let mut trust = false;
                    while let Some(flag) = self.peek_word() {
                        match flag {
                            "--preview" => {
                                self.advance();
                                preview = true;
                            }
                            "--trust" => {
                                self.advance();
                                trust = true;
                            }
                            f if f.starts_with("--") => {
                                return Err(self
                                    .syntax_err(format!("unknown flag '{f}' for 'run task'"))
                                    .with_hint("supported flags: --preview, --trust"));
                            }
                            _ => break,
                        }
                    }
                    self.expect_segment_end("'run task'")?;
                    StmtKind::Command(Cmd::RunTask {
                        name,
                        preview,
                        trust,
                    })
                } else {
                    let program = self.parse_literal_arg()?;
                    let mut args = Vec::new();
                    while !self.is_segment_end() {
                        args.push(self.parse_literal_arg()?);
                    }
                    StmtKind::Command(Cmd::Run { program, args })
                }
            }
            "init" => {
                self.advance();
                let mut name = None;
                let mut apply = false;
                while !self.is_segment_end() {
                    if self.match_word("--apply") {
                        apply = true;
                    } else if self.match_word("--name") {
                        name = Some(self.parse_arg("workspace name")?);
                    } else if self.peek_word().is_some_and(|f| f.starts_with("--")) {
                        let f = self.peek_word().unwrap_or_default().to_string();
                        return Err(self
                            .syntax_err(format!("unknown flag '{f}' for 'init'"))
                            .with_hint("supported flags: --name NAME, --apply"));
                    } else if name.is_none() {
                        name = Some(self.parse_arg("workspace name")?);
                    } else {
                        break;
                    }
                }
                self.expect_segment_end("'init'")?;
                StmtKind::Command(Cmd::Init { name, apply })
            }
            "doctor" => {
                self.advance();
                self.expect_segment_end("'doctor'")?;
                StmtKind::Command(Cmd::Doctor)
            }
            "setup" => {
                self.advance();
                let mut apply = false;
                let mut trust = false;
                let mut install = false;
                while let Some(flag) = self.peek_word() {
                    match flag {
                        "--apply" => {
                            self.advance();
                            apply = true;
                        }
                        "--trust" => {
                            self.advance();
                            trust = true;
                        }
                        "--install" => {
                            self.advance();
                            install = true;
                        }
                        f if f.starts_with("--") => {
                            return Err(self
                                .syntax_err(format!("unknown flag '{f}' for 'setup'"))
                                .with_hint("supported flags: --apply, --trust, --install"));
                        }
                        _ => break,
                    }
                }
                self.expect_segment_end("'setup'")?;
                StmtKind::Command(Cmd::Setup {
                    apply,
                    trust,
                    install,
                })
            }
            "trust" => {
                self.advance();
                let _ = self.match_word("manifest");
                self.expect_segment_end("'trust'")?;
                StmtKind::Command(Cmd::Trust)
            }
            "untrust" => {
                self.advance();
                let _ = self.match_word("manifest");
                self.expect_segment_end("'untrust'")?;
                StmtKind::Command(Cmd::Untrust)
            }
            "tasks" => {
                self.advance();
                self.expect_segment_end("'tasks'")?;
                StmtKind::Command(Cmd::ListTasks)
            }
            "task" => {
                self.advance();
                let name = self.parse_arg("task name")?;
                let mut preview = false;
                let mut trust = false;
                while let Some(flag) = self.peek_word() {
                    match flag {
                        "--preview" => {
                            self.advance();
                            preview = true;
                        }
                        "--trust" => {
                            self.advance();
                            trust = true;
                        }
                        f if f.starts_with("--") => {
                            return Err(self
                                .syntax_err(format!("unknown flag '{f}' for 'task'"))
                                .with_hint("supported flags: --preview, --trust"));
                        }
                        _ => break,
                    }
                }
                self.expect_segment_end("'task'")?;
                StmtKind::Command(Cmd::RunTask {
                    name,
                    preview,
                    trust,
                })
            }
            "check" => {
                self.advance();
                self.expect_word("tool")?;
                let name = self.parse_arg("tool name")?;
                let version = if self.is_segment_end() {
                    None
                } else {
                    Some(self.parse_arg("version constraint")?)
                };
                self.expect_segment_end("'check tool'")?;
                StmtKind::Command(Cmd::CheckTool { name, version })
            }
            "hash" => {
                self.advance();
                let path = self.parse_arg("file path")?;
                self.expect_segment_end("'hash'")?;
                StmtKind::Command(Cmd::HashFile(path))
            }
            "welcome" => {
                self.advance();
                self.expect_segment_end("'welcome'")?;
                StmtKind::Command(Cmd::Banner(BannerAction::Show))
            }
            "banner" => {
                self.advance();
                let action = if self.is_segment_end() || self.match_word("show") {
                    BannerAction::Show
                } else if self.match_word("reset") {
                    BannerAction::Reset
                } else if self.match_word("off") || self.match_word("disable") {
                    BannerAction::Disable
                } else if self.match_word("on") || self.match_word("enable") {
                    BannerAction::Enable
                } else {
                    return Err(self
                        .syntax_err("expected 'show', 'reset', 'off', or 'on' after 'banner'")
                        .with_hint("try: banner, banner reset, banner off, or banner on"));
                };
                self.expect_segment_end("'banner'")?;
                StmtKind::Command(Cmd::Banner(action))
            }
            other if matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::LParen)) => {
                if !is_valid_ident(other) {
                    return Err(self.syntax_err(format!("invalid function name '{other}'")));
                }
                let name = other.to_string();
                self.advance();
                let args = self.parse_paren_args()?;
                self.expect_segment_end("function call")?;
                StmtKind::CallStmt { name, args }
            }
            other => {
                let mut err =
                    VeyshError::syntax(format!("unknown command '{other}'")).at(line, col);
                if let Some(hint) = format_did_you_mean(other, KNOWN_COMMANDS) {
                    err = err.with_hint(format!("{hint} (type 'help' for all commands)"));
                } else {
                    err = err.with_hint("type 'help' to see available commands");
                }
                return Err(err);
            }
        };

        Ok(Stmt { kind, line, col })
    }

    fn parse_path_op(&mut self) -> Result<(PathOp, Vec<Arg>)> {
        let tok = self.peek().clone();
        let Some(sub) = self.peek_word() else {
            return Err(VeyshError::syntax(
                "expected 'join', 'parent', 'name', 'stem', 'ext', 'normalize', 'abs', or 'exists' after 'path'",
            )
            .at(tok.span.line, tok.span.col));
        };
        let op = match sub {
            "join" => PathOp::Join,
            "parent" => PathOp::Parent,
            "name" | "basename" => PathOp::Name,
            "stem" => PathOp::Stem,
            "ext" | "extension" => PathOp::Ext,
            "normalize" | "clean" => PathOp::Normalize,
            "abs" | "absolute" => PathOp::Abs,
            "exists" => PathOp::Exists,
            other => {
                return Err(
                    VeyshError::syntax(format!("unknown path operation '{other}'"))
                        .at(tok.span.line, tok.span.col)
                        .with_hint("try: join, parent, name, stem, ext, normalize, abs, exists"),
                );
            }
        };
        self.advance();
        let mut args = Vec::new();
        if op == PathOp::Join {
            while !self.is_segment_end()
                && !matches!(
                    self.peek().kind,
                    TokenKind::Comma | TokenKind::RParen | TokenKind::RBracket
                )
            {
                args.push(self.parse_arg("path segment")?);
            }
            if args.is_empty() {
                return Err(self.syntax_err("'path join' requires at least one path segment"));
            }
        } else {
            args.push(self.parse_arg("path")?);
        }
        Ok((op, args))
    }

    fn parse_optional_apply(&mut self) -> Result<bool> {
        if self.match_word("--apply") {
            Ok(true)
        } else if let Some(w) = self.peek_word() {
            if w.starts_with("--") {
                return Err(self
                    .syntax_err(format!("unknown flag '{w}'"))
                    .with_hint("use '--apply' to explicitly execute this action"));
            }
            Ok(false)
        } else {
            Ok(false)
        }
    }

    fn parse_optional_preview(&mut self) -> Result<bool> {
        if self.match_word("--preview") {
            Ok(true)
        } else if let Some(w) = self.peek_word() {
            if w.starts_with("--") {
                return Err(self
                    .syntax_err(format!("unknown flag '{w}'"))
                    .with_hint("use '--preview' to inspect without writing files"));
            }
            Ok(false)
        } else {
            Ok(false)
        }
    }

    fn parse_ident_name(&mut self, what: &str) -> Result<String> {
        let tok = self.peek().clone();
        match &tok.kind {
            TokenKind::Word(w) if is_valid_ident(w) => {
                if RESERVED_VARS.contains(&w.as_str()) {
                    return Err(VeyshError::syntax(format!(
                        "'{w}' is a reserved keyword and cannot be used as {what}"
                    ))
                    .at(tok.span.line, tok.span.col));
                }
                let out = w.clone();
                self.advance();
                Ok(out)
            }
            _ => Err(VeyshError::syntax(format!(
                "expected {what}, found {}",
                describe_tok(&tok)
            ))
            .at(tok.span.line, tok.span.col)
            .with_hint("names must start with a letter or '_' and use only letters, digits, or '_'")),
        }
    }

    fn parse_plain_word(&mut self, what: &str) -> Result<String> {
        let tok = self.peek().clone();
        match &tok.kind {
            TokenKind::Word(w) | TokenKind::SingleQuoted(w) | TokenKind::DoubleQuoted(w) => {
                let s = w.clone();
                self.advance();
                Ok(s)
            }
            _ => Err(
                VeyshError::syntax(format!("expected {what}, found {}", describe_tok(&tok)))
                    .at(tok.span.line, tok.span.col),
            ),
        }
    }

    fn parse_usize(&mut self, what: &str) -> Result<usize> {
        let tok = self.peek().clone();
        match &tok.kind {
            TokenKind::Word(w) => {
                let n = w.parse::<usize>().map_err(|_| {
                    VeyshError::syntax(format!(
                        "expected non-negative integer for {what}, found '{w}'"
                    ))
                    .at(tok.span.line, tok.span.col)
                })?;
                self.advance();
                Ok(n)
            }
            _ => Err(VeyshError::syntax(format!(
                "expected non-negative integer for {what}, found {}",
                describe_tok(&tok)
            ))
            .at(tok.span.line, tok.span.col)),
        }
    }

    /// Parses a literal-first argument (used by `say`/`echo`/`run`).
    /// Bare words stay literal; `$var`/`${var}` and double-quoted interpolations expand.
    fn parse_literal_arg(&mut self) -> Result<Arg> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::SingleQuoted(s) => Ok(Arg::Literal(s)),
            TokenKind::DoubleQuoted(s) => {
                if s.contains('$') {
                    Ok(Arg::Interp(parse_interpolation(&s)))
                } else {
                    Ok(Arg::Literal(s))
                }
            }
            TokenKind::VarRef(v) => Ok(Arg::Var(v)),
            TokenKind::Word(w) => Ok(Arg::Literal(w)),
            TokenKind::Newline | TokenKind::Semi | TokenKind::Pipe | TokenKind::Eof => {
                Err(VeyshError::syntax("expected argument").at(tok.span.line, tok.span.col))
            }
            _ => Ok(Arg::Literal(tok.raw)),
        }
    }

    /// Parses a command argument (path, pattern, package, etc.).
    /// Bare identifier words resolve to a bound variable if one exists, otherwise literal text.
    fn parse_arg(&mut self, what: &str) -> Result<Arg> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::SingleQuoted(s) => {
                self.advance();
                Ok(Arg::Literal(s))
            }
            TokenKind::DoubleQuoted(s) => {
                self.advance();
                if s.contains('$') {
                    Ok(Arg::Interp(parse_interpolation(&s)))
                } else {
                    Ok(Arg::Literal(s))
                }
            }
            TokenKind::VarRef(v) => {
                self.advance();
                Ok(Arg::Var(v))
            }
            TokenKind::Word(w) => {
                self.advance();
                if is_valid_ident(&w) {
                    Ok(Arg::Bare(w))
                } else {
                    Ok(Arg::Literal(w))
                }
            }
            _ => Err(
                VeyshError::syntax(format!("expected {what}, found {}", describe_tok(&tok)))
                    .at(tok.span.line, tok.span.col),
            ),
        }
    }

    fn parse_call_args(&mut self) -> Result<Vec<Expr>> {
        if matches!(self.peek().kind, TokenKind::LParen) {
            return self.parse_paren_args();
        }
        let mut args = Vec::new();
        while !self.is_segment_end() {
            args.push(self.parse_expr()?);
            if matches!(self.peek().kind, TokenKind::Comma) {
                self.advance();
            }
        }
        Ok(args)
    }

    fn parse_paren_args(&mut self) -> Result<Vec<Expr>> {
        self.expect_kind(|k| matches!(k, TokenKind::LParen), "'('")?;
        self.skip_newlines();
        let mut args = Vec::new();
        if !matches!(self.peek().kind, TokenKind::RParen) {
            loop {
                self.skip_newlines();
                args.push(self.parse_expr()?);
                self.skip_newlines();
                if matches!(self.peek().kind, TokenKind::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }
        }
        self.expect_kind(|k| matches!(k, TokenKind::RParen), "')'")?;
        Ok(args)
    }

    // --- Expression parsing with precedence ---

    fn parse_expr(&mut self) -> Result<Expr> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr> {
        let mut left = self.parse_and()?;
        while self.match_word("or") || matches!(self.peek().kind, TokenKind::OrOr) {
            if matches!(self.peek().kind, TokenKind::OrOr) {
                self.advance();
            }
            let right = self.parse_and()?;
            left = Expr::Binary {
                op: BinOp::Or,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr> {
        let mut left = self.parse_not()?;
        while self.match_word("and") || matches!(self.peek().kind, TokenKind::AndAnd) {
            if matches!(self.peek().kind, TokenKind::AndAnd) {
                self.advance();
            }
            let right = self.parse_not()?;
            left = Expr::Binary {
                op: BinOp::And,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<Expr> {
        if self.match_word("not") {
            self.enter_depth()?;
            let expr = self.parse_not();
            self.leave_depth();
            return Ok(Expr::Unary {
                op: UnOp::Not,
                expr: Box::new(expr?),
            });
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<Expr> {
        let mut left = self.parse_additive()?;
        loop {
            let op = match &self.peek().kind {
                TokenKind::EqEq => {
                    self.advance();
                    BinOp::Eq
                }
                TokenKind::NotEq => {
                    self.advance();
                    BinOp::NotEq
                }
                TokenKind::Lt => {
                    self.advance();
                    BinOp::Lt
                }
                TokenKind::LtEq => {
                    self.advance();
                    BinOp::LtEq
                }
                TokenKind::Gt => {
                    self.advance();
                    BinOp::Gt
                }
                TokenKind::GtEq => {
                    self.advance();
                    BinOp::GtEq
                }
                TokenKind::Word(w) if w == "is" => {
                    self.advance();
                    if self.match_word("missing") {
                        left = match left {
                            Expr::Var(name) => Expr::ProgramMissing(Arg::Literal(name)),
                            Expr::Str(name) => Expr::ProgramMissing(Arg::Literal(name)),
                            other => {
                                return Err(self.syntax_err(format!(
                                    "'is missing' expects a program name, file, folder, or path, got {other:?}"
                                )));
                            }
                        };
                        continue;
                    }
                    if self.match_word("installed") || self.match_word("available") {
                        left = match left {
                            Expr::Var(name) => Expr::ProgramExists(Arg::Literal(name)),
                            Expr::Str(name) => Expr::ProgramExists(Arg::Literal(name)),
                            other => {
                                return Err(self.syntax_err(format!(
                                    "'is installed' expects a program name, got {other:?}"
                                )));
                            }
                        };
                        continue;
                    }
                    if self.match_word("not") {
                        BinOp::NotEq
                    } else {
                        BinOp::Eq
                    }
                }
                TokenKind::Word(w) if w == "equals" => {
                    self.advance();
                    BinOp::Eq
                }
                TokenKind::Word(w) if w == "contains" => {
                    self.advance();
                    BinOp::Contains
                }
                TokenKind::Word(w) if w == "starts" => {
                    self.advance();
                    self.expect_word("with")?;
                    BinOp::StartsWith
                }
                TokenKind::Word(w) if w == "ends" => {
                    self.advance();
                    self.expect_word("with")?;
                    BinOp::EndsWith
                }
                _ => break,
            };
            let right = self.parse_additive()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_additive(&mut self) -> Result<Expr> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let op = match &self.peek().kind {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            self.advance();
            let right = self.parse_multiplicative()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_multiplicative(&mut self) -> Result<Expr> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match &self.peek().kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                TokenKind::Percent => BinOp::Rem,
                _ => break,
            };
            self.advance();
            let right = self.parse_unary()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr> {
        if matches!(self.peek().kind, TokenKind::Minus) {
            self.advance();
            self.enter_depth()?;
            let expr = self.parse_unary();
            self.leave_depth();
            return Ok(Expr::Unary {
                op: UnOp::Neg,
                expr: Box::new(expr?),
            });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr> {
        let mut expr = self.parse_primary()?;
        while matches!(self.peek().kind, TokenKind::LBracket) {
            self.advance();
            let index = self.parse_expr()?;
            self.expect_kind(|k| matches!(k, TokenKind::RBracket), "']'")?;
            expr = Expr::Index {
                target: Box::new(expr),
                index: Box::new(index),
            };
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::SingleQuoted(s) => {
                self.advance();
                Ok(Expr::Str(s))
            }
            TokenKind::DoubleQuoted(s) => {
                self.advance();
                if s.contains('$') {
                    Ok(Expr::InterpStr(parse_interpolation(&s)))
                } else {
                    Ok(Expr::Str(s))
                }
            }
            TokenKind::VarRef(name) => {
                self.advance();
                Ok(Expr::Var(name))
            }
            TokenKind::LParen => {
                self.advance();
                self.enter_depth()?;
                let inner = self.parse_expr();
                self.leave_depth();
                let inner = inner?;
                self.expect_kind(|k| matches!(k, TokenKind::RParen), "')'")?;
                Ok(inner)
            }
            TokenKind::LBracket => {
                self.advance();
                self.enter_depth()?;
                let res = (|| -> Result<Expr> {
                    self.skip_newlines();
                    let mut items = Vec::new();
                    if !matches!(self.peek().kind, TokenKind::RBracket) {
                        loop {
                            self.skip_newlines();
                            items.push(self.parse_expr()?);
                            self.skip_newlines();
                            if matches!(self.peek().kind, TokenKind::Comma) {
                                self.advance();
                                self.skip_newlines();
                                if matches!(self.peek().kind, TokenKind::RBracket) {
                                    break;
                                }
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect_kind(|k| matches!(k, TokenKind::RBracket), "']'")?;
                    Ok(Expr::List(items))
                })();
                self.leave_depth();
                res
            }
            TokenKind::Word(w) => self.parse_word_expr(w, tok.span.line, tok.span.col),
            _ => Err(VeyshError::syntax(format!(
                "expected expression, found {}",
                describe_tok(&tok)
            ))
            .at(tok.span.line, tok.span.col)),
        }
    }

    fn parse_word_expr(&mut self, w: String, line: usize, col: usize) -> Result<Expr> {
        // Integer literals (including negative like `-5` tokenized as a single word).
        if let Ok(n) = w.parse::<i64>() {
            self.advance();
            return Ok(Expr::Int(n));
        }

        match w.as_str() {
            "true" | "yes" => {
                self.advance();
                return Ok(Expr::Bool(true));
            }
            "false" | "no" => {
                self.advance();
                return Ok(Expr::Bool(false));
            }
            "null" | "none" => {
                self.advance();
                return Ok(Expr::Null);
            }
            "os" if !matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::LParen)) => {
                self.advance();
                return Ok(Expr::OsName);
            }
            "arch" if !matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::LParen)) => {
                self.advance();
                return Ok(Expr::ArchName);
            }
            "location" if !matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::LParen)) => {
                self.advance();
                return Ok(Expr::Cwd);
            }
            "files" => {
                self.advance();
                let dir = if self.match_word("in") {
                    Some(self.parse_arg("directory path")?)
                } else {
                    None
                };
                if self.match_word("ending") {
                    self.expect_word("with")?;
                    let suffix = self.parse_arg("file suffix")?;
                    return Ok(Expr::FilesIn {
                        dir,
                        suffix: Some(suffix),
                        contains: None,
                    });
                }
                if self.match_word("containing") {
                    let needle = self.parse_arg("substring")?;
                    return Ok(Expr::FilesIn {
                        dir,
                        suffix: None,
                        contains: Some(needle),
                    });
                }
                return Ok(Expr::FilesIn {
                    dir,
                    suffix: None,
                    contains: None,
                });
            }
            "folders" => {
                self.advance();
                let dir = if self.match_word("in") {
                    Some(self.parse_arg("directory path")?)
                } else {
                    None
                };
                return Ok(Expr::FoldersIn(dir));
            }
            "file" if self.is_predicate_ahead() => {
                self.advance();
                let path = self.parse_arg("file path")?;
                return self.parse_existence_predicate(path, ExistenceKind::File);
            }
            "folder" if self.is_predicate_ahead() => {
                self.advance();
                let path = self.parse_arg("folder path")?;
                return self.parse_existence_predicate(path, ExistenceKind::Folder);
            }
            "path" if self.is_path_expr_ahead() => {
                self.advance();
                if matches!(
                    self.peek_word(),
                    Some(
                        "join"
                            | "parent"
                            | "name"
                            | "basename"
                            | "stem"
                            | "ext"
                            | "extension"
                            | "normalize"
                            | "clean"
                            | "abs"
                            | "absolute"
                    )
                ) {
                    let (op, args) = self.parse_path_op()?;
                    return Ok(Expr::PathEval { op, args });
                }
                let p = self.parse_arg("path")?;
                return self.parse_existence_predicate(p, ExistenceKind::Path);
            }
            "tool" | "program" if self.is_predicate_ahead() => {
                self.advance();
                let name = self.parse_arg("program name")?;
                if self.match_word("meets") {
                    let version = self.parse_arg("version constraint")?;
                    return Ok(Expr::ToolMeets {
                        tool: name,
                        version,
                    });
                }
                return self.parse_existence_predicate(name, ExistenceKind::Program);
            }
            "env" if !matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::LParen)) => {
                if !self.is_segment_end()
                    && !matches!(
                        self.peek_at(1).map(|t| &t.kind),
                        Some(
                            TokenKind::EqEq
                                | TokenKind::NotEq
                                | TokenKind::Plus
                                | TokenKind::Comma
                                | TokenKind::RParen
                                | TokenKind::RBracket
                        )
                    )
                {
                    self.advance();
                    let name = self.parse_arg("environment variable name")?;
                    return Ok(Expr::EnvGet(name));
                }
            }
            "length" if self.peek_word_at(1) == Some("of") => {
                self.advance();
                self.advance();
                let expr = self.parse_unary()?;
                return Ok(Expr::Len(Box::new(expr)));
            }
            "type" if self.peek_word_at(1) == Some("of") => {
                self.advance();
                self.advance();
                let expr = self.parse_unary()?;
                return Ok(Expr::TypeOf(Box::new(expr)));
            }
            "upper" if self.is_expr_arg_ahead() => {
                self.advance();
                let expr = self.parse_unary()?;
                return Ok(Expr::Upper(Box::new(expr)));
            }
            "lower" if self.is_expr_arg_ahead() => {
                self.advance();
                let expr = self.parse_unary()?;
                return Ok(Expr::Lower(Box::new(expr)));
            }
            "trim" if self.is_expr_arg_ahead() => {
                self.advance();
                let expr = self.parse_unary()?;
                return Ok(Expr::Trim(Box::new(expr)));
            }
            "split" if self.is_expr_arg_ahead() => {
                self.advance();
                let text = self.parse_additive()?;
                self.expect_word("by")?;
                let delim = self.parse_additive()?;
                return Ok(Expr::Split {
                    text: Box::new(text),
                    delim: Box::new(delim),
                });
            }
            "join" if self.is_expr_arg_ahead() => {
                self.advance();
                let list = self.parse_additive()?;
                self.expect_word("with")?;
                let delim = self.parse_additive()?;
                return Ok(Expr::Join {
                    list: Box::new(list),
                    delim: Box::new(delim),
                });
            }
            _ => {}
        }

        if is_valid_ident(&w) {
            self.advance();
            if matches!(self.peek().kind, TokenKind::LParen) {
                let args = self.parse_paren_args()?;
                return Ok(Expr::Call { name: w, args });
            }
            return Ok(Expr::Var(w));
        }

        Err(
            VeyshError::syntax(format!("unexpected '{w}' in expression"))
                .at(line, col)
                .with_hint("quote strings and paths containing punctuation or spaces"),
        )
    }

    fn is_expr_arg_ahead(&self) -> bool {
        matches!(
            self.peek_at(1).map(|t| &t.kind),
            Some(
                TokenKind::SingleQuoted(_)
                    | TokenKind::DoubleQuoted(_)
                    | TokenKind::VarRef(_)
                    | TokenKind::Word(_)
                    | TokenKind::LParen
                    | TokenKind::LBracket
            )
        )
    }

    fn is_predicate_ahead(&self) -> bool {
        match self.peek_word_at(2) {
            Some("exists" | "missing" | "installed" | "meets") => true,
            Some("is") => matches!(
                self.peek_word_at(3),
                Some("missing" | "installed" | "present" | "not")
            ),
            _ => false,
        }
    }

    fn is_path_expr_ahead(&self) -> bool {
        if let Some(sub) = self.peek_word_at(1) {
            if matches!(
                sub,
                "join"
                    | "parent"
                    | "name"
                    | "basename"
                    | "stem"
                    | "ext"
                    | "extension"
                    | "normalize"
                    | "clean"
                    | "abs"
                    | "absolute"
                    | "exists"
            ) {
                return true;
            }
        }
        self.is_predicate_ahead()
    }

    fn parse_existence_predicate(&mut self, arg: Arg, kind: ExistenceKind) -> Result<Expr> {
        let missing = if self.match_word("exists") || self.match_word("installed") {
            false
        } else if self.match_word("missing") {
            true
        } else if self.match_word("is") {
            if self.match_word("missing") {
                true
            } else if self.match_word("installed") || self.match_word("present") {
                false
            } else if self.match_word("not") {
                if self.match_word("missing") {
                    false
                } else {
                    self.expect_word("installed")?;
                    true
                }
            } else {
                return Err(self.syntax_err("expected 'missing' or 'installed' after 'is'"));
            }
        } else {
            return Err(self.syntax_err("expected 'exists', 'is missing', or 'is installed'"));
        };

        Ok(match (kind, missing) {
            (ExistenceKind::File, false) => Expr::FileExists(arg),
            (ExistenceKind::File, true) => Expr::FileMissing(arg),
            (ExistenceKind::Folder, false) => Expr::FolderExists(arg),
            (ExistenceKind::Folder, true) => Expr::FolderMissing(arg),
            (ExistenceKind::Path, false) => Expr::PathExists(arg),
            (ExistenceKind::Path, true) => Expr::PathMissing(arg),
            (ExistenceKind::Program, false) => Expr::ProgramExists(arg),
            (ExistenceKind::Program, true) => Expr::ProgramMissing(arg),
        })
    }
}

#[derive(Debug, Clone, Copy)]
enum ExistenceKind {
    File,
    Folder,
    Path,
    Program,
}

fn describe_tok(tok: &Token) -> String {
    match &tok.kind {
        TokenKind::Eof => "end of input".into(),
        TokenKind::Newline => "end of line".into(),
        TokenKind::Semi => "';'".into(),
        TokenKind::Pipe => "'|'".into(),
        _ => format!("'{}'", tok.raw),
    }
}
