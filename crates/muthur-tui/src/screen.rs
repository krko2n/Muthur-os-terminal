//! The screen of one pane: a terminal emulator that reads what a program
//! prints and keeps the grid of characters it would show.
//!
//! The emulation itself is `alacritty_terminal`, the library behind the
//! Alacritty terminal (see docs/TEXT_INTERFACE.md for the choice). This file
//! is the only one that knows about it.

use crate::keys::ScrollBy;
use crate::theme::{CellAttributes, CellColor, Palette, Rgb};
use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{self, Color, CursorShape, NamedColor, Processor};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use std::cell::{Cell as Shared, RefCell};
use std::rc::Rc;
use std::time::Instant;

/// Lines of output kept above the screen for scrolling back.
const HISTORY_LINES: usize = 5000;

struct Size {
    columns: usize,
    rows: usize,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.columns
    }
}

/// Collects what the emulator wants to tell the program: answers to its
/// questions about the terminal.
#[derive(Clone)]
struct Answers {
    bytes: Rc<RefCell<Vec<u8>>>,
    /// Text and background of the theme, which can change while it runs.
    colors: Rc<Shared<(Rgb, Rgb)>>,
}

impl EventListener for Answers {
    fn send_event(&self, event: Event) {
        match event {
            Event::PtyWrite(text) => self.bytes.borrow_mut().extend_from_slice(text.as_bytes()),
            // Editors ask for the colours to choose a light or dark scheme.
            Event::ColorRequest(index, format) => {
                let color = match index {
                    index if index == NamedColor::Foreground as usize => self.colors.get().0,
                    index if index == NamedColor::Background as usize => self.colors.get().1,
                    _ => return,
                };
                let answer = format(ansi::Rgb {
                    r: color.0,
                    g: color.1,
                    b: color.2,
                });
                self.bytes.borrow_mut().extend_from_slice(answer.as_bytes());
            }
            _ => {}
        }
    }
}

pub struct Screen {
    term: Term<Answers>,
    parser: Processor,
    answers: Answers,
    /// Where the selection was started, and whether by words.
    anchor: Option<(Point, SelectionType)>,
}

impl Screen {
    /// An empty screen. `text` and `background` are the colours a program is
    /// told when it asks.
    pub fn new(columns: u16, rows: u16, text: Rgb, background: Rgb) -> Self {
        let answers = Answers {
            bytes: Rc::default(),
            colors: Rc::new(Shared::new((text, background))),
        };
        let config = Config {
            scrolling_history: HISTORY_LINES,
            ..Config::default()
        };
        let term = Term::new(config, &Self::dimensions(columns, rows), answers.clone());
        Screen {
            term,
            parser: Processor::new(),
            answers,
            anchor: None,
        }
    }

    fn dimensions(columns: u16, rows: u16) -> Size {
        Size {
            columns: usize::from(columns.max(1)),
            rows: usize::from(rows.max(1)),
        }
    }

    /// The colours a program is told from now on: the theme changed.
    pub fn set_colors(&mut self, text: Rgb, background: Rgb) {
        self.answers.colors.set((text, background));
    }

