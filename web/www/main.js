// Honeycrisp in the browser: the desktop is the launcher, the machine runs
// in a window on it. Files are read locally and never leave the browser.

import init, { Emulator, blank_hd, blank_volume, board_catalog, board_describe, board_random, catalog, drive_places, font, led_layout, hd_format, hd_presets, keyEvent } from "./pkg/honeycrisp_web.js";
import * as ui from "./ui.js";
import * as store from "./store.js";
import * as softkb from "./softkb.js";
import { STEPS } from "./tutorial.js";
import * as pythia from "./pythia.js";
import * as modem from "./modem.js";
import * as frame from "./frame.js";
import * as blank from "./blank.js";
import * as library from "./library.js";
import * as coach from "./coach.js";
import * as accel from "./accel.js";
import * as hd from "./harddisk.js";
import * as manual from "./manual.js";

const $ = (id) => document.getElementById(id);
// The activity lights shown now, and every light shown since load (showLeds).
let ledsShown = -1, ledsSeen = 0;
const wasm = await init();
ui.setFont(font());
ui.drawText();
const CAT = JSON.parse(catalog());
const BOARD = JSON.parse(board_catalog());

// The core's labels, without a maker's name in the chrome.
const NEUTRAL = { rgb: "RGB color monitor (shadow mask)", white: "Paper-white monochrome", green: "Green monochrome" };
const monitorLabel = ([name, label]) => NEUTRAL[name] ?? label;
const DEFAULT_LEVEL = { psu: 0.4, buzz: 0.5 };
const RAM = [[256, "256K"], [1152, "1.1 MB (1 MB card)"], [4224, "4.1 MB"], [8320, "8.1 MB"]];
const ramLabel = (kb) => kb >= 1024 ? `${(kb / 1024).toFixed(1)} MB` : `${kb}K`;
// An accelerator card (docs/design/accelerators.md, accel.js), from the
// core's catalog; saved as the spec the core reads.
const ACCEL = CAT.accel;
/** The status line's name for the card: the running machine's, else the chosen one's. */
function accelLabel() {
  return emu ? emu.accel_status() : accel.label(accel.parse(S.accel, ACCEL), ACCEL);
}

// ADB modifier bits ($C025).
const SHIFT = 0x01, CONTROL = 0x02, CAPS = 0x04, KEYPAD = 0x10, OPTION = 0x40, COMMAND = 0x80;

const S = store.loadSettings();
const files = { rom: null, disk0: null, disk1: null, board: null };
const canvas = $("canvas"), ctx = canvas.getContext("2d");
canvas.width = 704; canvas.height = 464;
let emu = null, audio = null, raf = 0, last = null;
// The hard disks on the card's bus, by SCSI ID, while the machine runs
// (null when off). `files` is what the next power-on attaches (#54.1).
let live = null;
// The Pythia card is in this machine (it goes in at power on).
let card = false;
/** The running machine booted an Apple ROM (a ROM chosen later applies at the next power on). */
let appleRom = false;
const stats = { frames: 0, since: 0, fps: 0, total: 0, start: 0 };
// The verifier's window into the loop: frames run and when it started.
window.honeycrisp = { stats, get running() { return !!emu; }, get hardDisks() { return emu ? [...emu.hd_ids()] : null; }, get driveVolume() { return emu ? emu.drive_volume() : null; }, get drivePlace() { return emu ? emu.drive_place() : null; }, get leds() { return ledsShown; }, get ledsSeen() { return ledsSeen; }, get hdChanges() { return hd.changes(files, live).map((c) => c.id); }, get audio() { return audio && { state: audio.state(), queued: audio.queued() }; }, get context() { return audio?.context; }, get typing() { return typed.q.length; }, get shr() { return emu ? emu.shr() : null; } };

// ---------- Files -------------------------------------------------------

const faultList = (m) => Object.entries(m).filter(([, l]) => l > 0).map(([n, l]) => `${n}=${l.toFixed(2)}`).join(",");

function slotLabel(slot) {
  const f = files[slot];
  if (slot === "rom") return f ? f.name : "Palimpsest";
  if (slot === "board") return f ? (f.title || f.name) : "Stock Board";
  return f ? f.name : `Disk ${slot === "disk0" ? 1 : 2}`;
}

function refresh() {
  ledsShown = -1; // what's present may have changed: the lamp row again
  for (const slot of ["rom", "disk0", "disk1", "board"]) {
    const label = slotLabel(slot);
    ui.setText($(`label-${slot}`), label.length > 12 ? label.slice(0, 9) + "..." : label);
    $(`icon-${slot}`).classList.toggle("empty", !files[slot] && slot !== "rom");
  }
  const hds = hd.attached(files).length;
  if (itemSlot === "hd" && !$("win-item").classList.contains("hidden")) itemFill("hd");
  ui.setText($("label-hd"), hds ? `${hds} Hard Disk${hds > 1 ? "s" : ""}` : "Hard Disks");
  $("icon-hd").classList.toggle("empty", !hds);
  ui.setText($("label-monitor"), S.monitor === "rgb" ? "RGB" : S.monitor.replace(/^./, (c) => c.toUpperCase()));
  ui.setText($("info-rom"), slotLabel("rom"));
  ui.setText($("info-ram"), ramLabel(S.ram));
  ui.setText($("info-accel"), accelLabel());
  ui.setText($("power-item"), emu ? "Power Off" : "Power On");
  $("btn-joystick").classList.toggle("on", S.joystick);
  $("win-machine").classList.toggle("running", !!emu);
  $("off").classList.toggle("hidden", !!emu);
  const sum = $("summary");
  sum.replaceChildren(
    ui.t("ROM"), ui.t(slotLabel("rom")), ui.t("Memory"), ui.t(ramLabel(S.ram)),
    ui.t("Accelerator"), ui.t(accelLabel() || "none"),
    ui.t("Disk 1"), ui.t(files.disk0?.name ?? "none"), ui.t("Disk 2"), ui.t(files.disk1?.name ?? "none"),
    ui.t("Board"), ui.t(slotLabel("board")),
    ui.t("Hard disks"), ui.t(hd.attached(files).map((id) => `${id}: ${files[hd.slotFor(id)].name}`).join(", ") || "none"),
  );
}

function pick(accept) {
  return new Promise((resolve) => {
    const p = $("picker");
    p.accept = accept;
    p.value = "";
    p.onchange = () => resolve(p.files[0] ?? null);
    p.click();
  });
}

/** Which slot a dropped file belongs in, by what it looks like. */
function guess(file) {
  if (/\.json$/i.test(file.name)) return "board";
  if (file.size === 0x20000 || file.size === 0x40000) return "rom";
  if (file.size === 0x4000) return "scsirom";
  if (hd.looksLikeHd(file.name, file.size)) return "hd";
  return !files.disk0 ? "disk0" : !files.disk1 ? "disk1" : "disk0";
}

async function load(slot, file) {
  if (!file) return;
  if (slot === "hd") return attachHd(file);
  if (slot === "scsirom") return chooseScsiRom(file);
  try {
    if (slot === "board") {
      const text = await file.text();
      const title = JSON.parse(text).name ?? null;
      if (emu) emu.set_board(text);
      files.board = { name: file.name, text, title };
    } else {
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (slot === "rom") {
        if (bytes.length !== 0x20000 && bytes.length !== 0x40000) throw `A ROM is 128K or 256K; ${file.name} is ${bytes.length} bytes.`;
        files.rom = { name: file.name, bytes };
      } else {
        const d = slot === "disk0" ? 0 : 1;
        if (emu) { if (!(await eject(d))) return; emu.insert_disk(d, bytes, file.name); }
        files[slot] = { name: file.name, bytes };
      }
    }
    if (S.remember) store.putFile(slot, files[slot]);
  } catch (e) {
    await ui.alertBox(`Can't use ${file.name}`, String(e));
  }
  refresh();
  if (emu && (slot === "rom" || slot === "board")) note("The new " + (slot === "rom" ? "ROM" : "board") + " is used at the next power on.");
}

function note(text) { ui.setText($("info-fps"), text); stats.noteUntil = performance.now() + 4000; }

function download(name, bytes) {
  const url = URL.createObjectURL(new Blob([bytes], { type: "application/octet-stream" }));
  const a = ui.el("a", { href: url, download: name });
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function saveDisk(d) {
  const f = files[`disk${d}`];
  if (!f) return;
  const bytes = emu ? emu.disk_image(d) : f.bytes;
  if (bytes) download(f.name, bytes);
}

const same = (a, b) => a.length === b.length && a.every((v, i) => v === b[i]);

/** Eject drive `d`, offering to save changes first; false if cancelled. */
async function eject(d) {
  const slot = `disk${d}`, f = files[slot];
  if (!f) return true;
  if (emu) {
    const now = emu.disk_image(d);
    if (now && !same(now, f.bytes)) {
      const v = await ui.ask(`Save changes to ${f.name}?`, ["The disk was written to since it was inserted."], [["Cancel", null], ["Don't Save", "drop"], ["Save", "save"]]);
      if (v === null) return false;
      if (v === "save") download(f.name, now);
    }
    emu.eject(d);
  }
  files[slot] = null;
  store.dropFile(slot);
  refresh();
  return true;
}

async function trash(slot) {
  if (slot === "disk0" || slot === "disk1") await eject(slot === "disk0" ? 0 : 1);
  else if (slot === "rom" || slot === "board") {
    files[slot] = null;
    store.dropFile(slot);
    refresh();
    if (emu) note(`Back to the ${slot === "rom" ? "built-in ROM" : "stock board"} at the next power on.`);
  }
}

// ---------- Hard disks (the Apple II SCSI Card) ---------------------------

/** Keep a hard disk (or the card's ROM) in this browser when files are
 * remembered; a big one is announced, a failure (a full quota) said (#9a). */
async function rememberHd(slot) {
  const f = files[slot];
  if (!S.remember || !f) return;
  const n = hd.storingNote(f.name, f.bytes.length);
  if (n) note(n);
  try { await store.putHd(slot, f); } catch (e) { note(hd.failedNote(f.name, f.bytes.length, e)); }
}

async function chooseScsiRom(file) {
  if (!file) return;
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (bytes.length !== 0x4000) { await ui.alertBox(`Can't use ${file.name}`, `The SCSI card's ROM (341-0437-A) is 16K; ${file.name} is ${bytes.length} bytes.`); return; }
  files.scsirom = { name: file.name, format: "rom", bytes };
  if (emu) try { emu.set_scsi_rom(bytes); } catch (e) { await ui.alertBox(`Can't use ${file.name}`, String(e)); return; }
  await rememberHd("scsirom");
  refresh();
}

/** Attach a hard-disk file at the lowest free SCSI ID (or `id`). */
async function attachHd(file, id = hd.freeId(files)) {
  if (!file) return;
  if (id === null) { await ui.alertBox("No free SCSI ID", "All seven IDs (0-6) hold a hard disk. Remove one first."); return; }
  const bytes = new Uint8Array(await file.arrayBuffer());
  let format;
  try { format = hd_format(bytes); } catch (e) { await ui.alertBox(`Can't use ${file.name}`, String(e)); return; }
  if (emu) {
    // A drive changes only with the power off (#54.1): it goes on at the
    // restart, which is offered.
  } else if (!files.scsirom) {
    note("Choose the SCSI card's ROM (File > Choose SCSI ROM...) before power on.");
  } else if (format === "raw") {
    note(`${file.name} goes on as a raw disk (no partition map).`);
  }
  files[hd.slotFor(id)] = { name: file.name, format, bytes };
  await rememberHd(hd.slotFor(id));
  refresh();
  if (emu) await offerRestart();
}

/** While hard-disk changes wait (#54.1): say what, and offer the restart
 * (a power off, with its save offers, and on). */
async function offerRestart() {
  const waiting = hd.changes(files, live);
  if (!waiting.length) return;
  const v = await ui.ask("Restart the machine?", [...waiting.map(hd.changeWords), "A hard disk changes only with the power off."], [["Later", false], ["Restart Now", true]]);
  if (v) await restartForHd();
}

async function restartForHd() {
  await powerOff();
  if (!emu) await powerOn();
}

/** The disk at `id` as a file to download, in the form it came in; what's
 * remembered becomes this copy too. */
async function saveHd(id, f = files[hd.slotFor(id)]) {
  if (!f) return;
  // Only the disk on the bus has newer bytes than its file (#54.1: the one
  // waiting to go on doesn't).
  const now = emu && live?.[id] === f ? emu.hd_image(id) : null;
  if (now) {
    f.bytes = now;
    if (files[hd.slotFor(id)] === f) await rememberHd(hd.slotFor(id));
  }
  download(f.name, f.bytes);
}

/** Before a disk goes, or the machine stops: save its changes? false if
 * cancelled. */
async function offerSaveHd(id, why) {
  const f = live?.[id];
  if (!emu || !f || !emu.hd_dirty(id)) return true;
  const v = await ui.ask(`Save changes to ${f.name}?`, [why], [["Cancel", null], ["Don't Save", "drop"], ["Save", "save"]]);
  if (v === null) return false;
  if (v === "save") await saveHd(id, f);
  return true;
}

/** Take the disk at `id` off the card; the other disks keep their IDs. */
async function removeHd(id) {
  const slot = hd.slotFor(id), f = files[slot];
  if (!f) return true;
  // Running, it comes off at the restart (#54.1); its changes so far are
  // offered now, and again at the power off.
  if (emu && live?.[id] === f && !(await offerSaveHd(id, "The disk was written to since it was attached."))) return false;
  files[slot] = null;
  store.dropFile(slot);
  refresh();
  if (emu) await offerRestart();
  return true;
}

/** New Blank Hard Disk: a size (Apple's 40SC first) and a name its
 * partitions are named from, formatted by the core and attached. */
async function newBlankHd() {
  const presets = JSON.parse(hd_presets());
  const made = await ui.dialog((inner, done) => {
    let pick = presets.find((p) => p.default) ?? presets[0];
    const name = textField("Volume name", "HD", { autocapitalize: "characters", "aria-describedby": "hd-problem" });
    const problem = ui.el("p", { class: "note problem", id: "hd-problem", role: "alert" });
    const say = (text) => ui.setText(problem, text);
    const check = () => say(hd.namesProblem(name.input.value, pick.parts));
    name.input.addEventListener("input", () => {
      const at = name.input.selectionStart;
      name.input.value = name.input.value.toUpperCase();
      name.input.setSelectionRange(at, at);
      check();
    });
    const accept = () => {
      const v = name.input.value, p = hd.namesProblem(v, pick.parts);
      if (p) { say(p); name.input.focus(); return; }
      const names = hd.partitionNames(v, pick.parts);
      try { done({ name: hd.fileName(v), bytes: blank_hd(pick.blocks, names.join(","), Date.now() / 1000) }); } catch (e) { say(String(e)); }
    };
    name.input.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); accept(); } });
    inner.append(
      ui.el("h2", {}, ui.t("New Blank Hard Disk", "b")),
      ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Size")),
        presets.map((p) => ui.radio("hd-size", `${p.label}${p.parts > 1 ? `, ${p.parts} volumes` : ""}`, p === pick, () => { pick = p; check(); }))),
      name.row, problem,
      ui.el("p", { class: "note" }, ui.t("Up to 32 MB a volume; several are numbered (HD1, HD2...).")),
      ui.el("div", { class: "buttons" }, ui.button("Cancel", () => done(null)), ui.button("Create", accept, "default")),
    );
    setTimeout(() => name.input.select());
    return { cancelValue: null };
  });
  if (made) await attachHd(new File([made.bytes], made.name));
}

