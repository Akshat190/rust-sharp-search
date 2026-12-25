# sharp-search-rs — design

Status: implemented. Derived from the plan agreed on 2026-12-25.

## Goal

Reimplement [sharp-search](https://github.com/Belluxx/sharp-search) as **one self-contained binary**
with no Docker, no Python, no SearXNG service, no Node/Deno runtime and no API keys:

- MCP server exposing two read-only tools: `search` and `fetch`.
- `fetch` reads pages that block bots: public-IP-only SSRF guard, Safari TLS/HTTP2 fingerprint,
  JavaScript bot-check solving in an embedded sandbox, Slack/iMessage link-preview fallbacks.
- `search` fans out to several engines directly and merges the results.
- MCP over stdio (default) and Streamable HTTP (`--http`, `/mcp` on port 8080).

## Non-goals

- No browser automation (Playwright/Chromium).
- No CAPTCHA solving.
- No account-bound APIs.

## Architecture

```
AI agent ──MCP stdio / HTTP──► sharp-search (single binary)
  ├─ search ──► DuckDuckGo (html + lite), Bing, Wikipedia concurrent fan-out, merge/dedupe;
  │             optional SEARXNG_URL (JSON, no redirects)
  └─ fetch  ──► SSRF guard (resolve → public IP check → pin connection to IP → manual redirects ≤5)
                wreq Safari26 emulation for fetch, Chrome143 emulation for search
                scripts but no text → QuickJS + linkedom sandbox → replay navigation (same host)
                refusal (202/401/403/405/429) / Anubis/Akamai markers → Slackbot / iMessage agents
                html5ever DOM → Markdown → 40k-char chunks (LRU 16) → <untrusted-web-content>
```

## Modules

| Module | Responsibility |
|---|---|
| `src/main.rs` | CLI (`--http`, `--no-fallbacks`, `--version`, `--help`), runtime, transport selection |
| `src/mcp.rs` | JSON-RPC 2.0 / MCP: initialize, ping, tools/list, tools/call; stdio + HTTP server |
| `src/untrusted.rs` | delimiter escaping and wrapping |
| `src/search.rs` | engines, parsers, concurrent fan-out, merge/dedupe, SearXNG JSON formatting |
| `src/fetch/mod.rs` | fetch orchestration: fallback agents, bot-check rounds, `FetchError` |
| `src/fetch/net.rs` | SSRF guard, DNS pinning via wreq `.resolve()`, manual redirects, body cap, charset |
| `src/fetch/markdown.rs` | html5ever DOM → Markdown renderer (port of `fetch.py`) |
| `src/fetch/challenge.rs` | QuickJS sandbox (memory limit + interrupt time limit) driving the embedded bundle |
| `src/pages.rs` | page cache + chunking (`PAGE_CHARACTERS = 40000`, `KEPT_PAGES = 16`) |
| `src/bin/bots.rs` | live 61-site bot-detection benchmark (port of `tests/bots.py`) |
| `assets/challenge.bundle.js` | committed linkedom + harness bundle (built from `challenge-bundle/`) |

## Decisions made during implementation (deviations from the initial plan)

| Planned | Chosen | Why |
|---|---|---|
| `rmcp` for MCP | Hand-written JSON-RPC/MCP layer | The protocol subset is tiny; hand-writing keeps exact wire/HTTP parity with the original `server.py` (error codes, notification handling, 202/405/403 behaviour) and keeps the binary and dependency tree small. All behaviour is covered by tests. |
| happy-dom in QuickJS | linkedom + custom harness | happy-dom imports Node built-ins (`fs`, `http`, `crypto`, `zlib`, `url`, `buffer`), which do not exist in QuickJS and cannot be bundled for it. linkedom (475 KB bundled) runs in QuickJS; the harness patches the DOM APIs bot checks use: forms, location, cookies, timers, fetch/XHR, history-less navigation. |
| `server.py` challenge process jail | in-process QuickJS limits | QuickJS exposes a memory limit and an interrupt handler, which works on Windows too (no `/bin/sh`, no `ulimit`). |
| SearXNG inside image | built-in engines + optional `SEARXNG_URL` | Removes Python/SearXNG from the dependency graph. Live probes showed DuckDuckGo HTML/Lite and Bing answer the wreq Chrome profile; Brave/Mojeek/Startpage/Google/Yahoo block or require JS from data-centre IPs, so they were left out. |

## Parity rules (ported from the original)

- `search`: query trimmed, empty → error "The query is empty"; `!!` prefix → error
  '"!!" shortcuts are not supported. Remove "!!" from the query'; default limit 8, clamped 1..20;
  snippets collapsed and capped at 500 chars + "…"; results formatted as `N. Title\n   URL\n   snippet`;
  output wrapped in `<untrusted-web-content>`; no results → "No results found" (+ failed engines).
- `fetch`: `offset` default 0; header `# title\nurl`; 40 000-char chunks; continuation footer
  `[Characters X-Y of N. Use offset=Y to continue]`; past-the-end message; cache reused only for offset > 0;
  empty page → header + "(the page has no text)".
- Errors are MCP tool results with `isError: true`, never protocol failures.

## Security model

- Only `http(s)` URLs, only globally routable IPs (after IPv4-mapped IPv6 and NAT64 unwrapping),
  checked on every redirect hop (max 5), connection pinned to the checked IP via wreq `.resolve()`.
- 2 MB body cap, 30 s whole-fetch deadline, text content types only.
- Challenge scripts run in QuickJS with a memory limit (default 192 MB) and an interrupt-based
  real-time limit (default 10 s), no host filesystem/network/process bindings. The navigation they
  produce is reported to Rust, which performs the request itself (same host only, one round).
- Fetched content is escaped so it cannot close the `<untrusted-web-content>` delimiter.

## Distribution

- GitHub Releases with prebuilt binaries (Windows x64, Linux x64/arm64, macOS x64/arm64) via
  `.github/workflows/release.yml`.
- npm wrapper `sharp-search` with per-platform `@sharp-search/<os>-<arch>` optionalDependencies
  (`npm/`, published by `scripts/stage-npm.mjs`).
- `scripts/install.ps1` / `scripts/install.sh` fetch the latest release binary.
- `cargo install --git ...`.
- Dockerfile kept as an optional extra.

## Testing

- `cargo test`: ported offline suite (protocol, search formatting/parsers, chunking/cache, markdown,
  QuickJS challenge including memory/time limits and escape, SSRF address checks, local mock site
  for redirects/bot checks/fallbacks/timeouts).
- `cargo run --release --bin bots`: live 61-site bot-detection benchmark, compared against the original.
- `scripts/check-mcp.sh` / `scripts/check-mcp.ps1`: stdio + HTTP end-to-end smoke test against the live web.

## Known limitations

- React streaming SSR placeholder moves (`$RC`/`$RS`) are not ported.
- The challenge harness supports common JS checks (forms, location, cookies, timers, fetch/XHR);
  checks requiring full layout/WebCrypto proof-of-work are not solved.
- Direct engine scraping depends on the network's IP reputation; `SEARXNG_URL` is the escape hatch.
