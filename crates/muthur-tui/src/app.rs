//! The state of the interface: tabs, panes and their shells, the panels
//! around them, and what every event does to them. Nothing here touches the
//! real screen or keyboard, so tests drive it with events and read what it
//! draws.

use crate::ask::{self, Ask, AskKey, AskPanel, Message, Speaker};
use crate::boot::{self, Boot, Tag};
use crate::files::{FileKey, FilePanel};
use crate::keys::{
    encode_key, encode_paste, Action, Confirm, Keys, Mode, PowerAction, ScrollBy, ThemeStep,
};
use crate::layout::{Direction, Layout, PaneId, Side, MAX_PANES};
use crate::panels::{self, fit, level_role, Readings};
use crate::screen::Screen;
use crate::theme::{
    Capabilities, ColorDepth, GlyphSet, Glyphs, Palette, Role, Theme, MOTHER, THEMES,
};
use crate::ui::{self, Footer};
use crate::web::{WebKey, WebView};
use muthur_core::ai::{self, Assistant};
use muthur_core::browser::{resolve_address, BrowserDocument};
use muthur_core::files::{self as core_files, FileEntry};
use muthur_core::metrics::{format_bytes, status_level};
use muthur_core::pty::{self, PtyEvent, PtyManager, SessionId};
use muthur_core::system::{self, SystemMonitor};
use muthur_core::{clock, env, fetch, status};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_crossterm::crossterm::event::{Event, KeyEvent, KeyEventKind};
use std::collections::HashMap;
use std::future::Future;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender, SyncSender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

/// How long the power menu waits before it acts, as on the desktop.
const COUNTDOWN: Duration = Duration::from_secs(5);
/// Characters of a fetched page that the assistant panel shows.
const FETCHED_CHARACTERS: usize = 3000;
/// The local AI is asked this often whether it is there.
const AI_CHECK_EVERY: Duration = Duration::from_secs(60);

/// Everything that can happen to the interface.
#[derive(Debug)]
pub enum AppEvent {
    /// A key, pasted text or a new screen size.
    Input(Event),
    /// Output or the end of a shell.
    Shell(SessionId, PtyEvent),
    /// The interface was told to end: a signal, or the keyboard is gone.
    Stop,
    /// Work that ran beside the interface has its result.
    Done(Reply),
}

/// The result of work that ran beside the interface.
#[derive(Debug)]
pub enum Reply {
    AiStatus {
        online: bool,
        model: String,
    },
    /// The answer to question `request` of the assistant panel.
    Answer {
        request: u64,
        messages: Vec<Message>,
    },
    Folder {
        folder: String,
        result: Result<Vec<FileEntry>, String>,
    },
    /// The page for request `request` of web tab `tab`.
    Page {
        tab: u64,
        request: u64,
        result: Result<BrowserDocument, String>,
    },
    /// The editor that opens `path`.
    Editor {
        path: String,
        editor: String,
    },
}

/// Powers the machine off or restarts it.
pub type PowerFn = Box<dyn Fn(PowerAction) -> Result<(), String> + Send>;

/// How the interface is started.
pub struct Setup {
    pub capabilities: Capabilities,
    pub theme: Theme,
    /// Show the start sequence.
    pub boot: bool,
    pub power: PowerFn,
    /// The file a chosen theme is saved to; `None` keeps it for this run.
    pub settings: Option<PathBuf>,
}

impl Setup {
    /// The MOTHER theme, no start sequence, nothing saved, and a power menu
    /// that is not connected to the machine: [`crate::run`] connects it.
    pub fn new(capabilities: Capabilities) -> Setup {
        Setup {
            capabilities,
            theme: MOTHER,
            boot: false,
            power: Box::new(|_| Err("The power menu is not connected to this machine".to_string())),
            settings: None,
        }
    }
}

/// What typing goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The active tab: a shell or a web page.
    Tab,
    /// The assistant panel.
    Ask,
    /// The file manager.
    Files,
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

enum Tab {
    Shells { layout: Layout, focus: PaneId },
    Web(Box<WebView>),
}

impl Tab {
    fn layout(&self) -> Option<&Layout> {
        match self {
            Tab::Shells { layout, .. } => Some(layout),
            Tab::Web(_) => None,
        }
    }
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
    focus: Focus,
    /// The panels command: `None` until it is used.
    panels: Option<bool>,
    notice: Option<(String, Role)>,
    palette: Palette,
    glyphs: &'static Glyphs,
    area: Rect,
    monitor: SystemMonitor,
    readings: Readings,
    measured_at: Option<Instant>,
    /// Which of processor, memory and storage are in the red.
    alarms: [bool; 3],
    ask: AskPanel,
    /// Number of the question the assistant is answering.
    ask_request: u64,
    ai_checked_at: Option<Instant>,
    assistant: Arc<Assistant>,
    files: FilePanel,
    /// The shell folder the file manager last followed.
    followed: Option<String>,
    next_web: u64,
    /// Runs what must not hold up the keys: the AI, pages, folders.
    runtime: Option<Runtime>,
    boot: Option<(Boot, Instant)>,
    /// A power action and when it happens.
    countdown: Option<(PowerAction, Instant)>,
    power: PowerFn,
    settings: Option<PathBuf>,
    /// The theme from before the picker was opened.
    theme_before: Theme,
    user: String,
    finished: bool,
}

