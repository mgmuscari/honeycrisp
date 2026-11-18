#!/bin/sh
# Package dist/web for release: a clean build, RELEASE.md (what it is, how to
# host it, checksums) and dist/honeycrisp-web-<commit>.zip. Refuses a dirty
# tree, so the zip is exactly a commit.
set -e
cd "$(dirname "$0")/.."
if [ -n "$(git status --porcelain)" ]; then echo "uncommitted changes; commit first" >&2; exit 1; fi
SHA=$(git rev-parse --short HEAD)
scripts/build-web.sh
VER=$(grep -o 'main.js?v=[0-9a-f]*' dist/web/index.html | cut -d= -f2)
SUMS=$(cd dist/web && find . -type f ! -name RELEASE.md | sort | xargs shasum -a 256)
cat > dist/web/RELEASE.md <<EOF
# Honeycrisp for the web — release package

**Honeycrisp, the schematic-accurate Apple IIgs you can run and break in your browser.**

- Source: github.com/mgmuscari/iigs, commit \`$SHA\`
- Built: $(date +%Y-%m-%d) with \`scripts/package-web.sh\`; file version \`$VER\`
- Page title: "Honeycrisp — schematic-accurate Apple IIgs"; meta description is the full tagline above.

## What this is

A static site: \`index.html\`, its ES-module scripts, a stylesheet, a favicon,
\`manual/\` (the user manual's Markdown, which the page fetches from its own
origin) and \`pkg/\` (the emulator compiled to WebAssembly plus its JS glue). No server
code, no build step on the host. A Content-Security-Policy meta tag limits
scripts to the page's own origin, and connections to it plus the model endpoint
a visitor names for Pythia (HTTPS, or localhost); with Pythia unused, the page
makes no external requests. Visitors' ROMs and disk images are
read from their own files and kept only in their browser (IndexedDB); nothing
is uploaded. The only ROM inside is Palimpsest, the project's own homebrew
firmware, assembled inside the wasm at startup. No Apple ROM is shipped.

## Hosting requirements

1. **HTTPS is required.** Sound uses an AudioWorklet, which browsers allow only
   in a secure context (HTTPS, or localhost for testing). Without it the
   machine runs silently on the clock.
2. **Serve the files as they are, at any path.** Every reference is relative;
   keep \`pkg/\` beside \`index.html\`. Replace the whole folder on update.
3. **MIME types:** \`.js\` → \`text/javascript\` (required: ES modules),
   \`.md\` → any text type (the manual reads it as text),
   \`.wasm\` → \`application/wasm\` (recommended: faster start, no console
   warning), \`.svg\` → \`image/svg+xml\`, \`.css\` → \`text/css\`.
4. **No special headers.** COOP/COEP are not needed. If the host adds its own
   CSP header, it must still allow \`script-src 'self' 'wasm-unsafe-eval'\` and
   \`img-src 'self' blob:\`.
5. **Caching:** every reference carries \`?v=$VER\`, so the scripts and wasm
   may be cached long. Serve \`index.html\` itself with a short cache or
   revalidation: it names the version.

## Smoke test after publishing

- Load the page: a 1988-style desktop with "Honeycrisp" in the menu bar.
- Click **Power On**: Palimpsest's banner and prompt appear, and sound starts.
- Click **Joystick**, then hold an arrow key: the keys reach the machine
  without clicking the screen first.
- The console shows no errors; the network panel shows only the site itself.
- Help → Where to Get ROMs and Software: the links open in new tabs.
- Help → Honeycrisp Manual: the Home card shows eight stacks; open one and
  turn a card with the arrows. Power on, open Threadsnake › help() and dir(),
  click **Type It**: \`help(len)\` is typed at the prompt and answered.
- Open \`#manual/threadsnake/start\` directly: the manual opens on that card.
- On a phone: one column, the screen first, a key row under it. Tap
  **keyboard**, type \`print(6*7)\` and Return: \`42\`. Tap ctrl then c at
  the prompt: Threadsnake's KeyboardInterrupt. The Menu button opens the
  menus as one sheet.

## Files (SHA-256)

\`\`\`
$SUMS
\`\`\`
EOF
rm -f "dist/honeycrisp-web-$SHA.zip"
(cd dist/web && zip -qrX "../honeycrisp-web-$SHA.zip" . -x '.*')
echo "dist/honeycrisp-web-$SHA.zip  $(shasum -a 256 "dist/honeycrisp-web-$SHA.zip" | cut -d' ' -f1)"
