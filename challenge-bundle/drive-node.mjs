import "./happy-dom.bundle.js";
const say = (s) => process.stdout.write(s + "\n");
export async function solve(url, html) {
  globalThis.__sharpStart(url, html);
  for (let i = 0; i < 5000; i++) {
    await new Promise((r) => setImmediate(r));
    if (globalThis.__sharpDone()) break;
    const due = globalThis.__sharpNextDue();
    if (due < 0 || due > globalThis.__sharpWaitMs) break;
    globalThis.__sharpRunTimers(due);
  }
  return globalThis.__sharpResult();
}
const BOT_CHECK = '<form method="GET" action="/checked"><input type="hidden" name="solution"></form><script>document.cookie = "passed=1";document.addEventListener("DOMContentLoaded", async () => { const form = document.forms[0];form.elements.namedItem("solution").value = await (async (e) => e + e)("ab"); form.requestSubmit() })</script>';
say("BOT_CHECK: " + JSON.stringify(await solve("https://site.test/checked", BOT_CHECK)));
say("BOT_CHECK expected: " + JSON.stringify({ method: "GET", url: "https://site.test/checked?solution=abab", cookie: "passed=1" }));

const POST_CHECK = '<form action="/submit" method="post"><input name="token" value="x y"><textarea name="note">hello</textarea></form><script>setTimeout(() => { document.cookie = "s=1; path=/"; document.forms[0].submit(); }, 250)</script>';
say("POST: " + JSON.stringify(await solve("https://site.test/check", POST_CHECK)));

const LOC_CHECK = '<p>one</p><script>document.addEventListener("DOMContentLoaded", () => { setTimeout(() => { window.location.href = "/next?ok=1"; }, 50); });</script>';
say("LOC: " + JSON.stringify(await solve("https://site.test/start", LOC_CHECK)));

const LOOP = '<p>loop</p><script>setInterval(() => {}, 10);</script>';
say("EMPTY: " + JSON.stringify(await solve("https://site.test/loop", LOOP)));

const CLICK = '<form action="search" method="get"><input name="q" value="rust"><button type="submit">Go</button></form><script>document.querySelector("button").click();</script>';
say("CLICK: " + JSON.stringify(await solve("https://site.test/app/", CLICK)));
