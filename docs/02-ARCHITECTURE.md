# Kizuna: Architecture

> **Companion docs:** [01-SOFTWARE-DESIGN.md](01-SOFTWARE-DESIGN.md) (goal, scope, contexts, protocol, phases) · [03-DATABASE-DESIGN.md](03-DATABASE-DESIGN.md) (data model, storage, data engineering)
> **Status:** Draft v0.1, 2026-12-02

---

## 1. System context

### 1.1 One server binary, one client binary, a small set of infrastructure services

| Artefact | What it is |
|---|---|
| **`kizuna`** (server) | One statically linked binary (musl, ~25 MB) containing every bounded context, the WebSocket gateway, kameo actors + supervision, durable jobs (Apalis), event consumers, the in-process cache, built-in metrics and embedded migrations. **The same binary runs alone or as an N-node cluster** (nodes coordinate through NATS). |
| **`kizuna-desktop`** (client) | One self-contained GPUI binary per OS (§15.3). |

```
kizuna serve      [--roles gateway,core,worker,agents]    # run a node (all roles by default)
kizuna migrate    [up|status|verify]                      # embedded migrations
kizuna doctor                                             # check every dependency below + versions + limits
kizuna cluster    [status|drain <node>|leave]             # membership and placement (NATS KV)
kizuna audit      verify                                  # audit hash chains + anchors
kizuna keys       [rotate-kek|erasure-replay]             # KeyStore maintenance
kizuna search     [reindex|status]                        # OpenSearch index management
kizuna loadgen    [scenario]                              # built-in load generator
```

**Infrastructure services** (open-source, unmodified, each one container or binary):

| Service | Role | Licence |
|---|---|---|
| **PostgreSQL 18** | System of record, durable jobs, outbox | PostgreSQL |
| **NATS 2.15 + JetStream** | **The event and messaging backbone:** durable domain-event streams, realtime fan-out between nodes, request/reply routing, KV (membership, leases, config, feature flags), cache-invalidation broadcasts, the ops stream | Apache-2.0 |
| **Valkey 9.2** | **Shared cache (L2)**: sessions, rate limits, presence, hot query results, unfurls, idempotency keys | BSD-3-Clause |
| **OpenSearch 3.10** | **Search**: messages, files, people and channels; relevance tuning, highlighting, filters | Apache-2.0 |
| **OpenObserve 1.2** | **Observability in ONE container**: logs, metrics, traces, dashboards, alerts (OTLP in) | AGPL-3.0 |
| **OpenBao 2.7** | KEKs, data keys, secrets (raft storage, static-key auto-unseal) | MPL-2.0 |
| **SeaweedFS 4.56** | Files, backups, WAL archive, erasure ledger (S3 API, bucket-scoped identities) | Apache-2.0 |

### 1.2 Placement at the design point

```mermaid
flowchart LR
  subgraph Clients
    D["kizuna-desktop<br/>macOS · Windows · Linux"]
    AG[AI agents · MCP]
  end

  subgraph App["App node: 1 vCPU / 2 GB (the hot path)"]
    TR[Traefik / TLS]
    APP["kizuna serve<br/>all roles · L1 cache (moka)"]
    PG[("PostgreSQL 18")]
    NATS[("NATS + JetStream")]
    VK[("Valkey<br/>L2 cache")]
  end

  subgraph Dok["Dokploy server (supporting services)"]
    OS[("OpenSearch<br/>search")]
    OO["OpenObserve<br/>logs · metrics · traces"]
    BAO[OpenBao]
    S3[(SeaweedFS)]
  end

  D -- wss --> TR --> APP
  AG -- https MCP --> TR
  APP <--> PG
  APP <--> NATS
  APP <--> VK
  APP -- index / query --> OS
  APP -- OTLP --> OO
  APP --> BAO
  APP --> S3
  D -. presigned upload .-> S3
  PG -. WAL archive .-> S3
```

**Why this split:** everything on the request hot path (kizuna, Postgres, NATS, Valkey) sits together on the app node for sub-millisecond hops. OpenSearch (a JVM) and OpenObserve are memory-heavy and *off* the hot path, so they run on the Dokploy server next to OpenBao and SeaweedFS. If either one is down, chat keeps working: search shows "temporarily unavailable" and telemetry is buffered (§10). All infrastructure is defined as code in `deploy/dokploy/` (three compose services: `kizuna-vault`, `kizuna-storage`, `kizuna-infra`).

| Environment | Postgres | NATS / Valkey | OpenSearch / OpenObserve | OpenBao / SeaweedFS |
|---|---|---|---|---|
| **Local dev (macOS)** | Postgres.app **18.7** | `brew install nats-server valkey` (your installed Redis 8 also works for dev: same protocol) | Dokploy instances (`kizuna-dev` index prefix / org), or `--dev` uses embedded Tantivy search and stdout telemetry | Dokploy (`kizuna-dev`), or `--dev` local key file + local folder |
| **Production** | Postgres 18 on the app node | NATS + Valkey containers on the app node | Dokploy server | Dokploy server |

### 1.3 Cluster topology (same binary, more nodes)

```mermaid
flowchart LR
  LB[Traefik / L4 LB] --> N1 & N2 & N3
  N1["kizuna · node 1"] & N2["kizuna · node 2"] & N3["kizuna · node 3"] <--> NC[("NATS cluster (3)<br/>JetStream R3 · KV")]
  N1 & N2 & N3 <--> VC[("Valkey<br/>primary + replica")]
  N1 & N2 & N3 --> PG[("PostgreSQL 18<br/>primary + sync standby")]
  N1 & N2 & N3 --> OS[(OpenSearch)]
```

Scaling out means starting more copies of the same `kizuna` binary. They discover each other through NATS KV, route commands to channel owners with NATS request/reply, and fan out through NATS subjects (§12).

## 2. Architecture style and technology

### 2.1 Style

