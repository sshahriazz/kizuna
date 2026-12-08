-- Follow-up of 12.2 (docs/03 §5.12 and §9.5): what a JetStream consumer
-- has applied, and the progress of the backfills that fill what the
-- stream never had or dropped (the search catch-up and reindex).

-- The newest event each JetStream consumer has applied (its occurred_at):
-- where a catch-up from Postgres starts. Kept apart from consumer_cursors,
-- whose rows are outbox readers (the outbox is pruned behind the slowest).
CREATE TABLE infra.watermarks (
  consumer      text PRIMARY KEY CHECK (char_length(consumer) BETWEEN 1 AND 64),
  watermark_at  timestamptz NOT NULL,
  updated_at    timestamptz NOT NULL DEFAULT now()
);

-- One row per backfill (a resumable walk run as a chain of durable jobs):
-- its pass, the step whose job may run now, and where it is. A job of an
-- older pass or step finds it moved on and does nothing.
CREATE TABLE infra.backfills (
  name          text PRIMARY KEY CHECK (char_length(name) BETWEEN 1 AND 64),  -- 'search.reindex', 'search.catch_up'
  pass          uuid NOT NULL,                       -- this run (UUIDv7)
  step          integer NOT NULL DEFAULT 0 CHECK (step >= 0),
  state         jsonb NOT NULL DEFAULT '{}'::jsonb   -- the walker's own: its cursor and bounds (ids, seqs, times; no content)
                CHECK (pg_column_size(state) <= 2048),
  done          bigint NOT NULL DEFAULT 0 CHECK (done >= 0),  -- items handled so far
  started_at    timestamptz NOT NULL DEFAULT now(),
  updated_at    timestamptz NOT NULL DEFAULT now(),
  finished_at   timestamptz
);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE ON infra.watermarks, infra.backfills TO kizuna_app;
  END IF;
END
$$;
