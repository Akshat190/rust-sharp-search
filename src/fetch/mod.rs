//! Fetch a web page as {"url", "title", "text"} and read it as Markdown.
//!
//! Only public IPs are reached: the host and every redirect target are resolved and checked, and
//! the HTTP client is pinned to the checked IP. A page with scripts but no text is treated as a
//! JavaScript bot check: the embedded sandbox runs its scripts offline and the fetch follows the
//! navigation they trigger. When a page refuses the Safari request it is retried as the link
//! preview agents of Slack and iMessage (unless --no-fallbacks).

pub mod archive;
pub mod challenge;
pub mod markdown;
pub mod net;

use std::fmt;
use std::time::{Duration, Instant};

use url::Url;

use crate::fetch::challenge::ChallengeStep;
use crate::fetch::net::{Jar, RequestSpec};
pub use crate::pages::Page;

pub const TIMEOUT: Duration = Duration::from_secs(30);
pub const MAX_BYTES: usize = 2 << 20;
pub const MAX_REDIRECTS: usize = 5;
pub const ROUNDS: usize = 2;
/// A page with scripts, less text and fewer links than this may be a bot check that answers like a page.
pub const SPARSE: usize = 1000;
pub const SPARSE_LINKS: usize = 10;
pub const DEFAULT_CHALLENGE_SECONDS: u64 = 10;
pub const DEFAULT_CHALLENGE_MEMORY_BYTES: usize = 192 << 20;
/// 202 and 405 are AWS WAF's challenge and CAPTCHA.
pub const REFUSALS: [u16; 5] = [202, 401, 403, 405, 429];
/// Anubis and Akamai, which answer 200.
pub const BOT_CHECKS: [&[u8]; 2] = [b"id=\"anubis_version\"", b"id=\"sec-if-cpt-container\""];
/// The link previews of Slack and iMessage.
pub const AGENTS: [&str; 6] = [
    "Slackbot-LinkExpanding 1.0 (+https://api.slack.com/robots)",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_11_1) AppleWebKit/601.2.4 (KHTML, like Gecko) Version/9.0.1 Safari/601.2.4 facebookexternalhit/1.1 Facebot Twitterbot/1.0",
    "WhatsApp/2.23.20.0",
    "TelegramBot (like TwitterBot)",
    "Discordbot/2.0; +https://discordapp.com",
    "facebookexternalhit/1.1 (+http://www.facebook.com/externalhit_uatext.php)",
];

/// Configuration for fetching. The defaults match the original server.
#[derive(Debug, Clone)]
pub struct FetchConfig {
    pub fallbacks: bool,
    /// Fall back to an Internet Archive snapshot when a page is blocked or fails with an HTTP error.
    pub archive_fallback: bool,
    pub timeout: Duration,
    pub rounds: usize,
    pub max_bytes: usize,
    pub max_redirects: usize,
    pub challenge_seconds: u64,
    pub challenge_memory_bytes: usize,
    /// Test hook: accept non-public addresses (the offline test site runs on loopback).
    pub allow_private: bool,
    /// Test hook: additionally accept this one non-public address (so a redirect to another
    /// loopback address is still rejected, like the original test suite).
    pub test_allowed_ip: Option<std::net::IpAddr>,
}

impl Default for FetchConfig {
    fn default() -> Self {
        Self {
            fallbacks: true,
            archive_fallback: true,
            timeout: TIMEOUT,
            rounds: ROUNDS,
            max_bytes: MAX_BYTES,
            max_redirects: MAX_REDIRECTS,
            challenge_seconds: DEFAULT_CHALLENGE_SECONDS,
            challenge_memory_bytes: DEFAULT_CHALLENGE_MEMORY_BYTES,
            allow_private: false,
            test_allowed_ip: None,
        }
    }
}

/// A readable failure for the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    Unreadable(String),
    /// The site answered with a bot check. Another user agent may get through.
    Blocked(String),
}

impl FetchError {
    pub fn unreadable(message: impl Into<String>) -> Self {
        Self::Unreadable(message.into())
    }

    pub fn blocked(message: impl Into<String>) -> Self {
        Self::Blocked(message.into())
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Unreadable(m) | Self::Blocked(m) => m,
        }
    }
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for FetchError {}

