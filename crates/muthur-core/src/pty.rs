//! Shell sessions. Each session owns a PTY, a reader thread and an emitter
//! thread; everything the interface needs to know arrives as a [`PtyEvent`].

use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender};
use std::sync::{Arc, Mutex as StdMutex};
use uuid::Uuid;

/// Largest piece of output sent to the interface in one event.
const MAX_BATCH: usize = 64 * 1024;
/// Chunks the reader may queue before it blocks, which slows the program down
/// instead of growing memory.
const QUEUED_CHUNKS: usize = 64;

#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct SessionId(String);

impl SessionId {
    pub fn new() -> Self {
        SessionId(Uuid::new_v4().to_string())
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for SessionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<String> for SessionId {
    fn from(s: String) -> Self {
        SessionId(s)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PtyEvent {
    Output(String),
    /// The shell changed directory.
    Cwd(String),
    /// The shell exited with this code. Always the last event of a session.
    Closed(u32),
}

type SharedWriter = Arc<StdMutex<Box<dyn Write + Send>>>;

struct Session {
    master: Box<dyn MasterPty + Send>,
    writer: SharedWriter,
    killer: Box<dyn ChildKiller + Send + Sync>,
    shell_pid: Option<u32>,
    /// Dropped or used once: releases the output held back since the spawn.
    start: Option<Sender<()>>,
}

/// An environment variable and its value, or `None` when it was not set.
pub type OriginalEnv = Vec<(String, Option<OsString>)>;

#[derive(Default)]
pub struct PtyManager {
    sessions: HashMap<SessionId, Session>,
    original_env: OriginalEnv,
}

impl PtyManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// For an interface that changed its own environment before it started:
    /// shells get these original values back.
    pub fn with_original_env(original_env: OriginalEnv) -> Self {
        Self {
            original_env,
            ..Self::default()
        }
    }

    /// Starts the user's shell in `cwd`, or where MUTHUR was started when that
    /// folder does not exist. Output is held until [`Self::attach`].
    pub fn create_session<F>(
        &mut self,
        cwd: Option<PathBuf>,
        on_event: F,
    ) -> anyhow::Result<SessionId>
    where
        F: Fn(&SessionId, PtyEvent) + Send + 'static,
    {
        let mut cmd = CommandBuilder::new(user_shell());
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "MUTHUR");
        for (name, value) in crate::appimage::env_changes() {
            match value {
                Some(value) => cmd.env(name, value),
                None => cmd.env_remove(name),
            }
        }
        for (name, original) in &self.original_env {
            match original {
                Some(value) => cmd.env(name, value),
                None => cmd.env_remove(name),
            }
        }
        if let Some(dir) = cwd.filter(|dir| dir.is_dir()).or_else(starting_dir) {
            cmd.cwd(dir);
        }
        self.spawn(cmd, on_event)
    }

    fn spawn<F>(&mut self, cmd: CommandBuilder, on_event: F) -> anyhow::Result<SessionId>
    where
        F: Fn(&SessionId, PtyEvent) + Send + 'static,
    {
        let pair = native_pty_system().openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })?;
        let mut child = pair.slave.spawn_command(cmd)?;
        drop(pair.slave);

        let session_id = SessionId::new();
        let shell_pid = child.process_id();
        let killer = child.clone_killer();
        let writer: SharedWriter = Arc::new(StdMutex::new(pair.master.take_writer()?));
        let mut reader = pair.master.try_clone_reader()?;
        let (start, started) = channel::<()>();
        let (chunks, queue) = sync_channel::<Vec<u8>>(QUEUED_CHUNKS);

        std::thread::spawn(move || {
            let mut buffer = vec![0u8; 16 * 1024];
            // Reading Err is how Linux reports that the last program using the
            // PTY is gone, so it ends the session just like Ok(0).
            while let Ok(n) = reader.read(&mut buffer) {
                if n == 0 || chunks.send(buffer[..n].to_vec()).is_err() {
                    break;
                }
            }
        });

        let id = session_id.clone();
        std::thread::spawn(move || {
            // The interface subscribes only after it knows the session id.
            // Emitting before that would lose the first prompt.
            if started.recv().is_ok() {
                forward_output(&queue, shell_pid, |event| on_event(&id, event));
            }
            drop(queue);
            let code = child.wait().map(|status| status.exit_code()).unwrap_or(1);
            on_event(&id, PtyEvent::Closed(code));
        });

        self.sessions.insert(
            session_id.clone(),
            Session {
                master: pair.master,
                writer,
                killer,
                shell_pid,
                start: Some(start),
            },
        );
        Ok(session_id)
    }

