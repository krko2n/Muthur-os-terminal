//! The start sequence, in the three steps of the desktop edition: the mark,
//! a log that scrolls past with a progress bar, then the name. The log says
//! what was found on this machine; nothing in it is made up.

use crate::text::LargeText;
use crate::theme::{GlyphSet, Glyphs, Palette, Role};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use std::time::Duration;
use unicode_width::UnicodeWidthStr;

const MARK_UNTIL: Duration = Duration::from_millis(700);
const LOG_UNTIL: Duration = Duration::from_millis(2500);
/// How long the whole sequence takes when no key skips it.
pub const LENGTH: Duration = Duration::from_millis(3300);
/// Time between two pictures of the sequence.
pub const FRAME: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Plain,
    Ok,
    Warn,
}

/// What the sequence calls itself, as the start presets of the desktop
/// edition: the words of its first step and the two lines above its log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Wording {
    /// `None` shows the mark, a large M.
    first: Option<&'static str>,
    wake: &'static str,
    title: &'static str,
    subtitle: &'static str,
}

const CORE: Wording = Wording {
    first: None,
    wake: "C O R E   W A K E",
    title: "MUTHUR CORE",
    subtitle: "SESSION HANDOFF",
};

#[derive(Debug)]
pub struct Boot {
    lines: Vec<(Tag, String)>,
    wording: Wording,
}

fn centred(buffer: &mut Buffer, area: Rect, y: u16, text: &str, role: Role, palette: &Palette) {
    let width = text.width() as u16;
    if y < area.bottom() && width <= area.width {
        let x = area.x + (area.width - width) / 2;
        buffer.set_string(x, y, text, palette.style(role));
    }
}

impl Boot {
    pub fn new(lines: Vec<(Tag, String)>) -> Boot {
        Boot {
            lines,
            wording: CORE,
        }
    }

    /// The same sequence in the words of another start preset: `bios` or
    /// `crt`. Any other name keeps the words of MUTHUR's own.
    pub fn styled(mut self, preset: &str) -> Boot {
        self.wording = match preset {
            "bios" => Wording {
                first: Some("MUTHUR SETUP UTILITY"),
                wake: "C M O S   C H E C K",
                title: "CMOS SETUP UTILITY",
                subtitle: "POWER-ON SELF TEST",
            },
            "crt" => Wording {
                first: Some("GPU MONITOR"),
                wake: "S I G N A L   A C Q U I R E D",
                title: "RECORDER TERMINAL",
                subtitle: "SIGNAL TRACE",
            },
            _ => CORE,
        };
        self
    }

