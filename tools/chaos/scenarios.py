"""The chaos scenarios (slice 2.6): each breaks one thing under load and
checks the system's promises (docs/02 §8, the failure table).

Every scenario runs `loadgen soak` through the Toxiproxy proxy while it
breaks something. Soak's clients reconnect and catch up, and its delivery
ledger proves that nothing was lost, duplicated or reordered. Each scenario
then adds checks of its own: which sockets may drop, which task restarts,
which breaker opens and closes again.

A scenario returns a `Result`; `chaos.py suite` runs them in order on one
stack and writes the report.
"""

import json
import os
import time

from stack import PROXY


class Result:
    def __init__(self, name, what):
        self.name = name
        self.what = what
        self.checks = []  # (description, passed)
        self.events = []  # "12.3s  postgres stopped"
        self.numbers = {}
        self.started = time.monotonic()

    def event(self, text):
        self.events.append(f"{time.monotonic() - self.started:6.1f}s  {text}")

    def check(self, description, passed):
        self.checks.append((description, bool(passed)))

    @property
    def passed(self):
        return bool(self.checks) and all(ok for _, ok in self.checks)

    def as_dict(self):
        return {"name": self.name, "what": self.what, "passed": self.passed,
                "checks": [{"check": c, "passed": ok} for c, ok in self.checks],
                "numbers": self.numbers, "events": self.events}


# ── load ────────────────────────────────────────────────────────────────────

CONNECTIONS = 20
RATE = 10  # messages a second, in all
LOAD_FOR = 40  # seconds of sending
FAULT_AT = 10  # seconds into the load


def soak(stack, result, work):
    """Starts soak for this scenario; returns (process, report path)."""
    report = os.path.join(work, f"soak-{result.name}.json")
    proc = stack.soak(CONNECTIONS, RATE, LOAD_FOR, report)
    result.event(f"soak started: {CONNECTIONS} sessions, {RATE} messages/s for {LOAD_FOR}s")
    return proc, report


def finish(proc, report, result, reconnects, resumed=False):
    """Waits for soak and checks its ledger; `reconnects`: how many socket
    drops this fault may cause ('none', 'some', or 'all'); `resumed`: every
    reconnect must have been resumed (slice 2.4: the server kept the
    session and replayed what it missed), none resynced."""
    code = proc.wait(timeout=LOAD_FOR + 120)
    result.event(f"soak finished (exit {code})")
    try:
        with open(report) as f:
            r = json.load(f)
    except (OSError, ValueError) as e:
        result.check(f"soak wrote its report ({e})", False)
        return None
    # apps/loadgen/src/soak/report.rs: the run's findings (verdict, delivery,
    # counts…) flattened at the top, then `recovery`, `failures`, `passed`.
    v = r.get("verdict", {})
    rec = r.get("recovery", {})
    lost = v.get("lost")
    dup = v.get("duplicated")
    order = v.get("disagreeing")
    total = rec.get("reconnects", 0)
    result.numbers.update({
        "delivered": v.get("deliveries"), "expected": v.get("expected_deliveries"),
        "lost": lost, "duplicated": dup, "out_of_order": order,
        "seq_collisions": v.get("seq_collisions"), "unacknowledged": v.get("unacknowledged"),
        "reconnects": total, "sessions_reconnected": rec.get("sessions_reconnected"),
        "resumed": rec.get("resumed"), "resynced": rec.get("resynced"),
        "resynced_live": rec.get("resynced_live"), "reloads": rec.get("reloads"),
        "caught_up": rec.get("caught_up"),
        "retried": (rec.get("resent_after_reconnect") or 0) + (rec.get("retried_after_refusal") or 0),
        "longest_away_ms": rec.get("longest_away_ms"),
        "p99_ms": r.get("delivery", {}).get("p99_ms"),
    })
    for why in r.get("failures", []):
        result.event(f"soak: {why}")
    result.check("soak passed (exit 0)", code == 0)
    result.check("nothing lost", lost == 0)
    result.check("nothing duplicated", dup == 0)
    result.check("nothing out of order", order == 0)
    result.check("no seq collision, nothing unacknowledged delivered",
                 v.get("seq_collisions") == 0 and v.get("unacknowledged") == 0)
    if reconnects == "none":
        result.check("no socket dropped", total == 0)
    elif reconnects == "all":
        back = rec.get("sessions_reconnected", 0)
        result.check(f"every session reconnected ({back} of {CONNECTIONS})", back >= CONNECTIONS)
    else:
        result.check(f"the dropped sessions reconnected ({total} > 0)", total > 0)
    if resumed:
        back, resynced = rec.get("resumed", 0), rec.get("resynced", 0)
        result.check(f"every reconnect resumed ({back} of {total}; resynced {resynced})",
                     back == total > 0 and resynced == 0)
    return r


def breaker(stack, name):
    return next((b for b in stack.ops_tree()["breakers"] if b["name"] == name), None)


def tasks(stack):
    return {t["name"]: t for t in stack.ops_tree()["tasks"]}


def until(seconds, since, every=0.1):
    """Sleeps until `seconds` after `since` (monotonic)."""
    left = since + seconds - time.monotonic()
    if left > 0:
        time.sleep(left)


# ── scenarios ───────────────────────────────────────────────────────────────

