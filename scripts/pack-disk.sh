#!/usr/bin/env bash
# Pack a disk for Honeycrisp's web disk library: build it, check it, hash
# it, and write it with the new library.json into a staging folder. The
# website session uploads and serves that folder (Maddy: Cloudflare is its
# job, not Honeycrisp's); upload the image first, then library.json, so the
# list never names a missing file. This script uploads nothing and reads no
# credentials.
#
#   scripts/pack-disk.sh [options] <folder|image.po> <id> <version>
#
#   --out DIR          the staging folder (default dist/library/, ignored by
#                      git), laid out as the bucket: library.json at the
#                      root, images at disks/<id>-<version>.po
#   --from FILE|URL    the library.json now served, to plan against. Default:
#                      the staging folder's own library.json if it has one
#                      (so packs accumulate), else none (a new library).
#                      A URL is fetched as is: give only one that exists
#                      (the edge caches a 404 for hours)
#   --name TEXT, --kind library|app|data, --description TEXT, --needs TEXT
#                      the entry's fields; for a new version, what isn't
#                      given is kept from the version it replaces
#   --volume NAME      the ProDOS volume name (default: from the id)
#   --800k             a 3.5" disk (default 140K)
#   --print-out        print the staging folder and stop
#
#   HONEYCRISP_DISK    the honeycrisp-disk binary (default: built here)
#
# Versions are immutable: a version already listed with other bytes is
# refused, and so is one older than the listed version
# (scripts/library-manifest.mjs, which checks the list with the page's own
# parser). Nothing in the staging folder changes unless the whole pack
# succeeds.
set -euo pipefail

die() { echo "pack-disk: $*" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)

out="$root/dist/library" from="" name="" kind="" description="" needs="" volume="" big=0 print_out=0
args=()
while [ $# -gt 0 ]; do
  case "$1" in
    --out) out=${2:?--out needs a folder}; shift ;;
    --from) from=${2:?--from needs a file or URL}; shift ;;
    --name) name=${2?}; shift ;;
    --kind) kind=${2?}; shift ;;
    --description) description=${2?}; shift ;;
    --needs) needs=${2?}; shift ;;
    --volume) volume=${2?}; shift ;;
    --800k) big=1 ;;
    --print-out) print_out=1 ;;
    --*) die "unknown option $1" ;;
    *) args+=("$1") ;;
  esac
  shift
done
out=${out%/}
if [ $print_out -eq 1 ]; then echo "$out"; exit 0; fi
[ ${#args[@]} -eq 3 ] || die "usage: pack-disk.sh [options] <folder|image.po> <id> <version>"
src=${args[0]} id=${args[1]} version=${args[2]}
[[ $id =~ ^[a-z0-9][a-z0-9._-]{0,63}$ ]] || die "id $id: lower-case letters, digits, '.', '_' or '-'"
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] || die "version $version isn't MAJOR.MINOR.PATCH"
[ -e "$src" ] || die "$src: no such file or folder"

# Hygiene: never pack beside a credentials file in the repo.
if (cd "$root" && git ls-files -co --exclude-standard | grep -Eq '(^|/)\.(env|tokens)$'); then
  die "the repo holds a .env or .tokens file: remove it first"
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/pack-disk.XXXXXX")
trap 'rm -rf "$work"' EXIT

tool=${HONEYCRISP_DISK:-${CARGO_TARGET_DIR:-$root/target}/release/honeycrisp-disk}
if [ ! -x "$tool" ]; then
  (cd "$root" && cargo build --release --bin honeycrisp-disk >&2)
fi
probe=$("$tool" --check /dev/null 2>/dev/null || true)
[[ $probe == *"not a ProDOS volume"* ]] || die "$tool has no --check: rebuild it (cargo build --release --bin honeycrisp-disk)"

# 1. Build (a folder) or take (an image).
file="$id-$version.po"
img="$work/$file"
if [ -d "$src" ]; then
  vol=${volume:-$(printf '%s' "$id" | tr 'a-z_-' 'A-Z..' | sed 's/^[^A-Z]*//' | cut -c1-15)}
  [ -n "$vol" ] || vol=DISK
  size=(); [ $big -eq 1 ] && size=(--800k)
  "$tool" "$src" "$img" --name "$vol" ${size[@]+"${size[@]}"} >/dev/null
  echo "built $file from $src (volume /$vol)"
else
  cp "$src" "$img"
  echo "built $file (a copy of $src)"
fi

# 2. Check.
report=$("$tool" --check "$img") || { echo "$report" >&2; die "prodos::check refused $file"; }
echo "checked: $(echo "$report" | tail -1 | sed "s|$work/||")"

# 3. Hash.
sha=$(shasum -a 256 "$img" | cut -d' ' -f1)
bytes=$(wc -c < "$img" | tr -d ' ')
echo "sha256 $sha, $bytes bytes"

# 4. Plan the list.
node -e '
  const [id, version, bytes, sha256, name, kind, description, needs] = process.argv.slice(1);
  const e = { id, version, bytes: Number(bytes), sha256 };
  if (name) e.name = name; if (kind) e.kind = kind; if (description) e.description = description; if (needs) e.needs = needs;
  process.stdout.write(JSON.stringify(e));
' "$id" "$version" "$bytes" "$sha" "$name" "$kind" "$description" "$needs" > "$work/entry.json"
current=-
if [ -n "$from" ]; then
  if [[ $from =~ ^https?:// ]]; then curl -fsS "$from" -o "$work/current.json" || die "can't fetch $from"; else cp "$from" "$work/current.json"; fi
  current="$work/current.json"
elif [ -f "$out/library.json" ]; then
  current="$out/library.json"
fi
action=$(node "$root/scripts/library-manifest.mjs" "$current" "$work/library.json" "$work/entry.json") || exit 1

# 5. Stage: the image (never replaced by other bytes), then the list.
# The bucket's layout: disks/<id>-<version>.po (immutable) beside
# library.json at the root (the only mutable object); the list's `file`
# is that same relative path.
key="disks/$file"
mkdir -p "$out/disks"
if [ -f "$out/$key" ] && [ "$(shasum -a 256 "$out/$key" | cut -d' ' -f1)" != "$sha" ]; then
  die "$out/$key holds other bytes; versions are immutable"
fi
cp "$img" "$out/disks/.$file.tmp" && mv "$out/disks/.$file.tmp" "$out/$key"
cp "$work/library.json" "$out/.library.json.tmp" && mv "$out/.library.json.tmp" "$out/library.json"
echo "staged ($action) in $out: $key, library.json"
echo "for the website session: upload $key first, then library.json"
echo "  $key: Content-Type application/octet-stream; Cache-Control: public, max-age=31536000, immutable"
echo "  library.json: Content-Type application/json; Cache-Control: no-cache"
