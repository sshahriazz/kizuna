"""A throwaway Kizuna stack for chaos scenarios (slice 2.6).

Everything runs on this machine, on loopback ports of its own, from a
temporary directory, and stops at the end:

- Postgres: a fresh cluster (`initdb`, trust auth). It holds the server's
  database and SpiceDB's, and can be stopped and started under the server.
- SpiceDB on that Postgres, not in memory. A restart keeps its data, and it
  sends the Watch checkpoints the server's permission cache relies on.
- OpenBao in dev mode, with Transit and an AppRole
  (`tools/loadgen/openbao-dev.sh`).
- Toxiproxy, with the proxy `kizuna` between the clients and the server.
- `kizuna serve` (release build), configured by `config/kizuna.loadgen.toml`
  plus overrides for these ports, with `[server] chaos = true`.

Every credential is made up for the run and exists only in the processes'
environment. Nothing here touches a shared environment.

Binaries: Postgres from $PG_BIN, else `pg_config --bindir`, else
Postgres.app; `spicedb`, `bao` and `toxiproxy-server` on PATH.
"""

import http.client
import json
import os
import secrets
import shutil
import subprocess
import tempfile
import time

from toxiproxy import Toxiproxy

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
PG_PORT = 15442
SPICEDB_PORT = 50071
BAO_PORT = 8220
SERVER_PORT = 7460
ADMIN_PORT = 7461
TOXIPROXY_API_PORT = 8475
PROXY_PORT = 7470
PROXY = "kizuna"


def pg_bin():
    """The directory holding Postgres's `pg_ctl`, `initdb` and `createdb`."""
    if os.environ.get("PG_BIN"):
        return os.environ["PG_BIN"]
    if shutil.which("pg_config"):
        out = subprocess.run(["pg_config", "--bindir"], capture_output=True, text=True)
        if out.returncode == 0:
            return out.stdout.strip()
    app = "/Applications/Postgres.app/Contents/Versions/latest/bin"
    if os.path.isdir(app):
        return app
    raise SystemExit("no Postgres binaries: set PG_BIN to the directory holding pg_ctl and initdb")


def http_get(port, path, timeout=2):
    """(status, body) of GET http://127.0.0.1:port/path."""
    c = http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
    try:
        c.request("GET", path)
        r = c.getresponse()
        return r.status, r.read()
    finally:
        c.close()


def http_post(port, path, timeout=5):
    c = http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
    try:
        c.request("POST", path)
        r = c.getresponse()
        r.read()
        return r.status
    finally:
        c.close()


def wait_for(what, check, seconds=30, every=0.2):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        try:
            if check():
                return
        except OSError:
            pass
        time.sleep(every)
    raise RuntimeError(f"timed out waiting for {what}")


