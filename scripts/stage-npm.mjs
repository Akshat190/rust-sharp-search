// Copies release binaries into the npm platform packages, then optionally publishes them.
// Usage: node scripts/stage-npm.mjs <artifacts-dir> [--publish]
// Expects artifacts named sharp-search-<target>[.exe] in <artifacts-dir>.
import { copyFileSync, existsSync, statSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const artifacts = process.argv[2];
const publish = process.argv.includes("--publish");
if (!artifacts) {
  console.error("usage: node scripts/stage-npm.mjs <artifacts-dir> [--publish]");
  process.exit(2);
}
const map = {
  "win32-x64": ["sharp-search-x86_64-pc-windows-msvc.exe", "sharp-search.exe"],
  "linux-x64": ["sharp-search-x86_64-unknown-linux-gnu", "sharp-search"],
  "linux-arm64": ["sharp-search-aarch64-unknown-linux-gnu", "sharp-search"],
  "darwin-x64": ["sharp-search-x86_64-apple-darwin", "sharp-search"],
  "darwin-arm64": ["sharp-search-aarch64-apple-darwin", "sharp-search"],
};
const packages = [];
for (const [key, [source, target]] of Object.entries(map)) {
  const from = join(artifacts, source);
  if (!existsSync(from)) {
    console.warn("missing artifact for " + key + ": " + from);
    continue;
  }
  const to = join(root, "npm", "sharp-search-" + key, "bin", target);
  copyFileSync(from, to);
  console.log("staged " + key + " (" + statSync(to).size + " bytes)");
  packages.push(join(root, "npm", "sharp-search-" + key));
}
packages.push(join(root, "npm", "sharp-search"));
if (publish) {
  for (const dir of packages) {
    execFileSync("npm", ["publish", "--access", "public"], { cwd: dir, stdio: "inherit", shell: process.platform === "win32" });
  }
} else {
  console.log("staged packages (run with --publish and an npm token to publish):\n" + packages.join("\n"));
}
