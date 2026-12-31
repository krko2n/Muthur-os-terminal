//! `muthur-kms`: MUTHUR's interface on its own renderer. See
//! docs/OWN_RENDERER.md for what it shows and what is not proven yet.

use muthur_kms::backend::PixelBackend;
use muthur_kms::input::{devices, Desk, Reader};
use muthur_kms::kms::{can_draw, screens, Before, Console, Screen};
use muthur_kms::raster::{letter_size, Glow, Raster};
use muthur_kms::watch::{Child, End};
use muthur_tui::terminal::TerminalGuard;
use muthur_tui::theme::{theme_by_id, Capabilities, ColorDepth, GlyphSet, THEMES};
use ratatui_core::terminal::Terminal;
use ratatui_crossterm::crossterm::event;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use std::io;
use std::process::ExitCode;
use std::sync::Arc;

const USAGE: &str = "\
muthur-kms: MUTHUR's interface drawn by its own renderer

Usage: muthur-kms [options]

Draws the interface of `muthur shell` as pixels, straight to the screen
through the kernel: no X, no Wayland, no browser. On top of the text it
shows what the desktop edition shows: the globe, charts, file icons, a
keyboard on the screen, and a mouse pointer. It needs a console of the
machine itself and a graphics card with kernel mode setting. Where it cannot
draw, it starts the text interface instead and says why when that ends.

The keyboard and the mouse are read from the input devices as far as the user
may read them. On MUTHUR OS the user at the screen may read the mice; the keys
then come from the console, unless root runs it.

Options:
  --font-size <pixels>  size of the letters, 10 to 64 (default: from the
                        screen, 16 on an ordinary monitor)
  --no-glow             leave out the glow around what is lit
  --theme <name>        colours for this run, as in `muthur shell --theme`
  --no-boot             start without the start sequence
  --screens             list the graphics cards, screens, keyboards and mice
                        it finds, and stop
  --can-draw            say whether it could draw here, and stop: the exit
                        code is 0 where it could. Changes nothing on screen
  --reset-console       put this console back to text and ordinary keys, and
                        stop: for after the program was killed
  -h, --help            show this help

Keys are those of `muthur shell`: Ctrl+Space, then one key; and those of the
desktop edition: F1 lists every command.

With MUTHUR_KMS_REPORT set, it says when it ends how the frames got onto the
screens: for finding out what a graphics card supports.";

/// Fonts of the system for the symbols the built-in typeface lacks, where
/// the common distributions keep them. The first that has a symbol is used.
const MORE_FONTS: [&str; 6] = [
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
    "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
];

struct Options {
    /// `None`: as large as suits the screen.
    font_size: Option<f32>,
    /// Only say what there is to draw on.
    screens: bool,
    /// Only say whether drawing would work.
    can_draw: bool,
    /// Only put the console back.
    reset_console: bool,
    glow: Option<Glow>,
    interface: muthur_tui::Options,
}

/// The options, `None` for `--help`, or what is wrong with them.
fn parse(arguments: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options {
        font_size: None,
        screens: false,
        can_draw: false,
        reset_console: false,
        glow: Some(Glow::DEFAULT),
        interface: muthur_tui::Options::default(),
    };
    let mut arguments = arguments;
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(None),
            "--no-glow" => options.glow = None,
            "--no-boot" => options.interface.no_boot = true,
            "--screens" => options.screens = true,
            "--can-draw" => options.can_draw = true,
            "--reset-console" => options.reset_console = true,
            "--font-size" => {
                let size = arguments.next().and_then(|size| size.parse::<f32>().ok());
                let size = size.filter(|size| (10.0..=64.0).contains(size));
                options.font_size =
                    Some(size.ok_or("--font-size needs a number of pixels from 10 to 64")?);
            }
            "--theme" => {
                let theme = arguments.next().and_then(|name| theme_by_id(&name));
                let names: Vec<&str> = THEMES.iter().map(|theme| theme.id).collect();
                options.interface.theme = Some(
                    theme.ok_or_else(|| format!("--theme needs one of: {}", names.join(" ")))?,
                );
            }
            other => return Err(format!("unknown option: {other}")),
        }
    }
    Ok(Some(options))
}

/// Runs the interface as pixels. The outer error is the reason, for the
/// user, why this screen cannot be drawn on: the text interface is the
/// answer to that. The inner result is how the interface ended.
fn pixels(options: &Options) -> Result<io::Result<()>, String> {
    let console = Console::take()?;
    let screen = Screen::open()?;
    let (width, height) = screen.size();
    let fonts: Vec<Vec<u8>> = MORE_FONTS
        .iter()
        .filter_map(|path| std::fs::read(path).ok())
        .collect();
    let font_size = options
        .font_size
        .unwrap_or_else(|| letter_size(height, screen.millimetres));
    let raster = Raster::new(width, height, font_size, &fonts, options.glow)?;
    Ok(draw(console, screen, raster, options))
}

/// One input made of two: whatever either of them reads, as it comes. Ends
/// with the first error of either.
fn both(one: muthur_tui::Input, other: muthur_tui::Input) -> muthur_tui::Input {
    let (events, queue) = std::sync::mpsc::channel();
    for mut read in [one, other] {
        let events = events.clone();
        std::thread::spawn(move || loop {
            let event = read();
            let last = event.is_err();
            if events.send(event).is_err() || last {
                break;
            }
        });
    }
    Box::new(move || {
        queue
            .recv()
            .unwrap_or_else(|end| Err(io::Error::other(end)))
    })
}

