"""Chaos tooling (slice 2.6): break things on purpose and check that Kizuna
keeps its promises. Dev and staging only; never against real people.

    python3 -I tools/chaos/chaos.py suite [--only NAME,…] [--report DIR] [--keep-logs]
    python3 -I tools/chaos/chaos.py proxy cut|restore|stall|clear [--name kizuna]
    python3 -I tools/chaos/chaos.py proxy latency --ms 200 [--jitter 50]

`suite` starts a throwaway stack (tools/chaos/stack.py), seeds it, runs every
scenario (tools/chaos/scenarios.py) under `loadgen soak`, and writes
report.json and report.md to --report (default target/chaos). It exits 0
only if every check of every scenario passed. Build first:
`cargo build --release -p kizuna-server -p kizuna-loadgen` (`just chaos`
does both).

`proxy` drives a running Toxiproxy (default http://127.0.0.1:8475, or
$TOXIPROXY_URL) by hand. To kill a task or drop a session by hand, use
`kizuna ops kill-task` and `kizuna ops kill-session` on a node with
`[server] chaos = true`.
"""

import argparse
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import scenarios  # noqa: E402
from stack import REPO, Stack  # noqa: E402
from toxiproxy import Toxiproxy  # noqa: E402

PEOPLE = scenarios.CONNECTIONS
WORKSPACE_SIZE = 10


def markdown(results, took):
    passed = sum(r.passed for r in results)
    lines = [f"## Chaos suite: {passed} of {len(results)} scenarios passed ({took:.0f} s)", "",
             "| Scenario | Result | Lost | Duplicated | Out of order | Reconnects | Retried |",
             "|---|---|---|---|---|---|---|"]
    for r in results:
        n = r.numbers
        lines.append(f"| {r.name}: {r.what} | {'✅ pass' if r.passed else '❌ FAIL'} "
                     f"| {n.get('lost', '?')} | {n.get('duplicated', '?')} "
                     f"| {n.get('out_of_order', '?')} | {n.get('reconnects', '?')} "
                     f"| {n.get('retried', '?')} |")
    for r in results:
        lines += ["", f"### {r.name}", ""]
        lines += [f"- {'✅' if ok else '❌'} {c}" for c, ok in r.checks]
        lines += ["", "```", *r.events, "```"]
    return "\n".join(lines) + "\n"


def suite(args):
    names = list(scenarios.SCENARIOS)
    if args.only:
        names = [n.strip() for n in args.only.split(",")]
        unknown = [n for n in names if n not in scenarios.SCENARIOS]
        if unknown:
            sys.exit(f"unknown scenario(s): {', '.join(unknown)}; known: {', '.join(scenarios.SCENARIOS)}")
    out = os.path.abspath(args.report)
    os.makedirs(out, exist_ok=True)
    results = []
    started = time.monotonic()
    with Stack(keep_logs=args.keep_logs) as stack:
        stack.seed(PEOPLE, WORKSPACE_SIZE)
        for name in names:
            print(f"▶ {name}", flush=True)
            try:
                result = scenarios.SCENARIOS[name](stack, out)
            except Exception as e:  # a scenario that breaks is a failure, not a crash
                result = scenarios.Result(name, "crashed")
                result.check(f"ran to the end ({e!r})", False)
                stack.failed = True
            results.append(result)
            print(f"  {'pass' if result.passed else 'FAIL'}", flush=True)
            for c, ok in result.checks:
                if not ok:
                    print(f"    ✗ {c}", flush=True)
            if not stack.server_alive():
                print("  the server died; stopping the suite", flush=True)
                break
        stack.failed |= not all(r.passed for r in results)
        logs = {k: v for k, v in stack.logs.items()}
    took = time.monotonic() - started
    with open(os.path.join(out, "report.json"), "w") as f:
        json.dump({"took_s": round(took, 1), "scenarios": [r.as_dict() for r in results],
                   "logs": logs if stack.failed or args.keep_logs else {}}, f, indent=2)
    with open(os.path.join(out, "report.md"), "w") as f:
        f.write(markdown(results, took))
    ok = results and all(r.passed for r in results) and len(results) == len(names)
    print(f"\n{'PASS' if ok else 'FAIL'}: report in {os.path.relpath(out, REPO)}/report.md"
          + ("" if ok else f"; logs in {stack.work}"))
    return 0 if ok else 1


def proxy(args):
    t = Toxiproxy(os.environ.get("TOXIPROXY_URL", "http://127.0.0.1:8475"))
    if args.action == "latency":
        t.latency(args.name, args.ms, args.jitter)
    else:
        getattr(t, args.action)(args.name)
    print(f"{args.action}: {args.name}")
    return 0


def main():
    p = argparse.ArgumentParser(prog="chaos", description=__doc__.split("\n\n")[0])
    sub = p.add_subparsers(dest="command", required=True)
    s = sub.add_parser("suite", help="run the chaos scenarios on a throwaway stack")
    s.add_argument("--only", help="comma-separated scenarios: " + ", ".join(scenarios.SCENARIOS))
    s.add_argument("--report", default=os.path.join(REPO, "target", "chaos"))
    s.add_argument("--keep-logs", action="store_true", help="keep the stack's logs even on pass")
    s.set_defaults(run=suite)
    x = sub.add_parser("proxy", help="break the Toxiproxy proxy by hand")
    x.add_argument("action", choices=["cut", "restore", "stall", "clear", "latency"])
    x.add_argument("--name", default="kizuna")
    x.add_argument("--ms", type=int, default=200)
    x.add_argument("--jitter", type=int, default=0)
    x.set_defaults(run=proxy)
    args = p.parse_args()
    sys.exit(args.run(args))


if __name__ == "__main__":
    main()
