#!/usr/bin/env node
// Launches the prebuilt sharp-search binary for this platform. The binaries are published as
// optionalDependencies (@sharp-search/<os>-<arch>), the same pattern esbuild uses.
"use strict";
const { spawn } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const platform = process.platform;
const arch = process.arch;
const key = `${platform}-${arch}`;
const packages = {
  "win32-x64": "@sharp-search/win32-x64",
  "linux-x64": "@sharp-search/linux-x64",
  "linux-arm64": "@sharp-search/linux-arm64",
  "darwin-x64": "@sharp-search/darwin-x64",
  "darwin-arm64": "@sharp-search/darwin-arm64",
};

function findBinary() {
  if (process.env.SHARP_SEARCH_BIN) return process.env.SHARP_SEARCH_BIN;
  const pkg = packages[key];
  if (!pkg) return null;
  try {
    const dir = path.dirname(require.resolve(pkg + "/package.json"));
    const exe = path.join(dir, "bin", platform === "win32" ? "sharp-search.exe" : "sharp-search");
    return fs.existsSync(exe) ? exe : null;
  } catch {
    return null;
  }
}

const binary = findBinary();
if (!binary || !fs.existsSync(binary)) {
  console.error(
    `sharp-search: no prebuilt binary for ${platform}/${arch}.\n` +
    "Install it with 'cargo install --git https://github.com/akshatchoksi8/sharp-search-rs' or download a release binary."
  );
  process.exit(1);
}

const child = spawn(binary, process.argv.slice(2), { stdio: "inherit", windowsHide: true });
child.on("error", (error) => {
  console.error("sharp-search: could not start " + binary + ": " + error.message);
  process.exit(1);
});
child.on("exit", (code, signal) => {
  if (signal) process.kill(process.pid, signal);
  else process.exit(code === null ? 1 : code);
});
