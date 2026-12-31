//! One function per command: arguments in, text and exit code out.

use crate::Reply;
use muthur_core::command_safety::detect_command_risks;
use muthur_core::doctor::{render_doctor, terminal_only_ready, Machine};
use muthur_core::packages::{load_package_dir, LoadedPackage};
use muthur_core::paths::{pack_dirs, pack_roots};
use muthur_core::permissions::render_known_permissions;
use muthur_core::text::{pad_end, trim};
use muthur_core::{config, status, wiki};
use muthur_tui::theme::{theme_by_id, ColorDepth, GlyphSet, THEMES};
use std::io;
use std::path::Path;

const CONFIG_USAGE: &str = "muthur config

Usage:
  muthur config show       print the resolved local configuration
  muthur config validate   check config.toml for errors and unknown keys";

const PACKAGE_USAGE: &str = "muthur package

Usage:
  muthur package list             list installed content packs
  muthur package inspect <dir>    show a package and any problems
  muthur package validate <dir>   exit 0 when the package is valid";

const PERMISSIONS_USAGE: &str = "muthur permissions

Usage:
  muthur permissions list               permissions a package may request
  muthur permissions check \"<command>\"  show why a shell command needs confirmation";

const SHELL_USAGE: &str = "muthur shell

The full-screen text interface, laid out like the desktop edition: real shells
in tabs and split panes, the system panel, the network, the assistant, the
file manager and web pages as text. It runs on a console or in any terminal
and needs no desktop.

Usage:
  muthur shell                      start it
  muthur shell --theme <name>           theme for this run (see below)
  muthur shell --no-boot                skip the start sequence
  muthur shell --colors <16|256|full>   colours to use instead of the detected ones
  muthur shell --glyphs <plain|rich>    plain draws with console-font symbols only

Keys: Ctrl+Space opens the commands, the next key picks one.
  T new tab        W close            N P next, previous tab   1-9 go to tab
  D split right    S split down       Arrows other pane        R resize
  PgUp scroll back A ask the AI       F file manager           G web tab
  B panels on, off M theme            Q power menu             Esc cancel
  Ctrl+Space twice sends Ctrl+Space to the program in the pane.";

const WIKI_USAGE: &str = "muthur wiki

Usage:
  muthur wiki search <words>   search the offline archive
  muthur wiki open <title>     print one entry in full
  muthur wiki <words>          same as search";

/// The subcommand, or an empty string when the usage was asked for.
fn subcommand(args: &[String]) -> &str {
    match args.first().map(String::as_str) {
        None | Some("--help" | "-h") => "",
        Some(name) => name,
    }
}

fn unknown(command: &str, sub: &str) -> Reply {
    Reply::error(format!(
        "Unknown {command} command: {sub}\n\
         Run `muthur {command} --help` for available {command} commands."
    ))
}

fn unreadable(error: io::Error) -> Reply {
    Reply::error(format!("muthur: cannot read {error}"))
}

/// Starts the full-screen interface and returns when it ends.
pub fn shell(args: &[String]) -> Reply {
    let mut options = muthur_tui::Options::default();
    let themes = || {
        let names: Vec<&str> = THEMES.iter().map(|theme| theme.id).collect();
        names.join(" ")
    };
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            "--help" | "-h" => return Reply::ok(format!("{SHELL_USAGE}\n\nThemes: {}", themes())),
            "--no-boot" => {
                options.no_boot = true;
                continue;
            }
            _ => {}
        }
        let value = args.next();
        match (arg, value) {
            ("--theme", Some(name)) => match theme_by_id(name) {
                Some(theme) => options.theme = Some(theme),
                None => {
                    return Reply::error(format!(
                        "muthur shell: there is no theme \"{name}\". Themes: {}",
                        themes()
                    ))
                }
            },
            ("--theme", None) => {
                return Reply::error(format!("muthur shell: --theme needs a name: {}", themes()))
            }
            ("--colors", Some("16")) => options.colors = Some(ColorDepth::Ansi16),
            ("--colors", Some("256")) => options.colors = Some(ColorDepth::Ansi256),
            ("--colors", Some("full")) => options.colors = Some(ColorDepth::TrueColor),
            ("--glyphs", Some("plain")) => options.glyphs = Some(GlyphSet::Plain),
            ("--glyphs", Some("rich")) => options.glyphs = Some(GlyphSet::Rich),
            ("--colors" | "--glyphs", _) => {
                return Reply::error(format!(
                    "muthur shell: {arg} needs one of the values in `muthur shell --help`"
                ))
            }
            _ => {
                return Reply::error(format!(
                    "Unknown shell option: {arg}\nRun `muthur shell --help` for the options."
                ))
            }
        }
    }
    match muthur_tui::run(options) {
        Ok(()) => Reply::default(),
        Err(error) => Reply::error(format!("muthur shell: {error}")),
    }
}

