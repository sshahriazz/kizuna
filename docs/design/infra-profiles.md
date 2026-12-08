# Infrastructure profiles: Solo and Cluster

**Status:** proposed 2026-12-08, waiting for the owner's sign-off. Nothing in
docs/02-ARCHITECTURE.md or the code changes until it is approved; the ADR 032
amendment it asks for is in §8.

**In one line:** the same `kizuna` binary runs in one of two profiles. **Solo**
(one node) needs only the services the product depends on and uses built-in
versions of the rest. **Cluster** (N nodes) adds the services that let nodes
share work. Every service stays supported; what changes is that the scaling
services are switched on by configuration, when there is a second node to
serve, instead of running from day one.

---

## 1. Why: what the server depends on today (measured 2026-12-08)

135 client operations are built (122 commands and queries from
`contracts/catalog.toml`, plus 13 HTTP endpoints; the 22 not yet built are left
out). For each service: the operations that stop without it, its role in
sending a message, and its share of the deployed memory limits (4.7 GB in
`deploy/dokploy/`).

| Service | Operations that stop without it | Calls per message sent | Memory share |
|---|---|---|---|
| Postgres | 133 (98.5%) | 1 transaction | 15.0% |
| SpiceDB | ~96 (71%); cached answers keep working in an outage | 0 (cached when a channel is opened) | 8.2% |
| OpenBao | ~27 (20%): message text, drafts, status, files | only an author's first message in a workspace | 4.1% |
| ZITADEL | 3 (2.2%), but every new sign-in and sign-up | 0 | 16.3% |
| S3 / SeaweedFS | 8 (5.9%): files, pictures, previews, exports | 0 | 8.2% |
| OpenSearch | 1 (0.7%): message search | 0 | **21.8%** |
| NATS | 0 (search stops receiving new messages) | 0 | 2.7% |
| Valkey | 0 (nothing reads or writes it; health check only) | 0 | 3.4% |
| OpenObserve | 0 user operations (logs, metrics, alerts) | 0 | 8.2% |

OpenSearch, NATS and Valkey hold **~28% of the memory for 1 of 135
operations**. On one node that is cost without benefit: live events already
go through the in-process hub (`platform/kernel/src/hub.rs`), durable work
through our own Postgres job queue, permission changes through
`access.authz_outbox`, and caching through moka. NATS and Valkey exist to share
work and state **between** nodes, and there is one node.

## 2. Principles

1. **Postgres is the source of truth.** Everything else can be rebuilt from
   it (search index, SpiceDB) or copied (files). Switching backends is a
   copy or a rebuild, never a data migration.
2. **One interface per capability, two real implementations.** The built-in
   one is correct and durable on one node; it is not a test double.
3. **Config chooses, startup checks.** A missing section means the built-in
   implementation. A section that is present but invalid stops startup (today
   it logs an error and quietly turns the feature off). A service that is
   configured but unreachable while running still degrades as it does now.
4. **Chosen in one place.** One wiring module picks every backend at startup;
   feature code receives the interface and never asks which one it got.
5. **One test suite per interface, run against every implementation.**
6. **Built-ins are one-node only, and the server enforces it** (§4.3).
7. **Events start in Postgres.** The event is written in the transaction of
   its change (transactional outbox). A broker, when there is one, only
   delivers it afterwards. This holds in both profiles.

## 3. What the product supports

| Capability | Interface (exists today) | Solo default (built in) | Cluster (external) |
|---|---|---|---|
| Data, sequencing, jobs, outboxes | n/a | Postgres | Postgres (+ standby, pooler, replicas: §6.2) |
| Sign-in | `TokenVerifier` | ZITADEL | ZITADEL |
| Permissions | `Authorizer`, `RelationshipSink` | SpiceDB | SpiceDB |
| Key wrapping (KEK) | `Kek` | OpenBao Transit | OpenBao Transit |
| Files | `Blobs` over `ObjectStore` | **local folder** (`object_store` `LocalFileSystem`, fsync on) **or** S3 | S3 (SeaweedFS) |
| Domain events | `Handler` + transport | **Postgres outbox, read in-process with a cursor per consumer** | NATS JetStream |
| Live fan-out | in-process `Hub` | in-process `Hub` | `Hub` on each node + core NATS between nodes |
| Message search | `MessageIndex` | **Tantivy index on disk** | OpenSearch |
| Cache | moka (L1) | moka | moka + invalidation over NATS; Valkey L2 **decided in 15.5** (§6.3) |
| Telemetry | OTLP | stdout, or OpenObserve | OpenObserve |

