use crate::browser::truncate_on_char_boundary;
use crate::offline_pack::offline_pack_dir;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Debug, Serialize)]
struct OllamaRequest {
    model: String,
    prompt: String,
    stream: bool,
}

#[derive(Debug, Deserialize)]
struct OllamaResponse {
    response: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OfflineWikiHit {
    pub title: String,
    pub source: String,
    pub snippet: String,
    pub score: usize,
}

#[derive(Debug, Deserialize)]
struct Config {
    ai: Option<AiConfig>,
}

#[derive(Debug, Deserialize)]
struct AiConfig {
    model: Option<String>,
    base_url: Option<String>,
}

fn query_terms(query: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    query
        .split(|ch: char| !ch.is_alphanumeric())
        .map(|term| term.trim().to_lowercase())
        .filter(|term| term.len() >= 3)
        .filter(|term| seen.insert(term.clone()))
        .take(14)
        .collect()
}

fn text_score(title: &str, content: &str, terms: &[String]) -> usize {
    if terms.is_empty() {
        return 0;
    }

    let title = title.to_lowercase();
    let content = content.to_lowercase();
    terms
        .iter()
        .map(|term| {
            let title_hits = title.matches(term).count() * 6;
            let body_hits = content.matches(term).count();
            title_hits + body_hits
        })
        .sum()
}

fn safe_slice(value: &str, start: usize, end: usize) -> String {
    let mut safe_start = start.min(value.len());
    let mut safe_end = end.min(value.len());
    while safe_start > 0 && !value.is_char_boundary(safe_start) {
        safe_start -= 1;
    }
    while safe_end > safe_start && !value.is_char_boundary(safe_end) {
        safe_end -= 1;
    }
    value[safe_start..safe_end].trim().replace('\n', " ")
}

/// Field notes are short: half a first-aid instruction is worse than none.
const WHOLE_NOTE: usize = 1200;
const SNIPPET: usize = 760;

fn make_snippet(content: &str, terms: &[String]) -> String {
    if content.len() <= WHOLE_NOTE {
        return content.trim().to_string();
    }
    let lower = content.to_lowercase();
    let first_hit = terms.iter().filter_map(|term| lower.find(term)).min();
    let start = first_hit.unwrap_or(0).saturating_sub(180);
    let end = (start + SNIPPET).min(content.len());
    format!("{}...", safe_slice(content, start, end))
}

fn infer_title(path: &Path, content: &str) -> String {
    content
        .lines()
        .map(|line| line.trim().trim_start_matches('#').trim())
        .find(|line| line.len() >= 4 && line.len() <= 90)
        .map(|line| line.to_string())
        .or_else(|| {
            path.file_stem()
                .and_then(|name| name.to_str())
                .map(|name| name.to_string())
        })
        .unwrap_or_else(|| "offline note".to_string())
}

fn collect_searchable_files(root: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    if depth > 5 || files.len() >= 240 {
        return;
    }

    let Ok(entries) = fs::read_dir(root) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_searchable_files(&path, depth + 1, files);
            continue;
        }

        let searchable = path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(|extension| {
                matches!(
                    extension.to_lowercase().as_str(),
                    "md" | "txt" | "jsonl" | "json"
                )
            })
            .unwrap_or(false);

        if searchable
            && fs::metadata(&path)
                .map(|metadata| metadata.len() <= 4_000_000)
                .unwrap_or(false)
        {
            files.push(path);
        }
    }
}

fn push_hit(
    hits: &mut Vec<OfflineWikiHit>,
    title: String,
    source: String,
    content: &str,
    terms: &[String],
) {
    let score = text_score(&title, content, terms);
    if score == 0 {
        return;
    }

    hits.push(OfflineWikiHit {
        title,
        source,
        snippet: make_snippet(content, terms),
        score,
    });
}

fn search_json_lines(path: &Path, raw: &str, terms: &[String], hits: &mut Vec<OfflineWikiHit>) {
    for line in raw.lines().take(4000) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let title = value
            .get("title")
            .or_else(|| value.get("name"))
            .and_then(|field| field.as_str())
            .unwrap_or("offline wiki entry")
            .to_string();
        let text = value
            .get("text")
            .or_else(|| value.get("extract"))
            .or_else(|| value.get("content"))
            .and_then(|field| field.as_str())
            .unwrap_or("");
        let source = value
            .get("source")
            .or_else(|| value.get("url"))
            .and_then(|field| field.as_str())
            .map(|field| field.to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());

        push_hit(hits, title, source, text, terms);
    }
}

