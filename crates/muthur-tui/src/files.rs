//! The file manager of the deck: the folder of the focused shell, read by
//! `muthur_core::files`. Folders are opened here and in the shell, files in
//! an editor, as in the desktop edition.

use crate::graphics::{Icon, Kind, Picture};
use crate::gui::{button, Hit};
use crate::panels::fit;
use crate::theme::{Glyphs, Palette, Role};
use muthur_core::files::FileEntry;
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent};
use std::path::Path;
use unicode_width::UnicodeWidthStr;

/// Columns one entry takes, with the gap to the next.
const ENTRY_WIDTH: u16 = 26;

/// Cells one tile of the grid takes: a drawing with the name under it.
const TILE: (u16, u16) = (14, 4);

/// What a screen of pixels adds to the file manager: drawings, and places
/// to click.
pub struct Stage<'a> {
    pub pictures: &'a mut Vec<Picture>,
    pub hits: &'a mut Vec<(Rect, Hit)>,
    /// Names in columns, as on a screen of characters, instead of tiles.
    pub list: bool,
}

/// The drawing for an entry, chosen as the desktop edition chooses it.
pub fn icon_of(entry: &FileEntry) -> Icon {
    if entry.name == ".." {
        return Icon::Up;
    }
    if entry.is_dir {
        return Icon::Folder;
    }
    if entry.name.contains("lock") {
        return Icon::Lock;
    }
    let extension = entry.name.rsplit('.').next().unwrap_or_default();
    match extension.to_ascii_lowercase().as_str() {
        "ts" => Icon::Tagged("TS"),
        "js" => Icon::Tagged("JS"),
        "json" => Icon::Tagged("{}"),
        "rs" => Icon::Tagged("Rs"),
        "md" => Icon::Tagged("MD"),
        "css" => Icon::Tagged("CSS"),
        "toml" | "yaml" => Icon::Lines,
        "sh" => Icon::Script,
        "html" => Icon::Markup,
        "png" | "jpg" | "svg" => Icon::Image,
        _ => Icon::File,
    }
}

/// What a key in the file manager leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileKey {
    Nothing,
    /// Show this folder, and take the shell there.
    OpenFolder(String),
    /// Open this file in the editor.
    OpenFile(String),
    /// Read the folder again.
    Reload,
    Leave,
}

#[derive(Debug, Default)]
pub struct FilePanel {
    folder: String,
    entries: Vec<FileEntry>,
    error: Option<String>,
    selected: usize,
    hidden: bool,
    /// False while the folder is being read.
    loaded: bool,
}

impl FilePanel {
    pub fn folder(&self) -> &str {
        &self.folder
    }

    pub fn show_hidden(&self) -> bool {
        self.hidden
    }

    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    /// How many tiles a row of the grid holds in a panel of `area`, where
    /// the panel shows tiles.
    pub fn tiles_across(area: Rect) -> usize {
        usize::from((area.width.saturating_sub(2) / TILE.0).max(1))
    }

    /// A click on entry `index`: the first selects it, the second opens it.
    pub fn click(&mut self, index: usize) -> FileKey {
        if index >= self.entries.len() {
            return FileKey::Nothing;
        }
        if index != self.selected {
            self.selected = index;
            return FileKey::Nothing;
        }
        match self.selected_entry() {
            Some(entry) if entry.is_dir => FileKey::OpenFolder(entry.path.clone()),
            Some(entry) => FileKey::OpenFile(entry.path.clone()),
            None => FileKey::Nothing,
        }
    }

    /// Moves the selection by `by` entries, for the wheel of the mouse.
    pub fn step(&mut self, by: isize) {
        let last = self.entries.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(by).min(last);
    }

    /// Names the folder that is being read; its content follows with
    /// [`FilePanel::set_entries`].
    pub fn set_folder(&mut self, folder: &str) {
        if self.folder != folder {
            self.folder = folder.to_string();
            self.entries.clear();
            self.error = None;
            self.selected = 0;
            self.loaded = false;
        }
    }

