#!/usr/bin/env bash
# ZITADEL setup for one Kizuna environment, over SSH to the Dokploy server
# (alias in KIZUNA_SSH_HOST, default "bitbound", with sudo for docker). Never
# prints a secret; passwords travel on stdin, never on a command line.
#
#   db      Before kizuna-identity's first deploy (and safe to re-run): in the
#           shared Postgres (kizuna-db), create the role `zitadel` and its own
#           database `zitadel`, and set the role's password to ZITADEL_DB_PASSWORD
#           from identity.env. ZITADEL itself never gets superuser credentials.
#   token   After the first deploy: copy the automation service user's token
#           (IAM_OWNER, written once by ZITADEL's first setup) to
#           ~/.kizuna/secrets/<env>/zitadel-admin.pat (chmod 600), then delete it
#           from the server.
#
# Usage: KIZUNA_ENV=dev deploy/dokploy/scripts/zitadel-bootstrap.sh db|token
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need ssh python3
STEP=${1:?usage: zitadel-bootstrap.sh db|token}
ENV_FILE="$SECRETS_DIR/identity.env"
[[ -s $ENV_FILE ]] || die "$ENV_FILE missing: run generate-secrets.sh (or pull-dev-secrets.sh) first"
SSH=(ssh -o BatchMode=yes -o ConnectTimeout=15 -o ConnectionAttempts=3 "$SSH_HOST")

# The container of a compose service in this environment's Dokploy compose.
container() {   # container <compose-name-part> <service>
  "${SSH[@]}" "sudo docker ps -q --filter label=com.docker.compose.service=$2 --filter name=kizuna-$KIZUNA_ENV-$1 | head -1"
}

case "$STEP" in
db)
  PG=$(container db postgres); [[ -n $PG ]] || die "kizuna-db's postgres isn't running"
  PW=$(env_get "$ENV_FILE" ZITADEL_DB_PASSWORD)
  [[ $PW =~ ^[A-Za-z0-9]+$ ]] || die "ZITADEL_DB_PASSWORD must be alphanumeric (it goes into a DSN)"
  # Local socket as the superuser (pg_hba: trust for local only). Idempotent.
  printf '%s\n' "\\set pw '$PW'" "$(cat <<'SQL'
SELECT 'CREATE ROLE zitadel LOGIN' WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'zitadel')\gexec
ALTER ROLE zitadel WITH LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE PASSWORD :'pw';
SELECT 'CREATE DATABASE zitadel OWNER zitadel' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'zitadel')\gexec
REVOKE ALL ON DATABASE zitadel FROM PUBLIC;
GRANT CONNECT, TEMPORARY ON DATABASE zitadel TO zitadel;
SELECT 'zitadel role and database ready';
SQL
)" | "${SSH[@]}" "sudo docker exec -i $PG psql -X -q -t -A -v ON_ERROR_STOP=1 -U postgres -d postgres"
  unset PW
  ;;
token)
  Z=$(container identity zitadel); [[ -n $Z ]] || die "kizuna-identity's zitadel isn't running"
  OUT="$SECRETS_DIR/zitadel-admin.pat"
  secure_dir "$SECRETS_DIR"
  TMP="$(mktemp "$SECRETS_DIR/.zitadel.XXXXXX")"; trap 'rm -f "$TMP"' EXIT
  # The image has no shell: `docker cp` streams a tar of the file.
  if "${SSH[@]}" "sudo docker cp $Z:/zitadel/admin/admin.pat - 2>/dev/null" \
      | python3 -c 'import io,sys,tarfile
t = tarfile.open(fileobj=io.BytesIO(sys.stdin.buffer.read()))
sys.stdout.write(t.extractfile(t.getmembers()[0]).read().decode().strip() + "\n")' > "$TMP" 2>/dev/null \
      && [[ -s $TMP ]]; then
    chmod 600 "$TMP"; mv "$TMP" "$OUT"
    "${SSH[@]}" "sudo docker run --rm --volumes-from $Z busybox:1.37.0 rm -f /zitadel/admin/admin.pat"
    echo "wrote $OUT (chmod 600) and deleted it from the server; put it in the password manager"
  elif [[ -s $OUT ]]; then
    echo "already done: $OUT exists and the server holds no token"
  else
    die "no token on the server and none in $OUT: create a new one for the service user kizuna-automation in the Console"
  fi
  ;;
*) die "usage: zitadel-bootstrap.sh db|token" ;;
esac
