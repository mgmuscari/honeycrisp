// The manual (web/www/manual.js, docs/manual/): the card format parses as
// docs/manual/README.md says, and the real stacks hold together: every
// link lands, every Type It block can be typed. Run: node --test web/tests/
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";
import { stackId, parseIndex, parseStack, inline, resolve, typeable, search, Navigator, lines } from "../www/manual.js";

const DIR = new URL("../../docs/manual/", import.meta.url);
const read = (f) => readFileSync(new URL(f, DIR), "utf8");

const SAMPLE = `# Sample Stack

What this covers.

---

## Contents {#contents}

Start [here](#second) or see [Threadsnake](40-threadsnake#lists).

- one **bold** and \`code\`
- [out](https://example.com)

---

## Second Card {#second}

### Sub

\`\`\`python
for i in range(3):
    print(i)
\`\`\`

\`\`\`text
0
\`\`\`

| a | b |
|---|---|
| 1 | 2 |

> Note: careful.

1. first
2. second
`;

test("stack ids drop the order prefix and the extension", () => {
  assert.equal(stackId("40-threadsnake.md"), "threadsnake");
  assert.equal(stackId("40-threadsnake"), "threadsnake");
  assert.equal(stackId("threadsnake"), "threadsnake");
});

test("a stack parses into a header and its cards", () => {
  const s = parseStack(SAMPLE, "sample");
  assert.equal(s.title, "Sample Stack");
  assert.equal(s.blurb, "What this covers.");
  assert.deepEqual(s.cards.map((c) => [c.id, c.title]), [["contents", "Contents"], ["second", "Second Card"]]);
  const kinds = s.cards[1].blocks.map((b) => b.type);
  assert.deepEqual(kinds, ["h", "code", "code", "table", "note", "list"]);
  const [, py, out, table, note, list] = s.cards[1].blocks;
  assert.equal(py.lang, "python");
  assert.equal(py.code, "for i in range(3):\n    print(i)");
  assert.equal(out.lang, "text");
  assert.deepEqual(table.head, ["a", "b"]);
  assert.deepEqual(table.rows, [["1", "2"]]);
  assert.equal(note.text, "careful.");
  assert.ok(list.ordered);
  assert.deepEqual(list.items, ["first", "second"]);
});

test("a card without an id gets one from its title", () => {
  const s = parseStack("# T\n\nb\n\n---\n\n## Lists, part 2\n\nx\n", "t");
  assert.equal(s.cards[0].id, "lists-part-2");
});

test("inline styles and links", () => {
  assert.deepEqual(inline("a **b** *c* `d` [e](#f)"), [
    { t: "text", text: "a " }, { t: "b", text: "b" }, { t: "text", text: " " },
    { t: "i", text: "c" }, { t: "text", text: " " }, { t: "code", text: "d" },
    { t: "text", text: " " }, { t: "link", text: "e", href: "#f" },
  ]);
  // Inside code, nothing else is markup.
  assert.deepEqual(inline("`a*b*[c](d)`"), [{ t: "code", text: "a*b*[c](d)" }]);
  // 2**30 is not italic.
  assert.deepEqual(inline("2**30 and 3*4"), [{ t: "text", text: "2**30 and 3*4" }]);
});

test("links resolve within the stack, across stacks, and out", () => {
  assert.deepEqual(resolve("#second", "sample"), { stack: "sample", card: "second" });
  assert.deepEqual(resolve("40-threadsnake#lists", "sample"), { stack: "threadsnake", card: "lists" });
  assert.deepEqual(resolve("threadsnake", "sample"), { stack: "threadsnake", card: null });
  assert.deepEqual(resolve("40-threadsnake.md", "sample"), { stack: "threadsnake", card: null });
  assert.deepEqual(resolve("https://example.com", "sample"), { url: "https://example.com" });
});

test("typed code ends each line with Return, and a compound statement with a blank line", () => {
  assert.equal(typeable("print(1)"), "print(1)\r");
  assert.equal(typeable("for i in range(3):\n    print(i)"), "for i in range(3):\r    print(i)\r\r");
  assert.equal(typeable("x = 1\n\ny = 2"), "x = 1\ry = 2\r");
  assert.equal(typeable("def f():\n    return 1\n\nf()"), "def f():\r    return 1\r\rf()\r");
});

test("find matches titles first, then text, case-blind", () => {
  const s = parseStack(SAMPLE, "sample");
  const hits = search([s], "SECOND");
  assert.equal(hits[0].card, "second");
  assert.ok(search([s], "careful").some((h) => h.card === "second"));
  assert.deepEqual(search([s], "zzz"), []);
});

