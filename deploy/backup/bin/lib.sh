#!/bin/sh
# Shared helpers of the backup jobs (slice 2.11). POSIX sh (BusyBox ash):
# both images are Alpine. Rule, as in deploy/dokploy/scripts: never print a
# secret; credentials come from the environment and never appear in logs.

log() { printf '%s %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$*"; }
die() { log "error: $*"; exit 1; }
now() { date +%s; }

# State files: one value per file, under $STATE (a named volume).
state_get() { cat "$STATE/$1" 2>/dev/null || echo "${2:-0}"; }
state_set() { printf '%s\n' "$2" > "$STATE/$1.tmp" && mv "$STATE/$1.tmp" "$STATE/$1"; }

# due NAME SECONDS: true when NAME last ran SECONDS or more ago (or never).
due() { [ $(( $(now) - $(state_get "due.$1") )) -ge "$2" ]; }
mark() { state_set "due.$1" "$(now)"; }

# daily_due NAME HH:MM: true once a day, at or after HH:MM UTC.
daily_due() {
  # "1" prefixes keep 0830 from reading as octal: 10830 < 10930.
  [ "1$(date -u +%H%M)" -lt "1$(printf '%s' "$2" | tr -d :)" ] && return 1
  [ "$(state_get "day.$1" none)" != "$(date -u +%Y-%m-%d)" ]
}
daily_mark() { state_set "day.$1" "$(date -u +%Y-%m-%d)"; }

# ── metrics: JSON ingestion into OpenObserve (POST /api/<org>/ingest/metrics/_json)
# Stream names and labels: deploy/backup/metrics.txt.
METRICS_FILE=""
metric() {  # metric NAME VALUE [label=value ...]
  name=$1 value=$2; shift 2
  [ -n "$METRICS_FILE" ] || METRICS_FILE=$(mktemp)
  labels=""
  for kv in "$@"; do labels="$labels,\"${kv%%=*}\":\"${kv#*=}\""; done
  printf '{"__name__":"%s","__type__":"gauge"%s,"value":%s}\n' "$name" "$labels" "$value" >> "$METRICS_FILE"
}
push_metrics() {
  [ -n "$METRICS_FILE" ] && [ -s "$METRICS_FILE" ] || return 0
  if [ -z "${OPENOBSERVE_USER:-}" ] || [ -z "${OPENOBSERVE_PASSWORD:-}" ]; then
    rm -f "$METRICS_FILE"; METRICS_FILE=""; return 0
  fi
  body=$(mktemp)
  { printf '['; sed '$!s/$/,/' "$METRICS_FILE"; printf ']'; } > "$body"
  auth=$(printf '%s:%s' "$OPENOBSERVE_USER" "$OPENOBSERVE_PASSWORD" | base64 | tr -d '\n')
  url="${OPENOBSERVE_URL:-http://openobserve:5080}/api/${OPENOBSERVE_ORG:-default}/ingest/metrics/_json"
  if ! wget -q -O /dev/null -T 15 --header "Authorization: Basic $auth" \
         --header 'Content-Type: application/json' --post-file "$body" "$url" 2>/dev/null; then
    log "warning: OpenObserve did not take the metrics (it may be down); they are dropped"
  fi
  unset auth
  rm -f "$body" "$METRICS_FILE"; METRICS_FILE=""
}

# ── the off-site slot (Cloudflare R2): OFF until its credentials are set ──
# Switching it on needs no code change: put the R2 values in db.env /
# backup.env (scripts/backup-credentials.sh --r2) and redeploy kizuna-db and
# kizuna-backup. Absent, nothing about R2 runs, reports or alerts.
#
# pgBackRest repo2 is on when all four of these are set (kizuna-db). The
# compose passes them under names pgBackRest doesn't read (an empty
# PGBACKREST_* variable would be an error), and repo2_setup exports the real ones.
repo2_configured() {
  [ -n "${R2_ACCOUNT_ID:-}" ] && [ -n "${R2_PGBACKREST_ACCESS_KEY_ID:-}" ] &&
    [ -n "${R2_PGBACKREST_SECRET_ACCESS_KEY:-}" ] && [ -n "${R2_PGBACKREST_CIPHER_PASS:-}" ]
}
# repo2_setup: writes repo2's options (no secrets) to pgBackRest's include
# directory and exports its secrets for this process and its children (Postgres
# passes them on to archive_command); removes them when repo2 is off.
REPO2_CONF=/etc/pgbackrest/conf.d/repo2.conf
repo2_setup() {
  if repo2_configured; then
    cat > "$REPO2_CONF" <<EOF
# Written at container start (deploy/backup/bin/lib.sh): the off-site repository,
# Cloudflare R2. Standard storage only: R2's free tier doesn't cover Infrequent
# Access, so no lifecycle rule may move objects there.
[global]
repo2-type=s3
repo2-path=/pgbackrest
repo2-s3-bucket=kizuna-${KIZUNA_ENV:?}-pgbackrest
repo2-s3-endpoint=${R2_ACCOUNT_ID}.r2.cloudflarestorage.com
repo2-s3-region=auto
repo2-s3-uri-style=path
repo2-cipher-type=aes-256-cbc
repo2-bundle=y
repo2-block=y
repo2-storage-upload-chunk-size=16MiB
repo2-retention-full-type=time
repo2-retention-full=35
EOF
    export PGBACKREST_REPO2_S3_KEY="$R2_PGBACKREST_ACCESS_KEY_ID"
    export PGBACKREST_REPO2_S3_KEY_SECRET="$R2_PGBACKREST_SECRET_ACCESS_KEY"
    export PGBACKREST_REPO2_CIPHER_PASS="$R2_PGBACKREST_CIPHER_PASS"
    return 0
  fi
  rm -f "$REPO2_CONF"
  return 1
}

# ── rclone remotes from the environment only (no config file; values never on a command line)
# s3_remote NAME PROVIDER ENDPOINT REGION KEY_VAR SECRET_VAR
s3_remote() {
  eval "export RCLONE_CONFIG_$1_TYPE=s3 RCLONE_CONFIG_$1_PROVIDER=$2 RCLONE_CONFIG_$1_ENDPOINT=$3 RCLONE_CONFIG_$1_REGION=$4"
  eval "export RCLONE_CONFIG_$1_ACCESS_KEY_ID=\"\$$5\" RCLONE_CONFIG_$1_SECRET_ACCESS_KEY=\"\$$6\""
  eval "export RCLONE_CONFIG_$1_NO_CHECK_BUCKET=true"   # R2 object tokens can't create buckets
}
# crypt_remote NAME UNDER BUCKET: contents and file names encrypted with
# OFFSITE_CRYPT_PASSWORD / OFFSITE_CRYPT_SALT; directory names stay readable
# (openbao/, ledger/, files/, _deleted/<date>/) so R2 lock rules can name them.
crypt_remote() {
  eval "export RCLONE_CONFIG_$1_TYPE=crypt RCLONE_CONFIG_$1_REMOTE=$2:$3"
  eval "export RCLONE_CONFIG_$1_FILENAME_ENCRYPTION=standard RCLONE_CONFIG_$1_DIRECTORY_NAME_ENCRYPTION=false"
  _p=$(printf '%s\n' "$OFFSITE_CRYPT_PASSWORD" | rclone obscure -)
  _s=$(printf '%s\n' "$OFFSITE_CRYPT_SALT" | rclone obscure -)
  eval "export RCLONE_CONFIG_$1_PASSWORD=\"\$_p\" RCLONE_CONFIG_$1_PASSWORD2=\"\$_s\""
  unset _p _s
}

# Whole seconds from an ISO-8601 UTC time as rclone/pgBackRest print it.
# jq does the parsing: BusyBox date can't read fractions or offsets.
iso_to_epoch() { printf '"%s"' "$1" | jq -r 'sub("\\.[0-9]+";"") | sub("\\+00:00$";"Z") | fromdateiso8601'; }
