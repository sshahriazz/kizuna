# Backups (slice 2.11)

How Kizuna's backups run, how to apply them, and how to switch the off-site
copy on later. Rules and targets: docs/03-DATABASE-DESIGN.md §11 (ADR 034).
Recovery and the restore drill: [`deploy/RUNBOOK-recovery.md`](../RUNBOOK-recovery.md).

**Status: local backups now, off-site later.** Everything below runs today
against SeaweedFS on the Dokploy server. The off-site half (Cloudflare R2) is a
slot that stays **off** until the owner adds R2 credentials: no code change,
no rebuild, nothing fails or alerts while it is off. Until it is on, **losing
the Dokploy server loses the backups too** (runbook §2.3), so real data still
waits for it (ROADMAP: real data needs 2.11 complete).

## 1. What is backed up where

| Data | How | When | Kept | Where now | Off-site (when on) |
|---|---|---|---|---|---|
| Postgres (kizuna, ZITADEL; wrapped DEKs) | pgBackRest: WAL archive (`archive_timeout = 60`), full + diff, zstd, `aes-256-cbc` repo cipher | WAL continuous; diff daily 02:30 UTC, full Sundays | 35 days PITR (time retention, no monthly fulls) | repo1: SeaweedFS `kizuna-<env>-backups/pgbackrest` | repo2: R2 `kizuna-<env>-pgbackrest` (own cipher pass) |
| OpenBao (the Transit KEK) | raft snapshot, AppRole `kizuna-<env>-snapshot` (read on `sys/storage/raft/snapshot` only) | daily 03:30 UTC, and at every start of kizuna-backup | 35 days | SeaweedFS `kizuna-<env>-backups/openbao/` | R2 `kizuna-<env>-offsite/openbao/` (rclone crypt) |
| Erasure ledger | rclone `copy --immutable` | daily | forever | (the ledger bucket itself) | R2 `…-offsite/ledger/` |
| Attachments | rclone `sync`, deletions held 5 days in `_deleted/<date>/` | daily | 35 + ≤ 7 days | (the files bucket itself) | R2 `…-offsite/files/` |
| SpiceDB, JetStream, Valkey, OpenSearch | not backed up: rebuilt from Postgres | | | | |

## 2. Design

- **Images** (built by `.github/workflows/backup-images.yml` on arm64, pinned bases):
  - `kizuna-postgres:18.7-r<VERSION>`: the official `postgres:18.7-alpine3.24` (digest-pinned) plus pgBackRest 2.60.1, built from its SHA-256-pinned release tarball, plus `bin/`. Postgres runs `archive_command` itself, so pgBackRest must be in its container.
  - `kizuna-offsite:1.76.0-r<VERSION>`: the official `rclone/rclone:1.76.0` (digest-pinned) plus jq, curl and `bin/`. Runs as nobody, read-only root.
  - A change under `deploy/backup/` needs a bump of `VERSION` and of the tags in `kizuna-{db,backup,drill}.compose.yml`; the workflow refuses to overwrite a published tag.
- **kizuna-db**:
  - `postgres` starts through `bin/postgres-entrypoint.sh`. It writes repo2's options to `/etc/pgbackrest/conf.d/repo2.conf` only if R2 is configured, then runs the official entrypoint.
  - `archive-push` is asynchronous: one unreachable repository doesn't hold back another. The queue is capped at 2 GiB, then WAL is dropped and the lag alert pages first.
  - `pgbackrest` is a sidecar: the same image, uid 70, data volume **read-only**, the socket shared (`bin/pgbackrest-sidecar.sh`). At start it runs `stanza-create`, then `check`, then a full backup into any repository without one. After that:

    | When | What |
    |---|---|
    | Daily | Backup per repository. `expire` runs after each backup on this side. |
    | Saturdays | `verify` |
    | Every minute | Metrics |
- **kizuna-backup** (`bin/offsite.sh`): the daily OpenBao snapshot. When off-site is on, it also does the rclone copies and measures the R2 footprint and budget.
- **Encryption**:
  - Each pgBackRest repository has its own cipher pass: `PGBACKREST_REPO{1,2}_CIPHER_PASS`, 64 characters.
  - The R2 copies go through rclone `crypt` (`OFFSITE_CRYPT_PASSWORD`/`_SALT`). File contents and names are encrypted. Directory names stay readable, so bucket lock rules can name `ledger/`.
  - All of these are made now by `generate-secrets.sh`, **can never change**, and belong in the offline kit (runbook §1).
