//! HTTP loading with an SSRF guard: resolve, check the address is public, pin the connection
//! to that address, follow redirects manually and check every hop.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use url::Url;
use wreq_util::Emulation;

use crate::fetch::{BOT_CHECKS, FetchConfig, FetchError, REFUSALS};

pub(crate) struct Loaded {
    pub url: String,
    pub kind: String,
    pub charset: Option<String>,
    pub body: Vec<u8>,
}

/// A request the fetch pipeline wants to send.
#[derive(Debug, Clone)]
pub struct RequestSpec {
    pub method: String,
    pub url: String,
    pub body: Option<String>,
    pub content_type: Option<String>,
}

/// Cookies collected from responses and solved bot checks, sent as one Cookie header.
#[derive(Debug, Default, Clone)]
pub struct Jar {
    cookies: Vec<(String, String)>,
}

impl Jar {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, name: &str, value: &str) {
        if let Some(existing) = self.cookies.iter_mut().find(|(key, _)| key == name) {
            existing.1 = value.to_string();
        } else {
            self.cookies.push((name.to_string(), value.to_string()));
        }
    }

    pub fn header(&self) -> Option<String> {
        if self.cookies.is_empty() {
            None
        } else {
            Some(
                self.cookies
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("; "),
            )
        }
    }

    fn store_from_headers(&mut self, headers: &wreq::header::HeaderMap) {
        for value in headers.get_all("set-cookie").iter() {
            let Ok(raw) = value.to_str() else { continue };
            let first = raw.split(';').next().unwrap_or("").trim();
            if let Some((name, val)) = first.split_once('=') {
                let name = name.trim();
                if !name.is_empty() {
                    self.set(name, val.trim());
                }
            }
        }
    }
}

/// Whether an IP address is globally routable (the guard that keeps fetches off localhost and
/// private networks). IPv4-mapped IPv6 and NAT64 addresses are checked by their IPv4 address.
pub fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => public_v6(v6),
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    if a == 0 || a == 10 || a == 127 || a >= 224 {
        return false;
    }
    // 100.64.0.0/10 carrier-grade NAT.
    if a == 100 && (b & 0xc0) == 64 {
        return false;
    }
    if a == 169 && b == 254 {
        return false;
    }
    if a == 172 && (16..=31).contains(&b) {
        return false;
    }
    if a == 192 && b == 0 && (c == 0 || c == 2) {
        return false;
    }
    if a == 192 && b == 168 {
        return false;
    }
    // 198.18.0.0/15 benchmarking, 198.51.100.0/24 and 203.0.113.0/24 documentation.
    if a == 198 && (b == 18 || b == 19) {
        return false;
    }
    if (a == 198 && b == 51 && c == 100) || (a == 203 && b == 0 && c == 113) {
        return false;
    }
    true
}

fn public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return public_v4(v4);
    }
    let seg = ip.segments();
    // 64:ff9b::/96 well-known NAT64 prefix embeds an IPv4 address.
    if seg[0] == 0x0064 && seg[1] == 0xff9b && seg[2..6] == [0, 0, 0, 0] {
        let embedded = Ipv4Addr::new(
            (seg[6] >> 8) as u8,
            seg[6] as u8,
            (seg[7] >> 8) as u8,
            seg[7] as u8,
        );
        return public_v4(embedded);
    }
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
        return false;
    }
    // fe80::/10 link-local, fc00::/7 unique-local, fec0::/10 site-local.
    if (seg[0] & 0xffc0) == 0xfe80 || (seg[0] & 0xfe00) == 0xfc00 || (seg[0] & 0xffc0) == 0xfec0 {
        return false;
    }
    // 100::/64 discard, 2001:db8::/32 documentation.
    if seg[0] == 0x0100 && seg[1] == 0 && seg[2] == 0 && seg[3] == 0 {
        return false;
    }
    if seg[0] == 0x2001 && seg[1] == 0x0db8 {
        return false;
    }
    // 6to4 embeds IPv4 in 2002::/16.
    if seg[0] == 0x2002 {
        let embedded = Ipv4Addr::new(
            (seg[1] >> 8) as u8,
            seg[1] as u8,
            (seg[2] >> 8) as u8,
            seg[2] as u8,
        );
        return public_v4(embedded);
    }
    // 2001::/23 IETF protocol assignments (Teredo, benchmarking, ORCHID, ...).
    if seg[0] == 0x2001 && seg[1] < 0x0200 {
        return false;
    }
    // Only 2000::/3 is global unicast.
    (seg[0] & 0xe000) == 0x2000
}

