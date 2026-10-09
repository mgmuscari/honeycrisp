// The wasm core matches the native core: Palimpsest, 600 frames, clock at 0,
// the same framebuffer hashes (every 60 frames) and audio both ways. Builds a nodejs-target copy of the
// wasm, runs the native test (tests/web_parity.rs) for its hash, compares.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { homedir } from "node:os";
import { join } from "node:path";

const root = new URL("..", import.meta.url).pathname;
const run = (cmd, args) => execFileSync(cmd, args, { cwd: root, stdio: ["ignore", "inherit", "inherit"] });
const pkg = join(root, "target/parity-pkg");

run("cargo", ["build", "-p", "honeycrisp-web", "--release", "--target", "wasm32-unknown-unknown"]);
const bindgen = process.env.WASM_BINDGEN ?? (() => {
  try { execFileSync("wasm-bindgen", ["--version"]); return "wasm-bindgen"; } catch { return join(homedir(), ".cargo/bin/wasm-bindgen"); }
})();
run(bindgen, ["--target", "nodejs", "--out-dir", pkg, join(root, "target/wasm32-unknown-unknown/release/honeycrisp_web.wasm")]);
run("cargo", ["test", "--release", "--test", "web_parity", "--", "--quiet"]);
const native = readFileSync(join(root, "target/parity-hash.txt"), "utf8").trim();

const { Emulator } = createRequire(import.meta.url)(join(pkg, "honeycrisp_web.js"));
const hex = (h) => (h >>> 0).toString(16).padStart(8, "0");
const emu = new Emulator(undefined, 1152, 0);
const frames = [];
let audio = 0x811c9dc5;
for (let i = 1; i <= 600; i++) {
  emu.run(1);
  for (const b of new Uint8Array(emu.samples().buffer)) audio = Math.imul(audio ^ b, 0x01000193);
  if (i % 60 === 0) frames.push(hex(emu.fb_hash()));
}
const wasm = `${frames.join(" ")} audio ${hex(audio)}`;

console.log(`native ${native}\nwasm   ${wasm}`);
if (wasm !== native) { console.error("PARITY FAILED: the cores disagree"); process.exit(1); }
console.log("parity ok");
