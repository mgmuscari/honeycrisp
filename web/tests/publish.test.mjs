// The publish path (disk library D3): scripts/library-manifest.mjs plans
// the new library.json; scripts/publish-disk.sh --dry-run builds, checks,
// hashes and prints the planned uploads without credentials.
// Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { randomUUID } from "node:crypto";
import { join } from "node:path";
import { planManifest, diskEntry } from "../../scripts/library-manifest.mjs";
import { parseManifest } from "../www/library.js";

const SHA_A = "a".repeat(64), SHA_B = "b".repeat(64);
const NOW = new Date("2026-10-19T09:00:00Z");
const deck = (over = {}) => ({ id: "deck", version: "0.1.0", file: "deck-0.1.0.po", bytes: 143360, sha256: SHA_A, ...over });
const current = (disks, extra = {}) => JSON.stringify({ format: 1, updated: "2026-10-01T00:00:00Z", disks, ...extra });

test("the first publish makes a format 1 list with the one disk", () => {
  const p = planManifest(null, deck({ name: "deck UI library", kind: "library", description: "Windows.", needs: "honeycrisp >= 0.2.7" }), NOW);
  assert.equal(p.action, "add");
  const m = JSON.parse(p.text);
  assert.equal(m.format, 1);
  assert.equal(m.updated, "2026-10-19T09:00:00.000Z");
  assert.deepEqual(m.disks, [{ id: "deck", name: "deck UI library", kind: "library", version: "0.1.0", description: "Windows.", file: "deck-0.1.0.po", bytes: 143360, sha256: SHA_A, needs: "honeycrisp >= 0.2.7" }]);
  assert.doesNotThrow(() => parseManifest(p.text, "https://x.test/library.json"), "the page reads what the script writes");
});

test("a new version replaces the old entry, keeping what wasn't given, and other disks and unknown fields", () => {
  const old = { id: "deck", name: "deck UI library", kind: "library", version: "0.1.0", description: "Windows.", file: "deck-0.1.0.po", bytes: 143360, sha256: SHA_A, needs: "honeycrisp >= 0.2.7", icon: "deck.png" };
  const other = { id: "demo", name: "Demo", kind: "app", version: "1.0.0", file: "demo-1.0.0.po", bytes: 143360, sha256: SHA_B, later: true };
  const p = planManifest(current([old, other], { mirror: "x" }), deck({ version: "0.2.0", file: "deck-0.2.0.po", sha256: SHA_B }), NOW);
  assert.equal(p.action, "replace");
  assert.equal(p.previous.version, "0.1.0");
  const m = JSON.parse(p.text);
  assert.equal(m.mirror, "x", "a field this script doesn't know is kept");
  assert.deepEqual(m.disks.map((d) => d.id), ["deck", "demo"], "in place");
  assert.equal(m.disks[0].version, "0.2.0");
  assert.equal(m.disks[0].name, "deck UI library");
  assert.equal(m.disks[0].needs, "honeycrisp >= 0.2.7");
  assert.equal(m.disks[1].later, true);
});

test("versions are immutable: the same version with other bytes is refused", () => {
  assert.throws(() => planManifest(current([{ ...deck(), name: "d", kind: "library" }]), deck({ sha256: SHA_B }), NOW), /deck 0\.1\.0 is already published.*immutable/);
});

test("the same version with the same bytes changes nothing", () => {
  const text = current([{ ...deck(), name: "d", kind: "library" }]);
  const p = planManifest(text, deck(), NOW);
  assert.equal(p.action, "same");
  assert.equal(p.text, text);
});

test("going back to an older version is refused", () => {
  assert.throws(() => planManifest(current([{ ...deck({ version: "0.3.0", file: "deck-0.3.0.po" }), name: "d", kind: "library" }]), deck(), NOW), /lists deck 0\.3\.0, newer than 0\.1\.0/);
});

test("a current list the page can't read is refused, not overwritten", () => {
  assert.throws(() => planManifest("<html>", deck(), NOW), /current library\.json/);
  assert.throws(() => planManifest(current([], { format: 2 }), deck(), NOW), /current library\.json.*format 2/);
});

test("the entry itself is checked as the page would check it", () => {
  assert.throws(() => planManifest(null, deck({ id: "Bad Id" }), NOW), /id/);
  assert.throws(() => planManifest(null, deck({ version: "one" }), NOW), /version/);
  assert.throws(() => planManifest(null, deck({ kind: "game" }), NOW), /kind/);
});

test("diskEntry names the file for the id and version", () => {
  assert.deepEqual(diskEntry({ id: "deck", version: "0.1.0", bytes: 5, sha256: SHA_A }), { id: "deck", version: "0.1.0", file: "deck-0.1.0.po", bytes: 5, sha256: SHA_A });
});

// ---- publish-disk.sh --dry-run ------------------------------------------------

