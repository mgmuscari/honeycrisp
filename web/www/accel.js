// The accelerator Preference (docs/design/accelerators.md), built from the
// core's catalog (catalog().accel: models, their clocks and caches, the DIP
// switches with their manual defaults). Saved as the spec the core reads:
// "none" or "MODEL:MHZ:CACHE_KB[:SWITCHES]", SWITCHES `dma` (a model's DMA
// kit) and the DIP switches that differ from the manual's.

const modelOf = (cat, name) => cat.models.find((x) => x.name === name || x.aliases.includes(name));

/** A spec as {model, mhz, kb, switches, dma}, or null for no card. `dma`:
 * the model's DMA kit is fitted. */
export function parse(spec, cat) {
  const [kind, mhz, kb, sw] = String(spec ?? "none").split(":");
  const m = modelOf(cat, kind);
  if (!m) return null;
  const all = sw ? sw.split(",").filter(Boolean) : [];
  return { model: m.name, mhz: Number(mhz || m.default_mhz), kb: Number(kb || m.default_kb), switches: all.filter((s) => s !== "dma"), dma: all.includes("dma") };
}

export function format(z, cat) {
  const sw = [...(z.dma && modelOf(cat, z.model)?.dma_kit ? ["dma"] : []), ...z.switches];
  return `${z.model}:${z.mhz}:${z.kb}` + (sw.length ? `:${sw.join(",")}` : "");
}

/** Another model: the clock and switches carry over; a cache size or DMA
 * kit the new one doesn't have doesn't. */
export function setModel(z, cat, name) {
  const m = modelOf(cat, name);
  z.model = m.name;
  if (!m.cache_kb.includes(z.kb)) z.kb = m.default_kb;
  if (!m.dma_kit) z.dma = false;
}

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
  const m = modelOf(cat, z.model);
  return [`${m.label} ${z.mhz} MHz ${z.kb}K`, ...(z.dma && m.dma_kit ? ["dma"] : []), ...z.switches].join(" ");
}

/** What the Preferences show for `z` (or the defaults of the first model
 * when there's no card): the models [name, label, about], each menu's
 * [value, label] choices, the model's DMA kit (a label, or null), and each
 * switch with its state. */
export function controls(cat, z) {
  const m = (z && modelOf(cat, z.model)) ?? cat.models[0];
  const shown = z ?? parse(m.name, cat);
  return {
    models: cat.models.map((x) => [x.name, x.label, x.about]),
    mhz: m.mhz.map((v) => [v, `${v} MHz`]),
    kb: m.cache_kb.map((v) => [v, `${v}K cache`]),
    kit: m.dma_kit,
    switches: cat.switches.map((s) => ({ name: s.name, label: s.label, about: s.about, on: switchOn(shown, s) })),
  };
}
