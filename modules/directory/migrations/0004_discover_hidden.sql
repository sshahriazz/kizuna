-- Directory, a follow-up to 4.8: a server admin's list of the communities
-- hidden from Discover, the most recently hidden first, with who hid each
-- (the columns 0003 added). Hidden ones are few; this finds them without
-- reading every workspace.
CREATE INDEX workspaces_discover_hidden ON directory.workspaces (discover_hidden_at DESC, id DESC)
  WHERE discover_hidden_at IS NOT NULL AND deleted_at IS NULL;
