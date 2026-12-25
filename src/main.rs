//! sharp-search — web search and page fetching MCP server. One binary, no browser, no Docker.
//!
//! Usage: sharp-search [--http] [--no-fallbacks]
//!   --http           MCP Streamable HTTP at http://0.0.0.0:8080/mcp instead of stdio
//!   --no-fallbacks   fetch a blocked page once as Safari; don't retry with link-preview agents
//!   --version, -V    print the version
//!   --help, -h       print this help
//!
//! Options: SEARXNG_URL (optional) queries that SearXNG instance for `search` instead of the
//! built-in DuckDuckGo, Bing and Wikipedia fan-out.

use std::process::ExitCode;
use std::sync::Arc;

use sharp_search::fetch::FetchConfig;
use sharp_search::mcp::{App, HTTP_PORT, VERSION, serve_http, serve_stdio};
use sharp_search::search::SearchConfig;

const USAGE: &str =
    "sharp-search — web search and page fetching MCP server. One binary, no browser, no Docker.

Usage: sharp-search [--http] [--no-fallbacks]

Options:
  --http           Serve MCP over Streamable HTTP at http://0.0.0.0:8080/mcp (default: stdio)
  --no-fallbacks   Don't retry a blocked page as link-preview user agents
  -V, --version    Print version
  -h, --help       Print help

Environment:
  SEARXNG_URL      Optional SearXNG base URL to use for search instead of the built-in engines
  RUST_LOG         Log level for diagnostics on stderr";

fn main() -> ExitCode {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("sharp-search: could not start the runtime: {error}");
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(run())
}

async fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut http = false;
    let mut fallbacks = true;
    for arg in &args {
        match arg.as_str() {
            "--http" => http = true,
            "--no-fallbacks" => fallbacks = false,
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("sharp-search {VERSION}");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("sharp-search: unknown option: {other}\n\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }

    let mut fetch_config = FetchConfig::default();
    fetch_config.fallbacks = fallbacks;
    let app = Arc::new(App::new(fetch_config, SearchConfig::from_env()));

    if http {
        let addr = format!("0.0.0.0:{HTTP_PORT}");
        if let Err(error) = serve_http(app, &addr).await {
            eprintln!("sharp-search: {error}");
            return ExitCode::FAILURE;
        }
    } else if let Err(error) = serve_stdio(app).await {
        eprintln!("sharp-search: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
