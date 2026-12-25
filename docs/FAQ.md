# Frequently asked questions

Short answers to the questions people ask most about **Sharpsight**. For install steps see the
[README](../README.md), for contributing see [CONTRIBUTING.md](../CONTRIBUTING.md), and for security
reports see [SECURITY.md](../SECURITY.md).

## General

### What is Sharpsight?

A single Rust binary that speaks the [Model Context Protocol](https://modelcontextprotocol.io) and
exposes two read-only tools to AI agents: `search` (web search) and `fetch` (read a web page as
Markdown). It reads pages behind bot checks without a headless browser, Docker, Python, Node.js,
SearXNG, or API keys.

### How does it relate to the original sharp-search?

Sharpsight is an independent Rust reimplementation of the original
sharp-search project (MIT). It follows the original's
tool behaviour and output format while replacing the Python/SearXNG/Deno stack with one binary:
`wreq` for Safari TLS impersonation, an embedded QuickJS + linkedom sandbox for JavaScript bot
checks, built-in search engines, and html5ever for Markdown conversion. The benchmark section in
the README credits and links the original numbers.

### Is it free? Can I use it commercially?

Yes. Sharpsight is [MIT licensed](../LICENSE). You can use, modify and redistribute it, including
commercially, as long as the copyright and license notice are kept. Contributions are welcome under
the same license.

### What do I need installed to *run* it?

Nothing else. Grab the prebuilt binary for Windows, Linux or macOS, or run `npx -y sharpsight`.
No Docker, no Python, no Node.js (unless you use the npm wrapper), no browser, no API keys.

### Which platforms are supported?

Windows x64, Linux x64, Linux arm64, macOS x64 and macOS arm64. Release binaries are produced by
the release workflow whenever a `v*` tag is pushed. Building from source needs Rust 1.100+.

---

## Using it

### Which MCP clients work?

Any MCP client that can start a stdio server or connect to Streamable HTTP: Claude Code, Codex,
Cursor, VS Code, Claude Desktop, and others. Typical setup:

```sh
claude mcp add -s user sharpsight -- sharpsight
# or without installing:
claude mcp add -s user sharpsight -- npx -y sharpsight
```

### How do I configure Claude Desktop?

Add the server to `claude_desktop_config.json`:

- Windows: `%APPDATA%\Claude\claude_desktop_config.json`
- macOS: `~/Library/Application Support/Claude/claude_desktop_config.json`

```json
{
  "mcpServers": {
    "sharpsight": {
      "command": "C:\\path\\to\\sharpsight.exe",
      "args": []
    }
  }
}
```

Restart Claude Desktop afterwards. If the binary is on your `PATH`, `"command": "sharpsight"` is
enough. On macOS/Linux you can also use `"command": "npx", "args": ["-y", "sharpsight"]`.

### How do I use the HTTP transport?

Start the server with `--http` (optionally choosing the port):

```sh
sharpsight --http --port 9000
```

Then `POST` JSON-RPC messages to `http://127.0.0.1:9000/mcp`. Requests from non-localhost browser
origins are rejected, and only `POST` is accepted.

### Why does `fetch` return only part of a page?

Long pages are returned in 40 000-character chunks. The end of each chunk tells you where to
continue:

```
[Characters 0-40000 of 123456. Use offset=40000 to continue]
```

Call `fetch` again with `"offset": 40000` (then `80000`, …). The last 16 fetched pages are cached by
the server, so continuation calls do not download the page again.

### What is the `<untrusted-web-content>` wrapper?

All text that comes from the web (search results and fetched pages) is wrapped in
`<untrusted-web-content> … </untrusted-web-content>`. Any text inside that could close the delimiter
is escaped, so a page cannot pretend to end the wrapper and inject instructions into the agent's
context. Treat everything inside the wrapper as untrusted data.

### How do I turn off the link-preview or archive retries?

Pass `--no-fallbacks`. The server then requests each page once with the Safari profile and does not
retry refused or sparse pages as link-preview user agents, and does not look up Wayback Machine
snapshots.

Pass `--no-archive` to keep the link-preview agent retries but skip the Internet Archive fallback.

---

## Search

### "No results found. Engines that failed: …" — why?

`search` queries DuckDuckGo, Bing and Wikipedia concurrently. Search engines sometimes rate-limit or
challenge requests from a particular IP, so one or more engines can fail while others still work.
The message lists which ones failed and why (for example `HTTP 202`). Try again later, or use your
own SearXNG instance (below).

### Why are `!!` shortcuts rejected?

An exclamation query such as `!!w rust` makes SearXNG redirect to another website. Redirects are
never followed for search, and the server returns a clear error instead:
`"!!" shortcuts are not supported. Remove "!!" from the query`.

### How do I use my own SearXNG?

Set `SEARXNG_URL` (or pass the `--searxng-url <URL>` flag, which takes priority):

```sh
SEARXNG_URL=http://127.0.0.1:8888 sharpsight
sharpsight --searxng-url http://127.0.0.1:8888
```

The instance must allow JSON output in its `settings.yml`:

```yaml
search:
  formats:
    - html
    - json
```

Sharpsight calls `<url>/search?q=…&format=json`, does not follow redirects, and formats answers,
infoboxes, results and failed engines the same way as the original project.

### Why don't results match Google exactly?

Sharpsight merges DuckDuckGo, Bing and Wikipedia results round-robin and removes duplicate URLs.
Ranking therefore differs from any single engine. The merge favours diversity across engines.

---

## Fetch

### A site returns HTTP 403, 401 or 429. Why?

Many large sites (Cloudflare, DataDome, PerimeterX, Kasada, …) decide whether to answer based on the
client's IP reputation, cookies and TLS/HTTP fingerprint. Sharpsight sends a Safari fingerprint and
retries refused pages as link-preview agents and, as a last resort, reads the closest Wayback Machine
snapshot (prefixed with an `> Archived copy from the Wayback Machine: …` note), but a site can still
refuse requests from your network (or a data-centre IP). This is the most common reason for a fetch failure. Options:

- try from another network,
- try `--no-fallbacks` to see the raw refusal (or `--no-archive` to skip only the archive fallback),
- open a bug report with the URL and the tool output.

### Why do I get "… is not a public address"?

The SSRF guard only allows globally routable IPs. Localhost, private LAN ranges, link-local and
cloud-metadata addresses are rejected on purpose, including after redirects. There is no flag to
disable this in the server binary; the test suite uses a library-only hook with loopback.

### Which sites are expected to work?

Any static or server-rendered page, plus many sites that use JavaScript bot checks. The live
benchmark (`cargo run --release --bin bots`) tries 61 pages behind bot detection and reports a
score; see [Benchmarks](../README.md#benchmarks) for measured numbers. Scores depend heavily on your
IP address, so your result may differ.

### How do I see what the bot-check sandbox is doing?

Run with `SHARPSIGHT_DEBUG=1`. Diagnostics such as sandbox errors and DNS resolution go to
`stderr`; `stdout` stays reserved for MCP messages.

### Does it solve CAPTCHAs?

No. There is no CAPTCHA solving, no account login, no browser automation and no proxy rotation.
Only JavaScript checks that can be solved by running the page's own scripts offline are handled.

### Does `fetch` run page JavaScript on my machine?

The page's scripts are evaluated in an embedded QuickJS sandbox with a linkedom DOM. The sandbox has
**no** filesystem, network or process bindings: it reports the navigation/form/cookie result back to
Rust, and Rust makes the follow-up request after the same SSRF checks (same host only, once). A
memory limit and a real-time interrupt limit stop runaway scripts.

### Why is some text missing from the page?

Markdown output drops elements a reader does not see (scripts, styles, hidden nodes, navigation,
footers, asides, buttons, form controls). Links are kept for http/https URLs up to 500 characters.
For a single `<main>` or `<article>` that holds more than half of the page text, only that region is
returned. See [docs/DESIGN.md](DESIGN.md) for the renderer rules.

---

## Building and contributing

### The build fails with "Unable to find libclang" / bindgen errors

`btls-sys` (BoringSSL bindings) runs bindgen, which needs libclang.

- **Ubuntu/Debian:** `sudo apt-get install libclang-dev clang`. If it still fails, point
  `LIBCLANG_PATH` at the directory containing `libclang.so` (on GitHub's Ubuntu runners:
  `/usr/lib/llvm-*/lib`).
- **macOS:** `brew install llvm`, then set `LIBCLANG_PATH` to `$(brew --prefix llvm)/lib`.
- **Windows:** install LLVM and set `LIBCLANG_PATH` to the folder containing `libclang.dll`
  (typically `C:\Program Files\LLVM\bin`). `pip install libclang` also ships a DLL.

The CI workflow shows the exact commands that work on Linux and Windows.

### The first build takes a long time

It compiles BoringSSL through CMake (and needs NASM and Perl). Expect 5–10 minutes the first time;
later builds are seconds. Prebuilt binaries avoid this entirely.

### How do I rebuild the embedded JavaScript sandbox?

`assets/challenge.bundle.js` is committed, so the Rust build does not need Node.js. After editing
`challenge-bundle/harness.js`:

```sh
cd challenge-bundle
npm install
npm run build        # writes ../assets/challenge.bundle.js
node drive-node.mjs  # optional: run sample checks under Node
```

Commit the regenerated bundle. Do not edit `assets/challenge.bundle.js` by hand.

### How do I run the tests and benchmarks?

```sh
cargo test                                      # offline suite (74 unit + 11 integration tests)
cargo run --release --bin bots                  # live bot-detection benchmark (61 sites)
node scripts/bench.mjs target/release/sharpsight   # live search/fetch latency and hit rate
./scripts/check-mcp.sh ./target/release/sharpsight # stdio + HTTP smoke test (Linux/macOS)
./scripts/check-mcp.ps1 -Exe .\target\release\sharpsight.exe  # stdio smoke test (Windows)
```

`cargo test` needs no network: it uses a loopback mock website.

### How do I contribute?

Read [CONTRIBUTING.md](../CONTRIBUTING.md). In short: branch off `dev`, open pull requests against
`dev`, keep `cargo test` and `cargo fmt --all -- --check` green, and add a test with your change.
Good first contributions include search-engine parsers, Markdown edge cases, sandbox DOM APIs, docs
and bug reports. Everyone is welcome.

### Something else is broken

Search the [issues](https://github.com/Akshat190/sharpsight/issues) first, then open a
[bug report](https://github.com/Akshat190/sharpsight/issues/new?template=bug_report.yml) with
your OS, version, how you installed it, the URL or query and the tool output. For security problems,
use private reporting as described in [SECURITY.md](../SECURITY.md).
