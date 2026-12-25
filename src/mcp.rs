//! MCP server: JSON-RPC 2.0 over stdio (newline-delimited) or Streamable HTTP at :8080/mcp.
//!
//! Serves exactly two tools: \`search\` and \`fetch\`. Unknown methods get JSON-RPC error -32601.
//! The protocol layer is hand-written so the wire behaviour matches the original server.py
//! (error codes, notification handling, HTTP status codes, origin checks).

use std::sync::Arc;
use std::time::Instant;

use serde_json::{Map, Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::{Mutex, Semaphore};

use crate::fetch::{self, FetchConfig};
use crate::pages::{PAGE_CHARACTERS, PageCache, page_part};
use crate::search::{self, DEFAULT_LIMIT, MAX_LIMIT, SearchCache, SearchConfig};

pub const PROTOCOL_VERSION: &str = "2025-11-25";
pub const SERVER_NAME: &str = "sharpsight";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const HTTP_PORT: u16 = 8080;
const MAX_BODY: usize = 1 << 20;
const CONCURRENT_CALLS: usize = 4;

/// Shared server state for both transports.
pub struct App {
    pub fetch_config: FetchConfig,
    pub search_config: SearchConfig,
    pub cache: Mutex<PageCache>,
    pub search_cache: Mutex<SearchCache>,
    pub work: Semaphore,
    pub page_characters: usize,
}

impl App {
    pub fn new(fetch_config: FetchConfig, search_config: SearchConfig) -> Self {
        Self {
            fetch_config,
            search_config,
            cache: Mutex::new(PageCache::new(crate::pages::KEPT_PAGES)),
            search_cache: Mutex::new(SearchCache::new()),
            work: Semaphore::new(CONCURRENT_CALLS),
            page_characters: PAGE_CHARACTERS,
        }
    }
}

/// The two tool definitions, kept tiny like the original's.
pub fn tools() -> Value {
    json!([
        {
            "name": "search",
            "description": "Search the web. Returns the title, URL and snippet of each result. Use fetch to read a page.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Search query"},
                    "limit": {"type": "number", "description": format!("Maximum number of results (default {DEFAULT_LIMIT}, at most {MAX_LIMIT})")}
                },
                "required": ["query"]
            },
            "annotations": {"readOnlyHint": true, "openWorldHint": true}
        },
        {
            "name": "fetch",
            "description": "Fetch a web page as Markdown. Reads pages that other fetch tools often can't, such as Reddit and sites behind bot checks. Long pages are split into chunks; to continue, pass the offset given at the end of the previous chunk.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": {"type": "string", "description": "http or https URL"},
                    "offset": {"type": "number", "description": "Character offset to start from (default 0)"}
                },
                "required": ["url"]
            },
            "annotations": {"readOnlyHint": true, "openWorldHint": true}
        }
    ])
}

fn number(value: Option<&Value>, default: i64) -> i64 {
    match value {
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                i
            } else if let Some(f) = n.as_f64() {
                if f.is_finite() {
                    f.trunc() as i64
                } else {
                    default
                }
            } else {
                default
            }
        }
        _ => default,
    }
}

async fn page_part_for(app: &App, address: &str, offset: i64) -> Result<String, String> {
    let mut page = if offset > 0 {
        app.cache.lock().await.get(address)
    } else {
        None
    };
    if page.is_none() {
        let fetched = fetch::fetch(address, &app.fetch_config)
            .await
            .map_err(|e| e.to_string())?;
        app.cache
            .lock()
            .await
            .insert(address.to_string(), fetched.clone());
        page = Some(fetched);
    }
    let page = page.expect("page was just fetched");
    Ok(page_part(&page, offset, app.page_characters))
}

/// Run one tool. Returns the text content, or an error message for the agent.
pub async fn call_tool(
    app: &App,
    name: &str,
    arguments: &Map<String, Value>,
) -> Result<String, String> {
    match name {
        "search" => {
            let query = arguments
                .get("query")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if query.is_empty() {
                return Err("The query is empty".to_string());
            }
            let limit = number(arguments.get("limit"), DEFAULT_LIMIT as i64)
                .clamp(1, MAX_LIMIT as i64) as usize;
            if let Some(answer) = app
                .search_cache
                .lock()
                .await
                .get(query, limit, Instant::now())
            {
                return Ok(answer);
            }
            let answer = search::search(query, limit, &app.search_config).await?;
            app.search_cache
                .lock()
                .await
                .insert(query, limit, answer.clone(), Instant::now());
            Ok(answer)
        }
        "fetch" => {
            let address = arguments
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let offset = number(arguments.get("offset"), 0);
            page_part_for(app, address, offset).await
        }
        other => Err(format!("Unknown tool: {other}")),
    }
}