    /// Releases the session's output. Call once the listeners are in place.
    pub fn attach(&mut self, session_id: &SessionId) -> anyhow::Result<()> {
        let session = self.session_mut(session_id)?;
        if let Some(start) = session.start.take() {
            let _ = start.send(());
        }
        Ok(())
    }

    pub fn get_writer(&self, session_id: &SessionId) -> Option<SharedWriter> {
        self.sessions.get(session_id).map(|s| s.writer.clone())
    }

    /// True while the shell itself is waiting for input, i.e. no program
    /// (editor, pager, build) is running in the foreground.
    pub fn is_at_prompt(&self, session_id: &SessionId) -> bool {
        self.sessions.get(session_id).is_some_and(|session| {
            session.shell_pid.is_some()
                && session.master.process_group_leader() == session.shell_pid.map(|pid| pid as i32)
        })
    }

    pub fn resize(&mut self, session_id: &SessionId, cols: u16, rows: u16) -> anyhow::Result<()> {
        self.session_mut(session_id)?.master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
    }

    pub fn close_session(&mut self, session_id: &SessionId) -> anyhow::Result<()> {
        let mut session = self
            .sessions
            .remove(session_id)
            .ok_or_else(|| anyhow::anyhow!("Session not found"))?;
        let _ = session.killer.kill();
        Ok(())
    }

    /// Drops a session whose shell already exited, without signalling its
    /// process id, which the system may have reused.
    pub fn forget_session(&mut self, session_id: &SessionId) {
        self.sessions.remove(session_id);
    }

    fn session_mut(&mut self, session_id: &SessionId) -> anyhow::Result<&mut Session> {
        self.sessions
            .get_mut(session_id)
            .ok_or_else(|| anyhow::anyhow!("Session not found"))
    }
}

/// Types `data` into a session. The manager is not locked while writing, so a
/// program that reads slowly cannot hold up the other sessions.
pub fn write(
    manager: &StdMutex<PtyManager>,
    session_id: &SessionId,
    data: &str,
) -> Result<(), String> {
    let writer = manager
        .lock()
        .map_err(|e| e.to_string())?
        .get_writer(session_id)
        .ok_or_else(|| "Session not found".to_string())?;
    let mut writer = writer.lock().map_err(|e| e.to_string())?;
    writer
        .write_all(data.as_bytes())
        .and_then(|()| writer.flush())
        .map_err(|e| e.to_string())
}

/// Moves the shell to `path`. Returns false, and types nothing, while a
/// program is running in that terminal.
pub fn change_directory(
    manager: &StdMutex<PtyManager>,
    session_id: &SessionId,
    path: &str,
) -> Result<bool, String> {
    let at_prompt = manager
        .lock()
        .map_err(|e| e.to_string())?
        .is_at_prompt(session_id);
    if !at_prompt {
        return Ok(false);
    }
    let line = cd_command(path).ok_or_else(|| "Unsupported folder name".to_string())?;
    write(manager, session_id, &line)?;
    Ok(true)
}

/// Sends queued output as text until the reader stops, merging whatever has
/// piled up so a flood of output costs few events. Single keystrokes are not
/// delayed: an empty queue is sent at once.
fn forward_output(queue: &Receiver<Vec<u8>>, shell_pid: Option<u32>, emit: impl Fn(PtyEvent)) {
    let mut pending: Vec<u8> = Vec::with_capacity(MAX_BATCH);
    let mut last_cwd = None;

    while let Ok(chunk) = queue.recv() {
        pending.extend_from_slice(&chunk);
        while pending.len() < MAX_BATCH {
            match queue.try_recv() {
                Ok(more) => pending.extend_from_slice(&more),
                Err(_) => break,
            }
        }

        let text = take_complete_utf8(&mut pending);
        if !text.is_empty() {
            emit(PtyEvent::Output(text));
        }

        // The prompt that follows a `cd` always produces output, so checking
        // here follows every shell without touching its configuration.
        let cwd = shell_pid.and_then(process_cwd);
        if cwd.is_some() && cwd != last_cwd {
            last_cwd.clone_from(&cwd);
            emit(PtyEvent::Cwd(cwd.unwrap_or_default()));
        }
    }

    if !pending.is_empty() {
        emit(PtyEvent::Output(
            String::from_utf8_lossy(&pending).into_owned(),
        ));
    }
}

