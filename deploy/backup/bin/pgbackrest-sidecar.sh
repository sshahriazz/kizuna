#!/bin/sh
# The backup side of kizuna-db (service `pgbackrest`, slice 2.11; docs/03 §11.1).
#
# Runs next to Postgres with the data volume mounted READ-ONLY and the socket
# directory shared, as the same user (postgres, uid 70) and the same
# pgBackRest. Postgres itself only archives WAL (archive_command →
# `pgbackrest archive-push`, to each repository that is on); everything else is here.
#
# Repositories: repo1 (SeaweedFS, this server) always; repo2 (Cloudflare R2,
# off-site) only when its credentials are in the environment (lib.sh
# repo2_setup). Off, nothing about repo2 runs or is reported except
# kizuna_backup_offsite_enabled{part="pgbackrest"} = 0, which no alert watches.
#
#
#   start        stanza-create (idempotent), check, a full backup into any
#                repository that has none
#   every minute WAL archiving metrics (pg_stat_archiver, the oldest .ready
#                segment waiting in pg_wal)
#   every 5 min  repo1 metrics (`info`, local SeaweedFS: free)
#   every hour   repo2 metrics, if on (`info` on R2: ~3 list calls, RUNBOOK-recovery.md §6)
#   daily        BACKUP_AT (UTC): a backup into repo1, then repo2 if on: full on
#                BACKUP_FULL_DAY (ISO weekday, 7 = Sunday) or when the repo has
#                no full yet, else differential. Each backup expires what the
#                35-day retention no longer needs (expire-auto), on this side,
#                which holds the delete-capable credentials.
#   weekly       VERIFY_DAY at VERIFY_AT: `pgbackrest verify` of each repo
#
# Metrics: deploy/backup/metrics.txt. Never prints secrets.
set -u
. /usr/local/lib/kizuna-backup/lib.sh

STANZA=${PGBACKREST_STANZA:-kizuna}
STATE=${BACKUP_STATE_DIR:-/var/lib/pgbackrest-state}
PGDATA=${PGDATA:-/var/lib/postgresql/18/docker}
BACKUP_AT=${BACKUP_AT:-02:30}
BACKUP_FULL_DAY=${BACKUP_FULL_DAY:-7}
VERIFY_AT=${VERIFY_AT:-04:30}
VERIFY_DAY=${VERIFY_DAY:-6}
if repo2_setup; then REPOS="1 2" OFFSITE=1; else REPOS=1 OFFSITE=0; fi
export PGHOST=${PGHOST:-/var/run/postgresql} PGUSER=${PGUSER:-postgres} PGDATABASE=${PGDATABASE:-postgres}

pgbr() { pgbackrest --stanza="$STANZA" "$@"; }

