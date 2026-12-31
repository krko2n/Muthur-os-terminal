use scraper::{ElementRef, Html, Selector};
use serde::Serialize;

const MAX_BLOCKS: usize = 500;
const MAX_DEPTH: usize = 20;
const MAX_HTML_BYTES: usize = 5 * 1024 * 1024;
const MAX_PLAIN_TEXT: usize = 50_000;
/// Stands for `<br>` until whitespace is collapsed; never part of page text.
const LINE_BREAK: char = '\u{1}';

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "type")]
pub enum TextBlock {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        text: String,
    },
    Link {
        id: usize,
        text: String,
        url: String,
    },
    BulletList {
        items: Vec<String>,
    },
    OrderedList {
        items: Vec<String>,
    },
    CodeBlock {
        code: String,
    },
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Image {
        alt: String,
        url: String,
    },
    BlockQuote {
        text: String,
    },
    Separator,
}

#[derive(Serialize, Clone, Debug)]
pub struct LinkRef {
    pub id: usize,
    pub url: String,
    pub text: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct BrowserDocument {
    pub title: String,
    pub url: String,
    pub blocks: Vec<TextBlock>,
    pub links: Vec<LinkRef>,
}

pub fn parse_html(html: &str, base_url: &str) -> BrowserDocument {
    // Slicing at a raw byte index panics inside a multi-byte character; back
    // off to the nearest char boundary.
    let mut end = html.len().min(MAX_HTML_BYTES);
    while !html.is_char_boundary(end) {
        end -= 1;
    }
    let html = &html[..end];

    let document = Html::parse_document(html);

    let title = Selector::parse("title")
        .ok()
        .and_then(|sel| document.select(&sel).next())
        .map(|el| el.text().collect::<String>().trim().to_string())
        .unwrap_or_else(|| "Untitled".to_string());

    let mut blocks = Vec::new();
    let mut links = Links::default();

    // Walk the <body> if present, otherwise root
    let body_sel = Selector::parse("body").ok();
    let root = body_sel
        .as_ref()
        .and_then(|sel| document.select(sel).next());

    if let Some(body) = root {
        process_children(&body, &mut blocks, &mut links, base_url, 0);
    } else {
        // Fallback: walk entire document
        if let Some(root_el) = document
            .root_element()
            .children()
            .filter_map(ElementRef::wrap)
            .next()
        {
            process_children(&root_el, &mut blocks, &mut links, base_url, 0);
        }
    }

    BrowserDocument {
        title,
        url: base_url.to_string(),
        blocks,
        links: links.0,
    }
}

/// Elements that flow inside a line of text.
fn is_inline(elem: &ElementRef) -> bool {
    matches!(
        elem.value().name(),
        "a" | "abbr"
            | "b"
            | "bdi"
            | "br"
            | "cite"
            | "code"
            | "data"
            | "del"
            | "dfn"
            | "em"
            | "font"
            | "i"
            | "ins"
            | "kbd"
            | "mark"
            | "q"
            | "s"
            | "samp"
            | "small"
            | "span"
            | "strong"
            | "sub"
            | "sup"
            | "time"
            | "tt"
            | "u"
            | "var"
            | "wbr"
    ) && !elem.descendants().skip(1).any(|node| {
        // A link or span wrapped around whole blocks (cards, headings, images)
        // is laid out as blocks.
        ElementRef::wrap(node).is_some_and(|child| {
            matches!(
                child.value().name(),
                "div"
                    | "p"
                    | "ul"
                    | "ol"
                    | "table"
                    | "pre"
                    | "img"
                    | "section"
                    | "article"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
                    | "blockquote"
                    | "figure"
            )
        })
    })
}

fn is_hidden(elem: &ElementRef) -> bool {
    let value = elem.value();
    value.attr("hidden").is_some()
        || value.attr("style").is_some_and(|style| {
            style
                .to_ascii_lowercase()
                .replace(' ', "")
                .contains("display:none")
        })
}

fn process_children(
    parent: &ElementRef,
    blocks: &mut Vec<TextBlock>,
    links: &mut Links,
    base_url: &str,
    depth: usize,
) {
    if depth > MAX_DEPTH {
        return;
    }

    // Text, links and emphasis next to each other are one paragraph.
    let mut line = String::new();
    let mut first_link = links.0.len();
    for child in parent.children() {
        if blocks.len() >= MAX_BLOCKS {
            break;
        }
        match ElementRef::wrap(child) {
            None => {
                if let Some(text) = child.value().as_text() {
                    line.push_str(text);
                }
            }
            Some(elem) if is_hidden(&elem) => {}
            Some(elem) if is_inline(&elem) => {
                push_inline_element(&elem, &mut line, links, base_url, 0)
            }
            Some(elem) => {
                flush_line(&mut line, first_link, blocks, links);
                process_element(&elem, blocks, links, base_url, depth + 1);
                first_link = links.0.len();
            }
        }
    }
    flush_line(&mut line, first_link, blocks, links);
}

/// Ends a run of inline content. A link on its own stays a link block.
fn flush_line(line: &mut String, first_link: usize, blocks: &mut Vec<TextBlock>, links: &Links) {
    let text = tidy(line);
    line.clear();
    if text.is_empty() {
        return;
    }
    if let [link] = &links.0[first_link..] {
        if text == format!("[{}] {}", link.id, link.text) {
            blocks.push(TextBlock::Link {
                id: link.id,
                text: link.text.clone(),
                url: link.url.clone(),
            });
            return;
        }
    }
    blocks.push(TextBlock::Paragraph { text });
}

fn process_element(
    elem: &ElementRef,
    blocks: &mut Vec<TextBlock>,
    links: &mut Links,
    base_url: &str,
    depth: usize,
) {
    if depth > MAX_DEPTH || blocks.len() >= MAX_BLOCKS {
        return;
    }

    let tag = elem.value().name();

    // Skip invisible elements
    match tag {
        "script" | "style" | "noscript" | "template" | "svg" | "nav" | "footer" | "header" => {
            return
        }
        _ => {}
    }

    match tag {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = tag.as_bytes()[1] - b'0';
            let text = collect_text(elem);
            if !text.is_empty() {
                blocks.push(TextBlock::Heading { level, text });
            }
        }
        "p" => {
            let text = collect_inline_text(elem, links, base_url);
            if !text.is_empty() {
                blocks.push(TextBlock::Paragraph { text });
            }
        }
        "a" => {
            let href = elem.value().attr("href").unwrap_or("");
            let url = resolve_url(href, base_url);
            let text = collect_text(elem);
            if !text.is_empty() && !url.is_empty() {
                let id = links.add(url.clone(), text.clone());
                blocks.push(TextBlock::Link { id, text, url });
            }
        }
        "img" => {
            let alt = elem.value().attr("alt").unwrap_or("image").to_string();
            let src = elem.value().attr("src").unwrap_or("");
            let url = resolve_url(src, base_url);
            if !url.is_empty() {
                blocks.push(TextBlock::Image { alt, url });
            }
        }
        "ul" => {
            let items = collect_list_items(elem, links, base_url);
            if !items.is_empty() {
                blocks.push(TextBlock::BulletList { items });
            }
        }
        "ol" => {
            let items = collect_list_items(elem, links, base_url);
            if !items.is_empty() {
                blocks.push(TextBlock::OrderedList { items });
            }
        }
        "table" => {
            let (headers, rows) = collect_table(elem, links, base_url);
            if !headers.is_empty() || !rows.is_empty() {
                blocks.push(TextBlock::Table { headers, rows });
            }
        }
        "pre" | "code" => {
            let code = elem.text().collect::<String>();
            if !code.is_empty() {
                blocks.push(TextBlock::CodeBlock { code });
            }
        }
        "blockquote" => {
            let text = collect_inline_text(elem, links, base_url);
            if !text.is_empty() {
                blocks.push(TextBlock::BlockQuote { text });
            }
        }
        "hr" => {
            blocks.push(TextBlock::Separator);
        }
        // Container elements: recurse into children
        "div" | "section" | "article" | "main" | "span" | "aside" | "figure" | "figcaption"
        | "details" | "summary" | "dl" | "dd" | "dt" | "form" | "fieldset" | "label" => {
            process_children(elem, blocks, links, base_url, depth);
        }
        "li" => {
            // Standalone li outside a list context - treat as paragraph
            let text = collect_inline_text(elem, links, base_url);
            if !text.is_empty() {
                blocks.push(TextBlock::Paragraph { text });
            }
        }
        _ => {
            // Unknown elements: recurse
            process_children(elem, blocks, links, base_url, depth);
        }
    }
}

