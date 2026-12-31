//! The interface with real shells: keys go in as events, and the tests read
//! the screen it draws. Only the terminal underneath is missing.

use muthur_tui::app::{App, AppEvent, Focus, Setup};
use muthur_tui::graphics::{Icon, Kind, Picture};
use muthur_tui::gui::Hit;
use muthur_tui::keys::{Confirm, Mode, PowerAction};
use muthur_tui::layout::PaneId;
use muthur_tui::settings::Settings;
use muthur_tui::theme::{theme_by_id, Capabilities, ColorDepth, GlyphSet, MOTHER};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_core::style::{Color, Modifier};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc::{sync_channel, Receiver};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const CONSOLE: Capabilities = Capabilities {
    depth: ColorDepth::Ansi16,
    glyphs: GlyphSet::Plain,
    pictures: false,
};
const KMSCON: Capabilities = Capabilities {
    depth: ColorDepth::TrueColor,
    glyphs: GlyphSet::Rich,
    pictures: false,
};
/// The light GUI: a screen of pixels with its own keyboard and mouse.
const PIXELS: Capabilities = Capabilities {
    depth: ColorDepth::TrueColor,
    glyphs: GlyphSet::Rich,
    pictures: true,
};

/// What the tests share: a home folder of their own and stand-ins for the
/// two services the interface talks to over the network.
struct World {
    home: PathBuf,
    /// Address of the stand-in web site and local AI.
    site: String,
}

/// Answers every request on `listener` the way the local AI and a small web
/// site would: enough of HTTP for the core's client.
fn serve(listener: TcpListener) {
    for stream in listener.incoming().flatten() {
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stream);
            let mut request = String::new();
            let mut length = 0;
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|read| read > 2) {
                if request.is_empty() {
                    request = line.clone();
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
                line.clear();
            }
            let mut body = vec![0; length];
            let _ = reader.read_exact(&mut body);
            let body = String::from_utf8_lossy(&body);
            let path = request.split(' ').nth(1).unwrap_or("/");
            let (kind, answer) = match path {
                "/api/generate" if body.contains("slow question") => {
                    // Long enough for the test to stop it.
                    std::thread::sleep(Duration::from_secs(3));
                    ("application/json", r#"{"response":"too late"}"#.to_string())
                }
                "/api/generate" if body.contains("command-line assistant") => (
                    "application/json",
                    r#"{"response":"sudo rm -rf /var/cache/old"}"#.to_string(),
                ),
                "/api/generate" => (
                    "application/json",
                    r#"{"response":"Boil it for one minute."}"#.to_string(),
                ),
                // The two feeds of the globe, as their services answer.
                "/quakes" => {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |since| since.as_millis() as i64);
                    let quake = |magnitude: f32, place: &str, minutes: i64, at: (f32, f32)| {
                        format!(
                            r#"{{"properties":{{"mag":{magnitude},"place":"{place}","time":{}}},"geometry":{{"coordinates":[{},{},10.0]}}}}"#,
                            now - minutes * 60_000,
                            at.0,
                            at.1
                        )
                    };
                    (
                        "application/json",
                        format!(
                            r#"{{"features":[{},{}]}}"#,
                            quake(4.8, "Near the stand-in coast", 50, (142.5, 38.3)),
                            quake(6.1, "Stand-in Trench", 7, (-72.4, -33.1))
                        ),
                    )
                }
                "/station" => (
                    "application/json",
                    r#"{"latitude":10.52,"longitude":-20.26,"altitude":418.4,"velocity":27580.2}"#
                        .to_string(),
                ),
                "/crew" => (
                    "text/html",
                    "<html><head><title>Crew</title></head><body><h1>Crew of the Nostromo</h1>\
                     <p>Warrant officer: <a href=\"/ripley\">Ripley</a></p></body></html>"
                        .to_string(),
                ),
                "/ripley" => (
                    "text/html",
                    "<html><head><title>Ripley</title></head><body><p>Last survivor.</p></body></html>"
                        .to_string(),
                ),
                _ => ("text/plain", "MUTHUR stand-in".to_string()),
            };
            let mut stream = reader.into_inner();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        });
    }
}

/// The same plain shell, prompt, home folder and services on every machine.
fn world() -> &'static World {
    static WORLD: OnceLock<World> = OnceLock::new();
    WORLD.get_or_init(|| {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
        let site = format!("http://{}", listener.local_addr().expect("its address"));
        std::thread::spawn(move || serve(listener));

        // In the build folder, so that nothing is left behind elsewhere.
        let home = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("muthur-tui-home");
        let _ = std::fs::remove_dir_all(&home);
        let write = |path: &str, text: &str| {
            let path = home.join(path);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
            std::fs::write(path, text).expect("a file");
        };
        write(
            ".config/muthur/config.toml",
            &format!("[ai]\nbase_url = \"{site}\"\n"),
        );
        write(
            "packs/field/wiki/water.md",
            "# Water\n\nBring water to a rolling boil for one minute before drinking.\n",
        );
        write("work/notes.txt", "airlock code 1234\n");
        write("work/src/main.rs", "fn main() {}\n");
        write("work/.hidden", "");

        std::env::set_var("SHELL", "/bin/sh");
        std::env::set_var("PS1", "ready> ");
        std::env::remove_var("ENV");
        std::env::set_var("HOME", &home);
        std::env::remove_var("XDG_CONFIG_HOME");
        std::env::remove_var("XDG_DATA_HOME");
        std::env::set_var("MUTHUR_PACKS_DIR", home.join("packs"));
        std::env::set_var("MUTHUR_ALLOW_PRIVATE_FETCH", "1");
        // An editor that shows the file and stays, without needing keys.
        std::env::set_var("EDITOR", "tail -f");
        World { home, site }
    })
}

