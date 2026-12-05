-- Conversation (docs/03-DATABASE-DESIGN.md §5.4): channels. Slice 4.1 makes
-- a workspace's #general; categories (with the foreign key from
-- category_id), DM pairs and forum tags come with 5.1 and 9.x. Run by
-- `kizuna migrate` as kizuna_migrator, which owns the schema; the app
-- connects as kizuna_app with the grants at the end.
--
-- Who can see a channel is not stored here: it is the channel's access list
-- (access.channel_access, §5.3).
CREATE SCHEMA IF NOT EXISTS conversation;

CREATE TABLE conversation.channels (
  id                  uuid PRIMARY KEY,
  workspace_id        uuid,                    -- NULL for dm/group_dm (and their threads)
  kind                text NOT NULL CHECK (kind IN
                        ('text','announcement','forum','voice','dm','group_dm','thread')),
  category_id         uuid,                    -- → conversation.categories (5.1 adds the key)
  parent_id           uuid REFERENCES conversation.channels(id),
  root_message_id     uuid,                    -- thread starter (→ messaging.messages)
  name                text CHECK (char_length(name) <= 100),
  topic               text CHECK (char_length(topic) <= 1024),
  position            integer NOT NULL DEFAULT 0,
  slowmode_seconds    integer NOT NULL DEFAULT 0 CHECK (slowmode_seconds BETWEEN 0 AND 21600),
  retention_policy_id uuid,                    -- → compliance.retention_policies
  created_by          uuid NOT NULL,
  created_at          timestamptz NOT NULL DEFAULT now(),
  updated_at          timestamptz NOT NULL DEFAULT now(),
  archived_at         timestamptz,
  CHECK (kind NOT IN ('dm','group_dm') OR workspace_id IS NULL),
  CHECK (kind IN ('dm','group_dm','thread') OR workspace_id IS NOT NULL),
  CHECK ((kind = 'thread') = (parent_id IS NOT NULL))
);
CREATE INDEX channels_sidebar ON conversation.channels (workspace_id, category_id, position)
  WHERE archived_at IS NULL AND kind <> 'thread';
CREATE INDEX channels_threads ON conversation.channels (parent_id, id DESC) WHERE kind = 'thread';
CREATE UNIQUE INDEX channels_one_thread_per_root ON conversation.channels (parent_id, root_message_id)
  WHERE kind = 'thread' AND root_message_id IS NOT NULL;

-- The app's role (deploy/dokploy/kizuna-db.compose.yml). Test databases may
-- not have it.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT USAGE ON SCHEMA conversation TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA conversation TO kizuna_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA conversation
      GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO kizuna_app;
    REVOKE INSERT, UPDATE, DELETE ON conversation._sqlx_migrations FROM kizuna_app;
  END IF;
END
$$;
