#!/bin/sh
# Restore drill, step 2 (service drill-postgres, kizuna-drill.compose.yml):
# the entrypoint of the throwaway Postgres. On an empty volume it restores
# from ONE pgBackRest repository, alone (the pgbackrest.conf written below
# names no other), to the point in time DRILL_TARGET, then starts Postgres,
# which replays WAL from that repository (archive-get) up to the target and
# promotes.
#
#   DRILL_SOURCE=local    repo1, SeaweedFS kizuna-<env>-backups/pgbackrest on
#                         this server, with the READ-ONLY identity kizuna-<env>-reader
#   DRILL_SOURCE=offsite  repo2, Cloudflare R2 kizuna-<env>-pgbackrest, with the
#                         READ-ONLY R2 token (once off-site is on)
#
# Archiving is off in the restored cluster and both identities are read-only,
# so the drill cannot write to any backup. Prints no secrets.
set -eu
PGDATA=${PGDATA:-/var/lib/postgresql/18/docker}
SOURCE=${DRILL_SOURCE:-local}
: "${KIZUNA_ENV:?}" "${DRILL_TARGET:?DRILL_TARGET (e.g. 2026-12-05 10:00:00+00) is required}"

conf=/etc/pgbackrest/pgbackrest.conf
case $SOURCE in
  local)
    : "${S3_READER_ACCESS_KEY:?}" "${S3_READER_SECRET_KEY:?}" "${DRILL_REPO1_CIPHER_PASS:?}"
    REPO=1
    cat > "$conf" <<EOF
# Restore drill from repo1 (SeaweedFS) alone; written by drill-postgres.sh.
[global]
repo1-type=s3
repo1-path=/pgbackrest
repo1-s3-bucket=kizuna-${KIZUNA_ENV}-backups
repo1-s3-endpoint=http://seaweedfs:8333
repo1-s3-region=us-east-1
repo1-s3-uri-style=path
repo1-cipher-type=aes-256-cbc
EOF
    export PGBACKREST_REPO1_S3_KEY="$S3_READER_ACCESS_KEY" PGBACKREST_REPO1_S3_KEY_SECRET="$S3_READER_SECRET_KEY"
    export PGBACKREST_REPO1_CIPHER_PASS="$DRILL_REPO1_CIPHER_PASS"
    what="repo1 (SeaweedFS, this server)";;
  offsite)
    : "${R2_ACCOUNT_ID:?}" "${R2_READONLY_ACCESS_KEY_ID:?}" "${R2_READONLY_SECRET_ACCESS_KEY:?}" "${DRILL_REPO2_CIPHER_PASS:?}"
    REPO=2
    cat > "$conf" <<EOF
# Restore drill from repo2 (Cloudflare R2, off-site) alone; written by drill-postgres.sh.
[global]
repo2-type=s3
repo2-path=/pgbackrest
repo2-s3-bucket=kizuna-${KIZUNA_ENV}-pgbackrest
repo2-s3-endpoint=${R2_ACCOUNT_ID}.r2.cloudflarestorage.com
repo2-s3-region=auto
repo2-s3-uri-style=path
repo2-cipher-type=aes-256-cbc
EOF
    export PGBACKREST_REPO2_S3_KEY="$R2_READONLY_ACCESS_KEY_ID" PGBACKREST_REPO2_S3_KEY_SECRET="$R2_READONLY_SECRET_ACCESS_KEY"
    export PGBACKREST_REPO2_CIPHER_PASS="$DRILL_REPO2_CIPHER_PASS"
    what="repo2 (R2, off-site)";;
  *) echo "drill: DRILL_SOURCE must be local or offsite" >&2; exit 1;;
esac
cat >> "$conf" <<EOF
process-max=1
log-level-console=info
log-level-file=off

[kizuna]
pg1-path=$PGDATA
EOF

if [ ! -s "$PGDATA/PG_VERSION" ]; then
  install -d -o postgres -g postgres -m 0700 "$PGDATA"
  echo "$(date -u +%FT%TZ) drill: restore from $what to '$DRILL_TARGET' started"
  start=$(date +%s)
  gosu postgres pgbackrest --stanza="${PGBACKREST_STANZA:-kizuna}" --repo="$REPO" \
    --type=time "--target=$DRILL_TARGET" --target-action=promote --archive-mode=off \
    restore
  echo "$(date -u +%FT%TZ) drill: files restored in $(( $(date +%s) - start )) s; Postgres now replays WAL to the target"
fi
# Recovery refuses settings below the primary's (max_connections,
# max_worker_processes, max_wal_senders, max_prepared_transactions,
# max_locks_per_transaction): those stay at their defaults here, which are at
# least kizuna-db's (max_connections 60 there, 100 here).
exec docker-entrypoint.sh postgres -c archive_mode=off -c shared_buffers=128MB
