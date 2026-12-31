//! Where everything is on the screen, and the parts around the shells: the
//! tab bar, the titles of panes and the line of hints at the bottom.

use crate::keys::{Confirm, Mode, PowerAction, COMMANDS};
use crate::panels::{fit, fit_end};
use crate::theme::{Glyphs, Palette, Role};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use unicode_width::UnicodeWidthStr;

pub const SIDEBAR_WIDTH: u16 = 30;
/// Width of the panel at the right: the network and the assistant.
pub const RIGHT_WIDTH: u16 = 36;
/// From this width on the panel is shown without being asked for. Below it
/// the shells need the room: a console of 80 columns keeps all 80.
pub const PANEL_FROM_COLUMNS: u16 = 100;
pub const PANEL_FROM_ROWS: u16 = 16;
/// From this width on there is a panel at the right too, and from this
/// height on the deck with the file manager.
pub const RIGHT_FROM_COLUMNS: u16 = 150;
pub const DECK_FROM_ROWS: u16 = 40;
/// The smallest screen the interface draws on.
pub const SMALLEST: (u16, u16) = (20, 6);
/// The narrowest the shells may get to make room for the panel.
const SHELLS_AT_LEAST: u16 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Regions {
    /// The line of readings at the top.
    pub header: Rect,
    /// The system panel, when it is shown.
    pub sidebar: Option<Rect>,
    /// The line between the panel and the shells.
    pub sidebar_edge: Option<Rect>,
    /// The panel at the right, on a wide screen.
    pub right: Option<Rect>,
    pub right_edge: Option<Rect>,
    /// The file manager below everything, on a tall screen.
    pub deck: Option<Rect>,
    /// The keyboard on the screen, beside the file manager: only where the
    /// screen is divided as on the desktop.
    pub keyboard: Option<Rect>,
    pub tabs: Rect,
    /// Where the panes of the active tab are.
    pub panes: Rect,
    /// The line of hints at the bottom.
    pub footer: Rect,
}

/// Divides the screen as the desktop edition does: readings at the top, a
/// panel at each side of the shells and the deck below. `panels` is what the
/// user asked for with the panels command; `None` leaves it to the size of
/// the screen. A screen that is too small for anything gets no regions.
pub fn regions(area: Rect, panels: Option<bool>) -> Option<Regions> {
    if area.width < SMALLEST.0 || area.height < SMALLEST.1 {
        return None;
    }
    let header = Rect::new(area.x, area.y, area.width, 1);
    let footer = Rect::new(area.x, area.bottom() - 1, area.width, 1);
    let mut body = Rect::new(area.x, area.y + 1, area.width, area.height - 2);

    let fits = area.width >= SIDEBAR_WIDTH + 1 + SHELLS_AT_LEAST;
    let by_itself = area.width >= PANEL_FROM_COLUMNS && area.height >= PANEL_FROM_ROWS;
    let shown = fits && panels.unwrap_or(by_itself);

    let deck = (shown && area.height >= DECK_FROM_ROWS).then(|| {
        let height = (body.height / 4).clamp(8, 12);
        body.height -= height;
        Rect::new(body.x, body.bottom(), body.width, height)
    });
    let mut centre = body;
    let (mut sidebar, mut sidebar_edge, mut right, mut right_edge) = (None, None, None, None);
    if shown {
        sidebar = Some(Rect::new(body.x, body.y, SIDEBAR_WIDTH, body.height));
        sidebar_edge = Some(Rect::new(body.x + SIDEBAR_WIDTH, body.y, 1, body.height));
        centre.x += SIDEBAR_WIDTH + 1;
        centre.width -= SIDEBAR_WIDTH + 1;
    }
    if shown && area.width >= RIGHT_FROM_COLUMNS {
        centre.width -= RIGHT_WIDTH + 1;
        right_edge = Some(Rect::new(centre.right(), body.y, 1, body.height));
        right = Some(Rect::new(
            centre.right() + 1,
            body.y,
            RIGHT_WIDTH,
            body.height,
        ));
    }
    Some(Regions {
        header,
        sidebar,
        sidebar_edge,
        right,
        right_edge,
        deck,
        keyboard: None,
        tabs: Rect::new(centre.x, centre.y, centre.width, 1),
        panes: Rect::new(centre.x, centre.y + 1, centre.width, centre.height - 1),
        footer,
    })
}

