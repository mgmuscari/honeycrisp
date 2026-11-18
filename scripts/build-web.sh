#!/bin/sh
# Build the browser version into dist/web/: the wasm core, its JS glue and
# the page (web/www/). Serve it with: python3 -m http.server -d dist/web
set -e
cd "$(dirname "$0")/.."
# The CLI must be exactly the wasm-bindgen crate's version (Cargo.lock).
WANT=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/[^0-9.]/, ""); print; exit }' Cargo.lock)
BINDGEN="${WASM_BINDGEN:-$(command -v wasm-bindgen || echo "$HOME/.cargo/bin/wasm-bindgen")}"
HAVE=$("$BINDGEN" --version 2>/dev/null | awk '{ print $2 }')
if [ "$HAVE" != "$WANT" ]; then
    echo "wasm-bindgen CLI ${HAVE:-not found}, need $WANT:" >&2
    echo "  cargo install wasm-bindgen-cli --version $WANT --locked" >&2
    exit 1
fi
cargo build -p honeycrisp-web --release --target wasm32-unknown-unknown
rm -rf dist/web
"$BINDGEN" --target web --no-typescript --out-dir dist/web/pkg "${CARGO_TARGET_DIR:-target}"/wasm32-unknown-unknown/release/honeycrisp_web.wasm
if command -v wasm-opt >/dev/null; then
    # The features rustc enables by default for wasm32.
    wasm-opt -O3 --enable-bulk-memory --enable-sign-ext --enable-nontrapping-float-to-int --enable-mutable-globals --enable-reference-types --enable-multivalue dist/web/pkg/honeycrisp_web_bg.wasm -o dist/web/pkg/honeycrisp_web_bg.wasm
fi
cp -R web/www/. dist/web/
# The manual's stacks (docs/manual/; its README is the format, not a stack).
mkdir dist/web/manual
for f in docs/manual/*.md; do [ "$(basename "$f")" = README.md ] || cp "$f" dist/web/manual/; done
# Stamp every reference with a version from the files' contents, so a
# returning visitor's cache can't pair an old main.js with a new wasm. Each
# rewrite must happen exactly once; a renamed file fails the build.
V=$(cat dist/web/*.js dist/web/*.css dist/web/*.html dist/web/pkg/* dist/web/manual/* | shasum | cut -c1-10)
stamp() { # file, perl substitution, what it is
    n=$(perl -0 -i -pe "\$n += ($2); END { print STDERR \$n+0 }" "$1" 2>&1 >/dev/null)
    if [ "$n" != 1 ]; then echo "version stamp: $3 matched $n times in $1, want 1" >&2; exit 1; fi
}
stamp dist/web/index.html "s|src=\"main.js\"|src=\"main.js?v=$V\"|g" "main.js"
stamp dist/web/index.html "s|href=\"style.css\"|href=\"style.css?v=$V\"|g" "style.css"
stamp dist/web/main.js "s|\"\./pkg/honeycrisp_web.js\"|\"./pkg/honeycrisp_web.js?v=$V\"|g" "the wasm glue"
stamp dist/web/main.js "s|\"\./ui.js\"|\"./ui.js?v=$V\"|g" "ui.js"
stamp dist/web/main.js "s|\"\./store.js\"|\"./store.js?v=$V\"|g" "store.js"
stamp dist/web/main.js "s|\"\./softkb.js\"|\"./softkb.js?v=$V\"|g" "softkb.js"
stamp dist/web/main.js "s|\"\./tutorial.js\"|\"./tutorial.js?v=$V\"|g" "tutorial.js"
stamp dist/web/main.js "s|\"\./pythia.js\"|\"./pythia.js?v=$V\"|g" "pythia.js"
stamp dist/web/main.js "s|\"\./frame.js\"|\"./frame.js?v=$V\"|g" "frame.js"
stamp dist/web/main.js "s|\"\./blank.js\"|\"./blank.js?v=$V\"|g" "blank.js"
stamp dist/web/main.js "s|\"\./library.js\"|\"./library.js?v=$V\"|g" "library.js"
stamp dist/web/main.js "s|\"\./coach.js\"|\"./coach.js?v=$V\"|g" "coach.js"
stamp dist/web/main.js "s|\"\./accel.js\"|\"./accel.js?v=$V\"|g" "accel.js"
stamp dist/web/main.js "s|\"\./harddisk.js\"|\"./harddisk.js?v=$V\"|g" "harddisk.js"
stamp dist/web/main.js "s|\"\./modem.js\"|\"./modem.js?v=$V\"|g" "modem.js"
stamp dist/web/main.js "s|\"\./manual.js\"|\"./manual.js?v=$V\"|g" "manual.js"
stamp dist/web/harddisk.js "s|\"\./blank.js\"|\"./blank.js?v=$V\"|g" "harddisk.js's blank.js"
stamp dist/web/manual.js "s|\"\./ui.js\"|\"./ui.js?v=$V\"|g" "manual.js's ui.js"
stamp dist/web/main.js "s|addModule\(\"audio.js\"\)|addModule(\"audio.js?v=$V\")|g" "audio.js"
stamp dist/web/pkg/honeycrisp_web.js "s|'honeycrisp_web_bg.wasm'|'honeycrisp_web_bg.wasm?v=$V'|g" "the wasm"
# Every relative module import must carry the stamp: a cached old module
# beside a new main.js is the mismatch the stamps exist to stop (webops,
# 2026-10-26: modem.js had been missed).
UNSTAMPED=$(grep -nE "from [\"'][.]/[^\"'?]+[.]js[\"']" dist/web/*.js || true)
if [ -n "$UNSTAMPED" ]; then
    echo "version stamp: unstamped module imports in dist/web:" >&2
    echo "$UNSTAMPED" >&2
    exit 1
fi
# No Apple ROM ships: nothing in dist/web may be a 128 or 256 KB file, or
# 16 KB (the SCSI card's 341-0437-A).
ROMS=$(find dist/web -type f \( -size 131072c -o -size 262144c -o -size 16384c \))
if [ -n "$ROMS" ]; then
    echo "dist/web holds a ROM-sized file, refusing: $ROMS" >&2
    exit 1
fi
echo "dist/web: $(du -sh dist/web | cut -f1), wasm $(wc -c < dist/web/pkg/honeycrisp_web_bg.wasm | tr -d ' ') bytes, version $V"
