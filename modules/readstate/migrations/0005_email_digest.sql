-- Slice 13.4: the email digest (docs/02 §9.51, docs/03 §5.6). The setting
-- is 0001's notification_prefs.email_digest (global row); this is when each
-- person's next one is due. A row exists only while the digest is daily or
-- weekly.
CREATE TABLE readstate.digests (
  principal_id  uuid PRIMARY KEY,
  timezone      text NOT NULL,          -- IANA, checked against pg_timezone_names when kept
  due_at        timestamptz NOT NULL,   -- the next one (08:00 local)
  sent_at       timestamptz             -- the last one done (sent, or nothing new to send)
);
CREATE INDEX digests_due ON readstate.digests (due_at);

-- The first send time after `after`: 08:00 in `tz`, the next day for
-- 'daily', the next Monday for 'weekly'.
CREATE FUNCTION readstate.digest_next(every text, tz text, after timestamptz) RETURNS timestamptz
LANGUAGE sql STABLE PARALLEL SAFE AS $$
  WITH l AS (
    SELECT after AT TIME ZONE tz AS t
  ), s AS (
    SELECT t, CASE every WHEN 'weekly' THEN date_trunc('week', t) ELSE date_trunc('day', t) END
              + interval '8 hours' AS slot
    FROM l
  )
  SELECT (CASE WHEN slot > t THEN slot
               ELSE slot + CASE every WHEN 'weekly' THEN interval '7 days' ELSE interval '1 day' END
          END) AT TIME ZONE tz
  FROM s
$$;
