# Kizuna: Software Design

> **Name:** Kizuna (kee-ZOO-nah): Japanese for the deep, lasting bonds between people
> **Stack:** Rust server (Tokio + kameo actors + Apalis durable jobs + fastwebsockets) · Rust desktop client (GPUI) · PostgreSQL 18 · NATS + JetStream (event and messaging backbone) · Valkey (shared cache) · OpenSearch (search) · OpenObserve (observability, one container) · SeaweedFS (objects) · OpenBao (keys and secrets)
> **Shape:** **one clusterable server binary (`kizuna`) + one client binary (`kizuna-desktop`)**. The same server binary runs alone or as a cluster, with nodes coordinating through NATS. Infrastructure services run alongside it (Architecture §1).
> **Design point:** one **1 vCPU / 2 GB RAM** app node running the hot path: `kizuna` + PostgreSQL 18 + NATS + Valkey. OpenSearch, OpenObserve, OpenBao and SeaweedFS run on the Dokploy server (Architecture §1.2, §12.1). Scaling out is a later option that uses the same code, not a requirement.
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
| Foundation | Phases 1–2 (§9) + Architecture §4–§6 (actor kernel, supervision) |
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
| **Operator / SRE** | Live supervision tree, health, SLO dashboards, chaos controls, safe deploys |
| **AI agent** (last phase) | The same capabilities as a user, under delegated, scoped, audited grants |

### 1.3 One workspace, two flavours

A **Workspace** is the tenant and compliance boundary. When it is created it gets a `kind`:

- `team`: Slack defaults. Private by default, threads in a side panel, the member directory is visible, and default retention policies are on.
- `community`: Discord defaults. Join by invite, roles shown in the member list, forum channels, the member list loads lazily for very large memberships.

Both kinds share **one data model and one protocol**. The flavour only changes defaults and UI emphasis. This keeps us to a single product.

### 1.4 Measurable goals (targets that load tests must prove)

Every target is measured on the **design-point box: 1 vCPU / 2 GB RAM**, with `kizuna`, PostgreSQL, NATS and Valkey co-located (OpenSearch and OpenObserve run on the Dokploy server). Being frugal is a feature: if it is fast on one small core, it is fast everywhere.