/// The absolute URL that \`address\` leads to from \`base\`, or None if it isn't a valid URL.
pub fn resolve_target(base: &str, address: &str) -> Option<String> {
    let base = Url::parse(base).ok()?;
    Some(base.join(address).ok()?.to_string())
}

fn debug_net(message: impl std::fmt::Display) {
    if std::env::var_os("SHARP_SEARCH_DEBUG").is_some() {
        eprintln!("sharp-search net: {message}");
    }
}

/// Resolve through DNS-over-HTTPS JSON APIs at fixed IP endpoints. Used only when the system
/// resolver fails; the answers go through the same public-IP check as any other address.
async fn resolve_doh(host: &str, port: u16) -> Option<Vec<SocketAddr>> {
    let query = url::form_urlencoded::byte_serialize(host.as_bytes()).collect::<String>();
    let endpoints = [
        format!("https://1.1.1.1/dns-query?name={query}&type=A"),
        format!("https://8.8.8.8/resolve?name={query}&type=A"),
    ];
    for url in endpoints {
        let Ok(client) = wreq::Client::builder()
            .emulation(Emulation::Chrome143)
            .timeout(Duration::from_secs(5))
            .connect_timeout(Duration::from_secs(4))
            .no_proxy()
            .build()
        else {
            continue;
        };
        let Ok(response) = client
            .get(&url)
            .header("accept", "application/dns-json")
            .send()
            .await
        else {
            continue;
        };
        if !response.status().is_success() {
            continue;
        }
        let Ok(text) = response.text().await else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let mut addrs: Vec<SocketAddr> = Vec::new();
        for answer in value
            .get("Answer")
            .and_then(|a| a.as_array())
            .into_iter()
            .flatten()
        {
            let kind = answer.get("type").and_then(|t| t.as_u64()).unwrap_or(0);
            let data = answer.get("data").and_then(|d| d.as_str()).unwrap_or("");
            if kind == 1 || kind == 28 {
                if let Ok(ip) = data.parse::<IpAddr>() {
                    addrs.push(SocketAddr::new(ip, port));
                }
            }
        }
        if !addrs.is_empty() {
            return Some(addrs);
        }
    }
    None
}

struct Pinned {
    /// Host as written in the URL, for pinning and messages.
    host: String,
    host_is_ip: bool,
    addr: SocketAddr,
}

async fn resolve_pinned(address: &str, cfg: &FetchConfig) -> Result<Pinned, FetchError> {
    let invalid = || FetchError::unreadable(format!("not an http(s) URL: {address}"));
    // Reject empty authorities such as "http:///path" before the URL parser normalizes them into a host.
    let has_authority = address
        .split_once("://")
        .map(|(_, rest)| !rest.is_empty() && !rest.starts_with(['/', '?', '#']))
        .unwrap_or(false);
    if !has_authority {
        return Err(invalid());
    }
    let url = Url::parse(address).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(invalid());
    }
    let Some(host) = url.host_str().map(str::to_string) else {
        return Err(invalid());
    };
    let Some(port) = url.port_or_known_default() else {
        return Err(invalid());
    };
    let bare_host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    let host_is_ip = bare_host.parse::<IpAddr>().is_ok();
    let addrs: Vec<SocketAddr> = if let Ok(ip) = bare_host.parse::<IpAddr>() {
        vec![SocketAddr::new(ip, port)]
    } else {
        // The system resolver can be slow or flaky (especially on Windows CI); try twice, then
        // fall back to DNS-over-HTTPS at fixed IP endpoints (no system DNS needed for those).
        let mut resolved: Option<Vec<SocketAddr>> = None;
        for _ in 0..2 {
            match tokio::time::timeout(
                Duration::from_secs(4),
                tokio::net::lookup_host((bare_host.as_str(), port)),
            )
            .await
            {
                Ok(Ok(found)) => {
                    let found: Vec<SocketAddr> = found.collect();
                    if !found.is_empty() {
                        debug_net(format!("resolved {bare_host}:{port} -> {found:?}"));
                        resolved = Some(found);
                        break;
                    }
                }
                Ok(Err(error)) => debug_net(format!("lookup {bare_host} failed: {error}")),
                Err(_) => debug_net(format!("lookup {bare_host} timed out")),
            }
        }
        match resolved {
            Some(found) => found,
            None => match resolve_doh(&bare_host, port).await {
                Some(found) => {
                    debug_net(format!("resolved {bare_host} via DoH -> {found:?}"));
                    found
                }
                None => {
                    return Err(FetchError::unreadable(format!(
                        "could not resolve {bare_host}"
                    )));
                }
            },
        }
    };
    // Containers often have no IPv6 route; prefer IPv4 like the original.
    let Some(chosen) = addrs.iter().min_by_key(|a| u8::from(a.is_ipv6())).copied() else {
        return Err(FetchError::unreadable(format!(
            "could not resolve {bare_host}"
        )));
    };
    let allowed =
        cfg.allow_private || cfg.test_allowed_ip == Some(chosen.ip()) || public_ip(chosen.ip());
    if !allowed {
        return Err(FetchError::unreadable(format!(
            "{bare_host} is not a public address"
        )));
    }
    Ok(Pinned {
        host: bare_host,
        host_is_ip,
        addr: chosen,
    })
}

