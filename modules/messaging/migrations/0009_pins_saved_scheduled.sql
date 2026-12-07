-- Pins, saved items and scheduled messages (slice 7.5; docs/03 §5.5).

-- How many messages are pinned in the channel (the header's count): kept
-- with each pin and unpin under the head's row lock.
ALTER TABLE messaging.channel_heads
  ADD COLUMN pin_count integer NOT NULL DEFAULT 0 CHECK (pin_count >= 0);

-- A channel's pins. The message's flags bit1 says the same, for pages.
CREATE TABLE messaging.pins (                    -- not partitioned
  channel_id  uuid        NOT NULL,
  message_id  uuid        NOT NULL,
  pinned_by   uuid        NOT NULL,
  pinned_at   timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, message_id)
);
-- The pins panel: newest pin first.
CREATE INDEX pins_by_time ON messaging.pins (channel_id, pinned_at DESC);

-- A person's saved messages ("Save for later"), with a reminder. The
-- reminder is a durable job (jobs.jobs, kind messaging.saved_reminder)
-- that sets reminded_at once.
CREATE TABLE messaging.saved_items (             -- not partitioned
  principal_id  uuid        NOT NULL,
  channel_id    uuid        NOT NULL,
  message_id    uuid        NOT NULL,
  remind_at     timestamptz,
  reminded_at   timestamptz,
  done_at       timestamptz,
  -- To the millisecond: the Saved view's cursor is (created_at, message_id).
  created_at    timestamptz NOT NULL DEFAULT date_trunc('milliseconds', now()),
  PRIMARY KEY (principal_id, channel_id, message_id)
);
-- The Saved view: newest first, open or done.
CREATE INDEX saved_by_time
  ON messaging.saved_items (principal_id, (done_at IS NOT NULL), created_at DESC, message_id DESC);

-- Messages written now and sent later by a durable job (jobs.jobs, kind
-- messaging.send_scheduled, unique key = id). The body is sealed as a
-- message's, with its own AAD (messaging::scheduled_aad), and never kept
-- in the clear or in the job's args.
CREATE TABLE messaging.scheduled_messages (      -- not partitioned
  id               uuid        PRIMARY KEY,      -- UUIDv7
  author_id        uuid        NOT NULL,
  channel_id       uuid        NOT NULL,
  key_id           uuid        NOT NULL,         -- → crypto.data_keys: as the message will be sealed
  body_ct          bytea       NOT NULL,
  body_nonce       bytea       NOT NULL CHECK (octet_length(body_nonce) = 12),
  send_at          timestamptz NOT NULL,
  status           text        NOT NULL DEFAULT 'scheduled'
                   CHECK (status IN ('scheduled', 'sent', 'cancelled', 'failed')),
  job_id           uuid        NOT NULL,         -- the durable job (jobs.jobs) that sends it
  message_id       uuid,                         -- sent: the message it became
  failure          text CHECK (char_length(failure) <= 500),
  created_at       timestamptz NOT NULL DEFAULT now(),
  updated_at       timestamptz NOT NULL DEFAULT now(),
  CHECK ((status = 'sent') = (message_id IS NOT NULL))
);
CREATE INDEX scheduled_by_author
  ON messaging.scheduled_messages (author_id, send_at) WHERE status = 'scheduled';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE ON messaging.pins TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON messaging.saved_items TO kizuna_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON messaging.scheduled_messages TO kizuna_app;
  END IF;
END
$$;
