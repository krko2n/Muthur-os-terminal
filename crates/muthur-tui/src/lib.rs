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
//! - [`theme`]: colours and symbols for kmscon and for the plain console
//! - [`app`]: the state of it all, driven by events

pub mod app;
pub mod keys;
pub mod layout;
pub mod panels;
pub mod screen;
pub mod terminal;
pub mod theme;
pub mod ui;

use app::{App, AppEvent};
use ratatui_core::layout::Rect;
use ratatui_core::terminal::Terminal;
use ratatui_crossterm::crossterm::event;
use ratatui_crossterm::CrosstermBackend;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use std::io::{self, BufWriter, IsTerminal};
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use terminal::TerminalGuard;
use theme::{Capabilities, ColorDepth, GlyphSet};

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
}

/// Time until the clock shows the next second.
fn until_next_second() -> Duration {
    let since_second = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.subsec_millis());
    Duration::from_millis(u64::from(1000 - since_second.min(999)))
}

/// Runs the interface until the user quits or the last shell ends.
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
    };

    let (events, queue) = sync_channel::<AppEvent>(QUEUED_EVENTS);
    let mut signals = Signals::new([SIGTERM, SIGHUP, SIGINT])?;
    let guard = TerminalGuard::enter()?;
    let output = BufWriter::with_capacity(1 << 16, io::stdout());
    let mut terminal = Terminal::new(CrosstermBackend::new(output))?;
    let size = terminal.size()?;
    let screen = Rect::new(0, 0, size.width, size.height);
    let mut app = App::new(events.clone(), capabilities, screen).map_err(io::Error::other)?;

    let stop = events.clone();
    std::thread::spawn(move || {
        if signals.forever().next().is_some() {
            let _ = stop.send(AppEvent::Stop);
        }
    });
    std::thread::spawn(move || loop {
        let event = match event::read() {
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
        let held = app.finish_overdue_updates(now);
        let draw_at = drawn_at.map_or(now, |at| at + FRAME);
        if changed && now >= draw_at {
            let size = terminal.size()?;
            app.resize(Rect::new(0, 0, size.width, size.height));
            terminal.draw(|frame| {
                if let Some(cursor) = app.render(frame.buffer_mut()) {
                    frame.set_cursor_position(cursor);
                }
            })?;
            drawn_at = Some(now);
            changed = false;
        }

        let mut wake = next_tick;
        if changed {
            wake = wake.min(draw_at);
        }
        if let Some(held) = held {
            wake = wake.min(held);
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

    // Shells first, then the screen.
    drop(app);
    drop(terminal);
    drop(guard);
    Ok(())
}
