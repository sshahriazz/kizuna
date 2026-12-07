-- Threads (slice 9.3; ADR 011, docs/03 §5.5): a thread is a channel of its
-- own, so its replies use the same heads, messages and events. Its summary
-- ("12 replies · last 3m ago" and who replied) is the thread's head:
-- message_count and last_message_id were there; this keeps the last few
-- distinct writers on it, newest first, set by each message's own head
-- update (no extra write, never counted on read). Not indexed, so the
-- head's updates stay HOT.
--
-- The root message keeps the thread's id in messages.thread_id (flags
-- bit2 has_thread); a reply also sent to the channel is a copy there with
-- the thread's id and flags bit4 (also_sent_from_thread). Both columns
-- were made in 0001. A thread starting is a channel event of kind 5.
ALTER TABLE messaging.channel_heads
  ADD COLUMN recent_author_ids uuid[] NOT NULL DEFAULT '{}';
