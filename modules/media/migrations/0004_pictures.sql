-- Slice 11.5: profile pictures and workspace icons (docs/02 §9.45,
-- docs/03 §5.7). A picture goes up the file path as any file, a row here
-- with no channel and its kind in `picture`; the person's app makes it
-- (square, small), the server checks it from its header only. Put on a
-- profile or a workspace it is `used_at` (kept: the sweep takes only
-- unused unsent rows); replaced or removed, it is `deleted` and its
-- bytes swept.
ALTER TABLE media.attachments
  ALTER COLUMN channel_id DROP NOT NULL,
  ADD COLUMN picture text CHECK (picture IN ('avatar', 'icon')),
  ADD COLUMN used_at timestamptz,
  ADD CONSTRAINT attachments_place
    CHECK ((channel_id IS NULL) = (picture IS NOT NULL)),
  ADD CONSTRAINT attachments_icon_workspace
    CHECK (picture IS DISTINCT FROM 'icon' OR workspace_id IS NOT NULL);
