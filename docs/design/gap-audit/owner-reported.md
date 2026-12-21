# Owner-reported (2026-12-18), all P0 unless noted
1. Reactions UI missing (add/react on a message).
2. Threads incomplete.
3. Reply to a message missing.
4. Attachment previews missing.
5. Workspace settings pages: UI glitches.
6. Right-side panel open/close animation broken.
7. Composer stretches full width while the message list stays centered (column width mismatch).

# Owner-reported (2026-12-21), from a screenshot of the running app; all go to batch 4
8. **Fixed (0c52510b; name colour 1696ea81).** **Account strip never shows (P0).** The sidebar lays the strip out as a cached view with no height (`apps/kizuna-desktop/src/shell/sidebar.rs:436-441`, `flex_none().w_full()` only). A cached view is laid out from its style alone, so it gets 0 px and disappears whenever a screen reader is off; with one on, `a11y::cached` uses a plain div and it shows, which is why the tests passed. Fix: give it the strip's height (or measure it with the helper in `client/ui-kit/src/a11y/cached.rs`), plus a test that runs with a11y off. Hides presence, status, profile and settings.
9. ~~The active-workspace pill sits beside the "+" tile.~~ Not a bug: the full-size screenshot shows it beside the active workspace.
10. **Fixed (5f916d15).** The presence mark now hangs a quarter of its size past the avatar's corner (kit `avatar/size.rs`), so it never covers the initials. The DM row's presence dot covered the person's initial in the avatar.
11. **Fixed (0abf685d).** No "+" on category rows or on a team's "Channels" heading (v1 `server_channels.rs` `create_button`: shown when you may create channels; a category's "+" creates the channel in that category). The Direct messages header already has its "+", shown on hover and focus (docs/04 §9.5).
12. ~~An empty category shows nothing.~~ Matches v1: an empty category shows only its heading (v1's "No channels you can see yet." is for a list with no channels at all).
13. **Checked (5f916d15): matches v1.** The sidebar hides first (below 700 px it is the rail plus an overlay) and the main pane keeps at least `main_min`; a sweep test over every width covers it (`shell_layout.rs`). To check: at a narrow window width the main pane disappears; compare with v1 (does the sidebar collapse first?).
14. **Fixed for the jump pill (9d64ba40); the rule is now in the writer brief.** **Hover leak (P0).** Seen in the workspace menu ("My server" dropdown): with it open, moving the pointer over it also shows the hover look on controls underneath. Headless checks (2026-12-21) did not reproduce it: two kit tests (`client/ui-kit/tests/menu.rs`, `nothing_behind_*`) and a probe that logged every pressable's pointer moves while sweeping the open workspace menu in the shell, with motion on and off, found nothing under the menu hovered. So the cause is outside GPUI's hit-testing as the tests drive it (real macOS event timing, a cached view's paint reused with an old hover look, or translucency). Next: the owner's exact steps or a short screen recording; then reproduce in the running app.
15. **Fixed (b6af2a39).** The newest message lit up after a click into the list (the keyboard's place drawn as if selected); it now lights only while the keyboard moves.

# Found during Phase A batches (to fix; not owner-reported)
16. **Fixed (5f916d15).** Focus lost to nothing lands back in its pane (kit `Regions::recover`), else the main pane. Switching workspace through `Nav::open_workspace` drops focus to nothing when the focused place goes away (found by batch 3; a rail click doesn't hit it). Batch 4 (rail and sidebar).
17. **Deferred and tracked (owner 2026-12-21).** GPUI does not replay a cached view's accessibility nodes on reuse, so `a11y::cached` can't cache while the tree is on without a patched gpui-pre carried through upgrades; the owner chose to defer it. While a screen reader is active, pane motion redraws every view each frame (`a11y::cached` draws plain children when the tree is on). The fix belongs in `a11y::cached` (the kit) once a gpui-pre patch is approved.
18. G39 avatar pictures and chosen colours: after 1a and 1b land; the colour mapping (16 chosen colours onto docs/04 §2.2's 6 hues) waits on the owner.
