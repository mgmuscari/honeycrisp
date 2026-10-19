#!/usr/bin/env bash
# Publish a disk to Honeycrisp's web disk library (Cloudflare R2): build
# it, check it, hash it, upload the image, and only then the library.json
# that points at it, so a failure never leaves the list naming a missing
# file. Maddy publishes; nothing uploads from the page.
#
#   scripts/publish-disk.sh [--dry-run] [options] <folder|image.po> <id> <version>
#
#   --dry-run          build, check, hash and print the planned uploads and
#                      the planned library.json; reads no credentials and
#                      uploads nothing
#   --from FILE|URL    (dry run) plan against this library.json; default:
#                      none, as for the first publish. A URL is fetched as
#                      is, so only give one that exists (the edge caches a
#                      404 for hours)
#   --first            (real run) there is no library.json yet
#   --name TEXT, --kind library|app|data, --description TEXT, --needs TEXT
#                      the entry's fields; for a new version, what isn't
#                      given is kept from the version it replaces
#   --volume NAME      the ProDOS volume name (default: from the id)
#   --800k             a 3.5" disk (default 140K)
#
# The real upload (R2's details come from the website session; until then
# it refuses):
#   HONEYCRISP_R2_BUCKET       the bucket (required)
#   HONEYCRISP_R2_PREFIX       a key prefix inside it, e.g. "disks/" (default none)
#   HONEYCRISP_R2_TOKEN_NAME   the name in ~/.tokens of an API token that can
#                              write R2, given to wrangler as CLOUDFLARE_API_TOKEN;
#                              unset: wrangler's own login
#   HONEYCRISP_R2_ACCOUNT_NAME the name in ~/.tokens of the account id, if needed
#   WRANGLER                   the command (default: npx --yes wrangler)
#   HONEYCRISP_DISK            the honeycrisp-disk binary (default: built here)
#
# Credentials: read from ~/.tokens only in a real run, only the names
# above, into wrangler's environment only (never its argv: ps shows argv);
# wrangler runs from a temp dir outside the repo (it reads .env from its
# cwd). It refuses to run if a credential's value is in any file of the
# repo, or if the work dir would be inside it.
#
# Immutability: an image key that exists is compared by SHA-256 through
# the R2 API (wrangler r2 object get), never by a GET or HEAD of its
# public URL: the edge caches a 404 for hours, which would hide the disk
# after its upload.
set -euo pipefail
set +x

die() { echo "publish-disk: $*" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)

dry=0 first=0 from="" name="" kind="" description="" needs="" volume="" big=0
args=()
while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run) dry=1 ;;
    --first) first=1 ;;
    --from) from=${2:?--from needs a file or URL}; shift ;;
    --name) name=${2?}; shift ;;
    --kind) kind=${2?}; shift ;;
    --description) description=${2?}; shift ;;
    --needs) needs=${2?}; shift ;;
    --volume) volume=${2?}; shift ;;
    --800k) big=1 ;;
    --*) die "unknown option $1" ;;
    *) args+=("$1") ;;
  esac
  shift
done
[ ${#args[@]} -eq 3 ] || die "usage: publish-disk.sh [--dry-run] [options] <folder|image.po> <id> <version>"
src=${args[0]} id=${args[1]} version=${args[2]}
[[ $id =~ ^[a-z0-9][a-z0-9._-]{0,63}$ ]] || die "id $id: lower-case letters, digits, '.', '_' or '-'"
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] || die "version $version isn't MAJOR.MINOR.PATCH"
bucket=${HONEYCRISP_R2_BUCKET:-}
prefix=${HONEYCRISP_R2_PREFIX:-}
if [ $dry -eq 0 ] && [ -z "$bucket" ]; then
  die "HONEYCRISP_R2_BUCKET is not set: R2's details are pending from the website session (try --dry-run)"
fi
[ -e "$src" ] || die "$src: no such file or folder"

# Everything this run makes lives here, outside the repo.
work=$(mktemp -d "${TMPDIR:-/tmp}/publish-disk.XXXXXX")
case "$(cd "$work" && pwd -P)/" in "$(cd "$root" && pwd -P)/"*) die "the work dir $work is inside the repo" ;; esac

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
  echo "built $img from $src (volume /$vol)"
else
  cp "$src" "$img"
  echo "built $img (a copy of $src)"
fi

# 2. Check.
report=$("$tool" --check "$img") || { echo "$report" >&2; die "prodos::check refused $file"; }
echo "checked: $(echo "$report" | tail -1)"

# 3. Hash.
sha=$(shasum -a 256 "$img" | cut -d' ' -f1)
bytes=$(wc -c < "$img" | tr -d ' ')
echo "sha256 $sha, $bytes bytes"

# The entry, for the manifest planner.
node -e '
  const [id, version, bytes, sha256, name, kind, description, needs] = process.argv.slice(1);
  const e = { id, version, bytes: Number(bytes), sha256 };
  if (name) e.name = name; if (kind) e.kind = kind; if (description) e.description = description; if (needs) e.needs = needs;
  process.stdout.write(JSON.stringify(e));
