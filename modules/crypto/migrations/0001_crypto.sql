-- Crypto (docs/03-DATABASE-DESIGN.md §5.9 "Data keys"; ADRs 009, 034):
-- the data keys of stored content. Each is an AES-256-GCM key (DEK) kept
-- here wrapped by the KEK, an OpenBao Transit key that never leaves
-- OpenBao; a wrapped key is useless without it. Keys and the data they
-- protect share one backup and one recovery point. Run by `kizuna migrate`
-- as kizuna_migrator, which owns the schema; the app connects as
-- kizuna_app with the grants at the end.
CREATE SCHEMA IF NOT EXISTS crypto;

CREATE TABLE crypto.data_keys (
  id            uuid PRIMARY KEY,              -- = key_id in every *_ct row
  scope         smallint NOT NULL CHECK (scope IN (1,2,3,4)),
                -- 1 = (workspace, principal) content · 2 = principal personal (profile, DMs)
                -- 3 = workspace shared (system messages, exports) · 4 = system
  workspace_id  uuid,
  principal_id  uuid,
  wrapped_dek   bytea,                         -- Transit ciphertext of the DEK (`vault:vN:…`); NULL once destroyed
  kek_name      text NOT NULL,                 -- Transit key name
  kek_version   integer NOT NULL,              -- Transit key version that wrapped it
  algorithm     text NOT NULL DEFAULT 'AES-256-GCM',
  active        boolean NOT NULL DEFAULT true, -- rotation: new key active, old kept for decryption
  created_at    timestamptz NOT NULL DEFAULT now(),
  destroyed_at  timestamptz,
  CHECK ((destroyed_at IS NULL) = (wrapped_dek IS NOT NULL))
);
-- One active key per owner. The nil UUID stands in for "none" (docs/03 §3.2
-- names it uuid_nil(); a literal here keeps the schema self-contained).
CREATE UNIQUE INDEX data_keys_one_active ON crypto.data_keys
  (scope,
   COALESCE(workspace_id, '00000000-0000-0000-0000-000000000000'::uuid),
   COALESCE(principal_id, '00000000-0000-0000-0000-000000000000'::uuid))
  WHERE active;
CREATE INDEX data_keys_by_principal ON crypto.data_keys (principal_id) WHERE destroyed_at IS NULL;  -- erasure
CREATE INDEX data_keys_by_workspace ON crypto.data_keys (workspace_id) WHERE destroyed_at IS NULL;  -- workspace deletion

-- Only the app reads or writes keys (no reader role may); a key is never
-- deleted: erasure empties it and keeps the row as a tombstone.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT USAGE ON SCHEMA crypto TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE ON ALL TABLES IN SCHEMA crypto TO kizuna_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA crypto GRANT SELECT, INSERT, UPDATE ON TABLES TO kizuna_app;
    REVOKE INSERT, UPDATE, DELETE ON crypto._sqlx_migrations FROM kizuna_app;
  END IF;
END
$$;
