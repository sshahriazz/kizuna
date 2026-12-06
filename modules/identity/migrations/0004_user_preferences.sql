-- Preferences that follow the person to every device (slice 3.6;
-- docs/03-DATABASE-DESIGN.md §5.2; owner decision 2026-12-04). The table
-- came with 0001; 3.6 starts using it. 'appearance' = theme, density, text
-- size, accessibility, rebound shortcuts; 'layout' = pane widths, collapsed
-- sidebar, open right panel, collapsed categories and DMs. The value's keys
-- are the contract's (kizuna.identity.v1.Preferences and LayoutState); a
-- patch is merged under the row's lock, and a change bumps the version.
-- A row is made empty (version 0: never changed) the first time it is
-- locked; nothing has written one before this.
ALTER TABLE identity.user_preferences ALTER COLUMN version SET DEFAULT 0;
