-- Erased people (follow-up to slice 14.2; docs/03 §5.9 "Erasure"): once a
-- person's keys are destroyed no new key is ever made for them. The
-- erasure inserts the row in its transaction, under an exclusive
-- transaction-level advisory lock on the person; storing a new key of
-- theirs takes the same lock shared and then looks here, so a key made
-- while the erasure commits is either destroyed with the others (it
-- committed first) or refused (it came after). No personal data: the id only.
CREATE TABLE crypto.erased_principals (
  principal_id  uuid PRIMARY KEY,
  erased_at     timestamptz NOT NULL DEFAULT now()
);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    GRANT SELECT, INSERT ON crypto.erased_principals TO kizuna_app;
    -- Never undone by the app (the default privileges would allow UPDATE).
    REVOKE UPDATE, DELETE ON crypto.erased_principals FROM kizuna_app;
  END IF;
END
$$;
