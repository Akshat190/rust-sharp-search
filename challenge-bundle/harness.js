// Sharp Search challenge harness — bundled with linkedom into the embedded QuickJS sandbox.
// Exposes a deterministic, synchronous-drive API on globalThis:
//   __sharpStart(url, html) -> sets up the page and runs its inline scripts + DOMContentLoaded
//   __sharpDone()           -> true once a navigation has been triggered
//   __sharpResult()         -> {method, url, body?, type?, cookie?} or {}
//   __sharpNextDue()        -> virtual ms of the next timer, or -1
//   __sharpRunTimers(t)     -> run all timers due at virtual time t
import { parseHTML } from "linkedom";

const WAIT_MS = 5000;

// ---------- URL ----------
function splitUrl(s) {
  const m = /^([a-zA-Z][a-zA-Z0-9+.-]*):\/\/([^\/?#]*)([^?#]*)(\?[^#]*)?(#.*)?$/.exec(s);
  if (!m) return null;
  return { protocol: m[1].toLowerCase() + ":", authority: m[2], pathname: m[3] || "/", search: m[4] || "", hash: m[5] || "" };
}
function parseAuthority(a) {
  let host = a, userinfo = "";
  const at = host.lastIndexOf("@");
  if (at >= 0) { userinfo = host.slice(0, at + 1); host = host.slice(at + 1); }
  let hostname = host, port = "";
  if (host.startsWith("[")) {
    const end = host.indexOf("]");
    if (end >= 0) { hostname = host.slice(0, end + 1); if (host[end + 1] === ":") port = host.slice(end + 2); }
  } else {
    const colon = host.lastIndexOf(":");
    if (colon >= 0 && /^\d*$/.test(host.slice(colon + 1))) { hostname = host.slice(0, colon); port = host.slice(colon + 1); }
  }
  return { host, hostname, port, userinfo };
}
function normalizePath(p) {
  const out = [];
  for (const seg of p.split("/")) {
    if (seg === ".") continue;
    if (seg === "..") { if (out.length > 1) out.pop(); continue; }
    out.push(seg);
  }
  let r = out.join("/");
  if (!r.startsWith("/")) r = "/" + r;
  return r;
}
function resolveUrl(input, base) {
  input = String(input == null ? "" : input).trim();
  if (!input) return base || "about:blank";
  if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(input)) return input;
  const b = splitUrl(base || "about:blank");
  if (!b) return input;
  const { authority, pathname } = b;
  const origin = b.protocol + "//" + authority;
  if (input.startsWith("//")) return b.protocol + input;
  if (input.startsWith("#")) return origin + pathname + b.search + input;
  if (input.startsWith("?")) {
    const hashAt = input.indexOf("#");
    return origin + pathname + (hashAt >= 0 ? input.slice(0, hashAt) + input.slice(hashAt) : input);
  }
  const hashAt = input.indexOf("#");
  const beforeHash = hashAt >= 0 ? input.slice(0, hashAt) : input;
  const frag = hashAt >= 0 ? input.slice(hashAt) : "";
  const qAt = beforeHash.indexOf("?");
  const pathPart = qAt >= 0 ? beforeHash.slice(0, qAt) : beforeHash;
  const queryPart = qAt >= 0 ? beforeHash.slice(qAt) : "";
  const absPath = pathPart.startsWith("/") ? pathPart : pathname.slice(0, pathname.lastIndexOf("/") + 1) + pathPart;
  return origin + normalizePath(absPath) + (queryPart || (pathPart.startsWith("/") ? b.search : b.search)) + frag;
}
class URLShim {
  constructor(input, base) { this._set(resolveUrl(input, base)); }
  _set(href) {
    const p = splitUrl(String(href));
    if (!p) throw new TypeError("Invalid URL: " + href);
    const a = parseAuthority(p.authority);
    this._protocol = p.protocol; this._userinfo = a.userinfo; this._hostname = a.hostname; this._port = a.port;
    this._pathname = normalizePath(p.pathname); this._search = p.search; this._hash = p.hash;
  }
  _str() { return this.protocol + "//" + this._userinfo + this._host + this._pathname + this._search + this._hash; }
  get href() { return this._str(); }
  set href(v) { this._set(v); }
  get origin() { return this._protocol + "//" + this._host; }
  get protocol() { return this._protocol; }
  set protocol(v) { this._protocol = String(v).replace(/:?$/, ":"); }
  get host() { return this._hostname + (this._port ? ":" + this._port : ""); }
  set host(v) { const a = parseAuthority(String(v)); this._hostname = a.hostname; this._port = a.port; }
  get hostname() { return this._hostname; }
  set hostname(v) { this._hostname = String(v); }
  get port() { return this._port; }
  set port(v) { this._port = String(v); }
  get pathname() { return this._pathname; }
  set pathname(v) { this._pathname = normalizePath("/" + String(v).replace(/^\/+/, "")); }
  get search() { return this._search; }
  set search(v) { v = String(v); this._search = v ? (v.startsWith("?") ? v : "?" + v) : ""; }
  get hash() { return this._hash; }
  set hash(v) { v = String(v); this._hash = v ? (v.startsWith("#") ? v : "#" + v) : ""; }
  get username() { return this._userinfo.replace(/:.*/, "").replace(/@$/, ""); }
  get password() { const x = this._userinfo.replace(/@$/, ""); const i = x.indexOf(":"); return i >= 0 ? x.slice(i + 1) : ""; }
  toString() { return this.href; }
  toJSON() { return this.href; }
}
function encodeForm(pairs) {
  return pairs.map(([k, v]) => encodeURIComponent(k) + "=" + encodeURIComponent(v)).join("&");
}
class URLSearchParamsShim {
  constructor(init) {
    this._p = [];
    if (typeof init === "string") {
      for (const part of init.replace(/^\?/, "").split("&")) {
        if (!part) continue;
        const i = part.indexOf("=");
        const k = i >= 0 ? part.slice(0, i) : part, v = i >= 0 ? part.slice(i + 1) : "";
        this._p.push([decodeURIComponent(k.replace(/\+/g, " ")), decodeURIComponent(v.replace(/\+/g, " "))]);
      }
    } else if (Array.isArray(init)) for (const [k, v] of init) this._p.push([String(k), String(v)]);
    else if (init && typeof init === "object") for (const k of Object.keys(init)) this._p.push([k, String(init[k])]);
  }
  append(k, v) { this._p.push([String(k), String(v)]); }
  set(k, v) { k = String(k); this._p = this._p.filter(p => p[0] !== k); this._p.push([k, String(v)]); }
  get(k) { const f = this._p.find(p => p[0] === k); return f ? f[1] : null; }
  getAll(k) { return this._p.filter(p => p[0] === k).map(p => p[1]); }
  has(k) { return this._p.some(p => p[0] === k); }
  delete(k) { this._p = this._p.filter(p => p[0] !== k); }
  forEach(fn) { for (const [k, v] of this._p) fn(v, k, this); }
  entries() { return this._p[Symbol.iterator](); }
  keys() { return this._p.map(p => p[0])[Symbol.iterator](); }
  values() { return this._p.map(p => p[1])[Symbol.iterator](); }
  [Symbol.iterator]() { return this.entries(); }
  toString() { return encodeForm(this._p); }
}

// ---------- state ----------
let S = null;
function newState() {
  return {
    now: 0, timers: new Map(), nextTimerId: 1,
    nav: null, cookies: new Map(), pageUrl: "about:blank", url: null,
    document: null, windowObj: null, readyState: "loading", started: false,
  };
}
function schedule(fn, ms, args, repeat) {
  if (typeof fn !== "function") { const code = String(fn); fn = () => (0, eval)(code); }
  const id = S.nextTimerId++;
  const delay = Math.max(0, Number(ms) || 0);
  S.timers.set(id, { id, due: S.now + delay, interval: repeat ? Math.max(1, delay) : 0, fn, args });
  return id;
}
function clearTimer(id) { S.timers.delete(id); }
function navTo(url, method, body, type) {
  if (!S || S.nav) return;
  dbg("navTo " + url + " " + method + " :: " + String(new Error().stack || "").split("\n").slice(1, 5).join(" | "));
  method = String(method || "GET").toUpperCase();
  if (method === "DIALOG") return;
  const target = resolveUrl(String(url), S.pageUrl);
  const info = { method, url: target };
  if (body !== undefined && body !== null && method !== "GET" && method !== "HEAD") {
    info.body = String(body);
    if (type) info.type = String(type);
  }
  const cookie = [...S.cookies.entries()].map(([k, v]) => k + "=" + v).join("; ");
  if (cookie) info.cookie = cookie;
  S.nav = info;
}

function makeElements(form, document) {
  const controls = [];
  const all = form.querySelectorAll("input,button,select,textarea,fieldset,object,output");
  for (const el of all) if (el.getAttribute && el.getAttribute("name")) controls.push(el);
  const named = (name) => controls.find(el => el.getAttribute("name") === name) || null;
  const elements = {
    get length() { return controls.length; },
    namedItem(name) { return named(String(name)); },
    item(i) { return controls[i] || null; },
  };
  for (const el of controls) {
    const n = el.getAttribute("name");
    if (!(n in elements)) {
      try { Object.defineProperty(elements, n, { get() { return named(n); }, enumerable: true, configurable: true }); } catch {}
    }
  }
  controls.forEach((el, i) => { elements[i] = el; });
  return elements;
}
function collectFields(form) {
  const fields = [];
  for (const el of form.querySelectorAll("input,select,textarea")) {
    if (el.hasAttribute && el.hasAttribute("disabled")) continue;
    const name = el.getAttribute("name");
    if (!name) continue;
    const tag = String(el.tagName || "").toLowerCase();
    if (tag === "input") {
      const type = String(el.getAttribute("type") || "text").toLowerCase();
      if (["submit", "button", "image", "reset", "file"].includes(type)) continue;
      const checked = (() => {
        try { if (typeof el.checked === "boolean") return el.checked; } catch {}
        return !!(el.hasAttribute && el.hasAttribute("checked"));
      })();
      if ((type === "checkbox" || type === "radio") && !checked) continue;
      fields.push([name, type === "checkbox" || type === "radio" ? (el.value || "on") : (el.value || "")]);
    } else if (tag === "select") {
      const opts = el.querySelectorAll("option");
      let val = el.value;
      if (val === undefined || val === null || val === "") {
        const sel = opts.find(o => o.hasAttribute && o.hasAttribute("selected")) || opts[0];
        val = sel ? (sel.getAttribute("value") ?? sel.textContent ?? "") : "";
      }
      fields.push([name, String(val)]);
    } else {
      fields.push([name, String(el.value ?? el.textContent ?? "")]);
    }
  }
  return fields;
}
function buildNavigation(form, submitter) {
  const methodAttr = String((submitter && submitter.getAttribute && submitter.getAttribute("formmethod")) || form.getAttribute("method") || "get").toLowerCase();
  const method = ["post", "dialog"].includes(methodAttr) ? methodAttr : "get";
  if (method === "dialog") return;
  const action = (submitter && submitter.getAttribute && submitter.getAttribute("formaction")) || form.getAttribute("action") || S.pageUrl;
  const target = resolveUrl(action, S.pageUrl);
  const enctype = String((submitter && submitter.getAttribute && submitter.getAttribute("formenctype")) || form.getAttribute("enctype") || "application/x-www-form-urlencoded").toLowerCase();
  const pairs = collectFields(form);
  if (submitter && submitter.getAttribute && submitter.getAttribute("name")) {
    const submitValue = submitter.getAttribute("value") ?? submitter.value ?? "";
    pairs.push([submitter.getAttribute("name"), String(submitValue)]);
  }
  if (method === "get") {
    const q = encodeForm(pairs);
    if (!q) return navTo(target, "GET");
    const p = splitUrl(target);
    navTo(target + (p && p.search ? "&" : "?") + q, "GET");
  } else {
    let body = encodeForm(pairs), type = "application/x-www-form-urlencoded";
    if (enctype.startsWith("multipart/form-data")) {
      const boundary = "----sharpSearchBoundary" + Math.random().toString(16).slice(2);
      body = pairs.map(([k, v]) => "--" + boundary + "\r\nContent-Disposition: form-data; name=\"" + k + "\"\r\n\r\n" + v + "\r\n").join("") + "--" + boundary + "--\r\n";
      type = "multipart/form-data; boundary=" + boundary;
    } else if (enctype === "text/plain") {
      body = pairs.map(([k, v]) => k + "=" + v + "\r\n").join("");
      type = "text/plain";
    }
    navTo(target, "POST", body, type);
  }
}

// Globals needed by linkedom itself, installed before parsing any HTML (QuickJS has no URL,
// TextEncoder, timers, Date.now or console; Node does).
function installBaseGlobals() {
  const g = globalThis;
  const set = (k, v) => { try { Object.defineProperty(g, k, { value: v, writable: true, configurable: true }); } catch { try { g[k] = v; } catch {} } };
  set("URL", URLShim);
  set("URLSearchParams", URLSearchParamsShim);
  set("setTimeout", (fn, ms, ...args) => schedule(fn, ms, args, false));
  set("setInterval", (fn, ms, ...args) => schedule(fn, ms, args, true));
  set("clearTimeout", clearTimer);
  set("clearInterval", clearTimer);
  set("requestAnimationFrame", (fn) => schedule(() => fn(S.now), 16, [], false));
  set("cancelAnimationFrame", clearTimer);
  set("queueMicrotask", (fn) => { Promise.resolve().then(fn); });
  set("performance", { now: () => S.now, timeOrigin: 0 });
  const RealDate = Date;
  try {
    set("Date", class extends RealDate {
      constructor(...a) { if (a.length === 0) super(S.now); else super(...a); }
      static now() { return S.now; }
    });
  } catch {}
  set("console", { log: () => {}, warn: () => {}, error: () => {}, info: () => {}, debug: () => {}, trace: () => {} });
  if (!g.TextEncoder) {
    set("TextEncoder", class {
      encode(s) {
        s = String(s); const out = [];
        for (let i = 0; i < s.length; i++) {
          let c = s.charCodeAt(i);
          if (c < 0x80) out.push(c);
          else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63));
          else out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
        }
        return new Uint8Array(out);
      }
    });
  }
  if (!g.TextDecoder) {
    set("TextDecoder", class {
      decode(buf) {
        if (!buf) return "";
        const b = buf instanceof Uint8Array ? buf : new Uint8Array(buf);
        let s = "";
        for (let i = 0; i < b.length;) {
          const c = b[i++];
          if (c < 0x80) s += String.fromCharCode(c);
          else if (c < 0xe0) s += String.fromCharCode(((c & 31) << 6) | (b[i++] & 63));
          else s += String.fromCharCode(((c & 15) << 12) | ((b[i++] & 63) << 6) | (b[i++] & 63));
        }
        return s;
      }
    });
  }
}
let locationObj = null;
const dbg = (m) => { try { if (typeof globalThis.__dbg === "function") globalThis.__dbg(m); } catch {} };

