use crate::lexer::StrPart;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub statements: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arg {
    Literal(String),
    Interp(Vec<StrPart>),
    Var(String),
    /// Unquoted identifier-shaped bareword: resolves to a bound variable if one exists,
    /// otherwise evaluates to the literal word (preserving v0.1 bare path syntax).
    Bare(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    And,
    Or,
    Contains,
    StartsWith,
    EndsWith,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Not,
    Neg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathOp {
    Join,
    Parent,
    Name,
    Stem,
    Ext,
    Normalize,
    Abs,
    Exists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMode {
    Contains,
    StartsWith,
    EndsWith,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountMode {
    Items,
    Lines,
    Words,
    Chars,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PkgOp {
    Install,
    Uninstall,
    Search,
    Update,
    ListInstalled,
    Version,
    Info,
    Registry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Str(String),
    InterpStr(Vec<StrPart>),
    Int(i64),
    Bool(bool),
    Null,
    Var(String),
    List(Vec<Expr>),
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
    },
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
    FilesIn {
        dir: Option<Arg>,
        suffix: Option<Arg>,
        contains: Option<Arg>,
    },
    FoldersIn(Option<Arg>),
    FileExists(Arg),
    FileMissing(Arg),
    FolderExists(Arg),
    FolderMissing(Arg),
    PathExists(Arg),
    PathMissing(Arg),
    ProgramExists(Arg),
    ProgramMissing(Arg),
    ToolMeets {
        tool: Arg,
        version: Arg,
    },
    EnvGet(Arg),
    PathEval {
        op: PathOp,
        args: Vec<Arg>,
    },
    Len(Box<Expr>),
    TypeOf(Box<Expr>),
    Upper(Box<Expr>),
    Lower(Box<Expr>),
    Trim(Box<Expr>),
    Split {
        text: Box<Expr>,
        delim: Box<Expr>,
    },
    Join {
        list: Box<Expr>,
        delim: Box<Expr>,
    },
    OsName,
    ArchName,
    Cwd,
    Capture(Box<Stmt>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StmtKind {
    Empty,
    Set {
        name: String,
        value: Expr,
    },
    AppendList {
        name: String,
        value: Expr,
    },
    If {
        condition: Expr,
        then_body: Vec<Stmt>,
        else_ifs: Vec<(Expr, Vec<Stmt>)>,
        else_body: Vec<Stmt>,
    },
    ForIn {
        var: String,
        iterable: Expr,
        body: Vec<Stmt>,
    },
    While {
        condition: Expr,
        body: Vec<Stmt>,
    },
    FnDef {
        name: String,
        params: Vec<String>,
        body: Vec<Stmt>,
    },
    Return(Option<Expr>),
    Break,
    Continue,
    CallStmt {
        name: String,
        args: Vec<Expr>,
    },
    /// `say` / `echo` (literal words with optional `$var` interpolation).
    Say(Vec<Arg>),
    /// `print` (evaluates full expressions).
    Print(Vec<Expr>),
    /// `load` / `source` a `.vey` setup file.
    Load(Arg),
    /// Portable pipeline across safe commands / filters (or direct OS pipes for `run`).
    Pipeline(Vec<Stmt>),
    Command(Cmd),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerAction {
    Show,
    Reset,
    Disable,
    Enable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cmd {
    Help(Option<String>),
    Exit,
    Version,
    Pwd,
    Cd(Arg),
    List {
        path: Arg,
        hidden: bool,
        long: bool,
    },
    Mkdir(Arg),
    CreateFile {
        path: Arg,
        content: Option<Arg>,
    },
    WriteFile {
        path: Arg,
        content: Expr,
        append: bool,
        apply: bool,
    },
    Read(Arg),
    Copy {
        from: Arg,
        to: Arg,
    },
    Move {
        from: Arg,
        to: Arg,
    },
    Rename {
        from: Arg,
        to: Arg,
    },
    Remove {
        path: Arg,
        apply: bool,
    },
    Find {
        path: Arg,
        suffix: Option<Arg>,
        contains: Option<Arg>,
    },
    Search {
        pattern: Arg,
        path: Option<Arg>,
        ignore_case: bool,
    },
    Replace {
        old: Arg,
        new: Arg,
        path: Option<Arg>,
        apply: bool,
    },
    Compress {
        source: Arg,
        archive: Arg,
        preview: bool,
    },
    Extract {
        archive: Arg,
        dest: Arg,
        preview: bool,
    },
    Download {
        url: Arg,
        dest: Arg,
        preview: bool,
    },
    DiskUsage(Arg),
    MemoryUsage,
    Processes,
    EnvList,
    EnvGet(Arg),
    EnvSet {
        name: Arg,
        value: Expr,
    },
    EnvUnset(Arg),
    PathInspect {
        op: PathOp,
        args: Vec<Arg>,
    },
    Which(Arg),
    History {
        limit: Option<usize>,
        clear: bool,
    },
    ListVars,
    ListFns,
    Package {
        op: PkgOp,
        target: Option<Arg>,
        apply: bool,
    },
    Filter {
        mode: FilterMode,
        value: Arg,
        ignore_case: bool,
    },
    Sort {
        reverse: bool,
    },
    Reverse,
    Unique,
    Count {
        mode: CountMode,
    },
    Head(usize),
    Tail(usize),
    Upper,
    Lower,
    Trim,
    Run {
        program: Arg,
        args: Vec<Arg>,
    },
    Init {
        name: Option<Arg>,
        apply: bool,
    },
    Doctor,
    Setup {
        apply: bool,
        trust: bool,
        install: bool,
    },
    Trust,
    Untrust,
    ListTasks,
    RunTask {
        name: Arg,
        preview: bool,
        trust: bool,
    },
    CheckTool {
        name: Arg,
        version: Option<Arg>,
    },
    LoadEnv,
    HashFile(Arg),
    Banner(BannerAction),
}
