# Kizuna task runner. `just` lists recipes. CI runs the same recipes.
set shell := ["bash", "-euo", "pipefail", "-c"]

# Binary size budgets (MB). `just size` fails if a release binary exceeds them.
server_budget_mb := "25"
desktop_budget_mb := "40"
# Profile used to ship each binary (chosen from measurements, see docs/DEV-SETUP.md).
server_profile := "release"
desktop_profile := "release-small"

default:
    @just --list

# Everything CI checks, in the same order.
check: fmt-check boundaries clippy test deny licences

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all --check

# Layer rules: modules never depend on modules, features never on features (docs/02-ARCHITECTURE.md §3).
boundaries:
    cargo xtask check-boundaries

clippy:
    cargo clippy --workspace --all-targets --message-format=short -- -D warnings

test:
    cargo nextest run --workspace

# Licences, advisories, banned crates, trusted sources.
deny:
    cargo deny --log-level error check

# Licence gate self-test, embedded notices current, infra images registered (slice 0.5).
licences:
    cargo xtask licence-gate-selftest
    cargo xtask licences --check
    cargo xtask check-infra-licences

# Regenerate the embedded third-party notices after a dependency change; commit the result.
notices:
    cargo xtask licences

# Run the desktop client (debug build). Polls KIZUNA_SERVER_URL (default http://127.0.0.1:7400).
desktop:
    cargo run -p kizuna-desktop

# The design-system Gallery: tokens, themes, type, depth, motion (slice 1.1).
gallery:
    cargo run -p kizuna-desktop -- --gallery

# Frame-time bench: 100 000 messages scrolled, loaded and appended with real text
# shaping and GPU rendering, headless (no window). Fails on any frame over 16 ms (slice 1.8).
bench-list:
    cargo bench -p kizuna-ui-gallery --bench virtual_list

# Frame-time bench for the whole app window (typing, pointer, switching
# channels), headless. Compare before and after a change; fails over 16 ms.
bench-app:
    cargo bench -p kizuna-desktop --bench app_frames

# Accessibility-tree snapshots from real windows (slices 1.3, 1.10; macOS). Opens
# and focuses a window per screen, one after another, for ~3 min: don't type
# meanwhile. `UPDATE=1 just a11y` rewrites them; `ONLY=screens/people just a11y`
# checks only the snapshots whose name starts with that.
a11y:
    KIZUNA_UPDATE_SNAPSHOTS="${UPDATE:-}" KIZUNA_A11Y_ONLY="${ONLY:-}" cargo test -p kizuna-desktop --test a11y_tree

# Screenshots of the shell, the Gallery and every screen, drawn headless (no
# window opens, nothing takes focus): target/shots/<theme>/<screen>.png.
# Compared with the baseline (`just shots-accept`): what changed goes to
# target/shots-diff/, and it fails if anything did.
# THEMES=dark ONLY=settings WIDTH=480 SUFFIX=-narrow HOVER=x,y TAB=n just shots
shots:
    cargo test -p kizuna-desktop --test shots

# Keeps this run of `just shots` (same variables) as its baseline.
shots-accept:
    ACCEPT=1 cargo test -p kizuna-desktop --test shots

# The screen-inventory checklist (slice 1.10): every item of the software design
# §6.3 shown by some screen; `UPDATE=1 just inventory` rewrites docs/design/screen-inventory.md.
inventory:
    KIZUNA_UPDATE_SNAPSHOTS="${UPDATE:-}" cargo test -p kizuna-desktop --test inventory

# The mock-to-live transition ledger: every inventory item mapped to the slice that
# makes it real and to the one catalog entry (contracts/catalog.toml) for each piece
# of data or command it uses; `UPDATE=1 just ledger` rewrites docs/design/transition-ledger.md.
ledger:
    KIZUNA_UPDATE_SNAPSHOTS="${UPDATE:-}" cargo test -p kizuna-desktop --test ledger

# Run the server binary with arguments, e.g. `just server version`.
server *args:
    cargo run -p kizuna-server -- {{args}}

# Run a server node: /livez, /readyz, dependency probes every second.
serve:
    cargo run -p kizuna-server -- serve

