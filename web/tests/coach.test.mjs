// The Getting Started coach (web/www/coach.js): steps that finish when the
// page's state says the visitor did them. Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { PARTS, STEPS, GOAL, START, snapshot, current, progress, ticks } from "../www/coach.js";
import { DEFAULT_URL } from "../www/library.js";

const id = (n) => STEPS[n].id;
const at = (name) => STEPS.findIndex((s) => s.id === name);
const DECK = "deck-0.2.0.po", MINES = "minesweeper-0.1.0.po";
const OPEN = ["deck", "minesweeper"];
const PART2 = at("settings");

test("the steps are the design's eleven, in two parts", () => {
  assert.equal(PARTS.length, 2);
  assert.deepEqual(PARTS.map((p) => p.steps.length), [7, 4]);
  assert.deepEqual(STEPS.map((s) => s.id),
    ["welcome", "library", "deck", "mines", "power", "start", "play", "settings", "run", "watch", "harder"]);
  for (const n of ["welcome", "play", "harder"]) assert.ok(STEPS[at(n)].manual, `${n} is manual`);
});

test("a scripted run visits steps 1 to 6 in order", () => {
  const run = [
    {},
    { shelf: "asking" },
    { shelf: OPEN },
    { shelf: OPEN, d0: DECK },
    { shelf: OPEN, d0: DECK, d1: MINES },
    { d0: DECK, d1: MINES, running: true },
    { d0: DECK, d1: MINES, running: true, shr: true },
  ];
  const seen = [];
  for (const src of run) {
    const n = current(1, snapshot(src));
    if (n !== seen.at(-1)) seen.push(n);
  }
  assert.deepEqual(seen.map(id), ["library", "deck", "mines", "power", "start", "play"]);
});

test("both disks in and running fast-forwards to step 5", () => {
  assert.equal(id(current(1, snapshot({ d0: DECK, d1: MINES, running: true }))), "start");
});

test("the welcome waits for Show Me", () => {
  assert.equal(current(0, snapshot({ d0: DECK, d1: MINES, running: true })), 0);
});

test("swapped drives pass steps 2 and 3", () => {
  assert.equal(id(current(1, snapshot({ d0: MINES, d1: DECK }))), "power");
});

test("two of the same disk don't pass step 3", () => {
  assert.equal(id(current(1, snapshot({ shelf: OPEN, d0: DECK, d1: DECK }))), "mines");
});

test("it never goes below the floor", () => {
  const empty = snapshot({});
  for (const floor of [0, 1, PART2]) assert.equal(current(floor, empty), floor);
  // The Run restart turns SHR off; the coach stays in Part 2.
  assert.equal(current(PART2, snapshot({ running: true })), PART2);
});

test("Power Off at step 5 shows step 4", () => {
  assert.equal(id(current(1, snapshot({ d0: DECK, d1: MINES, running: true }))), "start");
  assert.equal(id(current(1, snapshot({ d0: DECK, d1: MINES }))), "power");
});

test("closing the library with only deck in goes back to step 1", () => {
  assert.equal(id(current(1, snapshot({ shelf: OPEN, d0: DECK }))), "mines");
  assert.equal(id(current(1, snapshot({ d0: DECK }))), "library");
});

test("a ROM file holds step 4: Palimpsest has the >>>", () => {
  const st = snapshot({ d0: DECK, d1: MINES, running: true, rom: true });
  assert.equal(id(current(1, st)), "power");
  assert.match(STEPS[at("power")].stuck(st), /ROM icon > Use Palimpsest/);
  assert.equal(STEPS[at("power")].stuck(snapshot({})), "");
});

test("step 9 completes on hand-back and on KILL", () => {
  const ran = { pyReady: true, agentEverRan: true };
  assert.equal(id(current(PART2, snapshot({ ...ran, agentRunning: true }))), "watch");
  assert.equal(id(current(PART2, snapshot({ ...ran, agentRunning: true, control: "yours" }))), "harder");
  assert.equal(id(current(PART2, snapshot(ran))), "harder");
});