fn search_plain_file(path: &Path, terms: &[String], hits: &mut Vec<OfflineWikiHit>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };

    if path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.eq_ignore_ascii_case("jsonl"))
        .unwrap_or(false)
    {
        search_json_lines(path, &raw, terms, hits);
        return;
    }

    let title = infer_title(path, &raw);
    push_hit(hits, title, path.to_string_lossy().to_string(), &raw, terms);
}

fn collect_zim_files(root: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    if depth > 4 || files.len() >= 6 {
        return;
    }

    let Ok(entries) = fs::read_dir(root) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_zim_files(&path, depth + 1, files);
            continue;
        }

        if path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(|extension| extension.eq_ignore_ascii_case("zim"))
            .unwrap_or(false)
        {
            files.push(path);
        }
    }
}

fn search_zim_with_kiwix(
    wiki_dir: &Path,
    query: &str,
    terms: &[String],
    hits: &mut Vec<OfflineWikiHit>,
) {
    let mut zim_files = Vec::new();
    collect_zim_files(wiki_dir, 0, &mut zim_files);

    for zim in zim_files {
        let Ok(output) = crate::appimage::system_command("kiwix-search")
            .arg(&zim)
            .arg(query)
            .output()
        else {
            return;
        };

        if !output.status.success() {
            continue;
        }

        let raw = String::from_utf8_lossy(&output.stdout);
        for line in raw.lines().filter(|line| !line.trim().is_empty()).take(8) {
            let title = line
                .split_once('\t')
                .map(|(_, title)| title)
                .unwrap_or(line)
                .trim()
                .to_string();
            push_hit(hits, title, zim.to_string_lossy().to_string(), line, terms);
        }
    }
}

/// Folders that may hold content packs, in priority order. Same order as
/// `packRoots` in src/core/paths.ts and the list in docs/PACKAGE_FORMAT.md, so
/// the desktop and the `muthur` CLI read the same packs.
pub fn content_pack_roots(get_env: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let non_empty = |key: &str| get_env(key).filter(|value| !value.is_empty());
    let mut roots = Vec::new();
    if let Some(dir) = non_empty("MUTHUR_PACKS_DIR") {
        roots.push(PathBuf::from(dir));
    }
    let data_home = non_empty("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| non_empty("HOME").map(|home| PathBuf::from(home).join(".local").join("share")));
    if let Some(data_home) = data_home {
        roots.push(data_home.join("muthur").join("packs"));
    }
    roots.push(PathBuf::from("/usr/local/share/muthur/packs"));
    roots.push(PathBuf::from("/usr/share/muthur/packs"));
    // An AppImage carries its packs in the folder it is mounted at.
    if let Some(mount) = non_empty("APPDIR") {
        roots.push(PathBuf::from(mount).join("usr/share/muthur/packs"));
    }
    roots
}

/// The `wiki` folder of every installed pack (manifests and other pack files
/// are not wiki content).
fn pack_wiki_dirs(pack_roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for root in pack_roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        let mut packs: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path().join("wiki"))
            .collect();
        packs.sort();
        dirs.extend(packs.into_iter().filter(|wiki| wiki.is_dir()));
    }
    dirs
}

pub fn search_offline_wiki(query: &str, limit: usize) -> Vec<OfflineWikiHit> {
    let pack_dir = offline_pack_dir();
    let mut roots = vec![
        pack_dir.join("wiki"),
        pack_dir.join("docs"),
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("docs"),
    ];
    roots.extend(pack_wiki_dirs(&content_pack_roots(|key| {
        std::env::var(key).ok()
    })));
    search_offline_wiki_in(&roots, query, limit)
}

fn search_offline_wiki_in(roots: &[PathBuf], query: &str, limit: usize) -> Vec<OfflineWikiHit> {
    let mut terms = query_terms(query);
    if terms.is_empty() {
        terms = vec![
            "survival".to_string(),
            "water".to_string(),
            "medical".to_string(),
            "power".to_string(),
            "radio".to_string(),
        ];
    }

    let mut hits = Vec::new();
    for root in roots {
        if !root.exists() {
            continue;
        }

        let mut files = Vec::new();
        collect_searchable_files(root, 0, &mut files);
        for file in files {
            search_plain_file(&file, &terms, &mut hits);
        }

        search_zim_with_kiwix(root, query, &terms, &mut hits);
    }

    hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
    hits.truncate(limit.max(1));
    hits
}

