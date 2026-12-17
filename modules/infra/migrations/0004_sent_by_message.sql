-- O7 (docs/02 §9.1): a person's own messages, read back in a page or a
-- resync, name the keys their sends went with (Idempotency::sent_with).
-- Only sends' rows name a message: the read goes by the person and the
-- page's message ids, past their other commands' keys. Additive: an index
-- only, on a table that holds 24 hours of keys.
CREATE INDEX idempotency_sent ON infra.idempotency (principal_id, message_id)
  WHERE message_id IS NOT NULL;