    /// Reads output of the program.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
    }

    /// A program may ask to hold back a half-drawn picture. Shows it anyway
    /// when the program never said it was finished; returns the time to call
    /// again, if any.
    pub fn finish_overdue_update(&mut self, now: Instant) -> Option<Instant> {
        let deadline = self.parser.sync_timeout().sync_timeout()?;
        if deadline > now {
            return Some(deadline);
        }
        self.parser.stop_sync(&mut self.term);
        None
    }

    /// What the emulator answered to the program since the last call. It has
    /// to be written to the program's input.
    pub fn take_answers(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.answers.bytes.borrow_mut())
    }

    pub fn size(&self) -> (u16, u16) {
        (self.term.columns() as u16, self.term.screen_lines() as u16)
    }

    pub fn resize(&mut self, columns: u16, rows: u16) {
        if self.size() != (columns.max(1), rows.max(1)) {
            self.term.resize(Self::dimensions(columns, rows));
        }
    }

    /// The program switched the arrow keys to their application codes.
    pub fn application_cursor(&self) -> bool {
        self.term.mode().contains(TermMode::APP_CURSOR)
    }

    /// The program wants pasted text marked as such.
    pub fn bracketed_paste(&self) -> bool {
        self.term.mode().contains(TermMode::BRACKETED_PASTE)
    }

    /// A full-screen program (editor, pager, monitor) has the screen.
    pub fn full_screen_program(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    /// Whether the program asked to be told about the mouse, and then
    /// whether in the newer form and whether also while it moves with a
    /// button held.
    pub fn mouse_reports(&self) -> Option<(bool, bool)> {
        let mode = self.term.mode();
        mode.intersects(TermMode::MOUSE_MODE).then(|| {
            (
                mode.contains(TermMode::SGR_MOUSE),
                mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION),
            )
        })
    }

    /// The place in the output of a cell of the view.
    fn point(&self, column: u16, row: u16) -> Point {
        let offset = self.term.grid().display_offset() as i32;
        let last = self.term.columns().saturating_sub(1);
        Point::new(
            Line(i32::from(row) - offset),
            Column(usize::from(column).min(last)),
        )
    }

    /// Starts selecting text at a cell of the view. `words` selects whole
    /// words.
    pub fn select_from(&mut self, column: u16, row: u16, words: bool) {
        let kind = if words {
            SelectionType::Semantic
        } else {
            SelectionType::Simple
        };
        let point = self.point(column, row);
        let mut selection = Selection::new(kind, point, Side::Left);
        if words {
            selection.update(point, Side::Right);
        }
        self.term.selection = Some(selection);
        self.anchor = Some((point, kind));
    }

    /// Extends the selection to a cell of the view. The cell it started at
    /// and this one are both part of it, whichever comes first.
    pub fn select_to(&mut self, column: u16, row: u16) {
        let point = self.point(column, row);
        let Some((anchor, kind)) = self.anchor else {
            return;
        };
        let (from, to) = if point < anchor {
            (Side::Right, Side::Left)
        } else {
            (Side::Left, Side::Right)
        };
        let mut selection = Selection::new(kind, anchor, from);
        selection.update(point, to);
        self.term.selection = Some(selection);
    }

    pub fn clear_selection(&mut self) {
        self.term.selection = None;
        self.anchor = None;
    }

    /// The selected text, if any is selected.
    pub fn selected_text(&self) -> Option<String> {
        self.term
            .selection_to_string()
            .filter(|text| !text.is_empty())
    }

    pub fn scroll(&mut self, by: ScrollBy) {
        self.term.scroll_display(match by {
            ScrollBy::Lines(lines) => Scroll::Delta(lines),
            ScrollBy::PageUp => Scroll::PageUp,
            ScrollBy::PageDown => Scroll::PageDown,
            ScrollBy::Top => Scroll::Top,
            ScrollBy::Bottom => Scroll::Bottom,
        });
    }

    /// How many lines the view is above the newest output, and how many
    /// there are to look back through.
    pub fn scrolled_back(&self) -> (usize, usize) {
        (
            self.term.grid().display_offset(),
            self.term.grid().history_size(),
        )
    }

    /// Column and row of the cursor, unless the program hid it or the view is
    /// scrolled away from it.
    pub fn cursor(&self) -> Option<(u16, u16)> {
        let content = self.term.renderable_content();
        if content.cursor.shape == CursorShape::Hidden {
            return None;
        }
        let row = content.cursor.point.line.0 + content.display_offset as i32;
        let row = u16::try_from(row).ok()?;
        (usize::from(row) < self.term.screen_lines())
            .then_some((content.cursor.point.column.0 as u16, row))
    }

    /// The text of one row as it is shown, without trailing spaces.
    pub fn row_text(&self, row: u16) -> String {
        let line = Line(i32::from(row) - self.term.grid().display_offset() as i32);
        let mut text = String::new();
        for column in 0..self.term.columns() {
            let cell = &self.term.grid()[Point::new(line, Column(column))];
            if !cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                push_symbol(&mut text, cell);
            }
        }
        text.truncate(text.trim_end().len());
        text
    }

    /// All rows that are shown, joined by line breaks.
    pub fn text(&self) -> String {
        let rows: Vec<String> = (0..self.size().1).map(|row| self.row_text(row)).collect();
        rows.join("\n")
    }

    /// Draws the screen into `area`, which has the size the screen was given.
    pub fn draw(&self, area: Rect, buffer: &mut Buffer, palette: &Palette) {
        let content = self.term.renderable_content();
        let offset = content.display_offset as i32;
        let selection = content.selection;
        let mut symbol = String::new();
        for indexed in content.display_iter {
            let row = indexed.point.line.0 + offset;
            let column = indexed.point.column.0;
            if row < 0 || row >= i32::from(area.height) || column >= usize::from(area.width) {
                continue;
            }
            let position = (area.x + column as u16, area.y + row as u16);
            let Some(target) = buffer.cell_mut(position) else {
                continue;
            };
            let cell = indexed.cell;
            symbol.clear();
            // The second half of a wide character belongs to the first.
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                symbol.push(' ');
            } else {
                push_symbol(&mut symbol, cell);
            }
            target.set_symbol(&symbol);
            let mut look = attributes(cell.flags);
            // Selected text is shown the other way round.
            if selection.is_some_and(|selection| selection.contains(indexed.point)) {
                look.inverse = !look.inverse;
            }
            target.set_style(palette.cell(cell_color(cell.fg), cell_color(cell.bg), look));
        }
    }
}