/// The best archive entries as context for a question to the AI.
pub fn build_offline_wiki_context(query: &str, limit: usize) -> Option<String> {
    let hits = search_offline_wiki(query, limit);
    if hits.is_empty() {
        return None;
    }

    let mut context = String::from("OFFLINE ARCHIVE CONTEXT\n");
    for hit in hits {
        context.push_str(&format!(
            "\nSOURCE: {}\nTITLE: {}\nEXTRACT: {}\n",
            hit.source, hit.title, hit.snippet
        ));
    }

    if context.len() > 7000 {
        truncate_on_char_boundary(&mut context, 7000);
        context.push_str("\n[offline context truncated]");
    }

    Some(context)
}

/// `Client::new()` ends the whole app on a system without a certificate list.
/// The local AI is reached over plain http and needs none, so go on without;
/// only an https address in the configuration will then report an error.
fn http_client() -> Client {
    Client::builder().build().unwrap_or_else(|error| {
        eprintln!("No certificates for secure connections: {error}");
        Client::builder()
            .tls_certs_only(std::iter::empty())
            .build()
            .expect("a client without certificates needs nothing from the system")
    })
}

pub struct OllamaClient {
    base_url: String,
    client: Client,
    model: String,
}

impl OllamaClient {
    pub fn new(base_url: &str) -> Self {
        let model = Self::get_model_from_config();
        let base = Self::get_base_url_from_config(base_url);

        OllamaClient {
            base_url: base,
            client: http_client(),
            model,
        }
    }

    fn get_model_from_config() -> String {
        // 1. Check environment variable
        if let Ok(model) = std::env::var("MUTHUR_AI_MODEL") {
            return model;
        }

        // 2. Check config file
        if let Some(config_path) = Self::get_config_path() {
            if let Ok(content) = fs::read_to_string(&config_path) {
                if let Ok(config) = toml::from_str::<Config>(&content) {
                    if let Some(ai) = config.ai {
                        if let Some(model) = ai.model {
                            return model;
                        }
                    }
                }
            }
        }

        // 3. Default
        "llama3.2".to_string()
    }

    fn get_base_url_from_config(default: &str) -> String {
        // Check config file for base_url
        if let Some(config_path) = Self::get_config_path() {
            if let Ok(content) = fs::read_to_string(&config_path) {
                if let Ok(config) = toml::from_str::<Config>(&content) {
                    if let Some(ai) = config.ai {
                        if let Some(url) = ai.base_url {
                            return url;
                        }
                    }
                }
            }
        }

        default.to_string()
    }

    fn get_config_path() -> Option<PathBuf> {
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .ok()?;
        let path = PathBuf::from(&home)
            .join(".config")
            .join("muthur")
            .join("config.toml");

        if path.exists() {
            return Some(path);
        }

        // Windows fallback: %APPDATA%\muthur\config.toml
        if let Ok(appdata) = std::env::var("APPDATA") {
            let win_path = PathBuf::from(appdata).join("muthur").join("config.toml");
            if win_path.exists() {
                return Some(win_path);
            }
        }

        None
    }

    pub async fn suggest_command(
        &self,
        context: &str,
        error: Option<&str>,
    ) -> anyhow::Result<String> {
        let prompt = if let Some(err) = error {
            format!(
                "You are a Linux command-line assistant. The user encountered this error:\n\
                 {}\n\n\
                 Context: {}\n\n\
                 Provide ONLY the exact command to fix this, nothing else. No explanations.",
                err, context
            )
        } else {
            format!(
                "You are a Linux command-line assistant. Based on this context:\n\
                 {}\n\n\
                 Provide ONLY the exact command to execute, nothing else. No explanations.",
                context
            )
        };

        self.generate(&prompt).await
    }

    pub async fn chat(
        &self,
        message: &str,
        offline_context: Option<&str>,
    ) -> anyhow::Result<String> {
        let prompt = Self::chat_prompt(message, offline_context);
        self.generate(&prompt).await
    }

    pub async fn chat_with_cancel<F>(
        &self,
        message: &str,
        offline_context: Option<&str>,
        cancel: F,
    ) -> anyhow::Result<String>
    where
        F: Future<Output = ()>,
    {
        let prompt = Self::chat_prompt(message, offline_context);
        self.generate_with_cancel(&prompt, cancel).await
    }

