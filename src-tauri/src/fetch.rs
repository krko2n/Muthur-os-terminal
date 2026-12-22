//! Outbound HTTP for the text browser, the AI panel and the globe. Every request
//! is limited to public http(s) targets unless MUTHUR_ALLOW_PRIVATE_FETCH is set.

use crate::render_profile::env_flag;
use crate::{ascii_image, browser};
use reqwest::header::LOCATION;
use std::net::IpAddr;

const MAX_FETCH_REDIRECTS: usize = 10;

fn allow_private_fetch_targets() -> bool {
    env_flag("MUTHUR_ALLOW_PRIVATE_FETCH")
}

fn is_private_or_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(addr) => {
            addr.is_private()
                || addr.is_loopback()
                || addr.is_link_local()
                || addr.is_unspecified()
                || addr.is_broadcast()
        }
        IpAddr::V6(addr) => {
            let first_segment = addr.segments()[0];
            let unique_local = (first_segment & 0xfe00) == 0xfc00;
            let link_local = (first_segment & 0xffc0) == 0xfe80;
            addr.is_loopback() || addr.is_unspecified() || unique_local || link_local
        }
    }
}

fn is_private_or_local_host(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }

    host.parse::<IpAddr>()
        .map(is_private_or_local_ip)
        .unwrap_or(false)
}

fn validate_fetch_url(raw_url: &str) -> Result<reqwest::Url, String> {
    let trimmed = raw_url.trim();
    let parsed =
        reqwest::Url::parse(trimmed).map_err(|_| "URL must be absolute and valid".to_string())?;

    match parsed.scheme() {
        "http" | "https" => {}
        scheme => {
            return Err(format!(
                "Blocked URL scheme '{}'. Only http:// and https:// are allowed.",
                scheme
            ));
        }
    }

    let host = parsed
        .host_str()
        .ok_or_else(|| "URL must include a host".to_string())?;

    if !allow_private_fetch_targets() && is_private_or_local_host(host) {
        return Err(
            "Blocked local/private network target. Set MUTHUR_ALLOW_PRIVATE_FETCH=1 to allow it."
                .to_string(),
        );
    }

    Ok(parsed)
}

async fn ensure_public_resolved_target(url: &reqwest::Url) -> Result<(), String> {
    if allow_private_fetch_targets() {
        return Ok(());
    }

    let host = url
        .host_str()
        .ok_or_else(|| "URL must include a host".to_string())?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| "URL must use a known http/https port".to_string())?;
    let mut resolved = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| format!("Could not resolve URL host '{}': {}", host, e))?;

    let mut saw_address = false;
    for address in &mut resolved {
        saw_address = true;
        let ip = address.ip();
        if is_private_or_local_ip(ip) {
            return Err(format!(
                "Blocked hostname '{}' because it resolves to local/private address {}. Set MUTHUR_ALLOW_PRIVATE_FETCH=1 to allow it.",
                host, ip
            ));
        }
    }

    if !saw_address {
        return Err(format!(
            "Could not resolve URL host '{}': no addresses returned",
            host
        ));
    }

    Ok(())
}

async fn validate_fetch_url_resolved(raw_url: &str) -> Result<reqwest::Url, String> {
    let url = validate_fetch_url(raw_url)?;
    ensure_public_resolved_target(&url).await?;
    Ok(url)
}

fn guarded_http_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0")
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())
}

fn validate_redirect_target(
    current_url: &reqwest::Url,
    location: &str,
) -> Result<reqwest::Url, String> {
    let joined = current_url
        .join(location)
        .map_err(|_| "Redirect target is not a valid URL".to_string())?;
    validate_fetch_url(joined.as_str())
}

async fn guarded_get(
    client: &reqwest::Client,
    initial_url: reqwest::Url,
) -> Result<reqwest::Response, String> {
    let mut url = initial_url;

    for _ in 0..=MAX_FETCH_REDIRECTS {
        ensure_public_resolved_target(&url).await?;
        let response = client
            .get(url.clone())
            .send()
            .await
            .map_err(|e| format!("Request failed: {}", e))?;

        if !response.status().is_redirection() {
            return Ok(response);
        }

        let location = response
            .headers()
            .get(LOCATION)
            .ok_or_else(|| "Redirect response did not include a Location header".to_string())?
            .to_str()
            .map_err(|_| "Redirect Location header is not valid UTF-8".to_string())?;

        url = validate_redirect_target(&url, location)?;
    }

    Err("Too many redirects".to_string())
}

async fn guarded_get_bytes(
    client: &reqwest::Client,
    url: reqwest::Url,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let response = guarded_get(client, url).await?;
    if let Some(length) = response.content_length() {
        if length > max_bytes as u64 {
            return Err(format!("Response too large (>{} bytes)", max_bytes));
        }
    }

    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > max_bytes {
        return Err(format!("Response too large (>{} bytes)", max_bytes));
    }

    Ok(bytes.to_vec())
}

#[tauri::command]
pub async fn fetch_json(url: String) -> Result<String, String> {
    let url = validate_fetch_url_resolved(&url).await?;
    let client = guarded_http_client(15)?;

    let response = guarded_get(&client, url).await?;

    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }

    response.text().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fetch_url(url: String) -> Result<String, String> {
    let url = validate_fetch_url_resolved(&url).await?;
    let client = guarded_http_client(10)?;

    let response = guarded_get(&client, url).await?;

    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "HTTP {}: {}",
            status.as_u16(),
            status.canonical_reason().unwrap_or("Unknown")
        ));
    }

    let body = response.text().await.map_err(|e| e.to_string())?;

    Ok(html_to_text(&body))
}