# Bring every module's schema up to date, as the schema owner (kizuna_migrator).
migrate:
    cargo run -q -p kizuna-server -- migrate

# Check every dependency once (exit 1 if a required one fails).
doctor:
    cargo run -q -p kizuna-server -- doctor

# Slice 2.1's done-check: stops a throwaway Postgres (never yours) under a
# running node for 6 s; passes if no socket dropped, the breaker opened and
# closed, and nothing restarted. Needs Postgres binaries (PG_BIN, pg_config
# or Postgres.app).
chaos-pg-restart:
    cargo build -q -p kizuna-server
    python3 -I tools/chaos/pg_restart_check.py

# Slice 2.6's chaos suite (the nightly `Chaos` workflow runs the same): a
# throwaway stack (its own Postgres, SpiceDB, OpenBao, Toxiproxy and a release
# server with chaos tooling on), `loadgen soak` sending through the proxy, and
# each scenario breaking one thing: Postgres or SpiceDB stopped, every task
# killed, sessions dropped, the network cut, latency. Passes if nothing is
# lost, duplicated or reordered and everything recovers; the report is in
# target/chaos/report.md. `just chaos network-cut,latency` runs some. Needs
# spicedb, bao and toxiproxy-server on PATH, and Postgres binaries.
chaos only="":
    CARGO_BUILD_JOBS=4 cargo build -q --release -p kizuna-server -p kizuna-loadgen
    python3 -I tools/chaos/chaos.py suite {{ if only == "" { "" } else { "--only " + only } }}