| Concern | Choice | Why |
|---|---|---|
| Overall | **Modular monolith of actor subsystems**, deployable as separate roles | Bounded contexts give the decoupling of microservices without network calls on the hot path; we can split later |
| Inside a context | **Hexagonal** (ports and adapters) | Storage, bus and crypto sit behind traits; contexts are testable in memory |
| Concurrency | **Actors with supervision** (OTP semantics from kameo + our thin `kernel`) | Isolation, failure containment, location transparency |
| Integration | **Commands in, Events out**; transactional outbox (same transaction) → **NATS JetStream** | Decoupled, replayable, auditable; Postgres is not used as a message bus |
| Durable background work | **Postgres-backed durable jobs** (Apalis) enqueued transactionally | The Oban model: work is never lost and never runs for a rolled-back change |
| Realtime fan-out | **In-process PubSub** within a node; **core NATS subjects** across nodes; sequence gap repair either way | Lowest latency; correctness comes from `channel_seq` + resync, not from the bus |
| Consistency | Strong per channel (single writer + DB fencing); eventual across contexts | Chat needs ordering per conversation, not global ordering |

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
| Actor runtime | **kameo** 0.22 (built-in OTP supervision strategies, restart limits, bounded mailboxes; wrapped by our thin `kernel`) | MIT/Apache-2.0 | ractor 0.16 (MIT) | actix (own runtime, weaker supervision) |
| **Durable jobs (Oban equivalent)** | **Apalis** 1.3 + `apalis-postgres` (transactional push, LISTEN/NOTIFY, priorities, `apalis-cron`, `apalis-workflow`, Tower middleware) | MIT/Apache-2.0 | Underway (MIT/Apache-2.0); graphile_worker (MIT) | Paid job dashboards / "pro" tiers: we build our own UI |
| HTTP | axum 0.8 on hyper 1.x | MIT | actix-web 4 | n/a |
| WebSocket (hot path) | **fastwebsockets** 0.10 (`upgrade` + `with_axum`), zero-copy frames | Apache-2.0 | tokio-websockets 0.13 (MIT) | tokio-tungstenite (slower, more copying) |
| Wire format | Protobuf via prost; `buf` CLI for lint/breaking | Apache-2.0 | n/a | n/a |
| DB driver | sqlx 0.9 | MIT/Apache-2.0 | tokio-postgres | n/a |
| Database | **PostgreSQL 18** (`uuidv7()`, async I/O, virtual generated columns, temporal keys, `RETURNING old/new`) | PostgreSQL | n/a | n/a |
| Postgres backup | pgBackRest (WAL archive + PITR into SeaweedFS); no daemon | MIT | `pg_dump` via Dokploy scheduled backups | n/a |
| Postgres HA / pooling (growth only) | Patroni · PgBouncer, **not deployed at the design point** | MIT · ISC | n/a | n/a |
| **Cache** | **L1:** moka 0.12 (in-process) · **L2:** **Valkey 9.2** via `redis` crate 1.8 | MIT/Apache-2.0 · BSD-3-Clause | quick_cache (MIT) · Redis-protocol compatible stores | Redis ≥ 7.4 server (RSAL/SSPL; AGPL from 8.0): fine for local dev only |
| Local-first sync engine | **none**: our own protocol (§15.2) | n/a | n/a | see §15.2 |
| Partition management | pg_partman (or our own job) | PostgreSQL | built-in job | n/a |
| Message sharding (future) | **Citus 14** (Postgres 18 extension): `messaging` tables distributed by `channel_id`, online shard rebalancing, plain SQL | AGPL-3.0 | App-level shard map over several Postgres clusters behind the `MessageStore` port; Apache Cassandra (Apache-2.0) | **ScyllaDB** (no longer open source) |
| **Event broker / messaging backbone** | **NATS 2.15 + JetStream** (streams, KV, request/reply, core pub/sub), `async-nats` 0.53 | Apache-2.0 | Apache Kafka (Apache-2.0) | Redpanda (BSL) |
| Object storage | **SeaweedFS** (S3 API), `object_store` crate | Apache-2.0 | RustFS (Apache-2.0, maturing), Ceph RGW | **MinIO** (AGPL-3.0, repository archived) |
| **Search** | **OpenSearch 3.10** (`opensearch` crate 2.4) | Apache-2.0 | Tantivy 0.27 embedded (MIT): used by `--dev` and as an emergency fallback | Elasticsearch (not OSI); Meilisearch (enterprise features under BUSL); Typesense (GPL-3.0) |
| Secrets / KEK / internal PKI | **OpenBao** | MPL-2.0 (separate service) | Cloud KMS when hosted in a cloud | **HashiCorp Vault** (BSL 1.1) |
| Policy engine (admin / agent policies) | cedar-policy 4 | Apache-2.0 | n/a | n/a |
| TLS / crypto | rustls + aws-lc-rs (FIPS mode available), RustCrypto `aes-gcm`, `argon2` | Apache-2.0/MIT/ISC | ring | OpenSSL linking (avoid) |
| Rate limiting | governor | MIT | n/a | n/a |
| Telemetry (in process) | `tracing` + `tracing-subscriber`, OpenTelemetry 0.33 (`opentelemetry_sdk`, `opentelemetry-otlp` over HTTP, `opentelemetry-appender-tracing`), `tracing-opentelemetry` 0.34, `sysinfo` | MIT / Apache-2.0 | n/a | Prometheus exporters (`metrics-exporter-prometheus`, `opentelemetry-prometheus`): not used (ADR 025) |
| **Observability backend** | **OpenObserve 1.2**: ONE container for logs, metrics, traces, dashboards and alerts; OTLP in; can store on SeaweedFS (S3) | AGPL-3.0 | Quickwit (Apache-2.0, logs + traces) + built-in metrics | Grafana/Loki/Tempo/Mimir stack (many containers); SigNoz, Coroot, HyperDX (each needs ClickHouse + more) |
| Malware scanning | **Off at the design point** (ClamAV needs about 1 GB+ RAM). `Scanner` port; ClamAV ⚠ can be plugged in on a bigger box | GPL-2.0 (separate daemon) | any ICAP scanner | n/a |
| Image processing | `image` crate (sandboxed child process, concurrency 1) | MIT/Apache-2.0 | n/a | n/a |
| Video thumbnails | **Off at the design point**. FFmpeg ⚠ (LGPL build, separate process) later | LGPL-2.1 | skip video thumbnails | GPL FFmpeg builds |
| Desktop UI | **GPUI** 0.2 | Apache-2.0 | n/a | n/a |
| UI components | **our own `client/ui-kit`** (ADR 024) | n/a | n/a | GPUI Kit / gpui-component 0.12 (Apache-2.0): evaluated, not adopted |
| **Rich-text editor** (composer and every text field) | **Loro** 1.19 (document, marks, cursors, undo, mergeable drafts) · **html5ever** 0.40 + markup5ever_rcdom (paste HTML) · **pulldown-cmark** 0.13 (paste markdown) · **unicode-segmentation** (graphemes, words) · **arboard** 3.7 (HTML clipboard) · our own GPUI view (ADR 026) | MIT · MIT/Apache-2.0 · MIT · MIT/Apache-2.0 · MIT/Apache-2.0 (Loro pulls in `imbl`, MPL-2.0) | yrs (Yjs, MIT) for the document | Own document model and CRDT (a solved problem, not ours to own) |
| Client local DB | rusqlite + SQLCipher (community) | MIT + BSD-3-Clause | n/a | n/a |
| Client keychain | keyring | MIT/Apache-2.0 | n/a | n/a |
| Voice SFU (optional) | str0m | MIT/Apache-2.0 | n/a | n/a |
| MCP (agents) | rmcp (official Rust MCP SDK) | Apache-2.0 | n/a | n/a |
| Analytics (later) | Postgres views + DuckDB (MIT) offline; ClickHouse (Apache-2.0) only if ever needed | MIT | n/a | n/a |
| Load testing / chaos | our `loadgen` + goose · Toxiproxy (dev machine only) | Apache-2.0 · MIT | n/a | n/a |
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
| **Platform** | `platform/*` | Generic plumbing with **zero business logic**: build info, actor kernel, telemetry, config, test kit | other platform crates, external crates | contracts, modules, client, apps |
| **Contracts** | `contracts/*` | One crate per context: its *published* commands, replies and events (protobuf-generated) + `contracts/envelope` (wire frame) | `contracts/envelope`, external crates | platform, modules, client, apps |
| **Server modules** | `modules/*` | One crate per bounded context (identity, directory, messaging…): types, actors, storage, migrations, and the **ports it needs** (traits it defines itself) | platform, **its own contract**, contracts of modules whose events/commands it consumes | **any other module**, client, apps |
| **Client foundation** | `client/*` | `client-core` (backend trait, sync engine, local store), `rich-text` (editor model: Loro document, editing, HTML/markdown in and out), `ui-kit` (design system) | platform, contracts | features, apps |
| **Client features** | `features/*` | One crate per UI feature area (onboarding, messaging pane, settings…): views + stores for that feature only | client foundation, platform, contracts | **any other feature**, modules, apps |
| **Apps** | `apps/*` | Composition roots: `kizuna` (server) and `kizuna-desktop` (client). Wire modules/features together and **implement ports by adapting one module's contract to another's port** | everything | n/a |
| **Tooling** | `xtask`, `tools/*` | boundary check, codegen, load generator, chaos runner | anything (never shipped) | n/a |

**Ports are owned by the consumer.** If Messaging must check permissions, *Messaging* defines `trait PermissionCheck` in its own crate. The `kizuna` app implements it by calling Access through its contract. Neither module knows the other exists, and there is no shared `domain` crate.

### 3.3 Tree

```
kizuna/
├─ Cargo.toml                 # workspace; members are GLOBS (apps/*, platform/*, contracts/*, modules/*, client/*, features/*)
├─ rust-toolchain.toml        # pinned toolchain
├─ deny.toml                  # licence allowlist, advisories, bans, sources
├─ clippy.toml · rustfmt.toml
├─ justfile                   # check, desktop, server, deny, boundaries…
├─ .github/workflows/ci.yml   # fmt · boundaries · clippy · test · deny (affected crates)
├─ platform/
│  ├─ build-info/             # version + git commit for binaries
│  ├─ kernel/                 # (Phase 2) supervisors, registry, pubsub, bounded mailboxes on kameo
│  ├─ telemetry/              # (Phase 0.3) tracing, metrics, OTLP, redaction
│  └─ testkit/                # (Phase 2) fakes, deterministic clocks, contract-test harness
├─ contracts/
│  ├─ envelope/               # (Phase 2) Frame, Command/Event envelopes (namespaced payloads)
│  └─ identity/ …             # one per context, added with the context
├─ modules/
│  └─ identity/ …             # one per context; each has MODULE.md, migrations/, tests/
├─ client/
│  ├─ core/                   # (Phase 1) Backend trait, Mock/Live backends, sync engine, local store
│  ├─ rich-text/              # editor model, no GPUI (1.4): Loro document, selection, input rules, undo, IME composition, HTML + markdown import/export, clipboard decisions
│  ├─ ui-kit/                 # tokens, themes, fonts, motion, size classes (1.1); focus, shortcut registry, ⌘/ sheet (1.2); a11y prefs, text size, tree snapshots (1.3); text editor view + clipboard (1.4); components (1.5+)
│  └─ ui-gallery/             # the Gallery (every token and component, live) and the accessibility inspector; dev builds only (the desktop's `dev-tools` feature), so release builds never compile it
├─ features/
│  └─ onboarding/ …           # (Phase 1+) one per UI feature area
├─ apps/
│  ├─ kizuna/                 # server binary (composition root)
│  └─ kizuna-desktop/         # desktop binary (composition root)
├─ xtask/                     # cargo xtask check-boundaries | new-module <name> | …
├─ tools/                     # loadgen, chaos (later phases)
├─ deploy/                    # Dokploy compose services + scripts
└─ docs/
```

### 3.4 What makes concurrent development work

| Mechanism | Why it matters |
|---|---|
| **Contract-first changes** | A module's contract crate is the only thing other teams depend on. Contract changes are small, separate PRs, checked by `buf breaking` (protobuf) so they never break consumers silently |
| **No central hotspot files** | Workspace members are globs (adding a module never edits the root `Cargo.toml`). The protocol envelope carries **namespaced payloads** (`identity.*`, `messaging.*`) instead of one giant `oneof`, so adding a command never edits a shared proto. The app wires each module through a single `register()` call |
| **Self-contained modules** | Each module owns its Postgres schema, migrations and DB role, ships in-memory fakes for its ports, and passes `cargo test -p kizuna-<module>` alone, with no other module running |
| **`MODULE.md` per module** | Responsibility, owned data, contract in/out, ports, events consumed/emitted, owner. It is the brief for whoever (human or agent) works on that module |
| **Consumer-driven contract tests** | Producers publish golden event samples; consumers test against them. A producer change that breaks a consumer fails the producer's CI |
| **Isolated workspaces** | One branch (and git worktree) per slice per worker. Unfinished work merges behind feature flags (trunk-based) |
| **Affected-only CI** | CI computes changed crates (and their reverse dependencies) from `cargo metadata` and tests only those, so parallel PRs stay fast |
| **Scaffolding** | `cargo xtask new-module <name>` creates the module crate, its contract crate, `MODULE.md`, migrations dir and test skeleton with the correct dependencies |

### 3.5 Other boundary guarantees

- Each module has its own Postgres schema and DB role with grants on that schema only (Database doc §2). A stray cross-schema query fails at runtime, in tests.
- `#![forbid(unsafe_code)]` workspace-wide (`[workspace.lints]`).
- Crate names are prefixed `kizuna-` (`kizuna-module-identity`, `kizuna-contract-identity`, `kizuna-feature-onboarding`), so the layer is visible in every `Cargo.toml`.

## 4. Runtime model

