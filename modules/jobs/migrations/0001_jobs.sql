-- Durable jobs (docs/02 §7, docs/03 §5.12), slice 2.7: our own small
-- Postgres queue (owner decision 2026-12-07; it replaced the Apalis plan):
-- a job is enqueued in the caller's transaction, so it exists only if that
-- commits. Run by `kizuna migrate` as kizuna_migrator, which owns the
-- schema; the app connects as kizuna_app with the grants at the end.
CREATE SCHEMA IF NOT EXISTS jobs;

CREATE TABLE jobs.jobs (
  id            uuid        PRIMARY KEY,                -- UUIDv7: insert order
  queue         text        NOT NULL,                   -- 'default', …: which workers run it
  kind          text        NOT NULL,                   -- 'jobs.heartbeat', …: which handler
  args          jsonb       NOT NULL DEFAULT '{}'::jsonb
                            CHECK (pg_column_size(args) <= 4096),
                                                        -- IDs only: never plaintext user content
  state         text        NOT NULL DEFAULT 'available'
                            CHECK (state IN ('available', 'running', 'completed', 'discarded', 'cancelled')),
  priority      smallint    NOT NULL DEFAULT 0,         -- lower runs first
  run_at        timestamptz NOT NULL DEFAULT now(),     -- not before (a retry's backoff, a scheduled send)
  attempt       integer     NOT NULL DEFAULT 0,         -- attempts begun (1 while the first runs)
  max_attempts  integer     NOT NULL CHECK (max_attempts >= 1),
  unique_key    text,                                   -- at most one pending job per (kind, key)
  locked_until  timestamptz,                            -- running: its lease; past it the job is rescued
  locked_by     text,                                   -- running: the node running it
  last_error    text,
  inserted_at   timestamptz NOT NULL DEFAULT now(),
  attempted_at  timestamptz,
  finished_at   timestamptz,                            -- completed, discarded or cancelled
  CHECK ((state = 'running') = (locked_until IS NOT NULL)),
  CHECK ((state IN ('completed', 'discarded', 'cancelled')) = (finished_at IS NOT NULL))
);
-- What a worker claims next: its queue's due jobs, by priority, then age.
CREATE INDEX jobs_ready ON jobs.jobs (queue, priority, run_at, id) WHERE state = 'available';
-- The rescue: running jobs whose lease ran out.
CREATE INDEX jobs_running ON jobs.jobs (locked_until) WHERE state = 'running';
-- Unique jobs: one pending (available or running) per (kind, key).
CREATE UNIQUE INDEX jobs_unique ON jobs.jobs (kind, unique_key)
  WHERE unique_key IS NOT NULL AND state IN ('available', 'running');
-- The prune.
CREATE INDEX jobs_finished ON jobs.jobs (finished_at)
  WHERE state IN ('completed', 'discarded', 'cancelled');

-- Each failed attempt's error (`kizuna jobs show`); goes with its job.
CREATE TABLE jobs.errors (
  job_id   uuid        NOT NULL REFERENCES jobs.jobs (id) ON DELETE CASCADE,
  attempt  integer     NOT NULL,
  at       timestamptz NOT NULL DEFAULT now(),
  error    text        NOT NULL,
  PRIMARY KEY (job_id, attempt)
);

-- Recurring jobs: when each is next due. Every node tries; the row's
-- update decides which one enqueues it.
CREATE TABLE jobs.cron (
  name     text        PRIMARY KEY,
  next_at  timestamptz NOT NULL
);

-- The app's role (deploy/dokploy/kizuna-db.compose.yml). Test databases may
-- not have it.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT USAGE ON SCHEMA jobs TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA jobs TO kizuna_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA jobs
      GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO kizuna_app;
    REVOKE INSERT, UPDATE, DELETE ON jobs._sqlx_migrations FROM kizuna_app;
  END IF;
END
$$;
