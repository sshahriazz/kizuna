-- Invites (slice 4.2; docs/03-DATABASE-DESIGN.md §5.2): the way into a
-- workspace. A code is 12 characters of Crockford base32 (60 random bits;
-- kizuna-contract-directory::invites), stored upper case without dashes.
-- Run by `kizuna migrate`; kizuna_app's grants come from 0001's default
-- privileges.
CREATE TABLE directory.invites (
  code          text PRIMARY KEY CHECK (code ~ '^[0-9A-HJKMNP-TV-Z]{12}$'),
  workspace_id  uuid NOT NULL REFERENCES directory.workspaces(id),
  channel_id    uuid,                          -- optional landing channel (→ conversation.channels)
  created_by    uuid NOT NULL,                 -- → identity.principals
  max_uses      integer CHECK (max_uses > 0),  -- NULL: no limit
  uses          integer NOT NULL DEFAULT 0 CHECK (uses >= 0),
  expires_at    timestamptz,                   -- NULL: never
  revoked_at    timestamptz,
  invitee_id    uuid,                          -- invite by username (4.7): only this principal may accept
  created_at    timestamptz NOT NULL DEFAULT now(),
  CHECK (max_uses IS NULL OR uses <= max_uses),
  CHECK (invitee_id IS NULL OR max_uses = 1)
);
-- A workspace's invites that may still work, newest first.
CREATE INDEX invites_by_ws ON directory.invites (workspace_id, created_at DESC) WHERE revoked_at IS NULL;
CREATE INDEX invites_by_invitee ON directory.invites (invitee_id)
  WHERE invitee_id IS NOT NULL AND revoked_at IS NULL;
