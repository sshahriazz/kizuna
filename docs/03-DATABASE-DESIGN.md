# Kizuna: Database Design, Data Modeling and Data Engineering

> **Companion docs:** [01-SOFTWARE-DESIGN.md](01-SOFTWARE-DESIGN.md) (contexts, protocol, phases) · [02-ARCHITECTURE.md](02-ARCHITECTURE.md) (actors, flows, failure model)
> **Target:** PostgreSQL 18 (local: Postgres.app 18.7) · NATS JetStream · Valkey · OpenSearch · SeaweedFS (S3 API) · SQLite/SQLCipher on clients. All open source (Architecture §2.2).
> **Status:** Draft v0.1, 2026-12-02

---

## 1. Storage landscape

| Store | Role | Source of truth? | Holds |
|---|---|---|---|
| **PostgreSQL** (one cluster to start; schemas per context) | System of record | **Yes** | Everything durable: identity, workspaces, channels, messages, read states, audit, compliance, durable jobs, outboxes |
| **OpenBao KV v2** (existing, on Dokploy) | KeyStore for wrapped data keys | Yes (keys) | Wrapped DEKs. Snapshots kept only 35 days, so crypto-shredding completes (§5.9, §11.4) |
| **NATS JetStream** | Durable event streams between contexts | No (replayable from Postgres) | Domain events (7–30 days), audit pipeline, DLQ |
| **NATS core + KV** | Realtime fan-out between nodes, request/reply, membership, leases, config, cache invalidation | No (ephemeral / soft state) | Channel events, presence, typing, node keys |
| **Valkey** | L2 shared cache | No (cache) | Sessions, rate limits, presence snapshots, idempotency keys, hot query results (never plaintext content) |
| **OpenSearch** | Full-text search | No (derived, rebuildable from Postgres) | Message, file, people and channel indices (§5.8) |
| **Actor memory** | Hot state | No (cache) | Channel heads, tail caches, presence, permission snapshots, DEK cache |
| **Client SQLite + SQLCipher** | Offline cache and outbox | No (cache) | Recently viewed data, drafts, pending commands |
| **Analytics** (later) | Postgres views + DuckDB exports | No (derived) | Pseudonymised metadata only, never content. No extra server |

**Where each runs at the design point:** `kizuna`, PostgreSQL 18, NATS and Valkey on the app node (1 vCPU / 2 GB, the hot path). OpenSearch, OpenObserve, OpenBao and SeaweedFS on the Dokploy server. Locally (macOS): Postgres.app 18.7 and `brew install nats-server valkey` (the installed Redis 8 also works as the dev cache).

## 2. Principles and boundaries

1. **One schema per bounded context**: `identity`, `directory`, `access`, `conversation`, `messaging`, `readstate`, `media`, `compliance`, `audit`, `integration` and `jobs`. Data keys live outside Postgres in the KeyStore (§5.9).
2. **No cross-schema foreign keys or joins.** References to another context are *logical* foreign keys: an ID column plus a comment. Integrity across contexts is kept by events (e.g. `MemberLeft` → Conversation removes private-channel membership) and checked by nightly reconciliation jobs (§10.3). Within a schema, real foreign keys are used.
3. **One DB role per context.** It has `USAGE` and DML on its own schema only. Mistakes become permission errors in tests, not silent coupling.
4. **IDs are UUIDv7** (§3): time-ordered, generated natively by PostgreSQL 18 (`uuidv7()`) or in Rust (`Uuid::now_v7()`), so actors can mint IDs before insert without a round trip. No serial columns and no ID-coordination service.
5. **User-authored free text is encrypted at the application level** (columns suffixed `_ct`, with `key_id` + nonce). Structural metadata stays in plaintext so it can be indexed, routed and permission-checked.
6. **Append-heavy, update-light.** Messages are immutable except for edit/delete/summary fields. Every event gets a dense `seq`. Hot counters (`channel_heads`, `read_states`) live in narrow tables with a low fillfactor so updates stay HOT (heap-only tuple, no index rewrite).
7. **Time-ordered partitioning** for unbounded tables. Retention becomes a cheap partition drop wherever possible.
8. **Every table has a data classification** (§12). It drives encryption, logging redaction, retention, export and erasure.

### 2.1 Roles

```sql
-- Owner of all schemas; used only by the migration job.
CREATE ROLE kizuna_migrator LOGIN;

-- One runtime role per context (credentials issued dynamically by OpenBao).
CREATE ROLE ctx_identity     NOLOGIN;  -- granted to dynamic login roles
CREATE ROLE ctx_directory    NOLOGIN;
CREATE ROLE ctx_access       NOLOGIN;
CREATE ROLE ctx_conversation NOLOGIN;
CREATE ROLE ctx_messaging    NOLOGIN;
CREATE ROLE ctx_readstate    NOLOGIN;
CREATE ROLE ctx_media        NOLOGIN;
CREATE ROLE ctx_compliance   NOLOGIN;
CREATE ROLE ctx_integration  NOLOGIN;
CREATE ROLE ctx_jobs         NOLOGIN;
CREATE ROLE ctx_audit_writer NOLOGIN;   -- INSERT + SELECT on audit.events only
CREATE ROLE ctx_audit_reader NOLOGIN;   -- SELECT only, row-level security by workspace

-- Example grant pattern (repeated per context):
GRANT USAGE ON SCHEMA messaging TO ctx_messaging;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA messaging TO ctx_messaging;
ALTER DEFAULT PRIVILEGES FOR ROLE kizuna_migrator IN SCHEMA messaging
  GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO ctx_messaging;

-- Per-role guard rails
ALTER ROLE ctx_messaging SET statement_timeout = '2s';
ALTER ROLE ctx_messaging SET idle_in_transaction_session_timeout = '5s';
ALTER ROLE ctx_compliance SET statement_timeout = '5min';   -- long-running exports
```

**Row-level security** is used as defence in depth on roles that serve human-driven queries across tenants: audit viewer, eDiscovery and compliance readers. They `SET LOCAL app.workspace_id = …` per transaction, and policies filter on it. The hot path (actors) uses context roles without RLS, for speed. Authorization there happens in the `Authorizer`.

---

## 3. Identifiers

### 3.1 UUIDv7 everywhere (PostgreSQL 18 native)

```
 0                   48      52          64      66                          128 bits
 ├── unix_ts_ms (48) ─┼ ver=7 ┼ rand_a(12) ┼ var=10 ┼──────── rand_b (62) ────────┤
     time-ordered prefix      PG18 uses rand_a for sub-millisecond precision
```

