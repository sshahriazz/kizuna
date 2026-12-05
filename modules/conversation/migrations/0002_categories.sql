-- Conversation, slice 5.1 (docs/03-DATABASE-DESIGN.md §5.4): categories,
-- the key from channels.category_id, and unique names. Run by
-- `kizuna migrate` as kizuna_migrator; the app connects as kizuna_app with
-- the grants at the end.
--
-- A category carries no permissions (access stays on each channel); it is
-- a shared, ordered group of channels made by Admins.
CREATE TABLE conversation.categories (
  id            uuid PRIMARY KEY,
  workspace_id  uuid NOT NULL,                 -- → directory.workspaces
  name          text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 50),
  position      integer NOT NULL DEFAULT 0,
  created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX categories_by_ws ON conversation.categories (workspace_id, position);
-- "There is already a Projects category" (case-insensitive).
CREATE UNIQUE INDEX categories_unique_name ON conversation.categories (workspace_id, lower(name));

ALTER TABLE conversation.channels
  ADD CONSTRAINT channels_category_id_fkey
  FOREIGN KEY (category_id) REFERENCES conversation.categories(id) ON DELETE SET NULL;

-- "#plan-2027 already exists": one live channel per name in a workspace
-- (archived channels and threads don't count; DMs have no workspace).
CREATE UNIQUE INDEX channels_unique_name ON conversation.channels (workspace_id, name)
  WHERE archived_at IS NULL AND kind <> 'thread' AND workspace_id IS NOT NULL;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE ON conversation.categories TO kizuna_app;
  END IF;
END
$$;