- **Who may delete.** SeaweedFS has no write-without-delete action, and R2 object tokens can delete too.
  - The Postgres container has the backups identity. With one Dokploy server, separation is per container, not per machine.
  - The read-only `kizuna-<env>-reader` identity is used for every read: the copies and the drill.
  - Once R2 is on, consider an R2 bucket lock rule on `kizuna-<env>-offsite/ledger/` (the ledger is never deleted).
- **Metrics** (`metrics.txt`) go to OpenObserve with the root credentials kizuna already uses. Alerts are in `deploy/openobserve/alerts/`:

  | Alert | Fires when |
  |---|---|
  | `backup-stale` | Any `repo` over 26 h, including `openbao-snapshot` |
  | `wal-archive-lag` | Over 5 min, priority 1 |
  | `backup-verify-stale` | Over 8 days |
  | `backup-jobs-silent` | No metrics from either job |
  | `offsite-copy-stale`, `offsite-budget` | Only possible once off-site is on |

  `kizuna_backup_offsite_enabled` shows 0 = "not configured" on the dashboard. No alert watches it.
- **`kizuna doctor`** has a "backups" section (`doctor::backups::report`): the age per repository and of the snapshot, the WAL lag, and "off-site: not configured". It is informational only.

## 3. Secrets map (names only)

| Value | File in `~/.kizuna/secrets/<env>/` | Dokploy compose | Also |
|---|---|---|---|
| `S3_READER_ACCESS_KEY/SECRET_KEY` | storage.env (copied to backup.env) | kizuna-storage, kizuna-backup | |
| `S3_BACKUP_*` | storage.env (copied to db.env, backup.env) | kizuna-storage, kizuna-db, kizuna-backup | |
| `PGBACKREST_REPO1_CIPHER_PASS`, `PGBACKREST_REPO2_CIPHER_PASS` | db.env | kizuna-db | **offline kit**; KV `kizuna/<env>/backup` |
| `OPENOBSERVE_USER/PASSWORD` | db.env, backup.env (from infra.env) | kizuna-db, kizuna-backup | |
| `OPENBAO_SNAPSHOT_ROLE_ID/SECRET_ID` | backup.env (`backup-credentials.sh`) | kizuna-backup | |
| `OFFSITE_CRYPT_PASSWORD/SALT` | backup.env | kizuna-backup | **offline kit**; KV |
| later: `R2_ACCOUNT_ID`, `R2_PGBACKREST_*` | db.env (`backup-credentials.sh --r2`) | kizuna-db | KV |
| later: `R2_ACCOUNT_ID`, `R2_OFFSITE_*`, `R2_READONLY_*` | backup.env | kizuna-backup | KV |

## 4. Apply (Milestone A deploy; Dokploy CLI/API only, never SSH)

`S=deploy/dokploy/scripts`, `KIZUNA_ENV=dev` (repeat per environment). Compose IDs: `dokploy project all`.

**0. Images.** Merge to main, and `Backup images` builds and pushes both images. Then make the two packages `kizuna-postgres` and `kizuna-offsite` **public** in GitHub → Packages, as `kizuna-server` is. Otherwise Dokploy needs a registry login.

**1. Secrets.** This step adds `S3_READER_*` to storage.env, the cipher passes to db.env, backup.env, and the shared values:

```bash
$S/generate-secrets.sh
```

Copy the two cipher passes and the two crypt values into the password manager now (runbook §1).

**2. Snapshot AppRole.** Get a temporary root token (DEV-SETUP §5), then:

```bash
BAO_TOKEN=<temporary-root> $S/openbao-configure.sh   # revoke the token afterwards
$S/backup-credentials.sh                             # snapshot secret-id → backup.env; KV mirror
```

**3. Storage.** This deploys the new reader identity. `verify.sh` should report "reader can list the ledger" / "reader cannot write files".

A change only to a compose's `configs:` content (here SeaweedFS's identities) doesn't make Docker Compose recreate the container, so the deploy alone leaves the old identities running (seen applying dev, 2026-12-05). Recreate it: `dokploy docker get-containers-by-app-name-match --appName <appName> --appType docker-compose`, then `dokploy docker remove-container --containerId <id>` and `dokploy compose deploy` again (the data is on its named volume).

```bash
dokploy compose save-environment --composeId <id-storage> --env "$(cat ~/.kizuna/secrets/$KIZUNA_ENV/storage.env)" --createEnvFile
dokploy compose update --composeId <id-storage> --composeFile "$(cat deploy/dokploy/kizuna-storage.compose.yml)"
dokploy compose deploy --composeId <id-storage>
$S/verify.sh
```

**4. Database.** Postgres restarts once, because `archive_mode` needs it; the server reconnects.

