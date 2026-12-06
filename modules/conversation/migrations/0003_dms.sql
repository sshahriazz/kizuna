-- Direct messages (docs/03 §5.4; slice 9.1): a DM is a channel of kind 'dm'
-- with no workspace (ADR 011: one message path for everything). Its
-- participants are channel_members rows, the source of SpiceDB's
-- channel#participant relationships (through the authz outbox, the DM's
-- channel as the aggregate). dm_pairs makes one DM per pair of people.
-- Thread followers (9.3) and a team's joined channels (5.2) use
-- channel_members too.
CREATE TABLE conversation.channel_members (
  channel_id    uuid NOT NULL REFERENCES conversation.channels(id) ON DELETE CASCADE,
  principal_id  uuid NOT NULL,                 -- → identity.principals
  following     boolean NOT NULL DEFAULT true,
  joined_at     timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, principal_id)
);
-- A person's DMs (and, later, followed threads and joined channels).
CREATE INDEX channel_members_by_principal ON conversation.channel_members (principal_id);

-- One 1:1 DM per pair, the lower id first; opening it again returns it.
CREATE TABLE conversation.dm_pairs (
  low_id      uuid NOT NULL,
  high_id     uuid NOT NULL,
  channel_id  uuid NOT NULL UNIQUE REFERENCES conversation.channels(id),
  PRIMARY KEY (low_id, high_id),
  CHECK (low_id < high_id)
);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE ON conversation.channel_members, conversation.dm_pairs TO kizuna_app;
  END IF;
END
$$;
