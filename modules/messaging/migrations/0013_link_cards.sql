-- Slice 11.3: link cards (docs/02 §9.43, docs/03 §5.5). A message's cards,
-- fetched after it was sent (a durable job), kept sealed with the
-- message's key (AAD: messaging::link_cards_aad), so no link or page text
-- is at rest in the clear. messages.flags bit5 (32) says a message has
-- them; a change takes the channel's next seq and logs a channel event of
-- kind 8; a delete takes them. Fetched pages are cached in memory only.
CREATE TABLE messaging.link_cards (              -- not partitioned
  message_id   uuid        PRIMARY KEY,
  channel_id   uuid        NOT NULL,
  key_id       uuid        NOT NULL,             -- → crypto.data_keys: the message's
  cards_ct     bytea       NOT NULL,             -- messaging.v1.LinkCards, sealed
  cards_nonce  bytea       NOT NULL CHECK (octet_length(cards_nonce) = 12),
  fetched_at   timestamptz NOT NULL DEFAULT now()
);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE ON messaging.link_cards TO kizuna_app;
  END IF;
END
$$;
