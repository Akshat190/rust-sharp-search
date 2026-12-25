#!/usr/bin/env node
// Live MCP benchmark for sharp-search-rs: search hit rate, search latency and fetch latency.
// Usage: node scripts/bench.mjs [path-to-sharp-search-binary] [--json]
// Exits after printing a Markdown-friendly summary. Requires network access.
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { resolve } from "node:path";

const args = process.argv.slice(2);
const jsonOut = args.includes("--json");
const exe = resolve(args.find((a) => !a.startsWith("--")) || "dist/sharp-search-x86_64-pc-windows-msvc.exe");
if (!existsSync(exe)) {
  console.error("Binary not found: " + exe + " (pass the path as the first argument)");
  process.exit(2);
}

const SEARCHES = [
  ["rust programming language", ["rust-lang.org"]],
  ["python programming language", ["python.org"]],
  ["wikipedia", ["wikipedia.org"]],
  ["github", ["github.com"]],
  ["stack overflow", ["stackoverflow.com"]],
  ["mozilla firefox", ["mozilla.org"]],
  ["linux kernel", ["kernel.org"]],
  ["typescript", ["typescriptlang.org"]],
  ["node.js", ["nodejs.org"]],
  ["docker", ["docker.com"]],
  ["kubernetes", ["kubernetes.io"]],
  ["postgresql", ["postgresql.org"]],
  ["sqlite", ["sqlite.org"]],
  ["git version control", ["git-scm.com"]],
  ["redis", ["redis.io"]],
  ["blender 3d", ["blender.org"]],
  ["nasa", ["nasa.gov"]],
  ["bbc news", ["bbc.com", "bbc.co.uk"]],
  ["new york times", ["nytimes.com"]],
  ["rust wikipedia", ["en.wikipedia.org", "wikipedia.org"]],
  ["hacker news", ["news.ycombinator.com", "ycombinator.com"]],
  ["openai", ["openai.com"]],
  ["anthropic claude", ["anthropic.com", "claude.ai"]],
  ["go programming language", ["go.dev", "golang.org"]],
  ["cppreference", ["cppreference.com"]],
  ["java", ["oracle.com", "java.com"]],
  ["matplotlib", ["matplotlib.org"]],
  ["numpy", ["numpy.org"]],
  ["react javascript library", ["react.dev", "reactjs.org"]],
  ["tailwind css", ["tailwindcss.com"]],
];
const FETCHES = [
  "https://example.com/",
  "https://en.wikipedia.org/wiki/Rust_(programming_language)",
  "https://www.iana.org/",
  "https://www.rust-lang.org/",
  "https://www.python.org/",
  "https://www.npmjs.com/package/react",
  "https://www.reddit.com/r/programming/",
  "https://lore.kernel.org/lkml/",
  "https://stackoverflow.com/questions/11227809/why-is-processing-a-sorted-array-faster-than-processing-an-unsorted-array",
];
const TOP = 5;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const median = (xs) => { const s = [...xs].sort((a, b) => a - b); return s.length ? s[Math.floor(s.length / 2)] : 0; };
const hostOf = (url) => { try { return new URL(url).hostname.replace(/^www\./, "").toLowerCase(); } catch { return ""; } };

const child = spawn(exe, [], { stdio: ["pipe", "pipe", "pipe"] });
let buffer = "";
let nextId = 1;
const pending = new Map();
child.stdout.setEncoding("utf8");
child.stdout.on("data", (chunk) => {
  buffer += chunk;
  let i;
  while ((i = buffer.indexOf("\n")) >= 0) {
    const line = buffer.slice(0, i).trim();
    buffer = buffer.slice(i + 1);
    if (!line) continue;
    try {
      const msg = JSON.parse(line);
      if (msg.id !== undefined && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id); }
    } catch {}
  }
});
child.stderr.on("data", (d) => process.stderr.write(d));
function rpc(method, params) {
  const id = nextId++;
  const message = { jsonrpc: "2.0", id, method };
  if (params !== undefined) message.params = params;
  return new Promise((resolve, reject) => {
    pending.set(id, resolve);
    child.stdin.write(JSON.stringify(message) + "\n");
    setTimeout(() => { if (pending.delete(id)) reject(new Error("timeout waiting for " + method)); }, 90000);
  });
}
async function call(name, args) {
  const started = performance.now();
  const response = await rpc("tools/call", { name, arguments: args });
  const ms = performance.now() - started;
  const result = response.result || {};
  return { ms, error: !!result.isError, text: result.content?.[0]?.text ?? JSON.stringify(response).slice(0, 200) };
}

