//! `muthur shell` as a user meets it: the real program on a terminal of its
//! own. The test is that terminal: it types, reads the screen with the same
//! emulator the panes use, and checks what state it is left in.

use muthur_tui::screen::Screen;
use muthur_tui::theme::MOTHER;
use portable_pty::{native_pty_system, Child, CommandBuilder, PtySize};
use std::io::{Read, Write};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

struct Terminal {
    screen: Screen,
    /// Everything the program wrote, as bytes.
    written: Vec<u8>,
    output: Receiver<Vec<u8>>,
    input: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    // Dropping it hangs up the terminal.
    _master: Box<dyn portable_pty::MasterPty + Send>,
}

impl Terminal {
    /// Starts `muthur shell` on a terminal of that size and type. Afterwards
    /// the same terminal reports the exit code and its own settings.
    fn start(columns: u16, rows: u16, term: &str) -> Terminal {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows,
                cols: columns,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("a terminal");
        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", "\"$MUTHUR\" shell; echo \"exit=$?\"; stty -a"]);
        command.env("MUTHUR", env!("CARGO_BIN_EXE_muthur"));
        command.env("TERM", term);
        command.env_remove("COLORTERM");
        command.env("SHELL", "/bin/sh");
        command.env("PS1", "ready> ");
        command.env_remove("ENV");
        command.cwd("/");
        let child = pair
            .slave
            .spawn_command(command)
            .expect("the program starts");
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().expect("a reader");
        let (sender, output) = channel();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 8192];
            while let Ok(read) = reader.read(&mut buffer) {
                if read == 0 || sender.send(buffer[..read].to_vec()).is_err() {
                    break;
                }
            }
        });
        Terminal {
            screen: Screen::new(columns, rows, MOTHER.text, MOTHER.background),
            written: Vec::new(),
            output,
            input: pair.master.take_writer().expect("a writer"),
            child,
            _master: pair.master,
        }
    }

    fn text(&self) -> String {
        self.screen.text()
    }

    /// Reads output until `done` accepts the screen, for 20 seconds at most.
    fn wait(&mut self, what: &str, done: impl Fn(&str) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done(&self.text()) {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.output.recv_timeout(left) {
                Ok(bytes) => {
                    self.screen.feed(&bytes);
                    self.written.extend_from_slice(&bytes);
                    // The program may ask the terminal questions.
                    let answers = self.screen.take_answers();
                    let _ = self.input.write_all(&answers);
                }
                Err(_) => panic!("timed out waiting for {what}:\n{}", self.text()),
            }
        }
    }

    fn send(&mut self, keys: &str) {
        self.input
            .write_all(keys.as_bytes())
            .expect("the program reads");
        self.input.flush().expect("the program reads");
    }

    /// Waits for the program to end and checks that the terminal is usable:
    /// back on its first screen, cursor shown, input by the line and echoed.
    fn expect_restored(&mut self, exit: &str) {
        self.wait("the program to end", |screen| screen.contains(exit));
        self.wait("the terminal settings", |screen| screen.contains("isig"));
        let text = self.text();
        let settings: Vec<&str> = text.split([' ', '\n', ';']).collect();
        for setting in ["icanon", "echo", "isig", "icrnl", "opost"] {
            assert!(settings.contains(&setting), "{setting} is off:\n{text}");
        }
        assert!(
            !self.screen.full_screen_program(),
            "still on the second screen"
        );
        assert!(self.screen.cursor().is_some(), "the cursor stayed hidden");
        assert!(
            !text.contains("MUTHUR"),
            "the interface was left on the screen:\n{text}"
        );
        let _ = self.child.wait();
    }

    fn contains(&self, needle: &[u8]) -> bool {
        self.written
            .windows(needle.len())
            .any(|window| window == needle)
    }
}

/// Process ids whose parent is `parent`.
fn children_of(parent: u32) -> Vec<u32> {
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    processes
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| {
            // "pid (name) state parent ...": the name may contain anything.
            std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .ok()
                .and_then(|stat| {
                    let after_name = stat.rsplit_once(") ")?.1.to_string();
                    after_name.split(' ').nth(1)?.parse::<u32>().ok()
                })
                == Some(parent)
        })
        .collect()
}

/// True while the process runs; a zombie has ended.
fn alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| Some(stat.rsplit_once(") ")?.1.starts_with('Z')))
        == Some(false)
}

#[test]
fn it_starts_hosts_shells_and_gives_the_terminal_back() {
    let mut terminal = Terminal::start(120, 40, "xterm-256color");
    terminal.wait("the interface and its first prompt", |screen| {
        screen.contains(" MUTHUR ") && screen.contains("ready>")
    });
    assert!(
        terminal.contains(b"\x1b[?1049h"),
        "it takes a screen of its own"
    );

    terminal.send("echo via-terminal-$((6*7))\r");
    terminal.wait("the shell to answer", |screen| {
        screen.contains("│via-terminal-42")
    });

    // Ctrl+Space, D: a second shell beside the first.
    terminal.send("\0d");
    terminal.wait("the second shell", |screen| {
        screen.matches("ready>").count() >= 3
    });
    terminal.send("echo right-$((2+3))\r");
    terminal.wait("the second shell to answer", |screen| {
        screen
            .lines()
            .any(|line| line.contains('│') && line.ends_with("right-5"))
    });

    // Ctrl+Space, Q asks; Y leaves.
    terminal.send("\0q");
    terminal.wait("the question", |screen| {
        screen.contains("Close all 2 shells and leave MUTHUR?")
    });
    terminal.send("y");
    terminal.expect_restored("exit=0");
}

