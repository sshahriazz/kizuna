-- Compliance (docs/03-DATABASE-DESIGN.md §5.9), slice 14.1: data-subject
-- requests, starting with "export my data". Run by `kizuna migrate` as
-- kizuna_migrator, which owns the schema; the app connects as kizuna_app
-- with the grants at the end.
--
-- Not yet: consents (14.7), retention policies (14.3), legal holds (14.4),
-- the erasure ledger (14.2).
CREATE SCHEMA IF NOT EXISTS compliance;

-- One row per request. An export: received (queued) → running → completed
-- (the archive stored until expires_at) → expired (deleted), or failed.
CREATE TABLE compliance.dsr_requests (          -- data-subject requests (GDPR Art. 15–20)
  id               uuid        PRIMARY KEY,     -- UUIDv7
  principal_id     uuid        NOT NULL,        -- → identity.principals: whose data
  kind             text        NOT NULL CHECK (kind IN ('access_export','erasure','rectification','restriction')),
  status           text        NOT NULL CHECK (status IN ('received','verifying','grace_period','running','blocked_by_hold',
                                                          'completed','rejected','failed','expired','cancelled')),
  requested_at     timestamptz NOT NULL DEFAULT now(),
  due_at           timestamptz NOT NULL,        -- statutory deadline (≤ 1 month)
  grace_ends_at    timestamptz,                 -- erasure (14.2): runs then unless cancelled
  completed_at     timestamptz,
  artifact_key     text,                        -- export: the archive's object key, until it expires
  artifact_key_id  uuid,                        -- → crypto.data_keys: the person's key that sealed it
  artifact_size    bigint CHECK (artifact_size >= 0),
  expires_at       timestamptz,                 -- export: downloadable until
  evidence_hash    bytea,                       -- hash of completion evidence in audit
  CHECK ((artifact_key IS NULL) = (artifact_key_id IS NULL))
);
-- One export at a time per person: asking again finds the one in flight.
CREATE UNIQUE INDEX dsr_one_open_export ON compliance.dsr_requests (principal_id)
  WHERE kind = 'access_export' AND status IN ('received', 'running');
CREATE INDEX dsr_by_principal ON compliance.dsr_requests (principal_id, id DESC);
-- The sweep of expired archives.
CREATE INDEX dsr_artifacts ON compliance.dsr_requests (expires_at) WHERE artifact_key IS NOT NULL;

-- The app's role (deploy/dokploy/kizuna-db.compose.yml). Test databases may
-- not have it.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT USAGE ON SCHEMA compliance TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA compliance TO kizuna_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA compliance
      GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO kizuna_app;
    REVOKE INSERT, UPDATE, DELETE ON compliance._sqlx_migrations FROM kizuna_app;
  END IF;
END
$$;
