// Packing a disk for the library (disk library D3): scripts/library-manifest.mjs
// plans the new library.json; scripts/pack-disk.sh builds, checks and
// hashes a disk and writes it and the new list into a staging folder. The
// website session uploads and serves them (Maddy: Cloudflare is its job).
// Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFile, execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { planManifest, diskEntry } from "../../scripts/library-manifest.mjs";
import { parseManifest } from "../www/library.js";
const SHA_A = "a".repeat(64), SHA_B = "b".repeat(64);
const NOW = new Date("2026-10-19T09:00:00Z");
const deck = (over = {}) => ({ id: "deck", version: "0.1.0", file: "disks/deck-0.1.0.po", bytes: 143360, sha256: SHA_A, ...over });
const current = (disks, extra = {}) => JSON.stringify({ format: 1, updated: "2026-10-01T00:00:00Z", disks, ...extra });

test("the first pack makes a format 1 list with the one disk", () => {
  const p = planManifest(null, deck({ name: "deck UI library", kind: "library", description: "Windows.", needs: "honeycrisp >= 0.2.7" }), NOW);
  assert.equal(p.action, "add");
  const m = JSON.parse(p.text);
  assert.equal(m.format, 1);
  assert.equal(m.updated, "2026-10-19T09:00:00.000Z");
  assert.deepEqual(m.disks, [{ id: "deck", name: "deck UI library", kind: "library", version: "0.1.0", description: "Windows.", file: "disks/deck-0.1.0.po", bytes: 143360, sha256: SHA_A, needs: "honeycrisp >= 0.2.7" }]);
  assert.doesNotThrow(() => parseManifest(p.text, "https://x.test/library.json"), "the page reads what the script writes");
});

test("a new version replaces the old entry, keeping what wasn't given, and other disks and unknown fields", () => {
  const old = { id: "deck", name: "deck UI library", kind: "library", version: "0.1.0", description: "Windows.", file: "disks/deck-0.1.0.po", bytes: 143360, sha256: SHA_A, needs: "honeycrisp >= 0.2.7", icon: "deck.png" };
  const other = { id: "demo", name: "Demo", kind: "app", version: "1.0.0", file: "disks/demo-1.0.0.po", bytes: 143360, sha256: SHA_B, later: true };
  const p = planManifest(current([old, other], { mirror: "x" }), deck({ version: "0.2.0", file: "disks/deck-0.2.0.po", sha256: SHA_B }), NOW);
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
  assert.throws(() => planManifest(current([{ ...deck({ version: "0.3.0", file: "disks/deck-0.3.0.po" }), name: "d", kind: "library" }]), deck(), NOW), /lists deck 0\.3\.0, newer than 0\.1\.0/);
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
  assert.deepEqual(diskEntry({ id: "deck", version: "0.1.0", bytes: 5, sha256: SHA_A }), { id: "deck", version: "0.1.0", file: "disks/deck-0.1.0.po", bytes: 5, sha256: SHA_A });
});


// ---- pack-disk.sh ---------------------------------------------------------------

const root = new URL("../..", import.meta.url).pathname;
const tool = process.env.HONEYCRISP_DISK ?? join(process.env.CARGO_TARGET_DIR ?? join(root, "target"), "release/honeycrisp-disk");
const noTool = !existsSync(tool) && `no ${tool}: cargo build --release --bin honeycrisp-disk`;
const shaOf = (path) => execFileSync("shasum", ["-a", "256", path], { encoding: "utf8" }).split(" ")[0];
const status = () => execFileSync("git", ["status", "--porcelain"], { cwd: root, encoding: "utf8" });

/** Two versions' folders and an empty staging folder, outside the repo. */
function stage() {
  const work = mkdtempSync(join(tmpdir(), "pack-test-"));
  for (const [f, text] of [["v1", "print('one')\n"], ["v2", "print('two')\n"]]) { mkdirSync(join(work, f)); writeFileSync(join(work, f, "hello_lib.py"), text); }
  return work;
}
const pack = (args) => spawnSync("bash", [join(root, "scripts/pack-disk.sh"), ...args], { cwd: root, encoding: "utf8", env: { ...process.env, HONEYCRISP_DISK: tool } });

