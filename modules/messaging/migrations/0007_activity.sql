-- Daily activity per workspace (slice 4.6; docs/03 §5.5): the messages
-- posted each UTC day, for Overview's "Messages this week". Counted in the
-- background from the channel event log (a step at a time, after a minute
-- has settled), never on the send path; `activity_counted` says how far.

CREATE TABLE messaging.workspace_activity_daily (   -- not partitioned
  workspace_id  uuid    NOT NULL,
  day           date    NOT NULL,                 -- UTC
  messages      bigint  NOT NULL DEFAULT 0 CHECK (messages >= 0),
  PRIMARY KEY (workspace_id, day)
);

-- One row: everything before `counted_to` is in the daily counts. It
-- starts a week back, so a server that has been running catches up from
-- the event log (kept 7 days).
CREATE TABLE messaging.activity_counted (
  one         boolean     PRIMARY KEY DEFAULT true CHECK (one),
  counted_to  timestamptz NOT NULL
);
INSERT INTO messaging.activity_counted (counted_to) VALUES (now() - interval '7 days');

-- The counting step reads the event log by time. Rows arrive in time
-- order, so a block range index is small and cheap to keep up on the send
-- path (unlike a btree).
CREATE INDEX channel_events_by_time ON messaging.channel_events USING brin (created_at);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE ON messaging.workspace_activity_daily TO kizuna_app;
    GRANT SELECT, UPDATE ON messaging.activity_counted TO kizuna_app;
  END IF;
END
$$;
