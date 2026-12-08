-- Follow-up of slice 13.3: alerts held through the do not disturb schedule
-- and summarised when it ends (docs/02 §9.50, docs/03 §5.6). What was held
-- is not stored: the inbox (and the DMs' read state) already has every
-- notification, so the summary is counted from it. This keeps when each
-- person's current or next window began and ends, so its end is noticed
-- after a restart and without the person connecting.

-- The window of schedule `s` (0004's shape) that ends after `at`: the one
-- `at` is in, else the next. Windows that touch (all day on consecutive
-- days) are one. All day on every day: (-infinity, infinity). Off, or no
-- days: no row. Each day's window is laid out in the schedule's time zone
-- (an overnight one ends the next day), a week back and two weeks on.
CREATE FUNCTION readstate.dnd_window(s jsonb, at timestamptz)
RETURNS TABLE (starts timestamptz, ends timestamptz)
LANGUAGE sql STABLE PARALLEL SAFE AS $$
  WITH p AS (
    SELECT s ->> 'timezone' AS tz, (s ->> 'from')::int AS f, (s ->> 'to')::int AS e,
           (s ->> 'days')::int AS d, (at AT TIME ZONE (s ->> 'timezone'))::date AS today
    WHERE coalesce((s ->> 'enabled')::boolean, false) AND (s ->> 'days')::int & 127 <> 0
  ), local AS (
    SELECT tz,
           (today + k) + make_interval(mins => f) AS ls,
           CASE WHEN f < e THEN (today + k) + make_interval(mins => e)
                WHEN f > e THEN (today + k + 1) + make_interval(mins => e)
                ELSE (today + k + 1)::timestamp
           END AS le
    FROM p, generate_series(-8, 15) AS k
    WHERE ((d >> (extract(isodow FROM today + k)::int - 1)) & 1) = 1
  ), w AS (
    SELECT ls AT TIME ZONE tz AS s0, le AT TIME ZONE tz AS e0 FROM local
  ), joined AS (
    SELECT s0, e0, coalesce(s0 <= lag(e0) OVER (ORDER BY s0), false) AS joins FROM w
  ), islands AS (
    SELECT s0, e0, sum(CASE WHEN joins THEN 0 ELSE 1 END) OVER (ORDER BY s0) AS island
    FROM joined
  )
  SELECT '-infinity'::timestamptz, 'infinity'::timestamptz
  FROM p WHERE f = e AND d & 127 = 127
  UNION ALL
  (SELECT min(s0), max(e0)
   FROM islands
   WHERE NOT EXISTS (SELECT 1 FROM p WHERE f = e AND d & 127 = 127)
   GROUP BY island
   HAVING max(e0) > at
   ORDER BY min(s0)
   LIMIT 1)
$$;

-- One row per person with a schedule that has a window: the current or
-- next one. from_at is when holding began (the window's start, or later
-- if the schedule was set inside it); due_at is when its summary is due.
CREATE TABLE readstate.dnd_summaries (
  principal_id  uuid PRIMARY KEY,
  from_at       timestamptz NOT NULL,
  due_at        timestamptz NOT NULL    -- 'infinity': a schedule that never ends
);
CREATE INDEX dnd_summaries_due ON readstate.dnd_summaries (due_at);

-- Plans person `p`'s next summary at `at` from their schedule now: run
-- when the schedule is kept, and after each summary (at its due time).
-- A window under way (holding since before `at`) keeps what it held: it
-- goes on to the new window's end if the schedule still covers `at`, else
-- it is summarised at `at`. Otherwise the window `at` is in (from `at`) or
-- the next one; none: no row.
CREATE FUNCTION readstate.dnd_plan(p uuid, at timestamptz) RETURNS void
LANGUAGE plpgsql AS $$
DECLARE
  sched     jsonb;
  held_from timestamptz;
  w_starts  timestamptz;
  w_ends    timestamptz;
BEGIN
  SELECT dnd_schedule INTO sched FROM readstate.notification_prefs
   WHERE principal_id = p AND scope_kind = 0;
  SELECT from_at INTO held_from FROM readstate.dnd_summaries
   WHERE principal_id = p AND from_at <= at FOR UPDATE;
  SELECT starts, ends INTO w_starts, w_ends FROM readstate.dnd_window(sched, at);
  IF held_from IS NOT NULL THEN
    UPDATE readstate.dnd_summaries
       SET due_at = CASE WHEN w_starts IS NOT NULL AND w_starts <= at THEN w_ends
                         ELSE least(due_at, at) END
     WHERE principal_id = p;
  ELSIF w_starts IS NOT NULL THEN
    INSERT INTO readstate.dnd_summaries (principal_id, from_at, due_at)
    VALUES (p, greatest(w_starts, at), w_ends)
    ON CONFLICT (principal_id) DO UPDATE
      SET from_at = EXCLUDED.from_at, due_at = EXCLUDED.due_at;
  ELSE
    DELETE FROM readstate.dnd_summaries WHERE principal_id = p;
  END IF;
END
$$;

-- Schedules kept before this: their next window.
SELECT readstate.dnd_plan(principal_id, now())
FROM readstate.notification_prefs
WHERE scope_kind = 0 AND dnd_schedule IS NOT NULL;
