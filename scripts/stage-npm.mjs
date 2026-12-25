// Copies release binaries into the npm platform packages, then optionally publishes them.
// Usage: node scripts/stage-npm.mjs <artifacts-dir> [--publish]
// Expects artifacts named sharpsight-<target>[.exe] in <artifacts-dir>.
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
  "win32-x64": ["sharpsight-x86_64-pc-windows-msvc.exe", "sharpsight.exe"],
  "linux-x64": ["sharpsight-x86_64-unknown-linux-gnu", "sharpsight"],
  "linux-arm64": ["sharpsight-aarch64-unknown-linux-gnu", "sharpsight"],
  "darwin-x64": ["sharpsight-x86_64-apple-darwin", "sharpsight"],
  "darwin-arm64": ["sharpsight-aarch64-apple-darwin", "sharpsight"],
};
const packages = [];
for (const [key, [source, target]] of Object.entries(map)) {
  const from = join(artifacts, source);
  if (!existsSync(from)) {
    console.warn("missing artifact for " + key + ": " + from);
    continue;
  }
  const to = join(root, "npm", "sharpsight-" + key, "bin", target);
  copyFileSync(from, to);
  console.log("staged " + key + " (" + statSync(to).size + " bytes)");
  packages.push(join(root, "npm", "sharpsight-" + key));
}
packages.push(join(root, "npm", "sharpsight"));
if (publish) {
  for (const dir of packages) {
    execFileSync("npm", ["publish", "--access", "public"], { cwd: dir, stdio: "inherit", shell: process.platform === "win32" });
  }
} else {
  console.log("staged packages (run with --publish and an npm token to publish):\n" + packages.join("\n"));
}
