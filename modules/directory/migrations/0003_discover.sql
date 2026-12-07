-- Directory, slice 4.8: Discover and open join. Public communities that
-- meet the listing rules (a description, rules screening on, old and big
-- enough by the server's config) are listed on this server's Discover
-- page and may be joined without an invite. A server admin may hide one:
-- then it is neither listed nor joinable that way.
ALTER TABLE directory.workspaces
  ADD COLUMN discover_hidden_at timestamptz,
  ADD COLUMN discover_hidden_by uuid;           -- → identity.principals (a server admin)

-- The Discover list: communities not deleted or hidden, most members
-- first. The rest of the rules (public, a description, age, size) are
-- checked on these rows; a server's communities are few enough.
CREATE INDEX workspaces_discover ON directory.workspaces (member_count DESC, id)
  WHERE kind = 'community' AND deleted_at IS NULL AND discover_hidden_at IS NULL;
