-- Identity (slice 3.1; docs/03-DATABASE-DESIGN.md §5.2, ADR 027).
-- Run by `kizuna migrate` as kizuna_migrator, which owns the schema; the
-- app connects as kizuna_app with the grants at the end.

CREATE SCHEMA IF NOT EXISTS identity;

CREATE TABLE identity.principals (
  id          uuid PRIMARY KEY,
  kind        text NOT NULL CHECK (kind IN ('human','agent','bot','system')),
  username    text NOT NULL CHECK (username ~ '^[a-z0-9_.]{3,32}$'),
  -- Set once, when the person keeps or edits the proposed @username right
  -- after their first sign-in; the username is fixed from then on.
  username_confirmed_at timestamptz,
  status      text NOT NULL DEFAULT 'active'
                CHECK (status IN ('active','suspended','pending_erasure','erased')),
  created_at  timestamptz NOT NULL DEFAULT now(),
  updated_at  timestamptz NOT NULL DEFAULT now(),
  erased_at   timestamptz
);
CREATE UNIQUE INDEX principals_username_uq ON identity.principals (username);

-- OIDC identities → principal. OIDC only promises `sub` is unique per issuer.
CREATE TABLE identity.external_identities (
  issuer         text NOT NULL,
  subject        text NOT NULL,
  principal_id   uuid NOT NULL REFERENCES identity.principals(id) ON DELETE CASCADE,
  linked_at      timestamptz NOT NULL DEFAULT now(),
  last_login_at  timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (issuer, subject),
  UNIQUE (principal_id, issuer)
);

CREATE TABLE identity.profiles (
  principal_id      uuid PRIMARY KEY REFERENCES identity.principals(id) ON DELETE CASCADE,
  display_name      text NOT NULL CHECK (char_length(display_name) BETWEEN 1 AND 64),
  avatar_asset_id   uuid,
  pronouns          text CHECK (char_length(pronouns) <= 32),
  title             text CHECK (char_length(title) <= 64),
  picture_colour    smallint CHECK (picture_colour BETWEEN 0 AND 15),
  timezone          text,
  key_id            uuid,
  bio_ct            bytea,
  bio_nonce         bytea,
  status_emoji      text,
  status_text_ct    bytea,
  status_text_nonce bytea,
  status_expires_at timestamptz,
  updated_at        timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE identity.devices (
  id            uuid PRIMARY KEY,
  principal_id  uuid NOT NULL REFERENCES identity.principals(id) ON DELETE CASCADE,
  name          text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 64),
  platform      text NOT NULL CHECK (platform IN ('macos','windows','linux','agent','other')),
  app_version   text NOT NULL CHECK (char_length(app_version) <= 64),
  created_at    timestamptz NOT NULL DEFAULT now(),
  last_seen_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX devices_by_principal ON identity.devices (principal_id);

CREATE TABLE identity.sessions (
  id             uuid PRIMARY KEY,
  principal_id   uuid NOT NULL REFERENCES identity.principals(id) ON DELETE CASCADE,
  device_id      uuid NOT NULL REFERENCES identity.devices(id) ON DELETE CASCADE,
  token_hash     bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32), -- SHA-256
  created_at     timestamptz NOT NULL DEFAULT now(),
  last_seen_at   timestamptz NOT NULL DEFAULT now(),
  place          text,
  -- 90 days after last use, and never past a year (owner decision 2026-12-05).
  idle_expires_at     timestamptz NOT NULL,
  absolute_expires_at timestamptz NOT NULL,
  idp_issuer        text NOT NULL,
  idp_subject       text NOT NULL,
  idp_checked_at    timestamptz NOT NULL DEFAULT now(),
  idp_refresh_ct    bytea,
  idp_refresh_nonce bytea,
  idp_refresh_key_id uuid,
  revoked_at     timestamptz,
  revoke_reason  text CHECK (revoke_reason IN ('logout','user_revoked','admin_revoked','idp_revoked','erasure','expired','security')),
  CHECK (idle_expires_at <= absolute_expires_at)
);
CREATE INDEX sessions_active_by_principal ON identity.sessions (principal_id) WHERE revoked_at IS NULL;

CREATE TABLE identity.user_preferences (
  principal_id  uuid   NOT NULL REFERENCES identity.principals(id) ON DELETE CASCADE,
  kind          text   NOT NULL CHECK (kind IN ('appearance','layout')),
  value         jsonb  NOT NULL CHECK (pg_column_size(value) <= 16384),
  version       bigint NOT NULL DEFAULT 1,
  updated_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, kind)
);

-- The app's role (deploy/dokploy/kizuna-db.compose.yml). Test databases may
-- not have it.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT USAGE ON SCHEMA identity TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA identity TO kizuna_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA identity
      GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO kizuna_app;
    -- The migrations table lives here too: the app may read it, not change it.
    REVOKE INSERT, UPDATE, DELETE ON identity._sqlx_migrations FROM kizuna_app;
  END IF;
END
$$;
