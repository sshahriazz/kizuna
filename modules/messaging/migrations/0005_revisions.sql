-- Edit and delete (slice 7.1; docs/03-DATABASE-DESIGN.md §5.5).
--
-- An edit moves the message's previous body here, still sealed with its
-- own key (the AAD binds it to the message, so it opens as the message
-- did), and writes the new one on the message: one transaction, the
-- message row locked first, so a message's revisions are numbered 1, 2, …
-- with no gaps. A delete empties the message (a tombstone in its place)
-- and removes its revisions in the same transaction: old bodies never
-- outlive the delete. Each takes the channel's next seq and an event
-- (kind 3 edited, 4 deleted), so resync carries it.
CREATE TABLE messaging.message_revisions (     -- not partitioned
  channel_id  uuid        NOT NULL,
  message_id  uuid        NOT NULL,
  revision    integer     NOT NULL CHECK (revision >= 1),  -- 1: the body as first sent
  editor_id   uuid        NOT NULL,                        -- who replaced it (the author)
  key_id      uuid        NOT NULL,                        -- → crypto.data_keys: the key it was sealed with
  body_ct     bytea       NOT NULL,
  body_nonce  bytea       NOT NULL CHECK (octet_length(body_nonce) = 12),
  created_at  timestamptz NOT NULL DEFAULT now(),          -- when it was replaced
  PRIMARY KEY (channel_id, message_id, revision)
);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, DELETE ON messaging.message_revisions TO kizuna_app;
  END IF;
END
$$;
