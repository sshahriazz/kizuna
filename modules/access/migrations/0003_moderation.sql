-- Access, slice 10.4: automod. Bans, timeouts and mutes are 0001's (2.9).
--
-- A workspace's automod rules: no row means its kind's defaults (a
-- community blocks links from members of less than 10 minutes, owner
-- decision Q4; a team has none).
CREATE TABLE access.automod_rules (
  workspace_id        uuid    PRIMARY KEY,
  block_links         boolean NOT NULL,
  new_member_minutes  integer NOT NULL CHECK (new_member_minutes BETWEEN 1 AND 10080),
  word_filter         boolean NOT NULL,
  words               text[]  NOT NULL DEFAULT '{}' CHECK (cardinality(words) <= 200),
  updated_by          uuid    NOT NULL,
  updated_at          timestamptz NOT NULL DEFAULT now()
);

-- Messages the word filter held until a moderator looks. The body is
-- sealed with the author's data key as a message's is (AAD: 'held' ‖ id ‖
-- channel ‖ author ‖ key), never stored in clear. Approving posts it
-- through the send path (it gets its seq then, and `message_id`);
-- rejecting keeps only the decision (the body is emptied).
CREATE TABLE access.held_messages (
  id              uuid     PRIMARY KEY,          -- UUIDv7: the queue's order
  workspace_id    uuid     NOT NULL,
  channel_id      uuid     NOT NULL,
  author_id       uuid     NOT NULL,
  key_id          uuid     NOT NULL,             -- → crypto.data_keys
  body_ct         bytea    NOT NULL,
  body_nonce      bytea    NOT NULL CHECK (octet_length(body_nonce) = 12),
  reply_to_id     uuid,
  attachment_ids  uuid[]   NOT NULL DEFAULT '{}',
  rule            text     NOT NULL CHECK (rule IN ('word_filter')),
  matched         text     NOT NULL,
  status          text     NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
  decided_by      uuid,
  decided_at      timestamptz,
  reason          text     CHECK (char_length(reason) <= 512),
  message_id      uuid
);
-- The review queue: a workspace's pending ones, oldest first.
CREATE INDEX held_messages_pending ON access.held_messages (workspace_id, id)
  WHERE status = 'pending';
