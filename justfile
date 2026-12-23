# Kizuna task runner. `just` lists recipes. CI runs the same recipes.
set shell := ["bash", "-euo", "pipefail", "-c"]

# Binary size budgets (MB). `just size` fails if a release binary exceeds them.
server_budget_mb := "25"
# The desktop's budget and profile, unused while v1 is archived (task P5);
# they come back into `dist` and `size` with v2's app.
desktop_budget_mb := "40"
# Profile used to ship each binary (chosen from measurements, see docs/DEV-SETUP.md).
server_profile := "release"
desktop_profile := "release-small"

default:
    @just --list

# Everything CI checks, in the same order (CI also proves .sqlx/ against a fresh database and runs `bench-list` with
# the floor off; `deny` and `licences` are the Licences workflow's).
check: fmt-check boundaries portable check-catalog ledger check-design clippy test deny licences

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all --check

# Layer rules: modules never depend on modules, features never on features (docs/02-ARCHITECTURE.md §3);
# design tokens and kit components (docs/04 §9.4, §13); portable crates (ADR 038, docs/02 §17) reach no
# GPUI, sockets, threads, clock reads or keychain, and take Tokio's `sync` only, in their dependencies or code;
# their [lints] copy the workspace's and forbid unwrap, expect, unchecked indexing and panic (no drift, no lowering);
# v2 UI crates (kit, Gallery, desktop app, features; CLIENT-WORK V1.8) spell no raw sizes, colours or durations outside
# the kit's token layer, animate only in the kit, keep files ≤ 500 lines, never name the active identity outside
# Settings → Appearance and the Gallery, cache no theme values, leave a11y_synthetic_children to the press core and
# name no kit state type outside the kit.
boundaries:
    cargo xtask check-boundaries

# Every portable crate (`[package.metadata.kizuna] portable = true`) builds and lints clean (clippy) for wasm32, each on its own (ADR 038).
portable:
    cargo xtask check-portable-targets

# The client contract catalog is consistent: unique names, references resolve, slices exist and come in order, and what
# done slices ship is spelled by contract consts (docs/design/client-contract.md).
check-catalog:
    cargo xtask check-catalog

# The catalog's coverage in the v2 client (CLIENT-WORK V1.8): which entries have a client path, which derived values and
# local state nothing reads yet, which screen-inventory items have no v2 phase (docs/design/inventory-v2.toml).
# Lists planned gaps; fails only on broken data (an unscannable file, a stale catalog tag, a bad phase).
ledger:
    cargo xtask ledger

# Design tokens, palette and contrast pairs are fresh and match docs/04 and every identity part, with no identity left
# a slot (`--strict`; the check runs doc_lint.py too); the kit's icon, emoji and mark files are what kit_icons.py,
# kit_emoji.py and identity/mark.py write (kit_emoji.py offline, from its committed sources). Writes nothing.
check-design:
    python3 docs/design/tokens.py --check --strict
    python3 -I docs/design/kit_icons.py --check
    python3 -I docs/design/kit_emoji.py --check
    python3 -I docs/design/identity/mark.py --check

clippy:
    cargo clippy --workspace --all-targets --message-format=short -- -D warnings

test:
    cargo nextest run --workspace

# The conformance harness (C32; client/conformance): the client's scenarios against the mock and against a real server
# (the server's own tests). The server's side needs Postgres (KIZUNA_TEST_DATABASE_URL) and the `spicedb` binary, as
# `just test` does; without them it says so and skips, unless KIZUNA_REQUIRE_CONFORMANCE=1 (CI), which fails instead.
conformance:
    cargo nextest run --workspace -E 'package(kizuna-client-conformance) | (package(kizuna-server) & test(/^gateway::tests::socket::conformance::/))'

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

# The Gallery (v2): the UI kit's foundation, theme and every registered component, with identity,
# theme, density and text-size switches. A dev tool; opens a window.
gallery:
    cargo run -p kizuna-ui-gallery

# Pictures of every Gallery page in every identity and theme, drawn headless with Metal (no window
# appears): target/shots/<identity>-<theme>/<nn>-<page>.png, compared with the baseline
# (`just shots-accept`); what changed goes to target/shots-diff/, and it fails if anything did.
# Owner-run (macOS); agents and CI never run it.
# ONLY=press IDENTITIES=washi THEMES=dark DENSITY=compact WIDTH=480 SUFFIX=-narrow HOVER=x,y TAB=n just shots
shots:
    KIZUNA_SHOTS=1 cargo test -p kizuna-ui-gallery --test shots

# Keeps this run of `just shots` (same variables) as its baseline.
shots-accept:
    KIZUNA_SHOTS=1 ACCEPT=1 cargo test -p kizuna-ui-gallery --test shots

# Rewrites the Gallery's accessibility snapshots (client/ui-gallery/tests/a11y/<component>.txt)
# from headless windows (no window appears; `just test` checks them); review the diff.
a11y-accept:
    KIZUNA_UPDATE_A11Y=1 cargo nextest run -p kizuna-ui-gallery -E 'binary(a11y)'

