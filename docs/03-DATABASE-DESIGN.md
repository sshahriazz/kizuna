# Kizuna: Database Design, Data Modeling and Data Engineering

Revised 2026-12-04 after the [pre-Phase-2 review](REVIEW-before-phase-2.md); decisions in Architecture ADRs 027–037.

> **Companion docs:** [01-SOFTWARE-DESIGN.md](01-SOFTWARE-DESIGN.md) (contexts, protocol, phases) · [02-ARCHITECTURE.md](02-ARCHITECTURE.md) (actors, flows, failure model)
> **Target:** PostgreSQL 18 (local: Postgres.app 18.7) · ZITADEL (identity) · SpiceDB (authorization) · OpenBao Transit (KEK) · NATS JetStream · Valkey · OpenSearch · SeaweedFS (S3 API) · SQLite/SQLCipher on clients. All open source (Architecture §2.2).
> **Status:** Draft v0.1, 2026-12-02

---

## 1. Storage landscape

| Store | Role | Source of truth? | Holds |
|---|---|---|---|
| **PostgreSQL** (one cluster to start; schemas per context) | System of record | **Yes** | Everything durable: identity mappings, workspaces, memberships, roles, grants and channel access (the authority for permissions), channels, messages, read states, wrapped data keys, audit, compliance, durable jobs, the outboxes |
| **ZITADEL** (on Dokploy, ADR 027; its data in its own database `zitadel` in this Postgres) | Identity provider (OIDC) | Yes (credentials) | Accounts (open sign-up), passkeys, passwords, MFA, corporate SSO later. kizuna stores no credentials, and kizuna's roles cannot connect to the `zitadel` database |
| **SpiceDB** + its own small Postgres (on Dokploy, ADR 028) | Authorization engine | No (projection of `access`, rebuildable) | Relationships written from `access.authz_outbox`; answers `CheckPermission` and `LookupResources`. Not backed up: `rebuild_spicedb` recreates it (§10.3) |
| **OpenBao Transit** (existing, on Dokploy) | Key-encryption key (KEK) | Yes (KEK) | The KEK only; it never leaves OpenBao. Wrapped DEKs live in Postgres (`crypto.data_keys`, §5.9; ADR 034) |
| **NATS JetStream** (from search, slice 12.2, or clustering; ADR 032) | Durable event streams | No (replayable from Postgres) | Domain events (7–30 days), audit pipeline, DLQ. Until it arrives the Postgres outbox is the event bus (§5.12) |
| **NATS core + KV** (from clustering) | Realtime fan-out between nodes, request/reply, membership, config, cache invalidation | No (ephemeral / soft state) | Channel events, presence, typing, node keys. On one node fan-out is in process |
| **Valkey** (from clustering) | L2 shared cache | No (cache) | Rate limits, presence snapshots, hot query results (never plaintext content). Deployed but unused on one node |
| **OpenSearch** | Full-text search | No (derived, rebuildable from Postgres) | Message, file, people and channel indices (§5.8) |
| **Process memory** | Hot state | No (cache) | Channel heads, tail caches, presence, permission decisions per (principal, channel), DEK cache |
| **Client SQLite + SQLCipher** | Offline cache and outbox | No (cache) | Recently viewed data, drafts, pending commands |
| **Analytics** (later) | Postgres views + DuckDB exports | No (derived) | Pseudonymised metadata only, never content. No extra server |

**Where each runs at the design point:** `kizuna`, PostgreSQL 18, NATS and Valkey on the app node (1 vCPU / 2 GB, the hot path; the `zitadel` database is there too). ZITADEL, SpiceDB (with its own Postgres), OpenSearch, OpenObserve, OpenBao and SeaweedFS on the Dokploy server. Locally (macOS): Postgres.app 18.7 and `brew install nats-server valkey` (the installed Redis 8 also works as the dev cache); `--dev` uses the fake `TokenVerifier` and the in-memory `Authorizer` instead of ZITADEL and SpiceDB.

## 2. Principles and boundaries

1. **One schema per bounded context**: `identity`, `directory`, `access`, `conversation`, `messaging`, `readstate`, `media`, `compliance`, `audit`, `integration` and `jobs`, plus two shared schemas: `crypto` (wrapped data keys, §5.9) and `infra` (outbox, consumer cursors, inbox, command idempotency, §5.12). Schemas and Rust module boundaries are how the contexts stay apart (ADR 033).
2. **No cross-schema foreign keys.** References to another context are *logical* foreign keys: an ID column plus a comment. **Transactions may span modules** (ADR 033): a module calls another module's repository functions inside the same transaction, so invariants that cross contexts commit together (e.g. creating a channel inserts `conversation.channels`, `messaging.channel_heads` and `access.authz_outbox` rows in one transaction). Events carry side effects (search, notifications, audit), not invariants. Nightly reconciliation jobs (§10.3) check what is left. Within a schema, real foreign keys are used.
3. **One runtime role for the monolith** (ADR 033). It has DML on the context schemas it needs; per-context roles exist only for human and tool readers, with RLS. A context that moves to its own database (growth stage 4) gets its own role again.
4. **IDs are UUIDv7** (§3): time-ordered, generated natively by PostgreSQL 18 (`uuidv7()`) or in Rust (`Uuid::now_v7()`), so the server can mint IDs before insert without a round trip. No serial columns and no ID-coordination service.
5. **User-authored free text is encrypted at the application level** (columns suffixed `_ct`, with `key_id` + nonce). Structural metadata stays in plaintext so it can be indexed, routed and permission-checked.
6. **Append-heavy, update-light.** Messages are immutable except for edit/delete and the reaction summary. Every channel event gets a dense `seq`. Hot counters (`channel_heads`, `read_states`) live in narrow tables with a low fillfactor so updates stay HOT (heap-only tuple, no index rewrite).
7. **Partition only where it pays** (§7): by time for tables that expire by age (`channel_events`, `notifications`, `audit.events`), each with a DEFAULT partition and an alert; by hash of `channel_id` for `messages`. Everything else is a plain table.
8. **Every table has a data classification** (§12). It drives encryption, logging redaction, retention, export and erasure.

### 2.1 Roles

```sql
-- Owner of all schemas; used only by the migration job.
CREATE ROLE kizuna_migrator LOGIN;

-- The one runtime role (ADR 033). Static SCRAM credentials, read at boot (ADR 034);
-- dynamic credentials from OpenBao are deferred until there is more than one node.
CREATE ROLE kizuna_app LOGIN;
GRANT USAGE ON SCHEMA identity, directory, access, conversation, messaging, readstate,
                      media, compliance, integration, jobs, crypto, infra, audit TO kizuna_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA messaging TO kizuna_app;
ALTER DEFAULT PRIVILEGES FOR ROLE kizuna_migrator IN SCHEMA messaging
  GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO kizuna_app;      -- repeated per schema
GRANT SELECT, INSERT ON audit.events TO kizuna_app;                  -- append-only: no UPDATE/DELETE

-- Guard rails
ALTER ROLE kizuna_app SET statement_timeout = '2s';
ALTER ROLE kizuna_app SET idle_in_transaction_session_timeout = '5s';
-- Long jobs (exports, rebuilds) raise it per transaction: SET LOCAL statement_timeout = '5min'.

-- Reader roles for humans and tools only (granted to personal login roles), SELECT + RLS:
CREATE ROLE read_audit       NOLOGIN;   -- audit viewer
CREATE ROLE read_compliance  NOLOGIN;   -- eDiscovery and compliance readers
CREATE ROLE read_ops         NOLOGIN;   -- operator: metadata tables only, no *_ct columns
```

**Row-level security** is used as defence in depth on the reader roles, which serve human-driven queries across tenants. They `SET LOCAL app.workspace_id = …` per transaction, and policies filter on it. The runtime role has no RLS, for speed; authorization there happens in the `Authorizer` (SpiceDB, ADR 028).

---

## 3. Identifiers

### 3.1 UUIDv7 everywhere (PostgreSQL 18 native)

```
 0                   48      52          64      66                          128 bits
 ├── unix_ts_ms (48) ─┼ ver=7 ┼ rand_a(12) ┼ var=10 ┼──────── rand_b (62) ────────┤
     time-ordered prefix      PG18 uses rand_a for sub-millisecond precision
```

- **Generated where the row is born.** The database uses `DEFAULT uuidv7()`, which PG18 makes monotonic within a backend thanks to its sub-millisecond field. The server uses `uuid::Uuid::now_v7()` (the `uuid` crate's `v7` feature, monotonic within the process), so IDs exist before the insert.
- **No coordination.** Unlike Snowflake IDs, there are no node-ID leases and no clock-step handling. Any node, process or client can mint IDs safely.
- **Roughly time-ordered.** `ORDER BY id` ≈ creation order, B-tree inserts stay append-friendly (no random page splits as with UUIDv4), and ID ranges map to time ranges for retention cut-offs and the `notifications` partitions. Across processes, or after a clock step, a newer ID can sort below an older one, so IDs never define an order anyone depends on.
- **Creation time is free:** `uuid_extract_timestamp(id)` is `IMMUTABLE` (verified on 18.7), so it can back a **virtual generated column** (`messages.created_at`), which costs no storage.
- **Ordering inside a channel uses `seq`, not `id`** (ADR 031). The dense per-channel `seq bigint`, assigned by the `channel_heads` row update in the send transaction, is the only order: history pages, resync and gap detection all use `(channel_id, seq)`, which is unique. A UUID is never asked to be gap-free or ordered.
- **On the wire:** `bytes` (16) in Protobuf, the canonical lowercase string in JSON/MCP.
- **Cost:** 16 bytes vs 8 per key, about +10 % on a message row (≈ 0.44 KB). That is a fair price on the design point for removing a whole coordination mechanism.

### 3.2 SQL helpers

```sql
CREATE EXTENSION IF NOT EXISTS btree_gist;     -- for WITHOUT OVERLAPS temporal keys (§5.3)

-- Smallest UUIDv7 for a timestamp: used for partition bounds and retention cut-offs.
CREATE FUNCTION public.uuidv7_floor(ts timestamptz) RETURNS uuid
LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
  SELECT (lpad(to_hex(floor(extract(epoch FROM ts) * 1000)::bigint), 12, '0')
          || '7000' || '8000' || '000000000000')::uuid
$$;

CREATE FUNCTION public.uuid_nil() RETURNS uuid
LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$ SELECT '00000000-0000-0000-0000-000000000000'::uuid $$;
```

`uuidv7_floor('2026-12-01Z')` → `01a22ee6-b000-7000-8000-000000000000`, and `uuid_extract_timestamp` of that value returns exactly 2026-12-01 00:00 UTC (verified locally).

---

## 4. Conceptual data model

```mermaid
erDiagram
  PRINCIPAL ||--o{ EXTERNAL_IDENTITY : "signs in as (issuer, subject)"
  PRINCIPAL ||--|| PROFILE : has
  PRINCIPAL ||--o{ DEVICE : uses
  DEVICE ||--o{ SESSION : opens
  WORKSPACE ||--o{ MEMBER : has
  PRINCIPAL ||--o{ MEMBER : "is"
  WORKSPACE ||--o{ INVITE : issues
  WORKSPACE ||--o{ ROLE : defines
  MEMBER }o--o{ ROLE : "assigned (member_roles)"
  WORKSPACE ||--o{ CATEGORY : groups
  WORKSPACE ||--o{ CHANNEL : contains
  CATEGORY ||--o{ CHANNEL : orders
  WORKSPACE ||--o{ GRANT : "who can do what (roles or people)"
  CHANNEL ||--o{ CHANNEL_ACCESS : "viewers, posters, managers"
  WORKSPACE ||--o{ BAN : "bans and timeouts"
  CHANNEL ||--o{ MUTE : mutes
  CHANNEL ||--o{ CHANNEL_MEMBER : "dm participants, thread followers"
  CHANNEL ||--o{ CHANNEL : "threads (parent_id)"
  CHANNEL ||--|| CHANNEL_HEAD : "seq, last message"
  CHANNEL ||--o{ MESSAGE : contains
  CHANNEL ||--o{ CHANNEL_EVENT : "ordered log (7d)"
  MESSAGE ||--o{ MESSAGE_REVISION : "edit history"
  MESSAGE ||--o{ REACTION : has
  MESSAGE ||--o| MESSAGE_PIN : "pinned as"
  MESSAGE ||--o{ ATTACHMENT : carries
  MESSAGE ||--o| CHANNEL : "starts thread"
  PRINCIPAL ||--o{ READ_STATE : tracks
  PRINCIPAL ||--o{ NOTIFICATION : receives
  WORKSPACE ||--o{ RETENTION_POLICY : governs
  WORKSPACE ||--o{ LEGAL_HOLD : preserves
  PRINCIPAL ||--o{ DSR_REQUEST : files
  PRINCIPAL ||--o{ DATA_KEY : "owns (per workspace)"
  PRINCIPAL ||--o{ AGENT_GRANT : delegates
  WORKSPACE ||--o{ AUTHZ_OUTBOX : "relationship changes for SpiceDB"
  AUDIT_EVENT }o--|| PRINCIPAL : "actor / on behalf of"
```

### 4.1 Modelling decisions

| Decision | Rationale |
|---|---|
| **Principal** covers humans, agents, bots and the system | One identity model makes "agents can do what users do" natural, and attribution uniform |
| **Our own `principal_id` is the only key anything references** (ADR 027) | OIDC identities map to it through `external_identities (issuer, subject)`. Nothing keys on `sub`, email or the IdP's user name, so changing the IdP means new mapping rows, not foreign-key changes. SpiceDB objects use the same ids (`user:<uuid>`) |
| **Threads are channels** (`kind='thread'`, `parent_id`, `root_message_id`) | Threads get ordering, read state, permissions and fan-out for free. The thread summary (reply count, last reply) is read from the thread's own `channel_heads` row, never written onto the root message |
| **DMs are channels without a workspace** | One message path for everything. `dm_pairs` dedupes 1:1 DMs |
| **Messages addressed by `(channel_id, id)`, ordered by `(channel_id, seq)`** | `id` is the stable address on the wire; `seq` is the only order (ADR 031). Both are unique per channel |
| **`seq` per channel, separate from `id`** | Dense, gap-detectable ordering for sync. `id` is globally unique and roughly time-sortable |
| **`channel_heads` lives in `messaging`**, not `conversation` | It is the sequencer: its row update assigns `seq` in the same transaction as the message (ADR 031) |
| **Reaction summary denormalised on the message** | The list view needs counts without a join. The `reactions` table remains the truth (who reacted). Reactions are written in the message's own channel, so one transaction updates both |
| **Permissions as plain facts in Postgres (roles as groups, grants, channel access, bans, timeouts, mutes); evaluated by SpiceDB** (ADR 028; Zanzibar-native, owner decision 2026-12-05) | One row is one relationship: nothing to translate, share with one person on the fly, ends that end by themselves. Postgres is the authority (member lists, exports, audit, joins); SpiceDB is a rebuildable projection that answers checks |
| **Wrapped DEKs in Postgres** (ADR 034) | Keys and the data they protect share one backup and one recovery point |
| **Presence and typing never stored** | Ephemeral by nature. Storing them adds write load and privacy exposure for no benefit |

---

## 5. Logical and physical schema

### 5.1 Conventions

- `id uuid` UUIDv7 primary keys (`DEFAULT uuidv7()` where the database creates the row). Creation time is derivable with `uuid_extract_timestamp(id)`. Tables keep an explicit `created_at` only where it is a partition key or must differ from the ID time; `updated_at timestamptz NOT NULL DEFAULT now()` where rows change.
- Small closed sets use `text` + `CHECK`, which is easier to evolve than PG enums. Hot, large tables use `smallint` codes documented in proto.
- `*_ct bytea` is AES-256-GCM ciphertext (includes the 16-byte tag), `*_nonce bytea` is 12 bytes, and `key_id` references a data key in `crypto.data_keys` (§5.9).
- **AAD** (associated data) for every ciphertext = `table‖row-key‖column‖key_id`. A ciphertext copied into another row fails to decrypt. Message bodies (6.1), 91 bytes: the ASCII bytes `messaging.messages.body_ct`, then `channel_id ‖ message_id ‖ author_id` (16 bytes each, RFC 9562 order) ‖ `kind` (1 byte: 0 default, 2 system) ‖ `key_id` (16 bytes), so a body moved to another row, column, author or kind doesn't open.
- Logical FKs across schemas are marked `-- → schema.table`.

### 5.2 Identity and directory

```sql
CREATE SCHEMA identity;

CREATE TABLE identity.principals (
  id          uuid   PRIMARY KEY,
  kind        text NOT NULL CHECK (kind IN ('human','agent','bot','system')),
  username    text NOT NULL CHECK (username ~ '^[a-z0-9_.]{3,32}$'),  -- our own handle (below)
  username_confirmed_at timestamptz,          -- set once, when the person keeps or edits the proposal; fixed after
  status      text NOT NULL DEFAULT 'active'
                CHECK (status IN ('active','suspended','pending_erasure','erased')),
  created_at  timestamptz NOT NULL DEFAULT now(),
  updated_at  timestamptz NOT NULL DEFAULT now(),
  erased_at   timestamptz
);
-- On erasure the username becomes 'erased.<id>', which frees the name and removes PII.
CREATE UNIQUE INDEX principals_username_uq ON identity.principals (username);

-- OIDC identities → principal (ADR 027). OIDC only promises `sub` is unique per issuer.
CREATE TABLE identity.external_identities (
  issuer         text NOT NULL,                -- the `iss` claim exactly as in the ID token
  subject        text NOT NULL,                -- the `sub` claim
  principal_id   uuid NOT NULL REFERENCES identity.principals(id) ON DELETE CASCADE,
  linked_at      timestamptz NOT NULL DEFAULT now(),
  last_login_at  timestamptz NOT NULL DEFAULT now(),
  server_admin   boolean NOT NULL DEFAULT false, -- holds kizuna_admin at this IdP (4.1): from the ID token
                                               -- at sign-in, then the account re-check (3.3); read fresh by
                                               -- every create that the [directory] policy limits to admins
  PRIMARY KEY (issuer, subject),
  UNIQUE (principal_id, issuer)                -- one identity per principal per IdP
);
```

**No credential tables.** ZITADEL holds passwords, passkeys and MFA, and later upstream corporate SSO; kizuna stores no credential, password hash or MFA secret. Bots and agents authenticate with `integration.api_tokens` (§5.11), not OIDC.

**`principals.username` is our own handle**, unique per instance, and not derived from or keyed on the IdP's name (ZITADEL's `preferred_username` is the login name, e.g. an email address, and changes when the person changes it). At first login it is proposed from the local part of `preferred_username` (with a numeric suffix if taken; reserved names such as `admin`, `everyone` or `here` are never proposed or accepted) and the person confirms or edits it once, right after that first sign-in (`username_confirmed_at`); **after that it is fixed** (owner decision 2026-12-04), so @mentions, links and audit records never point at a renamed handle. Only erasure replaces it. A change in ZITADEL does not touch it. `display_name` in `profiles` is prefilled from the ID token the same way and **changes freely**.

**First login** creates the principal and the mapping in one transaction. Two devices signing in at once make one principal: the second transaction waits on the `(issuer, subject)` conflict, inserts nothing, rolls back and reads the winner's mapping.

```sql
-- Every login: PK lookup after the ID token is verified (JWKS cached in memory).
SELECT principal_id FROM identity.external_identities WHERE issuer = $1 AND subject = $2;

-- Not found → first login, one transaction:
BEGIN;
  INSERT INTO identity.principals (id, kind, username) VALUES ($new_id, 'human', $proposed_handle);
  INSERT INTO identity.profiles (principal_id, display_name) VALUES ($new_id, $name_from_token);
  INSERT INTO identity.external_identities (issuer, subject, principal_id)
  VALUES ($1, $2, $new_id)
  ON CONFLICT (issuer, subject) DO NOTHING
  RETURNING principal_id;
  -- No row returned: a concurrent first login won. ROLLBACK, then repeat the SELECT above.
  -- A unique violation on username (handle taken): retry with a numeric suffix.
COMMIT;
```

