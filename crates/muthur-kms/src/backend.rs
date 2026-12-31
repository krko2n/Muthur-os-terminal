//! The second way to show the interface. Ratatui asks a backend to show the
//! cells that changed; the text interface's backend writes them to a terminal,
//! this one paints them as pixels. The interface itself cannot tell the two
//! apart.

use crate::input::Desk;
use crate::raster::{copy_parts, Area, Ink, Raster, Rgb};
use muthur_tui::graphics::{Look, Picture, Surface};
use muthur_tui::theme::indexed_rgb;
use ratatui_core::backend::{Backend, ClearType, WindowSize};
use ratatui_core::buffer::Cell;
use ratatui_core::layout::{Position, Size};
use ratatui_core::style::{Color, Modifier};
use std::io;
use std::sync::Arc;

/// Where the pixels go: a graphics card, or memory in the tests.
pub trait Target {
    /// Shows the finished picture `frame`, `width` pixels a row and four
    /// bytes a pixel (blue, green, red, unused), of which `parts` changed
    /// since the last call.
    fn present(&mut self, frame: &[u8], width: usize, parts: &[Area]) -> io::Result<()>;

    /// True once after the picture on the target was lost, for instance to
    /// another console: all of it is then drawn again.
    fn lost_picture(&mut self) -> bool {
        false
    }
}

/// Colours of cells that name none. The interface always names its own; these
/// are for what a program in a shell leaves at the terminal's default.
const DEFAULT_TEXT: Rgb = [0xaa, 0xaa, 0xaa];
const DEFAULT_BACKGROUND: Rgb = [0, 0, 0];

fn rgb(color: Color, default: Rgb) -> Rgb {
    let indexed = |index: u8| {
        let color = indexed_rgb(index);
        [color.0, color.1, color.2]
    };
    match color {
        Color::Reset => default,
        Color::Rgb(red, green, blue) => [red, green, blue],
        Color::Indexed(index) => indexed(index),
        Color::Black => indexed(0),
        Color::Red => indexed(1),
        Color::Green => indexed(2),
        Color::Yellow => indexed(3),
        Color::Blue => indexed(4),
        Color::Magenta => indexed(5),
        Color::Cyan => indexed(6),
        Color::Gray => indexed(7),
        Color::DarkGray => indexed(8),
        Color::LightRed => indexed(9),
        Color::LightGreen => indexed(10),
        Color::LightYellow => indexed(11),
        Color::LightBlue => indexed(12),
        Color::LightMagenta => indexed(13),
        Color::LightCyan => indexed(14),
        Color::White => indexed(15),
    }
}

/// A cell's colours and ink as they are painted.
fn paint(cell: &Cell) -> (Rgb, Rgb, Ink) {
    let modifier = cell.modifier;
    let mut text = rgb(cell.fg, DEFAULT_TEXT);
    let mut background = rgb(cell.bg, DEFAULT_BACKGROUND);
    if modifier.contains(Modifier::REVERSED) {
        std::mem::swap(&mut text, &mut background);
    }
    if modifier.contains(Modifier::DIM) {
        // Dim text is part of the way to its background.
        for (part, behind) in text.iter_mut().zip(background) {
            *part = ((u16::from(*part) * 3 + u16::from(behind) * 2) / 5) as u8;
        }
    }
    let ink = Ink {
        bold: modifier.contains(Modifier::BOLD),
        underline: modifier.contains(Modifier::UNDERLINED),
        crossed: modifier.contains(Modifier::CROSSED_OUT),
    };
    (text, background, ink)
}

/// Shows the interface as pixels on `target`.
pub struct PixelBackend<T: Target> {
    raster: Raster,
    target: T,
    cursor: Position,
    cursor_shown: bool,
    desk: Option<Arc<Desk>>,
}

impl<T: Target> PixelBackend<T> {
    pub fn new(raster: Raster, target: T) -> Self {
        PixelBackend {
            raster,
            target,
            cursor: Position::ORIGIN,
            cursor_shown: false,
            desk: None,
        }
    }

    /// Draws the mouse pointer of `desk`, and tells it where the cells are
    /// and which keyboard layout is chosen.
    pub fn with_desk(mut self, desk: Arc<Desk>) -> Self {
        desk.set_grid(self.raster.measures());
        self.desk = Some(desk);
        self
    }

    pub fn raster(&self) -> &Raster {
        &self.raster
    }

    pub fn target(&self) -> &T {
        &self.target
    }

    fn place_cursor(&mut self) {
        let cursor = self.cursor_shown.then_some((self.cursor.x, self.cursor.y));
        self.raster.set_cursor(cursor);
    }