/// The character of a cell with its accents; a space for what has no shape.
fn push_symbol(text: &mut String, cell: &Cell) {
    let hidden = cell.flags.contains(Flags::HIDDEN) || cell.c.is_control();
    text.push(if hidden { ' ' } else { cell.c });
    if !hidden {
        text.extend(cell.zerowidth().into_iter().flatten());
    }
}

fn attributes(flags: Flags) -> CellAttributes {
    CellAttributes {
        bold: flags.contains(Flags::BOLD),
        dim: flags.contains(Flags::DIM),
        italic: flags.contains(Flags::ITALIC),
        underline: flags.intersects(Flags::ALL_UNDERLINES),
        strikeout: flags.contains(Flags::STRIKEOUT),
        inverse: flags.contains(Flags::INVERSE),
    }
}

fn cell_color(color: Color) -> CellColor {
    match color {
        Color::Spec(rgb) => CellColor::Rgb(Rgb(rgb.r, rgb.g, rgb.b)),
        Color::Indexed(index) => CellColor::Indexed(index),
        Color::Named(name) => match name as usize {
            index @ 0..=15 => CellColor::Indexed(index as u8),
            // The dim variants of the eight colours.
            index
                if (NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize)
                    .contains(&index) =>
            {
                CellColor::Indexed((index - NamedColor::DimBlack as usize) as u8)
            }
            _ => CellColor::Default,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ColorDepth, MOTHER};
    use ratatui_core::style::{Color as ScreenColor, Modifier};

    fn screen(columns: u16, rows: u16) -> Screen {
        Screen::new(columns, rows, MOTHER.text, MOTHER.background)
    }

    fn shown(input: &str) -> String {
        let mut screen = screen(20, 5);
        screen.feed(input.as_bytes());
        screen.text().trim_end().to_string()
    }

    #[test]
    fn text_wraps_and_scrolls_like_on_a_terminal() {
        assert_eq!(shown("one\r\ntwo"), "one\ntwo");
        assert_eq!(
            shown("0123456789abcdefghijKLM"),
            "0123456789abcdefghij\nKLM"
        );
        assert_eq!(shown("1\r\n2\r\n3\r\n4\r\n5\r\n6"), "2\n3\n4\n5\n6");
    }

    // What ncurses programs such as htop send when the locale is not UTF-8.
    #[test]
    fn line_drawing_characters_are_translated() {
        assert_eq!(shown("\x1b(0lqqk\x1b(B ok"), "┌──┐ ok");
    }

    #[test]
    fn editing_sequences_of_full_screen_programs_work() {
        // Insert mode, as readline and vim use it.
        assert_eq!(shown("abc\r\x1b[4hXY\x1b[4l"), "XYabc");
        // A scroll region: only the middle lines move.
        assert_eq!(
            shown("top\r\na\r\nb\r\nc\r\nbottom\x1b[2;4r\x1b[4;1H\nnew\x1b[r"),
            "top\nb\nc\nnew\nbottom"
        );
        // Saving and restoring the cursor.
        assert_eq!(shown("ab\x1b[s\x1b[5;5Hx\x1b[uc"), "abc\n\n\n\n    x");
        // Erasing and absolute positions.
        assert_eq!(shown("hello world\x1b[1;6H\x1b[K\x1b[2;3Hx"), "hello\n  x");
        // A tab stop set by the program.
        assert_eq!(shown("\x1b[3g\x1b[5G\x1bH\rA\tB"), "A   B");
    }

    #[test]
    fn a_full_screen_program_gets_its_own_screen_and_gives_it_back() {
        let mut screen = screen(20, 5);
        screen.feed(b"$ vim");
        assert!(!screen.full_screen_program());
        screen.feed(b"\x1b[?1049h\x1b[2J\x1b[Hedited text\x1b[?1h");
        assert!(screen.full_screen_program());
        assert!(screen.application_cursor());
        assert_eq!(screen.text().trim_end(), "edited text");
        screen.feed(b"\x1b[?1l\x1b[?1049l");
        assert!(!screen.full_screen_program());
        assert!(!screen.application_cursor());
        assert_eq!(screen.text().trim_end(), "$ vim");
    }

    #[test]
    fn questions_of_programs_are_answered() {
        let mut screen = screen(20, 5);
        // What kind of terminal are you, and where is the cursor?
        screen.feed(b"\x1b[c\x1b[3;5H\x1b[6n");
        assert_eq!(screen.take_answers(), b"\x1b[?6c\x1b[3;5R");
        assert_eq!(screen.take_answers(), b"");
        // What is the background colour?
        screen.feed(b"\x1b]11;?\x07");
        let answer = String::from_utf8(screen.take_answers()).unwrap();
        assert_eq!(answer, "\x1b]11;rgb:0505/0808/0d0d\x07");
        // After a change of theme the answer is the new background.
        screen.set_colors(Rgb(255, 255, 255), Rgb(16, 32, 48));
        screen.feed(b"\x1b]11;?\x07");
        let answer = String::from_utf8(screen.take_answers()).unwrap();
        assert_eq!(answer, "\x1b]11;rgb:1010/2020/3030\x07");
    }

    #[test]
    fn resizing_rewraps_lines_instead_of_cutting_them() {
        let mut screen = screen(20, 5);
        screen.feed(b"0123456789ABCDEFGHIJ");
        screen.resize(10, 5);
        assert_eq!(screen.size(), (10, 5));
        // The cursor keeps its row, so the first half moves up out of sight.
        assert_eq!(screen.text().trim_end(), "ABCDEFGHIJ");
        screen.scroll(ScrollBy::Top);
        assert_eq!(screen.text().trim_end(), "0123456789\nABCDEFGHIJ");
        screen.resize(20, 5);
        assert_eq!(screen.text().trim_end(), "0123456789ABCDEFGHIJ");
        // Nothing is too small to survive.
        screen.resize(0, 0);
        assert_eq!(screen.size(), (1, 1));
    }

    #[test]
    fn accented_and_wide_characters_keep_their_place() {
        let mut screen = screen(20, 3);
        // Precomposed, combining (e + caron), and a wide character.
        screen.feed("Příliš žluťoučký\r\ne\u{30c}x\r\n日本 ok".as_bytes());
        assert_eq!(screen.row_text(0), "Příliš žluťoučký");
        assert_eq!(screen.row_text(1), "e\u{30c}x");
        assert_eq!(screen.row_text(2), "日本 ok");
        assert_eq!(screen.cursor(), Some((7, 2)), "two columns per wide one");

        let mut buffer = Buffer::empty(Rect::new(0, 0, 20, 3));
        let palette = Palette::new(MOTHER, ColorDepth::TrueColor);
        screen.draw(Rect::new(0, 0, 20, 3), &mut buffer, &palette);
        assert_eq!(buffer[(1, 0)].symbol(), "ř");
        assert_eq!(buffer[(0, 1)].symbol(), "e\u{30c}");
        assert_eq!(buffer[(1, 1)].symbol(), "x");
        assert_eq!(buffer[(0, 2)].symbol(), "日");
        assert_eq!(buffer[(2, 2)].symbol(), "本");
        assert_eq!(buffer[(5, 2)].symbol(), "o");
    }

    #[test]
    fn the_view_scrolls_back_through_old_output() {
        let mut screen = screen(10, 3);
        for line in 1..=10 {
            screen.feed(format!("line {line}\r\n").as_bytes());
        }
        assert_eq!(screen.row_text(0), "line 9");
        assert_eq!(screen.scrolled_back(), (0, 8));
        screen.scroll(ScrollBy::PageUp);
        assert_eq!(screen.row_text(0), "line 6");
        assert_eq!(screen.cursor(), None, "the cursor is below the view");
        screen.scroll(ScrollBy::Lines(1));
        assert_eq!(screen.row_text(0), "line 5");
        screen.scroll(ScrollBy::Top);
        assert_eq!(screen.row_text(0), "line 1");
        screen.scroll(ScrollBy::Bottom);
        assert_eq!(screen.row_text(0), "line 9");
        assert_eq!(screen.cursor(), Some((0, 2)));
    }

    #[test]
    fn colours_and_attributes_reach_the_screen() {
        let mut screen = screen(10, 2);
        screen
            .feed(b"\x1b[1;32mG\x1b[0;38;2;255;85;85mR\x1b[0;7mI\x1b[0m.\x1b[8mH\x1b[0m\x1b[?25l");
        assert_eq!(screen.cursor(), None, "the program hid it");
        let area = Rect::new(3, 1, 10, 2);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 20, 4));
        let palette = Palette::new(MOTHER, ColorDepth::TrueColor);
        screen.draw(area, &mut buffer, &palette);

        let green = &buffer[(3, 1)];
        assert_eq!(green.symbol(), "G");
        assert_eq!(green.fg, ScreenColor::Indexed(2));
        assert!(green.modifier.contains(Modifier::BOLD));
        assert_eq!(buffer[(4, 1)].fg, ScreenColor::Rgb(255, 85, 85));
        let inverse = &buffer[(5, 1)];
        assert_eq!(inverse.bg, ScreenColor::Rgb(0xaa, 0xcf, 0xd1));
        assert_eq!(inverse.fg, ScreenColor::Rgb(0x05, 0x08, 0x0d));
        assert_eq!(buffer[(6, 1)].bg, ScreenColor::Rgb(0x05, 0x08, 0x0d));
        assert_eq!(buffer[(7, 1)].symbol(), " ", "hidden text is not shown");
        // Nothing is drawn outside the pane.
        assert_eq!(buffer[(2, 1)], ratatui_core::buffer::Cell::default());
        assert_eq!(buffer[(13, 1)], ratatui_core::buffer::Cell::default());
    }

    #[test]
    fn a_picture_held_back_too_long_is_shown_anyway() {
        let mut screen = screen(10, 2);
        screen.feed(b"\x1b[?2026hhalf");
        assert_eq!(screen.text().trim_end(), "", "held back as asked");
        let deadline = screen
            .finish_overdue_update(Instant::now())
            .expect("an update is open");
        assert_eq!(screen.finish_overdue_update(deadline), None);
        assert_eq!(screen.text().trim_end(), "half");
        assert_eq!(screen.finish_overdue_update(Instant::now()), None);
    }

    #[test]
    fn a_program_that_asks_for_the_mouse_is_told_in_its_form() {
        let mut screen = screen(20, 5);
        assert_eq!(screen.mouse_reports(), None);
        // Clicks only, in the old form.
        screen.feed(b"\x1b[?1000h");
        assert_eq!(screen.mouse_reports(), Some((false, false)));
        // The newer form, and movement with a button held.
        screen.feed(b"\x1b[?1006h\x1b[?1002h");
        assert_eq!(screen.mouse_reports(), Some((true, true)));
        screen.feed(b"\x1b[?1000l\x1b[?1002l");
        assert_eq!(screen.mouse_reports(), None);
    }

    #[test]
    fn text_is_selected_by_cells_by_words_and_across_lines() {
        let mut screen = screen(20, 5);
        screen.feed(b"open the pod-bay\r\ndoors please\r\n");
        assert_eq!(screen.selected_text(), None);
        // From a cell to a cell, both of them in it.
        screen.select_from(5, 0, false);
        assert_eq!(screen.selected_text(), None, "a click selects nothing");
        screen.select_to(11, 0);
        assert_eq!(screen.selected_text().as_deref(), Some("the pod"));
        // On to the next line: the end of the first comes along.
        screen.select_to(4, 1);
        assert_eq!(
            screen.selected_text().as_deref(),
            Some("the pod-bay\ndoors")
        );
        // Backwards works the same.
        screen.select_from(4, 1, false);
        screen.select_to(9, 0);
        assert_eq!(screen.selected_text().as_deref(), Some("pod-bay\ndoors"));
        // A word at once.
        screen.select_from(7, 1, true);
        assert_eq!(screen.selected_text().as_deref(), Some("please"));
        screen.clear_selection();
        assert_eq!(screen.selected_text(), None);
    }

    #[test]
    fn what_is_selected_is_what_the_view_shows_there() {
        let mut screen = screen(20, 3);
        for number in 1..=20 {
            screen.feed(format!("line {number}\r\n").as_bytes());
        }
        screen.scroll(ScrollBy::Lines(5));
        let top = screen.row_text(0);
        screen.select_from(0, 0, false);
        screen.select_to(19, 0);
        assert_eq!(screen.selected_text().as_deref(), Some(top.trim_end()));
        assert!(top.starts_with("line 1"), "{top}");
    }
}
