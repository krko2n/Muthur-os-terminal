//! A web tab: pages as text, read by `muthur_core::fetch` and laid out here.
//! Links are numbered as the core numbers them; Tab or the number picks one.

use crate::keys::COMMANDS;
use crate::text::{draw_input, wrap, LineInput, Typed};
use crate::theme::{Glyphs, Palette, Role};
use muthur_core::browser::{resolve_address, BrowserDocument, TextBlock};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent};
use unicode_width::UnicodeWidthStr;

/// The page a new web tab shows; it needs no network.
pub const HOME: &str = "muthur://manual";

/// The manual of the text interface, as a page.
pub fn manual() -> BrowserDocument {
    let paragraph = |text: &str| TextBlock::Paragraph {
        text: text.to_string(),
    };
    let heading = |level, text: &str| TextBlock::Heading {
        level,
        text: text.to_string(),
    };
    let list = |items: &[&str]| TextBlock::BulletList {
        items: items.iter().map(|item| item.to_string()).collect(),
    };
    BrowserDocument {
        title: "MUTHUR Offline Manual".to_string(),
        url: HOME.to_string(),
        links: Vec::new(),
        blocks: vec![
            heading(1, "MUTHUR OFFLINE MANUAL"),
            paragraph(
                "This page works without a network connection. For the full manual, type \
                 \"wiki <topic>\" in the AI panel or \"muthur wiki search <topic>\" in a shell.",
            ),
            heading(2, "Keyboard"),
            paragraph("Press Ctrl+Space, then one of these keys:"),
            TextBlock::Table {
                headers: vec!["Key".to_string(), "Action".to_string()],
                rows: COMMANDS
                    .iter()
                    .map(|(key, what)| vec![key.to_string(), what.to_string()])
                    .collect(),
            },
            heading(2, "Useful Commands"),
            list(&[
                "muthur doctor - check this machine",
                "muthur wiki search <topic> - search the offline archive",
                "muthur status - readings of this machine as text",
            ]),
            heading(2, "AI Panel"),
            list(&[
                "# <goal> - suggest a terminal command; you run it yourself",
                "wiki <topic> - search the offline archive, no AI needed",
                "web <words> - search the web",
                "fetch <address> - read one page as text",
                "anything else - ask the local AI model (needs Ollama)",
            ]),
            heading(2, "This Browser"),
            paragraph(
                "Press G, type an address or search words and press Enter. Pages are shown as \
                 text. Tab goes to the next link and Enter follows it; a link's number and Enter \
                 does the same. Backspace goes back, R reads the page again. Pages that need \
                 JavaScript will not work here.",
            ),
        ],
    }
}

/// One line of a laid out page.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    text: String,
    role: Role,
    /// The link this line belongs to, when the whole line is one.
    link: Option<usize>,
}