# A fresh local node with its per-IP limits raised (it all comes from
# 127.0.0.1); macOS allows 10240 open files per process, just enough.
# Slice 2.3's done-checks: N sessions (10k) held 70 s, none dropped; a closed session reconnects by itself.
soak connections="10000":
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build -q -p kizuna-server
    cargo build -q --release -p kizuna-client-core --example gateway_soak
    ulimit -n 10240
    KIZUNA__GATEWAY__MAX_SESSIONS=$(( {{connections}} + 1000 )) \
    KIZUNA__GATEWAY__IP_CONNECTS_PER_MINUTE=1000000 \
    KIZUNA__GATEWAY__IP_CONNECT_BURST=$(( {{connections}} + 1000 )) \
    KIZUNA__GATEWAY__IP_MAX_SESSIONS=$(( {{connections}} + 1000 )) \
        ./target/debug/kizuna serve > target/soak-serve.log 2>&1 & pid=$!
    trap 'kill $pid 2>/dev/null' EXIT
    for _ in $(seq 1 100); do curl -sf -o /dev/null http://127.0.0.1:7400/livez && break; sleep 0.1; done
    (peak=0; while kill -0 $pid 2>/dev/null; do r=$(ps -o rss= -p $pid || echo 0); [ "${r// /}" -gt "$peak" ] && peak=${r// /} && echo $peak > target/soak-rss.txt; sleep 2; done) &
    ./target/release/examples/gateway_soak soak --connections {{connections}}
    echo "  server memory at its peak: $(( $(cat target/soak-rss.txt) / 1024 )) MiB (debug build)"
    ./target/release/examples/gateway_soak reconnect

# Local NATS with JetStream (Homebrew's service starts it WITHOUT JetStream).
nats:
    mkdir -p ~/.kizuna/nats
    nats-server -js -sd ~/.kizuna/nats -a 127.0.0.1 -p 4222 -m 8222

# Slice 6.1's load test on this machine (release build): recreates the local
# database LOADGEN_DATABASE_URL (default postgres://localhost:5432/kizuna_loadgen),
# starts its own in-memory SpiceDB, dev-mode OpenBao (`bao`) and server on ports
# of their own (config/kizuna.loadgen.toml), seeds `connections` people in
# workspaces of 50, then sends `rate` messages a second for `duration` seconds.
# Fails over the budget: delivery p99 ≥ 100 ms, anything lost or duplicated,
# subscribers of a channel seeing different orders, any error. Report:
# target/loadgen/report.json. The 10k target: `just loadgen 10000`. More:
# `cargo run -p kizuna-loadgen -- help run`.
loadgen connections="5000" rate="200" duration="60":
    tools/loadgen/local.sh {{connections}} {{rate}} {{duration}}

# The human check of slice 6.1: two sessions in one channel taking turns
# (`rate` messages a second in all); p99 < 100 ms, both see one order.
loadgen-two-clients rate="4" duration="30":
    TWO_CLIENTS=1 tools/loadgen/local.sh 2 {{rate}} {{duration}}

# SSH tunnel to an internal environment's services, until Ctrl-C (dev is public): KIZUNA_ENV=prod just tunnel
tunnel:
    deploy/dokploy/scripts/tunnel.sh

# Restore drill in a throwaway Dokploy compose (slice 2.11; deploy/RUNBOOK-recovery.md §4):
# KIZUNA_ENV=dev just restore-drill [local|offsite] ["2026-12-05 10:00:00+00"]
restore-drill source="local" target="":
    deploy/dokploy/scripts/restore-drill.sh --source {{source}} {{ if target != "" { "--target '" + target + "'" } else { "" } }}

# End-to-end: build, run `doctor`, start `serve`, assert /livez and /readyz over HTTP.
e2e:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build -q -p kizuna-server
    ./target/debug/kizuna doctor
    ./target/debug/kizuna serve & pid=$!
    trap 'kill $pid 2>/dev/null' EXIT
    for _ in $(seq 1 100); do curl -sf -o /dev/null http://127.0.0.1:7400/livez && break; sleep 0.1; done
    test "$(curl -s http://127.0.0.1:7400/livez)" = ok && echo "✓ /livez ok"
    for _ in $(seq 1 50); do code=$(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:7400/readyz); [ "$code" = 200 ] && break; sleep 0.1; done
    test "$code" = 200 && echo "✓ /readyz 200 ($(curl -s http://127.0.0.1:7400/readyz | python3 -c 'import sys,json; print(json.load(sys.stdin)["overall"])'))"

# Optimised, shippable binaries in target/dist/.
dist:
    cargo build --profile {{server_profile}} -p kizuna-server
    # Without the Gallery and inspector (`dev-tools`).
    cargo build --profile {{desktop_profile}} -p kizuna-desktop --no-default-features
    mkdir -p target/dist
    cp target/{{server_profile}}/kizuna target/dist/
    cp target/{{desktop_profile}}/kizuna-desktop target/dist/
    @ls -lh target/dist

# This Mac's installable app: target/dist/Kizuna-<version>-macos-<arch>.dmg,
# without the Gallery and Developer menu. For a dev or prod build set
# KIZUNA_CHANNEL and KIZUNA_DEFAULT_SERVER_URL (the release workflow does).
package:
    cargo build --profile {{desktop_profile}} -p kizuna-desktop --no-default-features
    CHANNEL="${KIZUNA_CHANNEL:-local}" VERSION="${KIZUNA_RELEASE:-}" deploy/desktop/package-macos.sh target/{{desktop_profile}}/kizuna-desktop target/dist

# Bump the version and date CHANGELOG.md's Unreleased notes (docs/RELEASING.md).
release version:
    cargo xtask release {{version}}

# Redraw the app icons for macOS, Windows and Linux, both channels.
icons:
    python3 deploy/desktop/make_icons.py

# Build dist binaries and enforce the size budgets.
size: dist
    #!/usr/bin/env bash
    set -euo pipefail
    fail=0
    check() { # name path budget_mb
      local bytes; bytes=$(wc -c < "$2" | tr -d ' ')
      local mb; mb=$(awk "BEGIN { printf \"%.2f\", $bytes/1048576 }")
      if awk "BEGIN { exit !($bytes > $3*1048576) }"; then
        echo "✗ $1: ${mb} MB exceeds budget $3 MB"; fail=1
      else
        echo "✓ $1: ${mb} MB (budget $3 MB)"
      fi
    }
    check "kizuna (server, {{server_profile}})"           target/dist/kizuna         {{server_budget_mb}}
    check "kizuna-desktop (client, {{desktop_profile}})"  target/dist/kizuna-desktop {{desktop_budget_mb}}
    exit $fail

# Same code as release plus separate debug info, for profiling and crash symbolication.
release-debug:
    cargo build --profile release-debug -p kizuna-server -p kizuna-desktop
