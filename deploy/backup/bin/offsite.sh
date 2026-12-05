#!/bin/sh
# The backup copy job (compose kizuna-backup, slice 2.11; docs/03 §11.1).
#
# Once a day at OFFSITE_AT (UTC), and at start unless the last run is under
# an hour old (so redeploying kizuna-backup before `kizuna keys rotate-kek`
# takes a fresh OpenBao snapshot):
#
#   1. ALWAYS: OpenBao raft snapshot (AppRole kizuna-<env>-snapshot, read on
#      sys/storage/raft/snapshot only) → SeaweedFS kizuna-<env>-backups/openbao/;
#      snapshots older than 35 days are deleted there. Its age is
#      kizuna_backup_age_seconds{repo="openbao-snapshot"} (the backup-stale alert).
#
# Steps 2 and 3 are the OFF-SITE slot: they run only when R2_ACCOUNT_ID,
# R2_OFFSITE_* and OFFSITE_CRYPT_PASSWORD/SALT are set (deploy/backup/README.md
# "Off-site"; no code change to switch on). Off, the job reports
# kizuna_backup_offsite_enabled{part="copies"} = 0 and nothing else about R2,
# so no off-site alert can fire.
#
#   2. rclone, through an rclone `crypt` remote (contents and file names
#      encrypted; directory names kept so bucket-lock rules can name prefixes),
#      into the R2 bucket kizuna-<env>-offsite:
#        openbao/  sync of the snapshots
#        ledger/   copy of kizuna-<env>-ledger, --immutable, never deleted
#        files/    sync of kizuna-<env>-files (attachments; quarantine is not copied)
#      A sync moves what it deletes or replaces to _deleted/<date>/ (backup-dir);
#      those folders are purged after OFFSITE_DELETED_KEEP_DAYS (5), so a
#      deletion at the source is gone off-site within 7 days and a mistaken one
#      stays recoverable for 5 to 6. --max-delete stops a mass deletion.
#   3. Footprint and budget (RUNBOOK-recovery.md §6; needs the read-only R2
#      token R2_READONLY_*): one listing of each R2 bucket (exact bytes; ~1
#      Class A call per 1,000 objects) and one listing of the local repo1
#      (free) to estimate the month's Class A / B calls.
#
# Every 5 minutes it pushes the snapshot age, the copy ages and the last
# budget figures to OpenObserve (deploy/backup/metrics.txt). Never prints secrets.
set -u
. /usr/local/lib/kizuna-backup/lib.sh

: "${KIZUNA_ENV:?}"
ENV=$KIZUNA_ENV
if [ -n "${R2_ACCOUNT_ID:-}" ] && [ -n "${R2_OFFSITE_ACCESS_KEY_ID:-}" ] && [ -n "${R2_OFFSITE_SECRET_ACCESS_KEY:-}" ] &&
   [ -n "${OFFSITE_CRYPT_PASSWORD:-}" ] && [ -n "${OFFSITE_CRYPT_SALT:-}" ]; then
  OFFSITE=1
else
  OFFSITE=0