    fn chat_prompt(message: &str, offline_context: Option<&str>) -> String {
        let archive_instruction = if offline_context.is_some() {
            "Use the OFFLINE ARCHIVE CONTEXT when it is relevant. Mention the local source title briefly when useful. Do not invent details beyond the archive."
        } else {
            "No offline archive hit was available for this query. Answer from the local model's general knowledge and say when a proper offline source should be installed."
        };

        format!(
            "You are MUTHUR, a helpful AI assistant embedded in a futuristic terminal interface. \
             You are a survival-ready offline knowledge system for a harsh, low-connectivity environment. \
             You are friendly, knowledgeable, and efficient - like a skilled copilot and field archivist. \
             You help with coding, system administration, local research, emergency planning, repairs, maps, and general questions. \
             Keep responses concise and practical (under 150 words). \
             You never use emojis. Use plain text formatting. \
             If you don't know something, say so directly. \
             You have a subtle cyberpunk/sci-fi personality - cool, calm, slightly witty. \
             {}\n\n\
             {}\n\n\
             User: {}",
             archive_instruction,
             offline_context.unwrap_or("OFFLINE ARCHIVE CONTEXT: none"),
             message
        )
    }

    pub fn model_name(&self) -> &str {
        &self.model
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub async fn is_available(&self) -> bool {
        self.client
            .get(&self.base_url)
            .timeout(std::time::Duration::from_secs(2))
            .send()
            .await
            .map(|response| response.status().is_success() || response.status().is_redirection())
            .unwrap_or(false)
    }

    async fn generate(&self, prompt: &str) -> anyhow::Result<String> {
        let request = OllamaRequest {
            model: self.model.clone(),
            prompt: prompt.to_string(),
            stream: false,
        };

        let response = self
            .client
            .post(format!("{}/api/generate", self.base_url))
            .json(&request)
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!("Ollama API error: {}", response.status()));
        }

        let ollama_response: OllamaResponse = response.json().await?;
        Ok(ollama_response.response.trim().to_string())
    }

    async fn generate_with_cancel<F>(&self, prompt: &str, cancel: F) -> anyhow::Result<String>
    where
        F: Future<Output = ()>,
    {
        tokio::pin!(cancel);
        tokio::select! {
            response = self.generate(prompt) => response,
            _ = &mut cancel => Err(anyhow::anyhow!("AI request cancelled")),
        }
    }
}

/// The assistant panel's backend: questions with the offline archive as
/// context, each of which can be stopped by its request id.
pub struct Assistant {
    client: OllamaClient,
    cancelled: Mutex<HashSet<String>>,
}

impl Assistant {
    pub fn new(base_url: &str) -> Self {
        Assistant {
            client: OllamaClient::new(base_url),
            cancelled: Mutex::new(HashSet::new()),
        }
    }

