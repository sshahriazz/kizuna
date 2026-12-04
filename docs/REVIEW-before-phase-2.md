# Review before Phase 2: what we plan, and what we're doing wrong

> **Update 2026-12-04, after this review:** the identity provider is **ZITADEL**, not Kanidm (ADR 027 as amended). Kanidm is built for an organisation's own people (no self-registration), and Kizuna needs open sign-up. The Kanidm findings below (§2.1 and the plan items that mention it) are kept as the record of this review; the design docs and ROADMAP are current.

**Date:** 2026-12-04 · **Status:** for the owner's decisions · **Scope:** the design docs (01–03), the roadmap, the Dokploy compose files and the server code as of `f583d4f`. Fake auth itself was not reviewed. It is replaced by Kanidm anyway (§2).

**How this was made.** Three independent reviews read the docs cold: product and roadmap, architecture and infrastructure, and database. Each finding below was checked against the docs or the code before it went in. Where a claim is an estimate, it says so. References: **S** = [01-SOFTWARE-DESIGN.md](01-SOFTWARE-DESIGN.md), **A** = [02-ARCHITECTURE.md](02-ARCHITECTURE.md), **D** = [03-DATABASE-DESIGN.md](03-DATABASE-DESIGN.md), **R** = [ROADMAP.md](../ROADMAP.md), followed by line numbers.

---

## 1. The short version

The design is careful, often more careful than most production systems. Its failure-mode table, memory budget, ack-after-commit, per-channel `seq` and transactional outbox are right. What is wrong falls into three groups:

1. **A few decisions that are expensive to change later are wrong or missing.** These cause rewrites, so fix them in the docs *before* any server code:
   - Where the data keys live, and that only one disk backs everything up.
   - How idempotency is checked.
   - How unread state is computed.
   - The order history is paged in.
   - How users are identified (now Kanidm).
   - How permissions are stored (now SpiceDB).
   - That no slice builds content encryption.
2. **Too much is built before the first real message.** It is mostly reversible machinery (actor kernel extras, clustering, cache tiers, chaos tooling), sitting in front of the thing testers need. Behind ports, adding it later is cheap. Building it first is what's expensive.
3. **Operations a single operator must have are unplanned:** off-site backups, a restore drill, a client update path, rate limits, and a NATS server that is currently on the internet with one all-powerful user.

The rule this review applies to separate "build now" from "build later": **get the data shapes, keys, identifiers and protocol right on day one, because they're what force rewrites; add infrastructure behind ports when its first consumer arrives, because that's cheap.**

---

## 2. Kanidm and SpiceDB: how they fit

You chose **Kanidm** (authentication) and **SpiceDB** (authorization), both on Dokploy. Both are open source: Kanidm is MPL-2.0 and SpiceDB is Apache-2.0. No auth code exists yet (`apps/kizuna/src` has only health, doctor and probes), so adopting them now costs no rewrite. **Recommendation: use both from day one and skip the PIN slices.** That is less code than building PIN auth (Argon2 pool, lockout, credential tables) and migrating later.

### 2.1 Kanidm (verified in its docs)

| Fact | What it means for us |
|---|---|
| Public OAuth2 clients with **PKCE enforced**, and **localhost redirects** for native apps (RFC 8252) | The desktop app signs in the standard way: it opens the system browser, gets the result on `http://localhost:<port>/callback` and ships no client secret. |
| **No self-service registration.** Accounts are created by admins, or by a service account in `idm_people_on_boarding` ("create but not modify, intended for service accounts"). The person then enrols their own passkey or password with a one-time **credential reset link** (valid 1 h by default, 24 h at most), sent by email or shown as a link or QR code. | "Sign up" becomes **join by invite**. `invite.accept` makes kizuna create the Kanidm person, then show or send the enrolment link; the person signs in with OIDC. Slices 3.1 and 4.2 change. Check which group may *issue* reset tokens; `on_boarding` may not be enough. |
| **Renaming the domain breaks every enrolled passkey** | Pick the final IdP hostname (e.g. `idm.bitbound.app`) **before the first enrolment**, and never change it. |
| Kanidm **needs its own TLS certificate even behind Traefik** (Traefik routes to `https://…:8443` with a custom `serversTransport`) | One extra cert and a Traefik routing-file entry in the Dokploy compose. |
| Can delegate login to an **upstream OAuth2/OIDC** provider (e.g. Entra) | Per-workspace corporate SSO later goes through Kanidm. **No SAML in its docs**, so the Phase-16 "OIDC/SAML SSO per workspace" (R:219) needs rethinking: either kizuna stays a relying party for several issuers, or SAML is dropped. |
| Small (Rust, one process; ~50–150 MB, our estimate) | Fits the Dokploy box. Its built-in backups must go off the box (§3, finding 1). |

