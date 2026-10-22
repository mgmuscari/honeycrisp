// Getting Started: a coach beside the machine that moves on when the page
// says the visitor did the step. Pure: main.js builds the snapshot from
// the page and draws the panel (docs/design/getting-started.md). Plain
// ASCII only, as the pixel font draws it (tests/coach.test.mjs).

// What starts the game, typed at >>> (the verifier's U0 measures it).
// TODO(U0): placeholder until U0 posts.
export const START = ["import mines", "mines.main()"];

export const GOAL = "Minesweeper is MINES.PY on the MINESWPR disk in drive 2. It uses the deck library on drive 1. " +
  "Make it harder: 24 mines instead of 16. Change the file on the disk, then start it (import it, then main()) so I can play.";

const isDeck = (n) => n.startsWith("deck-");
const isMines = (n) => n.startsWith("minesweeper-");
const deckDrive = (st) => (isDeck(st.d0) ? 1 : isDeck(st.d1) ? 2 : 0);
const minesDrive = (st) => (isDeck(st.d0) && isMines(st.d1) ? 2 : isDeck(st.d1) && isMines(st.d0) ? 1 : 0);
const missing = (id, name) => (st) => (st.shelf && !st.shelf.includes(id) ? `This library has no ${name}: Load the default in the Disk Library.` : "");

export const PARTS = [
  { title: "Getting Started", steps: [
    { id: "welcome", title: "Getting Started", manual: "Show Me", end: "Not Now", lines: [
      "Put two disks in, power on, and play Minesweeper on a schematic-accurate Apple IIgs; then have an AI change the game.",
    ] },
    { id: "library", title: "The Disk Library", point: ['[data-menu="file"] .title', '[data-act="library"]'], lines: [
      "Open File > Disk Library... It lists disks you can put in the machine's drives.",
    ], done: (st) => st.library || minesDrive(st) > 0, tick: () => "The Disk Library is open" },
    { id: "deck", title: "deck", point: ['[data-id="deck"] button[aria-label$="drive 1"]'], lines: [
      "Find deck, a library of windows and buttons for Threadsnake programs, and click Drive 1.",
    ], warn: missing("deck", "deck"), done: (st) => deckDrive(st) > 0, tick: (st) => `deck is in drive ${deckDrive(st)}` },
    { id: "mines", title: "Minesweeper", point: ['[data-id="minesweeper"] button[aria-label$="drive 2"]'], lines: [
      "Find Minesweeper and click Drive 2.",
    ], warn: missing("minesweeper", "Minesweeper"), done: (st) => minesDrive(st) > 0, tick: (st) => `Minesweeper is in drive ${minesDrive(st)}` },
    { id: "power", title: "Power On", point: ["#power-on"], lines: [
      "Click Power On. Palimpsest, Honeycrisp's own ROM, starts at a >>> prompt: Threadsnake, a Python for the IIgs.",
    ], done: (st) => st.running, tick: () => "The machine is on" },
    { id: "start", title: "Start the Game", point: ["#screen"], lines: [
      `Click the screen, type ${START[0]} and press Return; then ${START[1]} and Return.`,
      "Deck loads from disk at the real machine's speed: about half a minute, once.",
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
    ], done: (st) => st.agentRunning, tick: () => "The agent is running" },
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

/** The state the steps read, as plain values; anything missing is off. */
export function snapshot(src) {
  return {
    library: !!src.library, d0: String(src.d0 ?? ""), d1: String(src.d1 ?? ""),
    running: !!src.running, shr: !!src.shr, shelf: Array.isArray(src.shelf) ? [...src.shelf] : null,
    pyReady: !!src.pyReady, agentRunning: !!src.agentRunning, control: String(src.control ?? ""), agentEverRan: !!src.agentEverRan,
  };
}

/** The cursor moved past every step whose done(st) holds; never back. A
 * manual step stops it. */
export function advance(cursor, st) {
  while (cursor < STEPS.length - 1 && STEPS[cursor].done?.(st)) cursor++;
  return cursor;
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