```sql
CREATE TABLE identity.profiles (
  principal_id      uuid   PRIMARY KEY REFERENCES identity.principals(id) ON DELETE CASCADE,
  display_name      text NOT NULL CHECK (char_length(display_name) BETWEEN 1 AND 64),
  avatar_asset_id   uuid  ,                    -- → media.attachments: a used avatar picture (11.5)
  pronouns          text CHECK (char_length(pronouns) <= 32),
  title             text CHECK (char_length(title) <= 64),        -- "Product designer", shown under the name
  picture_colour    smallint CHECK (picture_colour BETWEEN 0 AND 15), -- the initials' colour (a palette index) until an avatar is uploaded
  timezone          text,                      -- IANA name
  key_id            uuid  ,                    -- → crypto.data_keys (personal scope)
  bio_ct            bytea,
  bio_nonce         bytea,
  status_emoji      text,
  status_text_ct    bytea,
  status_text_nonce bytea,
  status_key_id     uuid,                      -- → crypto.data_keys (personal scope); the status text's own key (8.4)
  status_expires_at timestamptz,
  updated_at        timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT profiles_status_text_sealed CHECK ((status_text_ct IS NULL) = (status_text_nonce IS NULL)
    AND (status_text_ct IS NULL) = (status_key_id IS NULL)),
  CONSTRAINT profiles_status_emoji_check CHECK (char_length(status_emoji) <= 32)
);
-- Built 8.4 (modules/identity/src/store_status.rs, migration 0006): a custom status is set
-- in one UPDATE in the caller's transaction (where the data key was settled); reads leave
-- it out once status_expires_at <= now(), so nothing runs at expiry. The text's AAD is
-- identity.profiles.status_text_ct ‖ principal_id ‖ status_key_id.
-- Built 3.4 (modules/identity/src/store_profiles.rs): the owner changes display_name,
-- pronouns, title, timezone and picture_colour in one UPDATE … RETURNING (each field
-- asked changed, the rest kept; NULL removes). The contract checks the fields first
-- (kizuna_contract_identity::profiles::checked); these constraints hold regardless.

CREATE TABLE identity.devices (
  id            uuid   PRIMARY KEY,
  principal_id  uuid   NOT NULL REFERENCES identity.principals(id) ON DELETE CASCADE,
  name          text NOT NULL,                 -- "Polash's MacBook" (user-editable)
  platform      text NOT NULL CHECK (platform IN ('macos','windows','linux','agent','other')),
  app_version   text NOT NULL,
  created_at    timestamptz NOT NULL DEFAULT now(),
  last_seen_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX devices_by_principal ON identity.devices (principal_id);

CREATE TABLE identity.sessions (
  id             uuid   PRIMARY KEY,
  principal_id   uuid   NOT NULL REFERENCES identity.principals(id) ON DELETE CASCADE,
  device_id      uuid   NOT NULL REFERENCES identity.devices(id) ON DELETE CASCADE,
  token_hash     bytea  NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32), -- SHA-256
  created_at     timestamptz NOT NULL DEFAULT now(),
  last_seen_at   timestamptz NOT NULL DEFAULT now(),
  place          text,                         -- coarse "City, Country" from DB-IP Lite (3.7, built: set at sign-in, followed on connect); the IP is not stored here
  idle_expires_at     timestamptz NOT NULL,    -- 90 days after last use (moved on as it is used)
  absolute_expires_at timestamptz NOT NULL,    -- a year after sign-in, never extended (owner decision 2026-12-05)
  -- IdP re-check (ADR 027): the user is re-checked against ZITADEL every 10 min.
  idp_issuer        text NOT NULL,             -- → identity.external_identities (issuer, subject)
  idp_subject       text NOT NULL,
  idp_checked_at    timestamptz NOT NULL DEFAULT now(),  -- last time the account was found active
  revoked_at     timestamptz,
  revoke_reason  text CHECK (revoke_reason IN ('logout','user_revoked','admin_revoked','idp_revoked','erasure','expired','security')),
  CHECK (idle_expires_at <= absolute_expires_at)
);
CREATE INDEX sessions_active_by_principal ON identity.sessions (principal_id) WHERE revoked_at IS NULL;

-- Preferences that follow the person to every device (3.6; owner decision 2026-12-04):
-- 'appearance' = theme, density, text size, accessibility, rebound keybindings;
-- 'layout' = pane widths, collapsed sidebar, open right panel, collapsed categories and DMs,
--            personal sidebar sections (5.5).
CREATE TABLE identity.user_preferences (
  principal_id  uuid   NOT NULL REFERENCES identity.principals(id) ON DELETE CASCADE,
  kind          text   NOT NULL CHECK (kind IN ('appearance','layout')),
  value         jsonb  NOT NULL CHECK (pg_column_size(value) <= 16384),
  version       bigint NOT NULL DEFAULT 0,     -- bumped per change (0: never changed); pushed with the event
  updated_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, kind)
);
-- Built 3.6 (modules/identity/src/store_prefs.rs): a patch locks the row (made empty
-- first if missing), is applied in Rust by the contract's rules
-- (kizuna_contract_identity::preferences::apply_*) and written only if it changed.

-- ───────────────────────────────────────────────────────────────────────────
CREATE SCHEMA directory;

CREATE TABLE directory.workspaces (
  id             uuid   PRIMARY KEY,
  slug           text NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9-]{3,48}$'),
  name           text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
  kind           text NOT NULL CHECK (kind IN ('team','community')),
  owner_id       uuid   NOT NULL,              -- → identity.principals
  icon_asset_id  uuid  ,                       -- → media.attachments: a used icon picture (11.5)
  data_region    text NOT NULL,                -- residency: pins workspace to a cell
  sensitivity    text NOT NULL DEFAULT 'standard'
                   CHECK (sensitivity IN ('standard','confidential','regulated_phi')),
  settings       jsonb NOT NULL DEFAULT '{}'::jsonb, -- description, icon_colour, default_channel_id; visibility ('private' | 'public', 5.1; joining by it from 4.8), channel_list ('joined' | 'all', 5.1), default_channel_ids (5.2): starting values by kind (design/workspace-kinds.md); link_cards_off (11.3)
  member_count   integer NOT NULL DEFAULT 0 CHECK (member_count >= 0),
                                               -- active members, kept in step with directory.members in
                                               -- the same transaction (never counted on read)
  created_at     timestamptz NOT NULL DEFAULT now(),
  updated_at     timestamptz NOT NULL DEFAULT now(),
  deleted_at     timestamptz
);
CREATE INDEX workspaces_by_owner ON directory.workspaces (owner_id) WHERE deleted_at IS NULL;
                                               -- the cap on how many one person owns (100)

CREATE TABLE directory.members (
  workspace_id   uuid   NOT NULL REFERENCES directory.workspaces(id),
  principal_id   uuid   NOT NULL,              -- → identity.principals
  nickname       text CHECK (char_length(nickname) <= 64),
  status         text NOT NULL DEFAULT 'active' CHECK (status IN ('active','left','kicked')),
                                               -- a ban sets 'kicked'; "is banned" is only access.bans
  invited_by     uuid  ,
  rail_position  integer,                      -- the user's own ordering in the workspace rail
  joined_at      timestamptz NOT NULL DEFAULT now(),
  updated_at     timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (workspace_id, principal_id)
);
CREATE INDEX members_active_by_principal ON directory.members (principal_id) WHERE status = 'active';
CREATE INDEX members_active_by_ws ON directory.members (workspace_id, joined_at) WHERE status = 'active';

CREATE TABLE directory.invites (
  code          text PRIMARY KEY CHECK (code ~ '^[0-9A-HJKMNP-TV-Z]{12}$'),  -- Crockford base32, 60 random bits; shown XXXX-XXXX-XXXX
  workspace_id  uuid   NOT NULL REFERENCES directory.workspaces(id),
  channel_id    uuid  ,                        -- optional landing channel
  created_by    uuid   NOT NULL,
  max_uses      integer CHECK (max_uses > 0),  -- NULL: no limit
  uses          integer NOT NULL DEFAULT 0 CHECK (uses >= 0),
  expires_at    timestamptz,                   -- NULL: never
  revoked_at    timestamptz,
  invitee_id    uuid,                         -- invite by username (4.7): a personal invite only this principal can accept
  created_at    timestamptz NOT NULL DEFAULT now(),
  CHECK (max_uses IS NULL OR uses <= max_uses),
  CHECK (invitee_id IS NULL OR max_uses = 1)
);
CREATE INDEX invites_by_ws ON directory.invites (workspace_id, created_at DESC) WHERE revoked_at IS NULL;
CREATE INDEX invites_by_invitee ON directory.invites (invitee_id) WHERE invitee_id IS NOT NULL AND revoked_at IS NULL;
```

**Creating a workspace** (4.1) is one transaction across three modules, orchestrated by the app (modules never call each other): `conversation.channels` gets #general, `directory.workspaces` the workspace (slug from the name, `-2`… on a clash; `settings.default_channel_id` → #general; `member_count` 1) and `directory.members` the owner, `access` the default roles (Member, the base role every member holds; Moderator; Admin) with their grants and #general's access list (Member: can post), and `access.authz_outbox` every relationship that implies (owner, member, channel in workspace, the roles'). The outbox entry of the `directory.workspace_created` event commits with it; the relay then writes SpiceDB. Who may create one is the server's `[directory] workspace_creation` (everyone, the default, or admins only, checked against `external_identities.server_admin`) inside the request; one person owns at most 100.

**`identity.user_preferences` is JSONB on purpose.** The keys are defined by the client (protobuf messages `Preferences` and `LayoutState` validate them), the rows are read and written whole by their one owner, and the server never queries inside them. A patch merges field by field (under the row's lock, by the contract's rules: built 3.6), so two devices changing different settings don't overwrite each other.

**Who may create workspaces** is a server setting, not a table: `[directory] workspace_creation = "everyone"` (the default: whoever signs up may start a workspace and owns it; owner decision 2026-12-05) or `"admins"` in the server config; server admins hold the `kizuna_admin` role in ZITADEL.

**Sessions are kizuna's own** (ADR 027). After the OIDC login kizuna issues an opaque session token (`kzs_` + 32 random bytes, base64url) and stores only `SHA-256(token)`; sockets stay open for hours and a revocation in kizuna takes effect in under a second. A session lasts **90 days after its last use and a year at most** (owner decision 2026-12-05): using it moves `idle_expires_at` on (at most once an hour, so the row isn't rewritten on every connect), never past `absolute_expires_at`. A suspended or erased account ends every session at its next use. A user deactivated in ZITADEL does not notify us, so:

- **The 10-minute re-check (slice 3.3)** reads each account's state through ZITADEL's user API as kizuna's read-only service user `kizuna-server` (its key in OpenBao at `kizuna/<env>/app/identity`; OAuth JWT profile, RFC 7523). Every minute, accounts whose sessions were last checked 9 or more minutes ago are asked about in batches of 100 (one `ListUsers` per batch; one `GetUserByID` for any the list leaves out). An account deactivated, locked or deleted, or one ZITADEL says doesn't exist, loses every session (`idp_revoked`) and its connections are told `SignedOut(ACCOUNT_DISABLED)` at once; the rest get `idp_checked_at = now()`. The check covers every active session in the table, connected or not, so a reconnect needs no check of its own. `idp_checked_at` has no index, so the update stays HOT.
- No refresh token is kept: the desktop app keeps no identity-server tokens after the sign-in, so the three `idp_refresh_*` columns planned for one were dropped (migration `0002_sessions.sql`).
- If ZITADEL is unreachable, or its answer isn't clear (an error, a permission problem), nobody is signed out and the accounts are asked about again a minute later, so the IdP-side revocation delay grows by the length of the outage. *(Open: whether to cap that, e.g. revoke after N hours without a successful check.)*
- Revoking a session (`identity.revoke_session`: one, or every other one) or signing out sets `revoked_at` and `revoke_reason` (`user_revoked`, `logout`); the gateway sends each of its connections `Control.SignedOut` and closes it in well under a second, and the person's other connections get `identity.session_revoked`. A token whose session was ended by the re-check is answered `ACCOUNT_DISABLED` on its next connect, the rest `REVOKED`.
- Accounts are created at ZITADEL (open sign-up, ADR 027); no row is written here until the person's first sign-in. `invite.accept` needs a signed-in person.

### 5.3 Access and the permission model