- **Generated where the row is born.** The database uses `DEFAULT uuidv7()`, which PG18 makes monotonic within a backend thanks to its sub-millisecond field. Actors use `uuid::Uuid::now_v7()` (the `uuid` crate's `v7` feature, monotonic within the process), so IDs exist before the insert.
- **No coordination.** Unlike Snowflake IDs, there are no node-ID leases and no clock-step handling. Any node, process or client can mint IDs safely.
- **Time-ordered.** `ORDER BY id` ≈ creation order, B-tree inserts stay append-friendly (no random page splits as with UUIDv4), and ID ranges map to time ranges for partitioning.
- **Creation time is free:** `uuid_extract_timestamp(id)` is `IMMUTABLE` (verified on 18.7), so it can back a **virtual generated column** (`messages.created_at`), which costs no storage.
- **Ordering inside a channel uses `seq`, not `id`.** The dense per-channel `seq bigint` stays the authority for order and gap detection. A UUID is never asked to be gap-free.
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
  PRINCIPAL ||--o| PIN_CREDENTIAL : "authenticates with (dev)"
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
  CHANNEL ||--o{ CHANNEL_OVERWRITE : "permission overrides"
  CHANNEL ||--o{ CHANNEL_MEMBER : "private / dm membership"
  CHANNEL ||--o{ CHANNEL : "threads (parent_id)"
  CHANNEL ||--|| CHANNEL_HEAD : "seq + fencing"
  CHANNEL ||--o{ MESSAGE : contains
  CHANNEL ||--o{ CHANNEL_EVENT : "ordered log (7d)"
  MESSAGE ||--o{ MESSAGE_REVISION : "edit history"
  MESSAGE ||--o{ REACTION : has
  MESSAGE ||--o| PIN : "pinned as"
  MESSAGE ||--o{ ATTACHMENT : carries
  MESSAGE ||--o| CHANNEL : "starts thread"
  PRINCIPAL ||--o{ READ_STATE : tracks
  PRINCIPAL ||--o{ NOTIFICATION : receives
  WORKSPACE ||--o{ RETENTION_POLICY : governs
  WORKSPACE ||--o{ LEGAL_HOLD : preserves
  PRINCIPAL ||--o{ DSR_REQUEST : files
  PRINCIPAL ||--o{ DATA_KEY : "owns (per workspace)"
  PRINCIPAL ||--o{ AGENT_GRANT : delegates
  AUDIT_EVENT }o--|| PRINCIPAL : "actor / on behalf of"
```

### 4.1 Modelling decisions

| Decision | Rationale |
|---|---|
| **Principal** covers humans, agents, bots and the system | One identity model makes "agents can do what users do" natural, and attribution uniform |
| **Threads are channels** (`kind='thread'`, `parent_id`, `root_message_id`) | Threads get ordering, actors, read state, permissions and fan-out for free |
| **DMs are channels without a workspace** | One message path for everything. `dm_pairs` dedupes 1:1 DMs |
| **Messages addressed by `(channel_id, id)`** | Matches partitioning, routing and the protocol |
| **`seq` per channel, separate from `id`** | Dense, gap-detectable ordering for sync. `id` is globally unique and time-sortable |
| **`channel_heads` lives in `messaging`**, not `conversation` | The fencing epoch and seq must commit in the same transaction as messages, inside one context |
| **Reaction summary denormalised on the message** | The list view needs counts without a join. The `reactions` table remains the truth (who reacted) |
| **Permissions as bitfields + overwrites** | Discord's proven model. O(1) evaluation from an in-memory snapshot |
| **Presence and typing never stored** | Ephemeral by nature. Storing them adds write load and privacy exposure for no benefit |

---

## 5. Logical and physical schema

### 5.1 Conventions

- `id uuid` UUIDv7 primary keys (`DEFAULT uuidv7()` where the database creates the row). Creation time is derivable with `uuid_extract_timestamp(id)`. Tables keep an explicit `created_at` only where it is a partition key or must differ from the ID time; `updated_at timestamptz NOT NULL DEFAULT now()` where rows change.
- Small closed sets use `text` + `CHECK`, which is easier to evolve than PG enums. Hot, large tables use `smallint` codes documented in proto.
- `*_ct bytea` is AES-256-GCM ciphertext (includes the 16-byte tag), `*_nonce bytea` is 12 bytes, and `key_id` references a data key in the KeyStore (§5.9).
- **AAD** (associated data) for every ciphertext = `table‖row-key‖column‖key_id`. A ciphertext copied into another row fails to decrypt.
- Logical FKs across schemas are marked `-- → schema.table`.

### 5.2 Identity and directory

```sql
CREATE SCHEMA identity;

CREATE TABLE identity.principals (
  id          uuid   PRIMARY KEY,
  kind        text NOT NULL CHECK (kind IN ('human','agent','bot','system')),
  username    text NOT NULL CHECK (username ~ '^[a-z0-9_.]{3,32}$'),
  status      text NOT NULL DEFAULT 'active'
                CHECK (status IN ('active','locked','suspended','pending_erasure','erased')),
  created_at  timestamptz NOT NULL DEFAULT now(),
  updated_at  timestamptz NOT NULL DEFAULT now(),
  erased_at   timestamptz
);
-- On erasure the username becomes 'erased.<id>', which frees the name and removes PII.
CREATE UNIQUE INDEX principals_username_uq ON identity.principals (username);

-- Dev-only credential (Phase 3). Removed or disabled in prod (Phase 16 adds
-- webauthn_credentials, password_credentials, totp_secrets, sso_identities).
CREATE TABLE identity.pin_credentials (
  principal_id  uuid   PRIMARY KEY REFERENCES identity.principals(id) ON DELETE CASCADE,
  pin_hash      text NOT NULL,                 -- Argon2id PHC string (salt + params inside)
  failed_count  smallint NOT NULL DEFAULT 0,
  locked_until  timestamptz,
  changed_at    timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE identity.profiles (
  principal_id      uuid   PRIMARY KEY REFERENCES identity.principals(id) ON DELETE CASCADE,
  display_name      text NOT NULL CHECK (char_length(display_name) BETWEEN 1 AND 64),
  avatar_asset_id   uuid  ,                    -- → media.attachments
  pronouns          text CHECK (char_length(pronouns) <= 32),
  timezone          text,                      -- IANA name
  key_id            uuid  ,                    -- → KeyStore data key (personal scope)
  bio_ct            bytea,
  bio_nonce         bytea,
  status_emoji      text,
  status_text_ct    bytea,
  status_text_nonce bytea,
  status_expires_at timestamptz,
  updated_at        timestamptz NOT NULL DEFAULT now()
);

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
  idle_expires_at     timestamptz NOT NULL,
  absolute_expires_at timestamptz NOT NULL,
  revoked_at     timestamptz,
  revoke_reason  text CHECK (revoke_reason IN ('logout','user_revoked','admin_revoked','password_change','erasure','expired','security'))
);
CREATE INDEX sessions_active_by_principal ON identity.sessions (principal_id) WHERE revoked_at IS NULL;

-- ───────────────────────────────────────────────────────────────────────────
CREATE SCHEMA directory;

CREATE TABLE directory.workspaces (
  id             uuid   PRIMARY KEY,
  slug           text NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9-]{3,48}$'),
  name           text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
  kind           text NOT NULL CHECK (kind IN ('team','community')),
  owner_id       uuid   NOT NULL,              -- → identity.principals
  icon_asset_id  uuid  ,                       -- → media.attachments
  data_region    text NOT NULL,                -- residency: pins workspace to a cell
  sensitivity    text NOT NULL DEFAULT 'standard'
                   CHECK (sensitivity IN ('standard','confidential','regulated_phi')),
  settings       jsonb NOT NULL DEFAULT '{}'::jsonb,
  created_at     timestamptz NOT NULL DEFAULT now(),
  updated_at     timestamptz NOT NULL DEFAULT now(),
  deleted_at     timestamptz
);

CREATE TABLE directory.members (
  workspace_id   uuid   NOT NULL REFERENCES directory.workspaces(id),
  principal_id   uuid   NOT NULL,              -- → identity.principals
  nickname       text CHECK (char_length(nickname) <= 64),
  status         text NOT NULL DEFAULT 'active' CHECK (status IN ('active','left','kicked','banned')),
  invited_by     uuid  ,
  rail_position  integer,                      -- the user's own ordering in the workspace rail
  joined_at      timestamptz NOT NULL DEFAULT now(),
  updated_at     timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (workspace_id, principal_id)
);
CREATE INDEX members_active_by_principal ON directory.members (principal_id) WHERE status = 'active';
CREATE INDEX members_active_by_ws ON directory.members (workspace_id, joined_at) WHERE status = 'active';

CREATE TABLE directory.invites (
  code          text PRIMARY KEY CHECK (char_length(code) >= 10),   -- base62, ≥ 59 bits entropy
  workspace_id  uuid   NOT NULL REFERENCES directory.workspaces(id),
  channel_id    uuid  ,                        -- optional landing channel
  created_by    uuid   NOT NULL,
  max_uses      integer CHECK (max_uses > 0),
  uses          integer NOT NULL DEFAULT 0,
  expires_at    timestamptz,
  revoked_at    timestamptz,
  created_at    timestamptz NOT NULL DEFAULT now(),
  CHECK (max_uses IS NULL OR uses <= max_uses)
);
CREATE INDEX invites_by_ws ON directory.invites (workspace_id) WHERE revoked_at IS NULL;
```

### 5.3 Access and the permission model

```sql
CREATE SCHEMA access;

CREATE TABLE access.roles (
  id            uuid   PRIMARY KEY,
  workspace_id  uuid   NOT NULL,               -- → directory.workspaces
  name          text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 64),
  color         integer CHECK (color BETWEEN 0 AND 16777215),
  position      integer NOT NULL,              -- higher = more senior; @everyone = 0
  permissions   bigint NOT NULL DEFAULT 0,
  is_everyone   boolean NOT NULL DEFAULT false,
  hoist         boolean NOT NULL DEFAULT false,-- show separately in member list
  mentionable   boolean NOT NULL DEFAULT false,
  created_at    timestamptz NOT NULL DEFAULT now(),
  updated_at    timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX roles_one_everyone ON access.roles (workspace_id) WHERE is_everyone;
CREATE INDEX roles_by_ws ON access.roles (workspace_id, position DESC);

CREATE TABLE access.member_roles (
  workspace_id  uuid   NOT NULL,
  principal_id  uuid   NOT NULL,
  role_id       uuid   NOT NULL REFERENCES access.roles(id) ON DELETE CASCADE,
  granted_by    uuid  ,
  granted_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (workspace_id, principal_id, role_id)
);
CREATE INDEX member_roles_by_role ON access.member_roles (role_id);

CREATE TABLE access.channel_overwrites (
  channel_id    uuid   NOT NULL,               -- → conversation.channels
  workspace_id  uuid   NOT NULL,
  target_kind   smallint NOT NULL CHECK (target_kind IN (0, 1)),   -- 0 = role, 1 = member
  target_id     uuid   NOT NULL,
  allow_bits    bigint NOT NULL DEFAULT 0,
  deny_bits     bigint NOT NULL DEFAULT 0,
  updated_at    timestamptz NOT NULL DEFAULT now(),
  CHECK ((allow_bits & deny_bits) = 0),
  PRIMARY KEY (channel_id, target_kind, target_id)
);
CREATE INDEX overwrites_by_ws ON access.channel_overwrites (workspace_id);

-- PG18 temporal keys: full moderation history, and overlapping sanctions are impossible by construction.
CREATE TABLE access.bans (
  workspace_id  uuid   NOT NULL,
  principal_id  uuid   NOT NULL,
  during        tstzrange NOT NULL,             -- [banned_at, expires_at) ; upper = NULL → permanent
  reason        text CHECK (char_length(reason) <= 512),
  banned_by     uuid   NOT NULL,
  lifted_by     uuid,
  PRIMARY KEY (workspace_id, principal_id, during WITHOUT OVERLAPS)
);

CREATE TABLE access.timeouts (
  workspace_id  uuid   NOT NULL,
  principal_id  uuid   NOT NULL,
  during        tstzrange NOT NULL,             -- [start, until)
  reason        text CHECK (char_length(reason) <= 512),
  set_by        uuid   NOT NULL,
  PRIMARY KEY (workspace_id, principal_id, during WITHOUT OVERLAPS)
);
-- "Is X banned now?"  →  WHERE workspace_id=$1 AND principal_id=$2 AND during @> now()
-- Lifting early       →  UPDATE … SET during = tstzrange(lower(during), now()), lifted_by = $3
```

**Permission bits** (shared `domain::Permissions` bitflags, mirrored in proto):

| Bit | Name | Channel-overridable |
|---|---|---|
| 0 | `VIEW_CHANNEL` | ✓ |
| 1 | `SEND_MESSAGES` | ✓ |
| 2 | `SEND_IN_THREADS` | ✓ |
| 3 | `CREATE_THREADS` | ✓ |
| 4 | `READ_HISTORY` | ✓ |
| 5 | `ADD_REACTIONS` | ✓ |
| 6 | `ATTACH_FILES` | ✓ |
| 7 | `EMBED_LINKS` | ✓ |
| 8 | `MENTION_EVERYONE` | ✓ |
| 9 | `PIN_MESSAGES` | ✓ |
| 10 | `MANAGE_MESSAGES` | ✓ |
| 11 | `MANAGE_THREADS` | ✓ |
| 12 | `MANAGE_CHANNELS` | ✓ |
| 13 | `MANAGE_ROLES` | (no) |
| 14 | `CREATE_INVITE` | ✓ |
| 15 | `KICK_MEMBERS` | (no) |
| 16 | `BAN_MEMBERS` | (no) |
| 17 | `TIMEOUT_MEMBERS` | (no) |
| 18 | `MANAGE_WORKSPACE` | (no) |
| 19 | `VIEW_AUDIT_LOG` | (no) |
| 20 | `MANAGE_WEBHOOKS` | ✓ |
| 21 | `USE_APP_COMMANDS` | ✓ |
| 22 | `MANAGE_COMPLIANCE` (retention, holds, eDiscovery) | (no) |
| 23 | `CONNECT_VOICE` | ✓ |
| 24 | `SPEAK` | ✓ |
| 25 | `MANAGE_AGENTS` | (no) |
| 62 | `ADMINISTRATOR` | (no) |

**Evaluation algorithm.** This is the spec that property tests check (slice 10.2):

```
fn effective(member, channel):
  if member is workspace owner                 → ALL
  base = everyone.permissions | OR(r.permissions for r in member.roles)
  if base has ADMINISTRATOR                     → ALL
  if channel.kind in {dm, group_dm}             → DM_SET if member ∈ channel_members else NONE
  ch = channel.kind == thread ? channel.parent : channel
  p  = base
  p  = (p & !ow(ch, everyone).deny) | ow(ch, everyone).allow
  p  = (p & !OR(ow(ch, r).deny for r in roles)) | OR(ow(ch, r).allow for r in roles)
  p  = (p & !ow(ch, member).deny) | ow(ch, member).allow
  if ch.is_private and member ∉ channel_members(ch) and !(p has MANAGE_CHANNELS) → NONE
  if !(p has VIEW_CHANNEL)                      → NONE
  if member timed out                           → p & (VIEW_CHANNEL | READ_HISTORY)
  if channel.kind == announcement and !(p has MANAGE_MESSAGES) → p & !SEND_MESSAGES
  return p
```

Non-overridable bits are masked out of overwrites at write time. Role edits obey hierarchy: an actor can only create, edit or assign roles with `position` strictly below their own highest role.

### 5.4 Conversation

```sql
CREATE SCHEMA conversation;

CREATE TABLE conversation.categories (
  id            uuid   PRIMARY KEY,
  workspace_id  uuid   NOT NULL,
  name          text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
  position      integer NOT NULL DEFAULT 0,
  created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX categories_by_ws ON conversation.categories (workspace_id, position);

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
  is_private          boolean NOT NULL DEFAULT false,
  slowmode_seconds    integer NOT NULL DEFAULT 0 CHECK (slowmode_seconds BETWEEN 0 AND 21600),
  retention_policy_id uuid  ,                  -- → compliance.retention_policies
  created_by          uuid   NOT NULL,
  created_at          timestamptz NOT NULL DEFAULT now(),
  updated_at          timestamptz NOT NULL DEFAULT now(),
  archived_at         timestamptz,
  CHECK (kind NOT IN ('dm','group_dm') OR workspace_id IS NULL),
  CHECK (kind IN ('dm','group_dm','thread') OR workspace_id IS NOT NULL),
  CHECK ((kind = 'thread') = (parent_id IS NOT NULL))
);
CREATE INDEX channels_sidebar ON conversation.channels (workspace_id, category_id, position)
  WHERE archived_at IS NULL AND kind <> 'thread';
CREATE INDEX channels_threads ON conversation.channels (parent_id, id DESC) WHERE kind = 'thread';
CREATE UNIQUE INDEX channels_one_thread_per_root ON conversation.channels (parent_id, root_message_id)
  WHERE kind = 'thread' AND root_message_id IS NOT NULL;

CREATE TABLE conversation.channel_members (        -- private channels, DMs, followed threads
  channel_id    uuid   NOT NULL REFERENCES conversation.channels(id) ON DELETE CASCADE,
  principal_id  uuid   NOT NULL,
  role          text NOT NULL DEFAULT 'member' CHECK (role IN ('member','owner')),
  following     boolean NOT NULL DEFAULT true,
  joined_at     timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, principal_id)
);
CREATE INDEX channel_members_by_principal ON conversation.channel_members (principal_id);

CREATE TABLE conversation.dm_pairs (               -- dedupe 1:1 DMs
  low_id      uuid   NOT NULL,
  high_id     uuid   NOT NULL,
  channel_id  uuid   NOT NULL UNIQUE REFERENCES conversation.channels(id),
  PRIMARY KEY (low_id, high_id),
  CHECK (low_id < high_id)
);

CREATE TABLE conversation.forum_tags (
  id          uuid   PRIMARY KEY,
  channel_id  uuid   NOT NULL REFERENCES conversation.channels(id) ON DELETE CASCADE,
  name        text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 32),
  emoji       text,
  position    integer NOT NULL DEFAULT 0
);
CREATE TABLE conversation.thread_tags (
  thread_id   uuid   NOT NULL REFERENCES conversation.channels(id) ON DELETE CASCADE,
  tag_id      uuid   NOT NULL REFERENCES conversation.forum_tags(id) ON DELETE CASCADE,
  PRIMARY KEY (thread_id, tag_id)
);
```

### 5.5 Messaging (the hot path)

```sql
CREATE SCHEMA messaging;

-- Sequencing + fencing. One narrow row per channel; updated by its single owner.
CREATE TABLE messaging.channel_heads (
  channel_id       uuid   PRIMARY KEY,         -- → conversation.channels
  workspace_id     uuid  ,
  last_seq         bigint NOT NULL DEFAULT 0,
  last_message_id  uuid  ,
  owner_node       integer,
  owner_epoch      bigint NOT NULL DEFAULT 0,
  updated_at       timestamptz NOT NULL DEFAULT now()
) WITH (fillfactor = 70);

CREATE TABLE messaging.messages (
  channel_id            uuid     NOT NULL,
  id                    uuid     NOT NULL,     -- UUIDv7, minted by the ChannelActor (monotonic per channel)
  seq                   bigint   NOT NULL,     -- channel_seq of the creating event
  author_id             uuid     NOT NULL,     -- → identity.principals
  on_behalf_of          uuid  ,                -- agent messages: the delegating human
  kind                  smallint NOT NULL DEFAULT 0,  -- 0 default · 1 reply · 2 system · 3 thread_starter
  flags                 integer  NOT NULL DEFAULT 0,  -- bit0 edited · bit1 pinned · bit2 has_thread
                                                      -- bit3 suppress_embeds · bit4 also_sent_from_thread
  reply_to_id           uuid  ,
  thread_id             uuid  ,                -- → conversation.channels (kind=thread)
  thread_reply_count    integer  NOT NULL DEFAULT 0,
  thread_last_reply_id  uuid  ,
  key_id                uuid     NOT NULL,     -- DEK (workspace, author)
  body_ct               bytea    NOT NULL,     -- empty after delete (tombstone)
  body_nonce            bytea    NOT NULL CHECK (octet_length(body_nonce) = 12),
  body_format           smallint NOT NULL DEFAULT 1,  -- 1 = Kizuna markdown AST v1
  mention_user_ids      uuid[]   NOT NULL DEFAULT '{}',
  mention_role_ids      uuid[]   NOT NULL DEFAULT '{}',
  mention_everyone      boolean  NOT NULL DEFAULT false,
  attachment_ids        uuid[]   NOT NULL DEFAULT '{}',
  reaction_summary      jsonb    NOT NULL DEFAULT '{}'::jsonb,  -- {"👍":3,"c:9123":1}
  edited_at             timestamptz,
  deleted_at            timestamptz,
  created_at            timestamptz GENERATED ALWAYS AS (uuid_extract_timestamp(id)) VIRTUAL,  -- PG18: zero storage
  PRIMARY KEY (channel_id, id)
) PARTITION BY RANGE (id);
-- Partitions: monthly, created 3 months ahead by the maintenance job, e.g.
-- CREATE TABLE messaging.messages_2026_12 PARTITION OF messaging.messages
--   FOR VALUES FROM (uuidv7_floor('2026-12-01Z')) TO (uuidv7_floor('2027-01-01Z'))
--   WITH (fillfactor = 90);
CREATE INDEX messages_by_author ON messaging.messages (author_id, id);   -- DSR export / erasure / "from:"

-- Ordered, short-lived log of ALL channel changes, for resync (7 days).
CREATE TABLE messaging.channel_events (
  channel_id  uuid        NOT NULL,
  seq         bigint      NOT NULL,
  kind        smallint    NOT NULL,            -- created · edited · deleted · reaction± · pin± · thread_updated
  message_id  uuid  ,
  payload     bytea       NOT NULL,            -- protobuf ChannelEvent (content stays ciphertext)
  created_at  timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, seq, created_at)
) PARTITION BY RANGE (created_at);             -- daily partitions, drop after 7 days

CREATE TABLE messaging.message_revisions (     -- edit history (retained per policy)
  channel_id  uuid   NOT NULL,
  message_id  uuid   NOT NULL,
  revision    integer NOT NULL,
  editor_id   uuid   NOT NULL,
  key_id      uuid   NOT NULL,
  body_ct     bytea  NOT NULL,
  body_nonce  bytea  NOT NULL,
  created_at  timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, message_id, revision)
) PARTITION BY RANGE (message_id);             -- aligned with messages partitions

CREATE TABLE messaging.reactions (
  channel_id    uuid   NOT NULL,
  message_id    uuid   NOT NULL,
  emoji         text   NOT NULL CHECK (char_length(emoji) <= 64),   -- grapheme or 'c:<id>'
  principal_id  uuid   NOT NULL,
  created_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, message_id, emoji, principal_id)
) PARTITION BY RANGE (message_id);             -- aligned with messages partitions

CREATE TABLE messaging.pins (
  channel_id  uuid   NOT NULL,
  message_id  uuid   NOT NULL,
  pinned_by   uuid   NOT NULL,
  pinned_at   timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (channel_id, message_id)
);

CREATE TABLE messaging.saved_items (
  principal_id  uuid   NOT NULL,
  channel_id    uuid   NOT NULL,
  message_id    uuid   NOT NULL,
  remind_at     timestamptz,                   -- enqueues a durable reminder job
  done_at       timestamptz,
  created_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, channel_id, message_id)
);

CREATE TABLE messaging.scheduled_messages (
  id          uuid   PRIMARY KEY,
  author_id   uuid   NOT NULL,
  channel_id  uuid   NOT NULL,
  key_id      uuid   NOT NULL,
  body_ct     bytea  NOT NULL,
  body_nonce  bytea  NOT NULL,
  send_at     timestamptz NOT NULL,
  status      text NOT NULL DEFAULT 'scheduled' CHECK (status IN ('scheduled','sent','cancelled','failed')),
  job_id      text,                            -- durable job (Apalis task id) that will send it
  created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX scheduled_by_author ON messaging.scheduled_messages (author_id, send_at) WHERE status = 'scheduled';
```

**The write transaction (one per ChannelActor batch):**

```sql
BEGIN;
  INSERT INTO messaging.messages (...) SELECT * FROM unnest($1::uuid[], $2::uuid[], $3::bigint[], ...);
  INSERT INTO messaging.channel_events (...) SELECT * FROM unnest(...);
  INSERT INTO messaging.idempotency (...) SELECT * FROM unnest(...) ON CONFLICT DO NOTHING;
  INSERT INTO messaging.outbox (...) SELECT * FROM unnest(...);    -- domain events, same tx
  UPDATE messaging.channel_heads
     SET last_seq = $new_seq, last_message_id = $last_id, updated_at = now()
   WHERE channel_id = $channel AND owner_epoch = $epoch;      -- FENCE: 0 rows ⇒ ROLLBACK + step down
COMMIT;
```

**Edit with history in one statement (PG18 `RETURNING old`):**

```sql
WITH prev AS (
  UPDATE messaging.messages
     SET key_id = $3, body_ct = $4, body_nonce = $5, edited_at = now(), flags = flags | 1
   WHERE channel_id = $1 AND id = $2 AND deleted_at IS NULL
  RETURNING old.channel_id, old.id, old.key_id, old.body_ct, old.body_nonce)
INSERT INTO messaging.message_revisions (channel_id, message_id, revision, editor_id, key_id, body_ct, body_nonce)
SELECT channel_id, id, $6, $7, key_id, body_ct, body_nonce FROM prev;
```

The fenced head update likewise returns `old.last_seq, new.last_seq`. The actor checks the transition in the same round trip, and 0 rows means it has been fenced.

### 5.6 Read state and notifications

```sql
CREATE SCHEMA readstate;

CREATE TABLE readstate.read_states (
  principal_id          uuid   NOT NULL,
  channel_id            uuid   NOT NULL,
  workspace_id          uuid  ,
  last_read_seq         bigint  NOT NULL DEFAULT 0,
  last_read_message_id  uuid  ,
  mention_count         integer NOT NULL DEFAULT 0,
  updated_at            timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, channel_id)
) PARTITION BY HASH (principal_id);
-- 16 partitions, each WITH (fillfactor = 70): high-frequency HOT updates, coalesced by UserActor.

CREATE TABLE readstate.notification_prefs (
  principal_id  uuid   NOT NULL,
  scope_kind    smallint NOT NULL CHECK (scope_kind IN (0,1,2)),   -- 0 global · 1 workspace · 2 channel
  scope_id      uuid   NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',  -- nil = global
  level         text NOT NULL CHECK (level IN ('all','mentions','none')),
  muted_until   timestamptz,
  dnd_schedule  jsonb,                          -- {"tz":"Asia/Dhaka","days":[1..5],"from":"22:00","to":"08:00"}
  PRIMARY KEY (principal_id, scope_kind, scope_id)
);

CREATE TABLE readstate.notifications (          -- in-app inbox
  principal_id  uuid   NOT NULL,
  id            uuid   NOT NULL,
  kind          smallint NOT NULL,              -- mention · reply · thread_reply · reaction · system
  workspace_id  uuid  ,
  channel_id    uuid   NOT NULL,
  message_id    uuid  ,
  actor_id      uuid  ,
  read_at       timestamptz,
  PRIMARY KEY (principal_id, id)
) PARTITION BY RANGE (id);                      -- monthly, kept 90 days
```

### 5.7 Media

```sql
CREATE SCHEMA media;

CREATE TABLE media.attachments (
  id                  uuid   PRIMARY KEY,
  workspace_id        uuid  ,
  channel_id          uuid  ,
  message_id          uuid  ,                   -- NULL until the message is sent
  uploader_id         uuid   NOT NULL,
  state               text NOT NULL CHECK (state IN
                        ('uploading','scanning','ready','quarantined','failed','deleted')),
  quarantine_key      text,                     -- object in the quarantine bucket (raw upload)
  object_key          text UNIQUE,              -- final object: random, never user-controlled
  key_id              uuid   NOT NULL,          -- DEK (workspace, uploader)
  filename_ct         bytea  NOT NULL,
  filename_nonce      bytea  NOT NULL,
  content_type        text   NOT NULL,          -- sniffed, not trusted from client
  size_bytes          bigint NOT NULL CHECK (size_bytes BETWEEN 0 AND 104857600),
  sha256              bytea,
  width               integer,
  height              integer,
  duration_ms         integer,
  preview_object_key  text,
  created_at          timestamptz NOT NULL DEFAULT now(),
  deleted_at          timestamptz
);
CREATE INDEX attachments_by_channel  ON media.attachments (channel_id, id DESC) WHERE state = 'ready';
CREATE INDEX attachments_by_uploader ON media.attachments (uploader_id, id);
CREATE INDEX attachments_orphans     ON media.attachments (created_at) WHERE message_id IS NULL;

CREATE TABLE media.unfurls (                    -- shared link-preview cache
  url_hash     bytea PRIMARY KEY,               -- SHA-256(normalised URL)
  url          text  NOT NULL,
  title        text,
  description  text,
  image_object_key text,
  fetched_at   timestamptz NOT NULL DEFAULT now(),
  expires_at   timestamptz NOT NULL
);
```

**File encryption flow.**
1. The client uploads to a *quarantine* bucket through a short-lived presigned URL.
2. A `media` job scans the file, sniffs its type, then **encrypts it with the DEK** (chunked AEAD: 64 KiB segments, each with its own nonce) into the final bucket, and deletes the quarantine object.
3. Downloads stream through the media service, which checks permissions, decrypts and streams the file, authorised by a short-lived signed token scoped to one attachment.

Because no file ever sits at rest in plaintext, crypto-shredding covers files too.

### 5.8 Search (derived, not in Postgres)

**OpenSearch 3.10** (Apache-2.0), fed by the search indexer consuming JetStream events.

| Index (alias) | Documents | Key fields |
|---|---|---|
| `kizuna-messages-v1` | one per message (edits overwrite; deletes remove) | `message_id`, `channel_id`, `workspace_id`, `author_id`, `created_at`, `body` (multi-field: language analyzer + `edge_ngram` for prefix + `icu_folding`), `has` (file/link/image/pin), `thread_id`, `mentions` |
| `kizuna-files-v1` | one per ready attachment | filename (analyzed), content type, size, uploader, channel, workspace, created |
| `kizuna-people-v1` | one per member per workspace | display name, username, nickname (edge n-grams for typeahead), roles |
| `kizuna-channels-v1` | one per channel | name, topic, kind, private flag |

- **Routing and sharding:** documents are routed by `workspace_id`, so a workspace's documents sit on one shard and queries hit one shard. At the design point each index has 1 primary shard and 0 replicas (single node); replicas come with a second OpenSearch node.
- **Permission-aware queries:** every query carries a `terms` filter on `channel_id` for the channels the user can view. That list comes from the WorkspaceActor's `PermissionSnapshot` (L0 cache). Results are re-checked when hydrated. **Search never returns a channel the user cannot read** (property-tested, slice 12.2).
- **Relevance:** BM25 with a recency decay (`gauss` on `created_at`), boosts for exact phrase matches, the user's own channels and messages from people they talk to often. `highlight` returns snippets.
- **Hydration:** OpenSearch stores only what it needs for ranking and highlighting. Results are hydrated from Postgres (or the L0/L1 caches), then decrypted, permission-checked and returned.
- **Data protection:** the index contains plaintext terms, so it is classified *Restricted*. It runs on an encrypted volume with the OpenSearch security plugin, TLS and a role limited to `kizuna-*`. Erasure runs `delete_by_query` on `author_id`; retention deletes by `created_at` range; `regulated_phi` workspaces can opt out of indexing.
- **Zero-downtime reindex:** versioned indices behind aliases (`kizuna-messages-v2` built by a durable `reindex` job, then the alias flips). `kizuna search reindex` triggers it.
- **Dev fallback:** `kizuna serve --dev` can use an embedded Tantivy index behind the same `SearchEngine` port, so search works on a laptop without OpenSearch.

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

CREATE TABLE compliance.dsr_requests (          -- data-subject requests (GDPR Art. 15–20)
  id             uuid   PRIMARY KEY,
  principal_id   uuid   NOT NULL,
  kind           text NOT NULL CHECK (kind IN ('access_export','erasure','rectification','restriction')),
  status         text NOT NULL CHECK (status IN ('received','verifying','grace_period','running','blocked_by_hold','completed','rejected')),
  requested_at   timestamptz NOT NULL DEFAULT now(),
  due_at         timestamptz NOT NULL,          -- statutory deadline (≤ 1 month)
  completed_at   timestamptz,
  artifact_key   text,                          -- export ZIP object key (expires)
  evidence_hash  bytea                          -- hash of completion evidence in audit
);

CREATE TABLE compliance.consents (
  principal_id   uuid   NOT NULL,
  purpose        text NOT NULL,                 -- 'tos','privacy_policy','product_analytics'
  version        text NOT NULL,
  granted_at     timestamptz NOT NULL,
  withdrawn_at   timestamptz,
  PRIMARY KEY (principal_id, purpose, version)
);

-- ── Erasure ledger: main Postgres (contains no secrets), mirrored to the kizuna-ledger bucket ──
CREATE TABLE compliance.erasure_ledger (        -- append-only; replayed after ANY restore
  id            uuid   PRIMARY KEY,
  key_ids       text[] NOT NULL,                -- KeyStore key references destroyed
  reason        text NOT NULL CHECK (reason IN ('user_erasure','workspace_deletion','retention')),
  subject_ref   bytea NOT NULL,                 -- HMAC(principal_id/workspace_id): no PII in the ledger
  executed_at   timestamptz NOT NULL DEFAULT now()
);
```

**KeyStore (where data keys live).** Crypto-shredding only works if *key* backups expire sooner than *data* backups. pgBackRest backs up a whole Postgres cluster, so a key table inside the main instance would share its 12-month retention. The design point therefore keeps wrapped DEKs **outside Postgres**, behind a `KeyStore` port:

| Adapter | When | Layout |
|---|---|---|
| **OpenBao KV v2** (design point, already deployed) | default | `kizuna/keys/{scope}/{workspace_id}/{principal_id}` → `{ wrapped_dek, kek_ref, algorithm, created_at, active_version }`; old versions kept for decryption after rotation; erasure = `destroy` all versions. Snapshots kept 35 days |
| **Dedicated Postgres cluster** (growth, when the key count or rate outgrows OpenBao KV) | stage 3+ | the schema below, on its own tiny cluster with its own 35-day pgBackRest stanza |

`key_id` columns in the main database store the KeyStore reference (a UUIDv7 that maps to the KV path). The KeyCache (Architecture §11.2) means OpenBao is contacted only on a cache miss, roughly once per (workspace, author) per hour, so the extra network hop to the Dokploy server is not on the hot path.

```sql
-- Growth adapter only: dedicated Postgres cluster for keys
CREATE SCHEMA keyvault;

CREATE TABLE keyvault.data_keys (
  id            uuid   PRIMARY KEY,
  scope         smallint NOT NULL CHECK (scope IN (1,2,3,4)),
                -- 1 = (workspace, principal) content · 2 = principal personal (profile, DMs)
                -- 3 = workspace shared (system messages, exports) · 4 = system
  workspace_id  uuid  ,
  principal_id  uuid  ,
  wrapped_dek   bytea,                         -- NULL once destroyed
  kek_ref       text   NOT NULL,               -- OpenBao transit key name + version
  algorithm     text   NOT NULL DEFAULT 'AES-256-GCM',
  active        boolean NOT NULL DEFAULT true, -- rotation: new key active, old kept for decrypt
  created_at    timestamptz NOT NULL DEFAULT now(),
  destroyed_at  timestamptz,
  CHECK ((destroyed_at IS NULL) = (wrapped_dek IS NOT NULL))
);
CREATE UNIQUE INDEX data_keys_one_active ON keyvault.data_keys
  (scope, COALESCE(workspace_id, uuid_nil()), COALESCE(principal_id, uuid_nil())) WHERE active;

```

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
  ip            inet,                          -- scrubbed to NULL after 90 days
  user_agent    text,
  request_id    uuid,
  trace_id      bytea,
  details       jsonb       NOT NULL DEFAULT '{}'::jsonb,   -- never message content
  prev_hash     bytea       NOT NULL,
  hash          bytea       NOT NULL,          -- SHA-256(prev_hash ‖ canonical(event))
  PRIMARY KEY (id, occurred_at)
) PARTITION BY RANGE (occurred_at);            -- monthly; default retention 6 years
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

### 5.12 Outbox, inbox, idempotency and jobs (one copy per context schema)

```sql
-- Transactional outbox (example for messaging; same shape in every context schema)
CREATE TABLE messaging.outbox (
  id          uuid   PRIMARY KEY DEFAULT uuidv7(),  -- = event_id = JetStream Nats-Msg-Id (dedupe)
  subject     text   NOT NULL,                      -- 'evt.messaging.p17.message_created'
  payload     bytea  NOT NULL,                      -- protobuf EventEnvelope
  created_at  timestamptz NOT NULL DEFAULT now()
);

-- Consumer de-duplication ("inbox") for idempotent Postgres projections
CREATE TABLE messaging.inbox (
  consumer     text NOT NULL,
  event_id     uuid NOT NULL,
  processed_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (consumer, event_id)
);

-- Command idempotency (24 h; hot copies also in Valkey)
CREATE TABLE messaging.idempotency (
  principal_id  uuid   NOT NULL,
  key           uuid   NOT NULL,
  command       text   NOT NULL,
  result        bytea  NOT NULL,                    -- serialised Reply
  created_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (principal_id, key)
);

-- ── jobs: apalis-postgres manages its own `apalis` schema; these are OUR additions ──
CREATE SCHEMA jobs;

CREATE TABLE jobs.unique_keys (                 -- Oban-style unique jobs
  kind         text   NOT NULL,
  unique_hash  bytea  NOT NULL,                 -- hash of selected args
  job_id       text   NOT NULL,                -- Apalis task id
  expires_at   timestamptz NOT NULL,
  PRIMARY KEY (kind, unique_hash)
);

CREATE TABLE jobs.queue_controls (              -- pause/resume + rate limits + global concurrency
  queue            text PRIMARY KEY,
  paused           boolean NOT NULL DEFAULT false,
  rate_per_sec     numeric,                      -- NULL = unlimited
  global_max_running integer,                    -- NULL = per-node limits only
  updated_by       uuid  ,
  updated_at       timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE jobs.dead_letters (                -- exhausted jobs, listed and replayable with `kizuna jobs`
  job_id       text PRIMARY KEY,                -- Apalis task id
  queue        text NOT NULL,
  kind         text NOT NULL,
  args         bytea NOT NULL,                  -- never plaintext user content (IDs + ciphertext only)
  last_error   text NOT NULL,
  attempts     integer NOT NULL,
  failed_at    timestamptz NOT NULL DEFAULT now()
);
```

**Outbox relay algorithm** (one active relay per context, held by an advisory lock):

```
loop:
  BEGIN
    rows = SELECT … FROM ctx.outbox ORDER BY id LIMIT 500 FOR UPDATE SKIP LOCKED
    for r in rows: jetstream.publish(r.subject, r.payload, header Nats-Msg-Id = r.id)  -- await acks
    DELETE FROM ctx.outbox WHERE id = ANY(rows.ids)
  COMMIT
  (crash after publish, before commit ⇒ republish ⇒ JetStream de-dup window (10 min) drops duplicates)
  wake on LISTEN ctx_outbox (NOTIFY from the writer) or every 100 ms
```

## 6. Access patterns and indexes

| # | Access pattern | Query shape | Served by | p99 target |
|---|---|---|---|---|
| 1 | Session auth (every connect) | `sessions WHERE token_hash = $1` | unique index + 30 s in-memory cache | < 1 ms |
| 2 | Login | `principals WHERE username = $1` | unique index | < 2 ms (+ Argon2 ~50 ms) |
| 3 | Sidebar bootstrap | channels by workspace + `channel_heads` by IDs + `read_states` by principal | `channels_sidebar`, PKs | < 20 ms |
| 4 | Unread computation | `channel_heads.last_seq > read_states.last_read_seq` | in memory (UserActor) | < 1 ms |
| 5 | **History page** | `messages WHERE channel_id=$1 AND id < $2 ORDER BY id DESC LIMIT 50` | PK `(channel_id, id)` per partition + ordered partition scan (stops early) | < 5 ms |
| 6 | Jump to message | two queries around `$id` (`<` and `>=`) | PK | < 8 ms |
| 7 | **Resync** | `channel_events WHERE channel_id=$1 AND seq > $2 ORDER BY seq LIMIT 500` | PK | < 5 ms |
| 8 | Thread list | `channels WHERE parent_id=$1 AND kind='thread' ORDER BY id DESC` | `channels_threads` | < 5 ms |
| 9 | Reactions who-list | `reactions WHERE channel_id=$1 AND message_id=$2 AND emoji=$3` | PK prefix | < 3 ms |
| 10 | Member list page | `members WHERE workspace_id=$1 AND status='active' ORDER BY joined_at LIMIT 100` | `members_active_by_ws` | < 10 ms |
| 11 | Permission snapshot build | roles + member_roles + overwrites by workspace | indexes by workspace | < 100 ms (rare) |
| 12 | Inbox | `notifications WHERE principal_id=$1 ORDER BY id DESC LIMIT 50` | PK | < 5 ms |
| 13 | DSR export / erasure scan | `messages WHERE author_id=$1` (batched by id) | `messages_by_author` | batch job |
| 14 | Audit viewer | `audit.events WHERE workspace_id=$1 AND occurred_at BETWEEN …` | `audit_by_ws` | < 50 ms |
| 15 | Channel files | `attachments WHERE channel_id=$1 AND state='ready' ORDER BY id DESC` | `attachments_by_channel` | < 10 ms |

At the design point every query goes to the single Postgres instance. *(Growth: reads that tolerate staleness (5, 6, 8, 10, 12, 15) move to read replicas when replica replay LSN ≥ the session's last-write LSN, which preserves read-your-writes.)*

---

## 6.1 PostgreSQL 18 features we rely on

All of these were verified against the local **PostgreSQL 18.7** (Postgres.app) in a rolled-back transaction.

| PG18 feature | Where we use it | Benefit |
|---|---|---|
| **`uuidv7()`** + `uuid_extract_timestamp()` (IMMUTABLE) | All primary keys (§3); partition bounds via `uuidv7_floor()` | Time-ordered keys with no ID service; creation time is free |
| **Virtual generated columns** (the new default) | `messages.created_at` from `id` | Zero storage on the largest table |
| **`RETURNING old.* / new.*`** | Message edits write their revision in one statement; the fenced `channel_heads` update returns the old and new seq | Fewer round trips, atomic history |
| **Temporal keys `WITHOUT OVERLAPS`** (+ `btree_gist`) | `access.bans`, `access.timeouts` | Moderation history kept; overlapping sanctions rejected by the DB |
| **B-tree skip scan** | `channel_overwrites (channel_id, target_kind, target_id)` serves lookups by `(channel_id, target_id)`; `audit_by_target (target_kind, target_id, …)` serves lookups by `target_id` | Fewer indexes, so less RAM and write cost on a 2 GB box |
| **Asynchronous I/O** (`io_method = worker`, the default) | Sequential scans, vacuum and bitmap scans: retention sweeps, rebuild jobs, autovacuum | Faster background work on the same core. `io_uring` only on Linux builds with liburing (not needed at 1 vCPU) |
| **Data checksums on by default** (`initdb`) | Whole cluster; pgBackRest verifies page checksums during backup | Silent corruption is detected (an integrity control for SOC 2 / HIPAA) |
| **`NOT NULL … NOT VALID`** | Online migrations (§13) | Add NOT NULL without a long table lock, `VALIDATE` later |
| **`pg_upgrade` keeps planner statistics** | Future major upgrades (19+) | No slow post-upgrade `ANALYZE` window |
| **MD5 deprecated** | `password_encryption = scram-sha-256`; OpenBao issues SCRAM roles | Stronger DB credentials |
| **`pg_stat_io`** (now including WAL) and `EXPLAIN` with `BUFFERS` by default | OpenObserve **Database** dashboard (sampled by `kizuna`); slow-query analysis | I/O visibility without extra tools |

Not used: PG18's OAuth authentication. OpenBao dynamic credentials already cover database access.

## 7. Partitioning, maintenance and tuning

| Table | Strategy | Granularity | Retention mechanics |
|---|---|---|---|
| `messaging.messages` | RANGE (`id`) | monthly | per-workspace and per-channel policies → batched delete jobs. The deployment-wide maximum (if any) → partition drop |
| `messaging.message_revisions`, `messaging.reactions` | RANGE (`message_id`) | monthly, aligned | follow message retention |
| `messaging.channel_events` | RANGE (`created_at`) | daily | **drop partitions older than 7 days** |
| `readstate.read_states` | HASH (`principal_id`) | 16 partitions | n/a |
| `readstate.notifications` | RANGE (`id`) | monthly | drop after 90 days |
| `audit.events` | RANGE (`occurred_at`) | monthly | 6 years (configurable) → detach → archive to WORM → drop |
| `apalis.*` (jobs) | as provided | n/a | completed jobs pruned after 7 days |

- **Maintenance job** (`maintenance` queue, cron hourly) creates partitions 3 months ahead, drops expired ones, prunes `idempotency` (> 24 h), `inbox` (> 7 days) and `jobs.unique_keys` (expired), and refreshes statistics on new partitions.
- **Hot tables** (`channel_heads`, `read_states`) use `fillfactor 70`, `autovacuum_vacuum_scale_factor = 0.01` and `autovacuum_vacuum_cost_limit` raised, so updates stay HOT and bloat stays low.
- **Server settings for the design point (1 vCPU / 2 GB, Postgres ≈ 450 MB budget)** in `deploy/postgresql.small.conf`:

  ```ini
  shared_buffers = 256MB
  effective_cache_size = 768MB
  work_mem = 4MB
  maintenance_work_mem = 64MB
  max_connections = 40              # app uses ≤ 30; no PgBouncer needed on one node
  max_worker_processes = 2
  max_parallel_workers_per_gather = 0   # one core: parallel query only adds overhead
  synchronous_commit = on           # ack = fsync'd WAL
  wal_compression = zstd
  wal_level = replica
  archive_mode = on
  archive_command = 'pgbackrest --stanza=kizuna archive-push %p'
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
  ```

  *Growth:* add `synchronous_standby_names = 'ANY 1 (standby_a)'` for RPO 0, and PgBouncer only once several app nodes share a database.
- **Pools:** one small `sqlx` pool per context (bulkheads). The total across all contexts is ≤ 30 connections at the design point (messaging 8, identity 3, jobs 4, the others 2 each). Each pool has acquire timeouts and a circuit breaker (Architecture §8).
- **Driver:** `sqlx` everywhere (compile-time-checked SQL, built-in pool and per-module migrations; Apalis requires it). `tokio-postgres` (rust-postgres) is faster for raw throughput thanks to automatic pipelining; if Phase 6 profiling shows the message writer is the bottleneck, only the messaging module switches, behind its `MessageStore` port.
- **Batching:** ChannelActor writes use multi-row `INSERT … SELECT unnest(…)`, one round trip per batch. Read-state updates are coalesced (1–2 s) by UserActor.

---

## 8. Capacity and growth

| Assumption | Value |
|---|---|
| Messages / DAU / day | 40 |
| Average message row (ciphertext + metadata + index share) | ≈ 0.4 KB |
| Peak-to-average | 10× |

**At the design point (1 vCPU / 2 GB):**

| Metric | 20k DAU | 50k DAU (upper end for one small box) |
|---|---|---|
| Concurrent connections (≈ 20–25 % of DAU) | ~5k | ~10k |
| Messages / day | 0.8 M | 2 M |
| Avg / peak writes per second | ~9 / ~90 | ~23 / ~230 (well under the 1,000 msgs/s target) |
| Message storage growth | ~320 MB / day · ~115 GB / year | ~0.8 GB / day · ~290 GB / year |
| Postgres working set | fits in `shared_buffers` + page cache (recent partitions only) | recent 1–2 monthly partitions hot |

On one box the first limit you hit is **disk**, not CPU. Retention policies, attachment storage in SeaweedFS (not on the node), and a 100 GB+ volume keep this comfortable. Throughput has roughly 4× headroom.

**Growth reference (for when the stages in Architecture §12.5 are needed):**

| Metric | 1 M DAU | 10 M DAU |
|---|---|---|
| Messages / day | 40 M | 400 M |
| Avg / peak writes per second | ~460 / ~4.6 k | ~4.6 k / ~46 k |
| Message storage growth | ~16 GB / day · ~6 TB / year | ~160 GB / day · ~58 TB / year |
| Storage stage | 4 (messaging on its own cluster) | 5 (Citus, distributed by `channel_id`) |

**Triggers to move a stage:** CPU > 70 % sustained; RAM budget exceeded; disk > 70 %; sustained write IOPS > 60 % of provisioned; p99 history query > 20 ms.

**Path to sharding:** **Citus 14** (AGPL-3.0; supports Postgres 18). `messages`, `channel_events`, `reactions` and the other per-channel tables become distributed tables with `channel_id` as the distribution column, all co-located, so every history read and write for a channel hits one worker and stays plain SQL. Workspace-wide tables (`directory`, `identity`) stay on the coordinator as reference or local tables. Shards rebalance online with `citus_rebalance_start()`. The `MessageStore` port already takes `channel_id` on every call, so the app does not change. Fallbacks, if Citus ever stops fitting: an app-level shard map `channel_id → messaging cluster` in `directory` with a durable `migrate_channel` job (copy, verify, flip the entry with an epoch bump, delete), or **Apache Cassandra** (Apache-2.0) for `messages` / `channel_events` / `reactions` only, keyed `((channel_id, bucket), id)`.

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
}
```

**Rule:** events carry IDs and ciphertext, never plaintext user content. A consumer that needs plaintext (the search indexer) must hold decrypt rights through the KeyCache, and that access is audited. `data_class` lets generic consumers, such as analytics, drop anything above `INTERNAL`.

### 9.2 Streams and subjects

| JetStream stream | Subjects | Retention (age / max bytes at design point) | Replicas (single node → cluster) | Main consumers |
|---|---|---|---|---|
| `EVT_IDENTITY` | `evt.identity.>` | 30 days / 64 MB | 1 → 3 | directory, compliance, audit, realtime |
| `EVT_DIRECTORY` | `evt.directory.>` | 30 days / 64 MB | 1 → 3 | access, conversation, messaging projections, search, realtime |
| `EVT_ACCESS` | `evt.access.>` | 30 days / 64 MB | 1 → 3 | WorkspaceActors (snapshot rebuild), search (ACL), cache invalidation |
| `EVT_CONVERSATION` | `evt.conversation.>` | 30 days / 64 MB | 1 → 3 | messaging projection, access, search |
| `EVT_MESSAGING` | `evt.messaging.p{0..63}.>` | 7 days / 1 GB | 1 → 3 | **search indexer (OpenSearch)**, notify, compliance, analytics |
| `EVT_MEDIA` | `evt.media.>` | 7 days / 64 MB | 1 → 3 | messaging (attachment ready), search |
| `AUDIT` | `audit.>` | work queue (until acked) / 256 MB | 1 → 3 | AuditWriter × 16 chain streams |
| `OPS` | `ops.>` | 1 hour / 16 MB (memory) | 1 | `kizuna ops` CLI, metrics |
| `DLQ` | `dlq.{consumer}.>` | 30 days / 64 MB | 1 → 3 | `kizuna dlq ls` / `kizuna dlq replay`, OpenObserve alerts |

File storage for every stream except `OPS`. Discard policy is `old` for event streams and `new` (reject + alert) for `AUDIT`, so audit events are never silently dropped. Messaging subjects carry a **partition token** `p = hash(channel_id) % 64`, so consumers scale out while keeping per-channel ordering.

**Core NATS subjects** (not persisted): `rt.ch.{channel_id}` · `rt.ws.{workspace_id}.activity` · `rt.user.{principal_id}` · `rt.presence.{workspace_id}.{shard}` · `cmd.node.{node_id}` (request/reply) · `cache.inval.{kind}`.

**KV buckets:** `kizuna_nodes` (membership, TTL 5 s) · `kizuna_owners` (ownership leases, TTL 10 s) · `kizuna_config` · `kizuna_flags`.

### 9.3 Delivery semantics

| Hop | Guarantee | How |
|---|---|---|
| DB change → outbox | atomic | same transaction |
| Outbox → JetStream | at-least-once, effectively once | ack before delete + `Nats-Msg-Id` de-dup window |
| JetStream → consumer | at-least-once, ordered per partition | durable pull consumers, explicit ack, `max_deliver = 10` |
| Consumer → Postgres projection | effectively once | `inbox` row in the **same transaction** as the projection update |
| Consumer → OpenSearch / webhook / push | effectively once | idempotent by `event_id` (document id = message id; versioned updates) |
| Poison event | isolated | after `max_deliver` → `DLQ` + alert; the consumer moves on |
| Realtime fan-out (core NATS) | best effort | gaps repaired by `channel_seq` resync |

### 9.4 Schema evolution

- Protobuf only, so changes are additive. `buf breaking` runs in CI against `main`.
- A breaking change means a new event `type` or `version`. Producers dual-publish during migration, and consumers keep **upcasters** (old version → current struct).
- `cargo xtask event-catalog` generates a catalogue (event, owner, data class, consumers, retention) into `docs/events.md`. That catalogue is our **data contract** register.

### 9.5 Replay and backfill

- **Within stream retention:** reset a durable consumer to a sequence or time and re-run it. Inbox de-dup and idempotent handlers make this safe.
- **Beyond retention:** the `rebuild_projection` durable job scans the source tables in Postgres (the truth) and regenerates the projection. Search full rebuild, permission snapshots and analytics backfill all use it.
- Rebuilds run on the `maintenance` queue with rate limits, so they never starve live traffic.

---

## 10. Derived data, analytics and data quality

### 10.1 Projections owned by each context

| Projection | Owner | Built from | Purpose |
|---|---|---|---|
| channel → workspace / kind / private | messaging | `conversation` stream | route and authorise without cross-context SQL |
| member roles + overwrites → `PermissionSnapshot` | access (WorkspaceActor) | own tables + `directory` stream / `conversation` stream | O(1) permission checks |
| principal display cache | gateway | `identity` stream | render names and avatars in events without lookups |
| OpenSearch indices | search | `EVT_MESSAGING`, `EVT_MEDIA`, `EVT_ACCESS`, `EVT_DIRECTORY` | full-text search, people and channel typeahead |
| notification inbox | readstate | `messaging` stream | mentions and replies |

### 10.2 Analytics (Phase 15+)

- An `analytics` consumer writes daily aggregates into a small `analytics` schema in Postgres (and can export Parquet for DuckDB). It reads all event streams and keeps only `data_class ≤ INTERNAL`: metadata (event type, timestamps, workspace size buckets, latency histograms), **never content**. No extra server; ClickHouse (Apache-2.0) only if volumes ever require it.
- Identifiers are **pseudonymised** with `HMAC(id, analytics_key_year)`. The key is rotated yearly, so cross-year linkage is impossible.
- Analytics requires the `product_analytics` consent (Art. 6/7), checked at ingestion. Withdrawing consent deletes that user's rows (by pseudonym) in a durable job.
- Uses: DAU/WAU, message rates, feature adoption, capacity planning, SLO trends.

### 10.3 Data quality and reconciliation (nightly `maintenance` jobs)

| Check | Rule | Action on failure |
|---|---|---|
| Head consistency | `channel_heads.last_seq = max(messages.seq)` for channels active in the last 24 h | alert + repair job |
| Reaction summaries | recompute a 1 % sample from `reactions` | fix + metric |
| Orphan attachments | `message_id IS NULL` and older than 24 h | delete object + row |
| Cross-context references | e.g. members whose principal is `erased`, overwrites for deleted channels | emit repair events |
| Event-log consumer lag and horizon | lag < 5 s p99; xmin horizon not stalled | alert |
| Audit chain | `tools/audit-verify` over yesterday's events + anchors | **security incident** |
| Backup restorability | latest backup restored to scratch, checks pass | page on-call |
| Key coverage | every `key_id` referenced exists (active or destroyed) | alert |

Results feed metrics, the OpenObserve **Data health** dashboard and its alerts.

---

## 11. Backup, disaster recovery, retention and erasure

### 11.1 Backups

| Store | Method | Frequency | Retention | Location |
|---|---|---|---|---|
| Postgres | pgBackRest: full + diff + continuous WAL archive (`archive_timeout = 60`), compressed and encrypted (repo cipher) | full weekly, diff daily, WAL continuous | 35 days PITR + monthly fulls for 12 months | **SeaweedFS on the Dokploy server** (off the app node), `kizuna-backups` bucket with write-only credentials for the node (no delete). Optional second off-site copy with rclone |
| Data keys (OpenBao KV v2, §5.9) | OpenBao snapshot (Dokploy-scheduled) | daily | **35 days only** | separate SeaweedFS bucket and credentials |
| Erasure ledger copy | appended object per erasure | on each erasure | forever | `kizuna-ledger` bucket (object lock where SeaweedFS supports it, otherwise write-only credentials) |
| SeaweedFS objects (attachments) | SeaweedFS replication / volume backup on the Dokploy side | continuous | versions 35 days | Dokploy server |
| JetStream | **not** backed up | n/a | n/a | rebuildable (outbox + Postgres) |
| Valkey | **not** backed up (pure cache, no persistence) | n/a | n/a | refills on demand |
| OpenSearch | daily snapshot to SeaweedFS (speeds up recovery) | daily | 7 days | rebuildable from Postgres (`kizuna search reindex`) |

### 11.2 RPO / RTO

| Scenario | RPO | RTO |
|---|---|---|
| `kizuna` crash / node reboot | **0** (acked = fsync'd) | < 5 s / time to boot |
| Postgres crash | **0** | seconds (crash recovery) |
| Logical corruption / bad migration | to any second within 35 days (PITR) | < 1 h |
| Total loss of the app node (design point) | **≤ 60 s** (WAL archive interval) | < 1 h (new node + pgBackRest restore from SeaweedFS) |
| *(Growth stage 2)* Postgres node loss with a sync standby | **0** | < 1 min (Patroni failover) |

A **monthly automated restore drill** restores to a scratch cluster, replays the erasure ledger, runs §10.3 checks and records the measured RTO as SOC 2 / HIPAA evidence.

### 11.3 Retention

Precedence: **legal hold > channel policy > workspace policy > deployment default** (default: keep forever, unless the workspace sets a policy).

The `retention_sweep` job (cron, daily, `compliance` queue) works like this:

1. For each policy, compute the cutoff ID with `uuidv7_floor(now() - keep_days)`.
2. Skip any rows covered by an active legal hold.
3. Delete in batches of 5,000 by `(channel_id, id < cutoff)`, and cascade to `reactions`, `message_revisions`, `pins`, `attachments` (objects too) and search documents.
4. Write an evidence record (counts, ranges, policy ID) to audit.
5. Rate-limit the work so it never competes with live traffic.

### 11.4 Erasure and backups (crypto-shredding that survives restores)

1. Erasure destroys the subject's DEKs in the **KeyStore** (OpenBao KV v2 `destroy`, which permanently removes all versions) and appends an entry to `compliance.erasure_ledger` **and** to the `kizuna-ledger` bucket.
2. Postgres backups still contain ciphertext, but **ciphertext without a DEK is unreadable**.
3. OpenBao snapshots still contain the wrapped DEK for **at most 35 days**. During that window:
   - any restore of OpenBao (or of Postgres) **must replay the erasure ledger from the `kizuna-ledger` bucket before the system becomes ready** (`/readyz` stays false until the replay is done). The bucket copy is authoritative because a Postgres point-in-time restore could predate recent erasures;
4. After 35 days no backup holds the key, and the erasure is **complete and certified**. The DSR record is updated and the user is notified.
5. Plaintext metadata (IDs, timestamps) remains as a pseudonymous "Deleted user" shell, which keeps channel history consistent. The username is replaced and the profile is wiped.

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
| identity.pin_credentials | Confidential | (hashed) | account lifetime | (no) | delete |
| identity.profiles | Confidential / Restricted | bio, status text | account lifetime | ✓ | wipe |
| identity.devices / sessions | Confidential | (token hashed) | 90 days after last use | ✓ | delete |
| directory.members | Confidential | n/a | membership + 30 days | ✓ | delete nickname, status `left` |
| access.* | Internal | n/a | lifetime of the workspace | ✓ (own roles) | delete member rows |
| conversation.channels | Internal / Confidential (names, topics) | n/a | workspace lifetime | ✓ (DMs) | n/a (shared object) |
| messaging.messages | Restricted | body | policy | ✓ (authored) | **crypto-shred** (DEK destroyed) |
| messaging.message_revisions | Restricted | body | policy | ✓ | crypto-shred |
| messaging.reactions / pins / saved_items | Internal | n/a | follow message | ✓ | delete own rows |
| readstate.* | Internal | n/a | lifetime / 90 days (inbox) | ✓ | delete |
| media.attachments + objects | Restricted | filename, bytes | policy | ✓ (files included) | crypto-shred + delete objects |
| compliance.consents | Confidential | n/a | lifetime + 6 years (proof) | ✓ | keep (legal basis), pseudonymised |
| audit.events | Confidential | n/a | 6 years | ✓ (own security events) | kept (legal obligation, Art. 17(3)(b)); IP scrubbed after 90 days |
| integration.agent_grants / approvals | Confidential | n/a | lifetime + 1 year | ✓ | revoke + keep for audit |
| OpenSearch indices | Restricted | (encrypted volume) | follows messages | (no) (derived) | `delete_by_query` by author |
| Valkey cache | Internal / Confidential (no plaintext content by rule) | n/a | TTL-bound | (no) | keys by principal deleted |

### 12.3 DSR export package

`export.zip` contains `manifest.json` (file list + SHA-256 of each file + generation time), `profile.json`, `account.json` (principal, devices, sessions), `memberships.json`, `messages/{workspace}/{channel}.jsonl` (authored messages, decrypted, with edit history), `reactions.json`, `saved.json`, `notifications_prefs.json`, `consents.json`, `security_log.json` (own audit events) and `files/…` (own uploads). The ZIP is generated by a durable workflow job, encrypted at rest, and available for 7 days through a single-use link.

---

## 13. Migrations and schema evolution

- **Tooling:** `sqlx migrate`, one migration directory per context crate (`crates/server/ctx-*/migrations`), run by the `kizuna_migrator` role in a pre-deploy job.
- **Expand / contract:** add a nullable column or new table → deploy code that writes both → backfill with a durable job (rate-limited) → switch reads → deploy → drop the old structure in a later release.
- **Safety:** `squawk` lints every migration in CI (no table rewrites, no `ACCESS EXCLUSIVE` locks on hot tables, `CREATE INDEX CONCURRENTLY` run outside a transaction, `NOT VALID` + `VALIDATE CONSTRAINT` for new constraints). A `lock_timeout = '3s'` guard makes migrations fail fast instead of queueing behind traffic.
- **Testing:** every migration runs in CI against an empty database **and** against a synthetic large dataset (generated by `tools/loadgen --seed`). **Production data is never copied to non-production.**
- **Partition DDL** is generated by the maintenance job, not by migrations.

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
| 2 | `jobs.*` (+ apalis-postgres schema), outbox / inbox / idempotency pattern, JetStream streams, `audit.events` skeleton |
| 3 | `identity.*`, KeyStore in OpenBao (personal scope), `audit.anchors` |
| 4 | `directory.*` |
| 5 | `conversation.categories`, `conversation.channels`, `conversation.channel_members` |
| 6 | `messaging.channel_heads`, `messaging.messages`, `messaging.channel_events`, KeyStore (workspace-author scope) |
| 7 | `messaging.message_revisions`, `reactions`, `pins`, `saved_items`, `scheduled_messages` |
| 8 | `readstate.read_states` |
| 9 | `conversation.dm_pairs`, `forum_tags`, `thread_tags` |
| 10 | `access.*` |
| 11 | `media.*` |
| 12 | OpenSearch indices (`kizuna-messages-v1`, `-files-v1`, `-people-v1`, `-channels-v1`) |
| 13 | `readstate.notification_prefs`, `readstate.notifications` |
| 14 | `compliance.*` (incl. `erasure_ledger`) |
| 15 | `analytics` aggregates; Citus distribution only if ever needed |
| 16 | identity credentials for production (webauthn, password, TOTP, SSO, SCIM) |
| 18 | `integration.webhooks`, `integration.api_tokens` |
| 19 | `integration.agent_grants`, `integration.approvals` |
