//! The state of the interface: tabs, panes and their shells, and what every
//! event does to them. Nothing here touches the real screen or keyboard, so
//! tests drive it with events and read what it draws.

use crate::keys::{encode_key, encode_paste, Action, Confirm, Keys, Mode, ScrollBy};
use crate::layout::{Direction, Layout, PaneId, Side, MAX_PANES};
use crate::panels::{self, Readings};
use crate::screen::Screen;
use crate::theme::{Capabilities, Glyphs, Palette, Role, MOTHER};
use crate::ui::{self, Footer};
use muthur_core::pty::{PtyEvent, PtyManager, SessionId};
use muthur_core::system::{self, SystemMonitor};
use muthur_core::{clock, env, status};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_crossterm::crossterm::event::Event;
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender, SyncSender};
use std::time::Instant;

/// Everything that can happen to the interface.
#[derive(Debug)]
pub enum AppEvent {
    /// A key, pasted text or a new screen size.
    Input(Event),
    /// Output or the end of a shell.
    Shell(SessionId, PtyEvent),
    /// The interface was told to end: a signal, or the keyboard is gone.
    Stop,
}

struct Pane {
    session: SessionId,
    screen: Screen,
    /// To the thread that types into the shell. Writing there from the
    /// interface itself would freeze it when a program stops reading.
    input: Sender<Vec<u8>>,
    /// The folder the shell is in, once it is known.
    folder: Option<String>,
}

struct Tab {
    layout: Layout,
    focus: PaneId,
}

pub struct App {
    shells: PtyManager,
    events: SyncSender<AppEvent>,
    sessions: HashMap<SessionId, PaneId>,
    panes: HashMap<PaneId, Pane>,
    tabs: Vec<Tab>,
    active: usize,
    next_pane: u32,
    keys: Keys,
    /// The panels command: `None` until it is used.
    panels: Option<bool>,
    notice: Option<String>,
    palette: Palette,
    glyphs: &'static Glyphs,
    area: Rect,
    monitor: SystemMonitor,
    readings: Readings,
    measured_at: Option<Instant>,
    finished: bool,
}

impl App {
    /// Starts the interface with one shell on a screen of `area`. Events of
    /// the shells are sent to `events`, which the caller passes back to
    /// [`App::handle`].
    pub fn new(
        events: SyncSender<AppEvent>,
        capabilities: Capabilities,
        area: Rect,
    ) -> anyhow::Result<App> {
        let model = system::hardware_info()["model"]
            .as_str()
            .filter(|model| *model != "Unknown")
            .unwrap_or_default()
            .to_string();
        let mut app = App {
            shells: PtyManager::new(),
            events,
            sessions: HashMap::new(),
            panes: HashMap::new(),
            tabs: Vec::new(),
            active: 0,
            next_pane: 1,
            keys: Keys::default(),
            panels: None,
            notice: None,
            palette: Palette::new(MOTHER, capabilities.depth),
            glyphs: Glyphs::of(capabilities.glyphs),
            area,
            monitor: SystemMonitor::new(),
            readings: Readings {
                host: status::hostname(),
                model,
                ..Readings::default()
            },
            measured_at: None,
            finished: false,
        };
        app.tick();
        app.new_tab(None)?;
        Ok(app)
    }

    /// True once the last shell is gone or the user quit.
    pub fn finished(&self) -> bool {
        self.finished
    }

