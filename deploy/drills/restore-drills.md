# Restore drills

One row per drill, appended by `deploy/dokploy/scripts/restore-drill.sh` (slice 2.11; procedure: `deploy/RUNBOOK-recovery.md` §4). Commit each new row: it is the evidence that the backups restore (quarterly, and once before testers get real accounts, docs/03 §11.2). Source `local` = SeaweedFS on the Dokploy server (repo1); `offsite` = Cloudflare R2 alone (repo2), possible once off-site is switched on.

| When | Env | Source | Target | Result | Wall time | Details |
|---|---|---|---|---|---|---|
| 2026-12-05 19:42 UTC | dev | local | 2026-12-05 19:26:31+00 | PASS | 1 min 4 s | newest_message 2026-12-05T18:58:14Z, messages 2, live_keys 1, decrypted 2/2, spicedb_relationships 68, elapsed_s 47 |