/** New Blank Disk: a size and a ProDOS volume name (checked as it is
 * typed), formatted by the core and inserted like a file. */
async function newBlankDisk(d) {
  const made = await ui.dialog((inner, done) => {
    let kb = 800;
    const name = textField("Volume name", "BLANK", { autocapitalize: "characters", "aria-describedby": "blank-problem" });
    const problem = ui.el("p", { class: "note problem", id: "blank-problem", role: "alert" });
    const say = (text) => ui.setText(problem, text);
    name.input.addEventListener("input", () => {
      const at = name.input.selectionStart;
      name.input.value = name.input.value.toUpperCase();
      name.input.setSelectionRange(at, at);
      say(blank.volumeProblem(name.input.value));
    });
    const accept = () => {
      const v = name.input.value, p = blank.volumeProblem(v);
      if (p) { say(p); name.input.focus(); return; }
      try { done({ name: blank.fileName(v), bytes: blank_volume(v, kb, Date.now() / 1000) }); } catch (e) { say(String(e)); }
    };
    name.input.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); accept(); } });
    inner.append(
      ui.el("h2", {}, ui.t(`New Blank Disk ${d + 1}`, "b")),
      ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Size")),
        blank.SIZES.map((s) => ui.radio("blank-size", s.label, s.kb === kb, () => { kb = s.kb; }))),
      name.row, problem,
      ui.el("p", { class: "note" }, ui.t("A letter, then letters, digits or periods; 15 at most.")),
      ui.el("div", { class: "buttons" }, ui.button("Cancel", () => done(null)), ui.button("Create", accept, "default")),
    );
    setTimeout(() => name.input.select());
    return { cancelValue: null };
  });
  if (made) await load(`disk${d}`, new File([made.bytes], made.name));
}

// ---------- The disk library (File > Disk Library...) -------------------

/** The library's URL: a setting; the placeholder until the real one ships. */
const libraryUrl = () => S.library || library.DEFAULT_URL;

/** The Disk Library window: the list at the library's URL, fetched only
 * now (nothing is asked on page load), each disk inserted in drive 1 or 2
 * as a chosen file is, after its SHA-256 is checked. Kept in this browser
 * by hash when files are remembered, so it works offline. */
async function libraryWindow() {
  const win = $("win-library"), body = $("library-body");
  const url = textField("Library", libraryUrl(), { inputmode: "url" });
  const status = ui.el("p", { class: "note", id: "library-status", role: "status" });
  const shelf = ui.el("div", { class: "shelf", id: "library-shelf" });
  const say = (text, problem = false) => { status.classList.toggle("problem", problem); ui.setText(status, text); };
  let lib = null, seq = 0;
  const insert = async (d, n) => {
    say(`Fetching ${d.name}...`);
    try {
      const { bytes, from } = await lib.get(d);
      const name = d.file.split("/").pop(); // disks/deck-0.1.0.po goes in as deck-0.1.0.po
      await load(`disk${n}`, new File([bytes], name));
      if (files[`disk${n}`]?.name !== name) return say("");
      say(`${d.name} ${d.version} is in drive ${n + 1}${from === "cache" ? ", from this browser's copy" : ""}.`);
    } catch (e) {
      say(e.message ?? String(e), true);
    }
  };
  const row = (d) => {
    const ins = (n) => { const b = ui.button(`Drive ${n + 1}`, () => insert(d, n)); b.disabled = !!d.problem; b.setAttribute("aria-label", `Insert ${d.name} in drive ${n + 1}`); return b; };
    return ui.el("div", { class: "disk", "data-id": d.id },
      ui.el("p", {}, ui.t(d.name, "b")),
      ui.el("p", { class: "note" }, ui.t(`${d.version} - ${d.kind} - ${library.sizeLabel(d.bytes)}`)),
      d.description ? ui.el("p", {}, ui.t(d.description)) : null,
      d.problem ? ui.el("p", { class: "note problem" }, ui.t(d.problem)) : null,
      ui.el("div", { class: "row" }, ui.t("Insert in"), ins(0), ins(1)));
  };
  const list = async () => {
    const mine = ++seq;
    let where;
    try { where = library.libraryHref(url.input.value, location.href); } catch (e) { return say(e.message, true); }
    // Files remembered: the library's downloads are kept too (by hash); not: nothing is.
    lib = library.openLibrary({ url: where, have: CAT.version ?? "", cache: S.remember ? library.idbCache(library.openLibraryDb) : library.memoryCache() });
    shelf.replaceChildren();
    say("Asking the library...");
    try {
      const got = await lib.list();
      if (mine !== seq) return;
      shelf.replaceChildren(...got.disks.map(row));
      const n = got.disks.length;
      say(`${n} disk${n === 1 ? "" : "s"}${got.updated ? `, updated ${got.updated.slice(0, 10)}` : ""}.${got.offline ? ` ${library.offlineNote(got.seen)} ${got.why}` : ""}`);
    } catch (e) {
      if (mine === seq) say(e.message ?? String(e), true);
    }
  };
  const use = () => {
    const v = url.input.value.trim();
    S.library = v === library.DEFAULT_URL ? undefined : v;
    save();
    list();
  };
  url.input.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); use(); } });
  body.replaceChildren(
    ui.el("div", { class: "row" }, url.row, ui.button("Load", use)),
    status, shelf,
    ui.el("p", { class: "note" }, ui.t("A disk is checked against the library's SHA-256 before it goes in.")),
  );
  ui.openWindow(win, { x: 120, y: 48 });
  await list();
}

// ---------- The machine -------------------------------------------------

function applyLook() {
  if (!emu) return;
  emu.set_monitor(S.monitor);
  emu.set_age(S.age);
  emu.set_crt_faults(faultList(S.crt));
  emu.set_audio_faults(faultList(S.audio));
  // Kept by the core for the SCSI card, which goes in with the first hard disk.
  emu.set_drive_volume(S.driveVolume);
  // Never chosen (null): the core's default stands.
  if (S.drivePlace) { try { emu.set_drive_place(S.drivePlace); } catch { /* unknown: keep the default */ } }
}

async function startAudio(ac) {
  try {
    await ac.audioWorklet.addModule("audio.js");
    const node = new AudioWorkletNode(ac, "honeycrisp-out", { outputChannelCount: [2], processorOptions: { prefill: CAT.prefill, rate: CAT.rate } });
    node.connect(ac.destination);
    let sent = 0, len = 0, received = 0;
    node.port.onmessage = (e) => { [len, received] = e.data; };
    return {
      queued: () => len + (sent - received),
      // Count before posting: the transfer empties `s`.
      push(s) { if (s.length) { sent += s.length; node.port.postMessage(s, [s.buffer]); } },
      state: () => ac.state,
      context: ac,
      resume() { if (ac.state !== "running" && ac.state !== "closed") ac.resume().catch(() => {}); },
      close() { ac.close(); },
    };
  } catch {
    ac.close();
    return null;
  }
}

async function powerOn() {
  if (emu) return;
  // The click is the gesture browsers want before sound may start.
  let ac = null;
  try { ac = new AudioContext({ sampleRate: CAT.rate }); } catch { try { ac = new AudioContext(); } catch { /* no audio */ } }
  try {
    emu = new Emulator(files.rom?.bytes, S.ram, Date.now() / 1000);
    appleRom = !!files.rom;
    // The card powers up with the machine, before anything else goes in.
    if (accel.parse(S.accel, ACCEL)) try { emu.set_accel(S.accel); } catch (e) { note(String(e)); }
    // Pythia's card goes in at power on, so the guest sees it at boot.
    card = pythiaSetUp();
    if (card) emu.insert_pythia();
    if (MODEM.on) { emu.set_modem(true); try { emu.modem_deny(MODEM.deny); } catch { /* checked when saved */ } }
  } catch (e) {
    ac?.close();
    await ui.alertBox("The machine won't start", String(e));
    return;
  }
  try { applyLook(); } catch (e) { note(String(e)); }
  if (files.board) try { emu.set_board(files.board.text); } catch (e) { await ui.alertBox("The board profile won't load", String(e)); }
  for (const d of [0, 1]) {
    const f = files[`disk${d}`];
    if (!f) continue;
    try { emu.insert_disk(d, f.bytes, f.name); } catch (e) { files[`disk${d}`] = null; await ui.alertBox(`Can't use ${f.name}`, String(e)); }
  }
  // The SCSI card goes in with its first hard disk (none: no card, #24.2).
  if (files.scsirom) try { emu.set_scsi_rom(files.scsirom.bytes); } catch (e) { await ui.alertBox(`Can't use ${files.scsirom.name}`, String(e)); }
  live = {};
  for (const id of hd.attached(files)) {
    const f = files[hd.slotFor(id)];
    try { emu.attach_hd(id, f.bytes); live[id] = f; } catch (e) { await ui.alertBox(`Can't attach ${f.name}`, String(e)); }
  }
  audio = ac ? await startAudio(ac) : null;
  if (!audio) note("No sound: running on the clock.");
  last = null;
  Object.assign(stats, { frames: 0, since: performance.now(), total: 0, start: performance.now() });
  refresh();
  fit();
  canvas.focus();
  raf = requestAnimationFrame(tick);
}

