-- Slice 7.1: a deleted message's files are marked deleted in the delete's
-- transaction; their bytes go right after, or with the sweep if that
-- fails. This finds those still to go.
CREATE INDEX attachments_unswept ON media.attachments (deleted_at)
  WHERE state = 'deleted' AND object_key IS NOT NULL;
