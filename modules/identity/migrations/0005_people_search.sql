-- People search (slice 4.7): "invite by username" finds people by the start
-- of their @username or display name. LIKE 'abc%' uses a btree only with
-- pattern ops (the database's collation isn't C), so each gets one.
CREATE INDEX principals_username_prefix ON identity.principals (username text_pattern_ops)
  WHERE username_confirmed_at IS NOT NULL AND status = 'active';
CREATE INDEX profiles_name_prefix ON identity.profiles (lower(display_name) text_pattern_ops);
