"""The emoji asset folder's offline check (`kit_emoji.py --check`), and what the build and the
check share: no network, no cache, only client/ui-kit/assets/emoji/.

What the check proves:
- every file the manifest lists is there with its SHA-256, and no other file is (rest.tsv and
  the manifest itself aside);
- the snapshots (sources/) are the bytes the manifest recorded when they were fetched;
- the font is the pinned source's bytes;
- each lottie/<bare>.json.gz is gzip without a timestamp whose content hashes to the SHA-256
  of the file fetched from its URL, and the set is exactly the table's animated emoji;
- `art_digest` is the digest of the font and the animations, and rest.tsv was made from it:
  its keys are animations, each rest frame lies inside its animation's frames, and its rows
  are the ones the rest-frame tool wrote (their SHA-256 is its `# rows` line; the kit's
  `noto` tests pick a sample's frames again);
- NOTICE-animations.txt is the attribution and the committed CC BY 4.0 text.
Whether the table and notices are what the pinned sources give needs them: `--check --sources`.
"""
import gzip
import hashlib
import json
import os
import xml.etree.ElementTree as ET

import emoji_font

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "client", "ui-kit", "assets", "emoji")
NOT_LISTED = ("manifest.json", "rest.tsv")

ANIMATIONS_NOTICE = (
    "Animated emoji by Google, from Noto Emoji (googlefonts.github.io/noto-emoji-animation), "
    "licensed under Creative Commons Attribution 4.0 International "
    "(creativecommons.org/licenses/by/4.0). Modified: Kizuna re-renders the animations as "
    "sprite frames at the sizes it shows. Provided as is, without warranties; see section 5 "
    "of the licence."
)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def hexseq(seq):
    return "_".join(f"{c:x}" for c in seq)


def bare(seq):
    return "_".join(f"{c:x}" for c in seq if c != 0xFE0F)


def names(cldr, derived):
    """-> ({emoji: name}, {emoji: [keywords]}) from CLDR, keyed without VS16."""
    tts, keywords = {}, {}
    for data in (cldr, derived):
        for a in ET.fromstring(data).iter("annotation"):
            key = a.get("cp").replace("️", "")
            if a.get("type") == "tts":
                tts[key] = a.text.strip()
            else:
                keywords[key] = [k.strip() for k in a.text.split("|") if k.strip()]
    return tts, keywords


def animated_set(api):
    """Every animated sequence, as `_`-joined hex without VS16 (Noto's file names vary)."""
    return {
        "_".join(p for p in icon["codepoint"].split("_") if p != "fe0f"): icon["codepoint"]
        for icon in json.loads(api)["icons"]
    }


def font_copyright(data):
    """The font's copyright line (name ID 0), for its notice."""
    t = emoji_font.tables(data)
    if "name" not in t:
        return ""
    at = t["name"][0]
    count, strings = emoji_font.u16(data, at + 2), at + emoji_font.u16(data, at + 4)
    for i in range(count):
        rec = at + 6 + i * 12
        platform, _, _, name_id, length, offset = (
            emoji_font.u16(data, rec + k) for k in range(0, 12, 2)
        )
        if name_id == 0 and platform == 3:
            return data[strings + offset:strings + offset + length].decode("utf-16-be")
    return ""


def animations_notice(cc):
    return f"Noto Animated Emoji\n\n{ANIMATIONS_NOTICE}\n\n{cc.decode('utf-8')}".encode()


def art_digest(font_sha, animations):
    """One digest of the art the rest frames are picked from: the font and every animation."""
    lines = [f"font {font_sha}"] + [f"{k} {animations[k]['sha256']}" for k in sorted(animations)]
    return sha("\n".join(lines).encode())


def table_rows(table_bytes):
    """-> [(seq, animated)] of every E and V line."""
    rows = []
    for line in table_bytes.decode("utf-8").splitlines():
        f = line.split("\t")
        if f[0] in ("E", "V"):
            rows.append(([int(c, 16) for c in f[1].split("_")], f[-1] == "1"))
    return rows


def table_sequences(table_bytes):
    return [seq for seq, _ in table_rows(table_bytes)]


def manifest():
    path = os.path.join(OUT, "manifest.json")
    if not os.path.exists(path):
        return {}
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def listed_files(overrides=None):
    """-> {name: SHA-256} of every file the manifest lists: the folder's, with `overrides`
    (name -> bytes about to be written) in place of what is on disk."""
    overrides = overrides or {}
    names = {n for n in overrides if not n.startswith("lottie/")}
    for here, dirs, files in os.walk(OUT):
        dirs[:] = [d for d in dirs if not d.startswith(".")]
        for f in files:
            if f.startswith("."):
                continue  # .DS_Store and the like: the system's, not the folder's
            name = os.path.relpath(os.path.join(here, f), OUT).replace(os.sep, "/")
            if name not in NOT_LISTED and not name.startswith("lottie/"):
                names.add(name)
    out = {}
    for name in sorted(names):
        data = overrides.get(name)
        if data is None:
            data = open(os.path.join(OUT, name), "rb").read()
        out[name] = sha(data)
    return out