function setupPage(document, lw) {
  const define = (obj, key, desc) => { try { Object.defineProperty(obj, key, desc); } catch {} };
  define(document, "forms", { get() { return document.querySelectorAll("form"); }, configurable: true });
  define(document, "scripts", { get() { return document.getElementsByTagName("script"); }, configurable: true });
  define(document, "readyState", { get() { return S.readyState; }, configurable: true });
  define(document, "defaultView", { get() { return lw; }, configurable: true });
  define(document, "location", { get() { return locationObj; }, set(v) { navTo(v); }, configurable: true });
  define(document, "URL", { get() { return S.pageUrl; }, configurable: true });
  define(document, "documentURI", { get() { return S.pageUrl; }, configurable: true });
  define(document, "domain", { get() { return S.url.hostname; }, configurable: true });
  define(document, "cookie", {
    get() { return [...S.cookies.entries()].map(([k, v]) => k + "=" + v).join("; "); },
    set(v) {
      const pair = String(v).split(";")[0].trim();
      if (!pair) return;
      const i = pair.indexOf("=");
      if (i > 0) S.cookies.set(pair.slice(0, i).trim(), pair.slice(i + 1).trim());
    },
    configurable: true,
  });

  const formActions = {
    submit() { buildNavigation(this); },
    requestSubmit(submitter) { buildNavigation(this, submitter && submitter.tagName ? submitter : null); },
  };
  for (const form of document.querySelectorAll("form")) {
    define(form, "method", {
      get() { const m = String(this.getAttribute("method") || "get").toLowerCase(); return ["post", "dialog"].includes(m) ? m : "get"; },
      set(v) { this.setAttribute("method", String(v)); }, configurable: true,
    });
    define(form, "action", {
      get() { return resolveUrl(this.getAttribute("action") || "", S.pageUrl); },
      set(v) { this.setAttribute("action", String(v)); }, configurable: true,
    });
    define(form, "enctype", {
      get() { return String(this.getAttribute("enctype") || "application/x-www-form-urlencoded"); },
      set(v) { this.setAttribute("enctype", String(v)); }, configurable: true,
    });
    const elements = makeElements(form, document);
    define(form, "elements", { get() { return elements; }, configurable: true });
    for (const el of form.querySelectorAll("input,button,select,textarea")) {
      const n = el.getAttribute && el.getAttribute("name");
      if (n && !(n in form)) define(form, n, { get() { return elements.namedItem(n); }, enumerable: true, configurable: true });
      if (!("form" in el) || el.form === undefined) define(el, "form", { get() { return form; }, configurable: true });
    }
    for (const [k, fn] of Object.entries(formActions)) define(form, k, { value: fn, writable: true, configurable: true });
  }
  const formProto = Object.getPrototypeOf(document.createElement("form"));
  for (const [k, fn] of Object.entries(formActions)) define(formProto, k, { value: fn, writable: true, configurable: true });
  for (const el of document.querySelectorAll("button,input")) {
    const tag = String(el.tagName || "").toLowerCase();
    const type = String(el.getAttribute("type") || (tag === "button" ? "submit" : "text")).toLowerCase();
    const isSubmit = (tag === "button" && ["submit", "reset", "button"].includes(type)) || (tag === "input" && ["submit", "image"].includes(type));
    if (!isSubmit) continue;
    define(el, "click", {
      value: function () {
        let f = this.form || this.closest && this.closest("form");
        if (!f) { let p = this.parentNode; while (p && !f) { if (String(p.tagName || "").toLowerCase() === "form") f = p; p = p.parentNode; } }
        if (f) buildNavigation(f, this);
      },
      writable: true, configurable: true,
    });
  }
}