const root = new URL("../..", import.meta.url).pathname;
const tool = process.env.HONEYCRISP_DISK ?? join(process.env.CARGO_TARGET_DIR ?? join(root, "target"), "release/honeycrisp-disk");

test("the dry run builds, checks, hashes and plans the image first, reading no credentials and writing nothing in the repo", { skip: !existsSync(tool) && `no ${tool}: cargo build --release --bin honeycrisp-disk` }, () => {
  const work = mkdtempSync(join(tmpdir(), "publish-test-"));
  const src = join(work, "deck");
  mkdirSync(src);
  writeFileSync(join(src, "hello_lib.py"), "print('hi')\n");
  // A home whose ~/.tokens can't be read: the dry run must not try.
  const home = join(work, "home");
  mkdirSync(home);
  writeFileSync(join(home, ".tokens"), "CLOUDFLARE_R2_TOKEN=sentinel-secret-value\n");
  chmodSync(join(home, ".tokens"), 0o000);
  const before = execFileSync("git", ["status", "--porcelain"], { cwd: root, encoding: "utf8" });
  const r = spawnSync("bash", [join(root, "scripts/publish-disk.sh"), "--dry-run", "--name", "deck UI library", "--description", "Windows.", src, "deck", "0.1.0"],
    { cwd: root, encoding: "utf8", env: { ...process.env, HOME: home, HONEYCRISP_DISK: tool, HONEYCRISP_R2_BUCKET: "", HONEYCRISP_R2_TOKEN_NAME: "CLOUDFLARE_R2_TOKEN" } });
  chmodSync(join(home, ".tokens"), 0o600);
  assert.equal(r.status, 0, r.stdout + r.stderr);
  const out = r.stdout;
  assert.match(out, /dry run/);
  assert.match(out, /checked: .*ok/);
  const sha = out.match(/sha256 ([0-9a-f]{64})/)?.[1];
  assert.ok(sha, out);
  const img = out.match(/built (\S+deck-0\.1\.0\.po)/)?.[1];
  assert.ok(img && !img.startsWith(root), `the image is built outside the repo: ${img}`);
  assert.equal(execFileSync("shasum", ["-a", "256", img], { encoding: "utf8" }).split(" ")[0], sha);
  const put1 = out.indexOf("1. PUT"), put2 = out.indexOf("2. PUT");
  assert.ok(put1 >= 0 && put2 > put1, out);
  assert.match(out.slice(put1, put2), /deck-0\.1\.0\.po.*immutable/);
  assert.match(out.slice(put2), /library\.json.*no-cache/);
  const planned = readFileSync(out.match(/manifest: (\S+library\.json)/)[1], "utf8");
  const m = parseManifest(planned, "https://x.test/library.json");
  assert.equal(m.disks[0].sha256, sha);
  assert.equal(m.disks[0].name, "deck UI library");
  assert.doesNotMatch(out + r.stderr, /sentinel-secret-value/);
  assert.equal(execFileSync("git", ["status", "--porcelain"], { cwd: root, encoding: "utf8" }), before, "the repo is as it was");
});

test("the real run refuses without the bucket, before any upload", () => {
  const r = spawnSync("bash", [join(root, "scripts/publish-disk.sh"), "/nonexistent.po", "deck", "0.1.0"], { cwd: root, encoding: "utf8", env: { ...process.env, HONEYCRISP_R2_BUCKET: "" } });
  assert.notEqual(r.status, 0);
  assert.match(r.stderr, /HONEYCRISP_R2_BUCKET/);
});

// ---- The real run, against a stand-in wrangler ---------------------------------
// The upload's order, the immutability check and where the credential goes,
// with WRANGLER pointing at a script that keeps "R2" in a folder and logs
// each call's argv and whether it was given the token in its environment.

const FAKE = `
import { appendFileSync, copyFileSync, existsSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
const [, , op, what, ...rest] = process.argv.slice(2);
const store = process.env.FAKE_R2, log = process.env.FAKE_LOG;
const file = rest[rest.indexOf("--file") + 1];
appendFileSync(log, JSON.stringify({ argv: process.argv.slice(2), token: process.env.CLOUDFLARE_API_TOKEN ?? null, cwd: process.cwd() }) + "\\n");
const at = join(store, what);
if (op === "get") { if (!existsSync(at)) process.exit(1); copyFileSync(at, file); }
if (op === "put") { mkdirSync(dirname(at), { recursive: true }); copyFileSync(file, at); }
`;

function stage(token = TOKEN) {
  const work = mkdtempSync(join(tmpdir(), "publish-real-"));
  writeFileSync(join(work, "fake-wrangler.mjs"), FAKE);
  mkdirSync(join(work, "home"));
  writeFileSync(join(work, "home/.tokens"), `OTHER=x\nR2_TOKEN=${token}\n`);
  for (const [f, text] of [["v1", "print('one')\n"], ["v2", "print('two')\n"]]) { mkdirSync(join(work, f)); writeFileSync(join(work, f, "hello_lib.py"), text); }
  return work;
}

