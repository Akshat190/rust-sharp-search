// Entry point for the embedded challenge sandbox bundle. The harness sets the
// globalThis.__sharp* functions that src/fetch/challenge.rs drives. The bundle output
// (assets/challenge.bundle.js) is committed so building the Rust binary needs no Node.js.
import "./harness.js";
