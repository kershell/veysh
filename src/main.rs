#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;
use veysh::highlight::{colors_enabled, highlight_script};
use veysh::history::History;
use veysh::repl::run_repl_with_banner;
use veysh::ui::{detect_term_size, format_error_message, render_welcome_screen, BannerMode};
use veysh::{contextual_help, parse_program, Shell, Value, HELP, VERSION};

fn is_existing_file(p: &str) -> bool {
    Path::new(p).is_file()
}

fn entry() -> veysh::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let history = History::default_path()
        .map(History::load)
        .unwrap_or_else(History::in_memory);
    let mut shell = Shell::new(env::current_dir()?)?.with_history(history);
    let stdout = io::stdout();
    let mut out = stdout.lock();

    match args.as_slice() {
        [a] if a == "--version" || a == "-V" => {
            writeln!(
                out,
                "veysh {VERSION} ({}/{})",
                env::consts::OS,
                env::consts::ARCH
            )?;
            Ok(())
        }
        [a] if a == "--help" || a == "-h" => {
            writeln!(
                out,
                "Usage:\n  veysh [--banner|--no-banner]       Start interactive shell\n  veysh -c COMMAND                   Run command string\n  veysh FILE.vey [ARGS...]           Execute script file\n  veysh init [--name N] [--apply]    Create starter veysh.toml manifest\n  veysh doctor                       Check workspace manifest, tools & versions\n  veysh setup [--apply] [--trust] [--install]\n                                     Preview or apply workspace setup\n  veysh trust | untrust              Trust or revoke current veysh.toml SHA-256\n  veysh tasks                        List tasks from veysh.toml\n  veysh task NAME [--preview] [--trust]\n                                     Preview or run a named task\n  veysh hash FILE                    Compute SHA-256 checksum\n  veysh --check FILE.vey             Syntax-check script without running\n  veysh --highlight FILE.vey         Syntax-highlight script file\n\n{HELP}"
            )?;
            Ok(())
        }
        [a] if a == "--banner" => {
            if io::stdin().is_terminal() && io::stdout().is_terminal() {
                run_repl_with_banner(&mut shell, BannerMode::ForceShow)
            } else {
                let size = detect_term_size();
                write!(
                    out,
                    "{}",
                    render_welcome_screen(
                        size,
                        colors_enabled() && io::stdout().is_terminal(),
                        VERSION,
                        env::consts::OS,
                        env::consts::ARCH
                    )
                )?;
                Ok(())
            }
        }
        [a] if a == "--no-banner" => run_repl_with_banner(&mut shell, BannerMode::Disable),
        [a, topic] if a == "--help" || a == "-h" => {
            write!(out, "{}", contextual_help(topic))?;
            Ok(())
        }
        [a, command] if a == "-c" || a == "--command" => shell.line(command, &mut out).map(|_| ()),
        [a, path] if a == "--check" => {
            let source = fs::read_to_string(path)?;
            let prog = parse_program(&source)?;
            writeln!(
                out,
                "OK: {path} ({} top-level statement(s))",
                prog.statements.len()
            )?;
            Ok(())
        }
        [a, path] if a == "--highlight" => {
            let source = fs::read_to_string(path)?;
            write!(out, "{}", highlight_script(&source, colors_enabled()))?;
            Ok(())
        }
        [cmd, rest @ ..] if cmd == "init" && !is_existing_file(cmd) => {
            let mut name: Option<&str> = None;
            let mut apply = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--apply" => apply = true,
                    "--name" => {
                        i += 1;
                        let val = rest.get(i).ok_or_else(|| {
                            veysh::VeyshError::syntax("missing value after '--name'")
                        })?;
                        name = Some(val.as_str());
                    }
                    other if other.starts_with("--") => {
                        return Err(veysh::VeyshError::syntax(format!(
                            "unknown flag '{other}' for 'init'"
                        ))
                        .with_hint("supported flags: --name NAME, --apply"));
                    }
                    other if name.is_none() => name = Some(other),
                    other => {
                        return Err(veysh::VeyshError::syntax(format!(
                            "unexpected argument '{other}' for 'init'"
                        )));
                    }
                }
                i += 1;
            }
            shell.exec_init(name, apply, &mut out)
        }
        [cmd] if cmd == "doctor" && !is_existing_file(cmd) => {
            let healthy = shell.run_doctor_report(&mut out)?;
            if healthy {
                Ok(())
            } else {
                Err(veysh::VeyshError::runtime("workspace doctor found issues"))
            }
        }
        [cmd, rest @ ..] if cmd == "setup" && !is_existing_file(cmd) => {
            let mut apply = false;
            let mut trust = false;
            let mut install = false;
            for arg in rest {
                match arg.as_str() {
                    "--apply" => apply = true,
                    "--trust" => trust = true,
                    "--install" => install = true,
                    other => {
                        return Err(veysh::VeyshError::syntax(format!(
                            "unknown flag '{other}' for 'setup'"
                        ))
                        .with_hint("supported flags: --apply, --trust, --install"));
                    }
                }
            }
            shell.exec_setup(apply, trust, install, &mut out)
        }
        [cmd] if (cmd == "trust" || cmd == "untrust" || cmd == "tasks") && !is_existing_file(cmd) => {
            shell.line(cmd, &mut out).map(|_| ())
        }
        [cmd, rest @ ..] if cmd == "task" && !is_existing_file(cmd) => {
            let Some((name, flags)) = rest.split_first() else {
                return Err(veysh::VeyshError::syntax(
                    "usage: veysh task NAME [--preview] [--trust]",
                ));
            };
            let mut preview = false;
            let mut trust = false;
            for flag in flags {
                match flag.as_str() {
                    "--preview" => preview = true,
                    "--trust" => trust = true,
                    other => {
                        return Err(veysh::VeyshError::syntax(format!(
                            "unknown flag '{other}' for 'task'"
                        ))
                        .with_hint("supported flags: --preview, --trust"));
                    }
                }
            }
            shell.exec_task(name, preview, trust, &mut out)
        }
        [cmd, path] if cmd == "hash" && !is_existing_file(cmd) => {
            let hex = veysh::crypto::sha256_file_hex(Path::new(path))?;
            writeln!(out, "{hex}  {path}")?;
            Ok(())
        }
        [path, script_args @ ..] if !path.starts_with('-') => {
            let source = fs::read_to_string(path)?;
            shell.set_var(
                "ARGS",
                Value::List(script_args.iter().cloned().map(Value::Str).collect()),
            );
            shell.script(&source, &mut out)
        }
        [] => run_repl_with_banner(&mut shell, BannerMode::AutoFirstLaunch),
        _ => Err(veysh::VeyshError::syntax(
            "usage: veysh [--banner|--no-banner] | veysh -c COMMAND | veysh FILE.vey [ARGS...] | veysh init|doctor|setup|trust|tasks|task|hash | veysh --check FILE.vey",
        )),
    }
}

fn main() -> ExitCode {
    match entry() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let use_color = colors_enabled() && io::stderr().is_terminal();
            eprintln!("{}", format_error_message(&e, use_color));
            ExitCode::FAILURE
        }
    }
}
