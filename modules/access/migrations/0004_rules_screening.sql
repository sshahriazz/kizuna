-- Access, slice 10.6: rules screening. A newcomer to a workspace that
-- screens reads its rules and agrees before they can post or react there
-- (the `awaiting_rules` relationship while they haven't).
--
-- A workspace's setting: no row means its kind's default (a community
-- screens, a team doesn't). `rules_channel_id` names the channel with the
-- rules; none (or one that went) means the channel named "rules".
CREATE TABLE access.rules_screening (
  workspace_id      uuid    PRIMARY KEY,
  enabled           boolean NOT NULL,
  rules_channel_id  uuid,
  updated_by        uuid    NOT NULL,
  updated_at        timestamptz NOT NULL DEFAULT now()
);

-- Who was asked to agree, and when they did (NULL: not yet). Written when
-- someone joins a workspace that screens; gone when they leave (joining
-- again asks again). Turning screening off drops those still waiting.
CREATE TABLE access.rules_agreements (
  workspace_id  uuid        NOT NULL,
  principal_id  uuid        NOT NULL,
  asked_at      timestamptz NOT NULL DEFAULT now(),
  agreed_at     timestamptz,
  PRIMARY KEY (workspace_id, principal_id)
);
-- The workspaces a person still has to agree in (opening DMs, 10.6).
CREATE INDEX rules_agreements_waiting ON access.rules_agreements (principal_id)
  WHERE agreed_at IS NULL;