    pub async fn suggest_command(
        &self,
        context: &str,
        error: Option<&str>,
    ) -> Result<String, String> {
        self.client
            .suggest_command(context, error)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn chat(&self, message: &str, request_id: Option<&str>) -> Result<String, String> {
        let archive = build_offline_wiki_context(message, 5);
        let response = match request_id.filter(|id| !id.trim().is_empty()) {
            Some(id) => {
                self.forget_request(id);
                let cancelled = self.wait_for_cancel(id);
                let response = self
                    .client
                    .chat_with_cancel(message, archive.as_deref(), cancelled)
                    .await;
                self.forget_request(id);
                response
            }
            None => self.client.chat(message, archive.as_deref()).await,
        };
        response.map_err(|e| e.to_string())
    }

    pub fn cancel(&self, request_id: &str) -> Result<(), String> {
        let request_id = request_id.trim();
        if request_id.is_empty() {
            return Err("AI request id is required".to_string());
        }
        self.cancelled
            .lock()
            .map_err(|_| "AI cancellation registry is unavailable".to_string())?
            .insert(request_id.to_string());
        Ok(())
    }

    pub async fn status(&self) -> Value {
        serde_json::json!({
            "model": self.client.model_name(),
            "baseUrl": self.client.base_url(),
            "online": self.client.is_available().await,
            "offlineArchive": build_offline_wiki_context("survival power radio water", 1).is_some()
        })
    }

    fn is_cancelled(&self, request_id: &str) -> bool {
        self.cancelled
            .lock()
            .map(|requests| requests.contains(request_id))
            .unwrap_or(true)
    }

    fn forget_request(&self, request_id: &str) {
        if let Ok(mut requests) = self.cancelled.lock() {
            requests.remove(request_id);
        }
    }

    async fn wait_for_cancel(&self, request_id: &str) {
        while !self.is_cancelled(request_id) {
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        content_pack_roots, make_snippet, pack_wiki_dirs, search_offline_wiki_in,
        truncate_on_char_boundary, SNIPPET, WHOLE_NOTE,
    };
    use std::path::PathBuf;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.to_string())
        }
    }

    // The certificate list is read from the environment, which all tests
    // share, so this one runs itself again in a process of its own.
    #[test]
    fn muthur_starts_without_a_certificate_list() {
        if std::env::var("SSL_CERT_DIR").as_deref() == Ok("/nonexistent") {
            assert!(
                reqwest::Client::builder().build().is_err(),
                "certificates were found, so this proves nothing"
            );
            super::OllamaClient::new("http://localhost:11434");
            return;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ai::tests::muthur_starts_without_a_certificate_list",
            ])
            .env("SSL_CERT_FILE", "/dev/null")
            .env("SSL_CERT_DIR", "/nonexistent")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
    }

    // The server accepts the question and never answers.
    #[tokio::test]
    async fn a_question_can_be_stopped() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let assistant = super::Assistant {
            client: super::OllamaClient {
                base_url: format!("http://{}", server.local_addr().unwrap()),
                client: super::http_client(),
                model: "test".into(),
            },
            cancelled: Default::default(),
        };
        assert!(assistant.cancel(" ").is_err());
        let stop_later = async {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            assistant.cancel("other").unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            assistant.cancel("one").unwrap();
        };
        let both = async { tokio::join!(assistant.chat("hello", Some("one")), stop_later) };
        let (answer, ()) = tokio::time::timeout(std::time::Duration::from_secs(10), both)
            .await
            .expect("the question went on after it was cancelled");
        assert_eq!(answer, Err("AI request cancelled".to_string()));
        assert!(!assistant.is_cancelled("one"), "the id can be used again");
    }

    #[test]
    fn pack_roots_follow_the_documented_order() {
        let roots = content_pack_roots(env(&[
            ("MUTHUR_PACKS_DIR", "/opt/packs"),
            ("XDG_DATA_HOME", "/data"),
            ("HOME", "/home/u"),
            ("APPDIR", "/tmp/.mount_muthur"),
        ]));
        let expected: Vec<PathBuf> = [
            "/opt/packs",
            "/data/muthur/packs",
            "/usr/local/share/muthur/packs",
            "/usr/share/muthur/packs",
            "/tmp/.mount_muthur/usr/share/muthur/packs",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        assert_eq!(roots, expected);
    }

    #[test]
    fn pack_roots_fall_back_to_home_and_ignore_empty_values() {
        let roots = content_pack_roots(env(&[
            ("MUTHUR_PACKS_DIR", ""),
            ("XDG_DATA_HOME", ""),
            ("HOME", "/home/u"),
        ]));
        assert_eq!(roots[0], PathBuf::from("/home/u/.local/share/muthur/packs"));
        assert_eq!(roots.len(), 3);
    }

    #[test]
    fn the_desktop_finds_the_shipped_manual_pack() {
        let packs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packs");
        let wiki_dirs = pack_wiki_dirs(&[packs]);
        assert!(
            wiki_dirs
                .iter()
                .any(|dir| dir.ends_with("muthur-manual/wiki")),
            "{wiki_dirs:?}"
        );
        let hits = search_offline_wiki_in(&wiki_dirs, "keyboard shortcuts", 3);
        assert!(
            hits.iter().any(|hit| hit.title == "Keyboard shortcuts"),
            "no manual hit"
        );
    }

    #[test]
    fn truncation_never_splits_a_character() {
        let mut text = format!("{}\u{2603}tail", "a".repeat(6999));
        assert!(!text.is_char_boundary(7000));
        truncate_on_char_boundary(&mut text, 7000);
        assert_eq!(text.len(), 6999);
        let mut short = String::from("ok");
        truncate_on_char_boundary(&mut short, 7000);
        assert_eq!(short, "ok");
    }

    #[test]
    fn short_notes_are_shown_whole_and_long_ones_around_the_match() {
        let note = format!(
            "Press hard. {} Note the time.",
            "Keep pressing. ".repeat(60)
        );
        assert!(note.len() < WHOLE_NOTE);
        assert_eq!(make_snippet(&note, &["pressing".into()]), note.trim());

        let long = format!("{}needle{}", "\u{17e} ".repeat(900), " tail".repeat(300));
        let snippet = make_snippet(&long, &["needle".into()]);
        assert!(
            snippet.contains("needle") && snippet.ends_with("..."),
            "{snippet}"
        );
        assert!(snippet.len() <= SNIPPET + 3);
    }
}
