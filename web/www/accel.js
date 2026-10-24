// The accelerator Preference (docs/design/accelerators.md), built from the
// core's catalog (catalog().accel: models, their clocks and caches, the DIP
// switches with their manual defaults). Saved as the spec the core reads:
// "none" or "MODEL:MHZ:CACHE_KB[:SWITCHES]", SWITCHES only those that
// differ from the manual's.

/** A spec as {model, mhz, kb, switches}, or null for no card. */
export function parse(spec, cat) {
  const [kind, mhz, kb, sw] = String(spec ?? "none").split(":");
  const m = cat.models.find((x) => x.name === kind);
  if (!m) return null;
  return { model: m.name, mhz: Number(mhz || m.default_mhz), kb: Number(kb || m.default_kb), switches: sw ? sw.split(",").filter(Boolean) : [] };
}

export const format = (z) => `${z.model}:${z.mhz}:${z.kb}` + (z.switches.length ? `:${z.switches.join(",")}` : "");

/** A catalog switch's state: the manual's default unless the spec names it. */
export function switchOn(z, s) {
  if (z.switches.includes(s.name)) return true;
  if (z.switches.includes(`no${s.name}`)) return false;
  return s.default;
}

/** Set a switch; the spec keeps only the changes, in the catalog's order. */
export function setSwitch(z, cat, name, on) {
  const state = Object.fromEntries(cat.switches.map((s) => [s.name, s.name === name ? on : switchOn(z, s)]));
  z.switches = cat.switches.filter((s) => state[s.name] !== s.default).map((s) => (state[s.name] ? s.name : `no${s.name}`));
}

/** The status line's name for a chosen card, as the core's describe(). */
export function label(z, cat) {
  if (!z) return "";
  const m = cat.models.find((x) => x.name === z.model);
  return [`${m.label} ${z.mhz} MHz ${z.kb}K`, ...z.switches].join(" ");
}

/** What the Preferences show for `z` (or the defaults of the first model
 * when there's no card): each menu's [value, label] choices, and each
 * switch with its state. */
export function controls(cat, z) {
  const m = cat.models.find((x) => x.name === z?.model) ?? cat.models[0];
  const shown = z ?? parse(m.name, cat);
  return {
    models: cat.models.map((x) => [x.name, x.label, x.about]),
    mhz: m.mhz.map((v) => [v, `${v} MHz`]),
    kb: m.cache_kb.map((v) => [v, `${v}K cache`]),
    switches: cat.switches.map((s) => ({ name: s.name, label: s.label, about: s.about, on: switchOn(shown, s) })),
  };
}
