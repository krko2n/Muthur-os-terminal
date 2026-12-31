//! The settings tab and the command palette: the lines they show and what a
//! key on a line changes. The choices are those of the desktop edition's
//! settings tab; what is chosen is kept by [`Settings`].

use crate::graphics::Typeface;
use crate::gui::{Border, Hit};
use crate::keys::{Action, PowerAction};
use crate::panels::fit;
use crate::settings::{
    Note, Settings, BOOTS, KEYBOARD_LAYOUTS, LAYOUTS, LOADOUTS, MOST_NOTES, PROFILES,
};
use crate::text::LineInput;
use crate::theme::{theme_by_id, Glyphs, Palette, Role, THEMES};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use unicode_width::UnicodeWidthStr;

/// The shortcuts of a screen with its own keyboard, as the desktop edition
/// has them.
pub const SHORTCUTS: [(&str, &str); 14] = [
    ("F1", "Command palette"),
    ("Ctrl+Shift+T", "New shell tab"),
    ("Ctrl+Shift+W", "Close pane or tab"),
    ("Ctrl+Tab", "Next tab"),
    ("Ctrl+Shift+Tab", "Previous tab"),
    ("Ctrl+Shift+D", "Split the shell to the right"),
    ("Ctrl+Shift+S", "Split the shell downwards"),
    ("Ctrl+Shift+Arrows", "Move between split panes"),
    ("Ctrl+Shift+C", "Copy what is selected"),
    ("Ctrl+Shift+V", "Paste"),
    ("Ctrl+Shift+L", "File manager list / grid"),
    ("Ctrl+Shift+P", "Hide typing on the keyboard panel"),
    ("Ctrl+Shift+K", "Command palette"),
    ("Ctrl+Space", "Commands, then one key"),
];

/// What a line of the settings stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Heading,
    /// Something to read.
    Fact,
    Theme,
    OwnColours,
    Typeface,
    Profile,
    Performance,
    Cinematic,
    Loadout(usize),
    Layout,
    Share(Border),
    Boot,
    RestoreTabs,
    KeyboardLayout,
    KeyboardPreset,
    Hidden,
    FileList,
    Note(usize),
    AddNote,
    Bookmark(usize),
    Export,
    Import,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Previous,
    Next,
    /// Enter, or a click.
    Activate,
    /// Delete.
    Remove,
}

/// What a key on a line led to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    /// The settings changed.
    Changed,
    /// Open this address in a web tab.
    Open(String),
    /// Type a new note.
    TypeNote,
    Export,
    Import,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub field: Field,
}

fn row(label: &str, value: impl Into<String>, field: Field) -> Row {
    Row {
        label: label.to_string(),
        value: value.into(),
        field,
    }
}

fn on_off(on: bool) -> &'static str {
    if on {
        "ON"
    } else {
        "OFF"
    }
}