async function powerOff() {
  keys.clear();
  typed.clear();
  if (!emu) return;
  for (const d of [0, 1]) if (!(await offerSave(d))) return;
  for (const id of hd.IDS) if (!(await offerSaveHd(id, "Turning the machine off loses them."))) return;
  cancelAnimationFrame(raf);
  if (document.pointerLockElement) document.exitPointerLock();
  if (document.fullscreenElement) document.exitFullscreen();
  audio?.close();
  audio = null;
  pythiaStop();
  link.closeAll();
  emu.free();
  emu = null;
  live = null;
  held.clear();
  ui.setText($("info-fps"), "");
  showLamps([]);
  refresh();
}

/** Before power off: offer to save a changed disk (keeping it inserted). */
async function offerSave(d) {
  const f = files[`disk${d}`];
  if (!f || !emu) return true;
  const now = emu.disk_image(d);
  if (!now || same(now, f.bytes)) return true;
  const v = await ui.ask(`Save changes to ${f.name}?`, ["Turning the machine off loses them."], [["Cancel", null], ["Don't Save", "drop"], ["Save", "save"]]);
  if (v === null) return false;
  if (v === "save") download(f.name, now);
  return true;
}

function tick(t) {
  if (!emu) return;
  const dt = last === null ? 1000 / 60 : t - last;
  last = t;
  feedInput();
  feedKeys();
  // Audio is the clock only while the context plays; suspended (autoplay,
  // a backgrounded phone, a device change) it drains nothing, so the wall
  // clock takes over and the samples are dropped, not queued stale.
  const live = audio?.state() === "running";
  const n = emu.pace(live ? audio.queued() : -1, dt);
  if (n > 0) {
    emu.run(n);
    const s = emu.samples();
    if (live) audio.push(s);
    showLeds(emu.leds());
    const ptr = emu.render();
    ctx.putImageData(new ImageData(new Uint8ClampedArray(wasm.memory.buffer, ptr, 704 * 464 * 4), 704, 464), 0, 0);
  }
  if (card) pythiaTick();
  if (MODEM.on) modemTick();
  stats.frames += n;
  stats.total += n;
  if (t - stats.since >= 1000) {
    stats.fps = Math.round(stats.frames * 1000 / (t - stats.since));
    stats.frames = 0;
    stats.since = t;
    if (!(stats.noteUntil > t)) ui.setText($("info-fps"), `${stats.fps} fps${live ? "" : "  (no sound)"}`);
  }
  canvas.classList.toggle("nocursor", !document.pointerLockElement && emu.guest_pointer());
  raf = requestAnimationFrame(tick);
}

// Phones get one column: the screen, its buttons, a key row, and the phone's
// own keyboard (softkb.js). A touch screen up to 900px wide, or any up to 600.
const PHONE = matchMedia("(pointer: coarse) and (max-width: 900px), (max-width: 600px)");
const phone = () => PHONE.matches;
function applyPhone() {
  document.body.classList.toggle("mobile", phone());
  if (!phone()) $("menubar").classList.remove("sheet");
  placeMachine();
  fit();
}
PHONE.addEventListener("change", applyPhone);

/** On a phone: the picture as wide as the screen, and short enough that
 * the key row stays above the phone's keyboard (the visual viewport). */
function fitPhone() {
  const vv = visualViewport;
  const w = vv?.width ?? innerWidth, h = vv?.height ?? innerHeight;
  // Everything under the picture down to the key row's last line, as laid out.
  const top = canvas.getBoundingClientRect().top;
  const below = $("keyrow").getBoundingClientRect().bottom - canvas.getBoundingClientRect().bottom;
  const s = Math.max(0.3, Math.min(w / 704, (h - Math.max(top, 0) - below - 4) / 464));
  canvas.style.width = `${704 * s}px`;
  canvas.style.height = `${464 * s}px`;
}

/** The picture as big as its box: the window's screen (letterboxed), or
 * the whole display at full screen, crisp there where that costs little. */
function fit() {
  if (phone() && !document.fullscreenElement) return fitPhone();
  const fs = document.fullscreenElement === $("screen");
  const w = fs ? innerWidth : $("screen").clientWidth, h = fs ? innerHeight : $("screen").clientHeight;
  const s = frame.scale(w, h, devicePixelRatio, fs);
  canvas.style.width = `${frame.SCREEN_W * s}px`;
  canvas.style.height = `${frame.SCREEN_H * s}px`;
}

// ---------- The machine's window (desktops) -----------------------------

// It opens left of the icons, as big as fits there, hugging its picture;
// it moves by its title bar and resizes freely by any edge or corner (the
// picture letterboxed in it); where the
// visitor puts it is remembered (frame.js), and a double-click on the
// title bar, or Machine > Reset Window Size, forgets it.
const machine = $("win-machine");
const storage = () => { try { return localStorage; } catch { return null; } };
const deskBox = () => { const d = $("desktop").getBoundingClientRect(); return { x: 0, y: 0, w: d.width, h: d.height }; };
/** The desktop left of the icon column. */
function openBox() {
  const d = $("desktop").getBoundingClientRect(), icons = document.querySelector(".icons").getBoundingClientRect();
  return { x: 0, y: 0, w: Math.max(frame.MIN.w + 2 * frame.MARGIN, icons.left - d.left), h: d.height };
}
/** What the window adds around its picture, at its current width. */
function chrome() { const s = $("screen"); return { w: machine.offsetWidth - s.clientWidth, h: machine.offsetHeight - s.clientHeight }; }
const rectOf = () => ({ x: machine.offsetLeft, y: machine.offsetTop, w: machine.offsetWidth, h: machine.offsetHeight });
function setRect(r) {
  Object.assign(machine.style, { left: `${r.x}px`, top: `${r.y}px`, width: `${r.w}px`, height: `${r.h}px` });
  fit();
}
/** Settle `next(chrome)` a few times: the buttons and hint wrap anew at each width. */
function settle(next) {
  let r = next(chrome());
  for (let i = 0; i < 3; i++) {
    setRect(r);
    const n = next(chrome());
    if (n.w === r.w && n.h === r.h && n.x === r.x && n.y === r.y) break;
    r = n;
  }
  setRect(r);
  return r;
}
function placeDefault() {
  const b = openBox();
  setRect(frame.clampRect({ x: frame.MARGIN, y: frame.MARGIN, w: b.w - 2 * frame.MARGIN, h: b.h - 2 * frame.MARGIN }, b));
  settle((c) => frame.defaultRect(b, c, devicePixelRatio));
}
/** Where it was left, kept on the desktop; else where it opens. Phones:
 * the one column, no inline size. */
function placeMachine() {
  if (phone()) { for (const k of ["left", "top", "width", "height"]) machine.style[k] = ""; return; }
  const saved = frame.loadRect(storage());
  if (saved) setRect(frame.clampRect(saved, deskBox())); else placeDefault();
}
function resetWindow() {
  frame.forgetRect(storage());
  if (!phone()) placeDefault();
}
// Any window with grips resizes by them, freely: the machine's picture
// fits inside its window, letterboxed, and the machine's size is remembered.
for (const g of document.querySelectorAll(".window .grip")) {
  const win = g.closest(".window");
  g.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || phone()) return;
    e.preventDefault();
    const start = { x: win.offsetLeft, y: win.offsetTop, w: win.offsetWidth, h: win.offsetHeight };
    const x0 = e.clientX, y0 = e.clientY, edges = g.dataset.edge;
    const min = win === machine ? frame.MIN : { w: 240, h: 160 };
    const apply = win === machine ? setRect
      : (r) => Object.assign(win.style, { left: `${r.x}px`, top: `${r.y}px`, width: `${r.w}px`, height: `${r.h}px` });
    g.setPointerCapture(e.pointerId);
    document.body.classList.add("resizing");
    const move = (m) => apply(frame.resizeTo(start, edges, m.clientX - x0, m.clientY - y0, deskBox(), min));
    const up = () => {
      g.removeEventListener("pointermove", move);
      g.removeEventListener("pointerup", up);
      g.removeEventListener("pointercancel", up);
      document.body.classList.remove("resizing");
      if (win === machine) frame.saveRect(storage(), rectOf());
    };
    g.addEventListener("pointermove", move);
    g.addEventListener("pointerup", up);
    g.addEventListener("pointercancel", up);
  });
}
machine.querySelector(".titlebar").addEventListener("dblclick", (e) => { if (!e.target.closest("button") && !phone()) resetWindow(); });
new ResizeObserver(() => { if (!phone()) fit(); }).observe($("screen"));
addEventListener("resize", () => { placeMachine(); fit(); });
visualViewport?.addEventListener("resize", fit);
// A suspended context can only be restarted from a user gesture or on return.
for (const ev of ["pointerdown", "keydown"]) addEventListener(ev, () => audio?.resume(), true);
document.addEventListener("visibilitychange", () => { if (!document.hidden) audio?.resume(); });
document.addEventListener("fullscreenchange", fit);

// ---------- Input -------------------------------------------------------

const held = new Map(); // code -> true for keys the IIgs has
const ARROWS = { ArrowLeft: 1, ArrowRight: 1, ArrowUp: 1, ArrowDown: 1 };
let mods = 0;
const pointer = { x: 0, y: 0, button: false, seen: false, dx: 0, dy: 0 };

function setMods(e) {
  const keypad = [...held.keys()].some((c) => c.startsWith("Numpad"));
  mods = (e.shiftKey ? SHIFT : 0) | (e.ctrlKey ? CONTROL : 0) | (e.getModifierState?.("CapsLock") ? CAPS : 0)
    | (e.metaKey ? COMMAND : 0) | (e.altKey ? OPTION : 0) | (keypad ? KEYPAD : 0);
  emu?.set_modifiers(mods);
}

const FKEYS = { F12: "reset", F7: "self-test", F8: "fullscreen", F9: "cycle-age", F10: "cycle-monitor", F11: "joystick", F5: "pythia-kill", F4: "pythia-take", F3: "pythia-end" };

canvas.addEventListener("keydown", (e) => {
  if (!emu) return;
  const act = FKEYS[e.key];
  if (act) { e.preventDefault(); if (!e.repeat) action(act); return; }
  setMods(e);
  const k = keyEvent(e.key, e.code, mods);
  if (k >= 0) {
    held.set(e.code, true);
    if (k & 0x100) setMods(e); // the keypad flag, now that it is held
    if (!(S.joystick && ARROWS[e.code])) emu.key(k & 0xff);
    emu.set_keys_down(held.size);
  }
  e.preventDefault();
});

canvas.addEventListener("keyup", (e) => {
  if (!emu) return;
  held.delete(e.code);
  // A Mac sends no key-up for keys released while Command is down.
  if (e.key === "Meta") held.clear();
  setMods(e);
  emu.set_keys_down(held.size);
  e.preventDefault();
});

canvas.addEventListener("blur", () => {
  held.clear();
  mods = 0;
  emu?.set_modifiers(0);
  emu?.set_keys_down(0);
});

function canvasPoint(e) {
  const r = canvas.getBoundingClientRect();
  pointer.x = e.clientX - r.left;
  pointer.y = e.clientY - r.top;
  pointer.seen = true;
}
canvas.addEventListener("pointermove", (e) => {
  if (document.pointerLockElement === canvas) { pointer.dx += e.movementX; pointer.dy += e.movementY; } else canvasPoint(e);
});
canvas.addEventListener("pointerdown", (e) => {
  canvas.focus();
  if (e.button !== 0) return;
  if (document.pointerLockElement !== canvas) { canvasPoint(e); canvas.setPointerCapture(e.pointerId); }
  pointer.button = true;
  emu?.mouse_button(true); // queued: a tap inside one tick still clicks
});
canvas.addEventListener("pointerup", (e) => { if (e.button === 0) { pointer.button = false; emu?.mouse_button(false); } });
canvas.addEventListener("contextmenu", (e) => e.preventDefault());
document.addEventListener("pointerlockchange", () => $("btn-capture").classList.toggle("on", document.pointerLockElement === canvas));

