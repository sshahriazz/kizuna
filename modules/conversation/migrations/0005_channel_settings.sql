-- A channel's settings (slice 5.3): who archived it, for the audit log
-- (10.5). Renames, topics and moves use the columns 0001 made.
ALTER TABLE conversation.channels ADD COLUMN archived_by uuid;  -- → identity.principals
