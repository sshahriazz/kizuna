-- Slice 11.2: previews (docs/02 §9.42, docs/03 §5.7). The sender's app
-- makes a file's preview (an image's thumbnail, a video's poster frame)
-- and uploads it as a small file of its own: a row here with preview_of
-- set, stored, encrypted and served like any file. The server never
-- decodes a file. Once the preview is stored and fits (its type, size and
-- the original's shape, from headers only), the original points at it
-- (preview_id); a preview goes on its original's message and goes with
-- it. preview_object_key (0001) stays unused: a preview is a row.
ALTER TABLE media.attachments
  ADD COLUMN preview_of uuid,                    -- a preview: the file it shows
  ADD COLUMN preview_id uuid,                    -- its stored preview
  ADD COLUMN blurhash   text CHECK (char_length(blurhash) <= 166);
CREATE INDEX attachments_previews ON media.attachments (preview_of)
  WHERE preview_of IS NOT NULL;
