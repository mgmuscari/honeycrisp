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