#[tauri::command]
pub async fn fetch_url_structured(url: String) -> Result<serde_json::Value, String> {
    let url = validate_fetch_url_resolved(&url).await?;
    let client = guarded_http_client(15)?;

    let response = guarded_get(&client, url).await?;

    let final_url = response.url().to_string();
    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "HTTP {}: {}",
            status.as_u16(),
            status.canonical_reason().unwrap_or("Unknown")
        ));
    }

    let body = response.text().await.map_err(|e| e.to_string())?;
    let doc = browser::parse_html(&body, &final_url);
    serde_json::to_value(doc).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn render_image_ascii(url: String) -> Result<String, String> {
    let url = validate_fetch_url_resolved(&url).await?;
    let client = guarded_http_client(10)?;
    let bytes = guarded_get_bytes(&client, url, ascii_image::MAX_IMAGE_BYTES).await?;
    ascii_image::convert_to_braille(&bytes)
}

#[tauri::command]
pub async fn render_image_color_ascii(url: String) -> Result<serde_json::Value, String> {
    let url = validate_fetch_url_resolved(&url).await?;
    let client = guarded_http_client(10)?;
    let bytes = guarded_get_bytes(&client, url, ascii_image::MAX_IMAGE_BYTES).await?;
    let result = ascii_image::convert_to_color_ascii(&bytes)?;
    serde_json::to_value(result).map_err(|e| e.to_string())
}

fn html_to_text(html: &str) -> String {
    let mut result = String::new();
    let mut in_tag = false;
    let mut in_script = false;
    let mut in_style = false;
    let mut tag_name = String::new();
    let mut collecting_tag = false;

    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                collecting_tag = true;
                tag_name.clear();
            }
            '>' => {
                in_tag = false;
                collecting_tag = false;
                let lower = tag_name.to_lowercase();
                if lower == "script" {
                    in_script = true;
                } else if lower == "/script" {
                    in_script = false;
                } else if lower == "style" {
                    in_style = true;
                } else if lower == "/style" {
                    in_style = false;
                } else if lower == "br"
                    || lower == "br/"
                    || lower == "p"
                    || lower == "/p"
                    || lower == "div"
                    || lower == "/div"
                    || lower == "li"
                    || lower == "h1"
                    || lower == "h2"
                    || lower == "h3"
                    || lower == "h4"
                    || lower == "h5"
                    || lower == "h6"
                    || lower == "tr"
                    || lower == "/tr"
                {
                    result.push('\n');
                } else if lower == "td" || lower == "th" {
                    result.push_str("  ");
                }
            }
            _ => {
                if in_tag {
                    if collecting_tag && ch != ' ' && ch != '/' {
                        tag_name.push(ch);
                    } else {
                        collecting_tag = false;
                    }
                } else if !in_script && !in_style {
                    result.push(ch);
                }
            }
        }
    }

    // Decode common HTML entities
    let result = result
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");

    // Collapse excessive whitespace
    let mut cleaned = String::new();
    let mut prev_newline = false;
    for line in result.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !prev_newline {
                cleaned.push('\n');
                prev_newline = true;
            }
        } else {
            cleaned.push_str(trimmed);
            cleaned.push('\n');
            prev_newline = false;
        }
    }

    // Limit output size
    if cleaned.len() > 50000 {
        cleaned.truncate(50000);
        cleaned.push_str("\n\n[--- OUTPUT TRUNCATED ---]");
    }

    cleaned
}

#[cfg(test)]
mod tests {
    use super::{is_private_or_local_ip, validate_fetch_url};
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    #[test]
    fn fetch_url_policy_allows_public_http_urls() {
        assert!(validate_fetch_url("https://example.com/path").is_ok());
        assert!(validate_fetch_url("http://example.com").is_ok());
    }

    #[test]
    fn fetch_url_policy_rejects_unsafe_schemes() {
        assert!(validate_fetch_url("file:///etc/passwd").is_err());
        assert!(validate_fetch_url("javascript:alert(1)").is_err());
        assert!(validate_fetch_url("data:text/plain,hello").is_err());
        assert!(validate_fetch_url("ftp://example.com/file").is_err());
    }

    #[test]
    fn fetch_url_policy_blocks_local_targets_by_default() {
        let previous = std::env::var_os("MUTHUR_ALLOW_PRIVATE_FETCH");
        std::env::remove_var("MUTHUR_ALLOW_PRIVATE_FETCH");

        assert!(validate_fetch_url("http://localhost:11434").is_err());
        assert!(validate_fetch_url("http://127.0.0.1:8000").is_err());
        assert!(validate_fetch_url("http://192.168.1.1").is_err());

        if let Some(value) = previous {
            std::env::set_var("MUTHUR_ALLOW_PRIVATE_FETCH", value);
        }
    }

    #[test]
    fn fetch_url_policy_detects_private_resolved_addresses() {
        assert!(is_private_or_local_ip(IpAddr::V4(Ipv4Addr::new(
            127, 0, 0, 1
        ))));
        assert!(is_private_or_local_ip(IpAddr::V4(Ipv4Addr::new(
            10, 0, 0, 8
        ))));
        assert!(is_private_or_local_ip(IpAddr::V6(Ipv6Addr::LOCALHOST)));
        assert!(is_private_or_local_ip(IpAddr::V6(
            "fd00::1".parse().unwrap()
        )));
        assert!(!is_private_or_local_ip(IpAddr::V4(Ipv4Addr::new(
            93, 184, 216, 34
        ))));
        assert!(!is_private_or_local_ip(IpAddr::V6(
            "2606:2800:220:1:248:1893:25c8:1946".parse().unwrap()
        )));
    }
}