fi
STATE=${OFFSITE_STATE_DIR:-/var/lib/kizuna-offsite}
OFFSITE_AT=${OFFSITE_AT:-03:30}
KEEP_DAYS=${OFFSITE_DELETED_KEEP_DAYS:-5}
MAX_DELETE=${OFFSITE_MAX_DELETE:-500}
BUDGET_BYTES=${OFFSITE_BUDGET_BYTES:-7000000000}
BUDGET_A=${OFFSITE_CLASS_A_BUDGET:-700000}
BUDGET_B=${OFFSITE_CLASS_B_BUDGET:-5000000}
OPENBAO_ADDR=${OPENBAO_ADDR:-http://openbao:8200}
SEAWEEDFS_URL=${SEAWEEDFS_URL:-http://seaweedfs:8333}
CHUNK=16777216   # repo2-storage-upload-chunk-size (kizuna-db.compose.yml)
export HOME=/tmp RCLONE_CONFIG=/dev/null

# ── rclone remotes, from the environment only (lib.sh) ──
# SWBACKUP writes the snapshots (identity kizuna-<env>-backups); SWREAD is the
# read-only identity kizuna-<env>-reader (files, ledger, backups).
[ -n "${S3_BACKUP_ACCESS_KEY:-}" ] && s3_remote SWBACKUP SeaweedFS "$SEAWEEDFS_URL" us-east-1 S3_BACKUP_ACCESS_KEY S3_BACKUP_SECRET_KEY
[ -n "${S3_READER_ACCESS_KEY:-}" ] && s3_remote SWREAD SeaweedFS "$SEAWEEDFS_URL" us-east-1 S3_READER_ACCESS_KEY S3_READER_SECRET_KEY
BUDGET=0
if [ "$OFFSITE" = 1 ]; then
  R2_ENDPOINT="https://$R2_ACCOUNT_ID.r2.cloudflarestorage.com"
  s3_remote R2 Cloudflare "$R2_ENDPOINT" auto R2_OFFSITE_ACCESS_KEY_ID R2_OFFSITE_SECRET_ACCESS_KEY
  crypt_remote OFFSITE R2 "kizuna-$ENV-offsite"
  if [ -n "${R2_READONLY_ACCESS_KEY_ID:-}" ] && [ -n "${R2_READONLY_SECRET_ACCESS_KEY:-}" ]; then
    s3_remote R2RO Cloudflare "$R2_ENDPOINT" auto R2_READONLY_ACCESS_KEY_ID R2_READONLY_SECRET_ACCESS_KEY
    BUDGET=1
  fi
fi

RCLONE_COMMON="--fast-list --update --use-server-modtime --transfers 2 --checkers 4 --retries 3
  --use-json-log --log-level NOTICE --stats 24h --stats-log-level NOTICE"
CALLS_A=0   # Class A calls this run made through rclone (PUT, CopyObject; listings added below)

# rclone_run NAME rclone-args...: runs, logs a one-line summary, counts calls.
rclone_run() {
  name=$1; shift
  logf=$(mktemp)
  # shellcheck disable=SC2086
  rclone "$@" $RCLONE_COMMON 2>"$logf"; rc=$?
  stats=$(jq -c 'select(.stats) | .stats' "$logf" 2>/dev/null | tail -n 1)
  [ -n "$stats" ] || stats='{}'
  t=$(printf '%s' "$stats" | jq -r '(.transfers // 0)')
  m=$(printf '%s' "$stats" | jq -r '((.serverSideMoves // 0) + (.serverSideCopies // 0))')
  d=$(printf '%s' "$stats" | jq -r '(.deletes // 0)')
  CALLS_A=$(( CALLS_A + t + m ))
  jq -r 'select(.level == "error") | .msg' "$logf" 2>/dev/null | head -n 5 | while read -r l; do log "  rclone: $l"; done
  rm -f "$logf"
  if [ "$rc" -eq 0 ]; then
    log "$name: ok ($t copied, $m moved to _deleted, $d deleted)"; state_set "copy.$name" "$(now)"
  else
    log "error: $name failed (rclone exit $rc); the copy-age alert fires after 26 h"
  fi
  return "$rc"
}

snapshot() {
  [ -n "${OPENBAO_SNAPSHOT_ROLE_ID:-}" ] || { log "warning: no OpenBao snapshot AppRole; snapshot skipped"; return 1; }
  hdr=$(mktemp) snap=$(mktemp)
  tok=$(printf '{"role_id":"%s","secret_id":"%s"}' "$OPENBAO_SNAPSHOT_ROLE_ID" "$OPENBAO_SNAPSHOT_SECRET_ID" |
        curl -fsS -m 20 -X POST -H 'content-type: application/json' --data-binary @- \
             "$OPENBAO_ADDR/v1/auth/approle/login" | jq -r '.auth.client_token // empty') || tok=""
  [ -n "$tok" ] || { log "error: OpenBao AppRole login failed; snapshot skipped"; rm -f "$hdr" "$snap"; return 1; }
  printf 'X-Vault-Token: %s\n' "$tok" > "$hdr"; unset tok
  ok=0
  if curl -fsS -m 300 -H @"$hdr" -o "$snap" "$OPENBAO_ADDR/v1/sys/storage/raft/snapshot" && [ -s "$snap" ]; then
    name="openbao-$(date -u +%Y%m%dT%H%MZ).snap"
    rclone copyto "$snap" "SWBACKUP:kizuna-$ENV-backups/openbao/$name" && ok=1 &&
      state_set snapshot.last "$(now)" && state_set snapshot.bytes "$(wc -c < "$snap")" &&
      log "openbao snapshot: $name ($(wc -c < "$snap") bytes)"
    rclone delete --min-age 35d "SWBACKUP:kizuna-$ENV-backups/openbao" 2>/dev/null || true
  fi
  curl -fsS -m 10 -X POST -H @"$hdr" "$OPENBAO_ADDR/v1/auth/token/revoke-self" >/dev/null 2>&1 || true
  rm -f "$hdr" "$snap"
  [ "$ok" -eq 1 ] || { log "error: OpenBao snapshot failed"; return 1; }
}

purge_deleted() {
  cutoff=$(date -u -d "@$(( $(now) - KEEP_DAYS * 86400 ))" +%Y%m%d)
  rclone lsf --dirs-only "OFFSITE:_deleted" 2>/dev/null | while read -r d; do
    d=${d%/}
    if [ "1$(printf '%s' "$d" | tr -d -)" -lt "1$cutoff" ]; then
      rclone purge "OFFSITE:_deleted/$d" && log "purged _deleted/$d"
    fi
  done
}

budget() {
  set -- $(rclone size --json --fast-list "R2RO:kizuna-$ENV-pgbackrest" 2>/dev/null | jq -r '"\(.bytes) \(.count)"' || echo "0 0")
  pg_bytes=${1:-0} pg_count=${2:-0}
  set -- $(rclone size --json --fast-list "R2RO:kizuna-$ENV-offsite" 2>/dev/null | jq -r '"\(.bytes) \(.count)"' || echo "0 0")
  off_bytes=${1:-0} off_count=${2:-0}
  # What reached repo1 in the last 24 h reached repo2 too (archive-push and the
  # backups write both): count it locally instead of listing R2.
  set -- $(rclone lsjson -R --fast-list --files-only --no-mimetype --use-server-modtime \
             "SWREAD:kizuna-$ENV-backups/pgbackrest" 2>/dev/null | jq -r --argjson now "$(now)" --argjson chunk "$CHUNK" '
      def ts: .ModTime | sub("\\.[0-9]+"; "") | sub("\\+00:00$"; "Z") | fromdateiso8601;
      def ops: if .Size <= $chunk then 1 else ((.Size + $chunk - 1) / $chunk | floor) + 2 end;
      (map(select(ts > $now - 86400))) as $new |
      "\($new | map(select(.Path | startswith("archive/"))) | length) \($new | map(select(.Path | startswith("archive/") | not) | ops) | add // 0)"' \
           || echo "0 0")
  wal=${1:-0} other=${2:-0}
  k() { echo $(( ($1 + 999) / 1000 + 1 )); }   # listing calls for N objects
  # Class A a day. pgBackRest: per WAL segment a LIST (duplicate check) + a PUT,
  # counted as 3 for margin; backup files by size; hourly `info` ~3 LISTs;
  # backup.info/archive.info/manifest writes and expire ~20.
  a_pg=$(( 3 * wal + other + 72 + 20 ))
  # rclone: what it copied or moved today, its four listings of the off-site
  # bucket (three trees + _deleted), and the two footprint listings.
  a_rc=$(( CALLS_A + 4 * $(k "$off_count") + $(k "$pg_count") + $(k "$off_count") ))
  # Class B a day: archive.info reads per pushed segment, hourly info, the
  # weekly verify of repo2 (reads every object once a week).
  b_day=$(( 2 * wal + 48 + pg_count / 7 ))
  state_set budget.pg_bytes "$pg_bytes"; state_set budget.pg_count "$pg_count"
  state_set budget.off_bytes "$off_bytes"; state_set budget.off_count "$off_count"
  state_set budget.a_pg $(( 30 * a_pg )); state_set budget.a_rclone $(( 30 * a_rc ))
  state_set budget.b $(( 30 * b_day ))
  log "budget: R2 $(( (pg_bytes + off_bytes) / 1000000 )) MB of $(( BUDGET_BYTES / 1000000 )) MB; Class A ~$(( 30 * (a_pg + a_rc) ))/month of $BUDGET_A; Class B ~$(( 30 * b_day ))/month of $BUDGET_B"
}

daily() {
  log "daily run: started"
  CALLS_A=0
  snapshot || true
  if [ "$OFFSITE" = 1 ]; then offsite_copies; fi
  state_set last_run "$(now)"
  log "daily run: finished"
}

offsite_copies() {
  rclone_run openbao sync "SWREAD:kizuna-$ENV-backups/openbao" OFFSITE:openbao \
    --backup-dir "OFFSITE:_deleted/$(date -u +%Y-%m-%d)/openbao" --max-delete "$MAX_DELETE" || true
  rclone_run ledger copy "SWREAD:kizuna-$ENV-ledger" OFFSITE:ledger --immutable || true
  if rclone lsf --max-depth 1 "SWREAD:kizuna-$ENV-files" >/dev/null 2>&1; then
    rclone_run files sync "SWREAD:kizuna-$ENV-files" OFFSITE:files \
      --backup-dir "OFFSITE:_deleted/$(date -u +%Y-%m-%d)/files" --max-delete "$MAX_DELETE" || true
  fi
  purge_deleted
  if [ "$BUDGET" = 1 ]; then budget; else log "warning: no read-only R2 token (R2_READONLY_*): footprint and budget not measured"; fi
}

push_state() {
  t=$(now)
  # The local snapshot: an age no threshold tolerates until the first one.
  s=$(state_get snapshot.last 0)
  [ "$s" -gt 0 ] && s=$(( t - s )) || s=999999999
  metric kizuna_backup_age_seconds "$s" repo=openbao-snapshot kind=any
  metric kizuna_backup_repo_backup_bytes "$(state_get snapshot.bytes 0)" repo=openbao-snapshot
  metric kizuna_backup_offsite_enabled "$OFFSITE" part=copies
  [ "$OFFSITE" = 1 ] || return 0
  for set in openbao ledger files; do
    c=$(state_get "copy.$set" none)
    [ "$c" = none ] || metric kizuna_backup_offsite_copy_age_seconds $(( t - c )) set="$set"
  done
  [ "$(state_get budget.pg_bytes none)" = none ] && return
  pg=$(state_get budget.pg_bytes) off=$(state_get budget.off_bytes)
  a=$(( $(state_get budget.a_pg) + $(state_get budget.a_rclone) ))
  metric kizuna_backup_offsite_bytes "$pg" bucket=pgbackrest
  metric kizuna_backup_offsite_bytes "$off" bucket=offsite
  metric kizuna_backup_offsite_objects "$(state_get budget.pg_count)" bucket=pgbackrest
  metric kizuna_backup_offsite_objects "$(state_get budget.off_count)" bucket=offsite
  metric kizuna_backup_offsite_class_a_month "$(state_get budget.a_pg)" source=pgbackrest
  metric kizuna_backup_offsite_class_a_month "$(state_get budget.a_rclone)" source=rclone
  metric kizuna_backup_offsite_class_b_month "$(state_get budget.b)"
  metric kizuna_backup_offsite_budget_bytes "$BUDGET_BYTES"
  # Fractions of this environment's share of the free tier; the alert fires above 1.
  metric kizuna_backup_offsite_budget_used "$(awk "BEGIN{printf \"%.4f\", ($pg + $off) / $BUDGET_BYTES}")" kind=storage
  metric kizuna_backup_offsite_budget_used "$(awk "BEGIN{printf \"%.4f\", $a / $BUDGET_A}")" kind=class_a
  metric kizuna_backup_offsite_budget_used "$(awk "BEGIN{printf \"%.4f\", $(state_get budget.b) / $BUDGET_B}")" kind=class_b
}

if [ "$OFFSITE" = 1 ]; then
  log "backup job ($ENV): daily at $OFFSITE_AT UTC: OpenBao snapshot, then copies into R2 bucket kizuna-$ENV-offsite (deleted files kept $KEEP_DAYS days)"
else
  log "backup job ($ENV): daily at $OFFSITE_AT UTC: OpenBao snapshot to SeaweedFS; off-site copies not configured (deploy/backup/README.md \"Off-site\")"
fi
[ $(( $(now) - $(state_get last_run 0) )) -ge 3600 ] && { daily; daily_mark offsite; }
while :; do
  if daily_due offsite "$OFFSITE_AT"; then daily_mark offsite; daily; fi
  push_state; push_metrics
  sleep 300
done