/// Fetch \`address\` as a Page. Raises FetchError on failure.
pub async fn fetch(address: &str, cfg: &FetchConfig) -> Result<Page, FetchError> {
    let deadline = Instant::now() + cfg.timeout;
    let mut jar = Jar::new();
    let mut page: Option<Page> = None;
    let mut refusal: Option<FetchError> = None;
    let mut direct_error: Option<FetchError> = None;

    match fetch_in(&mut jar, address, deadline, cfg, None).await {
        Ok((first, sparse)) => {
            if !(cfg.fallbacks && sparse) {
                return Ok(first);
            }
            page = Some(first);
        }
        Err(FetchError::Blocked(message)) => refusal = Some(FetchError::Blocked(message)),
        Err(error) => {
            if archive::allowed(cfg) && archive::eligible(&error) {
                direct_error = Some(error);
            } else {
                return Err(error);
            }
        }
    }

    if page.is_some() || refusal.is_some() {
        for agent in AGENTS {
            // Keep the cookies collected so far (for example a session cookie set by the blocked
            // response); each agent starts from that jar instead of an empty one.
            let mut other_jar = jar.clone();
            let Ok((other, _)) =
                fetch_in(&mut other_jar, address, deadline, cfg, Some(agent)).await
            else {
                continue;
            };
            // Some sites answer the agents they don't serve with an empty page.
            let other_len = other.text.chars().count();
            let page_len = page.as_ref().map(|p| p.text.chars().count()).unwrap_or(0);
            if other_len > page_len {
                return Ok(other);
            }
        }
    }

    if let Some(page) = page {
        return Ok(page);
    }

    // Last resort: read an archived copy of a blocked or failing page.
    if archive::allowed(cfg) {
        let _slot = archive::acquire().await;
        if let Some(snapshot) = archive::snapshot_url(address, deadline).await {
            let mut archived_jar = Jar::new();
            if let Ok((snapshot_page, _)) =
                fetch_in(&mut archived_jar, &snapshot, deadline, cfg, None).await
            {
                if !snapshot_page.text.is_empty() {
                    return Ok(archive::archived_page(address, &snapshot, snapshot_page));
                }
            }
        }
    }

    Err(refusal
        .or(direct_error)
        .unwrap_or_else(|| FetchError::Unreadable("could not load the page".to_string())))
}

async fn fetch_in(
    jar: &mut Jar,
    address: &str,
    deadline: Instant,
    cfg: &FetchConfig,
    agent: Option<&str>,
) -> Result<(Page, bool), FetchError> {
    let mut request = RequestSpec {
        method: "GET".to_string(),
        url: address.to_string(),
        body: None,
        content_type: None,
    };
    let mut shown: Option<String> = None;
    let mut last: Option<(Page, bool)> = None;

    for sent_on in 0..=cfg.rounds {
        let loaded = net::load(jar, deadline, &request, cfg, agent).await?;
        let raw = decode_body(&loaded.body, loaded.charset.as_deref());
        if (loaded.kind != "text/html" && loaded.kind != "application/xhtml+xml")
            || raw.trim().is_empty()
        {
            let url = shown.clone().unwrap_or_else(|| loaded.url.clone());
            return Ok((
                Page {
                    url,
                    title: String::new(),
                    text: raw,
                },
                false,
            ));
        }
        let (title, text) = markdown::page_text(&raw, &loaded.url);
        let scripted = raw.to_ascii_lowercase().contains("<script");
        let sparse =
            scripted && text.chars().count() < SPARSE && markdown::links(&raw) < SPARSE_LINKS;
        let page = Page {
            url: shown.clone().unwrap_or_else(|| loaded.url.clone()),
            title,
            text,
        };

        let done = !page.text.is_empty() || sent_on == cfg.rounds || !scripted;
        last = Some((page, sparse));
        if done {
            break;
        }
        let Some(step) = challenge::run_scripts(&loaded.url, &raw, cfg) else {
            break;
        };
        let Some(next_request) = challenge_request(jar, &loaded.url, step) else {
            break;
        };
        request = next_request;
        // Report the requested URL, not the bot check's.
        shown = shown.or_else(|| Some(loaded.url.clone()));
    }

    last.ok_or_else(|| FetchError::Unreadable("could not load the page".to_string()))
}

fn challenge_request(jar: &mut Jar, address: &str, step: ChallengeStep) -> Option<RequestSpec> {
    let target = net::resolve_target(address, &step.url)?;
    let site = Url::parse(address).ok()?;
    let target_url = Url::parse(&target).ok()?;
    if !matches!(target_url.scheme(), "http" | "https") {
        return None;
    }
    if target_url.host_str() != site.host_str() || target_url.port() != site.port() {
        return None;
    }
    if let Some(cookie) = &step.cookie {
        for pair in cookie.split(';') {
            let pair = pair.trim();
            if pair.is_empty() {
                continue;
            }
            let (name, value) = match pair.split_once('=') {
                Some((name, value)) => (name.trim(), value.trim()),
                None => (pair, ""),
            };
            if !name.is_empty() {
                jar.set(name, value);
            }
        }
    }
    Some(RequestSpec {
        method: step.method,
        url: target,
        body: step.body,
        content_type: step.kind,
    })
}

/// Decode a response body: the declared charset, UTF-8, or Windows-1252 as the last resort.
pub(crate) fn decode_body(body: &[u8], charset: Option<&str>) -> String {
    if let Some(charset) = charset {
        if let Some(encoding) = encoding_rs::Encoding::for_label(charset.trim().as_bytes()) {
            return encoding.decode(body).0.into_owned();
        }
        return String::from_utf8_lossy(body).into_owned();
    }
    encoding_rs::WINDOWS_1252.decode(body).0.into_owned()
}