test("the navigator goes next, back and home", () => {
  const n = new Navigator({ sample: parseStack(SAMPLE, "sample") });
  assert.deepEqual(n.at, null); // Home
  n.go("sample", null);
  assert.deepEqual(n.at, { stack: "sample", card: 0 });
  n.next();
  assert.deepEqual(n.at, { stack: "sample", card: 1 });
  n.next(); // wraps, as HyperCard did
  assert.deepEqual(n.at, { stack: "sample", card: 0 });
  n.prev();
  assert.deepEqual(n.at, { stack: "sample", card: 1 });
  n.back();
  assert.deepEqual(n.at, { stack: "sample", card: 0 });
  n.home();
  assert.equal(n.at, null);
  n.back();
  assert.deepEqual(n.at, { stack: "sample", card: 0 });
  n.go("sample", "second");
  assert.deepEqual(n.at, { stack: "sample", card: 1 });
  assert.throws(() => n.go("sample", "nope"), /no card/);
});

// The real manual.

const INDEX = parseIndex(read("index.md"));
const STACKS = Object.fromEntries(INDEX.filter((e) => existsSync(new URL(e.file, DIR)))
  .map((e) => [e.id, parseStack(read(e.file), e.id)]));

test("the index lists stacks with titles and blurbs", () => {
  assert.ok(INDEX.length >= 6);
  for (const e of INDEX) assert.ok(e.file.endsWith(".md") && e.title && e.blurb, JSON.stringify(e));
});

test("every stack in the index exists", () => {
  for (const e of INDEX) assert.ok(existsSync(new URL(e.file, DIR)), `missing ${e.file}`);
});

for (const [id, s] of Object.entries(STACKS)) {
  test(`${id}: cards have unique ids and every link lands`, () => {
    assert.ok(s.cards.length >= 3, `${s.cards.length} cards`);
    const seen = new Set();
    for (const c of s.cards) { assert.ok(!seen.has(c.id), `duplicate card id ${c.id}`); seen.add(c.id); }
    for (const c of s.cards) {
      for (const href of c.links) {
        const r = resolve(href, id);
        if (r.url) { assert.match(r.url, /^https?:\/\//, `${c.id}: ${href}`); continue; }
        const to = STACKS[r.stack];
        assert.ok(INDEX.some((e) => e.id === r.stack), `${c.id}: no stack for ${href}`);
        if (!to) continue; // a stack not written yet: the test above fails for it
        if (r.card) assert.ok(to.cards.some((k) => k.id === r.card), `${id}#${c.id}: no card for ${href}`);
      }
    }
  });

  test(`${id}: Type It blocks can be typed at >>>`, () => {
    for (const c of s.cards) {
      for (const b of c.blocks.filter((b) => b.type === "code" && b.lang === "python")) {
        assert.match(b.code, /^[\x20-\x7e\n]*$/, `${c.id}: non-ASCII in a python block`);
        for (const l of b.code.split("\n")) assert.ok(l.length <= 253, `${c.id}: a line over 253 characters`);
        assert.ok(b.code.split("\n").length <= 24, `${c.id}: a python block over 24 lines`);
      }
    }
  });

  // Type It types ahead: the whole block goes in while its first lines run.
  // A call that ends on a key, or takes the keyboard, would eat the next
  // line's first key (show3200 ate `iigs.text()`'s i: Maddy, 2026-11-18),
  // so it must be the block's last line, or in a def called last.
  test(`${id}: nothing in a Type It block reads keys before more is typed`, () => {
    const KEYS = /show3200\(|\.run\(|getpass\(|events\(True\)|\binput\(/;
    for (const c of s.cards) {
      for (const b of c.blocks.filter((b) => b.type === "code" && b.lang === "python")) {
        const L = b.code.split("\n").filter((l) => l.trim());
        L.forEach((l, i) => {
          if (!KEYS.test(l) || i === L.length - 1) return;
          // Inside a def: it runs when called, not as it's typed.
          const def = L.slice(0, i).reverse().find((x) => !/^\s/.test(x));
          if (/^\s/.test(l) && def && /^(async\s+)?def /.test(def)) return;
          assert.fail(`${c.id}: "${l.trim()}" reads keys, then ${L.length - 1 - i} more line(s) are typed into it`);
        });
      }
    }
  });

  // The web page can't reach the source tree: an example program is on a
  // Disk Library disk (scripts/pack-examples.sh), never "in examples/".
  test(`${id}: no card sends a reader to the source's examples/ folder`, () => {
    for (const c of s.cards) assert.doesNotMatch(c.text, /examples\//, `${c.id} points at examples/`);
  });

  test(`${id}: every card fits on a card (or nearly)`, () => {
    for (const c of s.cards) assert.ok(lines(c) <= 40, `${c.id}: ${lines(c)} lines`);
  });
}