    /// How many lines of the log are out after `elapsed`. They come fast at
    /// first and slower towards the end, as on the desktop.
    fn lines_shown(&self, elapsed: Duration) -> usize {
        let span = (LOG_UNTIL - MARK_UNTIL).as_secs_f32() * 0.85;
        let share = (elapsed.saturating_sub(MARK_UNTIL).as_secs_f32() / span).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - share) * (1.0 - share);
        (eased * self.lines.len() as f32).round() as usize
    }

    pub fn draw(&self, buffer: &mut Buffer, elapsed: Duration, palette: &Palette, set: GlyphSet) {
        let area = *buffer.area();
        buffer.set_style(area, palette.style(Role::Text));
        if area.width < 20 || area.height < 6 {
            return;
        }
        let glyphs = Glyphs::of(set);
        let middle = area.y + area.height / 2;
        let large = |dot_width| LargeText {
            glyphs: set,
            dot_width,
        };

        if elapsed < MARK_UNTIL {
            let mark = large(2);
            let top = middle.saturating_sub(mark.rows() / 2 + 1);
            match self.wording.first {
                Some(words) => {
                    centred(
                        buffer,
                        area,
                        middle.saturating_sub(1),
                        words,
                        Role::Accent,
                        palette,
                    );
                }
                None => {
                    let x = area.x + area.width.saturating_sub(mark.width("M")) / 2;
                    mark.draw(buffer, x, top, "M", palette.style(Role::Accent));
                }
            }
            centred(
                buffer,
                area,
                top + mark.rows() + 1,
                self.wording.wake,
                Role::Label,
                palette,
            );
            return;
        }

        if elapsed >= LOG_UNTIL {
            let title = if large(2).width("MUTHUR") + 4 <= area.width {
                large(2)
            } else {
                large(1)
            };
            let width = title.width("MUTHUR");
            if width + 2 > area.width {
                centred(buffer, area, middle, "M U T H U R", Role::Accent, palette);
                return;
            }
            let top = middle.saturating_sub(title.rows() / 2);
            let x = area.x + (area.width - width) / 2;
            title.draw(buffer, x, top, "MUTHUR", palette.style(Role::Accent));
            return;
        }

        // The log.
        let left = area.x + 2;
        let width = usize::from(area.width - 4);
        buffer.set_stringn(
            left,
            area.y + 1,
            self.wording.title,
            width,
            palette.style(Role::Accent),
        );
        buffer.set_stringn(
            left,
            area.y + 2,
            self.wording.subtitle,
            width,
            palette.style(Role::Label),
        );
        let rule = glyphs.horizontal.repeat(width);
        buffer.set_string(left, area.y + 3, &rule, palette.style(Role::AccentDim));

        let shown = self.lines_shown(elapsed);
        let rows = usize::from(area.height.saturating_sub(8));
        let first = shown.saturating_sub(rows);
        for (row, (tag, text)) in self.lines[first..shown].iter().enumerate() {
            let y = area.y + 4 + row as u16;
            let mut x = left;
            let tagged = match tag {
                Tag::Plain => None,
                Tag::Ok => Some(("  OK  ", Role::Ok)),
                Tag::Warn => Some((" WARN ", Role::Warn)),
            };
            if let Some((word, role)) = tagged {
                buffer.set_string(x, y, "[", palette.style(Role::Label));
                buffer.set_string(x + 1, y, word, palette.style(role));
                buffer.set_string(x + 7, y, "]", palette.style(Role::Label));
                x += 9;
            }
            let room = width.saturating_sub(usize::from(x - left));
            buffer.set_stringn(x, y, text, room, palette.style(Role::Text));
        }

        // Progress, with the name of the step it is in.
        let share = shown as f32 / self.lines.len().max(1) as f32;
        let y = area.bottom() - 3;
        let step = match share {
            share if share < 0.34 => "WAKE",
            share if share < 0.67 => "VERIFY",
            _ => "HANDOFF",
        };
        let percent = format!("{:>3.0}%", share * 100.0);
        buffer.set_string(left, y, step, palette.style(Role::Label));
        let percent_x = left + (width - percent.width()) as u16;
        buffer.set_string(percent_x, y, &percent, palette.style(Role::Accent));
        let filled = (share * width as f32).round() as usize;
        let full = glyphs.bar_full.repeat(filled);
        let end = buffer
            .set_stringn(left, y + 1, full, width, palette.style(Role::Accent))
            .0;
        let rest = glyphs.bar_empty.repeat(width - filled);
        buffer.set_string(end, y + 1, rest, palette.style(Role::AccentDim));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ColorDepth, MOTHER};
    use ratatui_core::style::Color;

    fn boot() -> Boot {
        let mut lines = vec![(Tag::Plain, "MUTHUR CORE // COLD START".to_string())];
        lines.extend((1..=8).map(|number| (Tag::Ok, format!("Started unit {number}."))));
        lines.push((
            Tag::Warn,
            "No network address; continuing offline.".to_string(),
        ));
        Boot::new(lines)
    }

    fn draw(at: u64, width: u16, height: u16, set: GlyphSet) -> (Buffer, Vec<String>) {
        let mut buffer = Buffer::empty(Rect::new(0, 0, width, height));
        let palette = Palette::new(MOTHER, ColorDepth::Ansi16);
        boot().draw(&mut buffer, Duration::from_millis(at), &palette, set);
        let rows = (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect();
        (buffer, rows)
    }

    #[test]
    fn the_sequence_goes_from_the_mark_through_the_log_to_the_name() {
        let (_, mark) = draw(100, 80, 24, GlyphSet::Plain);
        assert!(mark.join("\n").contains("C O R E   W A K E"));
        assert!(
            mark.join("").contains("██      ██"),
            "the mark is drawn large"
        );

        let (buffer, log) = draw(1500, 80, 24, GlyphSet::Plain);
        assert_eq!(log[1], "  MUTHUR CORE");
        assert_eq!(log[2], "  SESSION HANDOFF");
        assert_eq!(log[4], "  MUTHUR CORE // COLD START");
        assert_eq!(log[5], "  [  OK  ] Started unit 1.");
        assert_eq!(buffer[(5, 5)].fg, Color::Indexed(10));
        assert!(
            log[21].starts_with("  HANDOFF") && log[21].ends_with('%'),
            "{}",
            log[21]
        );
        assert!(
            log[22].contains('█') && log[22].contains('░'),
            "{}",
            log[22]
        );

        // At the end of the log every line is out, the warning in yellow.
        let (buffer, log) = draw(2450, 80, 24, GlyphSet::Plain);
        assert_eq!(
            log[13],
            "  [ WARN ] No network address; continuing offline."
        );
        assert_eq!(buffer[(4, 13)].fg, Color::Indexed(11));
        assert!(log[21].ends_with("100%"));
        assert!(!log[22].contains('░'));

        let (_, title) = draw(3000, 80, 24, GlyphSet::Plain);
        let name: Vec<&String> = title.iter().filter(|row| row.contains('█')).collect();
        assert_eq!(name.len(), 5, "five rows of dots:\n{}", title.join("\n"));
        assert!(name[0].trim_start().starts_with("██      ██  ██    ██"));
    }

    #[test]
    fn lines_come_fast_first_and_all_are_out_before_the_name() {
        let boot = boot();
        let at = |ms| boot.lines_shown(Duration::from_millis(ms));
        assert_eq!(at(0), 0);
        assert_eq!(at(700), 0);
        let (early, late) = (at(1100) - at(700), at(2300) - at(1900));
        assert!(early > late, "{early} lines early, {late} late");
        assert_eq!(at(2400), 10);
    }

    #[test]
    fn a_long_log_scrolls_and_a_small_screen_still_gets_the_name() {
        let (_, log) = draw(2450, 60, 12, GlyphSet::Plain);
        // Four lines fit: the last four.
        assert_eq!(log[4], "  [  OK  ] Started unit 6.");
        assert_eq!(log[7], "  [ WARN ] No network address; continuing offline.");

        let (_, small) = draw(3000, 40, 8, GlyphSet::Rich);
        assert_eq!(small.iter().filter(|row| !row.is_empty()).count(), 3);
        let (_, tiny) = draw(3000, 24, 8, GlyphSet::Plain);
        assert!(tiny.join("").contains("M U T H U R"));
        // Too small for anything: nothing is drawn, nothing breaks.
        for (width, height) in [(0, 0), (10, 3), (19, 6)] {
            draw(1500, width, height, GlyphSet::Plain);
        }
    }

    #[test]
    fn the_other_start_presets_say_the_same_in_their_own_words() {
        let words = |preset: &str, at: u64| {
            let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 24));
            let palette = Palette::new(MOTHER, ColorDepth::Ansi16);
            let boot = boot().styled(preset);
            boot.draw(
                &mut buffer,
                Duration::from_millis(at),
                &palette,
                GlyphSet::Plain,
            );
            (0..24)
                .map(|y| {
                    (0..80)
                        .map(|x| buffer[(x, y)].symbol())
                        .collect::<String>()
                        .trim_end()
                        .to_string()
                })
                .collect::<Vec<String>>()
        };
        // The first step: a line of its own where MUTHUR has its mark.
        let first = words("bios", 100).join("\n");
        assert!(first.contains("C M O S   C H E C K") && first.contains("MUTHUR SETUP UTILITY"));
        assert!(!first.contains("██"), "no large mark");
        let log = words("bios", 1500);
        assert_eq!(
            (log[1].as_str(), log[2].as_str()),
            ("  CMOS SETUP UTILITY", "  POWER-ON SELF TEST")
        );
        // The log under it is this machine's, whatever the preset.
        let text = log.join("\n");
        assert!(text.contains("COLD START") && text.contains("Started unit 1."));

        let first = words("crt", 100).join("\n");
        assert!(first.contains("S I G N A L   A C Q U I R E D") && first.contains("GPU MONITOR"));
        assert_eq!(words("crt", 1500)[1], "  RECORDER TERMINAL");
        // A name that is none of them is MUTHUR's own.
        assert_eq!(words("core", 1500), words("nothing", 1500));
        assert_eq!(words("core", 1500)[1], "  MUTHUR CORE");
        assert!(words("core", 1500).join("\n").contains("COLD START"));
    }
}