    pub fn set_entries(&mut self, folder: &str, result: Result<Vec<FileEntry>, String>) {
        if folder != self.folder {
            return;
        }
        // Reading again keeps the place.
        let chosen = self.selected_entry().map(|entry| entry.name.clone());
        self.loaded = true;
        match result {
            Ok(mut entries) => {
                if let Some(parent) = Path::new(folder).parent() {
                    entries.insert(
                        0,
                        FileEntry {
                            name: "..".to_string(),
                            path: parent.to_string_lossy().into_owned(),
                            is_dir: true,
                            size: 0,
                            modified: None,
                        },
                    );
                }
                self.entries = entries;
                self.error = None;
            }
            Err(error) => {
                self.entries.clear();
                self.error = Some(error);
            }
        }
        self.selected = chosen
            .and_then(|name| self.entries.iter().position(|entry| entry.name == name))
            .unwrap_or(0);
    }

    pub fn selected_entry(&self) -> Option<&FileEntry> {
        self.entries.get(self.selected)
    }

    /// `rows` is how many entries a column of the panel holds; `across` is
    /// how many tiles a row holds, where the panel shows tiles.
    pub fn key(&mut self, key: &KeyEvent, rows: usize, across: Option<usize>) -> FileKey {
        let rows = rows.max(1);
        let last = self.entries.len().saturating_sub(1);
        // In columns Up and Down move by one; in tiles Left and Right do.
        let (vertical, horizontal) = match across {
            Some(across) => (across.max(1), 1),
            None => (1, rows),
        };
        match key.code {
            KeyCode::Esc => return FileKey::Leave,
            KeyCode::Up => self.selected = self.selected.saturating_sub(vertical),
            KeyCode::Down => self.selected = (self.selected + vertical).min(last),
            KeyCode::Left => self.selected = self.selected.saturating_sub(horizontal),
            KeyCode::Right => self.selected = (self.selected + horizontal).min(last),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = last,
            KeyCode::Enter => {
                return match self.selected_entry() {
                    Some(entry) if entry.is_dir => FileKey::OpenFolder(entry.path.clone()),
                    Some(entry) => FileKey::OpenFile(entry.path.clone()),
                    None => FileKey::Nothing,
                }
            }
            KeyCode::Backspace => {
                if let Some(parent) = Path::new(&self.folder).parent() {
                    return FileKey::OpenFolder(parent.to_string_lossy().into_owned());
                }
            }
            KeyCode::Char('h' | 'H') => {
                self.hidden = !self.hidden;
                return FileKey::Reload;
            }
            KeyCode::Char('r' | 'R') => return FileKey::Reload,
            _ => {}
        }
        FileKey::Nothing
    }

    /// How many entries one column holds in a panel of `area`.
    pub fn rows(area: Rect) -> usize {
        usize::from(area.height.saturating_sub(1))
    }