**Zanzibar-native (owner decision 2026-12-05, slice 2.9).** Every fact is one plain sentence that one row keeps and one SpiceDB relationship carries: "Moderators can ban", "Lina can post in #releases until Friday", "Omar is timed out until 18:00". **Roles are groups of people.** Each **capability** is a list of roles or people; each **channel** lists who can see it, post in it and manage it. Anything can be shared with one person on the fly, for good or until a time (SpiceDB's expiring relationships end it, with no cleanup job), the way documents are shared. There are **no per-permission allow/deny layers**: taking things away is a **ban**, a **timeout** (workspace) or a **mute** (channel), each with an end where that makes sense. One checkbox in the UI is one row is one relationship, so the outbox, the reconcile and the rebuild are a straight mapping.

```sql
CREATE SCHEMA access;

-- Groups of people. Every workspace has one base role ("Member"), held by every member.
CREATE TABLE access.roles (
  id            uuid   PRIMARY KEY,
  workspace_id  uuid   NOT NULL,               -- → directory.workspaces
  name          text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 64),
  color         integer CHECK (color BETWEEN 0 AND 16777215),
  position      integer NOT NULL,              -- higher = more senior; the base role = 0
  is_base       boolean NOT NULL DEFAULT false,
  hoist         boolean NOT NULL DEFAULT false,-- show separately in member list
  mentionable   boolean NOT NULL DEFAULT false,
  created_at    timestamptz NOT NULL DEFAULT now(),
  updated_at    timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX roles_one_base ON access.roles (workspace_id) WHERE is_base;
CREATE INDEX roles_by_ws ON access.roles (workspace_id, position DESC);

CREATE TABLE access.member_roles (
  workspace_id  uuid   NOT NULL,
  principal_id  uuid   NOT NULL,
  role_id       uuid   NOT NULL REFERENCES access.roles(id) ON DELETE CASCADE,
  until         timestamptz,                   -- NULL: for good ("Moderator until Sunday")
  granted_by    uuid,
  granted_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (workspace_id, principal_id, role_id)
);
CREATE INDEX member_roles_by_role ON access.member_roles (role_id);

-- Who can do what in a workspace: one row per checkbox of Settings → Roles, or a person
-- granted a capability directly.
CREATE TABLE access.workspace_grants (
  workspace_id  uuid   NOT NULL,
  capability    text   NOT NULL,               -- a Capability name (contracts/authz), e.g. 'ban_members'
  subject_kind  smallint NOT NULL CHECK (subject_kind IN (0, 1)),  -- 0 = role, 1 = person
  subject_id    uuid   NOT NULL,
  until         timestamptz,
  granted_by    uuid,
  granted_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (workspace_id, capability, subject_kind, subject_id)
);
-- "Everything role R or person P may do" (the member page, cleanup when a role is deleted).
CREATE INDEX workspace_grants_by_subject ON access.workspace_grants (workspace_id, subject_kind, subject_id);

-- A channel's access: who can see it, post in it, manage it.
CREATE TABLE access.channel_access (
  channel_id    uuid   NOT NULL,               -- → conversation.channels
  workspace_id  uuid   NOT NULL,
  rule          text   NOT NULL CHECK (rule IN ('viewer', 'poster', 'manager')),
  subject_kind  smallint NOT NULL CHECK (subject_kind IN (0, 1)),
  subject_id    uuid   NOT NULL,
  until         timestamptz,
  granted_by    uuid,
  granted_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, rule, subject_kind, subject_id)
);
CREATE INDEX channel_access_by_subject ON access.channel_access (workspace_id, subject_kind, subject_id);

-- PG18 temporal keys: full moderation history, and overlapping sanctions are impossible by construction.
CREATE TABLE access.bans (
  workspace_id  uuid   NOT NULL,
  principal_id  uuid   NOT NULL,
  during        tstzrange NOT NULL,             -- [banned_at, lifted_at) ; upper = NULL while in force. No duration:
                                                -- bans are permanent until lifted; a timeout is the temporary sanction
  reason        text CHECK (char_length(reason) <= 512),
  banned_by     uuid   NOT NULL,
  lifted_by     uuid,
  PRIMARY KEY (workspace_id, principal_id, during WITHOUT OVERLAPS)
);

CREATE TABLE access.timeouts (                  -- the whole workspace: look and read only
  workspace_id  uuid   NOT NULL,
  principal_id  uuid   NOT NULL,
  during        tstzrange NOT NULL,             -- [start, until)
  reason        text CHECK (char_length(reason) <= 512),
  set_by        uuid   NOT NULL,
  PRIMARY KEY (workspace_id, principal_id, during WITHOUT OVERLAPS)
);

CREATE TABLE access.channel_mutes (             -- one channel: look and read, no posting or reacting
  channel_id    uuid   NOT NULL,
  workspace_id  uuid   NOT NULL,
  principal_id  uuid   NOT NULL,
  during        tstzrange NOT NULL,             -- [start, until)
  reason        text CHECK (char_length(reason) <= 512),
  set_by        uuid   NOT NULL,
  PRIMARY KEY (channel_id, principal_id, during WITHOUT OVERLAPS)
);
-- "Is X banned / timed out / muted now?"  →  WHERE … AND during @> now()
-- Lifting early                           →  UPDATE … SET during = tstzrange(lower(during), now())

-- ── SpiceDB sync (ADR 028): written in the same transaction as the change above ──

-- Orders relationship changes per aggregate. Every transaction that changes relationships
-- first bumps its aggregate's row; the row lock is held until commit, so last_seq order is
-- commit order, and an aborted transaction leaves no gap (the next one reuses the number).
CREATE TABLE access.authz_heads (
  aggregate_id  uuid   PRIMARY KEY,          -- workspace id; channel id for DMs and group DMs
  last_seq      bigint NOT NULL DEFAULT 0,   -- last change committed
  applied_seq   bigint NOT NULL DEFAULT 0,   -- last change applied to SpiceDB by the relay
  zedtoken      text,                        -- SpiceDB's revision after applied_seq (at_least_as_fresh reads)
  updated_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX authz_heads_pending ON access.authz_heads (aggregate_id) WHERE applied_seq < last_seq;

CREATE TABLE access.authz_outbox (
  id               uuid   PRIMARY KEY DEFAULT uuidv7(),
  aggregate_id     uuid   NOT NULL,          -- → access.authz_heads
  aggregate_seq    bigint NOT NULL,          -- = authz_heads.last_seq of the writing transaction
  resource_type    text   NOT NULL,          -- 'workspace', 'role', 'channel' (schema.zed definitions)
  resource_id      uuid   NOT NULL,
  relation         text   NOT NULL,          -- e.g. 'member', 'ban_members_grant', 'poster', 'muted'
  subject_type     text   NOT NULL,          -- 'user', 'role', 'workspace', 'channel'
  subject_id       uuid   NOT NULL,
  subject_relation text,                     -- 'member' for role:<id>#member and workspace:<id>#member
  op               text   NOT NULL CHECK (op IN ('touch','delete')),
  expires_at       timestamptz,              -- shares, temporary roles, timeouts, mutes
  created_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX authz_outbox_order ON access.authz_outbox (aggregate_id, aggregate_seq);

-- One row: where the Watch stream resumes, and the reconcile / rebuild bookkeeping.
CREATE TABLE access.authz_sync_state (
  singleton            boolean PRIMARY KEY DEFAULT true CHECK (singleton),
  watch_revision       text,                 -- ZedToken of the last Watch event processed
  last_reconcile_at    timestamptz,
  last_reconcile_fixed integer,              -- relationships repaired by the last reconcile
  rebuild_started_at   timestamptz,
  rebuild_finished_at  timestamptz,
  updated_at           timestamptz NOT NULL DEFAULT now()
);

-- 5.1: one-off backfills per workspace. A slice that introduces a capability
-- fills it in for older workspaces from their kind (`kizuna migrate`, after
-- the module migrations, through the authz outbox); the row makes it run once,
-- so a grant an owner later removes is never put back. Written only by migrate.
CREATE TABLE access.backfills (
  name          text NOT NULL,                 -- e.g. '5.1-create-channels'
  workspace_id  uuid NOT NULL,
  done_at       timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (name, workspace_id)
);
```

**The rules** (`contracts/authz/schema.zed`, written by hand; the same rules in plain Rust in `contracts/authz/src/model.rs`, and CI checks that SpiceDB answers every check the way they do on generated workspaces):

- **The owner can do everything.** Anyone else can use a capability if they're granted it (directly or through a role they hold), are an active member (not banned), and aren't timed out.
- **Capabilities** (Settings → Roles, "who can do what"): `manage_workspace`, `manage_roles`, `create_channels` (5.1), `manage_channels`, `manage_messages`, `pin_messages`, `mention_everyone`, `kick_members`, `ban_members`, `timeout_members`, `manage_invites`, `view_audit_log`, `manage_integrations`, `manage_compliance`.
- **A channel** lists **viewers**, **posters** and **managers** (roles or people). Managers and holders of `manage_channels` manage it (its settings and these lists) and so can see and post. Viewers see it and read its history. Posters who can see it post (and reply in threads, start threads, attach files). Everyone who sees it can react. A public channel lists the base role as viewer; posting restricted to some ("announcements") lists them as posters.
- **In a channel:** `view`, `post`, `react`, `pin` (manage-messages holders, or posters with `pin_messages`), `manage_messages` (managers, or viewers with the capability), `mention_everyone` (managers, or posters with the capability), `mute` (managers, or viewers with `timeout_members`), `manage`.
- **Bans** take everything in the workspace. **Timeouts** (workspace) and **mutes** (channel) leave seeing and reading; both end on their own.
- **Threads** have their parent's permissions; **DMs and group DMs** have only their participants, who can do everything a poster can there.
- **Defaults** (written when a workspace is created, slice 4.1): the creator is owner; roles "Admin" (every capability), "Moderator" (`manage_messages`, `pin_messages`, `kick_members`, `ban_members`, `timeout_members`, `view_audit_log`) and the base role "Member" (`manage_invites`). From 5.1 the grants follow the kind ([workspace kinds](design/workspace-kinds.md)): a team's Member also has `create_channels`, `pin_messages` and `mention_everyone`; in a community only Admin creates channels. New public channels list the base role as viewer and poster, and their creator as manager; a new private channel lists its creator as viewer, poster and manager. A new announcement channel (G152) lists the same viewers and manager, but as posters only the roles that hold `manage_messages` (a public one) and its creator.
- **Who can act on whom stays in application code:** a member can only create, edit or assign roles below their own highest role, and kick, ban, time out or mute only members whose highest role is below theirs (checked against `access.roles.position` in Postgres). It's an order, not a relationship.
- **Built 10.1** (docs/02 §9.35; `modules/access/src/store_roles.rs`): a new role is inserted at position 1 with every other non-base role moved up one, the workspace's roles locked `FOR UPDATE`; a reorder sets positions n…1 in one `UPDATE … FROM UNNEST`; `access.set_member_roles` replaces a member's rows (deletes and upserts, with their outbox changes) in one transaction. Role member counts are a grouped count of live `member_roles` rows on the primary key's workspace prefix (not stored: holds with an `until` end without a write); every grant in force is one read on the primary key.
- **Built 10.2** (docs/02 §9.36; `modules/access/src/store_access.rs`): one level per person or role on a channel. Setting one upserts the rules it wants (with `until`) and deletes the others, in the caller's transaction with their outbox changes; a public channel is one whose base role is a viewer, so removing that entry makes it private. The editor's read is one query on `channel_access`'s primary key (roles first by position, then people); mutes in force are `channel_mutes` by channel with `during @> now()`. A property test compares SpiceDB's decisions with the spec (`kizuna_contract_authz::model`) read from these tables.
- **Built 10.3** (docs/02 §9.37): effective permissions are never stored; they are the decision cache's answers, with why from `timeouts` and `channel_mutes` in force for the person (`during @> now()`, on `timeouts`' primary key and `channel_mutes_by_ws`). A hint that someone's permissions changed waits until the relay has applied the workspace's outbox up to the change (the head's `applied_seq`, tracked in memory).
- **Built 4.8** (docs/02 §9.41; migration directory `0003_discover.sql`, `modules/directory/src/discover.rs`): `directory.workspaces` gains `discover_hidden_at` and `discover_hidden_by` (a server admin's hide; NULL: not hidden) and the partial index `workspaces_discover (member_count DESC, id) WHERE kind = 'community' AND deleted_at IS NULL AND discover_hidden_at IS NULL`, which Discover reads most members first. Visibility, description and icon colour stay in `settings`. **Follow-up (2026-12-08, migration directory `0005_categories.sql`):** a community's `category` (one of a fixed list, stored lower case: `gaming` … `art_and_design` … `other`) and `language` (a BCP 47 tag in its canonical case) are `settings` keys too, set by its owner; Discover's filters on them read the partial indexes `workspaces_discover_category ((settings ->> 'category'), member_count DESC, id)` and `workspaces_discover_language ((settings ->> 'language'), member_count DESC, id)`, both over the same rows as `workspaces_discover`. A join from Discover makes the member row as an invite does (`admit`, no inviter) after checking the listing rules again in the same transaction; `member.joined` goes to `audit.events` in that transaction.
- **Built 10.6** (docs/02 §9.40; migration access `0004_rules_screening.sql`, `modules/access/src/store_screening.rs`): `access.rules_screening` (one row per workspace that changed its setting; none means the kind's default: a community screens, a team doesn't; `rules_channel_id` NULL means the channel named `rules`) and `access.rules_agreements` (PK `(workspace_id, principal_id)`: `asked_at`, `agreed_at` NULL while waiting). A row is written in the join's transaction when the workspace screens, and deleted with the person's roles and access when they leave; while `agreed_at` is NULL it is the `workspace#awaiting_rules@user` relationship (post and react subtract it). Turning screening off deletes the waiting rows in the same transaction. The partial index `rules_agreements_waiting (principal_id) WHERE agreed_at IS NULL` answers "where is this person still waiting" for opening DMs.
- **Built 10.5** (docs/02 §9.39; no migration): a workspace's admin actions are rows of `audit.events` with `workspace_id`, the actor, `target_kind`/`target_id`, and `details` `{label, changes: [[field, before, after]…], reason}` (never message content; the automod word list by its length), written by `Audit::record` in the change's own transaction. The viewer reads `audit_by_ws (workspace_id, occurred_at DESC)` newest first, keyset by (occurred_at, id) with the cursor row found by its id within its millisecond; each row's predecessor in its chain is one probe on `audit_chain (stream, chain_seq)` to check `prev_hash` and the row's hash as it is read.
- **Built 10.4** (docs/02 §9.38; migration access `0003_moderation.sql`, `modules/access/src/store_moderation.rs`): a ban inserts its `bans` row only when none is in force (`upper_inf(during)`) and, in the same transaction, forgets the person's roles, grants and channel access with the directory's departure and the deleted messages; lifting closes `during` and keeps the row. A timeout closes the one in force and inserts the new one. New tables: `access.automod_rules` (one row per workspace that changed its rules; none means the kind's defaults; `new_member_minutes` 1 to 10,080, at most 200 words) and `access.held_messages` (the word filter's holds, the body sealed with the author's data key under AAD `held` ‖ id ‖ channel ‖ author ‖ key; `status` pending, approved or rejected; a rejection empties `body_ct`; the review queue reads the partial index `held_messages_pending (workspace_id, id) WHERE status = 'pending'`). Slow mode uses `conversation.channels.slowmode_seconds` (there since 5.1) and one read on `messaging.messages_by_author (author_id, id)` bounded below by the UUIDv7 of the window's start.

**How permission changes reach SpiceDB.** Postgres is the authority for roles, member roles, grants, channel access, bans, timeouts and mutes (and directory's members and owners, conversation's channels, threads and DM participants, through the same outbox); SpiceDB is a projection that can be rebuilt (ADR 028).

1. A transaction that changes any of them runs `UPDATE access.authz_heads SET last_seq = last_seq + 1 WHERE aggregate_id = $ws RETURNING last_seq` (insert on first use) and writes one `authz_outbox` row per relationship change with that `aggregate_seq`. Permission changes are rare, so serialising them per workspace costs nothing noticeable.
2. **Revocations apply locally at commit.** Removing access, a role or a grant, a ban, a timeout or a mute also invalidates the node's decision cache straight from the commit, before SpiceDB has them. Grants may lag by the relay delay.
3. **One relay** (woken in process after commit, polling every 1 s as a fallback) takes aggregates from `authz_heads_pending`, reads their rows in `aggregate_seq` order, and sends each `aggregate_seq` as one `WriteRelationships` call (so one Postgres transaction is one atomic SpiceDB write; a relationship touched twice in one transaction is sent once, its last operation) with `TOUCH` / `DELETE`, which are idempotent, so a retry after a crash is safe. Then, in one Postgres transaction, it sets `applied_seq` and `zedtoken` and deletes the applied outbox rows.
4. Checks after a change pass that ZedToken as `at_least_as_fresh`, so a user sees their own grant at once.
5. The decision cache per (principal, channel) is invalidated by SpiceDB's Watch stream. Its resume point is `authz_sync_state.watch_revision`; if that revision is older than SpiceDB's garbage-collection window, Watch cannot resume, so the node drops its whole decision cache and starts watching from now.
6. Ends (`until`, timeouts, mutes) are SpiceDB's expiring relationships (`use expiration`; `expires_at` here). Rows whose end has passed are left for history and ignored by the reconcile; nothing has to be deleted for access to end.
7. The reconcile and `rebuild_spicedb` jobs (§10.3) repair drift and rebuild SpiceDB from these tables. SpiceDB's own Postgres is therefore not backed up.

**Cleanup rules, in the same transaction as the change:**
- Deleting a role deletes its `member_roles` rows (`ON DELETE CASCADE`), its grants and its channel access entries (`subject_kind = 0`), with matching `authz_outbox` deletes.
- A member who leaves, is kicked or is banned loses their `member_roles` rows and their direct grants and channel access entries (`subject_kind = 1`) in the same way.
- A ban inserts into `access.bans` and sets `directory.members.status = 'kicked'`; whether someone is banned is read only from `access.bans`.

**No SpiceDB call per message** (ADR 028): the gateway checks when a session subscribes to a channel and caches the decision per (principal, channel); sends, typing, presence and history use that cache. If SpiceDB is unreachable, cached decisions keep serving for a bounded time and anything uncached is denied.

### 5.4 Conversation

```sql
CREATE SCHEMA conversation;

CREATE TABLE conversation.categories (
  id            uuid   PRIMARY KEY,
  workspace_id  uuid   NOT NULL,
  name          text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 50),
  position      integer NOT NULL DEFAULT 0,
  created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX categories_by_ws ON conversation.categories (workspace_id, position);
CREATE UNIQUE INDEX categories_unique_name ON conversation.categories (workspace_id, lower(name));

CREATE TABLE conversation.channels (
  id                  uuid   PRIMARY KEY,
  workspace_id        uuid  ,                  -- NULL for dm/group_dm (and their threads)
  kind                text NOT NULL CHECK (kind IN
                        ('text','announcement','forum','voice','dm','group_dm','thread')),
  category_id         uuid   REFERENCES conversation.categories(id) ON DELETE SET NULL,
  parent_id           uuid   REFERENCES conversation.channels(id),
  root_message_id     uuid  ,                  -- thread starter (→ messaging.messages)
  name                text CHECK (char_length(name) <= 100),
  topic               text CHECK (char_length(topic) <= 1024),
  position            integer NOT NULL DEFAULT 0,
  slowmode_seconds    integer NOT NULL DEFAULT 0 CHECK (slowmode_seconds BETWEEN 0 AND 21600),
  retention_policy_id uuid  ,                  -- → compliance.retention_policies
  created_by          uuid   NOT NULL,
  created_at          timestamptz NOT NULL DEFAULT now(),
  updated_at          timestamptz NOT NULL DEFAULT now(),
  archived_at         timestamptz,
  archived_by         uuid,                    -- → identity.principals (5.3; the audit log, 10.5)
  pinned_at           timestamptz,             -- a forum post pinned (9.5); pinned posts list first
  created_ms          bigint,                  -- a forum post's sort keys (follow-up to 9.5; NULL/0 elsewhere):
  activity_ms         bigint,                  --   made, last message (its UUIDv7 time),
  reply_count         integer NOT NULL DEFAULT 0, -- live messages but the first,
  vote_count          integer NOT NULL DEFAULT 0, -- 👍 on the first message
  CHECK (kind NOT IN ('dm','group_dm') OR workspace_id IS NULL),
  CHECK (kind IN ('dm','group_dm','thread') OR workspace_id IS NOT NULL),
  CHECK ((kind = 'thread') = (parent_id IS NOT NULL))
);
CREATE INDEX channels_sidebar ON conversation.channels (workspace_id, category_id, position)
  WHERE archived_at IS NULL AND kind <> 'thread';
CREATE INDEX channels_threads ON conversation.channels (parent_id, id DESC) WHERE kind = 'thread';
CREATE UNIQUE INDEX channels_one_thread_per_root ON conversation.channels (parent_id, root_message_id)
  WHERE kind = 'thread' AND root_message_id IS NOT NULL;
CREATE UNIQUE INDEX channels_unique_name ON conversation.channels (workspace_id, name)  -- "#plan-2027 already exists" (5.1)
  WHERE archived_at IS NULL AND kind <> 'thread' AND workspace_id IS NOT NULL;

CREATE TABLE conversation.channel_members (        -- DM and group DM participants, followed threads; a team member's joined public channels (5.2)
  channel_id    uuid   NOT NULL REFERENCES conversation.channels(id) ON DELETE CASCADE,
  principal_id  uuid   NOT NULL,
  following     boolean NOT NULL DEFAULT true,
  joined_at     timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, principal_id)
);
CREATE INDEX channel_members_by_principal ON conversation.channel_members (principal_id);

CREATE TABLE conversation.hidden_channels (        -- a community member's hidden channels (5.2): personal, not access
  principal_id  uuid   NOT NULL,
  channel_id    uuid   NOT NULL REFERENCES conversation.channels(id) ON DELETE CASCADE,
  hidden_at     timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, channel_id)
);
-- One row: when joined channels began to be kept (5.2). Teams made before it are
-- backfilled once by `kizuna migrate` (their members join their public channels).
CREATE TABLE conversation.joining_began (one boolean PRIMARY KEY DEFAULT true CHECK (one), at timestamptz NOT NULL DEFAULT now());

CREATE TABLE conversation.dm_pairs (               -- dedupe 1:1 DMs
  low_id      uuid   NOT NULL,
  high_id     uuid   NOT NULL,
  channel_id  uuid   NOT NULL UNIQUE REFERENCES conversation.channels(id),
  PRIMARY KEY (low_id, high_id),
  CHECK (low_id < high_id)
);
-- Built 9.2 (modules/conversation/src/group_dms.rs): a group DM is a channel of kind
-- group_dm (name: the group's name, NULL for none) with its people in channel_members.
-- No table dedupes groups: opening one takes a transaction-scoped advisory lock on the
-- sorted set of people, then looks among the opener's group DMs for one with exactly
-- that set (channel_members_by_principal), so two opening it at once get the same one.
-- Adding locks the channel row to count (at most 10); the last to leave archives it.

CREATE TABLE conversation.forum_tags (
  id          uuid   PRIMARY KEY,
  channel_id  uuid   NOT NULL REFERENCES conversation.channels(id) ON DELETE CASCADE,
  name        text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 32),
  emoji       text CHECK (char_length(emoji) <= 32),
  position    integer NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX forum_tags_name ON conversation.forum_tags (channel_id, lower(name));
CREATE TABLE conversation.thread_tags (
  thread_id   uuid   NOT NULL REFERENCES conversation.channels(id) ON DELETE CASCADE,
  tag_id      uuid   NOT NULL REFERENCES conversation.forum_tags(id) ON DELETE CASCADE,
  PRIMARY KEY (thread_id, tag_id)
);
CREATE INDEX thread_tags_by_tag ON conversation.thread_tags (tag_id, thread_id);
-- Built 9.5 (conversation migration 0006, docs/02 §9.34): a forum's posts are its threads,
-- titled in channels.name, with no root_message_id (the first message is the thread's own
-- first); at most 20 tags per forum and 5 per post (application limits); a tag removed
-- comes off its posts by the cascade. Votes are the 👍 count in the first message's
-- reaction_summary; no vote table.
CREATE INDEX posts_by_activity ON conversation.channels (parent_id, (pinned_at IS NOT NULL), activity_ms, id)
  WHERE kind = 'thread' AND root_message_id IS NULL AND archived_at IS NULL;
-- and posts_by_created (created_ms), posts_by_replies (reply_count), posts_by_votes (vote_count) alike.
-- Built as a follow-up to 9.5 (conversation migration 0007): the grid reads a page from its sort's
-- index (pinned, key, id; scanned backwards), never the whole forum. The keys are kept in the
-- transactions that change them, each a no-op for other channels: every message written (activity,
-- replies: the head's message_count − 1), a message deleted (replies; the first message's votes
-- go to 0) and a 👍 on the first message (votes: its count after). The migration backfills older
-- posts from messaging's heads and first messages when those tables exist.
```

**Who can see a channel is not stored here** (slice 2.9, Zanzibar-native): it is the channel's access list (`access.channel_access`, §5.3). A channel is **public** when the base role "Member" is a viewer and **private** otherwise; the `is_private` the client gets is derived from that by the server, never stored, so there is one answer to "who can see this". Adding someone to a private channel adds them as a viewer and poster; "leave" removes your own entries (access through a role stays: hide the channel instead). `channel_members` keeps only what SpiceDB doesn't: DM and group DM participants (the source of the `participant` relationships), thread followers, and (5.2) the public channels a member of a workspace whose `channel_list` is `joined` (a team) has in their sidebar. That last is a sidebar subscription, not access: leaving a public channel doesn't change who may see it. Built 5.2 part 1: a team's sidebar (`channel_list` joined) lists the channels the person joined, the default channel (#general: everyone is in it and stays; since the 12.2 follow-up of 2026-12-08 everyone has its row too, written on joining, for every member when an admin picks a new default, and by a `kizuna migrate` backfill for older teams) and the private channels they can see; a new team's creator joins its template channels, a channel's creator joins it, and newcomers join `settings.default_channel_ids` (a new team's is #random) in the invite's transaction. A community's sidebar lists every channel the person can see, `hidden_channels` flagged. Unread counts follow the sidebar. Leaving a workspace deletes the person's rows for its channels in the leave's transaction. Built 5.2 part 2: private channels with `member_ids` at creation and the minimal people-only list (`access.set_channel_access` / `remove_channel_access`, docs/02 §9.25); a new community's private #moderators.

**Templates by kind** (5.1; [workspace kinds](design/workspace-kinds.md)): creating a workspace makes a team's #general and #random with no categories, or a community's categories **Information** (#rules: everyone sees, Admins post; #announcements: everyone sees, Moderators and Admins post) and **Text channels** (#general). `create_channels` is a capability separate from `manage_channels`: a team's base role has it, a community's Admin; a channel's creator is its `manager`.

### 5.5 Messaging (the hot path)

```sql
CREATE SCHEMA messaging;

-- The sequencer (ADR 031). One narrow row per channel (threads included). Any node may
-- update it; the row lock orders concurrent sends. No owner, lease or fencing columns.
CREATE TABLE messaging.channel_heads (
  channel_id             uuid   PRIMARY KEY,   -- → conversation.channels
  workspace_id           uuid  ,
  last_seq               bigint NOT NULL DEFAULT 0,  -- every channel event: messages, edits, deletes, reactions, pins
  last_message_seq       bigint NOT NULL DEFAULT 0,  -- new messages only: what unread compares against (ADR 036)
  last_message_id        uuid  ,
  message_count          integer NOT NULL DEFAULT 0, -- live messages; for a thread this is the reply count
  last_broad_mention_seq bigint NOT NULL DEFAULT 0,  -- seq of the last @everyone / @role message (§5.6)
  recent_author_ids      uuid[] NOT NULL DEFAULT '{}', -- 9.3: last 3 distinct posters, newest first (a thread summary's avatars)
  updated_at             timestamptz NOT NULL DEFAULT now()
) WITH (fillfactor = 70);
-- Only the primary key is indexed, so every update is HOT.

CREATE TABLE messaging.messages (
  channel_id            uuid     NOT NULL,
  id                    uuid     NOT NULL,     -- UUIDv7, minted by the node handling the send; an address, not an order
  seq                   bigint   NOT NULL,     -- channel seq of the creating event: the order
  author_id             uuid     NOT NULL,     -- → identity.principals
  on_behalf_of          uuid  ,                -- agent messages: the delegating human
  kind                  smallint NOT NULL DEFAULT 0,  -- 0 default · 1 reply · 2 system (3 thread_starter: unused, 9.3 keeps the root's kind)
  flags                 integer  NOT NULL DEFAULT 0,  -- bit0 edited · bit1 pinned · bit2 has_thread
                                                      -- bit3 suppress_embeds · bit4 also_sent_from_thread
                                                      -- bit5 has link cards (11.3: a messaging.link_cards row)
  reply_to_id           uuid  ,                -- kind 1 (7.2): a message of the SAME channel, checked in the send's statement
                                               -- (no FK across hash partitions); rows are never removed (a delete tombstones),
                                               -- so a quote always resolves, to a tombstone after 7.1
  thread_id             uuid  ,                -- → conversation.channels (kind=thread); set once, at thread creation (with bit2);
                                               -- 9.3: on a copy also sent to the channel (bit4), the thread it came from
  key_id                uuid     NOT NULL,     -- → crypto.data_keys: DEK (workspace, author)
  body_ct               bytea    NOT NULL,     -- empty after delete (tombstone)
  body_nonce            bytea    NOT NULL CHECK (octet_length(body_nonce) = 12),
  body_format           smallint NOT NULL DEFAULT 1,  -- 1 = contract protobuf: Body (kind 0) or SystemEvent (kind 2); the AST arrives in Body (6.4)
  mention_user_ids      uuid[]   NOT NULL DEFAULT '{}',
  mention_role_ids      uuid[]   NOT NULL DEFAULT '{}',
  mention_everyone      boolean  NOT NULL DEFAULT false,  -- @channel / @everyone (counted on read)
  mention_here          boolean  NOT NULL DEFAULT false,  -- @here (7.4): online at delivery, not counted on read
  attachment_ids        uuid[]   NOT NULL DEFAULT '{}',
  reaction_summary      jsonb    NOT NULL DEFAULT '{}'::jsonb,  -- {"👍":[3, first_ms],…}: count and when the first came (7.3)
  edited_at             timestamptz,
  deleted_at            timestamptz,
  created_at            timestamptz GENERATED ALWAYS AS (uuid_extract_timestamp(id)) VIRTUAL,  -- PG18: zero storage
  PRIMARY KEY (channel_id, seq),
  UNIQUE (channel_id, id)
) PARTITION BY HASH (channel_id);
-- 16 partitions, created once by the migration (never by the maintenance job), e.g.
-- CREATE TABLE messaging.messages_p00 PARTITION OF messaging.messages
--   FOR VALUES WITH (MODULUS 16, REMAINDER 0) WITH (fillfactor = 90);
CREATE INDEX messages_by_author ON messaging.messages (author_id, id);   -- DSR export / erasure / "from:"
CREATE INDEX messages_broad_mentions ON messaging.messages (channel_id, seq)
  WHERE mention_everyone OR cardinality(mention_role_ids) > 0;            -- @everyone / @role counts on read

-- A message's link cards (11.3, migration 0013, docs/02 §9.43): made after the send by a durable job,
-- sealed with the message's key (AAD: tag ‖ channel ‖ message ‖ key), so no link or page text is at rest
-- in the clear. Set with flags bit5, the channel's next seq and a kind 8 event in one statement; a delete
-- takes the row. Fetched pages are cached per link in memory only (moka, 1 h).
CREATE TABLE messaging.link_cards (
  message_id   uuid        PRIMARY KEY,
  channel_id   uuid        NOT NULL,
  key_id       uuid        NOT NULL,             -- the message's DEK
  cards_ct     bytea       NOT NULL,             -- messaging.v1.LinkCards, sealed
  cards_nonce  bytea       NOT NULL CHECK (octet_length(cards_nonce) = 12),
  fetched_at   timestamptz NOT NULL DEFAULT now()
);

-- Ordered, short-lived log of ALL channel changes, for resync (7 days).
CREATE TABLE messaging.channel_events (
  channel_id  uuid        NOT NULL,
  seq         bigint      NOT NULL,
  kind        smallint    NOT NULL,            -- 1 created · 2 reacted · 3 edited · 4 deleted · 5 threaded (9.3) · 6 pinned · 7 unpinned (7.5)
                                               -- 8 link cards (11.3)
  message_id  uuid  ,
  payload     bytea       NOT NULL DEFAULT '\x', -- protobuf of what the change carries beyond its message row; content stays ciphertext.
                                               -- Empty for 'created': the message row (same channel_id, seq) holds the content (slice 2.4)
  created_at  timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, seq, created_at)
) PARTITION BY RANGE (created_at);             -- daily partitions, drop after 7 days; DEFAULT partition + alert (§7)
-- Built in slice 2.4 (modules/messaging/migrations/0002_channel_events.sql): partitions made 7 days ahead and dropped
-- after 7 by messaging.maintain_channel_events(keep_days, ahead_days) (SECURITY DEFINER; the app role can't create
-- tables), run hourly by the kernel task messaging.channel_events, which warns when rows land in the default partition.

CREATE TABLE messaging.message_revisions (     -- edit history (retained per policy); not partitioned
  channel_id  uuid   NOT NULL,
  message_id  uuid   NOT NULL,
  revision    integer NOT NULL CHECK (revision >= 1),   -- 1: the words as first sent
  editor_id   uuid   NOT NULL,
  key_id      uuid   NOT NULL,                         -- the key it was sealed with (the message's AAD)
  body_ct     bytea  NOT NULL,
  body_nonce  bytea  NOT NULL CHECK (octet_length(body_nonce) = 12),
  created_at  timestamptz NOT NULL DEFAULT now(),      -- when these words were replaced
  PRIMARY KEY (channel_id, message_id, revision)
);
-- Built in slice 7.1 (modules/messaging/migrations/0005_revisions.sql).

CREATE TABLE messaging.reactions (             -- not partitioned
  channel_id    uuid   NOT NULL,
  message_id    uuid   NOT NULL,
  emoji         text   NOT NULL CHECK (char_length(emoji) BETWEEN 1 AND 64),   -- grapheme or 'c:<id>'
  principal_id  uuid   NOT NULL,
  created_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, message_id, emoji, principal_id)
);
CREATE INDEX reactions_by_principal ON messaging.reactions (principal_id, channel_id, message_id);  -- "mine" on a page; erasure
-- Built in slice 7.3 (modules/messaging/migrations/0004_reactions.sql). A change is one transaction: the message
-- row locked (FOR UPDATE, so concurrent reactors take turns and every count is right), the reactions row, the
-- summary, and the channel's next seq with a channel_events row (kind 2, message_id set), so resync returns the
-- message as it is now (ChannelDelta.updated). At most 20 emoji per message. messaging.reaction_emojis(jsonb) and
-- messaging.reaction_counts(jsonb) read the summary as two arrays in first-reacted order, so the app never decodes
-- jsonb. Whether the reader is among them is one read of reactions_by_principal for the page's reacted messages.

CREATE TABLE messaging.pins (                  -- not partitioned
  channel_id  uuid   NOT NULL,
  message_id  uuid   NOT NULL,
  pinned_by   uuid   NOT NULL,
  pinned_at   timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, message_id)
);
CREATE INDEX pins_by_time ON messaging.pins (channel_id, pinned_at DESC);   -- the pins panel
-- channel_heads.pin_count integer NOT NULL DEFAULT 0 CHECK (pin_count >= 0): the header's count.
-- Built in slice 7.5 (modules/messaging/migrations/0009_pins_saved_scheduled.sql). A pin or unpin is one
-- transaction, as a reaction: the message row locked, the pins row, the message's flags bit1, and the channel's
-- next seq with pin_count and a channel_events row (kind 6 pinned, 7 unpinned), so resync returns the message
-- flagged. At most 50 a channel. A pin also posts the "pinned a message" system message in the same
-- transaction; a delete removes the pin and lowers pin_count in its own statement.

CREATE TABLE messaging.saved_items (           -- not partitioned
  principal_id  uuid   NOT NULL,
  channel_id    uuid   NOT NULL,
  message_id    uuid   NOT NULL,
  remind_at     timestamptz,                   -- a durable job (jobs.jobs kind messaging.saved_reminder) at this time
  reminded_at   timestamptz,                   -- set once by that job, only while remind_at is still its time
  done_at       timestamptz,
  created_at    timestamptz NOT NULL DEFAULT date_trunc('milliseconds', now()),  -- to the ms: the list's cursor
  PRIMARY KEY (principal_id, channel_id, message_id)
);
CREATE INDEX saved_by_time
  ON messaging.saved_items (principal_id, (done_at IS NOT NULL), created_at DESC, message_id DESC);
-- Built in slice 7.5. At most 5,000 per person. A new reminder time cancels the old job and enqueues another
-- (unique key "<principal>:<message>", args ids and time only) in the save's transaction; unsave cancels it.

CREATE TABLE messaging.scheduled_messages (    -- not partitioned
  id          uuid   PRIMARY KEY,              -- UUIDv7; also its job's unique key
  author_id   uuid   NOT NULL,
  channel_id  uuid   NOT NULL,
  key_id      uuid   NOT NULL,                 -- the key the message will have (author's in the workspace; DM: personal)
  body_ct     bytea  NOT NULL,                 -- AAD = messaging.scheduled_messages.body_ct ‖ id ‖ author ‖ channel ‖ key;
                                               -- emptied once sent (the message holds it)
  body_nonce  bytea  NOT NULL CHECK (octet_length(body_nonce) = 12),
  send_at     timestamptz NOT NULL,
  status      text NOT NULL DEFAULT 'scheduled' CHECK (status IN ('scheduled','sent','cancelled','failed')),
  job_id      uuid   NOT NULL,                 -- the durable job (jobs.jobs, §5.12) that will send it (our uuid)
  message_id  uuid,                            -- sent: the message it became
  failure     text CHECK (char_length(failure) <= 500),   -- failed: why, for the author
  created_at  timestamptz NOT NULL DEFAULT now(),
  updated_at  timestamptz NOT NULL DEFAULT now(),
  CHECK ((status = 'sent') = (message_id IS NOT NULL))
);
CREATE INDEX scheduled_by_author ON messaging.scheduled_messages (author_id, send_at) WHERE status = 'scheduled';
CREATE INDEX scheduled_due ON messaging.scheduled_messages (send_at) WHERE status = 'scheduled';   -- the sweep (0012)
-- Built in slice 7.5. The row and its job (messaging.send_scheduled, args {"scheduled": id}) are written in one
-- transaction; reschedule and cancel move or end both. At most 100 waiting per author. The job's send
-- transaction first claims the row (scheduled → sent, under its lock to the commit), then writes the message: a
-- repeated, rescued or concurrent run finds it sent and writes nothing. Every 5 minutes a sweep
-- (messaging.sweep_scheduled, cron) fails the rows a minute past send_at whose job is no longer pending
-- (discarded: its leases ran out on its last attempt, or an operator), so none stays 'scheduled'.

-- Workspace Overview's "Messages this week" (4.6): daily counts, added in the background
-- from the channel event log, a settled step at a time, never in the send transaction
-- (built 4.6: `messaging.activity_counted` holds how far; a BRIN index on
-- channel_events.created_at serves the step; days older than 35 go).
CREATE TABLE messaging.workspace_activity_daily (
  workspace_id  uuid   NOT NULL,
  day           date   NOT NULL,               -- UTC
  messages      bigint NOT NULL DEFAULT 0,
  PRIMARY KEY (workspace_id, day)
);
```

**Why `messages` is hash-partitioned by `channel_id`.** History pages on `(channel_id, seq)`, which must be unique, and Postgres only allows a unique constraint on a partitioned table if it contains the partition key. Range partitioning by `id` would make that impossible. Hash on `channel_id` keeps both `(channel_id, seq)` and `(channel_id, id)` unique, every hot query names `channel_id` so it touches one partition, and the 16 partitions exist from the first migration, so no maintenance job has to create them and no insert can fail for a missing partition (hash partitioning has no DEFAULT partition and needs none). Each partition's indexes and vacuum stay about 1/16 of the table. It is also the column Citus would distribute by (§8). The cost: retention can no longer drop whole partitions (it is a batched delete per policy anyway, §11.3), and scans by author touch all 16 partitions (batch jobs only). The partition count can only change by rewriting the table, so 16 is fixed now (about 7–18 GB per partition per year at the design point, estimate).

**The send transaction** (ADRs 031, 033, 034). One transaction per send, on any node. The node has already checked permission (decision cache), encrypted the body with the author's cached DEK and minted the message id. The idempotency row is inserted **first**; everything else happens only if the key was new.

```sql
-- $1 principal · $2 idempotency key · $3 channel · $4 message id · $5 key_id · $6 body_ct · $7 body_nonce
-- $8 mention_user_ids · $9 mention_role_ids · $10 mention_everyone · $11 attachment_ids
-- $12 ChannelEvent payload · $13 EventEnvelope payload
BEGIN;
WITH idem AS (
  INSERT INTO infra.idempotency (principal_id, key, command, channel_id, message_id)
  VALUES ($1, $2, 'message.send', $3, $4)
  ON CONFLICT (principal_id, key) DO NOTHING
  RETURNING key
), head AS (
  UPDATE messaging.channel_heads h
     SET last_seq               = h.last_seq + 1,
         last_message_seq       = h.last_seq + 1,
         last_message_id        = $4,
         message_count          = h.message_count + 1,
         last_broad_mention_seq = CASE WHEN $10 OR cardinality($9::uuid[]) > 0
                                       THEN h.last_seq + 1 ELSE h.last_broad_mention_seq END,
         updated_at             = now()
   WHERE h.channel_id = $3
     AND EXISTS (SELECT 1 FROM idem)
  RETURNING h.last_seq AS seq
), msg AS (
  INSERT INTO messaging.messages (channel_id, id, seq, author_id, key_id, body_ct, body_nonce,
                                  mention_user_ids, mention_role_ids, mention_everyone, attachment_ids)
  SELECT $3, $4, head.seq, $1, $5, $6, $7, $8, $9, $10, $11 FROM head
  RETURNING seq
), ev AS (                                      -- 'created' needs no payload: the message row holds the content
  INSERT INTO messaging.channel_events (channel_id, seq, kind, message_id)
  SELECT $3, msg.seq, 1, $4 FROM msg
), att AS (
  UPDATE media.attachments
     SET message_id = $4
   WHERE id = ANY($11) AND uploader_id = $1 AND channel_id = $3
     AND state = 'ready' AND message_id IS NULL
     AND EXISTS (SELECT 1 FROM msg)
  RETURNING id
), outbox AS (
  INSERT INTO infra.outbox (aggregate_id, aggregate_seq, subject, payload)
  SELECT $3, msg.seq, 'evt.messaging.message_created', $13 FROM msg
)
SELECT (SELECT count(*) FROM idem)  AS new_key,
       (SELECT seq FROM msg)        AS seq,
       (SELECT count(*) FROM att)   AS attached;
-- new_key = 0                      → the key was used before: COMMIT (nothing written), then read the stored result (below)
-- new_key = 1 and seq IS NULL      → the channel has no head (deleted): ROLLBACK, reply NOT_FOUND
-- attached <> cardinality($11)     → an attachment is not ready, not yours or already used: ROLLBACK, reply INVALID_ARGUMENT
COMMIT;
```

- **Duplicates.** A retry after a crash, or two concurrent sends with the same key, insert nothing: the second `INSERT … ON CONFLICT` waits for the first transaction and then does nothing. The stored result is read in a **new statement** (under READ COMMITTED a new statement sees the winner's commit; the same statement would not):
  `SELECT m.id, m.seq FROM infra.idempotency i JOIN messaging.messages m ON (m.channel_id, m.id) = (i.channel_id, i.message_id) WHERE i.principal_id = $1 AND i.key = $2 AND i.command = 'message.send'`. A key reused for a different command is rejected. The in-memory LRU of recent keys is only a shortcut; Postgres is the check.
- **`seq` comes from the head row.** `SET last_seq = last_seq + 1 … RETURNING` takes the row lock, so concurrent sends to one channel are totally ordered on any number of nodes, with no lease, fencing or routing. The lock caps one channel at a few hundred sends per second (estimate), far above chat rates.
- **`attachments.message_id` is set here**, in the send transaction, not by a consumer, so the orphan sweep (§10.3) can never delete a sent file. (Built in 11.1: `Attachments::attach_in` runs before the message insert; any file that isn't the sender's, `ready`, in the channel and unsent rolls the send back with `NOT_READY`.)
- **The outbox row commits with the message** (§5.12); realtime fan-out on this node happens after `COMMIT` returns, then the client gets its ack.
- **First message of an author in a workspace.** Before `BEGIN`, the node looks for the author's committed active key (KeyCache, else one query on its own connection) and unwraps it; if there is none it generates a DEK and wraps it with one Transit call, so OpenBao is never called while a transaction holds a connection. Inside the send transaction it only inserts the new key into `crypto.data_keys` (`ON CONFLICT DO NOTHING RETURNING id`, §5.9). If that returns no row, another node won the race: the node re-reads the winner's row in a new statement (READ COMMITTED sees the winner's commit; the code refuses to create keys under any other isolation level) and seals with it. No rollback and retry.
- Several messages for one channel can be written in one transaction (e.g. an import) with `unnest` and `last_seq + n`; the normal path is one message per transaction.

**Edit with history in one statement (PG18 `RETURNING old`)**, in a transaction that also bumps the head (`UPDATE messaging.channel_heads SET last_seq = last_seq + 1, updated_at = now() WHERE channel_id = $1 RETURNING last_seq`; `last_message_seq` does not move, so an edit never makes a channel unread) and writes the `channel_events` and outbox rows:

```sql
WITH prev AS (
  UPDATE messaging.messages
     SET key_id = $3, body_ct = $4, body_nonce = $5, edited_at = now(), flags = flags | 1
   WHERE channel_id = $1 AND id = $2 AND deleted_at IS NULL
  RETURNING old.channel_id, old.id, old.key_id, old.body_ct, old.body_nonce)
INSERT INTO messaging.message_revisions (channel_id, message_id, revision, editor_id, key_id, body_ct, body_nonce)
SELECT channel_id, id, $6, $7, key_id, body_ct, body_nonce FROM prev;
```

**Delete** sets `deleted_at`, empties `body_ct`, **deletes the message's `message_revisions` rows** (old bodies must not outlive the delete), decrements `message_count` and bumps `last_seq` (not `last_message_seq`), all in one transaction. *(Phase 14 decides how deletes behave under a legal hold.)*

*Built in 7.1* (`modules/messaging/src/edits.rs`; the app's side in `apps/kizuna/src/workspaces/edits.rs`):

- **Edit.** The message row is locked first in its own statement (`SELECT … FOR UPDATE`), so concurrent edits of one message take turns and the next statement's snapshot sees every revision committed before it; `revision` is then `max + 1`, numbered without gaps. One statement (as above, with the new mentions and `RETURNING old`) moves the replaced body to `message_revisions` sealed as it was, writes the new body, bumps the head (and `last_broad_mention_seq` to the message's seq if the new words mention `@channel` or a role, so on-read counting stays exact) and logs a `channel_events` row of kind 3. The new body is sealed with the author's key as it is now under the message's own AAD (author and kind never change), and a revision opens with its own `key_id` under the same AAD. Only the author edits, with `post`; an edit tells nobody new and takes nothing back (no notification, count or alert).
- **Delete.** One statement: `deleted_at = now()`, `body_ct = ''`, the mention columns, `attachment_ids` and `reaction_summary` emptied (so on-read mention counting and the partial index skip it), its `message_revisions` and `reactions` rows deleted, `message_count - 1` and `last_seq + 1` on the head, a `channel_events` row of kind 4. In the same transaction the app marks its files `deleted` (`media.attachments`; bytes deleted after the commit, else by `media.sweep`, which now also takes deleted files whose bytes remain at any age, §5.7), deletes the `readstate.notifications` about it (index on `message_id`) and takes back the `mention_count` it added for those who hadn't read past it: the people its mention and reply notifications were for, or every other participant of a DM. The row stays as a tombstone, so replies' quotes and history keep their places; a deleted message can't be edited, reacted to or replied to. Own messages need `see`; others' `manage_messages` in a workspace channel (never in a DM).

**Drafts** *(built in 6.4; `modules/messaging/src/drafts.rs`, migration `0006_drafts.sql`; the app's side in `apps/kizuna/src/workspaces/drafts.rs`)*. A draft is a Loro document on the apps; the server keeps its updates as sent and never reads them:

```sql
CREATE TABLE messaging.drafts (            -- the head: one per person and conversation
  principal_id uuid, channel_id uuid,      -- PK (principal_id, channel_id); fillfactor 80
  workspace_id uuid,                       -- none: a DM
  last_seq bigint, cleared_seq bigint,     -- the newest update's number; last_seq when last cleared
  updates integer, bytes bigint,           -- rows held and their ciphertext bytes
  updated_at timestamptz);
CREATE TABLE messaging.draft_updates (     -- PK (principal_id, channel_id, seq)
  principal_id uuid, channel_id uuid, seq bigint,
  key_id uuid, update_ct bytea, update_nonce bytea);  -- the person's own key (scope 2)
```

- **Put** is one statement: the head upsert takes `last_seq + 1` under the row's lock (a person's devices take turns) and the update is inserted under that number, only if the draft stays within 256 KiB of ciphertext; otherwise no row comes back and the transaction rolls back. A **snapshot** (`replaces_seq`) also deletes the updates up to that number in the same statement and takes their rows and bytes off the head; it locks the head first in its own statement, as clearing does, so both lock in the same order and its delete sees every update numbered before it. Updates after the snapshot's number stay (a CRDT merges them on top).
- **Clear** locks the head (`updates = 0, bytes = 0, cleared_seq = last_seq`, `RETURNING old.updates`), then deletes every update up to its number. The head row stays so numbers are never reused, and `cleared_seq` tells a device that had seen less to drop its copy.
- **Reading** one draft is one statement (the head `LEFT JOIN` its updates after a number), so the head and the updates agree. The AAD is `messaging.draft_updates.update_ct ‖ principal ‖ channel ‖ key`; the number isn't in it, since CRDT updates may be replayed or reordered harmlessly. Retention of drafts nobody touched for long comes later.

**Thread summaries are read, not written** (review finding 18). Built 9.3 (`modules/messaging/migrations/0008_threads.sql`, docs/02 §9.32): each send's head update also keeps `recent_author_ids` (`(ARRAY[author] || array_remove(recent_author_ids, author))[1:3]`), so a summary's avatars need no scan; a thread starting sets the root's `thread_id` and bit2 and logs kind 5 with `last_seq + 1` (not `last_message_seq`). A copy also sent to the channel carries the thread's id in `thread_id` with bit4, telling it from a root. The root message stores only `thread_id`. The reply count and last reply come from the thread's own head: `SELECT channel_id, message_count, last_message_id FROM messaging.channel_heads WHERE channel_id = ANY($thread_ids)`, one PK lookup per history page. A reply therefore writes only to the thread's channel, and nothing has to keep the parent's message in step. Clients learn of new replies from the thread's own events and from resync, which compares thread heads like any other channel heads (ADR 035).

### 5.6 Read state and notifications

```sql
CREATE SCHEMA readstate;

CREATE TABLE readstate.read_states (           -- not partitioned
  principal_id          uuid    NOT NULL,
  channel_id            uuid    NOT NULL,
  workspace_id          uuid   ,
  last_read_seq         bigint ,                -- NULL = "read up to when I joined" (same as no row)
  last_read_message_id  uuid   ,
  mention_count         integer NOT NULL DEFAULT 0,   -- direct @user mentions and replies only
  last_mention_seq      bigint  NOT NULL DEFAULT 0,   -- seq of the newest counted mention
  updated_at            timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, channel_id)
) WITH (fillfactor = 70);   -- frequent HOT updates, coalesced per session (1–2 s)

CREATE TABLE readstate.notification_prefs (
  principal_id  uuid   NOT NULL,
  scope_kind    smallint NOT NULL CHECK (scope_kind IN (0,1,2)),   -- 0 global · 1 workspace · 2 channel
  scope_id      uuid   NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',  -- nil = global
  level         text CHECK (level IN ('all','mentions','none')),   -- NULL: inherit ("Use default"; 8.3 sets none)
  muted_until   timestamptz,                    -- muted while in the future; 'infinity' = until unmuted
  dnd_schedule  jsonb,                          -- global row: {"enabled","from","to" (minutes),"days" (bit 0 Monday),"urgent","timezone"} (13.3)
  email_digest  text CHECK (email_digest IN ('never','daily','weekly')),  -- global row only (13.4)
  PRIMARY KEY (principal_id, scope_kind, scope_id)
);

CREATE TABLE readstate.notifications (          -- in-app inbox
  principal_id  uuid   NOT NULL,
  id            uuid   NOT NULL,
  kind          smallint NOT NULL,              -- 1 mention · 2 reply · 3 reaction (thread_reply, system later)
  workspace_id  uuid  ,                         -- none: a DM
  channel_id    uuid   NOT NULL,
  message_id    uuid   NOT NULL,
  actor_id      uuid   NOT NULL,
  emoji         text  ,                         -- a reaction's
  read_at       timestamptz,
  PRIMARY KEY (principal_id, id)
) PARTITION BY RANGE (id);                      -- monthly, kept 90 days; DEFAULT partition + alert (§7)
CREATE INDEX notifications_by_message ON readstate.notifications (principal_id, message_id);
CREATE INDEX notifications_unread ON readstate.notifications (principal_id, channel_id) WHERE read_at IS NULL;
-- Built in slice 13.4 (modules/readstate/migrations/0005_email_digest.sql): the setting is email_digest above;
-- while it is daily or weekly, the next one is due here (08:00 local, readstate.digest_next).
CREATE TABLE readstate.digests (
  principal_id  uuid PRIMARY KEY,
  timezone      text NOT NULL,          -- IANA, checked against pg_timezone_names
  due_at        timestamptz NOT NULL,   -- the next one
  sent_at       timestamptz             -- the last one done (sent, or nothing new)
);
CREATE INDEX digests_due ON readstate.digests (due_at);
-- Built 2026-12-08, the follow-up of 13.3 (modules/readstate/migrations/0006_dnd_summaries.sql): alerts held
-- through the schedule are summarised when its window ends. What was held is counted from the inbox, never stored;
-- this is each person's current or next window, laid out by readstate.dnd_window(schedule, at) in the schedule's
-- time zone (touching windows are one; all day every day: -infinity to infinity) and planned by
-- readstate.dnd_plan(person, at) when the schedule is kept and after each summary. Run every minute
-- (notifications.dnd_ends); erased with the person.
CREATE TABLE readstate.dnd_summaries (
  principal_id  uuid PRIMARY KEY,
  from_at       timestamptz NOT NULL,   -- holding since (the window's start, or when set inside it)
  due_at        timestamptz NOT NULL    -- its end, when the summary is due ('infinity': never)
);
CREATE INDEX dnd_summaries_due ON readstate.dnd_summaries (due_at);
-- Built in slice 13.3 (modules/readstate/migrations/0004_dnd_schedule.sql): readstate.dnd_at(schedule, at), the
-- schedule's clock check in its own time zone, run by the alert decision for all of a message's candidates at once.
-- Built in slice 13.1 (modules/readstate/migrations/0002_notifications.sql): monthly partitions bounded by
-- readstate.uuidv7_floor(month start), made two months ahead and dropped once wholly older than 90 days by
-- readstate.maintain_notifications (SECURITY DEFINER), run hourly by the kernel task readstate.notifications.
```

**Unread and mentions** (ADR 036):

- **Unread** compares `read_states.last_read_seq` with `channel_heads.last_message_seq`, which moves only for new messages. Edits, deletes, reactions and pins bump `last_seq` but never make a channel unread.
- **A missing row (or `last_read_seq IS NULL`) means "read up to when I joined"**: the channel is unread only if its last message is newer than the join, i.e. `uuid_extract_timestamp(channel_heads.last_message_id) > joined_at` (the workspace join for workspace channels, public or private; `channel_members.joined_at` for DMs, group DMs and followed threads). A new member of a big workspace therefore does not see every public channel as unread, and no row is written per (member, channel) on join. Built in 8.3 (`fetch_read_states`): for the channels without a position whose last message is newer than the join, one statement finds the position at the join, the last message at or before it (`unnest` of (channel, UUIDv7 bound of the join's millisecond) `CROSS JOIN LATERAL (… WHERE channel_id = c.id AND id <= c.bound ORDER BY id DESC LIMIT 1)`, one backward probe of `UNIQUE (channel_id, id)` each); every other channel is read up to its head. The joiner's own "joined" message is marked read in the join's transaction. Built 9.4: followed threads take the same path (their `joined_at` is when the person began following), both in `fetch_read_states` and in the threads inbox (docs/02 §9.33).
- **Direct mention counts** (people mentioned and the author of the message replied to, never the sender) are incremented in the send's transaction from 8.3 (one `unnest` upsert for all of them; the inbox's consumer can take it over with 13.1), only if the mention is still unread:

  ```sql
  INSERT INTO readstate.read_states (principal_id, channel_id, workspace_id, mention_count, last_mention_seq)
  VALUES ($1, $2, $3, 1, $msg_seq)
  ON CONFLICT (principal_id, channel_id) DO UPDATE
     SET mention_count    = read_states.mention_count + 1,
         last_mention_seq = GREATEST(read_states.last_mention_seq, $msg_seq),
         updated_at       = now()
   WHERE read_states.last_read_seq IS NULL OR read_states.last_read_seq < $msg_seq;
  ```

  Mark-read never wipes a newer mention:

  ```sql
  UPDATE readstate.read_states
     SET last_read_seq        = GREATEST(COALESCE(last_read_seq, 0), $seq),
         last_read_message_id = $message_id,
         mention_count        = CASE WHEN last_mention_seq <= $seq THEN 0 ELSE mention_count END,
         updated_at           = now()
   WHERE principal_id = $1 AND channel_id = $2;      -- INSERT … ON CONFLICT if the row is missing
  ```

- **`@everyone` and `@role` mentions are computed when read, never written per member.** A message with them sets `channel_heads.last_broad_mention_seq`. Only for channels where that is newer than the reader's `last_read_seq` (or join), the server counts `messages WHERE channel_id = $1 AND seq > $last_read AND (mention_everyone OR cardinality(mention_role_ids) > 0) AND (mention_everyone OR mention_role_ids && $my_roles)` on the partial index `messages_broad_mentions`. The query repeats the index's predicate: `&&` alone doesn't imply `cardinality(…) > 0` to the planner, which would then not use the index (found by 7.4's store test). No `read_states` or `notifications` row is written per member for them; push notifications for them are decided per online recipient at delivery.
- `notifications` (the inbox) holds direct mentions, replies, thread replies, reactions to your messages and system notices: one row per actual recipient, never a fan-out to a whole workspace or role. Built in 13.1, written **in the transaction of their cause**, not by a consumer, so a notification exists exactly when its message or reaction does:
  - a send writes its mentions and its reply in one `unnest` statement, one per person and message (a mention wins over a reply; never the author);
  - a reaction writes its author's notification once per reactor and emoji (the reaction's transaction holds the message row, so this can't race), and taking it back deletes it.
  
  Listing (`id DESC`, by kind, a cursor) and the unread counts (grouped per channel and kind on the partial index) keep only channels the reader can see now, checked by the app. The text is never copied: the row points at its message, opened for the reader.

### 5.7 Media

Slice 11.1 (built; `modules/media`, migration `0001_media.sql`). Files go up **through the server**, not to a presigned URL (owner's decision, 2026-12-06): plaintext is never stored, storage sees a third of the traffic, and it tests without SeaweedFS.

```sql
CREATE SCHEMA media;

CREATE TABLE media.attachments (
  id                  uuid   PRIMARY KEY,       -- UUIDv7
  workspace_id        uuid,                     -- none: a DM
  channel_id          uuid   NOT NULL,
  message_id          uuid,                     -- set by the send transaction (§5.5); NULL until then
  uploader_id         uuid   NOT NULL,
  state               text NOT NULL CHECK (state IN
                        ('uploading','scanning','ready','quarantined','failed','deleted')),
  object_key          text UNIQUE,              -- random (files/<128 bits hex)), never user-controlled; NULL once deleted bytes are gone
  key_id              uuid   NOT NULL,          -- the uploader's DEK: (workspace, uploader), or personal in a DM
  filename_ct         bytea  NOT NULL,          -- AAD: tag ‖ attachment ‖ uploader ‖ key
  filename_nonce      bytea  NOT NULL CHECK (octet_length(filename_nonce) = 12),
  content_type        text,                     -- sniffed from its bytes when stored, never the client's
  size_bytes          bigint NOT NULL CHECK (size_bytes BETWEEN 0 AND 104857600),
  sha256              bytea,                    -- of the plaintext
  width               integer,
  height              integer,
  duration_ms         integer,                  -- 11.2: a video's or audio's, as its sender's app said
  preview_object_key  text,                     -- unused: 11.2 made a preview a row of its own
  preview_of          uuid,                     -- 11.2: this row is a preview of that file
  preview_id          uuid,                     -- 11.2: its stored preview
  blurhash            text CHECK (char_length(blurhash) <= 166),   -- 11.2
  upload_token_sha256 bytea,                    -- the one-time upload token's hash; NULL once claimed
  upload_expires_at   timestamptz NOT NULL,
  created_at          timestamptz NOT NULL DEFAULT now(),
  deleted_at          timestamptz
);
CREATE INDEX attachments_by_channel  ON media.attachments (channel_id, id DESC) WHERE state = 'ready';
CREATE INDEX attachments_by_uploader ON media.attachments (uploader_id, id);
CREATE INDEX attachments_orphans     ON media.attachments (created_at) WHERE message_id IS NULL;
CREATE INDEX attachments_previews    ON media.attachments (preview_of) WHERE preview_of IS NOT NULL;   -- 11.2

-- media.authorize_downloads: a token (kept as its hash) for the files a
-- person could see when they asked; any node serves the download.
CREATE TABLE media.download_grants (
  token_sha256    bytea  PRIMARY KEY CHECK (octet_length(token_sha256) = 32),
  principal_id    uuid   NOT NULL,
  attachment_ids  uuid[] NOT NULL,
  expires_at      timestamptz NOT NULL
);
CREATE INDEX download_grants_expiry ON media.download_grants (expires_at);

-- Link previews (11.3) are not a media table: a message's cards are kept sealed with it in
-- messaging.link_cards (§5.5), and the shared per-link cache is in memory (no image, so no object).
```

**File flow (11.1).**
1. `media.begin_upload` (needs `post`): the row, `uploading`, with its name sealed and a one-time upload token (15 min) kept as its hash.
2. The client POSTs the bytes to `/v1/media/uploads/{id}` with the token. The token is claimed once (any node can take it: it's on the row). At most a few uploads stream at once per node (more are `busy`). As the bytes stream, they are cut into **64 KiB chunks**; the first chunk's magic bytes give the real type (**programs refused**: PE, ELF, Mach-O, `#!` scripts, WebAssembly), every chunk is hashed (SHA-256), shown to the **scanner port** (no-op until a ClamAV adapter), and **sealed with the uploader's DEK** (AES-256-GCM; AAD = tag ‖ attachment ‖ key ‖ chunk index ‖ last flag, so chunks can't be swapped, reordered, moved or cut off), stored as `nonce ‖ ciphertext+tag`. Up to 5 MiB goes up in one PUT, more as a multipart upload (5 MiB parts, two in flight). More or fewer bytes than begun with, or any failure, stores nothing and marks it `failed`. Clean: `ready`; infected: `quarantined` (kept, never served).
3. The send transaction puts the sender's own `ready` files of that channel on the message (`message_id`; `messaging.messages.attachment_ids` keeps their order), all or nothing (§5.5).
4. `media.authorize_downloads` grants a token (10 min) for the files the person may see now: sent ones in a channel they can see, and their own unsent ones. `GET /v1/media/files/{id}?token=` streams the frames from the bucket and opens each in place; a frame that doesn't open ends the stream. Only image, video and audio types the app shows are served inline; everything else is `application/octet-stream` as an attachment, always with `nosniff`, a sandboxing CSP and `no-store`.
5. **Sweep** (`media.sweep`, hourly, every node, `SKIP LOCKED`): files unsent a day after they were begun are marked `deleted` first (so a send can't take one mid-sweep), then their bytes go; a deleted row keeps its `object_key` until the delete succeeds, so a failed one is retried. Expired grants go too. Cancel (`media.cancel_upload`, the uploader's unsent file) does the same at once, and so does deleting a message (7.1) for its files, marked `deleted` in the delete's transaction (`attachments_unswept` index); the sweep also takes any deleted file whose bytes remain, at any age.

**Previews (11.2, built; migration `0003_previews.sql`, docs/02 §9.42).** The sender's app makes them; the server never decodes a file. A preview is a row of its own (`preview_of`), begun by `media.begin_preview` for the uploader's own ready, unsent image or video (in the same transaction: the original checked again under its write, a video's size, the length and the BlurHash put on it, an earlier preview still uploading superseded), uploaded and sealed as any file, then checked from its header only (PNG/JPEG/WebP, ≤ 256 KiB, ≤ 640 px, the original's shape either way round within a pixel). Stored, the original's `preview_id` points at it (first wins) and it takes the original's `message_id` if sent meanwhile. Reads join it: `LEFT JOIN media.attachments p ON p.id = a.preview_id AND p.state = 'ready'`. The send attaches originals only (`preview_of IS NULL`) and their stored previews with them; cancel and message delete take the previews too.

**A channel's files (11.4, built; docs/02 §9.44).** No new table: `media.fetch_channel_files` reads the channel's sent, ready originals newest first from `attachments_by_channel` (`id < cursor`, a page of 50), filtered by the first part of `content_type` (image, video, audio, or anything else), each with its stored preview; the sender is `uploader_id` and the time comes from `message_id` (UUIDv7).

**Pictures (11.5, built; migration `0004_pictures.sql`, docs/02 §9.45).** A profile picture or a workspace icon is a row with no channel: `channel_id` became nullable, `picture text CHECK (picture IN ('avatar', 'icon'))` says which (`CHECK ((channel_id IS NULL) = (picture IS NOT NULL))`, and an icon has its `workspace_id`), `used_at timestamptz` marks the one on a profile or a workspace now. Put on in the profile's or workspace's transaction (`identity.profiles.avatar_asset_id` / `directory.workspaces.icon_asset_id`, the row locked first); the one replaced is `deleted` in it. The sweep's orphans are `message_id IS NULL AND used_at IS NULL`; cancel takes only unused ones; a picture never gets a preview nor goes on a message.

Because no file ever sits at rest in plaintext, crypto-shredding covers files too.

### 5.8 Search (derived, not in Postgres)

**OpenSearch 3.10** (Apache-2.0), fed by the search indexer consuming the `EVT_MESSAGING` JetStream stream, which arrives with this slice (12.2, ADR 032). The indexer keeps a watermark and can catch up from Postgres (§9.5), so a stream that has already discarded events never leaves silent holes.

| Index (alias) | Documents | Key fields |
|---|---|---|
| `kizuna-messages-v1` | one per message (edits overwrite; deletes remove) | `message_id`, `channel_id`, `workspace_id`, `author_id`, `created_at`, `body` (multi-field: language analyzer + `edge_ngram` for prefix + `icu_folding`), `has` (file/link/image/pin), `thread_id`, `mentions`. **Thread messages are indexed under their parent channel's id** in `channel_id` (with `thread_id` set), so the permission filter lists top-level channels only |
| `kizuna-files-v1` | one per ready attachment | filename (analyzed), content type, size, uploader, channel, workspace, created |
| `kizuna-people-v1` | one per member per workspace | display name, username, nickname (edge n-grams for typeahead), roles |
| `kizuna-channels-v1` | one per channel | name, topic, kind, private flag |

- **Routing and sharding:** documents are routed by `workspace_id`, so a workspace's documents sit on one shard and queries hit one shard. At the design point each index has 1 primary shard and 0 replicas (single node); replicas come with a second OpenSearch node.
- **Permission-aware queries:** every query carries a `terms` filter on `channel_id` for the channels the user can view. That list comes from SpiceDB `LookupResources(channel, view, user)`, **cached per user** (invalidated by Watch and local revocations, ADR 028; and for one person when they make, are given or join a channel or join a workspace, read again at least as fresh as that change once the relay has it; a list read after Watch moved the cache is at least as fresh as Watch's revision), because it streams and is costly in big communities. Threads inherit their parent's permissions and are indexed under the parent's id, so the list stays bounded by the number of top-level channels the user can see, far below OpenSearch's 65,536-term limit. Results are re-checked against the decision cache when hydrated. **Search never returns a channel the user cannot read** (property-tested, slice 12.2).
- **Relevance:** BM25 with a recency decay (`gauss` on `created_at`), boosts for exact phrase matches, the user's own channels and messages from people they talk to often. `highlight` returns snippets. **Built (2026-12-08, docs/02 §9.48):** the own-channel and contact boosts are `function_score` weights (×1.5 a channel the person is a member of or has read, ×1.25 an author they have DMs with); words also match as prefixes from 3 letters (`match_bool_prefix`). Snippets are made by the server from the decrypted message (the body isn't stored), with the contract's matching, which splits Han and hiragana per character as the standard tokenizer does. Per-language analyzers and `edge_ngram` prefixes (a `-v2` index rebuilt from Postgres) are left for when results rank badly in a language.
- **Hydration:** OpenSearch stores only what it needs for ranking and highlighting. Results are hydrated from Postgres (or the in-process cache), then decrypted, permission-checked and returned.
- **Data protection:** the index contains plaintext terms, so it is classified *Restricted*. It runs on an encrypted volume with the OpenSearch security plugin, TLS and a role limited to `kizuna-*`. Erasure runs `delete_by_query` on `author_id`; retention deletes by `created_at` range; `regulated_phi` workspaces can opt out of indexing.
- **Zero-downtime reindex:** versioned indices behind aliases (`kizuna-messages-v2` built by a durable `reindex` job, then the alias flips). `kizuna search reindex` triggers it.
- **Dev fallback:** `kizuna serve --dev` can use an embedded Tantivy index behind the same `SearchEngine` port, so search works on a laptop without OpenSearch.
- **Built in slice 12.2 (2026-12-08; docs/02 §9.48):** `kizuna-messages-v1` behind the alias `kizuna-messages`, fed by the `search` consumer of `EVT_MESSAGING`'s `message_changed` events. Choices made where this section was open, conservatively: the body is indexed but **left out of `_source`** (OpenSearch never returns the text; snippets are made by kizuna from the decrypted message, so `highlight` isn't used); `asciifolding` instead of `icu_folding` (the stock image has no ICU plugin) and the standard tokenizer, no per-language analyzers or `edge_ngram` yet (typos through `fuzziness: AUTO`); no routing on one shard; external versions from the change's channel seq. Not yet: the files, people and channels indexes, the relevance boosts and the security role. **The watermark, the catch-up and the reindex** came as a follow-up (2026-12-08, §9.5; Architecture §9.48). Erasure built in 14.2: an `author_erased` event deletes the person's documents and expunges them from the segments (Architecture §9.53).

### 5.9 Compliance and the key vault

```sql
CREATE SCHEMA compliance;

CREATE TABLE compliance.retention_policies (
  id             uuid   PRIMARY KEY,
  workspace_id   uuid   NOT NULL,
  scope_kind     text NOT NULL CHECK (scope_kind IN ('workspace','channel')),
  scope_id       uuid   NOT NULL,               -- workspace id or channel id
  target         text NOT NULL CHECK (target IN ('messages','files','edit_history','all')),
  keep_days      integer NOT NULL CHECK (keep_days >= 1),
  created_by     uuid   NOT NULL,
  created_at     timestamptz NOT NULL DEFAULT now(),
  UNIQUE (scope_kind, scope_id, target)
);

CREATE TABLE compliance.legal_holds (
  id            uuid   PRIMARY KEY,
  workspace_id  uuid   NOT NULL,
  name          text NOT NULL,
  matter_ref    text,
  created_by    uuid   NOT NULL,
  created_at    timestamptz NOT NULL DEFAULT now(),
  released_at   timestamptz,
  released_by   uuid  
);
CREATE TABLE compliance.legal_hold_scopes (
  hold_id       uuid   NOT NULL REFERENCES compliance.legal_holds(id) ON DELETE CASCADE,
  scope_kind    text NOT NULL CHECK (scope_kind IN ('custodian','channel','workspace')),
  scope_id      uuid   NOT NULL,
  from_ts       timestamptz,
  to_ts         timestamptz,
  PRIMARY KEY (hold_id, scope_kind, scope_id)
);

-- Built in slice 14.1 (modules/compliance/migrations/0001_compliance.sql).
CREATE TABLE compliance.dsr_requests (          -- data-subject requests (GDPR Art. 15–20)
  id               uuid   PRIMARY KEY,
  principal_id     uuid   NOT NULL,
  kind             text NOT NULL CHECK (kind IN ('access_export','erasure','rectification','restriction')),
  status           text NOT NULL CHECK (status IN ('received','verifying','grace_period','running','blocked_by_hold',
                                                    'completed','rejected','failed','expired','cancelled')),
  requested_at     timestamptz NOT NULL DEFAULT now(),
  due_at           timestamptz NOT NULL,        -- statutory deadline (≤ 1 month)
  grace_ends_at    timestamptz,                 -- erasure (14.2): runs then unless cancelled
  completed_at     timestamptz,
  artifact_key     text,                        -- export ZIP object key (until it expires)
  artifact_key_id  uuid,                        -- → crypto.data_keys: the person's key that sealed it
  artifact_size    bigint,
  expires_at       timestamptz,                 -- export: downloadable until (7 days)
  evidence_hash    bytea,                       -- hash of completion evidence in audit
  CHECK ((artifact_key IS NULL) = (artifact_key_id IS NULL))
);
CREATE UNIQUE INDEX dsr_one_open_export ON compliance.dsr_requests (principal_id)
  WHERE kind = 'access_export' AND status IN ('received', 'running');   -- one export at a time
CREATE INDEX dsr_by_principal ON compliance.dsr_requests (principal_id, id DESC);
CREATE INDEX dsr_artifacts ON compliance.dsr_requests (expires_at) WHERE artifact_key IS NOT NULL;

CREATE TABLE compliance.consents (
  principal_id   uuid   NOT NULL,
  purpose        text NOT NULL,                 -- 'tos','privacy_policy','product_analytics'
  version        text NOT NULL,
  granted_at     timestamptz NOT NULL,
  withdrawn_at   timestamptz,
  PRIMARY KEY (principal_id, purpose, version)
);

-- ── Erasure ledger: main Postgres (contains no secrets), mirrored to the kizuna-ledger bucket ──
-- Built in slice 14.2 (modules/compliance/migrations/0002_erasure.sql): the app may only
-- SELECT and INSERT; subject_ref is an HMAC-SHA256 (32 bytes) of a fixed label and the id
-- with [compliance] subject_key_secret, or the unkeyed SHA-256 while no key is configured;
-- subject_form says which (0003_ledger_subject_form.sql, 2026-12-08);
-- the copy is erasure-ledger/{id}.json in the files bucket (Architecture §9.53).
CREATE TABLE compliance.erasure_ledger (        -- append-only; replayed after ANY restore
  id            uuid   PRIMARY KEY,             -- the erasure request's id
  key_ids       uuid[] NOT NULL,                -- crypto.data_keys ids destroyed
  reason        text NOT NULL CHECK (reason IN ('user_erasure','workspace_deletion','retention')),
  subject_ref   bytea NOT NULL,                 -- HMAC(principal_id/workspace_id): no PII in the ledger
  subject_form  text NOT NULL DEFAULT 'sha256'  -- 'hmac-sha256' (keyed) or 'sha256' (no key yet)
                CHECK (subject_form IN ('sha256','hmac-sha256')),
  executed_at   timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX dsr_one_open_erasure ON compliance.dsr_requests (principal_id)
  WHERE kind = 'erasure' AND status IN ('grace_period', 'running');    -- one erasure at a time (14.2)
```

**Data keys** (ADRs 009, 034). Envelope encryption: the **KEK** lives in OpenBao Transit and never leaves it; each **DEK** (AES-256-GCM, one per (workspace, author) for content) is stored **wrapped by the KEK, in Postgres**, in the small `crypto` schema. A wrapped DEK is useless without Transit, and keys and the data they protect share one backup and one recovery point, so a restore always brings back the keys of the data it restores. Crypto-shredding still completes because backups are kept only 35 days (§11.1).

```sql
CREATE SCHEMA crypto;

CREATE TABLE crypto.data_keys (
  id            uuid   PRIMARY KEY,            -- = key_id in every *_ct row
  scope         smallint NOT NULL CHECK (scope IN (1,2,3,4)),
                -- 1 = (workspace, principal) content · 2 = principal personal (profile, DMs)
                -- 3 = workspace shared (system messages, exports) · 4 = system
  workspace_id  uuid  ,
  principal_id  uuid  ,
  wrapped_dek   bytea ,                        -- Transit ciphertext of the DEK; NULL once destroyed
  kek_name      text   NOT NULL,               -- Transit key name
  kek_version   integer NOT NULL,              -- Transit key version that wrapped it
  algorithm     text   NOT NULL DEFAULT 'AES-256-GCM',
  active        boolean NOT NULL DEFAULT true, -- rotation: new key active, old kept for decryption
  created_at    timestamptz NOT NULL DEFAULT now(),
  destroyed_at  timestamptz,
  CHECK ((destroyed_at IS NULL) = (wrapped_dek IS NOT NULL))
);
CREATE UNIQUE INDEX data_keys_one_active ON crypto.data_keys
  (scope, COALESCE(workspace_id, uuid_nil()), COALESCE(principal_id, uuid_nil())) WHERE active;
CREATE INDEX data_keys_by_principal ON crypto.data_keys (principal_id) WHERE destroyed_at IS NULL;  -- erasure
CREATE INDEX data_keys_by_workspace ON crypto.data_keys (workspace_id) WHERE destroyed_at IS NULL;  -- workspace deletion

-- Erased people: never a new key for them (follow-up to 14.2, migration 0002_erased_principals.sql).
-- The app may SELECT and INSERT only.
CREATE TABLE crypto.erased_principals (
  principal_id  uuid PRIMARY KEY,
  erased_at     timestamptz NOT NULL DEFAULT now()
);
```

- **Creation:** the DEK is generated and wrapped (one Transit `encrypt`) before the transaction that first needs it, then inserted in that transaction `ON CONFLICT DO NOTHING RETURNING id` on `data_keys_one_active`. Losing that race means re-reading the winner's row in a new statement (READ COMMITTED) and using it. The owner's *active* key is cached only after it has been read back committed, so a key from a rolled-back transaction is never reused. An active row whose `wrapped_dek` is NULL (destroyed) is an error, never "no key": erasure must also clear `active`.
- **Reads:** a history page loads the keys it needs in one query, `SELECT id, wrapped_dek, kek_name FROM crypto.data_keys WHERE id = ANY($key_ids) AND destroyed_at IS NULL`, and unwraps the misses with **one Transit batch decrypt** (`batch_input`). A cold page with 50 authors is one Postgres query and one OpenBao round trip, not 50. Unwrapped DEKs stay in the KeyCache (Architecture §11.2), zeroized on eviction, and stay usable while OpenBao is unreachable (ADR 034).
- **KEK rotation:** Transit gets a new key version; a `rewrap_keys` job rewraps rows in batches (Transit batch `rewrap`) and updates `kek_version`. DEKs and ciphertext do not change.
- **Erasure:** sets `wrapped_dek = NULL, destroyed_at = now()` for the subject's keys, evicts them from every KeyCache, appends to the erasure ledger, then runs `VACUUM crypto.data_keys` so the old tuple leaves the heap promptly (it remains in WAL and backups until they expire, §11.4). The row stays as a tombstone, so "erased" can be told apart from "missing key" (§10.3). Built in slice 14.2 (`Keys::destroy_person_in`, `Keys::forget`): scopes 1 and 2 of the person, `active` cleared too, in the erasure's transaction with its ledger entry; the node's own cache is evicted (one node: other nodes' caches wait for clustering). The app role can't `VACUUM` a table it doesn't own: the vacuum runs with the ledger replay at `kizuna migrate` (as the schema owner) and otherwise autovacuum takes the tuple. **No key after it** (2026-12-08): the erasure takes the person's transaction-level advisory lock (`hashtextextended('crypto.principal:' || id, 0)`) exclusively and inserts them into `crypto.erased_principals`; storing a person's new key takes the same lock shared, then looks there and refuses (`Error::Erased`). A key stored as the erasure starts commits before its `UPDATE` (a new statement under READ COMMITTED sees it and destroys it); one stored after is refused, and `Keys::prepare` refuses a new key for an erased person up front.
- **Grants:** only `kizuna_app` can read `crypto.data_keys`; no reader role can.

### 5.10 Audit

```sql
CREATE SCHEMA audit;

CREATE TABLE audit.events (
  id            uuid        NOT NULL,
  occurred_at   timestamptz NOT NULL,
  stream        smallint    NOT NULL,          -- hash-chain stream (0..15)
  actor_id      uuid  ,
  actor_kind    text        NOT NULL CHECK (actor_kind IN ('human','agent','bot','system')),
  on_behalf_of  uuid  ,                        -- agents: the delegating human
  grant_id      uuid  ,                        -- agents: the grant used
  workspace_id  uuid  ,
  action        text        NOT NULL,          -- 'auth.login.succeeded', 'role.updated', 'dsr.erasure.completed'
  target_kind   text,
  target_id     uuid  ,
  outcome       smallint    NOT NULL,          -- 0 success · 1 denied · 2 error
  source        text        NOT NULL DEFAULT 'kizuna' CHECK (source IN ('kizuna','idp')),
                                               -- idp: read from ZITADEL's event API (sign-ins, failed sign-ins,
                                               -- passkey and password changes; 3.5), idempotent on ZITADEL's event id
  ip            inet,                          -- scrubbed to NULL after 90 days
  user_agent    text,
  request_id    uuid,
  trace_id      bytea,
  details       jsonb       NOT NULL DEFAULT '{}'::jsonb,   -- never message content
  prev_hash     bytea       NOT NULL,
  hash          bytea       NOT NULL,          -- SHA-256(prev_hash ‖ canonical(event))
  PRIMARY KEY (id, occurred_at)
) PARTITION BY RANGE (occurred_at);            -- monthly; default retention 6 years; DEFAULT partition + alert (§7)
CREATE INDEX audit_by_ws     ON audit.events (workspace_id, occurred_at DESC);
CREATE INDEX audit_by_actor  ON audit.events (actor_id, occurred_at DESC);
CREATE INDEX audit_by_target ON audit.events (target_kind, target_id, occurred_at DESC);

CREATE FUNCTION audit.deny_mutation() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'audit.events is append-only';
END $$;
CREATE TRIGGER audit_append_only BEFORE UPDATE OR DELETE ON audit.events
  FOR EACH ROW EXECUTE FUNCTION audit.deny_mutation();

CREATE TABLE audit.anchors (                    -- chain heads exported to WORM storage
  stream       smallint    NOT NULL,
  last_id      uuid        NOT NULL,
  head_hash    bytea       NOT NULL,
  object_key   text        NOT NULL,           -- object-locked copy
  anchored_at  timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (stream, last_id)
);
```

Built 3.5 (`modules/audit/migrations/0001_audit.sql`): as above, plus `chain_seq` (an event's place in its chain), `external_id` (the identity server's event, written once) and `count`; `request_id`/`trace_id` come later. `audit.chain_heads` holds each chain's last place and hash (locked to append), `audit.idp_cursors` how far ZITADEL's event log was read. Monthly partitions from `audit.maintain_events(back, ahead)` (SECURITY DEFINER). The hash covers every column but `ip` and `user_agent`.

The 90-day IP scrub is the one sanctioned mutation. It runs as `kizuna_migrator` through a reviewed maintenance job that temporarily disables the trigger *for that statement*. That job is itself audited, and `ip` is excluded from the hash input for that reason. Old partitions are detached, archived to object-locked storage, then dropped.

### 5.11 Integration and agents

```sql
CREATE SCHEMA integration;

CREATE TABLE integration.webhooks (
  id            uuid   PRIMARY KEY,
  workspace_id  uuid   NOT NULL,
  channel_id    uuid   NOT NULL,
  direction     text NOT NULL CHECK (direction IN ('incoming','outgoing')),
  url           text,                           -- outgoing target
  secret_ct     bytea NOT NULL,                 -- HMAC signing secret (encrypted)
  secret_nonce  bytea NOT NULL,
  key_id        uuid   NOT NULL,
  created_by    uuid   NOT NULL,
  created_at    timestamptz NOT NULL DEFAULT now(),
  disabled_at   timestamptz
);

CREATE TABLE integration.api_tokens (           -- bots and agents authenticate with these
  id            uuid   PRIMARY KEY,
  principal_id  uuid   NOT NULL,                -- bot or agent principal
  token_hash    bytea NOT NULL UNIQUE,
  scopes        text[] NOT NULL,
  created_by    uuid   NOT NULL,
  created_at    timestamptz NOT NULL DEFAULT now(),
  expires_at    timestamptz,
  revoked_at    timestamptz
);

CREATE TABLE integration.agent_grants (         -- Phase 19
  id             uuid   PRIMARY KEY,
  agent_id       uuid   NOT NULL,               -- principal kind = agent
  grantor_id     uuid   NOT NULL,               -- the human
  workspace_id   uuid   NOT NULL,
  scopes         text[] NOT NULL,               -- 'messages:read','messages:write',…
  approval_rules jsonb NOT NULL DEFAULT '{}'::jsonb, -- which actions need human approval
  created_at     timestamptz NOT NULL DEFAULT now(),
  expires_at     timestamptz NOT NULL,
  revoked_at     timestamptz
);
CREATE INDEX agent_grants_active ON integration.agent_grants (agent_id, workspace_id) WHERE revoked_at IS NULL;

CREATE TABLE integration.approvals (
  id            uuid   PRIMARY KEY,
  grant_id      uuid   NOT NULL REFERENCES integration.agent_grants(id),
  command       bytea  NOT NULL,                -- the pending protobuf Command
  summary       text   NOT NULL,                -- human-readable ("Delete 40 messages in #ops")
  status        text   NOT NULL CHECK (status IN ('pending','approved','denied','expired')),
  decided_by    uuid  ,
  created_at    timestamptz NOT NULL DEFAULT now(),
  decided_at    timestamptz,
  expires_at    timestamptz NOT NULL
);
```

### 5.12 Outbox, consumer cursors, inbox, idempotency and jobs (one copy each, ADR 033)

```sql
CREATE SCHEMA infra;

-- The one transactional outbox (ADRs 032, 033). Written in the same transaction as the change.
-- Built in slice 2.5 (modules/infra/migrations/0002_outbox.sql, 2026-12-07), with consumer_cursors and inbox.
CREATE TABLE infra.outbox (
  id            uuid   PRIMARY KEY DEFAULT uuidv7(),   -- = event_id (= Nats-Msg-Id once JetStream is used)
  txid          xid8   NOT NULL DEFAULT pg_current_xact_id(),  -- writing transaction: commit-visibility order
  aggregate_id  uuid   NOT NULL,                      -- channel_id, workspace_id, principal_id…
  aggregate_seq bigint,                               -- the aggregate's own order: channel seq for messaging events
  subject       text   NOT NULL,                      -- 'evt.messaging.message_created'
  payload       bytea  NOT NULL,                      -- protobuf EventEnvelope (content stays ciphertext)
  created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX outbox_by_txid ON infra.outbox (txid, id);

-- One row per consumer behind the EventBus port: search indexer, notifications, audit, …
CREATE TABLE infra.consumer_cursors (
  consumer      text PRIMARY KEY,
  txid          xid8 NOT NULL DEFAULT '0',            -- position: last (txid, id) handled
  event_id      uuid NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
  watermark_at  timestamptz,                          -- created_at of the last event handled (catch-up start, §9.5)
  updated_at    timestamptz NOT NULL DEFAULT now()
);

-- Consumer de-duplication for JetStream consumers (from slice 12.2). Outbox consumers don't need it:
-- they commit their cursor in the same transaction as their own writes.
CREATE TABLE infra.inbox (
  consumer     text NOT NULL,
  event_id     uuid NOT NULL,
  processed_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (consumer, event_id)
);

-- Follow-up of 12.2 (modules/infra/migrations/0003_backfills.sql, 2026-12-08): JetStream consumers'
-- watermarks (kept apart from consumer_cursors, whose rows hold back the outbox prune) and resumable
-- backfills run as chains of durable jobs (the search catch-up and reindex, §9.5).
CREATE TABLE infra.watermarks (
  consumer      text PRIMARY KEY,
  watermark_at  timestamptz NOT NULL,                 -- the newest event it applied (occurred_at); only raised
  updated_at    timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE infra.backfills (
  name          text PRIMARY KEY,                     -- 'search.reindex', 'search.catch_up'
  pass          uuid NOT NULL,                        -- this run; a job of another pass does nothing
  step          integer NOT NULL DEFAULT 0,           -- the step whose job may run; handed over with the next job's enqueue
  state         jsonb NOT NULL DEFAULT '{}'::jsonb,   -- the walker's cursor and bounds (ids, seqs, times; no content), <= 2 KB
  done          bigint NOT NULL DEFAULT 0,
  started_at    timestamptz NOT NULL DEFAULT now(),
  updated_at    timestamptz NOT NULL DEFAULT now(),
  finished_at   timestamptz
);

-- Command idempotency (24 h). Inserted FIRST in the command's transaction (§5.5).
CREATE TABLE infra.idempotency (
  principal_id  uuid   NOT NULL,
  key           uuid   NOT NULL,
  command       text   NOT NULL,
  channel_id    uuid,                                 -- message.send: the stored result is this message
  message_id    uuid,
  result        bytea,                                -- other commands: serialised Reply
  created_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, key)
);
-- O7 (0004_sent_by_message.sql): a person's own messages read back name
-- their sends' keys, read by (person, message ids) on the sends' rows.
CREATE INDEX idempotency_sent ON infra.idempotency (principal_id, message_id)
  WHERE message_id IS NOT NULL;

-- ── jobs: our own durable job queue (slice 2.7, 2026-12-07; modules/jobs/migrations/0001_jobs.sql) ──
-- Enqueued in the caller's transaction; claimed FOR UPDATE SKIP LOCKED;
-- leases and a rescue; retries with backoff; cron; unique jobs; pruned.
CREATE SCHEMA jobs;

CREATE TABLE jobs.jobs (
  id            uuid        PRIMARY KEY,                -- UUIDv7: insert order
  queue         text        NOT NULL,                   -- 'default', …
  kind          text        NOT NULL,                   -- 'jobs.heartbeat', …: which handler
  args          jsonb       NOT NULL DEFAULT '{}'::jsonb CHECK (pg_column_size(args) <= 4096),
                                                        -- IDs only: never plaintext user content
  state         text        NOT NULL DEFAULT 'available'
                            CHECK (state IN ('available','running','completed','discarded','cancelled')),
  priority      smallint    NOT NULL DEFAULT 0,         -- lower runs first
  run_at        timestamptz NOT NULL DEFAULT now(),     -- not before (backoff, a scheduled send)
  attempt       integer     NOT NULL DEFAULT 0,         -- attempts begun
  max_attempts  integer     NOT NULL CHECK (max_attempts >= 1),
  unique_key    text,                                   -- one pending job per (kind, key)
  locked_until  timestamptz,                            -- running: its lease (30 s, extended every 10 s)
  locked_by     text,                                   -- running: the node ("host:pid")
  last_error    text,
  inserted_at   timestamptz NOT NULL DEFAULT now(),
  attempted_at  timestamptz,
  finished_at   timestamptz,                            -- completed, discarded or cancelled
  CHECK ((state = 'running') = (locked_until IS NOT NULL)),
  CHECK ((state IN ('completed','discarded','cancelled')) = (finished_at IS NOT NULL))
);
CREATE INDEX jobs_ready    ON jobs.jobs (queue, priority, run_at, id) WHERE state = 'available';  -- the claim
CREATE INDEX jobs_running  ON jobs.jobs (locked_until) WHERE state = 'running';                    -- the rescue
CREATE UNIQUE INDEX jobs_unique ON jobs.jobs (kind, unique_key)
  WHERE unique_key IS NOT NULL AND state IN ('available','running');                               -- unique jobs
CREATE INDEX jobs_finished ON jobs.jobs (finished_at)
  WHERE state IN ('completed','discarded','cancelled');                                            -- the prune

CREATE TABLE jobs.errors (                      -- each failed attempt (`kizuna jobs show`)
  job_id   uuid        NOT NULL REFERENCES jobs.jobs (id) ON DELETE CASCADE,
  attempt  integer     NOT NULL,
  at       timestamptz NOT NULL DEFAULT now(),
  error    text        NOT NULL,                -- at most 2,000 characters
  PRIMARY KEY (job_id, attempt)
);

CREATE TABLE jobs.cron (                        -- recurring jobs: when each is next due
  name     text        PRIMARY KEY,             -- the guarded UPDATE … WHERE next_at <= now() picks one node
  next_at  timestamptz NOT NULL
);
-- Not built: pause/resume and cluster-wide concurrency per queue (clustering, 15.5).
```

**Reading the outbox** (each consumer through the `EventBus` port, with its own cursor; ADR 032):

```sql
WITH snap AS (SELECT pg_current_snapshot() AS s),
elsewhere AS (            -- running transactions known to be another database's
  SELECT backend_xid AS xid FROM pg_stat_activity
   WHERE backend_xid IS NOT NULL AND datid IS NOT NULL
     AND datid <> (SELECT oid FROM pg_database WHERE datname = current_database())
  UNION ALL
  SELECT transaction FROM pg_prepared_xacts WHERE database <> current_database()
),
horizon AS (              -- the oldest running transaction that could be ours
  SELECT least(pg_snapshot_xmax(s),
               (SELECT x FROM pg_snapshot_xip(s) x
                 WHERE NOT EXISTS (SELECT 1 FROM elsewhere e WHERE e.xid = x::xid)
                 ORDER BY x LIMIT 1)) AS h
    FROM snap
)
SELECT id, txid, aggregate_id, aggregate_seq, subject, payload, created_at
  FROM infra.outbox
 WHERE (txid, id) > ($cursor_txid, $cursor_event_id)
   AND txid < (SELECT h FROM horizon)
 ORDER BY txid, id
 LIMIT 500;
```

- **Order: relayed by commit visibility, not by id.** A UUIDv7 `id` is fixed at insert, but transactions commit in a different order, so a cursor on `id` (or on a plain sequence) could step past a row whose transaction commits later and miss it for good. Instead a consumer reads only rows whose transaction id is below the oldest transaction still running that could write this outbox, so no row can appear behind the cursor afterwards. A long transaction in this database delays delivery but never loses an event; `idle_in_transaction_session_timeout` and `statement_timeout` bound the delay.
- **Other databases on the same server hold nothing back** (follow-up of 2.5, 2026-12-08; dev's Postgres is shared). The snapshot's xmin is cluster-wide, so the horizon is computed from the snapshot's running list instead: a running id is passed over only when it is *positively* another database's (a `pg_stat_activity` row with that exact `backend_xid` and another `datid`, or a `pg_prepared_xacts` row with that `transaction` and another database). Anything not found counts as ours: a backend still starting, one ended meanwhile (an ended id belongs to no backend), a prepared transaction or a backend the role can't see. Why nothing is skipped: below `xmax`, an id not in the running list has finished (its rows are visible now or never); a running id below the horizon is another database's, and a transaction writes only the database its backend is connected to (a backend never changes database; an id belongs to one backend). `datid` and `backend_xid` are shown to every role (Postgres 18 sets them before its permission check), so no extra grant is needed; if they weren't, this would only fall back to waiting.
- **Order within an aggregate** comes from the aggregate's own sequence, not from the outbox: messaging events carry the channel `seq` in `aggregate_seq`, and consumers that care (the search indexer uses it as the document version) apply by it. The `txid` order is not commit order between two transactions, so nothing depends on it beyond "nothing is skipped". Permission changes use their own per-workspace sequence (§5.3).
- **Consumers** commit their cursor in the same transaction as their own Postgres writes (exactly-once for projections), or after an idempotent external write (OpenSearch document version, webhook id).
- **Wake-up:** on one node the writer wakes the consumers in process after `COMMIT`; there is no `NOTIFY` on the hot path. Each consumer also polls once per second (one indexed query per second when idle), which also covers writes from other nodes once clustered.
- **Pruning:** the hourly maintenance job deletes rows behind the slowest cursor. A consumer that falls more than 15 minutes behind alerts (estimate; tune with loadgen); a stuck consumer can be reset and its projection rebuilt (§9.5).
- **JetStream** (from 12.2 or clustering) is one more consumer: a relay that publishes each row with `Nats-Msg-Id = id` (JetStream's de-dup window drops republished duplicates after a crash) and then advances its cursor.

## 6. Access patterns and indexes

| # | Access pattern | Query shape | Served by | p99 target |
|---|---|---|---|---|
| 1 | Session auth (every connect) | `sessions WHERE token_hash = $1` | unique index + 30 s in-memory cache | < 1 ms |
| 2 | Login (after the OIDC code exchange with ZITADEL) | `external_identities WHERE issuer = $1 AND subject = $2`; first login inserts principal + mapping (§5.2) | PK | < 2 ms in Postgres; ID-token check against cached JWKS. No password hashing in kizuna |
| 3 | Sidebar bootstrap | channels by workspace + `channel_heads` by IDs + `read_states` by principal + the member's `joined_at` | `channels_sidebar`, PKs | < 20 ms |
| 4 | Unread computation | `channel_heads.last_message_seq > read_states.last_read_seq`; no row → `uuid_extract_timestamp(last_message_id) > joined_at` (§5.6) | in memory (heads cached per node) | < 1 ms |
| 4a | Broad-mention count (`@everyone` / `@role`), only where `last_broad_mention_seq > last_read_seq` | `messages WHERE channel_id=$1 AND seq > $2 AND (mention_everyone OR cardinality(mention_role_ids) > 0) AND (mention_everyone OR mention_role_ids && $3)` (the index's predicate repeated, so the planner can use it) | `messages_broad_mentions` (partial) | < 3 ms per channel |
| 5 | **History page** | `messages WHERE channel_id=$1 AND seq < $2 ORDER BY seq DESC LIMIT 50`, then its keys (#16) and thread summaries (`channel_heads WHERE channel_id = ANY($thread_ids)`) | PK `(channel_id, seq)` in one hash partition | < 5 ms (+ one Transit batch call on a KeyCache miss) |
| 6 | Jump to message | `(channel_id, id)` → `seq`, then two `seq` ranges around it | `UNIQUE (channel_id, id)` + PK | < 8 ms |
| 6a | **Quotes** (7.2): the originals a page's (or a resync's) replies quote that aren't in it | `unnest($channels, $ids) JOIN messages ON (channel_id, id)`, one statement per page; their keys join the page's one key load (#16). A send reads its reply's original in its own statement (the existence check), so delivery adds no read | `UNIQUE (channel_id, id)` | < 2 ms |
| 7 | **Resync** (2.4: one statement for every open channel) | heads `channel_heads WHERE channel_id = ANY($1)`, then `unnest(cursors) CROSS JOIN LATERAL (channel_events WHERE channel_id = c AND seq > after ORDER BY seq LIMIT 121) LEFT JOIN messages USING (channel_id, seq)`, in one REPEATABLE READ READ ONLY snapshot; keys of every message in one load (#16) | PK of each (per partition) | < 5 ms + 1 ms per open channel |
| 8 | Thread list | `channels WHERE parent_id=$1 AND kind='thread' ORDER BY id DESC` + their `channel_heads` (reply count, last reply) | `channels_threads`, PK | < 5 ms |
| 9 | Reactions who-list | `reactions WHERE channel_id=$1 AND message_id=$2 AND emoji=$3` | PK prefix | < 3 ms |
| 10 | Member list page | `members WHERE workspace_id=$1 AND status='active' ORDER BY joined_at LIMIT 100` | `members_active_by_ws` | < 10 ms |
| 10a | **Member search** (7.4: the `@` picker) | directory: the workspace's active members (ids); identity: `principals JOIN profiles WHERE id = ANY($ids)` and the name prefix (`lower(display_name) LIKE 'q%' OR … LIKE '% q%' OR username LIKE 'q%'`), sorted by name, `OFFSET/LIMIT` with `count(*)`; access: `member_roles WHERE workspace_id=$1 AND principal_id = ANY($page)` | `members_active_by_ws`, PKs | < 10 ms up to a few thousand members; at the design point typeahead uses `kizuna-people-v1` (§9) |
| 11 | Permission check | decision cache per (principal, channel); a miss calls SpiceDB `CheckPermission` (`at_least_as_fresh` the stored ZedToken) | process memory / SpiceDB | not on the per-message path |
| 12 | Inbox | `notifications WHERE principal_id=$1 ORDER BY id DESC LIMIT 50` | PK | < 5 ms |
| 13 | DSR export / erasure scan | `messages WHERE author_id=$1` (batched by id) | `messages_by_author` | batch job |
| 14 | Audit viewer | `audit.events WHERE workspace_id=$1 AND occurred_at BETWEEN …` | `audit_by_ws` | < 50 ms |
| 15 | Channel files (11.4, built) | `attachments WHERE channel_id=$1 AND state='ready' AND message_id IS NOT NULL AND preview_of IS NULL [AND id < $cursor] [AND type kind] ORDER BY id DESC LIMIT 51`, the preview joined | `attachments_by_channel` | < 10 ms |
| 16 | Keys for a history page | `crypto.data_keys WHERE id = ANY($1)` | PK | < 2 ms |
| 17 | Outbox read (per consumer) | `infra.outbox WHERE (txid, id) > $cursor AND txid < horizon ORDER BY txid, id LIMIT 500` (the horizon: the oldest running transaction not known to be another database's, read from `pg_stat_activity` and `pg_prepared_xacts`) | `outbox_by_txid` | < 5 ms |
| 18 | Relationships of one workspace (nightly reconcile, `rebuild_spicedb`) | `members`, `member_roles`, `workspace_grants`, `channel_access`, `bans`, `timeouts`, `channel_mutes` by workspace | indexes by workspace | batch job |

At the design point every query goes to the single Postgres instance. *(Growth: reads that tolerate staleness (5, 6, 8, 10, 12, 15) move to read replicas when replica replay LSN ≥ the session's last-write LSN, which preserves read-your-writes.)*

---

## 6.1 PostgreSQL 18 features we rely on

All of these were verified against the local **PostgreSQL 18.7** (Postgres.app) in a rolled-back transaction.

| PG18 feature | Where we use it | Benefit |
|---|---|---|
| **`uuidv7()`** + `uuid_extract_timestamp()` (IMMUTABLE) | All primary keys (§3); `notifications` partition bounds and retention cut-offs via `uuidv7_floor()` | Time-ordered keys with no ID service; creation time is free |
| **Virtual generated columns** (the new default) | `messages.created_at` from `id` | Zero storage on the largest table |
| **`RETURNING old.* / new.*`** | Message edits write their revision in one statement | Fewer round trips, atomic history |
| **Temporal keys `WITHOUT OVERLAPS`** (+ `btree_gist`) | `access.bans`, `access.timeouts` | Moderation history kept; overlapping sanctions rejected by the DB |
| **B-tree skip scan** | `channel_access (channel_id, rule, subject_kind, subject_id)` serves lookups by `(channel_id, subject_id)`; `audit_by_target (target_kind, target_id, …)` serves lookups by `target_id` | Fewer indexes, so less RAM and write cost on a 2 GB box |
| **Asynchronous I/O** (`io_method = worker`, the default) | Sequential scans, vacuum and bitmap scans: retention sweeps, rebuild jobs, autovacuum | Faster background work on the same core. `io_uring` only on Linux builds with liburing (not needed at 1 vCPU) |
| **Data checksums on by default** (`initdb`) | Whole cluster; pgBackRest verifies page checksums during backup | Silent corruption is detected (an integrity control for SOC 2 / HIPAA) |
| **`NOT NULL … NOT VALID`** | Online migrations (§13) | Add NOT NULL without a long table lock, `VALIDATE` later |
| **`pg_upgrade` keeps planner statistics** | Future major upgrades (19+) | No slow post-upgrade `ANALYZE` window |
| **MD5 deprecated** | `password_encryption = scram-sha-256`; static SCRAM credentials read at boot (dynamic credentials deferred, ADR 034) | Stronger DB credentials |
| **`pg_stat_io`** (now including WAL) and `EXPLAIN` with `BUFFERS` by default | OpenObserve **Database** dashboard (sampled by `kizuna`); slow-query analysis | I/O visibility without extra tools |

Not used: PG18's OAuth authentication (people sign in to kizuna through ZITADEL, never to Postgres; the app uses one static SCRAM role).

## 7. Partitioning, maintenance and tuning

| Table | Strategy | Granularity | Retention mechanics |
|---|---|---|---|
| `messaging.messages` | HASH (`channel_id`) | 16 partitions, created once by the migration | per-workspace and per-channel policies → batched delete jobs (§11.3) |
| `messaging.channel_events` | RANGE (`created_at`) + DEFAULT | daily | **drop partitions older than 7 days** |
| `readstate.notifications` | RANGE (`id`) + DEFAULT | monthly | drop after 90 days |
| `audit.events` | RANGE (`occurred_at`) + DEFAULT | monthly | 6 years (configurable) → detach → archive to WORM → drop |
| `messaging.message_revisions`, `messaging.reactions`, `readstate.read_states` | **not partitioned** | n/a | follow message retention / n/a |
| `jobs.jobs` (+ `jobs.errors`) | **not partitioned** | n/a | completed and cancelled jobs pruned after 7 days, discarded after 30 (hourly, batches of 1,000, by the jobs upkeep) |

- **DEFAULT partitions.** Every range-partitioned table has a DEFAULT partition, so an insert never fails because the maintenance job stalled. A row in a DEFAULT partition **alerts** (it means partitions were not created in time), and the job moves such rows out before it creates the matching partition (Postgres refuses to attach a partition whose range already has rows in DEFAULT). Hash-partitioned `messages` needs no DEFAULT: all 16 partitions always exist.
- **Not partitioned:** `read_states`, `reactions` and `message_revisions`. They are narrow or follow message retention, and partitioning them added maintenance and planning cost for no gain at this size. Revisit only with measured bloat or vacuum problems.
- **Maintenance job** (`maintenance` queue, cron hourly) creates range partitions 3 months ahead (daily ones 14 days ahead), drops expired ones, checks the DEFAULT partitions, prunes `infra.idempotency` (> 24 h), `infra.outbox` (behind the slowest cursor), `infra.inbox` (> 7 days), and refreshes statistics on new partitions.
- **Hot tables** (`channel_heads`, `read_states`) use `fillfactor 70`, `autovacuum_vacuum_scale_factor = 0.01` and `autovacuum_vacuum_cost_limit` raised, so updates stay HOT and bloat stays low.
- **Server settings for the design point (1 vCPU / 2 GB, Postgres ≈ 450 MB budget)** in `deploy/postgresql.small.conf`:

  ```ini
  shared_buffers = 256MB
  effective_cache_size = 768MB
  work_mem = 4MB
  maintenance_work_mem = 64MB
  max_connections = 40              # budget below; no PgBouncer needed on one node
  max_worker_processes = 2
  max_parallel_workers_per_gather = 0   # one core: parallel query only adds overhead
  synchronous_commit = on           # ack = fsync'd WAL
  wal_compression = zstd
  wal_level = replica
  archive_mode = on
  archive_command = 'pgbackrest --stanza=kizuna archive-push %p'   # pushes to every configured repo (§11.1)
  archive_timeout = 60              # RPO ≤ 60 s for total disk loss
  checkpoint_timeout = 15min
  max_wal_size = 1GB
  random_page_cost = 1.1            # SSD
  autovacuum_max_workers = 2
  shared_preload_libraries = 'pg_stat_statements'
  track_io_timing = on
  io_method = worker                # PG18 async I/O (default); io_uring only on Linux + liburing
  io_workers = 2                    # default 3; 2 is enough on one core
  password_encryption = scram-sha-256
  # track_commit_timestamp stays off: SpiceDB's Watch needs it on SpiceDB's own Postgres (on Dokploy), not here
  ```

  *Growth:* add `synchronous_standby_names = 'ANY 1 (standby_a)'` for RPO 0, and PgBouncer only once several app nodes share a database.
- **Pools** (ADR 033): one runtime role, two `sqlx` pools. The **request pool** (gateway commands, sends, history) has 12 connections; the **background pool** (event consumers, the authz relay, job workers, maintenance) has 6, so a slow job can never take the connections a send needs. Each pool has an acquire timeout and a circuit breaker (Architecture §8). Sizes are estimates for one shared vCPU, where more than a few active connections only queue on the CPU; tune them with `loadgen` (6.1).
- **Connection budget** (`max_connections = 40`):

  | Use | Connections |
  |---|---|
  | Request pool | 12 |
  | Background pool (includes the job workers; they hold no listener) | 6 |
  | Migrations (pre-deploy job, transient) | 1 |
  | pgBackRest (`backup`; `archive-push` does not hold a connection) | 2 |
  | Human and tool readers (`psql`, audit and compliance readers) | 4 |
  | `superuser_reserved_connections` (default) | 3 |
  | Spare | 12 |
  | **Total** | **40** |

- **Driver:** `sqlx` everywhere (compile-time-checked SQL, built-in pool and migrations). `tokio-postgres` (rust-postgres) is faster for raw throughput thanks to automatic pipelining; if Phase 6 profiling shows the send path is the bottleneck, only the messaging module switches, behind its `MessageStore` port.
- **Round trips:** a send is `BEGIN`, one CTE statement, `COMMIT` (§5.5). Read-state updates are coalesced per session (1–2 s).

---

## 8. Capacity and growth

| Assumption | Value |
|---|---|
| Messages / DAU / day | 40 |
| Average message row (ciphertext + metadata + index share) | ≈ 0.4 KB (estimate; **to remeasure with loadgen**) |
| Peak-to-average | 10× |

**Write amplification per message** (all estimates, **to remeasure with `loadgen` in 6.1**). The ciphertext is written twice, plus a log row, an idempotency row and a head update (slice 2.4 dropped the third copy: a `created` event points at its message row instead of carrying it):

| Copy | Size (estimate) | Lives |
|---|---|---|
| `messages` row (+ 3 indexes) | ≈ 0.4 KB | per retention policy |
| `channel_events` row (no payload for `created`) | ≈ 0.07 KB | 7 days |
| `infra.outbox` payload (ciphertext again) | ≈ 0.3–0.4 KB | until the slowest consumer passes it (seconds) |
| `infra.idempotency` row | ≈ 0.1 KB | 24 h |
| `channel_heads` update (HOT) | ≈ 0.1 KB of WAL | n/a |

Steady-state disk is dominated by `messages`, plus about 7 days of `channel_events` (≈ 2–6 GB at the design point, estimate). WAL, and therefore the WAL archive and backups (§11.1), carries every copy: roughly 1.5–2 KB of WAL per message including full-page writes (estimate).

**At the design point (1 vCPU / 2 GB):**

| Metric | 20k DAU | 50k DAU (upper end for one small box) |
|---|---|---|
| Concurrent connections (≈ 20–25 % of DAU) | ~5k | ~10k |
| Messages / day | 0.8 M | 2 M |
| Avg / peak writes per second | ~9 / ~90 | ~23 / ~230 (well under the 1,000 msgs/s target) |
| Message storage growth | ~320 MB / day · ~115 GB / year | ~0.8 GB / day · ~290 GB / year |
| Postgres working set | fits in `shared_buffers` + page cache (recent rows of active channels) | recent rows of active channels hot; older pages stay on disk |

On one box the first limit you hit is **disk**, not CPU. Retention policies, attachment storage in SeaweedFS (not on the node), and a 100 GB+ volume keep this comfortable. Throughput has roughly 4× headroom.

**Growth reference (for when the stages in Architecture §12.5 are needed):**

| Metric | 1 M DAU | 10 M DAU |
|---|---|---|
| Messages / day | 40 M | 400 M |
| Avg / peak writes per second | ~460 / ~4.6 k | ~4.6 k / ~46 k |
| Message storage growth | ~16 GB / day · ~6 TB / year | ~160 GB / day · ~58 TB / year |
| Storage stage | 4 (messaging on its own cluster) | 5 (Citus, distributed by `channel_id`) |

**Triggers to move a stage:** CPU > 70 % sustained; RAM budget exceeded; disk > 70 %; sustained write IOPS > 60 % of provisioned; p99 history query > 20 ms.

**Path to sharding:** **Citus 14** (AGPL-3.0; supports Postgres 18). `messages`, `channel_events`, `reactions` and the other per-channel tables become distributed tables with `channel_id` as the distribution column, all co-located, so every history read and write for a channel hits one worker and stays plain SQL. Workspace-wide tables (`directory`, `identity`) stay on the coordinator as reference or local tables. Shards rebalance online with `citus_rebalance_start()`. The `MessageStore` port already takes `channel_id` on every call, so the app does not change. Fallbacks, if Citus ever stops fitting: an app-level shard map `channel_id → messaging cluster` in `directory` with a durable `migrate_channel` job (copy, verify, flip the entry with a version bump, delete), or **Apache Cassandra** (Apache-2.0) for `messages` / `channel_events` / `reactions` only, keyed `((channel_id, bucket), id)`.

---

## 9. Data engineering: the event pipeline

### 9.1 Event envelope (proto)

```proto
message EventEnvelope {
  bytes   event_id      = 1;   // UUIDv7 (16 bytes); = outbox.id = Nats-Msg-Id
  string  type          = 2;   // "messaging.MessageCreated"
  uint32  version       = 3;   // schema version of payload
  google.protobuf.Timestamp occurred_at = 4;
  string  context       = 5;   // owning bounded context
  bytes   aggregate_id  = 6;   // UUIDv7: channel_id, workspace_id, principal_id…
  bytes   workspace_id  = 7;   // UUIDv7
  bytes   actor_id      = 8;   // UUIDv7
  bytes   on_behalf_of  = 9;   // agents (UUIDv7)
  DataClass data_class  = 10;  // PUBLIC · INTERNAL · CONFIDENTIAL · RESTRICTED · REGULATED
  bytes   trace_parent  = 11;
  bytes   payload       = 12;  // the typed event; user content inside is CIPHERTEXT + key_id
  uint64  aggregate_seq = 13;  // = outbox.aggregate_seq: channel seq for messaging events, 0 if none
}
```

**Rule:** events carry IDs and ciphertext, never plaintext user content. A consumer that needs plaintext (the search indexer) must hold decrypt rights through the KeyCache, and that access is audited. `data_class` lets generic consumers, such as analytics, drop anything above `INTERNAL`.

### 9.2 Streams and subjects

**Built in slice 2.5 (2026-12-07; docs/02 §9.47):** the relay publishes `infra.outbox` to the `EVT_*` streams and `DLQ` below (made at its first run); `AUDIT` and `OPS` come with their slices. `EVT_MESSAGING` starts at **1 GiB**, not 8 GB, because the deployed NATS has `max_file_store: 2GB`; raise both together from measured volume. The envelope (`kizuna-contract-events`) carries `occurred_at_ms` (int64) for `occurred_at` and `trace_parent` as the W3C text, since contracts use no well-known types.

| JetStream stream | Subjects | Retention (age / max bytes at design point) | Replicas (single node → cluster) | Main consumers |
|---|---|---|---|---|
| `EVT_IDENTITY` | `evt.identity.>` | 30 days / 64 MB | 1 → 3 | directory, compliance, audit, realtime |
| `EVT_DIRECTORY` | `evt.directory.>` | 30 days / 64 MB | 1 → 3 | access, conversation, messaging projections, search, realtime |
| `EVT_ACCESS` | `evt.access.>` | 30 days / 64 MB | 1 → 3 | search (ACL cache), audit. Permission decisions are invalidated by SpiceDB Watch and local revocations, not by this stream |
| `EVT_CONVERSATION` | `evt.conversation.>` | 30 days / 64 MB | 1 → 3 | messaging projection, access, search |
| `EVT_MESSAGING` | `evt.messaging.p{0..63}.>` | 7 days / **8 GB** (see below) | 1 → 3 | **search indexer (OpenSearch)**, notify, compliance, analytics |
| `EVT_MEDIA` | `evt.media.>` | 7 days / 64 MB | 1 → 3 | messaging (attachment ready), search |
| `AUDIT` | `audit.>` | work queue (until acked) / 256 MB | 1 → 3 | AuditWriter × 16 chain streams |
| `OPS` | `ops.>` | 1 hour / 16 MB (memory) | 1 | `kizuna ops` CLI, metrics |
| `DLQ` | `dlq.{consumer}.>` | 30 days / 64 MB | 1 → 3 | `kizuna dlq ls` / `kizuna dlq replay`, OpenObserve alerts |

**Replays to one consumer** (follow-up of 2.5, 2026-12-08): `kizuna dlq replay` publishes a dead letter on `rpl.{consumer}.{subject}`. Each `EVT_*` stream also keeps `rpl.*.{its subjects}` (`rpl.*.evt.messaging.>`), and each durable consumer's filter takes `rpl.{name}.{subject}` for each subject it reads, so only the consumer that failed the event gets it again, under its original subject. Consumer names are one subject token (letters, digits, `_`, `-`).

File storage for every stream except `OPS`. Discard policy is `old` for event streams and `new` (reject + alert) for `AUDIT`, so audit events are never silently dropped. Messaging subjects carry a **partition token** `p = hash(channel_id) % 64`, so consumers scale out while keeping per-channel ordering.

**Sizing `EVT_MESSAGING`.** At the design volume (up to 2 M messages a day, plus edits, reactions and pins) with ciphertext payloads of about 0.4 KB, the stream takes roughly 1 GB a day (estimate), so a 1 GB cap would hold about one day, not seven. Set `max_bytes` from the measured daily volume × 7 days + 15 % (8 GB at 50k DAU, estimate) on the app node's disk, and still never rely on the stream alone:
- The search indexer keeps a **watermark** (`infra.consumer_cursors.watermark_at` for the `search` consumer: the newest event it has applied).
- A durable `search_catch_up` job re-indexes from Postgres since the watermark (§9.5), so a consumer that fell behind the stream's retention leaves no silent holes.
- **Alert when indexer lag nears retention:** lag > 50 % of the stream's age limit, or the oldest unacked message within 10 % of `max_bytes` being discarded.

**Core NATS subjects** (not persisted; from clustering, in-process on one node): `rt.ch.{channel_id}` · `rt.ws.{workspace_id}.activity` · `rt.user.{principal_id}` · `rt.presence.{workspace_id}.{shard}` · `cmd.node.{node_id}` (request/reply) · `cache.inval.{kind}`.

**KV buckets** (from clustering): `kizuna_nodes` (membership, TTL 5 s) · `kizuna_config` · `kizuna_flags`. No ownership leases: Postgres sequences each channel (ADR 031).

### 9.3 Delivery semantics

| Hop | Guarantee | How |
|---|---|---|
| DB change → outbox | atomic | same transaction |
| Outbox → consumer (before JetStream) | effectively once, nothing skipped | cursor per consumer, read by commit visibility (§5.12); cursor committed with the consumer's own writes |
| Outbox → JetStream (from 12.2) | at-least-once, effectively once | publish ack before the relay's cursor advances + `Nats-Msg-Id` de-dup window |
| JetStream → consumer | at-least-once, ordered per partition | durable pull consumers, explicit ack, `max_deliver = 10` |
| Consumer → Postgres projection | effectively once | `inbox` row in the **same transaction** as the projection update |
| Consumer → OpenSearch / webhook / push | effectively once | idempotent by `event_id` (document id = message id; versioned updates) |
| Poison event | isolated | JetStream: after `max_deliver` → `DLQ` + alert. Outbox consumer: after 10 attempts the event is copied to `jobs.dead_letters` + alert. The consumer moves on |
| Realtime fan-out (in process; core NATS once clustered) | best effort | gaps repaired by `channel_seq` resync and head seqs in the heartbeat (ADR 035) |

### 9.4 Schema evolution

- Protobuf only, so changes are additive. `buf breaking` runs in CI against `main` from the first tester build (ADR 035).
- A breaking change means a new event `type` or `version`. Producers dual-publish during migration, and consumers keep **upcasters** (old version → current struct).
- `cargo xtask event-catalog` generates a catalogue (event, owner, data class, consumers, retention) into `docs/events.md`. That catalogue is our **data contract** register.

### 9.5 Replay and backfill

- **Within retention:** reset a consumer's cursor (outbox) or a durable consumer (JetStream) to a position or time and re-run it. Inbox de-dup and idempotent handlers make this safe.
- **Search catch-up since the watermark:** the `search_catch_up` job reads `messaging.channel_events` from the watermark (minus a safety margin) forward, which covers creates, edits and deletes for up to 7 days, and re-indexes the touched messages from `messages` (document version = `seq` of the change, so replays never overwrite newer data). A gap older than 7 days needs the full reindex below.
- **Beyond retention:** the `rebuild_projection` durable job scans the source tables in Postgres (the truth) and regenerates the projection. Search full rebuild and analytics backfill use it; `rebuild_spicedb` (§10.3) is the same idea for permissions.
- Rebuilds run on the `maintenance` queue with rate limits, so they never starve live traffic.
- **Built (follow-up of 12.2, 2026-12-08; Architecture §9.48):** the watermark is `infra.watermarks` (not `consumer_cursors.watermark_at`: a cursor row there would hold back the outbox prune), saved by the indexer every 5 s. The `search.catch_up` job reads the event log by `(created_at, channel_id, seq)` in 10-minute windows (the log has a BRIN index, no btree) and re-indexes each touched message at the seq of its latest change seen. It is started by the indexer's watch when `EVT_MESSAGING`'s oldest event is newer than the watermark (or than what the last catch-up reached), not on a timer. The full rebuild is `search.reindex` (`kizuna search reindex`), walking `messaging.messages` by `(channel_id, seq)` with each channel's `last_seq` from the same snapshot as the version. Both run as chains of short steps on the `maintenance` queue (concurrency 1, at most 100 messages a second by default, resting as long as each page took), resumable through `infra.backfills`.

---

## 10. Derived data, analytics and data quality

### 10.1 Projections owned by each context

| Projection | Owner | Built from | Purpose |
|---|---|---|---|
| channel → workspace / kind / private (in-process cache) | messaging | `conversation.channels`, read directly (ADR 033); invalidated by `conversation` events | route sends without a query |
| SpiceDB relationships | access (authz relay) | `access.authz_outbox` (§5.3); repaired by the nightly reconcile | permission checks, `LookupResources` |
| decision cache per (principal, channel) | gateway | SpiceDB `CheckPermission`; invalidated by Watch and local revocations | no SpiceDB call per message |
| principal display cache | gateway | `identity` events | render names and avatars in events without lookups |
| OpenSearch indices | search | `EVT_MESSAGING`, `EVT_MEDIA`, `EVT_DIRECTORY` (outbox subjects until JetStream) | full-text search, people and channel typeahead |
| notification inbox, direct mention counts | readstate | `messaging` events | mentions and replies (`@everyone` / `@role` are computed on read, §5.6) |
| `messaging.workspace_activity_daily` | messaging | the channel event log, counted in settled steps (4.6) | Overview's "Messages this week" (no content, no consent needed: a count shown to the workspace's admins) |

### 10.2 Analytics (Phase 15+)

- An `analytics` consumer writes daily aggregates into a small `analytics` schema in Postgres (and can export Parquet for DuckDB). It reads all event streams and keeps only `data_class ≤ INTERNAL`: metadata (event type, timestamps, workspace size buckets, latency histograms), **never content**. No extra server; ClickHouse (Apache-2.0) only if volumes ever require it.
- Identifiers are **pseudonymised** with `HMAC(id, analytics_key_year)`. The key is rotated yearly, so cross-year linkage is impossible.
- Analytics requires the `product_analytics` consent (Art. 6/7), checked at ingestion. Withdrawing consent deletes that user's rows (by pseudonym) in a durable job.
- Uses: DAU/WAU, message rates, feature adoption, capacity planning, SLO trends.

### 10.3 Data quality and reconciliation (nightly `maintenance` jobs unless noted)

| Check | Rule | Action on failure |
|---|---|---|
| Head consistency | for channels active in the last 24 h: `channel_heads.last_seq = max(channel_events.seq)`, `last_message_seq = max(messages.seq)`, `message_count` = live messages | alert + repair job |
| Reaction summaries | recompute a 1 % sample from `reactions` | fix + metric |
| Orphan attachments | `message_id IS NULL` and older than 24 h (safe: the send transaction sets `message_id`, §5.5) | mark `deleted`, then delete the object; the row stays (`object_key` cleared once the object is gone) — built in 11.1 (`media.sweep`, §5.7) |
| Cross-context references | e.g. members whose principal is `erased`, channel access for deleted channels, grants or access for **deleted roles** | repair in a transaction + metric (should be zero: cleanup runs in the deleting transaction, §5.3) |
| **SpiceDB reconcile** (`authz_reconcile`) | per workspace, the relationships Postgres implies = `ReadRelationships` from SpiceDB (one read per role and channel; threads' `parent` relationships through each channel, by subject, not one read per thread); aggregates with `applied_seq < last_seq` are skipped (still in flight) | `TOUCH` the missing, `DELETE` the extra, record the count in `authz_sync_state.last_reconcile_fixed`; alert if > 0 |
| Authz relay lag (continuous) | no `authz_heads` row with `applied_seq < last_seq` for more than 1 min | alert (grants are delayed; revocations already applied locally) |
| Outbox consumer lag (continuous) | each cursor < 15 min behind (estimate); oldest running transaction not holding the snapshot xmin back | alert |
| Search indexer lag (continuous, from 12.2) | lag < 50 % of `EVT_MESSAGING` retention and < 7 days (`channel_events`) | alert; `search_catch_up` from the watermark (§9.5) |
| DEFAULT partitions (hourly) | every DEFAULT partition empty | alert; the maintenance job moves the rows |
| Audit chain | `tools/audit-verify` over yesterday's events + anchors | **security incident** |
| Backup integrity (weekly) | `pgbackrest verify` on both repositories; last off-site copy < 26 h old | alert. Full restores are drilled quarterly (§11.2) |
| WAL archiving (continuous) | `pg_stat_archiver` shows no failures and the last archived WAL is < 5 min old | page (WAL piles up on the app node's disk) |
| Key coverage | every `key_id` referenced exists in `crypto.data_keys` (active, retired or destroyed) | alert |

**`rebuild_spicedb`** (durable job, `maintenance` queue) rebuilds SpiceDB from Postgres: it writes every relationship the access tables imply with SpiceDB's bulk import, deletes what Postgres does not imply, records `rebuild_started_at` / `rebuild_finished_at`, and resets the Watch position. It runs after any Postgres restore (SpiceDB may then hold grants that the restored database no longer has, so readiness waits for it, §11.4), after a SpiceDB datastore loss, and after a schema change that needs it.

Results feed metrics, the OpenObserve **Data health** dashboard and its alerts.

---

## 11. Backup, disaster recovery, retention and erasure

### 11.1 Backups

**Rules** (ADR 034): 35 days of point-in-time recovery and **no monthly full backups**, so a destroyed key cannot outlive its erasure for long; a **mandatory off-site copy** at a second provider before any real data and before the stable release; the OpenBao seal key, root token and recovery keys kept **offline**, never on the Dokploy server.

**Built (slice 2.11; how it runs: `deploy/backup/README.md`, recovery: `deploy/RUNBOOK-recovery.md`).** The off-site provider is **Cloudflare R2**, inside its free tier (owner decision 2026-12-05). For now backups go **only to SeaweedFS on the Dokploy server**: repo2 and the rclone copies are a slot that stays off until R2 credentials are added (no code change, nothing alerts while off). Until then, losing the Dokploy server loses the data and its backups together (§11.2), an accepted risk while the deployment holds test data only.

| Store | Method | Frequency | Retention | Location |
|---|---|---|---|---|
| Postgres (includes the wrapped DEKs, §5.9) | pgBackRest: full + diff + continuous WAL archive (`archive_timeout = 60`), compressed and encrypted (repo cipher). Two repositories: `archive-push` sends WAL to both, with `archive-async = y` so an unreachable one does not hold back the other | full weekly, diff daily, WAL continuous | **35 days PITR** (`repo*-retention-full-type = time`, `repo*-retention-full = 35`) | **repo1:** SeaweedFS on the Dokploy server, `kizuna-<env>-backups/pgbackrest`. **repo2** (off until switched on): R2 `kizuna-<env>-pgbackrest`, its own cipher pass |
| OpenBao (the Transit KEK) | OpenBao raft snapshot by the `kizuna-backup` job (AppRole allowed only `sys/storage/raft/snapshot`), plus one taken before every KEK rotation | daily | 35 days | SeaweedFS `kizuna-<env>-backups/openbao/`; off-site (when on): R2 `kizuna-<env>-offsite/openbao/`, rclone `crypt`. Losing every copy of the KEK makes all content unreadable, so this copy matters as much as the database's |
| ZITADEL (accounts, passkeys) | its own database `zitadel` in this Postgres, so pgBackRest above | as Postgres | as Postgres | as Postgres |
| Erasure ledger copy | appended object per erasure | on each erasure | forever | `kizuna-ledger` bucket (object lock where SeaweedFS supports it, otherwise write-only credentials), copied off-site |
| SeaweedFS objects (attachments) | SeaweedFS replication on the Dokploy side + off-site copy | continuous / daily copy | versions 35 days | Dokploy server + off-site |
| SpiceDB and its Postgres | **not** backed up | n/a | n/a | rebuildable from Postgres (`rebuild_spicedb`, §10.3) |
| JetStream (from 12.2) | **not** backed up | n/a | n/a | rebuildable (outbox + Postgres) |
| Valkey | **not** backed up (pure cache, no persistence) | n/a | n/a | refills on demand |
| OpenSearch | daily snapshot to SeaweedFS (speeds up recovery) | daily | 7 days | rebuildable from Postgres (`kizuna search reindex`) |

- **Who may delete.** The goal: a compromised app node can't erase its own backups, so `backup` runs with `expire-auto = n` and **`expire` runs on the backup side**, the only place with delete-capable credentials. **As built (one Dokploy server, slice 2.11) this holds per container, not per machine:** Postgres and the backups all live on the Dokploy server, SeaweedFS has no write-without-delete permission, and R2 object tokens can delete too. So the `pgbackrest` sidecar (data volume read-only) holds the backup identity and runs `expire` after each backup; `kizuna` itself has no backup credentials; every read (the copies, the drill) uses the read-only `kizuna-<env>-reader` identity. Once the app node is a separate machine (growth stage 1), `expire` and the delete-capable keys stay on the Dokploy side and the app node's credentials lose delete. Once R2 is on, an R2 bucket lock rule on `ledger/` keeps the ledger copy undeletable.
- **The other off-site copies** (OpenBao snapshots, ledger, attachments), once off-site is on, are made daily by `kizuna-backup` with rclone `crypt` (contents and file names encrypted). The ledger is copied with `--immutable` and never deleted; attachments are synced with deletions held 5 days under `_deleted/<date>/` (R2's free tier has no object versioning to rely on), so a deletion reaches the off-site copy within about 7 days.
- **What 35 days means.** Time-based retention keeps the newest full backup older than 35 days, so PITR always reaches back 35 days and, with weekly fulls, the oldest backup can be up to about 42 days old. A destroyed key can therefore survive in a Postgres backup for at most about 42 days, and in an off-site object copy for 35 + 7 days.
- **Size the backup disk explicitly.** Ciphertext does not compress, so a full backup is about the size of the database. With weekly fulls and 35-day time retention:

  `repo size ≈ 6 × database size + 6 × average diff + 42 × daily WAL (compressed)`

  Example (estimate, to remeasure): at 20k DAU after one year, with a database of about 130 GB and 1–1.5 GB of compressed WAL a day, that is roughly 0.9 TB per repository, plus the attachment buckets. Recompute every quarter from the measured database size and WAL rate; alert at 70 % of the volume. If it does not fit, take fulls every 14 days instead (about 4 × database size), which stretches the oldest backup, and so the erasure bound, to about 49 days.

### 11.2 RPO / RTO

| Scenario | RPO | RTO |
|---|---|---|
| `kizuna` crash / node reboot | **0** (acked = fsync'd) | < 5 s / time to boot |
| Postgres crash | **0** | seconds (crash recovery) |
| Logical corruption / bad migration | to any second within 35 days (PITR) | < 1 h, plus the erasure-ledger replay and `rebuild_spicedb` before ready (§11.4) |
| Total loss of the app node (design point) | **≤ 60 s** (WAL archive interval) | < 1 h (new node + pgBackRest restore from repo1, or repo2 if the Dokploy server is also gone) |
| **Dokploy server lost, today** (one server, off-site off) | **everything**: Postgres, OpenBao (the KEK) and every backup live on that server | not recoverable (runbook §2.3); the reason real data waits for the off-site copy |
| **Dokploy server lost** (off-site on, app node separate) | Postgres: **0** (it lives on the app node and keeps archiving WAL to repo2). Attachments, OpenBao: since the last off-site copy (≤ 24 h) | hours (estimate): new server, restore OpenBao (the KEK) from off-site, redeploy ZITADEL (its data is in Postgres), restore the SeaweedFS buckets, `rebuild_spicedb`, reindex OpenSearch. Meanwhile chat keeps working for connected users on cached keys and cached permission decisions; new logins, uncached permission checks (denied), uncached keys, uploads and search fail |
| App node and Dokploy server both lost | Postgres (ZITADEL included): **≤ 60 s** (repo2). Attachments, OpenBao: ≤ 24 h | about a day (estimate): everything above, restoring Postgres from repo2 |
| *(Growth stage 2)* Postgres node loss with a sync standby | **0** | < 1 min (Patroni failover) |

**Restore drill: quarterly**, plus **one before testers get real accounts**, and after any change to `deploy/backup/`. `just restore-drill` (`deploy/dokploy/scripts/restore-drill.sh`) creates a throwaway Dokploy compose (`kizuna-drill.compose.yml`) that restores the OpenBao snapshot and Postgres from **one repository alone** to a point in time, starts a kizuna node on them, rebuilds SpiceDB from Postgres (drift must be 0), decrypts a sample of messages (Transit unwrap, then AES-GCM with the row-bound AAD), and appends the result and the measured time to `deploy/drills/restore-drills.md` as SOC 2 / HIPAA evidence. While off-site is off it restores from SeaweedFS (`local`); once on, the drill runs from the **off-site** copies (`just restore-drill offsite`), which also proves they work. The erasure ledger's copies are fetched from the same source and replayed into the restored database by `kizuna migrate --ledger-dir` before the node serves; the drill fails if a key the ledger lists still has its wrapped key (2026-12-08). Between drills, `pgbackrest verify` runs weekly (§10.3).

### 11.3 Retention

Precedence: **legal hold > channel policy > workspace policy > deployment default** (default: keep forever, unless the workspace sets a policy).

The `retention_sweep` job (cron, daily, `compliance` queue) works like this:

1. For each policy, compute the cutoff ID with `uuidv7_floor(now() - keep_days)`.
2. Skip any rows covered by an active legal hold.
3. Delete in batches of 5,000 by `(channel_id, id < cutoff)` (served by `UNIQUE (channel_id, id)`), and cascade to `reactions`, `message_revisions`, `pins`, `attachments` (objects too) and search documents. `channel_heads.message_count` is decremented in the same batch.
4. Write an evidence record (counts, ranges, policy ID) to audit.
5. Rate-limit the work so it never competes with live traffic.

### 11.4 Erasure and backups (crypto-shredding that survives restores)

1. Erasure destroys the subject's DEKs in `crypto.data_keys` (`wrapped_dek = NULL`, `destroyed_at = now()`, §5.9), evicts them from every KeyCache, and appends an entry to `compliance.erasure_ledger` in the same transaction **and** to the `kizuna-ledger` bucket. Search documents are deleted with `delete_by_query`, then `_forcemerge?only_expunge_deletes=true`, so plaintext terms also leave the index segments.
2. Postgres backups still contain the ciphertext **and the wrapped DEK** until they expire (about 42 days at most, §11.1). The wrapped DEK is useless without the KEK in OpenBao Transit, which these backups do not contain.
3. Therefore **any restore of Postgres must replay the erasure ledger from the `kizuna-ledger` bucket before the system becomes ready** (`/readyz` stays false until the replay is done): it destroys again every key whose erasure the restored database predates. The bucket copy is authoritative because a point-in-time restore can predate recent erasures. The same restore runs `rebuild_spicedb` before ready, because SpiceDB may hold grants the restored database no longer has.
4. Once the oldest backup is younger than the erasure (about 42 days at most, plus up to 7 days for off-site object copies), no backup holds the key, and the erasure is **complete and certified**. The DSR record is updated and the user is notified.
5. Plaintext metadata (IDs, timestamps) remains as a pseudonymous "Deleted user" shell, which keeps channel history consistent. The username is replaced, the profile is wiped, and the `external_identities` rows and sessions are deleted.

Built in slice 14.2 (Architecture §9.53): steps 1 and 5 as written; the ledger's copy is `erasure-ledger/{id}.json` in the files bucket (one bucket for now: a separate `kizuna-ledger` bucket with object lock is a follow-up), written after the erasure commits and again by the replay if missing. The replay (step 3) runs in `kizuna migrate`, after the migrations and before any node serves (readiness needs the migrations), from both copies; object storage that can't be read fails it. The search documents go by `delete_by_query` and `_forcemerge?only_expunge_deletes=true` as written, through the indexer's `author_erased` event. Step 4's certification and the notice to the person are not built (their sessions are closed by the erasure; the request is `completed` with its evidence hash).

---

## 12. Compliance data map

### 12.1 Classification

| Class | Examples | Controls |
|---|---|---|
| **Public** | workspace slug (community, public) | none beyond integrity |
| **Internal** | IDs, timestamps, counters, seq numbers | access control |
| **Confidential (PII)** | username, display name, nickname, device names, IP, user agent | access control, log redaction, export, erasure (wipe/replace) |
| **Restricted (content)** | message bodies, edit history, filenames, files, bio, status text, webhook secrets, search index | **app-level encryption**, crypto-shred, audit on bulk access |
| **Regulated (PHI)** | any Restricted data in a `sensitivity = regulated_phi` workspace | all of the above, plus: no external agents by default, no offline client cache unless allowed, access audit at metadata level, BAA-covered infrastructure only |

### 12.2 Table map

| Table | Class | Encrypted fields | Default retention | DSR export | On erasure |
|---|---|---|---|---|---|
| identity.principals | Confidential | n/a | account lifetime | ✓ | username → `erased.<id>`, status `erased` |
| identity.external_identities | Confidential (issuer, subject) | n/a | account lifetime | ✓ | delete |
| identity.profiles | Confidential / Restricted | bio, status text | account lifetime | ✓ | wipe |
| identity.user_preferences | Internal | n/a | account lifetime | ✓ | delete |
| identity.devices / sessions | Confidential | n/a (the session token is kept only as its SHA-256) | 90 days after last use | ✓ (without token hashes) | delete |
| directory.members | Confidential | n/a | membership + 30 days | ✓ | delete nickname, status `left` |
| access.* (incl. `authz_outbox`, deleted once applied) | Internal | n/a | lifetime of the workspace | ✓ (own roles) | delete member rows (+ SpiceDB deletes through the outbox) |
| conversation.channels | Internal / Confidential (names, topics) | n/a | workspace lifetime | ✓ (DMs) | n/a (shared object) |
| messaging.messages | Restricted | body | policy | ✓ (authored) | **crypto-shred** (DEK destroyed) |
| messaging.message_revisions | Restricted | body | policy; deleted with the message | ✓ | crypto-shred |
| messaging.channel_events | Restricted (payload) | body (inside payload) | 7 days | (no) | crypto-shred |
| messaging.reactions / pins / saved_items | Internal | n/a | follow message | ✓ | delete own rows |
| readstate.* | Internal | n/a | lifetime / 90 days (inbox) | ✓ | delete |
| media.attachments + objects | Restricted | filename, bytes | policy | ✓ (files included) | crypto-shred + delete objects |
| crypto.data_keys | Restricted (key material, wrapped) | DEK wrapped by the Transit KEK | until destroyed; tombstone kept | (no) | **destroy** (the erasure itself) |
| infra.outbox / inbox / idempotency / consumer_cursors | Restricted (outbox payloads) / Internal | content inside payloads | seconds (outbox) / 7 days / 24 h | (no) | crypto-shred |
| compliance.consents | Confidential | n/a | lifetime + 6 years (proof) | ✓ | keep (legal basis), pseudonymised |
| audit.events | Confidential | n/a | 6 years | ✓ (own security events) | kept (legal obligation, Art. 17(3)(b)); IP scrubbed after 90 days |
| integration.agent_grants / approvals | Confidential | n/a | lifetime + 1 year | ✓ | revoke + keep for audit |
| OpenSearch indices | Restricted | (encrypted volume) | follows messages | (no) (derived) | `delete_by_query` by author |
| Valkey cache | Internal / Confidential (no plaintext content by rule) | n/a | TTL-bound | (no) | keys by principal deleted |

### 12.3 DSR export package

`export.zip` contains `manifest.json` (file list + SHA-256 of each file + generation time), `profile.json`, `account.json` (principal, devices, sessions), `memberships.json`, `messages/{workspace}/{channel}.jsonl` (authored messages, decrypted, with edit history), `reactions.json`, `saved.json`, `notifications_prefs.json`, `consents.json`, `security_log.json` (own audit events) and `files/…` (own uploads). The ZIP is generated by a durable workflow job, encrypted at rest, and available for 7 days through a single-use link.

Built in slice 14.1 (Architecture §9.52): as above, plus `preferences.json`, `unsent.json` (drafts, scheduled and held messages: their rows, and under `words` their text opened: a draft's Loro updates merged into its text, 2026-12-08), `read_state.json` and `files.json` (the uploads' rows and names); `messages/dms/…` for DMs, each line with `rich` (a formatted body's AST as JSON) and a system message's `event` (2026-12-08). Each module reports its own tables, every column but ciphertexts, nonces, hashes and object keys; the manifest says which table went where and what isn't kept yet (consents, agent grants and approvals). The link is not single-use: the download needs the asking person's own session (no token in the URL) and works any number of times for the 7 days (the mock's "a download link that works for 7 days"); each download is audited.

---

## 13. Migrations and schema evolution

- **Tooling:** `sqlx` migrations, one migration directory per module crate (`modules/<context>/migrations`; `crypto` and `infra` in their platform crates), embedded in the binary and run by `kizuna migrate` as the `kizuna_migrator` role in a pre-deploy job.
- **Layout, decided now: one migrations table per schema** (`identity._sqlx_migrations`, `messaging._sqlx_migrations`, …), set once per module with `Migrator::dangerous_set_table_name`. sqlx warns that changing the table name on a live database makes it forget what has run and re-run migrations, so this is fixed from the first migration and never changed. Why per schema rather than one shared table:
  - It matches the module layout (Architecture §3): each module owns its schema and its migrations and passes its tests alone, running only its own migrations.
  - A migration touches only its own schema (no cross-schema foreign keys, §2), so modules need no ordering between them beyond a fixed run order (`infra`, `crypto`, `identity`, `directory`, `access`, `conversation`, `messaging`, `readstate`, `media`, `compliance`, `audit`, `integration`, `jobs`).
  - A context that later moves to its own database (stage 4) takes its schema and its migration history with it unchanged.
  - `kizuna migrate` creates each schema (`CREATE SCHEMA IF NOT EXISTS`) before running that module's migrator, because the history table lives inside it.
- **Expand / contract:** add a nullable column or new table → deploy code that writes both → backfill with a durable job (rate-limited) → switch reads → deploy → drop the old structure in a later release.
- **Safety:** `squawk` lints every migration in CI (no table rewrites, no `ACCESS EXCLUSIVE` locks on hot tables, `CREATE INDEX CONCURRENTLY` run outside a transaction, `NOT VALID` + `VALIDATE CONSTRAINT` for new constraints). A `lock_timeout = '3s'` guard makes migrations fail fast instead of queueing behind traffic.
- **Testing:** every migration runs in CI against an empty database **and** against a synthetic large dataset (generated by `tools/loadgen --seed`). **Production data is never copied to non-production.**
- **Partition DDL** for range-partitioned tables is generated by the maintenance job; the 16 hash partitions of `messages` and every DEFAULT partition are created by migrations.

---

## 14. Client local database (SQLite + SQLCipher)

```sql
-- Encrypted with SQLCipher; key stored in the OS keychain (keyring crate). IDs are UUIDv7 as 16-byte BLOBs.
CREATE TABLE account        (id BLOB PRIMARY KEY, principal_id BLOB, username TEXT, server_url TEXT);
CREATE TABLE workspaces     (id BLOB PRIMARY KEY, data BLOB NOT NULL, updated_at INTEGER) WITHOUT ROWID;  -- protobuf blobs
CREATE TABLE channels       (id BLOB PRIMARY KEY, workspace_id BLOB, data BLOB NOT NULL, updated_at INTEGER) WITHOUT ROWID;
CREATE TABLE principals     (id BLOB PRIMARY KEY, data BLOB NOT NULL, updated_at INTEGER) WITHOUT ROWID;
CREATE TABLE messages       (channel_id BLOB, id BLOB, seq INTEGER, data BLOB NOT NULL,
                             PRIMARY KEY (channel_id, id)) WITHOUT ROWID;
CREATE VIRTUAL TABLE messages_fts USING fts5(body, content='', tokenize='unicode61');  -- offline search of cache
CREATE TABLE sync_cursors   (channel_id BLOB PRIMARY KEY, last_seq INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE read_states    (channel_id BLOB PRIMARY KEY, last_read_seq INTEGER, mention_count INTEGER) WITHOUT ROWID;
CREATE TABLE outbox         (idempotency_key BLOB PRIMARY KEY, command BLOB NOT NULL,
                             created_at INTEGER NOT NULL, attempts INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
CREATE TABLE drafts         (channel_id BLOB PRIMARY KEY, body TEXT, updated_at INTEGER) WITHOUT ROWID;
CREATE TABLE settings       (key TEXT PRIMARY KEY, value BLOB);
```

- **Bounded:** about 500 MB by default, with least-recently-viewed channels evicted first.
- **Wiped** on logout, session revocation (pushed event), or erasure.
- **Workspace policy:** `regulated_phi` workspaces may forbid offline content caching. The client then keeps their messages in memory only.
- **Schema versioning:** a `PRAGMA user_version` migration chain. The cache can always be dropped and rebuilt from the server.

---

## 15. Phase → schema roll-out

| Phase | Schemas / tables introduced |
|---|---|
| 0 | `public` helpers (`uuidv7_floor`, `uuid_nil`), `btree_gist` extension, roles. Requires PostgreSQL ≥ 18 (startup check) |
| 2 | `infra.outbox`, `infra.consumer_cursors`, `infra.idempotency` (one each, ADR 033), `audit.events` skeleton. `jobs.jobs`, `jobs.errors`, `jobs.cron` (slice 2.7, our own queue, before its first consumer 7.5) |
| 3 | `identity.principals`, `profiles`, `external_identities`, `devices`, `sessions` (ZITADEL sign-in, ADR 027); `crypto.data_keys` (personal scope); `audit.anchors`; `identity.user_preferences` (3.6); `sessions.place` (3.7) |
| 4 | `directory.*` (`invites.invitee_id` with 4.7); `access.authz_heads`, `access.authz_outbox`, `access.authz_sync_state` and the base role "Member" with the default roles (SpiceDB from day one, ADR 028) |
| 5 | `conversation.categories`, `conversation.channels`, `conversation.channel_members` |
| 6 | `messaging.channel_heads`, `messaging.messages` (16 hash partitions), `messaging.channel_events`, `messaging.workspace_activity_daily` (used by 4.6, which comes after 6.1 in delivery order); `crypto.data_keys` workspace-author scope (encryption from the first stored message) |
| 7 | `messaging.message_revisions`, `reactions`, `pins`, `saved_items`, `scheduled_messages` |
| 8 | `readstate.read_states` |
| 9 | `conversation.dm_pairs`, `forum_tags`, `thread_tags` |
| 10 | the role editor and moderation screens over `access.*` (the tables themselves land with slice 2.9) |
| 11 | `media.*` |
| 12 | OpenSearch indices (`kizuna-messages-v1`, `-files-v1`, `-people-v1`, `-channels-v1`); JetStream streams (§9.2) and `infra.inbox` |
| 13 | `readstate.notification_prefs` (`email_digest` with 13.4), `readstate.notifications` |
| 14 | `compliance.*` (incl. `erasure_ledger`) |
| 15 | `analytics` aggregates; Citus distribution only if ever needed |
| 16 | no credential tables: passkeys, passwords, MFA and corporate SSO live in ZITADEL (ADR 027) |
| 18 | `integration.webhooks`, `integration.api_tokens` |
| 19 | `integration.agent_grants`, `integration.approvals` |
