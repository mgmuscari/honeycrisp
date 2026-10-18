# Before a public release

- [x] **Redact the model host's private address from the whole git
  history** (done 2026-10-06 with `git filter-repo --replace-text` over
  files and commit messages; defaults are now `http://localhost:1234/v1`,
  override with `PYTHIA_URL` or the launcher's endpoint). Before going
  public, re-check: `git log --all -p` and `git cat-file
  --batch-all-objects --batch` must not contain a private address or host
  name. Anyone with an older clone still has the old history.
- [ ] Confirm no ROM or disk images are tracked anywhere in history
  (`/roms` and `/testdata` are gitignored; v0.1.0 history checked clean).
- [ ] **`dist/web` holds no Apple ROM.** Only our files and the wasm ship;
  Palimpsest is assembled inside the wasm at startup. `scripts/build-web.sh`
  refuses to finish if any file in `dist/web` is 128 or 256 KB; also check
  `ls -R dist/web` lists only `index.html`, `style.css`, the `.js` files and
  `pkg/`.
- [ ] Before publishing the page, check its links still resolve. The
  Asimov link points at the apple2.org.za mirror
  (`mirrors.apple2.org.za/ftp.apple.asimov.net/`), because
  `ftp.apple.asimov.net` itself timed out on 2026-10-08 and 2026-10-09.
- [ ] `node --test web/tests/ && node scripts/web-layout.mjs && node
  scripts/web-pythia-e2e.mjs` passes, after `scripts/build-web.sh` (the
  page's own tests: cargo runs none of them; 0.2.0 shipped two stale ones).
- [ ] `cargo test --release --workspace && scripts/build-web.sh && node
  scripts/web-parity.mjs` passes (the workspace flag runs the web crate's
  tests too; plain `cargo test` covers only the desktop crate).