impl App {
    /// Starts the interface with one shell on a screen of `area`. Events of
    /// the shells and results of work beside the interface are sent to
    /// `events`, which the caller passes back to [`App::handle`].
    pub fn new(events: SyncSender<AppEvent>, setup: Setup, area: Rect) -> anyhow::Result<App> {
        let hardware = system::hardware_info();
        let known = |field: &str| {
            hardware[field]
                .as_str()
                .filter(|value| *value != "Unknown")
                .unwrap_or_default()
                .to_string()
        };
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("muthur-work")
            .enable_all()
            .build()?;
        let capabilities = setup.capabilities;
        let mut app = App {
            shells: PtyManager::new(),
            events,
            sessions: HashMap::new(),
            panes: HashMap::new(),
            tabs: Vec::new(),
            active: 0,
            next_pane: 1,
            keys: Keys::default(),
            focus: Focus::Tab,
            panels: None,
            notice: None,
            palette: Palette::new(setup.theme, capabilities.depth),
            glyphs: Glyphs::of(capabilities.glyphs),
            area,
            monitor: SystemMonitor::new(),
            readings: Readings {
                host: status::hostname(),
                maker: known("manufacturer"),
                model: known("model"),
                chassis: known("chassis"),
                ..Readings::default()
            },
            measured_at: None,
            alarms: [false; 3],
            ask: AskPanel::default(),
            ask_request: 0,
            ai_checked_at: None,
            assistant: Arc::new(Assistant::new("http://localhost:11434")),
            files: FilePanel::default(),
            followed: None,
            next_web: 1,
            runtime: Some(runtime),
            boot: None,
            countdown: None,
            power: setup.power,
            settings: setup.settings,
            theme_before: setup.theme,
            user: core_files::get_session_info().user,
            finished: false,
        };
        app.tick();
        app.new_tab(None)?;
        if setup.boot {
            app.boot = Some((Boot::new(app.boot_log()), Instant::now()));
        }
        Ok(app)
    }

    /// True once the last shell is gone or the user left.
    pub fn finished(&self) -> bool {
        self.finished
    }

