#!/usr/bin/env bash
# Restore drill (slice 2.11; docs/03 §11.2; deploy/RUNBOOK-recovery.md §4).
# Restores Postgres from ONE backup copy alone to a point in time, in a
# THROWAWAY compose (deploy/dokploy/kizuna-drill.compose.yml), brings OpenBao
# back from its snapshot in the same copy, rebuilds SpiceDB from the restored
# database, reads back encrypted messages, records time and result in
# deploy/drills/restore-drills.md, and deletes the compose and its volumes.
#
#   KIZUNA_ENV=dev deploy/dokploy/scripts/restore-drill.sh [--source local|offsite]
#                  [--target "2026-12-05 10:00:00+00"] [--keep]
#
#   --source  local (default): SeaweedFS on this server (pgBackRest repo1, the
#             OpenBao snapshots), read with the read-only identity kizuna-<env>-reader.
#             offsite: Cloudflare R2 alone (repo2, the encrypted off-site copy),
#             with the read-only R2 token: the "Dokploy server lost" rehearsal;
#             only once off-site is on (deploy/backup/README.md "Off-site").
#   --target  the point in time (UTC; default: 15 minutes ago)
#   --keep    leave the drill compose running for inspection (delete it yourself:
#             Dokploy → kizuna → <env> → kizuna-drill → Delete, with volumes)
#
# Everything goes through the Dokploy API with the CLI's login (no SSH). The
# drill's environment is built from ~/.kizuna/secrets/<env>/ (vault, db, authz,
# server, and storage.env or backup.env) and sent to Dokploy only; nothing is printed.
# Run it quarterly, and once before testers get real accounts (docs/03 §11.2).
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need python3 npm
TARGET="" KEEP=0 SOURCE=local
while [[ $# -gt 0 ]]; do
  case $1 in
    --source) SOURCE=$2; shift 2;;
    --target) TARGET=$2; shift 2;;
    --keep) KEEP=1; shift;;
    *) die "unknown option $1";;
  esac
done
[[ -n $TARGET ]] || TARGET=$(python3 -c 'import datetime as d; print((d.datetime.now(d.timezone.utc)-d.timedelta(minutes=15)).strftime("%Y-%m-%d %H:%M:%S+00"))')
case $SOURCE in local) FROM=storage;; offsite) FROM=backup;; *) die "--source is local or offsite";; esac
for f in vault db authz server $FROM; do [[ -s "$SECRETS_DIR/$f.env" ]] || die "missing $SECRETS_DIR/$f.env (pull-dev-secrets.sh, server-credentials.sh, backup-credentials.sh)"; done
if [[ $SOURCE == offsite ]] && ! grep -q '^R2_READONLY_SECRET_ACCESS_KEY=.' "$SECRETS_DIR/backup.env"; then
  die "off-site is not configured for $KIZUNA_ENV (no R2 read-only token in backup.env): use --source local, or switch off-site on first (deploy/backup/README.md \"Off-site\")"
fi
LOG="$DEPLOY_DIR/../drills/restore-drills.md"

python3 - "$DEPLOY_DIR/kizuna-drill.compose.yml" "$SECRETS_DIR" "$KIZUNA_ENV" "$TARGET" "$KEEP" "$LOG" \
  "$DOKPLOY_PROJECT" "$DOKPLOY_ENVIRONMENT" "$(npm root -g)/@dokploy/cli/config.json" "$SOURCE" <<'PY'
import datetime, json, os, re, sys, time, urllib.parse, urllib.request
compose_file, secrets, env, target, keep, logfile, project, environment, dk_cfg, source = sys.argv[1:11]
if os.environ.get("DOKPLOY_URL") and os.environ.get("DOKPLOY_AUTH_TOKEN"):
    url, key = os.environ["DOKPLOY_URL"].rstrip("/"), os.environ["DOKPLOY_AUTH_TOKEN"]
