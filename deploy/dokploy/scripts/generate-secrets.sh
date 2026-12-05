#!/usr/bin/env bash
# Generate the secrets of an environment: a fresh set for a NEW environment, and
# for an existing one only the keys its files lack (e.g. after a service is added).
# Never changes an existing value. Never prints values.
#
# Usage: KIZUNA_ENV=dev deploy/dokploy/scripts/generate-secrets.sh <base-domain> [admin-email]
#   e.g. KIZUNA_ENV=dev deploy/dokploy/scripts/generate-secrets.sh bitbound.app
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need python3
DOMAIN=${1:?usage: generate-secrets.sh <base-domain> [admin-email]}
EMAIL=${2:-admin@$DOMAIN}
secure_dir "$SECRETS_DIR"
python3 - "$SECRETS_DIR" "$KIZUNA_ENV" "$DOMAIN" "$EMAIL" <<'PY'
import datetime, os, secrets, string, sys
d, env, dom, email = sys.argv[1:5]
in_a_year = (datetime.date.today() + datetime.timedelta(days=365)).isoformat() + "T00:00:00Z"
alnum = string.ascii_letters + string.digits
def pw(n=28, special="-_.~"):
    # strong; no '$', quotes or backslashes (safe in compose, HCL and JSON)
    while True:
        s = ''.join(secrets.choice(alnum + special) for _ in range(n))
        if (any(c.islower() for c in s) and any(c.isupper() for c in s)
                and any(c.isdigit() for c in s) and any(c in special for c in s)):
            return s
ak = lambda: 'KZ' + ''.join(secrets.choice(string.ascii_uppercase + string.digits) for _ in range(18))
sk = lambda: ''.join(secrets.choice(alnum) for _ in range(40))
idm = {"dev": "idm-dev", "prod": "idm"}.get(env, f"idm-{env}")   # permanent names (ADR 027)
files = {
 # Hostnames come from scripts/lib.sh (dev: public <svc>-dev.<domain>;
 # prod: internal only, reached through scripts/tunnel.sh).
 "vault.env": {"KIZUNA_ENV": env,
               "OPENBAO_SEAL_KEY_ID": f"kizuna-{env}-seal-1", "OPENBAO_SEAL_KEY": secrets.token_hex(32)},
 "storage.env": {"KIZUNA_ENV": env,
               "S3_ADMIN_ACCESS_KEY": ak(), "S3_ADMIN_SECRET_KEY": sk(),
               "S3_APP_ACCESS_KEY": ak(), "S3_APP_SECRET_KEY": sk(),
               "S3_BACKUP_ACCESS_KEY": ak(), "S3_BACKUP_SECRET_KEY": sk(),
               "S3_LEDGER_ACCESS_KEY": ak(), "S3_LEDGER_SECRET_KEY": sk(),
               # read-only identity: backup job (copies) and restore drill (slice 2.11)
               "S3_READER_ACCESS_KEY": ak(), "S3_READER_SECRET_KEY": sk()},
 "infra.env": {"KIZUNA_ENV": env, "OPENSEARCH_ADMIN_PASSWORD": pw(),
               "OPENOBSERVE_ROOT_EMAIL": email, "OPENOBSERVE_ROOT_PASSWORD": pw(),
               "OPENOBSERVE_RETENTION_DAYS": "14", "NATS_PASSWORD": pw(32, "-_"),
               "NATS_OPS_PASSWORD": pw(32, "-_"), "VALKEY_PASSWORD": pw(32, "-_")},
 "identity.env": {"KIZUNA_ENV": env, "IDM_HOST": f"{idm}.{dom}",
               # ZITADEL: the masterkey encrypts its secrets at rest and can never change
               # (exactly 32 characters); the database role is made by zitadel-bootstrap.sh.
               "ZITADEL_MASTERKEY": ''.join(secrets.choice(alnum) for _ in range(32)),
               "ZITADEL_DB_PASSWORD": sk(),
               "ZITADEL_ADMIN_PASSWORD": pw(),
               "ZITADEL_LOGIN_COOKIE_SECRET": sk(),
               # The automation token is rotated yearly; the login UI's token must not
               # lapse (sign-in would stop), so it follows ZITADEL's own example.
               "ZITADEL_ADMIN_PAT_EXPIRES": in_a_year,
               "ZITADEL_LOGIN_PAT_EXPIRES": "2099-01-01T00:00:00Z"},
 "authz.env": {"KIZUNA_ENV": env, "SPICEDB_PRESHARED_KEY": sk(),
               "SPICEDB_DB_PASSWORD": sk()},   # alphanumeric: safe inside a postgres:// URI
 "db.env": {"KIZUNA_ENV": env, "POSTGRES_SUPERUSER_PASSWORD": sk(),
               "KIZUNA_DB_MIGRATOR_PASSWORD": sk(), "KIZUNA_DB_APP_PASSWORD": sk(),
               # pgBackRest repository encryption (slice 2.11), one passphrase per
               # repository (repo2 = R2, used once off-site is on). They can never
               # change for existing backups: keep them in the offline kit
               # (deploy/RUNBOOK-recovery.md §1).
               "PGBACKREST_REPO1_CIPHER_PASS": ''.join(secrets.choice(alnum) for _ in range(64)),
               "PGBACKREST_REPO2_CIPHER_PASS": ''.join(secrets.choice(alnum) for _ in range(64))},
 # The backup job (compose kizuna-backup, slice 2.11). The crypt values are made
 # now (offline kit) though off-site copies stay off until the owner adds R2:
 # R2 values come from scripts/backup-credentials.sh --r2, never from here.
 "backup.env": {"KIZUNA_ENV": env,
               "OFFSITE_CRYPT_PASSWORD": ''.join(secrets.choice(alnum) for _ in range(48)),
               "OFFSITE_CRYPT_SALT": ''.join(secrets.choice(alnum) for _ in range(48)),
               # This environment's share of the R2 free tier (dev and prod: half each).
               "OFFSITE_BUDGET_BYTES": "3500000000", "OFFSITE_CLASS_A_BUDGET": "350000"},
}
if env == "dev":   # dev is public (scripts/lib.sh): SpiceDB's gRPC and Postgres's TCP routes are on
    files["authz.env"].update({"SPICEDB_PUBLIC": "true", "SPICEDB_HOST": f"authz-{env}.{dom}"})
    files["db.env"].update({"DB_PUBLIC": "true", "DB_HOST": f"db-{env}.{dom}"})
    # Dev mail: Mailpit catches everything (kizuna-mail.compose.yml); prod uses a real relay.
    # No ':' or spaces in the password (Mailpit's MP_UI_AUTH format).
    files["mail.env"] = {"KIZUNA_ENV": env, "MAIL_HOST": f"mail-{env}.{dom}",
                         "MAILPIT_UI_USER": "kizuna", "MAILPIT_UI_PASSWORD": pw()}
    # OpenObserve emails alerts to Mailpit too (slice 2.1); in prod it stays off
    # (the compose default) until the relay is chosen.
    files["infra.env"].update({"OPENOBSERVE_SMTP_ENABLED": "true", "OPENOBSERVE_SMTP_HOST": "mail",
                               "OPENOBSERVE_SMTP_PORT": "1025",
                               "OPENOBSERVE_SMTP_FROM": f"alerts@{dom}",
                               "OPENOBSERVE_SMTP_ENCRYPTION": ""})