People and channel search already run in Postgres and are unaffected.

Not included, needs a separate decision: a key-file `Kek` instead of OpenBao.
It is possible, but it keeps the master key on the same machine as the data,
which weakens both the protection of backups and crypto-shredding (ADR 034).
If wanted, only behind an explicit setting and refused in prod by default.

## 4. The code solution

### 4.1 Configuration

```toml
[deployment]
mode = "prod"
profile = "solo"            # "solo" (default) or "cluster"

# Files: give a folder OR an [s3] section, not both.
[files]
dir = "/var/lib/kizuna/files"

# Search: give a folder OR an [opensearch] section, not both.
[search]
dir = "/var/lib/kizuna/search"

# Present only when used. Absent = the built-in implementation.
# [nats]  url = "nats://nats:4222"
# [s3]    endpoint = "…"
# [opensearch] url = "…"
# [valkey] url = "redis://valkey:6379"
```

Startup rules (checked in `kizuna-config`, shown by `kizuna config`):

| Rule | Result if broken |
|---|---|
| A section that is present must be complete and valid, and its secrets must resolve | refuse to start |
| `[files] dir` and `[s3]` together, or `[search] dir` and `[opensearch]` together | refuse to start |
| `profile = "cluster"` needs `[nats]`, `[s3]` and `[opensearch]`, and refuses `[files]` / `[search]` folders | refuse to start |
| `[valkey]` in Solo | start, with one warning: "configured but unused in solo" |

### 4.2 Wiring

A new `apps/kizuna/src/backends.rs` builds the files store, event transport,
search index and probes from the config, once, and logs one line per
capability (`files: local folder /var/lib/kizuna/files`). Today's scattered
`match … Err(e) => tracing::error!(…unusable…)` blocks in `main.rs` and
`media_http.rs` move there. Health and `kizuna ops tree` report
`files: built-in` instead of `s3: down`; probes exist only for configured
services.

### 4.3 One-node guard

In Solo, the server takes a Postgres session advisory lock
(`pg_try_advisory_lock` on a fixed key) at startup and holds it while running.
A second Solo node on the same database refuses to start with
"another solo node is running (pid …, host …)". Cluster nodes don't take it.
Tantivy's own index lock also stops two writers on one index folder.

### 4.4 Events without NATS