else:
    cfg = json.load(open(dk_cfg)); url, key = cfg["url"].rstrip("/"), cfg["token"]
H = {"x-api-key": key, "content-type": "application/json", "accept": "application/json", "user-agent": "kizuna-deploy-scripts"}

def api(method, proc, body=None, query=None):
    q = ("?" + urllib.parse.urlencode(query)) if query else ""
    req = urllib.request.Request(f"{url}/api/{proc}{q}", method=method, headers=H,
                                 data=json.dumps(body).encode() if body is not None else None)
    with urllib.request.urlopen(req, timeout=60) as r:
        raw = r.read()
    try:
        return json.loads(raw, strict=False)
    except ValueError:
        return raw.decode(errors="replace")

def load(name):
    p = os.path.join(secrets, name)
    return dict(l.rstrip("\n").split("=", 1) for l in open(p) if "=" in l and not l.startswith("#"))

def say(msg):
    print(f"{datetime.datetime.now(datetime.timezone.utc):%H:%M:%S} {msg}", flush=True)

vault, db, authz, server = (load(f"{n}.env") for n in ("vault", "db", "authz", "server"))
started = int(time.time())
need = {
    "KIZUNA_ENV": env, "DRILL_SOURCE": source, "DRILL_TARGET": target, "DRILL_STARTED_AT": str(started),
    "OPENBAO_SEAL_KEY": vault["OPENBAO_SEAL_KEY"], "OPENBAO_SEAL_KEY_ID": vault["OPENBAO_SEAL_KEY_ID"],
    "KIZUNA_DB_APP_PASSWORD": db["KIZUNA_DB_APP_PASSWORD"],
    "SPICEDB_PRESHARED_KEY": authz["SPICEDB_PRESHARED_KEY"],
    "OPENBAO_ROLE_ID": server["OPENBAO_ROLE_ID"], "OPENBAO_SECRET_ID": server["OPENBAO_SECRET_ID"],
}
# Only the read-only credentials of the one copy the drill restores from.
if source == "local":
    storage = load("storage.env")
    need["PGBACKREST_REPO1_CIPHER_PASS"] = db["PGBACKREST_REPO1_CIPHER_PASS"]
    for k in ("S3_READER_ACCESS_KEY", "S3_READER_SECRET_KEY"):
        need[k] = storage[k]
else:
    backup = load("backup.env")
    need["PGBACKREST_REPO2_CIPHER_PASS"] = db["PGBACKREST_REPO2_CIPHER_PASS"]
    for k in ("R2_ACCOUNT_ID", "R2_READONLY_ACCESS_KEY_ID", "R2_READONLY_SECRET_ACCESS_KEY",
              "OFFSITE_CRYPT_PASSWORD", "OFFSITE_CRYPT_SALT"):
        need[k] = backup[k]
env_text = "".join(f"{k}={v}\n" for k, v in need.items())

# The Dokploy environment the live composes are in.
env_id = None
for p in api("GET", "project.all"):
    if p["name"] == project:
        for e in p.get("environments", []):
            if e["name"] == environment:
                env_id = e["environmentId"]
                if any(c["name"] == "kizuna-drill" for c in e.get("compose", []) or []):
                    sys.exit("error: a kizuna-drill compose already exists (an earlier drill wasn't cleaned up); delete it with its volumes first")
if not env_id:
    sys.exit(f"error: Dokploy environment {project}/{environment} not found")

app = f"kizuna-{env}-drill"
created = api("POST", "compose.create", {"name": "kizuna-drill", "appName": app, "environmentId": env_id,
                                         "composeType": "docker-compose", "sourceType": "raw",
                                         "composeFile": open(compose_file).read(),
                                         "description": f"THROWAWAY restore drill ({source}) {target}; delete with volumes"})
cid = (created.get("compose") or created).get("composeId") if isinstance(created, dict) else None
if not cid:
    sys.exit("error: compose.create returned no composeId")
