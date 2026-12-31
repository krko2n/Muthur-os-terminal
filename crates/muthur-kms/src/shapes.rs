//! Symbols that are drawn, not taken from a font: lines, blocks, shades and
//! arrows. A font's own versions leave gaps between cells or are missing; these
//! fill their cell exactly, so lines meet and bars are solid.

/// How much ink each pixel of one cell gets, 0 to 255.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    width: usize,
    height: usize,
    data: Vec<u8>,
}

impl Coverage {
    /// An empty cell of this size, reusing the memory of the last one.
    pub fn reset(&mut self, width: usize, height: usize) {
        self.width = width;
        self.height = height;
        self.data.clear();
        self.data.resize(width * height, 0);
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn at(&self, x: usize, y: usize) -> u8 {
        self.data[y * self.width + x]
    }

    /// Inks one pixel; what lies outside the cell is left out. Ink only gets
    /// darker: strokes that cross do not add up.
    pub fn put(&mut self, x: i32, y: i32, amount: u8) {
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            let pixel = &mut self.data[y as usize * self.width + x as usize];
            *pixel = (*pixel).max(amount);
        }
    }

    /// Inks the rectangle from (`left`, `top`) up to, not including,
    /// (`right`, `bottom`).
    pub fn fill(&mut self, left: i32, top: i32, right: i32, bottom: i32, amount: u8) {
        for y in top.max(0)..bottom.min(self.height as i32) {
            for x in left.max(0)..right.min(self.width as i32) {
                self.put(x, y, amount);
            }
        }
    }
}

/// Which ways a line symbol reaches from the middle of its cell: left,
/// right, up, down. Heavy, double and rounded lines are drawn as plain ones.
fn arms(symbol: char) -> Option<[bool; 4]> {
    Some(match symbol {
        '─' | '━' | '═' => [true, true, false, false],
        '│' | '┃' | '║' => [false, false, true, true],
        '┌' | '┏' | '╔' | '╭' => [false, true, false, true],
        '┐' | '┓' | '╗' | '╮' => [true, false, false, true],
        '└' | '┗' | '╚' | '╰' => [false, true, true, false],
        '┘' | '┛' | '╝' | '╯' => [true, false, true, false],
        '├' | '┣' | '╠' => [false, true, true, true],
        '┤' | '┫' | '╣' => [true, false, true, true],
        '┬' | '┳' | '╦' => [true, true, false, true],
        '┴' | '┻' | '╩' => [true, true, true, false],
        '┼' | '╋' | '╬' => [true, true, true, true],
        '╴' => [true, false, false, false],
        '╶' => [false, true, false, false],
        '╵' => [false, false, true, false],
        '╷' => [false, false, false, true],
        _ => return None,
    })
}

/// Which quarters of the cell a quadrant symbol fills: upper left, upper
/// right, lower left, lower right.
fn quarters(symbol: char) -> Option<[bool; 4]> {
    Some(match symbol {
        '▖' => [false, false, true, false],
        '▗' => [false, false, false, true],
        '▘' => [true, false, false, false],
        '▙' => [true, false, true, true],
        '▚' => [true, false, false, true],
        '▛' => [true, true, true, false],
        '▜' => [true, true, false, true],
        '▝' => [false, true, false, false],
        '▞' => [false, true, true, false],
        '▟' => [false, true, true, true],
        _ => return None,
    })
}

