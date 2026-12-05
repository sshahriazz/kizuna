-- Access (slice 2.9; docs/03-DATABASE-DESIGN.md §5.3, ADR 028): roles as
-- groups, who can do what, channel access, bans, timeouts and mutes; and the
-- outbox that carries every change to SpiceDB. Run by `kizuna migrate` as
-- kizuna_migrator, which owns the schema; the app connects as kizuna_app
-- with the grants at the end.

-- Temporal keys (WITHOUT OVERLAPS) on uuid columns need GiST equality on
-- uuid. btree_gist is a trusted extension: the database owner may add it.
CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE SCHEMA IF NOT EXISTS access;

-- Groups of people. Every workspace has one base role ("Member"), held by
-- every member.
CREATE TABLE access.roles (
  id            uuid    PRIMARY KEY,
  workspace_id  uuid    NOT NULL,                -- → directory.workspaces
  name          text    NOT NULL CHECK (char_length(name) BETWEEN 1 AND 64),
  color         integer CHECK (color BETWEEN 0 AND 16777215),
  position      integer NOT NULL,                -- higher = more senior; the base role = 0
  is_base       boolean NOT NULL DEFAULT false,
  hoist         boolean NOT NULL DEFAULT false,
  mentionable   boolean NOT NULL DEFAULT false,
  created_at    timestamptz NOT NULL DEFAULT now(),
  updated_at    timestamptz NOT NULL DEFAULT now(),
  CHECK (NOT is_base OR position = 0)
);
CREATE UNIQUE INDEX roles_one_base ON access.roles (workspace_id) WHERE is_base;
CREATE INDEX roles_by_ws ON access.roles (workspace_id, position DESC);

CREATE TABLE access.member_roles (
  workspace_id  uuid NOT NULL,
  principal_id  uuid NOT NULL,                   -- → identity.principals
  role_id       uuid NOT NULL REFERENCES access.roles(id) ON DELETE CASCADE,
  until         timestamptz,                     -- NULL: for good
  granted_by    uuid,
  granted_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (workspace_id, principal_id, role_id)
);
CREATE INDEX member_roles_by_role ON access.member_roles (role_id);

-- Who can do what: one row per checkbox of Settings → Roles, or a person
-- granted a capability directly.
CREATE TABLE access.workspace_grants (
  workspace_id  uuid     NOT NULL,
  capability    text     NOT NULL CHECK (capability ~ '^[a-z][a-z_]{2,40}$'),
  subject_kind  smallint NOT NULL CHECK (subject_kind IN (0, 1)),   -- 0 = role, 1 = person
  subject_id    uuid     NOT NULL,
  until         timestamptz,
  granted_by    uuid,
  granted_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (workspace_id, capability, subject_kind, subject_id)
);
CREATE INDEX workspace_grants_by_subject ON access.workspace_grants (workspace_id, subject_kind, subject_id);

-- A channel's access: who can see it, post in it, manage it.
CREATE TABLE access.channel_access (
  channel_id    uuid     NOT NULL,               -- → conversation.channels
  workspace_id  uuid     NOT NULL,
  rule          text     NOT NULL CHECK (rule IN ('viewer', 'poster', 'manager')),
  subject_kind  smallint NOT NULL CHECK (subject_kind IN (0, 1)),
  subject_id    uuid     NOT NULL,
  until         timestamptz,
  granted_by    uuid,
  granted_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, rule, subject_kind, subject_id)
);
CREATE INDEX channel_access_by_subject ON access.channel_access (workspace_id, subject_kind, subject_id);
CREATE INDEX channel_access_by_ws ON access.channel_access (workspace_id);

-- PG18 temporal keys: full moderation history; overlapping sanctions are
-- impossible by construction.
CREATE TABLE access.bans (
  workspace_id  uuid      NOT NULL,
  principal_id  uuid      NOT NULL,
  during        tstzrange NOT NULL,              -- [banned_at, lifted_at); upper NULL while in force
  reason        text CHECK (char_length(reason) <= 512),
  banned_by     uuid      NOT NULL,
  lifted_by     uuid,
  PRIMARY KEY (workspace_id, principal_id, during WITHOUT OVERLAPS)
);

CREATE TABLE access.timeouts (                   -- the whole workspace: look and read only
  workspace_id  uuid      NOT NULL,
  principal_id  uuid      NOT NULL,
  during        tstzrange NOT NULL,              -- [start, until)
  reason        text CHECK (char_length(reason) <= 512),
  set_by        uuid      NOT NULL,
  PRIMARY KEY (workspace_id, principal_id, during WITHOUT OVERLAPS)
);

CREATE TABLE access.channel_mutes (              -- one channel: look and read, no posting or reacting
  channel_id    uuid      NOT NULL,
  workspace_id  uuid      NOT NULL,
  principal_id  uuid      NOT NULL,
  during        tstzrange NOT NULL,              -- [start, until)
  reason        text CHECK (char_length(reason) <= 512),
  set_by        uuid      NOT NULL,
  PRIMARY KEY (channel_id, principal_id, during WITHOUT OVERLAPS)
);
CREATE INDEX channel_mutes_by_ws ON access.channel_mutes (workspace_id);

-- ── SpiceDB sync: written in the same transaction as the change above ──

-- Orders relationship changes per aggregate (a workspace; a channel for DMs).
-- The row lock is held until commit, so last_seq order is commit order, and
-- an aborted transaction leaves no gap.
CREATE TABLE access.authz_heads (
  aggregate_id  uuid   PRIMARY KEY,
  last_seq      bigint NOT NULL DEFAULT 0,       -- last change committed
  applied_seq   bigint NOT NULL DEFAULT 0,       -- last change applied to SpiceDB by the relay
  zedtoken      text,                            -- SpiceDB's revision after applied_seq
  updated_at    timestamptz NOT NULL DEFAULT now(),
  CHECK (applied_seq <= last_seq)
);
CREATE INDEX authz_heads_pending ON access.authz_heads (aggregate_id) WHERE applied_seq < last_seq;

CREATE TABLE access.authz_outbox (
  id               uuid   PRIMARY KEY DEFAULT uuidv7(),
  aggregate_id     uuid   NOT NULL,
  aggregate_seq    bigint NOT NULL,
  resource_type    text   NOT NULL CHECK (resource_type IN ('workspace', 'role', 'channel')),
  resource_id      uuid   NOT NULL,
  relation         text   NOT NULL,
  subject_type     text   NOT NULL CHECK (subject_type IN ('user', 'role', 'workspace', 'channel')),
  subject_id       uuid   NOT NULL,
  subject_relation text,
  op               text   NOT NULL CHECK (op IN ('touch', 'delete')),
  expires_at       timestamptz,
  created_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX authz_outbox_order ON access.authz_outbox (aggregate_id, aggregate_seq);

CREATE TABLE access.authz_sync_state (
  singleton            boolean PRIMARY KEY DEFAULT true CHECK (singleton),
  watch_revision       text,
  last_reconcile_at    timestamptz,
  last_reconcile_fixed integer,
  rebuild_started_at   timestamptz,
  rebuild_finished_at  timestamptz,
  updated_at           timestamptz NOT NULL DEFAULT now()
);
INSERT INTO access.authz_sync_state DEFAULT VALUES;

-- The app's role (deploy/dokploy/kizuna-db.compose.yml). Test databases may
-- not have it.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT USAGE ON SCHEMA access TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA access TO kizuna_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA access
      GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO kizuna_app;
    REVOKE INSERT, UPDATE, DELETE ON access._sqlx_migrations FROM kizuna_app;
  END IF;
END
$$;
