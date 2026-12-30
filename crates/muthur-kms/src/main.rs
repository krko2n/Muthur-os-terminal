//! `muthur-kms`: MUTHUR's interface on its own renderer. A prototype: see
//! docs/OWN_RENDERER.md for what it shows and what a full version needs.

use muthur_kms::backend::PixelBackend;
use muthur_kms::kms::{Console, Screen};
use muthur_kms::raster::{Glow, Raster};
use muthur_tui::terminal::TerminalGuard;
use muthur_tui::theme::{theme_by_id, Capabilities, ColorDepth, GlyphSet, THEMES};
use ratatui_core::terminal::Terminal;
use std::io;
use std::process::ExitCode;

const USAGE: &str = "\
muthur-kms: MUTHUR's interface drawn by its own renderer (prototype)

Usage: muthur-kms [options]

Draws the interface of `muthur shell` as pixels, straight to the screen
through the kernel: no X, no Wayland, no browser. It needs a console of the
machine itself and a graphics card with kernel mode setting. Where it cannot
draw, it starts the text interface instead and says why when that ends.

Options:
  --font-size <pixels>  size of the letters, 10 to 64 (default 16)
  --no-glow             leave out the glow around what is lit
  --theme <name>        colours for this run, as in `muthur shell --theme`
  --no-boot             start without the start sequence
  -h, --help            show this help

Keys are those of `muthur shell`: Ctrl+Space, then one key.";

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
    font_size: f32,
    glow: Option<Glow>,
    interface: muthur_tui::Options,
}

/// The options, `None` for `--help`, or what is wrong with them.
fn parse(arguments: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options {
        font_size: 16.0,
        glow: Some(Glow::DEFAULT),
        interface: muthur_tui::Options::default(),
    };
    let mut arguments = arguments;
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(None),
            "--no-glow" => options.glow = None,
            "--no-boot" => options.interface.no_boot = true,
            "--font-size" => {
                let size = arguments.next().and_then(|size| size.parse::<f32>().ok());
                options.font_size = size
                    .filter(|size| (10.0..=64.0).contains(size))
                    .ok_or("--font-size needs a number of pixels from 10 to 64")?;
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
    let raster = Raster::new(width, height, options.font_size, &fonts, options.glow)?;
    Ok(draw(console, screen, raster, options))
}

fn draw(console: Console, screen: Screen, raster: Raster, options: &Options) -> io::Result<()> {
    // Keys still come from the console, as they do for the text interface.
    let guard = TerminalGuard::enter()?;
    screen.follow_console_switches(&console)?;
    let mut terminal = Terminal::new(PixelBackend::new(raster, screen))?;
    let capabilities = Capabilities {
        depth: ColorDepth::TrueColor,
        glyphs: GlyphSet::Rich,
    };
    let result = muthur_tui::run_on(&mut terminal, capabilities, options.interface);
    // The screen goes back to the console, then the console to its text.
    drop(terminal);
    drop(console);
    drop(guard);
    result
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
    let result = pixels(&options).unwrap_or_else(|reason| {
        let result = muthur_tui::run(options.interface);
        eprintln!("muthur-kms: used the text interface: {reason}");
        result
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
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
        assert_eq!((plain.font_size, plain.glow), (16.0, Some(Glow::DEFAULT)));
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
        assert_eq!((chosen.font_size, chosen.glow), (20.0, None));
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
