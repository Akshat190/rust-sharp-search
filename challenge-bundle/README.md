# challenge-bundle

Builds `../assets/challenge.bundle.js`, the linkedom DOM plus the bot-check harness that
`src/fetch/challenge.rs` evaluates inside QuickJS.

```sh
npm install
npm run build
```

- `harness.js` — page setup, inline script execution, form/location/cookie/fetch patches,
  virtual timers, and the `__sharpStart` / `__sharpDone` / `__sharpResult` /
  `__sharpNextDue` / `__sharpRunTimers` API the Rust driver calls.
- `drive-node.mjs` — runs the same bundle under Node on sample bot checks for quick iteration.
- `entry.js` — bundle entry point.

Why not happy-dom? happy-dom imports Node built-ins (`fs`, `http`, `crypto`, `zlib`, ...) that do
not exist in QuickJS; linkedom is small, browser-bundleable, and the harness patches the APIs bot
checks actually use (forms, location, cookies, timers).
