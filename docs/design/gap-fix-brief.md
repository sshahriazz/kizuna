# Gap-fix batches: shared brief for writer agents (Kizuna desktop v2)

Written for the agents that build the fix batches in [v2-gap-audit.md](v2-gap-audit.md). The raw audits behind it are in [gap-audit/](gap-audit/).

Repo: /Users/macbookpro/Desktop/projects/projects (main). Rust, GPUI 0.3.16 (gpui-pre).
The spec for this work: **docs/design/v2-gap-audit.md** — your batch's row in "Fix plan", the G-rows it closes (P0/P1 tables, with file:line evidence), and the **"Owner decisions (answered 2026-12-18)"** section, which overrides anything older (docs/04 included; update docs/04 where a decision changes it).

## The owner's rule (why this work exists)
The owner tried the app after S13–S19 were "done" and found core features missing (reply, reactions, threads, attachments) and glitches. Now:
- **The v1 sample is the UX spec.** `git show ui-v1:<path>` (tag `ui-v1`; e.g. `git ls-tree -r ui-v1 features/messaging`). Reuse its layout and interactions; never a simplified version.
- **Nothing is deferred.** Every G-row in your batch is built fully. Only what the server truly lacks may show "coming soon" in place (and say so in your report). Do not move work into F-rows to finish faster. If something truly can't be done in this batch, stop and report it instead.
- **Look, don't assume.** Check every interaction against the sample and docs/04: hover, focus, keyboard, right-click, empty, loading, error states, reduce motion, high contrast, all three identities (Matsuri, Washi, Sumi), light and dark.

## Engineering rules (mandatory)
- Your own worktree: `git worktree add /Users/macbookpro/Desktop/projects/kizuna-<batch> -b <batch> main`. Commit there (one commit per batch, or one per writer for split batches), message "<Batch name>: …". Don't push, don't touch main.
- Your own build folder: `mkdir -p /Users/macbookpro/Desktop/projects/projects/target/agents/<batch> && cp -cR /Users/macbookpro/Desktop/projects/projects/target/debug /Users/macbookpro/Desktop/projects/projects/target/agents/<batch>/debug` (APFS clone; skip if target/debug is missing), then `export CARGO_TARGET_DIR=/Users/macbookpro/Desktop/projects/projects/target/agents/<batch> CARGO_INCREMENTAL=0`, and touch the tracked .rs files, client/ui-kit/build.rs and the fonts.
- **Every cargo command goes through** `tools/cargo-slot.sh (in the repo; run it from your worktree)` (read it first). It caps machine heat (2 slots, 3 jobs) and exits 99 when disk < 15 GB: then stop and report. nextest `-j 3`.
- **No GUI:** never `cargo run`, never plain `cargo test -p kizuna-desktop` (opens windows). Use `cargo nextest run` (the desktop's headless test targets are fine). No browser, no network beyond cargo; never touch the dev server, Dokploy or ZITADEL.
- Architecture: logic in GPUI-free crates (client/view, client/engine, client/store); features use the kit only (no raw styles; tokens); no feature-to-feature dependency; files ≤ 500 lines (split into focused modules); strict lints. New dependencies: none, except the owner-approved small audio crate for notification sounds (batch-specific). Use Context7 for any library API you're unsure of.
- **UI fixes go in the kit (owner, 2026-12-21).** A visual or interaction bug is fixed in the kit primitive behind it (press wiring, overlays and anything floating over content, `a11y::cached` regions, the virtual list's plate, text roles, `focus::window_root`) so every screen inherits the fix, with a kit test. Patch a feature crate only for what is truly that screen's own. Anything drawn over other content (a pill, a toolbar, a popup) blocks the pointer from what is under it (`block_mouse_except_scroll`, or `occlude` when the wheel shouldn't pass), so nothing below takes the hover.
- Tests for every behaviour: view-model tests, headless desktop tests (keyboard paths, focus, a11y snapshots — update baselines deliberately with `KIZUNA_UPDATE_A11Y=1` on the specific test and check the diff), render counts where the batch touches cached views.
- docs: update docs/04 for any behaviour/wording the batch changes or adds; mark each G-row you close in docs/design/v2-gap-audit.md (add "Fixed in <batch> (<commit>)" to its row); don't edit docs/CLIENT-WORK.md / CLIENT-WORKLIST.md except where your batch row says.

## Gate (before reporting)
fmt; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo nextest run` on every crate you touched plus kizuna-desktop (`-j 3 --no-fail-fast`); `cargo xtask check-boundaries`; `python3 docs/design/doc_lint.py`; `python3 docs/design/tokens.py --check --strict` if tokens changed.

## Report (≤ 400 words)
Commit id; each G-row closed (one line each, with how); anything shown as coming soon and why (server lacks X); docs changed; tests added; gate counts; open questions. Be honest: list anything not finished.