/// Takes the decodable text out of `pending` and leaves a character that is
/// still missing bytes at the end for the next read. Bytes that can never be
/// valid become U+FFFD, as in any terminal.
fn take_complete_utf8(pending: &mut Vec<u8>) -> String {
    let mut keep = 0;
    // A UTF-8 character is at most 4 bytes, so only the last 3 can be a prefix.
    for back in 1..=pending.len().min(3) {
        let byte = pending[pending.len() - back];
        let needed = match byte {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            0x80..=0xBF => continue,
            _ => break,
        };
        if needed > back {
            keep = back;
        }
        break;
    }
    let rest = pending.split_off(pending.len() - keep);
    let text = String::from_utf8_lossy(pending).into_owned();
    *pending = rest;
    text
}

#[cfg(target_os = "linux")]
fn process_cwd(pid: u32) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/cwd"))
        .ok()
        .and_then(|path| path.to_str().map(str::to_string))
}

#[cfg(not(target_os = "linux"))]
fn process_cwd(_pid: u32) -> Option<String> {
    None
}

/// The folder MUTHUR was started from; `None` (home) when a login manager or
/// service started it in `/`.
pub fn starting_dir() -> Option<PathBuf> {
    crate::appimage::launch_dir().filter(|dir| dir != Path::new("/"))
}

fn user_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .into_iter()
        .chain(["/bin/bash".to_string(), "/bin/sh".to_string()])
        .find(|shell| Path::new(shell).is_file())
        .unwrap_or_else(|| "/bin/sh".to_string())
}

/// The line that moves a shell to `path`, or `None` when the name contains a
/// control character that would be typed as a key.
pub fn cd_command(path: &str) -> Option<String> {
    if path.is_empty() || path.chars().any(char::is_control) {
        return None;
    }
    // Ctrl+U first, so a half-typed command is not glued to the cd.
    Some(format!("\x15cd -- {}\r", shell_quote(path)))
}

