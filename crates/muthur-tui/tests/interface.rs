//! The interface with real shells: keys go in as events, and the tests read
//! the screen it draws. Only the terminal underneath is missing.

use muthur_tui::app::{App, AppEvent};
use muthur_tui::keys::{Confirm, Mode};
use muthur_tui::layout::PaneId;
use muthur_tui::theme::{Capabilities, ColorDepth, GlyphSet};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_core::style::{Color, Modifier};
use ratatui_crossterm::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use std::sync::mpsc::{sync_channel, Receiver};
use std::sync::Once;
use std::time::{Duration, Instant};

const CONSOLE: Capabilities = Capabilities {
    depth: ColorDepth::Ansi16,
    glyphs: GlyphSet::Plain,
};
const KMSCON: Capabilities = Capabilities {
    depth: ColorDepth::TrueColor,
    glyphs: GlyphSet::Rich,
};

/// The same plain shell and prompt on every machine.
fn plain_shell() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::env::set_var("SHELL", "/bin/sh");
        std::env::set_var("PS1", "ready> ");
        std::env::remove_var("ENV");
    });
}

struct Interface {
    app: App,
    queue: Receiver<AppEvent>,
    area: Rect,
}

impl Interface {
    fn start(width: u16, height: u16, capabilities: Capabilities) -> Interface {
        plain_shell();
        let (events, queue) = sync_channel(64);
        let area = Rect::new(0, 0, width, height);
        let app = App::new(events, capabilities, area).expect("the first shell starts");
        let mut interface = Interface { app, queue, area };
        interface.wait("the first prompt", |it| {
            it.focused_text().contains("ready>")
        });
        interface
    }

    /// Lets the interface work until `done`, for ten seconds at most.
    fn wait(&mut self, what: &str, done: impl Fn(&Interface) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(self) {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.queue.recv_timeout(left.min(Duration::from_millis(50))) {
                Ok(event) => self.app.handle(event),
                Err(_) if Instant::now() < deadline => {}
                Err(_) => panic!(
                    "timed out waiting for {what}:\n{}",
                    self.screen().join("\n")
                ),
            }
        }
    }

    fn press(&mut self, key: KeyEvent) {
        self.app.handle(AppEvent::Input(Event::Key(key)));
    }

    fn key(&mut self, code: KeyCode) {
        self.press(KeyEvent::new(code, KeyModifiers::NONE));
    }

