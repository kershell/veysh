//! Sandboxed browser WebAssembly runtime for Veysh.
//! Reuses Veysh's real lexer, AST, parser, value types, error diagnostics,
//! pure-Rust SHA-256 (`crypto`), strict TOML parser (`toml_lite`), and `help`
//! with an in-memory virtual filesystem and strict execution budgets.

#[path = "../../src/ast.rs"]
pub mod ast;
#[path = "../../src/crypto.rs"]
pub mod crypto;
#[path = "../../src/error.rs"]
pub mod error;
#[path = "../../src/help.rs"]
pub mod help;
#[path = "../../src/lexer.rs"]
pub mod lexer;
#[path = "../../src/parser.rs"]
pub mod parser;
#[path = "../../src/toml_lite.rs"]
pub mod toml_lite;
#[path = "../../src/value.rs"]
pub mod value;

pub mod sandbox;
pub mod vfs;

#[cfg(target_arch = "wasm32")]
pub mod ffi;

pub use error::{Result, VeyshError};
pub use parser::parse_program;
pub use sandbox::{EvalResponse, PlaygroundSession};
pub use vfs::Vfs;
