#!/bin/sh
# Restore drill, step 1 (service drill-restore-bao, kizuna-drill.compose.yml):
# brings the throwaway OpenBao (drill-openbao) back from a backup copy alone,
# so the restored database's data keys can be unwrapped.
#
#   1. the newest OpenBao snapshot, read-only:
#        DRILL_SOURCE=local    SeaweedFS kizuna-<env>-backups/openbao/ (identity
#                              kizuna-<env>-reader)
#        DRILL_SOURCE=offsite  R2 kizuna-<env>-offsite/openbao/, through the crypt
#                              remote, with the READ-ONLY R2 token (once off-site is on)
#   2. initialise the empty drill-openbao (its static seal key is the live
#      one, from the offline kit), then `snapshot-force` the snapshot into it:
#      afterwards it holds the live KEK, policies and AppRoles as of the snapshot
#   3. the erasure ledger, from the same source: counted (replayed by kizuna
#      once erasure exists; there is nothing to replay before that slice)
# Prints no secrets; the throwaway root token from step 2 dies with the drill.
set -u
. /usr/local/lib/kizuna-backup/lib.sh
: "${KIZUNA_ENV:?}"
export HOME=/tmp RCLONE_CONFIG=/dev/null
BAO=${DRILL_OPENBAO_ADDR:-http://drill-openbao:8200}
case ${DRILL_SOURCE:-local} in
  local)
    : "${S3_READER_ACCESS_KEY:?}" "${S3_READER_SECRET_KEY:?}"
    s3_remote SWREAD SeaweedFS "${SEAWEEDFS_URL:-http://seaweedfs:8333}" us-east-1 S3_READER_ACCESS_KEY S3_READER_SECRET_KEY
    SNAPS="SWREAD:kizuna-$KIZUNA_ENV-backups/openbao" LEDGER="SWREAD:kizuna-$KIZUNA_ENV-ledger" FROM="SeaweedFS (local)";;
  offsite)
    : "${R2_ACCOUNT_ID:?}" "${R2_READONLY_ACCESS_KEY_ID:?}" "${R2_READONLY_SECRET_ACCESS_KEY:?}" "${OFFSITE_CRYPT_PASSWORD:?}" "${OFFSITE_CRYPT_SALT:?}"
    s3_remote R2RO Cloudflare "https://$R2_ACCOUNT_ID.r2.cloudflarestorage.com" auto R2_READONLY_ACCESS_KEY_ID R2_READONLY_SECRET_ACCESS_KEY
    crypt_remote OFFSITERO R2RO "kizuna-$KIZUNA_ENV-offsite"
    SNAPS="OFFSITERO:openbao" LEDGER="OFFSITERO:ledger" FROM="R2 (off-site)";;
  *) die "DRILL_SOURCE must be local or offsite";;
esac
start=$(now)

snap=$(rclone lsf --files-only "$SNAPS" 2>/dev/null | sort | tail -n 1)
[ -n "$snap" ] || die "no OpenBao snapshot in $FROM"
rclone copyto "$SNAPS/$snap" /tmp/bao.snap || die "could not fetch $snap"
log "drill: OpenBao snapshot $snap ($(wc -c < /tmp/bao.snap) bytes) fetched from $FROM"

until curl -s -o /dev/null "$BAO/v1/sys/health?uninitcode=200"; do sleep 2; done
init=$(curl -fsS -X PUT -d '{"recovery_shares":1,"recovery_threshold":1}' "$BAO/v1/sys/init") || die "drill-openbao init failed"
hdr=$(mktemp)
printf 'X-Vault-Token: %s\n' "$(printf '%s' "$init" | jq -r .root_token)" > "$hdr"; unset init
until curl -fs -o /dev/null "$BAO/v1/sys/health"; do sleep 2; done      # 200: active and unsealed
curl -fsS -X POST -H @"$hdr" --data-binary @/tmp/bao.snap "$BAO/v1/sys/storage/raft/snapshot-force" \
  || die "snapshot-force failed (is OPENBAO_SEAL_KEY the live seal key?)"
rm -f "$hdr" /tmp/bao.snap
for _ in $(seq 1 60); do curl -fs -o /dev/null "$BAO/v1/sys/health" && break; sleep 2; done
curl -fs -o /dev/null "$BAO/v1/sys/health" || die "drill-openbao is not unsealed after the restore"
log "drill: OpenBao restored and unsealed in $(( $(now) - start )) s"

n=$(rclone lsf -R --files-only "$LEDGER" 2>/dev/null | wc -l)
log "drill: erasure ledger in $FROM: $n entries (replay: not implemented yet; nothing to replay before erasure exists)"