/// The lines of the settings tab, from top to bottom.
pub fn rows(settings: &Settings) -> Vec<Row> {
    let heading = |title: &str| row(title, "", Field::Heading);
    let theme = theme_by_id(&settings.theme).map_or("", |theme| theme.label);
    let layout = LAYOUTS
        .iter()
        .find(|preset| preset.id == settings.layout)
        .map_or("CUSTOM", |preset| preset.label);
    let boot = BOOTS
        .iter()
        .find(|(id, ..)| *id == settings.boot)
        .map_or("", |(_, label, _)| label);
    let profile = settings.profile();
    let shares = settings.shares;
    let mut rows = vec![
        heading("STYLE"),
        row("Theme", theme, Field::Theme),
        row(
            "Own colours (from the settings file)",
            on_off(settings.own_colours.enabled),
            Field::OwnColours,
        ),
        row("Typeface", settings.typeface().label(), Field::Typeface),
        row(
            "Terminal profile",
            format!("{}: {}", profile.label, profile.description),
            Field::Profile,
        ),
        row(
            "Performance mode: no glow, no lines, no motion",
            on_off(settings.performance),
            Field::Performance,
        ),
        row(
            "Cinematic mode: more contrast",
            on_off(settings.cinematic),
            Field::Cinematic,
        ),
        heading("LOADOUTS"),
    ];
    for (number, loadout) in LOADOUTS.iter().enumerate() {
        rows.push(row(
            loadout.label,
            loadout.description,
            Field::Loadout(number),
        ));
    }
    rows.extend([
        heading("LAYOUT"),
        row("Preset", layout, Field::Layout),
        row(
            "Left panel, percent of the width",
            shares.left.to_string(),
            Field::Share(Border::Left),
        ),
        row(
            "Right panel, percent of the width",
            shares.right.to_string(),
            Field::Share(Border::Right),
        ),
        row(
            "Bottom panels, percent of the height",
            shares.bottom.to_string(),
            Field::Share(Border::Bottom),
        ),
        row(
            "File manager, percent of the bottom",
            shares.files.to_string(),
            Field::Share(Border::Files),
        ),
        heading("SYSTEM"),
        row("Start sequence", boot, Field::Boot),
        row(
            "Open the tabs of the last run again",
            on_off(settings.restore_tabs),
            Field::RestoreTabs,
        ),
        row(
            "Keyboard layout",
            settings.keyboard_layout.to_uppercase(),
            Field::KeyboardLayout,
        ),
        row(
            "Keyboard panel: W A S D send the arrow keys",
            on_off(settings.keyboard_preset == "gaming"),
            Field::KeyboardPreset,
        ),
        row(
            "File manager shows hidden files",
            on_off(settings.show_hidden),
            Field::Hidden,
        ),
        row(
            "File manager view",
            if settings.file_list { "LIST" } else { "GRID" },
            Field::FileList,
        ),
        row(
            "Write the settings to ~/muthur-settings.toml",
            "",
            Field::Export,
        ),
        row(
            "Read the settings from ~/muthur-settings.toml",
            "",
            Field::Import,
        ),
        heading("NOTES"),
    ]);
    for (number, note) in settings.notes.iter().enumerate() {
        let state = if note.done { "DONE" } else { "OPEN" };
        rows.push(row(&note.text, state, Field::Note(number)));
    }
    if settings.notes.len() < MOST_NOTES {
        rows.push(row("Add a note", "", Field::AddNote));
    }
    rows.push(heading("BOOKMARKS"));
    for (number, bookmark) in settings.bookmarks.iter().enumerate() {
        rows.push(row(&bookmark.label, &bookmark.url, Field::Bookmark(number)));
    }
    rows.push(heading("KEYS"));
    for (keys, what) in SHORTCUTS {
        rows.push(row(what, keys, Field::Fact));
    }
    rows
}

/// The neighbour of `current` in `names`, round the ends.
fn stepped<'a>(names: &[&'a str], current: &str, step: Step) -> &'a str {
    let at = names.iter().position(|name| *name == current).unwrap_or(0);
    let count = names.len().max(1);
    let next = match step {
        Step::Previous => (at + count - 1) % count,
        _ => (at + 1) % count,
    };
    names.get(next).copied().unwrap_or_default()
}

/// Puts a loadout's choices into the settings.
pub fn apply_loadout(settings: &mut Settings, number: usize) {
    let Some(loadout) = LOADOUTS.get(number) else {
        return;
    };
    settings.theme = loadout.theme.into();
    settings.own_colours.enabled = false;
    settings.typeface = loadout.typeface.into();
    set_layout(settings, loadout.layout);
    settings.boot = loadout.boot.into();
    settings.profile = loadout.profile.into();
    settings.cinematic = loadout.cinematic;
    settings.performance = loadout.performance;
}

/// Chooses a layout preset, and with it its shares of the screen.
pub fn set_layout(settings: &mut Settings, id: &str) {
    if let Some(preset) = LAYOUTS.iter().find(|preset| preset.id == id) {
        settings.layout = preset.id.into();
        settings.shares = preset.shares;
    }
}