try {
  await rpc("initialize", { protocolVersion: "2025-11-25", capabilities: {}, clientInfo: { name: "bench", version: "1" } });
  child.stdin.write(JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }) + "\n");

  const searchLatencies = [];
  const hits = [];
  for (const [query, expected] of SEARCHES) {
    const r = await call("search", { query, limit: TOP });
    searchLatencies.push(r.ms);
    let hit = false;
    if (!r.error) {
      const urls = [...r.text.matchAll(/https?:\/\/[^\s)\]]+/g)].map((m) => m[0]);
      // The first URL of each numbered result is the actual result URL (others are snippets).
      const resultUrls = [...r.text.matchAll(/^\s*\d+\.\s+.*\n\s+(https?:\/\/\S+)/gm)].map((m) => m[1]);
      hit = (resultUrls.length ? resultUrls : urls).slice(0, TOP).some((u) => expected.some((domain) => hostOf(u) === domain || hostOf(u).endsWith("." + domain)));
    }
    hits.push(hit);
    process.stderr.write((hit ? "  hit  " : "  miss ") + query + " (" + Math.round(r.ms) + " ms)\n");
    await sleep(1200);
  }

  const fetchLatencies = [];
  const fetchResults = [];
  for (const url of FETCHES) {
    const r = await call("fetch", { url });
    fetchLatencies.push(r.ms);
    fetchResults.push({ url, ms: Math.round(r.ms), ok: !r.error, error: r.error ? r.text.slice(0, 80) : undefined });
    process.stderr.write((r.error ? "  fail " : "  ok   ") + url.slice(0, 70) + " (" + Math.round(r.ms) + " ms)\n");
  }

  const summary = {
    binary: exe,
    searchHits: hits.filter(Boolean).length + "/" + hits.length,
    searchHitPercent: Math.round((hits.filter(Boolean).length / hits.length) * 100),
    medianSearchMs: Math.round(median(searchLatencies)),
    medianFetchMs: Math.round(median(fetchLatencies)),
    fetchOk: fetchResults.filter((f) => f.ok).length + "/" + fetchResults.length,
    searches: SEARCHES.map(([query, expected], i) => ({ query, expected, hit: hits[i], ms: Math.round(searchLatencies[i]) })),
    fetches: fetchResults,
  };
  if (jsonOut) console.log(JSON.stringify(summary, null, 2));
  else {
    console.log("sharp-search-rs live benchmark (" + exe + ")");
    console.log("  search top-" + TOP + " hits: " + summary.searchHits + " (" + summary.searchHitPercent + "%)");
    console.log("  median search latency: " + summary.medianSearchMs + " ms");
    console.log("  median fetch latency:  " + summary.medianFetchMs + " ms (" + summary.fetchOk + " pages fetched)");
    for (const s of summary.searches) console.log("  " + (s.hit ? "hit " : "miss") + "  " + String(s.ms).padStart(5) + " ms  " + s.query + " -> " + s.expected.join("|"));
    for (const f of summary.fetches) console.log("  " + (f.ok ? "ok  " : "fail") + "  " + String(f.ms).padStart(5) + " ms  " + f.url + (f.error ? "  [" + f.error + "]" : ""));
  }
} catch (error) {
  console.error("benchmark failed: " + error.message);
  process.exitCode = 1;
} finally {
  child.stdin.end();
  child.kill();
}
process.exit(process.exitCode ?? 0);