test("Part 2 goes settings, run, watch", () => {
  assert.equal(id(current(PART2, snapshot({}))), "settings");
  assert.equal(id(current(PART2, snapshot({ pyReady: true }))), "run");
  assert.equal(id(current(PART2, snapshot({ pyReady: true, agentRunning: true, agentEverRan: true }))), "watch");
});

test("after step 8 the run ending doesn't return to step 8", () => {
  assert.notEqual(id(current(PART2, snapshot({ pyReady: true, agentEverRan: true }))), "run");
});

test("the snapshot is plain booleans and names", () => {
  assert.deepEqual(snapshot({ d0: DECK, running: 1, shr: 0, pyReady: "y", extra: 5 }), {
    shelf: "closed", d0: DECK, d1: "", running: true, shr: false, rom: false,
    pyReady: true, agentRunning: false, control: "", agentEverRan: false,
  });
});

test("the header counts within each part", () => {
  assert.equal(progress(at("deck")), "Part 1 - 2 of 6");
  assert.equal(progress(at("play")), "Part 1 - 6 of 6");
  assert.equal(progress(at("settings")), "Part 2 - 1 of 4");
  assert.equal(progress(0), "");
});

test("ticks list this part's finished steps, naming the drive", () => {
  assert.deepEqual(ticks(at("power"), snapshot({ shelf: OPEN, d0: MINES, d1: DECK })),
    ["* The Disk Library is open", "* deck is in drive 2", "* Minesweeper is in drive 1"]);
  assert.deepEqual(ticks(at("run"), snapshot({ pyReady: true })), ["* Pythia is set up"]);
});

test("steps 2 and 3 say so when the library has no deck or no Minesweeper, or didn't answer", () => {
  const stuck = (n, shelf) => STEPS[at(n)].stuck(snapshot({ shelf }));
  for (const shelf of ["closed", "asking", OPEN]) assert.equal(stuck("deck", shelf), "", String(shelf));
  assert.ok(stuck("deck", ["minesweeper"]).includes(`no deck`) && stuck("deck", ["minesweeper"]).includes(DEFAULT_URL));
  assert.ok(stuck("mines", ["deck"]).includes(`no Minesweeper`) && stuck("mines", ["deck"]).includes(DEFAULT_URL));
  assert.match(stuck("deck", "failed"), /didn't answer/);
  assert.match(stuck("mines", "failed"), /didn't answer/);
});

test("step 5 teaches the start line and the wait", () => {
  const t = STEPS[at("start")].lines.join(" ");
  for (const l of START) assert.ok(t.includes(l), `step 5 doesn't say ${l}`);
  assert.match(t, /about a minute/);
});

test("step 5's start line is U0's measured one (mailbox #8)", () => {
  // PYNAMES maps MINES.PY to MINES, case-sensitively: import mines fails.
  assert.deepEqual(START, ["import MINES", "MINES.main()"]);
});

test("GOAL names MINES.PY, 24 mines and main()", () => {
  for (const want of ["MINES.PY", "MINESWPR", "24", "main()"]) assert.ok(GOAL.includes(want), want);
});

test("every string is printable ASCII and every line at most 160 characters", () => {
  const strings = [GOAL, ...START, ...PARTS.map((p) => p.title)];
  for (const s of STEPS) strings.push(s.title, ...s.lines, s.manual ?? "", s.end ?? "", s.action ?? "");
  for (const t of strings) assert.match(t, /^[\x20-\x7E]*$/, t);
  const sts = [snapshot({ shelf: [] }), snapshot({ shelf: "failed" }), snapshot({ rom: true })];
  for (const s of STEPS) for (const st of sts) if (s.stuck) strings.push(s.stuck(st));
  for (const t of strings) assert.match(t, /^[\x20-\x7E]*$/, t);
  for (const s of STEPS) for (const l of s.lines) assert.ok(l.length <= 160, `too long: ${l}`);
  // GOAL goes in the Run dialog's field, not the panel.
  for (const t of strings.slice(1)) assert.ok(t.length <= 160, `too long: ${t}`);
  for (const s of STEPS) assert.ok(s.title && s.lines.length >= 1 && s.lines.length <= 4, s.id);
});
