# Sharp Search — build plan and status

Every task below is done and verified unless marked. See the end for the verification commands run.

## Phase 0 — Design
- [x] Read the whole original repo (`server.py`, `fetch.py`, `challenge.mjs`, `test.py`, `bots.py`, Dockerfile, server.json)
- [x] Research no-Docker options (Rust MCP SDK, TLS impersonation crates, embedded JS, single-binary distribution)
- [x] Decide deviations: hand-written MCP layer instead of rmcp; linkedom + custom harness instead of happy-dom; in-process QuickJS limits; built-in search engines + optional SearXNG
- [x] Write `docs/DESIGN.md`

## Phase 1 — Project skeleton and search
- [x] `Cargo.toml`, library + `sharp-search` + `bots` binaries
- [x] `src/untrusted.rs` — delimiter escaping + tests
- [x] `src/pages.rs` — 40k-char chunking, LRU cache + tests
- [x] `src/search.rs` — DuckDuckGo html/lite, Bing (redirect URL decoding), Wikipedia, merge/dedupe, SearXNG JSON formatting, `SEARXNG_URL`, `!!` rejection + tests
- [x] `src/mcp.rs` — initialize/ping/tools/list/tools/call, error codes, 4-call semaphore + tests

## Phase 2 — Fetch core
- [x] `src/fetch/net.rs` — SSRF guard (public IP check incl. IPv4-mapped IPv6, NAT64, documentation/benchmark ranges), DNS pinning via wreq `.resolve()`, manual redirects ≤5, 2 MB cap, charset decoding, cookie jar, fallback detection markers + tests
- [x] `src/fetch/markdown.rs` — html5ever DOM → Markdown (headings, lists, pre, tables, links, hidden/dropped elements, main/article selection) + tests
- [x] `src/fetch/mod.rs` — fallback agents, sparse-page retry, bot-check rounds, same-host replay, error types
- [x] `tests/offline.rs` — local mock site: page, redirects, private-IP redirect rejection, bot check, sparse fallback, blocked fallback, no-fallback mode, timeout, 404, image rejection, non-http URLs

## Phase 3 — Embedded JS bot-check sandbox
- [x] `challenge-bundle/harness.js` — linkedom page setup, inline script evaluation, form/location/cookie/fetch/XHR patches, virtual timers
- [x] `challenge-bundle/` esbuild bundle committed to `assets/challenge.bundle.js` (~490 KB)
- [x] `src/fetch/challenge.rs` — QuickJS runtime, memory limit, interrupt time limit, `Intl.NumberFormat` shim, deterministic job/timer driver, JSON result parsing
- [x] Tests: bot check solved, POST form fields/cookies, location navigation, no navigation, memory limited, time limited, no host access after escaping the VM

## Phase 4 — Distribution without Docker
- [x] `npm/sharp-search` wrapper + 5 platform packages (`@sharp-search/<os>-<arch>`) + `scripts/stage-npm.mjs`
- [x] `scripts/install.ps1`, `scripts/install.sh` (download release binary; `SHARP_SEARCH_REPO` override)
- [x] `.github/workflows/ci.yml` (Linux + Windows tests)
- [x] `.github/workflows/release.yml` (5-platform release build, GitHub Release, npm publish when `NPM_TOKEN` set)
- [x] Optional `Dockerfile`
- [x] `README.md`, `docs/DESIGN.md`, `LICENSE` (MIT, credit to the original sharp-search project)

## Phase 5 — Parity verification
- [x] `cargo test`: 44 unit + 11 integration tests pass
- [x] Live stdio smoke test: initialize, tools/list (2 tools, 925-char schema), search, fetch, private-IP rejection, `!!` rejection — `scripts/check-mcp.ps1`: 6/6
- [x] Live HTTP smoke test: POST 200, notification 202, GET 405 with `allow: POST`, cross-origin 403, parse error 400, unknown path 404
- [x] Live fetch checks: example.com, Wikipedia, Reddit, npm, lore.kernel.org (Anubis) succeed
- [x] Release build succeeds on Windows MSVC; binary size 11.0 MB (Linux/macOS builds run in CI matrix)
- [x] Live bot-detection benchmark (`bots` release): see `README.md` → Benchmarks

