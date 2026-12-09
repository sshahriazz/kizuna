"""Cuts Washi's title face, Fraunces14pt-SemiBold.ttf (docs/04-identity-washi.md, Cuts).

Run once with fontTools 4.x (checked with 4.60.2) on the pinned upstream variable font:

    python3 cut_fraunces.py 'Fraunces[SOFT,WONK,opsz,wght].ttf' Fraunces14pt-SemiBold.ttf

1. A static instance at opsz 14, SOFT 0, WONK 0, wght 600 (the face the D0 page drew).
2. The WONK 0 forms baked into the cmap: every code point the `rvrn` lookup maps points at its
   `.alt` glyph, and `rvrn` is removed, so no text system has to apply it.
3. Renamed in the upstream static style, so it never clashes with an installed Fraunces.
"""

import sys

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

VERSION = "1.003"
FAMILY = "Fraunces 14pt"
STYLE = "SemiBold"
POSTSCRIPT = "Fraunces14pt-SemiBold"


def rvrn_map(font):
    """{glyph: replacement} of every single substitution under the `rvrn` feature."""
    gsub = font["GSUB"].table
    lookups = set()
    for record in gsub.FeatureList.FeatureRecord:
        if record.FeatureTag == "rvrn":
            lookups.update(record.Feature.LookupListIndex)
    mapping = {}
    for index in sorted(lookups):
        for sub in gsub.LookupList.Lookup[index].SubTable:
            if sub.LookupType == 7:  # extension
                sub = sub.ExtSubTable
            mapping.update(sub.mapping)
    return mapping


def drop_rvrn(font):
    gsub = font["GSUB"].table
    keep = [i for i, r in enumerate(gsub.FeatureList.FeatureRecord) if r.FeatureTag != "rvrn"]
    renumber = {old: new for new, old in enumerate(keep)}
    gsub.FeatureList.FeatureRecord = [gsub.FeatureList.FeatureRecord[i] for i in keep]
    gsub.FeatureList.FeatureCount = len(keep)
    for script in gsub.ScriptList.ScriptRecord:
        systems = [script.Script.DefaultLangSys] + [r.LangSys for r in script.Script.LangSysRecord]
        for system in filter(None, systems):
            system.FeatureIndex = [renumber[i] for i in system.FeatureIndex if i in renumber]
            system.FeatureCount = len(system.FeatureIndex)


def bake_wonk0(font):
    mapping = rvrn_map(font)
    baked = set()
    for table in font["cmap"].tables:
        for code, glyph in list(table.cmap.items()):
            if glyph in mapping:
                table.cmap[code] = mapping[glyph]
                baked.add(code)
    drop_rvrn(font)
    return len(baked)


def rename(font):
    names = font["name"]
    values = {
        1: f"{FAMILY} {STYLE}",
        2: "Regular",
        3: f"Version {VERSION};{POSTSCRIPT} (static instance cut with fontTools)",
        4: f"{FAMILY} {STYLE}",
        6: POSTSCRIPT,
        16: FAMILY,
        17: STYLE,
    }
    for record in list(names.names):
        if record.nameID == 25:
            names.names.remove(record)
    for name_id, value in values.items():
        names.removeNames(nameID=name_id)
        names.setName(value, name_id, 3, 1, 0x409)
        names.setName(value, name_id, 1, 0, 0)


def main(source, target):
    font = TTFont(source)
    static = instantiateVariableFont(font, {"wght": 600, "opsz": 14, "SOFT": 0, "WONK": 0})
    baked = bake_wonk0(static)
    rename(static)
    static.save(target)
    print(f"{target}: {len(static.getGlyphOrder())} glyphs, {baked} code points baked")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