/// What `step` does on the line of `field`.
pub fn change(settings: &mut Settings, field: Field, step: Step) -> Outcome {
    let toggle = |value: &mut bool| {
        *value = !*value;
        Outcome::Changed
    };
    if step == Step::Remove {
        return match field {
            Field::Note(number) if number < settings.notes.len() => {
                settings.notes.remove(number);
                Outcome::Changed
            }
            _ => Outcome::Nothing,
        };
    }
    match field {
        Field::Heading | Field::Fact => Outcome::Nothing,
        Field::Theme => {
            let ids: Vec<&str> = THEMES.iter().map(|theme| theme.id).collect();
            settings.theme = stepped(&ids, &settings.theme, step).into();
            settings.own_colours.enabled = false;
            Outcome::Changed
        }
        Field::OwnColours => toggle(&mut settings.own_colours.enabled),
        Field::Typeface => {
            let ids: Vec<&str> = Typeface::ALL.iter().map(|face| face.id()).collect();
            settings.typeface = stepped(&ids, &settings.typeface, step).into();
            Outcome::Changed
        }
        Field::Profile => {
            let ids: Vec<&str> = PROFILES.iter().map(|profile| profile.id).collect();
            settings.profile = stepped(&ids, &settings.profile, step).into();
            Outcome::Changed
        }
        Field::Performance => toggle(&mut settings.performance),
        Field::Cinematic => toggle(&mut settings.cinematic),
        Field::Loadout(number) => {
            if step != Step::Activate {
                return Outcome::Nothing;
            }
            apply_loadout(settings, number);
            Outcome::Changed
        }
        Field::Layout => {
            let ids: Vec<&str> = LAYOUTS.iter().map(|preset| preset.id).collect();
            let next = stepped(&ids, &settings.layout, step);
            set_layout(settings, next);
            Outcome::Changed
        }
        Field::Share(border) => {
            let by: i16 = if step == Step::Previous { -1 } else { 1 };
            let shares = &mut settings.shares;
            let share = match border {
                Border::Left => &mut shares.left,
                Border::Right => &mut shares.right,
                Border::Bottom => &mut shares.bottom,
                Border::Files => &mut shares.files,
            };
            *share = share.saturating_add_signed(by);
            settings.shares = settings.shares.clamped();
            settings.layout = "custom".into();
            Outcome::Changed
        }
        Field::Boot => {
            let ids: Vec<&str> = BOOTS.iter().map(|(id, ..)| *id).collect();
            settings.boot = stepped(&ids, &settings.boot, step).into();
            Outcome::Changed
        }
        Field::RestoreTabs => toggle(&mut settings.restore_tabs),
        Field::KeyboardLayout => {
            settings.keyboard_layout =
                stepped(&KEYBOARD_LAYOUTS, &settings.keyboard_layout, step).into();
            Outcome::Changed
        }
        Field::KeyboardPreset => {
            let gaming = settings.keyboard_preset == "gaming";
            settings.keyboard_preset = if gaming { "terminal" } else { "gaming" }.into();
            Outcome::Changed
        }
        Field::Hidden => toggle(&mut settings.show_hidden),
        Field::FileList => toggle(&mut settings.file_list),
        Field::Note(number) => match settings.notes.get_mut(number) {
            Some(note) => toggle(&mut note.done),
            None => Outcome::Nothing,
        },
        Field::AddNote if step == Step::Activate => Outcome::TypeNote,
        Field::Bookmark(number) if step == Step::Activate => settings
            .bookmarks
            .get(number)
            .map_or(Outcome::Nothing, |bookmark| {
                Outcome::Open(bookmark.url.clone())
            }),
        Field::Export if step == Step::Activate => Outcome::Export,
        Field::Import if step == Step::Activate => Outcome::Import,
        Field::AddNote | Field::Bookmark(_) | Field::Export | Field::Import => Outcome::Nothing,
    }
}

/// Adds a note, if there is room and something to note.
pub fn add_note(settings: &mut Settings, text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || settings.notes.len() >= MOST_NOTES {
        return false;
    }
    settings.notes.push(Note {
        text: text.to_string(),
        done: false,
    });
    true
}

/// The settings tab: which line is chosen, and a note being typed.
#[derive(Debug, Default)]
pub struct SettingsView {
    pub selected: usize,
    pub note: Option<LineInput>,
}

