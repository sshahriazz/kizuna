# Restore drills

One row per drill, appended by `deploy/dokploy/scripts/restore-drill.sh` (slice 2.11; procedure: `deploy/RUNBOOK-recovery.md` §4). Commit each new row: it is the evidence that the backups restore (quarterly, and once before testers get real accounts, docs/03 §11.2). Source `local` = SeaweedFS on the Dokploy server (repo1); `offsite` = Cloudflare R2 alone (repo2), possible once off-site is switched on.

| When | Env | Source | Target | Result | Wall time | Details |
|---|---|---|---|---|---|---|
