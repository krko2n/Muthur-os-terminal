const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Usage and summary of every command.
pub const COMMANDS: [(&str, &str); 12] = [
    (
        "shell",
        "the full-screen interface: shells in tabs and panes",
    ),
    ("status", "host, memory, uptime and terminal-only readiness"),
    ("doctor", "check this machine for everything MUTHUR needs"),
    ("config show", "print the resolved configuration"),
    (
        "config validate",
        "check config.toml for errors and unknown keys",
    ),
    ("package list", "list installed content packs"),
    ("package inspect <dir>", "show a package and any problems"),
    ("package validate <dir>", "exit 0 when a package is valid"),
    ("permissions list", "permissions a package may request"),
    (
        "permissions check \"<cmd>\"",
        "show why a shell command needs confirmation",
    ),
    ("wiki search <words>", "search the offline archive"),
    ("wiki open <title>", "print one archive entry"),
];

pub fn render_version() -> String {
    format!("muthur {VERSION}")
}

pub fn render_help() -> String {
    let width = COMMANDS
        .iter()
        .map(|(usage, _)| usage.len())
        .max()
        .unwrap_or(0);
    let commands: Vec<String> = COMMANDS
        .iter()
        .map(|(usage, summary)| format!("  {usage:width$}  {summary}"))
        .collect();
    format!(
        "muthur {VERSION}

Usage:
  muthur                 open the MUTHUR desktop, or show this help without one
  muthur <command>       run a terminal-only command
  muthur --version

Commands:
{}

Aliases: info, sysinfo -> status; conf, settings -> config show;
         perms -> permissions list; pkg -> package; check -> doctor

Planned: exec

GUI, AI, cloud, and network access are optional. Every command works offline.",
        commands.join("\n")
    )
}