impl SettingsView {
    /// Moves to the next line that can be chosen, `by` lines away.
    pub fn step(&mut self, rows: &[Row], by: isize) {
        let last = rows.len().saturating_sub(1);
        let mut at = self.selected.min(last);
        for _ in 0..by.unsigned_abs() {
            let mut next = at;
            loop {
                next = match by.signum() {
                    -1 => next.saturating_sub(1),
                    _ => (next + 1).min(last),
                };
                let stuck = next == 0 || next == last;
                if rows
                    .get(next)
                    .is_some_and(|row| row.field != Field::Heading)
                {
                    at = next;
                    break;
                }
                if stuck {
                    break;
                }
            }
        }
        self.selected = at;
    }

    /// Draws the lines into `area` and returns where the cursor belongs
    /// while a note is typed.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        buffer: &mut Buffer,
        area: Rect,
        rows: &[Row],
        focused: bool,
        palette: &Palette,
        glyphs: &Glyphs,
        hits: &mut Vec<(Rect, Hit)>,
    ) -> Option<(u16, u16)> {
        if area.height < 3 || area.width < 30 {
            return None;
        }
        let width = usize::from(area.width);
        let shown = usize::from(area.height);
        // The chosen line stays in view, with its heading where possible.
        let first = self.selected.saturating_sub(shown.saturating_sub(3));
        let mut cursor = None;
        for (number, row) in rows.iter().enumerate().skip(first).take(shown) {
            let y = area.y + (number - first) as u16;
            if row.field == Field::Heading {
                let dim = palette.style(Role::AccentDim);
                buffer.set_string(area.x, y, glyphs.horizontal.repeat(width), dim);
                buffer.set_string(area.x + 1, y, format!(" {} ", row.label), dim);
                continue;
            }
            let chosen = number == self.selected;
            let typing = chosen && row.field == Field::AddNote && self.note.is_some();
            let style = palette.style(match (chosen && focused, row.field) {
                (true, _) => Role::Selected,
                (false, Field::Fact) => Role::Label,
                (false, _) => Role::Text,
            });
            buffer.set_string(area.x, y, " ".repeat(width), style);
            let value = match (chosen && focused, row.field) {
                (_, Field::Fact | Field::Loadout(_) | Field::Bookmark(_)) => row.value.clone(),
                (true, _) if !row.value.is_empty() => {
                    format!("< {} >", row.value)
                }
                _ => row.value.clone(),
            };
            let value = fit(&value, width / 2, glyphs.more);
            let room = width.saturating_sub(value.width() + 4);
            if typing {
                let text = self.note.as_ref().map_or("", LineInput::as_str);
                let text = crate::panels::fit_end(text, room.saturating_sub(2), glyphs.more);
                buffer.set_string(area.x + 2, y, format!("> {text}"), style);
                cursor = Some((area.x + 4 + text.width() as u16, y));
            } else {
                let label = fit(&row.label, room, glyphs.more);
                buffer.set_string(area.x + 2, y, &label, style);
            }
            let x = area.right().saturating_sub(value.width() as u16 + 2);
            let value_style = match (chosen && focused, row.field) {
                (true, _) => style,
                (false, Field::Fact) => palette.style(Role::Accent),
                (false, _) => palette.style(Role::Label),
            };
            buffer.set_string(x, y, &value, value_style);
            hits.push((Rect::new(area.x, y, area.width, 1), Hit::Setting(number)));
        }
        cursor
    }
}

/// What a line of the command palette does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Act(Action),
    Settings,
    Theme(usize),
    Loadout(usize),
    Layout(usize),
}