function feedInput() {
  if (document.pointerLockElement === canvas) {
    emu.mouse_move(pointer.dx, pointer.dy, pointer.button);
    pointer.dx = pointer.dy = 0;
  } else if (pointer.seen) {
    emu.mouse_to(pointer.x, pointer.y, canvas.clientWidth, canvas.clientHeight, pointer.button);
  }
  if (S.joystick) {
    const axis = (neg, pos) => (held.has(neg) && !held.has(pos) ? 0 : held.has(pos) && !held.has(neg) ? 255 : 128);
    emu.set_paddles(axis("ArrowLeft", "ArrowRight"), axis("ArrowUp", "ArrowDown"));
  } else {
    emu.set_paddles(128, 128);
  }
}

// ---------- Settings ----------------------------------------------------

function save() { store.saveSettings(S); refresh(); }

function cycle(list, cur) { const i = list.findIndex(([n]) => n === cur); return list[(i + 1) % list.length][0]; }

function setLook(change) {
  Object.assign(S, change);
  try { applyLook(); } catch (e) { note(String(e)); }
  save();
  if (change.monitor) note(monitorLabel(CAT.monitors.find(([n]) => n === S.monitor)));
  if (change.age) note(`Tube: ${CAT.ages.find(([n]) => n === S.age)[1]}`);
}

function faultRows(list, current, label = (x) => x[1]) {
  return list.map(([name, text]) => {
    const level = current[name] ?? 0;
    const range = ui.el("input", { type: "range", min: 0, max: 2, step: 0.1, value: level || DEFAULT_LEVEL[name] || 1, "aria-label": `${text} strength` });
    range.disabled = !level;
    range.addEventListener("input", () => { current[name] = Number(range.value); });
    const box = ui.check(label([name, text]), level > 0, (on) => {
      current[name] = on ? Number(range.value) : 0;
      range.disabled = !on;
    });
    return ui.el("div", { class: "row" }, box, range);
  });
}

/** Preferences > Accelerator: None or a model, its clock and cache, its
 * DMA kit if it has one, and its DIP switches, all from the core's
 * catalog. The card's own controls are off while None is chosen, and
 * drawn again for a model with other choices. */
function accelPrefs(draft) {
  const chosen = accel.parse(draft.accel, ACCEL);
  const zip = chosen ?? accel.parse(ACCEL.models[0].name, ACCEL);
  const save = () => { draft.accel = accel.format(zip, ACCEL); };
  const card = ui.el("div", {});
  let on = !!chosen;
  const fill = () => {
    const c = accel.controls(ACCEL, zip);
    const tip = (el, about) => { el.title = about; return el; };
    card.replaceChildren(...[
      ui.el("div", { class: "row" },
        ui.popup(c.mhz, zip.mhz, (v) => { zip.mhz = v; save(); }, "ZipGS clock"),
        ui.popup(c.kb, zip.kb, (v) => { zip.kb = v; save(); }, "ZipGS cache")),
      c.kit ? tip(ui.check(c.kit, zip.dma, (v) => { zip.dma = v; save(); }), "A slot card that gives the ZipChip GS DMA ($C059 bit 1)") : [],
      ui.el("div", { class: "switches" }, [false, true].map((slots) => ui.el("div", {},
        c.switches.filter((s) => /^slot\d$/.test(s.name) === slots)
          .map((s) => tip(ui.check(s.label, s.on, (v) => { accel.setSwitch(zip, ACCEL, s.name, v); save(); }), s.about))))),
    ].flat());
    for (const i of card.querySelectorAll("input, button")) i.disabled = !on;
  };
  const models = accel.controls(ACCEL, zip).models.map(([name, label, about]) => {
    const r = ui.radio("accel", label, chosen?.model === name, () => { on = true; accel.setModel(zip, ACCEL, name); save(); fill(); });
    r.title = about;
    return r;
  });
  fill();
  return ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Accelerator")),
    ui.radio("accel", "None", !chosen, () => { on = false; draft.accel = "none"; fill(); }), models, card);
}

async function preferences() {
  const draft = structuredClone(S);
  const applied = await ui.dialog((inner, done) => {
    const memory = ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Memory")),
      RAM.map(([kb, label]) => ui.radio("ram", label, draft.ram === kb, () => { draft.ram = kb; })));
    const accelBox = accelPrefs(draft);
    const monitor = ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Monitor")),
      CAT.monitors.map((m) => ui.radio("monitor", monitorLabel(m), draft.monitor === m[0], () => { draft.monitor = m[0]; })));
    const tube = ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Tube")),
      CAT.ages.map(([n, l]) => ui.radio("age", l, draft.age === n, () => { draft.age = n; })));
    const crt = ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Picture Faults")), faultRows(CAT.crt_faults, draft.crt));
    const snd = ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Sound Faults")), faultRows(CAT.audio_faults, draft.audio));
    const volText = ui.t(`${draft.driveVolume}%`);
    const volRange = ui.el("input", { type: "range", min: 0, max: 100, step: 1, value: draft.driveVolume, "aria-label": "Drive sound volume" });
    volRange.title = "The hard disks' seeks and spindle, beside the IIgs's own audio. 50% is as tuned; 0 is silent.";
    volRange.addEventListener("input", () => { draft.driveVolume = Number(volRange.value); ui.setText(volText, `${draft.driveVolume}%`); });
    const placeList = JSON.parse(drive_places());
    const places = placeList.map((p) => [p.name, p.label]);
    const placeNow = draft.drivePlace ?? placeList.find((p) => p.default).name;
    const placePop = ui.popup(places, placeNow, (v) => { draft.drivePlace = v; }, "Drive sound place");
    placePop.title = "Where the drive is heard from: alone and dry, or in the 40SC's case on the desk, in a small room, or under the desk.";
    const driveSound = ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Drive Sound")), ui.el("div", { class: "row" }, volRange, volText), ui.el("div", { class: "row" }, placePop));
    const files = ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Files")),
      ui.check("Remember ROM and disks on this browser", draft.remember, (on) => { draft.remember = on; }),
      ui.el("div", { class: "row" }, ui.button("Forget Them Now", () => forget())));
    inner.append(
      ui.el("h2", {}, ui.t("Honeycrisp Preferences", "b")),
      ui.el("div", { class: "cols" }, ui.el("div", {}, memory, accelBox, monitor, tube), ui.el("div", {}, crt, snd, driveSound, files, setupsBox(draft, () => done(null)))),
      ui.el("p", { class: "note" }, ui.t(emu ? "Memory and accelerator changes take effect at the next power on." : "")),
      ui.el("div", { class: "buttons" }, ui.button("Cancel", () => done(null)), ui.button("Accept", () => done(draft), "default")),
    );
    return { cancelValue: null };
  });
  if (!applied) return;
  if (!applied.remember && S.remember) await forget();
  const rememberHdsNow = applied.remember && !S.remember;
  if (applied.remember && !S.remember) for (const [slot, f] of Object.entries(files)) if (f && !slot.startsWith("hd") && slot !== "scsirom") store.putFile(slot, f);
  setLook(applied);
  // Hard disks through putHd, whose failure (a full quota) is said.
  if (rememberHdsNow) for (const slot of ["scsirom", ...store.HD_SLOTS]) await rememberHd(slot);
}

/** Saved setups: settings by name, as the desktop launcher keeps them. */
function setupsBox(draft, close) {
  let list = store.loadSetups(), sel = -1;
  const box = ui.el("div", { class: "list", role: "listbox" });
  const draw = () => box.replaceChildren(...list.map((s, i) => {
    const row = ui.el("div", { class: i === sel ? "sel" : "", role: "option", onclick: () => { sel = i; draw(); }, ondblclick: () => use() }, ui.t(s.name));
    return row;
  }));
  const use = () => {
    if (sel < 0) return;
    Object.assign(S, structuredClone(list[sel].settings));
    try { applyLook(); } catch { /* bad names in an old setup */ }
    save();
    close();
  };
  const nameField = ui.el("input", { type: "text", maxlength: 40, spellcheck: "false", placeholder: "name", "aria-label": "Setup name" });
  draw();
  return ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Saved Setups")), box, nameField,
    ui.el("div", { class: "row" },
      ui.button("Use", use),
      ui.button("Save As", () => {
        const name = nameField.value.trim();
        if (!name) return nameField.focus();
        list = list.filter((s) => s.name !== name).concat([{ name, settings: structuredClone(draft) }]);
        sel = list.length - 1;
        store.saveSetups(list);
        draw();
      }),
      ui.button("Delete", () => { if (sel >= 0) { list.splice(sel, 1); sel = -1; store.saveSetups(list); draw(); } })));
}

async function forget() {
  await store.forgetFiles();
  // A disk inserted from the library is a remembered file too: its cached
  // copies and the last-seen list go with the rest.
  await library.idbCache(library.openLibraryDb).clear();
  note("Remembered files forgotten.");
}

// ---------- Item windows (double-click an icon) -------------------------

/** Which item the item window shows ("rom", "disk0", "hd", ...). */
let itemSlot = null;

function itemWindow(slot) {
  itemSlot = slot;
  itemFill(slot);
  const win = $("win-item");
  ui.openWindow(win, { x: innerWidth, y: 60 });
  // Beside the icons, and on screen however wide its contents made it.
  win.style.left = `${Math.max(8, Math.min(win.offsetLeft, innerWidth - win.offsetWidth - 150))}px`;
}

/** The item window's contents for `slot` (kept current by refresh while
 * it shows the hard disks: verifier #41). */
function itemFill(slot) {
  const body = $("item-body");
  const f = files[slot];
  const rows = [];
  const act = (label, fn, cls) => ui.button(label, async () => { await fn(); itemWindow(slot); }, cls);
  if (slot === "rom") {
    ui.setText($("item-title"), "ROM");
    rows.push(ui.el("p", {}, ui.t(f ? `${f.name}, ${f.bytes.length / 1024}K` : "Palimpsest, built in")));
    if (!f) {
      rows.push(ui.el("p", {}, ui.t("For Apple's ROM 01 or 03 you need your own dump;")),
        ui.el("p", {}, ui.t("it stays in this browser. Where to find one:")),
        ui.el("p", {}, ui.el("a", { href: "#", class: "linkish", onclick: (e) => { e.preventDefault(); show("links"); } }, ui.t("Where to Get ROMs and Software"))));
    }
    rows.push(ui.el("div", { class: "buttons" }, f ? act("Use Palimpsest", () => trash("rom")) : null, act("Choose ROM...", async () => load("rom", await pick(".bin,.rom,*")), "default")));
  } else if (slot === "hd") {
    ui.setText($("item-title"), "Hard Disks");
    const ids = hd.attached(files);
    if (!ids.length) rows.push(ui.el("p", {}, ui.t("None: drop a hard disk image here (.hda, .hdv, .po, .2mg),")), ui.el("p", {}, ui.t("or make a blank one.")));
    for (const id of ids) {
      const g = files[hd.slotFor(id)];
      rows.push(ui.el("p", {}, ui.t(`ID ${id}: ${g.name}, ${(g.bytes.length / 1_048_576).toFixed(1)} MB ${hd.words(g.format)}`)),
        ui.el("div", { class: "buttons" }, act("Remove", () => removeHd(id)), act("Save a Copy", () => saveHd(id))));
      rows[rows.length - 2].prepend(ui.el("span", { class: "led", "data-hdled": String(id), "aria-hidden": "true" }));
    }
    // #54.1: what waits for the restart; a disk coming off stays saveable.
    const waiting = hd.changes(files, live);
    for (const c of waiting) {
      rows.push(ui.el("p", { class: "note hd-waiting" }, ui.t(hd.changeWords(c))));
      if (c.now && !c.next) rows.push(ui.el("div", { class: "buttons" }, act(`Save a Copy of ${c.now.name}`, () => saveHd(c.id, c.now))));
    }
    if (waiting.length) rows.push(ui.el("div", { class: "buttons" }, act("Restart Now", () => restartForHd(), "default")));
    rows.push(ui.el("p", {}, ui.t("Apple II SCSI Card, slot 7. Its ROM:")),
      ui.el("p", {}, ui.t(files.scsirom ? files.scsirom.name : "not chosen (341-0437-A, 16K)")));
    rows.push(ui.el("p", { class: "note" }, ui.t("GS/OS needs Apple's SCSI drivers")), ui.el("p", { class: "note" }, ui.t("on its startup disk; ProDOS 8 doesn't.")));
    rows.push(ui.el("div", { class: "buttons" }, act("Choose SCSI ROM...", async () => chooseScsiRom(await pick(".bin,.rom,*")))),
      ui.el("div", { class: "buttons" }, act("New Blank...", () => newBlankHd()),
        hd.freeId(files) !== null ? act("Attach...", async () => attachHd(await pick(".hda,.hdv,.po,.2mg,.2img,.img,*")), "default") : null));
  } else if (slot === "monitor") {
    ui.setText($("item-title"), "Monitor");
    rows.push(...CAT.monitors.map((m) => ui.radio("mon-win", monitorLabel(m), S.monitor === m[0], () => setLook({ monitor: m[0] }))));
    rows.push(ui.el("div", { class: "buttons" }, ui.button("More...", () => preferences(), "default")));
  } else {
    const d = slot === "disk0" ? 0 : 1;
    ui.setText($("item-title"), `Disk ${d + 1}`);
    rows.push(ui.el("p", {}, ui.t(f ? `${f.name}, ${Math.round(f.bytes.length / 1024)}K` : "Empty: drop a disk image here,")));
    if (!f) rows.push(ui.el("p", {}, ui.t("or choose one (.po, .2mg, .dsk, .do).")));
    rows.push(ui.el("div", { class: "buttons" },
      f ? act("Eject", () => eject(d)) : null, f ? act("Save a Copy", () => saveDisk(d)) : null, act("New Blank...", () => newBlankDisk(d)),
      act(f ? "Other Disk..." : "Choose Disk...", async () => load(slot, await pick(".po,.2mg,.2img,.dsk,.do,.hdv,*")), "default")));
  }
  body.replaceChildren(...rows);
  ledsShown = -1; // the window's lamps are new: show the lights again
}

