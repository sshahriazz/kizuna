#!/bin/sh
# Restore drill, last step (service drill-check, kizuna-drill.compose.yml).
# Shares drill-kizuna's network namespace, so it reaches that node's admin
# listener on 127.0.0.1:7401. Once drill-postgres has promoted and drill-kizuna
# is up it:
#   1. rebuilds the throwaway SpiceDB from the restored Postgres
#      (POST /opsz/authz/rebuild, what `kizuna authz rebuild` calls), then
#      reconciles (POST /opsz/authz/reconcile): nothing may need repair;
#   2. reads back encrypted messages: unwraps their data keys with the restored
#      OpenBao's KEK (Transit) and opens a sample of bodies (AES-256-GCM, AAD
#      bound to the row);
#   3. checks the erasure-ledger replay (drill-migrate's `kizuna migrate
#      --ledger-dir`): no key an entry lists still has its wrapped key.
# Prints counts only, never message contents, then one line
#   DRILL RESULT {...}
# that scripts/restore-drill.sh reads from the container log.
set -u
: "${KIZUNA_ENV:?}" "${DRILL_TARGET:?}" "${PGPASSWORD:?}"
export PGHOST=${DRILL_PG_HOST:-drill-postgres} PGUSER=kizuna_app PGDATABASE="kizuna_$KIZUNA_ENV" PGCONNECT_TIMEOUT=5
SAMPLE=${DRILL_SAMPLE:-20}
fail() { printf 'DRILL RESULT {"ok":false,"env":"%s","source":"%s","target":"%s","error":"%s"}\n' "$KIZUNA_ENV" "${DRILL_SOURCE:-local}" "$DRILL_TARGET" "$1"; exit 1; }

apk add --no-cache -q python3 py3-cryptography >/dev/null || fail "could not install python3 (the drill needs internet egress)"
for _ in $(seq 1 360); do
  [ "$(psql -XAtq -c 'select not pg_is_in_recovery()' 2>/dev/null)" = t ] && break; sleep 5
done
[ "$(psql -XAtq -c 'select not pg_is_in_recovery()' 2>/dev/null)" = t ] || fail "Postgres did not finish recovery in 30 min"

ADMIN=${DRILL_ADMIN:-http://127.0.0.1:7401}
for _ in $(seq 1 120); do wget -q -O /dev/null http://127.0.0.1:7400/livez 2>/dev/null && break; sleep 5; done
rebuild=$(wget -q -T 600 -O- --post-data '' "$ADMIN/opsz/authz/rebuild" 2>/dev/null) || fail "kizuna authz rebuild failed"
expected=$(printf '%s' "$rebuild" | jq -r '.expected // 0')
recon=$(wget -q -T 600 -O- --post-data '' "$ADMIN/opsz/authz/reconcile" 2>/dev/null) || fail "kizuna authz reconcile failed"
drift=$(printf '%s' "$recon" | jq -r '((.touched // 0) + (.deleted // 0))')
[ "$drift" = 0 ] || fail "SpiceDB differs from Postgres after the rebuild ($drift relationships repaired)"

counts=$(psql -XAtq -F ' ' -c "
  select (select count(*) from messaging.messages),
         (select count(*) from crypto.data_keys where wrapped_dek is not null),
         coalesce((select to_char(max(created_at) at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') from messaging.messages), 'none')") \
  || fail "the restored database does not answer kizuna_app's queries"
set -- $counts
messages=$1 keys=$2 newest=$3

ledger=$(psql -XAtq -F ' ' -c "
  select (select count(*) from compliance.erasure_ledger),
         (select count(*) from crypto.data_keys k
           where k.wrapped_dek is not null
             and exists (select 1 from compliance.erasure_ledger l where k.id = any(l.key_ids)))") \
  || fail "the restored database has no erasure ledger to check"
set -- $ledger
ledger_entries=$1 erased_live=$2
[ "$erased_live" = 0 ] || fail "$erased_live data keys the erasure ledger destroyed are live after the replay"

decrypted=$(psql -XAtq -F '	' -c "
  select m.channel_id, m.id, m.author_id, m.kind, m.key_id,
         encode(m.body_ct, 'hex'), encode(m.body_nonce, 'hex'), convert_from(k.wrapped_dek, 'UTF8')
    from messaging.messages m join crypto.data_keys k on k.id = m.key_id
   where m.deleted_at is null and octet_length(m.body_ct) > 0 and k.wrapped_dek is not null
   order by m.id desc limit $SAMPLE" | python3 -I /usr/local/lib/kizuna-backup/drill-decrypt.py) \
  || fail "reading back encrypted messages failed: $decrypted"

ok=true
case "$decrypted" in 0/0) ;; *) [ "${decrypted%%/*}" = "${decrypted#*/}" ] || ok=false ;; esac
elapsed=""
[ -n "${DRILL_STARTED_AT:-}" ] && elapsed=$(( $(date +%s) - DRILL_STARTED_AT ))
printf 'DRILL RESULT {"ok":%s,"env":"%s","source":"%s","target":"%s","newest_message":"%s","messages":%s,"live_keys":%s,"decrypted":"%s","spicedb_relationships":%s,"ledger_entries":%s,"elapsed_s":"%s"}\n' \
  "$ok" "$KIZUNA_ENV" "${DRILL_SOURCE:-local}" "$DRILL_TARGET" "$newest" "$messages" "$keys" "$decrypted" "$expected" "$ledger_entries" "$elapsed"
[ "$ok" = true ]