/// Every line of the command palette, with the keys that do the same.
pub fn commands() -> Vec<(String, Command)> {
    let mut commands: Vec<(String, Command)> = [
        ("New shell tab", Action::NewTab),
        ("Close pane or tab", Action::ClosePane),
        ("Next tab", Action::NextTab),
        ("Previous tab", Action::PreviousTab),
        ("Split the shell to the right", Action::SplitRight),
        ("Split the shell downwards", Action::SplitDown),
        ("Ask the AI", Action::Ask),
        ("File manager", Action::Files),
        ("File manager: list or grid", Action::FileView),
        ("Web tab", Action::Web),
        ("Show or hide the panels", Action::TogglePanels),
        ("Copy what is selected", Action::Copy),
        ("Paste", Action::Paste),
        ("Hide typing on the keyboard panel", Action::Privacy),
        ("Leave MUTHUR", Action::Leave),
        ("Power off", Action::Countdown(PowerAction::Off)),
        ("Restart", Action::Countdown(PowerAction::Restart)),
    ]
    .into_iter()
    .map(|(label, action)| (label.to_string(), Command::Act(action)))
    .collect();
    commands.insert(0, ("Settings".to_string(), Command::Settings));
    for (number, theme) in THEMES.iter().enumerate() {
        commands.push((format!("Theme: {}", theme.label), Command::Theme(number)));
    }
    for (number, loadout) in LOADOUTS.iter().enumerate() {
        let label = format!("Loadout: {}", loadout.label);
        commands.push((label, Command::Loadout(number)));
    }
    for (number, preset) in LAYOUTS.iter().enumerate() {
        commands.push((format!("Layout: {}", preset.label), Command::Layout(number)));
    }
    commands
}

/// The command palette: what was typed, and which of the lines that match
/// it is chosen.
#[derive(Debug, Default)]
pub struct CommandBox {
    pub input: LineInput,
    pub selected: usize,
}

impl CommandBox {
    /// The lines that have every word that was typed, in any case.
    pub fn matching(&self) -> Vec<(String, Command)> {
        let typed = self.input.as_str().to_lowercase();
        commands()
            .into_iter()
            .filter(|(label, _)| {
                let label = label.to_lowercase();
                typed.split_whitespace().all(|word| label.contains(word))
            })
            .collect()
    }

    pub fn step(&mut self, by: isize) {
        let last = self.matching().len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(by).min(last);
    }

    /// The box over the middle of `screen`.
    pub fn area(screen: Rect) -> Rect {
        let width = screen.width.min(64);
        let height = screen.height.min(16);
        Rect::new(
            screen.x + (screen.width - width) / 2,
            screen.y + (screen.height - height) / 3,
            width,
            height,
        )
    }

