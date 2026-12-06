-- Slice 11.1: attachments (docs/03-DATABASE-DESIGN.md §5.7). A file goes
-- up through the server: begun here ('uploading'), its bytes checked as
-- they stream, encrypted in chunks with the uploader's data key and
-- stored once under a random key ('ready'). The send that carries it sets
-- message_id in its own transaction, so the orphan sweep (a day unsent)
-- never takes a sent file. The filename is sealed like a message body.
-- Tokens are kept only as SHA-256 hashes, here in Postgres so any node can
-- take the upload or serve the download: the upload token on its row
-- (claimed once), download grants one row per authorization.
CREATE SCHEMA IF NOT EXISTS media;

CREATE TABLE media.attachments (
  id              uuid     PRIMARY KEY,         -- UUIDv7
  workspace_id    uuid,                         -- none: a DM
  channel_id      uuid     NOT NULL,
  message_id      uuid,                         -- set by the send's transaction; NULL until then
  uploader_id     uuid     NOT NULL,
  state           text     NOT NULL CHECK (state IN
                    ('uploading', 'scanning', 'ready', 'quarantined', 'failed', 'deleted')),
  object_key      text     UNIQUE,              -- random, never from the app; set once stored
  key_id          uuid     NOT NULL,            -- → crypto.data_keys (the uploader's)
  filename_ct     bytea    NOT NULL,
  filename_nonce  bytea    NOT NULL CHECK (octet_length(filename_nonce) = 12),
  content_type    text,                         -- sniffed from its bytes, when stored
  size_bytes      bigint   NOT NULL CHECK (size_bytes BETWEEN 0 AND 104857600),
  sha256          bytea,                        -- of the plaintext
  width           integer,
  height          integer,
  duration_ms     integer,                      -- 11.2
  preview_object_key text,                      -- 11.2
  upload_token_sha256 bytea,                    -- NULL once claimed
  upload_expires_at   timestamptz NOT NULL,
  created_at      timestamptz NOT NULL DEFAULT now(),
  deleted_at      timestamptz
);
CREATE INDEX attachments_by_channel  ON media.attachments (channel_id, id DESC) WHERE state = 'ready';
CREATE INDEX attachments_by_uploader ON media.attachments (uploader_id, id);
CREATE INDEX attachments_orphans     ON media.attachments (created_at) WHERE message_id IS NULL;

-- Short-lived download grants (media.authorize_downloads): a token for
-- the files a person may see right then. Expired ones are swept.
CREATE TABLE media.download_grants (
  token_sha256    bytea    PRIMARY KEY CHECK (octet_length(token_sha256) = 32),
  principal_id    uuid     NOT NULL,
  attachment_ids  uuid[]   NOT NULL,
  expires_at      timestamptz NOT NULL
);
CREATE INDEX download_grants_expiry ON media.download_grants (expires_at);

-- The app's role (deploy/dokploy/kizuna-db.compose.yml). Test databases may
-- not have it.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT USAGE ON SCHEMA media TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA media TO kizuna_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA media
      GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO kizuna_app;
    REVOKE INSERT, UPDATE, DELETE ON media._sqlx_migrations FROM kizuna_app;
  END IF;
END
$$;
