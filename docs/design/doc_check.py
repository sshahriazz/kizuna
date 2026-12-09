"""The docs checks tokens.py --check runs: the shared document (doc_shared.py), every
identity part (doc_part.py) and the lint (doc_lint.py).

run(data) -> ({check: values compared}, [differences]). Every check has a floor, MINIMUMS:
the values it compared when D11 was reviewed. A check that compares fewer has lost a row
or a table, and fails instead of passing quietly (doc_shared's "complete" check also names
every space, size and layout token whose value went missing). Raise a floor when a table
grows; lower it only in the change that removes rows on purpose.
"""
import doc_lint
import doc_part
import doc_shared

MINIMUMS = {
    "identities": 21, "palette": 100, "names": 269, "type": 14, "geometry": 224, "layout": 18, "complete": 105,
    "density": 40, "depth": 6, "motion": 31, "icons": 455, "emoji": 8, "variants": 19,
    "part matsuri": 883, "part washi": 883, "part sumi": 883,
}
# A filled part compares its value tables, far more than a slot: a slot's floor applies until its task fills it.


def floor_problems(counts):
    out = []
    for name, least in MINIMUMS.items():
        got = counts.get(name, 0)
        if got < least:
            out.append(f"docs: the {name} check compared {got} values, fewer than its floor {least} "
                       f"(a row or table went missing?)")
    return out


def run(data):
    counts, diffs = doc_shared.run(data)
    part_counts, part_diffs = doc_part.run()
    counts.update(part_counts)
    diffs += part_diffs
    lines, lint = doc_lint.run(data)
    counts["lint (lines read)"] = lines
    diffs += lint
    diffs += floor_problems(counts)
    return counts, diffs


def floor():
    return sum(MINIMUMS.values())