    /// Draws the box and returns where its cursor is.
    pub fn draw(
        &self,
        buffer: &mut Buffer,
        screen: Rect,
        palette: &Palette,
        glyphs: &Glyphs,
        hits: &mut Vec<(Rect, Hit)>,
    ) -> Option<(u16, u16)> {
        let area = Self::area(screen);
        if area.width < 24 || area.height < 4 {
            return None;
        }
        let width = usize::from(area.width);
        let text = palette.style(Role::Text);
        let dim = palette.style(Role::AccentDim);
        for y in area.top()..area.bottom() {
            buffer.set_string(area.x, y, " ".repeat(width), text);
            buffer.set_string(area.x, y, glyphs.vertical, dim);
            buffer.set_string(area.right() - 1, y, glyphs.vertical, dim);
        }
        for y in [area.y, area.bottom() - 1] {
            buffer.set_string(area.x, y, glyphs.horizontal.repeat(width), dim);
        }
        buffer.set_string(
            area.x + 2,
            area.y,
            " COMMANDS ",
            palette.style(Role::Selected),
        );
        let typed = crate::panels::fit_end(self.input.as_str(), width - 6, glyphs.more);
        buffer.set_string(area.x + 2, area.y + 1, ">", palette.style(Role::Accent));
        buffer.set_string(area.x + 4, area.y + 1, &typed, text);
        let cursor = (area.x + 4 + typed.width() as u16, area.y + 1);

        let lines = self.matching();
        let shown = usize::from(area.height.saturating_sub(3));
        let first = self.selected.saturating_sub(shown.saturating_sub(1));
        if lines.is_empty() {
            buffer.set_string(
                area.x + 2,
                area.y + 2,
                "NOTHING MATCHES",
                palette.style(Role::Label),
            );
        }
        for (number, (label, _)) in lines.iter().enumerate().skip(first).take(shown) {
            let y = area.y + 2 + (number - first) as u16;
            let style = if number == self.selected {
                palette.style(Role::Selected)
            } else {
                text
            };
            let line = format!(" {:<1$}", fit(label, width - 4, glyphs.more), width - 3);
            buffer.set_stringn(area.x + 1, y, line, width - 2, style);
            let place = Rect::new(area.x + 1, y, area.width - 2, 1);
            hits.push((place, Hit::Command(number)));
        }
        Some(cursor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ColorDepth, GlyphSet, MOTHER};

    fn at(rows: &[Row], field: Field) -> &Row {
        rows.iter()
            .find(|row| row.field == field)
            .expect("the line is there")
    }

    #[test]
    fn the_lines_say_what_is_chosen() {
        let mut settings = Settings::default();
        let lines = rows(&settings);
        assert_eq!(at(&lines, Field::Theme).value, "MOTHER");
        assert_eq!(at(&lines, Field::Layout).value, "COMMAND");
        assert_eq!(at(&lines, Field::Share(Border::Left)).value, "22");
        assert_eq!(at(&lines, Field::Boot).value, "CORE WAKE");
        assert_eq!(at(&lines, Field::FileList).value, "GRID");
        assert_eq!(at(&lines, Field::Bookmark(2)).value, "muthur://manual");
        settings.notes.push(Note {
            text: "check the airlock".into(),
            done: true,
        });
        let lines = rows(&settings);
        let note = at(&lines, Field::Note(0));
        assert_eq!(
            (note.label.as_str(), note.value.as_str()),
            ("check the airlock", "DONE")
        );
        // Every shortcut is listed to read.
        let facts = lines.iter().filter(|row| row.field == Field::Fact).count();
        assert_eq!(facts, SHORTCUTS.len());
    }

    #[test]
    fn a_step_on_a_line_changes_that_setting() {
        let mut settings = Settings::default();
        let mut go = |field, step| change(&mut settings, field, step);
        assert_eq!(go(Field::Theme, Step::Next), Outcome::Changed);
        assert_eq!(go(Field::Theme, Step::Previous), Outcome::Changed);
        assert_eq!(go(Field::Theme, Step::Previous), Outcome::Changed);
        assert_eq!(go(Field::Typeface, Step::Next), Outcome::Changed);
        assert_eq!(go(Field::Performance, Step::Activate), Outcome::Changed);
        assert_eq!(go(Field::KeyboardLayout, Step::Next), Outcome::Changed);
        assert_eq!(go(Field::KeyboardPreset, Step::Activate), Outcome::Changed);
        assert_eq!(go(Field::Heading, Step::Activate), Outcome::Nothing);
        assert_eq!(go(Field::Fact, Step::Next), Outcome::Nothing);
        assert_eq!(go(Field::AddNote, Step::Activate), Outcome::TypeNote);
        assert_eq!(go(Field::AddNote, Step::Next), Outcome::Nothing);
        assert_eq!(go(Field::Export, Step::Activate), Outcome::Export);
        assert_eq!(
            go(Field::Bookmark(0), Step::Activate),
            Outcome::Open("https://lite.duckduckgo.com/lite/".into())
        );
        assert_eq!(settings.theme, THEMES[THEMES.len() - 1].id, "round the end");
        assert_eq!(settings.typeface, "orbitron");
        assert!(settings.performance);
        assert_eq!(settings.keyboard_layout, "en-GB");
        assert_eq!(settings.keyboard_preset, "gaming");
    }

    #[test]
    fn shares_move_by_one_within_their_limits_and_make_the_layout_custom() {
        let mut settings = Settings::default();
        let field = Field::Share(Border::Left);
        assert_eq!(change(&mut settings, field, Step::Next), Outcome::Changed);
        assert_eq!(
            (settings.shares.left, settings.layout.as_str()),
            (23, "custom")
        );
        for _ in 0..20 {
            change(&mut settings, field, Step::Next);
        }
        assert_eq!(settings.shares.left, 32);
        for _ in 0..40 {
            change(&mut settings, field, Step::Previous);
        }
        assert_eq!(settings.shares.left, 14);
        // A preset puts its shares back.
        change(&mut settings, Field::Layout, Step::Next);
        assert_eq!(settings.layout, "focus");
        assert_eq!(settings.shares, LAYOUTS[1].shares);
    }

    #[test]
    fn a_loadout_sets_the_whole_look() {
        let mut settings = Settings::default();
        settings.own_colours.enabled = true;
        assert_eq!(
            change(&mut settings, Field::Loadout(2), Step::Next),
            Outcome::Nothing
        );
        assert_eq!(
            change(&mut settings, Field::Loadout(2), Step::Activate),
            Outcome::Changed
        );
        assert_eq!(
            (
                settings.theme.as_str(),
                settings.boot.as_str(),
                settings.profile.as_str()
            ),
            ("crt", "crt", "matrix")
        );
        assert_eq!(settings.shares, LAYOUTS[3].shares);
        assert!(settings.cinematic && !settings.own_colours.enabled);
        // Every loadout names things that exist.
        for (number, loadout) in LOADOUTS.iter().enumerate() {
            let mut settings = Settings::default();
            apply_loadout(&mut settings, number);
            let text = toml::to_string(&settings).expect("settings are text");
            assert_eq!(Settings::parse(&text), settings, "{}", loadout.label);
        }
    }

    #[test]
    fn notes_are_added_ticked_and_removed() {
        let mut settings = Settings::default();
        assert!(!add_note(&mut settings, "   "));
        assert!(add_note(&mut settings, " seal deck C "));
        assert_eq!(settings.notes[0].text, "seal deck C");
        change(&mut settings, Field::Note(0), Step::Activate);
        assert!(settings.notes[0].done);
        assert_eq!(
            change(&mut settings, Field::Note(0), Step::Remove),
            Outcome::Changed
        );
        assert!(settings.notes.is_empty());
        assert_eq!(
            change(&mut settings, Field::Note(0), Step::Remove),
            Outcome::Nothing
        );
        for number in 0..MOST_NOTES + 3 {
            add_note(&mut settings, &format!("note {number}"));
        }
        assert_eq!(settings.notes.len(), MOST_NOTES);
        assert!(!rows(&settings)
            .iter()
            .any(|row| row.field == Field::AddNote));
    }

    #[test]
    fn moving_through_the_lines_skips_the_headings() {
        let lines = rows(&Settings::default());
        let mut view = SettingsView::default();
        view.step(&lines, 1);
        assert_eq!(lines[view.selected].field, Field::Theme);
        view.step(&lines, -5);
        assert_eq!(lines[view.selected].field, Field::Theme, "nothing above it");
        view.step(&lines, 6);
        assert_eq!(
            lines[view.selected].field,
            Field::Loadout(0),
            "over a heading"
        );
        view.step(&lines, 1000);
        assert_eq!(view.selected, lines.len() - 1);
    }

    #[test]
    fn the_palette_finds_commands_by_any_of_their_words() {
        let mut commands = CommandBox::default();
        let all = commands.matching().len();
        assert!(all > 40, "{all}");
        commands.input.set("split");
        let found: Vec<String> = commands.matching().into_iter().map(|line| line.0).collect();
        assert_eq!(
            found,
            ["Split the shell to the right", "Split the shell downwards"]
        );
        commands.input.set("AMBER theme");
        assert_eq!(commands.matching()[0].1, Command::Theme(3));
        commands.input.set("no such thing");
        assert!(commands.matching().is_empty());
        commands.step(5);
        assert_eq!(commands.selected, 0);

        let palette = Palette::new(MOTHER, ColorDepth::TrueColor);
        let glyphs = Glyphs::of(GlyphSet::Rich);
        let screen = Rect::new(0, 0, 100, 30);
        let mut buffer = Buffer::empty(screen);
        let mut hits = Vec::new();
        commands.input.set("layout");
        let cursor = commands.draw(&mut buffer, screen, &palette, glyphs, &mut hits);
        let area = CommandBox::area(screen);
        assert_eq!(cursor, Some((area.x + 10, area.y + 1)));
        assert_eq!(hits.len(), LAYOUTS.len());
        assert_eq!(hits[1].1, Hit::Command(1));
    }
}