# Dokploy appends a random suffix to the appName it is given; the containers
# carry the suffixed name, and the lookup by appType matches it exactly.
app = api("GET", "compose.one", query={"composeId": cid}).get("appName") or app
result, ok = None, False
try:
    api("POST", "compose.update", {"composeId": cid, "sourceType": "raw", "composeFile": open(compose_file).read()})
    api("POST", "compose.saveEnvironment", {"composeId": cid, "env": env_text, "createEnvFile": True})
    say(f"drill compose {app} created; deploying (source {source}, target {target})")
    api("POST", "compose.deploy", {"composeId": cid, "title": f"restore drill ({source}) {target}"})
    deadline = started + 75 * 60
    check_id = None
    while time.time() < deadline and result is None:
        time.sleep(20)
        cs = api("GET", "docker.getContainersByAppNameMatch", query={"appName": app, "appType": "docker-compose"})
        cs = cs if isinstance(cs, list) else []
        # A service that exited with an error ends the drill now (drill-check
        # would otherwise wait, never started, until the deadline).
        dead = [c for c in cs if "drill-check" not in c.get("name", "")
                and re.match(r"Exited \((?!0\))\d+\)", c.get("status", ""))]
        if dead:
            c = dead[0]
            say(f"{c.get('name')} failed: {c.get('status')}; its last log lines:")
            logs = api("GET", "compose.readLogs", query={"composeId": cid, "containerId": c.get("containerId"), "tail": 25})
            text = logs if isinstance(logs, str) else json.dumps(logs)
            for line in text.replace("\\n", "\n").splitlines():
                if not re.search(r"secret|password|token|key|cipher", line, re.I):
                    say("  " + line[:240])
            result = {"ok": False, "error": f"{c.get('name')} {c.get('status')}"}
            break
        if not check_id:
            for c in cs:
                if "drill-check" in c.get("name", ""):
                    check_id = c.get("containerId")
            if not check_id:
                say("waiting for drill-check to start (restore, WAL replay, OpenBao)")
                continue
        logs = api("GET", "compose.readLogs", query={"composeId": cid, "containerId": check_id, "tail": 200})
        text = logs if isinstance(logs, str) else json.dumps(logs)
        m = re.search(r"DRILL RESULT (\{[^\n]*?\})(?:\\n|\n|\"|$)", text)
        if m:
            raw = m.group(1).replace('\\"', '"')
            try:
                result = json.loads(raw)
            except ValueError:
                result = {"ok": False, "error": "unreadable result line"}
        else:
            say("drill-check running")
    if result is None:
        result = {"ok": False, "error": "no result within 75 minutes (read the drill containers' logs in Dokploy)"}
    ok = bool(result.get("ok"))
finally:
    wall = int(time.time()) - started
    if keep == "1":
        say(f"--keep: compose {app} left running; delete it (with volumes) when done")
    else:
        try:
            api("POST", "compose.delete", {"composeId": cid, "deleteVolumes": True})
            say(f"drill compose {app} deleted with its volumes")
        except Exception as e:  # noqa: BLE001
            say(f"WARNING: could not delete {app} ({e}); delete it in Dokploy with its volumes")

day = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M UTC")
detail = ", ".join(f"{k} {v}" for k, v in (result or {}).items() if k not in ("ok", "env", "source", "target"))
if not os.path.exists(logfile):
    with open(logfile, "w") as fh:
        fh.write("# Restore drills\n\n| When | Env | Source | Target | Result | Wall time | Details |\n|---|---|---|---|---|---|---|\n")
with open(logfile, "a") as fh:
    fh.write(f"| {day} | {env} | {source} | {target} | {'PASS' if ok else 'FAIL'} | {wall // 60} min {wall % 60} s | {detail} |\n")
say(f"{'PASS' if ok else 'FAIL'} in {wall // 60} min {wall % 60} s; recorded in deploy/drills/restore-drills.md")
sys.exit(0 if ok else 1)
PY
