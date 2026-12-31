//! Text that is not a shell: wrapping to a width, a one-line input field and
//! the large letters of the clock and the title.

use crate::theme::{GlyphSet, Palette, Role};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_core::style::Style;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Breaks `text` into lines of at most `width` columns, at spaces where it
/// can. Line breaks in the text are kept; a word longer than a line is cut.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut used = 0;
        for word in paragraph.split(' ') {
            let length = word.width();
            let gap = usize::from(!line.is_empty());
            if used + gap + length <= width {
                if gap == 1 {
                    line.push(' ');
                }
                line.push_str(word);
                used += gap + length;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            // The word starts a line; cut it while it is longer than one.
            for character in word.chars() {
                let columns = character.width().unwrap_or(0);
                if used + columns > width {
                    lines.push(std::mem::take(&mut line));
                    used = 0;
                }
                line.push(character);
                used += columns;
            }
        }
        lines.push(line);
    }
    lines
}

/// What a key did to an input field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    /// The text changed.
    Edited,
    /// Enter: the text is ready.
    Submitted,
    /// Not a key for typing.
    Ignored,
}

/// One line of text being typed. Editing is at the end of the line, which is
/// all a question or an address needs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineInput {
    text: String,
}

impl LineInput {
    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn set(&mut self, text: &str) {
        self.text = text.to_string();
    }

    /// The text, leaving the field empty.
    pub fn take(&mut self) -> String {
        std::mem::take(&mut self.text)
    }

    pub fn insert(&mut self, text: &str) {
        self.text
            .extend(text.chars().filter(|character| !character.is_control()));
    }

    pub fn key(&mut self, key: &KeyEvent) -> Typed {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Enter => Typed::Submitted,
            KeyCode::Backspace => {
                self.text.pop();
                Typed::Edited
            }
            // As in a shell: Ctrl+U empties the line, Ctrl+W takes a word.
            KeyCode::Char('u') if control => {
                self.text.clear();
                Typed::Edited
            }
            KeyCode::Char('w') if control => {
                let kept = self.text.trim_end().rfind(' ').map_or(0, |space| space + 1);
                self.text.truncate(kept);
                Typed::Edited
            }
            KeyCode::Char(character) if !control => {
                self.text.push(character);
                Typed::Edited
            }
            _ => Typed::Ignored,
        }
    }
}

/// Draws an input field on one line and returns where its cursor is. A text
/// longer than the field shows its end, where typing happens.
pub fn draw_input(
    buffer: &mut Buffer,
    area: Rect,
    input: &LineInput,
    placeholder: &str,
    focused: bool,
    palette: &Palette,
) -> Option<(u16, u16)> {
    if area.width < 4 || area.is_empty() {
        return None;
    }
    let prompt = if focused {
        Role::Accent
    } else {
        Role::AccentDim
    };
    buffer.set_string(area.x, area.y, ">", palette.style(prompt));
    let room = usize::from(area.width - 3);
    let text = input.as_str();
    if text.is_empty() {
        if !focused {
            buffer.set_stringn(
                area.x + 2,
                area.y,
                placeholder,
                room,
                palette.style(Role::Label),
            );
        }
        return focused.then_some((area.x + 2, area.y));
    }
    let mut shown = String::new();
    let mut used = 0;
    for character in text.chars().rev() {
        let columns = character.width().unwrap_or(0);
        if used + columns > room {
            break;
        }
        used += columns;
        shown.insert(0, character);
    }
    buffer.set_string(area.x + 2, area.y, &shown, palette.style(Role::Text));
    focused.then_some((area.x + 2 + used as u16, area.y))
}

/// Dots of the large characters: five rows each, `#` is a lit dot.
fn large_shape(character: char) -> [&'static str; 5] {
    match character {
        '0' => ["###", "# #", "# #", "# #", "###"],
        '1' => [" # ", "## ", " # ", " # ", "###"],
        '2' => ["###", "  #", "###", "#  ", "###"],
        '3' => ["###", "  #", "###", "  #", "###"],
        '4' => ["# #", "# #", "###", "  #", "  #"],
        '5' => ["###", "#  ", "###", "  #", "###"],
        '6' => ["###", "#  ", "###", "# #", "###"],
        '7' => ["###", "  #", "  #", "  #", "  #"],
        '8' => ["###", "# #", "###", "# #", "###"],
        '9' => ["###", "# #", "###", "  #", "###"],
        ':' => [" ", "#", " ", "#", " "],
        'M' => ["#   #", "## ##", "# # #", "#   #", "#   #"],
        'U' => ["#  #", "#  #", "#  #", "#  #", "####"],
        'T' => ["#####", "  #  ", "  #  ", "  #  ", "  #  "],
        'H' => ["#  #", "#  #", "####", "#  #", "#  #"],
        'R' => ["### ", "#  #", "### ", "# # ", "#  #"],
        _ => [" ", " ", " ", " ", " "],
    }
}

/// How large text is drawn: two rows of dots in one line where the font has
/// half blocks, one row a line with full blocks otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LargeText {
    pub glyphs: GlyphSet,
    /// Columns one dot takes: 1, or 2 for a title.
    pub dot_width: u16,
}

impl LargeText {
    pub fn rows(&self) -> u16 {
        match self.glyphs {
            GlyphSet::Rich => 3,
            GlyphSet::Plain => 5,
        }
    }

    pub fn width(&self, text: &str) -> u16 {
        let dots: usize = text
            .chars()
            .map(|character| large_shape(character)[0].len() + 1)
            .sum();
        (dots.saturating_sub(1)) as u16 * self.dot_width
    }