/// Where a panel is drawn over the shells when the screen has no place of
/// its own for it: the assistant at the right, the file manager at the bottom.
pub fn overlays(panes: Rect) -> (Rect, Rect) {
    let ask_width = panes.width.min(44);
    let ask = Rect::new(panes.right() - ask_width, panes.y, ask_width, panes.height);
    let files_height = (panes.height / 2).clamp(panes.height.min(4), 12);
    let files = Rect::new(
        panes.x,
        panes.bottom() - files_height,
        panes.width,
        files_height,
    );
    (ask, files)
}

pub fn draw_too_small(buffer: &mut Buffer, palette: &Palette) {
    let area = *buffer.area();
    if area.is_empty() {
        return;
    }
    let width = usize::from(area.width);
    buffer.set_stringn(area.x, area.y, "MUTHUR", width, palette.style(Role::Accent));
    if area.height > 1 {
        let text = "needs a larger screen";
        buffer.set_stringn(area.x, area.y + 1, text, width, palette.style(Role::Text));
    }
}

pub fn draw_vertical_line(buffer: &mut Buffer, area: Rect, palette: &Palette, glyphs: &Glyphs) {
    for y in area.top()..area.bottom() {
        buffer.set_string(area.x, y, glyphs.vertical, palette.style(Role::AccentDim));
    }
}

/// The labels of the tab bar and the number of the first tab that is shown.
/// Names are shortened, then left out, before tabs go out of sight; the
/// active tab always stays in.
pub fn tab_labels(names: &[String], active: usize, width: u16, more: &str) -> (Vec<String>, usize) {
    let width = usize::from(width);
    let total = |labels: &[String]| labels.iter().map(|label| label.width() + 1).sum::<usize>();
    let numbered = |length: usize| -> Vec<String> {
        names
            .iter()
            .enumerate()
            .map(|(index, name)| match length {
                0 => format!(" {} ", index + 1),
                _ => format!(" {} {} ", index + 1, fit(name, length, more)),
            })
            .collect()
    };
    for length in [24, 12, 6, 0] {
        let labels = numbered(length);
        if total(&labels) <= width + 1 {
            return (labels, 0);
        }
    }
    // Numbers alone do not fit either: show the tabs around the active one.
    let labels = numbered(0);
    let mut first = active.min(labels.len().saturating_sub(1));
    let mut last = first;
    let mut used = labels.get(first).map_or(0, |label| label.width());
    loop {
        let before = first.checked_sub(1).map(|index| labels[index].width() + 1);
        let after = labels.get(last + 1).map(|label| label.width() + 1);
        match (before, after) {
            (Some(extra), _) if used + extra <= width => {
                first -= 1;
                used += extra;
            }
            (_, Some(extra)) if used + extra <= width => {
                last += 1;
                used += extra;
            }
            _ => break,
        }
    }
    (
        labels[first..=last.min(labels.len().saturating_sub(1))].to_vec(),
        first,
    )
}

