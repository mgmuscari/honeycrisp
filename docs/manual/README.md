# The Honeycrisp Manual — source

This folder is the user manual. The web page shows it as a HyperCard-style
stack window (Help › Honeycrisp Manual); on GitHub it reads as Markdown.
`scripts/build-web.sh` copies these files into `dist/web/manual/` and
`web/www/manual.js` renders them.

## Files

One file per **stack**, named `NN-id.md` (`10-desktop.md`). `NN` orders the
stacks on the Home card; links name a stack by its file name or its `id`
(`10-desktop` and `desktop` both work).
`index.md` is not a stack: it lists the stacks in order, one per line, as
`- [Title](NN-id.md) — one-line blurb`.

## A stack file

```markdown
# Stack Title

One sentence: what this stack covers. Shown on the Home card.

---

## Card Title {#card-id}

Body...

---

## Next Card {#next-card}
```

- A line holding only `---` separates cards. The text before the first
  `---` is the stack's header (title + blurb), not a card.
- Every card starts with `## Title {#id}`. Ids are lowercase-kebab and
  unique **within the stack**. Pick stable ids: links point at them.
- The first card is the stack's contents card: a short intro and a list of
  links to its cards (or groups of them).

## Card body: the Markdown that renders

Only this subset renders. Anything else shows as plain text.

| Write | Renders as |
|---|---|
| a paragraph | a paragraph (blank line between paragraphs) |
| `### Subhead` | a bold line |
| `- item` (or `1. item`) | a list; no nesting |
| `**bold**`, `*italic*`, `` `code` `` | inline styles |
| `[text](#card-id)` | a link to a card in this stack |
| `[text](stack-id#card-id)` | a link to a card in another stack (`stack-id` alone = its first card) |
| `[text](https://…)` | an outside link (opens a new tab) |
| a pipe table with a header row | a table |
| a fenced block | code; see below |
| `> Note: text` | a boxed aside (one paragraph) |

**Code fences.** ```` ```python ```` marks a Threadsnake example the reader
can type at `>>>`: the card shows a **Type It** button that types it into
the running machine, so each line must be valid typed at the REPL, in
order (a blank line ends a block at `>>>`, as in CPython). Use
```` ```text ```` for output, monitor sessions and anything not to be typed,
```` ```sh ```` for host shell commands.

## Card size

A card is one screen: **at most ~22 rendered lines**, roughly 180 words, a
code block of at most ~14 lines. If a topic is longer, split it into
several cards and chain them ("Next: [Lists, part 2](#lists-2)"). The window
scrolls if a card overflows, but a card that needs scrolling is a card to
split.

## Voice

Second person, present tense, plain words. Say what a thing does and how
to use it; leave out why it was built that way (that is `docs/design/`).
Facts only from the code or the docs it cites. Every `python` example has
been run on Palimpsest (`examples/tsrun.rs`) and does what the card says.
