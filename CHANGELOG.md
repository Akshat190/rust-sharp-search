# Changelog

All notable changes to Sharpsight are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Benchmarks (this network, Windows x64 release)

- `bots`: **38/61 (62%)** in the latest run with the new fallbacks (33–35/61 in earlier runs).
- `scripts/bench.mjs`: **29/30** search top-5 hits (97%), median search **0.63 s**, median fetch **0.26 s**.

### Added

- **Stronger bot-check fallbacks:** after the Safari request, blocked or sparse pages are retried as
  six link-preview user agents (Slackbot, iMessage, WhatsApp, Telegram, Discord, Facebook), reusing
  the cookies collected from earlier attempts. If a page is still blocked or failed with an HTTP
  error, Sharpsight reads the closest Internet Archive Wayback Machine snapshot and marks it with an
  `> Archived copy from the Wayback Machine: <snapshot>` note. New `--no-archive` flag (and
  `archive_fallback` config field) turns only the archive fallback off; `--no-fallbacks` disables all
  fallbacks.

### Added

- **Faster repeated searches:** search answers for identical query/limit pairs are cached in memory
  for 5 minutes (LRU, 128 entries), and all engines now share one pooled HTTP client so repeated
  searches reuse TLS connections instead of handshaking with every engine each time.

### Changed

- **Project renamed to Sharpsight.** The binary, crate, npm packages and platform packages are now
  `sharpsight` and `@sharpsight/<os>-<arch>`, environment variables use the `SHARPSIGHT_*` prefix
  (for example `SHARPSIGHT_DEBUG`), release assets are `sharpsight-<target>`, and the repository moved
  to https://github.com/Akshat190/sharpsight. Doc images, install scripts and workflows were updated.

### Documentation

- `docs/FAQ.md`: answers for setup (Claude Desktop, HTTP, npm), chunked pages, search failures, 403s,
  sandbox behaviour, build prerequisites and benchmarks; linked from the README and CONTRIBUTING.

### Added

- `--searxng-url <URL>`: use a SearXNG instance for `search` without setting `SEARXNG_URL`
  (the flag wins over the environment variable, values are validated as http(s) URLs and trailing
  slashes are trimmed).

- `--port <PORT>`: choose the port for Streamable HTTP (`sharpsight --http --port 9000`, default 8080);
  invalid or missing values exit with code 2. Includes unit tests for the CLI parser.

## [0.1.0] - 2026-12-25

First public release: a single-binary Rust MCP server for web search and page fetching.

### Added

- MCP server exposing `search` and `fetch` over **stdio** and **Streamable HTTP** (`--http`, `/mcp` on `:8080`),
  with hand-written JSON-RPC handling that matches the original sharp-search wire behaviour.
- `search`: concurrent fan-out to **DuckDuckGo** (HTML, with lite fallback), **Bing** (decodes redirect
  links) and **Wikipedia**, round-robin merge and URL dedupe. Optional `SEARXNG_URL` uses a SearXNG
  instance and formats answers, infoboxes, results and failed engines like the original.
- `fetch`: SSRF guard (public IPs only, redirect hops re-checked, connection pinned to the checked IP),
  system DNS with retry and a DNS-over-HTTPS fallback, **wreq Safari** TLS/HTTP2 emulation, 2 MB body
  cap, 30 s whole-fetch deadline, charset decoding.
- JavaScript bot-check solving in an embedded **QuickJS + linkedom** sandbox with memory and time limits;
  runs page scripts offline and replays the resulting navigation, form post and cookies once.
- Slackbot / iMessage link-preview fallbacks for refused or bot-marked pages, and sparse-page retries
  (`--no-fallbacks` disables both).
- HTML to Markdown renderer (headings, lists, code blocks, single-line tables, links, hidden/nav removal,
  `<main>`/`<article>` selection) and 40 000-character chunked output with an LRU cache of 16 pages.
- All web content is wrapped in `<untrusted-web-content>` with delimiter escaping.
- Live bot-detection benchmark (`cargo run --release --bin bots`) and live search/fetch benchmark
  (`scripts/bench.mjs`).
- Offline test suite (`cargo test`): 44 unit + 11 integration tests, including a local mock site.
- Distribution without Docker: 5-platform release workflow, npm wrapper `sharpsight` with
  per-platform `@sharpsight/<os>-<arch>` packages, `install.ps1` / `install.sh`, optional Dockerfile.
- Project docs and images: README, CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, CHANGELOG,
  docs/DESIGN.md, docs/PLAN.md, banner, how-it-works diagram, benchmark chart (desktop + stacked)
  and social card (SVG + PNG).

### Measured on this machine (Windows x64 release, 2026-12-25)

- Bot-protected pages fetched: 35/61 (57%) debug run, 33/61 (54%) release run (network/IP dependent).
- Search top-5 hits: 29/30 (97%); median search latency 0.69 s; median fetch latency 0.42 s.
- Peak working set 24 MB; release binary 11.0 MB; 925 characters of tool schema.