pub fn status() -> Reply {
    Reply::ok(status::render_status())
}

pub fn doctor() -> Reply {
    let checks = Machine::detect().check();
    let code = if terminal_only_ready(&checks) { 0 } else { 1 };
    Reply::new(code, render_doctor(&checks))
}

pub fn config(args: &[String]) -> Reply {
    match subcommand(args) {
        "" => Reply::ok(CONFIG_USAGE),
        "show" => {
            let result = config::read_config(&config::config_path());
            let code = if result.is_ok() { 0 } else { 1 };
            Reply::new(code, config::render_config(&result))
        }
        "validate" => {
            let result = config::validate_config(&config::config_path());
            let text = config::render_validation(&result);
            if result.errors.is_empty() {
                Reply::ok(text)
            } else {
                Reply::error(text)
            }
        }
        sub => unknown("config", sub),
    }
}

fn describe(package: &LoadedPackage) -> String {
    let folder = package.dir.display();
    let mut lines = Vec::new();
    match &package.manifest {
        None => lines.push(format!("Package: {folder}")),
        Some(m) => lines.push(format!("Package: {} ({}) {}", m.name, m.id, m.version)),
    }
    lines.push(format!("Folder:  {folder}"));
    if let Some(m) = &package.manifest {
        lines.push(format!("Type:    {}", m.kind));
        for (label, value) in [
            ("About:   ", &m.description),
            ("Author:  ", &m.author),
            ("License: ", &m.license),
            ("Entry:   ", &m.entrypoint),
        ] {
            if let Some(value) = value.as_ref().filter(|value| !value.is_empty()) {
                lines.push(format!("{label}{value}"));
            }
        }
        if !m.dependencies.is_empty() {
            lines.push(format!("Needs:   {}", m.dependencies.join(", ")));
        }
    }
    lines.push(format!("Files:   {}", package.file_count));
    lines.push(format!(
        "Permissions: {}",
        if package.permissions.is_empty() {
            "none".to_string()
        } else {
            package.permissions.join(", ")
        }
    ));
    lines.extend(package.errors.iter().map(|e| format!("  error: {e}")));
    lines.extend(package.warnings.iter().map(|w| format!("  warning: {w}")));
    lines.push(format!(
        "Status:  {}",
        if package.ok() { "valid" } else { "INVALID" }
    ));
    lines.join("\n")
}

fn list_packages() -> io::Result<Reply> {
    let roots = pack_roots();
    let dirs = pack_dirs(&roots)?;
    if dirs.is_empty() {
        let searched = if roots.is_empty() {
            " Searched: MUTHUR_PACKS_DIR, ~/.local/share/muthur/packs, /usr/local/share/muthur/packs, /usr/share/muthur/packs"
        } else {
            ""
        };
        return Ok(Reply::ok(format!("No content packs installed.{searched}")));
    }
    let mut lines = Vec::new();
    for dir in dirs {
        let package = load_package_dir(&dir)?;
        let folder = dir.display().to_string();
        let (id, kind, version) = match &package.manifest {
            Some(m) => (m.id.as_str(), m.kind.as_str(), m.version.as_str()),
            None => (folder.as_str(), "?", ""),
        };
        lines.push(format!(
            "{} {} {} {version}  {folder}",
            if package.ok() { ' ' } else { '!' },
            pad_end(id, 24),
            pad_end(kind, 8)
        ));
    }
    Ok(Reply::ok(lines.join("\n")))
}

