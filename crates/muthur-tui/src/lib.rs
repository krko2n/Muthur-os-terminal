//! MUTHUR's full-screen text interface: real shells in tabs and split panes,
//! with live system and network panels around them. It needs a terminal and
//! nothing else: no X, no Wayland, no browser.
//!
//! [`run`] is the whole program. The parts are separate so that they can be
//! tested without a screen:
//!
//! - [`layout`]: how the panes of a tab share its space
//! - [`keys`]: what a key press means, and how keys reach a shell
//! - [`screen`]: the terminal emulator behind every pane
//! - [`panels`], [`ui`]: what is drawn around the shells
//! - [`ask`], [`files`], [`web`]: the assistant, the file manager, web tabs
//! - [`boot`]: the start sequence
//! - [`theme`]: the themes, and colours and symbols for kmscon and for the
//!   plain console
//! - [`graphics`]: what a renderer of pixels draws beyond the cells
//! - [`settings`]: what was chosen in the interface, kept between runs
//! - [`app`]: the state of it all, driven by events

pub mod app;
pub mod ask;
pub mod boot;
pub mod controls;
pub mod files;
pub mod graphics;
pub mod gui;
pub mod keyboard;
pub mod keys;
pub mod layout;
pub mod panels;
pub mod screen;
pub mod settings;
pub mod terminal;
pub mod text;
pub mod theme;
pub mod ui;
pub mod web;

use app::{App, AppEvent, Setup};
use graphics::Surface;
use keys::PowerAction;
use ratatui_core::layout::Rect;
use ratatui_core::terminal::Terminal;
use ratatui_crossterm::crossterm::event;
use ratatui_crossterm::CrosstermBackend;
use settings::Settings;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use std::io::{self, BufWriter, IsTerminal};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use terminal::TerminalGuard;
use theme::{theme_by_id, Capabilities, ColorDepth, GlyphSet, Theme};

/// The screen is redrawn at most this often, however fast shells print.
const FRAME: Duration = Duration::from_millis(16);
/// Events waiting before shells are slowed down. Output is not lost: a
/// program that prints faster than the screen can show simply waits.
const QUEUED_EVENTS: usize = 64;

/// What the user chose on the command line; `None` is detected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub colors: Option<ColorDepth>,
    pub glyphs: Option<GlyphSet>,
    /// The theme for this run; `None` is the one chosen in the interface.
    pub theme: Option<Theme>,
    /// Start without the start sequence.
    pub no_boot: bool,
}

/// Where the interface keeps what was chosen in it: beside the settings the
/// user writes, in a file of its own so that those are never rewritten.
pub fn settings_path() -> PathBuf {
    muthur_core::config::config_path().with_file_name("interface.toml")
}

/// The theme named in the interface's own settings, if there is one.
pub fn saved_theme(path: &Path) -> Option<Theme> {
    path.exists()
        .then(|| theme_by_id(&Settings::load(path).theme))?
}

/// Reads the next key, mouse movement or pasted text.
pub type Input = Box<dyn FnMut() -> io::Result<event::Event> + Send>;

/// Time until the clock shows the next second.
fn until_next_second() -> Duration {
    let since_second = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.subsec_millis());
    Duration::from_millis(u64::from(1000 - since_second.min(999)))
}

/// Runs the interface in the terminal it was started in, until the user
/// quits or the last shell ends.
pub fn run(options: Options) -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "the interface needs a terminal: start it from a console or a terminal window",
        ));
    }
    let variable = |name| std::env::var(name).ok();
    let detected = Capabilities::detect(
        variable("TERM").as_deref(),
        variable("COLORTERM").as_deref(),
    );
    let capabilities = Capabilities {
        depth: options.colors.unwrap_or(detected.depth),
        glyphs: options.glyphs.unwrap_or(detected.glyphs),
        pictures: false,
    };
    let guard = TerminalGuard::enter()?;
    let output = BufWriter::with_capacity(1 << 16, io::stdout());
    let mut terminal = Terminal::new(CrosstermBackend::new(output))?;
    let result = run_on(&mut terminal, capabilities, options, None);
    // The screen is given back after the shells have ended.
    drop(terminal);
    drop(guard);
    result
}