def manifest_bytes(m, overrides=None):
    m = dict(m, files=listed_files(overrides))
    return (json.dumps(m, indent=2, sort_keys=True) + "\n").encode()


def write_manifest(m):
    with open(os.path.join(OUT, "manifest.json"), "wb") as f:
        f.write(manifest_bytes(m))


def compare(files, m):
    """What `--sources` found stale: files that differ from what the build would write."""
    stale = []
    for name, data in sorted(files.items()):
        path = os.path.join(OUT, name)
        if not os.path.exists(path) or open(path, "rb").read() != data:
            stale.append(f"{name} isn't what the sources give; run docs/design/kit_emoji.py")
    current = open(os.path.join(OUT, "manifest.json"), "rb").read()
    if not stale and current != manifest_bytes(m, files):
        stale.append("manifest.json isn't what the sources give; run docs/design/kit_emoji.py")
    return stale


def read(name):
    path = os.path.join(OUT, name)
    return open(path, "rb").read() if os.path.exists(path) else None


def check():
    """-> problems found in the folder, offline (an empty list when it is whole)."""
    m = manifest()
    if not m:
        return ["manifest.json is missing"]
    problems = []
    listed = m.get("files", {})
    present = listed_files()
    for name in sorted(set(listed) | set(present)):
        if name not in present:
            problems.append(f"{name} is listed but missing")
        elif name not in listed:
            problems.append(f"{name} isn't in the manifest")
        elif present[name] != listed[name]:
            problems.append(f"{name}'s SHA-256 isn't the manifest's")
    for name, entry in m.get("snapshots", {}).items():
        data = read(f"sources/{name}")
        if data is None or sha(data) != entry["sha256"]:
            problems.append(f"sources/{name} isn't the snapshot fetched {entry.get('fetched')}")
    font = read("Noto-COLRv1.ttf")
    if font is None or sha(font) != m["sources"]["font"]["sha256"]:
        problems.append("Noto-COLRv1.ttf isn't the pinned font")
    frames = {}
    animations = m.get("animations", {}).get("files", {})
    lottie_dir = os.path.join(OUT, "lottie")
    on_disk = (
        {f[: -len(".json.gz")] for f in os.listdir(lottie_dir) if not f.startswith(".")}
        if os.path.isdir(lottie_dir)
        else set()
    )
    if on_disk != set(animations):
        problems.append(f"lottie/ holds {len(on_disk)} files, the manifest {len(animations)}")
    for key in sorted(on_disk & set(animations)):
        packed = read(f"lottie/{key}.json.gz")
        if packed[4:8] != b"\0\0\0\0":
            problems.append(f"lottie/{key}.json.gz has a timestamp")
        raw = gzip.decompress(packed)
        if sha(raw) != animations[key]["sha256"]:
            problems.append(f"lottie/{key}.json.gz isn't the file fetched from its URL")
            continue
        doc = json.loads(raw)
        frames[key] = (float(doc["ip"]), float(doc["op"]))
    if m.get("animations", {}).get("used") != len(animations):
        problems.append("the manifest's count of animations is wrong")
    digest = art_digest(m["sources"]["font"]["sha256"], animations)
    if m.get("art_digest") != digest:
        problems.append("art_digest isn't the digest of the font and the animations")
    problems += check_rest(digest, frames)
    table_bytes = read("table.tsv") or b""
    animated = {bare(seq) for seq, anim in table_rows(table_bytes) if anim}
    if animated != set(animations):
        problems.append(f"the table animates {len(animated)} emoji, lottie/ has {len(animations)}")
    cc = read("sources/cc-by-4.0.txt")
    if cc is None or read("NOTICE-animations.txt") != animations_notice(cc):
        problems.append("NOTICE-animations.txt isn't the attribution and the committed CC BY 4.0 text")
    return problems


def check_rest(digest, frames):
    """rest.tsv was made from this art, its rows are the tool's, and every rest frame is one of
    its animation's."""
    text = (read("rest.tsv") or b"").decode("utf-8")
    problems = []
    if f"# art {digest}" not in text.splitlines():
        problems.append("rest.tsv wasn't made from this art: run the rest-frame tool (rest_tool.rs)")
    rows = "".join(l for l in text.splitlines(keepends=True) if not l.startswith("#"))
    if f"# rows {sha(rows.encode())}" not in text.splitlines():
        problems.append("rest.tsv's rows aren't the ones the rest-frame tool wrote (rest_tool.rs)")
    for line in text.splitlines():
        if line.startswith("#") or not line.strip():
            continue
        key, frame = line.split("\t")
        if key not in frames:
            problems.append(f"rest.tsv: {key} has no animation")
        elif not frames[key][0] <= float(frame) < frames[key][1]:
            problems.append(f"rest.tsv: {key}'s rest frame {frame} is outside {frames[key]}")
    return problems
