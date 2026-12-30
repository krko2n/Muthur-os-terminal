//! Draws the real interface once, the way the renderer does, into a picture
//! file instead of a screen. For looking at the renderer's work on a machine
//! where it cannot run, and for timing it:
//!
//!   cargo run --release -p muthur-kms --example picture -- out.ppm [width height [font-size]]

use muthur_kms::backend::{Memory, PixelBackend};
use muthur_kms::raster::{Glow, Raster};
use muthur_tui::app::{App, Setup};
use muthur_tui::theme::{Capabilities, ColorDepth, GlyphSet};
use ratatui_core::layout::Rect;
use ratatui_core::terminal::Terminal;
use std::io::Write;
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let path = arguments
        .first()
        .ok_or("usage: picture <file.ppm> [width height [font-size]]")?;
    let number = |at: usize, default: f32| -> Result<f32, Box<dyn std::error::Error>> {
        Ok(match arguments.get(at) {
            Some(text) => text.parse()?,
            None => default,
        })
    };
    let (width, height) = (number(1, 1600.0)? as usize, number(2, 900.0)? as usize);
    let raster = Raster::new(width, height, number(3, 16.0)?, &[], Some(Glow::DEFAULT))?;
    let mut terminal = Terminal::new(PixelBackend::new(raster, Memory::new(width, height)))?;
    let size = terminal.size()?;

    let (events, queue) = sync_channel(64);
    let capabilities = Capabilities {
        depth: ColorDepth::TrueColor,
        glyphs: GlyphSet::Rich,
    };
    let screen = Rect::new(0, 0, size.width, size.height);
    let mut app = App::new(events, Setup::new(capabilities), screen)?;
    // Time for the shell to print its prompt and the core to measure.
    let until = Instant::now() + Duration::from_millis(2500);
    while Instant::now() < until {
        if let Ok(event) = queue.recv_timeout(Duration::from_millis(100)) {
            app.handle(event);
        }
        app.tick();
    }

    let frame = |terminal: &mut Terminal<PixelBackend<Memory>>, app: &App| {
        let started = Instant::now();
        terminal.draw(|frame| {
            if let Some(cursor) = app.render(frame.buffer_mut()) {
                frame.set_cursor_position(cursor);
            }
        })?;
        Ok::<Duration, std::io::Error>(started.elapsed())
    };
    // The first frame also turns every symbol into ink once; the second
    // whole frame is what scrolling a full screen costs.
    let first = frame(&mut terminal, &app)?;
    terminal.clear()?;
    let whole = frame(&mut terminal, &app)?;
    // The next second: the clocks and whatever readings changed.
    std::thread::sleep(Duration::from_millis(1100));
    for event in queue.try_iter() {
        app.handle(event);
    }
    app.tick();
    let next = frame(&mut terminal, &app)?;
    println!(
        "{}x{} cells; the first frame took {first:.1?}, a whole screen {whole:.1?}, \
         the next second {next:.1?}",
        size.width, size.height
    );

    let memory = terminal.backend().target();
    let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
    write!(file, "P6\n{width} {height}\n255\n")?;
    for [blue, green, red, _] in memory.pixels.as_chunks::<4>().0 {
        file.write_all(&[*red, *green, *blue])?;
    }
    Ok(())
}
