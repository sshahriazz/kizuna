# Kizuna: Architecture

Revised 2026-12-04 after the [pre-Phase-2 review](REVIEW-before-phase-2.md); decisions in ADRs 027–037.

> **Companion docs:** [01-SOFTWARE-DESIGN.md](01-SOFTWARE-DESIGN.md) (goal, scope, contexts, protocol, phases) · [03-DATABASE-DESIGN.md](03-DATABASE-DESIGN.md) (data model, storage, data engineering)
> **Status:** Draft v0.1, 2026-12-02

---

## 1. System context

### 1.1 One server binary, one client binary, a small set of infrastructure services

| Artefact | What it is |
|---|---|
| **`kizuna`** (server) | One statically linked binary (musl, ~25 MB) containing every bounded context, the WebSocket gateway, a small task runtime (Tokio tasks; kameo only for a few long-lived stateful tasks, ADR 030), event consumers, the in-process cache, built-in metrics and embedded migrations. Durable jobs (our own Postgres queue, slice 2.7, §7) and their workers. **The same binary runs alone or as an N-node cluster** (nodes coordinate through NATS once clustered, §12). |
| **`kizuna-desktop`** (client) | One self-contained GPUI binary per OS (§15.3). |

```
kizuna serve      [--roles gateway,core,worker,agents]    # run a node (all roles by default)
kizuna migrate    [up|status|verify]                      # embedded migrations
kizuna doctor                                             # check every dependency below + versions + limits
kizuna cluster    [status|drain <node>|leave]             # membership (NATS KV), with clustering
kizuna audit      verify                                  # audit hash chains + anchors
kizuna keys       [rotate-kek|erasure-replay]             # KeyStore maintenance
kizuna search     [reindex|status]                        # OpenSearch index management
kizuna loadgen    [scenario]                              # built-in load generator
```

**Infrastructure services** (open-source, unmodified, each one container or binary):

| Service | Role | Licence |
|---|---|---|
| **PostgreSQL 18** | System of record: data, wrapped data keys, outbox, the sequence of each channel; durable jobs later | PostgreSQL |
| **ZITADEL** (+ its Login V2 UI) | **Identity provider (OIDC)**: open sign-up, accounts, passkeys and passwords, MFA, audit events; the desktop signs up and signs in through the system browser (ADR 027) | AGPL-3.0 (login UI MIT) |
| **SpiceDB** (+ its own small Postgres) | **Authorization**: the permission schema and a projection of memberships, roles, grants, channel access, bans, timeouts and mutes, rebuildable from our Postgres (ADR 028) | Apache-2.0 |
| **NATS 2.15 + JetStream** | **Internal only.** On one node nothing on the hot path uses it: domain events go through the Postgres outbox first. JetStream arrives with the first high-volume consumer (search, 12.2). With clustering it also carries realtime fan-out between nodes, KV (membership, config, feature flags) and cache invalidation (ADR 032) | Apache-2.0 |
| **Valkey 9.2** | **Internal only.** Shared cache (L2) once clustered: sessions, cluster-wide rate limits, presence, hot query results. Deployed but unused on one node (ADR 032) | BSD-3-Clause |
| **OpenSearch 3.10** | **Search**: messages, files, people and channels; relevance tuning, highlighting, filters | Apache-2.0 |
| **OpenObserve 1.2** | **Observability in ONE container**: logs, metrics, traces, dashboards, alerts (OTLP in) | AGPL-3.0 |
| **OpenBao 2.7** | The KEK (Transit) and boot secrets (KV v2); raft storage. Data keys are stored wrapped in Postgres (ADR 034) | MPL-2.0 |
| **SeaweedFS 4.56** | Files, backups, WAL archive, erasure ledger (S3 API, bucket-scoped identities); copied off-site (ADR 034) | Apache-2.0 |

### 1.2 Placement at the design point

```mermaid
flowchart LR
  subgraph Clients
    D["kizuna-desktop<br/>macOS · Windows · Linux"]
    BR[System browser]
    AG[AI agents · MCP]
  end

  subgraph App["App node: 1 vCPU / 2 GB (the hot path)"]
    TR[Traefik / TLS]
    APP["kizuna serve<br/>all roles · L1 cache (moka)"]
    PG[("PostgreSQL 18")]
    NATS[("NATS<br/>internal only")]
    VK[("Valkey<br/>internal only")]
  end

  subgraph Dok["Dokploy server: 12 GB / 2 vCPU (supporting services)"]
    IDM["ZITADEL<br/>OIDC"]
    SPI[SpiceDB]
    SPG[("SpiceDB's Postgres")]
    OS[("OpenSearch<br/>search")]
    OO["OpenObserve<br/>logs · metrics · traces"]
    BAO["OpenBao<br/>KEK"]
    S3[(SeaweedFS)]
  end

  OFF[("Off-site copy<br/>second provider")]

  D -- wss --> TR --> APP
  D -. opens .-> BR -- "sign-in (OIDC, PKCE)" --> IDM
  AG -- https MCP --> TR
  APP <--> PG
  APP -. internal .- NATS
  APP -. internal .- VK
  APP -- "verify tokens · onboarding" --> IDM
  APP -- "check · write relationships" --> SPI --> SPG
  APP -- index / query --> OS
  APP -- OTLP --> OO
  APP -- "wrap / unwrap DEKs" --> BAO
  APP --> S3
  D -. presigned upload .-> S3
  PG -. WAL archive .-> S3
  S3 -. "backups · snapshots · files (rclone)" .-> OFF
```

**Why this split:** the request hot path (kizuna and Postgres) sits on the app node. NATS and Valkey run there too, internal only, for when they are used (ADR 032). The Dokploy server holds the supporting services. OpenSearch (a JVM) and OpenObserve are memory-heavy and off the hot path. ZITADEL is used at sign-up, sign-in and for the periodic session re-check. SpiceDB is called when a session subscribes to a channel and on cache misses, never once per message. OpenBao is called only when a data key is created or isn't cached. **Readiness depends on Postgres only (ADR 034)**, so no Dokploy service being down takes chat down; each one degrades as §10 describes. All infrastructure is defined as code in `deploy/dokploy/`: six compose services (`kizuna-vault`, `kizuna-storage`, `kizuna-infra`, `kizuna-db`, `kizuna-authz`, `kizuna-identity`) on one private Docker network per environment (`kizuna-<env>`). **Today there is one machine:** until a separate app node exists, everything, prod included, runs on the Dokploy server; the split above is the target, and the compose files don't change when it happens. The Dokploy server's disk holds the KEK, the backups and the files, so an **off-site copy is mandatory** before real data (ADR 034).

| Environment | Postgres | NATS / Valkey | OpenSearch / OpenObserve | OpenBao / SeaweedFS | ZITADEL / SpiceDB |
|---|---|---|---|---|---|
| **Dev (shared, public)** | Dokploy `kizuna-db` at `db-dev.bitbound.app:443` (TLS through Traefik), shared by every laptop and the dev server; Postgres.app **18.7** only for working offline | local `brew install nats-server valkey` by default (Redis 8 also works: same protocol); the dev NATS on Dokploy at `wss://nats-dev.bitbound.app` | Dokploy instances (`kizuna-dev` index prefix / org), or `--dev` uses embedded Tantivy search and stdout telemetry | Dokploy (`kizuna-dev`), or `--dev` local key file + local folder | Dokploy (`idm-dev.bitbound.app`, a dev SpiceDB), or `--dev` uses the fake `TokenVerifier` |
| **Production** | Postgres 18 on the app node (today: `kizuna-db` on the Dokploy server, internal only) | NATS + Valkey containers on the app node, internal only | Dokploy server | Dokploy server | Dokploy server (`idm.bitbound.app`) |

### 1.3 Cluster topology (same binary, more nodes)

```mermaid
flowchart LR
  LB[Traefik / L4 LB] --> N1 & N2 & N3
  N1["kizuna · node 1"] & N2["kizuna · node 2"] & N3["kizuna · node 3"] <--> NC[("NATS cluster (3)<br/>JetStream R3 · KV")]
  N1 & N2 & N3 <--> VC[("Valkey<br/>primary + replica")]
  N1 & N2 & N3 --> PG[("PostgreSQL 18<br/>primary + sync standby")]
  N1 & N2 & N3 --> OS[(OpenSearch)]
  N1 & N2 & N3 --> SPI[(SpiceDB)]
```

Scaling out means starting more copies of the same `kizuna` binary. Any node can write to any channel, because Postgres sequences each channel (ADR 031). Nodes discover each other through NATS KV, fan out through core NATS subjects and share the Valkey L2 cache (§12). All of this is clustering (slice 15.5); none of it is built for one node.

## 2. Architecture style and technology

### 2.1 Style

| Concern | Choice | Why |
|---|---|---|
| Overall | **Modular monolith**, deployable as separate roles | Bounded contexts give the decoupling of microservices without network calls on the hot path; we can split later |
| Inside a context | **Hexagonal** (ports and adapters) | Storage, events, crypto, identity and authorization sit behind traits; contexts are testable in memory |
| Concurrency | **Tokio tasks with panic isolation and bounded channels**; kameo only for long-lived stateful tasks; circuit breakers around dependencies (ADR 030) | Failure containment without restart machinery the load doesn't need; a slow dependency never restarts the gateway |
| Integration | **Commands in, Events out**; transactional outbox (same transaction) behind an `EventBus` port: Postgres outbox first, NATS JetStream from the first high-volume consumer or clustering (ADR 032) | Decoupled, replayable, auditable; no broker on the path until one pays for itself |
| Durable background work | **Postgres-backed durable jobs** (our own small queue, `modules/jobs`, slice 2.7) enqueued in the caller's transaction (§7) | The Oban model: work is never lost and never runs for a rolled-back change |
| Realtime fan-out | **In-process broadcast hub** on one node; **core NATS subjects** across nodes once clustered; gap repair either way | Lowest latency; correctness comes from `channel_seq` + resync, not from the bus |
| Consistency | Strong per channel: **Postgres sequences each channel** (row lock on `channel_heads`, ADR 031). Transactions may span modules inside the monolith (ADR 033). Eventual for projections (search, SpiceDB) | Chat needs ordering per conversation, not global ordering |
| Identity and access | **ZITADEL** (OIDC) for sign-up and sign-in, then kizuna's own sessions; **SpiceDB** for authorization, with Postgres as the authority and a decision cache (ADRs 027, 028) | Standard protocols and no credential code of our own; permission checks stay off the message path |

### 2.2 Open-source stack register (no paid tiers, no strings attached)

**Policy.**
- **Linked Rust crates** must be OSI open source from the allowlist: permissive (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, Unicode-3.0, CC0, BSL-1.0 Boost) plus MPL-2.0 and AGPL-1.0/3.0 (approved 2026-12-03; Kizuna is open source, so offering its source to network users costs nothing). `deny.toml` enforces this and blocks GPL, LGPL (linked), SSPL, BUSL and any non-OSI licence.
- **Infrastructure** must be OSI open source. AGPL and MPL services are fine (approved 2026-12-03): Kizuna is open source itself, so their source-sharing terms cost us nothing. GPL-family services marked ⚠ still run only as separate processes.
- **Nothing we rely on requires a paid edition.**

**Enforcement (slice 0.5).** CI runs `cargo deny` with the allowlist, a self-test that builds fixture crates under GPL, LGPL, BUSL and SSPL and requires each to be rejected (and MIT, Boost, MPL and AGPL accepted), `cargo xtask licences --check` (the notices generated by `cargo-about` and embedded in each binary must be current), and `cargo xtask check-infra-licences` (every image under `deploy/` must be listed with an allowed licence in `deploy/licence-register.toml`).

Licences were checked on crates.io and GitHub on 2026-12-02. The register is re-checked quarterly and on every dependency change; projects do relicense (Vault, Redis, Elasticsearch, ScyllaDB all have).