/// Text of an element with whitespace collapsed the way a browser shows it.
fn collect_text(elem: &ElementRef) -> String {
    collapse_whitespace(&elem.text().collect::<String>())
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Collapses spaces but keeps the line breaks that `<br>` asked for.
fn tidy(text: &str) -> String {
    text.split(LINE_BREAK)
        .map(collapse_whitespace)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// Link targets found while walking a page, numbered from 1 in reading order.
#[derive(Default)]
struct Links(Vec<LinkRef>);

impl Links {
    fn add(&mut self, url: String, text: String) -> usize {
        let id = self.0.len() + 1;
        self.0.push(LinkRef { id, url, text });
        id
    }
}

/// Text of an element with its links as "[n] label", so they stay usable
/// inside paragraphs, lists, tables and quotes.
fn collect_inline_text(elem: &ElementRef, links: &mut Links, base_url: &str) -> String {
    let mut line = String::new();
    push_inline_children(elem, &mut line, links, base_url, 0);
    tidy(&line)
}

fn push_inline_children(
    elem: &ElementRef,
    line: &mut String,
    links: &mut Links,
    base_url: &str,
    depth: usize,
) {
    if depth > MAX_DEPTH {
        line.push_str(&collect_text(elem));
        return;
    }
    for child in elem.children() {
        match ElementRef::wrap(child) {
            Some(child_elem) => push_inline_element(&child_elem, line, links, base_url, depth + 1),
            None => {
                if let Some(text) = child.value().as_text() {
                    line.push_str(text);
                }
            }
        }
    }
}

fn push_inline_element(
    elem: &ElementRef,
    line: &mut String,
    links: &mut Links,
    base_url: &str,
    depth: usize,
) {
    if is_hidden(elem) {
        return;
    }
    match elem.value().name() {
        "script" | "style" | "noscript" | "template" | "svg" => {}
        // Lists inside a list item are added as their own entries.
        "ul" | "ol" => {}
        "br" => line.push(LINE_BREAK),
        "a" => {
            let url = resolve_url(elem.value().attr("href").unwrap_or(""), base_url);
            let text = collect_text(elem);
            if text.is_empty() {
                return;
            }
            if url.is_empty() {
                line.push_str(&text);
            } else {
                let id = links.add(url, text.clone());
                line.push_str(&format!("[{id}] {text}"));
            }
        }
        "code" | "kbd" | "samp" => {
            let text = collect_text(elem);
            if !text.is_empty() {
                line.push_str(&format!("`{text}`"));
            }
        }
        _ if is_inline(elem) => push_inline_children(elem, line, links, base_url, depth),
        _ => {
            // Blocks inside a cell or list item: keep their words apart.
            line.push(' ');
            push_inline_children(elem, line, links, base_url, depth);
            line.push(' ');
        }
    }
}

fn collect_list_items(elem: &ElementRef, links: &mut Links, base_url: &str) -> Vec<String> {
    let mut items = Vec::new();
    push_list_items(elem, &mut items, links, base_url, 0);
    items
}

fn push_list_items(
    list: &ElementRef,
    items: &mut Vec<String>,
    links: &mut Links,
    base_url: &str,
    depth: usize,
) {
    if depth > MAX_DEPTH {
        return;
    }
    for item in list.children().filter_map(ElementRef::wrap) {
        if item.value().name() != "li" {
            continue;
        }
        let text = collect_inline_text(&item, links, base_url);
        if !text.is_empty() {
            items.push(format!("{}{text}", "  ".repeat(depth)));
        }
        let nested = item
            .descendants()
            .skip(1)
            .filter_map(ElementRef::wrap)
            .filter(|child| matches!(child.value().name(), "ul" | "ol"))
            .filter(|child| {
                // Only lists that belong to this item, not to one deeper down.
                child
                    .ancestors()
                    .filter_map(ElementRef::wrap)
                    .find(|parent| parent.value().name() == "li")
                    == Some(item)
            });
        for list in nested {
            push_list_items(&list, items, links, base_url, depth + 1);
        }
    }
}

fn collect_table(
    elem: &ElementRef,
    links: &mut Links,
    base_url: &str,
) -> (Vec<String>, Vec<Vec<String>>) {
    let Ok(row_selector) = Selector::parse("tr") else {
        return Default::default();
    };
    let mut headers = Vec::new();
    let mut rows = Vec::new();
    for row in elem.select(&row_selector) {
        let cells: Vec<ElementRef> = row
            .children()
            .filter_map(ElementRef::wrap)
            .filter(|cell| matches!(cell.value().name(), "td" | "th"))
            // A cell that only holds another table is layout; the inner rows
            // are visited on their own.
            .filter(|cell| cell.select(&row_selector).next().is_none())
            .collect();
        let is_header = headers.is_empty()
            && rows.is_empty()
            && !cells.is_empty()
            && cells.iter().all(|cell| cell.value().name() == "th");
        let texts: Vec<String> = cells
            .iter()
            .map(|cell| collect_inline_text(cell, links, base_url))
            .collect();
        if texts.iter().all(String::is_empty) {
            continue;
        }
        if is_header {
            headers = texts;
        } else {
            rows.push(texts);
        }
    }
    (headers, rows)
}

fn resolve_url(href: &str, base_url: &str) -> String {
    let href = href.trim();
    if href.is_empty() || href.starts_with('#') {
        return String::new();
    }
    let resolved = reqwest::Url::parse(base_url)
        .and_then(|base| base.join(href))
        .or_else(|_| reqwest::Url::parse(href));
    let Ok(url) = resolved else {
        return String::new();
    };
    if !matches!(url.scheme(), "http" | "https") {
        return String::new();
    }
    // DuckDuckGo wraps results in a redirect page that needs JavaScript.
    if url
        .host_str()
        .is_some_and(|h| h.ends_with("duckduckgo.com"))
        && url.path() == "/l/"
    {
        if let Some((_, target)) = url.query_pairs().find(|(name, _)| name == "uddg") {
            return target.into_owned();
        }
    }
    url.to_string()
}

/// A page as plain text for the AI panel.
pub fn to_plain_text(doc: &BrowserDocument) -> String {
    let lines: Vec<String> = doc
        .blocks
        .iter()
        .filter_map(|block| match block {
            TextBlock::Heading { text, .. } => Some(format!("\n{}", text.to_uppercase())),
            TextBlock::Paragraph { text } | TextBlock::BlockQuote { text } => Some(text.clone()),
            TextBlock::Link { id, text, .. } => Some(format!("[{id}] {text}")),
            TextBlock::BulletList { items } => Some(
                items
                    .iter()
                    .map(|item| format!("- {item}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            TextBlock::OrderedList { items } => Some(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| format!("{}. {item}", i + 1))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            TextBlock::CodeBlock { code } => Some(code.clone()),
            TextBlock::Table { headers, rows } => Some(
                std::iter::once(headers)
                    .chain(rows)
                    .filter(|row| !row.is_empty())
                    .map(|row| row.join("  "))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            TextBlock::Image { .. } | TextBlock::Separator => None,
        })
        .collect();
    let mut text = format!("{}\n{}", doc.title, lines.join("\n"));
    truncate_on_char_boundary(&mut text, MAX_PLAIN_TEXT);
    text
}

const SEARCH_URL: &str = "https://lite.duckduckgo.com/lite/?q=";

/// Turns what was typed in an address bar into an address: a site or a
/// search. The same rules as `resolveAddress` of the desktop edition.
pub fn resolve_address(input: &str, home: &str) -> String {
    let text = input.trim();
    if text.is_empty() {
        return home.to_string();
    }
    let lower = text.to_ascii_lowercase();
    if ["http://", "https://", "muthur://"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
    {
        return text.to_string();
    }
    if looks_like_host(text) {
        return format!("https://{text}");
    }
    let mut address = SEARCH_URL.to_string();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' => address.push(char::from(byte)),
            b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => {
                address.push(char::from(byte))
            }
            other => address.push_str(&format!("%{other:02X}")),
        }
    }
    address
}

/// `name.tld`, with an optional port and whatever follows the name.
fn looks_like_host(text: &str) -> bool {
    let end = text.find(['/', '?', '#']).unwrap_or(text.len());
    let (host, port) = match text[..end].split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (&text[..end], None),
    };
    if port.is_some_and(|port| port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit())) {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    let Some((top, names)) = labels.split_last() else {
        return false;
    };
    !names.is_empty()
        && names.iter().all(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
        && top.len() >= 2
        && top.bytes().all(|byte| byte.is_ascii_alphabetic())
}

/// Plain text, JSON and similar files: shown as they are.
pub fn plain_document(body: &str, url: &str) -> BrowserDocument {
    let mut code = body.to_string();
    truncate_on_char_boundary(&mut code, MAX_HTML_BYTES);
    BrowserDocument {
        title: url
            .rsplit('/')
            .find(|p| !p.is_empty())
            .unwrap_or(url)
            .to_string(),
        url: url.to_string(),
        blocks: vec![TextBlock::CodeBlock { code }],
        links: Vec::new(),
    }
}

/// Shortens `text` to at most `max` bytes without splitting a UTF-8 character
/// (String::truncate panics inside one).
pub fn truncate_on_char_boundary(text: &mut String, max: usize) {
    if text.len() <= max {
        return;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

#[cfg(test)]
mod tests {
    use super::{
        parse_html, plain_document, resolve_address, to_plain_text, TextBlock, MAX_HTML_BYTES,
        SEARCH_URL,
    };

    #[test]
    fn an_address_bar_entry_is_a_site_or_a_search() {
        let home = "muthur://home";
        assert_eq!(resolve_address("  ", home), home);
        assert_eq!(resolve_address("muthur://manual", home), "muthur://manual");
        assert_eq!(resolve_address("http://a.test/x", home), "http://a.test/x");
        assert_eq!(
            resolve_address("archlinux.org/packages?q=vim", home),
            "https://archlinux.org/packages?q=vim"
        );
        assert_eq!(
            resolve_address("localhost:8080", home),
            format!("{SEARCH_URL}localhost%3A8080")
        );
        assert_eq!(
            resolve_address("example.org:8080/a", home),
            "https://example.org:8080/a"
        );
        for (typed, query) in [
            ("arch linux", "arch%20linux"),
            ("node.js tutorial", "node.js%20tutorial"),
            ("1.5+2", "1.5%2B2"),
            ("nostromo", "nostromo"),
            ("what is 1+1?", "what%20is%201%2B1%3F"),
            ("file.c", "file.c"),
            ("voda žlutá", "voda%20%C5%BElut%C3%A1"),
        ] {
            assert_eq!(resolve_address(typed, home), format!("{SEARCH_URL}{query}"));
        }
    }

    #[test]
    fn extracts_title_headings_paragraphs_and_numbered_links() {
        let html = r#"<html><head><title>Ship Log</title></head><body>
            <h1>Nostromo</h1>
            <p>Crew of seven. See <a href="/crew">the crew list</a>.</p>
            <a href="https://other.example/manual">Manual</a>
        </body></html>"#;
        let doc = parse_html(html, "https://weyland.example/logs/today");

        assert_eq!(doc.title, "Ship Log");
        assert!(doc
            .blocks
            .iter()
            .any(|b| matches!(b, TextBlock::Heading { text, .. } if text == "Nostromo")));
        assert!(doc
            .blocks
            .iter()
            .any(|b| matches!(b, TextBlock::Paragraph { .. })));

        let urls: Vec<&str> = doc.links.iter().map(|l| l.url.as_str()).collect();
        assert!(
            urls.contains(&"https://weyland.example/crew"),
            "relative link not resolved: {urls:?}"
        );
        assert!(urls.contains(&"https://other.example/manual"));
        let ids: Vec<usize> = doc.links.iter().map(|l| l.id).collect();
        let mut sorted = ids.clone();
        sorted.dedup();
        assert_eq!(ids, sorted, "link ids must be unique and ordered");
    }

    #[test]
    fn missing_title_falls_back_to_untitled() {
        let doc = parse_html("<p>no head</p>", "https://example.org/");
        assert_eq!(doc.title, "Untitled");
    }

    #[test]
    fn oversized_page_is_truncated_without_splitting_a_utf8_character() {
        // Put a 3-byte character across the truncation boundary.
        let mut html = String::from("<p>");
        html.push_str(&"a".repeat(MAX_HTML_BYTES - 4));
        html.push_str("\u{2603}\u{2603} tail</p>");
        assert!(!html.is_char_boundary(MAX_HTML_BYTES));
        let doc = parse_html(&html, "https://example.org/");
        assert!(!doc.blocks.is_empty());
    }

    fn links_of(html: &str) -> Vec<(String, String)> {
        parse_html(html, "https://site.example/a/b")
            .links
            .into_iter()
            .map(|link| (link.text, link.url))
            .collect()
    }

    // Search engines and wikis put their links in tables and lists.
    #[test]
    fn links_in_lists_tables_and_quotes_keep_their_address() {
        let html = r#"<body>
            <ul><li>See <a href="one">One</a><ul><li><a href="/two">Two</a></li></ul></li></ul>
            <table><tr><td>1.</td><td><a href="../three">Three</a></td></tr></table>
            <blockquote><b><a href="//four.example/x">Four</a></b></blockquote>
        </body>"#;
        assert_eq!(
            links_of(html),
            [
                ("One", "https://site.example/a/one"),
                ("Two", "https://site.example/two"),
                ("Three", "https://site.example/three"),
                ("Four", "https://four.example/x"),
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
        );
        let doc = parse_html(html, "https://site.example/a/b");
        assert!(
            matches!(&doc.blocks[0], TextBlock::BulletList { items } if items == &["See [1] One", "  [2] Two"]),
            "{:?}",
            doc.blocks[0]
        );
        assert!(
            matches!(&doc.blocks[1], TextBlock::Table { rows, .. } if rows == &[["1.", "[3] Three"]]),
            "{:?}",
            doc.blocks[1]
        );
    }

    #[test]
    fn search_results_point_at_the_site_not_the_redirect_page() {
        let html = r#"<table><tr><td><a rel="nofollow" class="result-link"
            href="//duckduckgo.com/l/?uddg=https%3A%2F%2Farchlinux.org%2F%3Fa%3D1&amp;rut=x">Arch</a></td></tr></table>"#;
        let doc = parse_html(html, "https://lite.duckduckgo.com/lite/?q=arch");
        assert_eq!(doc.links[0].url, "https://archlinux.org/?a=1");
    }

    #[test]
    fn only_web_addresses_become_links() {
        let html = r##"<p><a href="#top">Top</a> <a href="javascript:x()">Js</a>
            <a href="mailto:a@b.c">Mail</a> <a href="file:///etc/passwd">File</a></p>"##;
        assert!(links_of(html).is_empty());
        assert!(
            to_plain_text(&parse_html(html, "https://site.example/")).contains("Top Js Mail File")
        );
    }

    // The old extractor never noticed </script>, so everything after the first
    // script on a page was dropped.
    #[test]
    fn plain_text_continues_after_scripts_and_styles() {
        let html = "<title>T</title><body><p>before</p><script>if (a < b) { x('</p>') }</script>\
            <style>p { color: red }</style><p>after &amp; <b>bold</b></p></body>";
        let text = to_plain_text(&parse_html(html, "https://site.example/"));
        assert_eq!(text, "T\nbefore\nafter & bold");
    }

    #[test]
    fn plain_files_are_shown_unchanged() {
        let doc = plain_document("{\n  \"a\": 1\n}", "https://site.example/data.json");
        assert_eq!(doc.title, "data.json");
        assert!(
            matches!(&doc.blocks[0], TextBlock::CodeBlock { code } if code == "{\n  \"a\": 1\n}")
        );
    }

    fn text_of(html: &str) -> Vec<String> {
        parse_html(html, "https://site.example/")
            .blocks
            .iter()
            .map(|block| match block {
                TextBlock::Paragraph { text } | TextBlock::Heading { text, .. } => text.clone(),
                TextBlock::Link { id, text, .. } => format!("LINK [{id}] {text}"),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn a_sentence_with_links_stays_one_sentence() {
        assert_eq!(
            text_of("<div><a href='/x'>xterm</a>, designed for the <a href='/y'>X Window System</a>. <b>Fast</b>er.</div>"),
            ["[1] xterm, designed for the [2] X Window System. Faster."]
        );
        assert_eq!(
            text_of("<p>One<br>two <code>ls -l</code>.</p>"),
            ["One\ntwo `ls -l`."]
        );
        assert_eq!(
            text_of("<p>Price<span hidden> old: 9</span>: 5</p>"),
            ["Price: 5"]
        );
    }

    #[test]
    fn blocks_split_the_text_around_them_and_hidden_parts_are_dropped() {
        assert_eq!(
            text_of(
                "<div>before <h2>Title</h2> after <span style='display: none'>secret</span>
                 <a href='/card'><div>Card</div></a> <p hidden>gone</p></div><a href='/next'>Next</a>"
            ),
            ["before", "Title", "after", "LINK [1] Card", "LINK [2] Next"]
        );
    }
}
