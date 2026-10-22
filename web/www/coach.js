// Getting Started: a coach beside the machine that moves on when the page
// says the visitor did the step. Pure: main.js builds the snapshot from
// the page and draws the panel (docs/design/getting-started.md). Plain
// ASCII only, as the pixel font draws it (tests/coach.test.mjs).

// What starts the game, typed at >>>: the disk's PYNAMES names it MINES,
// case-sensitively. The import takes about 50 s; SHR comes on at main()
// (verifier's U0, mailbox #8).
export const START = ["import MINES", "MINES.main()"];

export const GOAL = "Minesweeper is MINES.PY on the MINESWPR disk in drive 2. It uses the deck library on drive 1. " +
  "Make it harder: 24 mines instead of 16. Change the file on the disk, then start it (import it, then main()) so I can play.";

const isDeck = (n) => n.startsWith("deck-");
const isMines = (n) => n.startsWith("minesweeper-");
const deckDrive = (st) => (isDeck(st.d0) ? 1 : isDeck(st.d1) ? 2 : 0);
const minesDrive = (st) => (isDeck(st.d0) && isMines(st.d1) ? 2 : isDeck(st.d1) && isMines(st.d0) ? 1 : 0);
// library.DEFAULT_URL; coach.js imports nothing, so the build stamps it
// from main.js alone (tests pin the two equal).
const DEFAULT_LIBRARY = "https://disks.ontologi.dev/library.json";
const shelfOpen = (st) => st.shelf !== "closed";
const stuckShelf = (id, name) => (st) =>
  st.shelf === "failed" ? "The library didn't answer; its window says why." :
  Array.isArray(st.shelf) && !st.shelf.includes(id) ? `This library has no ${name}: set Library to ${DEFAULT_LIBRARY} and press Load.` : "";

export const PARTS = [
  { title: "Getting Started", steps: [
    { id: "welcome", title: "Getting Started", manual: "Show Me", end: "Not Now", lines: [
      "Put two disks in, power on, and play Minesweeper on a schematic-accurate Apple IIgs; then have an AI change the game.",
    ] },
    { id: "library", title: "The Disk Library", point: ['[data-menu="file"] .title', '[data-act="library"]'], lines: [
      "Open File > Disk Library... It lists disks you can put in the machine's drives.",
    ], done: (st) => shelfOpen(st) || minesDrive(st) > 0, tick: () => "The Disk Library is open" },
    { id: "deck", title: "deck", point: ['[data-id="deck"] button[aria-label$="drive 1"]'], lines: [
      "Find deck, a library of windows and buttons for Threadsnake programs, and click Drive 1.",
    ], stuck: stuckShelf("deck", "deck"), done: (st) => deckDrive(st) > 0, tick: (st) => `deck is in drive ${deckDrive(st)}` },
    { id: "mines", title: "Minesweeper", point: ['[data-id="minesweeper"] button[aria-label$="drive 2"]'], lines: [
      "Find Minesweeper and click Drive 2.",
    ], stuck: stuckShelf("minesweeper", "Minesweeper"), done: (st) => minesDrive(st) > 0, tick: (st) => `Minesweeper is in drive ${minesDrive(st)}` },
    { id: "power", title: "Power On", point: ["#power-on"], lines: [
      "Click Power On. Palimpsest, Honeycrisp's own ROM, starts at a >>> prompt: Threadsnake, a Python for the IIgs.",
    ], stuck: (st) => (st.rom ? "This needs Palimpsest, not an Apple ROM: click the ROM icon > Use Palimpsest." : ""),
    done: (st) => st.running && !st.rom, tick: () => "The machine is on" },
    { id: "start", title: "Start the Game", point: ["#screen"], lines: [
      `Click the screen, type ${START[0]} and press Return. When >>> comes back, type ${START[1]} and Return.`,
      "The import loads deck from disk at the real machine's speed: about a minute, once.",
    ], done: (st) => st.running && st.shr, tick: () => "The game is running" },
    { id: "play", title: "Play", manual: "Teach an AI to Change It", end: "Done", lines: [
      "Click a square to open it. FLAG marks a mine; NEW starts over.",
      "Next, an AI agent can change the game for you.",
    ] },
  ] },
  { title: "Pythia", steps: [
    { id: "settings", title: "Pythia Settings", point: ['[data-menu="pythia"] .title', '[data-act="pythia-settings"]'], lines: [
      "Pythia is an AI agent that drives the machine. Open Pythia > Pythia Settings... and choose OpenRouter.",
      "Paste a key from openrouter.ai/keys and keep the model as given. Each step is a paid call to your account.",
    ], done: (st) => st.pyReady, tick: () => "Pythia is set up" },
    { id: "run", title: "Run the Agent", action: "Run Agent with This Goal", lines: [
      "Click Run Agent with This Goal; the goal is filled in. Run restarts the machine; the disks stay in.",
    ], done: (st) => st.agentRunning || st.agentEverRan, tick: () => "The agent ran" },
    { id: "watch", title: "Watch It Work", point: ["#win-pythia"], lines: [
      "The Pythia window shows each step the agent takes. KILL stops it.",
    ], done: (st) => st.control === "yours" || (st.agentEverRan && !st.agentRunning), tick: () => "The agent is done" },
    { id: "harder", title: "Play the Harder Game", manual: "Done", lines: [
      "Play the harder game. Reply to the agent in Say, or End the session.",
      "File > Save Disk 2 keeps the change.",
    ] },
  ] },
];

export const STEPS = PARTS.flatMap((p) => p.steps);

/** The state the steps read, as plain values; anything missing is off.
 * shelf: the Disk Library window, "closed", "asking", "failed" or the
 * ids it lists. rom: an Apple ROM file is set. */
export function snapshot(src) {
  const shelf = Array.isArray(src.shelf) ? src.shelf.map(String) : ["asking", "failed"].includes(src.shelf) ? src.shelf : "closed";
  return {
    shelf, d0: String(src.d0 ?? ""), d1: String(src.d1 ?? ""),
    running: !!src.running, shr: !!src.shr, rom: !!src.rom,
    pyReady: !!src.pyReady, agentRunning: !!src.agentRunning, control: String(src.control ?? ""), agentEverRan: !!src.agentEverRan,
  };
}

/** The step to show: the first at or after `floor` whose done(st) doesn't
 * hold. Derived on every poll, never stored, so Power Off or a closed
 * library goes back by itself. A manual step has no done(), so the walk
 * stops there; confirming one sets floor to the step after it. */
export function current(floor, st) {
  let n = floor;
  while (n < STEPS.length - 1 && STEPS[n].done?.(st)) n++;
  return n;
}

// The part a step is in, and its place there, counting the welcome out.
function place(cursor) {
  let base = 0;
  for (const [i, p] of PARTS.entries()) {
    if (cursor < base + p.steps.length) {
      const counted = p.steps.filter((s) => s.id !== "welcome");
      return { i, part: p, n: counted.indexOf(STEPS[cursor]) + 1, of: counted.length, base };
    }
    base += p.steps.length;
  }
}

/** "Part 1 - 3 of 6"; nothing on the welcome. */
export function progress(cursor) {
  const { i, n, of } = place(cursor);
  return n ? `Part ${i + 1} - ${n} of ${of}` : "";
}

/** A "* " line for each step finished earlier in this part. */
export function ticks(cursor, st) {
  const { base } = place(cursor);
  return STEPS.slice(base, cursor).filter((s) => s.tick).map((s) => `* ${s.tick(st)}`);
}
