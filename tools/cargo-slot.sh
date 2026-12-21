#!/bin/bash
# Runs a cargo command once one of the machine's build slots is free.
# Usage: cargo-slot.sh cargo nextest run ...   (any command; run from your worktree)
# Two slots machine-wide; each run gets CARGO_BUILD_JOBS=3 and should use nextest -j 3.
# Refuses (exit 99) while disk free is under 15 GB.
# Uses sccache when installed (KIZUNA_NO_SCCACHE=1 turns it off).
# Which crates to test: tools/affected-crates.py <base> (prints -p flags).
D="${KIZUNA_SLOT_DIR:-${TMPDIR:-/tmp}/kizuna-cargo-slots}"
SLOTS=2
mkdir -p "$D"
export CARGO_BUILD_JOBS=3
# One compile cache shared by every worktree (sccache strips the worktree's own
# root from paths, so the same crate compiled in two worktrees hits once).
if command -v sccache >/dev/null 2>&1 && [ -z "${KIZUNA_NO_SCCACHE:-}" ]; then
  export RUSTC_WRAPPER=sccache CARGO_INCREMENTAL=0
  export SCCACHE_BASEDIRS="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
  export SCCACHE_CACHE_SIZE="${SCCACHE_CACHE_SIZE:-40G}"
fi
while :; do
  free=$(df -g / | tail -1 | awk '{print $4}')
  if [ "$free" -lt 15 ]; then echo "cargo-slot: DISK LOW (${free} GB free), not running" >&2; exit 99; fi
  for s in $(seq 1 $SLOTS); do
    if mkdir "$D/$s" 2>/dev/null; then
      echo $$ > "$D/$s/pid"
      trap 'rm -rf "$D/$s"' EXIT INT TERM
      "$@"
      exit $?
    fi
    p=$(cat "$D/$s/pid" 2>/dev/null)
    if [ -n "$p" ] && ! kill -0 "$p" 2>/dev/null; then rm -rf "$D/$s"; fi
  done
  sleep 20
done
