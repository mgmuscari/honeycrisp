// New Blank Disk: the two sizes and ProDOS's rule for a volume name, said
// in words before the core (blank_volume, which keeps the same rule) is
// asked to format one.

export const SIZES = [
  { kb: 140, label: '5.25" disk, 140K' },
  { kb: 800, label: '3.5" disk, 800K' },
];

/** "" for a valid ProDOS volume name, else what is wrong with it. */
export function volumeProblem(name) {
  if (!name) return "Give the disk a name.";
  if (name.length > 15) return `A name is at most 15 characters; this is ${name.length}.`;
  if (/[a-z]/.test(name) && !/[^A-Za-z0-9.]/.test(name)) return "Names are upper case.";
  if (/[^A-Z0-9.]/.test(name)) return "Only letters, digits and periods.";
  if (!/^[A-Z]/.test(name)) return "A name starts with a letter.";
  return "";
}

export const fileName = (volume) => `${volume}.po`;