    fn blank(&mut self, cells: impl Iterator<Item = (u16, u16)>) {
        for (x, y) in cells {
            self.raster
                .draw_cell(x, y, " ", DEFAULT_TEXT, DEFAULT_BACKGROUND, Ink::default());
        }
    }
}

impl<T: Target> Backend for PixelBackend<T> {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        for (x, y, cell) in content {
            let (text, background, ink) = paint(cell);
            let hidden = cell.modifier.contains(Modifier::HIDDEN);
            let symbol = if hidden { " " } else { cell.symbol() };
            self.raster.draw_cell(x, y, symbol, text, background, ink);
        }
        Ok(())
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.cursor_shown = false;
        self.place_cursor();
        Ok(())
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.cursor_shown = true;
        self.place_cursor();
        Ok(())
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        Ok(self.cursor)
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        self.cursor = position.into();
        self.place_cursor();
        Ok(())
    }

    fn clear(&mut self) -> io::Result<()> {
        self.clear_region(ClearType::All)
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        let (columns, rows) = self.raster.grid();
        let Position { x, y } = self.cursor;
        let row = |y: u16, from: u16, to: u16| (from..to).map(move |x| (x, y));
        let lines = |from: u16, to: u16| (from..to).flat_map(move |y| row(y, 0, columns));
        match clear_type {
            ClearType::All => self.blank(lines(0, rows)),
            ClearType::AfterCursor => {
                self.blank(row(y, x, columns).chain(lines(y.saturating_add(1), rows)));
            }
            ClearType::BeforeCursor => self.blank(lines(0, y).chain(row(y, 0, x))),
            ClearType::CurrentLine => self.blank(row(y, 0, columns)),
            ClearType::UntilNewLine => self.blank(row(y, x, columns)),
        }
        Ok(())
    }

    fn size(&self) -> io::Result<Size> {
        let (columns, rows) = self.raster.grid();
        Ok(Size::new(columns, rows))
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        let (columns, rows) = self.raster.grid();
        let (width, height) = self.raster.size();
        Ok(WindowSize {
            columns_rows: Size::new(columns, rows),
            pixels: Size::new(
                width.min(usize::from(u16::MAX)) as u16,
                height.min(usize::from(u16::MAX)) as u16,
            ),
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.target.lost_picture() {
            self.raster.redraw_all();
        }
        if let Some(desk) = &self.desk {
            self.raster.set_pointer(desk.pointer.get());
        }
        let parts = self.raster.compose_frame();
        let width = self.raster.size().0;
        self.target.present(self.raster.frame(), width, &parts)
    }
}

impl<T: Target> Surface for PixelBackend<T> {
    fn prepare(&mut self, look: &Look) {
        // A change of the letters' size changes the grid: the interface
        // finds that out from `size` and draws everything again.
        self.raster.restyle(look);
        if let Some(desk) = &self.desk {
            desk.set_grid(self.raster.measures());
            desk.set_layout(look.keyboard);
        }
    }

    fn show(&mut self, pictures: Vec<Picture>) {
        self.raster.show(pictures);
    }
}

/// A screen in memory: what the tests and the picture example draw on.
pub struct Memory {
    pub width: usize,
    pub height: usize,
    /// Four bytes a pixel: blue, green, red and one unused.
    pub pixels: Vec<u8>,
    /// How often something was written, and the rectangle around what was
    /// written last.
    pub updates: usize,
    pub last: Option<Area>,
    /// Set to have everything drawn again with the next frame.
    pub lost: bool,
}

impl Memory {
    pub fn new(width: usize, height: usize) -> Memory {
        Memory {
            width,
            height,
            pixels: vec![0; width * height * 4],
            updates: 0,
            last: None,
            lost: false,
        }
    }

    pub fn at(&self, x: usize, y: usize) -> Rgb {
        let at = (y * self.width + x) * 4;
        [self.pixels[at + 2], self.pixels[at + 1], self.pixels[at]]
    }
}

impl Target for Memory {
    fn present(&mut self, frame: &[u8], width: usize, parts: &[Area]) -> io::Result<()> {
        copy_parts(frame, width, parts, &mut self.pixels, self.width * 4);
        if let Some(around) = parts.iter().copied().reduce(Area::joined) {
            self.updates += 1;
            self.last = Some(around);
        }
        Ok(())
    }

    fn lost_picture(&mut self) -> bool {
        std::mem::take(&mut self.lost)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_core::buffer::Buffer;
    use ratatui_core::layout::Rect;
    use ratatui_core::style::Style;
    use ratatui_core::terminal::Terminal;

    const GREEN: Rgb = [0, 255, 65];
    const NIGHT: Rgb = [5, 8, 13];

    fn terminal() -> Terminal<PixelBackend<Memory>> {
        let raster = Raster::new(320, 200, 16.0, &[], None).expect("the typeface loads");
        Terminal::new(PixelBackend::new(raster, Memory::new(320, 200))).expect("a terminal")
    }

    /// How many pixels of the cell at (`x`, `y`) have `color`.
    fn count(terminal: &Terminal<PixelBackend<Memory>>, x: u16, y: u16, color: Rgb) -> usize {
        let backend = terminal.backend();
        let area = backend.raster().cell_area(x, y, 1);
        (area.y..area.bottom())
            .flat_map(|y| (area.x..area.right()).map(move |x| (x, y)))
            .filter(|(x, y)| backend.target().at(*x, *y) == color)
            .count()
    }

    fn cell_size(terminal: &Terminal<PixelBackend<Memory>>) -> usize {
        let (width, height) = terminal.backend().raster().cell();
        width * height
    }

    #[test]
    fn the_interface_gets_a_grid_of_cells_like_any_terminal() {
        let terminal = terminal();
        let (width, height) = terminal.backend().raster().cell();
        let size = terminal.size().expect("a size");
        assert_eq!(
            (size.width, size.height),
            ((320 / width) as u16, (200 / height) as u16)
        );
    }

    #[test]
    fn what_ratatui_draws_arrives_as_pixels_in_the_colours_of_the_cells() {
        let mut terminal = terminal();
        let all = cell_size(&terminal);
        let style = Style::new()
            .fg(Color::Rgb(0, 255, 65))
            .bg(Color::Rgb(5, 8, 13));
        terminal
            .draw(|frame| {
                let area = frame.area();
                frame.buffer_mut().set_style(area, style);
                frame.buffer_mut().set_string(1, 1, "█M", style);
            })
            .expect("a frame");
        assert_eq!(count(&terminal, 1, 1, GREEN), all, "a full block");
        // A letter inks part of its cell, mostly with soft edges.
        let letter = all - count(&terminal, 2, 1, NIGHT);
        assert!(
            letter > 20 && letter < all / 2,
            "a letter: {letter} of {all}"
        );
        assert_eq!(count(&terminal, 5, 3, NIGHT), all, "an empty cell");
        assert_eq!(terminal.backend().target().updates, 1);

        // The next frame sends only the cell that differs.
        terminal
            .draw(|frame| {
                let area = frame.area();
                frame.buffer_mut().set_style(area, style);
                frame.buffer_mut().set_string(1, 1, "█M", style);
                frame.buffer_mut().set_string(7, 2, "█", style);
            })
            .expect("a frame");
        let backend = terminal.backend();
        assert_eq!(backend.target().updates, 2);
        assert_eq!(
            backend.target().last,
            Some(backend.raster().cell_area(7, 2, 1))
        );

        // And nothing at all when the frame is the same.
        terminal
            .draw(|frame| {
                let area = frame.area();
                frame.buffer_mut().set_style(area, style);
                frame.buffer_mut().set_string(1, 1, "█M", style);
                frame.buffer_mut().set_string(7, 2, "█", style);
            })
            .expect("a frame");
        assert_eq!(terminal.backend().target().updates, 2);
    }

    #[test]
    fn colours_by_number_and_by_name_are_those_of_the_console() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 4, 1));
        buffer.set_string(0, 0, "a", Style::new().fg(Color::Indexed(196)));
        buffer.set_string(
            1,
            0,
            "b",
            Style::new().fg(Color::Red).bg(Color::Indexed(232)),
        );
        buffer.set_string(2, 0, "c", Style::new());
        buffer.set_string(3, 0, "d", Style::new().fg(Color::LightGreen));
        let colours: Vec<(Rgb, Rgb)> = (0..4)
            .map(|x| {
                let (text, background, _) = paint(&buffer[(x, 0)]);
                (text, background)
            })
            .collect();
        assert_eq!(colours[0], ([255, 0, 0], [0, 0, 0]));
        assert_eq!(colours[1], ([0xaa, 0, 0], [8, 8, 8]));
        assert_eq!(colours[2], (DEFAULT_TEXT, DEFAULT_BACKGROUND));
        assert_eq!(colours[3].0, [0x55, 0xff, 0x55]);
    }

    #[test]
    fn reversed_dim_bold_and_hidden_cells_are_painted_as_such() {
        let style = Style::new()
            .fg(Color::Rgb(250, 250, 250))
            .bg(Color::Rgb(0, 0, 100));
        let mut buffer = Buffer::empty(Rect::new(0, 0, 3, 1));
        buffer.set_string(0, 0, "a", style.add_modifier(Modifier::REVERSED));
        buffer.set_string(1, 0, "b", style.add_modifier(Modifier::DIM));
        let bold = Modifier::BOLD | Modifier::UNDERLINED | Modifier::CROSSED_OUT;
        buffer.set_string(2, 0, "c", style.add_modifier(bold));
        assert_eq!(
            paint(&buffer[(0, 0)]),
            ([0, 0, 100], [250, 250, 250], Ink::default())
        );
        assert_eq!(paint(&buffer[(1, 0)]).0, [150, 150, 190]);
        let all = Ink {
            bold: true,
            underline: true,
            crossed: true,
        };
        assert_eq!(paint(&buffer[(2, 0)]).2, all);

        let mut terminal = terminal();
        let cell = cell_size(&terminal);
        terminal
            .draw(|frame| {
                let hidden = style.add_modifier(Modifier::HIDDEN);
                frame.buffer_mut().set_string(0, 0, "█", hidden);
            })
            .expect("a frame");
        assert_eq!(count(&terminal, 0, 0, [0, 0, 100]), cell, "nothing shows");
    }

    #[test]
    fn the_cursor_is_shown_where_the_interface_puts_it() {
        let mut terminal = terminal();
        let all = cell_size(&terminal);
        let style = Style::new()
            .fg(Color::Rgb(200, 200, 200))
            .bg(Color::Rgb(0, 0, 0));
        let mut frame_with = |cursor: Option<(u16, u16)>| {
            terminal
                .draw(|frame| {
                    let area = frame.area();
                    frame.buffer_mut().set_style(area, style);
                    if let Some(cursor) = cursor {
                        frame.set_cursor_position(cursor);
                    }
                })
                .expect("a frame");
            count(&terminal, 3, 2, [150, 150, 150])
        };
        assert_eq!(frame_with(None), 0);
        assert_eq!(frame_with(Some((3, 2))), all, "a block in the text colour");
        assert_eq!(frame_with(Some((4, 2))), 0, "it moved on");
        assert_eq!(frame_with(None), 0);
    }

    #[test]
    fn a_target_that_lost_its_picture_gets_all_of_it_again() {
        let mut terminal = terminal();
        let style = Style::new().fg(Color::Rgb(0, 255, 65));
        let frame = |terminal: &mut Terminal<PixelBackend<Memory>>| {
            terminal
                .draw(|frame| frame.buffer_mut().set_string(1, 1, "█", style))
                .expect("a frame");
        };
        frame(&mut terminal);
        let all = cell_size(&terminal);
        // Another console painted over it.
        terminal.backend_mut().target.pixels.fill(0x40);
        terminal.backend_mut().target.lost = true;
        frame(&mut terminal);
        assert_eq!(count(&terminal, 1, 1, GREEN), all);
        assert_eq!(
            count(&terminal, 6, 4, [0, 0, 0]),
            all,
            "the empty cells too"
        );
        let whole = Area {
            x: 0,
            y: 0,
            width: 320,
            height: 200,
        };
        assert_eq!(terminal.backend().target().last, Some(whole));
        // Once: the next frame sends nothing.
        frame(&mut terminal);
        assert_eq!(terminal.backend().target().updates, 2);
    }

    #[test]
    fn clearing_blanks_the_cells_it_names() {
        let raster = Raster::new(320, 200, 16.0, &[], None).expect("the typeface loads");
        let mut backend = PixelBackend::new(raster, Memory::new(320, 200));
        let (columns, rows) = backend.raster().grid();
        let mut buffer = Buffer::empty(Rect::new(0, 0, columns, rows));
        let red = Style::new().fg(Color::Rgb(255, 0, 0));
        for y in 0..rows {
            buffer.set_string(0, y, "█".repeat(usize::from(columns)), red);
        }
        let all = buffer.content().iter().enumerate().map(|(at, cell)| {
            let at = at as u16;
            (at % columns, at / columns, cell)
        });
        backend.draw(all).expect("drawn");
        backend.set_cursor_position((2, 1)).expect("a position");
        backend
            .clear_region(ClearType::AfterCursor)
            .expect("cleared");
        backend.flush().expect("shown");

        let lit = |x: u16, y: u16| {
            let area = backend.raster().cell_area(x, y, 1);
            backend.target().at(area.x, area.y) == [255, 0, 0]
        };
        assert!(lit(columns - 1, 0) && lit(1, 1), "before the cursor stays");
        assert!(!lit(2, 1) && !lit(columns - 1, 1) && !lit(0, rows - 1));
    }

    use crate::input::Grid;
    use muthur_tui::graphics::{Kind, Typeface};

    #[test]
    fn the_reader_of_the_mouse_knows_where_the_cells_are_and_which_layout_is_chosen() {
        let raster = Raster::new(320, 200, 16.0, &[], None).expect("the typeface loads");
        let desk = Arc::new(Desk::new(Grid {
            size: (1, 1),
            origin: (0, 0),
            cell: (1, 1),
            cells: (1, 1),
        }));
        let mut backend = PixelBackend::new(raster, Memory::new(320, 200)).with_desk(desk.clone());
        // From the start: the size of the screen and of the cells on it.
        let grid = desk.grid();
        let (columns, rows) = backend.raster().grid();
        assert_eq!((grid.size, grid.cells), ((320, 200), (columns, rows)));
        assert_eq!(grid.cell, backend.raster().cell());
        // A pixel in a cell is that cell, also for the last one.
        let last = backend.raster().cell_area(columns - 1, rows - 1, 1);
        assert_eq!(
            grid.cell_at(last.x + 1, last.y + 1),
            (columns - 1, rows - 1)
        );
        assert_eq!(grid.cell_at(grid.origin.0, grid.origin.1), (0, 0));
        assert_eq!(grid.cell_at(319, 199), (columns - 1, rows - 1));

        // Other letters and another layout: the reader is told both.
        backend.prepare(&Look {
            letter: Some(18),
            typeface: Typeface::Orbitron,
            keyboard: "de-DE",
            ..Look::default()
        });
        let changed = desk.grid();
        assert_ne!(changed.cell, grid.cell);
        assert_eq!(changed.cells, backend.raster().grid());
        assert_eq!(changed.cell, backend.raster().cell());
        assert_eq!(desk.layout(), "de-DE");
    }

    #[test]
    fn the_pointer_is_drawn_where_the_mouse_is_and_only_once_it_moved() {
        let raster = Raster::new(320, 200, 16.0, &[], None).expect("the typeface loads");
        let desk = Arc::new(Desk::new(raster.measures()));
        let backend = PixelBackend::new(raster, Memory::new(320, 200)).with_desk(desk.clone());
        let mut terminal = Terminal::new(backend).expect("a terminal");
        let lit = |terminal: &Terminal<PixelBackend<Memory>>| {
            (0..200usize)
                .flat_map(|y| (0..320usize).map(move |x| (x, y)))
                .filter(|(x, y)| terminal.backend().target().at(*x, *y) != [0, 0, 0])
                .collect::<Vec<_>>()
        };
        terminal.draw(|_| {}).expect("it draws");
        assert!(lit(&terminal).is_empty(), "no mouse, no pointer");

        desk.pointer.set(100, 60);
        terminal.draw(|_| {}).expect("it draws");
        let drawn = lit(&terminal);
        assert!(drawn.len() > 20, "{}", drawn.len());
        assert!(drawn
            .iter()
            .all(|(x, y)| (98..130).contains(x) && (58..90).contains(y)));

        // It follows the mouse without anything else being drawn.
        desk.pointer.set(250, 150);
        terminal.backend_mut().flush().expect("it shows");
        let moved = lit(&terminal);
        assert_eq!(moved.len(), drawn.len());
        assert!(moved.iter().all(|(x, y)| *x >= 248 && *y >= 148));
    }

    #[test]
    fn pictures_reach_the_screen_with_the_frame_they_belong_to() {
        let mut terminal = terminal();
        terminal.draw(|_| {}).expect("it draws");
        let bar = Picture {
            area: Rect::new(2, 2, 10, 1),
            kind: Kind::Bar {
                share: 1.0,
                color: muthur_tui::theme::Rgb(0, 255, 65),
                track: muthur_tui::theme::Rgb(0, 255, 65),
            },
        };
        terminal.backend_mut().show(vec![bar]);
        assert_eq!(
            count(&terminal, 4, 2, GREEN),
            0,
            "not before the frame is shown"
        );
        terminal.backend_mut().flush().expect("it shows");
        let (width, _) = terminal.backend().raster().cell();
        let filled = count(&terminal, 4, 2, GREEN);
        assert!(
            filled >= width * 2 && filled.is_multiple_of(width),
            "{filled}"
        );
        assert_eq!(count(&terminal, 13, 2, GREEN), 0, "nothing beside it");
        // The next frame is without it.
        terminal.backend_mut().show(Vec::new());
        terminal.backend_mut().flush().expect("it shows");
        assert_eq!(count(&terminal, 4, 2, GREEN), 0);
    }
}
