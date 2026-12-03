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
check: fmt-check boundaries clippy test deny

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

# Run the desktop client (debug build).
desktop:
    cargo run -p kizuna-desktop

# Run the server binary with arguments, e.g. `just server version`.
server *args:
    cargo run -p kizuna-server -- {{args}}

# Optimised, shippable binaries in target/dist/.
dist:
    cargo build --profile {{server_profile}} -p kizuna-server
    cargo build --profile {{desktop_profile}} -p kizuna-desktop
    mkdir -p target/dist
    cp target/{{server_profile}}/kizuna target/dist/
    cp target/{{desktop_profile}}/kizuna-desktop target/dist/
    @ls -lh target/dist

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
