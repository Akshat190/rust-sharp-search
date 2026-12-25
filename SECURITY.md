# Security policy

sharp-search-rs fetches arbitrary URLs and executes untrusted page scripts (in a sandbox) on a
user's machine, so security reports are very welcome.

## Reporting a vulnerability

Please **do not** open a public issue for security problems. Use GitHub's private vulnerability
reporting: go to the repository's **Security** tab → **Report a vulnerability**.

Include:

- affected version / commit,
- a minimal reproduction (URL or HTML fixture where possible),
- what an attacker can achieve,
- any suggested fix.

You can expect an acknowledgement within a few days and a fix or mitigation plan as soon as the
report is validated. Please give us a reasonable window to ship a fix before public disclosure.

## In scope

- Bypassing the SSRF guard in `src/fetch/net.rs` (reaching localhost, private, link-local or
  cloud-metadata addresses, DNS rebinding, redirects to non-public addresses, non-http(s) schemes).
- Escaping the QuickJS bot-check sandbox in `src/fetch/challenge.rs` / `challenge-bundle/harness.js`
  (reaching filesystem, network, environment or host processes from page scripts).
- Escaping the `<untrusted-web-content>` wrapper in `src/untrusted.rs` or `src/pages.rs`.
- HTTP transport issues in `src/mcp.rs` (cross-origin access from a browser, request smuggling,
  bypassing the `/mcp` path or `POST`-only checks).
- Denial of service that is easy to trigger from a remote page (memory, CPU, recursion) beyond the
  configured fetch/challenge limits.

## Out of scope

- The fact that bot checks are solved / bot-protected pages are fetched at all — that is the tool's
  documented purpose. Please follow sites' terms and robots policies.
- Sites refusing requests because of your IP address.
- Issues in `wreq`, BoringSSL, `rquickjs`, `linkedom`, `scraper` or other upstream dependencies
  should be reported to those projects (and we appreciate a heads-up if it affects us).

## Supported versions

Only the latest released version receives security fixes.
