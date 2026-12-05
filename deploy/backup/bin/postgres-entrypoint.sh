#!/bin/sh
# Entrypoint of kizuna-db's postgres service (slice 2.11): sets up pgBackRest's
# off-site repository (repo2, R2) when its credentials are present, so that
# archive_command (`pgbackrest archive-push`) pushes WAL to repo1 (SeaweedFS)
# and, if on, repo2; then hands over to the official image's entrypoint.
#
# Restore without a shell on the server (deploy/RUNBOOK-recovery.md §2): with
# KIZUNA_RESTORE_REPO=1|2 in the compose environment and an EMPTY data volume,
# it first restores from that repository, to KIZUNA_RESTORE_TARGET (a time such
# as "2026-12-05 10:00:00+00", or "latest" = the end of the archived WAL), then
# starts Postgres, which replays WAL and promotes. A data directory that isn't
# empty is never touched: the restore is skipped (logged) and Postgres starts
# as usual. Remove the two variables once the restore is done.
set -eu
. /usr/local/lib/kizuna-backup/lib.sh
if repo2_setup; then
  log "pgBackRest: WAL goes to repo1 (SeaweedFS) and repo2 (R2 kizuna-${KIZUNA_ENV}-pgbackrest)"
else
  log "pgBackRest: WAL goes to repo1 (SeaweedFS); off-site repo2 not configured"
fi

if [ -n "${KIZUNA_RESTORE_REPO:-}" ]; then
  PGDATA=${PGDATA:-/var/lib/postgresql/18/docker}
  target=${KIZUNA_RESTORE_TARGET:-latest}
  if [ -s "$PGDATA/PG_VERSION" ]; then
    log "restore SKIPPED: KIZUNA_RESTORE_REPO is set but $PGDATA is not empty (restores only go into a new, empty volume); starting the existing cluster"
  else
    case $KIZUNA_RESTORE_REPO in 1|2) ;; *) die "KIZUNA_RESTORE_REPO must be 1 (SeaweedFS) or 2 (R2)";; esac
    install -d -o postgres -g postgres -m 0700 "$PGDATA"
    log "restore: from repo$KIZUNA_RESTORE_REPO to '$target' started"
    start=$(now)
    if [ "$target" = latest ]; then
      su-exec postgres pgbackrest --stanza=kizuna --repo="$KIZUNA_RESTORE_REPO" restore
    else
      su-exec postgres pgbackrest --stanza=kizuna --repo="$KIZUNA_RESTORE_REPO" \
        --type=time "--target=$target" --target-action=promote restore
    fi
    log "restore: files restored in $(( $(now) - start )) s; Postgres now replays WAL and promotes"
  fi
fi
exec docker-entrypoint.sh "$@"