## Not done here (needs your account / other OSes)
- [ ] Create the GitHub repository and `git push` (no remote/credentials in this environment)
- [ ] Push a `v0.1.0` tag to trigger the release workflow (builds Linux x64/arm64 + macOS x64/arm64 binaries)
- [ ] Publish npm packages (`NODE_AUTH_TOKEN` / `npm login`, then `node scripts/stage-npm.mjs dist --publish` after downloading release artifacts)
- [ ] Build/test on Linux and macOS (CI matrix will do this on push)

## Verification log (this machine, 2026-12-25)

| Check | Result |
|---|---|
| `cargo test` | 44 unit passed; 11 integration passed; 0 failed |
| `scripts/check-mcp.ps1` (release exe) | 6 passed, 0 failed |
| HTTP test (node script) | initialize 200, notification 202, tools/list 200, fetch 200, GET 405, cross-origin 403, parse error 400, other path 404 |
| npm wrapper | `--version` works with `SHARP_SEARCH_BIN`; clear error without binary |
| Release binary | `sharp-search 0.1.0`, 11.0 MB |

### Environment notes (Windows build prerequisites used)
- Rust 1.100.1 MSVC, Visual Studio 2022 Build Tools
- CMake (pip `cmake`), libclang (pip `libclang`), NASM 2.16.03, Perl (Git for Windows)
- `wreq` 0.16.5 uses `btls-sys` 0.5.6 (BoringSSL, CMake + NASM, bindgen + libclang) — only needed when compiling from source

## Open-source readiness pass (2026-12-25, later)

- [x] Rewrite README as a contributor-friendly landing page (badges, TOC, measured benchmarks, install paths, tools, security, building, contributing, project layout, credits)
- [x] Brand images: `docs/banner.svg`, `docs/how-it-works.svg`, `docs/bench.svg`, `docs/bench-stacked.svg`, `docs/social-card.svg` + rendered `docs/social-card.png` (1280×640)
- [x] Community files: `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md` (Contributor Covenant 2.1), `SECURITY.md`, `CHANGELOG.md`, `Makefile`
- [x] GitHub templates: issue forms (`bug_report.yml`, `feature_request.yml`, `config.yml`) and `PULL_REQUEST_TEMPLATE.md`
- [x] Live benchmark script `scripts/bench.mjs` (search top-5 hit rate, search/fetch latency)
- [x] DNS robustness: system resolver retried, then DNS-over-HTTPS fallback at 1.1.1.1 / 8.8.8.8 (fixed IPs, no system DNS needed), whole resolution bounded by the fetch deadline
- [x] Re-verified: `cargo test` 44 + 11 pass; `check-mcp.ps1` 6/6 passed 5 runs in a row; HTTP test 8/8; SVG files well-formed and visually inspected

### New measurements (this machine, 2026-12-25)

| Check | Result |
|---|---|
| `bots` benchmark (debug build) | 35/61 (57%) |
| `bots` benchmark (release build) | 33/61 (54%) |
| `node scripts/bench.mjs` search top-5 hits | 29/30 (97%) of 30 live queries |
| Median search latency | 685 ms |
| Median fetch latency | 419 ms (8 of 9 pages fetched; Stack Overflow 403) |
| Peak working set (release HTTP server, 5 mixed calls) | 24 MB |
| Tool schema size | 925 characters |
| Release binary | 11.0 MB (11,564,032 bytes) |

## Open-source publication (2026-12-25)

- [x] Repository: https://github.com/Akshat190/rust-sharp-search (remote `origin`, default branch `main`)
- [x] Branch model: `main` = stable; `dev` = integration branch, PRs target `dev` (documented in CONTRIBUTING.md)
- [x] Brand unified as **Sharp Search** (binary / crate / npm packages remain `sharp-search`); upstream credit to the original sharp-search project kept
- [x] Links, badges, install scripts, package metadata, docs images and social card updated to the new repository
- [x] Added Dependabot config, `dev` branch CI triggers, branch model docs, star CTA and H1 on the README
- [x] Social card PNG regenerated from the updated SVG; SVG deliverables re-rendered and inspected
