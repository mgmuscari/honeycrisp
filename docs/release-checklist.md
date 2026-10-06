# Before a public release

- [ ] **Redact the model host's private address (`localhost`) from the whole git
  history**, not just the tip. As of v0.1.0 it appears in
  `src/main.rs`, `src/pythia_host.rs`, `examples/agentrun.rs`,
  `tests/ai_card.rs` and `docs/inquiry/ai-card.md`, introduced across 6
  commits. Replace the defaults with `PYTHIA_URL` required (or
  `http://localhost:1234/v1`), then rewrite history (e.g.
  `git filter-repo --replace-text`), and force-push all branches and tags.
  Anyone with a clone keeps the old history, so do this before the repo is
  made public.
- [ ] Confirm no ROM or disk images are tracked anywhere in history
  (`/roms` and `/testdata` are gitignored; v0.1.0 history checked clean).