struct Interface {
    app: App,
    queue: Receiver<AppEvent>,
    area: Rect,
}

impl Interface {
    fn start(width: u16, height: u16, capabilities: Capabilities) -> Interface {
        Interface::start_with(width, height, Setup::new(capabilities))
    }

    fn start_with(width: u16, height: u16, setup: Setup) -> Interface {
        // The globe asks the stand-in for its feeds, never the network.
        let site = &world().site;
        let setup = Setup {
            feeds: (format!("{site}/quakes"), format!("{site}/station")),
            ..setup
        };
        let (events, queue) = sync_channel(64);
        let area = Rect::new(0, 0, width, height);
        let app = App::new(events, setup, area).expect("the first shell starts");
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

    /// Waits until the screen shows `text` and returns the screen.
    fn wait_for(&mut self, text: &str) -> String {
        self.wait(text, |it| it.screen().join("\n").contains(text));
        self.screen().join("\n")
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
        // The deck takes nine of the forty lines.
        it.text_of(pane).lines().nth(2) == Some("    full screen 27 54")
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
    assert!(!it.text_of(pane).contains("full screen 27 54"));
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
fn leaving_takes_two_keys_and_any_other_key_stays() {
    let mut it = Interface::start(80, 25, CONSOLE);
    it.letter_command('q');
    assert_eq!(it.app.mode(), Mode::Power);
    assert!(it.screen()[24].starts_with(" POWER  L leave MUTHUR   P power off   R restart"));
    it.key(KeyCode::Enter);
    assert!(!it.app.finished());
    assert_eq!(it.app.mode(), Mode::Normal);
    it.letter_command('q');
    it.key(KeyCode::Char('l'));
    assert!(it.app.finished());
}

/// A power menu that only notes what it was asked to do.
fn noted_power(setup: &mut Setup) -> Arc<Mutex<Vec<PowerAction>>> {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let noted = Arc::clone(&asked);
    setup.power = Box::new(move |action| {
        noted.lock().unwrap().push(action);
        Ok(())
    });
    asked
}

#[test]
fn power_off_counts_down_and_any_key_stops_it() {
    let mut setup = Setup::new(CONSOLE);
    let asked = noted_power(&mut setup);
    let mut it = Interface::start_with(80, 25, setup);

    it.letter_command('q');
    it.key(KeyCode::Char('p'));
    assert_eq!(it.app.mode(), Mode::Countdown(PowerAction::Off));
    assert_eq!(it.screen()[24], " POWER OFF  in 5 s   any key cancels");
    // Not yet: the countdown is still running.
    let now = Instant::now();
    assert!(it.app.advance(now + Duration::from_secs(2)).is_some());
    assert!(asked.lock().unwrap().is_empty());
    it.key(KeyCode::Char('x'));
    assert_eq!(it.app.mode(), Mode::Normal);
    assert_eq!(it.app.notice(), Some("Cancelled"));
    assert_eq!(it.app.advance(now + Duration::from_secs(60)), None);
    assert!(
        asked.lock().unwrap().is_empty(),
        "a stopped countdown does nothing"
    );
    assert!(!it.focused_text().contains('x'), "the key is not typed");

    // Left alone, a restart happens when the time is up, and once.
    it.letter_command('q');
    it.key(KeyCode::Char('r'));
    assert!(it.screen()[24].starts_with(" RESTART  in 5 s"));
    assert_eq!(
        it.app.advance(Instant::now() + Duration::from_secs(6)),
        None
    );
    assert_eq!(*asked.lock().unwrap(), [PowerAction::Restart]);
    assert!(
        it.app.finished(),
        "the shells are closed before the machine goes down"
    );
}

#[test]
fn a_power_action_that_fails_is_reported_and_muthur_stays() {
    // The power menu of a test is not connected to the machine.
    let mut it = Interface::start(100, 25, CONSOLE);
    it.letter_command('q');
    it.key(KeyCode::Char('p'));
    it.app.advance(Instant::now() + Duration::from_secs(6));
    assert!(!it.app.finished());
    assert_eq!(it.app.mode(), Mode::Normal);
    assert_eq!(
        it.app.notice(),
        Some("The power menu is not connected to this machine")
    );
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
    // No line end in the paste: a shell that knows a paste from typing (bash)
    // rightly waits for Enter before it runs pasted text, others (dash) do not.
    it.app
        .handle(AppEvent::Input(Event::Paste("echo pasted-$((2+2))".into())));
    it.wait("the pasted text at the prompt", |it| {
        it.focused_text().contains("ready> echo pasted-$((2+2))")
    });
    it.key(KeyCode::Enter);
    it.wait("the pasted command to run", |it| {
        it.focused_text().contains("\npasted-4\n")
    });
}

#[test]
fn the_panel_shows_live_readings_and_can_be_switched_off() {
    let mut it = Interface::start(120, 40, KMSCON);
    assert!(it.app.panel_shown());
    // The deck with the file manager has the lowest nine lines.
    assert_eq!(it.size_of(it.focused()), (89, 28));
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
    let screen = it.screen().join("\n");
    assert!(!screen.contains("PROCESSES") && !screen.contains("FILE MANAGER"));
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

/// The screen once the core has measured.
fn measured(it: &mut Interface) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        it.app.tick();
        let screen = it.screen().join("\n");
        if screen.contains("PROCESSES") || Instant::now() > deadline {
            return screen;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_large_screen_is_laid_out_like_the_desktop_edition() {
    let mut it = Interface::start(160, 50, CONSOLE);
    assert_eq!(it.size_of(it.focused()), (92, 35));
    let screen = measured(&mut it);
    let rows: Vec<&str> = screen.lines().collect();
    let column_of = |text: &str| {
        rows.iter()
            .find_map(|row| row.find(text).map(|at| row[..at].chars().count()))
            .unwrap_or_else(|| panic!("no {text} in\n{screen}"))
    };
    // Left: the machine. Right: the network and the assistant. Below: files.
    for left in ["HARDWARE", "CPU ", "MEMORY", "STORAGE", "PROCESSES"] {
        assert!(column_of(left) < 30, "{left} is in the left panel");
    }
    assert!(column_of("NETWORK") > 124);
    assert!(column_of("MUTHUR AI") > 124);
    assert!(column_of("# goal") > 124);
    assert_eq!(
        screen.matches("NETWORK").count(),
        1,
        "the network is shown once"
    );
    assert!(rows[37].starts_with("─ FILE MANAGER ─"), "{}", rows[37]);
    assert!(rows[0].starts_with(" MUTHUR   CPU"), "{}", rows[0]);
    assert!(rows[0].contains("LIVE"));
    // The clock is drawn large above the date.
    assert!(rows[1].contains('█') && rows[7].contains("UP "), "{screen}");
    // The last line: the command key and what it is for, or an alert when
    // the machine that runs the tests is busy or full. Both are right.
    let last = rows[49];
    assert!(
        last.starts_with(" Ctrl+Space  commands") || last.starts_with(" Ctrl+Space  ALERT: "),
        "{last}"
    );

    // The same on 120 columns: no room at the right, so the network moves left.
    let mut narrower = Interface::start(120, 50, CONSOLE);
    let screen = measured(&mut narrower);
    assert!(!screen.contains("MUTHUR AI"));
    let network = screen.lines().find(|row| row.contains("NETWORK")).unwrap();
    assert!(network.find("NETWORK").unwrap() < 30, "{network}");
}

#[test]
fn the_file_manager_follows_the_shell_and_leads_it() {
    let mut it = Interface::start(120, 44, CONSOLE);
    let work = world().home.join("work");
    it.run(&format!("cd {}", work.display()));
    let screen = it.wait_for("notes.txt");
    assert!(
        screen.contains("FILE MANAGER ─ ") && screen.contains(" src/"),
        "{screen}"
    );
    assert!(!screen.contains(".hidden"));

    it.letter_command('f');
    assert_eq!(it.app.focus(), Focus::Files);
    assert!(it.screen()[43].starts_with(" FILES  Arrows move   Enter open"));
    // Typing goes to the file manager now, not to the shell.
    it.key(KeyCode::Char('h'));
    let screen = it.wait_for(".hidden");
    assert!(screen.contains(" HIDDEN "));
    assert!(!it.focused_text().contains("ready> h"));

    // Opening a folder shows it and takes the shell there.
    it.key(KeyCode::Down);
    it.key(KeyCode::Enter);
    it.wait_for("main.rs");
    it.key(KeyCode::Esc);
    assert_eq!(it.app.focus(), Focus::Tab);
    // The shell compares the folder itself and prints a short answer: the
    // path is long enough to be wrapped where the test runs deep in a tree,
    // and the answer is nowhere in what was typed.
    it.run(&format!(
        "test \"$PWD\" = '{}/src' && echo in-$((40+2))",
        work.display()
    ));
    it.wait("the shell to be in the opened folder", |it| {
        it.focused_text().contains("in-42\n")
    });

    // A second shell elsewhere: the file manager shows where the focus is.
    it.letter_command('t');
    it.wait("the second prompt", |it| {
        it.focused_text().contains("ready>")
    });
    it.run("cd /");
    it.wait_for("FILE MANAGER ─ / ─");
    it.letter_command('1');
    it.wait_for("main.rs");
}

#[test]
fn a_file_opens_in_the_editor_in_a_tab_of_its_own() {
    let mut it = Interface::start(120, 44, CONSOLE);
    let work = world().home.join("work");
    it.run(&format!("cd {}", work.display()));
    it.wait_for("notes.txt");
    it.letter_command('f');
    it.key(KeyCode::End);
    it.key(KeyCode::Enter);
    // The stand-in editor of the tests shows the file and stays.
    it.wait("the editor in a new tab", |it| {
        it.app.tab_count() == 2 && it.focused_text().contains("airlock code 1234")
    });
    assert_eq!(it.app.focus(), Focus::Tab);
    assert_eq!(it.app.active_tab(), 1);
    // The editor replaced the shell of that tab, so it closes with it.
    it.press(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    it.wait("the tab to close with the editor", |it| {
        it.app.tab_count() == 1
    });
}

#[test]
fn on_a_small_screen_the_panels_open_over_the_shell() {
    let mut it = Interface::start(80, 25, CONSOLE);
    let before = it.screen().join("\n");
    assert!(!before.contains("MUTHUR AI") && !before.contains("FILE MANAGER"));
    let size = it.size_of(it.focused());

    it.letter_command('a');
    let screen = it.screen();
    assert!(screen[2].contains("│ ─ MUTHUR AI ─"), "{}", screen[2]);
    assert!(screen[24].starts_with(" MUTHUR AI  Enter ask"));
    let (_, cursor) = it.draw();
    assert_eq!(
        cursor,
        Some((40, 23)),
        "the cursor is where the question is typed"
    );
    it.key(KeyCode::Esc);
    assert_eq!(it.app.focus(), Focus::Tab);
    assert!(!it.screen().join("\n").contains("MUTHUR AI"));

    it.letter_command('f');
    assert!(it.screen()[13].starts_with("─ FILE MANAGER ─"));
    // The same command again puts it away.
    it.letter_command('f');
    assert_eq!(it.app.focus(), Focus::Tab);
    assert_eq!(it.size_of(it.focused()), size, "the shell keeps its size");
    it.run("echo still-$((40+2))");
    it.wait("the shell to answer", |it| {
        it.focused_text().contains("still-42")
    });
}

#[test]
fn the_assistant_answers_from_the_archive_and_the_local_ai() {
    let mut it = Interface::start(160, 50, CONSOLE);
    it.wait_for("LOCAL AI READY");
    it.letter_command('a');
    assert_eq!(it.app.focus(), Focus::Ask);

    // The archive needs no AI.
    it.run("wiki water");
    let screen = it.wait_for("rolling boil");
    assert!(screen.contains("From the offline archive"), "{screen}");

    it.run("how long to boil water");
    it.wait_for("MUTHUR: Boil it for one minute.");

    // A suggested command is shown with its risks and typed nowhere.
    it.run("# clear the cache");
    let screen = it.wait_for("sudo rm -rf /var/cache/old");
    assert!(screen.contains("COMMAND RISK WARNING"), "{screen}");
    assert!(screen.contains("REVIEW BEFORE RUNNING:"), "{screen}");
    assert!(!it.focused_text().contains("rm -rf"));

    // A question can be stopped; what arrives later is not shown.
    it.run("slow question");
    it.wait_for("PROCESSING QUERY");
    it.key(KeyCode::Esc);
    assert_eq!(
        it.app.focus(),
        Focus::Ask,
        "the first Esc stops the question"
    );
    let deadline = Instant::now() + Duration::from_millis(400);
    while Instant::now() < deadline {
        if let Ok(event) = it.queue.recv_timeout(Duration::from_millis(50)) {
            it.app.handle(event);
        }
    }
    let screen = it.screen().join("\n");
    assert!(
        screen.contains("Stopped.") && !screen.contains("PROCESSING"),
        "{screen}"
    );
    assert!(
        !screen.contains("too late") && !screen.contains("cancelled"),
        "{screen}"
    );
    it.key(KeyCode::Esc);
    assert_eq!(it.app.focus(), Focus::Tab);
}

#[test]
fn a_web_tab_reads_pages_as_text_and_follows_links() {
    let mut it = Interface::start(80, 25, CONSOLE);
    it.letter_command('g');
    assert_eq!((it.app.tab_count(), it.app.active_tab()), (2, 1));
    let screen = it.screen();
    assert!(
        screen[1].contains(" 2 WEB MUTHUR Offline Manu~"),
        "{}",
        screen[1]
    );
    assert_eq!(screen[4], " MUTHUR OFFLINE MANUAL");

    // The address line has the keys: a page of the stand-in site.
    it.run(&format!("{}/crew", world().site));
    let screen = it.wait_for("CREW OF THE NOSTROMO");
    assert!(screen.contains("Warrant officer: [1] Ripley"), "{screen}");
    assert!(screen.contains(" 2 WEB Crew"), "{screen}");
    it.key(KeyCode::Tab);
    it.key(KeyCode::Enter);
    it.wait_for("Last survivor.");
    it.key(KeyCode::Backspace);
    it.wait_for("CREW OF THE NOSTROMO");

    // Commands for shells say so, and closing the tab returns to the shell.
    it.letter_command('d');
    assert_eq!(it.app.notice(), Some("Only a tab of shells can be split"));
    it.command(KeyCode::PageUp);
    assert_eq!(
        it.app.mode(),
        Mode::Normal,
        "a page is scrolled with its own keys"
    );
    it.letter_command('w');
    assert_eq!((it.app.tab_count(), it.app.active_tab()), (1, 0));
    it.run("echo back-$((1+1))");
    it.wait("the shell to answer", |it| {
        it.focused_text().contains("back-2")
    });

    // "web ..." in the assistant opens a web tab on what was asked for.
    it.letter_command('a');
    it.run(&format!("web {}/ripley", world().site));
    assert_eq!((it.app.tab_count(), it.app.focus()), (2, Focus::Tab));
    it.wait_for("Last survivor.");
}

#[test]
fn a_theme_is_tried_live_and_kept_for_the_next_start() {
    let settings = world().home.join("theme-test/interface.toml");
    let mut setup = Setup::new(KMSCON);
    setup.path = Some(settings.clone());
    let mut it = Interface::start_with(100, 30, setup);
    // The badge in the header is filled with the theme colour.
    let badge = |it: &Interface| it.draw().0[(1, 0)].bg;
    let rgb = |theme: muthur_tui::theme::Theme| {
        Color::Rgb(theme.accent.0, theme.accent.1, theme.accent.2)
    };
    assert_eq!(badge(&it), rgb(MOTHER));

    it.letter_command('m');
    assert_eq!(it.app.mode(), Mode::Themes);
    it.key(KeyCode::Right);
    let second = it.app.theme();
    assert_ne!(second.id, "mother");
    assert_eq!(badge(&it), rgb(second));
    let footer = it.screen()[29].clone();
    assert!(
        footer.starts_with(&format!(" THEME  < {} >", second.label)),
        "{footer}"
    );
    assert!(footer.ends_with("2 of 19"), "{footer}");
    // Esc: back to the theme from before, and nothing is written.
    it.key(KeyCode::Esc);
    assert_eq!((it.app.theme().id, it.app.mode()), ("mother", Mode::Normal));
    assert_eq!(muthur_tui::saved_theme(&settings), None);

    it.letter_command('m');
    it.key(KeyCode::Left);
    let last = it.app.theme();
    it.key(KeyCode::Enter);
    assert_eq!(it.app.theme().id, last.id);
    assert_eq!(
        it.app.notice(),
        Some(format!("Theme: {}", last.label).as_str())
    );
    assert_eq!(muthur_tui::saved_theme(&settings), Some(last));
    assert_eq!(theme_by_id(last.id), Some(last));
    // The shell still works in the new colours.
    it.run("echo themed-$((2*3))");
    it.wait("the shell to answer", |it| {
        it.focused_text().contains("themed-6")
    });
}

#[test]
fn the_start_sequence_reports_this_machine_and_any_key_skips_it() {
    let mut setup = Setup::new(CONSOLE);
    setup.boot = true;
    let before = Instant::now();
    let mut it = Interface::start_with(80, 25, setup);
    let log: Vec<String> = it
        .app
        .boot_log()
        .into_iter()
        .map(|(_, line)| line)
        .collect();
    assert_eq!(log[0], "MUTHUR CORE // COLD START");
    assert!(log.iter().any(|line| line.starts_with("Linux ")), "{log:?}");
    assert!(log.contains(&"Screen: 80x25 cells, 16 colours, console glyphs".to_string()));
    assert!(log.contains(&"Theme register loaded: MOTHER".to_string()));
    assert_eq!(log.last().map(String::as_str), Some("Boot Complete"));
    // Memory, storage and network are named once the core has measured
    // them, never guessed before that. The sequence is held at its start
    // here, so that it cannot end while the core measures.
    let measured = |log: &[String]| log.iter().any(|line| line.starts_with("Memory: "));
    assert!(
        measured(&log) || !log.iter().any(|line| line.contains("torage")),
        "nothing is said about storage before it is measured: {log:?}"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        it.app.advance(before);
        let log: Vec<String> = it.app.boot_log().into_iter().map(|(_, l)| l).collect();
        if measured(&log) || Instant::now() > deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut buffer = Buffer::empty(it.area);
    let started = it.app.booting_since().expect("the sequence still runs");
    it.app
        .render_at(&mut buffer, started + Duration::from_millis(2400));
    let shown: String = (0..it.area.height)
        .flat_map(|y| (0..it.area.width).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect();
    assert!(shown.contains("[  OK  ] Memory: "), "{shown}");
    assert!(shown.contains("Storage volumes mounted: "), "{shown}");

    // The sequence has the screen; the shell is already running behind it.
    let screen = it.screen().join("\n");
    assert!(
        !screen.contains("ready>") && !screen.contains("Ctrl+Space"),
        "{screen}"
    );
    assert!(
        it.app.advance(Instant::now()).is_some(),
        "it moves by itself"
    );
    it.key(KeyCode::Char('x'));
    let screen = it.screen();
    assert!(screen[2].starts_with("ready>"), "{}", screen.join("\n"));
    assert!(screen[24].contains("Welcome back, "), "{}", screen[24]);
    assert!(
        !it.focused_text().contains('x'),
        "the key that skips is not typed"
    );

    // Left alone it ends by itself.
    let mut setup = Setup::new(CONSOLE);
    setup.boot = true;
    let mut it = Interface::start_with(80, 25, setup);
    assert_eq!(
        it.app.advance(Instant::now() + Duration::from_secs(4)),
        None
    );
    assert!(it.screen()[2].starts_with("ready>"));
}

// ---- the light GUI: a screen of pixels with a mouse --------------------------

impl Interface {
    /// Draws the screen and returns the pictures that go with it.
    fn pictures(&self) -> Vec<Picture> {
        self.draw();
        self.app.take_pictures()
    }

    fn mouse(&mut self, kind: MouseEventKind, column: u16, row: u16) {
        self.app.handle(AppEvent::Input(Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })));
    }

    /// Presses and lets go of the left button, on the screen as it is now.
    fn click(&mut self, column: u16, row: u16) {
        self.draw();
        self.mouse(MouseEventKind::Down(MouseButton::Left), column, row);
        self.mouse(MouseEventKind::Up(MouseButton::Left), column, row);
    }

    /// Where `hit` is on the screen as it is now.
    fn place(&self, hit: &Hit) -> Rect {
        self.draw();
        self.app.place_of(hit).unwrap_or_else(|| {
            panic!(
                "{hit:?} is not on the screen:\n{}",
                self.screen().join("\n")
            )
        })
    }

    fn click_on(&mut self, hit: &Hit) {
        let place = self.place(hit);
        self.click(place.x + place.width / 2, place.y + place.height / 2);
    }

    /// The key of the keyboard on the screen that is `code` on a real one.
    fn screen_key(&self, code: &str) -> Hit {
        let layout = muthur_tui::keyboard::layout(&self.app.settings().keyboard_layout);
        layout
            .rows
            .iter()
            .enumerate()
            .find_map(|(row, keys)| {
                let at = keys.iter().position(|key| key.code == code)?;
                Some(Hit::Key(row, at))
            })
            .unwrap_or_else(|| panic!("the layout has no {code}"))
    }

    /// The cell where `text` starts on a row of the screen that has nothing
    /// before it but the frame: what a shell printed, not what was typed.
    fn printed(&self, text: &str) -> (u16, u16) {
        let screen = self.screen();
        screen
            .iter()
            .enumerate()
            .find_map(|(row, line)| {
                let at = line.find(text)?;
                let before: String = line[..at].chars().rev().take(3).collect();
                (!before.contains('>')).then(|| (line[..at].chars().count() as u16, row as u16))
            })
            .unwrap_or_else(|| panic!("no line shows {text}:\n{}", screen.join("\n")))
    }

    /// The shells on the screen, each with a cell in its middle.
    fn shells_shown(&self) -> Vec<(PaneId, u16, u16)> {
        self.draw();
        let mut shells: Vec<(PaneId, u16, u16)> = Vec::new();
        for row in 0..self.area.height {
            for column in 0..self.area.width {
                if let Some(Hit::Pane(id, body)) = self.app.hit(column, row) {
                    if shells.iter().all(|(known, _, _)| *known != id) {
                        shells.push((id, body.x + body.width / 2, body.y + body.height / 2));
                    }
                }
            }
        }
        shells
    }

    /// The first shell on the screen that is not `pane`, and a cell of it.
    fn other_pane(&self, pane: PaneId) -> (PaneId, u16, u16) {
        self.shells_shown()
            .into_iter()
            .find(|(id, _, _)| *id != pane)
            .unwrap_or_else(|| panic!("no other shell:\n{}", self.screen().join("\n")))
    }
}

fn has(pictures: &[Picture], wanted: impl Fn(&Kind) -> bool) -> bool {
    pictures.iter().any(|picture| wanted(&picture.kind))
}

#[test]
fn a_screen_of_pixels_gets_pictures_and_a_screen_of_characters_none() {
    let mut it = Interface::start(160, 45, PIXELS);
    // The core measures in the background; the clock tick picks it up.
    let deadline = Instant::now() + Duration::from_secs(10);
    let pictures = loop {
        it.app.tick();
        let pictures = it.pictures();
        if has(&pictures, |kind| matches!(kind, Kind::Mirror { .. })) || Instant::now() > deadline {
            break pictures;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let screen = Rect::new(0, 0, 160, 45);
    for picture in &pictures {
        let area = picture.area;
        assert!(area.width > 0 && area.height > 0, "{picture:?}");
        assert_eq!(
            area.intersection(screen),
            area,
            "{picture:?} leaves the screen"
        );
    }
    assert!(has(&pictures, |kind| matches!(kind, Kind::Globe(_))));
    assert!(has(&pictures, |kind| matches!(kind, Kind::Chart { .. })));
    assert!(has(&pictures, |kind| matches!(kind, Kind::Dots { .. })));
    assert!(has(&pictures, |kind| matches!(kind, Kind::Mirror { .. })));
    // The clock in large letters says what the header of the same frame
    // says.
    let (buffer, _) = it.draw();
    let pictures = it.app.take_pictures();
    let header: String = (0..160).map(|x| buffer[(x, 0)].symbol()).collect();
    let header = header.trim_end();
    assert!(
        has(&pictures, |kind| matches!(kind, Kind::Words { text, .. }
            if text.len() == 8 && header.ends_with(text.as_str()))),
        "{header}"
    );
    // Every key of the keyboard has its caption, and a frame around it.
    // (The file manager has frames of its own once it has read a folder.)
    let keys: usize = muthur_tui::keyboard::layout("en-US")
        .rows
        .iter()
        .map(Vec::len)
        .sum();
    let captions: Vec<&Picture> = pictures
        .iter()
        .filter(|picture| matches!(picture.kind, Kind::Label { .. }))
        .collect();
    assert_eq!(captions.len(), keys);
    for caption in captions {
        let framed = pictures.iter().any(|picture| {
            picture.area == caption.area && matches!(picture.kind, Kind::Frame { .. })
        });
        assert!(framed, "no frame around {caption:?}");
    }
    assert!(has(
        &pictures,
        |kind| matches!(kind, Kind::Label { text, .. } if text == "q")
    ));

    // The same size in characters: the text division, and not one picture.
    let text = Interface::start(160, 45, KMSCON);
    assert_eq!(text.pictures(), Vec::new());
    assert!(!text.screen().join("\n").contains("ORBITAL DISPLAY"));
    // A screen of pixels that is too small for the desktop keeps the text
    // division too.
    let small = Interface::start(100, 30, PIXELS);
    assert!(!has(&small.pictures(), |kind| matches!(
        kind,
        Kind::Globe(_)
    )));
}

#[test]
fn the_mouse_opens_tabs_and_gives_the_focus() {
    let mut it = Interface::start(160, 45, PIXELS);
    it.click_on(&Hit::NewTab);
    assert_eq!((it.app.tab_count(), it.app.active_tab()), (2, 1));
    it.wait("the second prompt", |it| {
        it.focused_text().contains("ready>")
    });
    it.click_on(&Hit::Tab(0));
    assert_eq!(it.app.active_tab(), 0);

    // Two shells side by side: a click in one gives it the focus.
    it.letter_command('d');
    let second = it.focused();
    it.wait("the prompt of the second shell", |it| {
        it.text_of(second).contains("ready>")
    });
    let (first, column, row) = it.other_pane(second);
    it.click(column, row);
    assert_eq!(it.focused(), first);
    it.run("echo first-$((1+1))");
    it.wait("the first shell to answer", |it| {
        it.text_of(first).contains("first-2")
    });
    assert!(!it.text_of(second).contains("first-2"));

    // The right button opens nothing.
    let tab = it.place(&Hit::NewTab);
    it.mouse(MouseEventKind::Down(MouseButton::Right), tab.x, tab.y);
    it.mouse(MouseEventKind::Up(MouseButton::Right), tab.x, tab.y);
    assert_eq!(it.app.tab_count(), 2);
    // The hint in the bottom line opens the commands, as Ctrl+Space does,
    // and a click elsewhere leaves them without doing anything.
    it.click_on(&Hit::Commands);
    assert_eq!(it.app.mode(), Mode::Command);
    it.click_on(&Hit::NewTab);
    assert_eq!((it.app.mode(), it.app.tab_count()), (Mode::Normal, 2));
    // The assistant and the file manager take the focus on a click.
    it.click_on(&Hit::Ask);
    assert_eq!(it.app.focus(), Focus::Ask);
    it.click_on(&Hit::Files);
    assert_eq!(it.app.focus(), Focus::Files);
    it.click(column, row);
    assert_eq!(it.app.focus(), Focus::Tab);
}

#[test]
fn the_desktop_shortcuts_work_where_the_keyboard_can_tell_them_apart() {
    let shifted = |letter| {
        KeyEvent::new(
            KeyCode::Char(letter),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        )
    };
    let mut it = Interface::start(160, 45, PIXELS);
    it.press(shifted('T'));
    assert_eq!(it.app.tab_count(), 2);
    it.wait("the second prompt", |it| {
        it.focused_text().contains("ready>")
    });
    it.press(shifted('D'));
    assert_eq!(it.app.panes().len(), 2);
    it.press(shifted('W'));
    assert_eq!(it.app.panes().len(), 1);
    it.key(KeyCode::F(1));
    assert_eq!(it.app.mode(), Mode::Palette);
    it.key(KeyCode::Esc);
    assert_eq!(it.app.mode(), Mode::Normal);
    // Ctrl+K belongs to the shell: it cuts the line there.
    it.press(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    assert_eq!(it.app.mode(), Mode::Normal);

    // A console cannot tell Ctrl+Shift+T from Ctrl+T: nothing opens there.
    let mut console = Interface::start(160, 45, KMSCON);
    console.press(shifted('T'));
    console.press(shifted('D'));
    assert_eq!((console.app.tab_count(), console.app.panes().len()), (1, 1));
    // The commands are behind Ctrl+Space and K there: F1 is the shell's.
    console.key(KeyCode::F(1));
    assert_eq!(console.app.mode(), Mode::Normal);
    console.letter_command('k');
    assert_eq!(console.app.mode(), Mode::Palette);
}

#[test]
fn the_wheel_scrolls_back_and_a_drag_copies_what_it_covers() {
    let mut it = Interface::start(160, 45, PIXELS);
    it.run("seq 1 200; echo alpha beta$((1+1)) gamma");
    it.wait("the output", |it| {
        it.focused_text().contains("alpha beta2 gamma\n")
    });
    let (column, row) = it.printed("alpha beta2 gamma");

    // Dragging over part of a line selects it; letting go copies it.
    it.draw();
    it.mouse(MouseEventKind::Down(MouseButton::Left), column, row);
    it.mouse(MouseEventKind::Drag(MouseButton::Left), column + 4, row);
    it.mouse(MouseEventKind::Drag(MouseButton::Left), column + 10, row);
    it.mouse(MouseEventKind::Up(MouseButton::Left), column + 10, row);
    assert_eq!(it.app.clipboard(), "alpha beta2");
    // Two clicks on a word select the word.
    it.click(column + 14, row);
    it.click(column + 14, row);
    assert_eq!(it.app.clipboard(), "gamma");
    // One click selects nothing and keeps what was copied.
    it.click(column + 2, row);
    assert_eq!(it.app.clipboard(), "gamma");

    // The middle button types what was copied.
    it.run("clear");
    it.wait("a clear screen", |it| {
        !it.screen().join("\n").contains("alpha")
    });
    for letter in "echo got-".chars() {
        it.key(KeyCode::Char(letter));
    }
    it.draw();
    it.mouse(MouseEventKind::Down(MouseButton::Middle), column, row);
    it.mouse(MouseEventKind::Up(MouseButton::Middle), column, row);
    it.key(KeyCode::Enter);
    it.wait("the pasted word", |it| {
        it.focused_text().contains("\ngot-gamma\n")
    });

    // The wheel over the shell shows older output, and newer again.
    it.run("seq 1 200");
    it.wait("the numbers", |it| it.focused_text().contains("\n200\n"));
    let shown = |it: &Interface, line: &str| {
        it.screen()
            .iter()
            .any(|row| row.split('│').any(|part| part.trim() == line))
    };
    assert!(shown(&it, "200") && !shown(&it, "150"));
    for _ in 0..12 {
        it.mouse(MouseEventKind::ScrollUp, column, row);
    }
    assert!(
        shown(&it, "150") && !shown(&it, "200"),
        "{}",
        it.screen().join("\n")
    );
    for _ in 0..20 {
        it.mouse(MouseEventKind::ScrollDown, column, row);
    }
    assert!(shown(&it, "200"));
}

#[test]
fn the_keyboard_on_the_screen_types_into_the_shell() {
    let mut it = Interface::start(160, 45, PIXELS);
    for code in ["KeyE", "KeyC", "KeyH", "KeyO", "Space", "KeyK", "Digit7"] {
        let key = it.screen_key(code);
        it.click_on(&key);
    }
    // Shift holds for one key.
    for code in ["ShiftLeft", "KeyA", "KeyB", "Enter"] {
        let key = it.screen_key(code);
        it.click_on(&key);
    }
    it.wait("what the keys typed", |it| {
        it.focused_text().contains("ready> echo k7Ab\nk7Ab\n")
    });

    // The button beside it changes the layout, here and in the settings.
    assert_eq!(it.app.settings().keyboard_layout, "en-US");
    it.click_on(&Hit::KeyboardLayout);
    let layout = it.app.settings().keyboard_layout.clone();
    assert_ne!(layout, "en-US");
    assert!(
        it.screen()
            .join("\n")
            .to_lowercase()
            .contains(&layout.to_lowercase()),
        "the panel names {layout}"
    );
}

#[test]
fn the_file_manager_shows_tiles_that_the_mouse_opens() {
    let mut it = Interface::start(160, 45, PIXELS);
    let work = world().home.join("work");
    it.run(&format!("cd {}", work.display()));
    it.wait_for("notes.txt");
    let icons = |it: &Interface| -> Vec<Icon> {
        it.pictures()
            .iter()
            .filter_map(|picture| match picture.kind {
                Kind::Icon { icon, .. } => Some(icon),
                _ => None,
            })
            .collect()
    };
    // The way up, the folder and the file, each with its drawing.
    assert_eq!(icons(&it), vec![Icon::Up, Icon::Folder, Icon::File]);

    // The first click chooses a tile, the second opens it.
    it.click_on(&Hit::File(1));
    assert_eq!(it.app.focus(), Focus::Files);
    assert!(!it.screen().join("\n").contains("main.rs"));
    it.click_on(&Hit::File(1));
    it.wait_for("main.rs");
    assert_eq!(icons(&it), vec![Icon::Up, Icon::Tagged("Rs")]);
    // The shell went along.
    let (_, column, row) = it.shells_shown()[0];
    it.click(column, row);
    assert_eq!(it.app.focus(), Focus::Tab);
    it.run(&format!(
        "test \"$PWD\" = '{}/src' && echo in-$((40+2))",
        work.display()
    ));
    it.wait("the shell to be in the opened folder", |it| {
        it.focused_text().contains("in-42\n")
    });

    // The way up is chosen already: one click takes it.
    it.click_on(&Hit::File(0));
    it.wait_for("notes.txt");
    assert!(!it.screen().join("\n").contains(".hidden"));
    it.click_on(&Hit::FilesHidden);
    it.wait_for(".hidden");
    assert!(it.app.settings().show_hidden);
    // As a list there are no tiles.
    it.click_on(&Hit::FilesView);
    it.wait("the list", |it| icons(it).is_empty());
    assert!(it.screen().join("\n").contains("notes.txt"));
}

#[test]
fn the_settings_are_reached_from_the_commands_and_kept_with_the_tabs() {
    let file = world().home.join("gui-test/interface.toml");
    let work = world().home.join("work");
    let setup = || {
        let mut setup = Setup::new(PIXELS);
        setup.path = Some(file.clone());
        setup.settings = Settings::load(&file);
        setup
    };
    {
        let mut it = Interface::start_with(160, 45, setup());
        // A second tab in another folder.
        it.click_on(&Hit::NewTab);
        it.wait("the second prompt", |it| {
            it.focused_text().contains("ready>")
        });
        it.run(&format!("cd {}/src", work.display()));
        it.wait_for("main.rs");

        it.key(KeyCode::F(1));
        for letter in "sett".chars() {
            it.key(KeyCode::Char(letter));
        }
        it.key(KeyCode::Enter);
        let screen = it.wait_for("< MOTHER >");
        assert!(screen.contains("3 SETTINGS"), "{screen}");
        assert_eq!(it.app.mode(), Mode::Normal);
        // The first line is the theme: the arrow takes the next one, at
        // once and in the file.
        it.key(KeyCode::Right);
        let theme = it.app.theme();
        assert_ne!(theme.id, "mother");
        assert_eq!(Settings::load(&file).theme, theme.id);
        // A click on a line does what Enter does there.
        let before = it.app.settings().clone();
        it.click_on(&Hit::Setting(1));
        assert_ne!(*it.app.settings(), before);
        assert_eq!(Settings::load(&file), *it.app.settings());
        // A command chosen with the mouse.
        it.key(KeyCode::F(1));
        for letter in "layout cinema".chars() {
            it.key(KeyCode::Char(letter));
        }
        it.click_on(&Hit::Command(0));
        assert_eq!(it.app.mode(), Mode::Normal);
        assert_eq!(Settings::load(&file).layout, "cinema");
    }

    // The next start: the same look, and the two shells where they were.
    let mut it = Interface::start_with(160, 45, setup());
    assert_ne!(it.app.theme().id, "mother");
    assert_eq!(it.app.settings().layout, "cinema");
    assert_eq!((it.app.tab_count(), it.app.active_tab()), (2, 0));
    it.click_on(&Hit::Tab(1));
    it.wait("the prompt of the second tab", |it| {
        it.focused_text().contains("ready>")
    });
    it.run(&format!(
        "test \"$PWD\" = '{}/src' && echo back-$((40+2))",
        work.display()
    ));
    it.wait("the shell to be where it was", |it| {
        it.focused_text().contains("back-42\n")
    });
}

#[test]
fn a_dragged_border_resizes_the_parts_and_the_shell_with_them() {
    use muthur_tui::gui::Border;
    let mut it = Interface::start(160, 45, PIXELS);
    let pane = it.focused();
    let before = (it.size_of(pane), it.app.settings().shares);
    let border = it.place(&Hit::Border(Border::Left));
    let (column, row) = (border.x, border.y + border.height / 2);
    it.draw();
    it.mouse(MouseEventKind::Down(MouseButton::Left), column, row);
    it.mouse(MouseEventKind::Drag(MouseButton::Left), column + 8, row);
    it.mouse(MouseEventKind::Up(MouseButton::Left), column + 8, row);
    let after = (it.size_of(pane), it.app.settings().shares);
    assert!(
        after.0 .0 < before.0 .0,
        "the shell is narrower: {before:?} {after:?}"
    );
    assert_ne!(after.1, before.1);
    assert_eq!(it.app.settings().layout, "custom");
    // The shell was told.
    it.shell_knows_its_size();
}

#[test]
fn the_globe_shows_what_the_feeds_say_and_turns() {
    use muthur_tui::gui::GlobeMode;
    let globe = |it: &Interface| {
        it.pictures()
            .into_iter()
            .find_map(|picture| match picture.kind {
                Kind::Globe(globe) => Some(globe),
                _ => None,
            })
            .expect("the globe is shown")
    };
    let mut it = Interface::start(160, 45, PIXELS);
    // The strongest earthquake of the feed, and a mark for each.
    let screen = it.wait_for("M6.1 Stand-in Trench");
    assert!(
        screen.contains("7 min ago") || screen.contains("8 min ago"),
        "{screen}"
    );
    assert_eq!(globe(&it).marks.len(), 2);
    // It turns with the time.
    let now = Instant::now();
    assert!(it.app.advance(now).is_some(), "the next frame is asked for");
    let turn = globe(&it).turn;
    it.app.advance(now + Duration::from_millis(500));
    assert!(globe(&it).turn > turn);

    it.click_on(&Hit::Globe(GlobeMode::Station));
    let screen = it.wait_for("ISS 10.5N 20.3W");
    assert!(screen.contains("418 km up"), "{screen}");
    let station = globe(&it);
    assert_eq!(station.marks.len(), 1);
    assert!((station.marks[0].latitude - 10.52).abs() < 0.01);
    it.click_on(&Hit::GlobeRefresh);
    it.wait_for("ISS 10.5N 20.3W");
}