```bash
dokploy compose save-environment --composeId <id-db> --env "$(cat ~/.kizuna/secrets/$KIZUNA_ENV/db.env)" --createEnvFile
dokploy compose update --composeId <id-db> --composeFile "$(cat deploy/dokploy/kizuna-db.compose.yml)"
dokploy compose deploy --composeId <id-db>
dokploy compose read-logs   # pgbackrest service: "stanza-create", "check", "backup: repo1 full finished"
```

**5. Backup job.**

```bash
id=$(dokploy compose create --name kizuna-backup --appName kizuna-$KIZUNA_ENV-backup \
  --environmentId <environmentId> --composeType docker-compose --sourceType raw \
  --composeFile "$(cat deploy/dokploy/kizuna-backup.compose.yml)" --json | python3 -c 'import json,sys;print(json.load(sys.stdin)["composeId"])')
dokploy compose save-environment --composeId $id --env "$(cat ~/.kizuna/secrets/$KIZUNA_ENV/backup.env)" --createEnvFile
dokploy compose deploy --composeId $id     # log: "openbao snapshot: …"; "off-site copies not configured"
```

**6. Observability.** `backups.json` and the backup alerts ship in the server (`apps/kizuna/src/observability.rs`); once it is redeployed, run:

```bash
kizuna doctor --apply-observability
```

**7. First drill.** The next day, run `KIZUNA_ENV=dev just restore-drill`, which uses source `local` (runbook §4). Commit the new row in `deploy/drills/restore-drills.md`.

## 5. Off-site: switching it on (later; credentials only)

**Owner, in Cloudflare** (per environment; dev may stay local-only, see runbook §6):

1. Create two R2 buckets:
   - `kizuna-<env>-pgbackrest` and `kizuna-<env>-offsite`
   - Location hint near the server, **Standard** storage class
   - **No** lifecycle rules: Infrequent Access isn't in the free tier, and pgBackRest expires its own files.
2. Create three R2 API tokens under R2 → Manage API tokens, each scoped to the buckets named here only:
   - `kizuna-<env>-pgbackrest`: Object Read & Write on `kizuna-<env>-pgbackrest`
   - `kizuna-<env>-offsite`: Object Read & Write on `kizuna-<env>-offsite`
   - `kizuna-<env>-readonly`: Object Read only on both buckets
3. Optional: a bucket lock rule on `kizuna-<env>-offsite` for prefix `ledger/`.
4. Set a billing alert in Cloudflare, as well as Kizuna's own budget alert.

**Operator:**

```bash
$S/backup-credentials.sh --r2    # account ID + 3 tokens (hidden input) → db.env, backup.env; KV mirror
# push both environments and redeploy kizuna-db and kizuna-backup (step 4 and the save-environment/deploy of step 5)
```

The tokens also go in the offline kit. After the redeploy:

- The sidecar logs "repos 1 2", creates the repo2 stanza and takes a full backup there.
- kizuna-backup logs "copies into R2 bucket …".
- The dashboard's "Off-site enabled" panel shows 1.
- Run `kizuna doctor --apply-observability` again once the first copy has reported: OpenObserve only takes an alert on a stream that has data, so `offsite-copy-stale` and `offsite-budget` wait until then (the apply says so).

There may be a few archive errors in the minute between Postgres starting and the stanza existing. Then run the off-site drill once: `just restore-drill offsite`. That is the "Dokploy server lost" rehearsal.

To switch off-site off again, empty the R2 values in both environments and redeploy. The R2 data stays until you delete the buckets.

## 6. Files

| Path | What |
|---|---|
| `postgres/Dockerfile`, `offsite/Dockerfile`, `VERSION` | The two images |
| `bin/lib.sh` | Shared helpers: schedule state, metrics push, the repo2 switch, rclone remotes |
| `bin/postgres-entrypoint.sh` | Sets up repo2 if configured, then the official entrypoint |
| `bin/pgbackrest-sidecar.sh` | Backups, expire, verify, metrics (kizuna-db `pgbackrest`) |
| `bin/offsite.sh` | OpenBao snapshot, off-site copies, budget (kizuna-backup) |
| `bin/drill-*.sh`, `bin/drill-decrypt.py` | The restore drill's steps (`deploy/dokploy/kizuna-drill.compose.yml`): OpenBao and the erasure ledger's copies (`drill-openbao.sh`), Postgres, the checks after `kizuna migrate --ledger-dir` replayed the ledger (`drill-check.sh`) |
| `metrics.txt` | Metric streams the jobs push |
| `../dokploy/scripts/backup-credentials.sh` | Snapshot secret-id; R2 tokens (`--r2`) |
| `../dokploy/scripts/restore-drill.sh` | The drill, through the Dokploy API |