fn map_request_error(error: wreq::Error) -> FetchError {
    if error.is_timeout() {
        return FetchError::unreadable("could not load the page: timed out");
    }
    let text = error.to_string();
    let text = text.split(". See ").next().unwrap_or("").trim().to_string();
    if text.to_ascii_lowercase().contains("timed out")
        || text.to_ascii_lowercase().contains("timeout")
    {
        return FetchError::unreadable("could not load the page: timed out");
    }
    FetchError::unreadable(format!("could not load the page: {text}"))
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

pub(crate) fn check_blocked(status: u16, body: &[u8], cfg: &FetchConfig) -> Result<(), FetchError> {
    if cfg.fallbacks {
        if REFUSALS.contains(&status) {
            return Err(FetchError::blocked(format!(
                "could not load the page: HTTP {status}"
            )));
        }
        if BOT_CHECKS.iter().any(|mark| contains(body, mark)) {
            return Err(FetchError::blocked(
                "could not load the page: blocked by a bot check",
            ));
        }
    }
    Ok(())
}

/// Charset from the Content-Type header, or UTF-8 when the body is valid UTF-8 (or ends mid-character
/// after truncation). None means fall back to Windows-1252.
fn charset_of(content_type: Option<&str>, body: &[u8]) -> Option<String> {
    if let Some(content_type) = content_type {
        for part in content_type.split(';').skip(1) {
            let part = part.trim();
            if let Some((name, value)) = part.split_once('=') {
                if name.trim().eq_ignore_ascii_case("charset") {
                    let label = value.trim().trim_matches('"').trim();
                    if let Some(encoding) = encoding_rs::Encoding::for_label(label.as_bytes()) {
                        return Some(encoding.name().to_ascii_lowercase());
                    }
                }
            }
        }
    }
    match std::str::from_utf8(body) {
        Ok(_) => Some("utf-8".to_string()),
        Err(error) if error.error_len().is_none() => Some("utf-8".to_string()),
        Err(_) => None,
    }
}

/// Load one URL, following up to \`max_redirects\` redirects with every target checked.
pub(crate) async fn load(
    jar: &mut Jar,
    deadline: Instant,
    request: &RequestSpec,
    cfg: &FetchConfig,
    agent: Option<&str>,
) -> Result<Loaded, FetchError> {
    let mut method = request.method.to_ascii_uppercase();
    let mut address = request.url.clone();
    let mut body = request.body.clone();
    let mut content_type = request.content_type.clone();

    for _ in 0..=cfg.max_redirects {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(FetchError::unreadable("could not load the page: timed out"));
        }
        let pinned = match tokio::time::timeout(remaining, resolve_pinned(&address, cfg)).await {
            Ok(Ok(pinned)) => pinned,
            Ok(Err(error)) => return Err(error),
            Err(_) => return Err(FetchError::unreadable("could not load the page: timed out")),
        };

        let mut builder = wreq::Client::builder()
            .redirect(wreq::redirect::Policy::none())
            .timeout(remaining)
            .connect_timeout(remaining.min(Duration::from_secs(20)))
            .no_proxy()
            .gzip(true)
            .brotli(true)
            .deflate(true)
            .zstd(true);
        if agent.is_none() {
            builder = builder.emulation(Emulation::Safari26);
        }
        if !pinned.host_is_ip {
            // Traffic goes to the checked address; the URI keeps its own port.
            builder = builder.resolve(pinned.host.clone(), pinned.addr);
        }
        let client = builder.build().map_err(map_request_error)?;

        let http_method = wreq::Method::from_bytes(method.as_bytes())
            .map_err(|_| FetchError::unreadable(format!("not an http(s) URL: {address}")))?;
        let mut req = client.request(http_method, &address);
        if let Some(agent) = agent {
            req = req.header("user-agent", agent);
        }
        if let Some(content_type) = &content_type {
            req = req.header("content-type", content_type);
        }
        if let Some(cookie) = jar.header() {
            req = req.header("cookie", cookie);
        }
        if let Some(body) = &body {
            req = req.body(body.clone());
        }
        let response = req
            .timeout(remaining)
            .send()
            .await
            .map_err(map_request_error)?;
        let status = response.status().as_u16();
        let location = response
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let content_type_header = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);

        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if let Some(location) = location {
                jar.store_from_headers(response.headers());
                drop(response);
                address = resolve_target(&address, &location).unwrap_or(location);
                if status == 303 || (method == "POST" && (status == 301 || status == 302)) {
                    method = "GET".to_string();
                    body = None;
                    content_type = None;
                }
                continue;
            }
        }

        jar.store_from_headers(response.headers());
        check_blocked(status, &[], cfg)?;
        if status >= 400 {
            return Err(FetchError::unreadable(format!(
                "could not load the page: HTTP {status}"
            )));
        }
        let kind = content_type_header
            .as_deref()
            .unwrap_or("text/html")
            .split(';')
            .next()
            .unwrap_or("text/html")
            .trim()
            .to_ascii_lowercase();
        let kind = if kind.is_empty() {
            "text/html".to_string()
        } else {
            kind
        };
        if !(kind.starts_with("text/")
            || kind.ends_with("json")
            || kind.ends_with("xml")
            || kind.ends_with("javascript"))
        {
            return Err(FetchError::unreadable(format!("not a text page: {kind}")));
        }

        let mut body_bytes: Vec<u8> = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(map_request_error)?;
            let room = cfg.max_bytes.saturating_sub(body_bytes.len());
            if room == 0 {
                break;
            }
            let take = room.min(chunk.len());
            body_bytes.extend_from_slice(&chunk[..take]);
            if body_bytes.len() >= cfg.max_bytes {
                break;
            }
        }
        check_blocked(status, &body_bytes, cfg)?;
        let charset = charset_of(content_type_header.as_deref(), &body_bytes);
        return Ok(Loaded {
            url: address,
            kind,
            charset,
            body: body_bytes,
        });
    }

    Err(FetchError::unreadable(
        "could not load the page: too many redirects",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_public_ips() {
        for ip in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "192.0.2.10",
            "198.18.0.1",
            "::1",
            "::",
            "::ffff:127.0.0.1",
            "fe80::1",
            "fc00::1",
            "ff02::1",
            "64:ff9b::7f00:1",
            "64:ff9b::a9fe:a9fe",
            "2001:db8::1",
            "2001::1",
        ] {
            assert!(!public_ip(ip.parse().unwrap()), "{ip} should be non-public");
        }
    }

    #[test]
    fn accepts_public_ips() {
        for ip in [
            "93.184.215.14",
            "8.8.8.8",
            "2606:4700:4700::1111",
            "::ffff:8.8.8.8",
            "64:ff9b::808:808",
        ] {
            assert!(public_ip(ip.parse().unwrap()), "{ip} should be public");
        }
    }

    #[test]
    fn resolves_relative_links() {
        assert_eq!(
            resolve_target("https://site.test/a/b", "../c#x").as_deref(),
            Some("https://site.test/c#x")
        );
        assert_eq!(
            resolve_target("https://site.test/a", "//other.test/x").as_deref(),
            Some("https://other.test/x")
        );
        assert_eq!(resolve_target("not a url", "x"), None);
    }

    #[test]
    fn charset_from_header_or_sniffing() {
        assert_eq!(
            charset_of(Some("text/html; charset=ISO-8859-1"), b"x").as_deref(),
            Some("windows-1252")
        );
        assert_eq!(
            charset_of(Some("text/html"), "héllo".as_bytes()).as_deref(),
            Some("utf-8")
        );
        assert_eq!(charset_of(Some("text/html"), &[0xff, 0xfe, 0xfd]), None);
    }

    #[test]
    fn jar_collects_cookies() {
        let mut jar = Jar::new();
        jar.store_from_headers(&{
            let mut h = wreq::header::HeaderMap::new();
            h.append("set-cookie", "a=1; Path=/; HttpOnly".parse().unwrap());
            h.append("set-cookie", "b=2".parse().unwrap());
            h
        });
        assert_eq!(jar.header().as_deref(), Some("a=1; b=2"));
        jar.set("a", "3");
        assert_eq!(jar.header().as_deref(), Some("a=3; b=2"));
    }
}