- A table `infra.event_cursors (consumer text primary key, position bigint)`.
- Each consumer reads outbox rows after its position, in order, woken
  in-process after each commit (the relay's existing `Notify`) and every 1 s
  as a fallback, then advances its position.
- Delivery is at least once, as with JetStream; handlers are already
  idempotent (index writes carry versions; the inbox table records handled
  events).
- Outbox rows are deleted once every consumer is past them, which also stops
  the outbox growing when NATS is absent (today it grows without limit).
- The JetStream-specific catch-up (`search/watch.rs`: "the stream let go of
  events") isn't needed: the outbox never drops events.
- Moving to NATS: the relay starts from the slowest consumer's position, so
  nothing is skipped or repeated beyond what at-least-once allows.

### 4.5 Files on local disk

- `LocalFileSystem::new_with_prefix(dir)` with fsync and empty-folder
  cleanup; the workspace `object_store` dependency gains its `fs` feature
  (today `default-features = false, features = ["aws"]`).
- `Blobs` encrypts in chunks before writing, so files are encrypted on disk
  exactly as in S3.
- **Backups must include the folder** (pgBackRest covers Postgres only):
  the off-site job copies it. The files' RPO is then the copy interval, not
  zero. Where that matters, use S3 (§5).
- `kizuna files copy-to-s3`: copies every object, verifies sizes and
  checksums, then tells you to switch the config.

### 4.6 Search in Tantivy

- A `MessageIndex` implementation (`apps/kizuna/src/search/tantivy.rs`) with
  the same behaviour the contract defines today: versions, filters,
  typo-tolerant words and phrases.
- The test-only in-memory index and the OpenSearch tests become one shared
  suite run against all three.
- One writer with a small memory budget (tens of MB), committing about once a
  second; searches read through mmap, which uses the page cache.
- The index holds readable words, as OpenSearch's does: the folder has the
  same protection as the data directory and is not backed up (rebuildable
  with `kizuna search reindex`).

## 5. What we run

### 5.1 Our production, now: Solo

```mermaid
flowchart LR
  subgraph App["App node: 1 vCPU / 2 GB"]
    APP["kizuna (solo)<br/>hub · moka · outbox consumers · Tantivy"]
    PG[("PostgreSQL 18")]
    APP <-- "Unix socket" --> PG
  end
  subgraph Dok["Dokploy server: 12 GB / 2 vCPU"]
    IDM[ZITADEL]
    SPI[SpiceDB + its Postgres]
    BAO[OpenBao]
    S3[(SeaweedFS: files + backups)]
    OO[OpenObserve]
  end
  APP --> IDM & SPI & BAO & S3
  APP -. OTLP .-> OO
  PG -. WAL archive .-> S3
  S3 -. off-site copy .-> OFF[(second provider)]
```

- **Stopped:** OpenSearch, NATS, Valkey.
- **Files stay in SeaweedFS** for us: it already runs for backups, and it
  keeps files off the app node, so their RPO matches Postgres's. The local
  folder is for one-box installs (§5.2).
- **kizuna and Postgres on the same node, over a Unix socket:** no TCP or
  TLS on the hot path. Never measure performance through the dev path
  (Traefik with TLS on 443).

App node memory budget (replaces the §12.1 table):

| Component | Today's budget | Solo |
|---|---|---|
| OS, container runtime, Dokploy agent, Traefik (idle) | ~350 MB | ~350 MB |
| PostgreSQL | ~430 MB (`shared_buffers = 256MB`) | **~560 MB** (`shared_buffers = 384MB`) |
| NATS | ~64 MB | 0 |
| Valkey | ~150 MB | 0 |
| kizuna | ≤ 650 MB at 10k connections | ≤ 650 MB + Tantivy writer ~50 MB |
| Page cache / headroom (Postgres and Tantivy reads) | ~356 MB | ~440 MB |

The app node gains about 214 MB (NATS and Valkey). The larger saving,
OpenSearch's 1 GB, is on the Dokploy server, where it gives SpiceDB, ZITADEL
and OpenObserve room and makes room for Postgres while `kizuna-db` still
runs there.

Postgres also needs: the WAL on local NVMe (the commit fsync is the largest
part of send latency), `synchronous_commit = on` (an acknowledged message is
never lost), and a small connection pool sized to the cores (`REQUEST_POOL`).

### 5.2 A one-box install (self-hosters, laptops)

kizuna + Postgres + ZITADEL + SpiceDB + OpenBao, with files and search in
local folders. Every feature works.

### 5.3 Dev and CI

- Dev runs Solo. `brew install nats-server valkey` and `just nats` become
  optional.
- CI runs every interface's shared test suite against both implementations,
  plus one Cluster job with NATS, SeaweedFS and OpenSearch containers, so
  neither path goes stale.

## 6. Cluster, later (slice 15.5)

### 6.1 When to move

From the existing stages (docs/02 §12.5), using what slice 15.1 measures:

| Trigger | Step |
|---|---|
| CPU > 70% sustained, or the memory budget exceeded | Scale the node up (2–4 vCPU / 4–8 GB). Still Solo |
| RPO 0 needed, or Postgres competes with the app | Postgres on its own node + synchronous standby. Still Solo |
| One app node isn't enough, or no-downtime deploys are required | **Cluster** |

A well-tuned Solo node is expected to cover the §1.4 targets (≥ 1,000 msgs/s,
≥ 10k connections on 1 vCPU / 2 GB); 15.1 proves it or tells us when to move.

### 6.2 What Cluster adds

- N `kizuna` nodes behind Traefik. Any node writes any channel (Postgres
  sequences each channel, ADR 031); clients resume by `channel_seq` on any
  node.
- **NATS** (3 nodes, JetStream R3): fan-out between nodes on `rt.ch.{id}`
  (one subscription per node per channel), durable events, cache
  invalidation, and node membership in NATS KV (expiry times,
  create-if-absent, compare-and-set and watches all exist there).
- **OpenSearch** for search (Tantivy's single writer can't be shared).
- **S3** for files.
- **Postgres:** pool per node kept small (total = nodes × pool), a
  connection pooler beyond a few nodes, read replicas for history and search
  reads, then the later stages of §12.5.

### 6.3 Valkey

Decided in 15.5, not now. Most of what it was planned for (membership,
presence, invalidation, sessions) is covered by NATS KV plus each node's
cache. The open question is cluster-wide rate limits, where Valkey's atomic
counters are the simplest answer. The alternatives are routing each user to
one node so limits stay local, or splitting each limit across nodes. Until
then no code uses Valkey and Solo doesn't deploy it.

## 7. Plan

To be numbered into Phase 15 of the ROADMAP, after the current follow-up
slices and **before 15.1**, so the small-box proof measures what we run.
Code only, committed locally; deployment waits for Dokploy access.

| # | Slice | Done when |
|---|---|---|
| P1 | **Profiles and config.** `profile`, optional `[nats]` `[s3]` `[opensearch]` `[valkey]`, new `[files]` `[search]`, the startup rules (§4.1), `backends.rs`, the one-node guard, probes only for configured services. Valkey is finished here | A Solo server with only Postgres, ZITADEL, SpiceDB and OpenBao configured starts and is ready; a second Solo node refuses; an invalid `[s3]` refuses to start; Cluster without NATS refuses |
| P2 | **Files on local disk.** `LocalFileSystem`, the shared file-store suite, `kizuna files copy-to-s3`, the folder in the off-site copy | Upload, download, pictures, previews and export pass on both; a restore drill brings the folder back |
| P3 | **Events in Postgres.** Cursor consumers, pruning behind the slowest, switch-over to JetStream | `kill -9` while indexing: nothing lost; the outbox stays bounded; one consumer suite passes on both transports |
| P4 | **Search in Tantivy.** `MessageIndex` on Tantivy, the shared search suite, `kizuna search reindex` for both | The suite passes on memory, Tantivy and OpenSearch; reindex time and search p95 on the small box recorded for 15.1 |
| P5 | **Deploy files.** Solo and Cluster compose files, Postgres settings, the Unix socket, the new memory budget | Written and checked locally; applied when Dokploy access returns |
| P6 | **Docs.** ADR 032 amendment, docs/02 §1.1–1.3, §12.1, §12.5; docs/01 §1.4 (the design-point box without NATS and Valkey); DEV-SETUP | Docs match the code |

## 8. Proposed amendment to ADR 032

> **Amended 2026-12-08 (owner): profiles.** The server runs in one of two
> profiles. **Solo** (one node, the default) uses built-in implementations:
> the Postgres outbox read in-process by cursor consumers, a Tantivy index on
> disk, files in a local folder or S3, and moka; a Postgres advisory lock
> stops a second Solo node. **Cluster** requires NATS (JetStream, KV, core
> subjects), S3 and OpenSearch. A config section that is present must be
> valid or the server refuses to start; one that is absent selects the
> built-in implementation. NATS, Valkey and OpenSearch are no longer deployed
> for Solo. Whether Cluster uses Valkey at all is decided in 15.5. Replaces
> "NATS and Valkey stay deployed but internal only" for Solo; the
> internal-only rule still applies wherever they run.

## 9. What does not change

Postgres as the source of truth; per-channel sequencing (ADR 031); the
transactional outboxes; our Postgres job queue; ZITADEL, SpiceDB and OpenBao
and their degraded behaviour; the in-process hub and caches; the cluster
design in docs/02 §12 apart from Valkey's open question.

## 10. Risks

| Risk | Mitigation |
|---|---|
| Tantivy search behaves differently from OpenSearch | One shared suite; a difference fails CI |
| Solo is one point of failure | It already is today. Restart in < 5 s (a §1.4 target, not yet measured) and resume by `channel_seq`; 15.2 graceful restart; PITR backups and drills. The 99.9% SLO is for one node; 99.95% needs Cluster |
| Local files lost with the disk, back to the last copy | Our prod keeps files in SeaweedFS; one-box installs set the copy interval |
| Tantivy and Postgres compete for page cache on 2 GB | Measured in 15.1; scaling the node up is stage 1 |
| The Cluster path goes stale while we run Solo | The CI Cluster job and the shared suites |
