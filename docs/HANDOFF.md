# Handoff: carrying on from another machine

Written on 2026-12-10, when the owner moved to a new machine in the middle of the desktop v2 rebuild. Main holds everything finished so far. Unfinished work is on five `wip/*` branches on GitHub.

## 1. Set up the new machine

1. Clone the repo, or pull it if you already have it: `git pull`.
2. Install the tools in [DEV-SETUP.md](DEV-SETUP.md): rustup, which reads `rust-toolchain.toml` (Rust 1.100.1 with the wasm32 target), `just`, `cargo-nextest`, `cargo-deny` and python3. Then add the build cache the agents use:
   ```
   brew install sccache
   ```
3. Sign in to `gh` (`gh auth login`).
4. Sign in to the Dokploy CLI. Create a fresh API key in the Dokploy dashboard first; the old one is due to be rotated anyway. Never put the key in the repo.
5. Optional: copy Claude's memory from the old machine. It lives in `~/.claude/projects/<repo path with / replaced by ->/memory/`. A copy is on the temporary branch `handoff/memory`; its README has the commands, and the branch is deleted once copied. Everything an agent needs to continue is in this file and the plan; the memory only adds older background.

Build folders (`target/agents/…`) aren't copied. The first build on the new machine is cold and takes about 15–30 minutes.

## 2. What the agent does first

1. Read this file, then the section "Work in progress at the device switch" at the top of [CLIENT-WORKLIST.md](CLIENT-WORKLIST.md). It lists each `wip/*` branch, what state it's in, and the questions already decided. Don't ask those again.
2. `git fetch` and check that the five branches exist: `git branch -r --list 'origin/wip/*'`.
3. Read each branch's handoff note: `git log -1 --format=%B origin/wip/<name>`. C18/C19 has two commits, so use `-2` there.
4. Resume in this order. Each task is one agent, working in its own worktree branched from the `wip/*` head and rebased onto main:
   1. **K15** (`wip/k15-menus`): almost done. It only needs its tests, a11y baselines and gate.
   2. **K17** (`wip/k17-list-items`): finish its tests. Compile it together with K15 if both are ready (see "Batches" below).
   3. **C18/C19** (`wip/c18-c19-engine`): C18 only needs the gate; C19 continues from its note.
   4. **K16** (`wip/k16-overlays`) and **K18** (`wip/k18-avatars-badges-chips`): finish writing both, then compile them together.
5. When a task lands on main:
   - mark it ✅ in the worklist with a dated note;
   - delete its `wip/*` branch with `git push origin --delete wip/<name>`;
   - remove its row from the handoff table at the top of the worklist.

   Once all five have landed, delete that section and this file.
6. After that, carry on in plan order from [CLIENT-WORKLIST.md](CLIENT-WORKLIST.md): K19, K20 and so on, then the C and T tasks whose prerequisites are ✅.

## 3. How the work runs

The plan is [CLIENT-WORK.md](CLIENT-WORK.md); status lives in [CLIENT-WORKLIST.md](CLIENT-WORKLIST.md).

### Agents

- At most 5 agents at a time and at most 2 compiling at once. Subagents run on Opus.
- **Big builds run alone** (owner, 2026-12-10): a cold folder, anything workspace-wide, the kit with the Gallery or the whole app compiles one at a time. Small scoped builds on a warm folder may run in parallel.
- **Writers first.** A new task's agent writes code without running cargo until the lead says "go: compile". That keeps the two build slots for real builds.

### Batches

- Writers work one task each.
- Tasks in the same area are compiled and gated together as one batch: kit tasks (K…) together, engine tasks (C…) together.
- The two areas can use the two slots in parallel.
- If a build slot is idle, a single finished task may compile on its own.

### Builds

- Each builder has its own folder, `CARGO_TARGET_DIR=target/agents/<name>`. Kit builds use `k7` and engine builds use `t2`. Never build into the repo root's `target/`.
- Builder settings: `RUSTC_WRAPPER=sccache CARGO_BUILD_JOBS=3 CARGO_INCREMENTAL=0`, and nextest with `-j 3`.
- If the kit's build script fails on font paths after a folder moves, `touch client/ui-kit/build.rs`.

### Disk

- Stop any build if free disk drops under 15 GB.
- Cargo never removes old build outputs. Prune anything untouched for 6 hours with:
  ```
  find target/agents/*/debug/build -mindepth 2 -maxdepth 2 -type d -mmin +360 -exec rm -rf {} +
  ```

### No GUI from agents

- No `just gallery`, `just shots` or `cargo run`.
- No plain `cargo test -p kizuna-desktop`, which opens windows. Use nextest on named crates.

### The gate (per task or batch)

- `cargo fmt --all --check`
- clippy `-D warnings` on the touched crates, all targets
- nextest on them
- `cargo xtask check-boundaries`
- `cargo deny --log-level error check`
- For portable crates: `just portable`.
- For the kit:
  - `python3 docs/design/tokens.py --check --strict` and `python3 docs/design/kit_icons.py --check`;
  - a11y baselines with `KIZUNA_UPDATE_A11Y=1`.
- Never hand-edit generated design files. Change the inputs (`palette_model.py`, `geometry.py`, `motion.py`), then run `palette.py` → `tokens.py` → `KIZUNA_UPDATE_TOKENS=1`.

### Reviews and decisions

- 🔍 tasks get an independent read-only reviewer before they merge.
- The approved design page (docs/04) is the spec. Ask the owner only about a genuine conflict: a GPUI limit, accessibility, or a cross-identity rule. When a spec fill fails contrast, contrast decides.

### Commits

- Commit locally to main, one squashed commit per task, with a "Plan: X done" commit marking the worklist.
- Messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Pushing main is fine. Deploys need the owner.
- Use the Dokploy CLI/API only; never SSH into the server.
