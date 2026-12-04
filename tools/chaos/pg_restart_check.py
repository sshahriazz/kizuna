"""Slice 2.1's done-check: a Postgres restart drops no sockets.

`just chaos-pg-restart` (it builds `kizuna` first). It starts a throwaway
Postgres in a temporary directory (never your own database), runs
`kizuna serve` against it on spare ports, holds ONE keep-alive HTTP socket to
it (GET /livez every 100 ms, never reconnecting), stops Postgres for 6 s,
starts it again, and records /readyz and the ops tree throughout.

It passes when the kept socket answered every request, the Postgres breaker
opened and closed again, no task restarted, the server kept running, and
/readyz is 200 at the end. Exit 0 on pass, 1 on fail.

Postgres binaries: $PG_BIN, else `pg_config --bindir`, else Postgres.app.
Everything else comes from `config/kizuna.dev.toml` (dev mode).
"""

import http.client
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time

PG_PORT = int(os.environ.get("CHAOS_PG_PORT", "15432"))
HTTP_PORT = int(os.environ.get("CHAOS_HTTP_PORT", "17400"))
ADMIN_PORT = int(os.environ.get("CHAOS_ADMIN_PORT", "17401"))
OUTAGE_AT, OUTAGE_FOR, RUN_FOR = 3.0, 6.0, 17.0


def pg_bin():
    if os.environ.get("PG_BIN"):
        return os.environ["PG_BIN"]
    if shutil.which("pg_config"):
        out = subprocess.run(["pg_config", "--bindir"], capture_output=True, text=True)
        if out.returncode == 0:
            return out.stdout.strip()
    app = "/Applications/Postgres.app/Contents/Versions/latest/bin"
    if os.path.isdir(app):
        return app
    sys.exit("no Postgres binaries: set PG_BIN to the directory holding pg_ctl and initdb")


def get(port, path, conn=None):
    c = conn or http.client.HTTPConnection("127.0.0.1", port, timeout=2)
    c.request("GET", path)
    r = c.getresponse()
    body = r.read()
    if conn is None:
        c.close()
    return r.status, body


def main():
    repo = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
    kizuna = os.path.join(repo, "target", "debug", "kizuna")
    if not os.path.exists(kizuna):
        sys.exit("build it first: cargo build -p kizuna-server")
    bindir = pg_bin()
    pg_ctl = os.path.join(bindir, "pg_ctl")
    # Short path: Unix sockets are off anyway, but keep logs readable.
    work = tempfile.mkdtemp(prefix="kizuna-chaos-")
    data = os.path.join(work, "data")
    pg_log = os.path.join(work, "postgres.log")
    pg_opts = f"-p {PG_PORT} -c unix_socket_directories='' -c listen_addresses=127.0.0.1"

    def pg(*args):
        subprocess.run([pg_ctl, "-D", data, *args], check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    subprocess.run([os.path.join(bindir, "initdb"), "-D", data, "-U", "kizuna",
                    "--auth=trust", "-E", "UTF8"], check=True, stdout=subprocess.DEVNULL)
    pg("-o", pg_opts, "-l", pg_log, "-w", "start")

    env = dict(os.environ)
    env["KIZUNA__POSTGRES__URL"] = (
        f"postgres://kizuna@127.0.0.1:{PG_PORT}/postgres?sslmode=disable")
    env["KIZUNA__SERVER__LISTEN"] = f"127.0.0.1:{HTTP_PORT}"
    env["KIZUNA__SERVER__ADMIN_LISTEN"] = f"127.0.0.1:{ADMIN_PORT}"
    server_log = open(os.path.join(work, "kizuna.log"), "w")
    server = subprocess.Popen([kizuna, "serve"], cwd=repo, env=env,
                              stdout=server_log, stderr=server_log)
    ok = False
    try:
        for _ in range(120):
            try:
                if get(HTTP_PORT, "/livez")[0] == 200:
                    break
            except OSError:
                pass
            if server.poll() is not None:
                sys.exit(f"kizuna serve exited; see {server_log.name}")
            time.sleep(0.25)
        time.sleep(2)  # the first probe round

        keep = http.client.HTTPConnection("127.0.0.1", HTTP_PORT, timeout=2)
        keep.auto_open = 0  # never reconnect silently: a dropped socket raises
        keep.connect()
        sock = keep.sock

        start = time.monotonic()
        events, last = [], None
        answered = failed = 0
        stopped = restarted = seen_open = False
        ready, pg_breaker, task = None, None, None
        while time.monotonic() - start < RUN_FOR:
            t = time.monotonic() - start
            if not stopped and t > OUTAGE_AT:
                pg("-m", "fast", "-w", "stop")
                events.append(f"{t:5.1f}s  postgres stopped")
                stopped = True
            if stopped and not restarted and t > OUTAGE_AT + OUTAGE_FOR:
                pg("-o", pg_opts, "-l", pg_log, "-w", "start")
                events.append(f"{t:5.1f}s  postgres started")
                restarted = True
            try:
                status, _ = get(HTTP_PORT, "/livez", keep)
                answered += status == 200
                failed += status != 200
            except Exception as e:  # the kept socket failed
                failed += 1
                events.append(f"{t:5.1f}s  KEPT SOCKET FAILED: {e!r}")
                break
            ready = get(HTTP_PORT, "/readyz")[0]
            tree = json.loads(get(ADMIN_PORT, "/opsz")[1])
            pg_breaker = next(b for b in tree["breakers"] if b["name"] == "postgres")
            task = next(x for x in tree["tasks"] if x["name"] == "health.probes")
            seen_open |= pg_breaker["state"] == "open"
            now = (ready, pg_breaker["state"], task["state"], task["restarts"])
            if now != last:
                events.append(
                    f"{t:5.1f}s  readyz {ready}  postgres breaker {pg_breaker['state']:<9}"
                    f" health.probes {task['state']} (restarts {task['restarts']})")
                last = now
            time.sleep(0.1)

        for e in events:
            print(e)
        same_socket = keep.sock is not None and keep.sock is sock
        alive = server.poll() is None
        print(f"\nthe one kept socket: {answered} answered, {failed} failed;"
              f" same socket throughout: {same_socket}")
        if pg_breaker and task:
            print(f"postgres breaker opened {pg_breaker['opened']}x, now {pg_breaker['state']};"
                  f" health.probes restarts {task['restarts']}; server running: {alive}")
        ok = (failed == 0 and same_socket and seen_open and pg_breaker is not None
              and pg_breaker["state"] == "closed" and task["restarts"] == 0 and alive
              and ready == 200)
        print("PASS" if ok else f"FAIL (logs in {work})")
    finally:
        server.terminate()
        try:
            server.wait(timeout=15)
        except subprocess.TimeoutExpired:
            server.kill()
        subprocess.run([pg_ctl, "-D", data, "-m", "fast", "-w", "stop"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if ok:
            shutil.rmtree(work, ignore_errors=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