/// Draws the tab bar. Returns where each tab that is shown is, by its
/// number, and the first column after the last of them.
pub fn draw_tabs(
    buffer: &mut Buffer,
    area: Rect,
    names: &[String],
    active: usize,
    palette: &Palette,
    glyphs: &Glyphs,
) -> (Vec<(usize, Rect)>, u16) {
    let mut places = Vec::new();
    if area.is_empty() {
        return (places, area.x);
    }
    let (labels, first) = tab_labels(names, active, area.width, glyphs.more);
    let mut x = area.x;
    for (offset, label) in labels.iter().enumerate() {
        let from = x;
        let role = if first + offset == active {
            Role::Selected
        } else {
            Role::Label
        };
        let room = usize::from(area.right().saturating_sub(x));
        x = buffer
            .set_stringn(x, area.y, label, room, palette.style(role))
            .0;
        places.push((first + offset, Rect::new(from, area.y, x - from, 1)));
        x += 1;
        if x >= area.right() {
            break;
        }
    }
    (places, x.min(area.right()))
}

/// The line above a pane in a tab with several. The focused one is filled
/// with the theme colour, so it is found at a glance in 16 colours too.
pub fn draw_pane_title(
    buffer: &mut Buffer,
    area: Rect,
    name: &str,
    focused: bool,
    palette: &Palette,
    glyphs: &Glyphs,
) {
    if area.is_empty() {
        return;
    }
    let width = usize::from(area.width);
    let name = fit_end(name, width.saturating_sub(4), glyphs.more);
    if focused {
        let style = palette.style(Role::Selected);
        buffer.set_string(area.x, area.y, " ".repeat(width), style);
        buffer.set_stringn(area.x + 1, area.y, &name, width.saturating_sub(1), style);
    } else {
        let style = palette.style(Role::AccentDim);
        buffer.set_string(area.x, area.y, glyphs.horizontal.repeat(width), style);
        let label = format!(" {name} ");
        buffer.set_stringn(area.x + 1, area.y, &label, width.saturating_sub(1), style);
    }
}

/// The commands as lines of at most `width` columns: key, then what it does.
pub fn command_help(width: u16) -> Vec<Vec<(&'static str, &'static str)>> {
    let width = usize::from(width);
    let mut lines: Vec<Vec<(&str, &str)>> = vec![Vec::new()];
    let mut used = 1;
    for (key, what) in COMMANDS {
        let length = key.len() + 1 + what.len() + 2;
        if used + length > width + 2 && !lines.last().is_some_and(Vec::is_empty) {
            lines.push(Vec::new());
            used = 1;
        }
        used += length;
        if let Some(line) = lines.last_mut() {
            line.push((key, what));
        }
    }
    lines
}