# Frame-time bench (T3): the v2 virtual list with 100,000 messages scrolled, loaded and appended,
# with real text shaping and GPU rendering, headless (no window). Fails above v1's floor
# (client/ui-gallery/benches/virtual_list/floor.rs) or on any frame over the 8 ms frame budget.
# The floor was measured on the owner's Mac: `KIZUNA_BENCH_FLOOR=off` reports it without judging
# it, as CI does (T6), judging the frame budget only. Arguments go to cargo (CI builds first with
# `just bench-list --no-run`, so nothing else runs while it measures).
bench-list *args:
    cargo bench -p kizuna-ui-gallery --bench virtual_list {{args}}

# Frame-time bench (T5): the app's shell on the simulated server, headless (no window), with real
# text shaping and GPU rendering: a connection update (the status bar redrawn, every other region
# cached), the pointer, switching channels, the panels' springs and full redraws. Fails above v1's
# floor (apps/kizuna-desktop/benches/app_frames/floor.rs) or on any frame over the 8 ms frame
# budget, if a connection update redraws more than the status bar, or if a cached view differs
# from a full redraw. With GPUI's `profiler` feature: each phase's draw phases and heaviest views.
# Also prints the binding's one entity per topic against events filtered by topic (ADR 038).
# `KIZUNA_BENCH_FLOOR=off` reports the floor without judging it, as for `bench-list`.
bench-app *args:
    cargo bench -p kizuna-desktop --bench app_frames --features profiler {{args}}

# Frame-time bench (K21): the data table with 100,000 rows of twelve columns flicked, read,
# walked by the keys and scrolled sideways, with real text shaping and GPU rendering, headless
# (no window). Fails on any frame over the 8 ms frame budget.
bench-table *args:
    cargo bench -p kizuna-ui-gallery --bench table {{args}}

# Emoji bench (K20, R1): a tick of the emoji clock with 50 emoji on screen and 8 playing (at the
# reaction size, then the jumbo size), and the open picker's preview, Noto's real art, headless (no
# window); the warm-up frames and the stills' uploads are reported. Fails if a tick's p99 is over
# the Row budget (2 ms) or the emoji's own share is over 1 ms.
bench-emoji:
    cargo bench -p kizuna-ui-gallery --bench emoji

# Every still the kit draws from Noto-COLRv1.ttf against the same emoji in NotoColorEmoji.ttf's
# bitmaps (K20; docs/04 §8.8.1), to the tolerance and known differences in
# client/ui-kit/src/emoji/raster/stills_check.rs. Fetches the pinned fonts once (online), then runs
# offline. `KIZUNA_EMOJI_STILLS_OUT=<dir>` draws each still over the tolerance beside its bitmap.
check-emoji-stills:
    python3 -I docs/design/kit_emoji.py --pngs
    cargo nextest run -p kizuna-ui-kit --features noto --run-ignored only --no-capture -E 'test(every_still_matches_noto_s_bitmaps)'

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
    cargo build -q --release -p kizuna-client-host-native --example gateway_soak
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

# Optimised, shippable binaries in target/dist/. v1's desktop app is archived
# (the `ui-v1` git tag) until v2's app exists; its build, `package` and its size
# budget come back with it.
dist:
    cargo build --profile {{server_profile}} -p kizuna-server
    mkdir -p target/dist
    cp target/{{server_profile}}/kizuna target/dist/
    @ls -lh target/dist

# Build the desktop app as the release does and pack it for macOS:
# `just app` (dev channel, talks to kizuna-dev), `just app prod` (with
# KIZUNA_DEFAULT_SERVER_URL set). Then open
# the .dmg in target/app, or run target/release-small/kizuna-desktop.
app channel="dev":
    #!/usr/bin/env bash
    set -euo pipefail
    # The server the app connects to by default (the release's
    # KIZUNA_DEV_SERVER_URL / KIZUNA_PROD_SERVER_URL); dev defaults to kizuna-dev.
    server=${KIZUNA_DEFAULT_SERVER_URL:-}
    if [ -z "$server" ] && [ "{{channel}}" = dev ]; then server=https://kizuna-dev.bitbound.app; fi
    if [ -z "$server" ] && [ "{{channel}}" != local ]; then
      echo "set KIZUNA_DEFAULT_SERVER_URL for a {{channel}} build" >&2; exit 1
    fi
    KIZUNA_CHANNEL={{channel}} KIZUNA_DEFAULT_SERVER_URL=$server KIZUNA_GIT_SHA=$(git rev-parse --short=12 HEAD) \
      cargo build --locked --profile release-small -p kizuna-desktop --no-default-features
    CHANNEL={{channel}} deploy/desktop/package-macos.sh target/release-small/kizuna-desktop target/app
    ls -lh target/app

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
    exit $fail

# Same code as release plus separate debug info, for profiling and crash symbolication.
release-debug:
    cargo build --profile release-debug -p kizuna-server
