-- Drafts synced across a person's devices (slice 6.4; docs/01 §6.5,
-- docs/03 §5.5). A draft is a Loro document on the apps; the server keeps
-- its updates as they came (it never reads them), sealed with the
-- person's own key, and relays each to their other sessions. One head row
-- per person and conversation numbers the updates and bounds their size;
-- an app may replace the updates it has seen with one snapshot (compact),
-- and clearing (sending, or emptying the composer) deletes it all.
CREATE TABLE messaging.drafts (                -- not partitioned
  principal_id  uuid        NOT NULL,
  channel_id    uuid        NOT NULL,          -- a channel, thread or DM
  workspace_id  uuid,                          -- none: a DM
  last_seq      bigint      NOT NULL DEFAULT 0, -- the newest update's number
  cleared_seq   bigint      NOT NULL DEFAULT 0, -- last_seq when last cleared: an app
                                                -- that saw less starts afresh
  updates       integer     NOT NULL DEFAULT 0, -- rows held
  bytes         bigint      NOT NULL DEFAULT 0, -- their ciphertext, in bytes
  updated_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, channel_id)
) WITH (fillfactor = 80);

CREATE TABLE messaging.draft_updates (         -- not partitioned
  principal_id  uuid   NOT NULL,
  channel_id    uuid   NOT NULL,
  seq           bigint NOT NULL,
  key_id        uuid   NOT NULL,               -- → crypto.data_keys: the person's own key (scope 2)
  update_ct     bytea  NOT NULL,               -- AES-256-GCM, AAD = tag ‖ principal ‖ channel ‖ key
  update_nonce  bytea  NOT NULL CHECK (octet_length(update_nonce) = 12),
  PRIMARY KEY (principal_id, channel_id, seq)
);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, UPDATE ON messaging.drafts TO kizuna_app;
    GRANT SELECT, INSERT, DELETE ON messaging.draft_updates TO kizuna_app;
  END IF;
END
$$;
