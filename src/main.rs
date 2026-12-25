//! Sharpsight — web search and page fetching MCP server. One binary, no browser, no Docker.
//!
//! Usage: sharpsight [--http] [--port <PORT>] [--no-fallbacks] [--no-archive] [--searxng-url <URL>]
//!   --http             MCP Streamable HTTP (default port 8080) instead of stdio
//!   --port <PORT>      Port for --http (default 8080)
//!   --searxng-url <URL>  Query this SearXNG instance for search (overrides SEARXNG_URL)
//!   --no-fallbacks     fetch a blocked page once as Safari; don't retry with link-preview agents
//!   --no-archive       don't fall back to an Internet Archive snapshot for blocked pages
//!   --version, -V      print the version
//!   --help, -h         print this help
//!
//! Environment: SEARXNG_URL (optional) queries that SearXNG instance for `search` instead of the
//! built-in DuckDuckGo, Bing and Wikipedia fan-out.

use std::process::ExitCode;
use std::sync::Arc;

use sharpsight::cli::Command;
use sharpsight::fetch::FetchConfig;
use sharpsight::mcp::{App, VERSION, serve_http, serve_stdio};
use sharpsight::search::SearchConfig;

const USAGE: &str =
    "sharpsight — web search and page fetching MCP server. One binary, no browser, no Docker.

Usage: sharpsight [--http] [--port <PORT>] [--no-fallbacks] [--no-archive] [--searxng-url <URL>]
Options:
  --http               Serve MCP over Streamable HTTP at http://0.0.0.0:<PORT>/mcp (default: stdio)
  --port <PORT>        Port for the HTTP transport (default: 8080)
  --searxng-url <URL>  Query this SearXNG instance for search (overrides SEARXNG_URL)
  --no-fallbacks       Don't retry a blocked page as link-preview user agents
  --no-archive         Don't fall back to Internet Archive snapshots for blocked pages
  -V, --version        Print version
  -h, --help           Print help

Environment:
  SEARXNG_URL          Optional SearXNG base URL to use for search instead of the built-in engines";

fn main() -> ExitCode {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("sharpsight: could not start the runtime: {error}");
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(run())
}

async fn run() -> ExitCode {
    let cli = match sharpsight::cli::parse(std::env::args().skip(1)) {
        Ok(Command::Run(cli)) => cli,
        Ok(Command::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Command::Version) => {
            println!("sharpsight {VERSION}");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("sharpsight: {error}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    let mut fetch_config = FetchConfig::default();
    fetch_config.fallbacks = cli.fallbacks;
    fetch_config.archive_fallback = cli.archive_fallback;
    let search_config =
        SearchConfig::from_sources(std::env::var("SEARXNG_URL").ok(), cli.searxng_url.clone());
    let app = Arc::new(App::new(fetch_config, search_config));

    if cli.http {
        let addr = format!("0.0.0.0:{}", cli.port);
        if let Err(error) = serve_http(app, &addr).await {
            eprintln!("sharpsight: {error}");
            return ExitCode::FAILURE;
        }
    } else if let Err(error) = serve_stdio(app).await {
        eprintln!("sharpsight: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
