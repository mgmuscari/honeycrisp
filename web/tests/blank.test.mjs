// New Blank Disk (web/www/blank.js): the volume name's rule, said before
// the core is asked. Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { SIZES, volumeProblem, fileName } from "../www/blank.js";

test("a ProDOS volume name passes", () => {
  for (const ok of ["A", "BLANK", "WORK.DISK", "GSOS6.0.4", "FIFTEEN.CHARS.A", "Z9"]) assert.equal(volumeProblem(ok), "", ok);
});

test("every other name says what is wrong", () => {
  const cases = {
    "": /name/i,
    "SIXTEEN.CHARS.AB": /15/,
    "1ST": /letter/i,
    ".DOT": /letter/i,
    "A NAME": /letters, digits/i,
    "UNDER_SCORE": /letters, digits/i,
    "lower": /upper/i,
    "CAFÉ": /letters, digits/i,
  };
  for (const [name, want] of Object.entries(cases)) {
    const p = volumeProblem(name);
    assert.match(p, want, `${JSON.stringify(name)}: ${p}`);
  }
});

test("the sizes are the two drives' disks, and the file is named for the volume", () => {
  assert.deepEqual(SIZES.map((s) => s.kb), [140, 800]);
  assert.equal(fileName("WORK.DISK"), "WORK.DISK.po");
});
