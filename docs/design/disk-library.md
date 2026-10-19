# Honeycrisp disk library (web), packed here, served by the website

**Status:** DRAFT · **Weight:** design (a public manifest format; a
pack script; serving and uploads belong to the website session) · **Companion:** `deck-library.md` (deck's
disk is the first library entry).

## Situation

Maddy, 2026-10-19: "i want the web version to support a disk library that
will be served from cloudflare r2, so that i can start to build libraries
and apps for palimpsest." Her IIgs is dead, and Honeycrisp is now her
retrocomputer. Her calls:
- **The bucket:** the website session owns Cloudflare and R2, so its
  details come from there.
- **Publishing:** only Maddy, by script; nothing uploads from the page.
  Honeycrisp packs a disk and its list; the website session uploads and
  serves them (her call, 2026-10-19).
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
  - the library URL is a setting. The default is the website session's
    library, `https://disks.ontologi.dev/library.json`. A typed URL may be
    a path on this site or http(s), nothing else;
  - **the bucket's layout** (settled by the website session): images at
    `disks/<id>-<version>.po` (immutable), and `library.json` at the root,
    the only mutable object. An entry's `file` is that relative path,
    `disks/<id>-<version>.po`; a disk goes into the drive under its last
    part, `<id>-<version>.po`;
  - nothing is fetched until the window is opened (privacy: no beacon
    on page load).
- **Packing, not publishing** (Maddy, 2026-10-19: Cloudflare ops,
  meaning serving, uploads and credentials, belong to the website
  session, not Honeycrisp). `scripts/pack-disk.sh [options] <folder|.po> <id> <version>`:
  1. builds the `.po` with honeycrisp-disk (for a folder);
  2. checks it with `honeycrisp-disk --check` (prodos::check);
  3. hashes it;
  4. plans the new `library.json` with `scripts/library-manifest.mjs`,
     against `--from FILE|URL` (the list now served), else the staging
     folder's own list (so packs accumulate), else none. The planner
     validates with the page's own parser, keeps fields it doesn't know,
     and refuses a version already listed with other bytes, or an older
     one;
  5. writes `<staging>/disks/<id>-<version>.po` and
     `<staging>/library.json`, the bucket's layout (default
     `dist/library/`, ignored by git). An image already staged
     with other bytes is refused, and nothing in the folder changes
     unless the whole pack succeeds.
  - The website session uploads the image first, then `library.json`, so
    the list never names a missing file. Suggested headers: the image
    `Cache-Control: public, max-age=31536000, immutable`, the list
    `no-cache`. This account's edge caches a 404 for hours, so nothing
    should request a disk's URL before its upload.
  - The script uploads nothing and reads no credentials. As hygiene it
    refuses to run if the repo holds a `.env` or `.tokens` file.
  - (An earlier D3 uploaded through wrangler. The verifier's finding that
    it overwrote a version when its existence check errored is moot: the
    upload, and its existence check, are no longer here.)
- **Integrity and safety:**
  - a disk is data: the emulator mounts it, and nothing on it runs
    outside the guest;
  - the SHA-256 check guards against a truncated or corrupted file and a
    stale edge cache. It is not a signature: the manifest is unsigned and
    is served beside the disks, which is enough for guest data;
  - disks.ontologi.dev is another origin from the page: its CORS allows
    GET and HEAD from esoterica.ontologi.social and localhost:8765 (as
    Termavision's does). The e2e's stand-in is another origin too, with
    CORS for the page's; Chrome blocks the real host there, so no test
    reaches it.

## Verification

- **Manifest parsing:** good, malformed, unknown format, a missing field.
- **The sha256 check:** a refusal on a mismatch; a cache hit with no
  network.
- **Web end to end:** headless Chrome, muted, against a local static
  server standing in for the website (a manifest plus two disks): open
  the window, insert, boot, `os.listdir('/')` shows the disk's files,
  reload, served from the cache.
- **Packing:** it builds, checks and hashes, stages the image and the
  list, refuses other bytes for a listed version and an older version,
  and leaves the repo as it was.

## Units

1. **D1:** the manifest format and the page's client (fetch, verify,
   cache), with tests.
2. **D2:** the Disk Library window, insertion, and the e2e with a local
   stand-in server.
3. **D3:** `pack-disk.sh`, and packing deck once it exists. The website
   session uploads.
