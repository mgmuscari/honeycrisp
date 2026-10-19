# Honeycrisp disk library (web), served from Cloudflare R2

**Status:** DRAFT · **Weight:** design (a public manifest format; a
publish path with credentials) · **Companion:** `deck-library.md` (deck's
disk is the first library entry).

## Situation

Maddy, 2026-10-19: "i want the web version to support a disk library that
will be served from cloudflare r2, so that i can start to build libraries
and apps for palimpsest." Her IIgs is dead, and Honeycrisp is now her
retrocomputer. Her calls:
- **The bucket:** the website session owns Cloudflare and R2, so its
  details come from there.
- **Publishing:** only Maddy, by script; nothing uploads from the page.
- **Platforms:** web only for now; the desktop launcher later.

## Proposal

- **The manifest:** `library.json` at the library's root URL. It's
  versioned, so the format can grow:
  ```json
  { "format": 1, "updated": "2026-10-19T…Z",
    "disks": [ { "id": "deck", "name": "deck UI library", "kind": "library",
                 "version": "0.1.0", "description": "…", "file": "deck-0.1.0.po",
                 "bytes": 143360, "sha256": "…", "needs": "honeycrisp >= 0.2.7" } ] }
  ```
  - `kind` is library, app or data.
  - `file` is relative to the manifest.
  - Versions are immutable: a new version is a new file, and the manifest
    points at the latest.
  - **Evolution:** fields the format doesn't name are ignored; the format
    goes up only for a breaking change; an unknown format refuses the
    whole list, naming it. An unknown `kind`, or a `needs` not met or not
    understood, still lists the disk, disabled, with the reason, and the
    client refuses to fetch it whoever asks.
- **The page:** a Disk Library window (File ▸ Disk Library…; the page has
  no Special menu, lead #L1.2):
  - lists the disks (name, kind, version, description, size); Insert puts
    one in drive 1 or 2;
  - a download (or a cached copy, re-hashed on every read) is verified
    against `bytes` and `sha256` before use (a mismatch is refused and
    shown), then cached by `sha256` in IndexedDB, so it works offline;
  - the cache is the library's own database, `honeycrisp-library`, not a
    store in the page's `honeycrisp` one: upgrading that would make an
    older page's v1 open fail and silently stop remembering ROMs and
    disks (lead #L5). It is used only when files are remembered
    (Preferences); otherwise nothing is kept. Forget Remembered Files
    empties it (cached disks and the last-seen list) with the rest;
  - the last good list is kept too. Any failure to get a good list (no
    network, a non-2xx status, a body that isn't JSON such as a captive
    portal's page, an unknown format, a bad entry) shows the list as last
    seen, with its date and the reason; with none kept, the failure is
    the answer;
  - the library URL is a setting with Maddy's library as the default (no
    secrets in it). Until the website session supplies it, the default
    is `https://library.honeycrisp.invalid/library.json`, which reaches
    nobody;
  - nothing is fetched until the window is opened (privacy: no beacon
    on page load).
- **The publish script,** `scripts/publish-disk.sh <folder|.po> <id> <version>`:
  1. builds the `.po` with honeycrisp-disk (for a folder);
  2. runs prodos::check on it;
  3. hashes it;
  4. uploads the image;
  5. then updates library.json, fetch, edit, upload, as the last step,
     so a failure never points the manifest at a missing file.
  - Credentials come from `~/.tokens` (the names the website session
    uses). The script refuses to run if any would land in the repo.
  - **As built (D3):** the check is `honeycrisp-disk --check IMG`;
    `library.json` is planned by `scripts/library-manifest.mjs`, which
    validates with the page's own parser, keeps fields it doesn't know,
    and refuses a published version with other bytes or an older one.
    Uploads go through wrangler (`HONEYCRISP_R2_BUCKET`, `_PREFIX`,
    `_TOKEN_NAME`, `_ACCOUNT_NAME`, `WRANGLER`); the token goes into
    wrangler's environment only, and wrangler runs outside the repo. The
    image is `Cache-Control: public, max-age=31536000, immutable`, the list
    `no-cache`. The current list and an existing image are read through
    the R2 API, never the public URL: this account's edge caches a 404
    for hours, so a probe before the upload would hide the disk after
    it. `--dry-run` reads no credentials, uploads nothing and leaves the
    repo as it was.
- **Integrity and safety:**
  - a disk is data: the emulator mounts it, and nothing on it runs
    outside the guest;
  - the SHA-256 check guards against a truncated or corrupted file and a
    stale edge cache. It is not a signature: the manifest is unsigned and
    lives in the same bucket, which is enough for guest data;
  - CORS on the bucket allows GET from the site's origin, plus localhost
    for testing.

## Verification

- **Manifest parsing:** good, malformed, unknown format, a missing field.
- **The sha256 check:** a refusal on a mismatch; a cache hit with no
  network.
- **Web end to end:** headless Chrome, muted, against a local static
  server standing in for R2 (a manifest plus two disks): open the window,
  insert, boot, `os.listdir('/')` shows the disk's files, reload, served
  from the cache.
- **The publish script, dry run:** it builds, checks and hashes, and
  prints the planned uploads without credentials.

## Units

1. **D1:** the manifest format and the page's client (fetch, verify,
   cache), with tests.
2. **D2:** the Disk Library window, insertion, and the e2e with a local
   stand-in server.
3. **D3:** `publish-disk.sh` (with a dry run), and publishing deck once
   it exists.