fn draw(console: Console, screen: Screen, raster: Raster, options: &Options) -> io::Result<()> {
    let guard = TerminalGuard::enter()?;
    screen.follow_console_switches(&console)?;
    // The keyboard and the mouse are read from their devices. A user who
    // may not read the keyboard gets the keys from the console, as for the
    // text interface.
    let desk = Arc::new(Desk::new(raster.measures()));
    let mut reader = Reader::open(
        Arc::clone(&desk),
        Box::new(screen.away()),
        Box::new(Console::switch_to),
    );
    if reader.has_keys() && console.keys_off().is_err() {
        reader.leave_keys();
    }
    let input: muthur_tui::Input = if reader.has_keys() {
        Box::new(move || reader.event())
    } else {
        both(Box::new(move || reader.event()), Box::new(event::read))
    };
    let backend = PixelBackend::new(raster, screen).with_desk(desk);
    let mut terminal = Terminal::new(backend)?;
    let capabilities = Capabilities {
        depth: ColorDepth::TrueColor,
        glyphs: GlyphSet::Rich,
        pictures: true,
    };
    let result = muthur_tui::run_on(&mut terminal, capabilities, options.interface, Some(input));
    // The screen goes back to the console, then the console to its text.
    drop(terminal);
    drop(console);
    drop(guard);
    result
}

/// Runs the interface, as pixels where that is possible and as text where
/// it is not, and gives the exit code.
fn interface(options: &Options) -> u8 {
    let result = pixels(options).unwrap_or_else(|reason| {
        let result = muthur_tui::run(options.interface);
        eprintln!("muthur-kms: used the text interface: {reason}");
        result
    });
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("muthur-kms: {error}");
            1
        }
    }
}

/// Runs the interface in a child process and waits for it, so that a crash
/// or a kill cannot leave the console showing nothing.
fn guarded(options: &Options) -> io::Result<u8> {
    let before = Before::remember();
    // No thread runs yet: see `Child::start`.
    let child = Child::start(|| interface(options))?;
    // Stopping this program stops the interface, which then tidies up.
    let mut signals = Signals::new([SIGTERM, SIGHUP, SIGINT])?;
    std::thread::spawn(move || {
        for signal in signals.forever() {
            child.signal(signal);
        }
    });
    let end = child.wait()?;
    if let End::Signal(signal) = end {
        before.restore();
        eprintln!("muthur-kms: stopped by signal {signal}; the console is back as it was");
    }
    Ok(end.code())
}

fn main() -> ExitCode {
    let options = match parse(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(problem) => {
            eprintln!("muthur-kms: {problem}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    if options.screens {
        for line in screens().into_iter().chain(devices()) {
            println!("{line}");
        }
        return ExitCode::SUCCESS;
    }
    if options.reset_console {
        return match Console::reset() {
            true => ExitCode::SUCCESS,
            false => {
                eprintln!("muthur-kms: this is not a console of the machine itself");
                ExitCode::FAILURE
            }
        };
    }
    if options.can_draw {
        return match can_draw() {
            Ok(screen) => {
                println!("{screen}");
                ExitCode::SUCCESS
            }
            Err(reason) => {
                eprintln!("muthur-kms: {reason}");
                ExitCode::FAILURE
            }
        };
    }
    match guarded(&options) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("muthur-kms: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(arguments: &[&str]) -> Result<Option<Options>, String> {
        parse(arguments.iter().map(|argument| argument.to_string()))
    }

    #[test]
    fn two_inputs_are_read_side_by_side_and_an_error_of_one_ends_them() {
        use event::Event::{FocusGained, FocusLost, Resize};
        let mut mouse = vec![Resize(1, 1)];
        // A mouse that says no more must not hold up the keys.
        let mouse = move || {
            Ok(mouse.pop().unwrap_or_else(|| loop {
                std::thread::park();
            }))
        };
        let mut keys = vec![FocusLost, FocusGained];
        let keys = move || keys.pop().ok_or_else(|| io::Error::other("gone"));
        let mut input = both(Box::new(mouse), Box::new(keys));
        let mut seen = Vec::new();
        while let Ok(event) = input() {
            seen.push(event);
            if seen.len() == 3 {
                break;
            }
        }
        assert!(
            seen.contains(&FocusGained) && seen.contains(&FocusLost),
            "{seen:?}"
        );
    }

    #[test]
    fn options_are_read_and_wrong_ones_refused() {
        let plain = options(&[]).expect("no options is fine").expect("no help");
        assert_eq!((plain.font_size, plain.glow), (None, Some(Glow::DEFAULT)));
        assert!(!plain.screens && !plain.can_draw);
        let asked = options(&["--can-draw"]).expect("known").expect("no help");
        assert!(asked.can_draw && !asked.reset_console);
        let reset = options(&["--reset-console"])
            .expect("known")
            .expect("no help");
        assert!(reset.reset_console && !reset.can_draw);
        assert_eq!(plain.interface, muthur_tui::Options::default());

        let chosen = options(&[
            "--font-size",
            "20",
            "--no-glow",
            "--theme",
            "amber",
            "--no-boot",
        ])
        .expect("all of them are known")
        .expect("no help");
        assert_eq!((chosen.font_size, chosen.glow), (Some(20.0), None));
        assert!(
            options(&["--screens"])
                .expect("known")
                .expect("no help")
                .screens
        );
        assert_eq!(chosen.interface.theme.map(|theme| theme.id), Some("amber"));
        assert!(chosen.interface.no_boot);

        assert!(options(&["--help"]).expect("help is known").is_none());
        for wrong in [
            &["--font-size"][..],
            &["--font-size", "huge"],
            &["--font-size", "4"],
            &["--theme", "nope"],
            &["--fast"],
        ] {
            assert!(options(wrong).is_err(), "{wrong:?}");
        }
    }
}
