//! Last-resort fallback: when a page is blocked or fails with an HTTP error, read the closest
//! snapshot from the Internet Archive's Wayback Machine and report it with a clear note.

use std::time::{Duration, Instant};

use serde_json::Value;
use wreq_util::Emulation;

use crate::fetch::{FetchConfig, FetchError, Page};

/// At most three archive lookups run at once, so a burst of blocked pages does not trip the
/// archive's rate limits.
static ARCHIVE_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);

/// Wait for a free archive lookup slot (held for the availability query and snapshot download).
pub(crate) async fn acquire() -> tokio::sync::SemaphorePermit<'static> {
    ARCHIVE_SLOTS
        .acquire()
        .await
        .expect("archive semaphore is never closed")
}

/// Ask the Wayback availability API for the closest snapshot of `address`. Returns the snapshot URL
/// only when it is an https web.archive.org URL with status 200. Retries once after a short pause
/// because the availability API occasionally answers slowly or with an error under load.
pub(crate) async fn snapshot_url(address: &str, deadline: Instant) -> Option<String> {
    for attempt in 0..2 {
        if attempt > 0 {
            if deadline.saturating_duration_since(Instant::now()) <= Duration::from_millis(800) {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(700)).await;
        }
        if let Some(url) = try_snapshot(address, deadline).await {
            return Some(url);
        }
    }
    None
}

async fn try_snapshot(address: &str, deadline: Instant) -> Option<String> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return None;
    }
    let query: String = url::form_urlencoded::byte_serialize(address.as_bytes()).collect();
    let api = format!("https://archive.org/wayback/available?url={query}");
    let client = wreq::Client::builder()
        .emulation(Emulation::Chrome143)
        .timeout(remaining.min(Duration::from_secs(8)))
        .connect_timeout(remaining.min(Duration::from_secs(5)))
        .no_proxy()
        .build()
        .ok()?;
    let response = client
        .get(&api)
        .header("accept", "application/json")
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = response.text().await.ok()?;
    let value: Value = serde_json::from_str(&body).ok()?;
    let closest = value.pointer("/archived_snapshots/closest")?;
    let available = closest
        .get("available")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let status = closest.get("status").and_then(Value::as_str).unwrap_or("");
    let url = closest.get("url").and_then(Value::as_str)?;
    if !available || status != "200" {
        return None;
    }
    let url = url.replacen("http://", "https://", 1);
    if url.starts_with("https://web.archive.org/") {
        Some(url)
    } else {
        None
    }
}

/// The text prefix that tells the agent (and the user) the content is an archived copy.
pub(crate) fn archived_note(snapshot: &str) -> String {
    format!("> Archived copy from the Wayback Machine: {snapshot}\n\n")
}

/// Build the archived page: the requested URL stays the reported URL, the text is prefixed with a
/// note linking the snapshot.
pub(crate) fn archived_page(address: &str, snapshot: &str, mut page: Page) -> Page {
    page.url = address.to_string();
    page.text = format!("{}{}", archived_note(snapshot), page.text);
    page
}

/// Only blocked pages and plain HTTP failures are worth looking up in the archive; invalid URLs,
/// private addresses, DNS failures and timeouts are returned to the caller unchanged.
pub(crate) fn eligible(error: &FetchError) -> bool {
    match error {
        FetchError::Blocked(_) => true,
        FetchError::Unreadable(message) => message.starts_with("could not load the page: HTTP "),
    }
}

/// The archive is only used with fallbacks enabled, on real fetches (not the loopback test hooks).
pub(crate) fn allowed(cfg: &FetchConfig) -> bool {
    cfg.fallbacks && cfg.archive_fallback && cfg.test_allowed_ip.is_none() && !cfg.allow_private
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eligible_only_for_blocked_or_http_errors() {
        assert!(eligible(&FetchError::Blocked(
            "could not load the page: HTTP 403".into()
        )));
        assert!(eligible(&FetchError::Unreadable(
            "could not load the page: HTTP 503".into()
        )));
        for message in [
            "not an http(s) URL: ftp://x",
            "127.0.0.1 is not a public address",
            "could not resolve example.invalid",
            "could not load the page: timed out",
            "not a text page: image/png",
        ] {
            assert!(
                !eligible(&FetchError::Unreadable(message.into())),
                "{message}"
            );
        }
    }

    #[test]
    fn allowed_respects_flags_and_test_hooks() {
        assert!(allowed(&FetchConfig::default()));
        let mut cfg = FetchConfig::default();
        cfg.archive_fallback = false;
        assert!(!allowed(&cfg));
        cfg.archive_fallback = true;
        cfg.fallbacks = false;
        assert!(!allowed(&cfg));
        assert!(!allowed(&FetchConfig {
            test_allowed_ip: Some("127.0.0.1".parse().unwrap()),
            ..FetchConfig::default()
        }));
    }

    #[test]
    fn archived_page_keeps_requested_url_and_marks_the_copy() {
        let page = Page {
            url: "https://web.archive.org/web/2026/https://example.com/".into(),
            title: "Example".into(),
            text: "Hello".into(),
        };
        let snapshot = "https://web.archive.org/web/2026/https://example.com/";
        let archived = archived_page("https://example.com/", snapshot, page);
        assert_eq!(archived.url, "https://example.com/");
        assert_eq!(
            archived.text,
            format!("> Archived copy from the Wayback Machine: {snapshot}\n\nHello")
        );
    }
}
