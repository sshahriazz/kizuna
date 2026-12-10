#!/usr/bin/env python3
"""The kit's emoji assets (docs/04 §8.8.1, §8.8.7 step 1): writes client/ui-kit/assets/emoji/.

    python3 -I docs/design/kit_emoji.py              # rewrite the table, notices and manifest
    python3 -I docs/design/kit_emoji.py --art        # also fetch the art and the snapshots anew
    python3 -I docs/design/kit_emoji.py --pngs       # also extract Noto's PNGs (the stills' check)
    python3 -I docs/design/kit_emoji.py --check      # offline: the folder is whole and consistent
    python3 -I docs/design/kit_emoji.py --check --sources   # and is what the sources give

Sources. Pinned by commit or release (fetched into --cache):
  picker data   googlefonts/emoji-metadata emoji_16_0_ordering.json (Apache-2.0)
  names         Unicode CLDR release-49 annotations/en.xml + annotationsDerived/en.xml
                (Unicode License v3)
  stills        googlefonts/noto-emoji 2D/fonts/Noto-COLRv1.ttf (SIL OFL 1.1)
  Noto's PNGs   the same commit's 2D/fonts/NotoColorEmoji.ttf (OFL 1.1; emoji_png.py), --pngs only
Pinned by a committed snapshot (sources/, with URL, fetch date and SHA-256 in the manifest),
since nothing pins them upstream (the animation site's repository isn't public):
  api.json            the list of animations (noto-emoji-animation's data/api.json)
  cc-by-4.0.txt       the CC BY 4.0 legal code, as creativecommons.org serves it
  faq-licence.txt     Google's licence statement, from the animation site's FAQ
  animations          fonts.gstatic.com/s/e/notoemoji/latest/<cp>/lottie.json (CC BY 4.0, content
                      with attribution): `latest` moves, so the files are the snapshot (lottie/)

What it writes, under client/ui-kit/assets/emoji/:
  table.tsv               one line per emoji, in picker order, then its variants (below);
                          read by the kit's `emoji::catalog`
  manifest.json           every source's URL and SHA-256, every snapshot's fetch date, every
                          animation's URL and SHA-256, `art_digest`, and every other file's hash
  NOTICE-*.txt            the four notices About lists (§8.8.1 "Attribution")
  sources/*               the snapshots above
  lottie/<bare>.json.gz   with --art: each animation exactly as fetched, gzipped (-9, no mtime)
  Noto-COLRv1.ttf         with --art: the stills' font
  png-sample/<bare>.png   with --pngs: Noto's PNGs of a sample (gradients, composites, ZWJ,
                          flags, skin tones, keycaps) for the kit's still test and the Gallery
Not committed: with --pngs, every emoji's PNG into <cache>/noto-png/ for the full still check
(`just check-emoji-stills`). rest.tsv is the rest-frame tool's (raster/rest_tool.rs); its first
line names the `art_digest` it was made from.

table.tsv: `#` lines are comments, then the font line, then the emoji. Fields are separated
by TAB; a list's items by U+001F (shortcodes have spaces, emoticons have `|`):
  F  units-per-em  ascender  descender  advance
  E  seq  group(0-8)  name  keywords  shortcodes  emoticons  tones(0,1,2)  glyph  animated(0,1)
  V  seq  -           name  -         -           -          tones        glyph  animated
`seq` is the fully-qualified sequence in lower-case hex, `_`-joined; each V line is a variant
(skin tone, gender, direction) of the E line above it, in the picker data's order (which lists
the base first; the base is its E line, not repeated). `tones` is 0 for an emoji with no
skin-tone variant (gender-only variants included), 1 for one person's, 2 for two people's. The
build fails if any sequence has no single glyph in the pinned font (emoji_font.py). An animated
emoji's file is named by `<bare>`: its `seq` without `fe0f` (`a9` for the copyright sign).

Python 3.9 standard library only. --check reads only the folder (no network, no cache);
everything else fetches into --cache (default: target/kit-emoji-cache in the repository).
"""
import argparse
import datetime
import gzip
import hashlib
import json
import os
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import emoji_font  # noqa: E402
import kit_emoji_check  # noqa: E402
from kit_emoji_check import OUT, ROOT, bare, sha  # noqa: E402

