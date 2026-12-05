-- Sessions and devices (slice 3.3; docs/03-DATABASE-DESIGN.md §5.2).
--
-- The 10-minute re-check against the identity server reads each account's
-- state with kizuna's read-only service user (`kizuna-server`), not with a
-- refresh token per session: the desktop app keeps no identity-server
-- tokens, so the columns meant for one are dropped (docs/03 §5.2 said so).
ALTER TABLE identity.sessions
  DROP COLUMN idp_refresh_ct,
  DROP COLUMN idp_refresh_nonce,
  DROP COLUMN idp_refresh_key_id;