fn ok_response(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error_response(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// Handle one JSON-RPC message. Returns None for notifications (messages without an id).
pub async fn handle_message(app: &App, text: &str) -> Option<Value> {
    let message: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return Some(error_response(Value::Null, -32700, "Parse error")),
    };
    let Some(object) = message.as_object() else {
        return Some(error_response(Value::Null, -32600, "Invalid Request"));
    };
    // Notifications (no id, or "id": null) get no response, like the original.
    let id = match object.get("id") {
        None | Some(Value::Null) => return None,
        Some(id) => id.clone(),
    };
    let params = object.get("params").and_then(Value::as_object);
    let method = object.get("method").and_then(Value::as_str);
    Some(match method {
        Some("initialize") => {
            let version = params
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str)
                .unwrap_or(PROTOCOL_VERSION);
            ok_response(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": SERVER_NAME, "version": VERSION}
                }),
            )
        }
        Some("ping") => ok_response(id, json!({})),
        Some("tools/list") => ok_response(id, json!({"tools": tools()})),
        Some("tools/call") => {
            let name = params
                .and_then(|p| p.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let arguments = params
                .and_then(|p| p.get("arguments"))
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let _permit = app.work.acquire().await;
            let result = match call_tool(app, name, &arguments).await {
                Ok(text) => json!({"content": [{"type": "text", "text": text}]}),
                Err(message) => {
                    json!({"content": [{"type": "text", "text": message}], "isError": true})
                }
            };
            ok_response(id, result)
        }
        _ => error_response(id, -32601, "Method not found"),
    })
}

/// Serve MCP over stdio: one JSON message per line in, one per line out. In-flight calls finish
/// after stdin reaches EOF.
pub async fn serve_stdio(app: Arc<App>) -> std::io::Result<()> {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let stdout = Arc::new(Mutex::new(tokio::io::stdout()));
    let mut tasks = tokio::task::JoinSet::new();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let app = Arc::clone(&app);
        let stdout = Arc::clone(&stdout);
        tasks.spawn(async move {
            if let Some(response) = handle_message(&app, &line).await {
                let mut out = stdout.lock().await;
                let _ = out.write_all(format!("{response}\n").as_bytes()).await;
                let _ = out.flush().await;
            }
        });
    }
    while tasks.join_next().await.is_some() {}
    Ok(())
}

/// Serve MCP over Streamable HTTP on \`addr\` (\`/mcp\`, POST only, localhost origins only).
pub async fn serve_http(app: Arc<App>, addr: &str) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    eprintln!("sharpsight-mcp: listening on http://{addr}/mcp");
    loop {
        let (stream, _) = listener.accept().await?;
        let app = Arc::clone(&app);
        tokio::spawn(async move {
            let _ = handle_http(stream, app).await;
        });
    }
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

/// Hostname of an Origin header, lowercased, without port (None if absent or unparsable).
fn origin_host(origin: &str) -> Option<String> {
    let origin = origin.trim().to_ascii_lowercase();
    let authority = match origin.split_once("://") {
        Some((_, rest)) => rest,
        None => return None,
    };
    let authority = authority.split('/').next().unwrap_or("");
    if authority.is_empty() {
        return None;
    }
    let host = if let Some(rest) = authority.strip_prefix('[') {
        rest.split(']').next().unwrap_or("").to_string()
    } else {
        authority.split(':').next().unwrap_or("").to_string()
    };
    Some(host)
}

fn origin_allowed(origin: &str) -> bool {
    matches!(
        origin_host(origin).as_deref(),
        Some("localhost" | "127.0.0.1" | "::1")
    )
}

async fn send_http(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: Option<&str>,
    allow: Option<&str>,
    body: Option<&str>,
) -> std::io::Result<()> {
    let body = body.unwrap_or("");
    let mut head = format!("HTTP/1.1 {status} {reason}\r\n");
    if let Some(content_type) = content_type {
        head.push_str(&format!("content-type: {content_type}\r\n"));
    }
    if let Some(allow) = allow {
        head.push_str(&format!("allow: {allow}\r\n"));
    }
    // A rejected request's body may still be in flight; closing keeps the stream unambiguous.
    head.push_str("connection: close\r\n");
    head.push_str(&format!("content-length: {}\r\n\r\n", body.len()));
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.shutdown().await
}