// ---------- Activity lights (crate::leds) --------------------------------

// The bits, from the core. Each display tick shows the lights lit in any
// frame it ran; nothing changes in the page while they don't. The info
// bar's row is the desktop's (the core's Leds::lamps): a lamp a present
// drive, the Hayes panel with the modem on; nothing present, nothing.
const LED = JSON.parse(led_layout());
let lampsKey = "";

function showLeds(l) {
  if (l === ledsShown) return;
  ledsShown = l;
  ledsSeen |= l;
  for (const d of [0, 1]) {
    const icon = $(`icon-disk${d}`);
    icon.classList.toggle("lit525", !!(l & LED.disk525[d]));
    icon.classList.toggle("lit35", !!(l & LED.disk35[d]));
  }
  $("icon-hd").classList.toggle("lit", !!((l >> LED.hd_shift) & 0x7F));
  for (const el of document.querySelectorAll("[data-hdled]")) el.classList.toggle("lit", !!((l >> (LED.hd_shift + Number(el.dataset.hdled))) & 1));
  showLamps(emu ? JSON.parse(emu.lamps(l)) : []);
}

/** The info bar's lamp row: rebuilt when what's present changes. */
function showLamps(row) {
  const bar = $("lamps");
  const key = row.map((x) => x.label).join(" ");
  if (key !== lampsKey) {
    lampsKey = key;
    bar.replaceChildren(...row.map((x) => ui.el("span", { class: "lamp", "data-lamp": x.label }, ui.el("span", { class: "led", "aria-hidden": "true" }), ui.t(x.label))));
  }
  row.forEach((x, i) => {
    const led = bar.children[i].firstChild;
    led.classList.toggle("lit", x.lit);
    led.style.background = x.lit ? x.color : x.dark;
  });
}

// ---------- The board editor --------------------------------------------

const newSeed = () => Math.floor(Math.random() * 2 ** 32);
const boardTitle = (p) => p.name || (p.seed != null ? `Board #${p.seed}` : "Custom Board");

/** A fault on `part` with every field at its first value. */
function blankFault(part, contact = "thermal", strength = 1) {
  const k = BOARD.parts.find((x) => x.part === part);
  const f = { part };
  for (const fld of k.fields) f[fld.name] = fld.choices ? fld.choices[0] : 0;
  return Object.assign(f, { strength, contact });
}

/** Healthy or broken; roll, import, export; each fault's part, pin, contact
 * and strength. As the desktop launcher's Board row, applied at power on. */
async function boardEditor() {
  let draft = files.board ? JSON.parse(files.board.text) : null;
  let shown = !!S.boardShown;
  const result = await ui.dialog((inner, done) => {
    const body = ui.el("div");
    const edited = () => { if (draft) delete draft.seed; };
    const describe = () => { try { return JSON.parse(board_describe(JSON.stringify(draft))); } catch (e) { return draft.faults.map(() => String(e)); } };
    const draw = () => {
      const rows = [
        ui.radio("board-kind", "Stock: nothing wrong with it", !draft, () => { draft = null; draw(); }),
        ui.radio("board-kind", "Broken: cracked joints and failing parts", !!draft, () => { draft = JSON.parse(board_random(newSeed())); draw(); }),
      ];
      if (draft) {
        const name = ui.el("input", { type: "text", maxlength: 40, spellcheck: "false", placeholder: "twin name (optional)", "aria-label": "Twin name", value: draft.name ?? "" });
        name.addEventListener("input", () => { if (name.value.trim()) draft.name = name.value.trim(); else delete draft.name; });
        rows.push(ui.el("div", { class: "row" },
          ui.button("Roll Random", () => { draft = JSON.parse(board_random(newSeed())); draw(); }),
          ui.button("Import Twin...", async () => {
            const f = await pick(".json");
            if (!f) return;
            try { const text = await f.text(); board_describe(text); draft = JSON.parse(text); shown = true; draw(); }
            catch (e) { body.append(ui.el("p", { class: "note" }, ui.t(`Not a board profile: ${e}`))); }
          }),
          ui.button("Export Twin...", () => download(`${(draft.name || "board").replace(/[^\w.-]+/g, "_")}.json`, new TextEncoder().encode(JSON.stringify(draft, null, 2)))),
        ), name, ui.check("Show the faults (off: diagnose it yourself)", shown, (on) => { shown = on; draw(); }));
        if (!shown) {
          rows.push(ui.el("p", { class: "note" }, ui.t(`${draft.faults.length} fault${draft.faults.length === 1 ? "" : "s"} hidden${draft.seed != null ? `, rolled from seed ${draft.seed}` : ""}`)));
        } else {
          const where = describe();
          rows.push(ui.el("div", { class: "faults" }, draft.faults.map((f, i) => faultEditor(f, where[i], (next) => {
            if (next === null) draft.faults.splice(i, 1); else draft.faults[i] = next;
            edited();
            draw();
          }))));
          rows.push(ui.el("div", { class: "row" }, ui.button("Add Fault", () => { draft.faults.push(blankFault("slow_ra")); edited(); draw(); })));
        }
      }
      body.replaceChildren(...rows);
    };
    draw();
    inner.append(ui.el("h2", {}, ui.t("Board", "b")), body,
      ui.el("p", { class: "note" }, ui.t(emu ? "Board changes take effect at the next power on." : "")),
      ui.el("div", { class: "buttons" }, ui.button("Cancel", () => done(undefined)), ui.button("Accept", () => done({ draft, shown }), "default")));
    return { cancelValue: undefined };
  });
  if (!result) return;
  S.boardShown = result.shown;
  save();
  if (!result.draft) { if (files.board) trash("board"); return; }
  const text = JSON.stringify(result.draft, null, 2);
  try { board_describe(text); } catch (e) { await ui.alertBox("That board won't load", String(e)); return; }
  files.board = { name: `${boardTitle(result.draft)}.json`, text, title: boardTitle(result.draft) };
  if (S.remember) store.putFile("board", files.board);
  refresh();
  if (emu) note("The new board is used at the next power on.");
}

/** One fault's row: part, its fields, contact, strength, remove; where it is. */
function faultEditor(f, where, change) {
  const kind = BOARD.parts.find((k) => k.part === f.part);
  const set = (field, v) => change({ ...f, [field]: v });
  const fields = kind.fields.map((fld) => {
    const opts = fld.choices ? fld.choices.map((c) => [c, c]) : Array.from({ length: fld.max + 1 }, (_, n) => [n, `${fld.label}${/[a-z]$/.test(fld.label) ? " " : ""}${n}`]);
    return ui.popup(opts, f[fld.name], (v) => set(fld.name, v), `${kind.label} ${fld.label || fld.name}`);
  });
  if (!kind.fields.length) fields.push(ui.t("dead"));
  const strength = ui.el("input", { type: "range", min: 0, max: 2, step: 0.05, value: f.strength, "aria-label": "Strength" });
  const level = ui.t(Number(f.strength).toFixed(2));
  strength.addEventListener("input", () => { f.strength = Number(strength.value); ui.setText(level, f.strength.toFixed(2)); });
  strength.addEventListener("change", () => change({ ...f, strength: Number(strength.value) }));
  return ui.el("div", { class: "fault" },
    ui.el("div", { class: "row" },
      ui.popup(BOARD.parts.map((k) => [k.part, k.label]), f.part, (p) => change(blankFault(p, f.contact, f.strength)), "Part"),
      fields,
      ui.popup(BOARD.contacts.map((c) => [c, c.replace(/^./, (x) => x.toUpperCase())]), f.contact ?? "thermal", (v) => set("contact", v), "Contact"),
      strength, level,
      ui.button("Remove", () => change(null), "small")),
    ui.el("p", { class: "where note" }, ui.t(where ?? "")));
}

// ---------- Pythia, the AI card ------------------------------------------

// The visitor's endpoint, model and parameters (no key: pythia.js keeps
// that), this tab's runs, and the model calls in flight.
// ---- The modem (modem.js): off at every visit; the relay URL is saved,
// the token only if the visitor asks.
const MODEM = { on: false, relay: modem.loadRelay(), deny: "" };
const relayToken = new modem.Token();
const link = new modem.ModemLink(() => MODEM.relay, () => relayToken.value);

/** Once a frame: the modem's sockets, and its log lines to the Modem Log
 *  window (Machine > Modem Log), never across the info bar (Maddy,
 *  2026-10-25: the site a call opened, flashing in the bar, distracted). */
const MODEM_LOG_LINES = 200;
function modemTick() {
  link.tick(() => emu);
  const log = $("modem-log");
  let added = false;
  for (const line of emu.modem_notes().split("\n")) {
    if (!line) continue;
    log.append(ui.el("div", { class: "line" }, ui.t(line)));
    added = true;
  }
  if (!added) return;
  while (log.childElementCount > MODEM_LOG_LINES) log.firstElementChild.remove();
  log.scrollTop = log.scrollHeight;
}

/** The modem's log, a line a call: where it went (the address reached),
 *  how it went, the bytes each way (mailbox #9 R1). This visit only. */
function modemCalls() {
  const calls = emu ? JSON.parse(emu.modem_log()) : [];
  if (!calls.length) return [ui.el("p", { class: "note" }, ui.t(emu ? "None yet." : "The machine is off."))];
  return calls.slice(-12).map((c) => ui.el("p", { class: "note" }, ui.t(modem.callLine(c))));
}

/** A pinned certificate (a self-signed server): for tls:// calls to that
 *  host name, exactly this certificate and nothing else; the machine's
 *  setting, not the guest's, until it's powered off (never saved). */
function pinForm() {
  const host = textField("Host", "", { placeholder: "bbs.example.org" });
  const pem = ui.el("textarea", { rows: "4", spellcheck: "false", "aria-label": "Certificate (PEM)", placeholder: "-----BEGIN CERTIFICATE-----" });
  const said = ui.el("p", { class: "note" });
  const pin = () => {
    if (!emu) return ui.setText(said, "Power the machine on first.");
    try {
      emu.modem_pin(host.input.value, pem.value);
      ui.setText(said, `Pinned for ${host.input.value.trim()}, until power off.`);
      pem.value = "";
    } catch (e) { ui.setText(said, String(e)); }
  };
  return ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Pin a certificate")), host.row, pem, ui.el("div", { class: "row" }, ui.button("Pin", pin)), said);
}