/// Draws one frame: the cells, and on a screen of pixels the pictures. This
/// is what `Terminal::draw` does, with the pictures handed over before the
/// screen is told to show the frame.
pub fn draw<B>(terminal: &mut Terminal<B>, app: &mut App) -> Result<(), B::Error>
where
    B: Surface,
{
    terminal.backend_mut().prepare(&app.look());
    terminal.autoresize()?;
    let size = terminal.size()?;
    app.resize(Rect::new(0, 0, size.width, size.height));
    let cursor = app.render(terminal.get_frame().buffer_mut());
    terminal.flush()?;
    match cursor {
        Some(cursor) => {
            terminal.show_cursor()?;
            terminal.set_cursor_position(cursor)?;
        }
        None => terminal.hide_cursor()?,
    }
    terminal.swap_buffers();
    terminal.backend_mut().show(app.take_pictures());
    ratatui_core::backend::Backend::flush(terminal.backend_mut())
}

/// Runs the interface on `terminal`, whatever shows its cells: the terminal
/// the program was started in, or a renderer that paints them as pixels.
/// `input` reads the keys and the mouse; `None` reads the keys of the
/// terminal the program was started in. Returns when the user quits or the
/// last shell ends; the shells have ended by then.
pub fn run_on<B>(
    terminal: &mut Terminal<B>,
    capabilities: Capabilities,
    options: Options,
    input: Option<Input>,
) -> io::Result<()>
where
    B: Surface,
    B::Error: Send + Sync + 'static,
{
    let (events, queue) = sync_channel::<AppEvent>(QUEUED_EVENTS);
    let mut signals = Signals::new([SIGTERM, SIGHUP, SIGINT])?;
    let path = settings_path();
    let mut settings = Settings::load(&path);
    if let Some(theme) = options.theme {
        settings.theme = theme.id.to_string();
    }
    // The look decides how many cells the screen has.
    let look = app::look_of(&settings);
    terminal.backend_mut().prepare(&look);
    terminal.autoresize().map_err(io::Error::other)?;
    let size = terminal.size().map_err(io::Error::other)?;
    let screen = Rect::new(0, 0, size.width, size.height);
    let setup = Setup {
        boot: !options.no_boot,
        power: Box::new(|action| {
            muthur_core::power::power_action(match action {
                PowerAction::Off => "poweroff",
                PowerAction::Restart => "reboot",
            })
        }),
        path: Some(path),
        settings,
        ..Setup::new(capabilities)
    };
    let mut app = App::new(events.clone(), setup, screen).map_err(io::Error::other)?;

    let stop = events.clone();
    std::thread::spawn(move || {
        if signals.forever().next().is_some() {
            let _ = stop.send(AppEvent::Stop);
        }
    });
    let mut read = input.unwrap_or_else(|| Box::new(event::read));
    std::thread::spawn(move || loop {
        let event = match read() {
            Ok(event) => AppEvent::Input(event),
            // The keyboard is gone, and with it any way to use the interface.
            Err(_) => AppEvent::Stop,
        };
        let last = matches!(event, AppEvent::Stop);
        if events.send(event).is_err() || last {
            break;
        }
    });

    let mut next_tick = Instant::now() + until_next_second();
    let mut drawn_at: Option<Instant> = None;
    let mut changed = true;
    while !app.finished() {
        let now = Instant::now();
        if now >= next_tick {
            app.tick();
            next_tick = now + until_next_second();
            changed = true;
        }
        // The start sequence and a countdown move without any event.
        let moving = app.advance(now);
        let held = app.finish_overdue_updates(now);
        let draw_at = drawn_at.map_or(now, |at| at + FRAME);
        if changed && now >= draw_at {
            draw(terminal, &mut app).map_err(io::Error::other)?;
            drawn_at = Some(now);
            changed = false;
        }

        let mut wake = next_tick;
        if changed {
            wake = wake.min(draw_at);
        }
        for due in [held, moving].into_iter().flatten() {
            wake = wake.min(due);
            changed = true;
        }
        match queue.recv_timeout(wake.saturating_duration_since(Instant::now())) {
            Ok(event) => {
                app.handle(event);
                // Take what else is waiting, so a burst costs one redraw.
                for event in queue.try_iter().take(QUEUED_EVENTS) {
                    app.handle(event);
                }
                changed = true;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    // The shells end here, before the caller gives the screen back.
    drop(app);
    Ok(())
}
