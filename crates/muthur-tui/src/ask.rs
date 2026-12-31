//! The assistant panel: questions to the local AI and the offline archive.
//! It works as in the desktop edition and uses the same backend. MUTHUR
//! never runs what the AI suggests.

use crate::text::{draw_input, wrap, LineInput, Typed};
use crate::theme::{Palette, Role};
use muthur_core::ai::OfflineWikiHit;
use muthur_core::command_safety::detect_command_risks;
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent};

/// Who a message in the panel is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaker {
    User,
    Muthur,
    /// The panel itself: instructions and what went wrong.
    System,
    Warning,
}

pub type Message = (Speaker, String);

/// What the typed line asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// `# goal`: suggest a command for it.
    Command(String),
    /// `wiki topic`: search the offline archive.
    Archive(String),
    /// `web words`: search the web in a web tab.
    Web(String),
    /// `fetch url`: read a page here.
    Fetch(String),
    /// Anything else is a question for the local AI.
    Chat(String),
}

pub fn parse(line: &str) -> Option<Ask> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    if let Some(goal) = line.strip_prefix('#') {
        return Some(Ask::Command(goal.trim().to_string()));
    }
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let rest = rest.trim().to_string();
    if rest.is_empty() {
        return Some(Ask::Chat(line.to_string()));
    }
    Some(match word {
        "web" | "search" => Ask::Web(rest),
        "fetch" | "get" => Ask::Fetch(rest),
        "wiki" | "archive" | "survival" => Ask::Archive(rest),
        _ => Ask::Chat(line.to_string()),
    })
}

/// The answer to an archive search, worded as in the desktop edition.
pub fn archive_answer(query: &str, hits: &[OfflineWikiHit]) -> String {
    if hits.is_empty() {
        return format!(
            "Nothing about \"{query}\" in the offline archive. Try one word, or install a content pack."
        );
    }
    let mut answer = format!("From the offline archive, for \"{query}\":");
    for (index, hit) in hits.iter().take(3).enumerate() {
        answer.push_str(&format!(
            "\n\n[{}] {}\nSource: {}\n{}",
            index + 1,
            hit.title,
            hit.source,
            hit.snippet
        ));
    }
    answer
}

/// A suggested command, with a warning in front when it could do damage.
pub fn suggestion(response: &str) -> Vec<Message> {
    let mut messages = Vec::new();
    let risks = detect_command_risks(response);
    if !risks.is_empty() {
        let mut warning = "COMMAND RISK WARNING".to_string();
        for risk in risks {
            warning.push_str(&format!("\n- {risk}"));
        }
        warning.push_str(
            "\n\nCommands run with your rights. Read every path and flag first. \
             MUTHUR never runs AI suggestions for you: type the command yourself once you have checked it.",
        );
        messages.push((Speaker::Warning, warning));
    }
    messages.push((
        Speaker::Muthur,
        format!("COMMAND SUGGESTION - REVIEW BEFORE RUNNING:\n{response}"),
    ));
    messages
}

/// What went wrong with a question, with the way out when the AI is off.
pub fn failure(error: &str) -> Message {
    let mut text = error.to_string();
    if error.contains("onnect") {
        text.push_str(
            "\n\nThe local AI is not running. Start it with: ollama serve\nWithout AI, \"wiki topic\" still works.",
        );
    }
    (Speaker::System, text)
}

const INSTRUCTIONS: &str = "# goal      suggest a command\nwiki topic  offline archive\nweb words   search the web\nfetch url   read a page here";
/// Messages kept; older ones are dropped.
const KEPT: usize = 200;

/// What a key in the panel leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskKey {
    Nothing,
    /// A line was entered.
    Asked(Ask),
    /// Stop the question that is being answered.
    Stop,
    /// Leave the panel.
    Leave,
}

#[derive(Debug)]
pub struct AskPanel {
    messages: Vec<Message>,
    input: LineInput,
    /// A question is being answered.
    busy: bool,
    /// `Some((online, model))` once the AI has been asked whether it is there.
    status: Option<(bool, String)>,
    /// Lines scrolled back from the newest.
    scrolled: usize,
}

impl Default for AskPanel {
    fn default() -> Self {
        AskPanel {
            messages: vec![(Speaker::System, INSTRUCTIONS.to_string())],
            input: LineInput::default(),
            busy: false,
            status: None,
            scrolled: 0,
        }
    }
}

