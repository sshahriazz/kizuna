# Owner-reported (2026-12-18), all P0 unless noted
1. Reactions UI missing (add/react on a message).
2. Threads incomplete.
3. Reply to a message missing.
4. Attachment previews missing.
5. Workspace settings pages: UI glitches.
6. Right-side panel open/close animation broken.
7. Composer stretches full width while the message list stays centered (column width mismatch).

# Owner-reported (2026-12-21), from a screenshot of the running app; all go to batch 4
8. **Account strip never shows (P0).** The sidebar lays the strip out as a cached view with no height (`apps/kizuna-desktop/src/shell/sidebar.rs:436-441`, `flex_none().w_full()` only). A cached view is laid out from its style alone, so it gets 0 px and disappears whenever a screen reader is off; with one on, `a11y::cached` uses a plain div and it shows, which is why the tests passed. Fix: give it the strip's height (or measure it with the helper in `client/ui-kit/src/a11y/cached.rs`), plus a test that runs with a11y off. Hides presence, status, profile and settings.
9. ~~The active-workspace pill sits beside the "+" tile.~~ Not a bug: the full-size screenshot shows it beside the active workspace.
10. The DM row's presence dot covers the person's initial in the avatar.
11. No "+" buttons in the Channels and Direct messages section headers (add channel, new message).
12. An empty category shows nothing (v1: the heading stays, with a quiet "No channels" line for admins).
13. To check: at a narrow window width the main pane disappears; compare with v1 (does the sidebar collapse first?).
14. **Hover leak (P0).** With a menu or dropdown open, moving the pointer over it also shows the hover look on controls underneath it. GPUI's own rules look right (the overlay wrapper occludes while open, and hover styles are hit-tested), so the cause is still to be found: start with a headless kit test that opens a menu over a pressable row, moves the pointer onto a menu item and asserts the row's `on_hover` reports false, then check the menu's panel bounds against its wrapper, the leaving state, and overlays drawn without the layer (`text_editor/menus`, `features/composer/src/files.rs`).
