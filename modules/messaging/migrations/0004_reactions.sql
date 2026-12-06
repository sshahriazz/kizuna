-- Reactions (slice 7.3; docs/03-DATABASE-DESIGN.md §5.5). Who reacted is
-- here; the counts are denormalised on the message (reaction_summary), so
-- a history page needs no join. Both change in one transaction, the
-- message row locked first, so concurrent reactors count right. Each
-- change takes the channel's next seq and a channel_events row (kind 2),
-- so resync carries it.
CREATE TABLE messaging.reactions (             -- not partitioned
  channel_id    uuid NOT NULL,
  message_id    uuid NOT NULL,
  emoji         text NOT NULL CHECK (char_length(emoji) BETWEEN 1 AND 64),  -- a grapheme, or 'c:<id>' (custom, later)
  principal_id  uuid NOT NULL,
  created_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, message_id, emoji, principal_id)
);
-- "Which of these did I react with" for a history page, and erasure.
CREATE INDEX reactions_by_principal ON messaging.reactions (principal_id, channel_id, message_id);

-- reaction_summary is {"👍": [count, first_ms], …}: the count, and when
-- the first of them reacted, so the bar keeps the order reactions came in.
-- These read it as two arrays in that order (no jsonb decoding in the app).
CREATE FUNCTION messaging.reaction_emojis(s jsonb) RETURNS text[]
  LANGUAGE sql IMMUTABLE PARALLEL SAFE
  RETURN ARRAY(SELECT e.key FROM jsonb_each(s) AS e
               ORDER BY (e.value ->> 1)::bigint, e.key);
CREATE FUNCTION messaging.reaction_counts(s jsonb) RETURNS integer[]
  LANGUAGE sql IMMUTABLE PARALLEL SAFE
  RETURN ARRAY(SELECT (e.value ->> 0)::integer FROM jsonb_each(s) AS e
               ORDER BY (e.value ->> 1)::bigint, e.key);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE ON messaging.reactions TO kizuna_app;
  END IF;
END
$$;