#[test]
fn a_signal_ends_it_and_its_shells_cleanly() {
    let mut terminal = Terminal::start(100, 30, "xterm-256color");
    terminal.wait("the first prompt", |screen| screen.contains("ready>"));
    let launcher = terminal.child.process_id().expect("a process id");
    let muthur = children_of(launcher);
    assert_eq!(muthur.len(), 1, "the launcher runs muthur");
    let shells = children_of(muthur[0]);
    assert_eq!(shells.len(), 1, "muthur runs one shell");

    let stopped = std::process::Command::new("/bin/sh")
        .args(["-c", &format!("kill -TERM {}", muthur[0])])
        .status()
        .expect("kill runs");
    assert!(stopped.success());
    terminal.expect_restored("exit=0");

    let deadline = Instant::now() + Duration::from_secs(10);
    while alive(shells[0]) {
        assert!(
            Instant::now() < deadline,
            "the shell outlived the interface"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The numbers of every colour and attribute command in `written`.
fn colour_commands(written: &[u8]) -> Vec<Vec<u16>> {
    let text = String::from_utf8_lossy(written);
    text.split("\x1b[")
        .skip(1)
        .filter_map(|rest| {
            let end =
                rest.find(|character: char| !character.is_ascii_digit() && character != ';')?;
            (rest[end..].starts_with('m')).then(|| {
                rest[..end]
                    .split(';')
                    .map(|number| number.parse().unwrap_or(0))
                    .collect()
            })
        })
        .collect()
}

/// On the Linux console the program may only send what that console shows
/// correctly: its 16 colours, 8 of them as backgrounds, and no bold, dim,
/// italic or underline, which it would show as other colours.
#[test]
fn the_plain_console_is_sent_only_what_it_can_show() {
    let mut terminal = Terminal::start(110, 30, "linux");
    terminal.wait("the first prompt", |screen| screen.contains("ready>"));
    terminal.send(concat!(
        "printf '\\033[38;2;255;120;0mORANGE \\033[48;5;196mON-RED\\033[0m ",
        "\\033[1;4;3;32mBOLD\\033[0m \\033[7mREVERSE\\033[0m done-%s\\n' $((3*3))\r"
    ));
    terminal.wait("the colours", |screen| screen.contains("REVERSE done-9"));
    terminal.wait("the panel", |screen| screen.contains("PROCESSES"));
    terminal.send("\0");
    terminal.wait("the commands", |screen| screen.contains("T new tab"));

    let commands = colour_commands(&terminal.written);
    assert!(commands.len() > 20, "colours are used at all: {commands:?}");
    for command in &commands {
        // One command may set several things: text colour, then background.
        let mut numbers = command.as_slice();
        while !numbers.is_empty() {
            let (allowed, used) = match numbers {
                [38, 5, color, ..] => (*color < 16, 3),
                [48, 5, color, ..] => (*color < 8, 3),
                // Everything off, default text colour, default background.
                [0 | 39 | 49, ..] => (true, 1),
                _ => (false, 1),
            };
            assert!(allowed, "the console got ESC[{command:?}m");
            numbers = &numbers[used..];
        }
    }
    // Symbols: lines, blocks and arrows of the console font, or plain ASCII.
    let font = "─│█░▒↓↑";
    for character in terminal.text().chars() {
        assert!(
            character.is_ascii() || font.contains(character),
            "the console got {character:?}"
        );
    }

    // Still in command mode from above, so Q alone asks to leave.
    terminal.send("q");
    terminal.wait("the question", |screen| screen.contains("leave MUTHUR?"));
    terminal.send("y");
    terminal.expect_restored("exit=0");
    // That console has no second screen, so the first one is wiped instead.
    assert!(terminal.contains(b"\x1b[2J"));
}

#[test]
fn without_a_terminal_it_says_so_and_changes_nothing() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_muthur"))
        .arg("shell")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("muthur runs");
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, b"");
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.starts_with("muthur shell: the interface needs a terminal"),
        "{message}"
    );
}

#[test]
fn wrong_options_are_refused_before_the_screen_is_touched() {
    for arguments in [
        ["shell", "--colors", "7"],
        ["shell", "--glyphs", ""],
        ["shell", "--fast", "x"],
    ] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_muthur"))
            .args(arguments)
            .output()
            .expect("muthur runs");
        assert_eq!(output.status.code(), Some(1), "{arguments:?}");
        assert_eq!(output.stdout, b"", "{arguments:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("muthur shell --help"));
    }
}
