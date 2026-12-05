-- Messaging (docs/03-DATABASE-DESIGN.md §5.5; ADRs 031, 034), slice 6.1:
-- channel heads (the sequencer) and messages. Run by `kizuna migrate` as
-- kizuna_migrator, which owns the schema; the app connects as kizuna_app
-- with the grants at the end.
--
-- Not yet: channel_events (its first reader is resync, 2.4), the outbox row
-- (no consumer yet) and idempotency (6.3); revisions, reactions, pins,
-- saved items, scheduled messages and daily activity come with their
-- slices.
CREATE SCHEMA IF NOT EXISTS messaging;

-- The sequencer (ADR 031). One narrow row per channel (threads included).
-- Any node may update it; the row lock orders concurrent sends. No owner,
-- lease or fencing columns. A channel's row is made by its first message
-- (INSERT … ON CONFLICT DO UPDATE takes the same row lock).
CREATE TABLE messaging.channel_heads (
  channel_id             uuid   PRIMARY KEY,   -- → conversation.channels
  workspace_id           uuid,
  last_seq               bigint NOT NULL DEFAULT 0,  -- every channel event: messages, edits, deletes, reactions, pins
  last_message_seq       bigint NOT NULL DEFAULT 0,  -- new messages only: what unread compares against (ADR 036)
  last_message_id        uuid,
  message_count          integer NOT NULL DEFAULT 0, -- live messages; for a thread this is the reply count
  last_broad_mention_seq bigint NOT NULL DEFAULT 0,  -- seq of the last @everyone / @role message (§5.6)
  updated_at             timestamptz NOT NULL DEFAULT now()
) WITH (fillfactor = 70);
-- Only the primary key is indexed, so every update is HOT.

CREATE TABLE messaging.messages (
  channel_id            uuid     NOT NULL,
  id                    uuid     NOT NULL,     -- UUIDv7, minted by the node handling the send; an address, not an order
  seq                   bigint   NOT NULL,     -- channel seq of the creating event: the order
  author_id             uuid     NOT NULL,     -- → identity.principals (a system message: the person it is about)
  on_behalf_of          uuid,                  -- agent messages: the delegating human
  kind                  smallint NOT NULL DEFAULT 0,  -- 0 default · 1 reply · 2 system · 3 thread_starter
  flags                 integer  NOT NULL DEFAULT 0,  -- bit0 edited · bit1 pinned · bit2 has_thread
                                                      -- bit3 suppress_embeds · bit4 also_sent_from_thread
  reply_to_id           uuid,
  thread_id             uuid,                  -- → conversation.channels (kind=thread); set once, at thread creation
  key_id                uuid     NOT NULL,     -- → crypto.data_keys: the author's (workspace, author) key; system: the workspace's
  body_ct               bytea    NOT NULL,     -- AES-256-GCM (with tag), AAD = channel_id ‖ id ‖ key_id; empty after delete (tombstone)
  body_nonce            bytea    NOT NULL CHECK (octet_length(body_nonce) = 12),
  body_format           smallint NOT NULL DEFAULT 1,  -- 1 = the contract's protobuf (kizuna.messaging.v1):
                                                      --     Body for kind 0, SystemEvent for kind 2
  mention_user_ids      uuid[]   NOT NULL DEFAULT '{}',
  mention_role_ids      uuid[]   NOT NULL DEFAULT '{}',
  mention_everyone      boolean  NOT NULL DEFAULT false,
  attachment_ids        uuid[]   NOT NULL DEFAULT '{}',
  reaction_summary      jsonb    NOT NULL DEFAULT '{}'::jsonb,  -- {"👍":3,"c:9123":1}
  edited_at             timestamptz,
  deleted_at            timestamptz,
  created_at            timestamptz GENERATED ALWAYS AS (uuid_extract_timestamp(id)) VIRTUAL,  -- PG18: zero storage
  PRIMARY KEY (channel_id, seq),
  UNIQUE (channel_id, id)
) PARTITION BY HASH (channel_id);

-- 16 partitions, made once here (never by the maintenance job): every hot
-- query names channel_id, so it touches one; no insert can miss a partition.
DO $$
BEGIN
  FOR r IN 0..15 LOOP
    EXECUTE format(
      'CREATE TABLE messaging.messages_p%s PARTITION OF messaging.messages
         FOR VALUES WITH (MODULUS 16, REMAINDER %s) WITH (fillfactor = 90)',
      lpad(r::text, 2, '0'), r);
  END LOOP;
END
$$;

CREATE INDEX messages_by_author ON messaging.messages (author_id, id);   -- DSR export / erasure / "from:"
CREATE INDEX messages_broad_mentions ON messaging.messages (channel_id, seq)
  WHERE mention_everyone OR cardinality(mention_role_ids) > 0;            -- @everyone / @role counts on read

-- The app's role (deploy/dokploy/kizuna-db.compose.yml). Test databases may
-- not have it.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT USAGE ON SCHEMA messaging TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA messaging TO kizuna_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA messaging
      GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO kizuna_app;
    REVOKE INSERT, UPDATE, DELETE ON messaging._sqlx_migrations FROM kizuna_app;
  END IF;
END
$$;
