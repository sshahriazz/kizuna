"""Reads what the emoji asset build needs from Noto-COLRv1.ttf (docs/04 §8.8.1, §8.8.7 step 1):
the glyph each emoji sequence draws, and the metrics that put a glyph in a square box.

The kit draws a still by glyph id with vello_cpu's COLRv1 painter, so it needs no shaper at
run time: this resolves each sequence once, at build time, through the font's `cmap` and the
ligature lookups of its `GSUB` (how Noto maps ZWJ sequences, flags, keycaps and skin tones to
one glyph). A sequence that doesn't come out as one glyph has no glyph, and the build fails.

Python 3.9 standard library only (no fontTools): the font is read with `struct`.
"""
import struct

U16 = struct.Struct(">H")
U32 = struct.Struct(">I")
VS16 = 0xFE0F


def u16(data, at):
    return U16.unpack_from(data, at)[0]


def i16(data, at):
    return struct.unpack_from(">h", data, at)[0]


def u32(data, at):
    return U32.unpack_from(data, at)[0]


def tables(data):
    """-> {tag: (offset, length)} of the font's table directory."""
    count = u16(data, 4)
    out = {}
    for i in range(count):
        at = 12 + i * 16
        tag = data[at:at + 4].decode("latin-1")
        out[tag] = (u32(data, at + 8), u32(data, at + 12))
    return out


def cmap(data, base):
    """-> {codepoint: glyph id} from the best Unicode subtable (format 12, else format 4)."""
    count = u16(data, base + 2)
    subtables = []
    for i in range(count):
        at = base + 4 + i * 8
        platform, encoding, offset = u16(data, at), u16(data, at + 2), u32(data, at + 4)
        subtables.append((platform, encoding, base + offset))
    best = None
    for platform, encoding, at in subtables:
        fmt = u16(data, at)
        if fmt == 12 and (platform, encoding) in ((3, 10), (0, 4), (0, 6)):
            best = (12, at)
            break
        if fmt == 4 and best is None:
            best = (4, at)
    if best is None:
        raise SystemExit("emoji font: no Unicode cmap subtable")
    fmt, at = best
    out = {}
    if fmt == 12:
        groups = u32(data, at + 12)
        for g in range(groups):
            start, end, glyph = struct.unpack_from(">III", data, at + 16 + g * 12)
            for cp in range(start, end + 1):
                out[cp] = glyph + cp - start
        return out
    segs = u16(data, at + 6) // 2
    ends = at + 14
    starts = ends + segs * 2 + 2
    deltas = starts + segs * 2
    ranges = deltas + segs * 2
    for s in range(segs):
        end, start = u16(data, ends + s * 2), u16(data, starts + s * 2)
        delta, rng = i16(data, deltas + s * 2), u16(data, ranges + s * 2)
        for cp in range(start, end + 1):
            if cp == 0xFFFF:
                continue
            if rng == 0:
                glyph = (cp + delta) & 0xFFFF
            else:
                glyph = u16(data, ranges + s * 2 + rng + (cp - start) * 2)
                glyph = (glyph + delta) & 0xFFFF if glyph else 0
            if glyph:
                out[cp] = glyph
    return out


def coverage(data, at):
    """-> [glyph id] in coverage order (format 1 or 2)."""
    fmt = u16(data, at)
    if fmt == 1:
        n = u16(data, at + 2)
        return [u16(data, at + 4 + i * 2) for i in range(n)]
    out = []
    n = u16(data, at + 2)
    for i in range(n):
        start, end, _ = struct.unpack_from(">HHH", data, at + 4 + i * 6)
        out.extend(range(start, end + 1))
    return out


def ligature_subtable(data, at):
    """-> {first glyph: [(components after the first, ligature glyph)]} of one subtable."""
    out = {}
    firsts = coverage(data, at + u16(data, at + 2))
    sets = u16(data, at + 4)
    for i in range(sets):
        set_at = at + u16(data, at + 6 + i * 2)
        for j in range(u16(data, set_at)):
            lig_at = set_at + u16(data, set_at + 2 + j * 2)
            glyph, count = u16(data, lig_at), u16(data, lig_at + 2)
            rest = tuple(u16(data, lig_at + 4 + k * 2) for k in range(count - 1))
            out.setdefault(firsts[i], []).append((rest, glyph))
    return out


def ligature_lookups(data, base):
    """-> every ligature lookup (type 4, or type 7 wrapping 4) of the GSUB, in lookup order."""
    lookup_list = base + u16(data, base + 8)
    lookups = []
    for i in range(u16(data, lookup_list)):
        at = lookup_list + u16(data, lookup_list + 2 + i * 2)
        kind, count = u16(data, at), u16(data, at + 4)
        merged = {}
        for j in range(count):
            sub = at + u16(data, at + 6 + j * 2)
            sub_kind = kind
            if kind == 7:
                sub_kind = u16(data, sub + 2)
                sub = sub + u32(data, sub + 4)
            if sub_kind != 4:
                continue
            for first, ligs in ligature_subtable(data, sub).items():
                merged.setdefault(first, []).extend(ligs)
        if merged:
            lookups.append(merged)
    return lookups


def apply(lookup, glyphs):
    """One ligature lookup over `glyphs`, left to right, first matching ligature wins."""
    out, i = [], 0
    while i < len(glyphs):
        for rest, lig in lookup.get(glyphs[i], ()):
            n = len(rest)
            if tuple(glyphs[i + 1:i + 1 + n]) == rest:
                out.append(lig)
                i += 1 + n
                break
        else:
            out.append(glyphs[i])
            i += 1
    return out


class EmojiFont:
    """The pinned emoji font: glyphs by sequence, and its box metrics."""

    def __init__(self, data):
        self.data = data
        t = tables(data)
        self.cmap = cmap(data, t["cmap"][0])
        self.lookups = ligature_lookups(data, t["GSUB"][0]) if "GSUB" in t else []
        head, hhea = t["head"][0], t["hhea"][0]
        self.units_per_em = u16(data, head + 18)
        self.ascender = i16(data, hhea + 4)
        self.descender = i16(data, hhea + 6)
        metrics = u16(data, hhea + 34)
        hmtx = t["hmtx"][0]
        self.advances = [u16(data, hmtx + i * 4) for i in range(metrics)]

    def advance(self, glyph):
        if not self.advances:
            return self.units_per_em
        return self.advances[min(glyph, len(self.advances) - 1)]

    def glyph(self, codepoints):
        """The one glyph `codepoints` draws, or None: tried as written, then without VS16."""
        for seq in (list(codepoints), [c for c in codepoints if c != VS16]):
            if not seq or any(c not in self.cmap for c in seq):
                continue
            glyphs = [self.cmap[c] for c in seq]
            for lookup in self.lookups:
                glyphs = apply(lookup, glyphs)
                if len(glyphs) == 1:
                    break
            if len(glyphs) == 1:
                return glyphs[0]
        return None