function realRun(work, { folder = "v1", extra = [], version = "0.1.0" } = {}) {
  writeFileSync(join(work, "log.jsonl"), "");
  const r = spawnSync("bash", [join(root, "scripts/publish-disk.sh"), ...extra, join(work, folder), "deck", version], {
    cwd: root, encoding: "utf8",
    env: { ...process.env, HOME: join(work, "home"), HONEYCRISP_DISK: tool, HONEYCRISP_R2_BUCKET: "lib", HONEYCRISP_R2_PREFIX: "disks/",
      HONEYCRISP_R2_TOKEN_NAME: "R2_TOKEN", WRANGLER: `node ${join(work, "fake-wrangler.mjs")}`, FAKE_R2: join(work, "r2"), FAKE_LOG: join(work, "log.jsonl") },
  });
  const log = readFileSync(join(work, "log.jsonl"), "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l));
  return { ...r, log };
}

// Made now, so it is in no file of the repo (the script would refuse it).
const TOKEN = `tok-${randomUUID()}`;
const shaOf = (path) => execFileSync("shasum", ["-a", "256", path], { encoding: "utf8" }).split(" ")[0];
const noTool = !existsSync(tool) && `no ${tool}`;

test("the real run uploads the image, then the list; the token is in wrangler's environment only", { skip: noTool }, () => {
  const work = stage();
  const before = execFileSync("git", ["status", "--porcelain"], { cwd: root, encoding: "utf8" });
  const refused = realRun(work);
  assert.notEqual(refused.status, 0, "no list and no --first: refused");
  assert.match(refused.stderr, /--first/);
  const r = realRun(work, { extra: ["--first", "--name", "deck UI library"] });
  assert.equal(r.status, 0, r.stdout + r.stderr);
  const ops = r.log.map((c) => `${c.argv[2]} ${c.argv[3]}`);
  assert.deepEqual(ops, ["get lib/disks/library.json", "get lib/disks/deck-0.1.0.po", "put lib/disks/deck-0.1.0.po", "put lib/disks/library.json"]);
  assert.ok(r.log.every((c) => c.token === TOKEN), "each call had the token in its environment");
  assert.ok(r.log.every((c) => !c.argv.join(" ").includes(TOKEN)), "and never on its argv");
  assert.ok(r.log.every((c) => !c.cwd.startsWith(root)), "wrangler runs outside the repo");
  assert.match(r.log[2].argv.join(" "), /--cache-control public, max-age=31536000, immutable/);
  assert.match(r.log[3].argv.join(" "), /--content-type application\/json --cache-control no-cache/);
  const m = parseManifest(readFileSync(join(work, "r2/lib/disks/library.json"), "utf8"), "https://x.test/library.json");
  assert.equal(m.disks[0].name, "deck UI library");
  assert.equal(m.disks[0].sha256, shaOf(join(work, "r2/lib/disks/deck-0.1.0.po")));
  assert.ok(!(r.stdout + r.stderr).includes(TOKEN));
  assert.equal(execFileSync("git", ["status", "--porcelain"], { cwd: root, encoding: "utf8" }), before, "the repo is as it was");

  // The same version again, the same bytes: nothing is put.
  const again = realRun(work);
  assert.equal(again.status, 0, again.stdout + again.stderr);
  assert.deepEqual(again.log.filter((c) => c.argv[2] === "put"), []);
  // The same version with other bytes: refused, nothing put.
  const other = realRun(work, { folder: "v2" });
  assert.notEqual(other.status, 0);
  assert.match(other.stderr, /immutable/);
  assert.deepEqual(other.log.filter((c) => c.argv[2] === "put"), []);
  // A new version: the image, then the list naming it.
  const next = realRun(work, { folder: "v2", version: "0.2.0" });
  assert.equal(next.status, 0, next.stdout + next.stderr);
  assert.deepEqual(next.log.filter((c) => c.argv[2] === "put").map((c) => c.argv[3]), ["lib/disks/deck-0.2.0.po", "lib/disks/library.json"]);
  const m2 = parseManifest(readFileSync(join(work, "r2/lib/disks/library.json"), "utf8"), "https://x.test/library.json");
  assert.equal(m2.disks[0].version, "0.2.0");
  assert.equal(m2.disks[0].name, "deck UI library", "kept from 0.1.0");
});

test("the real run refuses if a credential's value is in a file of the repo", { skip: noTool }, () => {
  // "Threadsnake" is in the repo's files: a token with that value would be.
  const work = stage("Threadsnake");
  const r = realRun(work, { extra: ["--first"] });
  assert.notEqual(r.status, 0);
  assert.match(r.stderr, /credential's value is in a file in the repo/);
  assert.deepEqual(r.log, [], "before any wrangler call");
});
