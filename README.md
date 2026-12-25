<p align="center"><img src="docs/banner.svg" alt="Sharpsight. Passes bot checks. One binary. No browser. No Docker." width="100%"></p>

<h1 align="center">Sharpsight</h1>
<p align="center"><strong>Web search + bot-check-proof page fetching for any AI agent — in one Rust binary.</strong></p>

<p align="center">
  <a href="https://github.com/Akshat190/sharpsight/actions/workflows/ci.yml"><img src="https://github.com/Akshat190/sharpsight/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/rust-1.100%2B-orange.svg" alt="Rust 1.100+"></a>
  <a href="https://www.npmjs.com/package/sharpsight"><img src="https://img.shields.io/npm/v/sharpsight.svg" alt="npm"></a>
  <a href="CONTRIBUTING.md"><img src="https://img.shields.io/badge/PRs-welcome-brightgreen.svg" alt="PRs welcome"></a>
</p>

**Sharpsight** is a single Rust binary that gives any AI agent two tools over
[Model Context Protocol](https://modelcontextprotocol.io): **search the web** and **fetch any page as
clean Markdown** — including pages that block bots. No Docker, no headless browser, no Python, no
Node.js/Deno, no API keys. Just one ~11 MB executable.

> A Rust reimplementation of the original sharp-search project, with a built-in search fan-out, an
> embedded QuickJS bot-check sandbox and zero-config installs.

<p align="center"><a href="#install">Install</a> · <a href="#benchmarks">Benchmarks</a> · <a href="#how-it-works">How it works</a> · <a href="#contributing">Contributing</a></p>

<p align="center">If Sharpsight saves you time, please <a href="https://github.com/Akshat190/sharpsight">give it a ⭐</a> — it helps other people find it. Contributions of every size are welcome!</p>

## Contents

- [Why Sharpsight](#why-sharpsight)
- [Benchmarks](#benchmarks)
- [How it works](#how-it-works)
- [Install](#install)
- [Connect your MCP client](#connect-your-mcp-client)
- [Tools and configuration](#tools-and-configuration)
- [Security](#security)
- [Building from source](#building-from-source)
- [Contributing](#contributing)
- [FAQ and troubleshooting](#faq-and-troubleshooting)
- [Project layout](#project-layout)
- [Credits and license](#credits-and-license)

## Why Sharpsight

| | |
|---|---|
| **Bot-check pages actually load** | Safari TLS/HTTP2 fingerprint, JavaScript checks solved in an embedded QuickJS sandbox, link-preview agent fallbacks, and a Wayback Machine archive fallback for pages that stay blocked. |
| **One binary, zero runtime** | 11 MB, starts in milliseconds. No Docker image, no Python venv, no SearXNG service, no Node or Deno process, no browser to install. |
| **Search that just works** | Queries DuckDuckGo, Bing and Wikipedia concurrently, merges and dedupes results. Point `SEARXNG_URL` (or `--searxng-url <URL>`) at your own SearXNG to use that instead. |
| **Built for agents** | Long pages come back in 40 000-character chunks with an `offset` to continue; everything from the web is wrapped in `<untrusted-web-content>` so page text cannot spoof tool output. |
| **Safe by default** | Fetches only reach public IPs (checked on every redirect), the connection is pinned to the checked IP, bodies are capped at 2 MB and fetches at 30 s, and bot-check scripts run with no host filesystem, network or process access. |
| **Tiny tool schema** | Both tool definitions together are 925 characters, leaving more context for real work. |
| **MIT, contributions welcome** | Small, readable codebase with an offline test suite and a live benchmark. See [Contributing](#contributing). |

## Benchmarks

<picture>
  <source media="(max-width: 767px)" srcset="docs/bench-stacked.svg">
  <img src="docs/bench.svg" width="100%" alt="Benchmarks: upstream comparison chart (Exa 69%, sharp-search 66%, Scrapling stealth 48%, mcp-searxng 38%, Scrapling HTTP 33%, wigolo 31%, DuckDuckGo MCP 23%, Fetch MCP 16%, open-webSearch 13%, Claude Code 13%, Playwright MCP 9% of 64 bot-protected pages) and Sharpsight measurements: 38/61 bot-protected pages (62%), 29/30 search top-5 hits (97%), 0.63 s median search, 0.26 s median fetch, 24 MB peak working set, 11 MB binary, 925 characters of tool schema, 0 runtime dependencies.">
</picture>

**Upstream comparison** (published in the original sharp-search README; 64 pages behind 11
bot-detection systems, higher is better):

| Server | Bot-protected pages fetched | Median fetch | Median search | Peak memory | Tool definitions |
|---|---:|---:|---:|---:|---:|
| Exa (hosted) | 44/64 (69%) | 0.52 s | 0.70 s | – | 2,430 chars |
| **sharp-search** (original) | **42/64 (66%)** | **0.95 s** | **0.92 s** | **235 MB** | **974 chars** |
| Scrapling stealth (browser) | 31/64 (48%) | 6.68 s | – | 1,226 MB | 49,861 chars |
| mcp-searxng (browser) | 24/64 (38%) | 2.42 s | 0.42 s | 1,243 MB | 7,602 chars |
| Scrapling HTTP | 21/64 (33%) | 0.34 s | – | 240 MB | 49,861 chars |
| wigolo (browser) | 20/64 (31%) | 3.67 s | 2.82 s | 2,682 MB | 36,043 chars |
| DuckDuckGo MCP | 15/64 (23%) | 0.22 s | 1.10 s | 94 MB | 3,161 chars |
| Fetch MCP | 10/64 (16%) | 0.48 s | – | 94 MB | 1,161 chars |
| open-webSearch | 8/64 (13%) | 0.45 s | 1.95 s | 176 MB | 2,792 chars |
| Claude Code (built-in) | 8/64 (13%) | 2.18 s | 5.49 s | – | 2,024 chars |
| Playwright MCP (browser) | 6/64 (9%) | 0.82 s | – | 773 MB | 22,260 chars |

The upstream table also lists search hits (queries out of 30 with the expected page in the top 5), Docker image size and tool counts per server; those columns are omitted here for width.

**Sharpsight, measured in this repo** (Windows x64 release binary, 2026-12-25; reproduce with
the commands below):

| Metric | Result | How it was measured |
|---|---|---|
| Bot-protected pages fetched | **38/61 (62%)** latest run (33–38/61 across runs, 54–62%) | `cargo run --release --bin bots` — 61 live sites across Cloudflare, Akamai, DataDome, PerimeterX, Kasada, AWS WAF, Imperva, Anubis, Fastly and in-house checks; default pipeline incl. link-preview agents and Wayback fallback |
| Search top-5 hits | **29/30 (97%)** | `node scripts/bench.mjs <binary>` — 30 live queries with an expected domain |
| Median search latency | **0.63 s** (626 ms) | same script, 30 live searches |
| Median fetch latency | **0.26 s** (264 ms) | same script, 9 pages attempted, 8 fetched (Stack Overflow is served from an archived copy when needed) |
| Peak working set | **24 MB** | Windows `PeakWorkingSet64`, release HTTP server, 5 mixed search + fetch calls (including Reddit and an Anubis page) |
| Binary size | **11.1 MB** (11,628,032 bytes) | `sharpsight.exe`, Windows x64 MSVC, LTO, stripped |
| Tool schema | **925 characters** | both tools, `tools/list` response |
| Runtime dependencies | **0** | no Docker, Python, Node, Deno, SearXNG service, browser or API keys |

Reproduce:

```sh
cargo test                                     # offline: protocol, search, markdown, sandbox, SSRF, mock site
cargo run --release --bin bots                 # live bot-detection benchmark (61 sites, ~3-5 min)
node scripts/bench.mjs <path-to-sharpsight>  # live search hit-rate + latency benchmark (30 queries)
```

> **Fair comparison note:** bot scores and latencies depend on the network's IP reputation, the
> machine and the date. Sharpsight's bot score uses its default fallbacks (link-preview agents and,
> as a last resort, Wayback Machine snapshots for pages that stay blocked). The upstream numbers
> were measured by the original author on their network; the Sharpsight numbers are separate runs
> on a different network and are not directly comparable. Per bot system, Sharpsight matched or beat
> the original on Akamai (7/8), PerimeterX (6/6), AWS WAF (3/3), Anubis (3/3) and DataDome (7/11);
> Cloudflare scored lower on this IP. The Wayback fallback recovered several pages that stayed
> blocked when requested directly.

### At a glance: how Sharpsight compares

- **Smallest tool schema in the table:** 925 characters for both tools (original: 974; Fetch MCP: 1,161; Scrapling: 49,861).
- **Lowest measured peak memory:** 24 MB working set on Windows (the lowest upstream figure is 94 MB; the original sharp-search used 235 MB). Measurement methods differ, so treat this as directional.
- **Fast fetch:** 0.26 s median in the latest run, versus 0.52 s for Exa, 0.95 s for the original sharp-search and 2.42 s for mcp-searxng. Scrapling HTTP (0.34 s) is faster but only fetched 33% of pages.
- **Fast search:** 0.63 s median, versus 0.70 s for Exa and 0.92 s for the original; only mcp-searxng (0.42 s) is quicker in the upstream table.
- **Bot-protected pages:** 38/61 (62%) on this network with default fallbacks enabled (33–38/61 across runs; the original scored 42/64 on its author's network — IP reputation decides most of this).
- **Zero runtime dependencies:** one 11.1 MB binary — no Docker, Python, Node.js, SearXNG service, browser or API keys.

## How it works

<img src="docs/how-it-works.svg" width="100%" alt="Architecture of Sharpsight: an MCP client calls search and fetch on one Rust binary. search fans out to DuckDuckGo, Bing and Wikipedia and merges results. fetch goes through an SSRF guard, the wreq Safari profile, a QuickJS + linkedom sandbox that solves JavaScript bot checks offline, link-preview agent fallbacks, and an html5ever HTML-to-Markdown converter; output is chunked Markdown wrapped in untrusted-web-content.">

- **`search`** asks DuckDuckGo (HTML, with a lite fallback), Bing and Wikipedia at the same time,
  merges the results round-robin and removes duplicates. Set `SEARXNG_URL` (or pass `--searxng-url <URL>`)
  to query a SearXNG instance instead. `!!` shortcuts are rejected. Answers are cached in memory for 5 minutes, and all engines
  share one pooled HTTP client so repeated searches reuse TLS connections.
- **`fetch`** resolves the host (system DNS, with a DNS-over-HTTPS fallback at fixed IPs if the
  system resolver fails), refuses anything that is not a public IP, pins the connection to the
  checked address and follows redirects manually, checking every hop. It downloads with the
  `wreq` Safari profile.
- If the page has scripts but no readable text, it is treated as a **JavaScript bot check**: the page's
  scripts are evaluated offline in **QuickJS** with a linkedom DOM, memory limit and time limit, and
  the navigation, form post and cookies they trigger are replayed once (same host only).
- If the site refuses the request (202/401/403/405/429), shows Anubis/Akamai markers or returns an
  HTTP error, it is retried as **link-preview user agents** (Slackbot, iMessage, WhatsApp, Telegram,
  Discord, Facebook), keeping the cookies collected so far (unless `--no-fallbacks`).
- If the page is still unavailable, Sharpsight reads the closest **Wayback Machine snapshot** as a
  last resort and marks it with an `> Archived copy from the Wayback Machine: …` note (unless
  `--no-archive`).
- HTML is converted to **Markdown** (headings, lists, code blocks, tables, links), returned in
  40 000-character chunks with the last 16 pages cached for `offset` continuation, and wrapped in
  `<untrusted-web-content>`.
- The MCP layer speaks **stdio** (newline-delimited JSON-RPC 2.0) and, with `--http`,
  **Streamable HTTP** on port `8080` (change it with `--port <PORT>`).

## Install

### Prebuilt binary (recommended)

Download the binary for your platform from [Releases](https://github.com/Akshat190/sharpsight/releases)
and put it on your `PATH`:

| Platform | Asset |
|---|---|
| Windows x64 | `sharpsight-x86_64-pc-windows-msvc.exe` |
| Linux x64 | `sharpsight-x86_64-unknown-linux-gnu` |
| Linux arm64 | `sharpsight-aarch64-unknown-linux-gnu` |
| macOS x64 | `sharpsight-x86_64-apple-darwin` |
| macOS arm64 | `sharpsight-aarch64-apple-darwin` |

Or use the install script:

```powershell
# Windows (PowerShell)
irm https://raw.githubusercontent.com/Akshat190/sharpsight/main/scripts/install.ps1 | iex
```

```sh
# Linux / macOS
curl -LsSf https://raw.githubusercontent.com/Akshat190/sharpsight/main/scripts/install.sh | sh
```

### npm / npx (nothing to install globally)

```sh
npx -y sharpsight
```

The npm wrapper picks the prebuilt binary for your OS/CPU from optional dependencies, the same
pattern esbuild uses.

### Cargo

```sh
cargo install --git https://github.com/Akshat190/sharpsight --locked
```

Requires Rust 1.100+, CMake, Perl, NASM (Windows) and libclang. See [Building from source](#building-from-source).

### Docker (optional)

The binary needs no container, but an image is provided for people who want one:

```sh
docker build -t sharpsight .
docker run -i --rm sharpsight
```

## Connect your MCP client

**Claude Code**

```sh
claude mcp add -s user sharpsight -- sharpsight
# or without installing:  claude mcp add -s user sharpsight -- npx -y sharpsight
```

**Codex**

```sh
codex mcp add sharpsight -- sharpsight
```

**Cursor / VS Code / generic MCP client**

```json
{
  "mcpServers": {
    "sharpsight": { "command": "sharpsight", "args": [] }
  }
}
```

**Streamable HTTP**

```sh
sharpsight --http              # POST http://127.0.0.1:8080/mcp
sharpsight --http --port 9000  # POST http://127.0.0.1:9000/mcp
```

Try it from a terminal:

```sh
echo '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"fetch","arguments":{"url":"https://example.com/"}}}' | sharpsight
```

## Tools and configuration

| Tool | Arguments | Returns |
|---|---|---|
| `search` | `query` (string, required), `limit` (number, default 8, max 20) | Numbered results (title, URL, snippet) merged from the enabled engines, in `<untrusted-web-content>` |
| `fetch` | `url` (http/https string, required), `offset` (number, default 0) | Page header, Markdown text, and a `[Characters X-Y of N. Use offset=Y to continue]` footer for long pages |

| Flag / environment variable | Meaning |
|---|---|
| `--http` | Serve MCP over Streamable HTTP instead of stdio |
| `--port <PORT>` | Port for `--http` (default `8080`, range `1`–`65535`) |
| `--searxng-url <URL>` | Query this SearXNG instance for `search` (overrides `SEARXNG_URL`) |
| `--no-fallbacks` | Don't retry blocked or sparse pages as link-preview agents, and don't use archive snapshots |
| `--no-archive` | Don't fall back to Internet Archive snapshots when a page is blocked or fails |
| `-V`, `--version` | Print the version |
| `-h`, `--help` | Print usage |
| `SEARXNG_URL` | Use this SearXNG base URL for `search` instead of the built-in engines |
| `SHARPSIGHT_DEBUG` | Print bot-check sandbox diagnostics to stderr |

Errors are returned as normal MCP tool results with `isError: true` — for example
`The query is empty`, `"!!" shortcuts are not supported. Remove "!!" from the query`,
`<host> is not a public address` or `could not load the page: HTTP 403`.

## Security

- Only `http://` and `https://` URLs are fetched, and only globally routable IPs are accepted
  (IPv4-mapped IPv6 and NAT64 addresses are checked by their IPv4 address). Every redirect target is
  resolved and checked; the HTTP connection is pinned to the checked IP.
- 2 MB body cap, 30 s whole-fetch deadline, text content types only.
- Bot-check scripts run in QuickJS with **no host filesystem, network or process bindings**, a memory
  limit (default 192 MB) and a real-time interrupt limit (default 10 s). The navigation they report
  is replayed by Rust only to the same host, once.
- The Wayback Machine fallback only runs after the direct fetch failed, uses the same public-IP and
  redirect checks, and marks archived copies with a visible `> Archived copy from the Wayback
  Machine: <snapshot URL>` note (`--no-archive` or `--no-fallbacks` disables it).
- Fetched and searched text is escaped so it cannot close the `<untrusted-web-content>` delimiter.
- The HTTP transport rejects non-localhost `Origin` headers and only answers `POST /mcp`.

## Building from source

Prerequisites:

- Rust 1.100+ (edition 2024)
- CMake 3.22+, Perl, NASM (for BoringSSL via `btls-sys`) and libclang (for bindgen)
- Windows: Visual Studio 2022 C++ build tools
- Linux: `sudo apt-get install cmake nasm perl clang libclang-dev pkg-config`

```sh
git clone https://github.com/Akshat190/sharpsight
cd sharpsight
cargo build --release --bin sharpsight   # first build compiles BoringSSL, ~5–10 min
cargo test                                 # offline unit + mock-site integration tests
```

On Windows with portable tools (how this repo was developed):

```powershell
python -m pip install cmake libclang
# NASM win64 zip from https://www.nasm.us/pub/nasm/releasebuilds/
$env:PATH = "<nasm dir>;<cmake bin dir>;C:\Program Files\Git\usr\bin;$env:PATH"
$env:LIBCLANG_PATH = "<site-packages>\clang\native"
cargo build --release
```

The embedded bot-check sandbox is committed at `assets/challenge.bundle.js`, so building the Rust
binary needs no Node.js. If you change the harness (`challenge-bundle/harness.js`), rebuild it:

```sh
cd challenge-bundle
npm install
npm run build      # bundles linkedom + harness into assets/challenge.bundle.js
node drive-node.mjs   # runs the sample bot checks under Node
```

Other useful commands:

```sh
cargo run --release --bin bots                 # live bot-detection benchmark (61 sites)
node scripts/bench.mjs target/release/sharpsight   # live search + fetch benchmark
./scripts/check-mcp.sh ./target/release/sharpsight  # stdio + HTTP smoke test (Linux/macOS, needs curl)
./scripts/check-mcp.ps1 -Exe .\target\release\sharpsight.exe   # stdio smoke test (Windows)
node scripts/stage-npm.mjs dist                # stage npm packages from release artifacts
```

## FAQ and troubleshooting

Common questions — Claude Desktop setup, chunked pages, "No results found", 403s, the bot-check
sandbox, build prerequisites and benchmarks — are answered in [docs/FAQ.md](docs/FAQ.md).

## Contributing

**All contributions are welcome** — bug reports, search-engine parsers, more bot-check patterns,
docs, benchmarks, tests, CI and platform fixes. You don't need to ask first for small fixes; for
larger changes open an issue so we can agree on the approach.

Read [CONTRIBUTING.md](CONTRIBUTING.md) for the full guide. The short version:

1. Fork the repo and branch off `dev` (`main` is the stable branch; `dev` is where work happens).
2. `cargo test` must pass (offline; no network needed).
3. Keep changes focused and add a test where it makes sense.
4. Open a pull request **against `dev`** using the template and describe what you ran.

**Good first contributions:**

- Add a search engine parser (Mojeek, Brave, Startpage …) in `src/search.rs` and tests for its
  result extraction.
- Add a Markdown edge case or a real-world HTML fixture in `src/fetch/markdown.rs`.
- Teach the bot-check harness in `challenge-bundle/harness.js` a new DOM API and add a test in
  `src/fetch/challenge.rs`.
- Add a sentence to the README or fix a typo.
- Report a site that fails to fetch: open a **Bug report** with the URL and the tool output.

**Where to look first**

| Area | Files |
|---|---|
| MCP protocol, tools, transports | `src/mcp.rs`, `src/main.rs` |
| Search engines, merging, SearXNG | `src/search.rs` |
| Fetch orchestration, fallbacks | `src/fetch/mod.rs` |
| SSRF guard, HTTP loading, cookies | `src/fetch/net.rs` |
| HTML → Markdown | `src/fetch/markdown.rs` |
| Bot-check sandbox (Rust side / JS side) | `src/fetch/challenge.rs`, `challenge-bundle/harness.js` |
| Chunking, cache, untrusted wrapper | `src/pages.rs`, `src/untrusted.rs` |
| Tests / benchmarks | `tests/offline.rs`, `src/bin/bots.rs`, `scripts/bench.mjs` |

Design decisions and deviations from the original are documented in [docs/DESIGN.md](docs/DESIGN.md);
the build checklist and verification log are in [docs/PLAN.md](docs/PLAN.md).

## Project layout

```
sharpsight/
├── src/
│   ├── main.rs            CLI entry point (runtime, transport selection)
│   ├── cli.rs             Argument parsing: --http, --port, --no-fallbacks, --no-archive, --searxng-url, --version, --help
│   ├── mcp.rs             JSON-RPC / MCP layer, stdio + Streamable HTTP, tool schemas
│   ├── search.rs          DuckDuckGo, Bing, Wikipedia fan-out; SearXNG JSON formatting
│   ├── pages.rs           40k-char chunking + LRU page cache
│   ├── untrusted.rs       <untrusted-web-content> escaping
│   ├── fetch/
│   │   ├── mod.rs         fetch orchestration, fallbacks, bot-check rounds
│   │   ├── archive.rs     Wayback Machine fallback for blocked or failing pages
│   │   ├── net.rs         SSRF guard, DNS pinning, redirects, cookies, charset
│   │   ├── markdown.rs    html5ever DOM → Markdown
│   │   └── challenge.rs   QuickJS sandbox driving the embedded harness
│   └── bin/bots.rs        live bot-detection benchmark
├── assets/challenge.bundle.js   linkedom + harness bundle (committed, embedded with include_str!)
├── challenge-bundle/            JS source for the bundle (Node + esbuild dev only)
├── tests/offline.rs             local mock website integration tests
├── npm/                         npm wrapper + per-platform binary packages
├── scripts/                     install scripts, smoke tests, live benchmark, npm staging
├── docs/                    FAQ, banner, how-it-works, benchmark charts, social card, design docs
├── .github/workflows/           ci.yml (Linux + Windows tests), release.yml (5-platform release)
├── Cargo.toml / Cargo.lock      Rust crate
└── Dockerfile                   optional container image
```

## Credits and license

- Built on the ideas and benchmark methodology of the original sharp-search project (MIT).
- TLS impersonation by [wreq](https://github.com/0x676e67/wreq) / [btls](https://github.com/0x676e67/btls) (BoringSSL).
- HTML parsing by [html5ever](https://github.com/servo/html5ever) / [scraper](https://github.com/rust-scraper/scraper).
- Embedded JavaScript via [rquickjs](https://github.com/DelSkayn/rquickjs) (QuickJS-NG) and [linkedom](https://github.com/WebReflection/linkedom).
- MCP protocol: [Model Context Protocol](https://modelcontextprotocol.io).

[MIT](LICENSE) © Sharpsight contributors. If you build something on top of it, a link back is
appreciated but not required.

