//! A crash must not leave the terminal unusable. The test runs a small
//! program on a terminal of its own, lets it take the screen and panic, and
//! then asks that terminal for its settings.

use muthur_tui::terminal::TerminalGuard;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::Read;
use std::sync::mpsc::channel;
use std::time::Duration;

const CRASH: &str = "MUTHUR_TEST_CRASH_ON_PURPOSE";

/// Not a test of its own: the program the test below starts.
#[test]
fn crash_on_purpose() {
    if std::env::var_os(CRASH).is_none() {
        return;
    }
    let _guard = TerminalGuard::enter().expect("a terminal");
    panic!("crashing on purpose");
}

#[test]
fn a_crash_gives_the_terminal_back() {
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("a terminal");
    let mut command = CommandBuilder::new("/bin/sh");
    let script = "\"$SELF\" --exact crash_on_purpose --nocapture; echo \"exit=$?\"; stty -a";
    command.args(["-c", script]);
    command.env("SELF", std::env::current_exe().expect("this program"));
    command.env(CRASH, "1");
    command.env("TERM", "xterm-256color");
    let mut child = pair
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
    let mut written = String::new();
    while !written.contains("isig") {
        let bytes = output
            .recv_timeout(Duration::from_secs(30))
            .unwrap_or_else(|_| panic!("timed out, got:\n{written}"));
        written.push_str(&String::from_utf8_lossy(&bytes));
    }
    let _ = child.wait();

    let (before, after) = written
        .split_once("crashing on purpose")
        .expect("the panic is reported");
    assert!(
        before.contains("\x1b[?1049h"),
        "it took the screen first:\n{written}"
    );
    // The screen is given back before the report, so the report can be read.
    assert!(
        before.contains("\x1b[?1049l"),
        "the second screen was left:\n{written}"
    );
    assert!(
        before.contains("\x1b[?25h"),
        "the cursor is shown again:\n{written}"
    );
    assert!(
        after.contains("exit=101"),
        "it ended as a crash:\n{written}"
    );
    let settings: Vec<&str> = after.split([' ', '\n', '\r', ';']).collect();
    for setting in ["icanon", "echo", "isig", "icrnl", "opost"] {
        assert!(settings.contains(&setting), "{setting} is off:\n{written}");
    }
}