/** Modem on or off, the relay and its token, and a test of both. */
async function modemSettings() {
  const d = { on: MODEM.on, relay: MODEM.relay, deny: MODEM.deny };
  await ui.dialog((inner, done) => {
    const url = textField("Relay", d.relay, { placeholder: modem.DEFAULT_RELAY });
    const deny = textField("Refuse", d.deny, { placeholder: "e.g. 100.64.0.0/10" });
    const tok = textField("Token", "", { type: "password", autocomplete: "new-password", placeholder: relayToken.value ? "(kept)" : "from the launcher's Web relay" });
    const status = ui.el("p", { class: "note" });
    const problem = ui.el("p", { class: "note problem" });
    const typed = () => tok.input.value.trim() || relayToken.value;
    // A click, so the browser's local-network prompt has a reason to show.
    const test = async () => {
      ui.setText(status, "Testing...");
      const why = await link.probe(url.input.value, typed());
      ui.setText(status, why ? `Not working: ${why}.` : "The relay answers, and takes the token.");
    };
    const accept = () => {
      const p = modem.relayProblem(url.input.value);
      if (p) { ui.setText(problem, p); return; }
      d.relay = url.input.value.trim();
      d.deny = deny.input.value.trim();
      if (emu) { try { emu.modem_deny(d.deny); } catch (e) { ui.setText(problem, String(e)); return; } }
      if (tok.input.value.trim()) relayToken.set(tok.input.value);
      done(d);
    };
    inner.append(
      ui.el("h2", {}, ui.t("Modem", "b")),
      ui.check("Modem on the modem port (this visit only)", d.on, (on) => { d.on = on; }),
      ui.el("p", { class: "note" }, ui.t("Programs on this machine, an agent's included, can then reach this computer, your LAN and your tailnet, as well as the internet. TCP goes through your relay; wss:// services directly.")),
      url.row, tok.row, deny.row,
      ui.el("p", { class: "note" }, ui.t("Refuse: addresses the modem must never dial, ip[/prefix][:port], comma-separated; this visit only. Entries match addresses: this computer takes both 127.0.0.1 and ::1. Empty: anything reachable.")),
      ui.el("p", { class: "note" }, ui.t("The token is kept for this visit only, never stored.")),
      ui.el("div", { class: "row" }, ui.button("Test Relay", test)),
      status, problem,
      pinForm(),
      ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Calls this visit")), ...modemCalls()),
      ui.el("div", { class: "buttons" }, ui.button("Cancel", () => done(null)), ui.button("Save", accept, "default")),
    );
    return { cancelValue: null };
  }).then((saved) => {
    if (!saved) return;
    MODEM.relay = saved.relay;
    MODEM.deny = saved.deny;
    if (saved.on !== MODEM.on) {
      MODEM.on = saved.on;
      if (!MODEM.on) link.closeAll();
      emu?.set_modem(MODEM.on);
      note(MODEM.on ? "Modem on: ATDT host:port on the modem port." : "Modem off.");
    }
  });
}

const PY = pythia.loadSettings();
const ring = new pythia.Keyring();
const runs = new pythia.Runs();
const caller = new pythia.Caller(ring, () => PY);
const pythiaSetUp = () => localStorage.getItem(pythia.SETTINGS_STORE) !== null;
const PYTHIA_LINES = 200;
const MARK = { thought: "?", action: ">", problem: "!", end: "*", info: "-", state: " " };

/** The status line while a conversation's turn is the user's. */
const YOUR_TURN = "Your turn: try it, then reply below (or Resume)";

/** Once a frame: the calls the core wants, its new lines, the log. */
function pythiaTick() {
  emu.set_wall_clock(Date.now() / 1000);
  caller.tick(() => emu);
  pythiaDrain();
}

function pythiaDrain() {
  const log = $("pythia-log");
  const lines = JSON.parse(emu.agent_log());
  for (const [kind, text] of lines) {
    for (const l of String(text).split("\n")) {
      log.append(ui.el("div", { class: `line k-${kind}` }, ui.el("span", { class: "k" }, ui.t(MARK[kind] ?? " ")), ui.t(l)));
    }
  }
  while (log.childElementCount > PYTHIA_LINES) log.firstElementChild.remove();
  if (lines.length) log.scrollTop = log.scrollHeight;
  runs.add(emu.agent_jsonl());
  const running = emu.agent_running();
  ui.setText($("pythia-status"), running ? "The agent is running" : emu.agent_status() || "No agent running");
  ui.setText($("pythia-runs"), runs.count() ? `${runs.count()} run${runs.count() === 1 ? "" : "s"} logged` : "");
  $("btn-kill").disabled = !running;
  // Talking to it, and taking over (design P7), while it runs. A session
  // is a conversation: done hands the machine back ("yours") until Say or
  // Resume gives it back, or End ends it (Maddy, 2026-10-18).
  const control = running ? emu.agent_control() : "";
  $("pythia-say").disabled = !running;
  $("pythia-say").placeholder = control === "yours" ? "Reply to the agent; Return sends it and resumes" : "Say to the running agent; Return sends";
  $("btn-take").disabled = !running;
  $("btn-end").disabled = !running;
  ui.setText($("btn-take").querySelector(".t"), control ? "Resume" : "Take Over");
  if (control === "yours") ui.setText($("pythia-status"), YOUR_TURN);
  else if (control === "held") ui.setText($("pythia-status"), "You have the machine: Resume hands it back");
  else if (control === "asked") ui.setText($("pythia-status"), "Taking over after the agent's step...");
  $("btn-save-runs").disabled = !runs.count();
}

/** Before the machine goes: KILL a running agent (its run ends and is
 *  logged), keep its lines, and drop the calls in flight. */
function pythiaStop() {
  if (!emu || !card) return;
  emu.agent_kill();
  pythiaDrain();
  caller.abortAll();
}

// The user's words to the running agent: Return sends them (design P7).
$("pythia-say").addEventListener("keydown", (e) => {
  if (e.key !== "Enter") return;
  e.preventDefault();
  if (emu?.agent_say(e.target.value)) { e.target.value = ""; pythiaDrain(); }
});

function pythiaKill() {
  if (!emu || !card || !emu.agent_running()) return;
  emu.agent_kill();
  caller.abortAll(); // in the same handler: no call outlives a KILL (review #4.1)
  pythiaDrain();
}

// Leaving the page (a reload, a stray F5 off the screen) asks first while
// runs aren't saved or an agent is running: the runs live only in this tab;
// and while a hard disk has changes (reviewer #40.2: they'd be lost, and a
// remembered copy would quietly stay at its old bytes).
addEventListener("beforeunload", (e) => {
  if (emu && card) pythiaDrain();
  if (runs.unsaved() || emu?.agent_running?.() || hd.IDS.some((id) => live?.[id] && emu?.hd_dirty(id))) e.preventDefault();
});

function pythiaSave() {
  if (emu && card) pythiaDrain();
  if (!runs.count()) return note("No runs logged yet.");
  download(pythia.runsFileName(), new TextEncoder().encode(runs.text()));
  runs.markSaved();
}

/** A text field, labelled. */
function textField(label, value, attrs = {}) {
  const input = ui.el("input", { type: "text", spellcheck: "false", autocomplete: "off", autocapitalize: "off", value, "aria-label": label, ...attrs });
  return { input, row: ui.el("div", { class: "field" }, ui.el("span", { class: "label" }, ui.t(label)), input) };
}

/** Endpoint, key, model and parameters; saved on this device (no key). */
async function pythiaSettings() {
  const d = structuredClone(PY);
  // A window on desktops (it moves and resizes, beside the machine); the
  // modal dialog on phones.
  const form = phone() ? (b) => ui.dialog(b) : (b) => ui.windowForm($("win-psettings"), b, { x: 48, y: 40 });
  const saved = await form((inner, done) => {
    const url = textField("URL", d.endpoint);
    const model = textField("Model", d.model);
    const key = textField("API key", "", { type: "password", placeholder: pythia.keyHint(ring, d.endpoint), autocomplete: "new-password" });
    // A key typed for one endpoint is never saved with another: a change of
    // origin (the preset or the URL) clears the field.
    let shown = d.endpoint;
    const retargeted = () => {
      if (!pythia.sameOrigin(shown, url.input.value)) key.input.value = "";
      shown = url.input.value;
      key.input.placeholder = pythia.keyHint(ring, shown);
    };
    url.input.addEventListener("input", retargeted);
    let remember = ring.remembered();
    const preset = ui.popup([["openrouter", "OpenRouter"], ["custom", "Custom URL..."]], d.preset, (v) => {
      d.preset = v;
      if (v === "openrouter") { url.input.value = pythia.OPENROUTER.url; if (!model.input.value.trim()) model.input.value = pythia.OPENROUTER.model; }
      url.input.readOnly = v === "openrouter";
      retargeted();
      if (v === "custom") url.input.focus();
    }, "Endpoint");
    url.input.readOnly = d.preset === "openrouter";
    const problem = ui.el("p", { class: "note problem" });
    const params = Object.entries({ temperature: "Temperature (0-2)", top_p: "Top P (0-1)", max_tokens: "Max tokens per call", seed: "Seed" }).map(([k, label]) => {
      const p = d.params[k];
      const input = ui.el("input", { type: "text", inputmode: "decimal", value: p.value, "aria-label": label, class: "num" });
      input.disabled = !p.on;
      input.addEventListener("input", () => { p.value = input.value; });
      return ui.el("div", { class: "row" }, ui.check(label, p.on, (on) => { p.on = on; input.disabled = !on; }), input);
    });
    const steps = textField("Step limit", String(d.maxSteps), { inputmode: "numeric" });
    const context = textField("Context size (tokens)", String(d.contextTokens), { inputmode: "numeric" });
    const user = textField("Your name in its history", d.user, { placeholder: "User" });
    const reasoning = ui.popup([["", "Model default"], ["low", "Low"], ["medium", "Medium"], ["high", "High"]], d.reasoning, (v) => { d.reasoning = v; }, "Reasoning effort");
    const accept = () => {
      const e = pythia.endpointProblem(url.input.value);
      if (e) { ui.setText(problem, e); return; }
      Object.assign(d, { endpoint: url.input.value.trim(), model: model.input.value.trim(), maxSteps: Number(steps.input.value) || 80,
        contextTokens: Number(context.input.value) || 32000, user: user.input.value.trim() });
      ring.retarget(d.endpoint);
      if (key.input.value.trim()) ring.set(key.input.value, d.endpoint, remember);
      else if (ring.keyFor(d.endpoint)) ring.set(ring.keyFor(d.endpoint), d.endpoint, remember);
      key.input.value = "";
      done(d);
    };
    inner.append(
      ...(phone() ? [ui.el("h2", {}, ui.t("Pythia Settings", "b"))] : []),
      ui.el("div", { class: "cols pythia-cols" },
        ui.el("div", {},
          ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Endpoint")), ui.el("div", { class: "row" }, preset), url.row, model.row,
            ui.el("p", { class: "note" }, ui.t("Any OpenAI-compatible API. A local server must allow this page (Help, Pythia Endpoints)."))),
          ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Key")), key.row,
            ui.check("Remember on this device", remember, (on) => { remember = on; }),
            ui.el("p", { class: "note" }, ui.t("Stored unencrypted in this browser. It goes to this endpoint only.")),
            ui.el("div", { class: "row" }, ui.button("Forget Key", () => { ring.forget(); remember = false; key.input.placeholder = pythia.keyHint(ring, url.input.value); note("Key forgotten."); })))),
        ui.el("div", {},
          ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Parameters (off: the provider's)")), params),
          ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Agent")), ui.el("div", { class: "row" }, ui.t("Reasoning"), reasoning), steps.row, context.row,
            ui.el("p", { class: "note" }, ui.t("What the agent sees each turn: the model's window less Max tokens.")), user.row))),
      problem,
      ui.el("div", { class: "buttons" }, ui.button("Cancel", () => done(null)), ui.button("Save", accept, "default")),
    );
    return { cancelValue: null };
  });
  if (!saved) return false;
  Object.assign(PY, saved);
  pythia.saveSettings(PY);
  if (emu && !card) note("Pythia goes in at the next power on.");
  return true;
}

