# Contributing to Sharpsight

Thanks for wanting to make Sharpsight better! **Everyone is welcome** — first-time contributors,
seasoned Rust developers, web-scraping nerds, technical writers and people who just found a site that
doesn't load. This guide keeps contributions fast to review and easy to ship.

By participating you agree to the [Code of Conduct](CODE_OF_CONDUCT.md). For security issues, do
**not** open a public issue — see [SECURITY.md](SECURITY.md).

## Branch model

| Branch | Purpose |
|---|---|
| `main` | Stable, released code. Direct pushes are limited to release commits by maintainers. |
| `dev` | Integration branch for the next release. **Open pull requests against `dev`.** |

- Create feature branches from `dev`, e.g. `feat/mojeek-engine` or `fix/table-markdown`.
- Small documentation fixes may also target `main` if they don't depend on unreleased code; when in doubt, target `dev`.
- Releases: maintainers merge `dev` into `main`, tag `vX.Y.Z` and push the tag.

## Ways to contribute

- **Report a bug or a page that fails to fetch** — open a
  [bug report](https://github.com/Akshat190/sharpsight/issues/new?template=bug_report.yml)
  with the URL and the tool output.
- **Suggest a feature or a new search engine** — open a
  [feature request](https://github.com/Akshat190/sharpsight/issues/new?template=feature_request.yml).
- **Improve docs, examples or the README** — small doc PRs are very welcome.
- **Write code** — bug fixes, new search-engine parsers, Markdown edge cases, bot-check DOM APIs,
  tests, benchmarks, CI or platform support.
- **Share benchmarks** — run the bot benchmark on your network and report the numbers; it helps
  everyone understand how IP reputation affects results.

You don't need to ask before opening a small fix PR. For a larger change (new dependency, new module,
new tool, protocol change) please open an issue first so we can agree on the approach.

## Development setup

### Prerequisites

- **Rust 1.100+** (edition 2024) via [rustup](https://rustup.rs).
- **C/C++ build tools** for BoringSSL (`btls-sys` inside `wreq`):
  - **Linux:** `sudo apt-get install cmake nasm perl clang libclang-dev pkg-config`
  - **macOS:** `brew install cmake nasm perl llvm` (then set `LIBCLANG_PATH` if bindgen cannot find libclang)
  - **Windows:** Visual Studio 2022 C++ build tools, CMake, NASM and libclang. With portable tools:
    `python -m pip install cmake libclang`, put NASM on `PATH`, add Git's `usr\bin` (for Perl) to
    `PATH` and set `LIBCLANG_PATH` to the folder containing `libclang.dll`.
- **Node.js 18+** — only needed to rebuild the embedded JS bundle or run `scripts/bench.mjs`;
  building and testing Rust does **not** need Node.

The first build compiles BoringSSL and takes ~5–10 minutes; later builds are seconds.

### Common commands

| Task | Command |
|---|---|
| Debug build | `cargo build` |
| Release binary | `cargo build --release --bin sharpsight` |
| Run tests (offline) | `cargo test` |
| Run the server on stdio | `cargo run --release --bin sharpsight` |
| Run Streamable HTTP | `cargo run --release --bin sharpsight -- --http` |
| Live bot-detection benchmark | `cargo run --release --bin bots` (filter: `-- --system Cloudflare`) |
| Live search/fetch benchmark | `node scripts/bench.mjs target/release/sharpsight` |
| Rebuild embedded JS bundle | `cd challenge-bundle && npm install && npm run build` |
| Smoke test stdio (+ HTTP) | `./scripts/check-mcp.sh ./target/release/sharpsight` or `./scripts/check-mcp.ps1 -Exe .\target\release\sharpsight.exe` |

`cargo test` is fully **offline**: integration tests in `tests/offline.rs` start a local mock website
on loopback and the SSRF test hook allows only `127.0.0.1`. If you add a test that needs the network,
keep it in a benchmark binary or a script, not in `cargo test`.

## How the code is organised

| Area | Files | Notes |
|---|---|---|
| MCP protocol & transports | `src/mcp.rs`, `src/main.rs` | Hand-written JSON-RPC layer; behaviour is specified by the tests in `src/mcp.rs`. |
| Tools | `call_tool` in `src/mcp.rs` | `search` and `fetch` only; output is always text in `content[0].text`. |
| Search | `src/search.rs` | Each engine is an `async fn` returning `Vec<RawResult>`; `search_text` formats SearXNG JSON; `clean` caps snippets at 500 chars. |
| Fetch pipeline | `src/fetch/mod.rs`, `src/fetch/archive.rs` | Safari request, sparse-page/bot-check rounds, link-preview agent fallbacks (Slackbot, iMessage, WhatsApp, Telegram, Discord, Facebook) and the Wayback Machine archive fallback for blocked pages. |
| Network & SSRF | `src/fetch/net.rs` | Public-IP check, DNS pinning with wreq `.resolve()`, manual redirect loop, cookie jar, charset decoding. Never bypass the IP check. |
| HTML → Markdown | `src/fetch/markdown.rs` | Port of the original renderer on scraper/html5ever; keep table/pre/main-article behaviour. |
| Bot-check sandbox | `src/fetch/challenge.rs`, `challenge-bundle/harness.js` | Rust drives QuickJS with virtual timers; the JS side patches DOM APIs. No host bindings are exposed to page scripts. |
| Pages & safety | `src/pages.rs`, `src/untrusted.rs` | 40 000-character chunks, LRU of 16 pages, `<untrusted-web-content>` escaping. |
| Benchmarks | `src/bin/bots.rs`, `scripts/bench.mjs` | Live only; results depend on network/IP, so report the environment when sharing numbers. |

More background: [docs/DESIGN.md](docs/DESIGN.md) (decisions and parity rules) and
[docs/PLAN.md](docs/PLAN.md) (checklist and verification log).

## Recipes

### Add a search engine

1. Write a parser `fn parse_example(body: &str, limit: usize) -> Vec<RawResult>` in
   `src/search.rs` using scraper selectors; return direct result URLs (decode redirect wrappers, as
   `ddg_target` and `bing_target` do).
2. Add `async fn engine_example(query: &str, limit: usize) -> Result<Vec<RawResult>, String>` that
   calls `http_get(&url)`, parses and returns `Err("no results".to_string())` when empty.
3. Add it to the `engines` array in `search()` (boxed as `BoxFuture`).
4. Add a unit test with a saved HTML snippet and (optionally) a live check via
   `node scripts/bench.mjs`.
5. Only add engines that return direct URLs and work without an API key; mention the change in the
   README if it affects documented behaviour.

### Improve the bot-check sandbox

- DOM/JS fixes go in `challenge-bundle/harness.js`; then run `npm run build` inside `challenge-bundle/`
  and commit the updated `assets/challenge.bundle.js`.
- Quick iteration: `node challenge-bundle/drive-node.mjs` runs sample checks under Node.
- Add a Rust test in `src/fetch/challenge.rs` using a small HTML fixture.
- Keep the sandbox safe: page scripts must never get filesystem, network, process or host-callback
  access. The only output is the navigation object.

### Change the MCP surface

- Server name, version and the tool JSON live in `src/mcp.rs`.
- Protocol error handling and HTTP status codes are covered by tests in `src/mcp.rs` and
  `scripts/check-mcp.ps1` / `check-mcp.sh`; keep them in sync.
- New tools are a product decision — open an issue first.

### Change the JavaScript harness

- `challenge-bundle/harness.js` is bundled with esbuild; don't edit `assets/challenge.bundle.js` by hand.
- Keep the deterministic driving API: `__sharpStart`, `__sharpDone`, `__sharpResult`,
  `__sharpNextDue`, `__sharpRunTimers`, `__sharpWaitMs`.

## Coding guidelines

- **Formatting:** run `cargo fmt`; the codebase follows rustfmt defaults.
- **Tests:** add or update tests for behaviour changes; keep `cargo test` offline and fast.
- **Dependencies:** prefer the existing crates; a new dependency needs a reason in the PR
  (maintenance, build requirements, binary size).
- **Parity:** Sharpsight follows the original sharp-search's output format and error messages
  where it makes sense. If you intentionally change behaviour, say so in the PR and update the README.
- **Comments:** explain *why*, not *what*; avoid noise.
- **Commits/PRs:** one logical change per PR; clear title and description using the PR template.
  Perfect commit history is not required — we squash-merge when needed.
- **Secrets:** never commit tokens, keys, personal data or private logs.

## Opening a pull request

Open your PR against the **`dev`** branch and use the [PR template](.github/PULL_REQUEST_TEMPLATE.md). Include:

1. What changed and why (link the issue if there is one).
2. What you ran to test it (e.g. `cargo test`, `./scripts/check-mcp.ps1`, live fetch results).
3. Anything you couldn't test (e.g. only Windows available).
4. Screenshots before/after for visible changes (docs images, output formatting).

CI runs `cargo test` on Linux and Windows. A maintainer will review as soon as possible; drafts are
fine for early feedback.

## Releasing (maintainers)

1. Update the version in `Cargo.toml`, `npm/sharpsight/package.json` and the five
   `npm/sharpsight-*/package.json` files (and the banner/social card version if you like); update
   `CHANGELOG.md`.
2. Merge `dev` into `main` (`git checkout main && git merge --ff-only dev`), then tag and push: `git tag vX.Y.Z && git push origin main dev vX.Y.Z`.
3. The [release workflow](.github/workflows/release.yml) builds the five platform binaries, attaches
   them to the GitHub Release and publishes the staged npm packages when `NPM_TOKEN` is configured.
4. Verify the release assets and `npx -y sharpsight --version`.

## Questions?

Read [docs/FAQ.md](docs/FAQ.md) first — it covers setup, troubleshooting and build questions.
Then open a [discussion or issue](https://github.com/Akshat190/sharpsight/issues) — no
question is too small. Happy hacking!