function makeLocation() {
  return {
    get href() { return S.pageUrl; },
    set href(v) { navTo(v); },
    get protocol() { return S.url.protocol; },
    set protocol(v) { navTo(v + "//" + S.url.host + S.url.pathname + S.url.search + S.url.hash); },
    get host() { return S.url.host; },
    set host(v) { navTo(S.url.protocol + "//" + v + S.url.pathname + S.url.search + S.url.hash); },
    get hostname() { return S.url.hostname; },
    set hostname(v) { navTo(S.url.protocol + "//" + v + (S.url.port ? ":" + S.url.port : "") + S.url.pathname + S.url.search + S.url.hash); },
    get port() { return S.url.port; },
    set port(v) { navTo(S.url.protocol + "//" + S.url.hostname + (v ? ":" + v : "") + S.url.pathname + S.url.search + S.url.hash); },
    get pathname() { return S.url.pathname; },
    set pathname(v) { navTo(S.url.protocol + "//" + S.url.host + v + S.url.search + S.url.hash); },
    get search() { return S.url.search; },
    set search(v) { navTo(S.url.protocol + "//" + S.url.host + S.url.pathname + (v || "") + S.url.hash); },
    get hash() { return S.url.hash; },
    set hash(v) { navTo(S.url.protocol + "//" + S.url.host + S.url.pathname + S.url.search + (v || "")); },
    get origin() { return S.url.origin; },
    assign(v) { navTo(v); },
    replace(v) { navTo(v); },
    reload() {},
    toString() { return S.pageUrl; },
  };
}

