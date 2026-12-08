-- Directory, a follow-up to 4.8: a community's category (one of a fixed
-- list) and primary language (a BCP 47 tag), set by its owner in
-- `settings` (`category`, `language`), shown on its Discover card and
-- used as Discover's filters. Each filter reads its own index, the
-- Discover list's (0003) narrowed to one category or language, most
-- members first; the rest of the rules are checked on those rows.
CREATE INDEX workspaces_discover_category
  ON directory.workspaces ((settings ->> 'category'), member_count DESC, id)
  WHERE kind = 'community' AND deleted_at IS NULL AND discover_hidden_at IS NULL;
CREATE INDEX workspaces_discover_language
  ON directory.workspaces ((settings ->> 'language'), member_count DESC, id)
  WHERE kind = 'community' AND deleted_at IS NULL AND discover_hidden_at IS NULL;
