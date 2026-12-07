-- Forums (slice 9.5; docs/03 §5.4): a forum channel's posts are threads
-- (kind thread, parent the forum, no root message: the post's first
-- message is the thread's own first), titled in channels.name. A forum's
-- tags are its own, in order; a post carries some of them. Pinned posts
-- list first (pinned_at, set by those who manage the forum).
ALTER TABLE conversation.channels ADD COLUMN pinned_at timestamptz;

CREATE TABLE conversation.forum_tags (
  id          uuid    PRIMARY KEY,
  channel_id  uuid    NOT NULL REFERENCES conversation.channels(id) ON DELETE CASCADE,
  name        text    NOT NULL CHECK (char_length(name) BETWEEN 1 AND 32),
  emoji       text    CHECK (char_length(emoji) <= 32),
  position    integer NOT NULL DEFAULT 0
);
-- One name per forum, whatever its case.
CREATE UNIQUE INDEX forum_tags_name ON conversation.forum_tags (channel_id, lower(name));

CREATE TABLE conversation.thread_tags (
  thread_id   uuid NOT NULL REFERENCES conversation.channels(id) ON DELETE CASCADE,
  tag_id      uuid NOT NULL REFERENCES conversation.forum_tags(id) ON DELETE CASCADE,
  PRIMARY KEY (thread_id, tag_id)
);
-- The tag filter ("has one of"), and a tag's removal.
CREATE INDEX thread_tags_by_tag ON conversation.thread_tags (tag_id, thread_id);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE ON conversation.forum_tags, conversation.thread_tags TO kizuna_app;
  END IF;
END
$$;
