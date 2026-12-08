-- The erasure ledger says how its subject was hashed (follow-up to slice
-- 14.2; docs/03 §5.9): 'hmac-sha256' with the server's subject key
-- ([compliance] subject_key_secret), or 'sha256' (unkeyed: no key
-- configured, and every entry written before this column).
ALTER TABLE compliance.erasure_ledger
  ADD COLUMN subject_form text NOT NULL DEFAULT 'sha256'
    CHECK (subject_form IN ('sha256', 'hmac-sha256'));
