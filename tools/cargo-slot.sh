#!/bin/bash
# Runs a cargo command once one of the machine's build slots is free.
# Usage: cargo-slot.sh cargo nextest run ...   (any command; run from your worktree)
# Two slots machine-wide; each run gets CARGO_BUILD_JOBS=3 and should use nextest -j 3.
# Refuses (exit 99) while disk free is under 15 GB.
# Uses sccache when installed (KIZUNA_NO_SCCACHE=1 turns it off).
# Which crates to test: tools/affected-crates.py <base> (prints -p flags).
D="${KIZUNA_SLOT_DIR:-${TMPDIR:-/tmp}/kizuna-cargo-slots}"
SLOTS=2
# A run that holds a slot longer than this is stopped (a hung test must not
# block every other agent for hours). Override with KIZUNA_SLOT_MAX (seconds).
MAX="${KIZUNA_SLOT_MAX:-5400}"
killtree() { for c in $(pgrep -P "$1"); do killtree "$c"; done; kill -TERM "$1" 2>/dev/null; }
# nextest's own 5-minute hang timeout does not stop a test run with
# --no-capture, so gate runs refuse it.
for a in "$@"; do
  case "$a" in --nocapture|--no-capture) echo "cargo-slot: run nextest without $a (it disables the hang timeout); use a single named test outside the slot to see output" >&2; exit 98;; esac
done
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
      "$@" &
      cpid=$!
      ( sleep "$MAX"; echo "cargo-slot: still running after ${MAX}s, stopping it" >&2; killtree "$cpid" ) &
      wpid=$!
      wait "$cpid"; rc=$?
      killtree "$wpid" 2>/dev/null
      exit $rc
    fi
    p=$(cat "$D/$s/pid" 2>/dev/null)
    if [ -n "$p" ] && ! kill -0 "$p" 2>/dev/null; then rm -rf "$D/$s"; fi
  done
  sleep 20
done
