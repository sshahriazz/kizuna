-- Custom status (slice 8.4): the status text is sealed with its own key
-- id (the person's personal data key at the time), so setting a status
-- never changes the key the bio was sealed with. The text, its nonce and
-- its key come together; the emoji is kept plain (docs/03 §5.2).
ALTER TABLE identity.profiles
  ADD COLUMN status_key_id uuid,
  ADD CONSTRAINT profiles_status_text_sealed CHECK (
    (status_text_ct IS NULL) = (status_text_nonce IS NULL)
    AND (status_text_ct IS NULL) = (status_key_id IS NULL)),
  ADD CONSTRAINT profiles_status_emoji_check CHECK (char_length(status_emoji) <= 32);
