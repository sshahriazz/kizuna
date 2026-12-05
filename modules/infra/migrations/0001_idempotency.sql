-- Infra (docs/03-DATABASE-DESIGN.md §5.12; ADR 033), slice 6.3: command
-- idempotency, one copy for every command. Run by `kizuna migrate` as
-- kizuna_migrator, which owns the schema; the app connects as kizuna_app
-- with the grants at the end.
--
-- Not yet: outbox, consumer_cursors and inbox (each with its first
-- consumer).
CREATE SCHEMA IF NOT EXISTS infra;

-- Command idempotency (24 h). Inserted FIRST in the command's transaction
-- (§5.5): a retry with the same key inserts nothing and gets the stored
-- result. A command that fails rolls its row back, so only a committed
-- command's result is ever stored.
CREATE TABLE infra.idempotency (
  principal_id  uuid   NOT NULL,
  key           uuid   NOT NULL,                     -- the client's 16 random bytes
  command       text   NOT NULL,                     -- 'messaging.send_message', …: a key reused for another command is refused
  request_hash  bytea  NOT NULL CHECK (octet_length(request_hash) = 32),
                                                     -- SHA-256 of the command as received (type, payload): a key reused
                                                     -- with another request is refused
  channel_id    uuid,                                -- messaging.send_message: the stored result is this message
  message_id    uuid,
  result        bytea,                               -- other commands: the reply's payload (its type follows from the command)
  created_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, key),
  CHECK ((message_id IS NULL) = (channel_id IS NULL))
);
CREATE INDEX idempotency_by_age ON infra.idempotency (created_at);  -- the 24 h prune

-- The app's role (deploy/dokploy/kizuna-db.compose.yml). Test databases may
-- not have it.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT USAGE ON SCHEMA infra TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA infra TO kizuna_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA infra
      GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO kizuna_app;
    REVOKE INSERT, UPDATE, DELETE ON infra._sqlx_migrations FROM kizuna_app;
  END IF;
END
$$;
