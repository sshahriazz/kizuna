-- Slice 13.1: the inbox (docs/03-DATABASE-DESIGN.md §5.6 and §7). One row
-- per person told: a direct mention, a reply to their message, a reaction
-- to it. Never a fan-out to a workspace or role. Written in the
-- transaction of what caused it (the send, the reaction), so it survives
-- a restart and is never written twice. The text stays in the message
-- (sealed); a row only points at it.
CREATE TABLE readstate.notifications (
  principal_id  uuid     NOT NULL,              -- who is told
  id            uuid     NOT NULL,              -- UUIDv7: time order, and the partition key
  kind          smallint NOT NULL CHECK (kind IN (1, 2, 3)),  -- 1 mention · 2 reply · 3 reaction (thread_reply, system later)
  workspace_id  uuid,                           -- none: a DM
  channel_id    uuid     NOT NULL,
  message_id    uuid     NOT NULL,
  actor_id      uuid     NOT NULL,              -- who mentioned, replied or reacted
  emoji         text     CHECK (char_length(emoji) BETWEEN 1 AND 64),  -- a reaction's
  read_at       timestamptz,
  PRIMARY KEY (principal_id, id)
) PARTITION BY RANGE (id);
-- A reaction taken back takes its notification with it; one per message
-- for mentions and replies.
CREATE INDEX notifications_by_message ON readstate.notifications (principal_id, message_id);
-- The inbox's unread counts (per channel and kind, filtered by who may
-- see the channel now).
CREATE INDEX notifications_unread ON readstate.notifications (principal_id, channel_id)
  WHERE read_at IS NULL;

-- Anything outside the monthly partitions lands here; the upkeep task
-- alerts on it.
CREATE TABLE readstate.notifications_default
  PARTITION OF readstate.notifications DEFAULT;

-- The smallest UUIDv7 of `t`'s millisecond: a partition bound.
CREATE FUNCTION readstate.uuidv7_floor(t timestamptz) RETURNS uuid
  LANGUAGE sql IMMUTABLE PARALLEL SAFE
  RETURN (lpad(to_hex((extract(epoch FROM t) * 1000)::bigint), 12, '0') || '00000000000000000000')::uuid;

-- Monthly partitions (UTC months), made ahead and dropped once their
-- whole month is older than `keep_days`. SECURITY DEFINER: the app role
-- may not create tables. Idempotent; returns what it did and how many
-- rows sit in the default partition (it should be none).
CREATE FUNCTION readstate.maintain_notifications(keep_days integer, ahead_months integer)
RETURNS TABLE (made integer, dropped integer, in_default bigint)
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, pg_temp
AS $$
DECLARE
  this_month  date := date_trunc('month', now() AT TIME ZONE 'UTC')::date;
  m           date;
  part        record;
BEGIN
  IF keep_days < 1 OR keep_days > 366 OR ahead_months < 1 OR ahead_months > 6 THEN
    RAISE EXCEPTION 'keep_days must be 1..366 and ahead_months 1..6';
  END IF;
  made := 0;
  dropped := 0;
  FOR i IN 0..ahead_months LOOP
    m := (this_month + make_interval(months => i))::date;
    IF to_regclass(format('readstate.notifications_%s', to_char(m, 'YYYYMM'))) IS NULL THEN
      EXECUTE format(
        'CREATE TABLE readstate.%I PARTITION OF readstate.notifications
           FOR VALUES FROM (%L) TO (%L)',
        'notifications_' || to_char(m, 'YYYYMM'),
        readstate.uuidv7_floor(m::timestamp AT TIME ZONE 'UTC'),
        readstate.uuidv7_floor((m + interval '1 month')::timestamp AT TIME ZONE 'UTC'));
      made := made + 1;
    END IF;
  END LOOP;
  FOR part IN
    SELECT c.relname
      FROM pg_inherits i
      JOIN pg_class c ON c.oid = i.inhrelid
      JOIN pg_class p ON p.oid = i.inhparent
      JOIN pg_namespace n ON n.oid = p.relnamespace
     WHERE n.nspname = 'readstate' AND p.relname = 'notifications'
       AND c.relname ~ '^notifications_[0-9]{6}$'
       AND (to_date(substr(c.relname, 15), 'YYYYMM') + interval '1 month')
           < (now() AT TIME ZONE 'UTC') - make_interval(days => keep_days)
  LOOP
    EXECUTE format('DROP TABLE readstate.%I', part.relname);
    dropped := dropped + 1;
  END LOOP;
  SELECT count(*) INTO in_default FROM readstate.notifications_default;
  RETURN NEXT;
END
$$;

REVOKE ALL ON FUNCTION readstate.maintain_notifications(integer, integer) FROM PUBLIC;

-- This month's partition and the next, so a fresh database works before
-- the task first runs.
SELECT readstate.maintain_notifications(90, 1);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE ON readstate.notifications TO kizuna_app;
    GRANT EXECUTE ON FUNCTION readstate.maintain_notifications(integer, integer) TO kizuna_app;
  END IF;
END
$$;
