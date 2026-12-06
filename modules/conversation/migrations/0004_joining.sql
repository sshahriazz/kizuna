-- Joining and hiding channels (slice 5.2; docs/design/workspace-kinds.md
-- §2). A team member's joined public channels are channel_members rows
-- (0003); this adds a community member's hidden channels, and when joining
-- began.

-- Channels a person hid from their sidebar (a community's ALL list). Read
-- by person; a channel's rows go with it.
CREATE TABLE conversation.hidden_channels (
  principal_id  uuid NOT NULL,                 -- → identity.principals
  channel_id    uuid NOT NULL REFERENCES conversation.channels(id) ON DELETE CASCADE,
  hidden_at     timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, channel_id)
);

-- One row: when this schema began keeping joined channels. Teams made
-- before it had every channel in every sidebar; `kizuna migrate` joins
-- their members to their public channels once (the 5.2 backfill), and
-- teams made after start from #general and the default channels.
CREATE TABLE conversation.joining_began (
  one  boolean     PRIMARY KEY DEFAULT true CHECK (one),
  at   timestamptz NOT NULL DEFAULT now()
);
INSERT INTO conversation.joining_began DEFAULT VALUES;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE ON conversation.hidden_channels TO kizuna_app;
    REVOKE INSERT, UPDATE, DELETE ON conversation.joining_began FROM kizuna_app;
    GRANT SELECT ON conversation.joining_began TO kizuna_app;
  END IF;
END
$$;
