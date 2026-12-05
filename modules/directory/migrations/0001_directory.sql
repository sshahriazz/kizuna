-- Directory (slice 4.1; docs/03-DATABASE-DESIGN.md §5.2): workspaces and
-- who is in them. Run by `kizuna migrate` as kizuna_migrator, which owns
-- the schema; the app connects as kizuna_app with the grants at the end.
-- Invites (4.2) come in their own migration.
CREATE SCHEMA IF NOT EXISTS directory;

CREATE TABLE directory.workspaces (
  id             uuid PRIMARY KEY,
  slug           text NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9-]{3,48}$'),
  name           text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
  kind           text NOT NULL CHECK (kind IN ('team','community')),
  owner_id       uuid NOT NULL,                -- → identity.principals
  icon_asset_id  uuid,                         -- → media.attachments (11.5)
  data_region    text NOT NULL,                -- residency: pins the workspace to a cell
  sensitivity    text NOT NULL DEFAULT 'standard'
                   CHECK (sensitivity IN ('standard','confidential','regulated_phi')),
  -- description, icon_colour, default_channel_id (→ conversation.channels)
  settings       jsonb NOT NULL DEFAULT '{}'::jsonb,
  -- active members, kept in step with directory.members in the same
  -- transaction (never counted on read: workspaces grow to 100k)
  member_count   integer NOT NULL DEFAULT 0 CHECK (member_count >= 0),
  created_at     timestamptz NOT NULL DEFAULT now(),
  updated_at     timestamptz NOT NULL DEFAULT now(),
  deleted_at     timestamptz
);

CREATE TABLE directory.members (
  workspace_id   uuid NOT NULL REFERENCES directory.workspaces(id),
  principal_id   uuid NOT NULL,                -- → identity.principals
  nickname       text CHECK (char_length(nickname) <= 64),
  status         text NOT NULL DEFAULT 'active' CHECK (status IN ('active','left','kicked')),
                                               -- a ban sets 'kicked'; "is banned" is only access.bans
  invited_by     uuid,
  rail_position  integer,                      -- the person's own order in the rail (4.4)
  joined_at      timestamptz NOT NULL DEFAULT now(),
  updated_at     timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (workspace_id, principal_id)
);
-- How many a person owns (a cap per person).
CREATE INDEX workspaces_by_owner ON directory.workspaces (owner_id) WHERE deleted_at IS NULL;

CREATE INDEX members_active_by_principal ON directory.members (principal_id) WHERE status = 'active';
CREATE INDEX members_active_by_ws ON directory.members (workspace_id, joined_at) WHERE status = 'active';

-- The app's role (deploy/dokploy/kizuna-db.compose.yml). Test databases may
-- not have it.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT USAGE ON SCHEMA directory TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA directory TO kizuna_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA directory
      GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO kizuna_app;
    REVOKE INSERT, UPDATE, DELETE ON directory._sqlx_migrations FROM kizuna_app;
  END IF;
END
$$;
