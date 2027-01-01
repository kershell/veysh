#![forbid(unsafe_code)]

pub mod archive;
pub mod ast;
pub mod compat;
pub mod completion;
pub mod crypto;
pub mod error;
pub mod fs_ops;
pub mod help;
pub mod highlight;
pub mod history;
pub mod interp;
pub mod lexer;
pub mod net;
pub mod packages;
pub mod parser;
pub mod repl;
pub mod sysinfo;
pub mod toml_lite;
pub mod ui;
pub mod value;
pub mod workspace;

pub use compat::{parse, Action};
pub use error::{ErrorKind, Result, VeyshError};
pub use help::{contextual_help, HELP};
pub use interp::Shell;
pub use lexer::{tokenize, words};
pub use packages::{
    detect_backend, executable_on_path, install_plan, list_installed_plan, search_plan,
    uninstall_plan, update_plan, validate_registry, version_plan, Backend, Plan, REGISTRY,
};
pub use parser::{block_depth, parse_program};
pub use value::Value;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
