-- Slice 7.4: mentions (docs/03-DATABASE-DESIGN.md §5.5 and §5.6). The
-- people, roles and @channel columns were made with the table; @here is
-- stored too so history shows whether it pinged (it needs the channel's
-- mention_everyone, as @channel does). It isn't counted on read: it is for
-- whoever is online when it is delivered, so it stays out of
-- last_broad_mention_seq and the messages_broad_mentions index.
--
-- A constant default: adding the column rewrites nothing.
ALTER TABLE messaging.messages
  ADD COLUMN mention_here boolean NOT NULL DEFAULT false;
