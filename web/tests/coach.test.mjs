// The Getting Started coach (web/www/coach.js): steps that finish when the
// page's state says the visitor did them. Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { PARTS, STEPS, GOAL, START, snapshot, advance, progress, ticks } from "../www/coach.js";

const id = (n) => STEPS[n].id;
const at = (name) => STEPS.findIndex((s) => s.id === name);
const DECK = "deck-0.2.0.po", MINES = "minesweeper-0.1.0.po";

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
    { library: true },
    { library: true, d0: DECK },
    { library: true, d0: DECK, d1: MINES },
    { d0: DECK, d1: MINES, running: true },
    { d0: DECK, d1: MINES, running: true, shr: true },
  ];
  let cur = 1;
  const seen = [cur];
  for (const src of run) {
    const next = advance(cur, snapshot(src));
    if (next !== cur) seen.push(next);
    cur = next;
  }
  assert.deepEqual(seen.map(id), ["library", "deck", "mines", "power", "start", "play"]);
});

test("both disks in and running fast-forwards to step 5", () => {
  assert.equal(id(advance(1, snapshot({ d0: DECK, d1: MINES, running: true }))), "start");
});

test("the welcome waits for Show Me", () => {
  assert.equal(advance(0, snapshot({ d0: DECK, d1: MINES, running: true })), 0);
});

test("swapped drives pass steps 2 and 3", () => {
  assert.equal(id(advance(1, snapshot({ d0: MINES, d1: DECK }))), "power");
});

test("two of the same disk don't pass step 3", () => {
  assert.equal(id(advance(1, snapshot({ library: true, d0: DECK, d1: DECK }))), "mines");
});

test("it never moves back on its own", () => {
  const empty = snapshot({});
  for (let n = 0; n < STEPS.length; n++) assert.equal(advance(n, empty), n);
  // The Run restart turns SHR off; the coach stays in Part 2.
  assert.equal(advance(at("settings"), snapshot({ running: true })), at("settings"));
});

test("step 9 completes on hand-back and on KILL", () => {
  const watch = at("watch");
  assert.equal(advance(watch, snapshot({ pyReady: true, agentRunning: true, agentEverRan: true })), watch);
  assert.equal(id(advance(watch, snapshot({ pyReady: true, agentRunning: true, control: "yours", agentEverRan: true }))), "harder");
  assert.equal(id(advance(watch, snapshot({ pyReady: true, agentEverRan: true }))), "harder");
});

test("Part 2 goes settings, run, watch", () => {
  const s = at("settings");
  assert.equal(id(advance(s, snapshot({ pyReady: true }))), "run");
  assert.equal(id(advance(s, snapshot({ pyReady: true, agentRunning: true, agentEverRan: true }))), "watch");
});

test("the snapshot is plain booleans and names", () => {
  assert.deepEqual(snapshot({ d0: DECK, running: 1, shr: 0, pyReady: "y", extra: 5 }), {
    library: false, d0: DECK, d1: "", running: true, shr: false, shelf: null,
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
  assert.deepEqual(ticks(at("power"), snapshot({ d0: MINES, d1: DECK })),
    ["* The Disk Library is open", "* deck is in drive 2", "* Minesweeper is in drive 1"]);
  assert.deepEqual(ticks(at("run"), snapshot({ pyReady: true })), ["* Pythia is set up"]);
});

test("step 2 says so when the library has no deck or no Minesweeper", () => {
  const warn = (n, shelf) => STEPS[at(n)].warn?.(snapshot({ shelf })) ?? "";
  assert.equal(warn("deck", null), "");
  assert.equal(warn("deck", ["deck", "minesweeper"]), "");
  assert.match(warn("deck", ["minesweeper"]), /no deck.*Load the default/);
  assert.match(warn("mines", ["deck"]), /no Minesweeper.*Load the default/);
});

test("step 5 teaches the start line and the wait", () => {
  const t = STEPS[at("start")].lines.join(" ");
  for (const l of START) assert.ok(t.includes(l), `step 5 doesn't say ${l}`);
  assert.match(t, /half a minute/);
});

test("step 5's start line is U0's measured one", { todo: "waiting on the verifier's U0 entry" }, () => {
  assert.fail("START is a placeholder until U0 posts");
});

test("GOAL names MINES.PY, 24 mines and main()", () => {
  for (const want of ["MINES.PY", "MINESWPR", "24", "main()"]) assert.ok(GOAL.includes(want), want);
});

test("every string is printable ASCII and every line at most 160 characters", () => {
  const strings = [GOAL, ...START, ...PARTS.map((p) => p.title)];
  for (const s of STEPS) strings.push(s.title, ...s.lines, s.manual ?? "", s.end ?? "", s.action ?? "");
  for (const t of strings) assert.match(t, /^[\x20-\x7E]*$/, t);
  for (const s of STEPS) for (const l of s.lines) assert.ok(l.length <= 160, `too long: ${l}`);
  for (const s of STEPS) assert.ok(s.title && s.lines.length >= 1 && s.lines.length <= 4, s.id);
});