# info REPO → "last_stop last_full_stop backup_bytes status_code" (zeros if none)
repo_info() {
  pgbr --repo="$1" --output=json info 2>/dev/null | jq -r '
    (.[0] // {}) as $s | ($s.backup // []) as $b |
    [ ($b | map(.timestamp.stop) | max // 0),
      ($b | map(select(.type == "full") | .timestamp.stop) | max // 0),
      ($b | map(.info.repository.delta // 0) | add // 0),
      ($s.status.code // 99) ] | @tsv' 2>/dev/null || printf '0\t0\t0\t99\n'
}

repo_metrics() {
  r=$1
  set -- $(repo_info "$r")
  t=$(now)
  any=$1 full=$2
  # Never backed up: an age no threshold tolerates.
  [ "$any" -gt 0 ] && any=$(( t - any )) || any=999999999
  [ "$full" -gt 0 ] && full=$(( t - full )) || full=999999999
  metric kizuna_backup_age_seconds "$any" repo="$r" kind=any
  metric kizuna_backup_age_seconds "$full" repo="$r" kind=full
  metric kizuna_backup_repo_backup_bytes "$3" repo="$r"
  metric kizuna_backup_repo_status "$4" repo="$r"
  v=$(state_get "verify_ok.$r" "$(state_get started "$t")")
  metric kizuna_backup_verify_age_seconds $(( t - v )) repo="$r"
}

wal_metrics() {
  row=$(psql -XAtq -F ' ' -c "
    select coalesce(extract(epoch from now() - last_archived_time)::bigint, -1),
           failed_count, archived_count,
           (last_failed_time is not null and (last_archived_time is null or last_failed_time > last_archived_time))::int,
           pg_wal_lsn_diff(pg_current_wal_lsn(), '0/0')::bigint
      from pg_stat_archiver" 2>/dev/null) || { log "warning: Postgres unreachable for WAL metrics"; return; }
  set -- $row
  t=$(now)
  metric kizuna_backup_wal_archive_age_seconds "$1"
  metric kizuna_backup_wal_archive_failed_total "$2"
  metric kizuna_backup_wal_archive_failing "$4"
  # How long the oldest finished segment has waited to be archived (0: none waits).
  oldest=$(ls -1tr "$PGDATA"/pg_wal/archive_status/*.ready 2>/dev/null | head -n 1)
  waiting=$(ls -1 "$PGDATA"/pg_wal/archive_status/*.ready 2>/dev/null | wc -l)
  lag=0; [ -n "$oldest" ] && lag=$(( t - $(stat -c %Y "$oldest") ))
  metric kizuna_backup_wal_archive_lag_seconds "$lag"
  metric kizuna_backup_wal_ready_segments "$waiting"
  # WAL generated and segments archived per day, from hourly samples (budget input).
  if due walrate 3600; then
    prev_t=$(state_get wal.t 0) prev_lsn=$(state_get wal.lsn 0) prev_n=$(state_get wal.n 0)
    if [ "$prev_t" -gt 0 ] && [ $(( t - prev_t )) -gt 0 ]; then
      state_set wal.bytes_per_day $(( ($5 - prev_lsn) * 86400 / (t - prev_t) ))
      state_set wal.segments_per_day $(( ($3 - prev_n) * 86400 / (t - prev_t) ))
    fi
    state_set wal.t "$t"; state_set wal.lsn "$5"; state_set wal.n "$3"; mark walrate
  fi
  metric kizuna_backup_wal_bytes_per_day "$(state_get wal.bytes_per_day 0)"
  metric kizuna_backup_wal_segments_per_day "$(state_get wal.segments_per_day 0)"
}

has_full() { set -- $(repo_info "$1"); [ "$2" -gt 0 ]; }

backup() {  # backup REPO TYPE
  log "backup: repo$1 $2 started"
  start=$(now)
  if pgbr --repo="$1" --type="$2" backup; then
    log "backup: repo$1 $2 finished in $(( $(now) - start )) s"
  else
    log "error: backup to repo$1 ($2) failed; next try at the next daily run (the age alert fires after 26 h)"
  fi
}

daily_backups() {
  for r in $REPOS; do
    type=diff
    { [ "$(date -u +%u)" = "$BACKUP_FULL_DAY" ] || ! has_full "$r"; } && type=full
    backup "$r" "$type"
  done
}

weekly_verify() {
  for r in $REPOS; do
    log "verify: repo$r started"
    out=$(pgbr --repo="$r" verify 2>&1); rc=$?
    printf '%s\n' "$out" | tail -n 5
    if [ "$rc" -eq 0 ] && ! printf '%s' "$out" | grep -qi 'error'; then
      state_set "verify_ok.$r" "$(now)"; log "verify: repo$r ok"
    else
      log "error: verify of repo$r reported problems (exit $rc); see the lines above"
    fi
  done
}

# ── start ────────────────────────────────────────────────────────────────
[ -f "$STATE/started" ] || state_set started "$(now)"
log "pgbackrest sidecar: stanza $STANZA, repos $REPOS, backups daily at $BACKUP_AT UTC (full on weekday $BACKUP_FULL_DAY)"
[ "$OFFSITE" = 1 ] || log "off-site repo2 (R2) not configured: backups stay on this server (deploy/backup/README.md \"Off-site\")"
until pg_isready -q; do log "waiting for Postgres"; sleep 5; done
until pgbr stanza-create; do
  log "error: stanza-create failed (repository unreachable or credentials wrong); retrying in 5 min"
  wal_metrics; push_metrics; sleep 300
done
pgbr check || log "warning: pgbackrest check failed: WAL archiving does not reach every repository yet"
for r in $REPOS; do has_full "$r" || backup "$r" full; done

# ── loop ─────────────────────────────────────────────────────────────────
while :; do
  wal_metrics
  metric kizuna_backup_offsite_enabled "$OFFSITE" part=pgbackrest
  due info1 300 && { repo_metrics 1; mark info1; }
  case " $REPOS " in *" 2 "*) due info2 3600 && { repo_metrics 2; mark info2; } ;; esac
  if daily_due backup "$BACKUP_AT"; then daily_mark backup; daily_backups; repo_metrics 1; mark info1; fi
  if [ "$(date -u +%u)" = "$VERIFY_DAY" ] && daily_due verify "$VERIFY_AT"; then daily_mark verify; weekly_verify; fi
  push_metrics
  sleep 60
done