    /// Ctrl+Space, then `key`.
    fn command(&mut self, code: KeyCode) {
        self.press(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
        self.key(code);
    }

    fn letter_command(&mut self, letter: char) {
        self.command(KeyCode::Char(letter));
    }

    /// Types a line and presses Enter.
    fn run(&mut self, line: &str) {
        for character in line.chars() {
            self.key(KeyCode::Char(character));
        }
        self.key(KeyCode::Enter);
    }

    fn focused(&self) -> PaneId {
        self.app.focused().expect("a pane has the focus")
    }

    fn text_of(&self, pane: PaneId) -> String {
        self.app
            .pane_text(pane)
            .map(|(text, _)| text)
            .unwrap_or_default()
    }

    fn size_of(&self, pane: PaneId) -> (u16, u16) {
        self.app.pane_text(pane).expect("the pane exists").1
    }

    fn focused_text(&self) -> String {
        self.app
            .focused()
            .map(|pane| self.text_of(pane))
            .unwrap_or_default()
    }

    fn draw(&self) -> (Buffer, Option<(u16, u16)>) {
        let mut buffer = Buffer::empty(self.area);
        let cursor = self.app.render(&mut buffer);
        (buffer, cursor)
    }

    /// The rows of the whole screen as text.
    fn screen(&self) -> Vec<String> {
        let (buffer, _) = self.draw();
        (0..self.area.height)
            .map(|y| {
                (0..self.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    /// Asks the shell in the focused pane for its size and waits for the
    /// answer to be the size of the pane.
    fn shell_knows_its_size(&mut self) {
        let pane = self.focused();
        let (columns, rows) = self.size_of(pane);
        self.run("stty size");
        // And for the next prompt: what is typed before the prompt arrives
        // is shown in front of it, and the cursor is not yet behind it.
        let answer = format!("\n{rows} {columns}\nready>");
        self.wait(&format!("stty size to say {rows} {columns}"), |it| {
            it.text_of(pane).contains(&answer)
        });
    }
}

#[test]
fn a_real_shell_runs_in_the_first_tab() {
    let mut it = Interface::start(80, 25, CONSOLE);
    assert_eq!((it.app.tab_count(), it.app.panes().len()), (1, 1));
    // 80 columns: no panel; the shell has everything but three lines.
    assert!(!it.app.panel_shown());
    assert_eq!(it.size_of(it.focused()), (80, 22));
    it.shell_knows_its_size();

    it.run("echo sum-$((6*7)) Příliš žluťoučký kůň");
    it.wait("the command to print", |it| {
        it.focused_text()
            .contains("\nsum-42 Příliš žluťoučký kůň\nready>")
    });

    let screen = it.screen();
    assert!(screen[0].starts_with(" MUTHUR "), "{}", screen[0]);
    assert!(screen[1].starts_with(" 1 "), "the tab bar: {}", screen[1]);
    assert!(screen.contains(&"sum-42 Příliš žluťoučký kůň".to_string()));
    assert!(
        screen[24].starts_with(" Ctrl+Space  commands"),
        "{}",
        screen[24]
    );

    // The cursor is drawn where the shell has it: after the last prompt.
    let (_, cursor) = it.draw();
    let (column, row) = cursor.expect("the cursor is shown");
    assert_eq!(column, "ready> ".len() as u16);
    assert_eq!(screen[usize::from(row)], "ready>");
}

#[test]
fn tabs_open_switch_and_close() {
    let mut it = Interface::start(80, 25, CONSOLE);
    let first = it.focused();
    it.run("echo in-tab-one");

    it.letter_command('t');
    assert_eq!((it.app.tab_count(), it.app.active_tab()), (2, 1));
    let second = it.focused();
    assert_ne!(first, second);
    it.wait("the prompt of the second tab", |it| {
        it.focused_text().contains("ready>")
    });
    it.shell_knows_its_size();
    it.run("echo in-tab-$((1+1))");
    it.wait("the second shell to answer", |it| {
        it.text_of(second).contains("\nin-tab-2\n")
    });
    assert!(
        !it.text_of(second).contains("in-tab-one"),
        "tabs have their own shells"
    );
    assert!(
        it.screen()[1].starts_with(" 1 muthur-tui   2 muthur-tui"),
        "{}",
        it.screen()[1]
    );

    it.letter_command('p');
    assert_eq!((it.app.active_tab(), it.focused()), (0, first));
    it.letter_command('n');
    assert_eq!(it.app.active_tab(), 1);
    it.letter_command('n');
    assert_eq!(it.app.active_tab(), 0, "after the last tab comes the first");
    it.letter_command('2');
    assert_eq!(it.app.active_tab(), 1);
    it.letter_command('7');
    assert_eq!(it.app.active_tab(), 1);
    assert_eq!(it.app.notice(), Some("There is no tab 7"));

    // The shell waits at its prompt, so closing needs no question.
    it.letter_command('w');
    assert_eq!((it.app.tab_count(), it.app.active_tab()), (1, 0));
    assert_eq!(it.focused(), first);
    assert!(!it.app.finished());
}

#[test]
fn panes_split_take_the_focus_in_turn_and_resize() {
    let mut it = Interface::start(81, 26, CONSOLE);
    let left = it.focused();
    it.letter_command('d');
    let right = it.focused();
    it.wait("the prompt of the right pane", |it| {
        it.text_of(right).contains("ready>")
    });
    assert_eq!(it.app.panes(), [left, right]);
    // 81 columns: 40, a line, 40. 26 rows less header, tabs, hints and title.
    assert_eq!((it.size_of(left), it.size_of(right)), ((40, 22), (40, 22)));
    it.shell_knows_its_size();

    it.letter_command('s');
    let lower = it.focused();
    it.wait("the prompt of the lower pane", |it| {
        it.text_of(lower).contains("ready>")
    });
    assert_eq!(it.app.panes(), [left, right, lower]);
    assert_eq!((it.size_of(right), it.size_of(lower)), ((40, 11), (40, 10)));
    it.shell_knows_its_size();

    // Every pane is its own shell.
    it.run("echo lower-$((1+1))");
    it.wait("the lower shell to answer", |it| {
        it.text_of(lower).contains("\nlower-2\n")
    });
    assert!(!it.text_of(right).contains("lower-2") && !it.text_of(left).contains("lower-2"));

    it.command(KeyCode::Up);
    assert_eq!(it.focused(), right);
    it.command(KeyCode::Left);
    assert_eq!(it.focused(), left);
    it.command(KeyCode::Left);
    assert_eq!(it.focused(), left, "nothing further left");
    it.command(KeyCode::Right);
    assert_eq!(it.focused(), right);

    // The screen: both titles in the first pane row, a line between them.
    let screen = it.screen();
    let titles = &screen[2];
    assert!(
        titles.starts_with("─ ") && titles.contains("│ "),
        "{titles}"
    );
    assert!(screen[3].starts_with("ready>"), "{}", screen[3]);
    assert_eq!(screen[3].chars().nth(40), Some('│'), "{}", screen[3]);

    // Resizing: the border between left and right moves, the shells follow.
    it.letter_command('r');
    assert_eq!(it.app.mode(), Mode::Resize);
    for _ in 0..6 {
        it.key(KeyCode::Left);
    }
    it.key(KeyCode::Down);
    assert_eq!(it.size_of(left), (34, 22));
    assert_eq!((it.size_of(right), it.size_of(lower)), ((46, 12), (46, 9)));
    it.key(KeyCode::Esc);
    assert_eq!(it.app.mode(), Mode::Normal);
    it.shell_knows_its_size();
    it.command(KeyCode::Left);
    it.shell_knows_its_size();

    // Closing a pane gives its space to the neighbour.
    it.command(KeyCode::Right);
    it.letter_command('w');
    assert_eq!(it.app.panes(), [left, lower]);
    assert_eq!(it.focused(), lower);
    assert_eq!(it.size_of(lower), (46, 22));
    it.shell_knows_its_size();
}

#[test]
fn a_full_screen_program_follows_the_size_of_its_pane() {
    let mut it = Interface::start(90, 30, KMSCON);
    let pane = it.focused();
    // What vim, htop and less do: take the second screen, draw by position,
    // redraw when the size changes, and give the first screen back.
    it.run(concat!(
        "sh -c 'draw() { printf \"\\033[2J\\033[3;5Hfull screen \"; stty size; }; ",
        "trap draw WINCH; trap \"printf \\\"\\033[?1049l\\\"; exit\" INT; ",
        "printf \"\\033[?1049h\"; draw; while :; do sleep 0.05; done'"
    ));
    it.wait("the program to draw", |it| {
        it.text_of(pane).contains("    full screen 27 90")
    });
    let text = it.text_of(pane);
    assert!(
        !text.contains("ready>"),
        "it has a screen of its own:\n{text}"
    );
    assert_eq!(text.lines().nth(2), Some("    full screen 27 90"));

    // The pane is halved; the program is told and draws again.
    it.letter_command('d');
    it.wait("the program to see the new size", |it| {
        it.text_of(pane).lines().nth(2) == Some("    full screen 26 45")
    });
    assert_eq!(it.size_of(pane), (45, 26));
    // And once more when the whole screen changes.
    it.app.handle(AppEvent::Input(Event::Resize(140, 40)));
    assert!(it.app.panel_shown(), "wide enough for the panel now");
    it.wait("the program to see the larger screen", |it| {
        it.text_of(pane).lines().nth(2) == Some("    full screen 36 54")
    });

    // Ctrl+C ends it, and the shell's own screen is back.
    it.command(KeyCode::Left);
    it.press(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    it.wait("the shell to come back", |it| {
        it.text_of(pane)
            .lines()
            .filter(|line| line.starts_with("ready>"))
            .count()
            == 2
    });
    assert!(!it.text_of(pane).contains("full screen 36"));
}

#[test]
fn closing_a_shell_that_runs_a_program_asks_first() {
    let mut it = Interface::start(80, 25, CONSOLE);
    let first = it.focused();
    it.letter_command('t');
    let busy = it.focused();
    it.wait("the prompt", |it| it.focused_text().contains("ready>"));
    it.run("sh -c 'echo started-$((1+1)); sleep 60'");
    it.wait("the program to start", |it| {
        it.text_of(busy).contains("\nstarted-2\n")
    });

    it.letter_command('w');
    assert_eq!(it.app.mode(), Mode::Confirm(Confirm::ClosePane));
    assert!(
        it.screen()[24].starts_with(" CLOSE  A program is running"),
        "{}",
        it.screen()[24]
    );
    assert_eq!(it.draw().1, None, "no cursor while the question is open");
    it.key(KeyCode::Char('n'));
    assert_eq!((it.app.mode(), it.app.tab_count()), (Mode::Normal, 2));

    it.letter_command('w');
    it.key(KeyCode::Char('y'));
    assert_eq!((it.app.tab_count(), it.focused()), (1, first));
}

#[test]
fn a_shell_that_exits_closes_its_pane_and_the_last_one_ends_the_interface() {
    let mut it = Interface::start(80, 25, CONSOLE);
    let first = it.focused();
    it.letter_command('d');
    let second = it.focused();
    it.wait("the second prompt", |it| {
        it.text_of(second).contains("ready>")
    });
    it.run("exit");
    it.wait("the pane to close", |it| it.app.panes() == [first]);
    assert_eq!(it.focused(), first);
    assert_eq!(it.size_of(first), (80, 22), "it has the whole tab again");
    assert!(!it.app.finished());

    it.run("exit");
    it.wait("the interface to end", |it| it.app.finished());
    assert_eq!(it.app.tab_count(), 0);
}

#[test]
fn quitting_needs_a_yes() {
    let mut it = Interface::start(80, 25, CONSOLE);
    it.letter_command('q');
    assert_eq!(it.app.mode(), Mode::Confirm(Confirm::Quit));
    it.key(KeyCode::Enter);
    assert!(!it.app.finished());
    it.letter_command('q');
    it.key(KeyCode::Char('y'));
    assert!(it.app.finished());
}

#[test]
fn old_output_can_be_read_again() {
    let mut it = Interface::start(80, 25, CONSOLE);
    it.run("i=1; while [ $i -le 60 ]; do echo line-$i; i=$((i+1)); done");
    it.wait("the lines to print", |it| {
        it.focused_text().contains("\nline-60\nready>")
    });
    assert!(!it.focused_text().contains("line-30\n"));

    it.command(KeyCode::PageUp);
    assert_eq!(it.app.mode(), Mode::Scroll);
    assert!(
        it.focused_text().contains("line-30\n"),
        "{}",
        it.focused_text()
    );
    assert!(
        it.screen()[24].starts_with(" SCROLL "),
        "{}",
        it.screen()[24]
    );
    assert_eq!(it.draw().1, None, "the cursor is further down");
    it.key(KeyCode::PageUp);
    assert!(
        it.focused_text().starts_with("ready> i=1;"),
        "{}",
        it.focused_text()
    );
    // Keys scroll now; nothing is typed into the shell.
    it.key(KeyCode::Char('x'));
    it.key(KeyCode::Esc);
    assert_eq!(it.app.mode(), Mode::Normal);
    it.wait("the newest output", |it| {
        it.focused_text().contains("\nline-60\nready>")
    });
    assert!(it.focused_text().trim_end().ends_with("ready>"));
}

#[test]
fn pasted_text_is_typed_into_the_shell() {
    let mut it = Interface::start(80, 25, CONSOLE);
    it.app.handle(AppEvent::Input(Event::Paste(
        "echo pasted-$((2+2))\n".into(),
    )));
    it.wait("the pasted command to run", |it| {
        it.focused_text().contains("\npasted-4\n")
    });
}

#[test]
fn the_panel_shows_live_readings_and_can_be_switched_off() {
    let mut it = Interface::start(120, 40, KMSCON);
    assert!(it.app.panel_shown());
    assert_eq!(it.size_of(it.focused()), (89, 37));
    // The core measures in the background; the clock tick picks it up.
    let deadline = Instant::now() + Duration::from_secs(10);
    let screen = loop {
        it.app.tick();
        let screen = it.screen().join("\n");
        if screen.contains("PROCESSES") || Instant::now() > deadline {
            break screen;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    for section in [
        "CPU",
        "MEMORY",
        "STORAGE",
        "NETWORK",
        "PROCESSES",
        "USING",
        "DOWN",
    ] {
        assert!(screen.contains(section), "no {section} in\n{screen}");
    }
    let header = screen.lines().next().unwrap();
    assert!(
        header.contains("CPU") && header.contains("RAM") && header.contains("UP "),
        "{header}"
    );

    it.letter_command('b');
    assert!(!it.app.panel_shown());
    assert_eq!(
        it.size_of(it.focused()),
        (120, 37),
        "the shell gets the room"
    );
    it.shell_knows_its_size();
    assert!(!it.screen().join("\n").contains("PROCESSES"));
    it.letter_command('b');
    assert!(it.app.panel_shown());
}

#[test]
fn a_split_is_refused_where_there_is_no_room() {
    let mut it = Interface::start(30, 8, CONSOLE);
    it.letter_command('s');
    assert_eq!(it.app.panes().len(), 1);
    assert_eq!(it.app.notice(), Some("No room to split here"));
    // Even this narrow, the reason can be read in full.
    assert!(
        it.screen()[7].starts_with(" No room to split here"),
        "{}",
        it.screen()[7]
    );
    // The next key clears the message.
    it.key(KeyCode::Char(' '));
    assert_eq!(it.app.notice(), None);
    it.letter_command('d');
    assert_eq!(it.app.panes().len(), 2, "side by side fits");

    // Nothing is drawn, and nothing breaks, on a screen that is too small.
    it.app.handle(AppEvent::Input(Event::Resize(10, 3)));
    it.area = Rect::new(0, 0, 10, 3);
    assert_eq!(it.screen(), ["MUTHUR", "needs a la", ""]);
    it.letter_command('d');
    it.letter_command('t');
    it.app.handle(AppEvent::Input(Event::Resize(80, 25)));
    it.area = Rect::new(0, 0, 80, 25);
    assert!(it.screen()[0].starts_with(" MUTHUR "));
}

/// The plain console: every cell must use one of its 16 colours on one of
/// its 8 backgrounds, no attribute it shows as a wrong colour, and no symbol
/// its font lacks, whatever the programs in the panes ask for.
#[test]
fn the_console_gets_nothing_it_cannot_show() {
    let mut it = Interface::start(110, 30, CONSOLE);
    // 24-bit and 256 colours, bold, underline, italic and reverse.
    it.run(concat!(
        "printf '\\033[38;2;255;120;0mORANGE \\033[48;5;196mON-RED\\033[0m ",
        "\\033[1;4;3;32mBOLD\\033[0m \\033[7mREVERSE\\033[0m done-%s\\n' $((3*3))"
    ));
    it.wait("the colours to print", |it| {
        it.focused_text().contains("REVERSE done-9")
    });
    it.letter_command('d');
    it.wait("the second prompt", |it| {
        it.focused_text().contains("ready>")
    });
    for _ in 0..40 {
        it.app.tick();
        if it.screen().join("\n").contains("PROCESSES") {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    it.press(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));

    let (buffer, _) = it.draw();
    let screen = it.screen().join("\n");
    assert!(
        screen.contains("ORANGE ON-RED BOLD REVERSE done-9"),
        "{screen}"
    );
    assert!(
        screen.contains("PROCESSES") && screen.contains("T new tab"),
        "{screen}"
    );
    let font = "─│█░▒↓↑";
    for y in 0..30 {
        for x in 0..110 {
            let cell = &buffer[(x, y)];
            let at = format!("{:?} at {x},{y} in\n{screen}", cell);
            assert!(
                matches!(cell.fg, Color::Indexed(0..=15)),
                "text colour of {at}"
            );
            assert!(
                matches!(cell.bg, Color::Reset | Color::Indexed(0..=7)),
                "background of {at}"
            );
            let black_on_black =
                cell.fg == Color::Indexed(0) && matches!(cell.bg, Color::Reset | Color::Indexed(0));
            assert!(
                cell.symbol() == " " || (cell.fg != cell.bg && !black_on_black),
                "unreadable {at}"
            );
            assert_eq!(cell.modifier, Modifier::empty(), "attribute of {at}");
            for character in cell.symbol().chars() {
                assert!(
                    character.is_ascii() || font.contains(character),
                    "symbol of {at}"
                );
            }
        }
    }
}
