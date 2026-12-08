# Recovery runbook

What to do when data is lost or a backup alert fires (slice 2.11; ADR 034).
How the backups work: [`deploy/backup/README.md`](backup/README.md).
Targets: docs/03-DATABASE-DESIGN.md §11.2.

Rules for every procedure:

- Use the Dokploy CLI/API and the scripts in `deploy/dokploy/scripts` only. Never edit a server by hand.
- Never print a secret.
- Write down every step and its time. The drill log (`deploy/drills/restore-drills.md`) and any incident note are compliance evidence.

**Current state: local only.** Backups live on SeaweedFS on the Dokploy server. The off-site copy (R2) is not switched on yet. Until it is, §2.3 ("Dokploy server lost") means the data is lost, because there is no copy to restore from. Switching it on: backup README §5.

## 1. The offline kit

These never go on the Dokploy server. They live in the owner's password manager, one entry each, and a second copy is kept offline: printed or on an encrypted USB stick in a different place.

| Item | Where it comes from | Without it |
|---|---|---|
| OpenBao **static seal key** + key id (`OPENBAO_SEAL_KEY`, `_ID`) | vault.env | No OpenBao snapshot can be opened, so the KEK is gone and every message is unreadable |
| OpenBao **recovery keys** (`openbao-init.json`) and the operator token | `openbao-init.json`, `openbao-operator.json` | No new root token (DEV-SETUP §5) |
| **`PGBACKREST_REPO1_CIPHER_PASS`**, **`PGBACKREST_REPO2_CIPHER_PASS`** | db.env | That repository's backups can't be read |
| **`OFFSITE_CRYPT_PASSWORD`**, **`OFFSITE_CRYPT_SALT`** | backup.env | The R2 copies of snapshots, ledger and files can't be read |
| `ZITADEL_MASTERKEY` | identity.env | ZITADEL can't read its own secrets after a restore |
| Later: R2 account ID and the three R2 tokens | `backup-credentials.sh --r2` | Recreate them in Cloudflare; the data stays readable |
| Dokploy login, Cloudflare login, GitHub login | the owner | Rebuild access first |

Check the kit at every quarterly drill: the drill uses the seal key and the cipher pass from the files, so a mismatch with the kit shows up.

## 2. Scenarios

### 2.1 Bad migration or logical corruption (point in time)

Restore into a **new** volume to a time before the damage. The old volume stays as evidence.