function installGlobals(document, lw) {
  const g = globalThis;
  const set = (k, v) => { try { Object.defineProperty(g, k, { value: v, writable: true, configurable: true }); } catch { try { g[k] = v; } catch {} } };
  const setOn = (o, k, v) => { try { Object.defineProperty(o, k, { value: v, writable: true, configurable: true }); } catch { try { o[k] = v; } catch {} } };
  // window.location = "..." must navigate: wrap the window so location assignments hit navTo.
  let windowProxy;
  try {
    windowProxy = new Proxy(lw, {
      get(target, prop) {
        if (prop === "location") return locationObj;
        if (prop === "window" || prop === "self" || prop === "top" || prop === "parent" || prop === "frames") return windowProxy;
        const value = target[prop];
        return typeof value === "function" ? value.bind(target) : value;
      },
      set(target, prop, value) {
        if (prop === "location") { navTo(value); return true; }
        try { target[prop] = value; } catch {}
        return true;
      },
      has(target, prop) { return prop in target; },
    });
  } catch { windowProxy = lw; }
  set("window", windowProxy);
  set("self", windowProxy);
  set("top", windowProxy);
  set("parent", windowProxy);
  set("frames", windowProxy);
  try { Object.defineProperty(lw, "location", { get() { return locationObj; }, set(v) { navTo(v); }, configurable: true }); } catch {}
  try { Object.defineProperty(lw, "document", { get() { return document; }, configurable: true }); } catch {}
  set("URL", URLShim);
  set("URLSearchParams", URLSearchParamsShim);
  set("location", locationObj);
  set("document", document);
  const nav = {
    userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Safari/605.1.15",
    language: "en-US", languages: ["en-US", "en"], platform: "MacIntel", vendor: "Apple Computer, Inc.",
    webdriver: false, cookieEnabled: true, onLine: true, hardwareConcurrency: 8, maxTouchPoints: 0,
  };
  set("navigator", nav);
  set("setTimeout", (fn, ms, ...args) => schedule(fn, ms, args, false));
  set("setInterval", (fn, ms, ...args) => schedule(fn, ms, args, true));
  set("clearTimeout", clearTimer);
  set("clearInterval", clearTimer);
  set("requestAnimationFrame", (fn) => schedule(() => fn(S.now), 16, [], false));
  set("cancelAnimationFrame", clearTimer);
  set("queueMicrotask", (fn) => { Promise.resolve().then(fn); });
  set("performance", { now: () => S.now, timeOrigin: 0 });
  const RealDate = Date;
  try {
    const FakeDate = class extends RealDate {
      constructor(...a) { if (a.length === 0) super(S.now); else super(...a); }
      static now() { return S.now; }
    };
    set("Date", FakeDate);
  } catch {}
  for (const k of ["Event", "CustomEvent", "EventTarget", "Node", "Element", "HTMLElement", "HTMLFormElement", "HTMLInputElement", "Document", "DOMParser"]) {
    if (lw[k] !== undefined) set(k, lw[k]);
  }
  const responseStub = (body) => ({
    ok: true, status: 200, statusText: "OK", url: S.pageUrl, headers: { get: () => null, has: () => false },
    text: async () => body ?? "", json: async () => { try { return JSON.parse(body ?? "{}"); } catch { return {}; } },
    arrayBuffer: async () => new ArrayBuffer(0), clone() { return responseStub(body); },
  });
  // The sandbox has no network; a page fetch rejects rather than pretending to reach the web.
  set("fetch", async () => { throw new Error("network disabled in sandbox"); });
  class XHRStub {
    constructor() { this.readyState = 0; this.status = 0; this.responseText = ""; this.response = ""; this._headers = {}; this._listeners = {}; }
    open(method, url) { this._method = method; this._url = url; this.readyState = 1; }
    setRequestHeader(k, v) { this._headers[k] = v; }
    addEventListener(type, fn) { (this._listeners[type] = this._listeners[type] || []).push(fn); }
    removeEventListener() {}
    getAllResponseHeaders() { return ""; }
    getResponseHeader() { return null; }
    send() {
      this.readyState = 4; this.status = 200; this.responseText = ""; this.response = "";
      if (this.onreadystatechange) this.onreadystatechange();
      for (const fn of this._listeners.readystatechange || []) fn.call(this);
      if (this.onload) this.onload();
      for (const fn of this._listeners.load || []) fn.call(this);
      for (const fn of this._listeners.loadend || []) fn.call(this);
      if (this.onloadend) this.onloadend();
    }
    abort() {}
  }
  set("XMLHttpRequest", XHRStub);
  if (!g.TextEncoder) {
    set("TextEncoder", class {
      encode(s) {
        s = String(s); const out = [];
        for (let i = 0; i < s.length; i++) {
          let c = s.charCodeAt(i);
          if (c < 0x80) out.push(c);
          else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63));
          else out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
        }
        return new Uint8Array(out);
      }
    });
  }
  if (!g.TextDecoder) {
    set("TextDecoder", class {
      decode(buf) {
        if (!buf) return "";
        const b = buf instanceof Uint8Array ? buf : new Uint8Array(buf);
        let s = "";
        for (let i = 0; i < b.length;) {
          const c = b[i++];
          if (c < 0x80) s += String.fromCharCode(c);
          else if (c < 0xe0) s += String.fromCharCode(((c & 31) << 6) | (b[i++] & 63));
          else s += String.fromCharCode(((c & 15) << 12) | ((b[i++] & 63) << 6) | (b[i++] & 63));
        }
        return s;
      }
    });
  }
  // Minimal console: page scripts often log; keep it quiet.
  const noop = () => {};
  set("console", { log: noop, warn: noop, error: noop, info: noop, debug: noop, trace: noop });
  void setOn;
}