| Aspect | Decision |
|---|---|
| Async runtime | One multi-threaded Tokio runtime. **2 worker threads on 1 vCPU** (one can make progress while the other is briefly busy); workers = cores on bigger boxes |
| Blocking pool | `max_blocking_threads = 4` on the design point (default 512 would let a burst exhaust memory) |
| Actors | kameo actors = Tokio tasks with a bounded mailbox. Each idle actor costs a few hundred bytes plus its state. Hibernation (§5.1) keeps only *active* channels and users in memory |
| Panics | `panic = "unwind"` in **all** profiles (required: kameo catches handler panics and reports them to the supervisor). `abort` is forbidden by a CI check |
| CPU-heavy work | Argon2, encryption of large blobs, image decoding and search queries run on the blocking pool, each behind its **own semaphore** (Argon2: 2, image decoding: 1 in a child process, search queries: 2), never on actor threads. On one core this is what keeps chat responsive while someone uploads a photo |
| Allocator | mimalloc (MIT), with `MIMALLOC_PURGE_DELAY` tuned so freed memory returns to the OS. RSS is exported as a metric and compared with the budget (§12.1) |
| Binaries and release profiles | Set from day one in the workspace `Cargo.toml`, with sizes measured (2026-12-03, slice 0.1): **`release`** (server: `opt-level 3`, fat LTO, 1 codegen unit, symbols stripped, no debug info) gives `kizuna` 0.54 MB; **`release-small`** (desktop: same with `opt-level "s"`) gives `kizuna-desktop` 4.90 MB versus 5.70 MB at opt 3 (`"z"`: 3.84 MB, kept as an option pending frame-time benchmarks in slice 1.7); **`release-debug`** (same code plus packed line tables, for profiling and crash symbolication). `panic = "abort"` is never used, because actors must survive panics. Measured again 2026-12-04 (whole app, `just bench-app`): `kizuna-desktop` 15.6 MB at `"s"` without `dev-tools` (fonts and `licenses.json` stored deflated, the Gallery and inspector left out), and a typing frame 0.70 ms at `"s"` versus 0.61 ms at opt 3. Both are far inside the 8.3 ms of a 120 Hz frame, so `"s"` stays for every crate; with fat LTO a per-crate opt-level would buy at most that 0.09 ms. `just size` enforces budgets (server ≤ 25 MB, desktop ≤ 40 MB) in CI. Server container builds are static musl, so the image is the binary plus CA certificates |
| Blocking-call hygiene | `clippy::disallowed_methods` bans `std::thread::sleep`, blocking file IO and `std::sync::Mutex` in async crates |
| Scheduling fairness | Tokio is cooperative, not preemptive like the BEAM. The kernel puts a **processing-time watchdog** on every handler: > 10 ms emits a warning metric, > 250 ms marks the actor *unhealthy* and the supervisor may restart it. Tokio's coop budget is left on |
| Shared state | Forbidden between actors except **immutable `Arc` snapshots** (for example `Arc<PermissionSnapshot>`) swapped atomically (`arc-swap`). No locks shared across actors |
| Memory isolation | No per-process heap as on the BEAM, so every mailbox and every buffer is bounded (§8) and actor state has size budgets (e.g. a ChannelActor tail cache ≤ 200 messages) |

---

## 5. Kernel: OTP semantics in Rust

**kameo** (0.22, MIT/Apache-2.0) provides most of OTP out of the box. It has supervisors with `OneForOne` / `OneForAll` / `RestForOne` strategies, per-child `Permanent` / `Transient` / `Temporary` restart policies, restart limits (default 5 per 5 s), **bounded mailboxes by default** (capacity 64), linking, panic capture (`on_panic`), named registration and optional distributed actors. **Our thin `kernel` crate adds only what is missing** (marked *ours* below) and hides kameo behind our own API, so ractor (MIT) stays a drop-in fallback.

### 5.1 OTP → Kizuna mapping

