-- Account erasure (slice 14.2; docs/03 §5.9 and §11.4, docs/02 §9.53).

-- One erasure at a time per person: while one waits out its grace period
-- or runs, asking again finds it.
CREATE UNIQUE INDEX dsr_one_open_erasure ON compliance.dsr_requests (principal_id)
  WHERE kind = 'erasure' AND status IN ('grace_period', 'running');

-- The erasure ledger: which data keys were destroyed, and why. Append-only
-- and without personal data (the subject is a hash); replayed after any
-- restore of Postgres (`kizuna migrate`), with its copy in object storage,
-- so a restored database can't bring a destroyed key back.
CREATE TABLE compliance.erasure_ledger (
  id            uuid PRIMARY KEY,               -- the erasure request's id
  key_ids       uuid[] NOT NULL,                -- crypto.data_keys ids destroyed
  reason        text NOT NULL CHECK (reason IN ('user_erasure','workspace_deletion','retention')),
  subject_ref   bytea NOT NULL CHECK (octet_length(subject_ref) = 32),
  executed_at   timestamptz NOT NULL DEFAULT now()
);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT ON compliance.erasure_ledger TO kizuna_app;
    -- Append-only for the app (the default privileges would allow more).
    REVOKE UPDATE, DELETE ON compliance.erasure_ledger FROM kizuna_app;
  END IF;
END
$$;
