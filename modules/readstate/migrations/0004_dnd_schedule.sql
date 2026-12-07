-- Slice 13.3: notification levels and the do not disturb schedule
-- (docs/02 §9.50, docs/03 §5.6). The columns are 0001's (level,
-- dnd_schedule); this adds the clock check the alert decision runs, in the
-- database, which holds the time zone rules.
--
-- dnd_schedule (global row only): {"enabled": bool, "from": minutes,
-- "to": minutes, "days": bits (0 Monday ... 6 Sunday), "urgent": bool,
-- "timezone": IANA name, checked against pg_timezone_names when kept}.
-- From before to: that day; to before from: overnight, into the next day
-- (the window belongs to the day it starts); equal: all day.
CREATE FUNCTION readstate.dnd_at(s jsonb, at timestamptz) RETURNS boolean
LANGUAGE sql STABLE PARALLEL SAFE AS $$
  WITH l AS (
    SELECT at AT TIME ZONE (s ->> 'timezone') AS t,
           (s ->> 'from')::int AS f, (s ->> 'to')::int AS e, (s ->> 'days')::int AS d
  ), m AS (
    SELECT (extract(hour FROM t) * 60 + extract(minute FROM t))::int AS mins,
           extract(isodow FROM t)::int - 1 AS today,   -- 0 Monday ... 6 Sunday
           f, e, d
    FROM l
  )
  SELECT coalesce((s ->> 'enabled')::boolean, false) AND CASE
      WHEN f = e THEN (d >> today) & 1 = 1
      WHEN f < e THEN (d >> today) & 1 = 1 AND mins >= f AND mins < e
      ELSE ((d >> today) & 1 = 1 AND mins >= f)
           OR ((d >> ((today + 6) % 7)) & 1 = 1 AND mins < e)
    END
  FROM m
$$;