' "$id" "$version" "$bytes" "$sha" "$name" "$kind" "$description" "$needs" > "$work/entry.json"

key="$prefix$file"
listkey="${prefix}library.json"
IMMUTABLE="public, max-age=31536000, immutable"

if [ $dry -eq 1 ]; then
  echo "dry run: nothing is read from ~/.tokens and nothing is uploaded"
  current=-
  if [ -n "$from" ]; then
    if [[ $from =~ ^https?:// ]]; then curl -fsS "$from" -o "$work/current.json" || die "can't fetch $from"; else cp "$from" "$work/current.json"; fi
    current="$work/current.json"
  fi
  action=$(node "$root/scripts/library-manifest.mjs" "$current" "$work/library.json" "$work/entry.json") || exit 1
  b=${bucket:-<bucket pending>}
  echo "plan ($action):"
  echo "  1. PUT $b/$key  ($bytes bytes; Content-Type application/octet-stream; Cache-Control: $IMMUTABLE)"
  echo "  2. PUT $b/$listkey  (Content-Type application/json; Cache-Control: no-cache), last, so it never names a missing file"
  echo "manifest: $work/library.json"
  cat "$work/library.json"
  exit 0
fi

# ---- The real run ------------------------------------------------------------

# Only the named credentials, into variables; never echoed, never on argv.
token="" account=""
read_token() { # name -> value on stdout ("" if absent)
  [ -r "$HOME/.tokens" ] || die "~/.tokens can't be read"
  awk -F= -v k="$1" '$1 == k { sub(/^[^=]*=/, ""); print; exit }' "$HOME/.tokens"
}
case "$(cd "$HOME" && pwd -P)/.tokens" in "$(cd "$root" && pwd -P)/"*) die "~/.tokens is inside the repo" ;; esac
[ -n "${HONEYCRISP_R2_TOKEN_NAME:-}" ] && { token=$(read_token "$HONEYCRISP_R2_TOKEN_NAME"); [ -n "$token" ] || die "no $HONEYCRISP_R2_TOKEN_NAME in ~/.tokens"; }
[ -n "${HONEYCRISP_R2_ACCOUNT_NAME:-}" ] && { account=$(read_token "$HONEYCRISP_R2_ACCOUNT_NAME"); [ -n "$account" ] || die "no $HONEYCRISP_R2_ACCOUNT_NAME in ~/.tokens"; }

# Refuse if a credential's value sits in any file of the repo (tracked or
# not ignored), or the repo carries a .env or .tokens.
if (cd "$root" && git ls-files -co --exclude-standard | grep -Eq '(^|/)\.(env|tokens)$'); then
  die "the repo holds a .env or .tokens file: refusing to run beside it"
fi
for secret in "$token" "$account"; do
  [ -n "$secret" ] || continue
  if (cd "$root" && git ls-files -z -co --exclude-standard | xargs -0 grep -lF -f <(printf '%s\n' "$secret") -- 2>/dev/null | grep -q .); then
    die "a credential's value is in a file in the repo: remove it before publishing"
  fi
done

# wrangler, from the work dir, with the credentials in its environment only.
wr() {
  ( cd "$work"
    unset CLOUDFLARE_API_TOKEN CLOUDFLARE_ACCOUNT_ID
    [ -n "$token" ] && export CLOUDFLARE_API_TOKEN="$token"
    [ -n "$account" ] && export CLOUDFLARE_ACCOUNT_ID="$account"
    ${WRANGLER:-npx --yes wrangler} "$@" )
}

# The current list, through the R2 API (authoritative; no edge cache).
current=-
if wr r2 object get "$bucket/$listkey" --file "$work/current.json" --remote >/dev/null 2>"$work/get.log"; then
  current="$work/current.json"
elif [ $first -eq 0 ]; then
  cat "$work/get.log" >&2
  die "can't read $bucket/$listkey; if this is the first publish, say --first"
fi
action=$(node "$root/scripts/library-manifest.mjs" "$current" "$work/library.json" "$work/entry.json") || exit 1
echo "manifest: $action"

# 4. The image: never replaced by other bytes.
if wr r2 object get "$bucket/$key" --file "$work/existing.po" --remote >/dev/null 2>&1; then
  [ "$(shasum -a 256 "$work/existing.po" | cut -d' ' -f1)" = "$sha" ] || die "$bucket/$key exists with other bytes; versions are immutable"
  echo "1. $bucket/$key is already there, the same bytes"
else
  wr r2 object put "$bucket/$key" --file "$img" --content-type application/octet-stream --cache-control "$IMMUTABLE" --remote
  echo "1. PUT $bucket/$key"
fi

# 5. Then the list.
if [ "${action%% *}" = same ]; then
  echo "2. library.json already lists $id $version: unchanged"
else
  wr r2 object put "$bucket/$listkey" --file "$work/library.json" --content-type application/json --cache-control no-cache --remote
  echo "2. PUT $bucket/$listkey"
fi
echo "published $id $version ($sha)"
