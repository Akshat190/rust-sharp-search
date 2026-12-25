# sharp-search-rs

**Web search and page fetching for AI agents over MCP — one binary, no Docker, no browser, no API keys.**

A Rust reimplementation of [Belluxx/sharp-search](https://github.com/Belluxx/sharp-search) as a single
self-contained executable. It exposes the same two read-only tools to any MCP client (Claude Code,
Codex, Cursor, Claude Desktop, ...):

| Tool | What it does |
|---|---|
| `search` | Web search across DuckDuckGo, Bing and Wikipedia at once (or your own SearXNG via `SEARXNG_URL`). Returns title, URL and snippet per result. |
| `fetch` | Fetches a page as clean Markdown. Reads pages that block bots: Safari TLS/HTTP2 fingerprint, JavaScript bot-check solving in an embedded sandbox, Slack/iMessage link-preview fallbacks. Long pages arrive in 40 000-character chunks. |

Why it is different: no headless browser (~235 MB in the original), no Python, no SearXNG service, no
Node.js or Deno runtime, no Docker. Everything is compiled into one ~30 MB executable.

## Install

### 1. Prebuilt binary (recommended)

Grab the archive for your platform from [Releases](https://github.com/akshatchoksi8/sharp-search-rs/releases) and put
`sharp-search` (`sharp-search.exe` on Windows) somewhere on your `PATH`.

Or with the install script:

```powershell
# Windows (PowerShell)
irm https://raw.githubusercontent.com/akshatchoksi8/sharp-search-rs/main/scripts/install.ps1 | iex
```

```sh
# Linux / macOS
curl -LsSf https://raw.githubusercontent.com/akshatchoksi8/sharp-search-rs/main/scripts/install.sh | sh
```

### 2. npm / npx (no global install)

```sh
npx -y sharp-search
```

The npm wrapper selects the prebuilt binary for your OS/CPU from its optional dependencies.

### 3. Cargo (from source)

```sh
cargo install --git https://github.com/akshatchoksi8/sharp-search-rs
```

Building needs Rust 1.100+, CMake and Perl (plus NASM on Windows) for BoringSSL, and libclang for
bindgen. See [Building from source](#building-from-source).

### 4. Docker (optional)

```sh
docker run -i --rm --pull=always ghcr.io/belluxx/sharp-search-rs
```

## Register with your MCP client

Once `sharp-search` is on your `PATH`:

```sh
# Claude Code
claude mcp add -s user sharp-search -- sharp-search

# Codex
codex mcp add sharp-search -- sharp-search

# or without installing, via npx
claude mcp add -s user sharp-search -- npx -y sharp-search
```

Any client that speaks MCP over stdio works:

```json
{
  "mcpServers": {
    "sharp-search": { "command": "sharp-search", "args": [] }
  }
}
```

Or run it over Streamable HTTP:

```sh
sharp-search --http          # http://127.0.0.1:8080/mcp  (listens on 0.0.0.0:8080)
```

### Flags and environment

| Flag / variable | Meaning |
|---|---|
| `--http` | Serve MCP over Streamable HTTP on `:8080/mcp` instead of stdio |
| `--no-fallbacks` | A blocked page isn't retried as Slack/iMessage link-preview agents; no sparse-page retry |
| `--version`, `--help` | Version / usage |
| `SEARXNG_URL` | Optional SearXNG base URL to use for `search` instead of the built-in engines |

## How it works

```
                     AI AGENT (Claude Code / Codex / Cursor / Claude Desktop ...)
                                         │
                            MCP over stdio or HTTP :8080/mcp
                                         │
                    ┌────────────────────▼─────────────────────┐
                    │        sharp-search  (single binary)      │
                    │                                           │
                    │  search ──► DuckDuckGo, Bing, Wikipedia   │
                    │             (concurrent fan-out, merge,   │
                    │              dedupe; or SEARXNG_URL)      │
                    │                                           │
                    │  fetch  ──► SSRF guard: resolve → check   │
                    │             public IP → pin connection    │
                    │             → wreq Safari profile,        │
                    │               manual redirects (≤5)       │
                    │             → scripts but no text?        │
                    │               QuickJS + linkedom sandbox  │
                    │               (memory + time limits)      │
                    │               runs page JS offline,       │
                    │               replays navigation/cookies  │
                    │             → 202/401/403/405/429 or      │
                    │               Anubis/Akamai markers?      │
                    │               retry as Slackbot / iMessage│
                    │             → html5ever DOM → Markdown    │
                    │             → 40k-char chunks, LRU 16     │
                    │             → <untrusted-web-content>     │
                    └───────────────────────────────────────────┘
                                         │
                                     INTERNET
```

- **Security**: fetch only connects to globally routable IPs (checked after every redirect), pins the
  connection to the checked IP, caps bodies at 2 MB and whole fetches at 30 s. Bot-check scripts run
  in QuickJS with no host filesystem, network or process bindings, a memory limit and a real-time
  interrupt limit. Fetched text is escaped so it cannot close the `<untrusted-web-content>` wrapper.
- **Search**: `!!` bang shortcuts are rejected. Optional SearXNG answers are parsed the same way as
  the original (answers, infoboxes, results, failed engines).
- **Parity**: the MCP wire behaviour, output format, chunking, caching and error messages follow
  `server.py` / `fetch.py` from the original project.

### Differences from the original

| Original | sharp-search-rs |
|---|---|
| Python + `curl_cffi` + `lxml` | Rust + `wreq` (BoringSSL, Safari profiles) + `html5ever`/`scraper` |
| SearXNG container / Python service | Built-in DuckDuckGo + Bing + Wikipedia fan-out (SearXNG optional) |
| `challenge.mjs` compiled with Deno + happy-dom | `assets/challenge.bundle.js` (linkedom + harness) in embedded QuickJS (`rquickjs`) |
| Docker image with several runtimes | One native binary |
| React streaming-SSR placeholder moves | Not ported (known limitation) |

## Benchmarks

Live bot-detection benchmark: `cargo run --release --bin bots` fetches 61 pages behind Cloudflare,
Akamai, DataDome, PerimeterX, Kasada, AWS WAF, Imperva, Anubis, Fastly and in-house checks, and
counts a page as passed when its text contains a phrase from the page's own content. **Sites also
judge the client's IP address, so scores differ between networks and runs.**

| Run | Score | Per system |
|---|---|---|
| sharp-search (original, author's network) | 42/64 (66%) | reference |
| sharp-search-rs, debug build (this machine) | **35/61 (57%)** | Cloudflare 6/16, Akamai 7/8, DataDome 4/11, PerimeterX 6/6, Kasada 1/3, AWS WAF 3/3, Imperva 0/2, Anubis 3/3, Fastly 0/1, in-house 5/8 |
| sharp-search-rs, release build (this machine, second run) | **33/61 (54%)** | Cloudflare 4/16, Akamai 7/8, DataDome 4/11, PerimeterX 6/6, Kasada 1/3, AWS WAF 3/3, Imperva 0/2, Anubis 3/3, Fastly 0/1, in-house 5/8 |

Release binary size: **11.0 MB** (Windows x64 MSVC, LTO, stripped). The upstream comparison table
(peak memory 235 MB, 974 tool-definition characters) is in the [original project](https://github.com/Belluxx/sharp-search).

## Building from source

Prerequisites:

- Rust 1.100+ (edition 2024)
- CMake 3.22+, Perl, NASM (needed by BoringSSL inside `btls-sys`) and libclang (needed by bindgen)
- On Windows: Visual Studio 2022 C++ build tools

```sh
cargo build --release
cargo test                 # offline unit + integration tests (loopback mock site only)
cargo run --release --bin bots   # live benchmark on pages behind bot detection
```

On Windows with portable tools (what this repo was developed with):

```powershell
python -m pip install cmake libclang
# NASM win64 zip from https://www.nasm.us/pub/nasm/releasebuilds/
$env:PATH = "<nasm dir>;<cmake bin dir>;C:\Program Files\Git\usr\bin;$env:PATH"
$env:LIBCLANG_PATH = "<site-packages>\clang\native"
cargo build --release
```

The embedded challenge bundle is committed at `assets/challenge.bundle.js`. To change the harness
(`challenge-bundle/harness.js`) rebuild it with Node.js:

```sh
cd challenge-bundle
npm install
npm run build
```

## Testing

- `cargo test` — offline suite: protocol, search formatting, chunking/cache, Markdown rendering,
  JS sandbox (bot check, memory/time limits, sandbox escape), SSRF address checks, and a local mock
  website exercising redirects, bot checks, fallbacks and timeouts.
- `cargo run --release --bin bots` — live fetch of 61 pages behind known bot-detection systems
  (Cloudflare, Akamai, DataDome, PerimeterX, Kasada, AWS WAF, Imperva, Anubis, Fastly, in-house),
  printing a score. Sites also judge your IP, so scores differ by network.
- `scripts/check-mcp.sh` / `.ps1` — end-to-end stdio + HTTP smoke test.

## Limitations and notes

- Direct engine scraping can be blocked on some networks; the search tool then reports which
  engines failed. Set `SEARXNG_URL` to use your own SearXNG instance.
- Bot-check bypassing is for personal/research use; respect sites' terms and robots policies.
- React streaming SSR content hidden in `<template>` placeholders is not reconstructed.
- The JS sandbox targets common bot-check patterns (forms, `location`, cookies, timers, fetch/XHR).
  Unusual checks that need full browser rendering or WebCrypto proof-of-work are not solved.

## License

MIT. Based on [sharp-search](https://github.com/Belluxx/sharp-search) by Belluxx (MIT).
