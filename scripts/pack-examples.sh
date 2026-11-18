#!/usr/bin/env bash
# The Examples disk for the web Disk Library: the Threadsnake example
# programs the manual names, on one 800K disk (volume /EXAMPLES), each one
# started by importing it. The web page can't reach examples/, so this disk
# is how its visitors get them. Stages it with pack-disk.sh (which uploads
# nothing; the website session publishes dist/library/).
#
#   scripts/pack-examples.sh VERSION [pack-disk.sh options, e.g. --from URL]
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
version=${1:?usage: pack-examples.sh VERSION [pack-disk options]}
shift
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cp "$root"/examples/paint.py "$root"/examples/sprites.py "$root"/examples/sonata.py \
   "$root"/examples/show3200.py "$dir"/
cp "$root"/examples/modem_demo/https.py "$dir"/https.py
cp "$root"/examples/deck_demo/demo.py "$dir"/deckdemo.py
exec "$root"/scripts/pack-disk.sh "$dir" examples "$version" --800k --volume EXAMPLES \
  --name "Examples" --kind app --needs "honeycrisp >= 0.2.8" \
  --description "The manual's example programs: import paint, sprites, sonata, show3200 (graphics and sound); deckdemo (the deck disk in the other drive); https (the modem on, and the deck disk for socket and ssl)." \
  "$@"
