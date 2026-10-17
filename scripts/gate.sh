#!/bin/bash
# The gate (Threadsnake T7a U4g; mailbox #30, #32, #34): a clean export
# of the index's tree, then the suites its changes call for, in release
# (the design's test profile: about 6x the debug build's speed).
#
#   scripts/gate.sh [--milestone] [BASE]   gate the staged tree against BASE (HEAD)
#   scripts/gate.sh --select [--milestone] the selection alone, for the paths
#                                          on stdin (pinned by a lib test)
#
# Two classes, one line a suite ("suite<TAB>why"):
#   docs only (docs/** but      lib            cargo test --release --lib
#   threadsnake-deviations.md,
#   which the oracle reads;
#   and top-level *.md)
#   anything else               workspace      cargo test --release --workspace:
#                                              lib, the oracle with its torture
#                                              corpus, pythia, real_rom, the rest
#   --milestone                 and debug      cargo test --lib, the oracle and
#                                              pythia in debug: overflow checks
#                                              and debug_asserts
# One target dir is shared across gates (GATE_TARGET), so a gate rebuilds
# the crate, not the world. roms/ is linked into the export, and
# TS_GATE=1 fails, not skips, a test whose ROM or python3 is missing
# (U4h). Renames are diffed as a delete and an add (--no-renames), so a
# move out of src/ selects by both paths. Heavy runs: nice 15, 4 jobs, 4 test threads,
# and a wait for the load to fall to 16.
set -u
cd "$(dirname "$0")/.."

select_suites() {
    local milestone=$1 p why=""
    while IFS= read -r p || [ -n "$p" ]; do
        [ -z "$p" ] && continue
        case "$p" in
        docs/threadsnake-deviations.md) [ -z "$why" ] && why="$p (the oracle reads it)" ;;
        docs/*) ;;
        */*) [ -z "$why" ] && why="$p" ;;
        *.md) ;;
        *) [ -z "$why" ] && why="$p" ;;
        esac
    done
    if [ -z "$why" ] && [ "$milestone" = 0 ]; then
        printf 'lib\tdocs only\n'
    else
        printf 'workspace\t%s\n' "${why:---milestone}"
    fi
    [ "$milestone" = 1 ] && printf 'debug\t--milestone\n'
    return 0
}

milestone=0
if [ "${1:-}" = "--select" ]; then
    shift
    [ "${1:-}" = "--milestone" ] && milestone=1
    select_suites $milestone
    exit 0
fi
[ "${1:-}" = "--milestone" ] && { milestone=1; shift; }
base=${1:-HEAD}

tree=$(git write-tree)
sel=$(git diff --no-renames --name-only "$base" "$tree" | select_suites $milestone)
echo "gate: tree $tree against $base$([ $milestone = 1 ] && echo ', milestone')"
echo "$sel" | sed 's/^/  /'

d=${GATE_SRC:-${TMPDIR:-/tmp}/iigs-gate-src}
rm -rf "$d"; mkdir -p "$d"
git archive "$tree" | tar -x -m -C "$d"
repo=$(pwd)
cd "$d" || exit 1
# roms/ is gitignored, so the export has none: the checkout's is linked
# in, and TS_GATE=1 makes a test that needs a missing ROM (or python3)
# fail instead of skipping (#42, #43, #45).
if [ -d "$repo/roms" ]; then
    ln -s "$repo/roms" roms
else
    echo "gate: no roms/ in the checkout: the tests that need Apple's ROMs will fail"
fi
export TS_GATE=1
while :; do l=$(sysctl -n vm.loadavg 2>/dev/null | awk '{print int($2)}'); [ "${l:-0}" -le 16 ] && break; sleep 20; done
export CARGO_TARGET_DIR=${GATE_TARGET:-${TMPDIR:-/tmp}/iigs-gate-target} CARGO_BUILD_JOBS=4

status=0
run() {
    echo "-- $*"
    nice -n 15 "$@" -- --test-threads=4 2>&1 | grep -E '^test result|FAILED|panicked|^error|differ|skipped'
    [ "${PIPESTATUS[0]}" = 0 ] || status=1
}
case "$sel" in
lib*) run cargo test --release --lib ;;
*) run cargo test --release --workspace ;;
esac
if echo "$sel" | grep -q '^debug'; then
    run cargo test --lib --test threadsnake_oracle --test threadsnake_pythia
fi
echo "gate $tree: $([ $status = 0 ] && echo passed || echo FAILED)"
cd / && rm -rf "$d"
exit $status