for name, kv in files.items():
    p = os.path.join(d, name)
    if os.path.exists(p):
        with open(p) as fh:
            have = {line.split("=", 1)[0] for line in fh if "=" in line}
        missing = {k: v for k, v in kv.items() if k not in have}
        if missing:
            with open(p, "a") as fh:
                fh.write("".join(f"{k}={v}\n" for k, v in missing.items()))
            print(f"  added {', '.join(missing)} to {name}")
        else:
            print(f"  keep  {name} (complete)")
        continue
    fd = os.open(p, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "w") as fh:
        fh.write("\n".join(f"{k}={v}" for k, v in kv.items()) + "\n")
    print(f"  wrote {name} ({len(kv)} vars)")

# Copies another compose needs (Dokploy gives each compose only its own
# environment): added when missing, never changed.
def read(name):
    p = os.path.join(d, name)
    if not os.path.exists(p):
        return {}
    with open(p) as fh:
        return dict(l.rstrip("\n").split("=", 1) for l in fh if "=" in l and not l.startswith("#"))
storage, infra = read("storage.env"), read("infra.env")
shared = {
 "db.env": {k: storage[k] for k in ("S3_BACKUP_ACCESS_KEY", "S3_BACKUP_SECRET_KEY") if k in storage},
 "backup.env": {k: storage[k] for k in ("S3_BACKUP_ACCESS_KEY", "S3_BACKUP_SECRET_KEY",
                                         "S3_READER_ACCESS_KEY", "S3_READER_SECRET_KEY") if k in storage},
}
for name in shared:   # metrics ingestion into OpenObserve
    if "OPENOBSERVE_ROOT_EMAIL" in infra:
        shared[name].update({"OPENOBSERVE_USER": infra["OPENOBSERVE_ROOT_EMAIL"],
                             "OPENOBSERVE_PASSWORD": infra["OPENOBSERVE_ROOT_PASSWORD"]})
for name, kv in shared.items():
    have = read(name)
    missing = {k: v for k, v in kv.items() if k not in have}
    if missing:
        with open(os.path.join(d, name), "a") as fh:
            fh.write("".join(f"{k}={v}\n" for k, v in missing.items()))
        print(f"  added {', '.join(missing)} to {name}")
PY
