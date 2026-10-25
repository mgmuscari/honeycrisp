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
#   anything else               fast           every release suite but the two
#                                              corpus ones: lib, the bins, each
#                                              tests/*.rs, the web crate
#   the compiler, vm, verify,   and corpus     tsverify_corpus and tscache_corpus
#   cache (.s, their .rs and                   (24 of ~35 min: they check every
#   their corpus suites), defs.s               program through the compiler,
#                                              verifier and cache; Maddy,
#                                              2026-10-18: test what's touched)
#   --milestone                 workspace      everything, and then
#                                and debug      cargo test --lib, the oracle and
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
    local milestone=$1 p why="" corpus=""
    while IFS= read -r p || [ -n "$p" ]; do
        [ -z "$p" ] && continue
        case "$p" in
        # defs.s: the VM's memory layout and its opcode and builtin numbers,
        # what compiled and cached code depend on (scsi #56)
        rom/threadsnake/compiler.s|rom/threadsnake/vm.s|rom/threadsnake/verify.s|rom/threadsnake/cache.s|rom/threadsnake/defs.s|\
        src/tsverify.rs|src/tscache.rs|tests/tsverify_corpus.rs|tests/tscache_corpus.rs)
            [ -z "$corpus" ] && corpus="$p"; [ -z "$why" ] && why="$p" ;;
        esac
        case "$p" in
        docs/threadsnake-deviations.md) [ -z "$why" ] && why="$p (the oracle reads it)" ;;
        docs/*) ;;
        */*) [ -z "$why" ] && why="$p" ;;
        *.md) ;;
        *) [ -z "$why" ] && why="$p" ;;
        esac
    done
    if [ "$milestone" = 1 ]; then
        printf 'workspace\t--milestone\n'
    elif [ -z "$why" ]; then
        printf 'lib\tdocs only\n'
    else
        printf 'fast\t%s\n' "$why"
        [ -n "$corpus" ] && printf 'corpus\t%s\n' "$corpus"
    fi
    [ "$milestone" = 1 ] && printf 'debug\t--milestone\n'
    return 0
}

# Other gates running now (#74): processes running a gate.sh (as the
# command, or a shell's script), not this one or its own children, and not a --select
# (a lib test's, inside a gate). One gate at a time: a second gate's export,
# waiting on cargo's lock, ends up older than the first's build in the one
# GATE_TARGET and runs the first's binary, and its rm -rf deletes the
# first's tree (verifier #73). By process, not a lock file (Maddy).
gates_running() {
    ps -axo pid=,ppid=,args= | awk -v me=$$ '
        { pid = $1; up[pid] = $2; $1 = ""; $2 = ""; args[pid] = $0 }
        END {
            for (p in args) {
                n = split(args[p], a, " ")
                g = (n >= 1 && a[1] ~ /gate\.sh$/) || (n >= 2 && a[1] ~ /sh$/ && a[2] ~ /gate\.sh$/)
                if (!g || index(args[p], "--select") || index(args[p], "--others")) continue
                q = p; mine = 0
                while (q != "" && q > 1) { if (q == me) { mine = 1; break }; q = up[q] }
                if (!mine) print p
            }
        }'
}

milestone=0
if [ "${1:-}" = "--others" ]; then
    gates_running
    exit 0
fi
if [ "${1:-}" = "--select" ]; then
    shift
    [ "${1:-}" = "--milestone" ] && milestone=1
    select_suites $milestone
    exit 0
fi
[ "${1:-}" = "--milestone" ] && { milestone=1; shift; }
base=${1:-HEAD}
others=$(gates_running | tr '\n' ' ')
if [ -n "$others" ]; then
    echo "gate: another gate is running (pid $others): one at a time (#74)"
    exit 3
fi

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
# Two test binaries' tests at a time, and two workers inside each corpus
# suite (TS_ORACLE_JOBS: the oracle, tsverify_corpus, tscache_corpus): at
# 4x4 the corpus suites held ~800% CPU while Maddy used the Mac (lead, 2026-10-17).
export TS_ORACLE_JOBS=${TS_ORACLE_JOBS:-2}

status=0
run() {
    echo "-- $*"
    nice -n 15 "$@" -- --test-threads=2 2>&1 | grep -E '^test result|FAILED|panicked|^error|differ|skipped'
    [ "${PIPESTATUS[0]}" = 0 ] || status=1
}
case "$sel" in
lib*) run cargo test --release --lib ;;
workspace*) run cargo test --release --workspace ;;
fast*)
    tests=()
    for t in tests/*.rs; do
        t=$(basename "$t" .rs)
        case "$t" in tsverify_corpus|tscache_corpus) ;; *) tests+=(--test "$t") ;; esac
    done
    run cargo test --release --lib --bins "${tests[@]}"
    run cargo test --release -p honeycrisp-web
    if echo "$sel" | grep -q '^corpus'; then
        run cargo test --release --test tsverify_corpus --test tscache_corpus
    fi ;;
esac
if echo "$sel" | grep -q '^debug'; then
    run cargo test --lib --test threadsnake_oracle --test threadsnake_pythia
fi
echo "gate $tree: $([ $status = 0 ] && echo passed || echo FAILED)"
cd / && rm -rf "$d"
exit $status
