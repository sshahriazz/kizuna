-- Access, slice 5.1: which one-off backfills have run for which workspace.
-- A slice that introduces a capability fills it in for the workspaces made
-- before it, from their kind (`kizuna migrate`, after the module
-- migrations). The row makes the step run once per workspace: a grant an
-- owner later takes away is never put back.
CREATE TABLE access.backfills (
  name          text NOT NULL,                 -- e.g. '5.1-create-channels'
  workspace_id  uuid NOT NULL,
  done_at       timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (name, workspace_id)
);

-- Written only by `kizuna migrate` (the schema owner); the app may read it.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kizuna_app') THEN
    REVOKE INSERT, UPDATE, DELETE ON access.backfills FROM kizuna_app;
    GRANT SELECT ON access.backfills TO kizuna_app;
  END IF;
END
$$;