    pub fn mode(&self) -> Mode {
        self.keys.mode
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// Number of the active tab, counted from 0.
    pub fn active_tab(&self) -> usize {
        self.active
    }

    /// The panes of the active tab, in reading order.
    pub fn panes(&self) -> Vec<PaneId> {
        self.tabs
            .get(self.active)
            .map(|tab| tab.layout.panes())
            .unwrap_or_default()
    }

    pub fn focused(&self) -> Option<PaneId> {
        self.tabs.get(self.active).map(|tab| tab.focus)
    }

    /// What a pane shows, and the size of its shell in columns and rows.
    pub fn pane_text(&self, pane: PaneId) -> Option<(String, (u16, u16))> {
        let pane = self.panes.get(&pane)?;
        Some((pane.screen.text(), pane.screen.size()))
    }

    /// Whether the system and network panel is on the screen.
    pub fn panel_shown(&self) -> bool {
        ui::regions(self.area, self.panels).is_some_and(|regions| regions.sidebar.is_some())
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    // ---- shells ------------------------------------------------------------

    fn open_shell(&mut self, folder: Option<PathBuf>) -> anyhow::Result<PaneId> {
        let events = self.events.clone();
        let session = self.shells.create_session(folder, move |id, event| {
            let _ = events.send(AppEvent::Shell(id.clone(), event));
        })?;
        // A first size; the layout sets the real one before the prompt.
        let size = ui::regions(self.area, self.panels)
            .map(|regions| (regions.panes.width.max(1), regions.panes.height.max(1)))
            .unwrap_or((80, 24));
        let _ = self.shells.resize(&session, size.0, size.1);

        let (input, typed) = channel::<Vec<u8>>();
        if let Some(writer) = self.shells.get_writer(&session) {
            std::thread::spawn(move || {
                for bytes in typed {
                    let Ok(mut writer) = writer.lock() else { break };
                    if writer
                        .write_all(&bytes)
                        .and_then(|()| writer.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        self.shells.attach(&session)?;

        let id = PaneId(self.next_pane);
        self.next_pane += 1;
        self.sessions.insert(session.clone(), id);
        let theme = self.palette.theme;
        self.panes.insert(
            id,
            Pane {
                session,
                screen: Screen::new(size.0, size.1, theme.text, theme.background),
                input,
                folder: None,
            },
        );
        Ok(id)
    }

    fn focused_pane(&mut self) -> Option<&mut Pane> {
        let focus = self.focused()?;
        self.panes.get_mut(&focus)
    }

    /// The folder new shells start in: where the focused one is.
    fn current_folder(&self) -> Option<PathBuf> {
        let pane = self.panes.get(&self.focused()?)?;
        pane.folder.as_ref().map(PathBuf::from)
    }

    fn new_tab(&mut self, folder: Option<PathBuf>) -> anyhow::Result<()> {
        let id = self.open_shell(folder)?;
        self.tabs.push(Tab {
            layout: Layout::Pane(id),
            focus: id,
        });
        self.active = self.tabs.len() - 1;
        self.sync_sizes();
        Ok(())
    }

    fn split(&mut self, direction: Direction) -> anyhow::Result<()> {
        let Some(regions) = ui::regions(self.area, self.panels) else {
            return Ok(());
        };
        let Some(tab) = self.tabs.get(self.active) else {
            return Ok(());
        };
        if tab.layout.panes().len() >= MAX_PANES {
            self.notice = Some(format!("A tab holds at most {MAX_PANES} shells"));
            return Ok(());
        }
        if !tab.layout.can_split(tab.focus, direction, regions.panes) {
            self.notice = Some("No room to split here".to_string());
            return Ok(());
        }
        let id = self.open_shell(self.current_folder())?;
        let tab = &mut self.tabs[self.active];
        tab.layout.split(tab.focus, id, direction);
        tab.focus = id;
        self.sync_sizes();
        Ok(())
    }

    /// Takes a pane off the screen. `ended` says the shell exited by itself;
    /// otherwise it is ended here.
    fn remove_pane(&mut self, id: PaneId, ended: bool) {
        let Some(pane) = self.panes.remove(&id) else {
            return;
        };
        self.sessions.remove(&pane.session);
        if ended {
            self.shells.forget_session(&pane.session);
        } else {
            let _ = self.shells.close_session(&pane.session);
        }
        // A question about the pane that was focused is no longer valid.
        if matches!(self.keys.mode, Mode::Confirm(_)) {
            self.keys.mode = Mode::Normal;
        }

        if let Some(index) = self.tabs.iter().position(|tab| tab.layout.contains(id)) {
            let tab = &mut self.tabs[index];
            let heir = tab.layout.takes_over(id);
            let layout = std::mem::replace(&mut tab.layout, Layout::Pane(id));
            match layout.without(id) {
                Some(layout) => {
                    if tab.focus == id {
                        tab.focus = heir.unwrap_or_else(|| layout.panes()[0]);
                    }
                    tab.layout = layout;
                }
                None => {
                    self.tabs.remove(index);
                    if self.active > index || self.active >= self.tabs.len() {
                        self.active = self.active.saturating_sub(1);
                    }
                }
            }
        }
        if self.tabs.is_empty() {
            self.finished = true;
        }
        self.sync_sizes();
    }

    /// Gives every shell the size of its pane. All tabs share one area, so
    /// shells in the background are ready when their tab is shown.
    fn sync_sizes(&mut self) {
        let Some(regions) = ui::regions(self.area, self.panels) else {
            return;
        };
        for tab in &self.tabs {
            for placed in tab.layout.arrange(regions.panes).panes {
                let Some(pane) = self.panes.get_mut(&placed.id) else {
                    continue;
                };
                let size = (placed.body.width, placed.body.height);
                // A pane the screen has no room for keeps its last size.
                if placed.body.is_empty() || pane.screen.size() == size {
                    continue;
                }
                pane.screen.resize(size.0, size.1);
                let _ = self.shells.resize(&pane.session, size.0, size.1);
            }
        }
    }

    // ---- events ------------------------------------------------------------

    pub fn handle(&mut self, event: AppEvent) {
        match event {
            AppEvent::Input(Event::Key(key)) => {
                self.notice = None;
                let action = self.keys.press(key);
                self.perform(action);
            }
            AppEvent::Input(Event::Paste(text)) => {
                if self.keys.mode == Mode::Normal {
                    if let Some(pane) = self.focused_pane() {
                        let bytes = encode_paste(&text, pane.screen.bracketed_paste());
                        let _ = pane.input.send(bytes);
                    }
                }
            }
            AppEvent::Input(Event::Resize(width, height)) => {
                self.resize(Rect::new(0, 0, width, height));
            }
            AppEvent::Input(_) => {}
            AppEvent::Shell(session, event) => self.shell_event(&session, event),
            AppEvent::Stop => self.finished = true,
        }
    }

    fn shell_event(&mut self, session: &SessionId, event: PtyEvent) {
        // A shell that was closed here still reports its end.
        let Some(id) = self.sessions.get(session).copied() else {
            return;
        };
        match event {
            PtyEvent::Output(text) => {
                if let Some(pane) = self.panes.get_mut(&id) {
                    pane.screen.feed(text.as_bytes());
                    let answers = pane.screen.take_answers();
                    if !answers.is_empty() {
                        let _ = pane.input.send(answers);
                    }
                }
            }
            PtyEvent::Cwd(folder) => {
                if let Some(pane) = self.panes.get_mut(&id) {
                    pane.folder = Some(folder);
                }
            }
            PtyEvent::Closed(_) => self.remove_pane(id, true),
        }
    }

    fn perform(&mut self, action: Action) {
        let result = match action {
            Action::None => Ok(()),
            Action::Forward(key) => {
                if let Some(pane) = self.focused_pane() {
                    let bytes = encode_key(&key, pane.screen.application_cursor());
                    if !bytes.is_empty() {
                        pane.screen.scroll(ScrollBy::Bottom);
                        let _ = pane.input.send(bytes);
                    }
                }
                Ok(())
            }
            Action::NewTab => self.new_tab(self.current_folder()),
            Action::SplitRight => self.split(Direction::Row),
            Action::SplitDown => self.split(Direction::Column),
            Action::ClosePane => {
                // A shell waiting at its prompt has nothing to lose.
                let idle = self
                    .focused()
                    .and_then(|focus| self.panes.get(&focus))
                    .is_some_and(|pane| self.shells.is_at_prompt(&pane.session));
                if idle {
                    self.close_focused();
                } else {
                    self.keys.mode = Mode::Confirm(Confirm::ClosePane);
                }
                Ok(())
            }
            Action::Quit => {
                self.keys.mode = Mode::Confirm(Confirm::Quit);
                Ok(())
            }
            Action::Confirmed(Confirm::ClosePane) => {
                self.close_focused();
                Ok(())
            }
            Action::Confirmed(Confirm::Quit) => {
                self.finished = true;
                Ok(())
            }
            Action::NextTab => {
                self.active = (self.active + 1) % self.tabs.len().max(1);
                Ok(())
            }
            Action::PreviousTab => {
                let count = self.tabs.len().max(1);
                self.active = (self.active + count - 1) % count;
                Ok(())
            }
            Action::GoToTab(index) => {
                if index < self.tabs.len() {
                    self.active = index;
                } else {
                    self.notice = Some(format!("There is no tab {}", index + 1));
                }
                Ok(())
            }
            Action::Focus(side) => {
                self.focus(side);
                Ok(())
            }
            Action::Resize(side) => {
                self.resize_pane(side);
                Ok(())
            }
            Action::Scroll(by) => {
                if let Some(pane) = self.focused_pane() {
                    pane.screen.scroll(by);
                }
                Ok(())
            }
            Action::TogglePanels => {
                self.panels = Some(!self.panel_shown());
                if self.panels == Some(true) && !self.panel_shown() {
                    self.notice = Some("The screen is too narrow for the panel".to_string());
                }
                self.sync_sizes();
                Ok(())
            }
        };
        if let Err(error) = result {
            self.notice = Some(format!("Could not start a shell: {error}"));
        }
    }

    fn close_focused(&mut self) {
        if let Some(focus) = self.focused() {
            self.remove_pane(focus, false);
        }
    }

    fn focus(&mut self, side: Side) {
        let Some(regions) = ui::regions(self.area, self.panels) else {
            return;
        };
        if let Some(tab) = self.tabs.get_mut(self.active) {
            if let Some(next) = tab.layout.neighbour(tab.focus, side, regions.panes) {
                tab.focus = next;
            }
        }
    }

    fn resize_pane(&mut self, side: Side) {
        let Some(regions) = ui::regions(self.area, self.panels) else {
            return;
        };
        if let Some(tab) = self.tabs.get_mut(self.active) {
            if tab.layout.resize(tab.focus, side, regions.panes) {
                self.sync_sizes();
            }
        }
    }

    /// The screen has a new size.
    pub fn resize(&mut self, area: Rect) {
        if self.area != area {
            self.area = area;
            self.sync_sizes();
        }
    }

    /// Called about once a second: the clock, and new readings when the core
    /// has measured again.
    pub fn tick(&mut self) {
        (self.readings.date, self.readings.time) = clock::date_and_time();
        let due = self
            .measured_at
            .is_none_or(|at| at.elapsed() >= system::REFRESH_INTERVAL);
        if due || !self.readings.measured {
            self.readings.record(self.monitor.get_stats());
            if self.readings.measured {
                self.measured_at = Some(Instant::now());
            }
        }
    }

    /// Lets shells show output a program asked to hold back and never
    /// released. Returns when to call again, if a shell is still holding.
    pub fn finish_overdue_updates(&mut self, now: Instant) -> Option<Instant> {
        self.panes
            .values_mut()
            .filter_map(|pane| pane.screen.finish_overdue_update(now))
            .min()
    }

    // ---- drawing -----------------------------------------------------------

    /// A folder as the interface names it: `~` for the home folder.
    fn folder_name(folder: Option<&str>) -> String {
        let Some(folder) = folder else {
            return "shell".to_string();
        };
        let home = env::home_dir();
        let home = home.to_string_lossy();
        match folder.strip_prefix(home.as_ref()) {
            Some("") if home != "/" => "~".to_string(),
            Some(rest) if home != "/" && rest.starts_with('/') => format!("~{rest}"),
            _ => folder.to_string(),
        }
    }

    /// The name on a tab: the last part of the folder of its focused shell.
    fn tab_name(&self, tab: &Tab) -> String {
        let folder = self
            .panes
            .get(&tab.focus)
            .and_then(|pane| pane.folder.as_deref());
        let name = Self::folder_name(folder);
        match name.rsplit('/').next() {
            Some(last) if !last.is_empty() => last.to_string(),
            _ => name,
        }
    }

    /// Draws the whole interface and returns where the cursor belongs, if it
    /// is to be shown.
    pub fn render(&self, buffer: &mut Buffer) -> Option<(u16, u16)> {
        let area = *buffer.area();
        buffer.set_style(area, self.palette.style(Role::Text));
        let Some(regions) = ui::regions(area, self.panels) else {
            ui::draw_too_small(buffer, &self.palette);
            return None;
        };
        let (palette, glyphs) = (&self.palette, self.glyphs);

        panels::draw_header(buffer, regions.header, &self.readings, palette, glyphs);
        if let (Some(sidebar), Some(edge)) = (regions.sidebar, regions.sidebar_edge) {
            panels::draw_sidebar(buffer, sidebar, &self.readings, palette, glyphs);
            ui::draw_vertical_line(buffer, edge, palette, glyphs);
        }
        let names: Vec<String> = self.tabs.iter().map(|tab| self.tab_name(tab)).collect();
        ui::draw_tabs(buffer, regions.tabs, &names, self.active, palette, glyphs);

        let mut cursor = None;
        let mut folder = String::new();
        let mut scrolled = (0, 0);
        if let Some(tab) = self.tabs.get(self.active) {
            let arrangement = tab.layout.arrange(regions.panes);
            for divider in &arrangement.dividers {
                ui::draw_vertical_line(buffer, *divider, palette, glyphs);
            }
            for placed in &arrangement.panes {
                let Some(pane) = self.panes.get(&placed.id) else {
                    continue;
                };
                let focused = placed.id == tab.focus;
                let name = Self::folder_name(pane.folder.as_deref());
                if let Some(title) = placed.title {
                    ui::draw_pane_title(buffer, title, &name, focused, palette, glyphs);
                }
                pane.screen.draw(placed.body, buffer, palette);
                if focused {
                    // Nothing is better than a made-up folder.
                    folder = pane.folder.as_ref().map(|_| name).unwrap_or_default();
                    scrolled = pane.screen.scrolled_back();
                    cursor = pane
                        .screen
                        .cursor()
                        .filter(|(column, row)| {
                            *column < placed.body.width && *row < placed.body.height
                        })
                        .map(|(column, row)| (placed.body.x + column, placed.body.y + row));
                }
            }
        }

        let footer = Footer {
            mode: self.keys.mode,
            notice: self.notice.as_deref(),
            folder: &folder,
            scrolled,
            shells: self.panes.len(),
        };
        ui::draw_footer(
            buffer,
            regions.footer,
            regions.panes,
            &footer,
            palette,
            glyphs,
        );
        // While a question is open or the view is scrolled, typing does not
        // go to the shell, so its cursor is not shown.
        matches!(self.keys.mode, Mode::Normal | Mode::Resize)
            .then_some(cursor)
            .flatten()
    }
}

impl Drop for App {
    /// Shells do not outlive the interface.
    fn drop(&mut self) {
        for pane in self.panes.values() {
            let _ = self.shells.close_session(&pane.session);
        }
    }
}