/** Target and goal, then the run: the card is in from power on, so a
 *  machine without it restarts first. */
async function pythiaRun(opts = {}) {
  if (!pythiaSetUp() && !(await pythiaSettings())) return;
  if (emu?.agent_running()) return ui.alertBox("An agent is running", "KILL it first (F5, or the Pythia window).");
  const go = await ui.dialog((inner, done) => {
    const goal = textField("Goal", opts.goal ?? PY.goal, { placeholder: "print the first ten squares" });
    let target = opts.target ?? PY.target;
    const apple = !!files.rom;
    if (!apple) target = "palimpsest";
    inner.append(
      ui.el("h2", {}, ui.t("Run Agent", "b")),
      ui.el("fieldset", {}, ui.el("legend", {}, ui.t("Target")),
        ui.radio("pythia-target", "Palimpsest's Threadsnake (built in)", target === "palimpsest", () => { target = "palimpsest"; }),
        ui.el("p", { class: "note" }, ui.t("Full control: its code runs unchecked. KILL and the audit log stay.")),
        ui.radio("pythia-target", apple ? "Applesoft BASIC (your ROM)" : "Applesoft BASIC (choose Apple's ROM 01 first)", target === "applesoft", () => { if (apple) target = "applesoft"; })),
      goal.row,
      ui.el("p", { class: "note" }, ui.t(`${PY.model} at ${new URL(PY.endpoint).host}; each step is a paid call there.`)),
      ui.el("div", { class: "buttons" }, ui.button("Cancel", () => done(null)), ui.button("Run", () => done({ target, goal: goal.input.value.trim() }), "default")),
    );
    return { cancelValue: null, defaultValue: () => ({ target, goal: goal.input.value.trim() }) };
  });
  if (!go || !go.goal) return;
  Object.assign(PY, go);
  pythia.saveSettings(PY);
  if (emu && !card) {
    const v = await ui.ask("Restart the machine?", ["Pythia's card goes in at power on."], [["Cancel", false], ["Restart", true]]);
    if (!v) return;
    await powerOff();
    if (emu) return;
  }
  if (!emu) await powerOn();
  if (!emu) return;
  try {
    emu.set_wall_clock(Date.now() / 1000); // a machine just powered on hasn't read the clock yet
    emu.agent_start(go.target, go.goal, pythia.coreConfig(PY));
  } catch (e) {
    return ui.alertBox("The agent won't start", String(e));
  }
  pythiaDrain();
  show("pythia");
}

// ---------- Actions -----------------------------------------------------

function show(name) { ui.openWindow($(`win-${name}`), { x: 80 + Math.random() * 60, y: 50 + Math.random() * 40 }); }

async function action(act) {
  switch (act) {
    case "about": case "links": case "keys": return show(act);
    case "open-disk-0": return load("disk0", await pick(".po,.2mg,.2img,.dsk,.do,*"));
    case "open-disk-1": return load("disk1", await pick(".po,.2mg,.2img,.dsk,.do,*"));
    case "blank-disk-0": return newBlankDisk(0);
    case "blank-disk-1": return newBlankDisk(1);
    case "library": return libraryWindow();
    case "window-reset": return resetWindow();
    case "open-rom": return load("rom", await pick(".bin,.rom,*"));
    case "open-hd": return attachHd(await pick(".hda,.hdv,.po,.2mg,.2img,.img,*"));
    case "blank-hd": return newBlankHd();
    case "open-scsi-rom": return chooseScsiRom(await pick(".bin,.rom,*"));
    case "hard-disks": return itemWindow("hd");
    case "open-board": return load("board", await pick(".json"));
    case "save-disk-0": return saveDisk(0);
    case "save-disk-1": return saveDisk(1);
    case "eject-0": return eject(0);
    case "eject-1": return eject(1);
    case "forget": return forget();
    case "power": return emu ? powerOff() : powerOn();
    case "reset": return chord.bits() ? chordReset() : emu?.reset();
    case "self-test": return emu?.self_test();
    case "joystick": S.joystick = !S.joystick; save(); return note(S.joystick ? "Joystick: arrows, Open-Apple, Option" : "Joystick off");
    case "capture": if (!emu) return; return document.pointerLockElement ? document.exitPointerLock() : canvas.requestPointerLock();
    case "fullscreen": if (!emu) return; return document.fullscreenElement ? document.exitFullscreen() : $("screen").requestFullscreen().then(() => canvas.focus());
    case "cycle-monitor": return setLook({ monitor: cycle(CAT.monitors, S.monitor) });
    case "cycle-age": return setLook({ age: cycle(CAT.ages, S.age) });
    case "prefs": return preferences();
    case "modem": return modemSettings();
    case "modem-log": return show("modemlog");
    case "tutorial": return tutorial();
    case "manual": return openManual();
    case "coach": return coachOpen();
    case "pythia-settings": return pythiaSettings();
    case "pythia-run": return pythiaRun();
    case "pythia-kill": return pythiaKill();
    case "pythia-take":
      if (!emu?.agent_running()) return;
      // On the user's turn, Resume gives the machine back with no words: go on.
      if (emu.agent_control() === "yours") emu.agent_resume(); else emu.agent_take_over(emu.agent_control() === "");
      pythiaDrain();
      return;
    case "pythia-end": if (emu?.agent_running()) { emu.agent_end_session(); pythiaDrain(); } return;
    case "pythia-log": return show("pythia");
    case "pythia-save": return pythiaSave();
    case "pythia-help": return show("pythia-help");
    case "board": return boardEditor();
    default:
      if (act?.startsWith("monitor:")) return setLook({ monitor: act.slice(8) });
  }
}

function beforeMenu(m) {
  if (m.dataset.menu === "monitor") {
    const ul = $("monitor-menu");
    ul.replaceChildren(
      ...CAT.monitors.map((x) => ui.el("li", { "data-act": `monitor:${x[0]}` }, ui.t(`${S.monitor === x[0] ? "* " : "  "}${monitorLabel(x)}`))),
      ui.el("li", { class: "sep" }),
      ui.el("li", { "data-act": "cycle-age" }, ui.t(`Tube: ${CAT.ages.find(([n]) => n === S.age)[1]}`), ui.t("F9", "key")),
      ui.el("li", { "data-act": "prefs" }, ui.t("Faults...")),
    );
  }
  for (const li of m.querySelectorAll("li[data-need]")) {
    const need = li.dataset.need;
    li.classList.toggle("disabled", need === "running" ? !emu : need === "agent" ? !emu?.agent_running?.() || !card : need === "runs" ? !runs.count() : !files[need]);
  }
  const j = m.querySelector('li[data-act="joystick"] .t');
  if (j) ui.setText(j, `${S.joystick ? "* " : ""}Joystick Mode`);
}

// ---------- The desktop -------------------------------------------------

/** Run an action from a button or menu, then give the keys back to the
 * screen: a focused button would keep the arrows from joystick mode. */
async function fromControl(name) {
  await action(name);
  keysToScreen();
}

// Not on a phone: the screen taking focus would close the phone's keyboard.
function keysToScreen() {
  if (emu && !phone() && !document.querySelector("#modal:not(.hidden)")) canvas.focus();
}

ui.initMenus(fromControl, beforeMenu);
ui.initWindows((win) => {
  if (win.id === "win-machine") { if (emu) powerOff(); } else if (win.id === "win-coach") coachEnd(); else win.classList.add("hidden");
  if (win.id === "win-manual") setHash("");
}, (win) => {
  if (win.id === "win-coach") { win.dataset.placed = "user"; return; }
  // A drag of the machine's window: kept on the desktop, and remembered.
  if (win !== machine || phone()) return;
  const r = frame.clampRect(rectOf(), deskBox());
  setRect(r);
  frame.saveRect(storage(), r);
});
for (const b of document.querySelectorAll("#win-machine [data-act], #win-pythia [data-act]")) b.addEventListener("click", () => fromControl(b.dataset.act));
$("power-on").addEventListener("click", powerOn);

for (const icon of document.querySelectorAll(".icon")) {
  const slot = icon.dataset.slot;
  icon.addEventListener("click", () => {
    document.querySelectorAll(".icon.selected").forEach((i) => i.classList.remove("selected"));
    icon.classList.add("selected");
  });
  const open = () => slot === "board" ? boardEditor() : slot === "pythia" ? pythiaSettings() : itemWindow(slot);
  if (slot !== "trash") icon.addEventListener("dblclick", open);
  icon.addEventListener("keydown", (e) => { if (e.key === "Enter" && slot !== "trash") open(); });
  icon.addEventListener("dragstart", (e) => e.dataTransfer.setData("application/x-honeycrisp-slot", slot));
  icon.addEventListener("dragover", (e) => {
    const types = e.dataTransfer.types;
    const ok = types.includes("Files") ? !["trash", "monitor", "pythia"].includes(slot) : slot === "trash" && types.includes("application/x-honeycrisp-slot");
    if (!ok) return;
    e.preventDefault();
    e.stopPropagation();
    icon.classList.add("over");
  });
  icon.addEventListener("dragleave", () => icon.classList.remove("over"));
  icon.addEventListener("drop", (e) => {
    e.preventDefault();
    e.stopPropagation();
    icon.classList.remove("over");
    const from = e.dataTransfer.getData("application/x-honeycrisp-slot");
    if (slot === "trash" && from) return trash(from);
    const f = e.dataTransfer.files[0];
    if (f) load(slot, f);
  });
}

// Files dropped anywhere else go where they look like they belong.
const desk = $("desktop");
desk.addEventListener("dragover", (e) => { if (e.dataTransfer.types.includes("Files")) { e.preventDefault(); desk.classList.add("drop"); } });
desk.addEventListener("dragleave", (e) => { if (e.target === desk) desk.classList.remove("drop"); });
desk.addEventListener("drop", (e) => {
  e.preventDefault();
  desk.classList.remove("drop");
  for (const f of e.dataTransfer.files) load(guess(f), f);
});
desk.addEventListener("pointerdown", (e) => {
  if (e.target === desk) document.querySelectorAll(".icon.selected").forEach((i) => i.classList.remove("selected"));
});

// ---------- Phones ------------------------------------------------------

// Chords without holding anything (softkb.Chord): tap a modifier to arm it
// for the next key (they stack), long-press to lock it; long-press any other
// key to hold it down. Tap again to let go.
const chord = new softkb.Chord();
const MODKEYS = new Set(Object.keys(softkb.MOD));
const HOLD_CODE = { left: "ArrowLeft", right: "ArrowRight", up: "ArrowUp", down: "ArrowDown" };
function paintKeys() {
  for (const b of document.querySelectorAll("#keyrow [data-key]")) {
    const k = b.dataset.key, st = chord.state(k);
    b.classList.toggle("on", MODKEYS.has(k) && st === "once");
    b.classList.toggle("locked", MODKEYS.has(k) ? st === "locked" : chord.held.has(k));
  }
}
/** One keystroke from the key row or the phone's keyboard, queued: the
 * keyboard is a one-byte latch, so a burst (autocomplete, a paste) goes
 * out one key at a time as the guest reads them. The chord's modifiers
 * go with the key, and the one-shot ones let go after it. */
const keys = new softkb.KeyFeeder();
function sendKey(b) {
  if (!emu) return;
  keys.push(b, chord.bits());
  chord.resolve();
  paintKeys();
}
/** The manual's Type It: a whole example, each key waiting as long as the
 * guest takes to read the last (a line may run for seconds), behind
 * anything typed by hand. */