function executeScripts(document) {
  dbg("executeScripts");
  const scripts = document.getElementsByTagName("script");
  for (const script of scripts) {
    if (script.getAttribute && script.getAttribute("src")) continue;
    const type = String((script.getAttribute && script.getAttribute("type")) || "").trim().toLowerCase();
    if (type && !["text/javascript", "application/javascript", "application/ecmascript", "text/ecmascript", "module", "application/x-javascript"].includes(type)) continue;
    const code = script.textContent || script.text || "";
    if (!code.trim()) continue;
    try { (0, eval)(code); } catch (e) { /* page script error: keep going like the original harness */ }
  }
}

globalThis.__sharpStart = function (url, html) {
  S = newState();
  S.pageUrl = resolveUrl(url, "about:blank");
  S.url = new URLShim(S.pageUrl);
  installBaseGlobals();
  let parsed;
  dbg("parseHTML");
  try { parsed = parseHTML(String(html)); } catch (e) { parsed = parseHTML("<html><body></body></html>"); }
  dbg("parsed");
  const document = parsed.document, lw = parsed.window || parsed;
  S.document = document; S.windowObj = lw;
  locationObj = makeLocation();
  dbg("setupPage"); setupPage(document, lw); dbg("installGlobals"); installGlobals(document, lw); dbg("scripts"); executeScripts(document); dbg("scriptsDone");
  dbg("events"); S.readyState = "interactive";
  try { document.dispatchEvent(new lw.Event("DOMContentLoaded", { bubbles: true })); } catch (e) {}
  try { lw.dispatchEvent(new lw.Event("DOMContentLoaded", { bubbles: true })); } catch (e) {}
  S.readyState = "complete";
  try { lw.dispatchEvent(new lw.Event("load", { bubbles: false })); } catch (e) {}
  try { document.dispatchEvent(new lw.Event("load", { bubbles: false })); } catch (e) {}
  dbg("doneStart"); S.started = true;
};
globalThis.__sharpDone = () => !!(S && S.nav);
globalThis.__sharpResult = () => (S && S.nav) || {};
globalThis.__sharpNextDue = () => {
  if (!S || S.timers.size === 0) return -1;
  let min = Infinity;
  for (const t of S.timers.values()) if (t.due < min) min = t.due;
  return min;
};
globalThis.__sharpRunTimers = (now) => {
  if (!S) return 0;
  S.now = now;
  const due = [...S.timers.values()].filter(t => t.due <= now).sort((a, b) => a.due - b.due || a.id - b.id);
  let ran = 0;
  for (const t of due) {
    if (t.interval > 0) { if (!S.timers.has(t.id)) continue; t.due = now + t.interval; }
    else S.timers.delete(t.id);
    try { t.fn(...t.args); } catch (e) {}
    ran++;
    if (S.nav) break;
  }
  return ran;
};
globalThis.__sharpWaitMs = WAIT_MS;