    pub fn mode(&self) -> Mode {
        self.keys.mode
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub fn theme(&self) -> Theme {
        self.palette.theme
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// Number of the active tab, counted from 0.
    pub fn active_tab(&self) -> usize {
        self.active
    }

    /// The panes of the active tab, in reading order; none on a web tab.
    pub fn panes(&self) -> Vec<PaneId> {
        self.tabs
            .get(self.active)
            .and_then(Tab::layout)
            .map(Layout::panes)
            .unwrap_or_default()
    }

    /// The focused shell of the active tab.
    pub fn focused(&self) -> Option<PaneId> {
        match self.tabs.get(self.active)? {
            Tab::Shells { focus, .. } => Some(*focus),
            Tab::Web(_) => None,
        }
    }

    /// What a pane shows, and the size of its shell in columns and rows.
    pub fn pane_text(&self, pane: PaneId) -> Option<(String, (u16, u16))> {
        let pane = self.panes.get(&pane)?;
        Some((pane.screen.text(), pane.screen.size()))
    }

    /// Whether the system panel is on the screen.
    pub fn panel_shown(&self) -> bool {
        self.regions()
            .is_some_and(|regions| regions.sidebar.is_some())
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(text, _)| text.as_str())
    }

    fn regions(&self) -> Option<ui::Regions> {
        ui::regions(self.area, self.panels)
    }

    fn say(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Role::Warn));
    }

    /// Runs `work` beside the interface; its result comes back as an event.
    fn spawn(&self, work: impl Future<Output = Reply> + Send + 'static) {
        let events = self.events.clone();
        if let Some(runtime) = &self.runtime {
            runtime.spawn(async move {
                let reply = work.await;
                // Nobody listens once the interface is gone.
                let _ = events.send(AppEvent::Done(reply));
            });
        }
    }

    // ---- shells ------------------------------------------------------------

    fn open_shell(&mut self, folder: Option<PathBuf>) -> anyhow::Result<PaneId> {
        let events = self.events.clone();
        let session = self.shells.create_session(folder, move |id, event| {
            let _ = events.send(AppEvent::Shell(id.clone(), event));
        })?;
        // A first size; the layout sets the real one before the prompt.
        let size = self
            .regions()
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

    fn new_tab(&mut self, folder: Option<PathBuf>) -> anyhow::Result<PaneId> {
        let id = self.open_shell(folder)?;
        self.tabs.push(Tab::Shells {
            layout: Layout::Pane(id),
            focus: id,
        });
        self.active = self.tabs.len() - 1;
        self.focus = Focus::Tab;
        self.sync_sizes();
        Ok(id)
    }

    fn split(&mut self, direction: Direction) -> anyhow::Result<()> {
        let Some(regions) = self.regions() else {
            return Ok(());
        };
        let Some(Tab::Shells { layout, focus }) = self.tabs.get(self.active) else {
            self.say("Only a tab of shells can be split");
            return Ok(());
        };
        if layout.panes().len() >= MAX_PANES {
            self.say(format!("A tab holds at most {MAX_PANES} shells"));
            return Ok(());
        }
        if !layout.can_split(*focus, direction, regions.panes) {
            self.say("No room to split here");
            return Ok(());
        }
        let id = self.open_shell(self.current_folder())?;
        if let Some(Tab::Shells { layout, focus }) = self.tabs.get_mut(self.active) {
            layout.split(*focus, id, direction);
            *focus = id;
        }
        self.focus = Focus::Tab;
        self.sync_sizes();
        Ok(())
    }

    fn remove_tab(&mut self, index: usize) {
        self.tabs.remove(index);
        if self.active > index || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        if self.tabs.is_empty() {
            self.finished = true;
        }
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

        let holder = self
            .tabs
            .iter()
            .position(|tab| tab.layout().is_some_and(|layout| layout.contains(id)));
        if let Some(index) = holder {
            let mut emptied = false;
            if let Tab::Shells { layout, focus } = &mut self.tabs[index] {
                let heir = layout.takes_over(id);
                match std::mem::replace(layout, Layout::Pane(id)).without(id) {
                    Some(kept) => {
                        if *focus == id {
                            *focus = heir.unwrap_or_else(|| kept.panes()[0]);
                        }
                        *layout = kept;
                    }
                    None => emptied = true,
                }
            }
            if emptied {
                self.remove_tab(index);
            }
        }
        self.sync_sizes();
    }

    /// Gives every shell the size of its pane. All tabs share one area, so
    /// shells in the background are ready when their tab is shown.
    fn sync_sizes(&mut self) {
        let Some(regions) = self.regions() else {
            return;
        };
        for layout in self.tabs.iter().filter_map(Tab::layout) {
            for placed in layout.arrange(regions.panes).panes {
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
                if self.boot.is_some() {
                    // Any key ends the start sequence, and is not typed.
                    if key.kind != KeyEventKind::Release {
                        self.end_boot();
                    }
                    return;
                }
                self.notice = None;
                let action = self.keys.press(key);
                self.perform(action);
            }
            AppEvent::Input(Event::Paste(text)) => {
                if self.keys.mode != Mode::Normal || self.boot.is_some() {
                    return;
                }
                match self.focus {
                    Focus::Ask => self.ask.paste(&text),
                    Focus::Files => {}
                    Focus::Tab => match self.tabs.get_mut(self.active) {
                        Some(Tab::Web(view)) => view.paste(&text),
                        _ => {
                            if let Some(pane) = self.focused_pane() {
                                let bytes = encode_paste(&text, pane.screen.bracketed_paste());
                                let _ = pane.input.send(bytes);
                            }
                        }
                    },
                }
            }
            AppEvent::Input(Event::Resize(width, height)) => {
                self.resize(Rect::new(0, 0, width, height));
            }
            AppEvent::Input(_) => {}
            AppEvent::Shell(session, event) => self.shell_event(&session, event),
            AppEvent::Stop => self.finished = true,
            AppEvent::Done(reply) => self.done(reply),
        }
        self.follow_shell();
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

    fn done(&mut self, reply: Reply) {
        match reply {
            Reply::AiStatus { online, model } => self.ask.set_status(online, model),
            Reply::Answer { request, messages } => {
                // An answer to a question that was stopped is not shown.
                if request == self.ask_request && self.ask.busy() {
                    self.ask.set_busy(false);
                    for (speaker, text) in messages {
                        self.ask.say(speaker, text);
                    }
                    self.check_ai();
                }
            }
            Reply::Folder { folder, result } => self.files.set_entries(&folder, result),
            Reply::Page {
                tab,
                request,
                result,
            } => {
                let page = self.tabs.iter_mut().find_map(|candidate| match candidate {
                    Tab::Web(view) if view.id == tab => Some(view),
                    _ => None,
                });
                if let Some(view) = page {
                    view.loaded(request, result);
                }
            }
            Reply::Editor { path, editor } => self.edit(&path, &editor),
        }
    }

    fn perform(&mut self, action: Action) {
        // Looking back and moving borders are for shells.
        if matches!(self.keys.mode, Mode::Resize | Mode::Scroll) && self.focused().is_none() {
            self.keys.mode = Mode::Normal;
            return;
        }
        let result = match action {
            Action::None => Ok(()),
            Action::Forward(key) => {
                self.typed(key);
                Ok(())
            }
            Action::NewTab => self.new_tab(self.current_folder()).map(|_| ()),
            Action::SplitRight => self.split(Direction::Row),
            Action::SplitDown => self.split(Direction::Column),
            Action::ClosePane => {
                self.focus = Focus::Tab;
                if matches!(self.tabs.get(self.active), Some(Tab::Web(_))) {
                    self.remove_tab(self.active);
                    return;
                }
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
            Action::Confirmed(Confirm::ClosePane) => {
                self.close_focused();
                Ok(())
            }
            Action::NextTab => {
                self.active = (self.active + 1) % self.tabs.len().max(1);
                self.focus = Focus::Tab;
                Ok(())
            }
            Action::PreviousTab => {
                let count = self.tabs.len().max(1);
                self.active = (self.active + count - 1) % count;
                self.focus = Focus::Tab;
                Ok(())
            }
            Action::GoToTab(index) => {
                if index < self.tabs.len() {
                    self.active = index;
                    self.focus = Focus::Tab;
                } else {
                    self.say(format!("There is no tab {}", index + 1));
                }
                Ok(())
            }
            Action::Focus(side) => {
                self.focus = Focus::Tab;
                self.focus_pane(side);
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
                    self.say("The screen is too narrow for the panels");
                }
                self.sync_sizes();
                Ok(())
            }
            Action::Ask => {
                self.focus = match self.focus {
                    Focus::Ask => Focus::Tab,
                    _ => Focus::Ask,
                };
                self.check_ai();
                Ok(())
            }
            Action::Files => {
                self.focus = match self.focus {
                    Focus::Files => Focus::Tab,
                    _ => Focus::Files,
                };
                Ok(())
            }
            Action::Web => {
                self.open_web(None);
                Ok(())
            }
            Action::OpenThemes => {
                self.theme_before = self.palette.theme;
                Ok(())
            }
            Action::Theme(step) => {
                self.theme_step(step);
                Ok(())
            }
            Action::Leave => {
                self.finished = true;
                Ok(())
            }
            Action::Countdown(action) => {
                self.countdown = Some((action, Instant::now() + COUNTDOWN));
                Ok(())
            }
            Action::CancelCountdown => {
                self.countdown = None;
                self.say("Cancelled");
                Ok(())
            }
        };
        if let Err(error) = result {
            self.say(format!("Could not start a shell: {error}"));
        }
    }

    /// A key that is not a command: for the shell, the page or a panel.
    fn typed(&mut self, key: KeyEvent) {
        match self.focus {
            Focus::Ask => match self.ask.key(&key) {
                AskKey::Nothing => {}
                AskKey::Leave => self.focus = Focus::Tab,
                AskKey::Stop => self.stop_asking(),
                AskKey::Asked(asked) => self.ask_for(asked),
            },
            Focus::Files => {
                let rows = FilePanel::rows(self.files_area());
                match self.files.key(&key, rows) {
                    FileKey::Nothing => {}
                    FileKey::Leave => self.focus = Focus::Tab,
                    FileKey::Reload => self.read_folder(),
                    FileKey::OpenFolder(folder) => self.open_folder(&folder),
                    FileKey::OpenFile(path) => {
                        self.spawn(async move {
                            let editor = core_files::detect_editor().await;
                            Reply::Editor { path, editor }
                        });
                    }
                }
            }
            Focus::Tab => {
                let page = self
                    .regions()
                    .map(|regions| regions.panes)
                    .unwrap_or_default();
                if let Some(Tab::Web(view)) = self.tabs.get_mut(self.active) {
                    let (rows, width) = (WebView::rows(page), WebView::text_width(page));
                    if let WebKey::Load(address) = view.key(&key, rows, width) {
                        let (tab, request) = (view.id, view.request);
                        self.fetch_page(tab, request, address);
                    }
                } else if let Some(pane) = self.focused_pane() {
                    let bytes = encode_key(&key, pane.screen.application_cursor());
                    if !bytes.is_empty() {
                        pane.screen.scroll(ScrollBy::Bottom);
                        let _ = pane.input.send(bytes);
                    }
                }
            }
        }
    }

    fn close_focused(&mut self) {
        if let Some(focus) = self.focused() {
            self.remove_pane(focus, false);
        }
    }

    fn focus_pane(&mut self, side: Side) {
        let Some(regions) = self.regions() else {
            return;
        };
        if let Some(Tab::Shells { layout, focus }) = self.tabs.get_mut(self.active) {
            if let Some(next) = layout.neighbour(*focus, side, regions.panes) {
                *focus = next;
            }
        }
    }

    fn resize_pane(&mut self, side: Side) {
        let Some(regions) = self.regions() else {
            return;
        };
        if let Some(Tab::Shells { layout, focus }) = self.tabs.get_mut(self.active) {
            if layout.resize(*focus, side, regions.panes) {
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

    // ---- the assistant -------------------------------------------------------

    /// Asks the local AI whether it is there, unless that was asked lately.
    fn check_ai(&mut self) {
        self.ai_checked_at = Some(Instant::now());
        let assistant = Arc::clone(&self.assistant);
        self.spawn(async move {
            let status = assistant.status().await;
            Reply::AiStatus {
                online: status["online"].as_bool().unwrap_or(false),
                model: status["model"].as_str().unwrap_or_default().to_string(),
            }
        });
    }

    /// The name the AI knows a question by, so that it can be stopped.
    fn question_id(request: u64) -> String {
        format!("text-{}-{request}", std::process::id())
    }

    fn ask_for(&mut self, asked: Ask) {
        if let Ask::Web(words) = asked {
            self.open_web(Some(&words));
            return;
        }
        self.ask_request += 1;
        self.ask.set_busy(true);
        let request = self.ask_request;
        let assistant = Arc::clone(&self.assistant);
        self.spawn(async move {
            let one = |speaker, text: String| vec![(speaker, text)];
            let messages = match asked {
                Ask::Web(_) => Vec::new(),
                Ask::Archive(query) => {
                    let hits = ai::search_offline_wiki(&query, 3);
                    one(Speaker::Muthur, ask::archive_answer(&query, &hits))
                }
                Ask::Fetch(address) => {
                    let address = resolve_address(&address, "");
                    match fetch::fetch_url(address.clone()).await {
                        Ok(page) => {
                            let mut text: String = page.chars().take(FETCHED_CHARACTERS).collect();
                            if page.chars().nth(FETCHED_CHARACTERS).is_some() {
                                text.push_str("\n\n[cut here: open it in a web tab to read on]");
                            }
                            one(Speaker::Muthur, format!("{address}\n\n{text}"))
                        }
                        Err(error) => one(Speaker::System, error),
                    }
                }
                Ask::Command(goal) => match assistant.suggest_command(&goal, None).await {
                    Ok(command) => ask::suggestion(&command),
                    Err(error) => vec![ask::failure(&error)],
                },
                Ask::Chat(question) => {
                    let id = Self::question_id(request);
                    match assistant.chat(&question, Some(&id)).await {
                        Ok(answer) => one(Speaker::Muthur, answer),
                        Err(error) => vec![ask::failure(&error)],
                    }
                }
            };
            Reply::Answer { request, messages }
        });
    }

    fn stop_asking(&mut self) {
        let _ = self.assistant.cancel(&Self::question_id(self.ask_request));
        // Whatever still arrives for it is no longer wanted.
        self.ask_request += 1;
        self.ask.set_busy(false);
        self.ask.say(Speaker::System, "Stopped.");
    }

    // ---- the file manager ----------------------------------------------------

    /// Where the file manager is drawn: in the deck, or over the shells.
    fn files_area(&self) -> Rect {
        self.regions()
            .map(|regions| regions.deck.unwrap_or(ui::overlays(regions.panes).1))
            .unwrap_or_default()
    }

    fn files_shown(&self) -> bool {
        self.focus == Focus::Files || self.regions().is_some_and(|regions| regions.deck.is_some())
    }

    /// Shows the folder of the focused shell when that shell moved, or when
    /// another shell got the focus.
    fn follow_shell(&mut self) {
        if !self.files_shown() {
            return;
        }
        let folder = self
            .focused()
            .and_then(|focus| self.panes.get(&focus))
            .and_then(|pane| pane.folder.clone());
        if folder.is_some() && folder != self.followed {
            self.followed = folder.clone();
            if let Some(folder) = folder.filter(|folder| folder != self.files.folder()) {
                self.files.set_folder(&folder);
                self.read_folder();
            }
        }
    }

    fn read_folder(&mut self) {
        let folder = self.files.folder().to_string();
        if folder.is_empty() {
            return;
        }
        let hidden = self.files.show_hidden();
        self.spawn(async move {
            let result = core_files::list_directory(folder.clone(), Some(hidden))
                .await
                .map(|mut entries| {
                    core_files::sort_entries(&mut entries);
                    entries
                });
            Reply::Folder { folder, result }
        });
    }

    /// Shows `folder`, and takes the focused shell there when it is waiting
    /// at its prompt: typing `cd` into a running program would be wrong.
    fn open_folder(&mut self, folder: &str) {
        self.files.set_folder(folder);
        self.read_folder();
        let Some(command) = pty::cd_command(folder) else {
            return;
        };
        let at_prompt = self
            .focused()
            .and_then(|focus| self.panes.get(&focus))
            .is_some_and(|pane| self.shells.is_at_prompt(&pane.session));
        if at_prompt {
            if let Some(pane) = self.focused_pane() {
                let _ = pane.input.send(command.into_bytes());
            }
        }
    }

    /// Opens `path` with `editor` in a new tab, which closes with the editor.
    fn edit(&mut self, path: &str, editor: &str) {
        let folder = Path::new(path).parent().map(Path::to_path_buf);
        match self.new_tab(folder) {
            Ok(id) => {
                let line = format!("exec {editor} -- {}\r", pty::shell_quote(path));
                if let Some(pane) = self.panes.get(&id) {
                    let _ = pane.input.send(line.into_bytes());
                }
            }
            Err(error) => self.say(format!("Could not start a shell: {error}")),
        }
    }

    // ---- web tabs ------------------------------------------------------------

    /// Opens a web tab: on the manual, or on `typed` (an address or words).
    fn open_web(&mut self, typed: Option<&str>) {
        let mut view = WebView::new(self.next_web);
        self.next_web += 1;
        let address = typed.and_then(|typed| view.go(typed));
        let (tab, request) = (view.id, view.request);
        self.tabs.push(Tab::Web(Box::new(view)));
        self.active = self.tabs.len() - 1;
        self.focus = Focus::Tab;
        if let Some(address) = address {
            self.fetch_page(tab, request, address);
        }
    }

    fn fetch_page(&self, tab: u64, request: u64, address: String) {
        self.spawn(async move {
            let result = fetch::fetch_url_structured(address).await;
            Reply::Page {
                tab,
                request,
                result,
            }
        });
    }

    // ---- themes and power ----------------------------------------------------

    fn set_theme(&mut self, theme: Theme) {
        self.palette = Palette::new(theme, self.palette.depth);
        for pane in self.panes.values_mut() {
            pane.screen.set_colors(theme.text, theme.background);
        }
    }

    fn theme_step(&mut self, step: ThemeStep) {
        let current = THEMES
            .iter()
            .position(|theme| theme.id == self.palette.theme.id)
            .unwrap_or(0);
        match step {
            ThemeStep::Next => self.set_theme(THEMES[(current + 1) % THEMES.len()]),
            ThemeStep::Previous => {
                self.set_theme(THEMES[(current + THEMES.len() - 1) % THEMES.len()]);
            }
            ThemeStep::Revert => self.set_theme(self.theme_before),
            ThemeStep::Keep => {
                let theme = self.palette.theme;
                let saved = match &self.settings {
                    Some(path) => crate::save_theme(path, theme.id),
                    None => Ok(()),
                };
                match saved {
                    Ok(()) => self.notice = Some((format!("Theme: {}", theme.label), Role::Accent)),
                    Err(error) => self.say(format!("The theme is not saved: {error}")),
                }
            }
        }
    }

    fn end_boot(&mut self) {
        if self.boot.take().is_some() {
            self.notice = Some((format!("Welcome back, {}", self.user), Role::Accent));
        }
    }

    /// When the start sequence began, while it runs.
    pub fn booting_since(&self) -> Option<Instant> {
        self.boot.as_ref().map(|(_, started)| *started)
    }

    /// What the start sequence reports: what was found on this machine.
    pub fn boot_log(&self) -> Vec<(Tag, String)> {
        let stats = &self.readings.stats;
        let mut log = vec![(Tag::Plain, "MUTHUR CORE // COLD START".to_string())];
        let mut add = |tag, text: String| log.push((tag, text));
        if let Ok(release) = std::fs::read_to_string("/proc/sys/kernel/osrelease") {
            let arch = std::env::consts::ARCH;
            add(Tag::Plain, format!("Linux {} on {arch}", release.trim()));
        }
        let machine = format!("{} {}", self.readings.maker, self.readings.model);
        if !machine.trim().is_empty() {
            add(Tag::Plain, format!("Machine: {}", machine.trim()));
        }
        if let Ok(cores) = std::thread::available_parallelism() {
            add(Tag::Ok, format!("Processor cores online: {cores}"));
        }
        // Nothing is said about what has not been measured yet.
        if self.readings.measured {
            add(
                Tag::Ok,
                format!("Memory: {}", format_bytes(stats.memory_total)),
            );
            match stats.disk.len() {
                0 => add(Tag::Warn, "No storage volume found.".to_string()),
                volumes => add(Tag::Ok, format!("Storage volumes mounted: {volumes}")),
            }
            let addressed = stats.network.interfaces.iter().find_map(|interface| {
                let address = interface.address.as_ref()?;
                Some(format!("Network: {} {address}", interface.name))
            });
            match addressed {
                Some(network) => add(Tag::Ok, network),
                None => add(
                    Tag::Warn,
                    "No network address; continuing offline.".to_string(),
                ),
            }
        }
        let colours = match self.palette.depth {
            ColorDepth::Ansi16 => "16 colours",
            ColorDepth::Ansi256 => "256 colours",
            ColorDepth::TrueColor => "full colour",
        };
        let glyphs = match self.glyphs.set {
            GlyphSet::Plain => "console glyphs",
            GlyphSet::Rich => "all glyphs",
        };
        add(
            Tag::Plain,
            format!(
                "Screen: {}x{} cells, {colours}, {glyphs}",
                self.area.width, self.area.height
            ),
        );
        add(
            Tag::Plain,
            format!("Theme register loaded: {}", self.palette.theme.label),
        );
        add(Tag::Ok, "Terminal bridge attached (pty).".to_string());
        add(Tag::Ok, "System telemetry started.".to_string());
        add(Tag::Plain, "MUTHUR interface nominal".to_string());
        add(Tag::Plain, "Boot Complete".to_string());
        log
    }

    // ---- time ----------------------------------------------------------------

    /// Takes the newest readings from the core. The start sequence reports
    /// what the first ones found.
    fn measure(&mut self) {
        let first = !self.readings.measured;
        self.readings.record(self.monitor.get_stats());
        if self.readings.measured {
            self.measured_at = Some(Instant::now());
            self.watch_levels();
            if first && self.boot.is_some() {
                let log = self.boot_log();
                if let Some((boot, _)) = &mut self.boot {
                    *boot = Boot::new(log);
                }
            }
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
            self.measure();
        }
        // The assistant panel says whether the AI is there while it is seen.
        let ask_shown = self.focus == Focus::Ask
            || self
                .regions()
                .is_some_and(|regions| regions.right.is_some());
        let checked = self
            .ai_checked_at
            .is_some_and(|at| at.elapsed() < AI_CHECK_EVERY);
        if ask_shown && !checked {
            self.check_ai();
        }
    }

    /// Says so when the processor, the memory or a disk goes into the red.
    fn watch_levels(&mut self) {
        for (index, alert) in self.readings.alerts().into_iter().enumerate() {
            // Said once when it starts, not every second while it lasts.
            if let (Some(text), false) = (&alert, self.alarms[index]) {
                self.notice = Some((format!("ALERT: {text}"), Role::Danger));
            }
            self.alarms[index] = alert.is_some();
        }
    }

    /// Does what is due at `now`: the end of the start sequence, a power
    /// action whose countdown ran out. Returns when to call again, if
    /// something on the screen moves by itself.
    pub fn advance(&mut self, now: Instant) -> Option<Instant> {
        if let Some((_, started)) = &self.boot {
            if now.duration_since(*started) >= boot::LENGTH {
                self.end_boot();
            } else {
                if !self.readings.measured {
                    self.measure();
                }
                return Some(now + boot::FRAME);
            }
        }
        let (action, at) = self.countdown?;
        if now < at {
            // The next whole second of what is left.
            let left = at.duration_since(now);
            let part = Duration::from_nanos(left.subsec_nanos().into());
            return Some(now + part.max(Duration::from_millis(20)));
        }
        self.countdown = None;
        self.keys.mode = Mode::Normal;
        match (self.power)(action) {
            // The machine is going down: the shells end with the interface.
            Ok(()) => self.finished = true,
            Err(error) => self.notice = Some((error, Role::Danger)),
        }
        None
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

    /// The name on a tab: the last part of the folder of its focused shell,
    /// or the title of its page.
    fn tab_name(&self, tab: &Tab) -> String {
        let focus = match tab {
            Tab::Shells { focus, .. } => focus,
            Tab::Web(view) => return format!("WEB {}", view.title()),
        };
        let folder = self
            .panes
            .get(focus)
            .and_then(|pane| pane.folder.as_deref());
        let name = Self::folder_name(folder);
        match name.rsplit('/').next() {
            Some(last) if !last.is_empty() => last.to_string(),
            _ => name,
        }
    }

    /// The disk the file manager's folder is on, and how full it is.
    fn volume(&self) -> Option<(&str, f32, Role)> {
        let folder = self.files.folder();
        self.readings
            .stats
            .disk
            .iter()
            .filter(|disk| {
                let mount = disk.mount_point.trim_end_matches('/');
                !folder.is_empty()
                    && folder
                        .strip_prefix(mount)
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
            .max_by_key(|disk| disk.mount_point.len())
            .map(|disk| {
                let level = level_role(status_level(disk.used_percent, 80.0, 95.0));
                (disk.mount_point.as_str(), disk.used_percent, level)
            })
    }

    /// Draws the whole interface and returns where the cursor belongs, if it
    /// is to be shown.
    pub fn render(&self, buffer: &mut Buffer) -> Option<(u16, u16)> {
        self.render_at(buffer, Instant::now())
    }

    /// The screen as it is at `now`: only the start sequence moves with it.
    pub fn render_at(&self, buffer: &mut Buffer, now: Instant) -> Option<(u16, u16)> {
        let area = *buffer.area();
        if let Some((boot, started)) = &self.boot {
            let elapsed = now.saturating_duration_since(*started);
            boot.draw(buffer, elapsed, &self.palette, self.glyphs.set);
            return None;
        }
        buffer.set_style(area, self.palette.style(Role::Text));
        let Some(regions) = ui::regions(area, self.panels) else {
            ui::draw_too_small(buffer, &self.palette);
            return None;
        };
        let (palette, glyphs) = (&self.palette, self.glyphs);
        let mut cursor = None;

        panels::draw_header(buffer, regions.header, &self.readings, palette, glyphs);
        if let (Some(sidebar), Some(edge)) = (regions.sidebar, regions.sidebar_edge) {
            let with_network = regions.right.is_none();
            panels::draw_sidebar(
                buffer,
                sidebar,
                &self.readings,
                with_network,
                palette,
                glyphs,
            );
            ui::draw_vertical_line(buffer, edge, palette, glyphs);
        }
        let asking = self.focus == Focus::Ask;
        if let (Some(right), Some(edge)) = (regions.right, regions.right_edge) {
            ui::draw_vertical_line(buffer, edge, palette, glyphs);
            let room = panels::draw_right(buffer, right, &self.readings, asking, palette, glyphs);
            let typing = self.ask.draw(buffer, room, asking, palette);
            if asking {
                cursor = typing;
            }
        }
        let names: Vec<String> = self.tabs.iter().map(|tab| self.tab_name(tab)).collect();
        ui::draw_tabs(buffer, regions.tabs, &names, self.active, palette, glyphs);

        let mut folder = String::new();
        let mut scrolled = (0, 0);
        match self.tabs.get(self.active) {
            Some(Tab::Web(view)) => {
                let typing = view.draw(
                    buffer,
                    regions.panes,
                    self.focus == Focus::Tab,
                    palette,
                    glyphs,
                );
                if self.focus == Focus::Tab {
                    cursor = typing;
                }
            }
            Some(Tab::Shells { layout, focus }) => {
                let arrangement = layout.arrange(regions.panes);
                for divider in &arrangement.dividers {
                    ui::draw_vertical_line(buffer, *divider, palette, glyphs);
                }
                for placed in &arrangement.panes {
                    let Some(pane) = self.panes.get(&placed.id) else {
                        continue;
                    };
                    let focused = placed.id == *focus;
                    let name = Self::folder_name(pane.folder.as_deref());
                    if let Some(title) = placed.title {
                        ui::draw_pane_title(buffer, title, &name, focused, palette, glyphs);
                    }
                    pane.screen.draw(placed.body, buffer, palette);
                    if focused {
                        // Nothing is better than a made-up folder.
                        folder = pane.folder.as_ref().map(|_| name).unwrap_or_default();
                        scrolled = pane.screen.scrolled_back();
                        // While a question is open or the view is scrolled,
                        // typing does not go to the shell, so its cursor is
                        // not shown.
                        let typing = matches!(self.keys.mode, Mode::Normal | Mode::Resize);
                        if self.focus == Focus::Tab && typing {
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
            }
            None => {}
        }

        // The panels the screen has no place for cover part of the shells
        // while they are used.
        let (ask_over, files_over) = ui::overlays(regions.panes);
        if asking && regions.right.is_none() {
            let room = panels::draw_ask_frame(buffer, ask_over, palette, glyphs);
            cursor = self.ask.draw(buffer, room, true, palette);
        }
        let filing = self.focus == Focus::Files;
        if let Some(deck) = regions.deck.or(filing.then_some(files_over)) {
            if regions.deck.is_none() {
                buffer.set_style(deck, palette.style(Role::Text));
                for y in deck.top()..deck.bottom() {
                    buffer.set_string(
                        deck.x,
                        y,
                        " ".repeat(usize::from(deck.width)),
                        palette.style(Role::Text),
                    );
                }
            }
            self.files
                .draw(buffer, deck, filing, self.volume(), palette, glyphs);
        }

        let panel = match (self.focus, self.tabs.get(self.active)) {
            (Focus::Ask, _) => Some((
                "MUTHUR AI",
                "Enter ask   PgUp PgDn read back   Esc back to the shell",
            )),
            (Focus::Files, _) => Some((
                "FILES",
                "Arrows move   Enter open   Backspace up   H hidden   Esc back to the shell",
            )),
            (Focus::Tab, Some(Tab::Web(_))) => {
                Some(("WEB", "PgUp PgDn Arrows read   W after Ctrl+Space closes"))
            }
            (Focus::Tab, _) => None,
        };
        let theme_number = THEMES
            .iter()
            .position(|theme| theme.id == palette.theme.id)
            .map_or(0, |index| index + 1);
        let seconds = self.countdown.map_or(0, |(_, at)| {
            at.saturating_duration_since(Instant::now())
                .as_secs_f32()
                .ceil() as u64
        });
        let folder = fit(&folder, usize::from(area.width / 2), glyphs.more);
        let footer = Footer {
            mode: self.keys.mode,
            notice: self
                .notice
                .as_ref()
                .map(|(text, role)| (text.as_str(), *role)),
            folder: &folder,
            scrolled,
            panel,
            seconds,
            theme: (palette.theme.label, theme_number, THEMES.len()),
        };
        ui::draw_footer(
            buffer,
            regions.footer,
            regions.panes,
            &footer,
            palette,
            glyphs,
        );
        match self.keys.mode {
            Mode::Normal | Mode::Resize => cursor,
            _ => None,
        }
    }
}

impl Drop for App {
    /// Shells do not outlive the interface, and neither does work beside it.
    fn drop(&mut self) {
        for pane in self.panes.values() {
            let _ = self.shells.close_session(&pane.session);
        }
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}
