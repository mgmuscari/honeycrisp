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
"$BINDGEN" --target web --no-typescript --out-dir dist/web/pkg target/wasm32-unknown-unknown/release/honeycrisp_web.wasm
if command -v wasm-opt >/dev/null; then
    # The features rustc enables by default for wasm32.
    wasm-opt -O3 --enable-bulk-memory --enable-sign-ext --enable-nontrapping-float-to-int --enable-mutable-globals --enable-reference-types --enable-multivalue dist/web/pkg/honeycrisp_web_bg.wasm -o dist/web/pkg/honeycrisp_web_bg.wasm
fi
cp -R web/www/. dist/web/
echo "dist/web: $(du -sh dist/web | cut -f1), wasm $(wc -c < dist/web/pkg/honeycrisp_web_bg.wasm | tr -d ' ') bytes"
