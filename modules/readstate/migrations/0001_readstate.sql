-- Read state (docs/03-DATABASE-DESIGN.md §5.6; ADR 036), slice 8.3: where
-- each person has read each conversation, their direct mention counts,
-- and notification preferences (mute from 8.3; levels, DND and the digest
-- with 13.3 and 13.4). Run by `kizuna migrate` as kizuna_migrator, which
-- owns the schema; the app connects as kizuna_app with the grants at the
-- end.
--
-- Not yet: notifications (the inbox, 13.1).
CREATE SCHEMA IF NOT EXISTS readstate;

-- One row per (person, conversation) they have read or been mentioned in.
-- No row (or last_read_seq NULL) means "read up to when I joined": a new
-- member of a big workspace writes nothing per channel. Unread compares
-- last_read_seq with messaging.channel_heads.last_message_seq (new
-- messages only, never edits or reactions). @channel and @role mentions
-- are counted when read, never written here per member.
CREATE TABLE readstate.read_states (
  principal_id          uuid    NOT NULL,      -- → identity.principals
  channel_id            uuid    NOT NULL,      -- → conversation.channels
  workspace_id          uuid,                  -- → directory.workspaces (DMs: none)
  last_read_seq         bigint,                -- NULL = "read up to when I joined" (same as no row)
  last_read_message_id  uuid,
  mention_count         integer NOT NULL DEFAULT 0 CHECK (mention_count >= 0),  -- direct @mentions and replies only
  last_mention_seq      bigint  NOT NULL DEFAULT 0,   -- seq of the newest counted mention
  updated_at            timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, channel_id)
) WITH (fillfactor = 70);   -- frequent HOT updates (marks are coalesced 1–2 s per person)

-- Per person: global (scope 0, nil id), per workspace (1) or per channel
-- (2). 8.3 sets muted_until only (mute and unmute); a missing row means
-- the default.
CREATE TABLE readstate.notification_prefs (
  principal_id  uuid     NOT NULL,
  scope_kind    smallint NOT NULL CHECK (scope_kind IN (0, 1, 2)),   -- 0 global · 1 workspace · 2 channel
  scope_id      uuid     NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',  -- nil = global
  level         text     CHECK (level IN ('all', 'mentions', 'none')),  -- NULL: inherit (13.3)
  muted_until   timestamptz,                    -- muted while in the future; 'infinity' = until unmuted
  dnd_schedule  jsonb,                          -- 13.3
  email_digest  text CHECK (email_digest IN ('never', 'daily', 'weekly')),  -- global row only (13.4)
  updated_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, scope_kind, scope_id)
);

-- The app's role (deploy/dokploy/kizuna-db.compose.yml). Test databases may
-- not have it.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT USAGE ON SCHEMA readstate TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA readstate TO kizuna_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA readstate
      GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO kizuna_app;
    REVOKE INSERT, UPDATE, DELETE ON readstate._sqlx_migrations FROM kizuna_app;
  END IF;
END
$$;