METADATA_REV = "173b9b26e8fcbcbe64e1ecbf073a21a96b95c6b1"
NOTO_REV = "99701e07d3d1fe1bdbcdb14964547f0fd592966f"
CLDR_REV = "release-49"
GH = "https://raw.githubusercontent.com"
SOURCES = {
    "ordering": f"{GH}/googlefonts/emoji-metadata/{METADATA_REV}/emoji_16_0_ordering.json",
    "metadata-licence": f"{GH}/googlefonts/emoji-metadata/{METADATA_REV}/LICENSE",
    "cldr": f"{GH}/unicode-org/cldr/{CLDR_REV}/common/annotations/en.xml",
    "cldr-derived": f"{GH}/unicode-org/cldr/{CLDR_REV}/common/annotationsDerived/en.xml",
    "cldr-licence": f"{GH}/unicode-org/cldr/{CLDR_REV}/LICENSE",
    "font": f"{GH}/googlefonts/noto-emoji/{NOTO_REV}/2D/fonts/Noto-COLRv1.ttf",
    "font-licence": f"{GH}/googlefonts/noto-emoji/{NOTO_REV}/2D/fonts/LICENSE",
}
COLOR_FONT = f"{GH}/googlefonts/noto-emoji/{NOTO_REV}/2D/fonts/NotoColorEmoji.ttf"
ANIMATION_SITE = "https://googlefonts.github.io/noto-emoji-animation/"
SNAPSHOT_URLS = {
    "api.json": ANIMATION_SITE + "data/api.json",
    "cc-by-4.0.txt": "https://creativecommons.org/licenses/by/4.0/legalcode.txt",
    "faq-licence.txt": ANIMATION_SITE + "bundle.js",
}
LOTTIE = "https://fonts.gstatic.com/s/e/notoemoji/latest/{}/lottie.json"
DEFAULT_CACHE = os.path.join(ROOT, "target", "kit-emoji-cache")
# Noto's PNGs kept in the repository: gradients, composites, ZWJ sequences, flags (regional and
# subdivision), skin tones (one and two people), keycaps and a text-style symbol.
SAMPLE = [
    "1f600", "1f970", "1f525", "1f308", "1fae0", "1f389", "1f355", "1f436", "1f680",
    "2764_fe0f", "a9_fe0f", "31_fe0f_20e3", "2b50", "1f30d", "1f44d_1f3fd", "1faf6_1f3fc",
    "1f9d1_1f3ff_200d_1f9b0", "1f469_200d_2764_fe0f_200d_1f468", "1f9d1_200d_1f680",
    "1f636_200d_1f32b_fe0f", "1f9d1_1f3fb_200d_1f91d_200d_1f9d1_1f3ff",
    "1f3f3_fe0f_200d_1f308", "1f1ef_1f1f5", "1f1fa_1f1f8", "1f1ec_1f1e7",
    "1f3f4_e0067_e0062_e0077_e006c_e0073_e007f",
]


def fetch(cache, url, fresh=False):
    """The bytes at `url`, from the cache when there (unless `fresh`)."""
    os.makedirs(cache, exist_ok=True)
    path = os.path.join(cache, hashlib.sha256(url.encode()).hexdigest()[:24])
    if fresh or not os.path.exists(path):
        request = urllib.request.Request(url, headers={"User-Agent": "kizuna-emoji-build"})
        with urllib.request.urlopen(request, timeout=60) as r:
            data = r.read()
        with open(path + ".part", "wb") as f:
            f.write(data)
        os.replace(path + ".part", path)
    with open(path, "rb") as f:
        return f.read()


def today():
    return datetime.date.today().isoformat()


def snapshots(cache, fresh, before):
    """-> ({sources/<name>: bytes}, {name: manifest entry}): the committed snapshots, or with
    `fresh` the live ones (each keeps its fetch date while its bytes stay the same)."""
    files, meta = {}, {}
    for name, url in SNAPSHOT_URLS.items():
        if fresh:
            raw = fetch(cache, url, fresh=True)
            data = faq_statement(raw) if name == "faq-licence.txt" else raw
        else:
            path = os.path.join(OUT, "sources", name)
            if not os.path.exists(path):
                raise SystemExit(f"emoji: sources/{name} is missing; run with --art")
            data = open(path, "rb").read()
        old = before.get("snapshots", {}).get(name, {})
        entry = {"url": url, "sha256": sha(data)}
        entry["fetched"] = old["fetched"] if old.get("sha256") == entry["sha256"] else today()
        if name == "faq-licence.txt":
            entry["page"] = ANIMATION_SITE
            entry["from"] = "the FAQ's text, which the page's bundle.js holds"
            if fresh:
                entry["bundle_sha256"] = sha(raw)
            elif "bundle_sha256" in old:
                entry["bundle_sha256"] = old["bundle_sha256"]
        files[f"sources/{name}"] = data
        meta[name] = entry
    return files, meta


