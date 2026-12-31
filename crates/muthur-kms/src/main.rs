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

The keyboard and the mouse are read from the input devices, for which the
user has to be in the group `input`; otherwise the keys come from the
console and there is no mouse.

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

fn draw(console: Console, screen: Screen, raster: Raster, options: &Options) -> io::Result<()> {
    let guard = TerminalGuard::enter()?;
    screen.follow_console_switches(&console)?;
    // The keyboard and the mouse are read from their devices. Where that
    // is not allowed, the keys come from the console, as they do for the
    // text interface, and there is no mouse.
    let desk = Arc::new(Desk::new(raster.measures()));
    let reader = Reader::open(
        Arc::clone(&desk),
        Box::new(screen.away()),
        Box::new(Console::switch_to),
    );
    let (input, without_mouse): (Option<muthur_tui::Input>, _) = match reader {
        Ok(mut reader) => match console.keys_off() {
            Ok(()) => (Some(Box::new(move || reader.event())), None),
            Err(error) => (None, Some(format!("the console keeps its keys ({error})"))),
        },
        Err(reason) => (None, Some(reason)),
    };
    let backend = PixelBackend::new(raster, screen).with_desk(desk);
    let mut terminal = Terminal::new(backend)?;
    let capabilities = Capabilities {
        depth: ColorDepth::TrueColor,
        glyphs: GlyphSet::Rich,
        pictures: true,
    };
    let result = muthur_tui::run_on(&mut terminal, capabilities, options.interface, input);
    // The screen goes back to the console, then the console to its text.
    drop(terminal);
    drop(console);
    drop(guard);
    if let Some(reason) = without_mouse {
        eprintln!("muthur-kms: the keys came from the console and there was no mouse: {reason}");
    }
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
