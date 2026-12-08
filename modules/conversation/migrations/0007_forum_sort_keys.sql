-- A forum's posts in stored order (follow-up to 9.5; docs/03 §5.4): each
-- post (a thread with no root message) keeps what the grid sorts by, so a
-- page reads only its rows through a keyset index. The app keeps them in
-- the transactions that change them: every message written in a post
-- (activity: the last message's time; replies: its live messages but the
-- first), a message deleted (replies; the first's votes go with it) and a
-- 👍 on the first message (votes).
ALTER TABLE conversation.channels
  ADD COLUMN created_ms  bigint,
  ADD COLUMN activity_ms bigint,
  ADD COLUMN reply_count integer NOT NULL DEFAULT 0,
  ADD COLUMN vote_count  integer NOT NULL DEFAULT 0;

-- The posts made before: their keys from what messaging holds, when its
-- tables are there (a fresh database has no posts yet). The last message's
-- time is its id's (UUIDv7: the first 48 bits are Unix milliseconds).
UPDATE conversation.channels
SET created_ms  = (extract(epoch FROM created_at) * 1000)::bigint,
    activity_ms = (extract(epoch FROM created_at) * 1000)::bigint
WHERE kind = 'thread' AND root_message_id IS NULL;

DO $$
BEGIN
  IF to_regclass('messaging.channel_heads') IS NOT NULL THEN
    UPDATE conversation.channels t
    SET activity_ms = COALESCE(
          ('x' || substr(replace(h.last_message_id::text, '-', ''), 1, 12))::bit(48)::bigint,
          t.activity_ms),
        reply_count = GREATEST(h.message_count - 1, 0)
    FROM messaging.channel_heads h
    WHERE h.channel_id = t.id AND t.kind = 'thread' AND t.root_message_id IS NULL;
  END IF;
  IF to_regclass('messaging.messages') IS NOT NULL THEN
    UPDATE conversation.channels t
    SET vote_count = COALESCE((m.reaction_summary -> '👍' ->> 0)::integer, 0)
    FROM messaging.messages m
    WHERE m.channel_id = t.id AND m.seq = 1
      AND t.kind = 'thread' AND t.root_message_id IS NULL;
  END IF;
END
$$;

-- One per sort: pinned first, then the sort's value, then the newest id,
-- all descending (scanned backwards).
CREATE INDEX posts_by_activity ON conversation.channels
  (parent_id, (pinned_at IS NOT NULL), activity_ms, id)
  WHERE kind = 'thread' AND root_message_id IS NULL AND archived_at IS NULL;
CREATE INDEX posts_by_created ON conversation.channels
  (parent_id, (pinned_at IS NOT NULL), created_ms, id)
  WHERE kind = 'thread' AND root_message_id IS NULL AND archived_at IS NULL;
CREATE INDEX posts_by_replies ON conversation.channels
  (parent_id, (pinned_at IS NOT NULL), reply_count, id)
  WHERE kind = 'thread' AND root_message_id IS NULL AND archived_at IS NULL;
CREATE INDEX posts_by_votes ON conversation.channels
  (parent_id, (pinned_at IS NOT NULL), vote_count, id)
  WHERE kind = 'thread' AND root_message_id IS NULL AND archived_at IS NULL;