| Elixir / OTP | Kizuna (kameo + `kernel`) |
|---|---|
| process | kameo `Actor` (a Tokio task with a mailbox) |
| `link` / `monitor` | kameo links / supervision |
| `Supervisor` with `:one_for_one` / `:one_for_all` / `:rest_for_one` | kameo `SupervisionStrategy::{OneForOne, OneForAll, RestForOne}` |
| child `restart: :permanent / :transient / :temporary` | kameo `RestartPolicy::{Permanent, Transient, Temporary}` |
| `max_restarts` / `max_seconds` | kameo `.restart_limit(n, within)`. *Ours:* once the limit is hit, the supervisor **fails and escalates** to its parent (OTP behaviour) instead of just giving up on the child |
| bounded process inbox | kameo bounded mailbox (default 64, tuned per actor type). A full mailbox → the sender gets `Overloaded` immediately (§8) |
| child `shutdown` timeout | *ours:* `ChildSpec.shutdown = Graceful(Duration) \| Brutal`, ordered reverse-start shutdown |
| `DynamicSupervisor` | kameo supervisor with dynamically spawned children + *ours:* `max_children` |
| `PartitionSupervisor` | *ours:* `kernel::Partitioned<…>`: N supervisors by key hash, so no single supervisor becomes a hotspot (used for sessions and channels) |
| `Registry` | *ours:* `kernel::Registry<K>`, a sharded map `K → ActorRef` auto-removed on termination (kameo's name registry is used for singletons) |
| `:pg` | *ours:* `kernel::PubSub` groups (local) + NATS subjects (cluster) |
| `GenServer.call(…, timeout)` | kameo `ask` with a **mandatory** timeout (enforced by a `kernel` wrapper); no infinite waits anywhere |
| `Task.Supervisor` | *ours:* `kernel::TaskSupervisor`: supervised, tracked, cancellable short tasks |
| hibernate | *ours:* `Hibernate` policy: an idle actor stops itself and is lazily re-spawned on its next message (state reloaded from DB) |
| Phoenix.PubSub | *ours:* `kernel::PubSub` (local fan-out) + NATS adapter (cluster) |
| Oban | `jobs` crate over **Apalis** (§7) |
| `:telemetry` / Observer | metrics + traces to OpenObserve + **`kizuna ops tree`** (live supervision tree in the CLI, fed by a kameo lifecycle hook) |

### 5.2 Restart semantics

```
on child exit(reason):
  match child.restart:
    Temporary  → remove child, never restart
    Transient  → restart only if reason is abnormal (panic/error), not on Normal/Shutdown
    Permanent  → always restart
  restart with backoff: 0 ms for the first restart, then exponential (5 ms → 1 s) with jitter
  kameo counts restarts; if restarts_in(window) > limit:
     (ours) stop all children (in reverse start order) and fail self  → parent applies ITS strategy
  apply strategy:
    one_for_one   → restart only that child
    one_for_all   → stop all siblings, restart all in start order
    rest_for_one  → stop siblings started after it, restart them in order
```

**"Let it crash" is safe because actors hold no unrecoverable state.** Durable truth lives in Postgres (tables, outbox, job queue) and JetStream (event streams). Actor state is a *cache plus a coordinator* that can be rebuilt in milliseconds (§6.2, "Restart rebuilds from").

### 5.3 Kernel guarantees (tested)

1. A panic in a message handler never kills the process or another actor.
2. A restarted actor is reachable through the Registry under the same key within 50 ms.
3. A restart storm is bounded by intensity and escalates instead of looping forever.
4. Shutdown is ordered (reverse start order), and graceful timeouts are respected.
5. Every lifecycle event is emitted to the `ops` stream (read by the `kizuna ops` CLI) and to metrics.

---

## 6. Supervision tree and actors

### 6.1 Tree (one node with all roles)

```mermaid
flowchart TD
  ROOT["Root<br/>rest_for_one"]
  ROOT --> TEL["TelemetrySup<br/>one_for_one"]
  ROOT --> INFRA["InfraSup<br/>one_for_one"]
  ROOT --> BUS["BusSup<br/>one_for_one"]
  ROOT --> JOBS["JobsSup<br/>one_for_one"]
  ROOT --> DOMAIN["DomainSup<br/>one_for_one"]
  ROOT --> GWS["GatewaySup<br/>rest_for_one"]

  INFRA --> PGP["PgPools (per context)"]
  INFRA --> NATSC["NatsConnection + ClusterMembership (KV)"]
  INFRA --> CACHE["CacheManager: L1 moka + L2 Valkey pool"]
  INFRA --> KEYC["KeyCache (DEKs, zeroize)"]
  INFRA --> MEMB["ClusterMembership"]

  BUS --> PUBSUB["Local PubSub"]
  BUS --> RELAYS["OutboxRelay × context"]
  BUS --> CONS["Consumers: SearchIndexer, NotifyConsumer, AuditSink, ProjectionUpdaters"]

  JOBS --> QW["QueueWorkerSup × queue<br/>(default, media, compliance, notify, maintenance, webhooks)"]
  JOBS --> CRON["CronScheduler"]
  JOBS --> PRUNE["JobPruner + Rescuer"]

  DOMAIN --> IDS["IdentitySup"]
  DOMAIN --> WSS["WorkspaceSup → Partitioned DynSup → WorkspaceActor*"]
  DOMAIN --> CHS["ChannelSup → Partitioned DynSup → ChannelActor*"]
  DOMAIN --> US["UserSup → Partitioned DynSup → UserActor*"]
  DOMAIN --> PRS["PresenceSup → PresenceShard × N"]
  DOMAIN --> AUD["AuditSup → AuditWriter × stream"]
  DOMAIN --> MED["MediaSup → ScanClient, ThumbnailerPool (separate processes)"]

  GWS --> LIS["Listener (accept loop)"]
  GWS --> SES["SessionSup → Partitioned DynSup → SessionActor*"]
  GWS --> RL["RateLimiter"]
```

**Why `rest_for_one` at the root:** start order is *telemetry → infra → bus → jobs → domain → gateway*. If Infra fails (for example the DB pool crashes), everything that depends on it restarts in order, and the **gateway stops accepting traffic until its dependencies are healthy again**. A Gateway crash, being last, affects nothing else.

### 6.2 Actor catalogue

| Actor | Cardinality | Restart | Owns (in memory) | Restart rebuilds from | Blast radius of a crash |
|---|---|---|---|---|---|
| **SessionActor** | 1 per WebSocket | temporary | socket writer, subscriptions, outbound queue, replay buffer (60 s / 2,000 events), rate buckets | nothing: client reconnects and resumes or resyncs | **1 connection**; the client auto-reconnects |
| **ChannelActor** | 1 per *active* channel, cluster-unique | transient + hibernate after 10 min idle | `channel_head` (seq, epoch), tail cache (≤ 200 msgs), write batch, idempotency LRU, local subscriber set | `messaging.channel_heads` + last N messages | **1 channel**: sends pause for ms; in-flight un-acked sends are retried by clients (idempotent) |
| **UserActor** | 1 per online user, cluster-unique | transient | device sessions, read-marker coalescer, notification prefs cache, presence merge | `readstate.*`, prefs | **1 user**: badges briefly stale |
| **WorkspaceActor** | 1 per active workspace | transient + hibernate | member/role projection, `Arc<PermissionSnapshot>`, activity publisher | `directory.*`, `access.*` projections | **1 workspace's** permission cache rebuilt (≤ 100 ms) |
| **PresenceShard** | N per node (fixed, by user hash) | permanent | presence map for its users, timers | heartbeats from sessions (rebuilt within one heartbeat interval) | presence for 1/N of users briefly "unknown" |
| **AuditWriter** | 1 per chain stream (e.g. 16), consumer of the `AUDIT` JetStream stream | permanent | chain head hash, batch | last row of its stream | audit events wait in JetStream; no loss |
| **OutboxRelay** | 1 per context | permanent | cursor | `outbox` table | event publication delayed; no loss (JetStream de-dup by message id) |
| **Event consumers** (search indexer, notify…) | 1+ per durable consumer | permanent | consumer position | JetStream durable consumer | that projection lags; nothing else |
| **Job workers** | per queue, concurrency-limited | permanent | running jobs | job table (rescuer re-queues orphaned jobs) | jobs retried with backoff |
| **CallActor** (Phase 17) | 1 per call | temporary | SFU session | n/a | 1 call |
| **AgentSession** (Phase 19) | 1 per agent connection | temporary | grant, scopes, rate buckets | grant table | 1 agent |

**Location transparency.** Code sends messages to `ChannelRef(channel_id)`, not to a concrete actor. The `kernel::Router` resolves it to a local actor (spawning it if absent and this node is the owner) or to the owner node over NATS request/reply (§12.4).

---

## 7. Durable jobs: our Oban equivalent

### 7.1 What we need (Oban feature parity, all open source)

| Oban capability | Kizuna `jobs` crate | Provided by |
|---|---|---|
| Jobs stored in Postgres; `SKIP LOCKED` fetching; LISTEN/NOTIFY wakeups | yes | `apalis-postgres` (pubsub listener) |
| **Transactional enqueue** (job exists only if the business tx commits) | `jobs.enqueue_in(&mut tx, job)` | `apalis_postgres::queries::push_tasks(&mut *tx, queue, items)` |
| Retries with exponential backoff, max attempts, retry predicates | per job type | Apalis `RetryPolicy::retries(n).with_backoff(…)` (Tower layer) |
| Timeouts, rate limiting, tracing, metrics per worker | yes | Apalis Tower middleware layers |
| Scheduled jobs (`run_at`) | yes | Apalis scheduled push |
| Cron | `CronScheduler` | `apalis-cron` |
| Priorities | yes | `apalis-postgres` `.priority(n)` |
| Batch fetching | yes | `apalis-postgres` `batch_size` |
| Multi-step workflows | yes (export: gather → package → upload → notify) | `apalis-workflow` (stepped flows) |
| Per-key serialisation | yes (e.g. one export per user at a time) | **ours** (advisory lock per key) |
| **Unique jobs** (dedupe by args within a period) | `UniqueSpec { keys, period, states }` → unique index on `(kind, unique_hash)` | **ours** (`jobs.unique` table) |
| **Queue rate limits** (e.g. 50 webhooks/s) | token bucket per queue, enforced at fetch | **ours** |
| Global concurrency per queue across the cluster | Postgres advisory locks + per-node limits | **ours** |
| Pruning completed jobs | `JobPruner` (keep 7 days, configurable) | **ours** |
| Orphan rescue (node died mid-job) | `Rescuer`: heartbeat / lock expiry → requeue | Apalis + **ours** |
| Pause / resume / cancel / retry / discard | Commands `ops.jobs.*` (audited) | **ours** |
| Dashboard ("Oban Web") | OpenObserve **Jobs** dashboard and alerts (as code) for history; `kizuna jobs ls` / `show` / `retry` / `cancel` / `discard` for live state and actions | **ours** (open source, no in-app UI) |
| Telemetry | spans per attempt, metrics: queued, running, latency, failures by kind | **ours** |

All of this lives behind a `JobQueue` port. If Apalis ever stalls, Underway or graphile_worker become a new adapter, and the features above (which are ours) stay unchanged.

### 7.2 Supervision integration

Each queue is a `QueueWorkerSup` with a bounded concurrency semaphore. Each running job is a supervised task with a **timeout** and a **heartbeat**. A panic in a job becomes a failed attempt, never a crashed node. If a node dies, the Rescuer on a surviving node re-queues jobs whose heartbeat is older than 30 s. Job handlers must be **idempotent**: they may run more than once, which is the same contract Oban has.

### 7.3 Queues

| Queue | Concurrency at the design point (1 vCPU) | Examples |
|---|---|---|
| `default` | 4 | scheduled messages, reminders, status expiry |
| `media` | 1 (CPU-bound, child process) | thumbnails, unfurls, scanner calls (if enabled) |
| `notify` | 8 (IO-bound) | notification fan-out to the inbox, OS push |
| `compliance` | 1, low priority, paused automatically when CPU > 70 % | DSR export, erasure, retention sweeps, eDiscovery |
| `maintenance` | 1, runs in a quiet-hours window by default | partition creation, index rebuilds, reconciliation |
| `webhooks` | 8 (IO-bound), rate-limited per target | outgoing webhooks with signed payloads |

Concurrency values are configuration, not code. A bigger box raises them.

### 7.4 Jobs vs events vs actors: which to use

| Need | Use |
|---|---|
| Must happen eventually, survive crashes, possibly long-running, retryable | **Durable job** (enqueued in the same tx) |
| Other contexts must learn that something happened | **Domain event** via outbox → JetStream |
| Low-latency, in-memory coordination (ordering, fan-out, presence) | **Actor message** |
| Fire-and-forget best effort (typing indicator) | **Core NATS publish** |

---

## 8. Backpressure, overload and isolation

| Layer | Mechanism | Behaviour when exceeded |
|---|---|---|
| Edge | Per-IP connection rate and concurrent connection caps | TCP refused or HTTP 429 |
| Gateway admission | Max sessions per node; CPU/memory high-water marks | `Control.Reconnect{after_ms}` → client tries another node |
| Per session, inbound | Token buckets per command class (send, edit, typing, search…) | `RATE_LIMITED` with `retry_after_ms` |
| Per session, outbound | Bounded queue (e.g. 1,000 events / 1 MB) | **Slow consumer**: drop the queue and send `Control.Resync`; the client refetches by `channel_seq`. One slow client never slows a channel |
| Actor mailboxes | kameo bounded mailboxes (sized per actor type: SessionActor 256, ChannelActor 1,024, others 64); senders use `try_send` / `tell` with a timeout | Sender gets `Overloaded` immediately and maps it to `UNAVAILABLE` with retry, instead of growing memory |
| ChannelActor writes | Batch (2 ms or 64 messages) with a max of 1 in-flight batch | Queue full → `Overloaded`; batching naturally absorbs bursts |
| Database | Per-context pools (bulkheads) with acquire timeouts; circuit breaker per pool | Breaker open → fast `UNAVAILABLE`; reads served from caches where safe |
| Search / media / webhooks | Separate pools, queues and processes | Their overload never touches messaging |
| Load shedding priority | 1 session heartbeats/acks → 2 message send → 3 history → 4 presence/typing → 5 search → 6 background | Under pressure we drop typing and presence first, never acks |

**Bulkheads summary:** sessions, channels, users and workspaces are partitioned supervisors. DB pools are per context. Media runs in **separate OS processes** (malformed-file exploits and decoder crashes stay contained). The agent gateway is a separate role.

---

## 9. Key flows

### 9.1 Send a message (durability path and realtime path)

```mermaid
sequenceDiagram
  autonumber
  participant C as Client A
  participant S as SessionActor (gw node)
  participant R as Router
  participant CH as ChannelActor (owner node)
  participant K as KeyCache
  participant DB as Postgres
  participant N as NATS
  participant S2 as SessionActor(s) B…

  C->>S: Command message.send {req_id, idem_key, channel_id, body}
  S->>S: decode · validate · rate limit
  S->>R: route(ChannelRef)
  R->>CH: (local call, or NATS request to the owner node)
  CH->>CH: authorize (Arc<PermissionSnapshot>) · idempotency LRU
  CH->>CH: assign message_id (UUIDv7) + seq = head.seq+1
  CH->>K: encrypt(body, DEK(ws, author), AAD=channel|msg|key)
  CH->>CH: append to batch (flush at 2 ms or 64 msgs)
  CH->>DB: BEGIN · INSERT messages · INSERT channel_events · INSERT outbox · INSERT idempotency · UPDATE channel_heads WHERE owner_epoch=$e · COMMIT
  DB-->>CH: ok (WAL fsync'd; + standby confirmed once one exists)
  CH-->>S: Reply ok {message_id, seq}
  S-->>C: Reply (optimistic message confirmed)
  CH->>S2: local PubSub → push Event to this node's viewers
  CH->>N: publish rt.ch.{id} MessageCreated + rt.ws.{ws}.activity (core NATS)
  N-->>S2: other nodes' gateways fan out to their sessions
  Note over DB,N: OutboxRelay → JetStream EVT_MESSAGING → Search (OpenSearch), Notify, Audit, Compliance consumers
```

- **Ack after commit:** an acknowledged message survives any process crash or reboot, because the WAL is fsync'd. On the single-node design point a *total disk loss* can lose up to 60 s (the WAL archive interval). Adding a synchronous standby (§12.5, stage 2) makes that 0 as well.
- **Batching is what makes one core enough.** At 1,000 msgs/s with a 2 ms flush window, Postgres sees around 300–500 commits/s instead of 1,000, each one a multi-row `unnest` insert.
- **Realtime fan-out is best effort.** If a cross-node message is lost, receivers detect a `channel_seq` gap and fetch the missing events. Correctness never depends on the bus.
- **Fencing:** if a stale owner (after a network partition) tries to write, `UPDATE … WHERE owner_epoch = $e` affects 0 rows. The transaction rolls back and the actor steps down.
- **Latency budget (p99, same region):** decode/route 0.3 ms + batch wait ≤ 2 ms + commit 2–4 ms + fan-out 1 ms + client network ≈ **< 20 ms server-side**, well inside the 100 ms target.

### 9.2 Connect, resume, resync

1. The client opens `wss://` and sends `Hello{token, device, protocol v, resume_token?, last_session_seq?}`.
2. The gateway authenticates (token hash lookup with a small cache) and spawns a `SessionActor` under a partitioned `SessionSup`.
3. If the resume token is valid and the buffer still covers `last_session_seq`, the server **replays** the buffer and the client shows "Resumed".
4. Otherwise it sends `Welcome{resync: true}`. The client sends its per-channel `last_seq` cursors, and the server returns deltas from `messaging.channel_events` (7-day window) or a "reload" for older gaps. The client shows "Resynced".
5. The session subscribes to `user:{me}` and `ws:{id}:activity` for each workspace, and to open channels.

### 9.3 Client reconnect policy

Full-jitter exponential backoff (base 250 ms, cap 30 s). An immediate retry happens on network-change events. On `Control.Reconnect{after_ms}` (drain), the client waits a random time in `[0, after_ms]` so thousands of clients do not reconnect at the same moment.

### 9.4 Read-state update

`read.mark` → UserActor (coalesces for 1–2 s, so the last write wins) → single upsert into `readstate.read_states` → publishes `ReadStateUpdated` on `rt.user.{id}`. All of the user's devices clear their badges.

### 9.5 Erasure (GDPR Art. 17), as a durable workflow job

`dsr.erase` → identity status set to `pending_erasure` and an `erase_user` workflow job enqueued **in the same transaction**. After the grace period the steps run: (1) check legal holds → (2) destroy the user's DEKs in the KeyStore (OpenBao KV) and append to the erasure ledger → (3) tombstone the profile as "Deleted user" → (4) purge search documents → (5) delete attachment objects → (6) revoke sessions → (7) write evidence to the audit log → (8) notify. Every step is idempotent and retried on failure. Progress is visible in the user's privacy screen and in the admin settings.

---

## 10. Failure model

| Failure | Detection | Containment | Recovery | User impact |
|---|---|---|---|---|
| Panic in a SessionActor | supervision event | 1 connection | client reconnects and resumes | Blip on one device (< 1 s) |
| Panic in a ChannelActor | supervision event | 1 channel | transient restart, reload head and tail (< 50 ms) | Sends in that channel delayed ms; clients retry idempotently |
| Poison message (handler panics on the same input repeatedly) | restart intensity exceeded | channel subtree escalates; the message is quarantined | command rejected with `INVALID`; the offending payload goes to a dead-letter table plus an alert | One message rejected; the channel continues |
| Slow / stuck handler | watchdog (> 250 ms) | that actor | supervisor restart; metric and alert | Minimal |
| Slow client | outbound queue full | that session | `Resync` | That client reloads deltas |
| Postgres restart / crash (single node) | pool errors, `/readyz` | pools' circuit breakers open | Postgres crash recovery (seconds); pools reconnect with backoff; actors reload | Sends return `UNAVAILABLE`, clients keep them in the offline outbox and retry; no acked data lost. *(Growth: automatic failover to a standby)* |
| DB overloaded | pool acquire latency SLO | per-context pools | shed low-priority work (search, history depth) | Degraded search and history, chat keeps working |
| Cluster peer unreachable (multi-node) | transport errors, missed heartbeats | traffic to that peer | after 5 s without heartbeat it is dead → re-placement; its sessions reconnect elsewhere | ≤ 5 s pause for channels it owned |
| Event consumer stuck or poison event | consumer lag, DLQ count | that projection | supervisor restart; poison event → `DLQ` stream after `max_deliver` | Search or notifications lag; chat unaffected |
| NATS down or restarting | client reconnect, health check | events and cross-node fan-out | single node: realtime stays in-process, outbox accumulates and relays catch up; cluster: NATS R3 survives one node loss | Single node: none visible. Cluster: cross-node delivery delayed seconds, no loss |
| Valkey down | pool errors, breaker | L2 cache only | cache-aside falls through to L1 / Postgres; rate limits fall back to per-node limits | Slightly higher latency; nothing breaks |
| OpenSearch down | health check, breaker | search only | indexer pauses (JetStream keeps events); queries return `UNAVAILABLE`; quick switcher uses its local index | "Search temporarily unavailable"; chat unaffected |
| OpenObserve down | exporter errors | telemetry only | OTLP exporter buffers (bounded) then drops; `kizuna doctor` and the `kizuna ops` CLI still read live in-process state | Operators lose history for the gap; users unaffected |
| `kizuna` process crash (OOM, bug) | container restart policy | n/a (single process) | restart < 2 s to ready; actors rebuilt lazily from Postgres; clients reconnect with jitter and resume or resync | 2–5 s "Reconnecting" for everyone; **no acked data lost** |
| Memory pressure | RSS vs budget (§12.1) | gateway admission stops new sessions at 85 % of budget; caches shrink; typing/presence shed | automatic as load drops | New connections refused politely (`Control.Reconnect{after_ms}`); existing users unaffected |
| Disk nearly full | free-space metric | jobs pause; event-log retention tightened | alert; retention/pruning jobs; operator action | Writes refused only at the hard floor (5 %) |
| *(Growth)* One of N nodes crashes | membership TTL (5 s) | its owned channels and users | leases expire → rendezvous re-placement → new owners claim (epoch+1) | ≤ 5 s pause in affected channels |
| *(Growth)* Network partition (split brain) | lease loss | stale owner fenced by `owner_epoch` | stale owner steps down on its first failed write | None (no duplicate or out-of-order writes) |
| Object storage down | health check | uploads and downloads | retry queue; UI shows "uploads unavailable" | Text chat unaffected |
| OpenBao / KMS unavailable | health check | KeyCache keeps unwrapped DEKs in memory (TTL 1 h, zeroized) | new keys queued; alert | Usually none; new workspaces or members delayed if the outage is long |
| Bad deploy | `/readyz` fails or the SLO evaluator burns after the deploy | n/a | Dokploy rolls back to the previous image (the image is versioned; migrations are expand-only, so rollback is safe) | Minutes of degradation at worst |
| Total loss of the app node (disk gone) | external uptime check | n/a | new node, restore Postgres from pgBackRest in SeaweedFS (PITR), replay the erasure ledger, start the app (RTO target < 1 h) | Outage; **≤ 60 s of acked messages at risk** (WAL archive interval) |

---

## 11. Security architecture

### 11.1 Zones and trust boundaries

```mermaid
flowchart LR
  subgraph Internet
    CL[Clients / agents]
  end
  subgraph DMZ
    LB[LB / WAF-lite: rate limits, size limits]
  end
  subgraph App["App zone (mTLS between all services)"]
    GW[Gateway] --- CORE[Core] --- WRK[Workers]
    MEDIA["Media sandbox processes<br/>(no network except S3, seccomp)"]
    UNF["Unfurl fetcher<br/>(egress-only, private IPs denied)"]
  end
  subgraph Data["Data zone (no internet egress)"]
    PG[(Postgres)] --- S3[(SeaweedFS)]
    BAO[OpenBao]
  end
  CL -- TLS 1.3 --> LB --> GW
  App -- mTLS --> Data
```

### 11.2 Controls

| Area | Design |
|---|---|
| **Transport** | TLS 1.3 only (rustls). Internal mTLS with certificates issued by OpenBao PKI (short-lived, 24 h) |
| **Service identity** | NATS: per-node credentials (NKeys/JWT), TLS, an account per environment with least-privilege subject permissions. Valkey: ACL user per environment, TLS, no `KEYS`/`FLUSHALL`. OpenSearch: security plugin, TLS, a role scoped to `kizuna-*` indices. DB: a role per context |
| **Configuration and secrets** (slice 0.4) | Config files hold secret *names* only. Secrets resolve by name: environment variable → **OpenBao KV v2** (AppRole login at startup, read, token revoked) → secrets-dir files (dev only). `[deployment] mode = "prod"` refuses to boot with PIN login on, any secret read from disk, OpenBao unreachable, or plain HTTP to a remote host, listing every violation at once. `kizuna config` and `/diagz` show each secret's *source*, never its value |
| **Content encryption** | Envelope encryption. A **KEK** lives in OpenBao Transit and never leaves it. **DEKs** are AES-256-GCM, one per `(workspace, author)`, wrapped by the KEK and stored in the **KeyStore** (OpenBao KV v2 at the design point; Database doc §5.9). Ciphertext uses a random 96-bit nonce, and the **AAD binds ciphertext to its location** (`channel_id‖message_id‖key_id`), so a ciphertext cannot be swapped between rows |
| **KeyCache** | Unwrapped DEKs are held in memory only, `zeroize`d on drop, with a 1 h TTL, and never logged or serialised |
| **Crypto-shredding** | Destroying a DEK makes every copy of that content unreadable, including backups and search shards (re-derived). Database doc §11 covers how erasure survives backup restores |
| **FIPS** | aws-lc-rs has a FIPS 140-3 validated mode. A build feature `fips` is used for deployments that require it |
| **AuthN (dev)** | Username + PIN, Argon2id at the OWASP baseline (m = 19 MiB, t = 2, p = 1) on the blocking pool behind a semaphore of 2. The worst case is about 40 MB of RAM, even during a login storm. Lockout and rate limits apply. **Prod refuses PIN auth** |
| **AuthN (prod, Phase 16)** | Passkeys (WebAuthn), password + TOTP, OIDC/SAML SSO, SCIM |
| **Sessions** | 256-bit random opaque tokens. Only `SHA-256(token)` is stored. Bound to a device. Idle and absolute expiry. Revocation pushes `SessionRevoked` and closes sockets in < 1 s |
| **AuthZ** | Hot path: permission bitfields evaluated in memory from `Arc<PermissionSnapshot>`, sub-microsecond. Admin, compliance and agent policies use Cedar (declarative, testable, auditable). Deny by default; every handler calls the `Authorizer` |
| **Input safety** | Protobuf size limits per field. Markdown is parsed into an AST server-side, so we never render HTML. File type sniffing, no SVG rendering. Unfurl SSRF guard |
| **Audit** | Every security-relevant action → `AuditWriter` (hash chain per stream) → `audit.events` (INSERT-only role). Chain heads are anchored every 5 min to object storage with object lock (WORM). `tools/audit-verify` runs daily |
| **Secrets** | Nothing in env files in prod. OpenBao agent injects short-lived DB credentials (dynamic secrets) |
| **Logs** | `Sensitive<T>` wrapper redacts in `Debug`/`Display`. Message content and PINs are never logged. Logs contain IDs, not names |
| **Supply chain** | `cargo-deny` (licences, advisories, bans), `cargo-vet`, SBOM (CycloneDX) per release, reproducible builds, `cosign` signatures, Trivy image scans, distroless non-root read-only containers |
| **Client** | Local DB encrypted with SQLCipher, key in the OS keychain, wiped on logout or revoke. Signed auto-updates (ed25519). No telemetry content beyond crash signatures, opt-in |
| **Break-glass** | Emergency admin access requires two people, is time-boxed and fully audited, with an alert to the security channel |
| **Residency** | A workspace is pinned to a **cell** (region). Its data, backups, keys and processing stay in that cell |

---

## 12. Clustering, sharding and scaling

### 12.1 Design point: memory budgets

**App node: 1 vCPU / 2 GB (hot path).** Enforced by configuration and checked by the small-box load test (slice 15.1, CI with `--cpus=1 --memory=2g`).

| Component | RAM budget | How it is held to budget |
|---|---|---|
| OS + container runtime + Dokploy agent + Traefik | ~350 MB | n/a (measured) |
| PostgreSQL 18 | ~400 MB | `shared_buffers = 224MB`, `work_mem = 4MB`, `max_connections = 40` (Database doc §7) |
| NATS + JetStream | ~64 MB | `max_memory_store: 32MB`, file storage for streams, `max_file_store: 2GB` |
| Valkey (L2 cache) | ~150 MB | `maxmemory 128mb`, `maxmemory-policy allkeys-lfu`, no persistence (cache only) |
| **kizuna** (the whole server) | **≤ 650 MB** at 10k connections | breakdown below |
| Page cache / headroom | ~386 MB | Postgres relies on it |

| kizuna item | Budget |
|---|---|
| Sessions: 10k × ≤ 20 KB (4 KB socket buffers each way, bounded outbound queue, shared `Arc` frames in replay buffers) | ≤ 200 MB |
| Active ChannelActors (tail cache ≤ 200 messages, hibernate after 10 min idle) | ≤ 120 MB |
| UserActors, WorkspaceActors, permission snapshots | ≤ 80 MB |
| **L1 cache (moka)**: tokens, profiles, placement, unfurls, KeyCache | ≤ 64 MB (hard weight limit) |
| Argon2 (2 × 19 MiB) + image child process (separate, capped at 128 MB) | ≤ 40 MB (+128 MB child) |
| Runtime, allocator, misc | ≤ 60 MB |

**Shared replay frames:** a fan-out event is encoded **once** into an `Arc<[u8]>` frame. Every session's queue and replay buffer hold a pointer to it, not a copy. That keeps per-connection memory under 20 KB.

**CPU on one core:** the hot path is decode → route → batch → one commit → encode once → write to N sockets. Background work (jobs, indexing, reconciliation) runs at lower priority behind semaphores and pauses when CPU is above 70 %.

**Dokploy server: 4 GB RAM / 1.5 vCPU in total** (the actual server). Hard caps from `deploy/dokploy/*.compose.yml`:

| Compose service | Container | RAM cap | CPU cap |
|---|---|---|---|
| (Dokploy itself) | dokploy, its Postgres and Redis, Traefik | ~700 MB (measured at setup) | n/a |
| `kizuna-vault` | OpenBao 2.7.3 | 192 MB | 0.10 |
| `kizuna-storage` | SeaweedFS 4.56 (`weed server -s3`, leveldb index) | 384 MB | 0.20 |
| `kizuna-infra` | OpenSearch 3.10.1 (heap 512 MB) | 1 GB | 0.60 |
| | OpenObserve 1.2.0 (memory cache 96 MB) | 384 MB | 0.25 |
| | NATS 2.15.3 + JetStream (`GOMEMLIMIT` 100 MiB) | 128 MB | 0.15 |
| | Valkey 9.2.1 (`maxmemory 96mb`) | 160 MB | 0.15 |
| **Total caps** | | **~2.9 GB** | 1.45 (caps, not reservations) |
| OS + page cache headroom | | ~1.1 GB | n/a |

**Production on this same 4 GB server** additionally needs PostgreSQL 18 (~400 MB) and `kizuna` (~500 MB). That leaves only ~200 MB of headroom, which is too tight for safe operation. Before going live, either give the server **6 GB or more**, or move `kizuna` + Postgres to their own node (the "app node" layout above).

### 12.1.1 Growth roles (only when needed)

| Role | Scales with | When to split it out |
|---|---|---|
| gateway | concurrent connections | > 10k connections per vCPU |
| core | active channels and users, message rate | sustained > 1,000 msgs/s per vCPU |
| worker | job and event backlog | job latency SLO burning |
| agents | agent connections | as soon as external agents are enabled in production (isolation) |

### 12.2 Membership: NATS KV

Each node writes `nodes.{node_id}` (roles, version, address) into the NATS KV bucket `kizuna_nodes` every 1 s with a 5 s TTL, and watches the bucket. That gives a live member list with no extra consensus system. On a single node the bucket simply has one key.

### 12.3 What NATS carries

| Pattern | Subjects / buckets | Used for |
|---|---|---|
| **JetStream streams** (durable) | `evt.{context}.…`, `AUDIT`, `DLQ` | Domain events between contexts, audit pipeline, dead letters (Database doc §9) |
| **Core pub/sub** (fast, best effort) | `rt.ch.{channel_id}`, `rt.ws.{workspace_id}.activity`, `rt.user.{principal_id}`, `rt.presence.{ws}.{shard}` | Realtime fan-out between nodes, presence, typing |
| **Request / reply** | `cmd.node.{node_id}` | Routing commands to the node that owns a channel or user |
| **KV buckets** | `kizuna_nodes` (TTL 5 s), `kizuna_owners` (TTL 10 s), `kizuna_config`, `kizuna_flags` | Membership, ownership leases, live config, feature flags |
| **Cache invalidation** | `cache.inval.{kind}` | Tells every node to drop L1 entries (§12.6) |
| **Ops stream** | `ops.>` (JetStream, 1 h) | `kizuna ops` CLI: supervision events, metrics snapshots, job events |

### 12.4 Ownership, routing and fan-out

- **Placement:** rendezvous (highest-random-weight) hashing of `channel_id` (or `user_id`, `workspace_id`) over live `core` nodes gives the preferred owner. Adding or removing a node moves only ~1/N of the keys.
- **Claim:** the owner creates the KV key `own.ch.{id}` in `kizuna_owners` (create-if-absent, TTL 10 s, renewed every 3 s), then increments `channel_heads.owner_epoch` in Postgres. The KV lease gives fast agreement, and the DB epoch is the **fence** against split brain.
- **Routing:** gateways keep a placement cache. Commands go to `cmd.node.{owner}` over NATS request/reply. A `WRONG_OWNER` reply refreshes the cache and retries once.
- **Fan-out:** the ChannelActor publishes once to `rt.ch.{id}`. Each gateway node subscribes to `rt.ch.{id}` **once**, ref-counted by its local viewers, and fans out in memory. Bus traffic is O(gateway nodes), not O(sessions). Within a single node the in-process PubSub short-circuits NATS entirely.
- **Unread indicators** for channels you are not viewing come from tiny `rt.ws.{id}.activity` events, so we never push full messages to every member of a huge community.
- **Large communities:** the member list and presence are **range-subscribed** (only visible rows), as Discord does.
- **Rebalancing:** after a topology change, actors whose owner moved finish their batch, release the lease and stop. The new owner claims lazily on the next message.

### 12.5 Data tier scaling

| Stage | Trigger | Action |
|---|---|---|
| 0 | **Design point** | One node, 1 vCPU / 2 GB: `kizuna` + Postgres co-located; WAL archived to SeaweedFS |
| 1 | CPU > 70 % sustained or RAM budget exceeded | **Scale up** the same node (2–4 vCPU / 4–8 GB) and raise the concurrency settings. No architecture change |
| 2 | RPO 0 required, or Postgres competes with the app | Move Postgres to its own small node and add a **synchronous standby** (RPO 0, automatic failover with Patroni) |
| 3 | One app node is not enough | 2+ `kizuna` nodes (same binary), 3-node NATS cluster (JetStream R3), Valkey replica, epoch-fenced ownership (§12.2–12.4). History reads go to replicas when `replica_lsn ≥ required` |
| 4 | Write IOPS > 60 % sustained or `messages` > ~1 TB | Move `messaging` to its own Postgres cluster. The per-context schemas make this a configuration change |
| 5 | A single messaging cluster saturates | **Citus**: distribute the `messaging` tables by `channel_id` across worker nodes (co-located, so a channel's history stays on one node), behind the `MessageStore` port |
| 6 | Multi-region / residency | **Cells**: an independent full stack per region. A tiny global directory maps `workspace → cell` |

---

### 12.6 Caching architecture

**Goal:** serve hot reads from memory, keep Postgres for truth, and never serve stale permissions.

```mermaid
flowchart LR
  REQ[Command / query] --> A{Owned by an actor?}
  A -- yes --> ACT["L0: actor state<br/>(single writer, always fresh)"]
  A -- no --> L1["L1: moka (in-process)<br/>µs · per node"]
  L1 -- miss --> L2["L2: Valkey (shared)<br/>~0.2 ms · all nodes"]
  L2 -- miss --> PG[(PostgreSQL 18)]
  PG -- fill --> L2 -- fill --> L1
  W[Writes] --> PG
  W -- "after commit: cache.inval.* (NATS)" --> L1
  W -- "after commit: DEL / SET" --> L2
```

| Level | What lives there | Consistency | Bound |
|---|---|---|---|
| **L0: actor state** | ChannelActor (channel head, **last 200 messages**, so the first history page never hits the DB), WorkspaceActor (`PermissionSnapshot`, members, roles), UserActor (read states, notification prefs) | **Always fresh**: the actor is the single writer | Hibernation after 10 min idle |
| **L1: moka** (per node) | Session-token → principal (30 s), principal profiles / display names (5 min), channel → workspace / placement (until invalidated), link unfurls, KeyCache (DEKs, 1 h, zeroized) | Invalidated by `cache.inval.*` on NATS; TTL as a safety net | 64 MB weight limit, TinyLFU eviction |
| **L2: Valkey** (shared) | Sessions (for cross-node auth), **rate-limit buckets** (cluster-wide), presence snapshots, idempotency keys (24 h), hot query results (member list pages, channel lists, pins, unread counts), unfurl cache, search "recent" results, OpenSearch query cache keys | Cache-aside with versioned keys (`v{schema}:{kind}:{id}:{version}`); writers `DEL`/`SET` after commit | `maxmemory 128mb`, `allkeys-lfu`, no persistence |
| **Encode-once frames** | Each fan-out event encoded once and shared by every recipient | Immutable | Freed after delivery |
| **Postgres** | `shared_buffers` + OS page cache; monthly partitions keep hot data small | Native | §12.1 |
| **Client** | Encrypted SQLite cache + in-memory stores; images by content hash | `channel_seq` deltas | ~500 MB disk |

**Rules**
1. **No plaintext user content in Valkey.** Only IDs, counters, metadata, and ciphertext with its `key_id`. Decrypted text exists only in process memory (L0/L1) and on the client.
2. **Permissions are never cached with a TTL.** They are pushed: a role or overwrite change rebuilds the `PermissionSnapshot` in the WorkspaceActor and broadcasts `cache.inval.perm.{workspace}`, so a revoke takes effect on every node within milliseconds.
3. **Stampede protection:** moka `get_with` coalesces concurrent misses, Valkey fills take a short lock key (`SET NX PX 2000`), and TTLs get ±10 % jitter.
4. **Fail open to the database:** if Valkey is down, reads go L1 → Postgres and rate limits fall back to per-node buckets (§10).
5. **Observable:** hit ratio, evictions, fill latency and memory for every cache kind feed the OpenObserve **Cache** dashboard.

## 13. Observability

**One container, OpenObserve.** Dokploy handles deploys and restarts; the `kizuna` CLI shows live in-process state. There is no in-app operator console (dropped 2026-12-04). No Prometheus, no Grafana (no Loki, Tempo, Mimir or Alertmanager either): OpenObserve stores, queries, dashboards and alerts on all three signals (ADR 025).

```mermaid
flowchart LR
  APP["kizuna (every node)<br/>tracing + metrics + logs"] -- "OTLP/HTTP protobuf (batched, bounded queues)" --> OO["OpenObserve<br/>(one container)"]
  NATS[NATS /varz /jsz] -. sampled by kizuna, re-exported over OTLP .-> APP
  PG[(Postgres pg_stat_*)] -. sampled by kizuna .-> APP
  VK[(Valkey INFO)] -. sampled by kizuna .-> APP
  OO --> UI["Dashboards · log search · trace explorer · alerts"]
  APP -- "ops stream (NATS)" --> CLI["kizuna CLI<br/>(doctor, ops, jobs, dlq)"]
```

| Signal | Implementation |
|---|---|
| **Wiring** (`platform/telemetry`, slice 0.3) | Application code uses only `tracing`. The `kizuna-telemetry` crate connects it to stdout and to OpenTelemetry 0.33 → OTLP/HTTP (protobuf) → OpenObserve (`/api/<org>/v1/{traces,logs,metrics}`, basic auth resolved like every secret: env → OpenBao → secrets dir). Configured by `[telemetry]` and `[openobserve]`. One blocking HTTP client shared by the three exporters; exporters start before and flush after the Tokio runtime |
| **Traces** | `tracing` spans → `tracing-opentelemetry`. Every HTTP request gets a server span that **continues the caller's W3C `traceparent`** and returns its trace ID in `x-trace-id`; the desktop sends a `traceparent` on every request, so a click opens that exact trace. Later, trace context travels **inside actor messages** (`Envelope<M>{ ctx, msg }`), NATS headers, outbox rows and job rows, so one trace follows client → gateway → channel → DB → NATS → consumer → OpenSearch. **Head-sampled** (parent-based, `sample_ratio`; 1.0 in dev). Tail sampling ("all errors and slow requests, 5 % of the rest") needs a collector in front of OpenObserve; revisit when volume requires it. Span events are not recorded: events travel once, as logs |
| **Metrics** | OpenTelemetry metrics API → OTLP push every `metrics_interval_secs`. Now: `http.server.request.duration` (route *template*, method, status) and `process.cpu.utilization` / `process.memory.usage`. Planned: golden signals per command; **actor metrics** (mailbox depth, processing time, restarts, live counts); gateway; DB pools and `pg_stat_io`; NATS (stream and consumer lag, from `/jsz`); Valkey (hit ratio, memory); OpenSearch (index lag, query latency); jobs. **No `/metrics` endpoint** (ADR 025). **No exemplars yet:** the Rust OpenTelemetry SDK (0.33) does not record them, so a metric point cannot name its trace. Request ↔ trace ↔ log correlation goes through the trace ID on spans and logs; the request's own duration is on its span |
| **Logs** | `tracing` events. Stdout: compact text (ANSI only on a terminal). OpenObserve: OTLP log records carrying the active `trace_id` and `span_id`, so OpenObserve's "View trace" / "View logs" links work in both directions |
| **Redaction** | By field name (`password`, `pin`, `secret`, `token`, `authorization`, `cookie`, `email`, `phone`, `api_key`, …; whole words, so `pin_hash` is caught and `spinner` is not), applied on **all three paths**: the stdout formatter, a span processor (span and span-event attributes) and a log processor (log attributes). `kizuna_config::Secret` prints `[redacted]`. Message text is not inspected: secrets must never be interpolated into messages |
| **Dashboards and alerts** | OpenObserve dashboards and alerts, **kept as code** in `deploy/openobserve/` (`dashboards/`, `alerts/`) and applied by `kizuna doctor --apply-observability`. SLO burn-rate alerts: delivery p99 < 100 ms, send success ≥ 99.9 %, connect success ≥ 99.9 % |
| **`kizuna` CLI** (operators, audited) | The *live* view and actions: `kizuna doctor`, `kizuna ops tree` / `nodes` / `placement` / `events`, `kizuna jobs …`, `kizuna dlq replay`. It works even if OpenObserve is down, because it reads the NATS ops stream and in-process ring buffers. Chaos is not here: it stays dev/staging tooling (`tools/chaos` + Toxiproxy) |
| **Health and diagnostics** | `/livez`, `/readyz` (dependencies healthy and not draining; state *changes* are logged, steady state is silent), `/diagz` (version, uptime, live CPU/RSS, telemetry link template; shown in the desktop Diagnostics panel) |
| **Resilience** | Exporters use bounded batch queues (2,048 spans / 2,048 log records) and a 5 s HTTP timeout; when full, new telemetry is dropped. If OpenObserve is unreachable, requests are unaffected (verified: sub-millisecond `/readyz` with OpenObserve down) and shutdown stays bounded (3 s). Telemetry never blocks or slows the app |

## 14. Deployment and operations

- **Dev:**
  - On the Mac: Postgres.app **18.7** (`createdb kizuna_dev`), plus `brew install nats-server valkey` (`nats-server -js`). The installed Redis 8 also works as the dev cache.
  - On Dokploy (shared dev infrastructure): OpenSearch, OpenObserve, OpenBao and SeaweedFS, with an `kizuna-dev` index prefix, org, namespace and bucket.
  - `kizuna doctor` checks every dependency and version, and `just dev` runs the server plus the desktop client.
  - Local cluster test: `just cluster 3` starts three `kizuna serve` processes against the same Postgres and NATS.
- **Prod (Dokploy):**
  - App node: a compose app with `kizuna` (distroless, ~25 MB), `nats` (official image + `deploy/nats.conf`) and `valkey` (official image + `deploy/valkey.conf`), plus Postgres 18 (Dokploy-managed or native).
  - Dokploy server: the `kizuna-vault`, `kizuna-storage` and `kizuna-infra` compose services from `deploy/dokploy/`. Traefik (from Dokploy) terminates TLS and proxies the WebSocket. The container restart policy is `unless-stopped`, with memory limits matching §12.1.
- **Release pipeline:** build (reproducible, static musl) → test (including the 1 vCPU / 2 GB load test) → SBOM → sign (cosign) → image push → Dokploy deploy → `/readyz` gate → automatic rollback to the previous image if readiness or the SLO evaluator fails within 10 minutes.
- **Graceful shutdown (per node):**
  1. `/readyz` goes false, so the LB stops sending new connections.
  2. Sessions get `Control.Reconnect{after_ms: 0–30 000 jittered}` and drain.
  3. ChannelActors flush batches and stop. The node marks itself `draining` in NATS KV, so peers re-place its channels immediately.
  4. Job workers stop fetching and finish or time out their running jobs; unfinished jobs return to the queue.
  5. Outbox relays flush, JetStream consumers ack in-flight messages, the node deletes its membership key, and the process exits.
- **Migrations:** expand → deploy → contract, never locking DDL (`squawk` in CI). Migrations run as a job before the rollout.
- **Runbooks:** one per failure-table row (§10). Each is exercised in quarterly game days.

---

## 15. Client runtime architecture (GPUI desktop)

### 15.1 Structure

```mermaid
flowchart TB
  subgraph Main["Main thread (GPUI foreground executor)"]
    V[Views] --> VM[View models]
    VM --> ST[Stores: Entity&lt;…&gt;]
  end
  subgraph Net["Sync thread (dedicated Tokio runtime)"]
    SE[SyncEngine] --> BE{Backend}
    BE --> LIVE[LiveBackend: WebSocket, resume, backoff]
    BE --> MOCK[MockBackend: scripted data + fault injection]
    SE --> LS[(LocalStore: SQLite + SQLCipher)]
    SE --> OB[Offline outbox]
  end
  ST -- Commands (bounded channel) --> SE
  SE -- Events / Replies (bounded channel) --> ST
```

- **Threading:** GPUI owns the main thread. All networking, crypto and disk IO run on the sync thread's Tokio runtime and talk to the main thread through bounded channels. Stores apply event batches once per frame, so a burst of 1,000 events causes one re-render, not 1,000. The `Backend` trait is sans-IO (`send`, `poll(now)`, `next_wake`), so the same backend runs on the sync thread or, like `MockBackend` today, straight from GPUI timers (`client/session`, slice 1.11).
- **Rendering performance:** variable-height virtual list with measured-height caching. Message bodies are pre-parsed into a render AST off the main thread. Images are decoded off-thread and cached by size.
- **Offline-first:** recent channels are cached locally, so the app opens instantly from cache and then syncs deltas by `channel_seq`. Commands made offline wait in the outbox (idempotency keys make replay safe).
- **Failure isolation in the client:** a panic in the sync engine is caught, the engine restarts (the same supervision idea, applied client-side), and the UI shows "Reconnecting". The UI never crashes because the network did.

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
| **Permission model** (role bitfields + channel overwrites + private membership + timeouts) | Shape `WHERE` clauses and sync rules cannot express our evaluator. We would need an authorising proxy in front of every shape, duplicating the Access context | `Authorizer` on every command and subscription |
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
| Local database | rusqlite with **SQLCipher compiled in** (`bundled-sqlcipher`; vendored OpenSSL 3 (Apache-2.0) on Windows/Linux) |
| TLS | rustls + the OS trust store via `rustls-platform-verifier` |
| Assets | fonts (Inter, JetBrains Mono: SIL OFL 1.1), icons (Lucide: ISC) and Fluent translations embedded at compile time |
| Secrets | OS keychain through `keyring` (Keychain / Credential Manager / Secret Service) |
| Updates | self-update: download the new binary, verify its **ed25519 signature**, atomically swap, relaunch. Release channels: stable / beta |
| Targets | macOS (universal aarch64 + x86_64), Windows (x86_64, aarch64), Linux (x86_64, aarch64) |
| Size / memory targets | < 40 MB on disk, < 250 MB RAM with 5 workspaces open |

**Packaging caveat (honest):** the executable is self-sufficient, but each OS expects a thin wrapper for a polished install. macOS needs a signed `.app` bundle for notifications, keychain access and Gatekeeper; Windows needs code signing to avoid SmartScreen warnings; Linux ships as the bare binary or an AppImage. Each wrapper contains **the same single binary**. Nothing is split out.

## 16. Agent gateway (Phase 19)

```mermaid
flowchart LR
  LLM[Agent / MCP host] -- "MCP over streamable HTTP<br/>OAuth 2.1 bearer = grant token" --> AGW
  subgraph AGW[Agent gateway role]
    T[Tool registry<br/>generated from proto descriptors]
    AS[AgentSession actor per connection]
    AP[Approval broker]
  end
  AS -- "Command{principal=agent, on_behalf_of=user, grant}" --> ROUTER[Same Router as human sessions]
  ROUTER --> AUTH{user perms ∩ grant scopes}
  AUTH -->|sensitive| AP --> UI[User's GPUI client: approve / deny]
  AUTH -->|ok| CTX[Contexts]
```

- Built with **rmcp** (Apache-2.0). Tools are **generated from the proto Command catalogue**, so there is no separate API to maintain. Channel events are exposed as MCP resources with subscriptions.
- Agents are principals with their own rate limits, their own supervision subtree and their own deployment role. A misbehaving agent cannot starve human traffic.
- Every agent action is audited as `agent X on behalf of user Y under grant Z`.

---

## 17. Architecture decision records (index)

| ADR | Decision | Status |
|---|---|---|
| 001 | Modular monolith with roles, not microservices | Accepted |
| 002 | kameo (built-in OTP supervision, bounded mailboxes) + thin own `kernel`; ractor fallback | Accepted |
| 003 | Protobuf over WebSocket; one Command catalogue for UI, bots and agents | Accepted |
| 004 | Postgres as system of record; per-context schemas and roles | Accepted |
| 005 | Single-writer ChannelActor + DB epoch fencing for per-channel order | Accepted |
| 006 | Realtime fan-out on core NATS (best effort) + `channel_seq` repair | Accepted |
| 007 | Transactional outbox → NATS JetStream for domain events | Accepted |
| 008 | **Apalis** (+ apalis-postgres) for durable jobs behind a `JobQueue` port (Oban model); Underway / graphile_worker fallbacks | Accepted, with a spike in slice 2.7 |
| 018 | fastwebsockets for the WebSocket hot path (axum for plain HTTP) | Accepted |
| 009 | Application-level envelope encryption with DEK per (workspace, author) for crypto-shredding | Accepted |
| 010 | Open-source-only stack with a licence register and CI enforcement | Accepted |
| 011 | Threads are channels | Accepted |
| 012 | ~~Snowflake 64-bit IDs~~ superseded by ADR 020 (UUIDv7) | Superseded |
| 013 | Not E2EE by default (compliance features need server-side access) | Accepted; revisit |
| 014 | Cells for multi-region and data residency | Proposed (growth stage 6) |
| 015 | No off-the-shelf local-first sync engine; own protocol; CRDTs only where merging edits is the point: composer drafts across devices (Loro, ADR 026) and future collaborative docs | Accepted |
| 016 | App node 1 vCPU / 2 GB runs the hot path (`kizuna`, Postgres, NATS, Valkey); OpenSearch and OpenObserve run on the Dokploy server | Accepted |
| 017 | Reuse existing infrastructure: local Postgres 18 (dev), OpenBao and SeaweedFS on Dokploy | Accepted |
| 019 | **Single clusterable server binary** (`kizuna`) and **single client binary** (`kizuna-desktop`); infrastructure services run alongside (Postgres, NATS, Valkey, OpenSearch, OpenObserve) | Accepted |
| 021 | Two-level cache: L1 in-process (moka) + L2 Valkey, invalidated over NATS | Accepted |
| 022 | OpenSearch for search (Tantivy embedded only for `--dev` / fallback) | Accepted |
| 023 | OpenObserve as the single-container observability backend (OTLP). The in-app System Console was dropped on 2026-12-04: OpenObserve (dashboards, alerts), Dokploy (deploys, restarts) and the `kizuna` CLI (live state, job and DLQ actions) cover operations, so the chat client carries no devops UI | Accepted |
| 024 | **Own UI kit (`client/ui-kit`); GPUI Kit not adopted.** Evaluated 2026-12-03: GPUI Kit 0.12 (Longbridge, Apache-2.0) pins the same `gpui-pre =0.3.15`, passes our licence/advisory policy, and has 75+ components. Rejected because (1) its theme expresses colours, fonts and radius but not our depth system (layered elevation, rim light, tactile states) or motion system (springs, choreography), so the defining parts of the design language would fight the library; (2) adopting it ties our GPUI upgrades to its release cadence; (3) owning the components keeps the design language, accessibility and performance (100k-message lists) fully under our control. Cost accepted: we build text input (IME, selection), virtual lists, menus/popovers, dialogs and focus handling ourselves | Accepted |
| 020 | PostgreSQL 18 minimum; UUIDv7 keys everywhere (replaces ADR 012 Snowflake) | Accepted |
| 026 | **Rich text: Notion-style editor on proven crates, own GPUI view.** The composer and all text fields share one model (`client/rich-text`, no GPUI) and one view (`ui-kit::text_editor`). The document is a **Loro** rich text: one text, inline marks, block types as marks on line breaks (Quill-style), mentions as object characters; Loro was chosen over yrs for its richer mark semantics (expand rules per mark), Unicode/UTF-8 position APIs, cursor-restoring undo and snapshot/merge, which also make drafts sync across devices (6.4). Paste reads HTML with **html5ever** and markdown with **pulldown-cmark**; the clipboard's HTML flavour comes from **arboard** (GPUI's clipboard is text-only). Markdown converts as you type and markers disappear (WYSIWYG); `/` commands, the selection toolbar and the mention picker come in slice 1.5. Rejected: a home-grown document core (large, already solved) and visible-marker editing | Accepted |
| 025 | **OpenObserve is the only observability backend: no Prometheus or Grafana path.** Every signal (traces, logs, metrics) is pushed over OTLP to OpenObserve; dashboards and alerts live in OpenObserve, as code. Consequences: no `/metrics` scrape endpoint and no Prometheus exporter crates (they would also pull `prometheus` + protobuf 3 onto the 1 vCPU / 2 GB node); infrastructure services do not expose Prometheus endpoints either (OpenBao's `prometheus_retention_time` removed). Metrics from NATS, Postgres, Valkey and OpenBao are sampled by `kizuna` through their own APIs (`/jsz`, `pg_stat_*`, `INFO`, `sys/metrics?format=json`) and re-exported over OTLP. Grafana-family components (Loki, Tempo, Mimir, Alertmanager) are not used | Accepted |