1. Find the time, in UTC, just before the damage (server logs, `kizuna_app` statements). Check the time is inside the 35-day window: Backups dashboard → Last backup / repo_status.
2. Stop writes: `dokploy compose stop` for kizuna-server.
3. In `kizuna-db.compose.yml`, rename the volume `postgres-data` to `postgres-data-r<yyyymmdd>` in three places: postgres, pgbackrest and `volumes:`. Push it with `dokploy compose update`.
4. Add `KIZUNA_RESTORE_REPO=1` and `KIZUNA_RESTORE_TARGET=<yyyy-mm-dd hh:mm:ss+00>` to the db environment (`dokploy compose save-environment`, from db.env plus these two lines; don't write them into db.env). Then run `dokploy compose deploy`.
5. `dokploy compose read-logs`: wait for "restore: files restored", then "database system is ready to accept connections" after promotion.
6. Remove the two variables (save-environment from db.env) and deploy once more. Postgres starts on the restored volume and archives on a new timeline.
7. Before readiness, run the erasure-ledger replay and the SpiceDB rebuild (docs/03 §11.4): `kizuna migrate` (it replays the ledger from Postgres and its copy in the files bucket, and fails if that can't be read; with the bucket lost, fetch the copies with rclone and pass `--ledger-dir <dir>`), then start kizuna-server and run `kizuna authz rebuild`. Readiness waits for it.
8. Run `kizuna doctor`, then a smoke test with two clients. Delete the old volume only after a week, through Dokploy.

The quickest dry run of this procedure is the restore drill (§4).

### 2.2 Postgres volume lost, server intact

Same as §2.1 with `KIZUNA_RESTORE_TARGET=latest`. The RPO is about 60 s, which is what had not been archived yet.

### 2.3 Dokploy server lost

**While off-site is off: unrecoverable.** Postgres, OpenBao, SeaweedFS and all the backups live on that one server. The KEK is lost with OpenBao, so even a database copy from elsewhere would be unreadable. This is why real data waits for off-site.

**Once off-site is on:**

1. Gather the offline kit (§1), a new aarch64 server, and Dokploy installed. Follow DEV-SETUP §4 (rebuild from scratch) with the **same** secrets files: restore `~/.kizuna/secrets/<env>/` from the KV mirror if a device has it, else from the kit.
2. **OpenBao first.** Deploy kizuna-vault with the same seal key. Restore the newest snapshot from R2: `bin/drill-openbao.sh` with `DRILL_SOURCE=offsite` does exactly this. Easiest is the drill compose with `--keep`, after which you point it at the new vault, or follow its steps by hand through the Dokploy API.
3. Deploy kizuna-storage and recreate the buckets (DEV-SETUP §4 step 9). Copy `files/` and `ledger/` back from R2 with rclone through the crypt remote (the same `OFFSITE` remote definition as `offsite.sh`, read-only token).
4. Deploy kizuna-db with the R2 values in its environment and `KIZUNA_RESTORE_REPO=2`, `KIZUNA_RESTORE_TARGET=latest`, on an empty volume. Postgres restores from R2 and archives to repo1 and repo2 again. Then remove the two restore variables.
5. Deploy authz, identity, infra, then server. Run `kizuna authz rebuild` and reindex search. ZITADEL's data comes back with Postgres.
6. Deploy kizuna-backup and run `just restore-drill local` the next day.

Expected time (estimate): half a day. Record it.

### 2.4 OpenBao data lost (server intact)

The KEK lives only in OpenBao, and only the snapshots bring it back.

1. Stop kizuna-server. Unwrapped keys in its cache die with it.
2. Restore the newest local snapshot (`kizuna-<env>-backups/openbao/`) into a fresh kizuna-vault volume with the same seal key, using `snapshot-force`, as `bin/drill-openbao.sh` does.
3. If a KEK rotation happened after that snapshot, data encrypted after it is unreadable. That is why kizuna-backup takes a snapshot at every start: redeploy it before every `kizuna keys rotate-kek`.

### 2.5 SeaweedFS lost

- Postgres is unaffected. The next archive-push into a recreated, empty bucket fails until the sidecar's `stanza-create` runs: redeploy kizuna-db. Then take a full backup at the next BACKUP_AT.
- Attachments and the ledger: from R2 once off-site is on. Until then they are lost.

### 2.6 A backup secret leaked

Rotate the S3 identity: generate new values, then save-environment and deploy storage, db and backup. A cipher pass or crypt password **can't** be rotated in place. Instead:

1. Start a new repository (pgBackRest repo path `/pgbackrest-2`, a new cipher pass) or a new crypt prefix.
2. Let 35 days pass.
3. Then delete the old one.

## 3. Alerts

| Alert | First look | Usual causes |
|---|---|---|
| **kizuna-wal-archive-lag** (priority 1) | Postgres log of kizuna-db (pgBackRest names the repo); dashboard WAL panels | SeaweedFS down; R2 down or token revoked (once on); disk full. Past 2 GiB of queued WAL, pgBackRest drops WAL, which leaves a PITR gap: take a full backup once fixed |
| **kizuna-backup-stale** (`repo` label) | `1`/`2`: logs of kizuna-db's pgbackrest service. `openbao-snapshot`: logs of kizuna-backup | Credentials; bucket missing; AppRole secret-id revoked (`backup-credentials.sh --snapshot`, then redeploy) |
| **kizuna-backup-verify-stale** | pgbackrest service logs (Saturday 04:30) | verify found a damaged file: take a full backup, then investigate the storage |
| **kizuna-backup-jobs-silent** | Dokploy: are kizuna-db/pgbackrest and kizuna-backup running? | OOM (192 MB caps), crash loop, OpenObserve credentials changed |
| **kizuna-offsite-copy-stale** (only once on) | kizuna-backup logs (`rclone:` lines) | R2 token, crypt values, `--max-delete` tripped by a mass deletion (check before forcing) |
| **kizuna-offsite-budget** (only once on) | Backups dashboard, §6 | WAL rate up; attachments growing. Use the levers in §6 |

## 4. Restore drill (quarterly)

Run it quarterly, once before testers get real accounts, and after any change to `deploy/backup`.

```bash
KIZUNA_ENV=dev just restore-drill                 # source local: SeaweedFS repo1 + local snapshots
KIZUNA_ENV=dev just restore-drill offsite         # once off-site is on: R2 alone ("server lost")
```

What it does (`deploy/dokploy/scripts/restore-drill.sh`, `deploy/dokploy/kizuna-drill.compose.yml`):

1. It creates a throwaway compose, `kizuna-<env>-drill`, through the Dokploy API, with only drill-* services. Only the two fetchers join the live network to reach SeaweedFS, using the read-only identity.
2. It restores OpenBao from the newest snapshot, using the same static seal key, so the live KEK, policies and AppRoles come back. From the same source it fetches the erasure ledger's copies (`erasure-ledger/` in the files bucket, and the ledger bucket; off-site `files/erasure-ledger/` and `ledger/`) into a drill volume.
3. It restores Postgres from one repository alone to the target time (default: 15 min ago), replays WAL and promotes.
4. It runs `kizuna migrate --ledger-dir /ledger` on the restored Postgres (drill-migrate), as step 7 of §2 does: the schemas, then the erasure-ledger replay from Postgres and the fetched copies (every key an entry lists is destroyed again; entries only in the copies are written back; nothing is copied out). A failed replay fails the drill.
5. It starts a kizuna node on them, with every other dependency absent. It rebuilds the throwaway SpiceDB from Postgres and reconciles; the drift must be 0.
6. It opens a sample of encrypted messages: Transit unwraps the DEK, then AES-GCM with the row-bound AAD. No data key the ledger lists may still have its wrapped key.
7. It prints `DRILL RESULT {...}` and appends a row (PASS/FAIL, wall time, counts) to `deploy/drills/restore-drills.md`. Then it deletes the compose and its volumes (`--keep` to inspect).

Commit the row. If it fails, the compose's logs show which step. Fix it before the next release, and re-run. The row's `ledger_entries` is how many erasures the replay covered.

## 5. Changing the backup setup

- A change under `deploy/backup/` needs a bump of `deploy/backup/VERSION` and the image tags in kizuna-{db,backup,drill}.compose.yml, then a drill.
- After a Postgres major upgrade, create a new stanza and take a full backup at once.

## 6. R2 free-tier budget (for when off-site is switched on)

**R2's free tier**, per account per month:

| Item | Free |
|---|---|
| Storage | 10 GB-month, Standard class only |
| Class A (writes, lists) | 1,000,000 |
| Class B (reads) | 10,000,000 |
| Egress | Free |

Kizuna aims under 50 % of each limit and alerts at 70 %: about 7 GB and 700k Class A calls. With dev and prod both on, each environment gets half (`OFFSITE_BUDGET_BYTES=3.5e9`, `OFFSITE_CLASS_A_BUDGET=350000`, set by generate-secrets). All figures below are estimates, to replace with the dashboard's measurements after a month.

**Class A per environment per month.**

| Source | Calls |
|---|---|
| WAL: with `archive_timeout = 60`, at most 1,440 segments a day when something writes every minute, so at most 43,200 a month; about 2–3 calls each (PUT, plus the duplicate check list) | 86k–130k |
| Backups (bundled: a few hundred objects a full, fewer a diff), expire and the manifests | ~7k |
| Hourly `info` (3 lists) | ~2k |
| rclone (new snapshots, ledger entries, attachments, plus listings) | a few thousand |
| **Total** | **≈ 95k–140k: 10–14 % of the account limit per env; 19–28 % for dev + prod** |

**Class B per environment per month.**

| Source | Calls |
|---|---|
| `archive.info` reads per push | ≈ 2 × segments |
| Weekly `verify` of repo2 (reads every object) | |
| **Total** | **≈ 350k: 3.5 % per env, 7 % for both** |

**Storage per environment.**

| Item | Size |
|---|---|
| Fulls: about 6 kept × the compressed database (tens of MB today) | ~0.4 GB |
| Diffs | ~0.35 GB |
| WAL: 42 days × 20–60 MB a day compressed (`wal_compression = zstd`; the padding of forced segment switches compresses to almost nothing) | 0.8–2.5 GB |
| Snapshots, ledger, attachments | small today |
| **Total** | **≈ 2–4 GB: 20–40 % of the account's 10 GB per env** |

With **both** environments at the upper end, storage alone would pass the 7 GB alert line.

**Levers, in order:**

1. **Leave dev local-only.** Dev data is disposable. This halves everything and gives prod the whole budget: set `OFFSITE_BUDGET_BYTES=7e9`, `OFFSITE_CLASS_A_BUDGET=700000` for prod.
2. `checkpoint_timeout` up (fewer full-page images in WAL).
3. A shorter repo2 retention (e.g. 14 days; repo1 keeps 35). This is an owner decision, because it shortens off-site PITR and the erasure bound for off-site only.
4. `archive_timeout` 60 → 300 for dev. That costs RPO, so it is an owner decision.
5. Fulls every 14 days.

**Measured, not guessed.** kizuna-backup lists both R2 buckets once a day (the exact bytes) and estimates the month's calls from what reached repo1 in 24 h, because what reached repo1 also reached repo2. The **offsite-budget** alert fires above 1.0 of the environment's share. Cloudflare's own billing alert is the backstop.