def faq_statement(bundle):
    """Google's licence statement for the animations, copied from the FAQ in the site's script
    (the page is built by it): the question and its answer, with the licence's link."""
    text = bundle.decode("utf-8")
    question = "Can I use these animated assets commercially: for a video, for broadcast, apps, etc.?"
    parts = [
        "Animated Noto Emoji is licensed under ",
        '"CC BY 4.0"',
        ". See the full license for all details.",
        "https://creativecommons.org/licenses/by/4.0/legalcode",
    ]
    if question not in text or any(p not in text for p in parts):
        raise SystemExit("emoji: the FAQ's licence statement moved; read it and update faq_statement")
    return (
        "Noto Animated Emoji: Google's licence statement, copied from the FAQ of\n"
        f"{ANIMATION_SITE} (its text is in {SNAPSHOT_URLS['faq-licence.txt']}).\n\n"
        f"Q: {question}\n"
        "A: Animated Noto Emoji is licensed under CC BY 4.0\n"
        "   (https://creativecommons.org/licenses/by/4.0/legalcode). See the full license for\n"
        "   all details.\n"
    ).encode()


def table(got, api):
    """-> (table.tsv bytes, per-group counts, [(bare, api codepoint)] used)."""
    font = emoji_font.EmojiFont(got["font"])
    tts, keywords = kit_emoji_check.names(got["cldr"], got["cldr-derived"])
    animated = kit_emoji_check.animated_set(api)
    groups = json.loads(got["ordering"])
    lines = [
        "# Kizuna's emoji table: docs/design/kit_emoji.py writes it; do not edit.",
        "# Sources and their hashes: manifest.json. Format: the script's docstring.",
        "\t".join(
            ["F", str(font.units_per_em), str(font.ascender), str(font.descender),
             str(font.advance(font.glyph([0x1F600]) or 0))]
        ),
    ]
    counts, used, missing = [], [], []

    def line(kind, seq, group, entry, tone_kind):
        glyph = font.glyph(seq)
        if glyph is None:
            missing.append(kit_emoji_check.hexseq(seq))
        key = "".join(chr(c) for c in seq).replace("️", "")
        name = tts.get(key)
        if name is None:
            missing.append(f"name of {kit_emoji_check.hexseq(seq)}")
        anim = bare(seq) in animated
        if anim:
            used.append((bare(seq), animated[bare(seq)]))
        if kind == "E":
            fields = [
                str(group), name or "", SEP.join(keywords.get(key, [])),
                SEP.join(entry["shortcodes"]), SEP.join(entry["emoticons"]),
            ]
        else:
            fields = ["-", name or "", "-", "-", "-"]
        return "\t".join(
            [kind, kit_emoji_check.hexseq(seq)] + fields + [str(tone_kind), str(glyph), str(int(anim))]
        )

    for g, group in enumerate(groups):
        base_animated = 0
        for entry in group["emoji"]:
            seq = entry["base"]
            kind = tones(entry["alternates"])
            lines.append(line("E", seq, g, entry, kind))
            base_animated += bare(seq) in animated
            for alt in entry["alternates"]:
                if alt != seq:
                    lines.append(line("V", alt, g, entry, kind))
        counts.append((group["group"], len(group["emoji"]), base_animated))
    if missing:
        raise SystemExit(f"emoji: {len(missing)} missing, first {missing[:5]}")
    return ("\n".join(lines) + "\n").encode("utf-8"), counts, sorted(set(used))


SEP = "\x1f"
MODIFIERS = range(0x1F3FB, 0x1F400)


def tones(alternates):
    """0: takes no tone (no variants, or gender or direction ones only); 1: one person's;
    2: two people's (each variant's modifiers counted)."""
    most = max((sum(1 for c in alt if c in MODIFIERS) for alt in alternates), default=0)
    return min(most, 2)


def fetch_art(cache, used):
    """Every animation the table uses (`(bare, api codepoint)` pairs), gzipped exactly as
    fetched (-9, mtime 0: reproducible bytes), and each file's URL and SHA-256. Upstream's
    files have no whitespace between tokens to strip (measured 2026-12-10), so the file inside
    each `.gz` hashes to the upstream's SHA-256. The server wants each code point at least
    four hex digits long (`00a9_fe0f`)."""

    def one(pair):
        key, cp = pair
        url = LOTTIE.format("_".join(part.zfill(4) for part in cp.split("_")))
        raw = fetch(cache, url, fresh=True)
        json.loads(raw)  # a valid file, or the build stops here
        packed = gzip.compress(raw, compresslevel=9, mtime=0)
        return key, packed, {"url": url, "sha256": sha(raw)}

    with ThreadPoolExecutor(max_workers=8) as pool:
        got = list(pool.map(one, used))
    return {f"lottie/{k}.json.gz": p for k, p, _ in got}, {k: e for k, _, e in got}