**Design rules so the IdP stays swappable:**
- **Our own `principal_id` (UUIDv7) is the only key anything references.** That covers every table, the KeyStore path, the audit log and SpiceDB object ids (`user:<uuid>`). Never key on `sub`, email or username. (Kanidm's `preferred_username` is the SPN `name@domain`, so it changes with a rename.)
- Add `identity.external_identities (issuer, subject) → principal_id`, with primary key `(issuer, subject)`; OIDC only promises `sub` is unique per issuer. First login creates the principal and the mapping in **one transaction** with `ON CONFLICT`, so two devices signing in at once can't make two users. Swapping the IdP later means new rows, not foreign-key surgery.
- **kizuna keeps its own sessions** (opaque token, `SHA-256` stored, A:583) issued after the OIDC login. Sockets live for hours, and revocation must take less than 1 s. A bare IdP access token can do neither. A user disabled in Kanidm does not notify us, so kizuna refreshes against Kanidm on an interval (e.g. 10 min), and that interval is the IdP-side revocation delay. Revoking in kizuna stays instant.
- Port: `TokenVerifier` (OIDC token → principal), with a fake implementation for tests and `--dev`. This replaces PIN auth as the "no real IdP" mode.
- Drop: `identity.pin_credentials` (D:193-199), the planned Phase-16 credential tables, Argon2 sizing (A:582) and the `prod refuses PIN` guard (it becomes moot).

### 2.2 SpiceDB (verified in its docs)

| Fact | What it means for us |
|---|---|
| Relationships are written with `WriteRelationships`; **`TOUCH` is idempotent** (recommended for retries); **ZedTokens** with `at_least_as_fresh` give read-after-write; the docs recommend **storing ZedTokens next to the resource** (a `text` column) | The plumbing a safe sync needs exists. |
| The **Watch API** needs `track_commit_timestamp = on` on SpiceDB's Postgres; its history only reaches back as far as the GC window | Watch can drive our cache invalidation. If we're down longer than that window, we re-read everything. |
| Postgres and SpiceDB **cannot share a transaction**. The docs' "two writes and commit" pattern compensates on failure, but a crash between the two writes still leaves them apart. | We must choose one authority per relation (below). |
| **No official Rust client.** Community crates exist (`spicedb-grpc-tonic`, `spicedb-rs-client`, …). | Generate our own from the official `authzed/api` protos with tonic (Apache-2.0), in the `proto` crate we already plan; no third-party client crate. |

**Recommended shape: Postgres is the truth, SpiceDB is a projection we can rebuild** (like OpenSearch):
1. Memberships, roles, overwrites and bans stay in Postgres, which member lists, data exports, audit and joins need. The same transaction writes `access.authz_outbox` rows. One relay applies them to SpiceDB in order with `TOUCH`/`DELETE`, and stores the returned ZedToken on the workspace or channel (`authz_zedtoken text`).
2. **Revocations don't wait for SpiceDB.** Kick, ban, role removal and a deny overwrite apply to kizuna's local decision cache straight from the Postgres commit (a deny wins), then propagate. Grants may lag by milliseconds; revocations may not.
3. **Never call SpiceDB once per message.** Check when a session subscribes to a channel. Cache the decision per (principal, channel). Invalidate it from Watch and from local deny events, and drop the subscription on revoke. If SpiceDB is unreachable, serve cached decisions for a bounded time and **deny anything not cached** (fail closed). Typing, presence and history use the same cache. This replaces the whole-workspace `Arc<PermissionSnapshot>` (A:258, 474, 707). At 100k members (S:134) that snapshot would mean bulk-reading SpiceDB.
4. A nightly reconcile job diffs Postgres against `ReadRelationships` and repairs drift, and a `rebuild_spicedb` job rebuilds from scratch. Because SpiceDB is rebuildable, **its datastore doesn't need its own backup**: after any restore we rebuild it from Postgres.
5. **Port:** `Authorizer::check(subject, permission, resource, consistency)` plus `lookup_resources`, and a `RelationshipSink` fed by the outbox, with an in-memory implementation for unit tests. Contract tests use `spicedb serve-testing`. The schema lives in the repo (`contracts/authz/schema.zed`) and is validated in CI.

**The permission model is the hard part, so design it now (before Phase 10, not during it):**
- Discord-style precedence (`@everyone` → roles → member, deny before allow; D:391-407) can be written with SpiceDB's `+` / `-` / `&`. It takes several relations per overridable permission: roughly 20 bits × ~6 relations on `channel` (estimate).
- "You can't edit a role at or above your own" (position comparison, slice 10.1) is not a relationship. It stays in application code, or becomes a caveat.
- Agent grants, "user's permissions ∩ grant scopes" (A:869, S:539), map directly onto SpiceDB's `&`. **So Cedar (A:142, 584) becomes a second policy engine with no job. Recommend dropping it.**
- Search's "channels I can see" filter (D:729) becomes `LookupResources`, which streams and is costly in big communities, so cache it per user.

**Where SpiceDB runs.** You said Dokploy, and that works with the shape above: SpiceDB plus its own small Postgres on the Dokploy box, treated as rebuildable. The cost is memory, roughly +0.3–0.65 GB and +0.2–0.4 vCPU (estimate; pin `GOMEMLIMIT` and the cache sizes). The box is already at about 2.9 of 4 GB in caps (A:635), and A:638 already says production needs ≥ 6 GB. **So resize the Dokploy box to about 8 GB / 2 vCPU before adding SpiceDB.** Kanidm alone fits today. Don't reuse Dokploy's internal Postgres.

---

## 3. Findings

Ordered by how much rework or data loss they risk. **Severity:** critical = data loss or a rewrite; major = an outage, wrong behaviour or weeks of waste; minor = cost or friction.

### Critical

**1. One disk on the Dokploy box holds everything we can't rebuild.**
- **Planned:** data keys (DEKs) live only in OpenBao (A:577, D:14, 803-810). The OpenBao seal key is in the Dokploy env on the same box. pgBackRest backups, OpenBao snapshots and attachments all go to SeaweedFS there, with replication `000`. The off-site copy is "optional" (D:1253).
- **Wrong:** lose that disk and every key, every backup and every file go together. The app node's Postgres survives, but it is only ciphertext, so **every message becomes permanently unreadable.** Even with the disk intact, keys are snapshotted once a day (D:1254) while data has a 60-second recovery point. A DEK made after the last snapshot is gone after a restore, along with all of that author's messages since. That breaks "0 acknowledged loss" (S:73-74).
- **Do:**
  - Make an off-site copy (rclone to a second provider) mandatory before any real data.
  - Keep the seal key, root token and recovery keys offline.
  - **Store each wrapped DEK in Postgres**, in the same transaction that first needs it. The KEK stays in OpenBao Transit; a wrapped DEK is useless without it. Keys and data then share one backup and one recovery point.
  - **Shorten backup retention to 35 days and drop the 12 monthly full backups** (D:1251). That keeps crypto-shredding honest, because a key can't outlive the backups by a year. It also fixes the backup-size problem (finding 14).
  - Add "Dokploy box lost" to the recovery table, and run one restore drill before testers get real accounts.

**2. Idempotency can create duplicate messages.**
- **Planned:** the batch inserts `messages` unconditionally, then `idempotency … ON CONFLICT DO NOTHING` (D:603-605). Duplicates are caught by an in-memory LRU (A:474), which is empty after a restart. Clients retry after a crash (A:521).
- **Wrong:** commit, then crash, then the client retries. The retry inserts a second message with a new id and seq, and the duplicate key is silently ignored.
- **Do:** insert the idempotency row first (`ON CONFLICT DO NOTHING RETURNING key`) and insert messages only for keys that were new. For the others, return the stored result. Do it in one CTE.

**3. History is paged by `id`, but only `seq` is a guaranteed order.**
- **Planned:** history uses `ORDER BY id` (D:1023), and UUIDv7 is monotonic only within one process (D:82). `seq` is "the authority" (D:86).
- **Wrong:** after a restart with a clock step, or an owner change, a new id can sort below older ones. History then disagrees with resync. Partitioning by `id` (D:527) also prevents a `UNIQUE (channel_id, seq)` constraint.
- **Do:** page history by `(channel_id, seq)`, and make that unique. If you keep partitioning, partition so the constraint is possible.

**4. Content encryption is assumed everywhere and built nowhere.**
- **Planned:** every body is encrypted with a per-(workspace, author) DEK in the send path (A:476, 577-579), and erasure is by crypto-shredding (S:482; R:200).
- **Wrong:** no slice builds the KeyStore, the KeyCache or Transit. 6.1's server column is "seq, fenced batched writes, fan-out" (R:122). Adding encryption later means re-encrypting every stored message, and redoing history, search indexing and erasure.
- **Do:** put envelope encryption into 6.1, so it applies from the first stored message. Load the keys for a history page in one batched query (from Postgres, per finding 1) and unwrap them with one Transit batch call. A cold page with 50 authors must not make 50 round trips to OpenBao (D:1023's < 5 ms target).

**5. Unread counts are wrong, and mention counts race.**
- **Planned:** unread is `channel_heads.last_seq > read_states.last_read_seq` (D:1022). But `seq` numbers **every** channel event: edits, deletes, reactions and pins (D:508, 538). `mention_count` is a plain counter (D:638) that an async consumer increments, while mark-read overwrites it.
- **Wrong:**
  - A reaction on a week-old message marks the channel unread for everyone.
  - An increment can land after mark-read for a message already read, or the reset can wipe a newer mention.
  - With no `read_states` row the default is 0, so a new member sees every public channel as unread.
  - `@everyone` in a large workspace writes one row per member.
- **Do:**
  - Add `channel_heads.last_message_seq` and compare against it.
  - Increment only `WHERE last_read_seq < $msg_seq`.
  - Treat a missing row as "read up to the join".
  - Compute `@everyone` and `@role` mentions on read instead of writing a row per member.

### Major

**6. The first real message is 23 slices away, and a daily-usable app about 58.**
- **Planned:** 6.1 "Send and receive" is slice #39 of 93, after all of Phase 2 (8 infrastructure slices), 3, 4 and 5. Unread (8.3), DMs (9.1), uploads (11.1) and OS notifications (13.2) come after reactions, pins, scheduled messages, forums, the role editor and moderation (R:136-193).
- **Wrong:** the dev server is about to go live, and testers will have nothing to use for weeks. Several Phase-2 slices have no consumer until much later:
  - Valkey L2 plus invalidation (2.8): only matters with a second node.
  - JetStream outbox consumers (2.5): first consumer is search (12.2).
  - Durable jobs (2.7): first job is scheduled messages (7.5) or thumbnails (11.2).
  - The nightly chaos suite (2.6): tests recovery of features that don't exist yet.
  
  And a chat app without notifications and DMs gets opened once and forgotten.
- **Do:** re-sequence into milestones (§4). This keeps every chosen component; only the order changes.

**7. The actor kernel is heavier than the load it's designed for.** This is the slice 2.1 decision.
- **Planned:**
  - kameo plus about ten custom kernel parts: escalation, partitioned supervisors, registry, hibernation, watchdog, `ask` with timeouts, PubSub, a location-transparent router, an ops stream, and a wrapper that keeps ractor swappable (A:265-287).
  - Single-writer ChannelActors with leases, epoch fencing and request/reply routing to cluster (A:664-672).
- **Wrong:**
  - **The load doesn't need it.** Our own capacity table gives peak writes of 90–230/s at 20k–50k daily users (D:1124-1130).
  - **Batching rarely helps.** It is per channel, and with traffic spread over many channels each batch holds about one message. So "300–500 commits/s instead of 1,000" (A:489) mostly doesn't happen.
  - **Postgres can sequence for us.** `UPDATE channel_heads SET last_seq = last_seq + 1 … RETURNING` in the send transaction gives total order per channel across any number of stateless nodes, with no leases, fence, router or hibernation. The row lock caps a single channel at hundreds of messages per second, far above chat rates. Zulip and Mattermost work this way.
  - **Supervision doesn't fix the real failures.** Panics are rare in safe Rust; the real failures are slow dependencies and overload.
  - **The design can turn blips into outages.**
    - Database pools are children of InfraSup under a `rest_for_one` root (A:324-336, 359), so a Postgres restart could restart the gateway and drop all sockets, contradicting A:525.
    - On one shared vCPU, a watchdog that restarts handlers taking more than 250 ms (A:257) restarts them during autovacuum or checkpoints, and each restart adds load.
- **Do:**
  - Make 2.1 small: tokio tasks, `catch_unwind`, `JoinSet`, bounded channels, an in-process broadcast hub, graceful shutdown.
  - Make Postgres the sequencer; a ChannelActor, if kept, is only a cache.
  - Dependencies get circuit breakers, not supervision. The watchdog reports metrics and never restarts anything.
  - Registry, partitioned supervisors, hibernation, router and leases move to clustering (15.5), behind the `MessageStore` port that already exists in the plan.
- *(kameo was a deliberate choice: this needs your decision, §5.)*

**8. NATS is on the internet with one full-permission user, and does little on one node.**
- **Seen in the repo:**
  - `deploy/dokploy/kizuna-infra.compose.yml:116-133`: NATS websocket with `no_tls`, published through Traefik (`wss://nats-dev.bitbound.app`, `config/kizuna.dev.toml:30`).
  - A single `kizuna` user with every permission. The design says NKeys/JWT with least-privilege subjects (A:575).
  - The monitoring port 8222 is open on the Dokploy network.
  - The file says it is "one file for every environment", so production would inherit all of this.
- **Also:** on one node, the outbox → JetStream → in-process consumer path is the process sending to a broker to talk to itself. It costs about 100–130 MB plus a second dead-letter store next to `jobs.dead_letters`.
- **Do now, whatever else is decided:** take NATS off Traefik and the internet, and give each role its own user with subject permissions. Recommend an `EventBus` port with the outbox table as the first implementation (consumers keep a cursor per consumer), switching to JetStream when clustering or the first high-volume consumer arrives. *(NATS is your choice: decision in §5.)*

**9. The server isn't ready unless the Dokploy box is up.**
- **Planned:** A:77 says chat keeps working if the Dokploy box is down.
- **Wrong:**
  - `/readyz` requires OpenBao and NATS (`apps/kizuna/src/probes.rs:156, 254`), and deploys roll back automatically if `/readyz` fails (A:757).
  - The KeyCache expires after 1 h (A:578), so an OpenBao outage longer than that breaks reading history.
  - Dynamic DB credentials and 24 h mTLS certificates from OpenBao (A:574, 587) make it a renewal-time dependency of every connection.
- **Do:**
  - Readiness depends on Postgres only (plus NATS while it's on the hot path).
  - Keep cached keys while OpenBao is unreachable.
  - Use static secrets read at boot (slice 0.4 already does this) until there is more than one node; defer dynamic credentials and internal mTLS.

**10. Eleven contexts each with its own role, pool, outbox and relay, on one database.**
- **Planned:** D:27-29, 942, 1101, 1012.
- **Wrong:**
  - Creating a channel and then sending into it crosses contexts through a JetStream projection, so a NATS outage blocks new channels.
  - Eleven relays polling every 100 ms is about 110 queries/s while idle, against "near-zero idle CPU" (S:70).
  - LISTEN connections and advisory-lock connections eat into `max_connections = 40`.
- **Do:**
  - Keep the boundaries in Rust modules and in schemas. Run one runtime role, one or two pools, one outbox and one relay.
  - Allow cross-module transactions inside the monolith.
  - Revisit the split only if a context really moves to its own database (stage 4, A:682).

**11. Performance targets are unspecified and proved too late.**
- **Planned:** p99 < 100 ms at 500 msgs/s, ≥ 1,000 msgs/s and ≥ 10k connections on 1 vCPU (S:65-69), proved in 15.1.
- **Wrong:**
  - **The targets don't say what drives the cost.** There is no fan-out factor, and cost scales with viewers per message, not messages.
  - **CPU is unbudgeted.** CPU has one paragraph (A:622) against a careful memory budget. That one core also runs Postgres, NATS, Valkey and Traefik's TLS.
  - **Traefik's memory is missing from the budget.** Traefik in the websocket path keeps about 70–100 KB per connection (estimate), around 1 GB at 10k connections.
  - **"Encode once, share the frame" (A:620) can't work.** `session_seq` differs per session (S:266), so the bytes differ.
- **Do:**
  - Write a workload model: channel sizes, online share, messages per user per minute.
  - Move a small `loadgen` with a CI budget gate to 6.1.
  - Let kizuna terminate TLS itself (rustls is already in), or use Traefik TCP passthrough.
  - Use a shared payload plus a per-session header, written with vectored writes.
  - Set the first targets at 5k connections and a 5k-member design point until measured.

**12. Every deploy causes a reconnect storm.**
- **Planned:** a single node means a redeploy drops everyone. Replay buffers live in memory, so every client resyncs every subscribed channel (A:499-504, 760; S:309).
- **Arithmetic:** 10k clients × 20 channels is 200k range queries in a 30 s window.
- **Do:** resync in one round trip. The client sends all its cursors, and the server compares them against `channel_heads` in memory and returns deltas only for channels that changed. Load off-screen channels lazily. Put head seqs in the heartbeat as well, so a lost *last* message is also noticed (A:490 only detects gaps once a later event arrives).

**13. Operational must-haves have no slice.**
- **Backups:** backup and restore drills (S:490, A:132): no slice.
- **Updates:**
  - Signed auto-updates (A:590): no slice.
  - Meanwhile a dev build is published on every push, and the server supports only protocol N and N-1 (S:299).
- **Rate limits:** a protocol rule (S:300) with no slice, needed the moment the URL is public.
- **Instance administration:** no instance-admin controls at all (who may create workspaces, server-wide bans). Kanidm covers registration (§2.1).
- **Do:**
  - Add an ops slice before testers: off-site backups plus one restore drill.
  - Add a minimum-version handshake in `Hello`. A too-old client says "update to X" and links the release. This is a few lines and makes a real updater optional for now.
  - Add token-bucket rate limits to the gateway slice.

**14. Search can silently lose events, and attachments can be deleted while in use.**
- **Search:**
  - **Planned:** `EVT_MESSAGING` is capped at 7 days / 1 GB with discard-old (D:1173, 1179).
  - **Wrong:** at the design volume that's about one day of events, not seven, so an OpenSearch outage of a day leaves silent holes. The only fix is a full reindex on one vCPU.
  - **Do:** keep an indexer watermark, add a "catch up from Postgres since the watermark" job, and alert when lag nears the retention.
  - **Also:** thread ids in the permission `terms` filter (D:729) will hit OpenSearch's 65,536-term limit. Index thread messages under their parent channel.
- **Attachments:**
  - **Planned:** the nightly sweep deletes attachments whose `message_id` is still NULL after 24 h (D:697, 1236). That field is set from an event.
  - **Wrong:** if the consumer lags past 24 h, sent files are destroyed.
  - **Do:** set `message_id` in the send transaction.
- **Backup storage:**
  - **Planned:** pgBackRest with "no-delete" credentials (D:1253).
  - **Wrong:** pgBackRest can't `expire` without delete rights, so the repository grows forever. Twelve monthly fulls of a database growing 115–290 GB a year doesn't fit the box. Finding 1 drops the monthly fulls.
  - **Do:** run `expire` on the backup side, and size the disk explicitly.

**15. Mock first is a good seam, but the mock will drift.**
- **Planned:** design against the mock, freeze the contract, then swap per feature flag (R:13-17). Every screen up to Phase 19 is already mocked.
- **Wrong:**
  - The MockBackend encodes guesses about ordering, permission errors, resync and paging, and the real server will contradict them.
  - Freezing with `buf breaking` from 2.2 (R:81), plus N/N-1 support, puts compatibility costs in place before any external client exists.
  - A per-feature mock/live flag creates mixed states no user will ever see.
- **Do:**
  - Write **one conformance test suite that runs against both MockBackend and LiveBackend**.
  - Swap the whole backend at once, with unimplemented commands returning `UNAVAILABLE`.
  - Keep the protocol at v0, with breaking changes allowed, until the first tester build; then freeze.
  - Treat the Phase 10–19 mock screens as sketches, not specs.

**16. Scope is two products and a compliance suite, for one developer.**
- **Planned:**
  - Slack for teams and Discord for communities (S:37, 52-57).
  - A compliance-officer persona with HIPAA/SOC 2 mapping (S:46, 476-494).
  - Data-residency cells (S:493, A:592).
  - Phase 14 (legal hold, eDiscovery, retention) comes before Phase 16, but "no real personal data may enter until Phase 16" (S:474).
- **Wrong:** legal hold would be built for data the rules forbid. Residency cells contradict the single-node design point.
- **Do:**
  - Make v1 the team persona; the community persona comes later.
  - Move 14.3–14.7 after production identity. With Kanidm from day one, "Phase 16" mostly shrinks to MFA policy and SSO.
  - Drop residency from the control matrix until a second region exists.

### Minor

17. **Cache invalidation is best-effort.**
    - **Planned:** L1 invalidation over core NATS (A:716), and "channel → workspace (until invalidated)" with no TTL (A:708).
    - **Wrong:** a lost message keeps a revoked permission alive indefinitely.
    - **Do:** version the cached decisions and give everything a short TTL. This is mostly superseded by §2.2 (decision cache with Watch, and local deny).
18. **Thread summaries are written across actors.** `thread_reply_count` sits on the root message in the parent channel, but replies are written by the thread (D:512-513), with nothing reconciling the two. **Do:** derive the summary from the thread's own `channel_heads` when reading.
19. **Outbox order is wrong across transactions.** `outbox.id` is a UUIDv7 set at insert time (D:947), but transactions commit in a different order from their ids. So "ordered per partition" (D:1191) holds only where a single writer owns the aggregate. **Do:** use a sequence per aggregate, or relay by commit order.
20. **Partitioning comes too early in places.** **Do:**
    - Unpartition `read_states` (16-way hash; D:641), `reactions` and `message_revisions` (D:555, 564).
    - Keep partitioning `channel_events` and `notifications`.
    - Give `messages` a DEFAULT partition and an alert, or inserts fail when the maintenance job stalls.
21. **Write amplification is not in the capacity model.** The ciphertext is stored three times (`messages`, the `channel_events` payload and the outbox), plus an idempotency row, against an assumed 0.4 KB per message (D:1112). **Do:** remeasure with `loadgen`.
22. **Small inconsistencies.**
    - `shared_buffers` is 224 MB in A:605 but 256 MB in D:1076.
    - NATS is 64 MB in A:606 but 128 MB in the compose file.
    - `members.status='banned'` duplicates `access.bans` (D:265, 335).
    - Overwrites for deleted roles are never cleaned up.
    - A deleted message keeps its old bodies in `message_revisions`.
    - Per-context sqlx migration tables must be decided on day one; sqlx calls changing them later "dangerous".
23. **Not monitored.**
    - Infrastructure metrics are sampled by kizuna itself (A:909), so they vanish exactly when kizuna crash-loops.
    - Nothing watches host OOM kills, disk space or `pg_stat_archiver` failures. WAL archiving to a down SeaweedFS fills the app node's disk.
    - OpenSearch keeps plaintext in segments until a merge, so "crypto-shredding covers search shards" (A:579) is overstated. Force-expunge deletes after an erasure and document the window.
24. **The plan's units and its progress figure are miscalibrated.**
    - **Slice size:** slices are planned at "1–5 days" (R:11), but 16 were done in about 13 hours. The bottleneck is verification, not code.
    - **Progress:** "16 of 93" leaves out Phases 16–18, which have no slices.
    - **Do:** plan by tester-visible milestones, and add a human check (e.g. the VoiceOver pass still open in R:66) to each.

---

## 4. Proposed re-sequencing

All components and features stay. The order changes, and the irreversible decisions are made first.

**Step 0: fix the docs (no code; about a day).** Write ADRs for these, then edit S, A, D and R to match:
1. Identity: Kanidm, `external_identities`, kizuna sessions, the IdP domain (§2.1).
2. Authorization: the SpiceDB schema in the repo, Postgres as authority with an authz outbox, the decision cache, dropping Cedar (§2.2).
3. Keys and backups: wrapped DEKs in Postgres, 35-day retention, mandatory off-site copy (findings 1 and 4).
4. Messages: `seq` as the only order, idempotency-first insert, `last_message_seq` for unread, `message_id` set in the send transaction (findings 2, 3, 5 and 14).
5. Runtime: Postgres as the sequencer, a small 2.1, circuit breakers rather than supervision for dependencies, readiness on Postgres only (findings 7 and 9).
6. Data layout: one role, one pool, one outbox and one relay for the monolith (finding 10).
7. Protocol: v0 until the first tester build, then N/N-1, plus a minimum-version handshake (findings 13 and 15).

**Milestone A: two people chat on two machines (about 12 slices).**
- **Runtime and transport:** 2.1 (small), 2.2 protocol with version handshake, 2.3 gateway, sessions and rate limits.
- **Sign-in:** **Kanidm login** (replaces 3.1–3.2), 3.3 sessions and devices.
- **Membership, with permissions from SpiceDB:** 4.1 workspace, 4.2 invites with Kanidm enrolment, 5.1 channels.
- **Messages:** 6.1 send/receive with encryption and a `loadgen` gate, 6.2 history, 6.3 reliability.
- **Ops:** NATS lock-down, off-site backups plus a restore drill.

The dev server goes to testers here.

**Milestone B: usable every day.** 2.4 resume (with one-round-trip resync), 8.3 unread and badges, 9.1 DMs, 13.1–13.2 notifications, 11.1 uploads, 7.1–7.2 edit/delete and reactions, 6.4 composer in the channel.

**After that:** each remaining infrastructure slice lands just before its first consumer:
- 2.5 JetStream before 12.2 search.
- 2.7 jobs before 7.5 scheduled messages or 11.2 thumbnails.
- 2.8 Valkey and the kernel extras at 15.5 clustering.
- 2.6 chaos once there is something to break.

The compliance slices 14.3–14.7 come after production identity policy.

---

## 5. Decisions only you can make

These touch components you chose, so this review recommends but does not remove anything.

**Decided by the owner on 2026-12-04:**
- **Runtime:** a small 2.1. Postgres sequences each channel. kameo is used only for long-lived tasks, and the kernel extras wait for 15.5.
- **NATS and Valkey:** both kept, private (no Traefik, one user per role) and off the readiness path. The code goes through `EventBus` and cache ports, using the Postgres outbox first, with JetStream from 12.2 and Valkey from clustering.
- **Identity and permissions:** Kanidm and SpiceDB from day one. The Dokploy box is resized to about 8 GB / 2 vCPU for SpiceDB.
- **v1 audience:** teams **and** communities. The 100k-member design point stays, so finding 16's first recommendation is declined. As a result, before community testers arrive:
  - `@everyone` / `@role` mentions are computed on read (finding 5).
  - Search permission filtering is cached per user (§2.2).
  - Basic moderation and anti-spam (reports, rate limits, invite limits) come forward.

- **IdP hostnames:** `idm-dev.bitbound.app` (dev) and `idm.bitbound.app` (prod). These are permanent.
- **Step 0 doc fixes started**, with the decisions recorded as ADRs 027–037 in [Architecture §17](02-ARCHITECTURE.md). This includes dropping Cedar (ADR 029). Crypto-shredding stays per (workspace, author), as planned (ADR 034).

**Still open:**
- The off-site backup target (question 7).
- ~~Resizing the Dokploy box~~: not needed, it already has 12 GB / 2 vCPU (checked 2026-12-04).

1. **Kanidm and SpiceDB from day one?** Recommend yes (§2). **Also needed:**
   - The permanent IdP hostname.
   - Resizing the Dokploy box to about 8 GB / 2 vCPU for SpiceDB.
2. **Actor kernel:** recommend a small 2.1 with Postgres as the sequencer, and kameo's supervision only for long-lived tasks. **Alternative:** keep the full kernel as planned, which costs a few weeks before Milestone A.
3. **NATS:** locking it down is needed either way. Beyond that, recommend an `EventBus` port with the outbox as the first implementation, adding JetStream at search or clustering. **Alternative:** keep JetStream from 2.5 but off the readiness path.
4. **Valkey:** recommend keeping it deployed but unused until clustering (it saves ~150 MB if stopped). **Alternative:** use it from 2.8 as planned.
5. **Who is v1 for: teams or communities?** Recommend teams. That sets the member design point (5k vs 100k), how much moderation is needed, and whether `@everyone` needs suppression.
6. **Crypto-shredding granularity:** per (workspace, author) as planned, or per workspace for v1 with erasure by deletion. Recommend keeping per-author, since with wrapped keys in Postgres it is cheap.
7. **Off-site backup target:** which second provider (any S3-compatible bucket works with rclone and pgBackRest)?

---

## 6. What is sound (keep it)

- **Postgres is the system of record.** Ack only after an fsync'd commit; a transactional outbox and job enqueue.
- **The sync model.** A dense `seq` per channel, idempotency keys, delta resync from `channel_events`, and no off-the-shelf sync engine (ADR 015).
- **Overload handling and honest budgets.** Bounded queues, slow consumers told to resync, load shed in priority order. The memory budget and failure-mode table are honest and testable.
- **Ports around every piece of infrastructure.** Patroni, PgBouncer and Citus wait for measured triggers. This is what makes the re-sequencing cheap.
- **The client foundation.** A11y and keyboard first, a sans-IO `Backend` seam, the rich-text engine on proven crates, and a two-channel release pipeline.
