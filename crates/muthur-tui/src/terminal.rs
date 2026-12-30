//! Taking over the screen and giving it back. Whatever ends the interface
//! (quitting, the last shell, a signal, a crash), the terminal it ran on has
//! to work again afterwards.

use ratatui_crossterm::crossterm::cursor::{MoveTo, Show};
use ratatui_crossterm::crossterm::event::{DisableBracketedPaste, EnableBracketedPaste};
use ratatui_crossterm::crossterm::execute;
use ratatui_crossterm::crossterm::style::{Attribute, ResetColor, SetAttribute};
use ratatui_crossterm::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen,
};
use std::io;

/// Holds the screen for the interface; dropping it gives the screen back.
pub struct TerminalGuard(());

impl TerminalGuard {
    /// Switches the terminal to raw input and a screen of its own. From here
    /// on a panic anywhere restores the terminal, reports and ends the
    /// program.
    pub fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        // Created before anything else can fail, so that it is undone.
        let guard = TerminalGuard(());
        let report = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            restore();
            report(panic);
            // A thread that died would leave an interface that looks alive.
            std::process::exit(101);
        }));
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            EnableBracketedPaste,
            // The Linux console has no second screen to switch to.
            Clear(ClearType::All)
        )?;
        Ok(guard)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore();
    }
}

/// Gives the terminal back: colours off, screen cleared, cursor shown, input
/// by the line again. Safe to call more than once.
pub fn restore() {
    let _ = execute!(
        io::stdout(),
        SetAttribute(Attribute::Reset),
        ResetColor,
        Clear(ClearType::All),
        MoveTo(0, 0),
        DisableBracketedPaste,
        LeaveAlternateScreen,
        Show
    );
    let _ = disable_raw_mode();
}
