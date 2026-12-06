-- The audit log (docs/03-DATABASE-DESIGN.md §5.10), slice 3.5: an
-- append-only record of security-relevant events, kizuna's and the
-- identity server's, in 16 hash chains so a changed or removed row is
-- found by `kizuna audit verify`. Run by `kizuna migrate` as
-- kizuna_migrator, which owns the schema; the app may only read and add
-- events (no UPDATE or DELETE, and a trigger refuses them anyway).
--
-- Not yet: anchoring chain heads to object-locked storage (`anchors` is
-- here for it), the 90-day IP scrub, archiving old partitions (14.3).
CREATE SCHEMA IF NOT EXISTS audit;

CREATE TABLE audit.events (
  id            uuid        NOT NULL,          -- UUIDv7, made when written
  occurred_at   timestamptz NOT NULL,          -- when it happened (the identity server's time for its events)
  stream        smallint    NOT NULL CHECK (stream BETWEEN 0 AND 15),  -- hash chain, by actor
  chain_seq     bigint      NOT NULL CHECK (chain_seq >= 1),           -- its place in the chain
  actor_id      uuid,                          -- → identity.principals (none: the system)
  actor_kind    text        NOT NULL CHECK (actor_kind IN ('human','agent','bot','system')),
  on_behalf_of  uuid,                          -- agents: the delegating person (19.x)
  grant_id      uuid,                          -- agents: the grant used (19.x)
  workspace_id  uuid,                          -- none: about the person, not a workspace
  action        text        NOT NULL CHECK (char_length(action) BETWEEN 1 AND 64),  -- the contract's closed list
  target_kind   text,
  target_id     uuid,
  outcome       smallint    NOT NULL CHECK (outcome IN (0, 1, 2)),     -- 0 success · 1 denied · 2 error
  source        text        NOT NULL DEFAULT 'kizuna' CHECK (source IN ('kizuna','idp')),
  external_id   text,                          -- idp: the identity server's event (written once)
  count         integer     NOT NULL DEFAULT 1 CHECK (count >= 1),     -- repeats grouped
  ip            inet,                          -- not hashed: scrubbed after 90 days (later)
  user_agent    text,                          -- not hashed
  details       jsonb       NOT NULL DEFAULT '{}'::jsonb,              -- never message content
  prev_hash     bytea       NOT NULL CHECK (octet_length(prev_hash) = 32),
  hash          bytea       NOT NULL CHECK (octet_length(hash) = 32),  -- SHA-256(prev_hash ‖ canonical(event))
  PRIMARY KEY (id, occurred_at)
) PARTITION BY RANGE (occurred_at);            -- monthly; kept 6 years (14.3 archives)
CREATE INDEX audit_by_ws     ON audit.events (workspace_id, occurred_at DESC);
CREATE INDEX audit_by_actor  ON audit.events (actor_id, occurred_at DESC);
CREATE INDEX audit_by_target ON audit.events (target_kind, target_id, occurred_at DESC);
CREATE INDEX audit_chain     ON audit.events (stream, chain_seq);
CREATE INDEX audit_external  ON audit.events (external_id) WHERE external_id IS NOT NULL;

-- Anything outside the monthly partitions lands here; upkeep says so.
CREATE TABLE audit.events_default PARTITION OF audit.events DEFAULT;

CREATE FUNCTION audit.deny_mutation() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'audit.events is append-only';
END $$;
CREATE TRIGGER audit_append_only BEFORE UPDATE OR DELETE ON audit.events
  FOR EACH ROW EXECUTE FUNCTION audit.deny_mutation();

-- Each chain's head: its last place and hash. Writing an event locks its
-- stream's row, so one chain is written one event at a time.
CREATE TABLE audit.chain_heads (
  stream     smallint PRIMARY KEY CHECK (stream BETWEEN 0 AND 15),
  last_seq   bigint   NOT NULL DEFAULT 0,
  last_hash  bytea    NOT NULL CHECK (octet_length(last_hash) = 32)
);
INSERT INTO audit.chain_heads (stream, last_hash)
SELECT s, '\x0000000000000000000000000000000000000000000000000000000000000000'::bytea
FROM generate_series(0, 15) AS s;

CREATE TABLE audit.anchors (                    -- chain heads exported to WORM storage (later)
  stream       smallint    NOT NULL,
  last_id      uuid        NOT NULL,
  head_hash    bytea       NOT NULL,
  object_key   text        NOT NULL,
  anchored_at  timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (stream, last_id)
);

-- How far the identity server's event log has been read; moved in the
-- transaction that writes what was read.
CREATE TABLE audit.idp_cursors (
  source      text        PRIMARY KEY,         -- the issuer
  after       text        NOT NULL,            -- its last event's time, as it gave it
  updated_at  timestamptz NOT NULL DEFAULT now()
);

-- Monthly partitions (UTC months): `back_months` before this one (the
-- identity server's recent past, read on first start) to `ahead_months`
-- after. Nothing is dropped here: retention is 6 years, archived first
-- (14.3). SECURITY DEFINER: the app role may not create tables.
-- Idempotent; returns what it made and how many rows sit in the default
-- partition (it should be none).
CREATE FUNCTION audit.maintain_events(back_months integer, ahead_months integer)
RETURNS TABLE (made integer, in_default bigint)
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, pg_temp
AS $$
DECLARE
  this_month  date := date_trunc('month', now() AT TIME ZONE 'UTC')::date;
  m           date;
BEGIN
  IF back_months < 0 OR back_months > 12 OR ahead_months < 1 OR ahead_months > 6 THEN
    RAISE EXCEPTION 'back_months must be 0..12 and ahead_months 1..6';
  END IF;
  made := 0;
  FOR i IN -back_months..ahead_months LOOP
    m := (this_month + make_interval(months => i))::date;
    IF to_regclass(format('audit.events_%s', to_char(m, 'YYYYMM'))) IS NULL THEN
      EXECUTE format(
        'CREATE TABLE audit.%I PARTITION OF audit.events FOR VALUES FROM (%L) TO (%L)',
        'events_' || to_char(m, 'YYYYMM'),
        m::timestamp AT TIME ZONE 'UTC',
        (m + interval '1 month')::timestamp AT TIME ZONE 'UTC');
      made := made + 1;
    END IF;
  END LOOP;
  SELECT count(*) INTO in_default FROM audit.events_default;
  RETURN NEXT;
END
$$;

REVOKE ALL ON FUNCTION audit.maintain_events(integer, integer) FROM PUBLIC;

-- The last three months and the next, so a fresh database works before
-- the task first runs (and the identity server's last 90 days fit).
SELECT audit.maintain_events(3, 1);

-- The app's role (deploy/dokploy/kizuna-db.compose.yml). Test databases may
-- not have it.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT USAGE ON SCHEMA audit TO kizuna_app;
    GRANT SELECT ON audit._sqlx_migrations TO kizuna_app;
    GRANT SELECT, INSERT ON audit.events TO kizuna_app;      -- append-only: no UPDATE/DELETE
    GRANT SELECT, UPDATE ON audit.chain_heads TO kizuna_app;
    GRANT SELECT, INSERT ON audit.anchors TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE ON audit.idp_cursors TO kizuna_app;
    GRANT EXECUTE ON FUNCTION audit.maintain_events(integer, integer) TO kizuna_app;
  END IF;
END
$$;
