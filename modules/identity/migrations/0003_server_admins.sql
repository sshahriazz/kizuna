-- Server admins (slice 4.1): whether the identity server says this identity
-- holds the `kizuna_admin` project role. Set from the ID token's role
-- claims at every sign-in and refreshed by the 10-minute account re-check,
-- so taking the role away at the identity server counts within minutes.
-- Server admins may create workspaces when `[directory] workspace_creation`
-- is "admins" (the default).
ALTER TABLE identity.external_identities
  ADD COLUMN server_admin boolean NOT NULL DEFAULT false;