/// What the bottom of the screen says.
pub struct Footer<'a> {
    pub mode: Mode,
    /// Something that just went wrong or needs saying, and how urgent it is.
    pub notice: Option<(&'a str, Role)>,
    /// Folder of the focused shell.
    pub folder: &'a str,
    /// How far the focused shell is scrolled back, and how far it can be.
    pub scrolled: (usize, usize),
    /// The panel that has the keys instead of a shell: its name and keys.
    pub panel: Option<(&'a str, &'a str)>,
    /// Seconds left of a countdown.
    pub seconds: u64,
    /// The theme the picker shows, its number and how many there are.
    pub theme: (&'a str, usize, usize),
}

/// Draws the hints. In command mode they may need more than one line and
/// then cover the lowest lines of the shells; `screen` is the area they may
/// grow into upwards from `footer`.
pub fn draw_footer(
    buffer: &mut Buffer,
    footer: Rect,
    screen: Rect,
    content: &Footer,
    palette: &Palette,
    glyphs: &Glyphs,
) {
    if footer.is_empty() {
        return;
    }
    let text = palette.style(Role::Text);
    let label = palette.style(Role::Label);
    let blank = " ".repeat(usize::from(footer.width));

    if content.mode == Mode::Command {
        let lines = command_help(footer.width);
        let rows = (lines.len() as u16).min(footer.bottom() - screen.top());
        let top = footer.bottom() - rows;
        for (row, line) in lines.iter().take(usize::from(rows)).enumerate() {
            let y = top + row as u16;
            buffer.set_string(footer.x, y, &blank, text);
            let mut x = footer.x + 1;
            for (key, what) in line {
                let room = |x: u16| usize::from(footer.right().saturating_sub(x));
                x = buffer
                    .set_stringn(x, y, key, room(x), palette.style(Role::Accent))
                    .0;
                x = buffer.set_stringn(x + 1, y, what, room(x + 1), label).0 + 2;
            }
        }
        return;
    }

    buffer.set_string(footer.x, footer.y, &blank, text);
    let panel_badge;
    let (badge, message, right): (&str, String, String) = match content.mode {
        Mode::Normal | Mode::Command => match content.panel {
            Some((name, keys)) => {
                panel_badge = format!(" {name} ");
                (
                    panel_badge.as_str(),
                    keys.to_string(),
                    "Ctrl+Space commands".to_string(),
                )
            }
            None => (
                " Ctrl+Space ",
                "commands".to_string(),
                content.folder.to_string(),
            ),
        },
        Mode::Resize => (
            " RESIZE ",
            "Arrows move the border   Esc done".to_string(),
            String::new(),
        ),
        Mode::Scroll => (
            " SCROLL ",
            "PgUp PgDn Arrows Home End   Esc back to the prompt".to_string(),
            format!(
                "{} of {} lines back",
                content.scrolled.0, content.scrolled.1
            ),
        ),
        Mode::Confirm(Confirm::ClosePane) => (
            " CLOSE ",
            "A program is running in this shell. Close it?   Y yes   any other key no".to_string(),
            String::new(),
        ),
        Mode::Power => (
            " POWER ",
            "L leave MUTHUR   P power off   R restart   any other key cancels".to_string(),
            String::new(),
        ),
        Mode::Countdown(action) => (
            match action {
                PowerAction::Off => " POWER OFF ",
                PowerAction::Restart => " RESTART ",
            },
            format!("in {} s   any key cancels", content.seconds),
            String::new(),
        ),
        Mode::Palette => (
            " COMMANDS ",
            "Type to find   Arrows choose   Enter do it   Esc back".to_string(),
            String::new(),
        ),
        Mode::Themes => (
            " THEME ",
            format!(
                "< {} >   Arrows change   Enter keep   Esc back",
                content.theme.0
            ),
            format!("{} of {}", content.theme.1, content.theme.2),
        ),
    };
    let quiet = content.mode == Mode::Normal && content.panel.is_none();
    let badge_role = if quiet {
        Role::AccentDim
    } else {
        Role::Selected
    };
    let width = usize::from(footer.width);
    let room = |x: u16| usize::from(footer.right().saturating_sub(x));
    // Something to say replaces the hint, and the badge too when there is
    // not room for both.
    let (badge, message, message_style) = match content.notice {
        Some((notice, role)) if badge.width() + 1 + notice.width() > width => {
            ("", notice.to_string(), palette.style(role))
        }
        Some((notice, role)) => (badge, notice.to_string(), palette.style(role)),
        None if quiet => (badge, message, label),
        None => (badge, message, text),
    };
    let mut x = buffer
        .set_stringn(footer.x, footer.y, badge, width, palette.style(badge_role))
        .0;
    x = buffer
        .set_stringn(x + 1, footer.y, &message, room(x + 1), message_style)
        .0;
    let right = fit_end(&right, room(x + 2).saturating_sub(1), glyphs.more);
    if !right.is_empty() && room(x + 2) > right.width() {
        let left = footer.right() - 1 - right.width() as u16;
        buffer.set_string(left, footer.y, &right, label);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ColorDepth, GlyphSet, MOTHER};
    use ratatui_core::style::Color;

    fn row(buffer: &Buffer, y: u16) -> String {
        let area = *buffer.area();
        (area.left()..area.right())
            .map(|x| buffer[(x, y)].symbol())
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    fn console() -> (Palette, &'static Glyphs) {
        (
            Palette::new(MOTHER, ColorDepth::Ansi16),
            Glyphs::of(GlyphSet::Plain),
        )
    }

    #[test]
    fn a_console_of_80_columns_gives_all_of_them_to_the_shell() {
        let regions = regions(Rect::new(0, 0, 80, 25), None).unwrap();
        assert_eq!(regions.sidebar, None);
        assert_eq!(regions.header, Rect::new(0, 0, 80, 1));
        assert_eq!(regions.tabs, Rect::new(0, 1, 80, 1));
        assert_eq!(regions.panes, Rect::new(0, 2, 80, 22));
        assert_eq!(regions.footer, Rect::new(0, 24, 80, 1));
    }

    #[test]
    fn a_wider_screen_shows_the_panel_beside_the_shells() {
        let regions = regions(Rect::new(0, 0, 128, 48), None).unwrap();
        // The deck takes the lowest lines over the whole width.
        assert_eq!(regions.deck, Some(Rect::new(0, 36, 128, 11)));
        assert_eq!(regions.sidebar, Some(Rect::new(0, 1, 30, 35)));
        assert_eq!(regions.sidebar_edge, Some(Rect::new(30, 1, 1, 35)));
        assert_eq!(regions.right, None);
        assert_eq!(regions.tabs, Rect::new(31, 1, 97, 1));
        assert_eq!(regions.panes, Rect::new(31, 2, 97, 34));
    }

    #[test]
    fn a_large_screen_is_laid_out_like_the_desktop_edition() {
        let regions = regions(Rect::new(0, 0, 160, 50), None).unwrap();
        assert_eq!(regions.header, Rect::new(0, 0, 160, 1));
        assert_eq!(regions.sidebar, Some(Rect::new(0, 1, 30, 36)));
        assert_eq!(regions.tabs, Rect::new(31, 1, 92, 1));
        assert_eq!(regions.panes, Rect::new(31, 2, 92, 35));
        assert_eq!(regions.right_edge, Some(Rect::new(123, 1, 1, 36)));
        assert_eq!(regions.right, Some(Rect::new(124, 1, 36, 36)));
        assert_eq!(regions.deck, Some(Rect::new(0, 37, 160, 12)));
        assert_eq!(regions.footer, Rect::new(0, 49, 160, 1));

        // A wide but low screen has the panels and no deck.
        let low = super::regions(Rect::new(0, 0, 160, 30), None).unwrap();
        assert_eq!((low.deck, low.right.is_some()), (None, true));
        // Switched off, the shells have everything.
        let off = super::regions(Rect::new(0, 0, 160, 50), Some(false)).unwrap();
        assert_eq!((off.sidebar, off.right, off.deck), (None, None, None));
        assert_eq!(off.panes, Rect::new(0, 2, 160, 47));
    }

    #[test]
    fn panels_without_a_place_of_their_own_cover_part_of_the_shells() {
        let (ask, files) = overlays(Rect::new(0, 2, 80, 22));
        assert_eq!(ask, Rect::new(36, 2, 44, 22));
        assert_eq!(files, Rect::new(0, 13, 80, 11));
        let (ask, files) = overlays(Rect::new(0, 2, 20, 3));
        assert_eq!(ask, Rect::new(0, 2, 20, 3));
        assert_eq!(files, Rect::new(0, 2, 20, 3));
    }

    #[test]
    fn the_panel_can_be_switched_by_hand_where_it_fits() {
        let sidebar = |width, height, panels| {
            regions(Rect::new(0, 0, width, height), panels)
                .unwrap()
                .sidebar
                .is_some()
        };
        assert!(!sidebar(128, 48, Some(false)));
        assert!(sidebar(80, 25, Some(true)));
        assert!(!sidebar(70, 25, Some(true)), "the shell keeps 40 columns");
        assert!(!sidebar(120, 12, None), "too low to say much");
    }

    #[test]
    fn a_screen_that_is_too_small_gets_a_message_instead() {
        assert_eq!(regions(Rect::new(0, 0, 19, 30), None), None);
        assert_eq!(regions(Rect::new(0, 0, 80, 5), None), None);
        assert!(regions(Rect::new(0, 0, 20, 6), None).is_some());
        let (palette, _) = console();
        for (width, height) in [(0, 0), (1, 1), (19, 5)] {
            let mut buffer = Buffer::empty(Rect::new(0, 0, width, height));
            draw_too_small(&mut buffer, &palette);
        }
    }

    fn names(count: usize) -> Vec<String> {
        (1..=count).map(|n| format!("project-{n}")).collect()
    }

    #[test]
    fn tabs_show_their_number_and_folder() {
        let (palette, glyphs) = console();
        let area = Rect::new(0, 0, 60, 1);
        let mut buffer = Buffer::empty(area);
        draw_tabs(&mut buffer, area, &names(3), 1, &palette, glyphs);
        assert_eq!(row(&buffer, 0), " 1 project-1   2 project-2   3 project-3");
        // The active one is dark on green.
        assert_eq!(buffer[(15, 0)].bg, Color::Indexed(2));
        assert_eq!(buffer[(15, 0)].fg, Color::Indexed(0));
        assert_eq!(buffer[(1, 0)].bg, Color::Reset);
    }

    #[test]
    fn many_tabs_lose_their_names_before_they_go_out_of_sight() {
        let labels = |count, active, width| tab_labels(&names(count), active, width, "~");
        assert_eq!(labels(2, 0, 30).0, [" 1 project-1 ", " 2 project-2 "]);
        assert_eq!(
            labels(3, 0, 32).0,
            [" 1 proje~ ", " 2 proje~ ", " 3 proje~ "]
        );
        assert_eq!(
            labels(6, 0, 30).0,
            [" 1 ", " 2 ", " 3 ", " 4 ", " 5 ", " 6 "]
        );
        // 20 tabs on 30 columns: a window that holds the active one.
        let (shown, first) = labels(20, 15, 30);
        assert!(shown.contains(&" 16 ".to_string()), "{shown:?}");
        assert!(first <= 15 && first + shown.len() > 15);
        assert!(shown.iter().map(|label| label.len() + 1).sum::<usize>() <= 31);
        let (shown, first) = labels(20, 0, 30);
        assert_eq!((shown[0].as_str(), first), (" 1 ", 0));
        let (shown, _) = labels(20, 19, 30);
        assert_eq!(shown.last().map(String::as_str), Some(" 20 "));
    }

    #[test]
    fn the_focused_pane_is_marked_by_colour_and_shape() {
        let (palette, glyphs) = console();
        let area = Rect::new(0, 0, 24, 2);
        let mut buffer = Buffer::empty(area);
        let title = |y| Rect::new(0, y, 24, 1);
        draw_pane_title(
            &mut buffer,
            title(0),
            "~/src/muthur",
            true,
            &palette,
            glyphs,
        );
        draw_pane_title(
            &mut buffer,
            title(1),
            "/var/log/a/very/long/folder/name",
            false,
            &palette,
            glyphs,
        );
        assert_eq!(row(&buffer, 0), " ~/src/muthur");
        assert_eq!(buffer[(20, 0)].bg, Color::Indexed(2));
        assert_eq!(row(&buffer, 1), "─ ~ry/long/folder/name ─");
        assert_eq!(buffer[(20, 1)].bg, Color::Reset);
    }

    #[test]
    fn the_command_help_wraps_on_a_narrow_console() {
        let wide = command_help(250);
        assert_eq!(wide.len(), 1);
        assert_eq!(wide[0].len(), COMMANDS.len());
        let narrow = command_help(80);
        assert!(narrow.len() > 1);
        assert_eq!(narrow.iter().map(Vec::len).sum::<usize>(), COMMANDS.len());
        for line in &narrow {
            let length: usize = line
                .iter()
                .map(|(key, what)| key.len() + what.len() + 3)
                .sum();
            assert!(length <= 80, "{line:?}");
        }

        let (palette, glyphs) = console();
        let screen = Rect::new(0, 0, 80, 25);
        let mut buffer = Buffer::empty(screen);
        let footer = Footer {
            mode: Mode::Command,
            notice: None,
            folder: "/root",
            scrolled: (0, 0),
            panel: None,
            seconds: 0,
            theme: ("", 0, 0),
        };
        draw_footer(
            &mut buffer,
            Rect::new(0, 24, 80, 1),
            screen,
            &footer,
            &palette,
            glyphs,
        );
        let first = 25 - narrow.len() as u16;
        assert!(row(&buffer, first).starts_with(" T new tab  W close"));
        assert!(row(&buffer, 24).ends_with("Esc cancel"));
        assert_eq!(row(&buffer, first - 1), "");
    }

    #[test]
    fn the_bottom_line_says_what_the_keys_do_now() {
        let (palette, glyphs) = console();
        let screen = Rect::new(0, 0, 90, 10);
        let line = |mode, notice, panel| {
            let mut buffer = Buffer::empty(screen);
            let footer = Footer {
                mode,
                notice,
                folder: "/home/ripley/src",
                scrolled: (12, 340),
                panel,
                seconds: 4,
                theme: ("AMBER", 4, 19),
            };
            draw_footer(
                &mut buffer,
                Rect::new(0, 9, 90, 1),
                screen,
                &footer,
                &palette,
                glyphs,
            );
            (row(&buffer, 9), buffer[(1, 9)].bg, buffer[(15, 9)].fg)
        };
        let normal = line(Mode::Normal, None, None).0;
        assert!(normal.starts_with(" Ctrl+Space  commands"), "{normal}");
        assert!(normal.ends_with("/home/ripley/src"), "{normal}");
        let notice = Some(("No room to split here", Role::Warn));
        let noticed = line(Mode::Normal, notice, None);
        assert!(
            noticed.0.starts_with(" Ctrl+Space  No room to split here"),
            "{}",
            noticed.0
        );
        assert_eq!(noticed.2, Color::Indexed(11));
        let alarm = line(Mode::Normal, Some(("MEMORY AT 93%", Role::Danger)), None);
        assert_eq!(alarm.2, Color::Indexed(9));

        assert!(line(Mode::Resize, None, None)
            .0
            .starts_with(" RESIZE  Arrows move"));
        let scroll = line(Mode::Scroll, None, None).0;
        assert!(scroll.starts_with(" SCROLL  PgUp") && scroll.ends_with("12 of 340 lines back"));
        let close = line(Mode::Confirm(Confirm::ClosePane), None, None).0;
        assert!(close.starts_with(" CLOSE  A program is running in this shell."));
        let power = line(Mode::Power, None, None).0;
        assert!(
            power.starts_with(" POWER  L leave MUTHUR   P power off   R restart"),
            "{power}"
        );
        let off = line(Mode::Countdown(PowerAction::Off), None, None).0;
        assert_eq!(off, " POWER OFF  in 4 s   any key cancels");
        let restart = line(Mode::Countdown(PowerAction::Restart), None, None).0;
        assert!(restart.starts_with(" RESTART  in 4 s"));
        let theme = line(Mode::Themes, None, None).0;
        assert!(
            theme.starts_with(" THEME  < AMBER >   Arrows change"),
            "{theme}"
        );
        assert!(theme.ends_with("4 of 19"), "{theme}");

        // A panel that has the keys names itself, filled like a mode.
        let files = line(Mode::Normal, None, Some(("FILES", "Enter open   Esc back")));
        assert!(
            files.0.starts_with(" FILES  Enter open   Esc back"),
            "{}",
            files.0
        );
        assert!(files.0.ends_with("Ctrl+Space commands"));
        assert_eq!(files.1, Color::Indexed(2));
        assert_eq!(line(Mode::Normal, None, None).1, Color::Reset);
    }
}
