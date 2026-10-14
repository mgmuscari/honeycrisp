// The wasm core matches the native core: the same driver (parity_report in
// web/src/parity.rs) run natively and as wasm under node must print the
// same report. Builds a nodejs-target copy of the wasm, runs the native
// test (web/tests/parity.rs) for its report, compares.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { homedir } from "node:os";
import { join } from "node:path";

const root = new URL("..", import.meta.url).pathname;
const run = (cmd, args) => execFileSync(cmd, args, { cwd: root, stdio: ["ignore", "inherit", "inherit"] });
// Cargo's target directory: CARGO_TARGET_DIR if set (parity.rs agrees).
const target = process.env.CARGO_TARGET_DIR ?? join(root, "target");
const pkg = join(target, "parity-pkg");

run("cargo", ["build", "-p", "honeycrisp-web", "--release", "--target", "wasm32-unknown-unknown"]);
const bindgen = process.env.WASM_BINDGEN ?? (() => {
  try { execFileSync("wasm-bindgen", ["--version"]); return "wasm-bindgen"; } catch { return join(homedir(), ".cargo/bin/wasm-bindgen"); }
})();
run(bindgen, ["--target", "nodejs", "--out-dir", pkg, join(target, "wasm32-unknown-unknown/release/honeycrisp_web.wasm")]);
run("cargo", ["test", "--release", "-p", "honeycrisp-web", "--test", "parity", "--", "--quiet"]);
const native = readFileSync(join(target, "parity-report.txt"), "utf8");

const { parity_report } = createRequire(import.meta.url)(join(pkg, "honeycrisp_web.js"));
const wasm = parity_report();

console.log(`native\n${native}wasm\n${wasm}`);
if (wasm !== native) { console.error("PARITY FAILED: the cores disagree"); process.exit(1); }
console.log("parity ok");
