-- The event bus's tables (slice 2.5; docs/03 §5.12, ADRs 032, 033): the one
-- transactional outbox, a cursor per consumer reading it, and the inbox
-- JetStream consumers de-duplicate with.

-- Written in the same transaction as the change it tells of.
CREATE TABLE infra.outbox (
  id            uuid   PRIMARY KEY,                     -- the event's id (UUIDv7) = EventEnvelope.event_id = Nats-Msg-Id
  txid          xid8   NOT NULL DEFAULT pg_current_xact_id(),  -- the writing transaction: read by commit visibility
  aggregate_id  uuid   NOT NULL,                        -- channel_id, workspace_id, principal_id…
  aggregate_seq bigint,                                 -- the aggregate's own order (a channel's seq for messaging events)
  subject       text   NOT NULL CHECK (char_length(subject) BETWEEN 1 AND 200),  -- 'evt.messaging.p7.message_created'
  payload       bytea  NOT NULL,                        -- the protobuf EventEnvelope (content stays ciphertext)
  created_at    timestamptz NOT NULL DEFAULT now()
);
-- Every reader: (txid, id) after its cursor, below the oldest running transaction.
CREATE INDEX outbox_by_txid ON infra.outbox (txid, id);

-- One row per reader of the outbox (the JetStream relay first).
CREATE TABLE infra.consumer_cursors (
  consumer      text PRIMARY KEY CHECK (char_length(consumer) BETWEEN 1 AND 64),
  txid          xid8 NOT NULL DEFAULT '0',             -- position: the last (txid, id) handled
  event_id      uuid NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
  watermark_at  timestamptz,                           -- created_at of the last event handled (catch-up start, §9.5)
  updated_at    timestamptz NOT NULL DEFAULT now()
);

-- JetStream consumers that write to Postgres record each event here in the
-- same transaction as their writes, so a redelivery changes nothing.
CREATE TABLE infra.inbox (
  consumer      text NOT NULL,
  event_id      uuid NOT NULL,
  processed_at  timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (consumer, event_id)
);
CREATE INDEX inbox_by_age ON infra.inbox (processed_at);  -- the 7-day prune

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE
      ON infra.outbox, infra.consumer_cursors, infra.inbox TO kizuna_app;
  END IF;
END
$$;
