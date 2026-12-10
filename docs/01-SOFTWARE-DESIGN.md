# Kizuna: Software Design

Revised 2026-12-04 after the [pre-Phase-2 review](REVIEW-before-phase-2.md).

> **Name:** Kizuna (kee-ZOO-nah): Japanese for the deep, lasting bonds between people
> **Stack:** Rust server (Tokio tasks, kameo for long-lived stateful tasks only, our own Postgres durable jobs, fastwebsockets) · Rust desktop client (GPUI) · PostgreSQL 18 (system of record; sequences each channel) · ZITADEL (sign-up and sign-in, OIDC) · SpiceDB (permissions, Zanzibar) · NATS + JetStream (events and cluster messaging, behind ports, added at their first consumer) · Valkey (shared cache, from clustering) · OpenSearch (search) · OpenObserve (observability, one container) · SeaweedFS (objects) · OpenBao (keys and secrets)
> **Shape:** **one clusterable server binary (`kizuna`) + one client binary (`kizuna-desktop`)**. The same server binary runs alone or as a cluster, with nodes coordinating through NATS. Infrastructure services run alongside it (Architecture §1).
> **Design point:** one **1 vCPU / 2 GB RAM** app node running the hot path: `kizuna` + PostgreSQL 18 + NATS + Valkey (NATS and Valkey internal only, ADR 032). OpenSearch, OpenObserve, OpenBao, SeaweedFS, ZITADEL and SpiceDB run on the Dokploy server (12 GB / 2 vCPU; for now the only machine, so it hosts the app tier too) (Architecture §1.2, §12.1; ADR 016). Scaling out is a later option that uses the same code, not a requirement.
> **Licensing rule:** 100 % free and open source, with no paid tiers, no source-available licences and no "open core" lock-in (§3, principle 9; Architecture §2.2)
> **Companion docs:** [02-ARCHITECTURE.md](02-ARCHITECTURE.md) (runtime, supervision, scaling, security architecture) · [03-DATABASE-DESIGN.md](03-DATABASE-DESIGN.md) (data modeling, schemas, data engineering)
> **Status:** Draft v0.1, 2026-12-02

---

## 0. How to read this document

This document covers **what** we build, **why**, and **in what order**. It defines the product goal, scope, domain boundaries, protocol, client design and the step-by-step delivery plan. Runtime mechanics such as actors, supervision, clustering and failure handling are in the Architecture doc. Storage is in the Database doc.

The user's requested stages map to the docs like this:

| Stage | Where it lives |
|---|---|
| Goal and feature scope | §1, §2 of this doc |
| Boundary definitions | §4 of this doc (bounded contexts) |
| Project setup | Phase 0 (§9) + Architecture §3 (repo layout) |
| Foundation | Phases 1–2 (§9) + Architecture §4–§6 (runtime, supervision) |
| Data modeling | Database doc §3–§5 |
| Database design | Database doc §5–§8 |
| Data engineering | Database doc §9–§11 |
| Security / compliance | §8 of this doc + Architecture §11 + Database doc §2, §12 |
| AI readiness | §10 of this doc (built last, but enabled by design from day one) |

---

## 1. Product goal

### 1.1 North star

> **One app for work and community.** It has Slack's structure for teams (workspaces, threads, search, retention, compliance) and Discord's real-time feel for communities (servers, roles, presence, rich reactions, voice later). It is native and very fast. It is built to fail without anyone noticing, and it is secure enough for regulated industries.

### 1.2 Who it is for

| Persona | Needs |
|---|---|
| **Team member** (Slack-like) | Channels, threads, DMs, search, files, notifications that respect focus |
| **Community member** (Discord-like) | Big servers, roles, presence, reactions, forum channels, low latency |
| **Workspace admin** | Roles and permissions, moderation, audit log, retention, exports |
| **Compliance officer** | Retention policies, legal hold, eDiscovery export, access reviews, erasure |
| **Operator / SRE** | Health, SLO dashboards and alerts (OpenObserve), safe deploys and restarts (Dokploy), live supervision tree and job actions (`kizuna` CLI), chaos tooling in dev/staging |
| **AI agent** (last phase) | The same capabilities as a user, under delegated, scoped, audited grants |

### 1.3 One workspace, two flavours

A **Workspace** is the tenant and compliance boundary. When it is created it gets a `kind`:

- `team`: shaped like Slack. Private and invite only, never listed. Your sidebar shows the channels you joined (browse and join the rest; everyone is in #general), each person groups it into their own sections, and every member may create channels. Starts with #general and #random. The member directory shows names and titles.
- `community`: shaped like Discord. Public (listed on the server's Discover page, anyone signed in may join after agreeing to the rules) or private (invite only; perhaps paid later). Your sidebar shows every channel you can see, in shared categories ordered by Admins; only Admins create channels. Starts with Information (#rules, #announcements) and Text channels (#general). Roles shown in the member list, nicknames, moderation up front.

Both kinds share **one data model, one protocol and one permission system**. The kind decides three things: the **template** written at creation (channels, categories, roles, grants), **settings** stored per workspace whose starting values and allowed values come from the kind (visibility, how the channel list works), and **presentation**. Kind is never an access fact. The full definition: [workspace kinds](design/workspace-kinds.md) (approved 2026-12-05).

### 1.4 Measurable goals (targets that load tests must prove)

These are goals, not yet measurements. Every target is measured on the **design-point box: 1 vCPU / 2 GB RAM**, with `kizuna`, PostgreSQL, NATS and Valkey co-located (OpenSearch and OpenObserve run on the Dokploy server). Being frugal is a feature: if it is fast on one small core, it is fast everywhere.

| Goal | Target on 1 vCPU / 2 GB |
|---|---|
| Message delivery p99 (send → visible on another client) | **< 100 ms** at 500 msgs/s sustained |
| Sustained message throughput | **≥ 1,000 msgs/s** |
| Concurrent WebSocket connections | **≥ 10,000** |
| Server memory per idle connection | **< 20 KB** |
| `kizuna` total RSS at 10k connections | **≤ 650 MB** (memory budget in Architecture §12.1) |
| Idle footprint (server process, no clients) | **< 60 MB RSS**, near-zero CPU |
| Task or actor panic → restarted and serving | **< 50 ms** |
| Process crash → restarted (by the container restart policy) and clients resumed or resynced | **< 5 s** |
| Acknowledged message loss on process crash or reboot | **0** (commit is fsync'd before ack) |
| Acknowledged message loss on total disk loss | **≤ 60 s** (WAL archive to SeaweedFS). It becomes 0 once a standby is added (scale-out stage 2) |
| Effect of one user's or channel's failure on others | **None** (isolation by design, verified by chaos tests) |
| Client cold start to interactive | **< 500 ms** |
| Client memory (desktop, 5 workspaces open) | **< 250 MB** |
| Message list scrolling with 100k-message history | **Smooth at the display refresh rate**, no frame > 16 ms |
| Availability SLO (realtime path) | **99.9 %** monthly on one node. 99.95 % once clustered |
| Dokploy server down | Users already signed in keep chatting: permission decisions and data keys are cached (decisions for a bounded time; anything uncached is denied). New sign-ups and sign-ins need ZITADEL, and search is unavailable |

**Workload model (to be measured).** Cost scales with how many sessions see each message, not with the number of messages, so the targets above only mean something together with the workload they assume. Each `loadgen` scenario states:
- **Fan-out:** online viewers per message (sessions subscribed to the channel).
- **Online share:** the fraction of members connected at once.
- **Channel-size distribution:** members per channel, from DMs to 100k-member community channels.
- **Send rate:** messages per online user per minute.

These numbers are to be measured, not assumed. The first measured gate is `loadgen` in slice 6.1, run in CI with a budget: **5k connections first; 10k remains the target.** Slice 15.1 publishes the full small-box report.

Headroom beyond this box comes from scaling up (more vCPU) or out (more nodes, Architecture §12.5). Neither needs a code change, and neither is needed to ship.

---

## 2. Feature scope

### 2.1 Feature catalog

Phase numbers refer to §9.

| Area | Feature | Phase |
|---|---|---|
| **Identity** | Create an account (open sign-up) and sign in through **ZITADEL** (OIDC) at `idm-dev.bitbound.app` (dev) / `idm.bitbound.app` (prod): the app opens the system browser (PKCE, loopback redirect). Passkeys, password and TOTP live in ZITADEL | 3 |
| | Join by invite: preview the workspace, sign in or create an account, then join | 3, 4 |
| | kizuna's own sessions and device list; revoke a session remotely (< 1 s); a user deactivated in ZITADEL loses access within 10 min | 3 |
| | Profile: display name, avatar, bio, pronouns, timezone, custom status | 3, 8 |
| | Production identity policy: MFA enforced in ZITADEL, corporate SSO through ZITADEL's identity providers (OIDC, SAML), session policies | 16 |
| **Workspaces** | Create (team/community), invite links (the way new people join), join, leave, switcher rail | 4 |
| | Member directory, kick | 4, 10 |
| **Channels** | Text channels, categories, private channels, archive, reorder | 5 |
| | Announcement channels (only some roles can post) | 10 |
| | Forum channels (every post is a thread) | 9 |
| | Voice channels / huddles / screen share | 17 (optional) |
| **Messaging** | Real-time send/receive, history, virtualized scroll | 6 |
| | Optimistic send, retry, idempotency, offline outbox | 6 |
| | Notion-style composer: markdown as you type, `/` commands, formatted paste, drafts synced across devices, code blocks with highlighting and copy, message grouping (§6.5) | 1, 6 |
| | Edit (with history), delete, reply, reactions, mentions, pins | 7 |
| | Saved items, reminders, scheduled messages | 7 |
| **Conversations** | DMs, group DMs, threads, threads inbox | 9 |
| **Awareness** | Presence, typing, read state, unread and mention badges (unread = new messages, §5.3) | 8 |
| **Access** | Roles as groups (hierarchy, colour), who can do what, channel access (who can see, post, manage), bans, timeouts and mutes; evaluated by SpiceDB with Postgres as the authority (ADR 028, Zanzibar-native) | 10 |
| | Moderation: ban (permanent until lifted), timeout (the temporary sanction), slow mode, delete others' messages | 10 |
| **Files** | Upload with progress, malware scan, previews, link unfurls, file browser | 11 |
| **Search** | Full-text with filters, permission-aware; quick switcher (⌘K) | 12 |
| **Notifications** | In-app inbox, OS notifications, per-scope preferences, DND schedule | 13 |
| **Compliance** | Data export, erasure, audit viewer; retention, legal hold and eDiscovery after the production identity policy (Phase 16) | 10, 14 |
| **Ops** | No in-app UI. OpenObserve dashboards and alerts (metrics, logs, traces, SLOs), Dokploy (deploys, restarts), `kizuna` CLI (`doctor`, `ops tree`, `jobs`, `dlq`) for live state and actions. Off-site backups and a restore drill before real data | 2, 15 |
| **Integrations** | Webhooks (18.1) and bot accounts with scoped tokens (18.2); later outgoing webhooks, slash commands, API tokens | 18 |
| **AI** | Agent principals, delegated grants, MCP server, approvals, kill switch | 19 |

### 2.2 Explicitly out of scope (for now)

- Mobile and web clients. GPUI targets macOS, Windows and Linux desktops. The protocol is client-agnostic, so mobile and web can come later: Flutter mobile and Flutter web, reusing the portable client crates (API integration, data layer, UI logic) rather than rewriting them (ADR 038). No Flutter code is built now.
- End-to-end encryption by default. It conflicts with server-side search, retention, legal hold and eDiscovery, which our compliance targets require. Optional E2EE DMs are a possible future ADR.
- Federation between deployments.
- Payments and billing.

### 2.3 Limits (initial; configurable)

| Limit | Value |
|---|---|
| Message body | 8,000 chars |
| Attachments per message / size | 10 / 100 MB each |
| Channels per workspace | 1,000 |
| Members per workspace | 100,000 at the design point (configurable; bounded by hardware), lazy member list above 1,000 |
| Roles per workspace | 250 |
| Reactions (distinct emoji) per message | 50 |
| Username | `^[a-z0-9_.]{3,32}$` |

---

## 3. Design principles (non-negotiable)

1. **Let it crash, contain it, recover it.** Each connection, channel, user and background job is isolated: a task that is restarted if it panics, or, for long-lived state, a kameo actor under a supervisor. A failure restarts the smallest unit possible. Durable state lives outside tasks and actors, so a restart costs a reload and nothing is lost. A failing dependency (Postgres, NATS, OpenBao, SpiceDB) gets a circuit breaker, not a restart: it never restarts the gateway or drops sockets (ADR 030; Architecture §5–§7)
2. **Everything is a Command or an Event.** Every user action, without exception, is a typed Command over one protocol. Every state change is a typed Event. There are no hidden endpoints. The UI, tests, bots and AI agents all use the same Command catalogue, which is what makes the system *AI-ready by construction* (§10).
3. **Contract-first, live-first, per slice.** Each slice defines the protocol contract, builds the server, then builds the screen against the real server (§9.1). The mock backend is a test fixture, never a second UI (ADR 039). (v1 built each screen against a mock first; that UI is being archived, ADR 039.) The protocol stays at v0, with breaking changes allowed, until the first tester build (ADR 035).
4. **Bounded contexts are hard boundaries.** Contexts talk only through Commands and Events. They never share tables or call each other's internals. Crate dependencies enforce this at compile time (Architecture §3.2). Inside the monolith one transaction may write to several contexts' schemas (ADR 033).
5. **Secure by default.** Deny by default. Encrypt in transit and at rest, with application-level encryption for user content. Audit every security-relevant action. Collect the minimum data. No `unsafe` in application crates.
6. **Observable by default.** Every Command carries a trace context. Every actor exports mailbox depth, processing time and restart counts. If we cannot see it, it is not done.
7. **Backpressure everywhere.** Queues are bounded. Slow consumers get told to resync, not buffered without limit. When overloaded we shed load early and by priority.
8. **Every slice is visible and testable.** No phase is "backend only". User-facing slices ship UI. Ops-only slices (the runtime, event bus, jobs, caching, infrastructure, backups) are made visible through a versioned OpenObserve dashboard or alert (`deploy/openobserve/dashboards/`) or a `kizuna` CLI command, not through in-app screens.
9. **Open source only, no strings attached.** Every library and every piece of infrastructure must be free, OSI-approved open source with no paid tier needed for the features we use. Linked Rust crates must be permissive (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, CC0), MPL-2.0 or AGPL. `cargo-deny` enforces this in CI and rejects GPL, LGPL, SSPL, BUSL and commercial licences. Infrastructure runs as separate, unmodified services, and permissive licences are preferred there too. The approved list is in Architecture §2.2.
10. **Durable work goes through the job system, never through `tokio::spawn`.** Anything that must happen *eventually*, even across crashes and deploys (exports, erasure, retention, thumbnails, scheduled messages, reminders, webhooks, re-indexing), is a **durable job** enqueued *in the same database transaction* as the change that caused it. This is the Oban model, implemented as our own small Postgres queue (`modules/jobs`, slice 2.7; it replaced the Apalis plan on 2026-12-07 because Apalis can't enqueue in the caller's transaction; Architecture §7).
11. **Accessible and keyboard-first, from the first component.** Every control is reachable and operable by keyboard alone, has a visible focus, and exposes a role, label and state to screen readers (VoiceOver, Narrator/NVDA, Orca) through GPUI's AccessKit support. This is tested automatically (focus-order walks and accessibility-tree snapshots in CI), never retrofitted.

---

## 4. Domain model and boundary definitions

### 4.1 Ubiquitous language

| Term | Meaning |
|---|---|
| **Principal** | Anything that can act: a `human` user, an `agent`, or the `system`. Its `principal_id` (UUIDv7) is the only key anything references |
| **External identity** | An `(issuer, subject)` pair from an OIDC provider (ZITADEL) mapped to one principal. Never keyed on `sub`, email or username alone |
| **Session** | kizuna's own sign-in session on one device, issued after the ZITADEL sign-in; revocable in < 1 s |
| **Workspace** | Tenant and compliance boundary; `kind = team \| community` |
| **Member** | A principal's membership in a workspace (nickname, roles, join date) |
| **Channel** | A conversation container. Kinds: `text`, `announcement`, `forum`, `voice`, `dm`, `group_dm`, `thread` |
| **Thread** | A channel whose `parent_id` is a channel and whose `root_message_id` is the message that started it. Threads are channels, so they get ordering, read state and permissions for free |
| **Message** | A user-authored entry in a channel, addressed as `(channel_id, message_id)` |
| **Channel event** | Any ordered change in a channel (message created, edited or deleted, reaction added, pin…), numbered by a dense per-channel `seq` that Postgres assigns in the send transaction (ADR 031) |
| **Role** | A named permission set with a hierarchy position |
| **Grant** | A capability ("ban members") given to a role or a person, for good or until a time |
| **Channel access** | Who can see, post in or manage a channel: roles or people, for good or until a time (sharing on the fly) |
| **Read state** | A user's last-read `seq` per channel plus a mention count. A channel is unread when it has new *messages* since then (§5.3) |
| **Presence** | Ephemeral online / idle / dnd / offline status, never stored in the system of record |
| **Grant** | A delegation from a human to an agent: scopes + workspace + expiry |

### 4.2 Bounded contexts

Each context is its own crate and Postgres schema. The monolith runs them with one runtime DB role, one or two pools, one outbox and one relay (ADR 033).

| # | Context | Owns (data) | Key Commands | Key Events | Depends on (events from) |
|---|---|---|---|---|---|
| 1 | **Identity** | principals, external identities `(issuer, subject)`, sessions, devices, profiles, the preferences that follow a person to every device (appearance, accessibility, keybindings, layout). Credentials (passkeys, password, TOTP) live in ZITADEL, not here. The username is fixed once chosen; the display name changes freely | `auth.login` (completes the ZITADEL sign-in, opens a kizuna session), `auth.logout`, `session.revoke`, `profile.update`, `prefs.update`, `layout.update`, `people.search` | `UserCreated`, `SessionOpened`, `SessionRevoked`, `ProfileUpdated` | none |
| 2 | **Directory** | workspaces, memberships (with the person's rail order), invites (links, and personal invites by username) | `workspace.create` (anyone signed in, unless the server setting limits it to admins), `invite.create`, `invite.members`, `invite.accept` (a signed-in person joins), `member.leave`, `member.kick` | `WorkspaceCreated`, `MemberJoined`, `MemberLeft` | Identity |
| 3 | **Access** | roles, member-roles, grants, channel access, bans, timeouts, mutes, the authz outbox to SpiceDB | `role.*`, `grant.set`, `channel_access.set`, `member.ban`, `member.timeout`, `member.mute` | `RoleChanged`, `PermissionsChanged`, `MemberBanned` | Directory, Conversation |
| 4 | **Conversation** | channels, categories, threads, DM participants | `channel.create`, `channel.update`, `channel.archive`, `thread.create`, `dm.open` | `ChannelCreated`, `ChannelUpdated`, `ThreadCreated` | Directory, Access |
| 5 | **Messaging** | messages, channel events, reactions, pins, edits, saved items, scheduled messages | `message.send`, `message.edit`, `message.delete`, `reaction.add`, `pin.add`, `history.fetch` | `MessageCreated`, `MessageEdited`, `MessageDeleted`, `ReactionAdded` | Conversation, Access |
| 6 | **Realtime** (Gateway) | connections, subscriptions, presence, typing (all ephemeral) | `hello`, `subscribe`, `presence.set`, `typing.start` | `PresenceUpdated`, `TypingStarted` | everything (fan-out) |
| 7 | **ReadState & Notify** | read states, notification prefs, inbox | `read.mark`, `notify.prefs.set`, `inbox.fetch` | `ReadStateUpdated`, `NotificationCreated` | Messaging, Access |
| 8 | **Media** | attachments, uploads, previews, unfurls | `upload.begin`, `upload.complete`, `attachment.fetch_url` | `AttachmentReady`, `AttachmentQuarantined` | Messaging |
| 9 | **Search** | derived search index (rebuildable) | `search.query` | none | Messaging, Media, Access |
| 10 | **Compliance** | retention policies, legal holds, data-subject requests, data keys | `retention.set`, `hold.create`, `dsr.export`, `dsr.erase` | `ErasureCompleted`, `RetentionApplied` | all (read via events) |
| 11 | **Audit** | append-only, hash-chained audit log | `audit.query` (admin) | none (sink) | all |
| 12 | **Ops** | node membership, actor tree snapshots, chaos controls (dev/staging only, driven by `tools/chaos`) | `ops.tree`, `ops.kill`, `ops.drain` | `NodeJoined`, `ActorRestarted` | runtime |
| 13 | **Integration & Agents** | webhooks, bots, API tokens, agent grants | `webhook.*`, `agent.grant`, `agent.revoke` | `GrantIssued`, `AgentActed` | Identity, Access |

**Boundary rules**

- A context **may** read another context's *events* and keep its own projection of them. For example, Messaging keeps a local projection of channel → workspace so it does not have to query Conversation.
- A context **may not** read another context's tables, import its crate, or call its actors directly. Synchronous cross-context checks, such as a permission check on send, go through a **port**: a trait defined by the *consuming* context in its own crate, implemented in the `kizuna` app by adapting the owning context's contract, and injected at composition time. There is no shared domain crate; modules share nothing but published contracts (Architecture §3). The hot path uses in-memory projections, never cross-schema SQL.
- **Authorization lives in one place** (Access), but it is *evaluated* at the edge of every Command handler through the `Authorizer` port. Postgres is the authority; SpiceDB is a rebuildable projection fed by the authz outbox and answers the checks. There is no SpiceDB call per message: the gateway checks when a session subscribes to a channel and caches the decision per (principal, channel). Revocations take effect locally at commit; if SpiceDB is unreachable, cached decisions serve for a bounded time and anything uncached is denied (ADR 028). The role-position rule (you can't edit a role at or above your own) stays in application code.

### 4.3 Context map (who publishes to whom)

```mermaid
flowchart LR
  ID[Identity] --> DIR[Directory]
  DIR --> ACC[Access]
  DIR --> CONV[Conversation]
  ACC --> CONV
  CONV --> MSG[Messaging]
  ACC --> MSG
  MSG --> RS[ReadState & Notify]
  MSG --> MEDIA[Media]
  MSG --> SEARCH[Search]
  MEDIA --> SEARCH
  ACC --> SEARCH
  ID & DIR & ACC & CONV & MSG & MEDIA --> AUD[Audit]
  ID & DIR & CONV & MSG & MEDIA --> COMP[Compliance]
  ID & DIR & ACC & CONV & MSG & RS --> RT[Realtime / Gateway]
  AG[Integration & Agents] -.commands.-> RT
```

---

## 5. Protocol design

### 5.1 Transport

- **Realtime:** WebSocket over TLS 1.3 (`wss://`) with binary frames carrying Protobuf. Compression: optional `permessage-deflate`, with zstd plus a trained dictionary as a later optimisation.
- **Bulk:** HTTPS for uploads and downloads (presigned object-storage URLs), data exports, and health checks.
- **Later:** QUIC/WebTransport. The framing is transport-agnostic.

### 5.2 Envelope

The envelope lives in `contracts/envelope/proto/kizuna/v1/envelope.proto` (crate `kizuna-contract-envelope`; each module's payloads in its own `contracts/<module>`). Rust code is generated at build time by prost-build from a pure-Rust parse (protox; no `protoc`). Golden files (`contracts/envelope/golden/`) pin the wire bytes of every frame kind, and the Protocol workflow runs `buf lint`, `buf format` and a 10-minute libFuzzer run of the decoder whenever the schema changes; `buf breaking` joins it from the first tester build (§5.3, Versioning). A frame is at most 1 MiB, binary only (text frames are refused). The gateway answers at `/ws`.

The short version of the handshake (slice 2.2; Architecture §9.2): the client's first frame is `Hello` with its version; the server answers `Welcome` (protocol, server version, minimum client version, heartbeat interval), `Control.UpdateRequired{min_client_version, release_url}` (the app shows "Update Kizuna"), or `Control.Reconnect` while draining, and closes the socket on anything else. Until slice 2.3 adds sessions it closes after answering.

```proto
syntax = "proto3";
package kizuna.v1;

message Frame {
  uint32 v = 1;                       // protocol major version
  oneof body {
    Hello      hello      = 2;        // client → server: client version, device, resume token
    Welcome    welcome    = 3;        // server → client: session id, heartbeat interval, limits, minimum client version
    Command    command    = 4;        // client → server
    Reply      reply      = 5;        // server → client (correlated by req_id)
    Event      event      = 6;        // server → client (pushed)
    Heartbeat  heartbeat  = 7;        // both ways; server → client carries head seqs of subscribed channels
    Control    control    = 8;        // server → client: Reconnect{after_ms}, Resync{scope}, RateLimited{retry_ms},
                                      //   UpdateRequired{min_client_version, release_url, protocol}
  }
}

message Command {
  uint64 req_id          = 1;         // client-chosen, echoed in Reply
  bytes  idempotency_key = 2;         // 16 random bytes; REQUIRED on mutating commands
  TraceContext trace     = 3;         // W3C traceparent
  string type           = 4;         // namespaced: "messaging.send", "identity.login", …
  bytes  payload         = 5;         // that module's own protobuf message (from its contract crate)
}
// No central oneof listing every command: each module owns its namespace and its
// payload types in contracts/<module>, so modules add commands without editing a
// shared file (Architecture §3.4). The gateway routes by the `type` prefix.

message Reply {
  uint64 req_id = 1;
  oneof result { google.protobuf.Any ok = 2; Error error = 3; }
}

message Event {
  uint64 session_seq = 1;             // per-session, gap-free: used for RESUME
  Scope  scope       = 2;             // workspace_id / channel_id
  uint64 channel_seq = 3;             // per-channel, gap-free: used for HISTORY SYNC
  string type        = 4;            // namespaced: "messaging.MessageCreated", …
  bytes  payload     = 5;            // the owning module's event message
}

message Error {
  ErrorCode code = 1;                 // UNAUTHENTICATED, FORBIDDEN, NOT_FOUND, INVALID, CONFLICT,
                                      // RATE_LIMITED, UNAVAILABLE, INTERNAL
  string message = 2;                 // safe for users; never contains internals
  uint32 retry_after_ms = 3;
  string error_id = 4;                // correlates to server logs and traces
}
```

### 5.3 Rules

| Rule | Detail |
|---|---|
| **Naming** | Commands are `context.verb` (`message.send`). Events are past tense (`MessageCreated`). |
| **Idempotency** | Each mutating command carries an `idempotency_key`. The server stores `(principal, key) → result` for 24 h and returns the original result on a retry. The idempotency row is inserted **first** in the same transaction (`ON CONFLICT DO NOTHING RETURNING`); the message is written only for a key that was new, and a repeated key returns the stored result (ADR 031). |
| **Ordering** | Total order **per channel** (`channel_seq`), assigned by Postgres in the send transaction (`UPDATE channel_heads SET last_seq = last_seq + 1 … RETURNING last_seq`, ADR 031). `seq` is the only order: history pages on `(channel_id, seq)`. No global order; it is not needed. |
| **Two sequence levels** | `session_seq` lets you *resume* a dropped connection by replaying the session buffer. `channel_seq` lets you *detect gaps* and fetch missing channel events, even across sessions and devices. The heartbeat carries the head seqs of subscribed channels, so a lost *last* event is noticed too. |
| **Resume vs resync** | On reconnect the client sends `Hello{resume_token, last_session_seq}`. If the server still holds the buffer (≤ 60 s or ≤ 2,000 events), it replays it (**resume**). Otherwise they **resync in one round trip**: the client sends all its channel cursors, and the server compares them with `channel_heads` and returns deltas only for channels that changed; off-screen channels load lazily (ADR 035). |
| **Addressing** | Messages are always addressed as `(channel_id, message_id)`. This makes routing and storage lookups O(1). |
| **IDs** | UUIDv7 everywhere (PostgreSQL 18 native `uuidv7()`; Database doc §3): time-ordered and minted anywhere without coordination. Sent as 16-byte `bytes` on the wire and as canonical strings in JSON/MCP. Order inside a channel comes from `channel_seq`, never from IDs. |
| **Versioning** | The protocol is **v0, with breaking changes allowed, until the first tester build**. From then on: additive changes only within a major version, breaking changes need a new major version, the server supports N and N-1, and `buf breaking` runs in CI (ADR 035). |
| **Minimum version** | `Hello` carries the client version; the server answers with the minimum supported version. An older client shows "Update to X" with a link to the release instead of connecting. |
| **Rate limits** | Token bucket per principal, per command class and per IP, enforced at the gateway (slice 2.3). Exceeding it returns `RATE_LIMITED` with `retry_after_ms`. |
| **Unread and mentions** | A channel is unread when it has new **messages** since the user's last read (`channel_heads.last_message_seq > read_states.last_read_seq`); edits, deletes and reactions don't make it unread. No read state means "read up to when you joined". Mention counts only grow for messages after the last read. `@everyone` and `@role` mentions are computed when read, never written once per member (ADR 036). |
| **Errors** | Users never see a stack trace. Every error has an `error_id` that links to a trace. |

### 5.4 Subscriptions (what a session receives)

| Subscription | When | Contains |
|---|---|---|
| `user:{me}` | Always | DMs, mentions, read-state sync across devices, notifications, session revocation |
| `workspace:{id}:activity` | For each workspace the user is in | Lightweight "channel X has a new message at seq N" events, enough to show unread dots without full fan-out |
| `channel:{id}` | Channels open on screen, plus recently visited ones (LRU of 20). Permission is checked once at subscribe and cached (ADR 028) | Full channel events |
| `presence:{ws}:{range}` | Visible slice of the member list (lazy, Discord-style) | Presence for those members only |

---

## 6. Client design (GPUI)

### 6.1 Layers

The layers as built today (2026-12-09). What is marked **planned** is not built yet; the work-list task named with it ([CLIENT-WORKLIST.md](CLIENT-WORKLIST.md)) builds it. Where the layers are going is ADR 038 (Architecture §15.1, §17).

```
┌───────────────────────────────────────────────────────────────────────┐
│ Views (GPUI)   apps/kizuna-desktop's shell and features/* screens:    │
│                rail · sidebar · message pane · composer · panels;     │
│                each view keeps its own UI state                       │
├───────────────────────────────────────────────────────────────────────┤
│ Session        Entity<Session> (client/session): drives the engine    │
│ (GPUI)         from GPUI timers and news(); runs its effects; one     │
│                small entity per topic (Watch) wakes only the views    │
│                showing it; SessionEvents for topics and notices. The  │
│                engine owns the stores (client/store): Workspaces ·    │
│                Channels · Messages · People                           │
├───────────────────────────────────────────────────────────────────────┤
│ client-core    trait Backend { send, resend, poll(now), next_wake }   │
│ (portable)     └─ MockBackend   (scripted data, latency, failures)    │
│                Vault trait, sign-in link and codec, rules             │
├───────────────────────────────────────────────────────────────────────┤
│ host-native    ├─ LiveBackend   (socket thread, backoff, outbox)      │
│ (the I/O)      └─ HybridBackend (live; the mock for the rest)         │
│                sign-in HTTP + loopback, keychain, prefs, health       │
└───────────────────────────────────────────────────────────────────────┘
```

- **Threads.** `LiveBackend` runs the socket on its own thread with a small Tokio runtime and decodes frames there. It talks to the main thread through two **unbounded** channels and wakes it with `news()`. `Session` hands them to the engine on the main thread, which applies them to the stores, and tells the views. The UI never blocks on I/O.
  - **Planned:** a bounded queue that resyncs on overflow (C11).
  - **Planned:** a local store, SQLite + SQLCipher with the key in the OS keychain (O3), and an outbox kept on disk (O4). Today the outbox lives in the connection thread's memory and is lost on quit.
  - The stores live in `client/store` (C2). The orchestration is in `client/engine` (C13, C14), which reports changed topics; `Session` is the GPUI binding that drives it. A view wakes only for what it shows (C16): each topic has one small entity (`Watch`), notified when a poll reports the topic changed, and a view observes the watches of the topics its view model reads (`Feed`), redrawing only when the model changed.
- **Never a stuck window at start** (slice 1.12). The main window's first frame is the launch screen, drawn over the first screen while it is built: the session is restored, the connection comes up (signed in) and the workspaces load, each a real step. The mark's intro always plays (about 0.7 s); the screen stays only as long as the work beyond it, says what it is doing after 0.6 s, and after 5 s offers Retry, Work offline (into the app now, with what this device saved; the connection keeps trying) and Details. Offline opens the app at once. Opening on cached messages is **planned** (O5). The log records the time to the first frame and to ready.
- **Optimistic updates.** Sending a message first adds it to the store as *sending* (*queued* while not connected). The `Reply` makes it the real message; a refusal leaves it *failed*, with why, and **Retry** (same idempotency key) and **Discard** actions. Going too fast is not a refusal: `RATE_LIMITED` keeps it *sending* while "Slow down" shows (said once), and it goes again by itself after the server's `retry_after`, oldest first and one at a time; sends written meanwhile wait behind it rather than being refused too, and a send still refused 30 s after the first refusal shows *failed*; fetches are limited apart by the server, so a refused fetch waits quietly in its own queue and never holds a send back or says "Slow down" (the engine's one retry policy, C17; `UNAVAILABLE` and `INTERNAL` likewise go again after a short backoff before showing *failed*). Your messages to a channel go in the order written: while one waits to go again, later ones to that channel wait behind it, and **Retry** while "Slow down" shows waits its turn the same way. Sends waiting their turn count as unsent (the outbox, the quit warning, "Sending N waiting messages", which counts messages only). Two cases keep no order: a later send already on its way when an earlier one fails, and **Retry** of a send that was given up on (the ones after it went meanwhile).
- **The `Backend` trait is the seam that makes UI-first work possible.** Every v1 screen was built against `MockBackend` first. (Desktop v2 builds every screen live first, and the mock is a test fixture only: ADR 039.) `MockBackend` has a developer menu that can simulate *offline, high latency, error rate and server restart* (slice 1.11); *slow consumer* comes later. The trait is sans-IO: the caller passes the time, polls for events and asks when to poll next, so backends need no runtime and the mock is deterministic under test clocks. The desktop drives it from GPUI timers (`kizuna-session`); the live backend keeps the same calls and runs only its socket on its own thread.
- **Keeping the mock honest.** The mock encodes guesses about ordering, permission errors, resync and paging, and the real server will contradict some of them. So:
  - **Planned** (work list C32): **one conformance test suite runs against both `MockBackend` and the real server**. Today only `LiveBackend`'s real-socket tests exist (`client/host-native/src/live_backend_tests.rs` and `live_backend_signed_in_tests.rs`, against the scripted gateway in `live_backend_test_gateway.rs`). Once the suite exists, where they disagree, the server's behaviour is the spec and the mock is fixed.
  - **With a server configured, the app runs `HybridBackend`** (slice 2.3, owner's decision): the real connection, with the mock answering only the commands the server doesn't have yet (today the sample workspaces' `Post`). Without one it runs on the mock alone. `HybridBackend` is deleted in C18; from then on the app always talks to the server.
  - The mock screens for Phases 10–19 are **sketches, not specs**; each is redesigned against the contract when its slice starts. (In v2 every mock screen is archived with v1 and no screen is built against the mock: ADR 039.)

### 6.2 Design system (`client/ui-kit`)

> The concrete design language (palette, type, spacing, motion, components, voice) is defined in [04-DESIGN-LANGUAGE.md](04-DESIGN-LANGUAGE.md); tokens live in `docs/design/design-tokens.json` and become `client/ui-kit` constants in slice 1.1.
> This section and docs/04 describe v1's kit. Desktop v2 keeps the proven kit internals but replaces the design language, the tokens and every visual component (ADR 039); work-list tasks D1–D8 rewrite docs/04 for it.


- **Tokens:** colour (semantic: `bg.surface`, `text.muted`, `accent`, `danger`, `presence.online`…), spacing (4-px scale), radii, type scale (Inter/system UI plus a monospace for code), elevation, motion durations. Light and dark themes, plus high contrast.
- **Components:** Button, IconButton, Input, TextArea / RichComposer, Avatar (with presence dot and status), Badge / UnreadPill, Tooltip, Menu / ContextMenu, Modal, Sheet / RightPanel, Toast, Tabs, Toggle, Checkbox, Radio, Select, Popover, Skeleton, Divider, ScrollArea, **VirtualList** (variable height, anchored to the bottom, keeps scroll position when older messages are prepended), EmojiPicker, MentionAutocomplete, FileDropZone, ProgressBar, KeyboardShortcutHint, EmptyState, ErrorState, Banner (offline / reconnecting / degraded).
- **Gallery window:** a Storybook-style GPUI window that renders every component in every state. It doubles as the visual regression target.
- **Accessibility:** full keyboard navigation and visible focus rings. Every interactive element has a label. Contrast meets WCAG 2.2 AA. Reduced-motion setting.
- **Internationalisation:** every user-facing string is in a resource file from day one (Fluent). RTL is not supported in v1, but the layout is built to allow it.

### 6.3 Screen inventory (designed in Phase 1, wired phase by phase)

v1 designed these screens in Phase 1 against the mock and wired them phase by phase. Desktop v2 builds each one live, and this list, `docs/design/screen-inventory.md` and the contract catalog are its completeness list: nothing here goes missing unless the owner drops it, but v1's look is reference, not spec (ADR 039).

Every screen has these states: **loading (skeleton) · empty · populated · error · offline · reconnecting · permission-denied**.

| Area | Screens and components |
|---|---|
| **Onboarding** | Launch screen (animated mark, what it is loading, taking longer than usual: retry or work offline, details) · Update required (get the update, quit) · Splash / server picker · Sign in (opens the identity server in the system browser; waiting, create an account (open sign-up, in the browser), cancelled and failed states, choose your username (once, after the first sign-in)) · Join by invite (accept, sign in or create an account; then join) · First-run "create or join workspace" |
| **Shell** | Workspace rail (icons, unread dot, mention badge, drag to reorder, add/join) · Sidebar (workspace header menu, search trigger, threads/inbox/saved shortcuts, categories with collapse, channels with unread/muted/private states, DM list with presence) · Main pane · Right panel (thread, members, channel details, pins, files, profile) · Status bar (connection pill, RTT, sync state, slow down) |
| **Message pane** | Channel header (name, topic, members count, pins, call (later), details) · Message list (day dividers, "New messages" divider, author grouping, hover toolbar: react/reply/thread/more, edited marker, deleted tombstone, system messages, reply quote, thread summary "12 replies · last 3m ago", reactions bar, attachments grid, link unfurl cards, code blocks, mentions highlight, jump-to-present button) · Typing indicator · Composer (rich text, mentions, emoji, attachments with progress, edit mode, reply mode, slow-mode countdown, disabled-by-permission state, offline queued state) |
| **Threads & DMs** | Thread panel · Threads inbox · DM list · New DM / group DM picker · Forum channel grid (posts, tags, sort) |
| **People** | Member list (grouped by role, lazy) · Profile popover · Full profile · Custom status editor · Presence picker |
| **Overlays** | Quick switcher (⌘K) · Search overlay with filters and results in context · Emoji picker · Invite modal · Create channel / category modal · Confirmations |
| **Notifications** | Inbox (mentions, replies, reactions) · OS notification · DND schedule |
| **Settings: user** | Profile · Sessions and devices (revoke) · Notifications · Appearance (theme, density, font size) · Accessibility · Keybindings · Privacy (export my data, delete my account, consents) · Security activity |
| **Settings: workspace** | Overview · Roles (editor, hierarchy drag, permission matrix) · Channel access (who can see, post, manage; mutes) · Members (search, roles, kick/ban/timeout) · Invites · Moderation (slow mode, bans) · Audit log viewer · Retention · Legal holds · eDiscovery export · Integrations · Agents |
| **Agents** (Phase 19) | Connect agent · Grant consent screen (scopes, expiry) · Agent activity feed · Pending approvals · Kill switch |

### 6.4 Keyboard-first

⌘K quick switcher · ⌥↑/↓ previous/next channel · ⌥⇧↑/↓ previous/next unread · ↑ in an empty composer edits your last message · ⌘⇧A all threads · Esc marks read and closes the panel · ⌘/ shows all shortcuts. Every binding can be changed.

### 6.5 Composer and message formatting

The composer is a **Notion-style WYSIWYG editor** (ADR 026): one mode, no markdown markers left on screen. Typing markdown formats as you go, `/` opens commands, and paste keeps formatting from wherever it came from. The same editor, configured down, backs every text field in the app (single-line search, plain multi-line notes).

**Document model.**
- While editing, the draft is a **Loro** rich-text document (`client/rich-text`): one text with inline marks (bold, italic, strike, code, spoiler, link) and block types carried on each line break (paragraph, bulleted or numbered list nested to 3 levels, quote, code block with language). A mention is one object character carrying `kind`, `id` and `label`.
- Loro gives stable cursors, undo that restores the caret, and mergeable updates, so a draft typed offline on two devices merges into one (6.4).
- On send the draft becomes the wire format, *Kizuna markdown AST v1* (`messages.body_format = 1`, Database doc). The server parses and validates the AST (node allowlist, nesting depth ≤ 3, length limits); clients render AST nodes directly to GPUI elements. It is never HTML. *Built on the server in 6.4:* `Body.rich` (`contracts/messaging/proto/.../formatting.proto`) is line-based like the document: each block is a paragraph, a list item (indent 0–2), a quote line or a code line with a language, holding runs (with marks and a link) and mention nodes. `kizuna_contract_messaging::formatting::checked` validates it on every send and edit and writes `Body.text` from it (mentions as their 7.4 tokens), so search, notifications and mention handling read plain text; a body of plain paragraphs is stored as plain text.

| Supported in v1 | Typed as (converts as you type) | Shortcut |
|---|---|---|
| Bold · italic · strikethrough · inline code | `**b**` `_i_` `~~s~~` `` `c` `` | ⌘B · ⌘I · ⌘⇧X · ⌘E |
| Spoiler | `\|\|text\|\|` | `/spoiler` (no default key) |
| Link | select text and paste a URL, or paste `[text](url)` | ⌘K (1.5) |
| Bulleted list · numbered list (nested to 3 levels) | `- ` `* ` `+ ` · `1. ` at line start | ⌘⇧8 · ⌘⇧7 |
| Block quote | `> ` | ⌘⇧9 |
| Code block, with language | ```` ``` ```` (optionally ```` ```rust ````) | ⌘⌥⇧C |
| Mentions, channel links, emoji | `@` `#` `:` with a picker (1.5, data in Phase 7) | (none) |

**Typing.**
- A conversion is its own undo step: ⌘Z right after `**bold**` turns into **bold** brings the markers back; ⌘Z again removes the typing, word by word.
- Markers never convert inside words (`snake_case_name` stays plain) or inside code.
- Backspace at the start of a formatted block un-nests it, then turns it into a paragraph. Enter on an empty list item leaves the list.
- Input methods (Japanese, Chinese, Korean, dictation) compose underlined at the caret; the composition joins the document only when confirmed, so it is never synced or undone half-typed.

**Commands (slice 1.5).** One command registry (`text_editor::commands`) drives every way of formatting. Each command has an id, a label, a group, a glyph, search keywords and the id of its shortcut, so the `/` menu, the menus, the toolbar and the ⌘/ sheet all show the same key caps. Apps add their own with `commands::register` (the Gallery adds `/shrug`; `/giphy` and `/remind` plug in later).
- **`/` menu**: typed at the start of a line or after a space (never in code, never in `and/or`). It lists blocks (text, lists, quote, code block), formatting, link and mention, plus custom commands, grouped and filtered as you type (prefix, then word, then keyword, then letters in order). ↑ ↓ move, Enter or Tab picks, Esc closes it until the caret leaves that `/`, and a space ends it. Focus stays in the editor throughout. Screen readers hear the highlighted option: the editor reports it as its active descendant, with "option n of m".
- **@mention picker**: the same list, filled by the app's `MentionSource` (the Gallery uses made-up people). Enter inserts a mention chip and a space as one undo step. Backspace removes the chip whole.
- **Selection toolbar**: B · I · S · code · link, above a selection, showing which formats are on. Alt-F10 moves into it (← → between buttons, Enter or Space toggles, Esc goes back to the text).
- **⌘K link dialog**: a small popover at the selection. A bare domain gets `https://` and an email address gets `mailto:`; anything else that isn't http(s) or mailto is refused with a message. Inside a link, ⌘K edits it. An empty address or "Remove link" unlinks it, and Esc cancels.
- **Block handle**: a ⠿ grip beside the hovered block. Drag it to move the block, with a line showing where it will land, or click it for the block menu (Turn into ▸, Move up, Move down, Duplicate, Delete block). By keyboard: ⌥⇧↑ / ⌥⇧↓ move the selected blocks and ⌘D duplicates them. Each move is one undo step.
- **Context menu**: opens on right-click, Ctrl-click (macOS), **touch-and-hold** on touch screens, or Shift-F10 / the Menu key. Items: Cut · Copy · Paste · Paste as plain text · Select all, then **Format ▸** (bold, italic, strike, code, spoiler, link), **Turn into ▸** (text, lists, quote, code block) and **Block ▸** (move, duplicate, delete), each showing its shortcut. Right-clicking inside the selection keeps it; elsewhere the caret moves there first. The menu takes focus: ↑ ↓ Home End and letters move, Enter or Space picks, → opens a submenu and ← closes it, and Esc, Tab or a click outside closes the menu and returns focus to the text. The same `ContextMenu` component later serves messages, channels and people.

**Sending.** Enter sends and Shift-Enter adds a line. Inside a list or code block Enter adds a line (Enter on an empty item leaves the list). The composer grows with its content (44 px up to 40 % of the pane), then scrolls.

**Paste.** In order of preference:
1. **HTML** (browsers, Google Docs, Word, Notion, other Kizuna windows): headings become bold lines, lists keep nesting, quotes and code keep their shape, CSS bold/italic/strike/monospace is read (Google Docs), links are kept only for http(s) and mailto, everything else (scripts, images, tables' layout) is dropped.
2. **Markdown-looking text** (code editors, GitHub, terminals): parsed with pulldown-cmark; every line break is a new line, as in chat.
3. **Plain text.**

⌘⇧V always pastes plain text. Pasting a lone URL over selected text links it. Copy writes both HTML and plain text, so formatting survives into other apps; *Copy as markdown* is a message action.

**Code.**
- Code blocks are syntax-highlighted in the composer and in messages.
- Highlighting uses `syntect`: TextMate grammars covering about 200 languages, pure Rust (`fancy-regex`), MIT licence. Grammars load lazily, highlighting runs off the UI thread, and results are cached per message.
- Highlight colours are design tokens, so light, dark and high-contrast themes all stay AA.
- Every code block has a **Copy** button: visible on hover, reachable by keyboard, announced as "Copied". Message actions add *Copy code* and *Copy as markdown*.
- Blocks longer than 15 lines collapse, with a "Show all N lines" control.
- Pasting into a code block always pastes plain text.

**Attachments.**
- Add files with **+**, by dragging onto the composer or the message pane, or by pasting files or images.
- Each file shows as a chip in the composer with a thumbnail (images), upload progress, cancel and remove.
- Limits: 10 files of up to 100 MB each (§3).
- The message sends when its uploads finish. You can keep typing meanwhile, and Send shows "Sending after 2 uploads…".
- The upload pipeline is Phase 11. The composer UI for it is built with the composer slices.

**Keyboard and accessibility.**
- Tab indents only inside a list item or code block; everywhere else Tab moves focus.
- F6 always leaves the composer, and Esc then Tab moves on. The composer can never trap focus.
- The selection toolbar is a roving-focus toolbar with state ("Bold, on").
- Screen readers get the text with caret and selection, plus the current formatting context ("in bulleted list, level 2").

**Drafts.** One draft per channel and thread, kept in the local store (planned, O3) and restored on return, with its scroll position. Drafts **sync across devices** (6.4): each edit is a Loro update, stored per user and channel on the server and pushed to the user's other sessions, which merge it. Two devices editing the same draft offline merge rather than overwrite. Sending or clearing a draft deletes it everywhere. *Built on the server in 6.4:* `messaging.update_draft` / `fetch_drafts` / `fetch_draft` and the `messaging.draft_updated` event (docs/02 §9.15); updates are sealed with the person's own key and never read by the server; a snapshot compacts them, and a draft that was cleared elsewhere is dropped before newer updates apply.

---

## 7. Quality strategy

| Level | Tooling | What it proves |
|---|---|---|
| Unit | `cargo test`, `proptest` | Domain rules (role-position rule, idempotency, unread and mention counting) |
| Authorization | SpiceDB schema (`contracts/authz/schema.zed`) validated against `spicedb serve-testing` in CI; in-memory `Authorizer` for unit tests | The permission model matches the spec (Database doc §5.3) |
| Runtime | Deterministic harness (paused Tokio clock) | Panicking tasks restarted, circuit breakers, restart limits, backpressure |
| Protocol | Golden files + `cargo-fuzz` on decoders; `buf breaking` from the first tester build | Wire compatibility; malformed input never panics |
| Conformance | One suite run against `MockBackend` and `LiveBackend` (planned: a test for every catalog entry, C17 and C19–C25) | The mock behaves like the server |
| Repository | `sqlx` + testcontainers Postgres | Queries, migrations, per-channel sequencing, idempotency-first insert, partitioning |
| UI | GPUI `TestAppContext` + Gallery screenshots | Views react correctly to Store changes; no visual regressions |
| End-to-end | Headless client(s) against a real server in compose | Full slices: "A sends, B receives within X ms" |
| Load | `tools/loadgen` (Rust, simulates N clients following the workload model) against the server in a container limited to `--cpus=1 --memory=2g`; a CI budget gate from slice 6.1 | Connection, fan-out, latency and memory-budget targets (§1.4) |
| Chaos | `tools/chaos` CLI + Toxiproxy (dev/staging only); results in the nightly CI report | Isolation and recovery targets; runs in CI nightly |
| Security | `cargo-deny`, `cargo-audit`, `cargo-vet`, SAST, DAST, pen-test before GA | Supply chain and app security |
| Migration lint | `squawk` | No locking or unsafe DDL |

**Definition of Done for every slice:**
1. For a user-facing slice, the UI screen is implemented in all states (§6.3) and visible in the app, **fully operable by keyboard** (focus order tested) and **labelled for screen readers** (accessibility-tree snapshot tested). For an ops-only slice, its OpenObserve dashboard JSON or `kizuna` CLI command ships instead.
2. Protocol messages are added, with golden tests.
3. The server handler is implemented, with its task or actor placement documented.
4. Unit, integration and **one end-to-end test** are green, and the conformance suite covers any new command (once it exists: C32).
5. Metrics, traces and **audit events** are emitted where relevant.
6. A threat-model note covers new inputs, new data and new permissions.
7. A demo script is written: the 3–5 steps a reviewer follows to *see* it work.
8. The docs (this file, ADRs, Database doc) are updated.

---

## 8. Security and compliance requirements

> **Honest framing:** software cannot "pass" SOC 2, HIPAA, GDPR or CSA STAR. An *organization* passes audits by combining technical controls, policies, processes and evidence. This system's job is to **provide the technical controls and produce the evidence automatically**. Policies (access reviews, incident response, vendor management, BAAs with cloud providers, training) remain organizational work.
>
> **Real-data gate:** sign-in goes through ZITADEL from the first identity slice (ADR 027), so there is no fake-auth phase. **No real personal or health data may enter the system until (1) off-site backups and a restore drill are done (slice 2.11) and (2) an MFA policy is enforced in ZITADEL (slice 16.1).** Until then the deployment holds test accounts and test data only.

### 8.1 Control matrix

| Control | Design | GDPR | SOC 2 (TSC) | HIPAA Security Rule | CSA CCM v4 domain |
|---|---|---|---|---|---|
| Encryption in transit | TLS 1.3 only (rustls) for clients; where WebSocket TLS terminates is decided with the 6.1 measurements (ADR 037). Internal mTLS from the second node (ADR 034); until then NATS and Valkey are reachable only on private networks (ADR 032). HSTS on HTTP | Art. 32 | CC6.7 | §164.312(e)(1) | CEK, IVS |
| Encryption at rest | Disk encryption, plus application-level AES-256-GCM envelope encryption of user content from the first stored message (slice 6.1). Each DEK is stored **wrapped in Postgres**, written in the transaction that first needs it, so keys and data share one backup; the KEK stays in OpenBao Transit. A history page loads its keys in one query and unwraps them in one Transit batch call (ADR 034) | Art. 32 | CC6.1 | §164.312(a)(2)(iv) | CEK |
| Crypto-shredding | Data keys per (workspace, author). Erasure destroys the wrapped keys; backups are kept 35 days, so a shredded key outlives its erasure by at most 35 days | Art. 17 | C1.2 | §164.310(d)(2) | DSP, CEK |
| Access control | Deny by default. **SpiceDB** (Zanzibar) answers permission checks; **Postgres is the authority** and SpiceDB a rebuildable projection fed by an authz outbox. Roles, grants, channel access, bans, timeouts, mutes and agent grants are all in the SpiceDB schema (Zanzibar-native: one fact, one relationship); no Cedar (ADRs 028, 029). Revocations apply locally at commit; SpiceDB unreachable → uncached checks are denied. One runtime DB role; least-privilege per-context roles for human and tool readers (ADR 033) | Art. 25, 32 | CC6.1–6.3 | §164.312(a)(1) | IAM |
| Authentication | **ZITADEL** (OIDC; the desktop app is a public client with PKCE and a loopback redirect). Passkeys, password and TOTP live in ZITADEL; sign-up is open, workspaces are joined by invite. kizuna issues its own sessions: revocation in < 1 s; a user deactivated in ZITADEL loses access within 10 min. MFA enforced by ZITADEL policy before real data (slice 16.1) | Art. 32 | CC6.1 | §164.312(d) | IAM |
| Audit logging | Append-only, hash-chained, WORM-anchored audit log. Every authz decision on sensitive actions is logged | Art. 30, 33 | CC7.2 | §164.312(b) | LOG |
| Integrity | Hash chains, message edit history, signed releases | Art. 5(1)(f) | PI1 | §164.312(c)(1) | DSP |
| Monitoring and alerting | OpenTelemetry, SLOs, security alerts (brute force, privilege changes, mass export) | Art. 33 (72 h) | CC7.2–7.4 | §164.308(a)(1)(ii)(D) | LOG, SEF |
| Data subject rights | Self-service export (JSON + files) and erasure in the UI | Art. 15, 17, 20 | P-series | (n/a) | DSP |
| Retention and disposal | Per-workspace and per-channel policies, legal hold overrides, deletion evidence | Art. 5(1)(e) | C1.2 | §164.316(b)(2) | DSP |
| Backup and recovery | **35 days of PITR** (pgBackRest WAL archive every ≤ 60 s, encrypted, to SeaweedFS), no monthly full backups. **Mandatory off-site copy** at a second provider (Cloudflare R2), before real data and before the stable release; until then backups stay on the Dokploy server (slice 2.11). Wrapped DEKs restore with the data; SpiceDB is rebuilt from Postgres. OpenBao seal key, root token and recovery keys kept offline. **Quarterly restore drill**, the first before real data (slice 2.11) | Art. 32(1)(c) | A1.2–A1.3 | §164.308(a)(7) | BCR |
| Change management | PR review, CI gates, signed artefacts, migration lint, staged rollout | (n/a) | CC8.1 | §164.308(a)(8) | CCC |
| Vulnerability management | `cargo-audit`/`deny`/`vet`, SBOM (CycloneDX), image scanning, pen tests | Art. 32 | CC7.1 | §164.308(a)(1) | TVM |
| Session security | Idle and absolute timeouts, device list, remote revoke, client cache wipe on revoke, re-check against ZITADEL every 10 min | Art. 32 | CC6.1 | §164.312(a)(2)(iii) | IAM |

Data residency is not part of v1. It comes with a second region (cells, ADR 014).

### 8.2 Threat model highlights (STRIDE)

| Threat | Mitigation |
|---|---|
| Credential attacks | kizuna stores no credentials: passkeys, passwords and TOTP live in ZITADEL, and MFA is enforced there before real data. Token-bucket rate limits per principal and per IP at the gateway. |
| Session theft | 256-bit opaque tokens stored hashed. Bound to a device. Kept in the OS keychain. Rotated on privilege change. |
| Privilege escalation via role edits | Role hierarchy enforced in application code: you cannot edit roles at or above your own. Audit plus admin alert. |
| Stale permission after a revoke | Kick, ban, timeout, mute, role removal and removed grants or access take effect in the local decision cache at commit, before SpiceDB has them; cached decisions are invalidated by SpiceDB Watch; anything uncached is denied while SpiceDB is unreachable. |
| IDOR on messages and files | Every fetch is checked against channel permissions. Downloads stream through the media service (decrypting on the fly) with short-lived download grants for the files the person may see. Uploads stream through the server too (slice 11.1): no presigned URLs, no plaintext at rest. |
| Malicious uploads | Content-type sniffing from the bytes (programs refused), a scanner port before `ready` (infected files quarantined, never served), only image/video/audio shown inline, everything else downloaded with `nosniff` and a sandboxing CSP; previews rendered in a sandboxed worker, no SVG rendering. |
| Script or spoofing through formatted messages | Bodies are an AST, never HTML; the server checks every node (allowlist, depth, sizes), allows only http(s) and mailto links, and refuses control and hidden (bidi) characters in text and links (6.4). The apps render nodes as native elements. |
| SSRF via link unfurl | The unfurl fetcher runs in an isolated egress pool. It denies private IP ranges, has size and time limits, and makes no redirects to internal hosts. |
| Event-bus / cache snooping | Event payloads carry ciphertext for user content. In prod NATS and Valkey are internal only (never through Traefik or on the internet; dev publishes NATS's WebSocket listener behind credentials and holds no real data); NATS has one user per role with subject permissions (ADR 032). Valkey never holds plaintext user content, and uses TLS plus ACL users. |
| DoS / slow clients | Per-connection bounded queues, admission control, rate limits, load shedding (Architecture §8). |
| Insider / DBA access | Application-level content encryption (DB dumps are useless without the KEK in OpenBao). Break-glass access is audited. |
| Agent misuse (Phase 19) | Scoped, expiring grants (a SpiceDB intersection with the user's permissions). Approval gates for sensitive actions. Per-agent rate limits. Kill switch. Full attribution `agent X on behalf of user Y`. |

---

## 9. Delivery plan: phase by phase, slice by slice

### 9.1 The slice loop (applies to every slice)

```
 ① Define contract: Commands/Events in proto + golden tests (v0 until the first tester build)
 ② Build server: handler + task/actor placement + storage + audit + metrics
 ③ Client path: the command in the client's wire mapping, with its conformance test
 ④ Build the screen from the kit against the real server (all states)  ──►  review screen
 ⑤ Verify: unit + integration + e2e + demo script  ──►  merge
```

Each slice is small (about 1–5 days), **visible** (something new on screen), **testable** (at least one automated end-to-end check) and **demoable**. v1 ran this loop UI-first, drawing the screen against `MockBackend` before the contract existed; desktop v2 builds every screen live, and the mock stays a test fixture for engine and screen tests, the Gallery and `just shots` (ADR 039). The server answers a command it doesn't implement with `UNAVAILABLE`. Today, with a server configured, the desktop's `HybridBackend` lets the mock answer the commands the server lacks; C18 deletes it, and from then on the app always talks to the server (§6.1).

### 9.2 Phases and slices

The phase overview and every slice, **with its current status**, live in [ROADMAP.md](../ROADMAP.md) at the repository root. That file is the single source of truth for the plan; keep it updated as slices finish.

## 10. AI readiness (designed now, built last)

Agents are **principals**, not a side API. Because of Principle #2 (everything is a Command), an agent can do anything a user can do, but only what its grant allows.

```mermaid
flowchart LR
  A[AI agent / LLM host] -- MCP (streamable HTTP) --> MCPG[Agent Gateway<br/>MCP server]
  MCPG -- "Command (principal = agent,<br/>on_behalf_of = user, grant_id)" --> GW[Gateway / Command Router]
  GW --> AUTHZ{Authorizer: SpiceDB<br/>user perms ∩ grant scopes}
  AUTHZ -- allowed --> CTX[Owning context]
  AUTHZ -- needs approval --> APPR[Approval queue → user UI]
  CTX --> AUD[Audit: agent X for user Y]
```

- **Effective permission = user's permissions ∩ grant scopes.** An agent can never exceed the human it acts for. In SpiceDB this is an intersection (`&`) of the user's permission with the grant's scopes, held as expiring relationships; there is no second policy engine (ADR 029).
- **Scopes** are coarse and readable: `messages:read`, `messages:write`, `channels:manage`, `files:read`, `search`, `members:read`, `admin:*` (always needs approval).
- **MCP tools are generated from the proto Command catalogue.** Adding a feature automatically makes it available to agents, with JSON Schema derived from proto. Events are exposed as MCP resources and subscriptions (for example "new messages in channel X").
- **Guardrails:** per-agent rate limits, approval gates for destructive or bulk actions, read-only "observe" mode, a kill switch, and full attribution in audit and in the UI (messages carry an "AGENT" badge and "via @agent on behalf of @user").
- **Data protection:** grants are workspace-scoped. Agents get no cross-workspace data. The PHI-sensitivity flag on a workspace can forbid external agents entirely.

**What we must do from Phase 0 to keep this cheap:** keep every action a Command; keep the `principal` and `on_behalf_of` fields in the audit schema and the command context; never build a UI-only path.

---

## 11. Risks and open decisions

| Risk / decision | Notes | Mitigation / default |
|---|---|---|
| GPUI is pre-1.0 and its API changes | GPUI evolves with Zed; breaking changes happen | The published `gpui-pre` crate, pinned exactly (`=0.3.16` today); each weekly release is taken in its own commit through the gate (ADR 039; the first was work-list task P3, 2026-12-08). `client-core` and `rich-text` have no GPUI dependency; ADR 038's portable crates will be refused it by `check-boundaries` (planned, C3), so a GPUI change touches only `session`, the kit and the screens |
| No mobile or web client | GPUI is desktop only | The protocol is client-agnostic. Flutter mobile and Flutter web come later and reuse the portable client crates through Dart build hooks, replacing only the GPUI binding, the I/O host, the kit and the screens (ADR 038; work-list step F.1 picks the binding). Nothing Flutter is built now |
| Component library | Build our own `ui-kit` or adopt an existing GPUI kit | **Decided (2026-12-03, ADR 024): our own `client/ui-kit`**, kept for the design language by ADR 039. GPUI Kit 0.12 was evaluated and not adopted as *the* kit; the cost was building text input, lists and overlays ourselves, so those got early, dedicated slices in Phase 1. gpui-component 0.13 was then measured for complex widgets (R2, 2026-12-09) and not adopted either; a few of its parts are copied into the kit under Apache-2.0 (ADR 024, amended) |
| Postgres message storage at very large scale | One cluster has limits (Database doc §8) | `MessageStore` port; **Citus** distributes the `messaging` tables by `channel_id` when the trigger metrics are hit (app-level sharding or Apache Cassandra remain fallbacks; ScyllaDB is no longer open source) |
| Job system maturity | Our own queue (slice 2.7, 2026-12-07) is young and small: a bug in it could lose or repeat work | It is small on purpose (one table, `SKIP LOCKED` claims, leases, a rescue) and follows Oban's proven model; tests against real Postgres cover a rolled-back enqueue, two claimers, retries, the rescue of a job whose node died, cron across two nodes and the prune. Handlers are idempotent, so a repeat is harmless. Apalis was planned and dropped before it was added (its own pool can't join the caller's transaction) |
| Small box (1 vCPU / 2 GB) | Every component competes for one core and 2 GB | Memory budget per component (Architecture §12.1), CPU-heavy work capped by semaphores, load shedding by priority, and the §1.4 targets checked in CI with a container limited to `--cpus=1 --memory=2g` |
| Supporting-services host | OpenSearch (JVM), OpenObserve, ZITADEL and SpiceDB need RAM the 2 GB app node doesn't have | They run on the Dokploy server (12 GB / 2 vCPU, ADR 016), off the hot path. If it is down, signed-in users keep chatting on cached decisions and keys; new sign-ins and search wait for it (§1.4; Architecture §10) |
| Identity provider (ZITADEL) | Its domain can never change (passkeys are bound to it); open sign-up invites abuse (spam accounts); AGPL-3.0 | Sign-up abuse: email verification, rate limits, and ZITADEL's lockout policy before real users (slice 16.1). AGPL: run unmodified as a separate service. Hostnames fixed before the first sign-up (`idm-dev.bitbound.app`, `idm.bitbound.app`). Everything references our own `principal_id`; `external_identities` maps `(issuer, subject)`, and the `TokenVerifier` port keeps the IdP swappable (ADR 027) |
| Authorization service (SpiceDB) | A second system to run; it can't share a transaction with Postgres | Postgres stays the authority; SpiceDB is fed by an authz outbox, reconciled nightly and rebuildable, so it needs no backup. Decisions are cached per (principal, channel); unreachable → uncached checks are denied (ADR 028) |
| Mock drift | `MockBackend` encodes guesses that the server will contradict | In v2 the mock is a test fixture only and no screen is built against it, so its guesses never become the UX (ADR 039); where it and the server disagree, the server is the spec. Conformance tests on both backends are planned with the catalog work (C17, C19–C25). Until C18 deletes `HybridBackend`, the mock still answers what the server lacks (§6.1) |
| OpenObserve licence | AGPL-3.0 | Approved by policy (principle 9); Kizuna is open source, so AGPL terms cost nothing. Telemetry is plain OTLP, so swapping to Quickwit (Apache-2.0) stays a configuration change |
| Local-first sync engines (ElectricSQL etc.) | Could they replace our sync layer? | Evaluated in Architecture §15.2: **not adopted**. They conflict with server-held encryption keys and the permission model, they are TypeScript-first, and they add a service. We borrow their ideas instead. Revisit if collaborative documents or a web client arrive |
| Open-source licence drift | Upstream projects can relicense (Vault, Redis, Elasticsearch, ScyllaDB all did) | Licence register reviewed quarterly; every infra piece sits behind a port with a named fallback (Architecture §2.2) |
| Actor library | kameo provides OTP strategies, restart limits and bounded mailboxes; it is pre-1.0 | Used only for long-lived stateful tasks (ADR 030), so little depends on it; ractor (MIT) stays the fallback; supervision guarantees are covered by our own tests (Architecture §5.3) |
| E2EE | Requested by some users; conflicts with compliance features | Out of scope; revisit as an optional E2EE-DM ADR |
| Voice/video complexity | Large scope | Optional Phase 17; isolated `CallActor` subtree |

---

## Appendix A: Command catalogue (initial, grows per phase)

`auth.login` · `auth.logout` · `session.list` · `session.revoke` · `profile.get` · `profile.update` · `prefs.fetch` · `prefs.update` · `layout.update` · `people.search` · `status.set` · `presence.set` · `workspace.create` · `workspace.update` · `workspace.list` · `invite.create` · `invite.members` · `invite.accept` · `invite.revoke` · `member.list` · `member.leave` · `member.kick` · `member.ban` · `member.timeout` · `role.create` · `role.update` · `role.delete` · `role.assign` · `overwrite.set` · `category.create` · `channel.create` · `channel.update` · `channel.archive` · `channel.join` · `channel.leave` · `dm.open` · `thread.create` · `thread.follow` · `message.send` · `message.edit` · `message.delete` · `history.fetch` · `reaction.add` · `reaction.remove` · `pin.add` · `pin.remove` · `saved.add` · `reminder.set` · `message.schedule` · `typing.start` · `read.mark` · `upload.begin` · `upload.complete` · `attachment.url` · `search.query` · `notify.prefs.set` · `inbox.fetch` · `dsr.export` · `dsr.erase` · `retention.set` · `hold.create` · `hold.release` · `ediscovery.export` · `audit.query` · `ops.tree` · `ops.kill` · `ops.drain` · `webhook.*` · `bot.*` · `agent.grant` · `agent.revoke` · `approval.decide`
