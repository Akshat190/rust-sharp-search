//! Solves JavaScript bot checks offline.
//!
//! The embedded bundle (linkedom DOM + a small harness, built from \`challenge-bundle/\`) is evaluated
//! in QuickJS with a memory limit and a real-time interrupt limit. No host filesystem, network or
//! process bindings are exposed. The harness reports the first navigation the page's scripts
//! trigger; the caller performs the actual request.

use std::time::{Duration, Instant};

use rquickjs::{Context, Function, Runtime};
use serde_json::Value;

use crate::fetch::FetchConfig;

/// The embedded linkedom + harness bundle (assets/challenge.bundle.js).
const BUNDLE: &str = include_str!("../../assets/challenge.bundle.js");

/// The navigation a bot check triggers, as reported by the harness.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChallengeStep {
    pub method: String,
    pub url: String,
    pub body: Option<String>,
    pub kind: Option<String>,
    pub cookie: Option<String>,
}

/// Run the page's scripts offline. Returns None if no navigation is triggered within the wait,
/// if the scripts exceed the limits, or if anything fails.
pub fn run_scripts(url: &str, html: &str, cfg: &FetchConfig) -> Option<ChallengeStep> {
    let result =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_inner(url, html, cfg)));
    result.ok().flatten()
}

fn debug(message: impl std::fmt::Display) {
    if std::env::var_os("SHARP_SEARCH_DEBUG").is_some() {
        eprintln!("sharp-search challenge: {message}");
    }
}

