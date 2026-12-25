//! Offline integration tests: a local mock website stands in for the live web (port of test.py's
//! Fetching tests). The HTTP client is pinned to 127.0.0.1 only; redirects to other loopback
//! addresses are rejected by the guard.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use sharpsight::fetch::{FetchConfig, FetchError, fetch};

const BOT_CHECK: &str = r#"<form method="GET" action="/checked"><input type="hidden" name="solution"></form><script>document.cookie = "passed=1";document.addEventListener("DOMContentLoaded", async () => { const form = document.forms[0]; form.elements.namedItem("solution").value = await (async (e) => e + e)("ab"); form.requestSubmit() })</script>"#;

struct Site {
    port: u16,
}

impl Site {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock site");
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for incoming in listener.incoming() {
                let Ok(stream) = incoming else { continue };
                thread::spawn(move || {
                    let _ = handle_connection(stream, port);
                });
            }
        });
        Self { port }
    }

    fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

fn url_decode(value: &str) -> String {
    let mut out: Vec<u8> = Vec::new();
    let bytes = value.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    None => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn respond(stream: &mut TcpStream, status: u16, body: &[u8], kind: &str, location: Option<&str>) {
    let reason = match status {
        200 => "OK",
        302 => "Found",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Status",
    };
    let mut head = format!("HTTP/1.1 {status} {reason}\r\ncontent-type: {kind}\r\n");
    if let Some(location) = location {
        head.push_str(&format!("location: {location}\r\n"));
    }
    head.push_str(&format!(
        "content-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    ));
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn handle_connection(mut stream: TcpStream, port: u16) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let _method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("").to_string();
    let mut headers: HashMap<String, String> = HashMap::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let content_length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }

    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (target.clone(), String::new()),
    };
    let query_pairs: HashMap<String, Vec<String>> = {
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            map.entry(url_decode(key))
                .or_default()
                .push(url_decode(value));
        }
        map
    };
    let agent = headers.get("user-agent").cloned().unwrap_or_default();
    let cookie = headers.get("cookie").cloned().unwrap_or_default();

    match path.as_str() {
        "/hop" => respond(&mut stream, 302, b"", "text/html", Some("/page")),
        "/loop" => respond(&mut stream, 302, b"", "text/html", Some("/loop")),
        "/away" => respond(
            &mut stream,
            302,
            b"",
            "text/html",
            Some(&format!("http://127.0.0.2:{port}/page")),
        ),
        "/page" => respond(
            &mut stream,
            200,
            b"<title>Arrived</title><p>Arrived</p>",
            "text/html",
            None,
        ),
        "/checked" => {
            let solution_ok = query_pairs
                .get("solution")
                .map(|v| v.iter().any(|s| s == "abab"))
                .unwrap_or(false);
            if solution_ok && cookie.contains("passed=1") {
                respond(&mut stream, 200, b"<p>Welcome</p>", "text/html", None);
            } else {
                respond(&mut stream, 200, BOT_CHECK.as_bytes(), "text/html", None);
            }
        }
        "/shell" => {
            if agent.starts_with("Slackbot") {
                respond(
                    &mut stream,
                    200,
                    b"<p>Welcome to the page</p>",
                    "text/html",
                    None,
                );
            } else {
                let mut page = String::from("<nav>");
                for _ in 0..10 {
                    page.push_str(r#"<a href="/page">Page</a>"#);
                }
                page.push_str("</nav><p>Loading...</p><script></script>");
                respond(&mut stream, 200, page.as_bytes(), "text/html", None);
            }
        }
        "/splash" => {
            if agent.starts_with("Slackbot") {
                respond(
                    &mut stream,
                    200,
                    b"<p>Welcome to the page</p>",
                    "text/html",
                    None,
                );
            } else {
                respond(
                    &mut stream,
                    200,
                    b"<p>Checking</p><script></script>",
                    "text/html",
                    None,
                );
            }
        }
        "/anubis" => {
            if agent.contains("Mozilla") {
                respond(&mut stream, 200, br#"<script id="anubis_version">"v1"</script><p>Making sure you're not a bot!</p>"#, "text/html", None);
            } else {
                respond(&mut stream, 200, b"<p>Welcome</p>", "text/html", None);
            }
        }
        "/previews" => {
            if agent.starts_with("Slackbot") {
                respond(&mut stream, 200, b"<p>Welcome</p>", "text/html", None);
            } else {
                respond(&mut stream, 403, b"<p>Welcome</p>", "text/html", None);
            }
        }
        "/refused" => {
            if agent.contains("Safari") {
                respond(&mut stream, 403, b"", "text/html", None);
            } else {
                respond(&mut stream, 200, b"", "text/html", None);
            }
        }
        "/picture" => respond(&mut stream, 200, b"\x89PNG", "image/png", None),
        "/drip" => {
            let head = "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: 2000\r\nconnection: close\r\n\r\n";
            stream.write_all(head.as_bytes())?;
            stream.flush()?;
            for _ in 0..200 {
                thread::sleep(Duration::from_millis(100));
                if stream.write_all(b"<p>Drop</p>").is_err() {
                    break;
                }
                let _ = stream.flush();
            }
        }
        _ => respond(&mut stream, 404, b"<p>Not here</p>", "text/html", None),
    }
    Ok(())
}

fn cfg(_site: &Site) -> FetchConfig {
    FetchConfig {
        test_allowed_ip: Some("127.0.0.1".parse().unwrap()),
        archive_fallback: false,
        ..FetchConfig::default()
    }
}

#[tokio::test]
async fn page() {
    let site = Site::start();
    let page = fetch(&format!("{}/page", site.base()), &cfg(&site))
        .await
        .unwrap();
    assert_eq!(page.url, format!("{}/page", site.base()));
    assert_eq!(page.title, "Arrived");
    assert_eq!(page.text, "Arrived");
}

#[tokio::test]
async fn redirects_are_followed_and_checked() {
    let site = Site::start();
    let config = cfg(&site);
    let page = fetch(&format!("{}/hop", site.base()), &config)
        .await
        .unwrap();
    assert_eq!(page.url, format!("{}/page", site.base()));
    let error = fetch(&format!("{}/away", site.base()), &config)
        .await
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("127.0.0.2 is not a public address"),
        "{error}"
    );
    let error = fetch(&format!("{}/loop", site.base()), &config)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("too many redirects"), "{error}");
}