def notices(got, snaps):
    """The four notices About lists, each the text shown then the licence in full."""
    ofl = got["font-licence"].decode("utf-8")
    copyright_line = kit_emoji_check.font_copyright(got["font"])
    return {
        "NOTICE-animations.txt": kit_emoji_check.animations_notice(snaps["sources/cc-by-4.0.txt"]),
        "NOTICE-font.txt": f"Noto Color Emoji\n\n{copyright_line}\n\n{ofl}".encode(),
        "NOTICE-metadata.txt": (
            "Emoji metadata (picker order, shortcodes, skin tones), googlefonts/emoji-metadata\n\n"
            + got["metadata-licence"].decode("utf-8")
        ).encode(),
        "NOTICE-cldr.txt": (
            "Unicode CLDR (emoji names and keywords)\n\n" + got["cldr-licence"].decode("utf-8")
        ).encode(),
    }


def pngs(cache, table_bytes):
    """Noto's PNG of every emoji in the table into <cache>/noto-png/ (the full check) and the
    sample's into png-sample/ (committed). -> ({png-sample/<bare>.png: bytes}, missing)."""
    import emoji_png  # noqa: E402 (only this mode reads the colour font)

    font = emoji_png.ColorFont(fetch(cache, COLOR_FONT))
    out = os.path.join(cache, "noto-png")
    os.makedirs(out, exist_ok=True)
    missing, sample = [], {}
    for seq in kit_emoji_check.table_sequences(table_bytes):
        data = font.png(seq)
        if data is None:
            missing.append(kit_emoji_check.hexseq(seq))
            continue
        with open(os.path.join(out, bare(seq) + ".png"), "wb") as f:
            f.write(data)
        if kit_emoji_check.hexseq(seq) in SAMPLE:
            sample[f"png-sample/{bare(seq)}.png"] = data
    if len(sample) != len(SAMPLE):
        raise SystemExit(f"emoji: {len(SAMPLE) - len(sample)} sample PNGs missing")
    return sample, missing


def build(args, before):
    got = {key: fetch(args.cache, url) for key, url in SOURCES.items()}
    snap_files, snap_meta = snapshots(args.cache, args.art, before)
    table_bytes, counts, used = table(got, snap_files["sources/api.json"])
    files = {"table.tsv": table_bytes, **snap_files, **notices(got, snap_files)}
    animations = before.get("animations", {}).get("files", {})
    fetched = before.get("fetched", today())
    if args.art:
        lottie, animations = fetch_art(args.cache, used)
        files["Noto-COLRv1.ttf"] = got["font"]
        files.update(lottie)
        fetched = today()
    missing = []
    if args.pngs:
        sample, missing = pngs(args.cache, table_bytes)
        files.update(sample)
    sources = {key: {"url": url, "sha256": sha(got[key])} for key, url in SOURCES.items()}
    if args.pngs:
        sources["png-sample"] = {"url": COLOR_FONT, "sha256": sha(fetch(args.cache, COLOR_FONT))}
    elif "png-sample" in before.get("sources", {}):
        sources["png-sample"] = before["sources"]["png-sample"]
    manifest = {
        "about": "Sources of client/ui-kit/assets/emoji, written by docs/design/kit_emoji.py.",
        "fetched": fetched,
        "sources": sources,
        "snapshots": snap_meta,
        "animations": {"used": len(used), "files": animations},
        "art_digest": kit_emoji_check.art_digest(sources["font"]["sha256"], animations),
    }
    return files, manifest, counts, used, missing


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--art", action="store_true", help="fetch the art and snapshots anew")
    parser.add_argument("--pngs", action="store_true", help="extract Noto's PNGs")
    parser.add_argument("--check", action="store_true", help="check the folder, write nothing")
    parser.add_argument("--sources", action="store_true", help="with --check: re-derive too")
    parser.add_argument("--cache", default=DEFAULT_CACHE)
    args = parser.parse_args()
    if args.check:
        problems = kit_emoji_check.check()
        if args.sources and not problems:
            files, manifest, _, _, _ = build(args, kit_emoji_check.manifest())
            problems = kit_emoji_check.compare(files, manifest)
        if problems:
            raise SystemExit("emoji assets:\n  " + "\n  ".join(problems[:20]))
        print("emoji assets: whole and consistent" + (", and what the sources give" if args.sources else ""))
        return
    files, manifest, counts, used, missing = build(args, kit_emoji_check.manifest())
    for name, data in files.items():
        path = os.path.join(OUT, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)
    kit_emoji_check.write_manifest(manifest)
    for group, n, anim in counts:
        print(f"  {group}: {n} emoji, {anim} animate")
    print(f"emoji: {sum(n for _, n, _ in counts)} in the picker, {len(used)} animation files used")
    if args.pngs:
        print(f"emoji PNGs: {len(missing)} sequences without one in NotoColorEmoji.ttf {missing[:8]}")
    print(f"written {today()} into {os.path.relpath(OUT, ROOT)}")


if __name__ == "__main__":
    main()