fn lay_out(document: &BrowserDocument, width: usize) -> Vec<Line> {
    let width = width.max(8);
    let mut lines: Vec<Line> = Vec::new();
    let mut add = |text: &str, role: Role, link: Option<usize>, indent: &str| {
        let room = width.saturating_sub(indent.width());
        for (index, part) in wrap(text, room).into_iter().enumerate() {
            // Lines after the first of a list item line up with its text.
            let lead = if index == 0 {
                indent.to_string()
            } else {
                " ".repeat(indent.width())
            };
            lines.push(Line {
                text: format!("{lead}{part}"),
                role,
                link,
            });
        }
    };
    for block in &document.blocks {
        match block {
            TextBlock::Heading { level, text } => {
                add("", Role::Text, None, "");
                let text = if *level <= 2 {
                    text.to_uppercase()
                } else {
                    text.clone()
                };
                add(&text, Role::Accent, None, "");
            }
            TextBlock::Paragraph { text } => {
                add(text, Role::Text, None, "");
                add("", Role::Text, None, "");
            }
            TextBlock::Link { id, text, .. } => {
                add(&format!("[{id}] {text}"), Role::Accent, Some(*id), "");
            }
            TextBlock::BulletList { items } => {
                for item in items {
                    add(item, Role::Text, None, " - ");
                }
                add("", Role::Text, None, "");
            }
            TextBlock::OrderedList { items } => {
                for (number, item) in items.iter().enumerate() {
                    add(item, Role::Text, None, &format!(" {}. ", number + 1));
                }
                add("", Role::Text, None, "");
            }
            TextBlock::CodeBlock { code } => {
                for line in code.lines() {
                    add(line, Role::Label, None, "  ");
                }
                add("", Role::Text, None, "");
            }
            TextBlock::Table { headers, rows } => {
                let columns = headers
                    .len()
                    .max(rows.iter().map(Vec::len).max().unwrap_or(0));
                let mut widths = vec![0; columns];
                for row in std::iter::once(headers).chain(rows) {
                    for (column, cell) in row.iter().enumerate() {
                        widths[column] =
                            widths[column].max(cell.width()).min(width / columns.max(1));
                    }
                }
                let line_of = |row: &Vec<String>| {
                    let mut line = String::new();
                    for (column, cell) in row.iter().enumerate() {
                        let cell = crate::panels::fit(cell, widths[column], "~");
                        line.push_str(&cell);
                        line.push_str(&" ".repeat(widths[column] - cell.width() + 2));
                    }
                    line.trim_end().to_string()
                };
                if !headers.is_empty() {
                    add(&line_of(headers), Role::Label, None, "");
                }
                for row in rows {
                    add(&line_of(row), Role::Text, None, "");
                }
                add("", Role::Text, None, "");
            }
            TextBlock::Image { alt, .. } => {
                // A text screen has no pictures; what it shows is said.
                let alt = if alt.is_empty() {
                    "no description"
                } else {
                    alt
                };
                add(&format!("[picture: {alt}]"), Role::Label, None, "");
            }
            TextBlock::BlockQuote { text } => {
                add(text, Role::Label, None, " | ");
                add("", Role::Text, None, "");
            }
            TextBlock::Separator => add(&"-".repeat(width.min(40)), Role::AccentDim, None, ""),
        }
    }
    // No empty lines at the start, and one at most between blocks.
    let mut tidy: Vec<Line> = Vec::new();
    for line in lines {
        let empty = line.text.is_empty();
        if empty && tidy.last().is_none_or(|last| last.text.is_empty()) {
            continue;
        }
        tidy.push(line);
    }
    tidy
}

/// What a key in a web tab leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebKey {
    Nothing,
    /// Read this address.
    Load(String),
}

pub struct WebView {
    /// Tells the pages of several web tabs apart.
    pub id: u64,
    /// Counts requests, so that only the answer to the last one is shown.
    pub request: u64,
    address: LineInput,
    editing: bool,
    url: String,
    document: BrowserDocument,
    error: Option<String>,
    loading: bool,
    back: Vec<String>,
    scroll: usize,
    /// Number of the link that Tab reached.
    link: Option<usize>,
    /// Digits typed to pick a link by its number.
    number: String,
}

