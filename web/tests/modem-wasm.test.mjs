// The web build's TLS, run for real (mailbox #L6 Q5, #13): the built wasm
// (dist/web/pkg, from scripts/build-web.sh) under Node, the page's own
// modem.js carrying the calls through the real relay ($RELAY, or
// target/release/honeycrisp-relay) to a localhost TLS server with a
// throwaway certificate. Threadsnake, typed at the machine's keyboard,
// dials tls://localhost: pinned (Machine > Modem's modem_pin), the server
// hears the guest's words; not pinned, the handshake is refused and the
// server hears nothing in the clear. No external network.
// Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:tls";
import { tmpdir } from "node:os";
import { join } from "node:path";
import * as M from "../www/modem.js";

const root = new URL("../..", import.meta.url).pathname;
const PKG = join(root, "dist/web/pkg/honeycrisp_web.js");
const target = process.env.CARGO_TARGET_DIR ?? join(root, "target");
const RELAY = process.env.RELAY ?? join(target, "release/honeycrisp-relay");
const missing = !existsSync(PKG) ? `no ${PKG}: scripts/build-web.sh` : !existsSync(RELAY) ? `no relay at ${RELAY}: cargo build --release --bin honeycrisp-relay` : false;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

test("a pinned tls:// call from the built wasm, through the relay", { skip: missing }, async () => {
  const work = mkdtempSync(join(tmpdir(), "hc-wasm-tls-"));
  execFileSync("openssl", ["ecparam", "-genkey", "-name", "prime256v1", "-out", join(work, "k.pem")]);
  execFileSync("openssl", ["req", "-new", "-x509", "-key", join(work, "k.pem"), "-out", join(work, "c.pem"), "-days", "1",
    "-subj", "/CN=localhost", "-addext", "subjectAltName=DNS:localhost"]);
  const cert = readFileSync(join(work, "c.pem"), "utf8");
  let heard = "";
  const server = createServer({ key: readFileSync(join(work, "k.pem")), cert }, (c) => { c.on("data", (d) => { heard += d; c.write(d); }); c.on("error", () => {}); });
  server.on("tlsClientError", () => {});
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const port = server.address().port;

  const token = "w".repeat(64);
  writeFileSync(join(work, "token"), token);
  const rport = 20000 + Math.floor(Math.random() * 20000);
  const relay = spawn(RELAY, ["--bind", `127.0.0.1:${rport}`, "--token-file", join(work, "token"), "--private", "127.0.0.1,::1"], { stdio: ["ignore", "ignore", "pipe"] });
  await new Promise((resolve, reject) => {
    let log = "";
    relay.stderr.on("data", (d) => { log += d; if (log.includes("listening")) resolve(); });
    relay.on("exit", (c) => reject(new Error(`relay exited ${c}: ${log}`)));
  });

  try {
    const mod = await import(PKG);
    mod.initSync({ module: readFileSync(PKG.replace(/\.js$/, "_bg.wasm")) });
    const emu = new mod.Emulator(undefined, 1152, Date.now() / 1000);
    const link = new M.ModemLink(() => `ws://127.0.0.1:${rport}`, () => token, { permission: async () => null });
    const frame = async () => { emu.run(1); link.tick(() => emu); await sleep(1); };
    const type = async (s) => {
      for (const ch of s) {
        while (emu.key_waiting()) await frame();
        emu.key(ch === "\n" ? 13 : ch.charCodeAt(0));
        await frame();
      }
    };
    const until = async (what, f, ms = 20_000) => { const t = Date.now(); while (!f()) { assert.ok(Date.now() - t < ms, `never ${what}`); await frame(); } };
    for (let i = 0; i < 240; i++) await frame(); // boot to >>>
    emu.set_modem(true);
    emu.modem_allow("127.0.0.1,::1"); // the local server, as --modem-allow (audit F3: the core checks first)
    await type("import iigs\n");

    // Not pinned: the certificate isn't trusted; nothing in the clear.
    await type(`x = iigs.serial('ATE0\\r', 100, 60); y = iigs.serial('ATDTtls://localhost:${port}\\r', 100, 900); iigs.serial('in-the-clear', 0, 0)\n`);
    await until("the refused call in the log", () => JSON.parse(emu.modem_log()).some((c) => c.result.startsWith("NO CARRIER")));
    const refused = JSON.parse(emu.modem_log()).at(-1);
    assert.match(refused.result, /^NO CARRIER: certificate:/, JSON.stringify(refused));
    for (let i = 0; i < 60; i++) await frame();
    assert.equal(heard, "", "the server heard nothing");

    // Pinned (the page's Machine > Modem): verified, and the server hears.
    emu.modem_pin("localhost", cert);
    await type(`y = iigs.serial('ATDTtls://localhost:${port}\\r', 100, 900); iigs.serial('pinned-hello', 0, 0)\n`);
    await until("the TLS server to hear the guest", () => heard.includes("pinned-hello"));
    const call = JSON.parse(emu.modem_log()).at(-1);
    assert.equal(call.result, "CONNECT");
    assert.equal(call.trust, "pin", "trusted by the pinned certificate, and the log says so");
    assert.match(call.addr ?? "", /^(127\.0\.0\.1|::1|\[::1\]):\d+$/, "the address the relay reached");
    const notes = emu.modem_notes();
    assert.match(notes, /pinned a certificate for localhost/);
    assert.match(notes, /TLS up \(pinned certificate\)/);
    link.closeAll();
    emu.free();
  } finally {
    relay.kill();
    server.close();
  }
});