def dependency_outage(stack, work, name, stop, start, outage=6, must_open=True):
    """Stops a dependency for `outage` seconds under load. Sends wait and
    retry, no socket drops, no task restarts, and its breaker is closed
    again at the end (kernel guarantee 2, docs/02 §8). `must_open`: the
    breaker must have opened (a dependency every send needs)."""
    result = Result(f"{name}-restart", f"{name} stopped for {outage} s under load")
    before = {n: t["restarts"] for n, t in tasks(stack).items()}
    opened = (breaker(stack, name) or {}).get("opened", 0)
    proc, report = soak(stack, result, work)
    t0 = time.monotonic()
    until(FAULT_AT, t0)
    stop()
    down = time.monotonic()
    result.event(f"{name} stopped")
    until(outage, down)
    start()
    result.event(f"{name} started")
    finish(proc, report, result, reconnects="none")
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline and not (
            stack.ready() and (breaker(stack, name) or {}).get("state") == "closed"):
        time.sleep(0.5)
    b = breaker(stack, name) or {}
    result.numbers["breaker_opened"] = b.get("opened", 0) - opened
    result.event(f"{name} breaker opened {b.get('opened', 0) - opened} times")
    if must_open:
        result.check(f"the {name} breaker opened", b.get("opened", 0) > opened)
    result.check(f"the {name} breaker closed again", b.get("state") == "closed")
    result.check("the server is ready again", stack.ready())
    after = tasks(stack)
    restarted = [n for n, t in after.items() if t["restarts"] != before.get(n, 0)]
    result.check(f"no task restarted ({', '.join(restarted) or 'none'})", not restarted)
    result.check("the server kept running", stack.server_alive())
    return result


def postgres_restart(stack, work):
    # 10 s: with Postgres gone, each health probe waits out its 1 s call
    # timeout (the pool keeps trying to connect), and probes run 1 s apart,
    # so the three failures that open the breaker take about 6 s.
    return dependency_outage(stack, work, "postgres", stack.postgres_stop, stack.postgres_start,
                             outage=10)


def spicedb_restart(stack, work):
    # Sends need no SpiceDB call: permission decisions are cached and kept
    # fresh by Watch (ADR 028), so they go on, and its breaker opens only if
    # something asks (counted in the report, not required).
    return dependency_outage(stack, work, "spicedb", stack.spicedb_stop, stack.spicedb_start,
                             must_open=False)


def task_kill(stack, work):
    """Kills every long-lived task in turn under load. Each is restarted on
    its own; no socket drops; nothing is lost (kernel guarantee 1)."""
    result = Result("task-kill", "every long-lived task killed in turn under load")
    before = tasks(stack)
    proc, report = soak(stack, result, work)
    t0 = time.monotonic()
    until(FAULT_AT, t0)
    killed = []
    for name in before:
        if stack.kill_task(name):
            killed.append(name)
            result.event(f"killed {name}")
        time.sleep(1.5)
    finish(proc, report, result, reconnects="none")
    after = tasks(stack)
    for name in killed:
        t = after[name]
        result.check(f"{name} restarted and runs", t["state"] == "running"
                     and t["restarts"] == before[name]["restarts"] + 1)
    result.check(f"every task was killed ({len(killed)} of {len(before)})",
                 killed and len(killed) == len(before))
    result.check("the server kept running", stack.server_alive())
    return result


def session_kill(stack, work):
    """Drops a quarter of the sessions with no close frame, as crashed
    session tasks would. They reconnect and are resumed; the rest never
    notice."""
    result = Result("session-kill", "a quarter of the sessions dropped under load")
    proc, report = soak(stack, result, work)
    t0 = time.monotonic()
    until(FAULT_AT, t0)
    sessions = stack.sessions()
    victims = sessions[: max(1, len(sessions) // 4)]
    dropped = sum(stack.kill_session(s["id"]) for s in victims)
    result.event(f"dropped {dropped} of {len(sessions)} sessions")
    result.numbers["dropped"] = dropped
    finish(proc, report, result, reconnects="some", resumed=True)
    result.check(f"{len(victims)} sessions were dropped", dropped == len(victims) > 0)
    result.check("the server kept running", stack.server_alive())
    return result


def network_cut(stack, work, cut_for=5):
    """Cuts the network between clients and server for 5 s: every
    connection resets and new ones are refused. Every session reconnects
    and is resumed (well within the server's 60 s); nothing is lost."""
    result = Result("network-cut", f"the network cut for {cut_for} s under load")
    proc, report = soak(stack, result, work)
    t0 = time.monotonic()
    until(FAULT_AT, t0)
    stack.toxiproxy.cut(PROXY)
    result.event("network cut")
    until(FAULT_AT + cut_for, t0)
    stack.toxiproxy.restore(PROXY)
    result.event("network back")
    finish(proc, report, result, reconnects="all", resumed=True)
    result.check("the server kept running", stack.server_alive())
    return result


def latency(stack, work, ms=200, jitter=50, lasting=20):
    """Adds 200 ± 50 ms each way for 20 s: slow, but nothing drops or is lost."""
    result = Result("latency", f"{ms} ± {jitter} ms each way for {lasting} s under load")
    proc, report = soak(stack, result, work)
    t0 = time.monotonic()
    until(FAULT_AT, t0)
    stack.toxiproxy.latency(PROXY, ms, jitter)
    result.event(f"latency {ms} ± {jitter} ms")
    until(FAULT_AT + lasting, t0)
    stack.toxiproxy.clear(PROXY)
    result.event("latency removed")
    finish(proc, report, result, reconnects="none")
    result.check("the server kept running", stack.server_alive())
    return result


SCENARIOS = {
    "postgres-restart": postgres_restart,
    "spicedb-restart": spicedb_restart,
    "task-kill": task_kill,
    "session-kill": session_kill,
    "network-cut": network_cut,
    "latency": latency,
}