impl AskPanel {
    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
        self.scrolled = 0;
    }

    pub fn set_status(&mut self, online: bool, model: String) {
        self.status = Some((online, model));
    }

    pub fn online(&self) -> Option<bool> {
        self.status.as_ref().map(|(online, _)| *online)
    }

    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    pub fn say(&mut self, speaker: Speaker, text: impl Into<String>) {
        self.messages.push((speaker, text.into()));
        if self.messages.len() > KEPT {
            self.messages.drain(..self.messages.len() - KEPT);
        }
        self.scrolled = 0;
    }

    pub fn paste(&mut self, text: &str) {
        if !self.busy {
            self.input.insert(text);
        }
    }

    pub fn key(&mut self, key: &KeyEvent) -> AskKey {
        match key.code {
            KeyCode::Esc if self.busy => return AskKey::Stop,
            KeyCode::Esc => return AskKey::Leave,
            KeyCode::PageUp => self.scrolled += 5,
            KeyCode::PageDown => self.scrolled = self.scrolled.saturating_sub(5),
            _ if self.busy => {}
            _ => {
                if self.input.key(key) == Typed::Submitted {
                    let line = self.input.take();
                    if let Some(ask) = parse(&line) {
                        self.say(Speaker::User, line.trim());
                        return AskKey::Asked(ask);
                    }
                }
            }
        }
        AskKey::Nothing
    }

    fn status_line(&self) -> (String, Role) {
        match &self.status {
            Some((true, model)) => (format!("LOCAL AI READY: {model}"), Role::Ok),
            Some((false, _)) => (
                "LOCAL AI OFF, ARCHIVE SEARCH WORKS".to_string(),
                Role::Label,
            ),
            None => ("LOOKING FOR THE LOCAL AI".to_string(), Role::Label),
        }
    }

    /// Draws the panel below its heading and returns where the cursor is
    /// when the panel has the focus.
    pub fn draw(
        &self,
        buffer: &mut Buffer,
        area: Rect,
        focused: bool,
        palette: &Palette,
    ) -> Option<(u16, u16)> {
        if area.height < 3 || area.width < 8 {
            return None;
        }
        let width = usize::from(area.width);
        let (status, role) = self.status_line();
        buffer.set_stringn(area.x, area.y, status, width, palette.style(role));

        let input = Rect::new(area.x, area.bottom() - 1, area.width, 1);
        let body = Rect::new(area.x, area.y + 1, area.width, area.height - 2);
        let mut lines: Vec<(String, Role)> = Vec::new();
        for (index, (speaker, text)) in self.messages.iter().enumerate() {
            if index > 0 {
                lines.push((String::new(), Role::Text));
            }
            let (prefix, role) = match speaker {
                Speaker::User => ("> ", Role::Accent),
                Speaker::Muthur => ("MUTHUR: ", Role::Text),
                Speaker::System => ("", Role::Label),
                Speaker::Warning => ("", Role::Warn),
            };
            for line in wrap(&format!("{prefix}{text}"), width) {
                lines.push((line, role));
            }
        }
        if self.busy {
            lines.push((String::new(), Role::Text));
            lines.push((
                "PROCESSING QUERY...   Esc stops".to_string(),
                Role::AccentDim,
            ));
        }
        let rows = usize::from(body.height);
        let last = lines
            .len()
            .saturating_sub(self.scrolled.min(lines.len().saturating_sub(rows)));
        let first = last.saturating_sub(rows);
        for (row, (line, role)) in lines[first..last].iter().enumerate() {
            buffer.set_stringn(
                body.x,
                body.y + row as u16,
                line,
                width,
                palette.style(*role),
            );
        }

        let placeholder = if self.busy { "" } else { "Ask anything..." };
        draw_input(
            buffer,
            input,
            &self.input,
            placeholder,
            focused && !self.busy,
            palette,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ColorDepth, MOTHER};
    use ratatui_crossterm::crossterm::event::KeyModifiers;

    fn type_line(panel: &mut AskPanel, line: &str) -> AskKey {
        for character in line.chars() {
            panel.key(&KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE));
        }
        panel.key(&KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
    }

    fn text(
        panel: &AskPanel,
        width: u16,
        height: u16,
        focused: bool,
    ) -> (Vec<String>, Option<(u16, u16)>) {
        let palette = Palette::new(MOTHER, ColorDepth::Ansi16);
        let mut buffer = Buffer::empty(Rect::new(0, 0, width, height));
        let area = *buffer.area();
        let cursor = panel.draw(&mut buffer, area, focused, &palette);
        let rows = (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect();
        (rows, cursor)
    }

    #[test]
    fn the_first_word_says_what_is_asked() {
        let ask = |line| parse(line);
        assert_eq!(
            ask("# list big files"),
            Some(Ask::Command("list big files".into()))
        );
        assert_eq!(
            ask("wiki boil water"),
            Some(Ask::Archive("boil water".into()))
        );
        assert_eq!(
            ask("survival  shelter "),
            Some(Ask::Archive("shelter".into()))
        );
        assert_eq!(ask("web arch linux"), Some(Ask::Web("arch linux".into())));
        assert_eq!(
            ask("fetch example.org"),
            Some(Ask::Fetch("example.org".into()))
        );
        assert_eq!(
            ask("how do I boil water?"),
            Some(Ask::Chat("how do I boil water?".into()))
        );
        // The word alone is a question like any other.
        assert_eq!(ask("wiki"), Some(Ask::Chat("wiki".into())));
        assert_eq!(ask("   "), None);
    }

    #[test]
    fn a_dangerous_suggestion_comes_with_a_warning_first() {
        let safe = suggestion("ls -la");
        assert_eq!(safe.len(), 1);
        assert!(safe[0].1.ends_with("ls -la"));

        let risky = suggestion("sudo rm -rf /var/cache");
        assert_eq!(risky[0].0, Speaker::Warning);
        assert!(
            risky[0].1.contains("never runs AI suggestions"),
            "{}",
            risky[0].1
        );
        assert_eq!(risky[1].0, Speaker::Muthur);
    }

    #[test]
    fn archive_results_name_their_source() {
        let hit = OfflineWikiHit {
            title: "Boiling".into(),
            source: "field manual".into(),
            snippet: "One minute at a rolling boil.".into(),
            score: 3,
        };
        let answer = archive_answer("water", &[hit]);
        assert!(
            answer.contains("[1] Boiling\nSource: field manual\nOne minute"),
            "{answer}"
        );
        assert!(archive_answer("zzz", &[]).starts_with("Nothing about \"zzz\""));
    }

    #[test]
    fn a_failed_connection_says_how_to_start_the_ai() {
        assert!(failure("error sending request: Connection refused")
            .1
            .contains("ollama serve"));
        assert_eq!(failure("model not found").1, "model not found");
    }

    #[test]
    fn a_typed_line_becomes_a_question_and_a_message() {
        let mut panel = AskPanel::default();
        assert_eq!(
            type_line(&mut panel, "wiki water"),
            AskKey::Asked(Ask::Archive("water".into()))
        );
        assert_eq!(
            panel.messages().last(),
            Some(&(Speaker::User, "wiki water".to_string()))
        );
        assert_eq!(type_line(&mut panel, "  "), AskKey::Nothing);

        // While an answer is awaited, typing waits and Esc stops the question.
        panel.set_busy(true);
        assert_eq!(type_line(&mut panel, "more"), AskKey::Nothing);
        let escape = KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(panel.key(&escape), AskKey::Stop);
        panel.set_busy(false);
        assert_eq!(panel.key(&escape), AskKey::Leave);
    }

    #[test]
    fn the_panel_shows_the_newest_messages_and_where_to_type() {
        let mut panel = AskPanel::default();
        let (rows, cursor) = text(&panel, 30, 8, true);
        assert_eq!(rows[0], "LOOKING FOR THE LOCAL AI");
        assert_eq!(rows[1], "# goal      suggest a command");
        assert_eq!(cursor, Some((2, 7)));

        panel.set_status(false, String::new());
        for number in 1..=6 {
            panel.say(Speaker::Muthur, format!("answer {number}"));
        }
        let (rows, _) = text(&panel, 30, 8, false);
        assert_eq!(rows[0], "LOCAL AI OFF, ARCHIVE SEARCH W");
        assert_eq!(rows[6], "MUTHUR: answer 6");
        assert_eq!(rows[7], "> Ask anything...");

        // Scrolled back, older answers come into view.
        panel.key(&KeyEvent::new(KeyCode::PageUp, KeyModifiers::NONE));
        let (rows, _) = text(&panel, 30, 8, false);
        assert!(
            rows[1..7].iter().any(|row| row == "MUTHUR: answer 3"),
            "{rows:?}"
        );
        assert!(
            !rows[1..7].iter().any(|row| row == "MUTHUR: answer 6"),
            "{rows:?}"
        );

        panel.set_status(true, "llama3.2".into());
        panel.set_busy(true);
        let (rows, cursor) = text(&panel, 40, 8, true);
        assert_eq!(rows[0], "LOCAL AI READY: llama3.2");
        assert!(rows[6].starts_with("PROCESSING QUERY"), "{rows:?}");
        assert_eq!(cursor, None, "nothing can be typed while it answers");
    }
}
