"""The docs checks tokens.py --check runs: the shared document (doc_shared.py), every
identity part (doc_part.py) and the lint (doc_lint.py).

run(data) -> ({check: values compared}, [differences]). Before D11 one document held one
identity and the check compared 768 values; 14 of them were prose values that left the
shared document with the split (density values written inline in §4-§5, now `**D**`).
The total must stay at or above 768 − 14, so a lost table fails instead of passing quietly.
"""
import doc_lint
import doc_part
import doc_shared

BASELINE = 768
REMOVED_PROSE = 14


def run(data):
    counts, diffs = doc_shared.run(data)
    part_counts, part_diffs = doc_part.run()
    counts.update(part_counts)
    diffs += part_diffs
    lines, lint = doc_lint.run()
    counts["lint (lines read)"] = lines
    diffs += lint
    compared = sum(v for k, v in counts.items() if not k.startswith("lint"))
    if compared < BASELINE - REMOVED_PROSE:
        diffs.append(f"docs: {compared} values compared, fewer than {BASELINE} − {REMOVED_PROSE} (a table went missing?)")
    return counts, diffs