#[tokio::test]
async fn private_addresses_are_rejected_by_default() {
    let site = Site::start();
    let error = fetch(&format!("{}/page", site.base()), &FetchConfig::default())
        .await
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("127.0.0.1 is not a public address"),
        "{error}"
    );
}

#[tokio::test]
async fn bot_check_is_solved_by_the_embedded_sandbox() {
    let site = Site::start();
    let page = fetch(&format!("{}/checked", site.base()), &cfg(&site))
        .await
        .unwrap();
    assert_eq!(page.url, format!("{}/checked", site.base()));
    assert_eq!(page.title, "");
    assert_eq!(page.text, "Welcome");
}

#[tokio::test]
async fn short_page_with_links_is_not_a_bot_check() {
    let site = Site::start();
    let page = fetch(&format!("{}/shell", site.base()), &cfg(&site))
        .await
        .unwrap();
    assert_eq!(page.text, "Loading...");
}

#[tokio::test]
async fn short_page_without_links_retries_as_link_previews() {
    let site = Site::start();
    let page = fetch(&format!("{}/splash", site.base()), &cfg(&site))
        .await
        .unwrap();
    assert_eq!(page.text, "Welcome to the page");

    let mut no_fallbacks = cfg(&site);
    no_fallbacks.fallbacks = false;
    let page = fetch(&format!("{}/splash", site.base()), &no_fallbacks)
        .await
        .unwrap();
    assert_eq!(page.text, "Checking");
}

#[tokio::test]
async fn blocked_fetch_retries_as_link_previews() {
    let site = Site::start();
    let config = cfg(&site);
    for path in ["/anubis", "/previews"] {
        let page = fetch(&format!("{}{path}", site.base()), &config)
            .await
            .unwrap();
        assert_eq!(page.text, "Welcome", "{path}");
    }
    // /refused blocks Safari and returns empty pages to the other agents; the original refusal is raised.
    let error = fetch(&format!("{}/refused", site.base()), &config)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("HTTP 403"), "{error}");

    let mut no_fallbacks = cfg(&site);
    no_fallbacks.fallbacks = false;
    let page = fetch(&format!("{}/anubis", site.base()), &no_fallbacks)
        .await
        .unwrap();
    assert_eq!(page.text, "Making sure you're not a bot!");
    let error = fetch(&format!("{}/previews", site.base()), &no_fallbacks)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("HTTP 403"), "{error}");
}

#[tokio::test]
async fn slow_page_times_out() {
    let site = Site::start();
    let mut config = cfg(&site);
    config.timeout = Duration::from_secs(1);
    let error = fetch(&format!("{}/drip", site.base()), &config)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("timed out"), "{error}");
}

#[tokio::test]
async fn unreadable_pages() {
    let site = Site::start();
    let config = cfg(&site);
    let error = fetch(&format!("{}/missing", site.base()), &config)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("HTTP 404"), "{error}");
    let error = fetch(&format!("{}/picture", site.base()), &config)
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("not a text page: image/png"),
        "{error}"
    );
}

#[tokio::test]
async fn non_http_urls_are_rejected() {
    let config = FetchConfig::default();
    for address in [
        "file:///etc/passwd",
        "ftp://example.com/",
        "example.com",
        "http:///path",
        "http://example.com:99999/",
        "",
    ] {
        let error = fetch(address, &config).await.unwrap_err();
        assert!(
            error.to_string().contains("not an http(s) URL"),
            "{address}: {error}"
        );
    }
}

#[test]
fn error_display_is_the_message() {
    let error = FetchError::Unreadable("could not load the page: HTTP 500".into());
    assert_eq!(error.to_string(), "could not load the page: HTTP 500");
}