class Stack:
    """The stack; `with Stack() as s:` starts it and always stops it."""

    def __init__(self, keep_logs=False):
        self.work = tempfile.mkdtemp(prefix="kizuna-chaos-")
        self.keep_logs = keep_logs
        self.bindir = pg_bin()
        self.procs = {}
        self.logs = {}
        self.failed = False
        self.env = dict(os.environ)
        self.toxiproxy = Toxiproxy(f"http://127.0.0.1:{TOXIPROXY_API_PORT}")
        self.database_url = f"postgres://kizuna@127.0.0.1:{PG_PORT}/kizuna_chaos?sslmode=disable"
        self.spicedb_url = f"postgres://kizuna@127.0.0.1:{PG_PORT}/spicedb?sslmode=disable"
        self.server = f"http://127.0.0.1:{SERVER_PORT}"
        self.proxied = f"http://127.0.0.1:{PROXY_PORT}"
        # Session tokens: kept in the throwaway directory, never the repo.
        self.population = os.path.join(self.work, "population.json")

    # ── processes ─────────────────────────────────────────────────────────

    def _spawn(self, name, args, env=None):
        log = open(os.path.join(self.work, f"{name}.log"), "a")
        self.logs[name] = log.name
        self.procs[name] = subprocess.Popen(args, cwd=REPO, env=env or self.env,
                                            stdout=log, stderr=log)
        return self.procs[name]

    def _stop(self, name, grace=15, crash=False):
        p = self.procs.pop(name, None)
        if p is None or p.poll() is not None:
            return
        if crash:
            p.kill()
            p.wait()
            return
        p.terminate()
        try:
            p.wait(timeout=grace)
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()

    def _run(self, args, env=None, what=None):
        out = subprocess.run(args, cwd=REPO, env=env or self.env, capture_output=True, text=True)
        if out.returncode != 0:
            raise RuntimeError(f"{what or args[0]} failed ({out.returncode}): {out.stderr[-2000:]}")
        return out.stdout

    def log_of(self, name):
        return self.logs.get(name)

    # ── Postgres ──────────────────────────────────────────────────────────

    def _pg_ctl(self, *args):
        subprocess.run([os.path.join(self.bindir, "pg_ctl"), "-D", os.path.join(self.work, "pg"),
                        *args], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def postgres_start(self):
        # track_commit_timestamp: SpiceDB's Watch needs it (as SpiceDB's own
        # Postgres on Dokploy has it, deploy/dokploy/kizuna-authz.compose.yml).
        opts = (f"-p {PG_PORT} -c unix_socket_directories='' -c listen_addresses=127.0.0.1"
                " -c track_commit_timestamp=on")
        self._pg_ctl("-o", opts, "-l", os.path.join(self.work, "postgres.log"), "-w", "start")

    def postgres_stop(self):
        self._pg_ctl("-m", "fast", "-w", "stop")

    # ── SpiceDB ───────────────────────────────────────────────────────────

    def spicedb_start(self):
        self._spawn("spicedb", [
            "spicedb", "serve", "--grpc-preshared-key", self.env["LOADGEN_SPICEDB_KEY"],
            "--datastore-engine", "postgres", "--datastore-conn-uri", self.spicedb_url,
            "--dispatch-cluster-enabled=false", "--http-enabled=false",
            "--grpc-addr", f"127.0.0.1:{SPICEDB_PORT}", "--metrics-enabled=false",
            "--telemetry-endpoint="])

    def spicedb_stop(self):
        """Kills SpiceDB at once, as a crash: stopped gracefully it serves
        on for seconds while it drains."""
        self._stop("spicedb", crash=True)

    # ── the server ────────────────────────────────────────────────────────

    def server_start(self):
        self._spawn("kizuna", [os.path.join(REPO, "target", "release", "kizuna"), "serve"])
        wait_for("kizuna /livez", lambda: http_get(SERVER_PORT, "/livez")[0] == 200, 60)

    def server_alive(self):
        p = self.procs.get("kizuna")
        return p is not None and p.poll() is None

    def ready(self):
        """Whether /readyz says ready (every required dependency answering)."""
        try:
            return http_get(SERVER_PORT, "/readyz")[0] == 200
        except OSError:
            return False

    def ops_tree(self):
        return json.loads(http_get(ADMIN_PORT, "/opsz")[1])

    def sessions(self):
        return json.loads(http_get(ADMIN_PORT, "/opsz/sessions")[1])

    def kill_task(self, name):
        return http_post(ADMIN_PORT, f"/opsz/tasks/{name}/kill") == 204

    def kill_session(self, session_id):
        return http_post(ADMIN_PORT, f"/opsz/sessions/{session_id}/kill") == 204

    # ── loadgen ───────────────────────────────────────────────────────────

    def loadgen(self, *args):
        return [os.path.join(REPO, "target", "release", "loadgen"), *args]

    def seed(self, people, workspace_size):
        self._run(self.loadgen("seed", "--database-url", self.database_url, "--people",
                               str(people), "--workspace-size", str(workspace_size),
                               "--out", self.population),
                  what="loadgen seed")

    def soak(self, connections, rate, duration, report, settle=10):
        """Starts `loadgen soak` through the proxy; returns its process."""
        return self._spawn("soak", self.loadgen(
            "soak", "--server", self.proxied, "--population", self.population,
            # Memory and CPU straight from the process, not through the proxy.
            "--server-pid", str(self.procs["kizuna"].pid), "--connections", str(connections),
            "--rate", str(rate), "--duration", str(duration), "--settle", str(settle),
            "--json", report))

    # ── the whole stack ───────────────────────────────────────────────────

    def start(self):
        for tool in ("spicedb", "bao", "toxiproxy-server"):
            if not shutil.which(tool):
                raise SystemExit(f"chaos: needs `{tool}` on PATH (brew install"
                                 f" {'authzed/tap/spicedb' if tool == 'spicedb' else tool.split('-')[0]})")
        for binary in ("kizuna", "loadgen"):
            if not os.path.exists(os.path.join(REPO, "target", "release", binary)):
                raise SystemExit("build first: cargo build --release -p kizuna-server -p kizuna-loadgen")
        # Made up for this run; never printed.
        self.env["LOADGEN_SPICEDB_KEY"] = secrets.token_hex(16)
        self.env["LOADGEN_UNUSED"] = "unused"
        root = secrets.token_hex(16)

        subprocess.run([os.path.join(self.bindir, "initdb"), "-D", os.path.join(self.work, "pg"),
                        "-U", "kizuna", "--auth=trust", "-E", "UTF8"],
                       check=True, stdout=subprocess.DEVNULL)
        self.postgres_start()
        self._run([os.path.join(self.bindir, "createdb"), "-h", "127.0.0.1", "-p", str(PG_PORT),
                   "-U", "kizuna", "spicedb"], what="createdb spicedb")
        self._run(["spicedb", "datastore", "migrate", "head", "--datastore-engine", "postgres",
                   "--datastore-conn-uri", self.spicedb_url], what="spicedb migrate")
        self.spicedb_start()

        self._spawn("openbao", ["bao", "server", "-dev", f"-dev-root-token-id={root}",
                                f"-dev-listen-address=127.0.0.1:{BAO_PORT}"])
        bao_env = dict(self.env, BAO_ADDR=f"http://127.0.0.1:{BAO_PORT}", BAO_TOKEN=root)
        creds = self._run([os.path.join(REPO, "tools", "loadgen", "openbao-dev.sh")],
                          env=bao_env, what="openbao-dev.sh")
        for line in creds.splitlines():
            key, _, value = line.partition("=")
            if key in ("OPENBAO_ROLE_ID", "OPENBAO_SECRET_ID"):
                self.env[key] = value

        self._spawn("toxiproxy", ["toxiproxy-server", "-host", "127.0.0.1",
                                  "-port", str(TOXIPROXY_API_PORT)])
        wait_for("toxiproxy", self.toxiproxy.up, 15)
        self.toxiproxy.create(PROXY, f"127.0.0.1:{PROXY_PORT}", f"127.0.0.1:{SERVER_PORT}")

        self.env.update({
            "KIZUNA_CONFIG": "config/kizuna.loadgen.toml",
            "KIZUNA__POSTGRES__URL": self.database_url,
            "KIZUNA__POSTGRES__MIGRATOR_USER": "kizuna",
            "KIZUNA__SERVER__LISTEN": f"127.0.0.1:{SERVER_PORT}",
            "KIZUNA__SERVER__ADMIN_LISTEN": f"127.0.0.1:{ADMIN_PORT}",
            "KIZUNA__SERVER__CHAOS": "true",
            "KIZUNA__SPICEDB__ENDPOINT": f"http://127.0.0.1:{SPICEDB_PORT}",
            "KIZUNA__OPENBAO__URL": f"http://127.0.0.1:{BAO_PORT}",
        })
        self._run(self.loadgen("prepare-db", "--database-url", self.database_url),
                  what="loadgen prepare-db")
        self._run([os.path.join(REPO, "target", "release", "kizuna"), "migrate"],
                  what="kizuna migrate")
        self.server_start()
        return self

    def stop(self):
        for name in ("soak", "kizuna", "toxiproxy", "openbao", "spicedb"):
            self._stop(name)
        try:
            self.postgres_stop()
        except subprocess.CalledProcessError:
            pass
        if not (self.keep_logs or self.failed):
            shutil.rmtree(self.work, ignore_errors=True)

    def __enter__(self):
        try:
            return self.start()
        except BaseException:
            self.failed = True
            self.stop()
            raise

    def __exit__(self, *exc):
        self.failed = self.failed or exc[0] is not None
        self.stop()