/// Draws `symbol` into `ink` if it is one of the drawn symbols. Says whether
/// it was; everything else comes from a font.
pub fn draw(symbol: char, ink: &mut Coverage) -> bool {
    let (width, height) = (ink.width() as i32, ink.height() as i32);
    // Lines are as thick as the strokes of the letters at this size.
    let thick = ((height + 8) / 16).max(1);
    let (centre_x, centre_y) = ((width - thick) / 2, (height - thick) / 2);
    let eighths = |count: u32, of: i32| (of * count as i32 + 4) / 8;

    if let Some([left, right, up, down]) = arms(symbol) {
        if left {
            ink.fill(0, centre_y, centre_x + thick, centre_y + thick, 255);
        }
        if right {
            ink.fill(centre_x, centre_y, width, centre_y + thick, 255);
        }
        if up {
            ink.fill(centre_x, 0, centre_x + thick, centre_y + thick, 255);
        }
        if down {
            ink.fill(centre_x, centre_y, centre_x + thick, height, 255);
        }
        return true;
    }
    if let Some([upper_left, upper_right, lower_left, lower_right]) = quarters(symbol) {
        let (half_x, half_y) = (width / 2, height / 2);
        for (lit, left, top, right, bottom) in [
            (upper_left, 0, 0, half_x, half_y),
            (upper_right, half_x, 0, width, half_y),
            (lower_left, 0, half_y, half_x, height),
            (lower_right, half_x, half_y, width, height),
        ] {
            if lit {
                ink.fill(left, top, right, bottom, 255);
            }
        }
        return true;
    }
    match symbol {
        '█' => ink.fill(0, 0, width, height, 255),
        '▀' => ink.fill(0, 0, width, height / 2, 255),
        '▐' => ink.fill(width / 2, 0, width, height, 255),
        '▔' => ink.fill(0, 0, width, eighths(1, height), 255),
        '▕' => ink.fill(width - eighths(1, width), 0, width, height, 255),
        // The lower one to seven eighths.
        '▁'..='▇' => {
            let filled = eighths(symbol as u32 - 0x2580, height);
            ink.fill(0, height - filled, width, height, 255);
        }
        // The left seven to one eighths.
        '▉'..='▏' => {
            let filled = eighths(8 - (symbol as u32 - 0x2588), width);
            ink.fill(0, 0, filled, height, 255);
        }
        // Shades are an even tone here, not a pattern of dots.
        '░' => ink.fill(0, 0, width, height, 64),
        '▒' => ink.fill(0, 0, width, height, 128),
        '▓' => ink.fill(0, 0, width, height, 191),
        '■' => {
            let side = (width * 3 / 4).max(2);
            let (left, top) = ((width - side) / 2, (height - side) / 2);
            ink.fill(left, top, left + side, top + side, 255);
        }
        '↑' | '↓' => {
            let (top, bottom) = (height / 5, height - height / 5);
            let head = (width / 2 - 1).max(1);
            ink.fill(centre_x, top, centre_x + thick, bottom, 255);
            for step in 0..head {
                let y = if symbol == '↑' {
                    top + step
                } else {
                    bottom - 1 - step
                };
                ink.fill(centre_x - step, y, centre_x + thick + step, y + 1, 255);
            }
        }
        '←' | '→' => {
            let (left, right) = (width / 8, width - width / 8);
            let head = (width / 2 - 1).max(1).min(height / 4);
            ink.fill(left, centre_y, right, centre_y + thick, 255);
            for step in 0..head {
                let x = if symbol == '←' {
                    left + step
                } else {
                    right - 1 - step
                };
                ink.fill(x, centre_y - step, x + 1, centre_y + thick + step, 255);
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cell as rows of `#` (inked more than half) and `.`.
    fn picture(symbol: char, width: usize, height: usize) -> Vec<String> {
        let mut ink = Coverage::default();
        ink.reset(width, height);
        assert!(draw(symbol, &mut ink), "{symbol} is a drawn symbol");
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| if ink.at(x, y) > 127 { '#' } else { '.' })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn lines_reach_the_edges_of_their_cell_so_that_they_meet() {
        assert_eq!(
            picture('─', 6, 6),
            ["......", "......", "######", "......", "......", "......"]
        );
        assert_eq!(picture('│', 6, 4), ["..#...", "..#...", "..#...", "..#..."]);
        // A corner goes right and down from the middle, and nowhere else.
        assert_eq!(
            picture('┌', 6, 6),
            ["......", "......", "..####", "..#...", "..#...", "..#..."]
        );
        assert_eq!(
            picture('┤', 6, 6),
            ["..#...", "..#...", "###...", "..#...", "..#...", "..#..."]
        );
        // Larger cells get thicker lines.
        let tall = picture('─', 8, 32);
        assert_eq!(tall.iter().filter(|row| row.contains('#')).count(), 2);
    }

    #[test]
    fn blocks_fill_their_share_of_the_cell() {
        let lit = |symbol| {
            picture(symbol, 8, 16)
                .iter()
                .filter(|row| *row == "########")
                .count()
        };
        assert_eq!(lit('█'), 16);
        assert_eq!((lit('▀'), lit('▄')), (8, 8));
        assert_eq!(picture('▀', 8, 16)[0], "########");
        assert_eq!(picture('▄', 8, 16)[15], "########");
        // The graph levels rise by an eighth of the cell each.
        let levels: Vec<usize> = "▁▂▃▄▅▆▇█".chars().map(lit).collect();
        assert_eq!(levels, [2, 4, 6, 8, 10, 12, 14, 16]);
        assert_eq!(picture('▌', 8, 2), ["####....", "####...."]);
        assert_eq!(picture('▐', 8, 2), ["....####", "....####"]);
        assert_eq!(picture('▚', 4, 4), ["##..", "##..", "..##", "..##"]);
    }

    #[test]
    fn shades_are_even_tones_and_a_dot_is_a_centred_square() {
        let tone = |symbol| {
            let mut ink = Coverage::default();
            ink.reset(4, 4);
            draw(symbol, &mut ink);
            (0..4).map(|at| ink.at(at, at)).collect::<Vec<u8>>()
        };
        assert_eq!(tone('░'), [64; 4]);
        assert_eq!(tone('▒'), [128; 4]);
        assert_eq!(tone('▓'), [191; 4]);
        assert_eq!(
            picture('■', 8, 10),
            [
                "........", "........", ".######.", ".######.", ".######.", ".######.", ".######.",
                ".######.", "........", "........"
            ]
        );
    }

    #[test]
    fn sideways_arrows_have_their_head_at_the_end_they_point_to() {
        let ink_in = |symbol: char, columns: std::ops::Range<usize>| {
            picture(symbol, 8, 16)
                .iter()
                .map(|row| row[columns.clone()].matches('#').count())
                .sum::<usize>()
        };
        assert!(ink_in('←', 0..4) > ink_in('←', 4..8));
        assert!(ink_in('→', 4..8) > ink_in('→', 0..4));
        assert_eq!(ink_in('←', 0..4), ink_in('→', 4..8));
    }

    #[test]
    fn arrows_point_the_way_they_say() {
        let up = picture('↑', 8, 16);
        let down = picture('↓', 8, 16);
        let widest = |rows: &[String]| {
            rows.iter()
                .enumerate()
                .max_by_key(|(_, row)| row.matches('#').count())
                .map(|(at, _)| at)
        };
        // The head is the widest part: near the top going up, near the
        // bottom going down. Both have a stem through the middle.
        assert!(widest(&up) < Some(8), "{up:#?}");
        assert!(widest(&down) > Some(8), "{down:#?}");
        assert!(up[8].contains('#') && down[8].contains('#'));
    }

    #[test]
    fn letters_are_left_to_the_font() {
        let mut ink = Coverage::default();
        ink.reset(8, 16);
        for symbol in ['A', 'ž', ' ', '·', '…'] {
            assert!(!draw(symbol, &mut ink), "{symbol}");
        }
    }
}