fn run_inner(url: &str, html: &str, cfg: &FetchConfig) -> Option<ChallengeStep> {
    let runtime = Runtime::new()
        .map_err(|e| debug(format!("runtime: {e}")))
        .ok()?;
    runtime.set_memory_limit(cfg.challenge_memory_bytes.max(1 << 20));
    runtime.set_max_stack_size(4 << 20);
    let limit = Duration::from_secs(cfg.challenge_seconds.max(1));
    let started = Instant::now();
    runtime.set_interrupt_handler(Some(Box::new(move || started.elapsed() > limit)));

    let context = Context::full(&runtime)
        .map_err(|e| debug(format!("context: {e}")))
        .ok()?;
    let value = context
        .with(|ctx| -> rquickjs::Result<Option<Value>> {
            // rquickjs ships QuickJS without Intl; linkedom's cssom only needs NumberFormat.
            let _ = ctx.eval::<(), _>(
                "if (typeof Intl === 'undefined') { globalThis.Intl = { NumberFormat: function () { return { format: function (value) { return String(Number(value)); } }; } }; }",
            );
            if let Err(error) = ctx.eval::<(), _>(BUNDLE) {
                let caught = ctx.catch();
                let message = caught
                    .as_exception()
                    .and_then(|exception| exception.message())
                    .unwrap_or_else(|| format!("{caught:?}"));
                debug(format!("bundle: {error}: {message}"));
                return Err(error);
            }
            let globals = ctx.globals();
            let start: Function = globals.get("__sharpStart")?;
            start.call::<_, ()>((url, html)).map_err(|e| { debug(format!("start: {e}")); e })?;

            let done: Function = globals.get("__sharpDone")?;
            let next_due: Function = globals.get("__sharpNextDue")?;
            let run_timers: Function = globals.get("__sharpRunTimers")?;
            let wait_ms: f64 = globals.get::<_, f64>("__sharpWaitMs").unwrap_or(5000.0);

            for _ in 0..20_000 {
                // Run promise jobs; a throwing job is ignored like a page error.
                let _ = ctx.drain_jobs();
                if done.call::<_, bool>(())? {
                    break;
                }
                let due: f64 = next_due.call(())?;
                if !(due >= 0.0) || due > wait_ms {
                    break;
                }
                let _ = run_timers.call::<_, f64>((due,))?;
            }

            let json: String = ctx.eval("JSON.stringify(__sharpResult())")?;
            Ok(serde_json::from_str::<Value>(&json).ok())
        })
        .map_err(|error| debug(format!("sandbox: {error}")))
        .ok()
        .flatten()?;

    let object = value.as_object()?;
    let method = object.get("method")?.as_str()?.to_string();
    let url = object.get("url")?.as_str()?.to_string();
    if method.is_empty() || url.is_empty() {
        return None;
    }
    let text = |key: &str| object.get(key).and_then(Value::as_str).map(str::to_string);
    Some(ChallengeStep {
        method,
        url,
        body: text("body"),
        kind: text("type"),
        cookie: text("cookie"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOT_CHECK: &str = r#"<form method="GET" action="/checked"><input type="hidden" name="solution"></form><script>document.cookie = "passed=1";document.addEventListener("DOMContentLoaded", async () => { const form = document.forms[0]; form.elements.namedItem("solution").value = await (async (e) => e + e)("ab"); form.requestSubmit() })</script>"#;

    fn cfg() -> FetchConfig {
        FetchConfig::default()
    }

    #[test]
    fn solves_bot_check() {
        let step = run_scripts("https://site.test/checked", BOT_CHECK, &cfg()).expect("step");
        assert_eq!(step.method, "GET");
        assert_eq!(step.url, "https://site.test/checked?solution=abab");
        assert_eq!(step.cookie.as_deref(), Some("passed=1"));
    }

    #[test]
    fn post_form_fields_and_cookies() {
        let html = r#"<form action="/submit" method="post"><input name="token" value="x y"><textarea name="note">hello</textarea></form><script>setTimeout(() => { document.cookie = "s=1; path=/"; document.forms[0].submit(); }, 250)</script>"#;
        let step = run_scripts("https://site.test/check", html, &cfg()).expect("step");
        assert_eq!(step.method, "POST");
        assert_eq!(step.url, "https://site.test/submit");
        assert_eq!(step.body.as_deref(), Some("token=x%20y&note=hello"));
        assert_eq!(
            step.kind.as_deref(),
            Some("application/x-www-form-urlencoded")
        );
        assert_eq!(step.cookie.as_deref(), Some("s=1"));
    }

    #[test]
    fn location_assignment_is_a_navigation() {
        let html = r#"<p>one</p><script>setTimeout(() => { window.location.href = "/next?ok=1"; }, 50);</script>"#;
        let step = run_scripts("https://site.test/start", html, &cfg()).expect("step");
        assert_eq!(step.url, "https://site.test/next?ok=1");
    }

    #[test]
    fn plain_page_has_no_navigation() {
        let html = r#"<p>loop</p><script>setInterval(() => {}, 10);</script>"#;
        assert_eq!(run_scripts("https://site.test/loop", html, &cfg()), None);
    }

    #[test]
    fn memory_is_limited() {
        let mut c = cfg();
        c.challenge_memory_bytes = 32 << 20;
        let html =
            r#"<script>const kept = []; for (;;) kept.push(new Uint8Array(5e6).fill(1))</script>"#;
        assert_eq!(run_scripts("https://site.test/oom", html, &c), None);
    }

    #[test]
    fn time_is_limited() {
        let mut c = cfg();
        c.challenge_seconds = 1;
        let started = Instant::now();
        let html = r#"<script>for (;;);</script>"#;
        assert_eq!(run_scripts("https://site.test/loop", html, &c), None);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn no_host_access_after_escaping_the_sandbox() {
        // There is no Deno/process/require and fetch is a stub; nothing reaches the host.
        let html = r#"<script>const host = document.constructor.constructor("return globalThis")(); const tried = []; try { host.Deno.readTextFileSync("/etc/hostname"); tried.push("read") } catch (e) { tried.push(e.name) } host.fetch("https://example.com/").then(() => tried.push("fetched"), (e) => tried.push(e.name)).then(() => location.href = "/?" + tried.join(","))</script>"#;
        let step = run_scripts("https://site.test/checked", html, &cfg()).expect("step");
        assert!(step.url.starts_with("https://site.test/?"), "{}", step.url);
        // Deno is undefined inside the sandbox and fetch rejects: nothing reached the host.
        assert!(step.url.contains("TypeError"), "{}", step.url);
        assert!(!step.url.contains("fetched"), "{}", step.url);
    }

    #[test]
    fn window_location_assignment_navigates() {
        let html = r#"<script>window.location = "/assigned?x=1";</script>"#;
        let step = run_scripts("https://site.test/start", html, &cfg()).expect("step");
        assert_eq!(step.method, "GET");
        assert_eq!(step.url, "https://site.test/assigned?x=1");
    }

    #[test]
    fn location_assign_and_replace_navigate() {
        for (call, expected) in [
            ("location.assign('/assign')", "https://site.test/assign"),
            (
                "location.replace('/replace?q=1')",
                "https://site.test/replace?q=1",
            ),
        ] {
            let html = format!("<script>setTimeout(() => {{ {call} }}, 10)</script>");
            let step = run_scripts("https://site.test/start", &html, &cfg()).expect(call);
            assert_eq!(step.url, expected, "{call}");
        }
    }

    #[test]
    fn cookie_assignments_accumulate() {
        let html = r#"<form action="/done" method="get"><input name="ok" value="1"></form><script>document.cookie = "a=1; path=/"; document.cookie = "b=2; path=/"; document.forms[0].submit();</script>"#;
        let step = run_scripts("https://site.test/check", html, &cfg()).expect("step");
        assert_eq!(step.cookie.as_deref(), Some("a=1; b=2"));
        assert_eq!(step.url, "https://site.test/done?ok=1");
    }

    #[test]
    fn form_payload_skips_unchecked_and_disabled_fields() {
        let html = r#"<form action="/save" method="post"><input name="keep" value="yes"><input type="checkbox" name="unchecked"><input type="checkbox" name="checked" checked value="on"><input name="off" value="no" disabled><button name="send" value="1">Go</button></form><script>document.forms[0].submit();</script>"#;
        let step = run_scripts("https://site.test/check", html, &cfg()).expect("step");
        assert_eq!(step.method, "POST");
        assert_eq!(step.url, "https://site.test/save");
        assert_eq!(step.body.as_deref(), Some("keep=yes&checked=on"));
    }

    #[test]
    fn clicked_submit_button_submits_its_form() {
        let html = r#"<form action="/search" method="get"><input name="q" value="rust"><button type="submit" name="go" value="1">Go</button></form><script>document.querySelector("button").click();</script>"#;
        let step = run_scripts("https://site.test/app/", html, &cfg()).expect("step");
        assert_eq!(step.method, "GET");
        assert_eq!(step.url, "https://site.test/search?q=rust&go=1");
    }
}
