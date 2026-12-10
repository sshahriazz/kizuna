"""Noto's own PNGs of its emoji, for checking the kit's stills against them (docs/04 §8.8.1 "How
the kit draws a still": the COLRv1 path was read in the source, not run, so every still is
checked against Noto's PNGs).

The PNGs are the colour bitmaps of `NotoColorEmoji.ttf` (its `CBDT` table), from the same
commit of googlefonts/noto-emoji as `Noto-COLRv1.ttf` (SIL OFL 1.1, as that font). They are
the repository's `png/128` drawings padded to the font's advance (136 x 128 at 109 pixels to
the em) and, unlike `png/128`, they include the waved flags. A sequence is resolved to its
glyph by the font's `cmap` and `GSUB` ligatures (emoji_font.py), then its bitmap is read from
`CBLC` (where) and `CBDT` (the PNG).

Python 3.9 standard library only.
"""
import struct

from emoji_font import EmojiFont, tables, u16, u32


def _strike(data, cblc):
    """-> {glyph: (image format, offset of its data in the font)} of the font's first strike."""
    if u32(data, cblc + 4) < 1:
        raise SystemExit("colour font: no bitmap strike")
    size = cblc + 8
    list_at = cblc + u32(data, size)
    count = u32(data, size + 8)
    cbdt = tables(data)["CBDT"][0]
    out = {}
    for i in range(count):
        first, last, extra = struct.unpack_from(">HHI", data, list_at + i * 8)
        sub = list_at + extra
        index_format, image_format, image_data = struct.unpack_from(">HHI", data, sub)
        base = cbdt + image_data
        if index_format == 1:
            for k, glyph in enumerate(range(first, last + 1)):
                start, end = u32(data, sub + 8 + k * 4), u32(data, sub + 12 + k * 4)
                if end > start:
                    out[glyph] = (image_format, base + start)
        elif index_format == 3:
            for k, glyph in enumerate(range(first, last + 1)):
                start, end = u16(data, sub + 8 + k * 2), u16(data, sub + 10 + k * 2)
                if end > start:
                    out[glyph] = (image_format, base + start)
        elif index_format == 4:
            n = u32(data, sub + 8)
            for k in range(n):
                glyph, start = struct.unpack_from(">HH", data, sub + 12 + k * 4)
                end = u16(data, sub + 12 + (k + 1) * 4 + 2)
                if end > start:
                    out[glyph] = (image_format, base + start)
        else:
            raise SystemExit(f"colour font: index format {index_format} isn't read")
    return out


def _png(data, image_format, at):
    """The PNG bytes of one bitmap record."""
    if image_format == 17:  # small metrics (5 bytes), then length, then the PNG
        length = u32(data, at + 5)
        return data[at + 9:at + 9 + length]
    if image_format == 18:  # big metrics (8 bytes)
        length = u32(data, at + 8)
        return data[at + 12:at + 12 + length]
    if image_format == 19:  # metrics in CBLC
        length = u32(data, at)
        return data[at + 4:at + 4 + length]
    raise SystemExit(f"colour font: image format {image_format} isn't read")


class ColorFont:
    """NotoColorEmoji.ttf: each sequence's PNG."""

    def __init__(self, data):
        self.data = data
        self.font = EmojiFont(data)
        self.bitmaps = _strike(data, tables(data)["CBLC"][0])

    def png(self, codepoints):
        """The PNG `codepoints` draws (136 x 128), or None."""
        glyph = self.font.glyph(codepoints)
        if glyph is None or glyph not in self.bitmaps:
            return None
        image_format, at = self.bitmaps[glyph]
        return bytes(_png(self.data, image_format, at))
