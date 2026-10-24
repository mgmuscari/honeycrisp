// The accelerator Preferences (web/www/accel.js): built from the core's
// catalog (catalog().accel, from the built wasm), never a list of the
// page's own. Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import * as A from "../www/accel.js";

const root = new URL("../..", import.meta.url).pathname;
const PKG = join(root, "dist/web/pkg/honeycrisp_web.js");
const missing = existsSync(PKG) ? false : `no ${PKG}: scripts/build-web.sh`;
async function core() {
  const mod = await import(PKG);
  mod.initSync({ module: readFileSync(PKG.replace(/\.js$/, "_bg.wasm")) });
  return mod;
}

test("the controls are exactly the core's catalog", { skip: missing }, async () => {
  const cat = JSON.parse((await core()).catalog()).accel;
  const c = A.controls(cat, A.parse("none", cat));
  assert.deepEqual(c.models, cat.models.map((m) => [m.name, m.label, m.about]));
  for (const m of cat.models) {
    const z = A.parse(m.name, cat);
    const cm = A.controls(cat, z);
    assert.deepEqual(cm.mhz.map(([v]) => v), m.mhz, m.name);
    assert.deepEqual(cm.kb.map(([v]) => v), m.cache_kb, m.name);
    assert.deepEqual(z, { model: m.name, mhz: m.default_mhz, kb: m.default_kb, switches: [], dma: false }, "a bare name is the defaults");
    assert.deepEqual(cm.kit, m.dma_kit, m.name);
    for (const a of m.aliases) assert.equal(A.parse(a, cat).model, m.name, a);
  }
  assert.deepEqual(c.switches.map((s) => [s.name, s.label, s.about, s.on]), cat.switches.map((s) => [s.name, s.label, s.about, s.default]));
});

test("every switch, flipped, is a spec the core takes and names", { skip: missing }, async () => {
  const mod = await core();
  const cat = JSON.parse(mod.catalog()).accel;
  for (const m of cat.models) for (const s of cat.switches) {
    const z = A.parse(m.name, cat);
    A.setSwitch(z, cat, s.name, !s.default);
    if (m.dma_kit) z.dma = true;
    const e = new mod.Emulator(undefined, 1152, 0);
    e.set_accel(A.format(z, cat));
    assert.equal(e.accel_status(), A.label(z, cat), A.format(z, cat));
    e.free();
  }
});

test("main.js keeps no list of its own", () => {
  const src = readFileSync(join(root, "web/www/main.js"), "utf8");
  assert.doesNotMatch(src, /ZIP_(MHZ|KB|SWITCHES)/);
  assert.doesNotMatch(src, /\[7, 8, 10, 12, 14, 16\]/);
});

// The rules, against a small catalog of the same shape.
const CAT = {
  models: [{ name: "zipgs", aliases: [], label: "ZipChip GS", about: "", mhz: [7, 8, 16], default_mhz: 8, cache_kb: [8], default_kb: 8, dma: false, dma_kit: "Kit" },
    { name: "zipgsx", aliases: ["zip"], label: "ZipGSX", about: "", mhz: [7, 8, 16], default_mhz: 8, cache_kb: [8, 64], default_kb: 8, dma: true, dma_kit: null }],
  switches: [{ name: "lc", label: "LC", about: "", default: true }, { name: "ext", label: "Ext", about: "", default: false },
    { name: "counter", label: "Counter", about: "", default: true }],
};

test("a saved spec reads back, and none is no card", () => {
  assert.equal(A.parse("none", CAT), null);
  assert.equal(A.parse(undefined, CAT), null);
  assert.deepEqual(A.parse("zip:16:64:nocounter", CAT), { model: "zipgsx", mhz: 16, kb: 64, switches: ["nocounter"], dma: false }, "zip: the ZipGSX");
  assert.deepEqual(A.parse("zipgs:7:8:dma,ext", CAT), { model: "zipgs", mhz: 7, kb: 8, switches: ["ext"], dma: true });
  assert.equal(A.format({ model: "zipgsx", mhz: 16, kb: 64, switches: [], dma: false }, CAT), "zipgsx:16:64");
  assert.equal(A.format({ model: "zipgsx", mhz: 16, kb: 64, switches: ["ext", "nolc"], dma: false }, CAT), "zipgsx:16:64:ext,nolc");
  assert.equal(A.format({ model: "zipgs", mhz: 16, kb: 8, switches: ["ext"], dma: true }, CAT), "zipgs:16:8:dma,ext");
});

test("a checkbox shows the switch's state; the spec keeps only changes, in the catalog's order", () => {
  const z = A.parse("zipgsx:8:8:nocounter", CAT);
  assert.deepEqual(A.controls(CAT, z).switches.map((s) => s.on), [true, false, false]);
  A.setSwitch(z, CAT, "ext", true);
  A.setSwitch(z, CAT, "lc", false);
  assert.deepEqual(z.switches, ["nolc", "ext", "nocounter"]);
  A.setSwitch(z, CAT, "counter", true);
  assert.deepEqual(z.switches, ["nolc", "ext"]);
  assert.equal(A.label(z, CAT), "ZipGSX 8 MHz 8K nolc ext");
  z.dma = true; // the GSX has no kit to fit
  assert.equal(A.format(z, CAT), "zipgsx:8:8:nolc,ext");
});

test("a model change keeps what the new model has", () => {
  const z = A.parse("zipgsx:16:64:nocounter", CAT);
  A.setModel(z, CAT, "zipgs");
  assert.deepEqual(z, { model: "zipgs", mhz: 16, kb: 8, switches: ["nocounter"], dma: false });
  z.dma = true;
  assert.equal(A.label(z, CAT), "ZipChip GS 16 MHz 8K dma nocounter");
  assert.deepEqual(A.controls(CAT, z).kb, [[8, "8K cache"]]);
  A.setModel(z, CAT, "zipgsx");
  assert.equal(z.dma, false);
  assert.deepEqual(A.controls(CAT, z).kb.map(([v]) => v), [8, 64]);
});