const typed = new softkb.KeyFeeder(Infinity);
function typeText(text) {
  if (!emu) return false;
  for (const ch of text) { const b = ch.charCodeAt(0); if (b === 0x0D || (b >= 0x20 && b < 0x7F)) typed.push(b, 0); }
  keysToScreen();
  return true;
}
function feedKeys() {
  const k = keys.next(emu.key_waiting(), stats.total) ?? (keys.q.length ? null : typed.next(emu.key_waiting(), stats.total));
  if (k) { emu.set_modifiers(mods | k.m); emu.key(k.b); return; }
  const held = keys.latchMods(emu.key_waiting());
  // The latch's key keeps its modifiers until read; else the chord's are held.
  emu.set_modifiers(mods | (held ?? chord.bits()));
}
/** Reset with the chord held through it (Control-Open-Apple-Reset). */
function chordReset() {
  if (!emu) return;
  emu.set_modifiers(mods | chord.bits());
  emu.reset();
  // The ROM reads the modifiers while it resets: let go of the one-shots after.
  setTimeout(() => { chord.resolve(); paintKeys(); }, 600);
}
const field = $("softkb");
softkb.attach(field, sendKey, { ctrl: () => chord.bits() & softkb.MOD.ctrl, used: () => {} });
// A tablet's hardware keys arrive in the field too: the ones that change no text.
const FIELD_KEYS = { Escape: "esc", Tab: "tab", ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down" };
field.addEventListener("keydown", (e) => {
  const k = FIELD_KEYS[e.key];
  if (k) { e.preventDefault(); sendKey(softkb.SPECIAL[k]); }
});
const LONG_MS = 450;
function keyTap(k) {
  if (MODKEYS.has(k)) chord.tap(k);
  else if (chord.held.has(k)) release(k);
  else if (k === "reset") chordReset();
  else sendKey(softkb.SPECIAL[k]);
  paintKeys();
}
function keyLong(k) {
  if (MODKEYS.has(k)) chord.long(k);
  else if (k !== "reset" && chord.holdToggle(k)) {
    if (HOLD_CODE[k]) held.set(HOLD_CODE[k], true); // joystick mode's arrows read these
    sendKey(softkb.SPECIAL[k]);
    emu?.set_keys_down(held.size + chord.held.size);
  }
  paintKeys();
}
function release(k) {
  chord.holdToggle(k);
  if (HOLD_CODE[k]) held.delete(HOLD_CODE[k]);
  emu?.set_keys_down(held.size + chord.held.size);
}
for (const b of document.querySelectorAll("#keyrow [data-key]")) {
  let timer = 0, long = false;
  // pointerdown, kept from taking focus: the phone's keyboard stays up.
  b.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    long = false;
    b.classList.add("pressing");
    timer = setTimeout(() => { long = true; b.classList.remove("pressing"); keyLong(b.dataset.key); }, LONG_MS);
  });
  const end = (fire) => () => {
    clearTimeout(timer);
    b.classList.remove("pressing");
    if (fire && !long) keyTap(b.dataset.key);
    long = true; // one press, one action
  };
  b.addEventListener("pointerup", end(true));
  b.addEventListener("pointercancel", end(false));
  b.addEventListener("contextmenu", (e) => e.preventDefault());
}
$("kb-toggle").addEventListener("click", () => {
  if (document.activeElement === field) field.blur(); else field.focus();
});
// While the phone's keyboard is up the machine's buttons step aside, so the
// screen and the key row share what's left.
field.addEventListener("focus", () => { $("kb-toggle").classList.add("on"); document.body.classList.add("typing"); fit(); });
field.addEventListener("blur", () => { $("kb-toggle").classList.remove("on"); document.body.classList.remove("typing"); setTimeout(fit, 300); });

$("menu-toggle").addEventListener("click", () => {
  const open = $("menubar").classList.toggle("sheet");
  $("menu-toggle").setAttribute("aria-expanded", open);
  if (open) for (const m of document.querySelectorAll("#menubar .menu")) beforeMenu(m);
});
$("menubar").addEventListener("click", (e) => {
  if (e.target.closest("li:not(.sep):not(.disabled)")) $("menubar").classList.remove("sheet");
});
document.addEventListener("pointerdown", (e) => {
  if (!e.target.closest("#menubar")) $("menubar").classList.remove("sheet");
});

/** The phone tutorial: a few steps, Back and Next, Skip any time. */
async function tutorial() {
  let i = 0;
  S.tutorialSeen = true;
  save();
  for (;;) {
    const go = await ui.dialog((inner, done) => {
      const s = STEPS[i], last = i === STEPS.length - 1;
      inner.append(
        ui.el("h2", {}, ui.t(s.title, "b")),
        ...s.lines.map((l) => ui.el("p", {}, ui.t(l))),
        ui.el("p", { class: "note" }, ui.t(`${i + 1} of ${STEPS.length}`)),
        ui.el("div", { class: "buttons" },
          ui.button(i ? "Back" : "Skip", () => done(i ? -1 : null), "spacer"),
          ui.button(last ? "Done" : "Next", () => done(last ? null : 1), "default")),
      );
      return { defaultValue: last ? null : 1, cancelValue: null };
    });
    if (go === null) break;
    i += go;
  }
}

// ---------- Getting Started (Help > Getting Started...) ------------------

/** The coach (coach.js): a panel floating at the desktop's right that reads
 * the page every 250 ms and shows the first step not yet done. It never
 * does a step for the visitor and never takes the machine's front or its
 * keys. Kept only while the page is open: `floor`, the step after the last
 * manual one confirmed, and whether an agent has run since Part 2 began. */
const CO = { floor: 0, timer: 0, ran: false, shown: -1, pointed: null };

/** The Disk Library window as the coach reads it: its own DOM, never the network. */
function coachShelf() {
  const status = $("library-status");
  if ($("win-library").classList.contains("hidden") || !status) return "closed";
  const ids = [...document.querySelectorAll("#library-shelf [data-id]")].map((d) => d.dataset.id);
  if (ids.length) return ids;
  if (status.classList.contains("problem")) return "failed";
  return /^Asking/.test(status.dataset.text ?? "") ? "asking" : [];
}

function coachState() {
  const agentRunning = !!(emu && card && emu.agent_running());
  if (agentRunning && CO.floor >= coach.STEPS.findIndex((s) => s.id === "settings")) CO.ran = true;
  return coach.snapshot({
    shelf: coachShelf(), d0: files.disk0?.name, d1: files.disk1?.name, running: !!emu, shr: !!emu?.shr(), rom: emu ? appleRom : !!files.rom,
    // The key itself never leaves the keyring: only whether there is one.
    pyReady: pythiaSetUp() && !!ring.keyFor(PY.endpoint), agentRunning, control: agentRunning ? emu.agent_control() : "", agentEverRan: CO.ran,
  });
}

/** The last of a step's selectors that is showing: a menu's item once it's
 * open, else its title. */
function coachTarget(step) {
  const els = (step.point ?? []).map((s) => document.querySelector(s)).filter((e) => e && e.getClientRects().length);
  return els.at(-1) ?? null;
}

function coachDraw() {
  const st = coachState(), n = coach.current(CO.floor, st), step = coach.STEPS[n];
  if (n !== CO.shown) {
    CO.shown = n;
    ui.setText($("coach-progress"), coach.progress(n));
    ui.setText($("coach-title"), step.title);
    $("coach-lines").replaceChildren(...step.lines.map((l) => ui.el("p", {}, ui.t(l))));
    const [next, action, end] = ["coach-next", "coach-action", "coach-end"].map($);
    next.hidden = !step.manual;
    if (step.manual) ui.setText(next.querySelector(".t"), step.manual);
    action.hidden = !step.action;
    if (step.action) ui.setText(action.querySelector(".t"), step.action);
    const endLabel = step.end ?? (n === coach.STEPS.length - 1 ? null : "Skip");
    end.hidden = !endLabel;
    if (endLabel) ui.setText(end.querySelector(".t"), endLabel);
  }
  // Ticks, the stuck line and the pointer follow the page on every poll.
  const ticks = coach.ticks(n, st).join("\n");
  if ($("coach-ticks").dataset.lines !== ticks) {
    $("coach-ticks").dataset.lines = ticks;
    $("coach-ticks").replaceChildren(...(ticks ? ticks.split("\n") : []).map((l) => ui.el("p", {}, ui.t(l))));
  }
  const stuck = step.stuck?.(st) ?? "";
  if (($("coach-stuck").dataset.text ?? "") !== stuck) ui.setText($("coach-stuck"), stuck);
  $("coach-stuck").hidden = !stuck;
  const target = coachTarget(step);
  if (target !== CO.pointed) {
    CO.pointed?.classList.remove("coach-point");
    target?.classList.add("coach-point");
    CO.pointed = target;
  }
}

/** Open the coach: the welcome on a first visit, else the first step not done. */
function coachOpen(first = false) {
  const win = $("win-coach");
  CO.floor = first ? 0 : Math.max(CO.floor, 1);
  CO.shown = -1;
  win.classList.remove("hidden");
  if (!win.dataset.placed) { win.dataset.placed = "auto"; coachPlace(); }
  coachDraw();
  clearInterval(CO.timer);
  CO.timer = setInterval(coachDraw, 250);
}

/** Floating at the desktop's right, over the icons (the machine stays the
 * front window), and never over the machine window's info bar (its lamp
 * row): where they'd overlap, it starts below the bar. Placed by the page
 * it follows the machine window as that grows (power on); dragged, it
 * stays where the user put it. */
function coachPlace() {
  const win = $("win-coach");
  if (win.dataset.placed !== "auto" || win.classList.contains("hidden")) return;
  const d = $("desktop").getBoundingClientRect();
  const left = Math.max(0, d.width - win.offsetWidth - 12);
  const bar = document.querySelector("#win-machine .infobar").getBoundingClientRect();
  const overlaps = bar.width > 0 && d.left + left < bar.right && d.left + left + win.offsetWidth > bar.left;
  win.style.left = `${left}px`;
  win.style.top = `${overlaps ? Math.max(16, bar.bottom - d.top + 8) : 16}px`;
}
new ResizeObserver(() => coachPlace()).observe($("win-machine"));

/** Skip, Not Now, Done or the close box: the walkthrough ends; Help brings it back. */
function coachEnd() {
  clearInterval(CO.timer);
  CO.pointed?.classList.remove("coach-point");
  Object.assign(CO, { floor: 0, timer: 0, ran: false, shown: -1, pointed: null });
  $("win-coach").classList.add("hidden");
  coachSeen();
}

function coachSeen() {
  if (!S.coachSeen) { S.coachSeen = true; save(); }
}

/** A coach button, then the keys back to the screen (as fromControl). */
const coachButton = (id, fn) => $(id).addEventListener("click", async () => { coachSeen(); await fn(); keysToScreen(); });
coachButton("coach-next", () => {
  const n = coach.current(CO.floor, coachState());
  if (n === coach.STEPS.length - 1) return coachEnd();
  CO.floor = n + 1;
  if (coach.STEPS[CO.floor].id === "settings") CO.ran = false;
  coachDraw();
});
coachButton("coach-action", () => pythiaRun({ goal: coach.GOAL, target: "palimpsest" }));
coachButton("coach-end", coachEnd);
// A click on the panel's text keeps the keys where they were (the screen).
$("win-coach").addEventListener("mousedown", (e) => { if (!e.target.closest("button")) e.preventDefault(); });

refresh();
applyPhone();
// A phone's first visit starts with the tutorial.
if (phone() && !S.tutorialSeen) tutorial();
ui.openWindow(machine);
// A desktop's first visit offers Getting Started.
if (!phone() && !S.coachSeen) coachOpen(true);
// Remembered files arrive when IndexedDB answers (it may not, in private modes).
if (S.remember) store.loadFiles().then((f) => { if (!emu) { Object.assign(files, f); refresh(); } });

// ---------- The manual ----------------------------------------------------

/** The address bar follows the card shown (#manual/stack/card), so a card
 * can be linked to; the page opens there. */
let hashTimer = 0;
function setHash(h) {
  if (h === null) return;
  // Settled, not per card: Chrome ignores a burst of replaceState calls.
  clearTimeout(hashTimer);
  hashTimer = setTimeout(() => history.replaceState(null, "", h || location.pathname + location.search), h ? 250 : 0);
}
function openManual(where = "") {
  return manual.open({ type: typeText, onMove: setHash }, where);
}
const manualHash = () => { if (location.hash.startsWith("#manual")) openManual(location.hash.replace(/^#manual\/?/, "")); };
addEventListener("hashchange", manualHash);
manualHash();
