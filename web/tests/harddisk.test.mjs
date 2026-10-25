// Hard disks (web/www/harddisk.js): IDs, names and the notes, before the
// core is asked. Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import * as hd from "../www/harddisk.js";

test("an attach takes the lowest free ID and a removal leaves a gap (#4)", () => {
  assert.equal(hd.freeId({}), 0);
  assert.equal(hd.freeId({ hd0: {}, hd2: {} }), 1);
  assert.equal(hd.freeId({ hd0: {}, hd1: {}, hd2: {}, hd3: {}, hd4: {}, hd5: {}, hd6: {} }), null);
  assert.deepEqual(hd.attached({ hd2: {}, hd0: {}, disk0: {} }), [0, 2]);
  assert.equal(hd.slotFor(5), "hd5");
});

test("a hard disk is told from a floppy by name, then by size", () => {
  assert.ok(hd.looksLikeHd("work.hda", 10) && hd.looksLikeHd("x.HDV", 10) && hd.looksLikeHd("disk.img", 10));
  assert.ok(!hd.looksLikeHd("system.po", 819_200), "an 800K .po is a floppy");
  assert.ok(hd.looksLikeHd("big.po", 33_554_432), "a 32 MB .po is a hard disk");
  assert.ok(!hd.looksLikeHd("tools.2mg", 819_264));
  assert.ok(!hd.looksLikeHd("rom01.bin", 131_072));
});

test("partitions are named from one name, within 15 characters", () => {
  assert.deepEqual(hd.partitionNames("WORK", 1), ["WORK"]);
  assert.deepEqual(hd.partitionNames("WORK", 2), ["WORK1", "WORK2"]);
  assert.deepEqual(hd.partitionNames("FIFTEEN.CHARS.A", 2), ["FIFTEEN.CHARS.1", "FIFTEEN.CHARS.2"]);
  assert.equal(hd.namesProblem("WORK", 5), "");
  assert.match(hd.namesProblem("1WORK", 2), /letter/i);
  assert.equal(hd.fileName("WORK"), "WORK.hda");
});

test("a big disk is announced, and a failure to keep it is said, with its size", () => {
  assert.equal(hd.storingNote("a.hdv", 32 * 1_048_576), null);
  assert.match(hd.storingNote("b.hda", 160 * 1_048_576), /160\.0 MB/);
  const n = hd.failedNote("b.hda", 80 * 1_048_576, new Error("QuotaExceededError"));
  assert.match(n, /80\.0 MB/);
  assert.match(n, /QuotaExceededError/);
});

test("a raw disk is said to be one", () => {
  assert.equal(hd.words("raw"), "raw disk (no partition map)");
  assert.equal(hd.words("hdv"), "ProDOS volume");
});

test("#54.1: a disk changed while running waits for the restart, and says so", () => {
  const a = { name: "a.hda" }, b = { name: "b.hda" }, c = { name: "c.hdv" };
  const files = { hd0: b, hd1: null, hd2: c, hd3: a };
  const live = { 0: a, 1: c, 3: a };
  assert.deepEqual(hd.changes(files, live), [
    { id: 0, now: a, next: b }, { id: 1, now: c, next: null }, { id: 2, now: null, next: c }]);
  assert.deepEqual(hd.changes(files, null), [], "powered off: nothing waits");
  assert.equal(hd.changeWords({ id: 0, now: a, next: b }), "ID 0: b.hda replaces a.hda at the next restart");
  assert.equal(hd.changeWords({ id: 1, now: c, next: null }), "ID 1: c.hdv comes off at the next restart");
  assert.equal(hd.changeWords({ id: 2, now: null, next: c }), "ID 2: c.hdv goes on at the next restart");
});

test("the drives' sound is 50% unless set (Preferences > Drive Sound)", async () => {
  const store = await import("../www/store.js");
  assert.equal(store.DEFAULTS.driveVolume, 50);
});

test("the drives' place follows the core's default unless chosen (Preferences > Drive Sound)", async () => {
  const store = await import("../www/store.js");
  assert.equal(store.DEFAULTS.drivePlace, null);
});
