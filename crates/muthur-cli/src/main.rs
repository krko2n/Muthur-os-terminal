//! `muthur`, the terminal program. It parses the command line and prints; what
//! the commands do is in `muthur_core`.

mod commands;
mod help;

use std::io::{self, Write};
use std::process::ExitCode;

/// What a command prints and the code it ends with.
#[derive(Debug, Default, PartialEq)]
pub struct Reply {
    pub out: String,
    pub err: String,
    pub code: u8,
}

impl Reply {
    pub fn ok(out: impl Into<String>) -> Self {
        Reply::new(0, out)
    }

    pub fn new(code: u8, out: impl Into<String>) -> Self {
        Reply {
            out: out.into(),
            code,
            ..Reply::default()
        }
    }

    pub fn error(err: impl Into<String>) -> Self {
        Reply {
            err: err.into(),
            code: 1,
            ..Reply::default()
        }
    }
}

/// Older and more intuitive names, accepted silently.
fn resolve_alias(args: Vec<String>) -> Vec<String> {
    let target: &[&str] = match args.first().map(String::as_str) {
        Some("info" | "sysinfo") => &["status"],
        Some("conf" | "settings") => &["config", "show"],
        Some("perms") => &["permissions", "list"],
        // On its own it lists the packs; `pkg inspect x` keeps its subcommand.
        Some("pkg") if args.len() == 1 => &["package", "list"],
        Some("pkg") => &["package"],
        Some("check") => &["doctor"],
        _ => return args,
    };
    let rest = args.into_iter().skip(1);
    target.iter().map(|s| s.to_string()).chain(rest).collect()
}

fn run(args: Vec<String>) -> Reply {
    let args = resolve_alias(args);
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str).unwrap_or_default() {
        "" | "--help" | "-h" | "help" => Reply::ok(help::render_help()),
        "--version" | "-v" | "version" => Reply::ok(help::render_version()),
        "shell" => commands::shell(rest),
        "status" => commands::status(),
        "doctor" => commands::doctor(),
        "config" => commands::config(rest),
        "package" => commands::package(rest),
        "permissions" => commands::permissions(rest),
        "wiki" => commands::wiki(rest),
        unknown => Reply::error(format!(
            "Unknown command: {unknown}\nRun `muthur --help` for available commands."
        )),
    }
}

/// A reader that has seen enough (`muthur wiki search water | head -1`) closes
/// the pipe. That is not an error.
fn print(mut stream: impl Write, text: &str) -> io::Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    match writeln!(stream, "{text}").and_then(|()| stream.flush()) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

fn main() -> ExitCode {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let reply = run(args);
    let printed = print(io::stdout().lock(), &reply.out);
    let _ = print(io::stderr().lock(), &reply.err);
    match printed {
        Ok(()) => ExitCode::from(reply.code),
        Err(error) => {
            let _ = writeln!(io::stderr(), "muthur: cannot write the output: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn old_names_keep_working_and_keep_their_arguments() {
        for (old, new) in [
            ("info", "status"),
            ("sysinfo", "status"),
            ("conf", "config show"),
            ("settings", "config show"),
            ("perms", "permissions list"),
            ("pkg", "package list"),
            ("pkg inspect x", "package inspect x"),
            ("check", "doctor"),
            ("status", "status"),
            ("", ""),
        ] {
            assert_eq!(resolve_alias(args(old)), args(new), "{old}");
        }
    }

    #[test]
    fn every_command_in_the_help_exists() {
        for (usage, _) in help::COMMANDS {
            let command = usage.split(' ').next().unwrap();
            let reply = run(vec![command.to_string(), "--help".to_string()]);
            assert!(!reply.err.contains("Unknown command"), "{usage}");
        }
    }

    #[test]
    fn a_risky_command_ends_with_code_2() {
        let check = |command: &str| run(args(&format!("permissions check {command}"))).code;
        assert_eq!(check("rm -rf /"), 2);
        assert_eq!(check("ls"), 0);
        assert_eq!(check(""), 1);
    }
}