test("pack writes the checked image and the new list into the staging folder, and nothing else", { skip: noTool }, () => {
  const work = stage(), out = join(work, "staging");
  const before = status();
  const r = pack(["--out", out, "--name", "deck UI library", "--description", "Windows.", "--needs", "honeycrisp >= 0.2.7", join(work, "v1"), "deck", "0.1.0"]);
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.match(r.stdout, /checked: .*ok/);
  assert.deepEqual(readdirSync(out).sort(), ["disks", "library.json"]);
  assert.deepEqual(readdirSync(join(out, "disks")), ["deck-0.1.0.po"], "images under disks/");
  const sha = shaOf(join(out, "disks/deck-0.1.0.po"));
  assert.match(r.stdout, new RegExp(`sha256 ${sha}`));
  const m = parseManifest(readFileSync(join(out, "library.json"), "utf8"), "https://x.test/library/library.json");
  assert.deepEqual([m.disks[0].name, m.disks[0].file, m.disks[0].sha256, m.disks[0].needs], ["deck UI library", "disks/deck-0.1.0.po", sha, "honeycrisp >= 0.2.7"]);
  assert.match(r.stdout, /upload disks\/deck-0\.1\.0\.po first, then library\.json/);
  assert.equal(status(), before, "the repo is as it was");
});

test("a second pack into the same staging folder adds to its list; --from a file or URL plans against the served one", { skip: noTool }, async () => {
  const work = stage(), out = join(work, "staging");
  assert.equal(pack(["--out", out, join(work, "v1"), "deck", "0.1.0"]).status, 0);
  const r = pack(["--out", out, "--kind", "data", join(work, "v2"), "notes", "1.0.0"]);
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(parseManifest(readFileSync(join(out, "library.json"), "utf8"), "https://x.test/l.json").disks.map((d) => d.id), ["deck", "notes"]);
  // --from a URL: what the website serves now.
  const served = readFileSync(join(out, "library.json"));
  const server = createServer((_, res) => res.end(served));
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  try {
    const out2 = join(work, "staging2");
    // Not spawnSync: the server in this process must answer while it runs.
    const u = await new Promise((resolve) => execFile("bash", [join(root, "scripts/pack-disk.sh"), "--out", out2, "--from", `http://127.0.0.1:${server.address().port}/library/library.json`, join(work, "v2"), "deck", "0.2.0"],
      { cwd: root, env: { ...process.env, HONEYCRISP_DISK: tool } }, (err, stdout, stderr) => resolve({ status: err ? err.code : 0, stdout, stderr })));
    assert.equal(u.status, 0, u.stderr);
    const m = parseManifest(readFileSync(join(out2, "library.json"), "utf8"), "https://x.test/l.json");
    assert.deepEqual(m.disks.map((d) => `${d.id} ${d.version}`), ["deck 0.2.0", "notes 1.0.0"]);
    assert.deepEqual(readdirSync(out2).sort(), ["disks", "library.json"]);
  } finally {
    server.close();
  }
});

test("a published version with other bytes, or an older version, is refused, and the staging folder is untouched", { skip: noTool }, () => {
  const work = stage(), out = join(work, "staging");
  assert.equal(pack(["--out", out, join(work, "v1"), "deck", "0.2.0"]).status, 0);
  const list = readFileSync(join(out, "library.json"), "utf8"), img = shaOf(join(out, "disks/deck-0.2.0.po"));
  const other = pack(["--out", out, join(work, "v2"), "deck", "0.2.0"]);
  assert.notEqual(other.status, 0);
  assert.match(other.stderr, /immutable/);
  const older = pack(["--out", out, join(work, "v2"), "deck", "0.1.0"]);
  assert.notEqual(older.status, 0);
  assert.match(older.stderr, /newer than 0\.1\.0/);
  assert.equal(readFileSync(join(out, "library.json"), "utf8"), list);
  assert.equal(shaOf(join(out, "disks/deck-0.2.0.po")), img);
  assert.deepEqual(readdirSync(out).sort(), ["disks", "library.json"]);
  assert.deepEqual(readdirSync(join(out, "disks")), ["deck-0.2.0.po"]);
});

test("the default staging folder is dist/library/ (ignored by git)", { skip: noTool }, () => {
  const before = status();
  const r = pack(["--print-out"]);
  assert.equal(r.status, 0, r.stderr);
  assert.equal(r.stdout.trim(), join(root, "dist/library"));
  assert.equal(status(), before);
});

test("pack has no upload and reads no credentials", () => {
  const text = readFileSync(join(root, "scripts/pack-disk.sh"), "utf8");
  assert.doesNotMatch(text, /wrangler|\.tokens"|HOME\/\.tokens|CLOUDFLARE_API_TOKEN|r2 object/);
  assert.ok(!existsSync(join(root, "scripts/publish-disk.sh")), "renamed");
});