pub fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', r"'\''"))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn sh(script: &str) -> CommandBuilder {
        let mut cmd = CommandBuilder::new("/bin/sh");
        if !script.is_empty() {
            cmd.args(["-c", script]);
        }
        cmd.cwd("/");
        cmd.env("PS1", "$ ");
        cmd
    }

    fn start(cmd: CommandBuilder) -> (PtyManager, SessionId, Receiver<PtyEvent>) {
        let (tx, rx) = channel();
        let mut manager = PtyManager::new();
        let id = manager
            .spawn(cmd, move |_, event| {
                let _ = tx.send(event);
            })
            .expect("spawn shell");
        (manager, id, rx)
    }

    /// Collects events until `done` accepts them or five seconds pass.
    fn wait_for(rx: &Receiver<PtyEvent>, done: impl Fn(&[PtyEvent]) -> bool) -> Vec<PtyEvent> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut events = Vec::new();
        while !done(&events) {
            let left = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left) {
                Ok(event) => events.push(event),
                Err(_) => panic!("timed out, got {events:?}"),
            }
        }
        events
    }

    fn closed(events: &[PtyEvent]) -> bool {
        matches!(events.last(), Some(PtyEvent::Closed(_)))
    }

    fn output(events: &[PtyEvent]) -> String {
        events
            .iter()
            .filter_map(|event| match event {
                PtyEvent::Output(text) => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn characters_split_between_reads_are_kept_whole() {
        let text = "ascii, │ box, ž, 日本, 🚀";
        let bytes = text.as_bytes();
        for split in 0..=bytes.len() {
            let mut pending = bytes[..split].to_vec();
            let mut joined = take_complete_utf8(&mut pending);
            pending.extend_from_slice(&bytes[split..]);
            joined.push_str(&take_complete_utf8(&mut pending));
            assert_eq!(joined, text, "split at byte {split}");
            assert!(pending.is_empty());
        }
    }

    #[test]
    fn invalid_bytes_do_not_get_stuck() {
        let mut pending = b"ok \xff\xfe end\x80".to_vec();
        assert_eq!(
            take_complete_utf8(&mut pending),
            "ok \u{fffd}\u{fffd} end\u{fffd}"
        );
        assert!(pending.is_empty());
    }

    #[test]
    fn output_waits_until_the_interface_is_attached() {
        let (mut manager, id, rx) = start(sh("printf first-prompt"));
        assert!(
            rx.recv_timeout(Duration::from_millis(300)).is_err(),
            "output was sent before anyone could listen"
        );
        manager.attach(&id).unwrap();
        assert_eq!(output(&wait_for(&rx, closed)), "first-prompt");
    }

    #[test]
    fn exit_code_is_reported_and_the_shell_is_reaped() {
        let (mut manager, id, rx) = start(sh("echo $$; exit 7"));
        manager.attach(&id).unwrap();
        let events = wait_for(&rx, closed);
        assert_eq!(events.last(), Some(&PtyEvent::Closed(7)));
        let pid = output(&events).trim().to_string();
        assert!(
            !Path::new(&format!("/proc/{pid}")).exists(),
            "shell {pid} was left behind as a zombie"
        );
    }

    #[test]
    fn closing_a_session_ends_its_shell() {
        let (mut manager, id, rx) = start(sh(""));
        manager.close_session(&id).unwrap();
        wait_for(&rx, closed);
        assert!(manager.get_writer(&id).is_none());
    }

    #[test]
    fn directory_changes_are_followed_without_shell_setup() {
        let (mut manager, id, rx) = start(sh(""));
        manager.attach(&id).unwrap();
        wait_for(&rx, |e| e.contains(&PtyEvent::Cwd("/".into())));
        let line = cd_command("/usr").unwrap();
        let writer = manager.get_writer(&id).unwrap();
        writer.lock().unwrap().write_all(line.as_bytes()).unwrap();
        wait_for(&rx, |e| e.contains(&PtyEvent::Cwd("/usr".into())));
    }

    #[test]
    fn shells_get_the_original_environment_back() {
        std::env::set_var("MUTHUR_TEST_CHANGED", "ours");
        std::env::set_var("MUTHUR_TEST_ADDED", "ours");
        let mut manager = PtyManager::with_original_env(vec![
            ("MUTHUR_TEST_CHANGED".into(), Some("theirs".into())),
            ("MUTHUR_TEST_ADDED".into(), None),
        ]);
        let (tx, rx) = channel();
        let id = manager
            .create_session(None, move |_, event| {
                let _ = tx.send(event);
            })
            .unwrap();
        manager.attach(&id).unwrap();
        let manager = StdMutex::new(manager);
        let line = "echo \"<$MUTHUR_TEST_CHANGED|${MUTHUR_TEST_ADDED-unset}>\"\r";
        write(&manager, &id, line).unwrap();
        wait_for(&rx, |e| output(e).contains("<theirs|unset>"));
        manager.lock().unwrap().close_session(&id).unwrap();
    }

    #[test]
    fn a_running_program_is_not_a_prompt() {
        let mut cmd = CommandBuilder::new("/bin/sh");
        cmd.arg("-i");
        cmd.cwd("/");
        cmd.env("PS1", "$ ");
        let (mut manager, id, rx) = start(cmd);
        manager.attach(&id).unwrap();
        wait_for(&rx, |e| output(e).contains("$ "));
        assert!(manager.is_at_prompt(&id));

        let writer = manager.get_writer(&id).unwrap();
        writer.lock().unwrap().write_all(b"sleep 30\r").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while manager.is_at_prompt(&id) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!manager.is_at_prompt(&id), "sleep is in the foreground");
        manager.close_session(&id).unwrap();
    }

    #[test]
    fn cd_quotes_the_path_and_refuses_control_characters() {
        assert_eq!(
            cd_command("/tmp/it's here; rm -rf x").as_deref(),
            Some("\x15cd -- '/tmp/it'\\''s here; rm -rf x'\r")
        );
        assert_eq!(cd_command("/tmp/a\nrm -rf ~"), None);
        assert_eq!(cd_command(""), None);
    }
}