    /// Draws the heading and the entries. `volume` is the mount point and how
    /// full it is, when the core knows the disk of this folder. `stage` is
    /// there on a screen of pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        buffer: &mut Buffer,
        area: Rect,
        focused: bool,
        volume: Option<(&str, f32, Role)>,
        palette: &Palette,
        glyphs: &Glyphs,
        mut stage: Option<Stage>,
    ) {
        if area.height < 2 || area.width < 20 {
            return;
        }
        let width = usize::from(area.width);
        let rule = palette.style(Role::AccentDim);
        buffer.set_string(area.x, area.y, glyphs.horizontal.repeat(width), rule);
        let title_role = if focused {
            Role::Selected
        } else {
            Role::AccentDim
        };
        let mut x = buffer
            .set_stringn(
                area.x + 1,
                area.y,
                " FILE MANAGER ",
                width - 1,
                palette.style(title_role),
            )
            .0;

        // The right end first, so that the folder gets what is left.
        let mut right = String::new();
        if self.hidden {
            right.push_str(" HIDDEN ");
            right.push_str(glyphs.horizontal);
        }
        let count = self
            .entries
            .iter()
            .filter(|entry| entry.name != "..")
            .count();
        if self.loaded && self.error.is_none() {
            right.push_str(&format!(" {count} ITEMS "));
        }
        let mut right_x = area.right().saturating_sub(1);
        if let Some((mount, percent, role)) = volume {
            let usage = format!("{percent:.0}% ");
            right_x = right_x.saturating_sub(usage.width() as u16);
            buffer.set_string(right_x, area.y, &usage, palette.style(role));
            right.push_str(glyphs.horizontal);
            right.push_str(&format!(" {} ", fit(mount, 16, glyphs.more)));
        }
        let room = usize::from(right_x.saturating_sub(x));
        if right.width() + 8 < room {
            right_x -= right.width() as u16;
            buffer.set_string(right_x, area.y, &right, palette.style(Role::Label));
        }
        let room = usize::from(right_x.saturating_sub(x + 2));
        if room > 4 && !self.folder.is_empty() {
            let folder = format!(
                " {} ",
                crate::panels::fit_end(&self.folder, room - 2, glyphs.more)
            );
            x = buffer
                .set_stringn(x + 1, area.y, folder, room, palette.style(Role::Text))
                .0;
        }
        let _ = x;

        let mut body = Rect::new(area.x + 1, area.y + 1, area.width - 2, area.height - 1);
        if let Some(stage) = stage.as_mut() {
            stage.hits.push((area, Hit::Files));
            // The lowest line has the buttons of the desktop edition.
            if body.height > 2 {
                body.height -= 1;
                let (y, end) = (body.bottom(), body.right());
                let view = if stage.list { "GRID" } else { "LIST" };
                let mut x = body.x;
                for (label, on, hit) in [
                    ("HIDDEN", self.hidden, Hit::FilesHidden),
                    (view, false, Hit::FilesView),
                ] {
                    x = button(buffer, x, y, end, label, on, palette, stage.hits, hit);
                }
            }
        }
        let message = match (&self.error, self.loaded, self.entries.len()) {
            (Some(error), _, _) => Some((error.as_str(), Role::Warn)),
            (None, false, _) if self.folder.is_empty() => {
                Some(("WAITING FOR THE SHELL", Role::Label))
            }
            (None, false, _) => Some(("READING", Role::Label)),
            (None, true, 0) => Some(("EMPTY FOLDER", Role::Label)),
            _ => None,
        };
        if let Some((text, role)) = message {
            buffer.set_stringn(
                body.x,
                body.y,
                text,
                usize::from(body.width),
                palette.style(role),
            );
            return;
        }

        if let Some(stage) = stage.as_mut().filter(|stage| !stage.list) {
            self.draw_tiles(buffer, body, focused, palette, glyphs, stage);
            return;
        }
        let rows = usize::from(body.height);
        let columns = usize::from((body.width / ENTRY_WIDTH).max(1));
        let entry_width = usize::from(body.width) / columns;
        // The column of the selected entry stays in view.
        let first_column = (self.selected / rows).saturating_sub(columns - 1);
        for (index, entry) in self.entries.iter().enumerate().skip(first_column * rows) {
            let column = index / rows - first_column;
            if column >= columns {
                break;
            }
            let name = if entry.is_dir {
                format!("{}/", entry.name)
            } else {
                entry.name.clone()
            };
            let role = match (index == self.selected && focused, entry.is_dir) {
                (true, _) => Role::Selected,
                (false, true) => Role::Accent,
                (false, false) => Role::Text,
            };
            let text = format!(
                " {} ",
                fit(&name, entry_width.saturating_sub(3), glyphs.more)
            );
            let x = body.x + (column * entry_width) as u16;
            let y = body.y + (index % rows) as u16;
            buffer.set_stringn(x, y, text, entry_width, palette.style(role));
            if let Some(stage) = stage.as_mut() {
                let place = Rect::new(x, y, entry_width as u16, 1);
                stage.hits.push((place, Hit::File(index)));
            }
        }
    }

    /// The entries as tiles: a drawing for each, with its name under it.
    fn draw_tiles(
        &self,
        buffer: &mut Buffer,
        body: Rect,
        focused: bool,
        palette: &Palette,
        glyphs: &Glyphs,
        stage: &mut Stage,
    ) {
        let across = usize::from((body.width / TILE.0).max(1));
        let down = usize::from((body.height / TILE.1).max(1));
        // The row of the selected entry stays in view.
        let first_row = (self.selected / across).saturating_sub(down - 1);
        for (index, entry) in self.entries.iter().enumerate().skip(first_row * across) {
            let row = index / across - first_row;
            if row >= down {
                break;
            }
            let x = body.x + (index % across) as u16 * TILE.0;
            let y = body.y + row as u16 * TILE.1;
            if y + TILE.1 > body.bottom() {
                break;
            }
            let chosen = index == self.selected;
            let role = match (chosen && focused, entry.is_dir) {
                (true, _) => Role::Selected,
                (false, true) => Role::Accent,
                (false, false) => Role::Text,
            };
            let tile = Rect::new(x, y, TILE.0, TILE.1);
            if chosen {
                stage.pictures.push(Picture {
                    area: tile,
                    kind: Kind::Frame {
                        color: palette.color(Role::AccentDim),
                        fill: if focused { 0.12 } else { 0.0 },
                    },
                });
            }
            stage.pictures.push(Picture {
                area: Rect::new(x + (TILE.0 - 6) / 2, y, 6, TILE.1 - 1),
                kind: Kind::Icon {
                    icon: icon_of(entry),
                    color: palette.color(if entry.is_dir {
                        Role::Accent
                    } else {
                        Role::Text
                    }),
                },
            });
            let name = fit(&entry.name, usize::from(TILE.0) - 2, glyphs.more);
            let left = x + (TILE.0 - name.width() as u16) / 2;
            buffer.set_string(left, y + TILE.1 - 1, &name, palette.style(role));
            stage.hits.push((tile, Hit::File(index)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ColorDepth, GlyphSet, MOTHER};
    use ratatui_core::style::Color;
    use ratatui_crossterm::crossterm::event::KeyModifiers;

    fn entry(name: &str, is_dir: bool) -> FileEntry {
        FileEntry {
            name: name.to_string(),
            path: format!("/home/ripley/{name}"),
            is_dir,
            size: 0,
            modified: None,
        }
    }

    fn panel() -> FilePanel {
        let mut panel = FilePanel::default();
        panel.set_folder("/home/ripley");
        let mut entries = vec![entry("src", true), entry("logs", true)];
        entries.extend((1..=7).map(|number| entry(&format!("note{number}.txt"), false)));
        panel.set_entries("/home/ripley", Ok(entries));
        panel
    }

    fn press(panel: &mut FilePanel, code: KeyCode) -> FileKey {
        panel.key(&KeyEvent::new(code, KeyModifiers::NONE), 4, None)
    }

    fn draw(panel: &FilePanel, width: u16, focused: bool) -> (Buffer, Vec<String>) {
        let area = Rect::new(0, 0, width, 5);
        let mut buffer = Buffer::empty(area);
        let palette = Palette::new(MOTHER, ColorDepth::Ansi16);
        let volume = Some(("/", 43.0, Role::Ok));
        panel.draw(
            &mut buffer,
            area,
            focused,
            volume,
            &palette,
            Glyphs::of(GlyphSet::Plain),
            None,
        );
        let rows = (0..5)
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
    fn the_folder_is_listed_in_columns_with_the_way_up_first() {
        let (buffer, rows) = draw(&panel(), 80, true);
        assert_eq!(
            rows[0],
            "─ FILE MANAGER ─ /home/ripley ──────────────────────────────── 9 ITEMS ─ / 43% ─"
        );
        assert_eq!(
            rows[1..],
            [
                "  ../                       note2.txt                 note6.txt",
                "  src/                      note3.txt                 note7.txt",
                "  logs/                     note4.txt",
                "  note1.txt                 note5.txt",
            ]
        );
        // The selected entry is filled, folders have the theme colour.
        assert_eq!(buffer[(2, 1)].bg, Color::Indexed(2));
        assert_eq!(buffer[(2, 2)].fg, Color::Indexed(10));
        let (unfocused, _) = draw(&panel(), 80, false);
        assert_eq!(unfocused[(2, 1)].bg, Color::Reset);
    }

    #[test]
    fn the_arrows_move_through_rows_and_columns() {
        let mut panel = panel();
        press(&mut panel, KeyCode::Down);
        assert_eq!(panel.selected_entry().unwrap().name, "src");
        press(&mut panel, KeyCode::Right);
        assert_eq!(panel.selected_entry().unwrap().name, "note3.txt");
        press(&mut panel, KeyCode::End);
        assert_eq!(panel.selected_entry().unwrap().name, "note7.txt");
        press(&mut panel, KeyCode::Right);
        assert_eq!(panel.selected_entry().unwrap().name, "note7.txt");
        press(&mut panel, KeyCode::Left);
        press(&mut panel, KeyCode::Left);
        press(&mut panel, KeyCode::Left);
        assert_eq!(panel.selected_entry().unwrap().name, "..");
    }

    #[test]
    fn enter_opens_a_folder_or_a_file_and_backspace_goes_up() {
        let mut panel = panel();
        assert_eq!(
            press(&mut panel, KeyCode::Enter),
            FileKey::OpenFolder("/home".into())
        );
        press(&mut panel, KeyCode::Down);
        assert_eq!(
            press(&mut panel, KeyCode::Enter),
            FileKey::OpenFolder("/home/ripley/src".into())
        );
        press(&mut panel, KeyCode::End);
        assert_eq!(
            press(&mut panel, KeyCode::Enter),
            FileKey::OpenFile("/home/ripley/note7.txt".into())
        );
        assert_eq!(
            press(&mut panel, KeyCode::Backspace),
            FileKey::OpenFolder("/home".into())
        );
        assert_eq!(press(&mut panel, KeyCode::Esc), FileKey::Leave);

        assert_eq!(press(&mut panel, KeyCode::Char('h')), FileKey::Reload);
        assert!(panel.show_hidden());
        assert!(draw(&panel, 80, true).1[0].contains(" HIDDEN "));
    }

    #[test]
    fn a_narrow_panel_scrolls_by_columns_to_keep_the_selection_in_view() {
        let mut panel = panel();
        let (_, rows) = draw(&panel, 30, true);
        assert_eq!(rows[1], "  ../");
        assert!(!rows.join("\n").contains("note3"), "{rows:?}");
        press(&mut panel, KeyCode::End);
        let (_, rows) = draw(&panel, 30, true);
        assert_eq!(rows[1..3], ["  note6.txt", "  note7.txt"]);
    }

    #[test]
    fn what_cannot_be_read_is_said_and_old_answers_are_ignored() {
        let mut panel = panel();
        panel.set_folder("/root");
        assert_eq!(draw(&panel, 60, true).1[1], " READING");
        // The answer for the folder shown before arrives late.
        panel.set_entries("/home/ripley", Ok(vec![entry("late", false)]));
        assert_eq!(draw(&panel, 60, true).1[1], " READING");
        panel.set_entries(
            "/root",
            Err("You do not have permission to open /root".into()),
        );
        assert_eq!(
            draw(&panel, 60, true).1[1],
            " You do not have permission to open /root"
        );
        panel.set_folder("/empty");
        panel.set_entries("/empty", Ok(Vec::new()));
        assert_eq!(panel.selected_entry().unwrap().name, "..");

        // Reading the same folder again keeps the selected entry.
        let mut panel = self::panel();
        press(&mut panel, KeyCode::End);
        let mut entries = vec![entry("new", true)];
        entries.extend((1..=7).map(|number| entry(&format!("note{number}.txt"), false)));
        panel.set_entries("/home/ripley", Ok(entries));
        assert_eq!(panel.selected_entry().unwrap().name, "note7.txt");
    }

    #[test]
    fn every_kind_of_file_has_the_drawing_the_desktop_gives_it() {
        let icon = |name: &str, folder: bool| icon_of(&entry(name, folder));
        assert_eq!(icon("..", true), Icon::Up);
        assert_eq!(icon("src", true), Icon::Folder);
        assert_eq!(
            icon("notes.md", true),
            Icon::Folder,
            "a folder whatever its name"
        );
        assert_eq!(icon("Cargo.lock", false), Icon::Lock);
        assert_eq!(icon("main.rs", false), Icon::Tagged("Rs"));
        assert_eq!(icon("APP.TS", false), Icon::Tagged("TS"));
        assert_eq!(icon("package.json", false), Icon::Tagged("{}"));
        assert_eq!(icon("theme.css", false), Icon::Tagged("CSS"));
        assert_eq!(icon("config.toml", false), Icon::Lines);
        assert_eq!(icon("install.sh", false), Icon::Script);
        assert_eq!(icon("index.html", false), Icon::Markup);
        assert_eq!(icon("shot.png", false), Icon::Image);
        assert_eq!(icon("notes.txt", false), Icon::File);
        assert_eq!(icon("README", false), Icon::File);
    }

    /// Draws the panel on a screen of pixels, 6 rows high.
    fn staged(
        panel: &FilePanel,
        width: u16,
        list: bool,
    ) -> (Vec<String>, Vec<Picture>, Vec<(Rect, Hit)>) {
        let area = Rect::new(0, 0, width, 12);
        let mut buffer = Buffer::empty(area);
        let palette = Palette::new(MOTHER, ColorDepth::TrueColor);
        let (mut pictures, mut hits) = (Vec::new(), Vec::new());
        panel.draw(
            &mut buffer,
            area,
            true,
            None,
            &palette,
            Glyphs::of(GlyphSet::Rich),
            Some(Stage {
                pictures: &mut pictures,
                hits: &mut hits,
                list,
            }),
        );
        let rows = (0..12)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect();
        (rows, pictures, hits)
    }

    #[test]
    fn a_screen_of_pixels_shows_tiles_with_a_drawing_and_a_place_to_click() {
        let panel = panel();
        let (rows, pictures, hits) = staged(&panel, 60, false);
        // Four tiles fit across 60 cells; ten entries with the way up.
        assert_eq!(FilePanel::tiles_across(Rect::new(0, 0, 60, 12)), 4);
        let icons: Vec<Icon> = pictures
            .iter()
            .filter_map(|picture| match picture.kind {
                Kind::Icon { icon, .. } => Some(icon),
                _ => None,
            })
            .collect();
        assert!(icons.len() >= 8, "{icons:?}");
        assert_eq!(
            icons[..4],
            [Icon::Up, Icon::Folder, Icon::Folder, Icon::File]
        );
        // Each tile that is shown can be clicked, and no two overlap.
        let files: Vec<(Rect, usize)> = hits
            .iter()
            .filter_map(|(area, hit)| match hit {
                Hit::File(index) => Some((*area, *index)),
                _ => None,
            })
            .collect();
        assert_eq!(files.len(), icons.len());
        assert_eq!(
            files.iter().map(|(_, index)| *index).collect::<Vec<_>>(),
            (0..files.len()).collect::<Vec<_>>()
        );
        for (at, (area, _)) in files.iter().enumerate() {
            assert!(area.width > 0 && area.height > 0 && area.bottom() <= 12);
            for (other, _) in &files[at + 1..] {
                assert!(!area.intersects(*other), "{area:?} {other:?}");
            }
        }
        // The drawing of a tile is inside its place, the name under it.
        for (picture, (area, _)) in pictures
            .iter()
            .filter(|picture| matches!(picture.kind, Kind::Icon { .. }))
            .zip(&files)
        {
            assert_eq!(picture.area.intersection(*area), picture.area);
        }
        let text = rows.join("\n");
        assert!(text.contains("src") && text.contains("note1.txt"), "{text}");
        // The second row of tiles starts with the fifth entry.
        assert_eq!(files[4].0.x, files[0].0.x);
        assert!(files[4].0.y > files[0].0.y);

        // As a list: the names in columns, no drawings, the same clicks.
        let (rows, pictures, hits) = staged(&panel, 60, true);
        assert!(pictures
            .iter()
            .all(|picture| !matches!(picture.kind, Kind::Icon { .. })));
        assert!(rows.join("\n").contains("  src/"));
        assert!(hits.iter().any(|(_, hit)| *hit == Hit::File(0)));
    }

    #[test]
    fn a_click_chooses_a_tile_and_a_second_one_opens_it() {
        let mut panel = panel();
        // The way up is chosen from the start.
        assert_eq!(panel.click(2), FileKey::Nothing);
        assert_eq!(
            panel.selected_entry().map(|entry| entry.name.as_str()),
            Some("logs")
        );
        assert_eq!(
            panel.click(2),
            FileKey::OpenFolder("/home/ripley/logs".into())
        );
        assert_eq!(panel.click(3), FileKey::Nothing);
        assert_eq!(
            panel.click(3),
            FileKey::OpenFile("/home/ripley/note1.txt".into())
        );
        // Beyond the last entry there is nothing to choose.
        assert_eq!(panel.click(99), FileKey::Nothing);
        assert_eq!(
            panel.selected_entry().map(|entry| entry.name.as_str()),
            Some("note1.txt")
        );
        // The wheel moves the choice and stops at the ends.
        panel.step(-2);
        assert_eq!(
            panel.selected_entry().map(|entry| entry.name.as_str()),
            Some("src")
        );
        panel.step(-9);
        assert_eq!(
            panel.selected_entry().map(|entry| entry.name.as_str()),
            Some("..")
        );
        panel.step(99);
        assert_eq!(
            panel.selected_entry().map(|entry| entry.name.as_str()),
            Some("note7.txt")
        );
    }
}