async fn handle_http(mut stream: TcpStream, app: Arc<App>) -> std::io::Result<()> {
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(position) = find_header_end(&buffer) {
            break position;
        }
        if buffer.len() > 64 * 1024 {
            return send_http(&mut stream, 400, "Bad Request", None, None, None).await;
        }
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Ok(());
        }
        buffer.extend_from_slice(&chunk[..read]);
    };

    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut request_parts = request_line.split_whitespace();
    let method = request_parts.next().unwrap_or("").to_string();
    let target = request_parts.next().unwrap_or("").to_string();
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let header = |name: &str| {
        headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };

    // Origin and path checks come first, like the original Handler.allowed().
    if target.split('?').next().unwrap_or("") != "/mcp" {
        return send_http(&mut stream, 404, "Not Found", None, None, None).await;
    }
    let origin = header("origin").unwrap_or("http://localhost");
    if !origin_allowed(origin) {
        return send_http(&mut stream, 403, "Forbidden", None, None, None).await;
    }
    if method != "POST" {
        return send_http(
            &mut stream,
            405,
            "Method Not Allowed",
            None,
            Some("POST"),
            None,
        )
        .await;
    }
    let length: usize = header("content-length")
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0);
    if length == 0 || length > MAX_BODY {
        return send_http(&mut stream, 400, "Bad Request", None, None, None).await;
    }
    let mut body = buffer[header_end + 4..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(length);

    let text = String::from_utf8_lossy(&body).to_string();
    match handle_message(&app, &text).await {
        None => send_http(&mut stream, 202, "Accepted", None, None, None).await,
        Some(response) => {
            let serialized = response.to_string();
            let id_is_null = response.get("id").map(Value::is_null).unwrap_or(true);
            let status = if id_is_null {
                (400, "Bad Request")
            } else {
                (200, "OK")
            };
            send_http(
                &mut stream,
                status.0,
                status.1,
                Some("application/json"),
                None,
                Some(&serialized),
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::new(FetchConfig::default(), SearchConfig::default())
    }

    async fn request(app: &App, message: Value) -> Option<Value> {
        handle_message(app, &message.to_string()).await
    }

    fn text(result: &Value) -> String {
        result["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .to_string()
    }

    async fn call(app: &App, name: &str, arguments: Value) -> Value {
        let response = request(app, json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": arguments}})).await.unwrap();
        response["result"].clone()
    }

    #[tokio::test]
    async fn protocol_messages() {
        let app = app();
        let initialized = request(&app, json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}})).await.unwrap();
        assert_eq!(initialized["result"]["protocolVersion"], "2025-11-25");
        assert_eq!(initialized["result"]["serverInfo"]["name"], "sharpsight");
        assert_eq!(initialized["result"]["capabilities"], json!({"tools": {}}));
        assert_eq!(
            request(
                &app,
                json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
            )
            .await,
            None,
            "notifications get no response"
        );
        assert_eq!(
            request(
                &app,
                json!({"jsonrpc": "2.0", "id": "a", "method": "server/discover"})
            )
            .await
            .unwrap()["error"]["code"],
            -32601
        );
        assert_eq!(
            request(&app, json!({"jsonrpc": "2.0", "id": 0, "method": "ping"}))
                .await
                .unwrap(),
            json!({"jsonrpc": "2.0", "id": 0, "result": {}})
        );
        assert_eq!(
            handle_message(&app, "{").await.unwrap()["error"]["code"],
            -32700
        );
        assert_eq!(
            handle_message(&app, "[]").await.unwrap()["error"]["code"],
            -32600
        );
    }

    #[tokio::test]
    async fn tool_definitions() {
        let app = app();
        let tools = request(
            &app,
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        )
        .await
        .unwrap()["result"]["tools"]
            .clone();
        let names: Vec<&str> = tools
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["search", "fetch"]);
        assert_eq!(tools[0]["inputSchema"]["required"], json!(["query"]));
        assert_eq!(
            tools[1]["inputSchema"]["properties"]["offset"]["type"],
            "number"
        );
        let result = call(&app, "delete", json!({})).await;
        assert_eq!(text(&json!({"result": result})), "Unknown tool: delete");
        assert_eq!(result["isError"], true);
    }

    #[tokio::test]
    async fn empty_query_is_a_tool_error_without_network() {
        let result = call(&app(), "search", json!({"query": "  "})).await;
        assert_eq!(
            text(&json!({"result": result.clone()})),
            "The query is empty"
        );
        assert_eq!(result["isError"], true);
    }

    #[tokio::test]
    async fn bang_shortcut_is_rejected() {
        let result = call(&app(), "search", json!({"query": "!! rust"})).await;
        assert_eq!(
            text(&json!({"result": result.clone()})),
            "\"!!\" shortcuts are not supported. Remove \"!!\" from the query"
        );
        assert_eq!(result["isError"], true);
    }

    #[tokio::test]
    async fn fetch_rejects_non_http_urls() {
        let result = call(&app(), "fetch", json!({"url": "file:///etc/passwd"})).await;
        assert_eq!(
            text(&json!({"result": result.clone()})),
            "not an http(s) URL: file:///etc/passwd"
        );
        assert_eq!(result["isError"], true);
        let result = call(&app(), "fetch", json!({"url": "http://192.168.1.1/"})).await;
        assert_eq!(
            text(&json!({"result": result.clone()})),
            "192.168.1.1 is not a public address"
        );
        assert_eq!(result["isError"], true);
    }

    #[test]
    fn numbers_and_origin_hosts() {
        assert_eq!(number(Some(&json!(3.9)), 0), 3);
        assert_eq!(number(Some(&json!(true)), 7), 7);
        assert_eq!(number(Some(&json!("5")), 7), 7);
        assert_eq!(number(None, 8), 8);
        assert!(origin_allowed("http://localhost:3000"));
        assert!(origin_allowed("https://127.0.0.1"));
        assert!(origin_allowed("http://[::1]:8080"));
        assert!(!origin_allowed("https://site.example"));
        assert!(!origin_allowed("null"));
    }
}