impl WebView {
    /// A tab on the manual, ready for an address to be typed.
    pub fn new(id: u64) -> WebView {
        WebView {
            id,
            request: 0,
            address: LineInput::default(),
            editing: true,
            url: HOME.to_string(),
            document: manual(),
            error: None,
            loading: false,
            back: Vec::new(),
            scroll: 0,
            link: None,
            number: String::new(),
        }
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    /// The name of the tab: the page's title, or where it is from.
    pub fn title(&self) -> String {
        if !self.document.title.is_empty() && self.error.is_none() && !self.loading {
            return self.document.title.clone();
        }
        self.url
            .split("://")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .unwrap_or("web")
            .to_string()
    }

    /// Starts reading `typed`: an address or words to search for. Returns the
    /// address the caller has to fetch, unless the page is built in.
    pub fn go(&mut self, typed: &str) -> Option<String> {
        let address = resolve_address(typed, HOME);
        if address != self.url {
            self.back.push(self.url.clone());
        }
        self.open(address)
    }

    fn open(&mut self, address: String) -> Option<String> {
        self.url = address.clone();
        self.editing = false;
        self.scroll = 0;
        self.link = None;
        self.number.clear();
        self.error = None;
        self.request += 1;
        if address == HOME {
            self.document = manual();
            self.loading = false;
            return None;
        }
        self.loading = true;
        Some(address)
    }

    /// The answer to request `request`.
    pub fn loaded(&mut self, request: u64, result: Result<BrowserDocument, String>) {
        if request != self.request {
            return;
        }
        self.loading = false;
        match result {
            Ok(document) => self.document = document,
            Err(error) => self.error = Some(error),
        }
    }

    pub fn paste(&mut self, text: &str) {
        if self.editing {
            self.address.insert(text);
        }
    }

    /// `rows` is how many lines of the page fit on the screen.
    pub fn key(&mut self, key: &KeyEvent, rows: usize, width: usize) -> WebKey {
        if self.editing {
            match key.code {
                KeyCode::Esc => self.editing = false,
                _ => {
                    if self.address.key(key) == Typed::Submitted {
                        let typed = self.address.take();
                        return self.go(&typed).map_or(WebKey::Nothing, WebKey::Load);
                    }
                }
            }
            return WebKey::Nothing;
        }
        let lines = lay_out(&self.document, width);
        let last = lines.len().saturating_sub(rows.max(1));
        let page = rows.saturating_sub(1).max(1);
        let links: Vec<usize> = self.document.links.iter().map(|link| link.id).collect();
        match key.code {
            KeyCode::Char(digit @ '0'..='9') => {
                self.number.push(digit);
                return WebKey::Nothing;
            }
            KeyCode::Enter => {
                let chosen = match self.number.parse::<usize>() {
                    Ok(number) => Some(number),
                    Err(_) => self.link,
                };
                self.number.clear();
                let url = chosen.and_then(|id| {
                    self.document
                        .links
                        .iter()
                        .find(|link| link.id == id)
                        .map(|link| link.url.clone())
                });
                if let Some(url) = url {
                    return self.go(&url).map_or(WebKey::Nothing, WebKey::Load);
                }
            }
            KeyCode::Tab | KeyCode::BackTab if !links.is_empty() => {
                let position = self
                    .link
                    .and_then(|id| links.iter().position(|link| *link == id));
                let next = match (position, key.code) {
                    (None, KeyCode::Tab) => 0,
                    (None, _) => links.len() - 1,
                    (Some(at), KeyCode::Tab) => (at + 1) % links.len(),
                    (Some(at), _) => (at + links.len() - 1) % links.len(),
                };
                self.link = Some(links[next]);
                // Bring the link into view, where the page shows it.
                let marker = format!("[{}]", links[next]);
                if let Some(line) = lines.iter().position(|line| line.text.contains(&marker)) {
                    if line < self.scroll || line >= self.scroll + rows {
                        self.scroll = line.saturating_sub(rows / 3).min(last);
                    }
                }
            }
            KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Down => self.scroll = (self.scroll + 1).min(last),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(page),
            KeyCode::PageDown | KeyCode::Char(' ') => self.scroll = (self.scroll + page).min(last),
            KeyCode::Home => self.scroll = 0,
            KeyCode::End => self.scroll = last,
            KeyCode::Backspace | KeyCode::Left => {
                if let Some(address) = self.back.pop() {
                    return self.open(address).map_or(WebKey::Nothing, WebKey::Load);
                }
            }
            KeyCode::Char('r' | 'R') => {
                let address = self.url.clone();
                return self.open(address).map_or(WebKey::Nothing, WebKey::Load);
            }
            KeyCode::Char('g' | 'G' | '/') => {
                self.editing = true;
                self.address.set("");
            }
            KeyCode::Char('e' | 'E') => {
                self.editing = true;
                let url = self.url.clone();
                self.address.set(&url);
            }
            _ => {}
        }
        self.number.clear();
        WebKey::Nothing
    }

    /// Lines of the page that fit below the address line of `area`.
    pub fn rows(area: Rect) -> usize {
        usize::from(area.height.saturating_sub(2))
    }

    /// Columns the page text gets in `area`.
    pub fn text_width(area: Rect) -> usize {
        usize::from(area.width.saturating_sub(2)).min(100)
    }

    /// Draws the address line and the page, and returns where the cursor is
    /// while an address is typed.
    pub fn draw(
        &self,
        buffer: &mut Buffer,
        area: Rect,
        focused: bool,
        palette: &Palette,
        glyphs: &Glyphs,
    ) -> Option<(u16, u16)> {
        if area.height < 3 || area.width < 12 {
            return None;
        }
        let width = usize::from(area.width);
        let mut cursor = None;
        if self.editing {
            let input = Rect::new(area.x + 1, area.y, area.width - 2, 1);
            cursor = draw_input(buffer, input, &self.address, "", focused, palette);
            if self.address.as_str().is_empty() {
                let hint = "address or search words   Esc back to the page";
                buffer.set_stringn(
                    area.x + 4,
                    area.y,
                    hint,
                    width.saturating_sub(5),
                    palette.style(Role::Label),
                );
            }
        } else {
            let state = match (&self.error, self.loading) {
                (_, true) => ("LOADING", Role::Warn),
                (Some(_), _) => ("FAILED", Role::Danger),
                _ => ("TEXT VIEW", Role::Ok),
            };
            let x = buffer
                .set_stringn(
                    area.x + 1,
                    area.y,
                    state.0,
                    width - 1,
                    palette.style(state.1),
                )
                .0;
            let room = usize::from(area.right().saturating_sub(x + 3));
            let url = crate::panels::fit(&self.url, room, glyphs.more);
            buffer.set_string(x + 2, area.y, url, palette.style(Role::Text));
        }
        let rule = glyphs.horizontal.repeat(width);
        buffer.set_string(area.x, area.y + 1, rule, palette.style(Role::AccentDim));
        let hint = if self.editing {
            String::new()
        } else if !self.number.is_empty() {
            format!(" link {}   Enter follows ", self.number)
        } else {
            " G address  Tab link  Enter follow  Backspace back  R reload ".to_string()
        };
        if hint.width() + 2 < width {
            let x = area.right() - 1 - hint.width() as u16;
            buffer.set_string(x, area.y + 1, hint, palette.style(Role::Label));
        }

        let body = Rect::new(area.x + 1, area.y + 2, area.width - 2, area.height - 2);
        let text_width = Self::text_width(area);
        if self.loading {
            buffer.set_stringn(
                body.x,
                body.y,
                "RESOLVING WEB CHANNEL",
                text_width,
                palette.style(Role::Label),
            );
            return cursor;
        }
        if let Some(error) = &self.error {
            let message = wrap(&format!("CONNECTION FAILED\n\n{error}"), text_width);
            for (y, line) in (body.top()..body.bottom()).zip(message) {
                buffer.set_stringn(body.x, y, line, text_width, palette.style(Role::Warn));
            }
            return cursor;
        }
        let lines = lay_out(&self.document, text_width);
        let marker = self.link.map(|id| format!("[{id}]"));
        for (row, line) in lines
            .iter()
            .skip(self.scroll)
            .take(usize::from(body.height))
            .enumerate()
        {
            let y = body.y + row as u16;
            let chosen = line.link.is_some() && line.link == self.link;
            let role = if chosen { Role::Selected } else { line.role };
            buffer.set_stringn(body.x, y, &line.text, text_width, palette.style(role));
            // A link inside a paragraph: its number is marked.
            if let (false, Some(marker)) = (chosen, &marker) {
                if let Some(at) = line.text.find(marker.as_str()) {
                    let x = body.x + line.text[..at].width() as u16;
                    buffer.set_stringn(x, y, marker, text_width, palette.style(Role::Selected));
                }
            }
        }
        cursor
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ColorDepth, GlyphSet, MOTHER};
    use muthur_core::browser::parse_html;
    use ratatui_core::style::Color;
    use ratatui_crossterm::crossterm::event::KeyModifiers;

    const PAGE: &str = "<html><head><title>Nostromo log</title></head><body>\
        <h1>Crew</h1><p>Seven aboard, see <a href=\"/ripley\">Ripley</a> and \
        <a href=\"https://weyland.example/ash\">Ash</a>.</p>\
        <ul><li>water</li><li>air for ninety days at the present rate of use by the crew</li></ul>\
        <img src=\"/cat.png\" alt=\"Jones the cat\"></body></html>";

    fn press(view: &mut WebView, code: KeyCode) -> WebKey {
        view.key(&KeyEvent::new(code, KeyModifiers::NONE), 10, 40)
    }

    fn type_address(view: &mut WebView, text: &str) -> WebKey {
        for character in text.chars() {
            press(view, KeyCode::Char(character));
        }
        press(view, KeyCode::Enter)
    }

    fn loaded() -> WebView {
        let mut view = WebView::new(1);
        assert_eq!(
            type_address(&mut view, "nostromo.example/log"),
            WebKey::Load("https://nostromo.example/log".into())
        );
        let document = parse_html(PAGE, "https://nostromo.example/log");
        view.loaded(view.request, Ok(document));
        view
    }

    fn draw(view: &WebView, width: u16, height: u16) -> (Buffer, Vec<String>, Option<(u16, u16)>) {
        let area = Rect::new(0, 0, width, height);
        let mut buffer = Buffer::empty(area);
        let palette = Palette::new(MOTHER, ColorDepth::Ansi16);
        let cursor = view.draw(
            &mut buffer,
            area,
            true,
            &palette,
            Glyphs::of(GlyphSet::Plain),
        );
        let rows = (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect();
        (buffer, rows, cursor)
    }

    #[test]
    fn a_new_tab_shows_the_manual_and_waits_for_an_address() {
        let view = WebView::new(1);
        let (_, rows, cursor) = draw(&view, 70, 60);
        assert_eq!(
            rows[0],
            " >  address or search words   Esc back to the page"
        );
        assert_eq!(cursor, Some((3, 0)));
        assert_eq!(rows[2], " MUTHUR OFFLINE MANUAL");
        let page = rows.join("\n");
        assert!(page.contains(" T       new tab"), "{page}");
        assert!(
            page.contains("  - wiki <topic> - search the offline archive, no AI needed"),
            "{page}"
        );
        assert_eq!(view.title(), "MUTHUR Offline Manual");
    }

    #[test]
    fn a_page_is_laid_out_as_text_with_numbered_links() {
        let view = loaded();
        let (_, rows, cursor) = draw(&view, 44, 14);
        assert_eq!(rows[0], " TEXT VIEW  https://nostromo.example/log");
        assert_eq!(cursor, None);
        assert_eq!(
            rows[2..11],
            [
                " CREW",
                " Seven aboard, see [1] Ripley and [2] Ash.",
                "",
                "  - water",
                "  - air for ninety days at the present rate",
                "    of use by the crew",
                "",
                " [picture: Jones the cat]",
                "",
            ]
        );
        assert_eq!(view.title(), "Nostromo log");
    }

    #[test]
    fn links_are_followed_by_tab_or_by_number_and_backspace_returns() {
        let mut view = loaded();
        press(&mut view, KeyCode::Tab);
        press(&mut view, KeyCode::Tab);
        let (buffer, rows, _) = draw(&view, 44, 14);
        let column = rows[3].find("[2]").unwrap() as u16;
        assert_eq!(
            buffer[(column, 3)].bg,
            Color::Indexed(2),
            "the chosen link is marked"
        );
        assert_eq!(
            press(&mut view, KeyCode::Enter),
            WebKey::Load("https://weyland.example/ash".into())
        );
        assert!(view.loading());
        assert_eq!(draw(&view, 42, 14).1[2], " RESOLVING WEB CHANNEL");

        // Back to the first page, then to link 1 by its number.
        assert_eq!(
            press(&mut view, KeyCode::Backspace),
            WebKey::Load("https://nostromo.example/log".into())
        );
        let document = parse_html(PAGE, "https://nostromo.example/log");
        view.loaded(view.request, Ok(document));
        press(&mut view, KeyCode::Char('1'));
        assert!(draw(&view, 80, 14).1[1].ends_with(" link 1   Enter follows ─"));
        assert_eq!(
            press(&mut view, KeyCode::Enter),
            WebKey::Load("https://nostromo.example/ripley".into())
        );
        // From the manual there is nowhere to go back to after these two.
        press(&mut view, KeyCode::Backspace);
        press(&mut view, KeyCode::Backspace);
        assert_eq!(view.url(), HOME);
        assert_eq!(press(&mut view, KeyCode::Backspace), WebKey::Nothing);
    }

    #[test]
    fn words_are_searched_and_only_the_last_answer_counts() {
        let mut view = WebView::new(1);
        assert_eq!(
            type_address(&mut view, "boil water"),
            WebKey::Load("https://lite.duckduckgo.com/lite/?q=boil%20water".into())
        );
        let first = view.request;
        press(&mut view, KeyCode::Char('g'));
        type_address(&mut view, "example.org");
        view.loaded(first, Ok(parse_html(PAGE, "https://old.example/")));
        assert!(view.loading(), "the answer to the search came too late");
        view.loaded(
            view.request,
            Err("Blocked local/private network target.".into()),
        );
        let (_, rows, _) = draw(&view, 60, 10);
        assert_eq!(rows[0], " FAILED  https://example.org");
        assert_eq!(rows[2], " CONNECTION FAILED");
        assert_eq!(rows[4], " Blocked local/private network target.");
        assert_eq!(view.title(), "example.org");
    }

    #[test]
    fn a_long_page_scrolls_and_stops_at_its_end() {
        let mut view = WebView::new(1);
        press(&mut view, KeyCode::Esc);
        let all = lay_out(&manual(), 40).len();
        assert!(all > 30);
        press(&mut view, KeyCode::PageDown);
        assert_eq!(view.scroll, 9);
        press(&mut view, KeyCode::End);
        assert_eq!(view.scroll, all - 10);
        press(&mut view, KeyCode::Down);
        assert_eq!(view.scroll, all - 10);
        press(&mut view, KeyCode::Home);
        assert_eq!(view.scroll, 0);
        // E edits the address of the page that is shown.
        press(&mut view, KeyCode::Char('e'));
        assert_eq!(draw(&view, 60, 10).1[0], " > muthur://manual");
    }
}