| Concern | Choice | Licence | Fallback | Rejected (and why) |
|---|---|---|---|---|
| Language / async runtime | Rust, Tokio | MIT / Apache-2.0 | n/a | n/a |
| Actor runtime | **kameo** 0.22, only for long-lived stateful tasks (restart limits, bounded mailboxes); everything else is plain Tokio tasks with `catch_unwind` and `JoinSet` in our small `kernel` (ADR 030) | MIT/Apache-2.0 | ractor 0.16 (MIT) | actix (own runtime, weaker supervision) |
| **Durable jobs (Oban equivalent)** | **our own** small Postgres queue, `modules/jobs` (slice 2.7; owner decision 2026-12-07): transactional enqueue, `SKIP LOCKED` claims, leases and rescue, retries, cron, unique jobs | n/a (our code, on sqlx and the kernel) | Underway (MIT/Apache-2.0); graphile_worker (MIT) | Apalis + apalis-postgres (planned, never added: its own pool can't enqueue in the caller's transaction); paid job dashboards / "pro" tiers: we build our own |
| HTTP | axum 0.8 on hyper 1.x | MIT | actix-web 4 | n/a |
| WebSocket (hot path) | **fastwebsockets** 0.10 (`upgrade` + `with_axum`), zero-copy frames | Apache-2.0 | tokio-websockets 0.13 (MIT) | tokio-tungstenite (slower, more copying) |
| Wire format | Protobuf via prost; `buf` CLI for lint/breaking | Apache-2.0 | n/a | n/a |
| DB driver | sqlx 0.9 | MIT/Apache-2.0 | tokio-postgres | n/a |
| Database | **PostgreSQL 18** (`uuidv7()`, async I/O, virtual generated columns, temporal keys, `RETURNING old/new`) | PostgreSQL | n/a | n/a |
| Postgres backup | pgBackRest (WAL archive + PITR into SeaweedFS; 35 days, no monthly full backups, ADR 034); no daemon | MIT | `pg_dump` via Dokploy scheduled backups | n/a |
| Off-site backup copy | **rclone** to a second S3-compatible provider (provider to be chosen); mandatory before real data (ADR 034) | MIT | a second pgBackRest repository | n/a |
| Postgres HA / pooling (growth only) | Patroni · PgBouncer, **not deployed at the design point** | MIT · ISC | n/a | n/a |
| **Cache** | **L1:** moka 0.12 (in-process) · **L2:** **Valkey 9.2** via `redis` crate 1.8, from clustering (ADR 032) | MIT/Apache-2.0 · BSD-3-Clause | quick_cache (MIT) · Redis-protocol compatible stores | Redis ≥ 7.4 server (RSAL/SSPL; AGPL from 8.0): fine for local dev only |
| Local-first sync engine | **none**: our own protocol (§15.2) | n/a | n/a | see §15.2 |
| Partition management | pg_partman (or our own job) | PostgreSQL | built-in job | n/a |
| Message sharding (future) | **Citus 14** (Postgres 18 extension): `messaging` tables distributed by `channel_id`, online shard rebalancing, plain SQL | AGPL-3.0 | App-level shard map over several Postgres clusters behind the `MessageStore` port; Apache Cassandra (Apache-2.0) | **ScyllaDB** (no longer open source) |
| **Event broker / messaging backbone** | **NATS 2.15 + JetStream** (streams, KV, request/reply, core pub/sub), `async-nats` 0.53; internal only, behind the `EventBus` port, used from search (12.2) or clustering (ADR 032) | Apache-2.0 | Apache Kafka (Apache-2.0) | Redpanda (BSL) |
| Object storage | **SeaweedFS** (S3 API), `object_store` crate | Apache-2.0 | RustFS (Apache-2.0, maturing), Ceph RGW | **MinIO** (AGPL-3.0, repository archived) |
| **Search** | **OpenSearch 3.10** (`opensearch` crate 2.4) | Apache-2.0 | Tantivy 0.27 embedded (MIT): used by `--dev` and as an emergency fallback | Elasticsearch (not OSI); Meilisearch (enterprise features under BUSL); Typesense (GPL-3.0) |
| Secrets / KEK | **OpenBao** (Transit for the KEK, KV v2 for boot secrets; PKI for internal mTLS once there is more than one node) | MPL-2.0 (separate service) | Cloud KMS when hosted in a cloud | **HashiCorp Vault** (BSL 1.1) |
| **Identity provider** | **ZITADEL** v4 (OIDC; public clients with PKCE and loopback redirects; open sign-up; passkeys; Session API for a later in-app sign-in) behind the `TokenVerifier` port (ADR 027) | AGPL-3.0 (unmodified separate service; login UI MIT, API protos Apache-2.0) | any OIDC provider behind `TokenVerifier` | n/a |
| **Authorization** | **SpiceDB** (Zanzibar-style relationships; schema in `contracts/authz/schema.zed`) with its own small Postgres, behind the `Authorizer` and `RelationshipSink` ports; Rust client generated from the `authzed/api` protos with tonic (ADR 028) | Apache-2.0 (separate service) · tonic: MIT | none needed: Postgres keeps the truth, so SpiceDB can be replaced by a rebuild | cedar-policy (a second policy engine with no job, ADR 029) |
| TLS / crypto | rustls + aws-lc-rs (FIPS mode available), RustCrypto `aes-gcm` | Apache-2.0/MIT/ISC | ring | OpenSSL linking (avoid) |
| Rate limiting | governor (token buckets in the gateway, §8) | MIT | n/a | n/a |
| Telemetry (in process) | `tracing` + `tracing-subscriber`, OpenTelemetry 0.33 (`opentelemetry_sdk`, `opentelemetry-otlp` over HTTP, `opentelemetry-appender-tracing`), `tracing-opentelemetry` 0.34, `sysinfo` | MIT / Apache-2.0 | n/a | Prometheus exporters (`metrics-exporter-prometheus`, `opentelemetry-prometheus`): not used (ADR 025) |
| **Observability backend** | **OpenObserve 1.2**: ONE container for logs, metrics, traces, dashboards and alerts; OTLP in; can store on SeaweedFS (S3) | AGPL-3.0 | Quickwit (Apache-2.0, logs + traces) + built-in metrics | Grafana/Loki/Tempo/Mimir stack (many containers); SigNoz, Coroot, HyperDX (each needs ClickHouse + more) |
| Malware scanning | **Off at the design point** (ClamAV needs about 1 GB+ RAM). `Scanner` port; ClamAV ⚠ can be plugged in on a bigger box | GPL-2.0 (separate daemon) | any ICAP scanner | n/a |
| Image processing | `image` crate (sandboxed child process, concurrency 1) | MIT/Apache-2.0 | n/a | n/a |
| Video thumbnails | **Off at the design point**. FFmpeg ⚠ (LGPL build, separate process) later | LGPL-2.1 | skip video thumbnails | GPL FFmpeg builds |
| Desktop UI | **GPUI**, the published `gpui-pre` crate (0.3.16, pinned exactly; each weekly release taken in its own commit through the gate, ADR 039) | Apache-2.0 | n/a | n/a |
| UI components | **our own `client/ui-kit`** for the design language (ADR 024, kept by ADR 039). No gpui-component dependency (ADR 024, amended 2026-12-09): a few parts of gpui-base are copied into the kit under Apache-2.0 | n/a · Apache-2.0 | n/a | GPUI Kit / gpui-component 0.12 as *the* kit (ADR 024): its theme can't carry our depth and motion systems; 0.13 for complex widgets (R2: +5.7 MiB, +338 s clean build, 110 crates) |
| **Rich-text editor** (composer and every text field) | **Loro** 1.19 (document, marks, cursors, undo, mergeable drafts) · **html5ever** 0.40 + markup5ever_rcdom (paste HTML) · **pulldown-cmark** 0.13 (paste markdown) · **unicode-segmentation** (graphemes, words) · **arboard** 3.7 (HTML clipboard) · our own GPUI view (ADR 026) | MIT · MIT/Apache-2.0 · MIT · MIT/Apache-2.0 · MIT/Apache-2.0 (Loro pulls in `imbl`, MPL-2.0) | yrs (Yjs, MIT) for the document | Own document model and CRDT (a solved problem, not ours to own) |
| Client local DB | **Built** (O3): rusqlite 0.43 + SQLCipher 4.20 (community), compiled in: CommonCrypto on macOS, OpenSSL 3 built from source on Windows and Linux | MIT + BSD-3-Clause (OpenSSL 3: Apache-2.0; the `sqlcipher-src` crate also lists `blessing` and `WTFPL` for SQLite and the libtomcrypt we don't compile: a cargo-deny exception for that crate, owner-approved 2026-12-11) | n/a | n/a |
| Client keychain | keyring | MIT/Apache-2.0 | n/a | n/a |
| Voice SFU (optional) | str0m | MIT/Apache-2.0 | n/a | n/a |
| MCP (agents) | rmcp (official Rust MCP SDK) | Apache-2.0 | n/a | n/a |
| Analytics (later) | Postgres views + DuckDB (MIT) offline; ClickHouse (Apache-2.0) only if ever needed | MIT | n/a | n/a |
| Load testing / chaos | our `loadgen` + goose · Toxiproxy (dev machines and the nightly Chaos CI job; never on a deployed node) | Apache-2.0 · MIT | n/a | n/a |
| Deployment | **One binary** (also shipped as a ~25 MB distroless OCI image), deployed on our existing **Dokploy** server. No Kubernetes, no compose stack | n/a | plain systemd | Nomad (BSL) |
| Supply chain | cargo-deny · cargo-audit · cargo-vet · cargo-cyclonedx · cargo-about · cosign · Trivy · squawk | MIT/Apache-2.0 | n/a | n/a |

### 2.3 Rust crates we deliberately avoid

`openssl` (licence and FIPS packaging pain; use aws-lc-rs) · `std::sync::Mutex` across `.await` · any crate whose licence is missing or not on the `deny.toml` allowlist (GPL, LGPL linked, SSPL, BUSL, non-OSI) · any crate with `unsafe` that is not audited (`cargo-vet`).

---

## 3. Repository and module structure

### 3.1 Goals

1. **Decoupled modules with one clear responsibility.** A module (bounded context) owns its data, logic and storage end to end.
2. **No code shared between modules.** Modules interact only through **published contracts** (commands and events). Two modules needing similar code each keep their own copy, because decoupling beats DRY across a boundary.
3. **Independent, concurrent development.** Several developers and agents can each build a different module at the same time, on separate branches or worktrees, without editing the same files or waiting on each other.

### 3.2 Layers and dependency rules (enforced by `cargo xtask check-boundaries` in CI)

| Layer | Directory | Contains | May depend on | Must never depend on |
|---|---|---|---|---|
| **Platform** | `platform/*` | Generic plumbing with **zero business logic**: build info, task runtime (`kernel`), telemetry, config, test kit | other platform crates, external crates | contracts, modules, client, apps |
| **Contracts** | `contracts/*` | One crate per context: its *published* commands, replies and events (protobuf-generated) + `contracts/envelope` (wire frame) | `contracts/envelope`, external crates | platform, modules, client, apps |
| **Server modules** | `modules/*` | One crate per bounded context (identity, directory, messaging…): types, handlers, storage, migrations, and the **ports it needs** (traits it defines itself) | platform, **its own contract**, contracts of modules whose events/commands it consumes | **any other module**, client, apps |
| **Client foundation** | `client/*` | `client-core` (portable: the `Backend` trait and its types, `MockBackend`, rules, the pure sign-in and invite helpers, the `Vault` trait), `client-host-native` (the I/O, split out by C1: the live connection, HTTP, the sign-in loopback, the keychain, state files, the SQLCipher local database (O3)), `store` (the stores: Workspaces, Channels, Messages, People, Presences, Layout, Invitations, Dms, Threads, Forums, Pins, Saved, Scheduled, Drafts, HeldMessages, TypingNow, ReadStates, Notifications, Uploads, Downloads, ChannelFiles, Access, AuditLog, DataRequests, Sessions, Settings; plain Rust, no GPUI), `engine` (portable: holds the backend, the stores and the account; intents in, `poll(now)`, changed topics, effects and notices out; the sign-in secrets: PKCE, state and nonce), `session` (the GPUI binding: drives the engine from timers and `news()`, runs its effects, notifies one small entity per changed topic and feeds view models to views by topic, turns topics and notices into `SessionEvent`s; render counts for tests), `rich-text` (editor model: Loro document, editing, HTML/markdown in and out), `ui-kit` (design system). **Built** (O3; §15.1): the local store, a port in `engine` (`local_store`) and SQLCipher in `client-host-native` (`local_db`) | platform, contracts | features, apps |
| **Client features** | `features/*` | One crate per UI feature area (onboarding, messaging pane, settings…): views + stores for that feature only | client foundation, platform, contracts | **any other feature**, modules, apps |
| **Apps** | `apps/*` | Composition roots: `kizuna` (server) and `kizuna-desktop` (client). Wire modules/features together and **implement ports by adapting one module's contract to another's port** | everything | n/a |
| **Tooling** | `xtask`, `tools/*` | boundary check, codegen, load generator, chaos runner | anything (never shipped) | n/a |

**Ports are owned by the consumer.** If Messaging must check permissions, *Messaging* defines `trait PermissionCheck` in its own crate. The `kizuna` app implements it by calling Access through its contract. Neither module knows the other exists, and there is no shared `domain` crate.

**Portable crates are marked.** A client crate that must build for every host (ADR 038, §17: `client-core`, `protocol`, `store`, `engine`, `view` and `rich-text` today) carries `[package.metadata.kizuna] portable = true`. `check-boundaries` then refuses it GPUI, sockets (tungstenite, ureq, reqwest, rustls), the keychain and SQLite anywhere in its normal (shipped) dependency graph, workspace crates included, and any Tokio feature but `sync` (so no runtime, timers or sockets), however the graph turns it on. It also parses the code that ships (the crate's module tree and that of every workspace crate it depends on, test code cut) and refuses clock reads (`Instant::now`, `SystemTime::now`, `.elapsed()`) and `std::thread`, imports and aliases followed. It refuses `Instant` too, even as a type (C6): portable time is `kizuna_client_core::time::Moment`, whole milliseconds on the host's monotonic clock, and the hosts convert at the edge (`kizuna_client_host_native::clock::HostClock`).

### 3.3 Tree

```
kizuna/
├─ Cargo.toml                 # workspace; members are GLOBS (apps/*, platform/*, contracts/*, modules/*, client/*; features/* returns with v2)
├─ rust-toolchain.toml        # pinned toolchain
├─ deny.toml                  # licence allowlist, advisories, bans, sources
├─ clippy.toml · rustfmt.toml
├─ justfile                   # check, server, deny, boundaries…
├─ .github/workflows/ci.yml   # fmt · boundaries · clippy · test · deny (affected crates)
├─ platform/
│  ├─ build-info/             # version + git commit for binaries
│  ├─ kernel/                 # (Phase 2) small task runtime: catch_unwind, JoinSet, bounded channels, broadcast hub, circuit breakers, graceful shutdown; kameo for long-lived tasks
│  ├─ telemetry/              # (Phase 0.3) tracing, metrics, OTLP, redaction
│  └─ testkit/                # (Phase 2) fakes, deterministic clocks, contract-test harness
├─ contracts/
│  ├─ envelope/               # (Phase 2) Frame, Command/Event envelopes (namespaced payloads)
│  ├─ authz/                  # SpiceDB schema (schema.zed), validated in CI against spicedb serve-testing
│  └─ identity/ …             # one per context, added with the context
├─ modules/
│  └─ identity/ …             # one per context; each has MODULE.md, migrations/, tests/
├─ client/
│  ├─ core/                   # (Phase 1) portable (ADR 038): Backend trait and types (a message's body with its render form, C31), MockBackend, rules, sign-in link and codec, Vault trait
│  ├─ engine/                 # (C13, C14) portable (ADR 038): intents in, poll(now), effects and changed topics out; the app's logic since C14
│  ├─ host-native/            # (C1) the I/O: LiveBackend, gateway, health, sign-in HTTP and loopback, keychain, prefs, local DB (O3)
│  ├─ protocol/               # (C12) portable (ADR 038): commands and replies to and from the wire, one file (or folder) per context (src/wire/*)
│  ├─ store/                  # (C2) the stores (workspaces, channels, messages, people, presences, layout, invitations, DMs, threads, forums, pins, saved, scheduled, drafts, held messages, typing, read states, notifications, sessions, settings), plain Rust, no GPUI
│  ├─ view/                   # (C30) portable view models: plain Send data for a visible window, rebuilt when a topic's revision moves; the render form of bodies (C31)
│  ├─ session/                # (1.11) the backend and the stores driven as one GPUI entity
│  └─ rich-text/              # editor model, no GPUI (1.4): Loro document, selection, input rules, undo, IME composition, HTML + markdown import/export, clipboard decisions
│                             # planned (ADR 038, §15.1): protocol's connection (C9); v2's ui-kit/ and ui-gallery/ (ADR 039)
├─ features/                  # v2 (ADR 039): one crate per UI feature area; none yet
├─ apps/
│  ├─ kizuna/                 # server binary (composition root)
│  ├─ loadgen/                # load generator (slice 6.1)
│  └─ kizuna-desktop/         # v2 desktop binary (composition root; ADR 039); none yet
├─ xtask/                     # cargo xtask check-boundaries | new-module <name> | …
├─ tools/                     # loadgen, chaos (slice 2.6)
├─ deploy/                    # Dokploy compose services + scripts
└─ docs/
```

### 3.4 What makes concurrent development work

| Mechanism | Why it matters |
|---|---|
| **Contract-first changes** | A module's contract crate is the only thing other teams depend on. Contract changes are small, separate PRs, checked by `buf breaking` (protobuf) so they never break consumers silently |
| **No central hotspot files** | Workspace members are globs (adding a module never edits the root `Cargo.toml`). The protocol envelope carries **namespaced payloads** (`identity.*`, `messaging.*`) instead of one giant `oneof`, so adding a command never edits a shared proto. The app wires each module through a single `register()` call |
| **Self-contained modules** | Each module owns its Postgres schema and migrations, ships in-memory fakes for its ports, and passes `cargo test -p kizuna-<module>` alone, with no other module running |
| **`MODULE.md` per module** | Responsibility, owned data, contract in/out, ports, events consumed/emitted, owner. It is the brief for whoever (human or agent) works on that module |
| **Consumer-driven contract tests** | Producers publish golden event samples; consumers test against them. A producer change that breaks a consumer fails the producer's CI |
| **Isolated workspaces** | One branch (and git worktree) per slice per worker. Unfinished work merges behind feature flags (trunk-based) |
| **Affected-only CI** | CI computes changed crates (and their reverse dependencies) from `cargo metadata` and tests only those, so parallel PRs stay fast |
| **Scaffolding** | `cargo xtask new-module <name>` creates the module crate, its contract crate, `MODULE.md`, migrations dir and test skeleton with the correct dependencies |

### 3.5 Other boundary guarantees

- Each module has its own Postgres schema. The server runs as one runtime DB role with one pool and one outbox (ADR 033), so module boundaries are kept by `check-boundaries` and tests, not by grants. Per-context roles remain for human and tool readers (Database doc §2).
- `#![forbid(unsafe_code)]` workspace-wide (`[workspace.lints]`).
- Crate names are prefixed `kizuna-` (`kizuna-module-identity`, `kizuna-contract-identity`, `kizuna-feature-onboarding`), so the layer is visible in every `Cargo.toml`.

## 4. Runtime model

| Aspect | Decision |
|---|---|
| Async runtime | One multi-threaded Tokio runtime. **2 worker threads on 1 vCPU** (one can make progress while the other is briefly busy); workers = cores on bigger boxes |
| Blocking pool | `max_blocking_threads = 4` on the design point (default 512 would let a burst exhaust memory) |
| Tasks | Plain Tokio tasks, grouped per subsystem in a `JoinSet` and talking over **bounded channels**. A task costs a few hundred bytes plus its state. **kameo** is used only for long-lived stateful tasks that benefit from restart limits (ADR 030) |
| Panics | `panic = "unwind"` in **all** profiles (required: `catch_unwind` around every handler, and kameo's panic capture, depend on it). `abort` is forbidden by a CI check |
| CPU-heavy work | Encryption of large blobs, image decoding and search queries run on the blocking pool, each behind its **own semaphore** (image decoding: 1 in a child process, search queries: 2), never on the async worker threads. On one core this is what keeps chat responsive while someone uploads a photo |
| Allocator | mimalloc (MIT), with `MIMALLOC_PURGE_DELAY` tuned so freed memory returns to the OS. RSS is exported as a metric and compared with the budget (§12.1) |
| Binaries and release profiles | Set from day one in the workspace `Cargo.toml`, with sizes measured (2026-12-03, slice 0.1): **`release`** (server: `opt-level 3`, fat LTO, 1 codegen unit, symbols stripped, no debug info) gives `kizuna` 0.54 MB; **`release-small`** (desktop: same with `opt-level "s"`) gives `kizuna-desktop` 4.90 MB versus 5.70 MB at opt 3 (`"z"`: 3.84 MB, kept as an option pending frame-time benchmarks in slice 1.7); **`release-debug`** (same code plus packed line tables, for profiling and crash symbolication). `panic = "abort"` is never used, because handlers must survive panics. Measured again 2026-12-04 (whole app, `just bench-app`): `kizuna-desktop` 15.6 MB at `"s"` without `dev-tools` (fonts and `licenses.json` stored deflated, the Gallery and inspector left out), and a typing frame 0.70 ms at `"s"` versus 0.61 ms at opt 3. Both are far inside the 8.3 ms of a 120 Hz frame, so `"s"` stays for every crate; with fat LTO a per-crate opt-level would buy at most that 0.09 ms. `just size` enforces budgets (server ≤ 25 MB, desktop ≤ 40 MB) in CI. Server container builds are static musl, so the image is the binary plus CA certificates |
| Blocking-call hygiene | No lock is held across `.await`: `clippy::await_holding_lock` (on by default, `-D warnings` in CI) refuses it. A `std::sync::Mutex` is fine for a short critical section with no `.await` inside (the kernel's state uses them). *To add:* `clippy::disallowed_methods` banning `std::thread::sleep` and blocking file IO in the server's async crates (not configured yet) |
| Scheduling fairness | Tokio is cooperative, not preemptive like the BEAM. The kernel times every handler: > 10 ms emits a warning metric, > 250 ms records a slow-handler event with its trace. **The watchdog never restarts anything** (ADR 030): on one shared vCPU, slowness comes from load, autovacuum or checkpoints, and restarts would add load. Request timeouts bound how long a caller waits. Tokio's coop budget is left on |
| Shared state | Immutable `Arc` snapshots (configuration, feature flags) swapped atomically (`arc-swap`), and bounded caches (moka) such as the permission decision cache (§12.6). No lock is held across `.await` |
| Memory isolation | No per-process heap as on the BEAM, so every channel and buffer is bounded (§8) and every cache has a weight limit (e.g. a channel's recent-message cache ≤ 200 messages) |

---

## 5. Kernel: a small runtime (ADR 030)

The `kernel` crate (`platform/kernel`, slice 2.1) is deliberately small. It gives the guarantees chat needs at the design point (a panic stays local, queues are bounded, a slow dependency fails fast, shutdown is orderly) and nothing that only matters with several nodes. **kameo** (0.22, MIT/Apache-2.0) supervises the few long-lived stateful tasks; the kernel hides it behind its own API (`Kernel::supervise`, the `LongLived` trait: one `step` per turn), so ractor (MIT) stays a fallback. kameo restarts at once and has no backoff, so the kernel adds it: a restarted task waits before it is rebuilt, 5 ms doubling to 1 s with ±25 % jitter, sized by its failures in the restart window (ADR 030, as amended).

### 5.1 What the kernel provides

| Need | Mechanism |
|---|---|
| A panic stays local | `catch_unwind` around every request handler: the request fails with `INTERNAL`, and the session and the process carry on. Session tasks run in a `JoinSet`; a panicking session closes one connection |
| Long-lived tasks come back | kameo supervision for long-lived stateful tasks (presence, the outbox relay, the authz relay, event consumers): restart with backoff (5 ms → 1 s, jitter) and a restart limit (default 5 in 5 s). Past the limit the task stays down, the subsystem reports unhealthy in metrics, and an alert fires. It never escalates to the gateway |
| Bounded queues | Every channel between tasks is bounded and sized per use; senders use `try_send` and map a full queue to `Overloaded` (§8) |
| Local fan-out | An in-process broadcast hub keyed by topic (`channel:{id}`, `user:{id}`, `ws:{id}:activity`). Each subscriber has its own bounded queue, so one slow session never slows the rest |
| Slow dependencies fail fast | A **circuit breaker** with timeouts per dependency (Postgres, OpenBao, SpiceDB, ZITADEL, NATS, Valkey, OpenSearch). Open breaker → callers get `UNAVAILABLE` at once. Dependencies are **not supervised children**: a Postgres restart opens a breaker; it never restarts the gateway or drops sockets |
| Timeouts | Every request/response call between tasks carries a mandatory timeout; no infinite waits |
| Slow handlers are visible | The watchdog (§4) records metrics; it never restarts anything |
| Orderly shutdown | One stop signal (`Shutdown`); each subsystem registers how it stops as it starts, so they stop in reverse start order, each within its grace period (§14) |
| Visibility | Task lifecycle events, panics, breaker state changes and queue depths go to metrics (`kizuna.task.*`, `kizuna.breaker.*`, `kizuna.handler.*`, `kizuna.queue.*`, `kizuna.hub.*`) and logs, shown on the OpenObserve **Runtime** dashboard; `kizuna ops tree` reads the live state from the loopback admin listener (§13) |

### 5.2 Failure handling

"Let it crash" still applies to tasks, because no task holds state that can't be rebuilt. Durable truth lives in Postgres (tables, outbox, later the job queue). A task's state is a cache, refilled from Postgres in milliseconds.

It does not apply to dependencies. A dependency failing is the common case (a Postgres restart, an OpenBao blip, SpiceDB unreachable), and restarting our own code doesn't fix it. So dependencies sit behind circuit breakers, and each failure has a defined degraded behaviour (§10). Panics are rare in safe Rust; slow dependencies and overload are what the runtime is built for.

### 5.3 Kernel guarantees (tested)

1. A panic in a handler never kills the process, another session or another task (an HTTP handler's panic is a 500 for that request).
2. A failing dependency never restarts the gateway or closes sockets: its breaker opens and requests fail fast with `UNAVAILABLE`. Checked by `just chaos-pg-restart` (`tools/chaos/pg_restart_check.py`), which stops a throwaway Postgres for 6 s under a running node; first run 2026-12-04: one kept-alive client socket answered all 150 requests, `/readyz` went 503 and back, the Postgres breaker opened once and closed within 0.5 s of Postgres returning, and no task restarted. Since slice 2.6 the nightly chaos suite (§5.4) checks it under load for Postgres and SpiceDB.
3. A panicking long-lived task is back within 50 ms; a restart storm is bounded by its restart limit (the task stays down, `kizuna.task.down` fires the `kizuna-task-down` alert) instead of looping forever.
4. Every queue is bounded; a full queue rejects instead of growing memory.
5. Shutdown is ordered (reverse start order), and grace periods are respected; a task that is already down never holds it up.

### 5.4 Chaos tooling (slice 2.6)

The chaos suite breaks one thing at a time under load and checks the guarantees above:

- **Run it:** `just chaos` locally, or the **Chaos** workflow nightly. The report goes to `target/chaos/report.md` and the job summary.
- **The stack:** a throwaway one on loopback ports of its own (`tools/chaos/stack.py`). It has its own Postgres, SpiceDB on that Postgres, OpenBao in dev mode, Toxiproxy between the clients and the server, and the release server with `[server] chaos = true`.
- **The load:** `loadgen soak` keeps sessions sending through the proxy. Its clients reconnect and catch up as the desktop does, and its ledger proves that nothing was lost, duplicated or reordered.

| Scenario | What breaks | What must hold |
|---|---|---|
| `postgres-restart`, `spicedb-restart` | Postgres stopped for 10 s, SpiceDB for 6 s (a stopped Postgres takes about 6 s to open its breaker: each probe waits out its 1 s call timeout while the pool retries, and probes run 1 s apart) | no socket drops, no task restarts, sends wait and retry; the Postgres breaker opens and closes again; with SpiceDB down, sends go on from cached decisions (ADR 028) and its breaker is closed at the end |
| `task-kill` | every long-lived task killed in turn (`kizuna ops kill-task`) | each is restarted on its own; no socket drops |
| `session-kill` | a quarter of the sessions dropped with no close frame (`kizuna ops kill-session`), as a crashed session task would leave them | they reconnect and catch up; the rest never notice |
| `network-cut` | Toxiproxy resets every connection and refuses new ones for 5 s | every session reconnects; from 2.4 it resumes |
| `latency` | 200 ± 50 ms each way for 20 s | nothing drops |

In every scenario nothing may be lost, duplicated or reordered, and the server must keep running. The kill routes (`POST /opsz/tasks/{name}/kill`, `POST /opsz/sessions/{id}/kill`) exist only with `[server] chaos = true`, which config refuses in the prod environment. Each use is logged as a warning with the caller's address.
6. Every lifecycle event, panic and breaker change is emitted to metrics and logs.

### 5.4 Deferred to clustering (15.5)

These were planned for slice 2.1 and now wait for a second node (ADR 030). They sit behind ports that already exist (`MessageStore`, `EventBus`, the cache ports):
- A registry of named tasks, and partitioned supervisors.
- Hibernation of idle per-channel and per-user state.
- A location-transparent router and per-channel placement (rendezvous hashing, NATS KV leases), for cache affinity only, never for ordering (§12.4).
- The NATS ops stream for the CLI.

---

## 6. Tasks

### 6.1 Startup order (one node with all roles)

```mermaid
flowchart TD
  ROOT["kizuna serve"]
  ROOT --> TEL["Telemetry"]
  ROOT --> DEPS["Dependency clients<br/>(each behind a circuit breaker)"]
  ROOT --> BG["Background tasks"]
  ROOT --> GW["Gateway"]

  DEPS --> PGP["Postgres pool (+ small background pool)"]
  DEPS --> KEYC["KeyCache (DEKs, zeroize) + OpenBao Transit"]
  DEPS --> AUTHZ["Decision cache + SpiceDB client + Watch"]
  DEPS --> IDP["ZITADEL client (TokenVerifier)"]
  DEPS --> L1["L1 cache (moka)"]

  BG --> RELAY["Outbox relay → EventBus consumers<br/>(search, notify, audit)"]
  BG --> AREL["Authz relay (authz outbox → SpiceDB)"]
  BG --> PRS["Presence shards"]
  BG --> JOBS["Job workers and their upkeep (§7)"]

  GW --> LIS["Listener (accept loop, rate limits)"]
  GW --> HUB["Broadcast hub"]
  GW --> SES["Session tasks (JoinSet)"]
```

Start order is *telemetry → dependency clients → background tasks → gateway*; shutdown is the reverse. **Dependency clients never block startup or tear anything down.** If Postgres is not reachable, the node starts, `/readyz` stays false, and requests get `UNAVAILABLE` until the breaker closes. There is no `rest_for_one` root: a failure in one part never restarts another. (Secrets are the exception: they are read once at boot, §11.2.)

### 6.2 Task catalogue

| Task | Cardinality | Supervision | Owns (in memory) | Rebuilt from | Blast radius of a failure |
|---|---|---|---|---|---|
| **Session** | 1 per WebSocket | none (ends with its connection) | socket writer, subscriptions, outbound queue, replay buffer (60 s / 2,000 events), rate buckets | nothing: client reconnects and resumes or resyncs | **1 connection**; the client auto-reconnects |
| **Request handler** | 1 per command | `catch_unwind` | nothing | n/a | **1 request** (`INTERNAL`); clients retry idempotently |
| **Channel cache** (optional, ADR 031) | 1 per active channel, LRU-bounded | none | recent messages (≤ 200), typing state | `messaging` tables | none: a miss reads Postgres. Never the sequencer |
| **Presence** | N shards (fixed, by user hash) | kameo, permanent | presence map for its users, timers | heartbeats from sessions (rebuilt within one heartbeat interval) | presence for 1/N of users briefly "unknown" |
| **Read-mark coalescer** | 1 per node | kameo, permanent | pending read marks (1–2 s) | nothing | marks from the last 1–2 s lost; the next mark covers them (marks only move forward) |
| **Outbox relay** | 1 | kameo, permanent | cursor | `outbox` table | event delivery delayed; no loss |
| **Authz relay** | 1 | kameo, permanent | cursor | `access.authz_outbox` | grants reach SpiceDB later; revocations are already applied locally (§9.7) |
| **Event consumers** (search indexer, notify, audit…) | 1+ per consumer | kameo, permanent | consumer cursor | its cursor (outbox table, or JetStream once used) | that projection lags; nothing else |
| **Audit writer** | 1 per chain stream (e.g. 16) | kameo, permanent | chain head hash, batch | last row of its stream | audit events wait in the outbox; no loss |
| **Job workers** (§7) | 1 per queue, concurrency-limited; 1 upkeep | kameo, permanent; running jobs in a `JoinSet` | running jobs | job table (rescuer re-queues orphaned jobs) | jobs retried with backoff |
| **Call** (Phase 17) | 1 per call | none | SFU session | n/a | 1 call |
| **Agent session** (Phase 19) | 1 per agent connection | none | grant, scopes, rate buckets | grant relationships (§16) | 1 agent |

**No per-channel writer.** A send is a request handler running one Postgres transaction; the `channel_heads` row lock orders sends in the same channel (§9.1). Any node can therefore handle any channel, and nothing needs routing to an owner.

---

## 7. Durable jobs: our Oban equivalent

**Built in slice 2.7 (2026-12-07)** as our own small queue in Postgres, `modules/jobs` (schema `jobs`, docs/03 §5.12). The owner chose it over Apalis on 2026-12-07: Apalis enqueues through its own pool, so a job couldn't be part of the caller's transaction, and "a rolled-back change leaves no job" is the point of the design. The queue uses what we already have: sqlx, the kernel's supervision and panic isolation, the access outbox's wake-up pattern, and OpenObserve.

### 7.1 What we need (Oban feature parity, all open source)

| Oban capability | Kizuna (`modules/jobs`) | Status |
|---|---|---|
| Jobs stored in Postgres; `SKIP LOCKED` fetching | `jobs.jobs`; a worker claims due jobs `FOR UPDATE SKIP LOCKED` by priority, due time, age | built |
| Wake-ups | after the caller commits, `jobs.committed(&enqueued)` wakes this node's worker for the queue at once (a `Notify`, as the authz relay is woken); other nodes find work by polling each second. No LISTEN/NOTIFY connection is held | built |
| **Transactional enqueue** (job exists only if the business tx commits) | `enqueue_in(&mut tx, &New)` in the caller's transaction | built |
| Retries with exponential backoff, max attempts | per kind (`Kind.max_attempts`); backoff 2 s doubling to at most 1 h, ±25 % jitter; a handler may also fail for good (`Failure::discard`) | built |
| Timeouts, rate limiting, tracing, metrics per worker | a timeout per kind; a token bucket per queue and node (`Queue.per_second`); metrics `kizuna.jobs.*` | built |
| Scheduled jobs (`run_at`) | `New::at_ms(..)`, `New::after(..)`; `reschedule_in` moves a waiting one | built |
| Cron | fixed intervals aligned to the clock (`Cron { every }`: every minute on the minute), cluster-safe through one `jobs.cron` row per entry. No cron-expression parser: intervals cover every use so far | built |
| Priorities | `smallint`, lower first | built |
| Batch fetching | a claim takes as many as the queue has free slots | built |
| Multi-step workflows | a step enqueues the next in its own transaction (export: gather → package → upload → notify) | with its first user (14.x) |
| Per-key serialisation | an advisory lock per key in the handler | with its first user |
| **Unique jobs** | at most one pending (`available` or `running`) job per (kind, unique key): a partial unique index; enqueuing another returns `None`; `cancel_in(kind, key)` | built |
| **Queue rate limits** | token bucket per queue on each node | built (per node) |
| Global concurrency per queue across the cluster | per-node limits only | **deferred to clustering (15.5)** |
| Pruning | completed and cancelled jobs after 7 days, discarded after 30, hourly in batches | built |
| Orphan rescue (node died mid-job) | a running job holds a 30 s lease its worker extends every 10 s; the upkeep on any node puts a job whose lease ran out back (or discards it when out of attempts) with a "lost" error | built |
| Pause / resume | n/a | **deferred to clustering (15.5)** |
| Cancel / retry / discard | `kizuna jobs cancel / retry / discard`, each recorded in the audit log in the same transaction (system actor, `ops.job_*`) | built |
| Dashboard ("Oban Web") | OpenObserve **Jobs** dashboard (`deploy/openobserve/dashboards/jobs.json`) and the `kizuna-jobs-discarded` alert for history; `kizuna jobs ls` / `show` for live state | built |
| Telemetry | `kizuna.jobs.count` {queue, state}, `kizuna.jobs.finished` {queue, kind, outcome}, `kizuna.jobs.duration` {queue, kind}, `kizuna.jobs.lag` {queue}; each attempt is a handler span (`kizuna.handler.*`) | built |

### 7.2 Supervision integration

Each queue's worker is a kernel long-lived task (`jobs.<queue>`), with its running jobs in a `JoinSet` up to the queue's concurrency. Each attempt runs inside `kizuna_kernel::handler::run` and its kind's **timeout**, so a panic or a hang becomes a failed attempt, never a crashed node; complete and fail are guarded by the job's id, attempt and `running` state, so a late answer from an attempt that was rescued meanwhile changes nothing. While a job runs, its worker extends its **lease** (30 s, every 10 s). If a node dies (or its worker is rebuilt), the upkeep (`jobs.upkeep`, on every node, every 5 s) re-queues jobs whose lease ran out. Job handlers must be **idempotent**: they may run more than once, which is the same contract Oban has. A job cut off by a shutdown runs again once its lease has run out.

### 7.3 Queues

| Queue | Concurrency at the design point (1 vCPU) | Examples |
|---|---|---|
| `default` (built) | 4 | the heartbeat; `messaging.send_scheduled` and `messaging.saved_reminder` (built 7.5, §9.31) |
| `media` | 1 (CPU-bound, child process) | thumbnails, unfurls, scanner calls (if enabled) |
| `notify` | 8 (IO-bound) | notification fan-out to the inbox, OS push |
| `compliance` | 1, low priority | DSR export, erasure, retention sweeps, eDiscovery |
| `maintenance` | 1 | partition creation, index rebuilds, reconciliation |
| `webhooks` | 8 (IO-bound), rate-limited per target | outgoing webhooks with signed payloads |

A queue is added with its first kind (`apps/kizuna/src/work.rs`). Concurrency is per node and set in code for now; a bigger box raises it. Pausing a queue (and pausing `compliance` when the CPU is busy) waits for clustering.

### 7.4 Jobs vs events vs in-process messages: which to use

| Need | Use |
|---|---|
| Must happen eventually, survive crashes, possibly long-running, retryable | **Durable job** (enqueued in the same tx) |
| Other contexts must learn that something happened | **Domain event** via outbox → `EventBus` (Postgres outbox first, JetStream later) |
| Low-latency, in-memory coordination (fan-out, presence) | **In-process message** (bounded channel or broadcast hub) |
| Fire-and-forget best effort (typing indicator) | **Broadcast hub**; core NATS across nodes once clustered |

---

## 8. Backpressure, overload and isolation

| Layer | Mechanism | Behaviour when exceeded |
|---|---|---|
| Edge | Per-IP connection rate and concurrent connection caps | TCP refused or HTTP 429 |
| Gateway admission | Max sessions per node; CPU/memory high-water marks | `Control.Reconnect{after_ms}` → client retries later (or on another node once clustered) |
| **Gateway rate limits** | **Token buckets** (governor), checked in the gateway before any work: per session and per principal for each command class (send, edit, typing, search…), per IP for sign-in and `invite.accept`, per workspace for invites (anti-spam) | `RATE_LIMITED` with `retry_after_ms` |
| Per session, outbound | Bounded queue (e.g. 1,000 events / 1 MB) | **Slow consumer**: drop the queue and send `Control.Resync`; the client refetches by `channel_seq`. One slow client never slows a channel |
| Task queues | Bounded channels sized per use (session inbound 256, one broadcast queue per subscriber, others 64); senders use `try_send` | Sender gets `Overloaded` immediately and maps it to `UNAVAILABLE` with retry, instead of growing memory |
| Sends in one channel | The `channel_heads` row lock serialises them (§9.1); the pool acquire timeout and a statement timeout bound the wait | `UNAVAILABLE` with retry; other channels unaffected |
| Database | One pool for requests and a small one for background work (ADR 033), with acquire timeouts; one circuit breaker for Postgres | Breaker open → fast `UNAVAILABLE`; reads served from caches where safe; sockets stay open |
| Other dependencies | A circuit breaker each (OpenBao, SpiceDB, ZITADEL, OpenSearch, NATS, Valkey) | The degraded behaviour defined for that dependency (§10) |
| Search / media / webhooks | Separate pools, queues and processes | Their overload never touches messaging |
| Load shedding priority | 1 session heartbeats/acks → 2 message send → 3 history → 4 presence/typing → 5 search → 6 background | Under pressure we drop typing and presence first, never acks |

**Built in slice 2.3** (`apps/kizuna/src/gateway/`): the edge and admission rows and the gateway rate limits, for anonymous sessions (per principal joins with sign-in, 3.1). Per IP, before the upgrade: new connections (`[gateway] ip_connects_per_minute`, default 60, burst 20) and open sessions (`ip_max_sessions`, 50), answered HTTP 429 with `Retry-After`; the address is the TCP peer, or the last value of `client_ip_header` when the proxy in front sets one. Per node: `max_sessions` (10,000), past which `Control.Reconnect{15 s}` and close 1013. Per session: a bucket per command class (ping 1/s burst 5, send 5/s 10, edit 2/s 5, typing 1/s 3, search 1/s 3, other 10/s 20; `limits.rs` is the one table), answered `RATE_LIMITED` with `retry_after_ms`, and 30 frames/s (burst 60) of any kind, past which the socket closes 1008 (a flood). Each socket starts with a 4 KiB read buffer and writes at once (the library defaults are 128 KiB each way); 10,000 held sessions took ~36 MB on a debug build (`just soak`). Metrics: `kizuna.gateway.{handshakes,sessions,closed,rate_limited}`, on the Runtime dashboard.

**Bulkheads summary:** each session is its own task with its own queues. Requests and background work use separate pools. Each dependency has its own breaker, so one failing dependency doesn't stall requests that don't need it. Media runs in **separate OS processes** (malformed-file exploits and decoder crashes stay contained). The agent gateway is a separate role.

---

## 9. Key flows

### 9.1 Send a message (durability path and realtime path)

```mermaid
sequenceDiagram
  autonumber
  participant C as Client A
  participant G as Gateway (session task)
  participant Z as Decision cache
  participant K as KeyCache
  participant DB as Postgres
  participant H as Broadcast hub
  participant S2 as Sessions B…
  participant N as NATS (clustered only)

  C->>G: Command message.send {req_id, idem_key, channel_id, body}
  G->>G: decode · validate · rate limit (token bucket)
  G->>Z: allowed(principal, channel, send)? (no SpiceDB call)
  Z-->>G: allow (cached when the session subscribed)
  G->>K: DEK(workspace, author)
  Note over K: miss: load the wrapped DEK from Postgres, unwrap with Transit.<br/>No DEK yet: generate one, wrap it with Transit, insert it in the transaction below
  G->>G: message_id = UUIDv7 · encrypt(body, DEK, AAD = channel‖message‖key)
  G->>DB: BEGIN · INSERT idempotency … ON CONFLICT DO NOTHING RETURNING key
  Note over G,DB: no row returned = a retry: ROLLBACK and reply with the stored result
  G->>DB: UPDATE channel_heads SET last_seq = last_seq + 1, last_message_seq = … RETURNING last_seq
  G->>DB: INSERT messages (ciphertext, key_id) · channel_events · outbox · link attachments
  G->>DB: COMMIT
  DB-->>G: ok (WAL fsync'd; + standby confirmed once one exists)
  G-->>C: Reply ok {message_id, seq}
  G->>H: publish channel:{id} MessageCreated
  H-->>S2: this node's subscribed sessions
  G-->>N: rt.ch.{id} (only when clustered)
  Note over DB,N: Outbox relay → EventBus consumers: search, notify, audit
```

- **Ack after commit:** an acknowledged message survives any process crash or reboot, because the WAL is fsync'd. On the single-node design point a *total disk loss* can lose up to 60 s (the WAL archive interval). Adding a synchronous standby (§12.5, stage 2) makes that 0 as well.
- **Postgres sequences the channel (ADR 031).** The `UPDATE … RETURNING` takes the channel's row lock until commit, so sends in one channel are totally ordered on any number of stateless nodes, with no leases, fencing or routing. Different channels don't contend. One channel is capped at roughly one send per commit time, a few hundred per second (estimate), far above chat rates.
- **Idempotency first.** The idempotency row is inserted before anything else, and the message only for a key that was new. A repeated key returns the stored result, including after a crash between commit and reply. There is no in-memory duplicate check.
- **Keys (ADR 034).** The wrapped DEK lives in Postgres and is written in the same transaction as the first message that needs it, so keys and data share one backup and one recovery point. OpenBao is called only on a KeyCache miss or for a new DEK.
- **Authorization from the cache (ADR 028).** The decision for (principal, channel) is cached when the session subscribes; a send never calls SpiceDB. On a miss the gateway checks SpiceDB once and caches the result; if SpiceDB is unreachable, an uncached check is denied.
- **One commit per send.** There is no per-channel write batching: with traffic spread over many channels a batch would hold about one message. Postgres still merges the WAL flushes of concurrent commits. The capacity model's peak is 90–230 sends/s at 20k–50k daily users (Database doc §8).
- **Realtime fan-out is best effort.** In-process on one node; core NATS between nodes once clustered. A lost event is noticed by a `channel_seq` gap, or by the head seqs in the heartbeat (§9.2), and fetched. Correctness never depends on the bus.
- **Built in slice 6.1** (`modules/messaging`, `modules/crypto`, `apps/kizuna/src/workspaces/messages.rs`, `gateway/channels.rs`): the send as above without steps not yet needed. The channel's head row is created by its first message (`INSERT … ON CONFLICT (channel_id) DO UPDATE … RETURNING`, the same row lock, so no backfill); `channel_events` waits for resync (2.4), `infra.idempotency` arrived in 6.3 (`modules/infra`: the key's row is claimed first in the send's transaction, a retry returns the stored answer), `infra.outbox` for its first consumer. A session subscribes to at most 24 channels (`messaging.subscribe_channels`: the open ones plus the 20 most recently opened, `see` checked at subscribe), kept on its entry in the session registry. Delivery re-checks access on every message: of the people signed in on this node, those who are members and whose `see` decision (cached, live revocations applied) allows the channel are its listeners; a listener's subscribed connections get `message_posted`, every listener's connections get `channel_head_advanced` (the `ws:{id}:activity` stream replaces that later). The cost is one registry pass and at most one cached decision per person connected here, whatever the workspace's size. The key is prepared before `BEGIN`, so OpenBao is never called while a connection is held, and Transit fails fast for 5 s after it can't be reached. The body is the contract's protobuf `Body`, sealed with the author's DEK; a join's system message (`SystemEvent.Joined` in #general) with the workspace key (scope 3). No KEK configured, or OpenBao down with the key not cached: the send is refused (UNAVAILABLE), never stored in clear.
- **Replies (slice 7.2, `apps/kizuna/src/workspaces/send.rs`, `opening.rs`).** `reply_to_id` must name a message of the same channel. The send's one statement reads it (the head bump is skipped when it isn't there, so nothing is written and the answer is `NOT_FOUND`) and returns it with the head, so the reply is delivered with its original opened (`MessagePosted.quoted`) at no extra read. A reply is stored as kind 1, and the kind is in the body's AAD. History pages and resync deltas carry the originals their replies quote that fall outside them (`quoted`), read by `(channel, id)` in one statement and opened in the page's single key load.
- **Mentions (slice 7.4, `contracts/messaging/src/mentions.rs`, `apps/kizuna/src/workspaces/mentions.rs`).** Mentions are tokens in the body's text (`<@id>`, `<@&id>`, `<!here>`, `<!channel>`/`<!everyone>`), which the apps show as chips; from 6.4 the formatted body's mention nodes replace them. The server reads them (at most 50 people and roles, else refused) and keeps only those the sender may ping: active members of the workspace; roles of the workspace that are mentionable (not the base role); any role, `@here` and `@channel` only with the channel's `mention_everyone`. The rest is dropped without refusing the message, as in Discord. The kept mentions are stored with the message (`mention_*` columns) and travel on `Message`; they, not the tokens, say whom a message mentions. A message without tokens costs nothing more; one with them adds a member query and a role query, run together, and one decision-cache check only when needed. `@channel` and role mentions move `channel_heads.last_broad_mention_seq` in the send's statement, so unread (8.3) counts them on read; `@here` is for whoever is online at delivery and isn't counted later. The `@` picker reads `directory.fetch_members` (`apps/kizuna/src/workspaces/members.rs`: directory lists the members, identity matches their names and pages them with the total, access adds the roles each holds; three reads and no module reading another's tables, with the people search index taking over at the design point) and `access.fetch_roles`; `Channel.can_mention_everyone` (from the cached decisions) says when to offer `@here`, `@channel` and every role.
- **Your own copies name your send (O7, `apps/kizuna/src/gateway/channels.rs`, `registry_fanout.rs`, `workspaces/sent_keys.rs`).** A message's copies for the person who sent it carry the send's idempotency key (`Message.idempotency_key`): their sessions' `message_posted` (the registry's one pass hands the author's sessions their own copy, `Copies`; nobody else's carries it), and their reads of it in `fetch_history` and `fetch_channel_deltas` while the server keeps the key (`infra.idempotency`, one read at once with the reactions marked theirs, a probe per message of the sends' partial index `idempotency_sent`; a read that fails leaves the keys out). A quote, a thread reply's copy in its channel, a join message and a scheduled send carry none. The app knows its send landed by its message alone, by that key and never by its author and words: a send whose every answer was lost shows once and never "Not sent", and one shown "Not sent" (this run or an earlier one, by the key it was kept with) leaves the outbox when its message arrives and the app's store takes it (`client/engine/src/delivered.rs`, `Messages::delivered`). Landed, the send is settled as if answered: no retry of it is held, later sends to its channel don't wait on it, and a late answer to it is ignored.
- **Latency estimate (p99, same region, not yet measured):** decode, rate limit and cached authorization < 0.5 ms + encryption of a chat message (microseconds) + one transaction with fsync 2–4 ms + local fan-out < 1 ms ≈ **< 10 ms server-side**, inside the 100 ms target. A KeyCache miss adds one OpenBao round trip to the Dokploy server. Queueing on the one shared vCPU under load is not in this number; `loadgen` measures it from slice 6.1.

### 9.2 Connect, resume, resync (ADR 035)

1. The client opens `wss://` and sends `Hello{session_token, device, client_version, protocol v, resume_token?, last_session_seq?}`.
2. If the client is older than the minimum supported version (`[clients] min_version`, compared on major.minor.patch, so `0.2.0-dev.3` counts as 0.2.0), or speaks an older protocol, the server answers `Control.UpdateRequired{min_client_version, release_url}` (`[clients] release_url`) and closes; the client shows "Update Kizuna" and stops there. A newer protocol than the server's is refused (close 1002). While the node drains, the answer is `Control.Reconnect`. Until the first tester build the protocol is v0 and may break; after that, N and N-1 are supported. **Built in slice 2.2** (`apps/kizuna/src/gateway/`, `client/host-native/src/gateway.rs`): steps 1–2; metric `kizuna.gateway.handshakes{outcome}`. **Slice 2.3** keeps the socket open as the session: `Welcome{session_id, heartbeat_interval_ms: 25 000, resync: true}`, one task per session, heartbeats both ways (a side silent for 2½ intervals is gone: the server closes 1001, the client reconnects), `gateway.ping` answered, every other command `UNAVAILABLE` until its slice. Sessions are anonymous until sign-in (3.1); operators list and close them (`kizuna ops sessions`, `kizuna ops close-session`, close 1012). Steps 3–7 arrive with 3.1 (authentication), 2.4 (resume, resync) and the channel slices.
3. The gateway authenticates (token hash lookup with a small cache) and starts a session task. The task runs the session's commands one at a time, in the order sent (the socket isn't read again until a reply is out), while its events and heartbeats keep going out: a command waiting on a slow dependency never makes its own session fall behind on events (found by the chaos suite, slice 2.6). A reply goes before the events its command caused.
4. If the resume token is valid and the buffer still covers `last_session_seq`, the server **replays** the buffer and the client shows "Resumed".
5. Otherwise it sends `Welcome{resync: true}`, and resync takes **one round trip**. The client sends all its channel cursors (`channel_id`, `last_seq`) in one request. The server compares them with `channel_heads` (held in memory) and returns deltas from `messaging.channel_events` (7-day window), or "reload" for older gaps, **only for channels that changed**. Off-screen channels get just their head and load when opened. The client shows "Resynced".
6. The session subscribes to `user:{me}` and `ws:{id}:activity` for each workspace, and to open channels. Each channel subscription checks the decision cache (SpiceDB on a miss).
7. The heartbeat carries the head seqs of subscribed channels, so the client also notices a lost *last* event (a gap is otherwise seen only when a later event arrives).

**Built in slice 2.4** (`apps/kizuna/src/gateway/{registry,replay,session}.rs`, `apps/kizuna/src/workspaces/deltas.rs`, `modules/messaging/src/{deltas,events}.rs`):

- **Numbering and the buffer.** Every event pushed to a session gets the session's next `Event.session_seq` (from 1) and is kept in its replay buffer: the last 2,000, none older than 60 s (payloads are shared, so a buffer is pointers). Channel events also carry their `scope` and `channel_seq`. Typing (`messaging.typing_started`) is live-only (O1, `replay::LIVE_ONLY`): `session_seq` 0, never kept or replayed (a 6-second signal replayed up to a minute later would show someone typing after they stopped), and a full queue drops it instead of making the session fall behind.
- **Resume.** A signed-in session's `Welcome` carries a 32-byte `resume_token` (random; good once, rotated on every resume). When the connection goes (the client closed, went silent, or broke), the session is **detached**, not ended: it keeps hearing and buffering for 60 s, then a sweep (`gateway.resume_sweep`, every 10 s, and on every new connection) lets it go. A `Hello` with the token, the same person's session token and `last_session_seq` gets `Welcome{resumed: true}` with the same `session_id` and `replay_last_seq` (the `session_seq` of the last event it replays, 0 when nothing was missed; O1), then exactly the events after `last_session_seq`, then live ones; its subscriptions stand. If the old connection still looks alive, it is cut off (no close frame). Signed-out sessions aren't resumable (no token). Metric `kizuna.gateway.resumes{outcome: resumed | resync}`.
- **Resync.** An unknown, malformed, expired or another person's token, or a `last_session_seq` the buffer no longer covers (which ends that session), gets `Welcome{resync: true}` and a new session. `messaging.fetch_channel_deltas{cursors}` answers in one REPEATABLE READ snapshot: heads by `ANY($1)`, then for open channels the log rows past each cursor (one LATERAL query, a page plus one), their messages opened with one key load. A channel whose log doesn't start right after its cursor, doesn't reach its head, or is longer than `HISTORY_PAGE_MAX` (120) says `reload`. At most 500 cursors, 24 of them open; unknown, malformed and unseen channels are refused alike; rate class `resync` (1/s, burst 3). Metrics `kizuna.messaging.resyncs{outcome}`, `.resync.duration`, `.resync.channels{kind}`.
- **Falling behind.** A session's queue holds 64 events. When it is full the session is no longer closed: events go on being numbered and buffered but skip the queue, the session sends what was queued, then `Control.Resync{}` (everything), and hears live again. A resumed connection after that still gets them by replay. The client catches up as on a new connection, and does the same when its own queue from the socket thread overflows (§9.3, C11).
- **Heads in the heartbeat.** The server's heartbeat carries the last published head of each channel the connection subscribed to (noted as messages are published), and only those.
- **The event log.** `messaging.channel_events` gets one row per post in the post's own statement (kind `created`, no payload: the message row holds the content, so no second ciphertext copy), in daily partitions kept 7 days and made 7 days ahead by `messaging.maintain_channel_events` (SECURITY DEFINER; the kernel task `messaging.channel_events` runs it hourly and warns if rows land in the default partition).
- **Out of seq.** A channel's events can reach a session out of `channel_seq` order (delivery runs after the commit, per send), so a client treats a gap as "wait for the heartbeat head or the next event" before resyncing.

**Built on the client in O1** (`client/protocol/src/connection/{resume,sign_in}.rs`, `client/engine/src/resume.rs`, `client/store/src/message_store/gaps.rs`):

- **Resume.** The connection keeps the signed-in `Welcome`'s resume token and the newest `Event.session_seq` that arrived (whether the build knows the event or not), and the next `Hello` sends both with the same session token. A new sign-in, a sign-out and a signed-out connection forget them, so a session is never resumed across people (a sign-in with the token the connection already holds keeps it, but the engine forgot everything, so that first welcome catches up in full even if resumed). A resumed connection's replay goes to the app like live events; subscriptions and presence watches stand and nothing is fetched again (only a window still without its newest page asks for it), unless a fetch failed since the last catch-up for a cause that may pass (`UNAVAILABLE`, `RATE_LIMITED` or `INTERNAL` from the server, or the connection stopping under it, `Refusal::NotConnected`): a replay doesn't repair a store or window showing it, so that welcome resyncs. Any other failure doesn't count (a refusal that will stand, such as not allowed, not found or invalid; an answer this build doesn't understand; a code it doesn't know), as the catch-up would only get it again. Alerts (`readstate.alert`) stay in the replay, so a blip never loses a notification; a resumed welcome's are held until the replay is all in and dropped if their message is read by then (read elsewhere meanwhile: the read state is replayed too). The connection says when it is all in (`Event::Replayed`): once the event numbered `replay_last_seq` has arrived, or at once when it is 0, so a replay split across polls is held whole. A replay cut short (the connection drops, another welcome comes) lets them go the same way; a sign-out forgets them. Commands unanswered go again with their keys, as on any reconnect.
- **Resync.** `Welcome{resync}`, `Control.Resync` and the app's own overflow (C11) all catch up as a new connection does: the lists, the subscriptions and one `fetch_channel_deltas` for every channel. Pushes left out while the connection was down are owed: the next welcome resyncs even if it resumed. The socket thread's hand-over holds 3,072 items (the server's 2,000-event replay plus C11's 1,024), so a full replay fits; the heartbeat's heads and typing are dropped when it is full, without a resync.
- **Gaps wait.** A message past a hole in a window, or a head past its newest message, is not a loss: the store waits. A hole is noted when it shows: an event past it, or the heartbeat's heads (how far each subscribed channel is, so a lost last event shows too); one still open 2 s later (`GAP_GRACE`) is asked for with one `fetch_channel_deltas` for just those channels (it fails: their pages). A late event can miss the 2 s under database load (a send awaits its lookups before it publishes); the cost is one extra fill, and the late push is deduped. A channel the fill doesn't bring (refused, or nothing past the cursor) isn't asked again until a head passes the one it was asked for (refused: until the next resync, or its window is opened again); a fill that fails or is answered with anything but deltas catches up by pages. A welcome forgets the noted gaps (its catch-up covers them; resumed, they are noted again and get the grace from then, as the replay may bring them).
- **What the app sees.** `Engine::last_sync` says which of resumed or resynced happened last (`SyncKind`, `Topic::Connection`; `None` after a new sign-in). The status bar (docs/04) has no place for it yet.

On one node, every deploy reconnects every client, and replay buffers are in memory, so everyone resyncs at once. One request per client, not one per channel, keeps that storm small: 10k clients × 20 channels would otherwise be 200k range queries.

### 9.3 Client reconnect policy

Full-jitter exponential backoff (base 250 ms, cap 30 s). An immediate retry happens on network-change events. On `Control.Reconnect{after_ms}` (drain), the client waits a random time in `[0, after_ms]` so thousands of clients do not reconnect at the same moment.

**Built in slice 2.3** (`client/host-native/src/live_backend.rs`): the backoff and `Control.Reconnect` as above; HTTP 429 waits `Retry-After` plus up to a second; Retry (the launch screen's) skips the wait; `Control.UpdateRequired` stops it until Retry. Commands sent while not connected wait in an outbox; commands unanswered when a connection drops are sent again with the same idempotency key if their kind may go again (D11: keyed, read-only, latest-wins and set-state commands; the rest are answered "The connection stopped."), except across a new sign-in: those are refused (`NotConnected`), never sent under the next person's token (O1). The status says `Connecting` when a wait ends and on Retry, and `Suspended` (quiet) once `Control.UpdateRequired` stopped it; a new session starts the attempts over (O1). The round trip is `Hello` → `Welcome`, then a ping with every heartbeat. The connection runs on its own thread (a current-thread Tokio runtime) behind the sans-IO `Backend` trait. With a server configured the desktop talks to it alone: v1's `HybridBackend`, which let the on-device mock answer what the server lacked (owner decision 2026-12-04), was deleted in C18 (ADR 039: v2 is built live first, the mock a test fixture only). A build with no server configured runs the mock alone (Developer → Network). Sleep, wake and network changes (O2) are `Lifecycle` changes for the connection: asleep it closes and waits, waking reconnects at once with a fresh backoff, and a network change checks a live connection with a ping it must answer within 3 seconds (`CHECK_TIMEOUT`) and retries a waiting one at once.

### 9.4 Read state and unread (ADR 036)

- `read.mark{channel_id, seq}` → coalesced per user for 1–2 s (the last mark wins) → one upsert into `readstate.read_states` that only moves `last_read_seq` forward → `ReadStateUpdated` to the user's other sessions (in-process; `rt.user.{id}` once clustered). All of the user's devices clear their badges.
- **Unread** compares `last_read_seq` with `channel_heads.last_message_seq`, which only messages advance. Edits, deletes, reactions and pins don't make a channel unread.
- **A missing read state means "read up to when you joined"**, so a new member doesn't see every public channel as unread.
- **Mention counts** increment only `WHERE last_read_seq < $message_seq`, so a late increment for a message already read is dropped. `@everyone` and `@role` mentions are **computed when read**, never written once per member, which matters at the 100k-member design point.
- **Built in slice 8.3** (`modules/readstate`, `contracts/readstate`, `apps/kizuna/src/workspaces/unread.rs`, `mutes.rs`, `gateway/commands_readstate.rs`). `readstate.mark_read` takes a batch (the app coalesces): channels the person can't see are left out (decision cache), a seq past the head stops at the head, and one statement moves every position forward and clears a count whose newest mention is read; what moved goes to the person's other devices as `readstate.read_state_updated`. `readstate.fetch_read_states` answers for every channel the person sees, in a fixed number of reads whatever their count (memberships; channels and decisions per workspace; then heads, stored states and roles together; the positions at the join for channels never read; and the `@channel` / role mentions past each position, only where the head's `last_broad_mention_seq` is past it). Direct mentions and replies are counted in the send's transaction (no consumer yet; the inbox, 13.1, can take it over), and each person counted hears their new count on every session at delivery; broad mentions reach them with the next fetch. Mute (`readstate.set_notification_prefs`, global, per workspace or per channel, until a time or until unmuted) is stored and told to the person's other devices; the apps don't count a muted conversation as unread. Commands share a `readstate` rate class (2 a second, bursts of 10).

### 9.5 Erasure (GDPR Art. 17), as a durable workflow job

`dsr.erase` → identity status set to `pending_erasure` and an `erase_user` workflow job enqueued **in the same transaction**. After the grace period the steps run: (1) check legal holds → (2) destroy the user's wrapped DEKs in Postgres, evict them from the KeyCache, and append to the erasure ledger → (3) tombstone the profile as "Deleted user" → (4) purge search documents and force-expunge them from OpenSearch segments → (5) delete attachment objects → (6) revoke sessions → (7) write evidence to the audit log → (8) notify. Every step is idempotent and retried on failure. Progress is visible in the user's privacy screen and in the admin settings. Backups keep the wrapped DEKs for at most 35 days (ADR 034), and a restore replays the erasure ledger (Database doc §11.4). Deleting the person's ZITADEL account (through its user API, by kizuna's service user) is a step of `erase_user`, not designed in detail yet.

### 9.6 Sign-in and join by invite (ADR 027)

```mermaid
sequenceDiagram
  autonumber
  participant D as kizuna-desktop
  participant B as System browser
  participant I as ZITADEL
  participant K as kizuna
  participant DB as Postgres

  D->>D: start a loopback listener on 127.0.0.1:<any free port> · PKCE verifier + state + nonce
  D->>B: open the authorize URL (redirect_uri = http://127.0.0.1:<port>/callback)
  B->>I: sign in, or create an account (passkey or password)
  I-->>B: redirect to localhost with code + state
  B->>D: GET /callback?code&state
  D->>I: exchange code + PKCE verifier (public client, no secret)
  I-->>D: ID token
  D->>K: sign in {id_token, device}
  K->>K: TokenVerifier: signature (cached keys), issuer, audience, expiry
  K->>DB: (issuer, subject) → principal_id; first sign-in creates both rows in one transaction (ON CONFLICT)
  K->>DB: INSERT session (SHA-256 of the token, device)
  K-->>D: opaque session token → OS keychain
```

- The secrets are made in the portable engine (`client/engine/src/sign_in.rs`, C14): the host hands it 96 bytes from the OS's random source (`getrandom`), and the engine cuts them into the verifier, the state and the nonce, hashes the S256 challenge (`sha2`, pure Rust) and checks the state and the ID token's nonce. Randomness is an input, like the time, so the engine stays deterministic in tests and builds for wasm32; the browser host will pass `crypto.getRandomValues`.
- kizuna's session, not the IdP's token, authenticates the WebSocket (`Hello`). Sessions are long-lived, and revoking one closes its sockets in < 1 s.
- kizuna re-checks each signed-in user against ZITADEL every 10 minutes; a user deactivated in ZITADEL loses their sessions at the next check. While ZITADEL is unreachable the check is skipped and sessions continue (§10). The check is a lookup through ZITADEL's user API by kizuna's read-only service user `kizuna-server` (its key in OpenBao at `kizuna/<env>/app/identity`), decided in slice 3.3: the app keeps no refresh token, so none is held by kizuna either (docs/03 §5.2).
- The identity hostnames (`idm-dev.bitbound.app`, `idm.bitbound.app`) are permanent: passkeys are bound to the domain (the WebAuthn relying party).

**Create an account.** Sign-up is open (ADR 027). "Create an account" runs the same flow with `prompt=create`: the person registers at ZITADEL (email, then a passkey or password) and comes back signed in; the first sign-in creates the principal. Verifying the email address sends mail: in dev to Mailpit (it catches every message), in prod through an SMTP relay chosen later.

**Join by invite.**
1. A member with permission creates an invite (rate-limited per workspace).
2. The person opens it in the desktop app, which previews the workspace (unauthenticated, rate-limited per IP).
3. To join they must be signed in: Sign in, or Create an account, as above.
4. `invite.accept`, now signed in, validates the invite; kizuna creates the membership in one transaction, which also writes the authz outbox (§9.7).

**Invite links** (D10, G78; contract `contracts/directory/src/links.rs`, catalog `directory.invite_page`; code `apps/kizuna/src/invite_page.rs`, `html_page.rs`). An invite link is `{public_url}/invite/<code>`, and the app's own is `kizuna://<server host>/invite/<code>` (`kizuna-dev://` for Kizuna Dev, so the two apps never take each other's links; the server writes the scheme of the apps it serves, `[clients] app_scheme`, default `kizuna`, `kizuna-dev` in `config/kizuna.dev-server.toml`). Only the macOS app registers its scheme for now (the bundle's `CFBundleURLTypes`): macOS hands a link to the running app, while on Linux and Windows nothing yet keeps the app to one copy, so a link would start a second session; they register it after a single-instance handoff (CLIENT-WORKLIST follow-up). A click opens the app at the join preview; a link for another server says whose it is. `GET /invite/{code}` serves a small self-contained page (no scripts, `default-src 'none'`, not framed, not cached, not indexed (`X-Robots-Tag: noindex, nofollow`), no referrer) with "Open in Kizuna" (the app link, built from the request's `Host`, or an HTTP/2 request's `:authority`, only when it is a plain host name) and "Get Kizuna" (the release page); a malformed code gets a 404 page. It reads nothing from the database and reveals nothing about the invite: the app's preview (step 2) does that. Opening https links straight in the app (universal links, App Links) needs a signed app and a file on the domain, so it waits for signed builds.

### 9.7 Permission changes reach SpiceDB (ADR 028)

```mermaid
sequenceDiagram
  autonumber
  participant A as Admin's request
  participant DB as Postgres
  participant Z as Decision cache
  participant R as Authz relay
  participant S as SpiceDB

  A->>DB: BEGIN · change membership / role / grant / channel access / ban · INSERT access.authz_outbox · COMMIT
  A->>Z: revocation? apply now (revocations win), drop affected subscriptions
  R->>DB: read authz_outbox in order
  R->>S: WriteRelationships (TOUCH / DELETE, idempotent)
  S-->>R: ZedToken
  R->>DB: store the ZedToken on the workspace or channel (authz_zedtoken)
  S-->>Z: Watch: changed relationships → invalidate cached decisions
  Note over Z,S: the next check uses at_least_as_fresh(ZedToken), so a fresh grant is seen
```

- **Postgres is the authority.** Member lists, exports, audit and joins read Postgres; SpiceDB is a projection used for checks.
- **Revocations don't wait for SpiceDB.** Kick, ban, timeout, mute, role removal and removed grants or access apply to the decision cache at commit (once clustered, every node gets the revocation over NATS). Grants may lag by the relay's delay, normally milliseconds.
- **Fail closed.** If SpiceDB is unreachable, cached decisions serve up to their maximum age and anything uncached is denied. The outbox grows, and the relay catches up when SpiceDB returns.
- **Watch** keeps the cache fresh. If kizuna was away longer than SpiceDB's Watch history (its GC window), the cache is dropped and refilled by fresh checks.
- **Drift repair.** A nightly reconcile compares Postgres with `ReadRelationships` and repairs differences; `rebuild_spicedb` rebuilds SpiceDB from scratch, also after any Postgres restore. SpiceDB's own Postgres therefore needs no backup.
- The role-position rule (you can't edit a role at or above your own) stays in application code.

### 9.8 Presence (slice 8.1)

Presence is never stored (docs/03 §1). Each node holds it in memory (`apps/kizuna/src/gateway/presence.rs`) and works it out from the person's open connections and their choice:

- **No connection open** for 10 s (the grace period, so a reconnect doesn't flicker) → offline. Otherwise the person's **choice** wins: do not disturb (until a time, or until changed) or idle. With no choice, the person is **idle when every open device is away** (auto-idle), and online otherwise. **Invisible** ("Appear offline") shows as offline to everyone else, while the person sees what they chose.
- **`identity.set_presence`** sets the choice and invisible (the person's, for every device) and this device's away flag. Offline isn't a choice.
- **`identity.subscribe_presence`** replaces what a connection watches: the visible rows of a member list, DM partners, open profile cards, and itself (its own avatar). It can name at most 500 people. Only people who share a workspace with the asker are kept, and the rest are left out like unknown ids. That is one co-member query per subscribe. The reply gives each watched person's presence now.
- **`identity.presence_changed`** goes only to the connections watching that person. Others get the view everyone sees; the person's own watching connections get their own view, invisible included. Nothing is sent unasked, so connections that watch nobody pay nothing.
- **The do not disturb schedule** (13.3, built 2026-12-08; `gateway/presence_schedule.rs`): inside their schedule the person shows as do not disturb until the window's end (`dnd_until_ms`; 0 for a schedule always on), unless they chose do not disturb themselves, which wins and stays; after it, as they chose (idle stays idle). A timer on each node (kernel task `gateway.dnd_schedule`) keeps the next edge (a window's start or end) of each person connected here, from one read for many people (`readstate.dnd_window` in the schedule's time zone), sleeps until the earliest and flips those due. It is woken when someone comes online here and when someone keeps a schedule, and asks about everyone connected when it (re)starts. Only a chosen do not disturb silences alerts at delivery; the schedule's alerts are held and summarised (§9.50).
- **A tick every 2 s** (a kernel task) ends grace periods and do-not-disturb that ran out. It also lets go of what belonged to connections that are gone, and of people offline for 24 h. A person's presence (their choice, online included) is kept for 24 h with nothing open. The `Welcome` says whether it still is (`presence_kept`, asked before the new connection counts): if so, what they last chose on any device stands and the app takes it as told; if not (a day with nothing open, or the node restarted), the app sends its choice again (G65).
- **Cost:**
  - a change touches one person and their watchers;
  - the tick walks the people held, under one lock, and tells nobody while holding it;
  - commands share a `presence` rate class (5 a second, bursts of 20).
- **Deferred:**
  - Shards by person and `rt.presence.*` come with clustering (15.5).
  - Someone removed from a workspace keeps hearing its members until their app watches again.
  - The member list is ordered by presence within its role groups (4.3, §9.20).

### 9.9 Direct messages (slice 9.1)

A DM is a channel with no workspace (ADR 011). Its messages take the same path as any channel's: subscribe, send, history, deltas and read state. Code: `apps/kizuna/src/workspaces/dms.rs` and `modules/conversation/src/dms.rs`.

- **Who:** you can open a DM with anyone you share a workspace with. An unknown id gets the same answer, so ids can't be probed. Once a DM is open, both people keep it and can talk in it; blocking comes with 10.x. This matches the Slack and Discord defaults, and the owner may revisit it.
- **Opening** (`conversation.open_dm`) is one transaction. One statement makes the pair (`dm_pairs`; a second opener waits on it and gets the same DM), the channel and its two participants. Their `channel#participant` relationships go into the authz outbox, with the DM as its own aggregate. Opening it again returns it.
- **Where a channel is.** The app's cached places are now a workspace, or a DM and its two people (`conversation.places`). Access checks pass no workspace. Delivery goes to the participants who are online. Mentions in a DM keep only its participants: no roles, `@here` or `@channel`. Each message is sealed with **the author's personal key** (scope 2, docs/03 §5.9), so erasing the person destroys their DMs too.
- **Unread:** every message from the other person counts as a mention, in the send's transaction. A fetch of read states with no workspace named includes the person's DMs, read from when they were added.
- **The list** (`conversation.fetch_dms`) takes four reads, whatever the number of DMs:
  - the person's DMs (conversation);
  - their heads (messaging);
  - names, only when searching (identity);
  - the page's last messages, opened in one key batch.
  
  It is sorted newest activity first, with an (activity, channel) cursor. A DM someone else opened shows only once it has a message, as in Slack and Discord. There is no event when a DM is opened: the other person hears its first message's `channel_head_advanced`, with no workspace in its scope, and fetches their DMs.
- **SpiceDB:** the reconcile and a rebuild compare DM participants too (`ModuleFacts` reads them for a DM aggregate).

### 9.10 Reactions (slice 7.3)

An emoji on a message. The counts travel on every message (`Message.reactions`); who reacted is asked for when wanted. Code: `apps/kizuna/src/workspaces/reactions.rs` and `modules/messaging/src/reactions.rs`.

- **Who:** adding needs `react` in the channel (DM participants have it). Taking your own back needs only `see`, as in Discord. No channel and no permission get the same answer.
- **One transaction** (docs/03 §5.5): the message row is locked, then the reaction, the counts on the message, and the channel's next `seq` with its event. Reacting twice, or removing what isn't there, changes nothing and takes no `seq`. A message has at most 20 different emoji. An emoji is 1–16 characters with no spaces or control characters and at least one outside ASCII; custom emoji (`c:<id>`) come later.
- **Live:** `messaging.reaction_added` / `_removed` (`ReactionChanged`: who, which emoji, the count now) go to the channel's **subscribers** who may see it now, the reactor's own connections included, with the channel's `seq`. Nobody else hears, and the head isn't pushed: a reaction never makes a channel unread (`last_message_seq` doesn't move). Heartbeat heads include it, so a subscriber that missed one sees the gap.
- **Reading:** history and deltas carry each message's counts in the order the emoji first came, with `me` set for the reader's own (one read of the reader's reactions, only for messages that have any). Resync returns older messages whose reactions changed in `ChannelDelta.updated`, each once, as they are now.
- **Who reacted** (`messaging.fetch_reactions`): a page of people in id order (25 by default, at most 100), for those who see the channel.
- **Cost:** one short transaction per click, rate class `react` (4 a second, bursts of 10). The author is told in their inbox (§9.11).

### 9.11 The inbox (slice 13.1)

Mentions, replies to your messages and reactions to them, newest first, with a tab per kind. Code: `apps/kizuna/src/workspaces/inbox.rs` and `modules/readstate/src/notifications.rs`.

- **Written with its cause** (docs/03 §5.6), in the same transaction: the send's for mentions and replies, the reaction's for reactions. So it survives a restart, and a retried send (idempotency key) tells nobody twice. One per person and message for mentions and replies; one per reactor and emoji, taken away with the reaction. Never the author themselves. `@channel` and role mentions are not written per member.
- **Live:** `readstate.notification_created` goes to every session of the person told, if they can see the channel now, with the message's text (the send's own opened text; a reaction's message opened once, only when its author is connected). A reaction taken back sends `notification_updated` with `removed_ids` and the counts.
- **`readstate.fetch_notifications`:** a page (50 by default, at most 100) by kind with an id cursor, the texts opened in one batch, and the unread counts per tab. Notifications in channels the person can't see now are neither listed nor counted (one cached check per channel), so a lost permission hides them; a page reads past them a few rounds at most.
- **`readstate.set_notifications_read`:** some ids (at most 100), all, or one conversation's, read or unread (the M key). The other sessions hear `notification_updated` with the counts now. Both commands are in the `readstate` rate class.
- **Kept 90 days** in monthly partitions, kept up by the kernel task `readstate.notifications`.
- **Deferred:** thread replies (9.3), invites by username (4.7).

### 9.12 Alerts: whether to notify (slice 13.2)

The server decides, per person, what deserves an OS notification; each device decides only what it alone knows. Code: `apps/kizuna/src/workspaces/alerts.rs` and `apps/kizuna/src/gateway/channels.rs`.

- **For whom:** whoever the inbox told (a direct mention, a reply to their message, a reaction to it) and, in a DM, the other people for every message (one alert when it also mentions them). Never the author.
- **Unless:**
  - they muted the channel, its workspace or everything (`readstate.notification_prefs`, one read for all of a message's candidates, after the commit; a failed read alerts nobody);
  - they can't see the channel now (the delivery's listeners);
  - they chose do not disturb (presence, 8.1).
- **`readstate.alert`** goes to every session of the person, with what the notification shows (kind, who, text, emoji) and what "Mark as read" needs (the message's seq, the inbox notification's id). The device skips the conversation it has open and focused, and honours its own on/off and sound settings.
- **Later:** the DND schedule, levels (all / mentions / none) and urgent mentions with 13.3 (built, §9.50); push to phones that aren't connected with 13.x mobile.

### 9.13 Files (slice 11.1)

Files on messages, up to 100 MB each and 10 per message. They go **through the server**: plaintext never reaches storage. Code: `apps/kizuna/src/workspaces/{files,transfer}.rs`, `apps/kizuna/src/media_http.rs`, `modules/media`. Storage and the encryption are in docs/03 §5.7.

- **Begin** (`media.begin_upload`, needs `post`): the name (cleaned: no paths or control characters, at most 255 characters) and size. The answer is the file's id, where to POST, and a one-time upload token (15 minutes).
- **Upload** (`POST /v1/media/uploads/{id}`, `Authorization: Bearer <token>`): the raw bytes. The server checks them as they stream: the real type from the first bytes (programs refused, `415 not_allowed`), exactly the size begun with (`413` / `400`), then the scanner. The answer is the file (`media.v1.Attachment`, protobuf, `ready` with its type and an image's size), or a status with a `MediaError` (JSON): `410 expired` (no such upload, the wrong token, used, expired: one answer), `429 busy` with `Retry-After` (each node streams at most 8 uploads at once), `503 unavailable`.
- **Send:** `SendMessage.attachment_ids`, the sender's own `ready` files of that channel, put on the message in the send's transaction (all or nothing: `NOT_READY`). With files, the text may be empty. Every read of the message (send echo, `MessagePosted`, history, deltas, quotes) carries `Message.attachments`: id, name, type, size, an image's size.
- **Read** (`media.authorize_downloads`, at most 100 ids): links with a token (10 minutes, any number of reads) for the files the person may see now (sent ones in a channel they see; their own unsent ones); the rest come back in `refused`, one answer for not there, not ready and not theirs. `GET /v1/media/files/{id}?token=` streams the file decrypted. Image, video and audio types the app shows are served inline; anything else as `application/octet-stream` with `attachment`. Always `nosniff`, `Content-Security-Policy: sandbox`, `no-referrer`, `no-store`. A grant outlives a lost permission by at most its 10 minutes.
- **Cancel** (`media.cancel_upload`): the uploader's unsent file, deleted with its bytes. Unsent files go a day after they were begun anyway (kernel task `media.sweep`).
- **Cost:** a node holds at most a few MiB per upload (64 KiB chunks, 5 MiB parts, two in flight), so 8 at once fit a 2 GB node. Rate class `media` (2 a second, bursts of 12, for a drop of 10 files). Uploads skip the slow-handler watchdog (they take as long as the link); downloads answer at once and stream.
- **Later:** previews, thumbnails, durations and `Range` requests with 11.2; link previews with 11.3; a ClamAV adapter behind the scanner port; `media.attachment_updated` when a scanner runs after the fact.

### 9.14 Edit and delete (slice 7.1)

A message's words replaced, with the earlier words kept, or the message deleted, leaving a tombstone in its place. Code: `apps/kizuna/src/workspaces/edits.rs` and `modules/messaging/src/edits.rs`; tables in docs/03 §5.5.

- **Who:** editing is the author's, with `post` in the channel still; a system message isn't edited. Deleting your own needs only `see`; anyone's needs `manage_messages` in a workspace channel; in a DM only your own. No channel and no permission get the same answer.
- **Edit** (`messaging.edit_message`): the body follows the send rules (empty only for a message with files). The same words again change nothing. One transaction, the message's row locked first: the replaced body moves to its revisions sealed as it was, the new one is sealed with the author's key under the message's AAD, and the edit takes the channel's next `seq` with its event. Mentions are taken from the new words and replace the old ones, but an edit **tells nobody new and takes nothing back**: what pinged, pinged.
- **Delete** (`messaging.delete_message`): one transaction empties the message (body, mentions, reactions, files) and keeps its row as a tombstone, so history keeps its place and a reply's quote resolves to it; its revisions and reactions go, its files are marked deleted (their bytes go after the commit, or with `media.sweep`), the inbox items about it are removed, and the mention counts it added are taken back for those who hadn't read it. Deleting again changes nothing. A deleted message can't be edited, reacted to or replied to.
- **Live:** `messaging.message_edited` (the message as it is now) and `messaging.message_deleted` go to the channel's **subscribers** who may see it now, the actor's own connections included, with the channel's `seq`; never a head (neither makes a channel unread). A delete also tells those whose inbox or mention count it changed (`readstate.notification_updated`, `readstate.read_state_updated`).
- **Reading:** messages carry `edited_at_ms` and `deleted`. Resync returns edited and deleted messages in `ChannelDelta.updated`, each once, as they are now. `messaging.fetch_revisions` gives the earlier words newest first (20 by default, at most 50) to those who see the channel.
- **Cost:** two statements per edit, one per delete, plus the inbox and count updates; rate class `edit` (2 a second, bursts of 5) shared by both. A moderator's reason, kept in the audit log, comes with 10.4.

### 9.15 Drafts synced across devices (slice 6.4)

The composer's draft, one per person and conversation, follows the person from device to device. Code: `apps/kizuna/src/workspaces/drafts.rs`, `modules/messaging/src/drafts.rs`, `apps/kizuna/src/gateway/commands_drafts.rs`; tables in docs/03 §5.5.

- **Wire** (`drafts.proto`): `messaging.update_draft` carries a Loro update (at most 64 KiB), a snapshot replacing the updates up to a number, or `clear`; the reply gives its number and asks for a snapshot (`compact`) past 64 updates or half the 256 KiB budget. A draft at its budget refuses updates (`DRAFT_FULL`) until a snapshot comes. `messaging.fetch_drafts` lists the person's drafts' heads (empty ones too), and `messaging.fetch_draft` returns one draft's updates after a number with its head, as of one moment.
- **Who:** updating needs `see` in the conversation; clearing, listing and reading are the person's own and need no check.
- **Sealed:** each update with the person's own key (scope 2, whatever the conversation), opened only to hand it back to them. The server never parses an update.
- **Live:** `messaging.draft_updated` (the update as sent, or that it was cleared) goes to the person's other sessions, never back to the one that wrote it. An app applies each update once and keeps the newest number; an event that skips a number (not a snapshot) means one was missed, and `fetch_draft` fills the gap. A `cleared_seq` above what it applied means: drop the local copy, then apply. Sending a message clears its draft (the app sends `clear`).
- **Cost:** one statement per update (two for a snapshot or clear), rate class `draft` (5 a second, bursts of 20; the app coalesces keystrokes) and `draft_fetch` (2 a second, bursts of 10).

### 9.16 Profiles (slice 3.4)

Your profile changed, and what a profile card shows. Code: `apps/kizuna/src/workspaces/profiles.rs`, `apps/kizuna/src/workspaces/common.rs`, `modules/identity/src/store_profiles.rs`, `apps/kizuna/src/gateway/commands_profiles.rs`.

- **Edit** (`identity.update_profile`): display name, pronouns, title, time zone (an IANA name; the apps carry the time zone database and work out local time and its offset) and picture colour, each field asked changed and the rest kept, in one statement. The rules live in the contract (`profiles::checked`), so the apps check the same way; the table's constraints back them. The username never changes here.
- **Live:** `identity.profile_updated` goes to the person's other sessions and to every connection **watching** them (the presence watch list: member list rows, DMs, profile cards, already checked to share a workspace), so nobody is told about someone they can't see and nothing goes to every member of a large workspace.
- **Reading:** `identity.fetch_profiles` carries the new fields. A card's role comes from `directory.fetch_members` with `principal_ids` (the same query, among the people named), its role names from `access.fetch_roles`.
- **Channels in common** (`conversation.fetch_common_channels`, in a workspace): the asker's visible channels kept where the other person's check says they see them too, one decision-cache lookup each, so only channels the asker sees can appear.
- **Cost:** one statement per edit, rate class `profile` (1 a second, bursts of 5); common channels two lookups per channel, cached.

### 9.17 Audit log and security activity (slice 3.5)

An append-only record of security-relevant events, kizuna's and the identity server's, that a person reads as Settings → Security activity (and, later, a workspace's admins as its audit log, 10.5). Code: `modules/audit/` (the chains, reading, verifying), `apps/kizuna/src/audit.rs` (who writes and when), `apps/kizuna/src/workspaces/audit.rs` (the query), `modules/identity/src/directory_events.rs` (reading ZITADEL's events).

- **Chains:** 16 hash chains, an event's chain chosen by its actor (the system's: 0). Writing locks the chain's head row, hashes the event onto it (SHA-256 of the previous hash and the event's canonical bytes: every field but the IP address and user agent, length-prefixed, the time in microseconds and the details as Postgres keeps `jsonb`), inserts it and moves the head, in the caller's transaction. One chain takes one event at a time; 16 keep that from mattering. The table refuses UPDATE and DELETE (a trigger, and the app role has neither).
- **Verifying** (`kizuna audit verify`): every chain read in order and hashed again; a changed, removed or reordered event, or a head that doesn't match, is reported with its place, exit 1.
- **kizuna's events:** the gateway's session listener goes through the audit log first (`crate::audit::Audited`): a sign-in (`auth.signed_in`, or `auth.signed_in_new_device` when the device wasn't known for the person) and a session ending (`auth.session_ended`: signed out, expired, account suspended) are recorded with the device and the session, just after the identity module commits (a task of its own; a write the database refuses is logged as an error and the sign-in stands).
- **The identity server's events:** `audit.idp_events`, a kernel task, reads ZITADEL's event API (`/admin/v1/events/_search`, IAM_OWNER_VIEWER on the service user `kizuna-server`) every minute from where it stopped (`audit.idp_cursors`; on first start, 90 days back), for the types the app lists (`IDP_EVENTS`: failed password, passkey and code checks, password changed, passkeys and two-step methods added or removed). Events about someone who never signed in to kizuna are skipped. Each is written once, named by ZITADEL's account and sequence (`external_id`, checked under the chain lock, so several nodes reading at once write it once); the cursor moves in the same transaction.
- **Reading** (`audit.fetch_audit_events`, own events only for now): the kinds asked (none: all), the last 90 days, newest first, paged by a (millisecond, id) cursor with `more`, and the total (counted to 10,000). Each event carries its action, kind, source (kizuna or the identity server), device, a short detail and the session.
- **Live:** `audit.event_recorded` goes to the person's other sessions as an event is written (not to the session it is about); the identity server's to all of them.
- **Upkeep:** monthly partitions, three months back (the identity server's recent past) and one ahead, made at migration and hourly by `audit.events` (nothing dropped: kept 6 years, archived in 14.3). Not yet: anchoring chain heads to object-locked storage, the 90-day IP scrub, grouping repeats into one event (`count` is there).
- **Cost:** one locked row and one insert per event; the query one index range on the person's events and a capped count; rate class `audit` (1 a second, bursts of 5).

### 9.18 Preferences and layout (slice 3.6)

Appearance, accessibility, rebound shortcuts and the layout follow the person to every device (owner decision 2026-12-04); window position and size stay on the device. Code: `contracts/identity/src/preferences.rs` (the patch rules), `modules/identity/src/store_prefs.rs`, `apps/kizuna/src/gateway/commands_prefs.rs`.

- **Reading** (`identity.fetch_preferences`): both, after sign-in and on resync; fields never set are the app's defaults (version 0). The app keeps the last values so it opens with them, offline too.
- **Changing** (`identity.update_preferences`, `identity.update_layout`): a patch of only the fields changed. The server locks the person's row, applies the patch with the contract's rules (`apply_preferences`, `apply_layout`, the same the apps use), writes it if anything changed and bumps the version: field by field, the last writer wins, so two devices changing different settings both count. Shortcuts are set or reset one by one; collapsed categories are collapsed and expanded one by one (a set, oldest forgotten past 500), never sent whole, so devices don't undo each other.
- **Live:** a change goes whole to the person's other sessions (`identity.preferences_updated`, `identity.layout_updated`); one that changes nothing tells nobody.
- **Stored:** `identity.user_preferences`, one JSONB row per kind, the contract's field names; nothing queries inside it.
- **Cost:** one locked row per change; rate class `prefs` (2 a second, bursts of 10; the app coalesces drags and clicks).
- **The expanded composer** (6.5) is remembered per person: `Preferences.composer_expanded`, synced as the other preferences.
- **Text size back to the default** (batch 6a, ⌘0): `UpdatePreferences.reset_text_size` unsets `text_size_percent`, so every device goes back to the app's default (the OS size where it has one for apps, else 100 %); it may not come with `set.text_size_percent` (`BAD_TEXT_SIZE`). The stored row needs no change (an unset field is left out of the JSON). **Deploy the server before the client:** an older server ignores the unknown field, and ⌘0 would then change nothing on the account.
- **Appearance for identities** (C34; docs/04 §0, Preferences): `mode` (system, light, dark), `contrast` (system, standard, high) and `density`, and the `identity` (Matsuri, Washi, Sumi), not set until the person picks one: the app then shows `DEFAULT_IDENTITY` (Matsuri) and nothing is stored. Stored by name (`MODE_DARK` → `"dark"`). 3.6's `theme` and `increase_contrast` are gone; their field numbers (1, 7) are reserved, and identity migration 0007 moved the stored values once (theme system, light or dark to that mode; high contrast to contrast high; increase contrast to contrast system), each moved row with a new version.
- **Personal sidebar sections** (5.5, `contracts/identity/src/sections.rs`):
  - `LayoutState.sections` holds every workspace's sections, each workspace's in its order. A workspace's Starred section has the workspace's id and is always first.
  - Sections change through `UpdateLayout.sections` operations: add, rename, remove, move a section, and place a channel in a section, in Starred, or out of every section.
  - The operations apply in order under the row's lock (`apply_sections`, the same in the apps). Sections are never sent whole, so devices don't undo each other.
  - An operation naming a section another device removed changes nothing. An add with an id already there is a retry and changes nothing.
  - A channel is in at most one section of its workspace. Starred is made by the first star and dropped when its last channel leaves it.
  - Limits: 50 sections per workspace and 500 in all; 250 channels per section; 50 operations per patch.
  - Channel ids aren't checked against access. The app shows only the channels the person can see, and a left or archived channel stays in the section, unseen.
  - Only the person's sidebar changes, and their other devices hear `identity.layout_updated`.

### 9.19 Session places (slice 3.7)

Sessions and Security activity show a coarse place ("Lagos, Nigeria"). Code: `modules/identity/src/places.rs` (the `PlaceFinder` port, when a place is looked up), `apps/kizuna/src/geoip.rs` (the database).

- **Data:** DB-IP's IP to City Lite (CC BY 4.0, monthly; owner decision 2026-12-06), credited in the apps ("IP geolocation by DB-IP") and in `deploy/licence-register.toml`. `[geoip] database` names the `.mmdb` file; without it every place is unknown. It is read whole into memory (about 130 MB: the workspace forbids `unsafe`, so no memory map) and read again when the file changes (checked hourly; the old copy is dropped first so there are never two). With `[geoip] download = true` the server fetches the month's file from DB-IP's fixed address when it is missing or a month old (streamed to disk, unpacked with size limits, opened to check it, then renamed into place).
- **When:** at sign-in (the address the exchange came from) and when a signed-in session connects to the gateway (in a task of its own, off the handshake; written only when the place changed). The address itself is never stored on the session. Private, local and unknown addresses have no place; the apps say "Unknown place".
- **Where it shows:** `Session.place` (`identity.fetch_sessions`, `identity.session_opened`) and `AuditEvent.place` on sign-ins.
- **Cost:** a lookup is microseconds in memory; one conditional UPDATE per connect.

### 9.20 The member list (slice 4.3)

The right panel's member list: everyone in groups, lazy loaded. It is `directory.fetch_members` with `by_group` (contracts/directory members.proto). Code: `apps/kizuna/src/workspaces/members.rs`.

- **Groups:** each member is under the most senior hoisted role they hold (by position, then id; "Admins", "Moderators"), and everyone else under "Members", last. Other roles they hold don't move them. The owner is a person, not a group (`Workspace.owner_id`; the apps mark them).
- **Order within a group:** online, idle, do not disturb, offline, as the asker sees them (someone invisible is offline, except to themselves), then display name ignoring case, then id.
- **Totals:** every page carries each group with a match and how many match in it (`Members.groups`). With a query, only the matches are counted.
- **Paging:** offset and limit (at most 100). Presence is read when each page is asked for, so someone who changes between pages can be listed twice or missed. The apps keep rows by id and move them on `identity.presence_changed`, which they get for the rows on screen (`identity.subscribe_presence`).
- **Reads:** four, whatever the page:
  - the asker's membership;
  - directory's members and access's hoisted roles, at once (one index range each);
  - identity's one statement, which matches names, orders by the group and presence handed to it, counts each group and cuts the page;
  - the roles held by the people on the page.

  Presence comes from the gateway's map, under one lock.
- **Cost at the design point:** about 10k members keep each page to a few milliseconds. At 100k the list and typeahead move to the people search index (docs/03 §9), as the `@` picker does.
- **Only those who hold a capability** (`FetchMembers.capability`, a contracts/authz `Capability` name; server gaps, 2026-12-22): Transfer ownership's finder (§9.23). Access reads who holds it from its grants in one statement, alongside directory's members: people granted it, holders of a role granted it (the base role's grant is everyone's), whose grant and role haven't ended, less those timed out; the owner, who holds every one, is added. That is the schema's permission (`owner + (grant & active_member) - timed_out`) over the same rows SpiceDB is written from. The rest of the query runs on those people only, so the search, paging, total and groups count only them. Another name is `INVALID` (`UNKNOWN_CAPABILITY`). **Who may ask:** the owner, or a member with `timeout_members` or `manage_roles` (decision cache), who see timeouts or grants already; anyone else is `FORBIDDEN` (`NO_CAPABILITY_FILTER`): everyone less the holders of a capability the base role holds would name who is timed out. An older server ignores the field and lists everyone.

### 9.21 The rail's order (slice 4.4)

Each person's own order of their workspaces in the rail, synced to all their devices (owner decision 2026-12-04). It is kept on their memberships (`directory.members.rail_position`); the apps' local file goes. Code: `modules/directory/src/rail.rs`, `apps/kizuna/src/workspaces/rail.rs`.

- **Command:** `directory.reorder_workspaces` names the person's workspaces in the order wanted: at most 500, none twice. Ones they aren't in are ignored. Apps send it once, when a drag ends (rate class `directory`, 1 a second, bursts of 5).
- **Order:** the workspaces placed come first, as placed. The rest follow, oldest membership first. A workspace joined later, on any device, has no place, so it shows last until the rail is dragged again; rejoining clears the old place. `directory.fetch_my_workspaces` lists in this order.
- **One transaction:**
  - the person's memberships are locked in id order, so two devices reordering at once wait for each other and never deadlock;
  - places are written dense (1, 2, …) and only where they change, so the same order again writes nothing;
  - the order is read back for the reply.
- **Synced:** when the order changed, `directory.workspaces_reordered` carries the whole order to the person's other sessions. The session that asked gets it in the reply.

### 9.22 Leaving and kicks (slice 4.5)

A member leaves a workspace, or is kicked out of it. Code: `apps/kizuna/src/workspaces/leave.rs`, `modules/directory/src/leave.rs`, `Store::forget_member_in` in access.

- **Who:**
  - Any member may leave except the owner, who transfers ownership first (4.6).
  - Kicking needs `kick_members`, and the kicker's most senior role must be above the other's. The owner may kick anyone.
  - Nobody kicks the owner, or themselves.
  - A reason is optional (at most 512 characters) and is shown to the person kicked.
- **One transaction:**
  - directory marks the membership `left` or `kicked` (the row stays; an invite makes it active again, last in the rail) and counts one fewer;
  - access forgets the person's roles, grants and channel access there;
  - the relationships go to the authz outbox with it, and the decision cache hears of them when it commits.
- **Asking again is safe:** someone already gone changes nothing, and the answer is the same with a count of 0.
- **Live:**
  - `directory.member_left` reaches every session of the person concerned: when they left, all but the one that asked, which has the reply. Their rail drops the workspace.
  - They stop hearing its channels at once, because delivery checks who may see a channel on every message (§9.1).
  - Members' lists aren't told; they read again when opened.
- **Not yet:**
  - kicks in the workspace's audit log (10.5);
  - a team's joined channels (5.2) and followed threads (9.3) going with the membership (their slices add them to this transaction);
  - an `access.permissions_changed` to the person (10.3).

### 9.23 Workspace settings and ownership (slice 4.6)

Workspace settings → Overview. Code: `apps/kizuna/src/workspaces/overview.rs`, `modules/directory/src/settings.rs`.

- **Updating** (`directory.update_workspace`) needs `manage_workspace`. It sets only what is given:
  - the name, 1 to 100 characters (the slug stays);
  - the description, at most 500 characters (empty clears it);
  - the icon colour, 0 to 7 of the palette, or back to the default;
  - the default channel, which must be one every member can see (the base role views it).

  It is one statement under the row's lock that merges the given settings over the stored ones. When nothing changed, nothing is written and nobody is told.
- **Transferring** (`directory.transfer_ownership`) is the owner's, to another member who may manage the workspace (an admin). One transaction moves `owner_id`, deletes the old workspace#owner relationship and writes the new one (through the authz outbox). The old owner keeps their roles, and may then leave (§9.22).
- **Who it can go to** (server gaps, 2026-12-22): the finder asks `directory.fetch_members` with `capability = "manage_workspace"` (§9.20), so only those who may manage it are listed and paged, not every member. The list is a filter; the transfer checks again through the decision cache.
- **Before joining** (`GET /v1/invites/{code}`, no session): the invite's preview carries the workspace's icon colour (`InvitePreview.icon_colour`, as `Workspace.icon_colour`; left out for the default), so the join view draws its tile. Not the uploaded icon: only members may read it.
- **Live:** after either changes something, every member's sessions hear `directory.workspace_updated` with the workspace, except the session that changed it, which has the reply. The event's `me` is empty, since each member keeps their own. A rename shows on every rail at once.
- **Numbers** (`messaging.fetch_workspace_stats`, `manage_workspace`):
  - members: directory's stored count;
  - channels: conversation's count of those not archived, threads left out;
  - messages this week: messaging's daily counts over the last 7 UTC days, today included.

  Two reads run at once. `as_of_ms` says how far the count has got.
- **Daily counts** (`modules/messaging/src/activity.rs`, the `messaging.activity` task): new messages and replies in workspaces, not system messages, deleted ones still counted. They are counted from the channel event log in the background, never on the send path.
  - Each step takes the next stretch, at most 10 minutes long and ending a minute ago. It adds that stretch to `workspace_activity_daily` in one transaction with the mark of how far it got (`activity_counted`).
  - A send's transaction ends within seconds (the app's statements stop at 2 s, idle transactions at 5 s). So a settled stretch is complete: nothing is counted twice or missed.
  - One node counts at a time: the mark is taken with `SKIP LOCKED`.
  - A step runs every minute, or every second while catching up (a new server starts a week back, as far as the event log goes).
  - A BRIN index on `channel_events.created_at` serves the step at almost no cost to sends. Days older than 35 go.
- **Not yet:** updating and transferring in the workspace's audit log (10.5).

### 9.24 Invite by username (slice 4.7)

The invite modal's "invite by username", and the invitee's Inbox. Code: `apps/kizuna/src/workspaces/people.rs`, `modules/identity/src/store_search.rs`, `modules/directory/src/personal.rs`.

- **Searching** (`identity.search_people`) needs a signed-in person. The query is 2 to 64 characters; a leading `@` is ignored.
  - It matches the start of a confirmed @username or of the display name, ignoring case. Words inside a name aren't matched: no index serves that across the server.
  - It finds active people only, never the asker. An exact @username comes first, then the rest by name. At most 20 come back.
  - Two index ranges serve it (identity `0005_people_search.sql`), each cut at the limit, then the profiles found. Only profiles come back, never an email.
  - Asked about a workspace (the asker must be a member), each person found says whether they are in it or hold a personal invite to it.
  - Rate class `people` (3 a second, burst 10): the modal asks as the person types.
- **Inviting** (`directory.invite_members`) needs `manage_invites`. It names 1 to 20 people; a repeat counts once. The answer sorts them:
  - in the workspace already;
  - holding a personal invite already (nothing is sent again, so naming them twice is safe);
  - banned there, or no such person: not invited;
  - invited now.

  The new invites commit in one transaction. Each is a row in `directory.invites` with `invitee_id`: one use, for 30 days.
- **Only the invitee can use one.** Accepting someone else's code answers as if there were no such invite. Joining is the usual `directory.accept_invite` (§9.6): the ban check, the member count and the relationship work the same way.
- **Live:** each invitee's sessions hear `directory.invite_received` with the invite (workspace name, kind, member count, icon colour, who invited them, expiry), so the Inbox shows it at once.
- **Your invites** (`directory.fetch_my_invites`) are the personal invites to you that still work, to workspaces that exist and you aren't in, newest first. **Declining** (`directory.decline_invite`) stops one of your own and answers with what's left. Declining one gone already, or someone else's, changes nothing.

### 9.25 Joining channels (slice 5.2)

What each person's sidebar lists ([workspace kinds](design/workspace-kinds.md) §2). Code: `apps/kizuna/src/workspaces/joining.rs`, `modules/conversation/src/joining.rs`. Joining is a sidebar subscription, not access: who may see a channel is its access list (§9.7).

- **A team** (`channel_list` joined) lists:
  - the channels the person joined (`conversation.channel_members`);
  - the default channel (#general): everyone is in it, and nobody leaves it;
  - the private channels they can see (5.2 part 2).
- **Who is in what, in a team:**
  - A new team's creator is in its template channels.
  - A channel's creator is in it. The `channel_created` event says `joined: false` for everyone; the creator's other sessions also hear `channel_member_added`.
  - Newcomers are put in the workspace's default channels (`Workspace.default_channel_ids`; a new team's is #random) in the invite's transaction. Admins change them with `directory.update_workspace`: up to 10 public channels.
  - The default channel has a `channel_members` row for everyone too (follow-up of 12.2, 2026-12-08; `default_joined.rs`): the creator's and each joiner's are written with the others, a new default channel (`directory.update_workspace`) gets a row for every member in the update's transaction, and `kizuna migrate` writes them for older teams (the `12.2-default-channel-joined` backfill, once per workspace). Before, what read the rows missed it: search ranking and the data export, and when another channel became the default, #general left the sidebar and unread counts of everyone who hadn't joined it by hand. The sidebar still lists the current default as joined, row or not.
- **A community** (`channel_list` all) lists every channel the person can see. They may hide one (`conversation.hide_channel`), except the default channel. It stays listed, flagged `hidden`, and the app leaves it out.
- **Browsing** (`conversation.browse_channels`) lists every channel the caller can see, by name, filtered by part of the name, at most 500. Each says whether they joined or hid it.
- **Joining** (`conversation.join_channel`, a team's channel they can see) commits the membership and a "joined" system message together, sealed as joining a workspace is (§9.6). **Leaving** (`conversation.leave_channel`) posts nothing. Either one again changes nothing.
  - A channel the caller can't see answers "no such channel", so ids can't be probed.
  - The person's other sessions hear `channel_member_added`, `channel_member_removed` or `channel_hidden` with the channel as they now see it.
- **Member counts:** a team's public channel counts those who joined it; the default channel and a community's channels count the workspace.
- **Unread counts** follow the sidebar: a channel not joined, or hidden, doesn't count (`fetch_read_states`).
- **Leaving the workspace** drops the person's joined and hidden channels in the leave's transaction (§9.22).
- **Older teams:** teams made before 5.2 had every channel in every sidebar. `kizuna migrate` joins their members to their public channels, once per workspace (`access.backfills`, `5.2-joined-channels`). Teams made after `conversation.joining_began` aren't touched.
- **Private channels** (part 2; code `apps/kizuna/src/workspaces/channel_access.rs`, `modules/access/src/store_channels.rs`). Being in one is its access list, not `channel_members`:
  - `conversation.create_channel` with `private` and `member_ids` (members of the workspace, at most 50): the creator manages it, those named post in it, the base role can't see it. Its rows, its relationships and the authz outbox commit with the channel; only its people hear `channel_created`.
  - In a private channel are those its access list names, or a role it names that they hold (`Store::channels_of`); its member count is theirs (`Store::people_counts`). Seeing it because one manages every channel (Admins, the owner) isn't being in it: it shows in their browser, not their sidebar, and joining it says "ask to be added".
  - `access.set_channel_access` puts a member in at a level (see, post, manage) or changes theirs; `access.remove_channel_access` takes them out by name. Both need manage on the channel and refuse people who aren't members; public channels were refused until 10.2's editor (§9.36). Someone new to the channel hears `conversation.channel_created` with the channel as they will see it, so their sidebar needn't wait for SpiceDB; someone already in it hears `access.channel_access_set`; someone taken out hears `access.channel_access_removed`, and loses it at once in every check (revokes are immediate).
  - Leaving one (`conversation.leave_channel`, team or community) removes the leaver's own entries; access through a role stays.
  - A new community starts with a private **#moderators** in Text channels: Moderators and Admins see it and post in it (`Posters::ModeratorsOnly`).

### 9.26 Channel settings (slice 5.3)

Rename a channel, set its topic, move it, archive it. Code: `apps/kizuna/src/workspaces/channel_settings.rs`, `modules/conversation/src/settings.rs`. Contract: `contracts/conversation/proto/kizuna/conversation/v1/settings.proto`.

- **Who may:**
  - Renaming and the topic need manage on the channel: its managers, and admins, who manage every channel.
  - Moving needs `manage_channels` on the workspace (Admins), because a move shifts channels that aren't the caller's.
  - Archiving needs manage, and the workspace's default channel can't be archived.
  - A channel the caller can't see is "no such channel".
- **Rename and topic** (`conversation.update_channel`): names follow `channel_name`; a live channel's name is taken. The topic is trimmed, at most `TOPIC_MAX`; empty clears it. The same again changes nothing and tells nobody.
- **Moves** (`UpdateChannel.place`: a category, or none, and a position; past the end is last):
  - Each move locks the workspace's live channels, in id order so two moves never deadlock, and renumbers the categories it touches from 0. Moves in one workspace therefore apply one at a time.
  - Each move says where every channel it shifted now is (`ChannelUpdated.places`), so the apps converge on the server's order. Ties left by two channels created at once are renumbered too.
- **Who hears** `conversation.channel_updated`: every member, but only what they can see.
  - The channel's name and topic go only to those who can see it.
  - A place goes only to those who can see that channel: a private channel's existence, place or name never reaches someone outside it.
  - Members are grouped by which private channels they see, with one event per group. Someone with nothing to hear isn't told.
- **Archiving** (`conversation.archive_channel`, once per idempotency key):
  - Sets `archived_at` and `archived_by`. The channel leaves every list and its name is free. Nothing can be sent, read or reacted to there, because `places` skips archived channels and the app's place cache forgets it at once on this node.
  - In the same transaction, it leaves the team's default channels.
  - Its messages, files and access stay. Those who could see it hear `conversation.channel_archived`.
- **Details** (5.4, `conversation.fetch_channel_details`, `apps/kizuna/src/workspaces/channel_details.rs`), for the right panel:
  - It returns the channel as the caller's sidebar has it, its creator's display name, and whether the caller may manage it.
  - It also says who is in it. For the default channel and a community's public channels that is "everyone". Otherwise it lists a private channel's people (from access) or a team channel's joined members (from conversation), at most 500; `member_count` is the whole number.
  - Who is in it and the creator's name are read at the same time, after the sidebar's own reads.

### 9.27 Typing (slice 8.2)

"Mei Chen is typing…". Code: `apps/kizuna/src/workspaces/typing.rs`, `apps/kizuna/src/gateway/commands_typing.rs`. Contract: `contracts/messaging/proto/kizuna/messaging/v1/typing.proto`.

- **Never stored.** `messaging.start_typing` reads nothing from the database: the channel's place comes from the place cache, and post permission from the decision cache (fail closed). No channel and no permission get the same answer.
- **Throttled:** the app sends a start at most every 3 s while the person types. The server passes on at most one per person and channel in that window, kept in an in-memory cache on this node, and answers and drops the rest.
- **Who hears** `messaging.typing_started`: the channel's subscribers on this node who can see it now (decision cache), never the typer. A listener shows the typer for `expires_in_ms` (6 s) unless another start or a message from them arrives.
- **Cost:** one cache check per start and one decision per subscriber. Rate class `typing` (1 a second, bursts of 3).

### 9.28 Custom status (slice 8.4)

An emoji and a line of text on your profile ("🌴 On holiday"), cleared at a time you pick. Code: `apps/kizuna/src/workspaces/status.rs`, `modules/identity/src/store_status.rs`, `apps/kizuna/src/gateway/commands_profiles.rs`. Contract: `Profile.status` and `SetStatus` in `contracts/identity/proto/kizuna/identity/v1/profiles.proto`, rules in `contracts/identity/src/status.rs`.

- **Set** (`identity.set_status`): replaces the status; an empty emoji and text clear it. The apps turn "30 minutes … this week" into `expires_at_ms` (today and this week end in the person's time zone, which only the apps work out); the server checks it is in the future and at most 8 days away, or 0 for never.
- **Sealed:** the text is Restricted content, sealed with the person's own data key (as drafts are) under its own `status_key_id`, with AAD `identity.profiles.status_text_ct ‖ principal ‖ key_id`; the emoji is kept plain. OpenBao is asked before the transaction, never with a connection held; an emoji-only status needs no key.
- **Expiry needs no job:** every read compares `status_expires_at` with the database's clock and leaves an expired status out; the apps drop it at `expires_at_ms` themselves. The row keeps it until the next set.
- **Who sees it:** whoever may see the profile. It rides on `Profile.status` in `identity.fetch_profiles` and `identity.update_profile`, and a change is told as a profile change (`identity.profile_updated` to the other sessions and the watchers, §9.16). Texts are opened with one key load per batch; a text that can't be opened (OpenBao down, key not cached) is left out and the profile still shows.
- **Cost:** one statement (plus a key the first time), rate class `profile` (shared with profile edits).

### 9.29 Group DMs (slice 9.2)

A DM of up to 10 people. Code: `apps/kizuna/src/workspaces/group_dms.rs`, `apps/kizuna/src/workspaces/dms.rs` (opening), `modules/conversation/src/group_dms.rs`, `apps/kizuna/src/gateway/commands_group_dms.rs`. Contract: `contracts/conversation/proto/kizuna/conversation/v1/group_dms.proto`.

- **Opening** (`conversation.open_dm` with more than one person): everyone must share a workspace with the opener, at most 10 with them. The group with exactly these people is given if there is one, as Slack does; the set of people is locked (an advisory lock for the transaction) while it is looked for and made, so two opening it at once get the same one. Like a DM, the others learn of it with its first message.
- **Messages** take a DM's path unchanged (§9.9): the place cache knows a group's people, each author seals with their personal key, and every message counts for the others.
- **Changes**, by anyone in the group, each one transaction with the participant relationships in the authz outbox: `add_to_group_dm` (people sharing a workspace with the adder; counted with the group's row locked), `rename_group_dm` (empty removes the name; the apps then name it after the others), `leave_group_dm`. A group the caller isn't in answers `NO_SUCH_DM`; a 1:1 DM can't be changed (`NOT_A_GROUP`).
- **A leaver loses access at once:** their relationship is deleted as the transaction commits (no wait for the relay), and the place cache forgets the group, so sends, history and delivery stop for them. People added read it once the relay has written their relationship. The last to leave archives it.
- **Told:** `conversation.dm_updated` carries the group as each person sees it (everyone in it but them) to everyone in it after the change, the caller's other sessions included; the leaver's other sessions get `conversation.dm_left`. A change that changes nothing tells nobody.
- **Cost:** a few statements per change; at most 10 pushes. Rate class `conversation`.

### 9.30 Durable jobs (slice 2.7)

Work that must happen eventually, across crashes and deploys. Code: `modules/jobs` (store, worker, upkeep, cron, ops), `apps/kizuna/src/work.rs` (queues, kinds, cron entries, the supervised tasks), `apps/kizuna/src/jobs_cli.rs` (`kizuna jobs`). Design in §7, tables in docs/03 §5.12.

- **Enqueue** in the caller's transaction (`enqueue_in(&mut tx, &New::of(KIND).args(..).at_ms(..).unique(..))`): arguments are a JSON object of **IDs only**, never plaintext content. After the commit, `jobs.committed(&enqueued)` wakes the queue's worker on this node.
- **Run:** the worker claims due jobs up to its free slots (`FOR UPDATE SKIP LOCKED`, priority, due time, age), sets them `running` under a 30 s lease, and runs each in its own task with panic isolation and a timeout; it extends the leases every 10 s. Success → `completed`; failure → `available` again after the backoff, or `discarded` after the last attempt; each failure's error is kept (`jobs.errors`).
- **Rescue:** the upkeep on every node puts running jobs whose lease ran out back to `available` with the error "lost: its lease ran out (the node stopped mid-job?)", so a job cut off by a crash runs again after the restart (or on another node once clustered).
- **Cron:** each entry's row in `jobs.cron` holds its next due time; every node's upkeep tries the due ones, and the guarded update decides which node enqueues it, in the same transaction. Entries are unique by name, so ticks don't pile up while no worker runs. `jobs.heartbeat` ticks every minute and does nothing but log; it shows the queue working in `kizuna jobs ls` and on the Jobs dashboard.
- **Ops:** `kizuna jobs ls [--state s] [--queue q] [--kind k]` (counts by queue and state, then the newest jobs), `kizuna jobs show <id>` (arguments, attempts, each attempt's error, the node holding it), `kizuna jobs retry / cancel / discard <id>` (audited in the same transaction). They read Postgres with the server's configuration.
- **Kept:** completed and cancelled jobs 7 days, discarded 30, pruned hourly in batches of 1,000.
- **Cost:** a claim and a finish per job (two statements); an idle worker polls once a second with an index-only probe of the ready index; the upkeep runs the rescue every 5 s, the counts every 30 s and cron when an entry is due.
- **Deferred to clustering (15.5):** pausing a queue and concurrency limits across nodes.

### 9.31 Pins, saved messages, reminders and scheduled messages (slice 7.5)

Contracts: `contracts/messaging` `pins.proto`, `saved.proto`, `scheduled.proto` (op tables there). Code: `modules/messaging` (`pins.rs`, `saved.rs`, `scheduled.rs`, migration `0009_pins_saved_scheduled.sql`), `apps/kizuna/src/workspaces` (`pins.rs`, `saved.rs`, `scheduled.rs`), `apps/kizuna/src/gateway/commands_pins.rs`, the job handlers in `apps/kizuna/src/work.rs`. Tables in docs/03 §5.5.

- **Pin and unpin** (`messaging.pin_message` / `unpin_message`, needs `pin` in the channel: members by default as in the mock, DM participants; `CANNOT_PIN` also for no channel). One transaction, as a reaction: the message row locked (`FOR UPDATE`), the `pins` row, the message's flags bit1, and the channel's next seq with the head's `pin_count` and a `channel_events` row (kind 6 pinned, 7 unpinned), so resync returns the message flagged (`ChannelDelta.updated`) and a pin never makes the channel unread. At most 50 pins a channel (`TOO_MANY_PINS`); twice changes nothing. A pin also posts "pinned a message" (`SystemEvent.pinned {message_id}`) by the pinner in the same transaction, sealed with the workspace's key (a DM: the pinner's own), read by the pinner; without a key just now the pin goes ahead without it (logged), as a join's "joined". A delete unpins in its own statement. After the commit the channel's subscribers who may see it now hear `messaging.message_pinned` / `_unpinned` (`PinChanged` with the new `pin_count`) in the channel's order, then the system message as any message (with `ChannelHeadAdvanced.pin_count`). `messaging.fetch_pins` (see): newest pin first, one page of at most 50, opened in one key load.
- **Saved for later** (`messaging.set_saved`, needs see; `fetch_saved`, the person's own): one row per person and message (`saved_items`); at most 5,000; a done mark splits the open and Completed lists; listed newest first with a `(saved_at_ms, message_id)` cursor, only messages in channels the person still sees, each opened. The person's other sessions hear `messaging.saved_updated`.
- **Which messages are saved** (G37, server gaps 2026-12-22): a history page and a resync's delta carry the reader's saved items among their messages, done ones too (`History.saved`, `ChannelDelta.saved`; one read on the `saved_items` key alongside the thread summaries). A message not listed isn't saved. So the app shows the saved mark and offers "Remove from saved" on a done one, never "Save for later", which sets done back to false. `SavedItem` lives in `messages.proto` for that (same name, same bytes). A resync also lists every saved item of the reader's in each open channel, moved on or not (`ChannelDeltas.saved`; one read on the `saved_items` primary key's (principal, channel) prefix alongside the deltas); a channel with more than `SAVED_IN_CHANNEL_MAX` (100) is left out, so a reply holds at most 2,400. The client keeps each mark as saved, not saved or **unknown** (client/store `SavedMarks`): unknown until a page, delta, save or the saved list covers the message; a resync's whole list makes every message held of that channel known (a tombstone is never saved); a message first seen pushed live isn't saved (a later save is pushed too). Again unknown: what a first page of the saved list no longer lists, and everything when a connection catches up instead of resuming (saves made elsewhere meanwhile weren't pushed) until that catch-up's resync covers it. The menu asks first for an unknown one, offering neither. A window kept on the device (O5) keeps its marks only if every one was known; otherwise none come back (unknown, never "not saved").
- **Reminders** are durable jobs (`messaging.saved_reminder`, unique per person and message, args the ids and the time only), enqueued in the save's transaction at `remind_at` (the next 366 days). A new time cancels the old job and enqueues another; unsave cancels it. The handler sets `reminded_at` once and only while the row still has that time (`UPDATE … WHERE reminded_at IS NULL AND remind_at = $time`), so a stale, repeated or concurrent run does nothing; then every session of the person hears `saved_updated` with `reminder` set. Offline, the person sees it in the list (`reminded_at_ms`). The inbox doesn't list reminders yet (follow-up with 13.x).
- **Scheduled messages** (`messaging.schedule_message`, needs post; `reschedule_message`, `cancel_scheduled_message`, `fetch_scheduled`, the author's): the body is checked as a send's and sealed at once with the key the message will have (the author's in the workspace, a DM: their own) under `scheduled_aad` (tag ‖ id ‖ author ‖ channel ‖ key), never in the clear and never in the job; send_at 1 minute to 120 days ahead; at most 100 waiting. The row and its job (`messaging.send_scheduled`, args `{"scheduled": id}`, unique key the id, 8 attempts) are written in one transaction. Reschedule moves both (`reschedule_in`); cancel ends both (`cancel_in`); either refuses (`NOT_SCHEDULED`) once it is sent, cancelled, failed, or its job is running.
- **Sending once:** the job opens the body and sends it through the send path as its author (checked again: without post then it fails with `FAILED_NO_POST`). The send's transaction first claims the row (`UPDATE … SET status = 'sent', message_id, body_ct = '' WHERE status = 'scheduled'`), holding its lock to the commit, then writes the message: a repeated, rescued or concurrent run finds it sent and writes nothing, and a reschedule or cancel waits for the send and finds it gone. OpenBao or the database down: the job retries (backoff); on its last attempt it fails (`FAILED_GAVE_UP`). A job that gives up without its handler saying so (its leases ran out on its last attempt, so the upkeep discarded it, or an operator discarded it) is caught by the sweep (`messaging.sweep_scheduled`, cron every 5 minutes): each row a minute past its time whose job is no longer pending (`jobs::pending`, by the row's `job_id`) fails with `FAILED_GAVE_UP` and its author's sessions hear `scheduled_updated`; the end is guarded by the status, so one sent meanwhile stays sent. After the commit the message is delivered as any (`message_posted`, `channel_head_advanced`, mentions, inbox) and every session of the author hears `messaging.scheduled_updated`. The done-check test schedules one, lets a first node claim the job and stop, rescues it on a second node and sends it there exactly once; an operator's retry then sends nothing.
- **Rate classes:** pin (1/s, burst 5), save (2/s, burst 10), schedule (1/s, burst 5); fetches are other.

### 9.32 Threads (slice 9.3)

Replies under a message, in a panel of their own, with "12 replies · last 3m ago" and the repliers' avatars under the message. A thread is a channel (`kind = 'thread'`, `parent_id`, `root_message_id`; docs/03 §5.4) with its own `seq`, head, read state and subscribers. Code: `apps/kizuna/src/workspaces/threads.rs`, `apps/kizuna/src/workspaces/send.rs` (replies), `modules/conversation/src/threads.rs`, `modules/messaging/src/threads.rs`, `apps/kizuna/src/gateway/commands_threads.rs`, `apps/kizuna/src/gateway/channels.rs` (delivery). Contracts: `contracts/conversation/proto/kizuna/conversation/v1/threads.proto`, `contracts/messaging/proto/kizuna/messaging/v1/threads.proto`.

- **Starting one** (`conversation.create_thread`): needs post in the channel. One transaction locks the root message, inserts the thread's channel row (`ON CONFLICT` on the one-thread-per-root index, so two at once get the same thread and asking again changes nothing), makes the maker and the root's author followers (9.4), sets the root's `thread_id` and `has_thread` flag, bumps the channel's `last_seq` only (a `channel_events` row of kind 5; `last_message_seq` doesn't move, so nobody's unread changes) and records the thread's `parent` relationship in the authz outbox. The channel's subscribers hear `messaging.thread_started` at that seq. System messages, copies from a thread and threads' own messages get no thread.
- **Permissions inherit:** in SpiceDB every channel permission includes `parent->…`, so a thread is seen, posted in and moderated as its parent is, and taking someone's access to the parent (a private channel's list, a group DM leave, a kick) takes the thread's with it; nothing is copied. Until the relay writes the `parent` relationship, and to keep one cache entry per channel, the app asks the decision cache about the parent (the place cache knows each thread's parent). A DM's thread takes its people from the DM's place entry, which a change of people evicts, so a group DM leaver stops reading its threads at once.
- **A reply** is `messaging.send_message` to the thread: a message of the thread, sealed as its parent's messages are. In the send's transaction the replier follows the thread and has read their reply, and the root's author gets a reply notification (unless the reply already told them, or it is theirs). The parent's head and unread don't move. **Also send to channel** (`also_to_channel`) writes a copy in the parent in the same transaction, sealed with the reply's key, with `sent_from_thread_id`; it carries no mentions or files (they count once, in the thread) and moves the channel's head like any message.
- **Summaries are stored, not counted:** the reply's statement keeps the thread's `channel_heads` row (`message_count` replies, `last_message_id`, and `recent_author_ids`, the last 3 distinct posters, newest first). A history page or resync delta carries `ThreadSummary` for its roots in `threads`, read from the heads in one statement.
- **Told:** the reply goes to the thread's subscribers (`message_posted`) and its head to the followers who can see it (`channel_head_advanced`); the parent's subscribers who can see it get `messaging.thread_updated` with the summary. The copy is delivered as a message of the parent. Following (`conversation.set_thread_following`, on or off; the same again changes nothing) tells the caller's other sessions (`conversation.channel_member_updated`).
- **Followed threads go with the person:** leaving or being removed from a workspace deletes their `channel_members` rows for its channels and their threads in the leave's transaction; leaving a group DM deletes them for the group's threads.
- **Cost:** creating is one transaction of four statements; a reply adds one follow upsert, one read-state upsert and one head read to the send; rate class `thread` (2 a second, bursts of 5) for creating, `send` for replies.

### 9.33 The threads inbox (slice 9.4)

"Threads": the threads you started or replied in, newest activity first, "3 with new replies" and Mark all read. Code: `apps/kizuna/src/workspaces/followed.rs`, `modules/conversation/src/follows.rs`, `apps/kizuna/src/workspaces/unread.rs` (read positions), `apps/kizuna/src/gateway/commands_threads.rs`. Contract: `FetchFollowedThreads` in `contracts/conversation/proto/kizuna/conversation/v1/threads.proto`.

- **Who follows:** the thread's maker and the root's author when it is made, and whoever replies (§9.32); `set_thread_following` turns it off and on. A follow is the thread's `channel_members` row with `following`; its `joined_at` is when they began following.
- **Whether you follow a thread on a page** (G107, batch 2 2026-12-23): a history page and a resync's delta carry the roots of their threads the reader follows (`History.followed`, `ChannelDelta.followed`; one read of `channel_members` by its primary key, `followed_among`, alongside the thread summaries, none for a page without threads). A summary's root not listed isn't followed. So a thread opened from its summary shows the panel's Follow toggle pressed or not; the client keeps the marks with `set_thread_following`'s answer and push (client/store `Threads::paged`).
- **The list** (`conversation.fetch_followed_threads`): the follows (one statement; the parent must be live), kept where the decision cache says the caller can see the parent now; the threads' heads and read states read together; for threads never read, the position when they began following (one statement, as for a channel's join, docs/03 §5.6). Sorted by the last reply (else when made) and thread id; a page of 40 by default (at most 100) after the cursor; the page's roots read and opened in one batch. Each row carries the thread, its summary, its head and read positions, `unread`, and the opened root. `unread_count` counts every followed thread asked for, so the sidebar's badge and "N with new replies" need no other call. A workspace can be named: its threads and the DMs' (DMs belong to no workspace).
- **Threads by their ids** (`conversation.fetch_threads`, G86, 2026-12-23): a notification or a search result can name a thread the person doesn't follow, and the followed list can't place it. Up to 100 ids (`TOO_MANY_THREADS` past that) answer with the threads the caller may see now: each with its channel, root message, workspace and whether they follow it. An id that isn't a thread, whose thread or channel is archived, or whose channel the caller can't see (a private channel, a DM they left, a workspace they were removed from) is left out, one answer for all of them, so ids can't be probed. A thread whose root was deleted is answered with the root's id: the replies are still there. One statement by primary key (the threads, their live channels, the caller's follows), then the decision cache about each parent channel, asked once per channel. The client asks for many in one request (client/store `ThreadLookups`), once each until the next signed-in connection; a server without the command refuses it as unknown, and the app says so when the person was opening something, else shows the row without its channel.
- **Read state:** `readstate.fetch_read_states` includes each followed thread the person can see (in the asked workspaces, and the DMs' when none is named), so unread and mention counts of threads come with the rest; Mark all read is one `readstate.mark_read` with the threads' heads.
- **Live:** a reply's head reaches the thread's followers (`channel_head_advanced`, §9.32), and a follow change their other sessions (`channel_member_updated`), so the inbox stays current without polling.
- **Cost:** a fixed number of reads whatever the number of follows; the sorting is in memory over the person's follows, which the unread count reads in full anyway (fine to tens of thousands; a stored order pays off only with a stored per-follow unread flag, docs/SERVER-WORK.md). Rate class `conversation`.

### 9.34 Forums (slice 9.5)

A forum channel is a grid of posts: title, author, tags, a preview, replies, 👍 votes and last activity, sorted four ways and filtered by tag. Each post is a thread of the forum (§9.32): `kind = 'thread'`, `parent_id` the forum, titled in `channels.name`, with no root message (its first message is the thread's own first). Code: `apps/kizuna/src/workspaces/forums.rs`, `apps/kizuna/src/workspaces/forum_posts.rs`, `apps/kizuna/src/workspaces/send.rs` (new posts), `modules/conversation/src/forums.rs`, `modules/messaging/src/threads.rs` (first messages and votes), `apps/kizuna/src/gateway/commands_forums.rs`. Contracts: `contracts/conversation/proto/kizuna/conversation/v1/forums.proto`, `NewForumPost` in `contracts/messaging/proto/kizuna/messaging/v1/messages.proto`.

- **Making a forum:** `conversation.create_channel` with kind forum (the server's `CREATABLE_KINDS`; the apps offer it too, `OFFERED_KINDS`, since their forum screens went live: S16, offered in Create channel 2026-12-18).
- **A post** is `messaging.send_message` to the forum with `new_post` (title 1–100 characters, at most 5 of the forum's tags): in the send's one transaction, with the forum's row locked for share, it makes the post's thread (tags, the author following it, the `parent` relationship in the authz outbox) and writes the message first in it, once per idempotency key. `MessageSent.channel_id` says where the message went (the post). A send to a forum without `new_post` is refused (START_A_POST), `new_post` anywhere else too (NOT_A_FORUM); a forum takes no scheduled messages (7.5; START_A_POST when scheduling). Replies are sends to the post, as to any thread.
- **Permissions inherit** as for every thread (SpiceDB `parent`): a post is seen, posted in and moderated as its forum is.
- **Tags** (`conversation.set_forum_tags`, manage on the forum): the whole list in order, at most 20, names 1–32 characters and unique whatever their case, an optional emoji; one transaction with the forum's row locked; a tag left out is deleted and comes off its posts (`ON DELETE CASCADE`). The same list again tells nobody.
- **Changing a post** (`conversation.update_forum_post`): the title and tags by its author or whoever manages the forum; the pin (`pinned_at`) only by the latter. The catalog first put the pin in `update_channel`; a post's own command keeps who may do what in one place.
- **The grid** (`conversation.fetch_forum_posts`, needs see): the forum's posts (with the tag filter: those with any of the tags, through `thread_tags_by_tag`) with their tags, the posts' heads (stored summaries: replies, last activity, the last 3 repliers), the first messages (opened in one batch, for the preview) and their 👍 counts from `reaction_summary` (no vote store), and which the caller follows. Ordered pinned first, then the sort's value (last activity, newest, replies or votes), then the newest id, all descending; a page of 30 by default (at most 100) after an opaque cursor of those three, so ties keep their place across pages. Each post stores its sort keys (docs/03 §5.4), so a page is read from its sort's keyset index and only the page's heads, first messages and votes are read.
- **Told:** a new post's `conversation.thread_created` (the post as the grid shows it) to the forum's subscribers who can see it, before the post's own events; `forum_post_updated` and `forum_tags_updated` likewise, the caller's sessions included. A reply's `thread_updated` reaches the forum as for any thread.
- **Cost:** a post adds a few statements to the send (the forum's lock, the thread row, its tags, the follow, the outbox row); the grid is a fixed number of reads of the page's rows only, whatever the number of posts (each post stores its sort keys; the page comes from its sort's keyset index); keeping the keys adds one primary-key update to each message written or deleted and to each 👍 on a post's first message. Rate classes `send` for posts and `conversation` for the rest.

### 9.35 Roles: the editor, the order, who can do what (slice 10.1)

Settings → Roles. Code: `apps/kizuna/src/workspaces/roles.rs` (making, changing, ordering, deleting), `role_grants.rs` (grants, who holds which), `modules/access/src/store_roles.rs`, `apps/kizuna/src/gateway/commands_roles.rs`. Contract: `contracts/access/proto/kizuna/access/v1/role_editor.proto` (and `roles.proto` for the read).

- **Roles are groups of people** (Zanzibar-native, docs/03 §5.3): what a role may do is its grants (`access.grant` / `access.revoke`, one matrix checkbox each; also a capability shared with one person, for good or until a time, at most a year away), each written to SpiceDB through the authz outbox in the change's transaction. Who holds a role is `access.set_member_roles` (the whole set: those not named go; each for good or until a time).
- **Who may:** a member with `manage_roles` (decision cache). **The order stays in application code** (`access.roles.position`, never a relationship): nobody changes a role at or above their own most senior one (`ROLE_ABOVE`), nor grants to or changes the roles of someone at or above them (`PERSON_ABOVE`; changing one's own roles below one's own is allowed); the owner, a person, is above every role. Nobody shares a capability they don't have (`NOT_YOURS_TO_SHARE`).
- **Making one** (`create_role`): it lands just above the base role (every other role moves up one, the workspace's roles locked meanwhile), so it is below whoever made it; a member with no role of their own can't (`NO_ROLE_OF_YOUR_OWN`). At most 250 roles. **Ordering** (`reorder_roles`) names every role but the base role, most senior first; positions become n…1; the roles at or above the caller's must stay first, in their order. **Deleting** takes who holds it, its grants and its channel access in one transaction (the revocations deny at once). The base role ("Member", everyone's) keeps its name and place, can't be given or deleted (`BASE_ROLE_FIXED`); its grants change like any role's.
- **Read:** `access.fetch_roles` gives every role with `member_count` (a grouped count of live holds on the primary key; not stored, since roles held for a while end without a write; the base role's is the workspace's members), every grant in force, and `my_position` (the owner: `i32::MAX`), so the editor disables what the caller can't change.
- **Told:** every member hears `access.role_created` / `role_updated` (a reorder sends one per role that moved) / `role_deleted`, `role_assigned` / `role_unassigned` (the member's whole set), `grant_set` / `grant_removed`; not the session that asked, and nobody when nothing changed.
- **Caches:** revocations (a grant or role taken, a role deleted) deny at commit, before SpiceDB has them; a role's revocation denies everyone in the workspace until the relay has it (milliseconds; docs/03 §5.3 step 2). Grants count once the relay has written them, and Watch moves the decision cache (§12.6).
- **Audit:** the workspace audit log arrives with 10.5; until then each change is logged (`role created`, `grant set`, …).
- **Not built:** the default Guest role the catalog mentions (guests are their own later slice, workspace kinds Q7; a Guest role can't limit anyone while every member holds the base role).
- **Cost:** a few statements per change; one push per member. Rate class `access`.

### 9.36 Channel access: see, post, manage; mutes (slice 10.2)

A channel's Access tab and muting. Code: `apps/kizuna/src/workspaces/channel_access.rs` (the editor and its read), `channel_mutes.rs`, `modules/access/src/store_access.rs`, `apps/kizuna/src/gateway/commands_channel_access.rs`. Contract: `contracts/access/proto/kizuna/access/v1/channel_access.proto`. It extends 5.2's minimal list (§9.25) rather than adding a second one.

- **The list** (`access.set_channel_access` / `remove_channel_access`): a person (an active member) or a role (the workspace's) at a level, see, post or manage, for good or until a time (at most a year away). One level per person or role: setting one replaces the rules it no longer wants, in one transaction with its outbox changes. Public channels are edited too (5.2 refused them): the base role seeing a channel is what makes it public, so taking it off makes the channel private, and the reply says which it now is (`is_private`). Needs `manage` on the channel; a channel the caller can't see is "no such channel". With `only_add` (Add people in the app, G66) someone already on the list keeps the level and end they have: sent twice, or from a list gone stale, it never lowers a manager.
- **Announcement channels** (G152, 2026-12-23): a channel of the kind Announcement is an ordinary channel whose first list has no posters but its maker. Made public, the base role sees it, and every role or person with `manage_messages` (Admin and Moderator, by default) posts, for as long as that right was given (one that has ended gives nothing); made private, its maker manages it and its first people see it. The list is edited as any other's. Posting is checked where every send is checked (`post` in SpiceDB), so an app that shows the composer by mistake is refused; everyone who sees it reacts. Those who hear of a new one (`conversation.channel_created`) are each told whether they themselves may post (`can_post`, one query for the whole audience: `apps/kizuna/src/workspaces/announcements.rs`).
- **The read** (`access.fetch_channel_access`): its entries (roles first by position, then people) with their ends, and the mutes in force, for those who manage or may mute there (`NO_SEE_ACCESS` otherwise).
- **Mutes** (`access.mute_member` / `unmute_member`): for an hour, a day or a week, with an optional reason (at most 512 characters); the person still sees and reads, but can't post or react. Needs `mute` in the channel (its managers, or those who see it and may time members out). The order applies (docs/03 §5.3): only someone whose most senior role is below the caller's, never the owner or oneself; the owner may mute anyone else (`MUTE_ABOVE`). A mute is a row of `access.channel_mutes` and an expiring `muted` relationship, so it ends on its own. Unmuting someone not muted changes nothing.
- **Caches:** taking away (an entry removed or lowered, an entry with an end, a mute) denies at once, before SpiceDB has it: a role's denies everyone in the workspace until the relay has it, a person's that person, so a muted person sees nothing there for the milliseconds before the relay writes the mute. Adding counts once the relay has it; Watch moves the decision cache.
- **Told:** a person whose access changed hears it on all their sessions (someone new to a private channel `conversation.channel_created`, otherwise `access.channel_access_set` / `channel_access_removed`); a role's change reaches the caller's other sessions (its holders learn through 10.3's `access.permissions_changed`). A mute or unmute reaches the person and the caller's other sessions (`access.member_muted` / `member_unmuted`). Nothing changed: nobody is told.
- **The spec check:** a property test (`channel_access_property_tests.rs`, fixed seeds, 3 runs of 20 random changes: entries for roles and people at every level, with and without ends, mutes, roles held, grants) compares about 17,000 answers of the decision cache, through Postgres, the outbox, the relay and `spicedb serve-testing`, with `kizuna_contract_authz::model` read from the tables: before the relay nothing is allowed that the spec forbids; after it every answer is the spec's. It found that a change with no relationship changes still numbered the outbox head, which then waited for the relay for good; `outbox::record` now writes nothing for no changes.
- **Audit:** the workspace audit log arrives with 10.5; until then each change is logged (`channel access set`, `member muted`, …).
- **Cost:** a few statements per change; one push per person told. Rate class `access`.

### 9.37 Effective permissions and enforcement everywhere (slice 10.3)

Controls the person can't use are hidden or disabled, saying why. Code: `apps/kizuna/src/workspaces/permissions.rs`, `apps/kizuna/src/gateway/commands_permissions.rs`, `modules/access/src/live.rs` (settling), `store_access.rs` (`sanctions`). Contract: `contracts/access/proto/kizuna/access/v1/permissions.proto`.

- **The read** (`access.fetch_effective_permissions`, a member): the caller's capabilities in the workspace and, for every channel they can see, its permissions, from the decision cache (SpiceDB's answers, revocations applied at once), with each one they lack and why: `timed_out` (everything but seeing and reading), `muted` in the channel (posting, reacting, pinning, @everyone) with `until_ms`, or `not_granted`. Also `owner` and `my_position` (whom they can act on). The words are the contract's `permissions::explain`, so the apps never work permissions or reasons out themselves. Cost: one decision for the workspace and one per channel (the sidebar's, usually cached), the position, and two indexed reads for a timeout and mutes in force.
- **The hint** (`access.permissions_changed {workspace_id}`): to whoever a change may have changed things for, on all their sessions: a grant or a role given or taken (a role's: everyone in the workspace; a person's: them), a role deleted or reordered (everyone), channel access (the person, or everyone for a role), a mute and a kick (the person); from 10.4 a ban, a timeout (the person) and an ownership transfer (both). The apps fetch again. It waits, off the command's path, until the relay has written that workspace's changes to SpiceDB (`Access::settled`: the last change committed here against the last applied, woken by the relay), at most 2 s, so the fetch sees the change; a grant then counts too, not only a revocation.
- **Enforcement everywhere** (audit 2026-12-07): every gateway command that reads or changes a workspace's or a channel's data checks the decision cache first, before any write: channels through `visible_channel` (view) and the permission the action needs (post, react, manage, mute, manage messages), the workspace through its capability (manage invites, roles, channels, workspace, kick, create channels). Membership alone (directory) is the deliberate check for what every member may see: the member list, roles and grants (`fetch_members`, `fetch_roles`), profiles and presence of co-members, opening DMs; DMs and group DMs check their participants; the caller's own data (sessions, preferences, drafts, notifications, read state) is theirs. An invite code is its own credential (with the ban check).
- **The fuzz** (`permission_fuzz_tests.rs`, fixed seeds, 2 runs of 60 commands): random people (the owner, a Moderator, an Admin, members, someone outside, whoever gets kicked) send 17 kinds of command (send, react, delete, history, topic, channel access, mute, the access list, invite, create channel, create role, grant, kick, update workspace, typing, effective permissions) through the server's paths against `spicedb serve-testing`, while roles, grants, timeouts and mutes change under them. Whenever the spec (`kizuna_contract_authz::model` read from the tables) forbids a command, it must be refused; it never succeeded. At every settle point each member's effective permissions equal the spec's. Checked to catch a removed check (the manage check of the access editor, taken out for a run, failed it at once).
- **Audit:** every change here is in the workspace audit log (10.5, §9.39), written in its transaction.

### 9.38 Moderation: bans, timeouts, slow mode, automod (slice 10.4)

Opening communities to strangers needs moderation first (workspace kinds §6). Code: `apps/kizuna/src/workspaces/moderation.rs` (bans, timeouts), `automod.rs` (slow mode and automod on the send path, the rules), `held.rs` (held messages), `apps/kizuna/src/gateway/commands_moderation.rs`; `modules/access/src/store_moderation.rs`, `modules/messaging/src/moderation.rs`. Contracts: `contracts/access/proto/kizuna/access/v1/moderation.proto`, `contracts/messaging/proto/kizuna/messaging/v1/held.proto`; slow mode on `UpdateChannel` / `Channel` / `ChannelDetails` / `MessageSent`.

- **Who on whom:** `ban_members` or `timeout_members`, and the caller's most senior role above the other's (the owner may act on anyone else); never the owner, never oneself (`SANCTION_ABOVE`). The same order rule as kicks and mutes, in application code.
- **A ban** (`access.ban_member`, permanent until lifted) is one transaction: the membership ends (departure `banned`), the ban row and its relationship, the person's roles, grants and channel access, their joined and hidden channels, and their messages in the workspace's channels within the chosen window (none, an hour, a day, a week; at most 1,000, deleted as a moderator's delete is: tombstones, files, inbox items, mention counts), with the authz outbox. It is denied at once in this node's decision cache. Their sessions hear `directory.member_left` (banned) and drop the workspace; the deletes reach their channels; presence watches between them and people they no longer share a workspace with end; `access.permissions_changed` follows. Banned already: nothing changes. An invite then answers `BANNED` (4.2). `access.unban_member` keeps the ban in the history; what it deleted stays deleted. `access.fetch_bans` pages the bans newest first (with names: the banned share no workspace with the moderator any more) and lists every timeout in force.
- **A timeout** (`access.timeout_member`: 60 s, 5 min, 1 h, 1 day, 1 week) replaces one in force; an expiring `timed_out` relationship ends it by itself, `access.end_timeout` early. A timed-out sender is told `TIMED_OUT`; the member list shows `timed_out_until_ms` to those who may time people out. The person hears it, and `permissions_changed`.
- **Slow mode** (`conversation.update_channel` `slowmode_seconds`: off, 5, 10, 30 s, 1, 5, 15 min, 1 h; manage or `manage_messages` on the channel): kept on the channel (a thread follows its parent's) and cached with its place, forgotten on change. A sender without manage or `manage_messages` there is refused `RATE_LIMITED` with `retry_after_ms` while their last message there (one read on `messages_by_author`: ids are UUIDv7, so an id bound is a time bound) is too recent; a send that passes answers `next_post_at_ms`, and so does `fetch_channel_details`, so the countdown is right after a restart. The check runs again inside the send's transaction under a transaction-scoped advisory lock on the person in the channel (follow-up 2026-12-08), so of two sends at the same instant the second waits for the first's commit, sees its message and is refused.
- **Automod** (`access.fetch_automod_rules` for `manage_workspace` or `manage_messages`, `access.update_automod` for `manage_workspace`): a stored row (`access.automod_rules`), else the kind's defaults (a community blocks links from members of less than 10 minutes, owner decision Q4; a team has none), cached a minute per workspace and forgotten on change. On send, for those without manage or `manage_messages` in the channel (DMs aren't screened): a link (`http://`, `https://`, `www.`, `name.tld/…`) from someone who joined less than `new_member_minutes` ago is refused `NO_LINKS_YET`; a listed word (whole words, ignoring case; at most 200) holds the message.
- **Held messages:** sealed with the author's key under their own AAD (`held` ‖ id ‖ channel ‖ author ‖ key) in `access.held_messages`; the author's reply says `held`, and nobody else hears. `messaging.fetch_held_messages` (manage_messages) lists a workspace's pending ones oldest first, only in channels the moderator sees, opened. `messaging.review_held_message`: approving posts it as its author through the send path (post asked again, not screened again) in the transaction that marks it approved, so two moderators approving at once post it once; rejecting drops its words and keeps the decision. `messaging.held_message_updated` reaches the author and the moderator's other sessions. A new forum post (9.5) or a scheduled message (7.5) with a listed word is refused (`BLOCKED`), not held: a held message carries neither a post's title and tags nor a schedule. A forum's slow mode paces replies in each post (posts follow the forum's setting), not the making of posts.
- **Also (security follow-ups):** ownership transfer tells both people `permissions_changed`; only callers with `manage_invites` learn who holds an invite in `search_people`; nobody but the owner changes the channel access of the owner or of someone or a role more senior than they are (`ACCESS_ABOVE`); drafts of conversations someone can no longer see aren't listed or served.
- **Not yet:** reports to moderators (no screen shows them), a live push of new held messages to moderators (they fetch the queue), idempotency keys for a held send (a retry holds it again), the cluster: slow mode, automod rules and places are cached per node (up to a minute and 10 minutes). Moderation actions reach the audit log in 10.5.

### 9.39 The workspace audit log (slice 10.5)

What admins and moderators did in a workspace, for those who may look (`view_audit_log`: Admins and Moderators by default). Code: `apps/kizuna/src/workspaces/audit_log.rs` (writing and reading), `modules/audit/src/read_workspace.rs` (the query), the contract's closed list in `contracts/audit/src/lib.rs` (`WORKSPACE_ACTIONS`).

- **Written in the change's transaction:** each admin action builds its entry (the action; its target, a person, role, channel or the workspace, with the target's name as it is then; the fields it changed, before → after; the reason given) and writes it with `Audit::record` in the transaction that makes the change, before the commit. The change and its entry commit together or not at all; a change that changes nothing (the same name again, a revoke of nothing) writes none. Access's writes gained `_in` forms (`add_role_in`, `update_role_in`, `reorder_roles_in`, `delete_role_in`, `grant_in`, `revoke_in`, `set_member_roles_in`, `mute_in`, `unmute_in`) so the app holds the transaction; the old forms wrap them. Actions: roles made, changed, reordered and deleted; permissions granted and revoked; a member's roles; channel access set and removed; mutes and unmutes; kicks; bans, unbans, timeouts and timeouts ended; workspace settings and ownership transfers; channel renames and topics, slow mode, archiving; automod rules (the word list by its length only). Since 2026-12-08 also: channels made (`channel.created`: name, kind, private), invites made and revoked (`invite.created` with max uses and expiry, `invite.revoked`; labelled by the code's last four characters, never the whole code, so reading the log doesn't let anyone join), a moderator deleting someone else's message (`message.deleted`: the author, the channel; deleting your own isn't logged), and held-message reviews (`held_message.reviewed`: the author, the channel, approved or rejected, the reason; an approval's entry is written in the send that posts it). There is no channel deletion: archiving is logged. Values are plain strings (times in Unix ms, colours `#rrggbb`, levels and capabilities by name); the client words them.
- **Read** (`audit.fetch_audit_events` with `workspace_id`; the rate class `audit`): `view_audit_log` there (decision cache; else `NO_AUDIT_LOG`, the same for a stranger), newest first, by actor, by actions (each one of the list, at most 32; else `UNKNOWN_ACTION`), from and until a time (`BAD_RANGE` for one that ends before it starts), up to 100 a page with the total (to 10,000). Pages follow `audit_by_ws (workspace_id, occurred_at DESC)`: ordered by the time then the id and cut after the page before's last entry, found by its id within its millisecond (one partition), so entries in the same millisecond are neither skipped nor repeated. All of a workspace's log is read (not only 90 days); the actor filter reads the same index.
- **Verified as read:** each entry's fields are hashed again after its `prev_hash`, which must be the stored hash of the entry before it in its chain (the zero hash for a chain's first): `AuditEvent.chain_verified`. An entry changed after it was written, or one before it changed or removed, reads unverified (and the server logs an error). That is one indexed probe per entry (`audit_chain (stream, chain_seq)`), not a walk; `kizuna audit verify` still walks every chain end to end.
- **Export:** the app pages through with the same filters and writes the file itself (no export endpoint; a page is at most 100).
- **Live** (follow-up 2026-12-08; `apps/kizuna/src/audit_live.rs`): a connection's last allowed `audit.fetch_audit_events` naming a workspace is the log it has open (reading one's own activity closes it). Every second each node reads the 16 chain heads (`audit.chain_heads`); when they moved and someone here has a log open, the entries written since in the watched workspaces are read in one query on `audit_chain (stream, chain_seq)` (the last hour's partitions only), each watcher's `view_audit_log` is asked again (decision cache), and then each entry goes to the connections with that log open as `audit.event_recorded`, oldest first. A chain is written one entry at a time under its head's lock, so everything up to a head is committed and nothing appears below it later: no entry is missed or sent twice, whichever node wrote it. More than 500 new entries in a second: the rest are left for the next fetch (logged).
- **Not yet:** before-values of a workspace's settings are read just before its transaction.

### 9.40 Rules screening (slice 10.6)

A newcomer to a community reads its rules and agrees before they can talk there (workspace kinds §6: Discord's main defence for open servers). Code: `apps/kizuna/src/workspaces/screening.rs`, `apps/kizuna/src/gateway/commands_screening.rs`; `modules/access/src/store_screening.rs` (migration access `0004_rules_screening.sql`). Contract: `contracts/access/proto/kizuna/access/v1/screening.proto`.

- **Who is asked:** someone joining a workspace that screens (stored setting, else the kind's default: a community screens, a team doesn't), in the join's transaction: their `access.rules_agreements` row and the `awaiting_rules` relationship, with the join's authz outbox. Never the owner. Leaving, a kick or a ban drops the row (`forget_member_in`), so joining again asks again.
- **What waiting takes:** the schema subtracts `workspace->awaiting_rules` from a channel's `post` and `react` (and so pin and @everyone), as a timeout does: they still see and read everything they could. A send is refused `AGREE_FIRST`, a reaction `CANNOT_REACT`, and effective permissions say `rules_not_agreed`. Opening a DM or group DM counts only workspaces where the caller isn't waiting (`co_members_except`): shared only there is `AGREE_BEFORE_DM`. Managers and DMs already open aren't affected.
- **Agreeing** (`access.agree_to_rules`): one transaction marks the row and deletes the relationship (a revocation in the outbox's terms, so this node's decisions are forgotten at once); they can post as soon as access has it, and hear `access.permissions_changed`. Agreed already, or never asked: unchanged.
- **The setting** (`access.fetch_rules_screening` for members, with their own `awaiting` and `agreed_at_ms`; `access.update_rules_screening` for `manage_workspace`): turning it on asks those who join from then on (members already there aren't asked); turning it off lets in those still waiting (their rows and relationships go in the same transaction; they hear `permissions_changed`). The rules channel is the one chosen (a channel of the workspace everyone sees, else `BAD_RULES_CHANNEL`) while it exists, else the channel named `rules` that the community template makes. Changes are in the workspace's audit log (`rules_screening.updated`).
- **Member details:** `Member.awaiting_rules` and `rules_agreed_at_ms` ("Agreed to the rules") for callers with `kick_members` or `timeout_members`.
- **Reconcile** compares `awaiting_rules` with the rows still waiting, as it does bans and timeouts.
- **Not yet:** the desktop screens (the step after joining, the setting); onboarding questions; a reminder to newcomers who never agree.

### 9.41 Discover and open join (slice 4.8)

Strangers find a public community and join it without an invite, after which rules screening (§9.40) holds them until they agree (workspace kinds §6). Code: `apps/kizuna/src/workspaces/discover.rs`, `apps/kizuna/src/gateway/commands_discover.rs`, `apps/kizuna/src/gateway/joins.rs`; `modules/directory/src/discover.rs` (migration directory `0003_discover.sql`). Contract: `contracts/directory/proto/kizuna/directory/v1/discover.proto`.

- **Listed** means: a community, not deleted, public (its stored visibility), with a description, rules screening on (access's setting; a community with no stored row screens), at least `[directory] discover_min_age_hours` old (default 24) and `discover_min_members` big (default 1), and not hidden by a server admin. Everything else answers `NOT_LISTED`, so a private community looks the same as none.
- **Discover** (`directory.discover_workspaces`): one query on `directory.workspaces` (partial index `workspaces_discover (member_count DESC, id)` over communities not deleted and not hidden), most members first, offset pages (24 by default, at most 50) with the total; a search (at most 64 characters) matches the name or description anywhere, ignoring case, and lists the best matches first (the name starts with it, then a word of the name does, then the name has it, then only the description does), then most members. The communities with screening turned off come from access as a list left out by the query. `joined` marks the caller's own.
- **Preview** (`directory.preview_workspace`): the card and the names of the channels everyone there sees (at most 50). No messages before joining.
- **Joining** (`directory.join_workspace`, once per idempotency key): directory checks the listing rules again in the join's transaction (`join_listed_in`), then the app does what accepting an invite does, through one shared tail (`Workspaces::welcome`): refused when banned (rolled back), a team's default channels, the rules screening ask, the relationships through the outbox, `member.joined` in the workspace's audit log with how they came in (`via`: discover or invite), and "joined" in #general. The gateway answers both the same way (the joiner's other sessions hear `member_joined`, #general moves on).
- **Join limits:** per account (10 an hour, 5 at once) and per address (30 an hour, 10 at once), in memory on each node, before anything runs (`JOINING_TOO_FAST` with `retry_after_ms`); the session's own `directory.` command class applies first.
- **Visibility** (`UpdateWorkspace.visibility`): only the owner switches a community between public and private; a team stays private. In the audit log.
- **Category and language** (follow-up, owner decision 2026-12-08; `apps/kizuna/src/workspaces/listing.rs`, `contracts/directory/src/category.rs`, migration directory `0005_categories.sql`): a community's owner sets one **category** from a fixed list (`Category`: Gaming, Technology, Education, Science, Art & Design, Music, Entertainment, Sports, Business, Community, Other; unspecified clears it) and one **primary language**, a BCP 47 tag `language[-Script][-REGION][-variant…]` (at most 35 characters; extensions and private use refused, `BAD_LANGUAGE`), kept in its canonical case (`pt-BR`, `zh-Hant`; empty clears it), through `UpdateWorkspace.category` / `.language` (fields 12 and 13). Only a community's owner changes them (`LISTING_OWNER_ONLY`; the same values aren't a change, so an admin's save goes through); a team has neither (`COMMUNITIES_ONLY`). Stored in `directory.workspaces.settings` (`category`, `language`), on `Workspace` (16, 17) and on the Discover card (`Discovered` 8, 9), and in the audit log (`workspace.updated`: `category` by its label, `language`). **Discover filters** by them (`DiscoverWorkspaces.category` 4, `.language` 5; unspecified / empty: any; the language checked and matched exactly in its canonical case, so `pt` doesn't find `pt-BR`), in the same single query, each filter with its own partial index (`workspaces_discover_category` / `_language`: the tag, then most members). **Ranking by activity stays out** (owner decision): there is no per-workspace activity signal; Discover stays best text match, then most members.
- **Hiding** (`directory.set_discover_hidden`, a server admin by id): `directory.workspaces.discover_hidden_at` / `_by`; hidden communities are neither listed nor joinable (invites still work). In the workspace's audit log when it changed. **The hidden list** (`directory.fetch_discover_hidden`, a server admin; follow-up, `apps/kizuna/src/workspaces/discover_hidden.rs`): every community hidden and not deleted, the most recently hidden first, each with its card, when and by whom (the admin's id), keyset pages after the last one's `(hidden_at_ms, id)`; partial index `workspaces_discover_hidden` (directory migration 0004).
- **Not yet:** the desktop screens (Discover with its category and language filters, the preview, the Public/Private switch and the category and language fields, the admin's hide and hidden list); cluster-wide join limits.

### 9.42 Previews (slice 11.2)

Owner decision 2026-12-07: the **sender's app makes the preview**; the server never decodes a file and runs no thumbnailer (no ffmpeg, no image decoder: nothing that parses untrusted media runs on the server). Contract: `contracts/media` `media.proto` (the preview format is there) and `messages.proto` (`Attachment.preview`, `duration_ms`, `blurhash`). Code: `modules/media` (`previews.rs`, `check.rs` `preview_fits`, migration `0003_previews.sql`), `apps/kizuna/src/workspaces/previews.rs`, the upload hook in `transfer.rs`. Table in docs/03 §5.7.

- **What a preview is:** a PNG, JPEG or WebP of at most 256 KiB and 640 px a side (its longer side at least 32 px, or the original's if smaller), the original's shape either way round (a photo turned by its EXIF orientation) within a pixel of rounding, without metadata: an image's thumbnail or a video's poster frame. It is a **small file of its own**: a `media.attachments` row with `preview_of` set, stored, sealed and served exactly as any file (11.1), under its own id (so its chunks' AAD binds it, not the original).
- **Begin** (`media.begin_preview`): only the uploader's own original, `ready`, unsent, an image or a video, with no stored preview (`CANNOT_PREVIEW`, one answer). What the server can't read without decoding comes with it and is checked by shape only: a video's width and height (an image's come from its header and win), a length up to 24 h, a well-formed BlurHash (base 83, as long as its first character says; `BAD_PREVIEW`). In one transaction the original is checked again under its write (`ready_for_preview_in`), those go on it, an earlier preview still uploading is superseded (`failed`), and the preview's row is begun as a file's (`begin_file`, the same data key, a one-time upload token).
- **Upload:** the file endpoint, unchanged for the app (`POST /v1/media/uploads/{preview id}`). After the bytes stream in (sniffed, hashed, scanned, sealed, written) and before the object is finished, the preview must fit (`preview_fits`): its sniffed type, its size from its first chunk's header (`imagesize`, no decode), the original's shape. A misfit aborts the write, marks it `failed` and answers `not_allowed` (`BAD_PREVIEW`): nothing is kept. Stored (`preview_stored`, one transaction): the original points at it (`preview_id`, first one wins; a loser is `deleted` and swept), and if the message was sent meanwhile it joins it.
- **Sent and read:** the send puts the original on its message and its stored preview with it (a preview is never attached by itself: `NOT_READY`). Every read that shows files (history, deltas, pins, saved, search later) reads the original with its preview in the same statement (`LEFT JOIN` on `preview_id`): `Attachment.preview {id, content_type, width, height}`, `duration_ms`, `blurhash`. Its bytes come through `media.authorize_downloads` like any file's: whoever may see the channel. A file without a stored preview has none: the app shows "preview unavailable" (or the BlurHash).
- **Goes with its file:** cancelling the original deletes its previews in the same statement; deleting the message marks them `deleted` with its files (7.1); unsent previews are swept with unsent files after a day.
- **Not done here:** Range requests (for video seeking) wait for the desktop player; `media.attachment_updated` (a preview arriving after the send, live) isn't sent: the message shows it on its next read.

### 9.43 Link cards (slice 11.3)

Owner decision 2026-12-07: the **server fetches** a message's links' pages, through an isolated fetcher with an SSRF guard, and reads only their head; cards carry **no image** (the mock shows none). Contract: `contracts/messaging` `messages.proto` (`Message.link_cards`, `LinkCard`), `link_cards.proto` (`LinkCardsUpdated`), `link_cards.rs` (which links: `links`); `directory` `Workspace.link_cards_off`. Code: `apps/kizuna/src/link_cards/` (`guard.rs`, `fetch.rs`, `page.rs`, the cache), `apps/kizuna/src/workspaces/link_cards.rs` (the job), `modules/messaging/src/link_cards.rs` (migration `0013_link_cards.sql`). Table in docs/03 §5.5.

- **Which links:** a body's `http`/`https` links in order, each once, at most 3 (a formatted body's link marks and links written in its text; never in code or a spoiler; at most 2048 characters).
- **When:** the send's (or edit's) transaction enqueues a durable job (`messaging.link_cards`, its own `links` queue, 2 at once per node, 3 attempts, 60 s) when the body has links, or the edited message had cards; its args are the ids only (a link is message content: never in a job, never logged). The job reads the message as it is **now**, so repeated, late or concurrent runs agree: deleted, gone, unreadable or in a workspace whose admins turned cards off (`UpdateWorkspace.link_cards_off`, needs `manage_workspace`), it fetches nothing and takes any cards away.
- **The fetcher** (`Fetcher`, reqwest with rustls): only `http`/`https` on ports 80 and 443, no user info; the name is resolved first by a resolver that keeps only public addresses (`guard::public`: refuses unspecified, loopback, private, CGNAT, link-local with 169.254.169.254, benchmarking, documentation, multicast, reserved and broadcast for IPv4; for IPv6 only global unicast 2000::/3 less documentation and 2001::/23, so loopback, unique-local (fd00:ec2::254), link-local and multicast are out; the IPv4 address inside mapped, NAT64 and 6to4 addresses is checked as IPv4); an address written in the link is checked the same before any connection. Redirects are followed by hand, at most 3, each hop checked again. No proxy, no cookies, 2 s to connect, 5 s in all, at most 512 KiB read and stopped at the head's end; only `text/html` or `application/xhtml+xml` with a 2xx answer. Done-check: `a_link_to_cloud_metadata_is_refused` (169.254.169.254, also as `::ffff:` and redirected to).
- **The page:** html5ever's tokenizer (no tree, no scripts), `<script>`/`<style>` read as raw text: `og:title`/`twitter:title` else `<title>` (no title: no card), `og:site_name` else the host, `og:description`/`twitter:description`/`description`; one line each, clipped to 100/200/400 characters. Cached per link in memory (moka, 4096 links, 1 h), a link with no card too.
- **Stored:** sealed with the message's key (AAD binds channel, message and key), in `messaging.link_cards` with flags bit5, the channel's next seq and a channel event of kind 8, one statement; nothing when the cards are as they were. A delete takes them (7.1).
- **Read and told:** every read opens them with the message in the page's key load (`Message.link_cards`); resync returns the message in `ChannelDelta.updated`. Live, `messaging.link_cards_updated` (`LinkCardsUpdated {channel_id, message_id, seq, cards}`, empty: taken away) goes to the channel's subscribers who may see it now, in the channel's order, never unread. DMs get cards too (there is no workspace switch).
- **Not done here:** card images (would go through the media path); a per-link cache shared across nodes (Valkey L2, 15.5).

### 9.44 Files in a channel (slice 11.4)

The right panel's files. Contract: `contracts/media` `media.proto` (`FetchChannelFiles`, `ChannelFile`, `ChannelFiles`, `FileKind`; `Attachment` now carries its `preview`, `duration_ms` and `blurhash` as a message's does). Code: `modules/media/src/listing.rs` (`Attachments::in_channel`), `apps/kizuna/src/workspaces/channel_files.rs`, the gateway's `commands_media.rs` (the `media` rate class).

- **`media.fetch_channel_files`** (needs `see`; `CANNOT_READ` otherwise, the same for a channel that isn't there): the channel's **sent, ready** files, newest first by id, a page of at most `FILES_PAGE_MAX` (50) with a cursor (`next_before_id`, empty at the end; one row more is read to know). A filter by the sniffed type: any, images, videos, audio, or other (everything else). Never a preview (it comes with its file), never an unsent file, never a thread's (a thread's files are in its own channel). One index range read (`attachments_by_channel`, `state = 'ready'`) with the preview joined, then the names opened in one key load.
- **Each file** comes with the message it came on (by id: the app opens it with an around-id history read, so no message bodies are read here), its sender (the uploader: only the sender's own files go on a message) and when it was sent (the message id's UUIDv7 time). A deleted message's files are `deleted` in its transaction, so a listed file's message is there.
- **Bytes** as any file's: `media.authorize_downloads` for the file and its preview.

### 9.45 Avatars and workspace icons (slice 11.5)

Pictures go up the file path. Contract: `contracts/media` `media.proto` (`BeginPicture`, `PictureKind`, the `PICTURE_*` limits), `identity` `profiles.proto` (`Profile.avatar_id`; `UpdateProfile.avatar_id` / `clear_avatar`), `directory` `workspaces.proto` (`Workspace.icon_id`; `UpdateWorkspace.icon_id` / `clear_icon`). Code: `modules/media` (`pictures.rs`, `check.rs` `picture_fits`, migration `0004_pictures.sql`), `apps/kizuna/src/workspaces/pictures.rs`, the upload hook in `transfer.rs`, `profiles.rs` and `overview.rs` for putting them on. Tables in docs/03 §5.2 and §5.7.

- **The app makes it:** cropped square, scaled down, without metadata: PNG, JPEG or WebP, at most 512 KiB, 32 to 512 px a side. The server never decodes it.
- **Begin** (`media.begin_picture`): a profile picture by anyone signed in, an icon by whoever may manage the workspace (`CANNOT_PICTURE` otherwise, the same for a workspace that isn't there). A `media.attachments` row with no channel and its kind in `picture` (the table holds a row to a channel or a picture, and an icon to its workspace), its name sealed as any file's with the uploader's key (a profile picture: their personal key; an icon: their key in the workspace).
- **Upload:** the file endpoint, unchanged; after the bytes stream in and before the object is finished, the header must show one of the types and a square within two pixels inside the sides (`picture_fits`, the preview check against a square): otherwise `not_allowed` (`BAD_PICTURE`) and nothing is kept.
- **Put on:** `identity.update_profile` with `avatar_id`, or `directory.update_workspace` with `icon_id` (or `clear_avatar` / `clear_icon`). One transaction: the profile or workspace row locked (its picture before read), the row changed, the new picture (the caller's own, ready, that kind; an icon of that workspace) marked `used_at`, the one it replaced `deleted`. Not such a picture: `BAD_AVATAR` / `BAD_ICON`, nothing changed. The change goes out as any profile or workspace change (`identity.profile_updated`, `directory.workspace_updated`), carrying the new id.
- **Kept and swept:** a used picture is never taken by the sweep of unsent files nor cancelled; an unused one goes after a day; a replaced or removed one is deleted at once and its bytes go with the sweep.
- **Read:** `media.authorize_downloads` grants a picture to its uploader always; once used, a profile picture to whoever may see the person's profile (shares a workspace with them), an icon to the workspace's members.
- **Not done here:** removing a picture when its person is erased or its workspace deleted (with 14.x and 4.8); the invite preview and Discover showing icons to non-members.

### 9.46 The quick switcher (slice 12.1)

⌘K: type part of a name to go to a channel, a DM or a person. The apps answer first from what they have loaded (the first result in well under 50 ms, no round trip); the server finds what they haven't loaded: a team's public channels the person hasn't joined, other workspaces' channels, older DMs, members past the first page. Code: `apps/kizuna/src/workspaces/channel_search.rs`, `modules/conversation/src/search.rs`, `apps/kizuna/src/gateway/commands_switcher.rs`. Contract: `contracts/conversation/proto/kizuna/conversation/v1/search.proto`, the matching rules in `contracts/conversation/src/search.rs`.

- **Channels** (`conversation.search_channels {query, workspace_id, limit}`): every workspace the caller is in, or the one named (a member only). Ranked by the contract's `search::rank`, the same for the server and any app: the name starts with the query, then a word of the name does ("ops" finds #dev-ops), then a word of the topic, then the name has it anywhere, then, for three letters or more, the name has its letters in order ("dvops" finds #dev-ops); ties by the shorter name, then the name. Case is ignored and a leading `#` dropped. A page of 20 by default, at most 50.
- **Only what the caller can see:** one statement reads the candidates (name or topic `LIKE` a pattern every match satisfies, names starting with the query first, at most 1,000), over those workspaces' rows of the sidebar's index (`channels_sidebar`, workspace first). The app ranks them and checks them best first, a page at a time, through the decision cache (fail closed) until the page is full, so a private channel's name never reaches someone who can't see it and a broad query costs a page of checks. Each match comes as the caller's channel list would carry it (one listing per workspace with a match): `joined` says whether it is in their sidebar, so the app opens it or offers to join.
- **DMs** are `conversation.fetch_dms` with a query (9.1): someone in it who matches as people do, and from 12.1 a group's own name, ranked as a channel's (`search::rank`). **People** are `directory.fetch_members` with a query (4.3): the start of the name, of a word of it or of the username; from three letters (spaces aside) also the name or username having it anywhere, then its letters in order ("jnsmth" finds Jane Smith), better matches first within each group (follow-up to 12.1, `modules/identity/src/store_find.rs`). Shorter queries match by starts only, so one or two letters don't list half a workspace. The apps send the three together.
- **Cost:** one statement and at most a page or two of cached checks per keystroke. No trigram index anywhere: a workspace's channels are a few hundred, read by the workspace index, and people are matched among a set the caller gives (the workspace's members, the person's DM partners; one statement on the primary key with `LIKE` filters). Only the server-wide "invite by username" search (4.7) stays by prefix: matching inside names across every account would need trigram indexes on profiles. Rate class `switcher` (5 a second, bursts of 20).

### 9.47 The event bus (slice 2.5)

Domain events written to the Postgres outbox in the transaction of their change, relayed to JetStream, read by durable consumers (ADRs 032, 033; docs/03 §5.12 and §9). The first producer and consumer are message search's (12.2). Code: `apps/kizuna/src/events/`, `modules/infra/src/outbox.rs` and `inbox.rs`, `contracts/events` (the `EventEnvelope`, subjects, streams).

- **Writing:** `Outbox::record_in` in the change's own transaction (a rolled-back change leaves no event), then `events::Wake::committed` after the commit so the relay sends it now rather than at its next poll (every second). Built 2026-12-08 (follow-up of 12.2): every commit that writes `messaging.*` events wakes it (send, scheduled and approved held sends, thread replies, edit, delete, a ban's deletes, pin, link cards, "joined", erasure). In process, as the authz relay and the job queue are woken, not by a `NOTIFY` trigger: a transaction that notifies holds Postgres's one notify lock through its commit, so every send would commit in single file, and a listener would hold a background connection. Waking this node is enough: the relay holds its turn only for a batch, so the woken one takes it, or tries again after 50 ms while another node's batch runs. A writer that forgets to wake is still relayed by the poll, as is an event held back by an older open transaction.
- **Relaying** (task `events.relay`): one relay at a time across nodes, holding the outbox's advisory lock for its reader while it works, as the authz relay does. It reads up to 500 events by commit visibility (`(txid, id)` after its cursor and below the oldest transaction still open, so a slow transaction's events are never skipped), publishes them in order, pipelined, each with `Nats-Msg-Id` = its event id, and moves its cursor only past the events JetStream acked. Killed anywhere, even between the acks and saving the cursor, the next run publishes those events again and JetStream drops them (10-minute duplicate window). An event whose subject no stream takes is a writer's bug: logged with its id, counted and skipped, so it never blocks the rest. Events every reader has passed are pruned.
- **Commit visibility is per database** (2026-12-08; was cluster-wide): a transaction left open in this database holds back events committed after it began (nothing is lost, the relay waits; the lag alert names it). One open in another database of the same server (dev's Postgres is shared) holds nothing back: the read's horizon passes over a running transaction only when `pg_stat_activity` (its exact `backend_xid` and another `datid`) or `pg_prepared_xacts` says it is another database's; anything unknown counts as ours. Why that skips nothing is in docs/03 §5.12.
- **Streams** are made, or brought up to date, at the relay's first run and after any failure: `EVT_IDENTITY`, `EVT_DIRECTORY`, `EVT_ACCESS`, `EVT_CONVERSATION` (30 days, 64 MiB), `EVT_MESSAGING` (`evt.messaging.p{0..63}.>`, 7 days, **1 GiB**), `EVT_MEDIA` (7 days, 64 MiB) and `DLQ` (`dlq.>`, 30 days); file storage, discard old, one replica. `EVT_MESSAGING` starts at 1 GiB, not docs/03's 8 GB: the deployed NATS has `max_file_store: 2GB`; raise both together from measured volume (search's watermark and catch-up job cover what retention drops). `AUDIT` and `OPS` come with their slices.
- **Consumers** (`Handler` run as a `Consumer`): durable pull consumers with explicit acks (30 s ack wait), so a restart of the node or of NATS carries on where it stopped. A failed event is retried after 1 s, doubling to a minute; at its 10th delivery it is copied to `dlq.{consumer}.{subject}` (consumer, subject and error in headers) and dropped, so one bad event never holds the rest back. A handler that finds something it needs down (from 12.2: `Failure::Unavailable`, the index or Postgres) puts the event and the rest of its batch back and pauses 5 s; JetStream's own delivery limit is off, so an outage never dead-letters events (one that later fails for its own sake goes to the DLQ at once if it was delivered 10 times already). Delivery is at least once: handlers record the event in `infra.inbox` (`Inbox::first_in`) in their own transaction, or write idempotently (a versioned document); the inbox is pruned after 7 days.
- **NATS down:** the server starts anyway (NATS is never a startup dependency); events stay in the outbox and the relay retries every second.
- **Ops:** `kizuna ops events` prints each outbox reader's lag, the streams, their consumers' pending events and then a live tail (subject, event id, type, size; never the payload). `kizuna dlq ls [--consumer]` lists dead letters; `kizuna dlq replay <seq…>` or `--all` publishes them again to the consumer that failed them alone (`rpl.{consumer}.{subject}`, kept by the original subject's stream and taken only by that consumer's filter; its handler sees the original subject; follow-up of 2.5, 2026-12-08) and removes them, each audited as `ops.dead_letter_replayed`. The **Events** dashboard (`deploy/openobserve/dashboards/events.json`) shows outbox lag, consumer pending, outcomes and dead letters; the `kizuna-events-relay-stuck` alert fires when events have waited over 10 minutes.
- **The envelope** (`kizuna-contract-events`) follows docs/03 §9.1 with two plain types, as contracts carry no protobuf well-known types: `occurred_at_ms` (int64, Unix ms) and `trace_parent` (the W3C `traceparent` text).
- **Tests** (Postgres and the local NATS on 4222, skipped without them): the relay stopped mid-batch (part published, then a run aborted) leaves every event in the streams exactly once and in order per channel, the cursor at the end and the outbox pruned; a second relay waits while one runs; a wake ends the relay's wait at once (its poll set to an hour), and one while another relay holds the turn retries within a second; each commit with events wakes it and one without doesn't (send, edit, pin, delete, "joined"; an invite doesn't); an open transaction holds back later events and nothing is skipped when it commits; one open in another database holds nothing back, while an older one of ours that writes its event after a younger one committed holds both until it commits, then both come in order; a poison event goes to the DLQ after 10 deliveries without holding the others back, and replays to its consumer alone (another consumer of the stream doesn't get it again); NATS restarted (its own `nats-server`, skipped without one) under a relay and a consumer: both resume and every event arrives once.

### 9.48 Message search (slice 12.2)

Search over the messages a person can read, in OpenSearch (docs/03 §5.8), fed by the event bus (§9.47). Code: `apps/kizuna/src/search/` (the `MessageIndex` port and its OpenSearch adapter), `apps/kizuna/src/workspaces/indexing.rs` (the indexer), `message_search.rs` (the command), `search_events.rs` (the event), `modules/access/src/viewable.rs`, and the query syntax and highlighting in `kizuna_contract_messaging::search` (shared with the apps).

- **Events:** every message posted (a send, a scheduled send, an approved held message, a system message, a thread reply also sent to the channel), edited, deleted (by its author or a moderator), pinned, unpinned or given link cards writes `messaging.message_changed` (`evt.messaging.p{n}.message_changed`; ids and the change's channel seq, never the words) to the outbox in the change's own transaction.
- **The indexer** (task `search.indexer`, durable consumer `search` on `EVT_MESSAGING`) reads the message as it is now from Postgres, opens it with its data key (as history does) and writes its document with the change's seq as an external version (an older write never replaces a newer one), or removes it for a deleted, unreadable or system message. So a repeated, late or reordered event does no harm. Thread messages are indexed under their parent channel with the thread's id. `has`: file (any attachment), image (an image attachment), link (link cards or a link in the words), pin.
- **What the index holds** (the conservative reading of docs/03 §5.8): the words are indexed (OpenSearch keeps their terms: the index is *Restricted*) but left out of `_source`, so OpenSearch never hands the text back; ids, the send time, what it has and whom it mentions. Words: the standard tokenizer, lower case, `asciifolding` (the stock image has no ICU plugin). One index, `kizuna-messages-v1` behind the alias `kizuna-messages`, made at the indexer's first run; one shard, no replica, no routing yet.
- **The query** (`messaging.search_messages`): words (each must match; a few typos allowed: 1 edit for 3–5 letters, 2 for 6 or more, the first letter right, `fuzziness: AUTO`; from 3 letters also the start of a longer word, `match_bool_prefix`, scored at half; each Han ideograph and hiragana is a word, as the standard tokenizer splits them, so highlights match what was found), `"phrases"`, `from:@username` / `from:me`, `in:#channel` (exact names among the caller's channels, in the workspace asked if any), `has:file|link|image|pin`, `before:` / `after:` (UTC days, the day named excluded). Best first by BM25 with a 30-day recency decay and a boost for the words as a phrase, then ×1.5 for a message in the caller's own channels (among those searched, at most 500: those they are a member of, `conversation.channel_members`, and those they have read, `readstate.read_states`, since a community's channels need no joining) and ×1.25 for one by someone they have DMs with (at most 200), as `function_score` weights (follow-up of 12.2, 2026-12-08: no plugin, no mapping change, no reindex; three indexed reads per search with words; if they fail the search goes on unranked); filters alone sort newest first. Pages by offset up to 500 results.
- **Only what the caller can read:** the index is asked only for the channels SpiceDB's `LookupResources(channel, view, user)` lists for the caller (`Access::viewable_channels`, cached per person for 30 s and dropped when Watch says anything may have changed, then read at least as fresh as the revision Watch reported; dropped for one person when they make a channel, are given one, join one or join a workspace, their next read waiting up to 2 s for the relay and reading at least as fresh as that change: follow-up of 12.2, 2026-12-08) and the caller's DMs and group DMs from conversation's membership (`dms_of`, also read for ranking; follow-up of 12.2, 2026-12-08: SpiceDB lists them through `participant` too, this keeps them in search whatever the lookup's state), narrowed by `in:` (`in:#name` also matches the caller's group DMs of that name; `in:@username` is their DM with that person). Each hit must be in a channel asked for, is checked again through the decision cache (fail closed: a revocation denies at once, before the cached list knows) and read from Postgres (a deleted message drops out), then opened. The 12.2 property test runs seeded random workspaces through an index that ignores the channel filter and one that keeps it: no result is ever in a channel the searcher can't view, and with the filter every message they can view is found.
- **Snippets** are made here from the decrypted message: about 200 characters around the first match on one line, with highlight ranges in characters, by the contract's matching (the apps highlight the same way).
- **Down:** without an index, or with OpenSearch unreachable, search answers `SEARCH_DOWN`; the indexer pauses and events wait in the stream (§9.47). Rate class `search` (1 a second, bursts of 5).
- **What came before the indexer, and what the stream dropped** (follow-up, 2026-12-08; docs/03 §9.5; code `workspaces/search_backfill.rs`, `search/watch.rs`, `search/cli.rs`, `modules/infra/src/backfill.rs`, `modules/messaging/src/scan.rs`): the indexer saves a **watermark** every 5 s (`infra.watermarks`: the time of the newest event it applied). Every 5 minutes the watch (task `search.watch`) compares it, and what the last catch-up reached, with `EVT_MESSAGING`'s oldest event (its last one when empty): once the stream has let go of events after it, a **catch-up** (`search.catch_up`) re-indexes from Postgres every message the channel event log says changed from the watermark less 10 minutes to now (an indexer that never applied anything: the log's whole week, with a warning when older messages exist). **`kizuna search reindex [--rate N] [--restart]`** starts the **reindex** (`search.reindex`): every message in `(channel_id, seq)` keyset pages, each written at its channel's `last_seq` read in the same snapshot, so it never overwrites a newer change and any later change overwrites it; `kizuna search status` shows both. Both are backfills (`infra.backfills`) run as chains of short durable jobs on the `maintenance` queue (one job at a time per node): a step works 20 s, saving its place after each 200-row page, then hands over to the next step's job in the same transaction as it enqueues it, so a retried step resumes where it stopped and a stale one does nothing. Gentle on one core: at most `--rate` messages a second (100 by default) and a rest after each page at least as long as the page took. Pages are written with one `_bulk` request (`MessageIndex::write_all`).
- **Not done here** (SERVER-WORK §5): people and files indexes, boosts for one's own channels and frequent contacts, a least-privilege OpenSearch user with TLS.

### 9.49 Jump to a message in context (slice 12.3)

A search result (or any link to a message) opens in its conversation with the message centred: `messaging.fetch_history {channel_id, around_id}` (6.2), no new command. Code: `apps/kizuna/src/workspaces/jump_tests.rs` (the done-check), `modules/messaging/src/history.rs`.

- **Where to open it:** a `MessageHit`'s `message.channel_id` is where its row is: the channel, or for a thread message the thread (its `channel_id` field is the parent channel, for grouping). The apps open that conversation around `message.id`, and highlight it.
- **Any age:** the id is resolved to its seq through the `(channel_id, id)` unique index of the one hash partition the channel is in, then the page is read by seq (before and after, the short side giving its room away), so a message five years old opens as fast as one from today; its date comes from its UUIDv7. Pages need `see`, checked as for any history read.
- **Tested** (Postgres and SpiceDB): a five-year-old message is found and opens at the start of its channel (nothing earlier to load); one in the middle opens centred with more either side; a thread reply is listed under its channel and opens in its thread; the lookup's plan is an index scan of one partition.

### 9.50 Notification levels and the do not disturb schedule (slice 13.3)

What each person is alerted about, decided by the server when it fans a message out. Contract: `contracts/readstate` `readstate.proto` (`NotifyLevel`, `LevelPref`, `DndSchedule`, the new fields of `SetNotificationPrefs` / `NotificationPrefs`, `schedule_ok`), `alerts.proto` (`ALERT_KIND_MESSAGE`). Code: `modules/readstate/src/levels.rs` (migration `0004_dnd_schedule.sql`), `apps/kizuna/src/workspaces/mutes.rs`, `notify_levels.rs`, `alerts.rs`, the delivery in `gateway/channels.rs`. Rows in docs/03 §5.6.

- **Levels** (`readstate.set_notification_prefs` `levels`): all, mentions (mentions, replies, reactions to you and DMs) or nothing, everywhere, per workspace or per channel; the channel's wins over its workspace's over the global one, none set means mentions (the mock's default). `NOTIFY_LEVEL_DEFAULT` clears a scope ("Use default"). The same checks as mute: a workspace the person is in, a channel they can see; at most 50 at once.
- **The schedule** (`dnd_schedule`, global): enabled, from and to in minutes after midnight (to before from: overnight; equal: all day), the days (bit 0 Monday; an overnight window belongs to the day it starts), urgent bypass, and a time zone: the IANA name sent, else the person's profile time zone, else UTC. It is kept only if the database knows the zone (`pg_timezone_names`); the clock check runs in the database (`readstate.dnd_at`), which has the zone rules.
- **The decision** (`ReadStates::hush_among`, one grouped read for all of a message's candidates): their level for the channel, whether it is muted at any scope, whether their schedule is on now. A mention, reply, reaction or DM alerts unless muted, at level nothing or inside the schedule; at level all, every new message in a workspace channel (not system messages, not thread replies, never the author nor someone it already alerted) alerts too, as `ALERT_KIND_MESSAGE`, decided at delivery among the people connected who can see it (so the read is bounded by who is online, not the channel's size). The presence choice of do not disturb (8.1) still applies at delivery. A failed read alerts nobody.
- **Held, then summarised** (owner decision, built 2026-12-08): inside the schedule an alert is held, not sent. Nothing is stored for it: the inbox already has every notification (written with its cause, so it survives a restart). `readstate.dnd_summaries` (migration `0006_dnd_summaries.sql`) keeps each person's current or next window: `readstate.dnd_window` lays the windows out in the schedule's time zone (an overnight one ends the next day; all day on touching days is one window; all day every day never ends), and `readstate.dnd_plan` plans the row when the schedule is kept and after each summary. A change inside a window keeps what it held: it goes on to the new end if the new schedule still covers now, else it is summarised now (turned off included). A durable cron job every minute (`notifications.dnd_ends`, `apps/kizuna/src/workspaces/dnd_summary.rs`, at most 500 windows a run) notices the end even if the person never reconnects, and sends each person one `readstate.alert` of kind `ALERT_KIND_SUMMARY` on every session, with `AlertSummary`: mentions and replies in workspace channels, reactions, DMs with unread messages that came in the window, and the window itself ("5 mentions, 2 DMs while you were away"; the apps word it). It counts what is still unread, in channels the person can see and hasn't muted or set to nothing since. Nothing held: nothing sent. The window moves on before the alert goes, so it goes once (a crash in between loses only an alert to connections that went with it). There is no push to phones yet (13.x mobile): someone offline when it ends gets no summary, and the inbox has everything. A do not disturb chosen in presence (8.1) still silences it. Level-all messages (`ALERT_KIND_MESSAGE`) held aren't counted: they show as unread.
- **As presence** (owner decision, built 2026-12-08): while inside their schedule others see the person as do not disturb, automatically, and their own choice again after it; a do not disturb they chose themselves is never overwritten. Flipped at the window's edges by a timer per node (§9.8).
- **Not changed:** the inbox (a mention is still told while muted or at nothing), and unread (the apps treat level nothing as muted for `channel_muted`).
- **Urgent mentions** (owner decision, built 2026-12-08): a message in a DM or group DM, and an `@here` / `@everyone` (or `@channel`) from someone who may manage the workspace (`manage_workspace`, checked once in the send when the message has a broad mention kept), are urgent. With `urgent_bypass` on they pass the schedule and alert at once, marked `Alert.urgent`; nothing else does (a direct mention, even an admin's, is held). They never pass a mute, level nothing or a do not disturb chosen in presence (`Hush::lets_urgent`, the schedule's bypass read in the same grouped read). **Broad mentions** (owner decision, 2026-12-08): any `@here` / `@everyone` kept (its author has `mention_everyone`, which members have by default and admins can take away) alerts as a mention (those at level all get this, not `ALERT_KIND_MESSAGE`) whoever it reaches at delivery among the people connected who can see it, at level mentions or all, never its author nor anyone it already alerts (`Posted.broad`, `Workspaces::broad_alerts`), with the usual mute, level and schedule; only an admin's is also urgent. A summary leaves DMs out for someone whose bypass is on (they weren't held).
- **Tests:** the matrix of levels, alerts, mutes and the schedule (unit); every combination of global, workspace and channel levels with mutes at each scope and the schedule against Postgres; the clock (day, overnight across days, all day, days of the week, a time zone, off); the app's alerts at each level and inside the schedule; a level-all alert on the wire. Held and summarised: the windows by the clock (overnight, the weekend as one, a time zone, always, off), planning through changes inside a window, a window summarised once, silenced places (Postgres); a window's summary end to end (mentions, a reaction, a DM; once; read and muted since left out; nothing held, nothing sent). Urgent: the matrix of a DM, a group DM, an admin's `@everyone` and `@here`, an admin's and a member's direct mention and a member's `@everyone`, against no schedule, the schedule with and without the bypass, a mute and level nothing (unit and app); an admin's `@everyone` through the schedule on the wire. As presence: the windows of many people at a time (Postgres); edges by the clock, with a chosen do not disturb, idle and always on (unit); a schedule kept shows Ada as do not disturb to Bo until its end and turned off as online (wire).

### 9.51 The email digest (slice 13.4)

Unread mentions, replies and direct messages by email, for people who choose it. Contract: `contracts/readstate` `readstate.proto` (`EmailDigest`, `SetNotificationPrefs.email_digest`, `NotificationPrefs.email_digest`), `UNSUBSCRIBE_PATH`. Code: `modules/readstate/src/digests.rs` (migration `0005_email_digest.sql`), `modules/identity/src/emails.rs` and `directory_emails.rs`, `apps/kizuna/src/workspaces/digest.rs`, `digest_gather.rs`, `digest_snippet.rs` and `digest_text.rs`, `apps/kizuna/src/mail/` (the mailer, SMTP, links, the unsubscribe page), `platform/config/src/mail.rs`. Rows in docs/03 §5.6.

- **The setting** (`readstate.set_notification_prefs` `email_digest`): never (until chosen), daily or weekly, on the global preferences row. On, `readstate.digests` holds the next one: 08:00 in the person's profile time zone (UTC without one), the next day or the next Monday (`readstate.digest_next`). Never removes the row, so nothing is due.
- **Due** (job `notifications.digests_due`, cron every 10 minutes): one durable job per person due (`notifications.email_digest`, unique per person), its arguments the person and the time it was due only; never anything they were sent.
- **The job** gathers when it runs: the inbox's unread mentions and replies told since the last digest (or a period back), in channels the person can still see, and their DMs with unread messages that came since. Nothing new: nothing is sent and the schedule moves on. It names who and where ("Bo mentioned you in #general (Studio)", "Bo: 2 unread messages"), each with a short snippet of the message (a DM's newest) under it. Plain text.
- **Snippets** (the owner's decision, 2026-12-08): **the snippet text leaves kizuna's encryption: it is in the email, readable by every mail server and mailbox it passes through.** Each message's text is opened with its data key as history does (one read and one key load for the whole digest); keys not to be had now: the digest goes without snippets (logged). A snippet is about 100 characters, cut on a word boundary ("…"); mentions read as names ("@Bo", "@here", a role as "@role"). Nothing in it can pass for a link or for the mail's own lines: line breaks and control characters become spaces, direction overrides and invisible characters are dropped, and anything a mail client would make a link (a URL, `www.`, a domain, an address) becomes `[link]` (`digest_snippet.rs`). The job's arguments still never hold message text.
- **To** the verified address the identity server has (ZITADEL's user API, `ListUsers` by the person's account, by kizuna's read-only service user), asked for at send time: kizuna stores no addresses. None, or no identity server to ask: nothing is sent.
- **Once:** the schedule moves on only after the mail went; a failed send (the relay down) is an error the job retries (6 attempts) with the schedule unchanged. A job for a time no longer due (done, turned off) does nothing. A crash between sending and moving on sends it again on the retry: never lost, and the same message, since its `Message-ID` is fixed by the person and the time it was due (`digest.{hash}@{from's domain}`), so mailboxes that collapse repeats show it once (2026-12-08).
- **SMTP** (`[mail]`: host, port, `tls` none / starttls / tls, optional login, `from`, `public_url`, `link_key_secret`; secrets by name from the usual sources, none in the repo): lettre over tokio with rustls (ring) and the Mozilla roots; one connection per mail, 30 s at most. Unset: no mail and no digest jobs. Prod refuses plain SMTP and plain-HTTP links. A relay's refusal is logged by kind and code only (relays quote the address). Dev sends to Mailpit (`mail:1025`); the dev-server config has the section ready, commented until `KIZUNA_MAIL_LINK_KEY` is in OpenBao.
- **Unsubscribe:** every digest carries `List-Unsubscribe` and `List-Unsubscribe-Post: List-Unsubscribe=One-Click` (RFC 8058) and the link in its text: `{public_url}/v1/email/unsubscribe?t=` with the person's id and an HMAC-SHA256 of it under the link key (nothing stored per link; no other person's can be made). `GET` shows one button and changes nothing (mail scanners follow links); `POST` turns the digest off and tells the person's sessions. Self-contained pages: no scripts, `default-src 'none'`, not framed, not cached, no referrer.
- **Tests:** the schedule (08:00 local, daily and weekly, time zones) and done-once in Postgres; the digest end to end with a fake mailer and identity directory (what it says, its snippets made safe and never anything else, one job per person, nothing new, no address, never, the relay down then up, the link and the pages); SMTP against a small server in the test (headers, a refusal without the address); `KIZUNA_TEST_SMTP` + `KIZUNA_TEST_MAILPIT` run the done-check against a real Mailpit.

### 9.52 Export my data (slice 14.1)

A person's own data, whole, as one archive they download. Contract: `contracts/compliance` (`compliance.proto`: `RequestDataExport`, `FetchDataRequests`, `DataRequest(s)`, `EXPORT_PATH`). Code: `modules/compliance` (schema `compliance`, migration `0001_compliance.sql`), each module's `personal_data` (`dsr.rs` / `store_dsr.rs` in identity, directory, access, conversation, messaging, readstate, media, audit), `apps/kizuna/src/workspaces/export.rs`, `export_build.rs`, `export_content.rs`, `export_store.rs`, `apps/kizuna/src/zip.rs`, `apps/kizuna/src/compliance_http.rs`. Rows in docs/03 §5.9; the package is §12.3.

- **Asking** (`compliance.request_data_export`): one export at a time per person (a partial unique index on the open one); asking again answers with it and queues its job again (a no-op while it is queued). Audited as the person's own security event (`privacy.export_requested`, kind `DATA_REQUEST`). Due within a month (the legal deadline).
- **The job** (`compliance.data_export`, queue `exports`, one at a time per node, 30 min, 3 attempts; args the request's id only): files first (their bytes opened as they stream, never held whole), then messages a channel at a time (500 a page, opened with their edits), then each module's rows, then `manifest.json`. The last attempt failing marks it failed (they can ask again); a repeat after it is ready does nothing. Ready or failed, the person's sessions here hear `compliance.data_request_updated`.
- **What is in it** (docs/03 §12.3): `account.json`, `profile.json` (with the status text opened), `preferences.json`, `memberships.json`, `messages/{workspace}/{channel}.jsonl` (`dms` for DMs; their messages, opened, each with its earlier versions; a formatted one's AST as JSON in `rich`, a system message's `event`, `export_rich.rs`), `reactions.json`, `saved.json`, `unsent.json` (drafts, scheduled and held messages: their rows, and `words`, their text opened: each draft's Loro updates merged into one document, mentions as "@name"; `export_unsent.rs`), `notifications_prefs.json`, `read_state.json`, `files.json` and `files/{id}-{name}` (their uploads, names made safe; one that doesn't open is left out, marked `unreadable` in `files.json` and listed in the manifest's `unreadable_files`, so it can't fail every retry: up to 8 MiB a file is read once whole, a larger one is checked in a first pass), `consents.json` (empty until 14.7), `security_log.json` (every audit event they were the actor of), and `manifest.json` (each file's size and SHA-256, which table went where, what isn't kept yet). Each module reports its own tables (`personal_data`: one statement, every column but ciphertexts, nonces, hashes and object keys); the app opens what is sealed. A test holds the export to the DSR map in docs/03 §12.2.
- **The archive:** ZIP with stored entries (`zip.rs`: data descriptors for streamed files, ZIP64 past 4 GiB), streamed into object storage (`exports/…`) and sealed as it goes like a file (64 KiB chunks, AES-256-GCM, AAD binding the request, the key, the place and the end) with the person's own data key (`Owner::Personal`): no plaintext of it is ever stored, and erasing the person (14.2) makes it unreadable.
- **Download** (`GET /v1/compliance/exports/{id}`): the session token of the person who asked, as `Authorization: Bearer` (no token in the URL); any number of times for 7 days; opened as it streams; `no-store`, `nosniff`, no referrer. Not theirs, not ready or expired is one 404. Audited (`privacy.export_downloaded`).
- **Expiry** (`compliance.exports_sweep`, hourly): archives past their time are deleted, the requests marked expired and the person's sessions told. Storage down: kept for the next sweep.
- **Tests:** the request's life and one-at-a-time in Postgres (two asking at once make one); the export end to end (a file, messages with an edit, a DM, a reaction; the archive read back entry by entry against its manifest's hashes; every DSR table covered; no secrets in rows; only the owner downloads it, over HTTP too; audited; expired by the sweep; failed on the last attempt); the ZIP against `unzip -t` where there is one, and its ZIP64 records.

### 9.53 Account erasure (slice 14.2)

"Delete my account": a 30-day grace period with Undo, then crypto-erasure (ADR 034) by a durable job. Contract: `contracts/compliance` (`RequestAccountErasure`, `CancelAccountErasure`, `CONFIRM_WORDS`, `GRACE_DAYS`); events contract `AuthorErased`. Code: `modules/compliance` (`erasure.rs`, `ledger.rs`, migration `0002_erasure.sql`), `modules/crypto/src/destroy.rs`, `modules/identity/src/store_erase.rs` and `directory_delete.rs`, `modules/media/src/dsr.rs`, `modules/messaging/src/erase.rs`, `modules/readstate/src/erase.rs`, `apps/kizuna/src/workspaces/erasure.rs`, `erasure_run.rs`, `erasure_ledger.rs`; the indexer (`indexing.rs`) and `search/` for search. Rows in docs/03 §5.9; restores in §11.4.

- **Asking** (`compliance.request_account_erasure`): only with the words typed (`delete my account`, as the mock asks). One per person (a partial unique index on the open one); asking again answers with it. The request (`grace_period`, `grace_ends_at` 30 days on) and its job (`compliance.erase_account`, run at `grace_ends_at`, args the request's id only) are written in one transaction. Audited (`privacy.erasure_requested`). Nothing irreversible happens before the grace period ends; the account works as before until then. **Workspaces they own** (owner decision 2026-12-08, final): refused while they own a workspace someone else is an active member of, `Invalid` with `owner_first(names)` ("Workspaces you own need a new owner first: Studio, Club."; the contract's `OWNER_FIRST` begins it), so the app can ask them to hand each over (`directory.transfer_ownership`; the app finds them in its own list: owned by the caller, more than one member). Workspaces they are alone in don't hold it up: they go with the account (step 2).
- **Undo** (`compliance.cancel_account_erasure`): while it waits, the request is cancelled with its job in one transaction; asking again answers the same. Once it runs it can't be undone. Audited (`privacy.erasure_cancelled`).
- **The job** (default queue, 10 min, 20 attempts; every step safe to repeat, so a failure is simply retried). One that gives up leaves its request `running`: the hourly compliance sweep (`compliance.exports_sweep`) counts the erasures still waiting or running 24 hours after their grace period ended into the gauge `kizuna.compliance.erasures.overdue` (and logs an error), and the alert `kizuna-erasure-overdue` (`deploy/openobserve/alerts/erasure-overdue.json`) fires while it is above 0; an operator fixes the cause and runs `kizuna jobs retry` (2026-12-08):
  0. **Ownership, again:** they may own a workspace with others again by now (someone joined one they were alone in, or ownership was handed to them). Then nothing is erased: the request fails (`failed`, its sessions hear `data_request_updated`) and `privacy.erasure_refused` is audited naming those workspaces; they may ask again once they hand them over.
  1. **The identity server:** the person's ZITADEL account is deleted with kizuna's service user (user API `DeleteUser`; an account already gone counts). kizuna's service user is read-only today, so ZITADEL refuses (403): the erasure goes on, and its evidence says the account was kept (an owner step, SERVER-WORK §5). Unreachable: retried; on the last attempt it goes on without.
  2. **Workspaces:** those they own and are alone in are deleted (`Directory::delete_owned_alone_in`: `deleted_at` set and their membership `left`, in one transaction; there is no other workspace deletion path, and every read of a workspace leaves a deleted one out: the rail, membership checks, invites, Discover, the reconcile). Its rows stay (nothing removes a workspace's data yet); what they wrote there is unreadable with their keys. They leave every workspace they don't own, as leaving does (directory, the access outbox, conversation). One they own that someone joined between step 0 and here keeps them as its owner, shown as "Deleted user" (`workspaces_kept` in the evidence; normally 0).
  3. **One transaction:** every data key of theirs (per workspace and personal) is destroyed: `wrapped_dek = NULL`, `destroyed_at`, not active; the row stays as a tombstone. The erasure ledger's entry (the key ids, `user_erasure`, a hash of their id; one per request) is appended with it: an HMAC-SHA256 with `[compliance] subject_key_secret` when that secret is there, else the unkeyed SHA-256 (the server starts without it, with a warning), and `subject_form` says which (2026-12-08). Identity keeps a shell: username `deleted.` and 24 hex digits, status `erased`, the profile wiped to "Deleted user", sessions, devices, sign-in identities and preferences deleted. Every upload of theirs is deleted (pictures and previews too); their saved items, drafts, scheduled messages, read state, notification settings, digests and notifications are deleted. `messaging.author_erased` is written to the outbox. The person is marked in `crypto.erased_principals` under their advisory lock (`hashtextextended('crypto.principal:' || id)`), taken exclusively: storing a new key of theirs (`Keys::settle`) takes it shared and looks for the mark, and `Keys::prepare` refuses a new key for a marked person (`Error::Erased`), so a command already past its key step when the erasure commits either stored its key first (the erasure waits for it and destroys it too) or is refused (follow-up, 2026-12-08).
  4. **After the commit:** the keys leave the node's cache, their connections close (sessions revoked with reason `erasure`), the files' and export archives' bytes are deleted (the sweeps take what fails), and the ledger entry is copied to object storage (`erasure-ledger/{id}.json`).
  5. **Evidence:** the request is completed with the SHA-256 of what was done, which is also the detail of `privacy.account_erased` in the audit log (kept with its retention).
  - **The notice** (2026-12-08; `erasure_notice.rs`): before step 1 the job asks the identity server for the person's verified address (as the digest does) and holds it in memory for that attempt only; kizuna never stores it. Before step 5 it sends "Your Kizuna account was deleted" (plain text, no unsubscribe link) over the 13.4 mail path. The evidence's `notice` says what became of it: `sent`, `no_mail` (no `[mail]` relay: skipped with a log), `no_address` (none verified, no identity server, or a retry after the account was deleted there), `unreachable` or `failed`. It never holds the erasure up.
- **What stays:** their messages' rows in their places, unreadable to everyone (history shows them `unreadable`, as any message whose key is gone), their reactions and pins, the audit log, and a deleted workspace's rows. Their export archives were sealed with their personal key, so they are unreadable too.
- **Search:** the indexer (12.2) also hears `evt.messaging.p{n}.author_erased` (2.5's event path; its durable consumer is now created or updated, so an existing one gains the subject). It deletes every document by them (`_delete_by_query` on `author_id`, retried on a conflict) and asks OpenSearch to expunge deleted documents from its segments (`_forcemerge?only_expunge_deletes=true`, in the background), so their words leave the index's files too. A late `message_changed` for one of their messages finds it unreadable and removes rather than restores it.
- **Restores** (`kizuna migrate`, docs/03 §11.4): after the migrations, the ledger is replayed from Postgres and its copy in object storage: every listed key the database still has is destroyed again, entries only in object storage are written back, entries only in Postgres are copied out, and `crypto.data_keys` is vacuumed if anything changed. Object storage that can't be read fails the migration. So a restored copy from before an erasure never serves the keys it destroyed. `kizuna migrate --ledger-dir <dir>` takes the copies from `*.json` files in a directory instead (fetched from a backup with the bucket lost; the restore drill does this) and copies nothing out (2026-12-08).
- **Tests:** the request's life in Postgres (one at a time, undone only while waiting, due only after its grace, completed once) and the ledger (one entry per erasure); end to end: the words, the grace period, Undo twice, the job's timing, the erasure (keys tombstoned, their messages and DM unreadable to the other person, their file gone, the shell, membership left, the ZITADEL account deleted, audited; `workspaces_deleted` in the evidence), search no longer finding their words through the event path while the other person's stay, and the done-check: the person's key rows restored as a pre-erasure database copy holds them (and its ledger without the entry) open again with a fresh key cache, then the replay destroys them and their messages read as unreadable; an owner is refused naming the workspace someone else is in, may ask once they are alone, is stopped (failed, audited, nothing erased) when someone joins in the grace period, and when erased their workspaces go with them, while a refusing identity server doesn't stop it (`erasure_owned_tests.rs`); on the wire, scheduled and undone across devices.

---

## 10. Failure model

| Failure | Detection | Containment | Recovery | User impact |
|---|---|---|---|---|
| Panic in a request handler | `catch_unwind` | 1 request | request fails with `INTERNAL`; the panic is logged with its trace | One command fails; the client retries or shows an error |
| Panic in a session task | `JoinSet` join error | 1 connection | client reconnects and resumes | Blip on one device (< 1 s) |
| Panic in a long-lived task (presence, relay, consumer) | kameo supervision event | that task | restart with backoff; past the restart limit it stays down and alerts | That function pauses (presence "unknown", a projection lags); chat continues |
| Poison event (a consumer fails on the same event repeatedly) | attempt count | that consumer | after the maximum attempts the event goes to a dead-letter table plus an alert; the cursor moves on | That projection misses one event until it is replayed |
| Slow / stuck handler | watchdog (> 250 ms) | none needed | metric and alert; request timeouts bound the wait; **nothing is restarted** | Minimal |
| Slow client | outbound queue full | that session | `Resync` | That client reloads deltas |
| Postgres restart / crash (single node) | pool errors, circuit breaker | the Postgres breaker opens; **sockets stay open**; `/readyz` turns false (no new connections; the container is not restarted, §13) | Postgres crash recovery (seconds); the breaker half-opens and closes; nothing restarts | Sends return `UNAVAILABLE` at once; clients keep them in the offline outbox and retry; no acked data lost. *(Growth: automatic failover to a standby)* |
| DB overloaded | pool acquire latency SLO | request and background pools are separate | shed low-priority work (search, history depth, background jobs) | Degraded search and history, chat keeps working |
| OpenBao unreachable | breaker, health check | content keys only; **readiness unaffected** | cached DEKs keep working for the whole outage (in memory, zeroized); Transit calls resume when it returns; alert | Usually none. The first message of an author with no DEK yet in that workspace, and history whose keys aren't cached, get `UNAVAILABLE`. A kizuna restart during the outage starts with an empty KeyCache, and needs OpenBao for its boot secrets unless they come from the environment (§11.2) |
| SpiceDB unreachable | breaker on the `Authorizer`, relay errors | permission checks only | cached decisions serve up to their maximum age; uncached checks are **denied** (fail closed); the authz outbox grows and the relay catches up; revocations still apply locally | Open channels keep working; opening a channel not checked recently is refused until SpiceDB is back |
| ZITADEL unreachable | sign-in errors, breaker | sign-up and sign-in only | existing kizuna sessions keep working; the 10-minute re-check is skipped, so a user deactivated in ZITADEL keeps access until it is back | New sign-ups and sign-ins fail |
| NATS down | breaker | events and cross-node fan-out | single node: nothing on the hot path uses it (fan-out is in-process, events go through the Postgres outbox); once JetStream feeds search, indexing pauses and catches up. Cluster: NATS R3 survives one node loss | Single node: none visible. Cluster: cross-node delivery delayed seconds; clients repair gaps from heartbeat head seqs |
| Valkey down | breaker | L2 cache only | single node: unused. Cluster: cache-aside falls through to L1 / Postgres; rate limits fall back to per-node buckets | Single node: none. Cluster: slightly higher latency |
| OpenSearch down | health check, breaker | search only | indexer pauses at its cursor; queries return `UNAVAILABLE`; quick switcher uses its local index | "Search temporarily unavailable"; chat unaffected |
| OpenObserve down | exporter errors | telemetry only | OTLP exporter buffers (bounded) then drops; `kizuna doctor` and the `kizuna ops` CLI still read live in-process state; host alerts come from the Dokploy side (§13) | Operators lose history for the gap; users unaffected |
| `kizuna` process crash (OOM, bug) | container restart policy | n/a (single process) | restart < 2 s to ready; caches refill lazily from Postgres; clients reconnect with jitter and resync in one round trip (§9.2) | 2–5 s "Reconnecting" for everyone; **no acked data lost** |
| Memory pressure | RSS vs budget (§12.1) | gateway admission stops new sessions at 85 % of budget; caches shrink; typing/presence shed | automatic as load drops | New connections refused politely (`Control.Reconnect{after_ms}`); existing users unaffected |
| Disk nearly full | free-space metric, host alert (§13) | jobs pause; event-log retention tightened | alert; retention/pruning jobs; operator action | Writes refused only at the hard floor (5 %) |
| WAL archiving failing (SeaweedFS or the Dokploy server down) | `pg_stat_archiver` failures, host disk alert (§13) | WAL piles up on the app node's disk | fix the archive target; Postgres archives the backlog | None until the disk fills; then writes stop |
| Object storage down | health check | uploads and downloads (and the WAL archive, row above) | retry queue; UI shows "uploads unavailable" | Text chat unaffected |
| *(Growth)* One of N nodes crashes | membership TTL (5 s) | its sessions | its sessions reconnect to other nodes and resync; any node can write any channel | Reconnect blip for that node's users |
| *(Growth)* Network partition | missed heartbeats | cross-node fan-out | Postgres orders every send, so there are no duplicate or out-of-order seqs; gaps are repaired by resync | Delayed realtime events, never a wrong order |
| Bad deploy | `/readyz` (Postgres only) fails, or the SLO evaluator burns after the deploy | n/a | Dokploy rolls back to the previous image (the image is versioned; migrations are expand-only, so rollback is safe). Errors raised while a dependency's breaker is open don't count, so an OpenBao or SpiceDB blip never rolls back a good image | Minutes of degradation at worst |
| Total loss of the app node (disk gone) | external uptime check | n/a | new node; restore Postgres from pgBackRest (PITR, from SeaweedFS or the off-site copy), replay the erasure ledger, rebuild SpiceDB from Postgres, start the app (RTO target < 1 h) | Outage; **≤ 60 s of acked messages at risk** (WAL archive interval) |
| Loss of the Dokploy server (disk gone) | external uptime check, breakers | supporting services | new server; restore OpenBao from its off-site snapshot (unsealed with the offline keys), ZITADEL with Postgres (its own database in `kizuna-db`), and the SeaweedFS buckets (files, backup repository, erasure ledger) from the off-site copy; rebuild SpiceDB and reindex OpenSearch from Postgres; take a fresh full backup | Chat keeps running on the app node while cached keys and decisions last, but sign-in, uploads and search fail, and WAL archiving stops (row above), so restore within hours. Lost: files and ZITADEL sign-ups and passkeys since the last off-site copy (those people sign up or enrol again) and telemetry history. **Without the off-site copy the KEK is gone and every stored message is unreadable for good** |

---

## 11. Security architecture

### 11.1 Zones and trust boundaries

```mermaid
flowchart LR
  subgraph Internet
    CL[Clients / agents]
    BR[System browser]
  end
  subgraph Edge
    LB["Traefik: TLS, connection caps, size limits"]
  end
  subgraph App["App node (hot path)"]
    GW["Gateway<br/>(rate limits)"] --- CORE[Core] --- WRK[Workers]
    NV["NATS · Valkey<br/>(internal only)"]
    PG[(Postgres)]
    MEDIA["Media sandbox processes<br/>(no network except S3, seccomp)"]
    UNF["Unfurl fetcher<br/>(egress-only, private IPs denied)"]
  end
  subgraph Dok["Dokploy server"]
    IDM[ZITADEL]
    SPI["SpiceDB + its Postgres"]
    BAO[OpenBao]
    S3[(SeaweedFS)]
  end
  OFF[("Off-site copy")]
  CL -- TLS 1.3 --> LB --> GW
  BR -- TLS 1.3 --> IDM
  App -- "TLS, per-service credentials<br/>(mTLS once multi-node)" --> Dok
  S3 -. rclone .-> OFF
```

### 11.2 Controls

| Area | Design |
|---|---|
| **Transport** | TLS 1.3 only (rustls) at the edge. The app node reaches services on the Dokploy server over TLS with per-service credentials. Internal mTLS with certificates from OpenBao PKI is deferred until there is more than one node (ADR 034). Where WebSocket TLS terminates (Traefik or kizuna) is ADR 037 (proposed) |
| **Service identity** | NATS: **internal only in prod** (no Traefik route, no listener on the internet, monitoring port closed; dev publishes only its WebSocket listener, behind credentials, ADR 032), one user per role with least-privilege subject permissions (ADR 032). Valkey: internal only, ACL user, no `KEYS`/`FLUSHALL`. OpenSearch: security plugin, TLS, a role scoped to `kizuna-*` indices. SpiceDB: reached only by kizuna, with a preshared key. ZITADEL: kizuna's service user has only the roles its calls need (user lookups, audit events), never IAM owner; the automation token for deploy scripts lives outside the server (`zitadel-admin.pat`). DB: one runtime role for the server (ADR 033); per-context roles for human and tool readers |
| **Configuration and secrets** (slice 0.4) | Config files hold secret *names* only. Secrets resolve by name: environment variable → **OpenBao KV v2** (AppRole login at startup, read, token revoked) → secrets-dir files (dev only). **Secrets are static and read once at boot** (ADR 034), so a running node never needs OpenBao for them; a node that starts while OpenBao is unreachable can get them only from the environment. Dynamic DB credentials are deferred until there is more than one node. `[deployment] mode = "prod"` refuses to boot with any secret read from disk or plain HTTP to a remote host, listing every violation at once. `kizuna config` and `/diagz` show each secret's *source*, never its value |
| **Content encryption** | Envelope encryption. A **KEK** lives in OpenBao Transit and never leaves it. **DEKs** are AES-256-GCM, one per `(workspace, author)`, wrapped by the KEK. **Each wrapped DEK is stored in Postgres**, written in the transaction that first needs it, so keys and data share one backup and one recovery point (ADR 034; Database doc §5.9). A history page loads its keys in one query and unwraps them with one Transit batch call. Ciphertext uses a random 96-bit nonce, and the **AAD binds ciphertext to its location** (`channel_id‖message_id‖key_id`), so a ciphertext cannot be swapped between rows |
| **KeyCache** | Unwrapped DEKs are held in memory only, `zeroize`d on drop, with a 1 h TTL that does not expire them while OpenBao is unreachable, and never logged or serialised. Erasure evicts them |
| **Crypto-shredding** | Destroying a wrapped DEK makes that content unreadable wherever it is stored as ciphertext. Backups keep the wrapped DEK for at most 35 days (no monthly full backups, ADR 034), and a restore replays the erasure ledger (Database doc §11.4). OpenSearch keeps plaintext in its segments until they merge, so an erasure force-expunges deleted documents; that window is documented |
| **FIPS** | aws-lc-rs has a FIPS 140-3 validated mode. A build feature `fips` is used for deployments that require it |
| **AuthN** | **ZITADEL** (OIDC) from day one (ADR 027). The desktop is a public client with PKCE and a loopback redirect (§9.6); passkeys and passwords live in ZITADEL, never in kizuna. Sign-up is open; joining a workspace needs an invite. `principal_id` (UUIDv7) is the only key anything references; `(issuer, subject)` maps to it. The `TokenVerifier` port has a fake implementation for tests and `--dev`. MFA policy and corporate SSO (OIDC or SAML identity providers) are ZITADEL configuration |
| **Sessions** | Issued by kizuna after the OIDC sign-in: 256-bit random opaque tokens; only `SHA-256(token)` is stored. Bound to a device. Idle and absolute expiry. Re-checked against ZITADEL every 10 minutes. Revocation pushes `SessionRevoked` and closes sockets in < 1 s |
| **AuthZ** | **SpiceDB** (ADR 028), with Postgres as the authority and the authz outbox keeping SpiceDB in step (§9.7). Decisions are cached per (principal, channel), and every command is checked against that cache, so no message calls SpiceDB. Revocations apply locally at commit; if SpiceDB is unreachable, uncached checks are denied. The role-position rule stays in application code. Admin, compliance and agent rules are SpiceDB permissions or application code (Cedar dropped, ADR 029). Deny by default; every handler calls the `Authorizer` |
| **Rate limits** | Token buckets in the gateway (§8), in place before the URL is public |
| **Input safety** | Protobuf size limits per field. Markdown is parsed into an AST server-side, so we never render HTML. File type sniffing, no SVG rendering. Unfurl SSRF guard |
| **Audit** | Every security-relevant action → audit writer (hash chain per stream) → `audit.events` (INSERT-only role). Chain heads are anchored every 5 min to object storage with object lock (WORM). `tools/audit-verify` runs daily |
| **Offline keys and backups** | The OpenBao seal key, root token and recovery keys are kept offline (ADR 034). Backups keep 35 days and are copied off-site; the copy is mandatory before real data (§14) |
| **Logs** | `Sensitive<T>` wrapper redacts in `Debug`/`Display`. Message content and tokens are never logged. Logs contain IDs, not names |
| **Supply chain** | `cargo-deny` (licences, advisories, bans), `cargo-vet`, SBOM (CycloneDX) per release, reproducible builds, `cosign` signatures, Trivy image scans, distroless non-root read-only containers |
| **Client** | Local DB encrypted with SQLCipher, key in the OS keychain, wiped on logout or revoke. Signed auto-updates (ed25519); until they exist, the minimum-version handshake (ADR 035) turns away clients that are too old. No telemetry content beyond crash signatures, opt-in |
| **Break-glass** | Emergency admin access requires two people, is time-boxed and fully audited, with an alert to the security channel |
| **Residency** | *(Growth stage 6, ADR 014 proposed.)* A workspace is pinned to a **cell** (region). Its data, backups, keys and processing stay in that cell |

### 11.3 Ports for identity, authorization and events

| Port | Purpose | Implementations |
|---|---|---|
| `TokenVerifier` | OIDC token → principal: signature, issuer, audience, expiry; `(issuer, subject)` → `principal_id` | ZITADEL (OIDC); a fake for tests and `--dev` |
| `Authorizer` | `check(subject, permission, resource, consistency)` and `lookup_resources`, behind the decision cache | SpiceDB (client generated from `authzed/api` with tonic); in-memory for unit tests; contract tests against `spicedb serve-testing` |
| `RelationshipSink` | Applies the authz outbox to the authorization store, in order and idempotently | SpiceDB `WriteRelationships` (`TOUCH` / `DELETE`); in-memory for unit tests |
| `EventBus` | Domain events to consumers, each with its own cursor | Postgres outbox first; NATS JetStream from search (12.2) or clustering |

---

## 12. Clustering, sharding and scaling

### 12.1 Design point: memory budgets

**App node: 1 vCPU / 2 GB (hot path).** Enforced by configuration and checked by the small-box load test (CI with `--cpus=1 --memory=2g`; `loadgen` from slice 6.1). The figures are budgets and estimates until that test measures them.

| Component | RAM budget | How it is held to budget |
|---|---|---|
| OS + container runtime + Dokploy agent + Traefik (idle) | ~350 MB | n/a (measured) |
| Traefik, per WebSocket connection it terminates | ~70–100 KB each (estimate): 0.35–0.5 GB at 5k connections, 0.7–1 GB at 10k | Does not fit; see below (ADR 037) |
| PostgreSQL 18 | ~430 MB | `shared_buffers = 256MB`, `work_mem = 4MB`, `max_connections = 40` (Database doc §7) |
| NATS + JetStream (internal only) | ~64 MB | `max_memory_store: 32MB`, file storage for streams, `max_file_store: 2GB`; little traffic until search (12.2) or clustering |
| Valkey (internal only) | ~150 MB | `maxmemory 128mb`, `maxmemory-policy allkeys-lfu`, no persistence; unused until clustering, so it stays far below its cap |
| **kizuna** (the whole server) | **≤ 650 MB** at 10k connections | breakdown below |
| Page cache / headroom | ~356 MB | Postgres relies on it |

**Traefik in the WebSocket path doesn't fit.** Without the Traefik connection row the node adds up to about 1.64 GB. Holding 10k WebSockets in Traefik as well adds 0.7–1 GB (estimate), more than the headroom; even 5k connections would use up the headroom. So the 10k-connection budget assumes kizuna terminates TLS itself (rustls) or Traefik passes TCP through. ADR 037 proposes this, and the first `loadgen` measurements (6.1) decide it. If kizuna terminates TLS, each session also holds TLS state, which is not yet measured.

**Measured in slice 6.1 (2026-12-05, `loadgen`, `just loadgen`):** a release server as a plain process on the owner's Mac (aarch64; not CPU-limited, Postgres, SpiceDB, a Transit stand-in and loadgen on the same machine), plain WebSocket without TLS, workspaces of 50 people, about 50 subscribers per channel, 200 messages/s for 60 s. Server memory is **about 20–43 KiB per connection** (RSS: 16 MiB idle, 58–62 MiB at 1,000, 176–216 MiB at 5,000), so kizuna holding 10k connections itself fits easily; the 70–100 KB per connection estimated for Traefik above would more than double it. Delivery p99: 12–15 ms at 1,000 connections, 24–62 ms at 5,000; p50 3–7 ms; nothing lost, duplicated or out of order. Server CPU while sending: about 55 % of one core at 5,000. Two fixes came out of it: `TCP_NODELAY` on accepted sockets (Nagle with delayed ACKs had put p99 at ~140 ms at 1,000), and the decision cache's spread freshness with refresh ahead (decisions filled together expired together, and SpiceDB bursts took p99 to ~500 ms at 5,000). Still to measure: Linux in the 1-CPU / 2 GB container (the Loadgen CI workflow), TLS state per session, and 10k. ADR 037 stays proposed until the container numbers are in; these numbers favour kizuna terminating TLS (or TCP passthrough) over Traefik holding the sockets.

| kizuna item | Budget |
|---|---|
| Sessions: 10k × ≤ 20 KB (4 KB socket buffers each way, bounded outbound queue, replay buffers holding shared payloads); plus TLS state if kizuna terminates TLS | ≤ 200 MB |
| Recent-message caches for active channels (≤ 200 messages each, LRU by weight; optional, ADR 031) | ≤ 120 MB |
| Permission decision cache, per-user state (read-mark coalescing, notification prefs), presence | ≤ 80 MB |
| **L1 cache (moka)**: tokens, profiles, unfurls, KeyCache, per-user "channels I can see" | ≤ 64 MB (hard weight limit) |
| Runtime, allocator, misc | ≤ 60 MB |
| Image decoding child process (separate, only while decoding) | +128 MB cap, outside the kizuna process |

**Shared payloads:** a fan-out event's payload is encoded **once** into an `Arc<[u8]>`. Each session adds its own small header (its `session_seq` differs per session) and writes both with one vectored write. Queues and replay buffers hold a pointer to the payload, not a copy. That keeps per-connection memory under 20 KB.

**CPU on one core:** the hot path is decode → rate limit → cached authorization → encrypt → one transaction → encode the payload once → write to N sockets. The same core also runs Postgres, NATS, Valkey and (unless ADR 037 changes it) Traefik's TLS. CPU is not yet budgeted per component; `loadgen` measures it from 6.1. Background work (jobs, indexing, reconciliation) runs at lower priority behind semaphores and pauses when CPU is above 70 %.

**Dokploy server: 12 GB RAM / 2 vCPU, 96 GB disk** (already large enough for ZITADEL and SpiceDB, so no resize; ADR 016). Hard caps from `deploy/dokploy/*.compose.yml`, one set per environment; "in use" was measured on the dev set, idle, on 2026-12-04:

| Compose service | Container | RAM cap | In use | CPU cap |
|---|---|---|---|---|
| (Dokploy itself) | dokploy, its Postgres and Redis, Traefik | n/a | ~700 MB | n/a |
| `kizuna-vault` | OpenBao 2.7.3 | 192 MB | 72 MB | 0.10 |
| `kizuna-storage` | SeaweedFS 4.56 (`weed server -s3`, leveldb index) | 384 MB | 155 MB | 0.20 |
| `kizuna-infra` | OpenSearch 3.10.1 (heap 512 MB) | 1 GB | 900 MB | 0.60 |
| | OpenObserve 1.2.0 (memory cache 96 MB) | 384 MB | 300 MB | 0.25 |
| | NATS 2.15.3 + JetStream (`GOMEMLIMIT` 100 MiB) | 128 MB | 5 MB | 0.15 |
| | Valkey 9.2.1 (`maxmemory 96mb`) | 160 MB | 3 MB | 0.15 |
| `kizuna-db` | PostgreSQL 18.7 (`shared_buffers` 128 MB) | 512 MB | 23 MB | 0.50 |
| `kizuna-authz` | SpiceDB 1.57.1 (`GOMEMLIMIT` 200 MiB, caches pinned) | 256 MB | 25 MB | 0.30 |
| | SpiceDB's own PostgreSQL 18.7 (`track_commit_timestamp = on`) | 256 MB | 75 MB | 0.20 |
| `kizuna-identity` | ZITADEL 4.21.0 (API, Console, OIDC) | 512 MB | 76 MB | 1.00 |
| | ZITADEL Login V2 (Next.js) | 256 MB | 84 MB | 0.50 |
| **Total caps, one environment** | | **~4.0 GB** (+ Dokploy) | ~2.4 GB | 4.0 (caps, not reservations) |

A prod set beside the dev set brings the caps to about 8.1 GB of the 12 GB, leaving ~4 GB for the OS and page cache.

**Production should get its own app node.** Today everything, prod included, runs on this one server (owner decision 2026-12-04), so one disk holds the data, its backups and the KEK. That is acceptable only with the mandatory off-site copy (ADR 034); a separate app node remains the target and needs no change to the compose files.

### 12.1.1 Growth roles (only when needed)

| Role | Scales with | When to split it out |
|---|---|---|
| gateway | concurrent connections | > 10k connections per vCPU |
| core | active channels and users, message rate | sustained > 1,000 msgs/s per vCPU |
| worker | job and event backlog | job latency SLO burning |
| agents | agent connections | as soon as external agents are enabled in production (isolation) |

### 12.2 Membership: NATS KV (with clustering)

With clustering (15.5), each node writes `nodes.{node_id}` (roles, version, address) into the NATS KV bucket `kizuna_nodes` every 1 s with a 5 s TTL, and watches the bucket. That gives a live member list with no extra consensus system. A single node runs none of this.

### 12.3 What NATS carries

NATS is internal only, with one user per role and subject permissions (ADR 032). On one node it carries nothing on the hot path.

| Pattern | Subjects / buckets | Used for | From |
|---|---|---|---|
| **JetStream streams** (durable) | `evt.{context}.…`, `AUDIT`, `DLQ` | Domain events between contexts, audit pipeline, dead letters (Database doc §9) | the first high-volume consumer (search, 12.2) or clustering; before that the Postgres outbox serves `EventBus` |
| **Core pub/sub** (fast, best effort) | `rt.ch.{channel_id}`, `rt.ws.{workspace_id}.activity`, `rt.user.{principal_id}`, `rt.presence.{ws}.{shard}` | Realtime fan-out between nodes, presence, typing | clustering |
| **Request / reply** | `cmd.node.{node_id}` | Node-to-node commands, only if a router is adopted (§12.4) | clustering, if needed |
| **KV buckets** | `kizuna_nodes` (TTL 5 s), `kizuna_config`, `kizuna_flags` | Membership, live config, feature flags | clustering |
| **Cache invalidation** | `cache.inval.{kind}`, revocations | Tells every node to drop L1 entries and cached permission decisions (§12.6) | clustering |
| **Ops stream** | `ops.>` (JetStream, 1 h) | `kizuna ops` CLI across nodes | clustering |

### 12.4 Fan-out and placement (with clustering)

- **Order needs no owner.** Postgres sequences each channel (ADR 031), so any node can accept a send for any channel. Nothing needs ownership or a fence for correctness.
- **Fan-out:** after commit, the node that handled the send publishes once to `rt.ch.{id}`. Each gateway node subscribes to `rt.ch.{id}` **once**, ref-counted by its local viewers, and fans out in memory. Bus traffic is O(gateway nodes), not O(sessions). On a single node the in-process broadcast hub does this and NATS is not involved.
- **Placement is optional** and decided at 15.5. Rendezvous hashing of `channel_id` over live nodes, with KV leases and a router, would only improve cache affinity (recent messages, typing). Adopt it only if measurements show the caches need it.
- **Unread indicators** for channels you are not viewing come from tiny `ws:{id}:activity` events, so we never push full messages to every member of a huge community.
- **Large communities:** the member list and presence are **range-subscribed** (only visible rows), as Discord does.

### 12.5 Data tier scaling

| Stage | Trigger | Action |
|---|---|---|
| 0 | **Design point** | One node, 1 vCPU / 2 GB: `kizuna` + Postgres co-located; WAL archived to SeaweedFS and copied off-site |
| 1 | CPU > 70 % sustained or RAM budget exceeded | **Scale up** the same node (2–4 vCPU / 4–8 GB) and raise the concurrency settings. No architecture change |
| 2 | RPO 0 required, or Postgres competes with the app | Move Postgres to its own small node and add a **synchronous standby** (RPO 0, automatic failover with Patroni) |
| 3 | One app node is not enough | 2+ `kizuna` nodes (same binary), 3-node NATS cluster (JetStream R3), Valkey L2 with a replica, NATS membership and cache invalidation (§12.2–12.4, §12.6); dynamic DB credentials and internal mTLS from OpenBao (ADR 034). Any node writes any channel (ADR 031). History reads go to replicas when `replica_lsn ≥ required` |
| 4 | Write IOPS > 60 % sustained or `messages` > ~1 TB | Move `messaging` to its own Postgres cluster. Per-context schemas make the data move simple; transactions that span `messaging` and other modules must be split first (ADR 033) |
| 5 | A single messaging cluster saturates | **Citus**: distribute the `messaging` tables by `channel_id` across worker nodes (co-located, so a channel's history stays on one node), behind the `MessageStore` port |
| 6 | Multi-region / residency | **Cells**: an independent full stack per region. A tiny global directory maps `workspace → cell` |

---

### 12.6 Caching architecture

**Goal:** serve hot reads from memory, keep Postgres for truth, and never serve a revoked permission.

```mermaid
flowchart LR
  REQ[Command / query] --> DC["Decision cache<br/>(principal, channel) · per node"]
  DC -- miss --> SPI[(SpiceDB)]
  REQ --> L1["L1: moka (in-process)<br/>µs · per node"]
  L1 -- miss --> L2["L2: Valkey (shared)<br/>with clustering"]
  L2 -- miss --> PG[(PostgreSQL 18)]
  L1 -- "miss (one node)" --> PG
  PG -- fill --> L1
  W[Writes] --> PG
  W -- "after commit: drop local entries;<br/>cache.inval.* over NATS once clustered" --> L1
  W -- "revocation at commit (revocations win)" --> DC
  SPI -- "Watch: changed relationships" --> DC
```

| Level | What lives there | Consistency | Bound |
|---|---|---|---|
| **Permission decisions** (per node) | (principal, channel) → allowed permissions, from SpiceDB `check`; per-user "channels I can see" from `LookupResources` (the search filter) | Revocations applied locally at commit (they win); everything else invalidated by SpiceDB Watch, scoped to the changed workspace (a channel or role change maps to its workspace). Relationships that expire send no Watch event, so their ends (`until`, `upper(during)` in Postgres) become invalidation marks at end + 1 s and end + 15 s. While Watch keeps checkpointing, a decision lasts until a 10-minute safety net; when Watch goes quiet, freshness counts from its last checkpoint and falls back to 30 s. Reads after a grant use `at_least_as_fresh` with the stored ZedToken (ADR 028) | Weight limit; dropped whole after a Watch gap |
| **Recent messages** (optional, ADR 031) | The last ≤ 200 messages of active channels, so the first history page rarely hits the DB | Updated after commit (and from `rt.ch` events once clustered); a cache, never the sequencer | LRU by weight |
| **L1: moka** (per node) | Session-token → principal (30 s), principal profiles / display names (5 min), channel → workspace, link unfurls, KeyCache (DEKs, 1 h, zeroized; kept while OpenBao is unreachable) | Dropped after commit by local writers (and by `cache.inval.*` once clustered); every entry has a TTL as a safety net | 64 MB weight limit, TinyLFU eviction |
| **L2: Valkey** (with clustering) | Sessions (for cross-node auth), **rate-limit buckets** (cluster-wide), presence snapshots, hot query results (member list pages, channel lists, pins, unread counts), unfurl cache, search "recent" results, OpenSearch query cache keys | Cache-aside with versioned keys (`v{schema}:{kind}:{id}:{version}`); writers `DEL`/`SET` after commit | `maxmemory 128mb`, `allkeys-lfu`, no persistence |
| **Shared payloads** | Each fan-out event's payload encoded once and shared by every recipient; a small per-session header is added at write time | Immutable | Freed after delivery |
| **Postgres** | `shared_buffers` + OS page cache; monthly partitions keep hot data small | Native | §12.1 |
| **Client** | Encrypted SQLite cache + in-memory stores; images by content hash | `channel_seq` deltas | ~500 MB disk |

**Rules**
1. **No plaintext user content in Valkey.** Only IDs, counters, metadata, and ciphertext with its `key_id`. Decrypted text exists only in process memory and on the client.
2. **Revoked permissions never linger.** Revocations reach the decision cache at commit, before SpiceDB has them; Watch invalidates everything else; each decision also has a maximum age. Once clustered, revocations also go to other nodes over NATS, and a lost one is still bounded by the maximum age.
3. **Stampede protection:** moka `get_with` coalesces concurrent misses; with Valkey, fills take a short lock key (`SET NX PX 2000`); TTLs get ±10 % jitter.
4. **Data caches fail open to the database; permissions fail closed.** If Valkey is down, reads go L1 → Postgres and rate limits fall back to per-node buckets. If SpiceDB is down, uncached checks are denied (§10).
5. **SpiceDB reads take turns.** SpiceDB refuses rather than queues when its connection pool or memory runs out, so each node sends at most 8 checks/lookups at once (twice SpiceDB's read pool), first come first served; the breaker's timeout starts only when a call reaches SpiceDB. A read that waits more than 2 s is answered busy: denied, not cached, not counted as an outage (`kizuna.authz.spicedb.busy`). Writes and Watch don't wait in line.
5. **Observable:** hit ratio, evictions, fill latency and memory for every cache kind (including the decision cache) feed the OpenObserve **Cache** dashboard.

## 13. Observability

**One container, OpenObserve.** Dokploy handles deploys and restarts; the `kizuna` CLI shows live in-process state. There is no in-app operator console (dropped 2026-12-04). No Prometheus, no Grafana (no Loki, Tempo, Mimir or Alertmanager either): OpenObserve stores, queries, dashboards and alerts on all three signals (ADR 025).

```mermaid
flowchart LR
  APP["kizuna (every node)<br/>tracing + metrics + logs"] -- "OTLP/HTTP protobuf (batched, bounded queues)" --> OO["OpenObserve<br/>(one container)"]
  NATS[NATS /varz /jsz] -. sampled by kizuna, re-exported over OTLP .-> APP
  PG[(Postgres pg_stat_*)] -. sampled by kizuna .-> APP
  VK[(Valkey INFO)] -. sampled by kizuna .-> APP
  HOST["Host checks (Dokploy side or an OpenObserve agent)<br/>OOM kills · disk · pg_stat_archiver"] -- "independent of kizuna" --> OO
  OO --> UI["Dashboards · log search · trace explorer · alerts"]
  APP -- "live state" --> CLI["kizuna CLI<br/>(doctor, ops, jobs, dlq)"]
```

| Signal | Implementation |
|---|---|
| **Wiring** (`platform/telemetry`, slice 0.3) | Application code uses only `tracing`. The `kizuna-telemetry` crate connects it to stdout and to OpenTelemetry 0.33 → OTLP/HTTP (protobuf) → OpenObserve (`/api/<org>/v1/{traces,logs,metrics}`, basic auth resolved like every secret: env → OpenBao → secrets dir). Configured by `[telemetry]` and `[openobserve]`. One blocking HTTP client shared by the three exporters; exporters start before and flush after the Tokio runtime |
| **Traces** | `tracing` spans → `tracing-opentelemetry`. Every HTTP request gets a server span that **continues the caller's W3C `traceparent`** and returns its trace ID in `x-trace-id`; the desktop sends a `traceparent` on every request, so a click opens that exact trace. Later, trace context travels **inside in-process messages** (`Envelope<M>{ ctx, msg }`), NATS headers, outbox rows and job rows, so one trace follows client → gateway → DB → outbox → consumer → OpenSearch. **Head-sampled** (parent-based, `sample_ratio`; 1.0 in dev). Tail sampling ("all errors and slow requests, 5 % of the rest") needs a collector in front of OpenObserve; revisit when volume requires it. Span events are not recorded: events travel once, as logs |
| **Metrics** | OpenTelemetry metrics API → OTLP push every `metrics_interval_secs`. Now: `http.server.request.duration` (route *template*, method, status) and `process.cpu.utilization` / `process.memory.usage`. Planned: golden signals per command; **task metrics** (queue depth, handler time, slow handlers, panics, restarts of long-lived tasks), circuit-breaker state per dependency, **authz** (decision-cache hit ratio, authz relay lag, Watch lag); gateway; DB pools and `pg_stat_io`; NATS (stream and consumer lag, from `/jsz`); Valkey (hit ratio, memory); OpenSearch (index lag, query latency); jobs. **No `/metrics` endpoint** (ADR 025). **No exemplars yet:** the Rust OpenTelemetry SDK (0.33) does not record them, so a metric point cannot name its trace. Request ↔ trace ↔ log correlation goes through the trace ID on spans and logs; the request's own duration is on its span |
| **Logs** | `tracing` events. Stdout: compact text (ANSI only on a terminal). OpenObserve: OTLP log records carrying the active `trace_id` and `span_id`, so OpenObserve's "View trace" / "View logs" links work in both directions |
| **Redaction** | By field name (`password`, `pin`, `secret`, `token`, `authorization`, `cookie`, `email`, `phone`, `api_key`, …; whole words, so `pin_hash` is caught and `spinner` is not), applied on **all three paths**: the stdout formatter, a span processor (span and span-event attributes) and a log processor (log attributes). `kizuna_config::Secret` prints `[redacted]`. Message text is not inspected: secrets must never be interpolated into messages |
| **Dashboards and alerts** | OpenObserve dashboards and alerts, **kept as code** in `deploy/openobserve/` (`dashboards/`, `destinations/`, `alerts/`) and applied by `kizuna doctor --apply-observability` (matched by title or name; UI edits are overwritten). Alerts are emailed to `[openobserve] alert_email`, else to the OpenObserve account kizuna signs in with (OpenObserve only emails members of its organisation). In dev OpenObserve sends through Mailpit, so alert mail shows at `mail-dev.bitbound.app` and never leaves the server; prod's SMTP stays off until the relay is chosen (ADR 027). SLO burn-rate alerts: delivery p99 < 100 ms, send success ≥ 99.9 %, connect success ≥ 99.9 % |
| **`kizuna` CLI** (operators, audited) | The *live* view and actions: `kizuna doctor` (`--apply-observability` applies the dashboards and alerts), `kizuna ops tree` / `events` (`nodes` once clustered), `kizuna jobs …`, `kizuna dlq replay`. It works even if OpenObserve is down, because it reads in-process state and ring buffers (and the NATS ops stream once clustered). The live state is served as JSON at `/opsz` on a separate **admin listener bound to loopback only** (`[server] admin_listen`, default `127.0.0.1:7401`; config refuses any other address), never on the public listener; every read is logged. An operator runs the CLI on the node, or in its container (`docker exec … kizuna ops tree`). Chaos stays dev and staging tooling: `tools/chaos` with Toxiproxy, and `kizuna ops kill-task` and `kill-session` only on a node with `[server] chaos = true` (§5.4) |
| **Health and diagnostics** | `/livez` (the process is up; the container health check uses it, so a dependency outage never restarts kizuna), `/readyz` (**Postgres reachable and not draining**, nothing else, ADR 034; it gates deploys and new connections; while draining it answers 503 with `"draining": true`; state *changes* are logged, steady state is silent), `/diagz` (version, uptime, live CPU/RSS, telemetry link template; shown in the desktop Diagnostics panel) |
| **Host-level monitoring** | Infrastructure metrics sampled by kizuna vanish exactly when kizuna is down or crash-looping. So host alerts (OOM kills, disk space, container restarts, `pg_stat_archiver` failures, since WAL archiving to a down SeaweedFS fills the app node's disk) come from the Dokploy side or an OpenObserve agent, not from kizuna |
| **Resilience** | Exporters use bounded batch queues (2,048 spans / 2,048 log records) and a 5 s HTTP timeout; when full, new telemetry is dropped. If OpenObserve is unreachable, requests are unaffected (verified: sub-millisecond `/readyz` with OpenObserve down) and shutdown stays bounded (3 s). Telemetry never blocks or slows the app |

## 14. Deployment and operations

- **Dev:**
  - On Dokploy (shared dev infrastructure, **public**: `<svc>-dev.bitbound.app` over HTTPS or TLS, each service behind its own credentials, so every laptop and the dev server share one state): Postgres (`kizuna-db`), OpenSearch, OpenObserve, OpenBao, SeaweedFS, NATS (WebSocket), ZITADEL (`idm-dev.bitbound.app`) and SpiceDB, with a `kizuna-dev` database, index prefix, org, namespace and bucket. Valkey is never public. Dev holds no real data (the data gate, ROADMAP).
  - On the Mac: `brew install nats-server valkey` (`nats-server -js`) for a local NATS and cache; the installed Redis 8 also works. Postgres.app **18.7** only for working offline.
  - `kizuna doctor` checks every dependency and version, and `just dev` runs the server plus the desktop client.
  - Local cluster test (with clustering, 15.5): `just cluster 3` starts three `kizuna serve` processes against the same Postgres and NATS.
- **Prod (Dokploy):**
  - App node: a compose app with `kizuna` (distroless, ~25 MB), `nats` (official image + `deploy/nats.conf`) and `valkey` (official image + `deploy/valkey.conf`), plus Postgres 18 (Dokploy-managed or native). NATS and Valkey are **internal only**: no Traefik route, no published port, one NATS user per role with subject permissions, monitoring port closed (ADR 032).
  - Dokploy server: the `kizuna-vault`, `kizuna-storage`, `kizuna-infra`, `kizuna-db`, `kizuna-authz` (SpiceDB with its own Postgres) and `kizuna-identity` (ZITADEL and its login UI, `idm.bitbound.app`, behind Traefik; data in its own database in `kizuna-db`) compose services from `deploy/dokploy/`. In prod only ZITADEL has a hostname; every other service is reached on the private network, and by an operator through an SSH tunnel to loopback-only ports (`just tunnel`). Traefik (from Dokploy) terminates TLS and proxies the WebSocket for now (ADR 037 proposes kizuna-side TLS or TCP passthrough). The container restart policy is `unless-stopped`, with memory limits matching §12.1.
- **Backups (ADR 034):** pgBackRest keeps 35 days of PITR in SeaweedFS, with no monthly full backups. ZITADEL's data is in Postgres, so pgBackRest covers it. OpenBao raft snapshots are kept as well; OpenBao changes rarely, so a snapshot also follows each `kizuna keys rotate-kek`. Everything is copied off-site with rclone to a second provider (to be chosen); the copy is mandatory before real data. The OpenBao seal key, root token and recovery keys are kept offline. SpiceDB's datastore is not backed up: it is rebuilt from Postgres. One restore drill runs before testers get real accounts.
- **Release pipeline:** build (reproducible, static musl) → test (including the 1 vCPU / 2 GB load test) → SBOM → sign (cosign) → image push → Dokploy deploy → `/readyz` gate (Postgres only) → automatic rollback to the previous image if readiness or the SLO evaluator fails within 10 minutes. **A dependency blip must not roll back a good image:** errors raised while a dependency's breaker is open (OpenBao, SpiceDB, ZITADEL, NATS, Valkey, OpenSearch) don't count toward the rollback decision.
- **Graceful shutdown (per node):** on SIGTERM (Docker, Dokploy) or Ctrl-C. Built in 2.1: `/readyz` → 503 draining, the public listener stops accepting and open requests finish (10 s), then the admin listener, the long-lived tasks and the kernel stop, each within its grace period; steps 2, 4 and 5 join as sessions, jobs and relays arrive.
  1. `/readyz` goes false, so the LB stops sending new connections.
  2. Sessions get `Control.Reconnect{after_ms: 0–30 000 jittered}` and drain.
  3. In-flight requests finish (a send is one transaction). Once clustered, the node marks itself `draining` in NATS KV.
  4. Job workers stop (within their 5 s grace); a job still running then is cut off and returns to the queue when its lease runs out (30 s), then runs again (§7.2).
  5. The outbox relay, the authz relay and the event consumers save their cursors; once clustered, the node deletes its membership key. The process exits.
- **Migrations:** expand → deploy → contract, never locking DDL (`squawk` in CI). Migrations run as a job before the rollout.
- **Runbooks:** one per failure-table row (§10). Each is exercised in quarterly game days.

---

## 15. Client runtime architecture (GPUI desktop)

### 15.1 Structure

This section describes the client as it is built today (2026-12-10). What is marked **planned** is not built yet; the task named with it ([CLIENT-WORKLIST.md](CLIENT-WORKLIST.md)) builds it. The target structure is ADR 038's, below the diagram.

```mermaid
flowchart TB
  subgraph Main["Main thread (GPUI foreground executor)"]
    V["Views (apps/kizuna-desktop, features/*)"] -- "observe the watches of their topics" --> S["Session (client/session): runs effects; one Watch entity per topic"]
    S -- "intents, poll(now)" --> EN["Engine, portable (client/engine): topics, effects, notices"]
    EN --> ST["Stores, plain Rust (client/store): Workspaces, Channels, Messages, People, Presences, Layout, Invitations, Dms, Threads, Forums, Pins, Saved, Scheduled, Drafts, HeldMessages, TypingNow, ReadStates, Notifications, Uploads, Downloads, ChannelFiles, Access, AuditLog, DataRequests, Sessions, Settings"]
    EN --> BE{"Backend: send, poll(now), next_wake"}
    BE --> LH["LiveBackend handle"]
    BE --> MOCK["MockBackend (tests, Sample): scripted data + fault injection"]
  end
  subgraph Net["Connection thread (kizuna-live, current-thread Tokio runtime)"]
    LIVE["Connection: WebSocket, version handshake, heartbeats, backoff, in-memory outbox"]
  end
  LH -- "Commands (unbounded channel)" --> LIVE
  LIVE -- "Events (bounded queue) + news()" --> LH
```

- **Threading:** GPUI owns the main thread.
  - The `Engine` (`client/engine`, C13, C14; portable) owns the `Backend`, the stores and the account, and decides what to send and what changed. `Session` (`client/session`, slice 1.11) is the GPUI entity that drives it: it hands it intents, polls it from GPUI timers (`next_wake`) and the backend's `news()`, and runs its effects (keeping or forgetting the session through the vault, ending it at the server, announcements). Each poll applies every event that arrived, in one update.
  - `LiveBackend` (`client/host-native`, slice 2.3) runs the socket on its own thread with a small Tokio runtime. TLS, the WebSocket and protobuf decoding happen there; the main thread receives ready `Event`s. The `Backend` trait is sans-IO (`send`, `poll(now)`, `next_wake`), so `MockBackend` needs no thread at all. Its time is a `Moment` (`client/core/src/time.rs`, C6): whole milliseconds on the host's monotonic clock. `Session` turns the executor's `Instant` into one with `HostClock` (`client/host-native/src/clock.rs`); `LiveBackend` hands a reconnect's time over at `poll`, as the wait left after the caller's `now`.
  - HTTP calls (the server's sign-in settings, who is signed in) run on GPUI's background executor. Uploads (C24) each stream on a thread of their own, never whole in memory (`client/session`'s `transfers`, host-native's `media`); the session hands the engine their progress a few times a second and their end once. A ready data export (C25) is saved the same way, from the export endpoint into a temporary file beside the one the person chose (owner-only), renamed into place once whole (`client/session`'s `exports`, host-native's `compliance`).
- **Hand-over between the threads:** commands go to the connection thread on an unbounded Tokio channel (the connection holds at most `MAX_UNANSWERED`, 1,024, unanswered; one more is refused at once), and events come back on a bounded queue (`live_backend/handover.rs`, C11) that each poll takes whole. A burst is applied in one update. Each poll then notifies the one small entity (`Watch`) of each topic that changed (however many events changed it), so only the views observing it wake, and emits one `SessionEvent` per changed topic, plus one per notice (a reply, a welcome, a send that landed, an old build, the server signing the person out). The session itself is notified only for what the binding keeps (the announcement, the identity host).
  - **Falling behind** (C11): past `HANDOVER_LIMIT` (1,024) events waiting, pushes are left out (never answers, nor the connection's own changes; a round trip replaces the one before it), and the next poll ends with one `Event::Resync`. The server's `Control.Resync` is the same event. The engine then fetches again everything a new signed-in connection does (below), on the same connection.
  - A view wakes only for the topics it shows (C16): it observes their watches, and a `Feed` rebuilds its view model (`client/view`) and redraws it only when the model changed. `RenderCounts` counts each region's renders in tests, so a screen's tests show a change redraws only the regions that show it.
- **Rendering performance:** the kit's virtual list is built on GPUI's `list()`, keeps measured heights and remeasures a row that changes.
  - **Built** (C31): a message's body is parsed once per version where its frame is decoded, on the socket thread, never on the main thread. `MessageKind::Text` holds a `Body`: the server's plain text and its render form (`client/core/src/backend/body/`, re-exported by `client/view`'s `body`): blocks (paragraphs, list items numbered per level, quotes, code blocks) of spans (text with its marks and links, mentions by id), and the emoji of a body of only emoji. The protocol reads the wire's `rich` blocks only when the contract's own `formatting::checked` takes them; anything else is shown as its plain text. A form holds at most `BODY_MAX` characters, line breaks and mentions (more is cut, never a panic), links are http, https or mailto only, and every copy of the message (the stores, a reply's quote, view models) shares the one form (`Arc`). The person's own send or edit shows its plain words, built when the server answers, until the server's copy arrives.
  - GPUI decodes images at full size. **Planned:** images scaled down off the main thread and freed from the atlas when they leave (the same rules; no task yet).
- **Offline:** what is built is the connection's own outbox, in memory.
  - Commands sent while not connected are queued and go out once connected. Commands unanswered when the connection dropped go again with the same idempotency key, so the server runs each once.
  - On every signed-in connection the server didn't resume (and on a resync) the engine fetches the workspaces, the opened workspaces' channels and the preferences (with the layout) again (the sessions list, your invitations, the DMs, the followed threads, each open forum's first page, each open pins panel, the saved and scheduled messages, the drafts, each open held queue, the read states, the inbox's open tab, the notification preferences, each shown channel's files and what was loaded of access (roles, permissions, screening, automod, the first page of bans, channel lists) too, once a screen asked for them), subscribes again (to the channels, and to the presence of the people being watched), and catches up with one resync from where each channel is (`fetch_channel_deltas`, C22: the messages that came meanwhile and the edits, deletes and threads too; a channel the server can't give as deltas, too far behind or older than its log, or every window if the resync fails, loads its next newer pages instead), with the newest page for a window that has none. The read states that come bring the heads of conversations not known yet (`fetch_channel_deltas` from nothing, heads only, C23). The simulation (Sample mode, no server) has no account, so it fetches no sessions list, preferences or layout: their screens show the defaults.
  - After a blip the session is resumed when the server still holds it (the events missed are replayed and nothing is fetched again); otherwise the catch-up above runs (O1, §9.2). It runs on a resumed connection too when pushes were left out while down, when a fetch gave up since the last catch-up, and on the first connection after a sign-in. A gap in a channel waits 2 s from when an event or the heartbeat's head showed it before it is asked for.
  - **Built (O3):** the local store. The engine's port, `LocalStore` (`client/engine/src/local_store/`), keeps tables (`Snapshots`, `Outbox`) of byte keys and values in byte order, the engine's own layout version (`format`), batches applied all or none, and a wipe; `MemoryStore` serves tests and the simulation, and `conformance::check` is what every store must pass. The desktop's is `client/host-native/src/local_db/`: one SQLCipher database per account (`local/<name>/store.db` in the app's state folder, `<name>` a stable hash of the server and the person; folders 0700, files 0600), a random 256-bit raw key made with it and kept only in the OS keychain ("Kizuna database"), numbered migrations under `user_version`, WAL with `synchronous = NORMAL` (O4 decides whether the outbox needs `FULL`). A lost or wrong key, a build without SQLCipher, or a database from a newer build fails closed and is left untouched; wiping deletes the key, then the files. Nothing uses it yet, and nothing wipes it on signing out until O4 and O5 open it.
  - **Built (O5):** the app opens from the local store, then syncs deltas by `channel_seq` (`client/engine/src/snapshots/`). The engine keeps snapshots in the store's `Snapshots` table, keyed by the person's id: the rail, each rail workspace's channel list, the channels open, and each open window that is at its newest (its newest `HISTORY_PAGE_MAX` messages, with what they quote and their thread summaries), as JSON values of the engine's own, checked when read (a damaged one is dropped and logged; another person's are deleted unread). They are written `SNAPSHOT_EVERY` (5 s) after a change, at once when the computer sleeps and as the app quits. Handed the store (`Engine::open_local`, before the first poll), the engine restores them into its empty stores, so the window shows the last state at once, offline too, and the launch doesn't wait for the network; the connection then fetches the lists and resyncs each window from its last `channel_seq`, and what the server no longer lists goes, as does the window of a channel refused, archived or in a workspace gone. Only the rail's workspaces and the channels their lists hold come back, and what came back isn't written again until it changes. Signing out or in wipes them with the outbox; a launch with nobody signed in wipes that server's databases (never another server's; a keychain that can't be read, or an entry that doesn't read back, wipes nothing), and a sign-in the vault couldn't keep wipes its database as the app quits. Database names begin with the server's hash, so a server's are found together. Not kept: names, read states, the workspace policy (F-O5).
  - **Built (O4):** the outbox kept in the local store, so it survives quitting (`client/engine/src/kept_outbox/`): each send is written as it is queued (keyed by the person's id and the order written), rewritten when its idempotency key or state changes, and deleted once answered, discarded or signed out; held-for-review sends aren't kept. Handed a store (`Engine::keep_outbox`), the engine sends what was on its way again under the key it went with (`Backend::key`, `Backend::send_keyed`; the live connection's key is its run's random prefix and the command id, and a kept send keeps its earlier one), in the order written. The server keeps a key for `IDEMPOTENCY_WINDOW_HOURS` (24, in the envelope contract; the server checks it matches the infra module's `RETENTION_HOURS`), so only a send written within that window goes again by itself; an older one, or one that had failed, shows as not sent (Retry or Discard), because the server may have run it and forgotten the key (6.7). Another person's rows are never read; signing out wipes the store. At most `OUTBOX_MAX` (200) sends and `OUTBOX_BYTES_MAX` (2 MiB) of words wait. A store that fails is let go and the outbox stays in memory. A kept send whose message arrives with the key it was kept with leaves the outbox (O7, §9.1). **Built (O5):** the session opens the signed-in person's database as it starts and after each sign-in, and hands it over; one that can never be read (a lost key, a damaged file) is wiped and started over, any other failure leaves the outbox in memory; the session wipes the person's database when their session ends, even one it couldn't open.
- **Lifecycle:** **built** (O2): `Intent::Lifecycle` carries `Suspend`, `Resume` and `NetworkChanged` (`client/engine/src/lifecycle.rs`) to the backend and the protocol connection (`client/protocol/src/connection/lifecycle.rs`). Asleep, the socket is closed with a goodbye, nothing is timed (`Status::Suspended`, quiet) and commands wait in the outbox; waking reconnects at once with the backoff started over; within the server's minute the session resumes (what was missed is replayed, nothing fetched again), past it the connection resyncs (§9.2). A network change pings a live connection and replaces it at once if the ping goes unanswered for 3 seconds; a connection waiting to retry retries at once. On desktop `Session::follow_os` (`client/session/src/os.rs`) wires GPUI's `on_system_sleep` and `on_system_wake` (macOS `NSWorkspaceWillSleep`/`DidWake`, Windows `WM_POWERBROADCAST`, Linux logind `PrepareForSleep`) and, for a live session, looks at the default route every 5 seconds (`client/host-native/src/network.rs`: a UDP socket connected to a documentation address, nothing sent), since no safe push API for network changes is available without new dependencies. The v2 app calls `follow_os` once at launch (S1). Windows and Linux run the same code but are untried until V4.6.
- **Failure isolation in the client:** the aim is that the UI never crashes because the network did.
  - Built: a lost connection reconnects with backoff, and the UI shows "Reconnecting".
  - **Planned:** today nothing catches a panic on the connection thread; it would end the thread and the connection with it. The socket thread will catch a panic and reconnect (O6), and the portable crates deny `unwrap`, `expect`, unchecked indexing and `panic!` outside tests, so the engine stays panic-free (C5).

**Where it is going (ADR 038).** The logic moves into portable crates that Flutter can reuse later:

```
contracts/*              wire protocol and catalog, shared with the server (unchanged)
client/                  ── PORTABLE: no gpui, no sockets, threads, clock or keychain; CI-checked for wasm32
  core          domain types, Backend trait, MockBackend (test fixtures), rules
  protocol      sans-IO connection (handshake, heartbeat, backoff, outbox, resend, resume),
                one module per context covering the whole catalog, typed IDs, ApiError{code}
  store         Workspaces, Channels, Messages, People, …, derived values (unread defined once)
  engine        orchestration: intents in → effects + changed topics out
  view          view models: message rows, day dividers, sidebar sections, labels, a11y text
  rich-text     editor model (unchanged; already portable)
client/host-native       ── I/O: socket thread (tokio-tungstenite + rustls), HTTP, keychain,
                            sign-in loopback, the SQLite + SQLCipher local store (O3)
client/session           ── the GPUI binding, thin: drives the engine, one small entity per topic
client/ui-kit, client/ui-gallery, features/*, apps/kizuna-desktop   ── v2 (ADR 039)
```

- Dependencies point one way: `features → session → engine → store / protocol / view → core → contracts`, and `features → ui-kit`.
- The desktop engine stays on the main thread, driven by GPUI timers through `Session`; the socket thread decodes. There is no actor runtime, snapshot copying or serialization layer on the desktop.
- The work list builds it in order: `host-native` split out (C1, done), the stores moved (C2, done), the portability checks (C3–C5), the time type, `ApiError` and typed IDs (C6–C8), the connection as a state machine (C9–C11), the wire mapping per context (C12), the engine (C13, C14, done) and the thin binding (C15, C16), the whole catalog (C19–C25), then offline (O1–O6).

- **Sign-in:** the app opens the system browser at ZITADEL (to sign in, or with `prompt=create` to create an account) and receives the result on a loopback listener (`http://127.0.0.1:<port>/callback`, or `[::1]`; any free port, RFC 8252 §7.3 and §8.3), as an OAuth2 public client with PKCE and no secret (RFC 8252, ADR 027). The client ("Kizuna desktop" in the project "Kizuna") is made as code by `deploy/dokploy/scripts/zitadel-configure.sh`; its ID is public and sits in `[zitadel] desktop_client_id`. It trades the ID token for a kizuna session token, kept in the OS keychain (§9.6). The app never handles a password.
- **Version handshake:** `Hello` carries the client version. A client below the server's minimum shows "Update to X" with a link to the release (ADR 035), so old builds stop cleanly before a self-updater exists.

### 15.2 Evaluation: do we need a local-first sync engine (ElectricSQL and similar)?

**Question:** should the client's offline cache and realtime sync use an off-the-shelf local-first sync engine instead of our own protocol (`channel_seq` + resume/resync + offline outbox + SQLite cache)?

**Candidates** (licences and activity checked on GitHub, 2026-12-02):

| Tool | What it does | Licence | Client languages | Server side |
|---|---|---|---|---|
| **ElectricSQL** | Streams Postgres "shapes" (table + WHERE) to clients over HTTP via logical replication; read-path sync, writes go through your API | Apache-2.0 | TypeScript first; plain HTTP protocol | Elixir service + Postgres logical replication slot |
| **PowerSync** | Postgres → client SQLite via sync rules; upload queue for writes | Repository reports Apache-2.0 (check the service's terms before adopting) | Dart, JS, Kotlin, Swift (no Rust/GPUI SDK) | Node service + replication slot (+ its own storage) |
| **Zero** (Rocicorp) | Query-driven sync with a client cache and optimistic mutators | Apache-2.0 | TypeScript | Node service + replica (SQLite) |
| **Replicache** | Predecessor of Zero | (archived) | TypeScript | n/a |
| **LiveStore** | Event-sourced reactive SQLite in the client | Apache-2.0 | TypeScript | sync backend of your choice |
| **Triplit** | Full-stack syncing database | AGPL-3.0 | TypeScript | own server |
| **cr-sqlite** | CRDT multi-writer SQLite extension | MIT | Rust/C extension | peer-to-peer or relay |
| **sqlite-sync** (SQLite AI) | CRDT-based sync for SQLite | Apache-2.0 | C extension | their sync service or your own |
| **Turso / libSQL** | SQLite-compatible database with embedded replicas | MIT | Rust | Turso server |
| **Automerge / yrs (Yjs)** | CRDT documents (not databases) | MIT | **Rust cores** | any relay |

**Assessment against our requirements:**

| Requirement | Off-the-shelf sync engines | Our protocol |
|---|---|---|
| **Server-held encryption keys** (crypto-shredding, Database doc §11.4) | Row-sync engines replicate *stored rows*, which hold **ciphertext** the client cannot decrypt. We would have to give clients the DEKs, which would break crypto-shredding and the threat model, or store plaintext, which would break compliance | Server decrypts per request after the permission check |
| **Permission model** (SpiceDB relationships: roles, grants, channel access, timeouts, mutes) | Shape `WHERE` clauses and sync rules cannot express our evaluator. We would need an authorising proxy in front of every shape, duplicating the Access context | `Authorizer` on every command and subscription |
| **Realtime latency** | Path is commit → WAL → logical replication → sync service → client, which adds hops and seconds of jitter under load | commit → in-process fan-out → socket (≈ ms) |
| **Ephemeral data** (typing, presence) | Not in the database, so a second realtime channel is needed anyway | Same socket |
| **Rust / GPUI client** | Mostly TypeScript SDKs; we would reimplement the client protocol in Rust | Native Rust |
| **1 vCPU / 2 GB box** | An extra service (Elixir/Node) of 150–500 MB, plus a **logical replication slot that retains WAL whenever the service is down**, a disk-fill risk on a small box | Zero extra processes |
| **Data shape** | Built for arbitrary, mutable, multi-writer relational data, which is a hard problem | Chat is **append-mostly, naturally partitioned per channel, single-ordered by the server**. Conflicts are almost non-existent (edits are last-writer-wins in server order) |
| **Offline** | Excellent | Good enough: cache + `channel_seq` deltas + idempotent outbox (slice 6.7) |

**Decision: do not adopt one now (ADR 015).** Chat sync is the easy case of sync, and we already have it: a per-channel dense sequence, resume buffers, delta resync and an idempotent offline outbox. A general engine would fight our encryption and permission model, add a service and a replication slot to a 2 GB box, and give us a TypeScript client we don't use.

**What we borrow from them:**
- **Electric's "shapes"** become our explicit subscription scopes (`channel:{id}`, `ws:{id}:activity`, ranges for member lists), so subscriptions stay declarative and testable.
- **Zero/Replicache's optimistic mutators + server rebase** become the client's pending-mutation layer: apply locally, reconcile by `Reply`/`Event`, roll back with Retry.
- **LiveStore's event-sourcing** becomes `messaging.channel_events`, our replayable per-channel event log.

**When to reconsider:**
1. We add **collaborative documents, canvases or whiteboards**. Then embed **yrs or Automerge** (Rust, MIT) *inside* a message/document type, synced over our own socket. That is the CRDT for the document only, not a database sync engine.
2. We build a **web client** and want rich offline queries in the browser. Then evaluate Electric for *public or non-encrypted* read paths only.
3. Clients need to **query large datasets offline** in arbitrary ways. That is unlikely for chat; local FTS over the cache covers search.

---

### 15.3 One client binary

`kizuna-desktop` is **one self-contained executable per platform**. It has no Electron, no webview, no runtime to install and no helper processes.

| Concern | How it stays one binary |
|---|---|
| UI | GPUI compiled in (native GPU renderer per platform) |
| Local database | **Built** (O3): rusqlite with **SQLCipher compiled in**: `bundled-sqlcipher` on macOS (Apple's CommonCrypto, no OpenSSL), `bundled-sqlcipher-vendored-openssl` on Windows and Linux (OpenSSL 3, Apache-2.0, built from source and linked in) |
| TLS | rustls with the Mozilla root set compiled in (`webpki-roots`, `client/host-native/src/gateway.rs`). The OS trust store via `rustls-platform-verifier` is not used yet (no task) |
| Assets | fonts (Inter, JetBrains Mono: SIL OFL 1.1) and icons (Lucide: ISC) embedded at compile time; Fluent translations will be too (none exist yet) |
| Secrets | OS keychain through `keyring` (Keychain / Credential Manager / Secret Service) |
| Updates | Two release channels, **dev** and **prod** ([RELEASING.md](RELEASING.md), `.github/workflows/release.yml`): dev pre-releases `X.Y.Z-dev.N` ("Kizuna Dev") from pushes to `main`, prod releases `X.Y.Z` ("Kizuna") from `vX.Y.Z` tags, both on GitHub Releases with SHA256SUMS, signed ad hoc only (no Developer ID or code-signing certificate yet), and installable side by side. Desktop dev releases pause from the v1 archive (P5) until v2 is usable every day (S13, ADR 039). **Planned** (no slice yet): self-update that downloads the new binary, verifies its **ed25519 signature**, swaps it atomically and relaunches. Until then the minimum-version handshake in `Hello` tells old clients to update (ADR 035) |
| Targets | macOS (universal aarch64 + x86_64), Windows (x86_64, aarch64), Linux (x86_64, aarch64) |
| Size / memory targets | < 40 MB on disk, < 250 MB RAM with 5 workspaces open |

**Packaging caveat (honest):** the executable is self-sufficient, but each OS expects a thin wrapper for a polished install. macOS needs a signed `.app` bundle for notifications, keychain access and Gatekeeper; Windows needs code signing to avoid SmartScreen warnings; Linux ships as the bare binary or an AppImage. Each wrapper contains **the same single binary**. Nothing is split out.

## 16. Agent gateway (Phase 19)

```mermaid
flowchart LR
  LLM[Agent / MCP host] -- "MCP over streamable HTTP<br/>OAuth 2.1 bearer = grant token" --> AGW
  subgraph AGW[Agent gateway role]
    T[Tool registry<br/>generated from proto descriptors]
    AS[Agent session task per connection]
    AP[Approval broker]
  end
  AS -- "Command{principal=agent, on_behalf_of=user, grant}" --> CMD[Same command path as human sessions]
  CMD --> AUTH{"SpiceDB: user's permission & grant scope<br/>(expiring relationships)"}
  AUTH -->|sensitive| AP --> UI[User's GPUI client: approve / deny]
  AUTH -->|ok| CTX[Contexts]
```

- Built with **rmcp** (Apache-2.0). Tools are **generated from the proto Command catalogue**, so there is no separate API to maintain. Channel events are exposed as MCP resources with subscriptions.
- **Grants are SpiceDB relationships (ADR 029).** A grant is a set of expiring relationships for the agent. A permission is allowed only where the user has it **and** the grant covers it, an intersection (`&`) in the schema. SpiceDB enforces the expiry, and revoking a grant deletes its relationships through the authz outbox (§9.7).
- **How MCP clients register is an open question.** The MCP authorization spec expects clients to register with the authorization server; whether ZITADEL can serve that (kizuna creating clients through ZITADEL's API, or dynamic registration), pre-registered clients, or kizuna issuing grant tokens itself is to be decided before Phase 19.
- Agents are principals with their own rate limits, their own task set and their own deployment role. A misbehaving agent cannot starve human traffic.
- Every agent action is audited as `agent X on behalf of user Y under grant Z`.

---

## 17. Architecture decision records (index)

| ADR | Decision | Status |
|---|---|---|
| 001 | Modular monolith with roles, not microservices | Accepted |
| 002 | kameo (built-in OTP supervision, bounded mailboxes) + thin own `kernel`; ractor fallback | Narrowed by ADR 030 (2026-12-04): kameo only for long-lived stateful tasks; most kernel parts deferred to clustering |
| 003 | Protobuf over WebSocket; one Command catalogue for UI, bots and agents | Accepted |
| 004 | Postgres as system of record; per-context schemas and roles | Accepted; runtime roles, pools and outboxes consolidated by ADR 033 |
| 005 | ~~Single-writer ChannelActor + DB epoch fencing for per-channel order~~ | Superseded by ADR 031 (2026-12-04) |
| 006 | Realtime fan-out on core NATS (best effort) + `channel_seq` repair | Amended by ADR 032: in-process fan-out on one node, core NATS once clustered; gap repair also via head seqs in the heartbeat (ADR 035) |
| 007 | Transactional outbox → NATS JetStream for domain events | Amended by ADR 032: outbox behind an `EventBus` port; JetStream from the first high-volume consumer (search, 12.2) or clustering |
| 008 | ~~**Apalis** (+ apalis-postgres) for durable jobs behind a `JobQueue` port~~ | Superseded 2026-12-07 (owner decision, slice 2.7): our own small Postgres queue, `modules/jobs` (§7), because Apalis can't enqueue in the caller's transaction |
| 018 | fastwebsockets for the WebSocket hot path (axum for plain HTTP) | Accepted |
| 009 | Application-level envelope encryption with DEK per (workspace, author) for crypto-shredding | Accepted; key custody changed by ADR 034 (wrapped DEKs in Postgres) |
| 010 | Open-source-only stack with a licence register and CI enforcement | Accepted |
| 011 | Threads are channels | Accepted |
| 012 | ~~Snowflake 64-bit IDs~~ superseded by ADR 020 (UUIDv7) | Superseded |
| 013 | Not E2EE by default (compliance features need server-side access) | Accepted; revisit |
| 014 | Cells for multi-region and data residency | Proposed (growth stage 6) |
| 015 | No off-the-shelf local-first sync engine; own protocol; CRDTs only where merging edits is the point: composer drafts across devices (Loro, ADR 026) and future collaborative docs | Accepted |
| 016 | App node 1 vCPU / 2 GB runs the hot path (`kizuna`, Postgres, NATS, Valkey); OpenSearch and OpenObserve run on the Dokploy server | Accepted; the Dokploy server (12 GB / 2 vCPU) already fits ZITADEL and SpiceDB (ADRs 027, 028), and for now it is the only machine, so it also runs prod's Postgres and kizuna until an app node exists. NATS and Valkey are internal only and off the readiness path (ADR 032) |
| 017 | Reuse existing infrastructure: local Postgres 18 (dev), OpenBao and SeaweedFS on Dokploy | Accepted |
| 019 | **Single clusterable server binary** (`kizuna`) and **single client binary** (`kizuna-desktop`); infrastructure services run alongside (Postgres, NATS, Valkey, OpenSearch, OpenObserve) | Accepted |
| 021 | Two-level cache: L1 in-process (moka) + L2 Valkey, invalidated over NATS | Amended by ADR 032: L1 only on one node; Valkey L2 and NATS invalidation from clustering (15.5) |
| 022 | OpenSearch for search (Tantivy embedded only for `--dev` / fallback) | Accepted |
| 023 | OpenObserve as the single-container observability backend (OTLP). The in-app System Console was dropped on 2026-12-04: OpenObserve (dashboards, alerts), Dokploy (deploys, restarts) and the `kizuna` CLI (live state, job and DLQ actions) cover operations, so the chat client carries no devops UI | Accepted |
| 024 | **Own UI kit (`client/ui-kit`); GPUI Kit not adopted.** Evaluated 2026-12-03: GPUI Kit 0.12 (Longbridge, Apache-2.0) pins the same `gpui-pre =0.3.15`, passes our licence/advisory policy, and has 75+ components. Rejected because (1) its theme expresses colours, fonts and radius but not our depth system (layered elevation, rim light, tactile states) or motion system (springs, choreography), so the defining parts of the design language would fight the library; (2) adopting it ties our GPUI upgrades to its release cadence; (3) owning the components keeps the design language, accessibility and performance (100k-message lists) fully under our control. Cost accepted: we build text input (IME, selection), virtual lists, menus/popovers, dialogs and focus handling ourselves. **Amended 2026-12-09 (owner; work-list A3, after the R2 spike was measured and independently verified):** gpui-component 0.13 is not a dependency for complex widgets either. It doubles a release build (+5.73 MiB at `release-small`, +109 %), adds 338 s (+121 %) to a clean build at two jobs and 110 crates on macOS, and no feature turns any of them off; its unstyled base, gpui-base, carries most of the heavy ones (lsp-types, ropey 2.0 beta, markdown, html5ever 0.27, jiff 1) but not the data table, so depending on the base alone saves neither. Its theme still can't carry elevation, high contrast, our inside focus ring, status triplets or the type ramp, and its date picker can't pick a date by keyboard and shows screen readers nothing. What we want from it we copy, with its Apache-2.0 notice, into `client/ui-kit/src/vendored/`: gpui-base's motion module (adapted to docs/04 §7) and its calendar logic (fixed to show and announce the keyboard cursor); later the slider, tree, time field and colour picker, each when its screen is built. The data table is ours, on our virtual list (R2 measured theirs at 0.71 ms median per frame over 100,000 rows, the same as our list). Charts are checked again at slice 4.6. `deny.toml` bans both crates. Write-up: docs/design/spikes/r2-gpui-component.md | Accepted |
| 020 | PostgreSQL 18 minimum; UUIDv7 keys everywhere (replaces ADR 012 Snowflake) | Accepted |
| 026 | **Rich text: Notion-style editor on proven crates, own GPUI view.** The composer and all text fields share one model (`client/rich-text`, no GPUI) and one view (`ui-kit::text_editor`). The document is a **Loro** rich text: one text, inline marks, block types as marks on line breaks (Quill-style), mentions as object characters; Loro was chosen over yrs for its richer mark semantics (expand rules per mark), Unicode/UTF-8 position APIs, cursor-restoring undo and snapshot/merge, which also make drafts sync across devices (6.4). Paste reads HTML with **html5ever** and markdown with **pulldown-cmark**; the clipboard's HTML flavour comes from **arboard** (GPUI's clipboard is text-only). Markdown converts as you type and markers disappear (WYSIWYG); `/` commands, the selection toolbar and the mention picker come in slice 1.5. Rejected: a home-grown document core (large, already solved) and visible-marker editing | Accepted |
| 025 | **OpenObserve is the only observability backend: no Prometheus or Grafana path.** Every signal (traces, logs, metrics) is pushed over OTLP to OpenObserve; dashboards and alerts live in OpenObserve, as code. Consequences: no `/metrics` scrape endpoint and no Prometheus exporter crates (they would also pull `prometheus` + protobuf 3 onto the 1 vCPU / 2 GB node); infrastructure services do not expose Prometheus endpoints either (OpenBao's `prometheus_retention_time` removed). Metrics from NATS, Postgres, Valkey and OpenBao are sampled by `kizuna` through their own APIs (`/jsz`, `pg_stat_*`, `INFO`, `sys/metrics?format=json`) and re-exported over OTLP. Grafana-family components (Loki, Tempo, Mimir, Alertmanager) are not used | Accepted |
| 027 | **Identity: ZITADEL (OIDC) from day one, open sign-up; replaces PIN auth.** Decided 2026-12-04, first as Kanidm, switched to ZITADEL the same day: Kanidm is built for an organisation's own people (no self-registration, no sign-up email), and Kizuna needs open sign-up. Considered: Rauthy (Rust, Apache-2.0, audited, ~40 MB, a small team) and FerrisKey (Rust, pre-1.0, unaudited); ZITADEL was chosen as the longer-term bet: a company and a broad team behind it, weekly releases, open sign-up, passkeys, MFA, organizations, actions, an event-sourced audit log (the source of security activity), the device grant, and a **Session API** that allows an in-app sign-in later without changing the IdP. ZITADEL v4 (AGPL-3.0, run unmodified as a separate service; its Login V2 UI is MIT and its API protos Apache-2.0, so generated clients carry no AGPL) on Dokploy at **`idm-dev.bitbound.app`** (dev) and **`idm.bitbound.app`** (prod); these names are permanent, because passkeys are bound to the domain. Two containers (API, Login V2; 76 MB and 84 MB in use idle); its data is its own database `zitadel` in `kizuna-db`, so it is backed up with everything else; `zitadel-bootstrap.sh` creates that role and database, so ZITADEL never holds superuser credentials. Phone-home (service ping, telemetry) is off. The desktop app is an OAuth2 **public client with PKCE and a loopback redirect** (RFC 8252): it opens the system browser and ships no secret; "Create an account" is the same flow with `prompt=create`. Our own `principal_id` (UUIDv7) is the only key anything references; `identity.external_identities (issuer, subject) → principal_id` maps OIDC identities (first sign-in creates both rows in one transaction, `ON CONFLICT`), so changing the IdP means new rows, not foreign-key changes. Never key on `sub`, email or username. After the OIDC sign-in kizuna issues **its own opaque session** (only `SHA-256(token)` stored), which keeps sockets long-lived and revocation < 1 s; kizuna re-checks the user against ZITADEL every 10 min (the IdP-side revocation delay). **Sign-up is open**; joining a workspace needs an invite, accepted by a signed-in person. Sign-up and account recovery send email: in dev it goes to **Mailpit**, which catches every message and shows it in a web UI (nothing reaches a real inbox); the prod SMTP relay is chosen later. Port `TokenVerifier` (OIDC token → principal) with a fake implementation for tests and `--dev`; ZITADEL-specific calls (user lookups, audit events) stay behind the identity context's own ports, so the IdP stays replaceable. Corporate SSO later uses ZITADEL's identity providers (OIDC, SAML) | Accepted |
| 028 | **Authorization: SpiceDB from day one; Postgres stays the authority.** Decided 2026-12-04. SpiceDB (Apache-2.0, Zanzibar) on Dokploy with its own small Postgres (`track_commit_timestamp = on`, needed by Watch). Memberships, roles, overwrites, bans and timeouts are written to Postgres, and the same transaction writes `access.authz_outbox`; one relay applies it in order to SpiceDB with idempotent `TOUCH`/`DELETE` and stores the returned **ZedToken** with the aggregate (`access.authz_heads.zedtoken`) for `at_least_as_fresh` reads. SpiceDB is therefore a **rebuildable projection** (nightly reconcile against `ReadRelationships`; `rebuild_spicedb` job) and needs no backup of its own. **No SpiceDB call per message:** the gateway checks when a session subscribes to a channel and caches the decision per (principal, channel); Watch and local revocations invalidate it. **Revocations (kick, ban, timeout, mute, role removal, removed grants or access) take effect locally at commit**, before SpiceDB has them; grants may lag. SpiceDB unreachable: cached decisions keep serving for a bounded time, anything uncached is denied (fail closed). The permission model is the schema in `contracts/authz/schema.zed`, validated in CI against `spicedb serve-testing`. **Amended 2026-12-05 (slice 2.9, owner): Zanzibar-native instead of Discord's bits** — roles are groups, each capability lists roles or people, each channel lists who can see, post and manage it (optionally until a time, so anything can be shared with one person on the fly), and nothing is taken away by allow/deny layers, only by bans, timeouts and mutes; one row, one relationship (docs/03 §5.3); the role-position rule (you can't edit a role at or above your own) stays in application code. Search's "channels I can see" is `LookupResources`, cached per user. Port `Authorizer` (`check`, `lookup_resources`) and `RelationshipSink`, with an in-memory implementation for unit tests. The Rust client is generated from the `authzed/api` protos with tonic. Replaces the whole-workspace `Arc<PermissionSnapshot>` as the source of decisions | Accepted |
| 029 | **Cedar dropped.** With SpiceDB (ADR 028), Cedar would be a second policy engine. Agent grants ("the user's permissions ∩ the grant's scopes") are a SpiceDB intersection (`&`) with expiring relationships; admin and compliance rules are SpiceDB permissions or application code | Accepted |
| 030 | **Small runtime first.** Decided 2026-12-04. Slice 2.1 builds: tokio tasks with `catch_unwind`, `JoinSet`, bounded channels, an in-process broadcast hub and graceful shutdown. **kameo** supervises only long-lived stateful tasks (with restart limits). **Dependencies (Postgres, NATS, OpenBao, SpiceDB) get circuit breakers, not supervision**: a dependency's failure never restarts the gateway or drops sockets. The watchdog records slow handlers as metrics and never restarts anything (on one shared vCPU, restarts under load feed the overload). Registry, partitioned supervisors, hibernation, the location-transparent router and leases are deferred to clustering (15.5) | Accepted; amended 2026-12-04 (built in 2.1): kameo 0.22 restarts a failed actor at once and has no backoff, so the kernel adds one (the restarted task waits 5 ms doubling to 1 s, ±25 % jitter, sized by its failures in the restart window). The owner chose kameo with this addition over a small supervisor of our own. Breakers guard Postgres, NATS and OpenBao now (SpiceDB once its client exists). The live state (`kizuna ops tree`) is served only on a loopback admin listener |
| 031 | **Postgres sequences each channel.** Decided 2026-12-04. The send transaction runs `UPDATE channel_heads SET last_seq = last_seq + 1, last_message_seq = … RETURNING last_seq`; the row lock gives total order per channel on any number of stateless nodes, with no leases, fencing or routing. The idempotency row is inserted **first** (`ON CONFLICT DO NOTHING RETURNING`), and the message only for a key that was new; a repeated key returns the stored result. **`seq` is the only order**: history pages on `(channel_id, seq)`, which is unique. A ChannelActor, where kept, is a cache (recent messages, typing), never the sequencer. Supersedes ADR 005 | Accepted |
| 032 | **Events and infrastructure behind ports, added at their first consumer.** Decided 2026-12-04. Domain events go through an `EventBus` port; the first implementation is the Postgres outbox read by consumers with a cursor each. JetStream comes with the first high-volume consumer (search, 12.2) or clustering. On one node realtime fan-out is in-process; core NATS carries it once clustered. **NATS and Valkey stay deployed but internal only** (never through Traefik or on the internet; one NATS user per role with subject permissions) and are **not** readiness dependencies. Valkey L2 and NATS cache invalidation come with clustering | Accepted; amended 2026-12-04: **"internal only" applies to prod.** The dev environment is public so every laptop shares one state: each dev service (Postgres included, NATS by WebSocket only) has a `-dev` hostname with TLS and its own credentials; Valkey stays internal there too. Prod: only identity (ZITADEL) has a hostname; operators use an SSH tunnel to loopback-only ports |
| 033 | **One runtime role, one pool, one outbox.** Schemas per context and module boundaries in Rust stay; the monolith uses one runtime DB role, one or two pools, one outbox and one relay, and may use transactions across modules. Per-context roles remain for human and tool readers (with RLS). Split again only if a context moves to its own database (stage 4) | Accepted |
| 034 | **Key custody and backups.** Decided 2026-12-04. The KEK stays in OpenBao Transit; each **wrapped DEK is stored in Postgres**, written in the transaction that first needs it, so keys and data share one backup and one recovery point. A history page loads its keys in one query and unwraps them with one Transit batch call; unwrapped DEKs stay cached (zeroized) while OpenBao is unreachable. Backups: **35 days of PITR, no monthly full backups** (so a shredded key can't outlive its erasure by more than 35 days), plus a **mandatory off-site copy** (second provider; to be chosen). The OpenBao seal key, root token and recovery keys are kept offline. **Readiness depends on Postgres only.** Static secrets read at boot until there is more than one node (dynamic DB credentials and internal mTLS deferred). Crypto-shredding granularity stays per (workspace, author) | Accepted |
| 035 | **Protocol evolution and resync.** The protocol stays at **v0, with breaking changes allowed, until the first tester build**; from then on N and N-1 are supported and `buf breaking` runs in CI. `Hello` carries the client version; the server answers with the minimum supported version, and an older client shows "update to X" with a link to the release. **Resync in one round trip**: the client sends all its channel cursors; the server compares them with `channel_heads` and returns deltas only for channels that changed (off-screen channels load lazily). The heartbeat carries head seqs of subscribed channels, so a lost *last* event is noticed too | Accepted; the handshake built 2026-12-04 (slice 2.2): `contracts/envelope` (prost + protox, golden files, fuzzed), `/ws`, `[clients] min_version` / `release_url`, the desktop's "Update Kizuna" screen and Diagnostics' Protocol row |
| 036 | **Unread and mentions.** Unread compares `read_states.last_read_seq` with `channel_heads.last_message_seq` (messages only, not edits or reactions). A missing read state means "read up to when you joined". Mention counts increment only `WHERE last_read_seq < $message_seq`. `@everyone` and `@role` mentions are computed when read, never written once per member | Accepted |
| 037 | **TLS termination for WebSockets.** Traefik in the WebSocket path costs roughly 70–100 KB per connection (estimate). Proposed: kizuna terminates TLS itself (rustls), or Traefik passes TCP through. Decide with the first `loadgen` measurements (6.1) | Proposed |
| 038 | **Portable client core.** Decided 2026-12-08 (owner: Flutter mobile and Flutter web come later and must reuse the client's API integration, data layer and UI logic without a rewrite; no Flutter code is built now). **Portable crates** hold the logic: `client/core` (domain types, the `Backend` trait, `MockBackend` as a test fixture, rules), `client/protocol` (the connection as a sans-IO state machine: handshake, heartbeat, backoff, outbox, resend, resume), `client/store` (the stores and derived values, unread defined once), `client/engine` (orchestration), `client/view` (view models) and `client/rich-text`. Portable means no GPUI, sockets, threads, clock reads or keychain: `check-boundaries` refuses them, CI checks every portable crate for `wasm32-unknown-unknown` (`just portable`), and they deny `unwrap`, `expect`, unchecked indexing and `panic!` outside tests. **I/O** lives in `client/host-native`: the socket thread (tokio-tungstenite + rustls), HTTP, the keychain, the sign-in loopback, later the SQLite + SQLCipher cache. **The GPUI binding** (`client/session`) is thin: it drives the engine from GPUI timers, runs its effects on the background executor and turns changed topics into redraws, one small entity per topic, because GPUI's view cache is keyed on a view's own `notify`. **Chosen in C16 (2026-12-10):** each topic has one `Watch` entity, made when a view first asks for it and dropped when none holds it; a poll notifies the watches of the topics it changed and nothing else, never the session itself; a view observes its topics' watches through a `Feed` (or `observe_topic`, which holds the watch with the observation), which rebuilds its view model by revision and notifies the view only when the model changed; a model whose arguments carry the time (the "Slow down" countdown) is fed with `Feed::new_timed`, so the watch's tick each shown second rebuilds it. The alternative, events filtered by topic (`SessionEvent`, still emitted for notices and topics alike), wakes every subscriber for each event and leaves each to filter. `RenderCounts` (C2.4) proves the isolation in headless-window tests: a profile arriving, or the round trip moving, never redraws the message pane. It doesn't compare the two; `just bench-app` does (T5, 2026-12-17, `apps/kizuna-desktop/benches/app_frames/binding.rs`): one entity per topic against events filtered by topic, the round trip moved 200 times in a window of n cached views each on its own topic, update (poll, publish, views woken) median / p99 ms and views woken per update: 8 views 0.017 / 0.066 (1 woken) against 0.016 / 0.029 (8); 64 views 0.067 / 0.081 (1) against 0.069 / 0.082 (64); 512 views 0.486 / 0.520 (1) against 0.508 / 0.525 (512); frame (update and draw) 0.025, 0.127 and 0.97 ms against 0.025, 0.127 and 0.99 ms; both redrew the round trip's view alone. So the cost of waking every subscriber is lost in the noise up to 512 views (what grows with the window is GPUI's own work per update, in both); one entity per topic stays the choice because each view hears only its topics (one woken, not every view), a topic's watch carries its revision for `Feed`, and the isolation can't be broken by a view forgetting to filter. In the app's shell, a connection update draws in 0.12 ms median (0.35 max), the status bar alone. **The engine** takes intents (`OpenChannel`, `SendMessage`, `LoadOlder`, `SignedIn`, …) and `poll(now)`, reports `next_wake()`, and returns effects (HTTP calls, saving or clearing the session, announcements), replies and the topics that changed (`Connection`, `Account`, `Workspaces`, `Channels(ws)`, `Messages(ch)`, `People`, `Outbox`). On the desktop it stays on the main thread: no actor runtime, snapshot copying or serialization layer. Intents, topics and view models are plain `Send` data (no closures, no references into stores, no GPUI types), and a view model describes a visible window, never a whole store. **A typed API per server context:** one wire file (or folder) per context (identity, directory, access, conversation, messaging, readstate, media, audit and compliance) covers the whole contract catalog (`contracts/catalog.toml`): every command, query and event has a client path and a conformance test, and adding a command never edits a shared `match`. **Typed IDs** (`Id<T>`, 16 bytes) are parsed once where data enters. **`ApiError { code, message, retry_after, error_id }`** keeps the server's `ErrorCode`; checks made on the device are a separate `Refusal`; one retry policy lives in the engine. **Flutter later** replaces only `session`, `host-native`, the kit and the screens, and reuses the portable crates through Dart build hooks (`hook/build.dart`, code assets; Dart 3.10+, Flutter 3.38+): flutter_rust_bridge's build-hooks backend is preferred, plain `extern "C"` functions bound with `@Native` are the fallback, and work-list step F.1 decides. `client/ffi` will be the one crate allowed `unsafe`. **Why:** no rewrite for Flutter mobile and Flutter web; the logic is tested as plain Rust with a fake clock, without windows. **Costs:** more crates and one more layer between screens and data; moving `Session`'s logic (1,244 lines in `client/session/src/lib.rs`) and taking the state machine out of `LiveBackend`'s async loop, with the real-socket tests as the safety net; native Flutter will need the engine on its own thread with copied snapshots (F.2), which the desktop doesn't; the core must keep building as a `cdylib` for every Flutter target. **Today** (2026-12-10) the split has begun: the stores are in `client/store` (C2), driven by the engine; the engine in `client/engine` holds the app's logic (C13: intents, `poll(now)`, topics each with a revision, effects and notices; C14: apply, settle, subscribe, optimistic send, retry, sign-in and sign-out, the preferences and sessions-list topics, and the sign-in secrets, from 96 random bytes the host supplies; every command, a retried one included, is built in `requests` (a folder since C22), and the app only hands it intents; C17: one retry policy by error code and kind of command (`engine/src/retry.rs`, kinds in `engine/src/kinds/` beside `requests/`: `RATE_LIMITED` and `UNAVAILABLE` go again by themselves under their own id for keyed mutations the server dedupes, fetches, and latest-wins commands while still the latest (the subscription, a preferences change; a superseded one is never replayed: each preferences change goes with the earlier ones not confirmed yet, so a superseded change is never lost and is answered as the newer one carrying it is (Ok as soon as any change that carried it lands), and a superseded subscription is answered with its failure), `INTERNAL` for keyed mutations and fetches only, and an unkeyed mutation never; after the server's wait (at least 1 s for `UNAVAILABLE` and `INTERNAL`; `RATE_LIMITED`'s as named, its queue pacing it), else 1 s doubling up to 3 times, and never later than 30 s after the first failure; what `RATE_LIMITED` refused goes again oldest first, one at a time, in a queue per class the server limits apart (your sends, and the rest): sends written meanwhile (and Retry by hand) wait behind refused sends only, counted as unsent, and "Slow down" and its countdown are the sends', said once per episode, while a refused fetch waits quietly; a send waiting to go again holds later sends to its channel behind it; a channel's slow mode (`RATE_LIMITED` with `SLOWED`, C22) is that channel's alone: no "Slow down", its refused send waits the server's wait however long, and your sends to that channel wait for its countdown (from `next_post_at_ms` or the refusal) while sends elsewhere go; every other code is the answer at once, and says how it shows: try again, slow down, not allowed, not found, invalid, conflict, sign in); `client/session` drives it from GPUI, with one entity per topic since C16); the view-model rules and a first model are in `client/view` (C30: plain `Send` data for a visible window, built per topic and rebuilt only when a topic's revision moves; the sidebar's channel list is the example); the wire mapping is in `client/protocol`, one file per context (a folder once it outgrows one: `wire/directory/`, `wire/conversation/`, `wire/messaging/`), with `Command` and `Reply` split by context in core (C12); identity and directory cover their whole catalog, written by hand (C19: each entry's core type and checks, the mock, the wire mapping, its builder and retry kind, and the replies and events applied to the stores, with the `Presences`, `Layout` and `Invitations` stores and topics new; a generator was weighed and doesn't pay off, CLIENT-WORK.md V0.7(c)); conversation too, the same way (C21: channel settings, archiving, joining, leaving and hiding, DMs and group DMs, threads and forums, with the `Dms`, `Threads` and `Forums` stores and topics new); messaging too (C22: replies, thread copies and forum posts, edits, deletes, reactions, pins, saved and scheduled messages, drafts, held messages, typing, a workspace's numbers, message search and resync, with the `Pins`, `Saved`, `Scheduled`, `Drafts`, `HeldMessages` and `TypingNow` stores and topics new); `client/core` holds no I/O (C1 moved it to `client/host-native`) (docs/02 §15.1 and docs/01 §6.1 describe the code as it is). Built by work-list tasks C1–C30 and O1–O6 ([CLIENT-WORKLIST.md](CLIENT-WORKLIST.md)); the plan is [CLIENT-WORK.md](CLIENT-WORK.md) | Accepted |
| 039 | **Desktop v2: rebuilt from scratch, live first.** Decided 2026-12-08 (owner). v1's UI was built against a mock because there was no API, then wired to the server a second time beside it (two screens per area); the server now covers everything the sample showed. **Scope:** only the UI layer is rebuilt. The server, the contracts, `client-core`, the stores and `rich-text` are kept (and restructured by ADR 038). The proven kit internals are ported behind the v2 API with their tests: text editor, virtual list, focus and F6 regions, accessibility tree, shortcuts, overlay stack, contrast checker, token pipeline, fonts, clipboard, pane arrangement. The design language, the tokens, every visual component, every screen and the shell are new. **The archive:** v1 is tagged `ui-v1`, and its UI crates (`features/*`, `client/ui-kit`, `client/ui-gallery`, `apps/kizuna-desktop`) move to `archive/ui-v1/`, outside the build. The folder is deleted when v2 is usable every day (work list S13); the tag keeps v1 buildable. Desktop dev releases pause until then. **Live first:** every screen is built against the real server through the engine. `MockBackend` is a test fixture (engine and screen tests, the Gallery, `just shots`), never a second UI, and `HybridBackend` goes (C18). `docs/design/screen-inventory.md` and the catalog are the completeness list: nothing v1 showed goes missing unless the owner drops it, but v1's look is reference, not spec. **Kit rules:** screens are built from the kit only (no raw sizes, colours or durations, no animation of their own; `check-boundaries` refuses them, T1); components share small traits (`Disableable`, `Toggleable`, `Selectable`, `Clickable`, `Sizable`) and one builder shape, and builders read the theme (`cx.theme()`) instead of taking it as an argument; motion uses one `Presence` helper (entering, present, exiting, absent) and retargetable springs, so a quick double toggle doesn't jump; a component joins the kit when a second screen needs it or docs/04 names it; files stay at 500 lines or less. **Rendering:** each region (rail, sidebar, header, message list, composer, members, status bar) is a cached view that observes only its topics, and parents' `render` stays thin, because a `notify` re-renders every view above it. A full redraw has a budget too, because clicks, focus changes and resizes bypass every cache. Animation lives in small views (loops as SVG timed transforms or `with_max_fps`). The message log uses `list()` (bottom-aligned, `splice` for history, `remeasure_items` for edits and late images); fixed-height rows (members, channels, search) use `uniform_list`. `just bench-app` and `just bench-list` may not get worse than v1's recorded floor. **Look:** a fully new identity, designed in code (a local HTML reference and the Gallery; no Figma); one palette, with no saturation setting. **Platforms:** macOS first (design, shots, VoiceOver); Windows and Linux are checked at the reference slice and at "usable every day". **GPUI** follows the weekly `gpui-pre` release, each bump in its own commit through the gate. **Review:** risky changes (🔍 in the work list) are checked by an independent reviewer given only the brief and the diff. **ADR 024 stands** (our own kit for the design language), amended 2026-12-09 (A3): no gpui-component dependency; the few parts we want are copied into the kit. **Why:** one live UI instead of a mock UI plus a live one; a kit and a rendering model designed from what v1 and GPUI's source taught (CLIENT-WORK.md, "Why v2"). **Costs:** no desktop dev releases until S13; v1's screens (about 38,800 lines in `features/*`) are redone rather than wired; v1 can be built only from its tag. Plan: [CLIENT-WORK.md](CLIENT-WORK.md); tasks: [CLIENT-WORKLIST.md](CLIENT-WORKLIST.md) | Accepted |