| Goal | Target on 1 vCPU / 2 GB |
|---|---|
| Message delivery p99 (send → visible on another client) | **< 100 ms** at 500 msgs/s sustained |
| Sustained message throughput | **≥ 1,000 msgs/s** (batched writes) |
| Concurrent WebSocket connections | **≥ 10,000** |
| Server memory per idle connection | **< 20 KB** |
| `kizuna` total RSS at 10k connections | **≤ 650 MB** (memory budget in Architecture §12.1) |
| Idle footprint (server process, no clients) | **< 60 MB RSS**, near-zero CPU |
| Actor crash → restarted and serving | **< 50 ms** |
| Process crash → restarted (by the container restart policy) and clients resumed or resynced | **< 5 s** |
| Acknowledged message loss on process crash or reboot | **0** (commit is fsync'd before ack) |
| Acknowledged message loss on total disk loss | **≤ 60 s** (WAL archive to SeaweedFS). It becomes 0 once a standby is added (scale-out stage 2) |
| Effect of one user's or channel's failure on others | **None** (isolation by design, verified by chaos tests) |
| Client cold start to interactive | **< 500 ms** |
| Client memory (desktop, 5 workspaces open) | **< 250 MB** |
| Message list scrolling with 100k-message history | **Smooth at the display refresh rate**, no frame > 16 ms |
| Availability SLO (realtime path) | **99.9 %** monthly on one node. 99.95 % once clustered |

Headroom beyond this box comes from scaling up (more vCPU) or out (more nodes, Architecture §12.5). Neither needs a code change, and neither is needed to ship.

---

## 2. Feature scope

### 2.1 Feature catalog

Phase numbers refer to §9.

| Area | Feature | Phase |
|---|---|---|
| **Identity** | Sign up / log in with username + PIN (temporary fake auth) | 3 |
| | Sessions, devices, revoke a session remotely | 3 |
| | Profile: display name, avatar, bio, pronouns, timezone, custom status | 3, 8 |
| | Production identity: passkeys/password + MFA, SSO (OIDC/SAML), SCIM | 16 |
| **Workspaces** | Create (team/community), invite links, join, leave, switcher rail | 4 |
| | Member directory, kick | 4, 10 |
| **Channels** | Text channels, categories, private channels, archive, reorder | 5 |
| | Announcement channels (only some roles can post) | 10 |
| | Forum channels (every post is a thread) | 9 |
| | Voice channels / huddles / screen share | 17 (optional) |
| **Messaging** | Real-time send/receive, history, virtualized scroll | 6 |
| | Optimistic send, retry, idempotency, offline outbox | 6 |
| | Markdown subset, code blocks, links, message grouping | 6 |
| | Edit (with history), delete, reply, reactions, mentions, pins | 7 |
| | Saved items, reminders, scheduled messages | 7 |
| **Conversations** | DMs, group DMs, threads, threads inbox | 9 |
| **Awareness** | Presence, typing, read state, unread and mention badges | 8 |
| **Access** | Roles (hierarchy, colour), channel permission overwrites | 10 |
| | Moderation: ban, timeout, slow mode, delete others' messages | 10 |
| **Files** | Upload with progress, malware scan, previews, link unfurls, file browser | 11 |
| **Search** | Full-text with filters, permission-aware; quick switcher (⌘K) | 12 |
| **Notifications** | In-app inbox, OS notifications, per-scope preferences, DND schedule | 13 |
| **Compliance** | Data export, erasure, retention, legal hold, eDiscovery, audit viewer | 10, 14 |
| **Ops** | System Console (supervision tree, nodes, events, chaos), SLO dashboards | 2, 15 |
| **Integrations** | Incoming/outgoing webhooks, slash commands, bot accounts, API tokens | 18 |
| **AI** | Agent principals, delegated grants, MCP server, approvals, kill switch | 19 |

### 2.2 Explicitly out of scope (for now)

- Mobile and web clients. GPUI targets macOS, Windows and Linux desktops. The protocol is client-agnostic, so mobile and web can come later as separate clients.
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
| PIN | 6–8 digits; not all-same digits, not a sequence; 5 failures → 15 min lockout |

---

## 3. Design principles (non-negotiable)

1. **Let it crash, contain it, recover it.** Each connection, channel, user and background job is an isolated actor under a supervisor. A failure restarts the smallest unit possible. Durable state lives outside actors, so a restart costs a reload and nothing is lost. (Architecture §5–§7)
2. **Everything is a Command or an Event.** Every user action, without exception, is a typed Command over one protocol. Every state change is a typed Event. There are no hidden endpoints. The UI, tests, bots and AI agents all use the same Command catalogue, which is what makes the system *AI-ready by construction* (§10).
3. **UI-first, contract-first, per slice.** Each slice starts as a GPUI screen against a mock backend. Then we freeze the protocol contract, build the server and swap mock for live (§9.1).
4. **Bounded contexts are hard boundaries.** Contexts talk only through Commands and Events. They never share tables or call each other's internals. Crate dependencies enforce this at compile time (Architecture §3.2).
5. **Secure by default.** Deny by default. Encrypt in transit and at rest, with application-level encryption for user content. Audit every security-relevant action. Collect the minimum data. No `unsafe` in application crates.
6. **Observable by default.** Every Command carries a trace context. Every actor exports mailbox depth, processing time and restart counts. If we cannot see it, it is not done.
7. **Backpressure everywhere.** Queues are bounded. Slow consumers get told to resync, not buffered without limit. When overloaded we shed load early and by priority.
8. **Every slice is visible, testable and has UI.** No phase is "backend only". Even the actor kernel ships with a UI (the System Console).
9. **Open source only, no strings attached.** Every library and every piece of infrastructure must be free, OSI-approved open source with no paid tier needed for the features we use. Linked Rust crates must be permissive (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, CC0). `cargo-deny` enforces this in CI and rejects GPL, AGPL, SSPL, BSL and commercial licences. Infrastructure runs as separate, unmodified services, and permissive licences are preferred there too. The approved list is in Architecture §2.2.
10. **Durable work goes through the job system, never through `tokio::spawn`.** Anything that must happen *eventually*, even across crashes and deploys (exports, erasure, retention, thumbnails, scheduled messages, reminders, webhooks, re-indexing), is a **durable job** enqueued *in the same database transaction* as the change that caused it. This is the Oban model, implemented with Apalis + apalis-postgres (Architecture §7).
11. **Accessible and keyboard-first, from the first component.** Every control is reachable and operable by keyboard alone, has a visible focus, and exposes a role, label and state to screen readers (VoiceOver, Narrator/NVDA, Orca) through GPUI's AccessKit support. This is tested automatically (focus-order walks and accessibility-tree snapshots in CI), never retrofitted.

---

## 4. Domain model and boundary definitions

### 4.1 Ubiquitous language

| Term | Meaning |
|---|---|
| **Principal** | Anything that can act: a `human` user, an `agent`, or the `system` |
| **Workspace** | Tenant and compliance boundary; `kind = team \| community` |
| **Member** | A principal's membership in a workspace (nickname, roles, join date) |
| **Channel** | A conversation container. Kinds: `text`, `announcement`, `forum`, `voice`, `dm`, `group_dm`, `thread` |
| **Thread** | A channel whose `parent_id` is a channel and whose `root_message_id` is the message that started it. Threads are channels, so they get ordering, read state and permissions for free |
| **Message** | A user-authored entry in a channel, addressed as `(channel_id, message_id)` |
| **Channel event** | Any ordered change in a channel (message created, edited or deleted, reaction added, pin…), numbered by a dense per-channel `seq` |
| **Role** | A named permission set with a hierarchy position |
| **Overwrite** | A per-channel allow/deny of permissions for a role or a member |
| **Read state** | A user's last-read `seq` per channel plus a mention count |
| **Presence** | Ephemeral online / idle / dnd / offline status, never stored in the system of record |
| **Grant** | A delegation from a human to an agent: scopes + workspace + expiry |

### 4.2 Bounded contexts

Each context is its own crate, Postgres schema, supervisor subtree and event stream.

| # | Context | Owns (data) | Key Commands | Key Events | Depends on (events from) |
|---|---|---|---|---|---|
| 1 | **Identity** | principals, credentials, sessions, devices, profiles | `auth.signup`, `auth.login`, `auth.logout`, `session.revoke`, `profile.update` | `UserCreated`, `SessionOpened`, `SessionRevoked`, `ProfileUpdated` | none |
| 2 | **Directory** | workspaces, memberships, invites | `workspace.create`, `invite.create`, `invite.accept`, `member.leave`, `member.kick` | `WorkspaceCreated`, `MemberJoined`, `MemberLeft` | Identity |
| 3 | **Access** | roles, member-roles, channel overwrites, bans, timeouts | `role.*`, `overwrite.set`, `member.ban`, `member.timeout` | `RoleChanged`, `PermissionsChanged`, `MemberBanned` | Directory, Conversation |
| 4 | **Conversation** | channels, categories, threads, DM participants | `channel.create`, `channel.update`, `channel.archive`, `thread.create`, `dm.open` | `ChannelCreated`, `ChannelUpdated`, `ThreadCreated` | Directory, Access |
| 5 | **Messaging** | messages, channel events, reactions, pins, edits, saved items, scheduled messages | `message.send`, `message.edit`, `message.delete`, `reaction.add`, `pin.add`, `history.fetch` | `MessageCreated`, `MessageEdited`, `MessageDeleted`, `ReactionAdded` | Conversation, Access |
| 6 | **Realtime** (Gateway) | connections, subscriptions, presence, typing (all ephemeral) | `hello`, `subscribe`, `presence.set`, `typing.start` | `PresenceUpdated`, `TypingStarted` | everything (fan-out) |
| 7 | **ReadState & Notify** | read states, notification prefs, inbox | `read.mark`, `notify.prefs.set`, `inbox.fetch` | `ReadStateUpdated`, `NotificationCreated` | Messaging, Access |
| 8 | **Media** | attachments, uploads, previews, unfurls | `upload.begin`, `upload.complete`, `attachment.fetch_url` | `AttachmentReady`, `AttachmentQuarantined` | Messaging |
| 9 | **Search** | derived search index (rebuildable) | `search.query` | none | Messaging, Media, Access |
| 10 | **Compliance** | retention policies, legal holds, data-subject requests, data keys | `retention.set`, `hold.create`, `dsr.export`, `dsr.erase` | `ErasureCompleted`, `RetentionApplied` | all (read via events) |
| 11 | **Audit** | append-only, hash-chained audit log | `audit.query` (admin) | none (sink) | all |
| 12 | **Ops** | node membership, actor tree snapshots, chaos controls | `ops.tree`, `ops.kill`, `ops.drain` | `NodeJoined`, `ActorRestarted` | kernel |
| 13 | **Integration & Agents** | webhooks, bots, API tokens, agent grants | `webhook.*`, `agent.grant`, `agent.revoke` | `GrantIssued`, `AgentActed` | Identity, Access |

**Boundary rules**

- A context **may** read another context's *events* and keep its own projection of them. For example, Messaging keeps a local projection of channel → workspace so it does not have to query Conversation.
- A context **may not** read another context's tables, import its crate, or call its actors directly. Synchronous cross-context checks, such as a permission check on send, go through a **port**: a trait defined by the *consuming* context in its own crate, implemented in the `kizuna` app by adapting the owning context's contract, and injected at composition time. There is no shared domain crate; modules share nothing but published contracts (Architecture §3). The hot path uses in-memory projections, never cross-schema SQL.
- **Authorization lives in one place** (Access), but it is *evaluated* at the edge of every Command handler through the `Authorizer` port.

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

Schemas live in `crates/proto/` and are checked by `buf lint` and `buf breaking` in CI.

```proto
syntax = "proto3";
package kizuna.v1;

message Frame {
  uint32 v = 1;                       // protocol major version
  oneof body {
    Hello      hello      = 2;        // client → server: version, device, resume token
    Welcome    welcome    = 3;        // server → client: session id, heartbeat interval, limits
    Command    command    = 4;        // client → server
    Reply      reply      = 5;        // server → client (correlated by req_id)
    Event      event      = 6;        // server → client (pushed)
    Heartbeat  heartbeat  = 7;        // both ways
    Control    control    = 8;        // server → client: Reconnect{after_ms}, Resync{scope}, RateLimited{retry_ms}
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
| **Idempotency** | Each mutating command carries an `idempotency_key`. The server stores `(principal, key) → result` for 24 h and returns the original result on a retry. |
| **Ordering** | Total order **per channel** (`channel_seq`, assigned by the single owning ChannelActor). No global order; it is not needed. |
| **Two sequence levels** | `session_seq` lets you *resume* a dropped connection by replaying the session buffer. `channel_seq` lets you *detect gaps* and fetch missing channel events, even across sessions and devices. |
| **Resume vs resync** | On reconnect the client sends `Hello{resume_token, last_session_seq}`. If the server still holds the buffer (≤ 60 s or ≤ 2,000 events), it replays it (**resume**). Otherwise it sends `Control.Resync` and the client fetches deltas per channel from `channel_seq` (**resync**). |
| **Addressing** | Messages are always addressed as `(channel_id, message_id)`. This makes routing and storage lookups O(1). |
| **IDs** | UUIDv7 everywhere (PostgreSQL 18 native `uuidv7()`; Database doc §3): time-ordered and minted anywhere without coordination. Sent as 16-byte `bytes` on the wire and as canonical strings in JSON/MCP. Order inside a channel comes from `channel_seq`, never from IDs. |
| **Versioning** | Additive changes only within `v1`. Breaking changes need a new major version, and the server supports N and N-1. |
| **Rate limits** | Token bucket per principal, per command class and per IP. Exceeding it returns `RATE_LIMITED` with `retry_after_ms`. |
| **Errors** | Users never see a stack trace. Every error has an `error_id` that links to a trace. |

### 5.4 Subscriptions (what a session receives)

| Subscription | When | Contains |
|---|---|---|
| `user:{me}` | Always | DMs, mentions, read-state sync across devices, notifications, session revocation |
| `workspace:{id}:activity` | For each workspace the user is in | Lightweight "channel X has a new message at seq N" events, enough to show unread dots without full fan-out |
| `channel:{id}` | Channels open on screen, plus recently visited ones (LRU of 20) | Full channel events |
| `presence:{ws}:{range}` | Visible slice of the member list (lazy, Discord-style) | Presence for those members only |

---

## 6. Client design (GPUI)

### 6.1 Layers

```
┌─────────────────────────────────────────────────────────────────────┐
│ Views (GPUI)   WorkspaceRail · Sidebar · MessagePane · Composer ·     │
│                RightPanel · Modals · Overlays · SystemConsole         │
├─────────────────────────────────────────────────────────────────────┤
│ View models    Entity<ChannelView>, Entity<ComposerState>, …          │
│                (derived, per-window UI state)                         │
├─────────────────────────────────────────────────────────────────────┤
│ Stores         Entity<SessionStore>, Entity<WorkspaceStore>,          │
│                Entity<ChannelStore>, Entity<MessageStore>,            │
│                Entity<PresenceStore>, Entity<ReadStateStore>          │
│                (single source of truth for UI; apply Events)          │
├─────────────────────────────────────────────────────────────────────┤
│ client-core    CommandBus · SyncEngine · OfflineOutbox · LocalStore   │
│ (no GPUI dep)  trait Backend { send(Command), events() -> Stream }    │
│                ├─ MockBackend  (scripted data, latency, failures)     │
│                └─ LiveBackend  (WebSocket, resume, backoff)           │
├─────────────────────────────────────────────────────────────────────┤
│ LocalStore     SQLite + SQLCipher (key in OS keychain)                │
└─────────────────────────────────────────────────────────────────────┘
```

- `client-core` runs networking on a **dedicated Tokio runtime thread**. It talks to GPUI through bounded async channels. Events are applied to Stores on the foreground thread, and Stores notify observers. The UI never blocks on I/O.
- **Optimistic updates.** A Command first applies a *pending* mutation to the Store (for example, a message with `state = Sending`). It is reconciled by the `Reply`/`Event`, or rolled back with an inline error and a **Retry** action.
- **The `Backend` trait is the seam that makes UI-first work possible.** Every screen is built against `MockBackend` first. `MockBackend` has a developer menu that can simulate *offline, high latency, error rate, slow consumer, server restart*.

### 6.2 Design system (`client/ui-kit`)

> The concrete design language (palette, type, spacing, motion, components, voice) is defined in [04-DESIGN-LANGUAGE.md](04-DESIGN-LANGUAGE.md); tokens live in `docs/design/design-tokens.json` and become `client/ui-kit` constants in slice 1.1.


- **Tokens:** colour (semantic: `bg.surface`, `text.muted`, `accent`, `danger`, `presence.online`…), spacing (4-px scale), radii, type scale (Inter/system UI plus a monospace for code), elevation, motion durations. Light and dark themes, plus high contrast.
- **Components:** Button, IconButton, Input, TextArea / RichComposer, Avatar (with presence dot and status), Badge / UnreadPill, Tooltip, Menu / ContextMenu, Modal, Sheet / RightPanel, Toast, Tabs, Toggle, Checkbox, Radio, Select, Popover, Skeleton, Divider, ScrollArea, **VirtualList** (variable height, anchored to the bottom, keeps scroll position when older messages are prepended), EmojiPicker, MentionAutocomplete, FileDropZone, ProgressBar, KeyboardShortcutHint, EmptyState, ErrorState, Banner (offline / reconnecting / degraded).
- **Gallery window:** a Storybook-style GPUI window that renders every component in every state. It doubles as the visual regression target.
- **Accessibility:** full keyboard navigation and visible focus rings. Every interactive element has a label. Contrast meets WCAG 2.2 AA. Reduced-motion setting.
- **Internationalisation:** every user-facing string is in a resource file from day one (Fluent). RTL is not supported in v1, but the layout is built to allow it.

### 6.3 Screen inventory (designed in Phase 1, wired phase by phase)

Every screen has these states: **loading (skeleton) · empty · populated · error · offline · reconnecting · permission-denied**.

| Area | Screens and components |
|---|---|
| **Onboarding** | Splash / server picker · Sign up (username, PIN, confirm PIN, strength rules) · Log in · Locked-out notice · First-run "create or join workspace" |
| **Shell** | Workspace rail (icons, unread dot, mention badge, drag to reorder, add/join) · Sidebar (workspace header menu, search trigger, threads/inbox/saved shortcuts, categories with collapse, channels with unread/muted/private states, DM list with presence) · Main pane · Right panel (thread, members, channel details, pins, files, profile) · Status bar (connection pill, RTT, sync state) |
| **Message pane** | Channel header (name, topic, members count, pins, call (later), details) · Message list (day dividers, "New messages" divider, author grouping, hover toolbar: react/reply/thread/more, edited marker, deleted tombstone, system messages, reply quote, thread summary "12 replies · last 3m ago", reactions bar, attachments grid, link unfurl cards, code blocks, mentions highlight, jump-to-present button) · Typing indicator · Composer (rich text, mentions, emoji, attachments with progress, edit mode, reply mode, slow-mode countdown, disabled-by-permission state, offline queued state) |
| **Threads & DMs** | Thread panel · Threads inbox · DM list · New DM / group DM picker · Forum channel grid (posts, tags, sort) |
| **People** | Member list (grouped by role, lazy) · Profile popover · Full profile · Custom status editor · Presence picker |
| **Overlays** | Quick switcher (⌘K) · Search overlay with filters and results in context · Emoji picker · Invite modal · Create channel / category modal · Confirmations |
| **Notifications** | Inbox (mentions, replies, reactions) · OS notification · DND schedule |
| **Settings: user** | Profile · Sessions and devices (revoke) · Notifications · Appearance (theme, density, font size) · Accessibility · Keybindings · Privacy (export my data, delete my account, consents) · Security activity |
| **Settings: workspace** | Overview · Roles (editor, hierarchy drag, permission matrix) · Channel permissions (overwrites) · Members (search, roles, kick/ban/timeout) · Invites · Moderation (slow mode, bans) · Audit log viewer · Retention · Legal holds · eDiscovery export · Integrations · Agents |
| **System Console** (operators) | Supervision tree (live, restart counters, mailbox depth) · Nodes and channel placement · Event tail · Metrics sparklines · Chaos controls (dev/staging only) |
| **Agents** (Phase 19) | Connect agent · Grant consent screen (scopes, expiry) · Agent activity feed · Pending approvals · Kill switch |

### 6.4 Keyboard-first

⌘K quick switcher · ⌥↑/↓ previous/next channel · ⌥⇧↑/↓ previous/next unread · ↑ in an empty composer edits your last message · ⌘⇧A all threads · Esc marks read and closes the panel · ⌘/ shows all shortcuts. Every binding can be changed.

---

## 7. Quality strategy

| Level | Tooling | What it proves |
|---|---|---|
| Unit | `cargo test`, `proptest` | Domain rules (permission evaluation, PIN rules, seq allocation) |
| Actor | Kernel test harness (deterministic, paused Tokio clock) | Supervision strategies, restart intensity, backpressure |
| Protocol | Golden files + `buf breaking` + `cargo-fuzz` on decoders | Wire compatibility; malformed input never panics |
| Repository | `sqlx` + testcontainers Postgres | Queries, migrations, fencing, partitioning |
| UI | GPUI `TestAppContext` + Gallery screenshots | Views react correctly to Store changes; no visual regressions |
| End-to-end | Headless client(s) against a real server in compose | Full slices: "A sends, B receives within X ms" |
| Load | `tools/loadgen` (Rust, simulates N clients with realistic behaviour) against the server in a container limited to `--cpus=1 --memory=2g` | Connection, fan-out, latency and memory-budget targets (§1.4) |
| Chaos | `tools/chaos` + Toxiproxy + System Console | Isolation and recovery targets; runs in CI nightly |
| Security | `cargo-deny`, `cargo-audit`, `cargo-vet`, SAST, DAST, pen-test before GA | Supply chain and app security |
| Migration lint | `squawk` | No locking or unsafe DDL |

**Definition of Done for every slice:**
1. The UI screen is implemented in all states (§6.3) and visible in the app, **fully operable by keyboard** (focus order tested) and **labelled for screen readers** (accessibility-tree snapshot tested).
2. Protocol messages are added, with golden tests.
3. The server handler is implemented, with a supervision placement documented.
4. Unit, integration and **one end-to-end test** are green.
5. Metrics, traces and **audit events** are emitted where relevant.
6. A threat-model note covers new inputs, new data and new permissions.
7. A demo script is written: the 3–5 steps a reviewer follows to *see* it work.
8. The docs (this file, ADRs, Database doc) are updated.

---

## 8. Security and compliance requirements

> **Honest framing:** software cannot "pass" SOC 2, HIPAA, GDPR or CSA STAR. An *organization* passes audits by combining technical controls, policies, processes and evidence. This system's job is to **provide the technical controls and produce the evidence automatically**. Policies (access reviews, incident response, vendor management, BAAs with cloud providers, training) remain organizational work.
>
> **Fake auth caveat:** username + PIN is acceptable for development and demos only. **No real personal or health data may enter the system until Phase 16 (production identity with MFA/SSO) ships.** This is enforced by a `deployment.mode = dev | prod` flag. Prod mode refuses to start while PIN auth is enabled.

### 8.1 Control matrix

| Control | Design | GDPR | SOC 2 (TSC) | HIPAA Security Rule | CSA CCM v4 domain |
|---|---|---|---|---|---|
| Encryption in transit | TLS 1.3 only (rustls). mTLS between services. HSTS on HTTP | Art. 32 | CC6.7 | §164.312(e)(1) | CEK, IVS |
| Encryption at rest | Disk encryption, plus application-level AES-256-GCM envelope encryption of user content, with DEKs wrapped by a KEK in OpenBao Transit (or a cloud KMS) | Art. 32 | CC6.1 | §164.312(a)(2)(iv) | CEK |
| Crypto-shredding | Data keys per (workspace, author). Erasure destroys the keys, so backups become unreadable | Art. 17 | C1.2 | §164.310(d)(2) | DSP, CEK |
| Access control | Deny by default. Role/overwrite permission bitfields. Admin and agent policies in Cedar. Least-privilege DB roles per context | Art. 25, 32 | CC6.1–6.3 | §164.312(a)(1) | IAM |
| Authentication | Dev: PIN (Argon2id, lockout). Prod: passkeys/password + MFA, SSO, short-lived sessions, revocation in < 1 s | Art. 32 | CC6.1 | §164.312(d) | IAM |
| Audit logging | Append-only, hash-chained, WORM-anchored audit log. Every authz decision on sensitive actions is logged | Art. 30, 33 | CC7.2 | §164.312(b) | LOG |
| Integrity | Hash chains, message edit history, signed releases | Art. 5(1)(f) | PI1 | §164.312(c)(1) | DSP |
| Monitoring and alerting | OpenTelemetry, SLOs, security alerts (brute force, privilege changes, mass export) | Art. 33 (72 h) | CC7.2–7.4 | §164.308(a)(1)(ii)(D) | LOG, SEF |
| Data subject rights | Self-service export (JSON + files) and erasure in the UI | Art. 15, 17, 20 | P-series | (n/a) | DSP |
| Retention and disposal | Per-workspace and per-channel policies, legal hold overrides, deletion evidence | Art. 5(1)(e) | C1.2 | §164.316(b)(2) | DSP |
| Backup and recovery | PITR (pgBackRest WAL archive every ≤ 60 s), encrypted off-node backups in SeaweedFS, restore drills monthly | Art. 32(1)(c) | A1.2–A1.3 | §164.308(a)(7) | BCR |
| Change management | PR review, CI gates, signed artefacts, migration lint, staged rollout | (n/a) | CC8.1 | §164.308(a)(8) | CCC |
| Vulnerability management | `cargo-audit`/`deny`/`vet`, SBOM (CycloneDX), image scanning, pen tests | Art. 32 | CC7.1 | §164.308(a)(1) | TVM |
| Data residency | Workspace `data_region`. Storage and processing are pinned to that region's cell | Ch. V | (n/a) | (n/a) | DSP |
| Session security | Idle and absolute timeouts, device list, remote revoke, client cache wipe on revoke | Art. 32 | CC6.1 | §164.312(a)(2)(iii) | IAM |

### 8.2 Threat model highlights (STRIDE)

| Threat | Mitigation |
|---|---|
| PIN brute force | Argon2id. Per-account lockout and per-IP rate limits. Credential-stuffing detection. PIN removed in prod. |
| Session theft | 256-bit opaque tokens stored hashed. Bound to a device. Kept in the OS keychain. Rotated on privilege change. |
| Privilege escalation via role edits | Role hierarchy enforced: you cannot edit roles at or above your own. Audit plus admin alert. |
| IDOR on messages and files | Every fetch is checked against channel permissions. Downloads stream through the media service (decrypting on the fly) using short-lived signed tokens scoped to one attachment. Presigned URLs are used only for uploads into quarantine. |
| Malicious uploads | Content-type sniffing, malware-scan quarantine, previews rendered in a sandboxed worker, no SVG rendering. |
| SSRF via link unfurl | The unfurl fetcher runs in an isolated egress pool. It denies private IP ranges, has size and time limits, and makes no redirects to internal hosts. |
| Event-bus / cache snooping | Event payloads carry ciphertext for user content. NATS: TLS, per-node credentials, least-privilege subject permissions. Valkey never holds plaintext user content, and uses TLS plus ACL users. |
| DoS / slow clients | Per-connection bounded queues, admission control, rate limits, load shedding (Architecture §8). |
| Insider / DBA access | Application-level content encryption (DB dumps are useless without KMS). Break-glass access is audited. |
| Agent misuse (Phase 19) | Scoped, expiring grants. Approval gates for sensitive actions. Per-agent rate limits. Kill switch. Full attribution `agent X on behalf of user Y`. |

---

## 9. Delivery plan: phase by phase, slice by slice

### 9.1 The slice loop (applies to every slice)

```
 ① Design UI in GPUI against MockBackend (all states)  ──►  review screen
 ② Freeze contract: Commands/Events in proto + golden tests
 ③ Build server: handler + actor placement + storage + audit + metrics
 ④ Swap MockBackend → LiveBackend for this feature flag
 ⑤ Verify: unit + integration + e2e + demo script  ──►  merge
```

Each slice is small (about 1–5 days), **visible** (something new on screen), **testable** (at least one automated end-to-end check) and **demoable**.

### 9.2 Phase overview

| Phase | Name | Visible outcome |
|---|---|---|
| 0 | Project setup | App window and server talk; CI green; local infra up |
| 1 | Design system and full mock shell | The whole product is clickable with mock data |
| 2 | Kernel and realtime foundation | Live connection, System Console shows the supervision tree, chaos buttons work |
| 3 | Identity (fake auth) | Sign up, log in, sessions, profile |
| 4 | Workspaces and membership | Create/join workspaces, member list, switcher |
| 5 | Channels | Real channels and categories in the sidebar |
| 6 | Messaging core | Real-time chat between two clients |
| 7 | Message interactions | Edit, delete, reply, react, mention, pin, save |
| 8 | Presence and awareness | Presence dots, typing, unread badges |
| 9 | Threads and DMs | Thread panel, DMs, group DMs, forums |
| 10 | Roles, permissions, moderation | Role editor, overwrites, bans, audit viewer |
| 11 | Files and media | Uploads, previews, unfurls |
| 12 | Search | ⌘K and full-text search |
| 13 | Notifications | Inbox, OS notifications, preferences |
| 14 | Compliance features | Export, erasure, retention, legal hold, eDiscovery |
| 15 | Scale and resilience hardening | Small-box load proof, zero-loss restarts, chaos reports; scale-out when needed |
| 16 | Production identity | MFA, passkeys, SSO, SCIM (unlocks real data) |
| 17 | Voice and video (optional) | Voice channels, huddles, screen share |
| 18 | Integrations | Webhooks, slash commands, bots |
| 19 | AI agents | Agents act as users under delegated grants via MCP |

### 9.3 Slices

Columns: **UI** = what you see · **Server** = what is built · **Test / Done when**

#### Phase 0: Project setup

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 0.1 | Workspace and toolchain | `kizuna-desktop` opens a window showing name, version, commit | Cargo workspace, pinned toolchain, crate skeletons (Architecture §3) | CI runs fmt, clippy `-D warnings`, test, deny, audit; window opens in a GPUI test |
| 0.2 | Dev infrastructure | Splash shows **Server: reachable / unreachable** plus a dependency checklist (Postgres 18 ✓ · NATS ✓ · Valkey ✓ · OpenSearch ✓ · OpenObserve ✓ · OpenBao ✓ · SeaweedFS ✓), polled every 2 s | `kizuna serve` exposes `/livez` and `/readyz`, and `kizuna doctor` checks every dependency and version. Mac: Postgres.app 18.7 + `brew install nats-server valkey`. Dokploy: OpenSearch, OpenObserve, OpenBao and SeaweedFS (`kizuna-dev`) | `kizuna doctor && just test-e2e` pass; stopping any dependency flips its item red within 2 s; `kizuna doctor` refuses Postgres < 18 |
| 0.3 | Telemetry to OpenObserve | Diagnostics panel shows client/server versions, the last trace ID (clickable → opens the trace in OpenObserve), and live CPU/RSS | `tracing` + OpenTelemetry → OTLP to **OpenObserve** (logs, metrics, traces); redaction layer; `/metrics` too | One request's log, metrics and trace are all visible in OpenObserve under the same trace ID |
| 0.4 | Config and secrets | Diagnostics shows the environment (dev/staging/prod) badge | Layered config (file → env → OpenBao), `deployment.mode` guard | Prod mode with PIN auth refuses to boot (test) |
| 0.5 | Licence gate | Diagnostics → "Open-source licences" screen lists every dependency and its licence (generated) | `cargo-deny` licence allowlist, `cargo-about` notice generation, infra licence register | Adding a GPL/AGPL/BSL crate fails CI (test with a fixture crate) |

#### Phase 1: Design system and full mock shell

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 1.1 | Tokens, themes and Gallery | Gallery window: colours, type, spacing, depth, motion; light/dark/high-contrast + follow-OS switch | none | Token snapshot test; contrast checker passes AA (7:1 high contrast) in CI |
| 1.2 | **Keyboard and focus foundation** | Gallery: a keyboard-only walkthrough; visible `glow-focus` on every focusable thing; ⌘/ shortcut sheet | none | Focus manager: Tab/Shift-Tab order, **roving focus** in lists/menus/rail (arrows, Home/End, type-ahead), **F6 / Shift-F6 cycles panes** (rail → sidebar → messages → composer → right panel), focus restored when overlays close, focus trapped only in modals (Esc exits). Shortcut registry: rebindable, conflict detection, shown in tooltips/menus. **Test:** an automated walk tabs through the Gallery and asserts the exact focus order; no keyboard trap outside modals; every action reachable without a pointer |
| 1.3 | **Accessibility tree** | Gallery: an "a11y inspector" pane showing each component's role, label and state | none | Every `ui-kit` component sets role + accessible label + state through GPUI's AccessKit (`role`, `aria_label`, selected/expanded/toggled, position in set). **CI test:** `debug_a11y_tree_json()` snapshots per component and screen, so a missing label or role fails the build. Respects OS reduce motion, increase contrast, reduce transparency, text scaling 90–130 %. Manual pass with VoiceOver (macOS) each phase; NVDA (Windows) and Orca (Linux) before release |
| 1.4 | **Text input engine** | Gallery: single-line, multi-line and composer inputs | none | Own text editing: IME composition (Chinese/Japanese/Korean), selection (mouse + keyboard, word/line), clipboard, undo/redo, bidirectional-safe caret movement; exposed to screen readers as a text field with caret and selection (synthetic text-run children). **Test:** keyboard editing matrix; IME composition simulated in tests; a11y snapshot shows value + selection |
| 1.5 | **Overlay and focus layers** | Gallery: menu, context menu, popover, tooltip, dialog, sheet, toast | none | One overlay system: anchored positioning that flips at window edges, stacking order by elevation, Esc / click-outside dismissal, focus moved in and restored out, `aria-modal`-equivalent for dialogs, toasts announced politely (live region). **Test:** open/close every overlay by keyboard only; focus returns to the trigger |
| 1.6 | Core components | Gallery page per component, every state (all keyboard-operable, all labelled) | none | Component tests: focus, keyboard, disabled, a11y snapshot, motion respects reduce-motion |
| 1.7 | VirtualList | Gallery: 100k mock messages, anchored scroll, prepend without jump | none | Bench: no frame > 16 ms; prepend keeps the anchor; screen readers get position-in-set ("message 3,412 of 100,000") without materialising all rows; arrow-key navigation between messages |
| 1.8 | App shell | Rail, sidebar, main and right panel; resizable (by keyboard too), collapsible, sizes persisted | none | Layout tests; sizes restored after restart; F6 region cycling works across the real shell |
| 1.9 | Mock screens | Every screen in §6.3 navigable with mock data, all states, **keyboard-only** | none | Screen-inventory checklist 100 %; navigation tests; a11y snapshot per screen |
| 1.10 | Backend trait and MockBackend | Dev menu: simulate offline / latency / errors / server restart | none | Views show the right banners and states under each simulation; status changes are announced to screen readers |

#### Phase 2: Kernel and realtime foundation

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 2.1 | Actor kernel | **System Console**: live supervision tree with restart counters and mailbox depth | kameo supervisors (OneForOne / OneForAll / RestForOne, restart limits, bounded mailboxes) + thin `kernel` crate: escalation, partitioned supervisors, registry, hibernation, watchdog, lifecycle metrics | Property tests on strategies; killing a child restarts it within 50 ms |
| 2.2 | Protocol | Diagnostics: negotiated protocol version | `proto` crate, envelope, codegen, golden files | `buf breaking` in CI; the fuzzer runs 10 min with no panic |
| 2.3 | Gateway and sessions | Connection pill: **Connected · 12 ms**; reconnecting banner | WebSocket listener, Hello/Welcome/Heartbeat, `SessionActor` per connection under `SessionSupervisor` | 10k local connections stable; killing a SessionActor makes the client reconnect automatically |
| 2.4 | Resume | Pill shows "Resumed" or "Resynced" after a blip | Session replay buffer, resume tokens | Toxiproxy 5 s cut → resume with 0 lost events |
| 2.5 | Event bus (NATS JetStream) | Console **Events** tab: live tail, stream and consumer lag, DLQ with replay | Transactional outbox → relay → JetStream streams; durable consumers; core NATS for realtime; KV for membership | Kill the relay mid-batch → no lost or duplicated events; restart NATS → everything resumes |
| 2.8 | Caching | Console **Cache** tab: hit ratio, evictions and memory per cache kind (L1 moka, L2 Valkey) | `cache` crate: L1 moka + L2 Valkey cache-aside, versioned keys, NATS `cache.inval.*` broadcasts, stampede protection, fail-open to Postgres | Change a profile → every node shows the new name in < 100 ms; stop Valkey → app keeps working (falls back to L1 + Postgres) |
| 2.6 | Chaos controls | Console buttons: kill actor, add latency, crash subtree | `ops` context (dev/staging only, audited) | Nightly chaos suite green |
| 2.7 | Durable jobs | Console **Jobs** tab: queues, counts by state, a job's attempts and errors, retry/cancel/discard buttons (our open replacement for "Oban Web") | `jobs` crate over Apalis + apalis-postgres: transactional enqueue, retries with backoff, cron, priorities, unique jobs, per-queue concurrency and rate limits, pruning; workers run under kernel supervisors | Enqueue in a rolled-back transaction → no job. Kill the node mid-job → the job is retried on another node. A cron "heartbeat" job is visible ticking in the UI |

#### Phase 3: Identity (fake auth)

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 3.1 | Sign up | Sign-up form with live validation and PIN rules | `auth.signup`, Argon2id on a blocking pool, `UserCreated` | Duplicate username and weak-PIN cases; audit event written |
| 3.2 | Log in / log out | Login, "remember this device", lockout notice | `auth.login`, sessions, lockout, token in the OS keychain | 5 failures → lockout; token survives an app restart |
| 3.3 | Sessions and devices | Settings → Sessions: list, revoke | `session.revoke` → push `SessionRevoked` → socket closed | Revoked device is disconnected in < 1 s and its local cache is wiped |
| 3.4 | Profile | Profile editor and popover | `profile.update` | Change on A shows on B in real time |
| 3.5 | Audit foundation | Settings → Security activity (own events) | Audit writer, hash chain, `tools/audit-verify` | Tampering with a row → verifier fails |

#### Phase 4: Workspaces and membership

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 4.1 | Create workspace | Create flow (name, icon placeholder, kind), rail icon | `workspace.create`, `WorkspaceActor`, default roles and channel | Workspace appears on all of the user's devices |
| 4.2 | Invites and join | Invite modal (copy link, expiry, max uses), join screen | `invite.create`, `invite.accept` | Expired or exhausted invites are rejected |
| 4.3 | Member list | Right-panel member list, lazy loaded | Member projection, paged queries | 10k members scroll smoothly |
| 4.4 | Switcher | Rail drag-reorder, unread dot placeholder | Per-user rail order setting | Order syncs across devices |
| 4.5 | Leave / kick | Leave confirmation; kick from the member menu (owner) | `member.leave`, `member.kick` | Kicked user's session drops the workspace live |

#### Phase 5: Channels

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 5.1 | Text channels and categories | Sidebar sections, create modal | `channel.create`, `category.create` | Created channel appears for all members live |
| 5.2 | Browse and private channels | Channel browser, private lock icon, add members | Private membership, visibility filtering | A non-member cannot see a private channel (test) |
| 5.3 | Channel settings | Rename, topic, archive, drag reorder | `channel.update`, `channel.archive`, positions | Concurrent reorders converge |
| 5.4 | Channel details panel | Right panel: about, members, created by | Query endpoint | Matches the server state |

#### Phase 6: Messaging core

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 6.1 | Send and receive | Composer plus live list | `ChannelActor` (seq, fenced batched writes, fan-out), `message.send` | Two clients: p99 < 100 ms locally; ordering identical on both |
| 6.2 | History | Infinite scroll up, day dividers, "New messages" divider, jump to latest | `history.fetch` (before/after/around) | 100k-message channel: scroll bench green |
| 6.3 | Reliability | Sending / failed states, Retry, Delete draft | Idempotency store, ack after commit | Kill the ChannelActor mid-send → exactly one message, no loss |
| 6.4 | Formatting | Markdown subset, code blocks with highlighting, links, author grouping | Server-side validation and length limits | Malicious markdown/XSS corpus renders inert |
| 6.5 | Offline | Offline banner, queued messages, cached history | LocalStore (SQLCipher), offline outbox, resync | Airplane mode → queue → reconnect → delivered once |

#### Phase 7: Message interactions

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 7.1 | Edit and delete | ↑ to edit, "(edited)" plus history popover, delete tombstone | `message.edit`, `message.delete`, edit history | Edits keep the order; history retained according to policy |
| 7.2 | Reply | Quote-reply chip, jump to original | `reply_to_id` | Reply to a deleted message shows a tombstone |
| 7.3 | Reactions | Emoji picker, reaction bar, who-reacted tooltip | `reaction.add` / `reaction.remove`, summary aggregation | 100 concurrent reactors → correct counts |
| 7.4 | Mentions | @autocomplete (users, roles, @here, @channel), highlight | Mention parsing and permission (`MENTION_EVERYONE`) | Mentions feed mention counts (Phase 8) |
| 7.5 | Pins, saved, reminders, scheduled | Pins panel, Saved view, "remind me", schedule send | `pin.*`, `saved.*`, scheduler actor | Scheduled message is sent at its time after a server restart |

#### Phase 8: Presence and awareness

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 8.1 | Presence | Dots everywhere, presence picker, auto-idle | Sharded `PresenceShard` actors, multi-device merge | Last device closes → offline within 30 s |
| 8.2 | Typing | "Alex and 2 others are typing…" | Ephemeral, throttled, never persisted | Throttled to ≤ 1 event / 3 s per user per channel |
| 8.3 | Read state and unread | Bold channels, mention badges, rail dots, "mark all read" | `UserActor` coalesces read markers, workspace activity stream | Read on A clears the badge on B in < 1 s |
| 8.4 | Custom status | Emoji and text with expiry | Expiry timer | Status clears at its expiry |

#### Phase 9: Threads and DMs

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 9.1 | DMs | DM list, new DM picker | `dm.open` (dedupes the pair) | Opening twice returns the same channel |
| 9.2 | Group DMs | Multi-picker, rename, add/leave | `group_dm` channels (≤ 10 members) | A leaver loses access immediately |
| 9.3 | Threads | Thread panel, reply count, participants, "also send to channel" | Thread = child channel with its own actor | Thread replies do not bump parent unread unless also sent to the channel |
| 9.4 | Threads inbox | All followed threads with unread | Thread follow state | Following and unfollowing work |
| 9.5 | Forum channels | Post grid, tags, sort | `forum` kind, each post a thread | Tag filter works |

#### Phase 10: Roles, permissions, moderation

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 10.1 | Roles | Role editor, colour, hierarchy drag, permission matrix | `role.*` | Hierarchy rule: you cannot edit a role at or above your own |
| 10.2 | Overwrites | Channel permissions tab | `overwrite.set`, in-memory evaluator | Property test: evaluator matches the spec (Database doc §5.3) |
| 10.3 | Enforcement everywhere | Controls hidden or disabled with a tooltip explaining why | `Authorizer` port in every handler | Permission fuzz: no forbidden command ever succeeds |
| 10.4 | Moderation | Kick, ban, timeout, slow mode, delete others' messages, announcement channels | `member.ban` / `member.timeout`, slow-mode enforcement | Banned user is disconnected and cannot rejoin by invite |
| 10.5 | Audit viewer | Workspace audit log with filters and export | `audit.query` | Hash chain shown as verified in the UI |

#### Phase 11: Files and media

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 11.1 | Upload | Drag-drop or paste, progress, cancel | Presigned multipart upload to a quarantine bucket. Built-in checks run: magic-byte sniffing, a type allowlist, executables blocked, size limits. A `Scanner` port allows a malware scanner to be plugged in later. ClamAV needs about 1 GB+ of RAM, so it is **off at the 2 GB design point** | A disguised executable is rejected; with a scanner plugged in, the EICAR test file is quarantined and never served |
| 11.2 | Previews | Image and video thumbnails, lightbox | Sandboxed thumbnailer worker | Malformed image → worker crash is isolated and the user sees "preview unavailable" |
| 11.3 | Unfurls | Link cards | Isolated unfurl fetcher (SSRF guard) | Link to 169.254.169.254 is refused |
| 11.4 | File browser | Channel files tab | Attachment queries | Permission-filtered |
| 11.5 | Avatars and icons | Upload avatar and workspace icon | Same pipeline, image-only policy | Size and dimension limits enforced |

#### Phase 12: Search

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 12.1 | Quick switcher | ⌘K over channels, people, recent | Client-side index plus server fallback | Under 50 ms to first result |
| 12.2 | Message search | Search overlay with `from:` `in:` `has:` `before:` `after:`, highlighted snippets, typo tolerance | **OpenSearch** indexer consuming JetStream events; analyzers per language; permission filter at query time (Database doc §5.8) | Results never include channels the user cannot view (property test) |
| 12.3 | Jump to context | Click a result → message centred and highlighted | `history.fetch(around)` | Works for messages that are years old |

#### Phase 13: Notifications

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 13.1 | Inbox | Mentions, replies, reactions to me | Notify actor, inbox table | Survives restart; dedupes |
| 13.2 | OS notifications | Native notifications, click → deep link | Push via the `user:` subscription | Respects focus (no notification if the channel is open and focused) |
| 13.3 | Preferences | Per workspace/channel: all / mentions / none, mute, DND schedule | Prefs evaluation at fan-out | Matrix tests over all preference combinations |

#### Phase 14: Compliance features

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 14.1 | My data export | Privacy → "Export my data" with progress, download link | DSR export job → encrypted ZIP in object storage, expiring link | Export contains every table in the Database doc §12 DSR map |
| 14.2 | Account erasure | Delete account (grace period, confirmation) | Crypto-shred, tombstone "Deleted user", search purge, erasure ledger | After erasure, content is unreadable even from a DB snapshot (test with a pre-erasure snapshot) |
| 14.3 | Retention | Workspace/channel retention editor with impact preview | Retention actor, partition drops and targeted deletes | Messages older than the policy are gone; evidence row written |
| 14.4 | Legal hold | Create hold (custodians/channels), release | Hold check blocks retention and erasure for held data | Held data survives the retention run |
| 14.5 | eDiscovery | Admin export by date range, users, channels | Export job with an audit record | Export is verifiable (manifest with hashes) |
| 14.6 | Security dashboard | Failed logins, privilege changes, active sessions, mass-export alerts | Detection rules over the audit stream | Synthetic brute force triggers an alert |
| 14.7 | Consents and policies | ToS/privacy acceptance, consent toggles | Consent records with versions | Consent history exportable |

#### Phase 15: Scale and resilience hardening

| ID | Slice | UI | Server | Test / Done when |
|---|---|---|---|---|
| 15.1 | Small-box proof | Console: live connections, msgs/s, CPU, RSS, memory budget bars | `tools/loadgen` against the **1 vCPU / 2 GB** box | Published report meets every §1.4 target |
| 15.2 | Graceful restart | Console "Restart node"; clients show nothing, or a short "Reconnecting" | `Control.Reconnect{jittered}` before shutdown; fast boot (< 2 s to ready) | Redeploy under load: 0 lost messages, 0 errors visible to users |
| 15.3 | Game days | Console chaos scenarios | Kill the process, restart Postgres, fill the disk, exhaust memory, partition two cluster nodes | Runbooks written; recovery measured |
| 15.4 | SLOs and alerts | Console SLO burn-rate widgets | Built-in SLO evaluator plus an alert webhook (to email/Slack/ntfy) | Burn-rate alert fires in a drill |
| 15.5 | Cluster (same binary) | Console: nodes, channel placement map | `kizuna serve` × N: membership in NATS KV, routing by NATS request/reply, fan-out on NATS subjects, epoch-fenced ownership | `just cluster 3` locally; kill one of 3 nodes → channels re-homed, clients resumed < 5 s |

#### Phase 16: Production identity (unlocks real data)

Passkeys (WebAuthn) and password + TOTP MFA · OIDC/SAML SSO per workspace · SCIM provisioning · session policies (idle/absolute timeouts per workspace) · device trust. The **UI** is the login methods, MFA enrolment and admin SSO configuration. **Done when** `deployment.mode = prod` boots with PIN auth disabled and an external pen test is passed.

#### Phase 17: Voice and video (optional)

Voice channels and huddles over WebRTC with a Rust SFU (`str0m`). Supervision: one `CallActor` per call, so a crashed call never affects text chat. **UI:** voice channel occupancy, call bar, mute/deafen, screen share picker.

#### Phase 18: Integrations

Incoming and outgoing webhooks (signed HMAC), slash commands, bot principals with scoped tokens, public API tokens. **UI:** Integrations settings, bot badge on messages, slash-command palette.

#### Phase 19: AI agents (see §10)

| ID | Slice | UI | Test / Done when |
|---|---|---|---|
| 19.1 | Agent principals | "Connect an agent" and the agent profile with an AGENT badge | Agent cannot log in with PIN; only through a grant |
| 19.2 | Delegated grants | Consent screen: scopes, workspaces, expiry; active grants list; revoke | Revoke stops the agent in < 1 s |
| 19.3 | MCP server | Agents settings show the MCP endpoint and tool list | Every Command in the catalogue is reachable as an MCP tool, generated from proto |
| 19.4 | Approvals | Pending approvals tray (for example "Agent wants to delete 40 messages") | Sensitive scopes block until a human approves |
| 19.5 | Activity and kill switch | Agent activity feed; global kill switch per user and per workspace | Every action shows `agent X on behalf of user Y` in audit |
| 19.6 | Agents in conversation | Agent replies in DMs and threads, streaming tokens | Streaming edits throttled; rate limits honoured |

---

## 10. AI readiness (designed now, built last)

Agents are **principals**, not a side API. Because of Principle #2 (everything is a Command), an agent can do anything a user can do, but only what its grant allows.

```mermaid
flowchart LR
  A[AI agent / LLM host] -- MCP (streamable HTTP) --> MCPG[Agent Gateway<br/>MCP server]
  MCPG -- "Command (principal = agent,<br/>on_behalf_of = user, grant_id)" --> GW[Gateway / Command Router]
  GW --> AUTHZ{Authorizer<br/>user perms ∩ grant scopes}
  AUTHZ -- allowed --> CTX[Owning context]
  AUTHZ -- needs approval --> APPR[Approval queue → user UI]
  CTX --> AUD[Audit: agent X for user Y]
```

- **Effective permission = user's permissions ∩ grant scopes.** An agent can never exceed the human it acts for.
- **Scopes** are coarse and readable: `messages:read`, `messages:write`, `channels:manage`, `files:read`, `search`, `members:read`, `admin:*` (always needs approval).
- **MCP tools are generated from the proto Command catalogue.** Adding a feature automatically makes it available to agents, with JSON Schema derived from proto. Events are exposed as MCP resources and subscriptions (for example "new messages in channel X").
- **Guardrails:** per-agent rate limits, approval gates for destructive or bulk actions, read-only "observe" mode, a kill switch, and full attribution in audit and in the UI (messages carry an "AGENT" badge and "via @agent on behalf of @user").
- **Data protection:** grants are workspace-scoped. Agents get no cross-workspace data. The PHI-sensitivity flag on a workspace can forbid external agents entirely.

**What we must do from Phase 0 to keep this cheap:** keep every action a Command; keep the `principal` and `on_behalf_of` fields in the audit schema and the command context; never build a UI-only path.

---

## 11. Risks and open decisions

| Risk / decision | Notes | Mitigation / default |
|---|---|---|
| GPUI is pre-1.0 and its API changes | GPUI evolves with Zed; breaking changes happen | Pin the git revision; isolate GPUI usage to `ui-kit` and `desktop`; `client-core` has no GPUI dependency |
| No mobile or web client | GPUI is desktop only | The protocol is client-agnostic; plan a separate mobile client later |
| Component library | Build our own `ui-kit` or adopt an existing GPUI kit | **Decided (2026-12-03, ADR 024): our own `client/ui-kit`.** GPUI Kit 0.12 was evaluated and not adopted; the cost is building text input, lists and overlays ourselves, so those get early, dedicated slices in Phase 1 |
| Postgres message storage at very large scale | One cluster has limits (Database doc §8) | `MessageStore` port; app-level sharding by `channel_id` across several Postgres clusters, or Apache Cassandra, when the trigger metrics are hit. (Citus is AGPL and ScyllaDB is no longer open source, so both are excluded by principle 9) |
| Job system maturity | Apalis is 1.x, actively released and the most adopted Rust job library (~500k recent downloads), but younger than Oban | Slice 2.7 starts with a 2-day spike that measures Apalis + apalis-postgres against the acceptance tests (transactional push, crash rescue, cron). Everything sits behind our `JobQueue` port, with **Underway** and **graphile_worker** as fallbacks. Unique jobs, rate limits and the dashboard sit above the port, so a swap keeps every feature |
| Small box (1 vCPU / 2 GB) | Every component competes for one core and 2 GB | Memory budget per component (Architecture §12.1), CPU-heavy work capped by semaphores, load shedding by priority, and the §1.4 targets checked in CI with a container limited to `--cpus=1 --memory=2g` |
| Supporting-services host | OpenSearch (JVM) and OpenObserve need RAM the 2 GB app node doesn't have | They run on the Dokploy server (≥ 4 GB recommended), off the hot path; if either is down, chat keeps working (Architecture §10) |
| OpenObserve licence | AGPL-3.0, the one copyleft service in the stack | Run unmodified as a separate container, so AGPL obligations don't attach to Kizuna. Telemetry is plain OTLP, so swapping to Quickwit (Apache-2.0) is a configuration change |
| Local-first sync engines (ElectricSQL etc.) | Could they replace our sync layer? | Evaluated in Architecture §15.2: **not adopted**. They conflict with server-held encryption keys and the permission model, they are TypeScript-first, and they add a service. We borrow their ideas instead. Revisit if collaborative documents or a web client arrive |
| Open-source licence drift | Upstream projects can relicense (Vault, Redis, Elasticsearch, ScyllaDB all did) | Licence register reviewed quarterly; every infra piece sits behind a port with a named fallback (Architecture §2.2) |
| Actor library | kameo provides OTP strategies, restart limits and bounded mailboxes; it is pre-1.0 | Our thin `kernel` API wraps it, so ractor (MIT) is a drop-in fallback; supervision guarantees are covered by our own tests (Architecture §5.3) |
| E2EE | Requested by some users; conflicts with compliance features | Out of scope; revisit as an optional E2EE-DM ADR |
| Voice/video complexity | Large scope | Optional Phase 17; isolated `CallActor` subtree |

---

## Appendix A: Command catalogue (initial, grows per phase)

`auth.signup` · `auth.login` · `auth.logout` · `session.list` · `session.revoke` · `profile.get` · `profile.update` · `status.set` · `presence.set` · `workspace.create` · `workspace.update` · `workspace.list` · `invite.create` · `invite.accept` · `invite.revoke` · `member.list` · `member.leave` · `member.kick` · `member.ban` · `member.timeout` · `role.create` · `role.update` · `role.delete` · `role.assign` · `overwrite.set` · `category.create` · `channel.create` · `channel.update` · `channel.archive` · `channel.join` · `channel.leave` · `dm.open` · `thread.create` · `thread.follow` · `message.send` · `message.edit` · `message.delete` · `history.fetch` · `reaction.add` · `reaction.remove` · `pin.add` · `pin.remove` · `saved.add` · `reminder.set` · `message.schedule` · `typing.start` · `read.mark` · `upload.begin` · `upload.complete` · `attachment.url` · `search.query` · `notify.prefs.set` · `inbox.fetch` · `dsr.export` · `dsr.erase` · `retention.set` · `hold.create` · `hold.release` · `ediscovery.export` · `audit.query` · `ops.tree` · `ops.kill` · `ops.drain` · `webhook.*` · `agent.grant` · `agent.revoke` · `approval.decide`
