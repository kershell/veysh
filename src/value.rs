use crate::error::{Result, VeyshError};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Str(String),
    Int(i64),
    Bool(bool),
    List(Vec<Value>),
    Null,
}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Str(_) => "string",
            Self::Int(_) => "integer",
            Self::Bool(_) => "boolean",
            Self::List(_) => "list",
            Self::Null => "null",
        }
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Int(n) => *n != 0,
            Self::Str(s) => !s.is_empty(),
            Self::List(items) => !items.is_empty(),
            Self::Null => false,
        }
    }

    pub fn display_text(&self) -> String {
        match self {
            Self::Str(s) => s.clone(),
            Self::Int(n) => n.to_string(),
            Self::Bool(b) => b.to_string(),
            Self::List(items) => {
                let inner: Vec<String> = items.iter().map(Value::display_text).collect();
                inner.join("\n")
            }
            Self::Null => String::new(),
        }
    }

    pub fn repr(&self) -> String {
        match self {
            Self::Str(s) => format!("\"{}\"", s.replace('"', "\"\"")),
            Self::Int(n) => n.to_string(),
            Self::Bool(b) => b.to_string(),
            Self::List(items) => {
                let inner: Vec<String> = items.iter().map(Value::repr).collect();
                format!("[{}]", inner.join(", "))
            }
            Self::Null => "null".into(),
        }
    }

    pub fn as_int(&self) -> Result<i64> {
        match self {
            Self::Int(n) => Ok(*n),
            Self::Str(s) => s
                .trim()
                .parse::<i64>()
                .map_err(|_| VeyshError::runtime(format!("expected integer, got string \"{s}\""))),
            other => Err(VeyshError::runtime(format!(
                "expected integer, got {}",
                other.type_name()
            ))),
        }
    }

    pub fn as_arg_string(&self) -> String {
        match self {
            Self::Str(s) => s.clone(),
            Self::Int(n) => n.to_string(),
            Self::Bool(b) => b.to_string(),
            Self::List(items) => items
                .iter()
                .map(Value::display_text)
                .collect::<Vec<_>>()
                .join(" "),
            Self::Null => String::new(),
        }
    }

    pub fn to_lines(&self) -> Vec<String> {
        match self {
            Self::List(items) => items.iter().map(Value::display_text).collect(),
            Self::Str(s) => s.lines().map(str::to_string).collect(),
            Self::Null => Vec::new(),
            other => vec![other.display_text()],
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.display_text())
    }
}
