use std::fmt;

pub type Result<T> = std::result::Result<T, VeyshError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Syntax,
    Runtime,
    Io,
    Security,
    Package,
    Network,
    Archive,
}

impl ErrorKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Syntax => "syntax error",
            Self::Runtime => "error",
            Self::Io => "io error",
            Self::Security => "security error",
            Self::Package => "package error",
            Self::Network => "network error",
            Self::Archive => "archive error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VeyshError {
    pub kind: ErrorKind,
    pub message: String,
    pub line: Option<usize>,
    pub col: Option<usize>,
    pub suggestion: Option<String>,
}

impl VeyshError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            line: None,
            col: None,
            suggestion: None,
        }
    }

    pub fn syntax(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Syntax, message)
    }

    pub fn runtime(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Runtime, message)
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Io, message)
    }

    pub fn security(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Security, message)
    }

    pub fn package(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Package, message)
    }

    pub fn network(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Network, message)
    }

    pub fn archive(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Archive, message)
    }

    pub fn at(mut self, line: usize, col: usize) -> Self {
        self.line = Some(line);
        self.col = Some(col);
        self
    }

    pub fn at_line(mut self, line: usize) -> Self {
        if self.line.is_none() {
            self.line = Some(line);
        }
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.suggestion = Some(hint.into());
        self
    }
}

impl fmt::Display for VeyshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.line, self.col) {
            (Some(line), Some(col)) => {
                write!(
                    f,
                    "line {line}, col {col}: {}: {}",
                    self.kind.label(),
                    self.message
                )?;
            }
            (Some(line), None) => {
                write!(f, "line {line}: {}: {}", self.kind.label(), self.message)?;
            }
            _ => {
                write!(f, "{}: {}", self.kind.label(), self.message)?;
            }
        }
        if let Some(hint) = &self.suggestion {
            write!(f, "\n  hint: {hint}")?;
        }
        Ok(())
    }
}

impl std::error::Error for VeyshError {}

impl From<std::io::Error> for VeyshError {
    fn from(err: std::io::Error) -> Self {
        Self::io(err.to_string())
    }
}

/// Computes Levenshtein edit distance between two strings (Unicode-aware).
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

/// Finds the closest candidate within a sensible edit distance threshold.
pub fn suggest_similar<'a>(input: &str, candidates: &[&'a str]) -> Option<&'a str> {
    let lower = input.to_lowercase();
    let max_dist = match lower.chars().count() {
        0..=1 => return None,
        2..=3 => 1,
        4..=7 => 2,
        _ => 3,
    };
    candidates
        .iter()
        .copied()
        .map(|cand| (edit_distance(&lower, &cand.to_lowercase()), cand))
        .filter(|(dist, cand)| *dist > 0 && *dist <= max_dist && !cand.is_empty())
        .min_by_key(|(dist, cand)| (*dist, cand.len()))
        .map(|(_, cand)| cand)
}

pub fn format_did_you_mean(input: &str, candidates: &[&str]) -> Option<String> {
    suggest_similar(input, candidates).map(|s| format!("did you mean '{s}'?"))
}