pub fn package(args: &[String]) -> Reply {
    let sub = subcommand(args);
    match sub {
        "" => return Reply::ok(PACKAGE_USAGE),
        "list" => return list_packages().unwrap_or_else(unreadable),
        "inspect" | "validate" => {}
        _ => return unknown("package", sub),
    }
    let Some(target) = args.get(1).filter(|target| !target.is_empty()) else {
        return Reply::error(format!("Usage: muthur package {sub} <dir>"));
    };
    let package = match load_package_dir(Path::new(target)) {
        Ok(package) => package,
        Err(error) => return unreadable(error),
    };
    match &package.manifest {
        _ if sub == "inspect" => Reply::new(if package.ok() { 0 } else { 1 }, describe(&package)),
        Some(m) if package.ok() => Reply::ok(format!("Package OK: {} {}", m.id, m.version)),
        _ => {
            let mut lines = vec![format!("Package INVALID: {target}")];
            lines.extend(package.errors.iter().map(|e| format!("  error: {e}")));
            Reply::error(lines.join("\n"))
        }
    }
}

pub fn permissions(args: &[String]) -> Reply {
    match subcommand(args) {
        "" => Reply::ok(PERMISSIONS_USAGE),
        "list" => Reply::ok(render_known_permissions()),
        "check" => {
            let command = args[1..].join(" ");
            let command = trim(&command);
            if command.is_empty() {
                return Reply::error("Usage: muthur permissions check \"<command>\"");
            }
            let risks = detect_command_risks(command);
            if risks.is_empty() {
                return Reply::ok(format!("No risks found: {command}"));
            }
            let mut lines = vec![format!("Needs confirmation: {command}")];
            lines.extend(risks.iter().map(|risk| format!("  - {risk}")));
            Reply::new(2, lines.join("\n"))
        }
        sub => unknown("permissions", sub),
    }
}

pub fn wiki(args: &[String]) -> Reply {
    let sub = subcommand(args);
    if sub.is_empty() {
        return Reply::ok(WIKI_USAGE);
    }
    let entries = match pack_dirs(&pack_roots()).and_then(|dirs| wiki::load_entries(&dirs)) {
        Ok(entries) => entries,
        Err(error) => return unreadable(error),
    };
    if entries.is_empty() {
        return Reply::error(
            "The offline archive is empty: no content packs with wiki data are installed.\n\
             Install packs with the MUTHUR installer, or point MUTHUR_PACKS_DIR at a packs folder.",
        );
    }

    if sub == "open" {
        let title = args[1..].join(" ");
        return match wiki::find(&entries, &title) {
            None => Reply::error(format!("No entry matches: {title}")),
            Some(entry) => Reply::ok(format!(
                "{}\n{} | {} | pack {}\n\n{}",
                entry.title, entry.category, entry.source, entry.pack, entry.text
            )),
        };
    }

    let words = if sub == "search" { &args[1..] } else { args };
    let query = words.join(" ");
    let hits = wiki::search(&entries, &query, 10);
    if hits.is_empty() {
        return Reply::new(
            1,
            format!("No results for \"{query}\" in {} entries.", entries.len()),
        );
    }
    let mut lines = Vec::new();
    for hit in &hits {
        lines.push(format!("{}  [{}]", hit.entry.title, hit.entry.category));
        lines.push(format!("  {}", hit.snippet));
    }
    lines.push(format!(
        "\n{} result(s). Read one with: muthur wiki open \"<title>\"",
        hits.len()
    ));
    Reply::ok(lines.join("\n"))
}
