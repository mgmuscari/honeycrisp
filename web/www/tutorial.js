// The phone tutorial: shown on a phone's first visit, and from Help. Each
// line is a paragraph, wrapped to the screen. Plain ASCII only, as the
// pixel font draws it (tests/tutorial.test.mjs).

export const STEPS = [
  { title: "Welcome to Honeycrisp", lines: [
    "A schematic-accurate Apple IIgs, running in your browser.",
    "This shows how to use it on a phone. Skip it any time; Help > Phone Tutorial brings it back.",
  ] },
  { title: "Power On", lines: [
    "Tap Power On. Palimpsest, Honeycrisp's own ROM, starts at a >>> prompt: Threadsnake, a Python for the IIgs.",
    "Sound starts with the machine.",
  ] },
  { title: "Typing", lines: [
    "Tap keyboard to bring up your phone's keyboard. What you type goes to the IIgs; return enters the line.",
    "Try: print(6*7)",
  ] },
  { title: "The Key Row", lines: [
    "The keys your phone lacks: esc, tab, the arrow keys, return, and reset.",
    "ctrl-c stops a running program.",
  ] },
  { title: "Chords", lines: [
    "Tap ctrl, option, open-apple or shift to hold it for the next key. Tap several to make a chord.",
    "Long-press one to lock it; long-press any other key to hold it down. Tap again to let go.",
    "ctrl, open-apple, reset restarts the IIgs.",
  ] },
  { title: "The Mouse", lines: [
    "Tap the screen to click the IIgs mouse there, for programs that use one.",
  ] },
  { title: "Everything Else", lines: [
    "Menu opens the rest: disks and ROMs from your files (they stay on your phone), Preferences, the monitor and tube looks, and Board Faults.",
    "Help > Phone Tutorial shows this again.",
  ] },
];