    /// Draws `text` with its top left corner at `x`, `y`.
    pub fn draw(&self, buffer: &mut Buffer, x: u16, y: u16, text: &str, style: Style) {
        let mut left = x;
        for character in text.chars() {
            let shape = large_shape(character);
            let lit = |row: usize, column: usize| {
                shape
                    .get(row)
                    .is_some_and(|dots| dots.as_bytes().get(column) == Some(&b'#'))
            };
            for column in 0..shape[0].len() {
                for row in 0..usize::from(self.rows()) {
                    let symbol = match self.glyphs {
                        GlyphSet::Plain => [" ", "█"][usize::from(lit(row, column))],
                        GlyphSet::Rich => match (lit(row * 2, column), lit(row * 2 + 1, column)) {
                            (true, true) => "█",
                            (true, false) => "▀",
                            (false, true) => "▄",
                            (false, false) => " ",
                        },
                    };
                    for repeat in 0..self.dot_width {
                        let cell_x = left + column as u16 * self.dot_width + repeat;
                        if let Some(cell) = buffer.cell_mut((cell_x, y + row as u16)) {
                            cell.set_symbol(symbol).set_style(style);
                        }
                    }
                }
            }
            left += (shape[0].len() as u16 + 1) * self.dot_width;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ColorDepth, MOTHER};
    use ratatui_crossterm::crossterm::event::KeyEventKind;

    fn press(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        let mut key = KeyEvent::new(code, modifiers);
        key.kind = KeyEventKind::Press;
        key
    }

    fn rows(buffer: &Buffer) -> Vec<String> {
        let area = *buffer.area();
        (area.top()..area.bottom())
            .map(|y| {
                (area.left()..area.right())
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn text_is_wrapped_at_spaces_and_long_words_are_cut() {
        assert_eq!(
            wrap("boil the water first", 9),
            ["boil the", "water", "first"]
        );
        assert_eq!(wrap("one\n\ntwo", 9), ["one", "", "two"]);
        assert_eq!(wrap("abcdefghij kl", 4), ["abcd", "efgh", "ij", "kl"]);
        // Width is counted in columns, not bytes: these letters take one each.
        assert_eq!(wrap("žluťoučký kůň", 9), ["žluťoučký", "kůň"]);
        // Words that fill a line exactly stay on it.
        assert_eq!(wrap("ab cd ef", 5), ["ab cd", "ef"]);
        assert_eq!(wrap("", 5), [""]);
        assert_eq!(wrap("a", 0), ["a"]);
    }

    #[test]
    fn an_input_field_takes_typing_and_the_keys_of_a_shell_line() {
        let mut input = LineInput::default();
        for character in "boil water".chars() {
            assert_eq!(
                input.key(&press(KeyCode::Char(character), KeyModifiers::NONE)),
                Typed::Edited
            );
        }
        input.key(&press(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(input.as_str(), "boil wate");
        input.key(&press(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!(input.as_str(), "boil ");
        input.insert("ž\x1b[31m\n");
        assert_eq!(
            input.as_str(),
            "boil ž[31m",
            "control characters are not typed"
        );
        assert_eq!(
            input.key(&press(KeyCode::Enter, KeyModifiers::NONE)),
            Typed::Submitted
        );
        assert_eq!(
            input.key(&press(KeyCode::F(5), KeyModifiers::NONE)),
            Typed::Ignored
        );
        input.key(&press(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(input.take(), "");
    }

    #[test]
    fn a_long_input_shows_its_end_and_the_cursor_after_it() {
        let palette = Palette::new(MOTHER, ColorDepth::Ansi16);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 10, 1));
        let mut input = LineInput::default();
        let area = *buffer.area();
        let empty = draw_input(&mut buffer, area, &input, "Ask", false, &palette);
        assert_eq!((rows(&buffer)[0].as_str(), empty), ("> Ask", None));

        input.set("abcdefghijkl");
        let cursor = draw_input(&mut buffer, area, &input, "Ask", true, &palette);
        assert_eq!(rows(&buffer)[0], "> fghijkl");
        assert_eq!(cursor, Some((9, 0)));
    }

    #[test]
    fn large_text_uses_half_blocks_only_where_the_font_has_them() {
        let style = Style::default();
        let plain = LargeText {
            glyphs: GlyphSet::Plain,
            dot_width: 1,
        };
        let mut buffer = Buffer::empty(Rect::new(0, 0, 9, 5));
        plain.draw(&mut buffer, 0, 0, "1:7", style);
        assert_eq!(
            rows(&buffer),
            [
                " #    ###",
                "##  #   #",
                " #      #",
                " #  #   #",
                "###     #"
            ]
            .map(|row| row.replace('#', "█"))
        );
        assert_eq!((plain.rows(), plain.width("1:7")), (5, 9));

        let rich = LargeText {
            glyphs: GlyphSet::Rich,
            dot_width: 1,
        };
        let mut buffer = Buffer::empty(Rect::new(0, 0, 3, 3));
        rich.draw(&mut buffer, 0, 0, "2", style);
        assert_eq!(rows(&buffer), ["▀▀█", "█▀▀", "▀▀▀"]);
        assert_eq!(rich.rows(), 3);

        let title = LargeText {
            glyphs: GlyphSet::Plain,
            dot_width: 2,
        };
        assert_eq!(
            title.width("MUTHUR"),
            (5 + 1 + 4 + 1 + 5 + 1 + 4 + 1 + 4 + 1 + 4) * 2
        );
    }
}
