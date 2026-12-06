-- Slice 2.4: the channel event log, for resync in one round trip (ADR 035;
-- docs/03-DATABASE-DESIGN.md §5.5 and §7). Every change to a channel gets
-- its next seq from channel_heads.last_seq. Today that means each new
-- message; edits, deletes, reactions, pins and threads join with their
-- slices. Each change is also written here, in the same transaction. A
-- reconnecting client sends its cursor per channel, and the server returns
-- the events after it, from this table, for up to 7 days. Older gaps are
-- told to reload.
CREATE TABLE messaging.channel_events (
  channel_id  uuid        NOT NULL,
  seq         bigint      NOT NULL,             -- the change's channel seq (authoritative)
  kind        smallint    NOT NULL,             -- 1 message created; more with their slices
  message_id  uuid,
  -- What the change carries beyond its message row, as the contract's
  -- protobuf; content stays ciphertext. Empty for 'created': the message
  -- row (same channel_id and seq) is authoritative, so the ciphertext isn't
  -- written twice.
  payload     bytea       NOT NULL DEFAULT '\x',
  created_at  timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, seq, created_at)
) PARTITION BY RANGE (created_at);

-- Anything outside the daily partitions lands here, and the maintenance
-- task alerts on it. It stays empty while partitions are made ahead.
CREATE TABLE messaging.channel_events_default
  PARTITION OF messaging.channel_events DEFAULT;

-- Daily partitions (UTC days), made ahead and dropped after `keep_days`.
-- The app role may not create tables, so the app calls this function:
-- SECURITY DEFINER, owned by the schema's owner, doing only this.
-- Idempotent; returns what it did and how many rows sit in the default
-- partition (it should be none).
CREATE FUNCTION messaging.maintain_channel_events(keep_days integer, ahead_days integer)
RETURNS TABLE (made integer, dropped integer, in_default bigint)
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, pg_temp
AS $$
DECLARE
  today  date := (now() AT TIME ZONE 'UTC')::date;
  d      date;
  part   record;
BEGIN
  IF keep_days < 1 OR keep_days > 31 OR ahead_days < 1 OR ahead_days > 14 THEN
    RAISE EXCEPTION 'keep_days must be 1..31 and ahead_days 1..14';
  END IF;
  made := 0;
  dropped := 0;
  FOR i IN 0..ahead_days LOOP
    d := today + i;
    IF to_regclass(format('messaging.channel_events_%s', to_char(d, 'YYYYMMDD'))) IS NULL THEN
      EXECUTE format(
        'CREATE TABLE messaging.%I PARTITION OF messaging.channel_events
           FOR VALUES FROM (%L) TO (%L)',
        'channel_events_' || to_char(d, 'YYYYMMDD'),
        (d::timestamp AT TIME ZONE 'UTC'), ((d + 1)::timestamp AT TIME ZONE 'UTC'));
      made := made + 1;
    END IF;
  END LOOP;
  FOR part IN
    SELECT c.relname
      FROM pg_inherits i
      JOIN pg_class c ON c.oid = i.inhrelid
      JOIN pg_class p ON p.oid = i.inhparent
      JOIN pg_namespace n ON n.oid = p.relnamespace
     WHERE n.nspname = 'messaging' AND p.relname = 'channel_events'
       AND c.relname ~ '^channel_events_[0-9]{8}$'
       AND to_date(substr(c.relname, 16), 'YYYYMMDD') < today - keep_days
  LOOP
    EXECUTE format('DROP TABLE messaging.%I', part.relname);
    dropped := dropped + 1;
  END LOOP;
  SELECT count(*) INTO in_default FROM messaging.channel_events_default;
  RETURN NEXT;
END
$$;

REVOKE ALL ON FUNCTION messaging.maintain_channel_events(integer, integer) FROM PUBLIC;

-- Partitions for today and the next week, so a fresh database works before
-- the task's first turn.
SELECT * FROM messaging.maintain_channel_events(7, 7);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT ON messaging.channel_events TO kizuna_app;
    GRANT EXECUTE ON FUNCTION messaging.maintain_channel_events(integer, integer) TO kizuna_app;
  END IF;
END
$$;
