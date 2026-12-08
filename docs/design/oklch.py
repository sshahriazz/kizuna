"""Colour maths: OKLCH to 8-bit sRGB (chroma fitted to the gamut), WCAG contrast,
and compositing a translucent colour over another as GPUI paints it.

Adapted from docs/design/identity/contrast.py (D0). Python 3.9 standard library only.
"""
import math


def _lin(L, C, h):
    a, b = C * math.cos(math.radians(h)), C * math.sin(math.radians(h))
    l_ = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m_ = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s_ = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
    return (4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
            -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
            -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_)


def _fits(L, C, h):
    return all(-1e-6 <= v <= 1 + 1e-6 for v in _lin(L, C, h))


def fit_chroma(L, C, h):
    """Largest chroma <= C that keeps (L, C, h) inside sRGB (hue and lightness kept)."""
    if _fits(L, C, h):
        return C
    lo, hi = 0.0, C
    for _ in range(30):
        mid = (lo + hi) / 2
        lo, hi = (mid, hi) if _fits(L, mid, h) else (lo, mid)
    return lo


def _enc(x):
    x = min(max(x, 0.0), 1.0)
    return 12.92 * x if x <= 0.0031308 else 1.055 * x ** (1 / 2.4) - 0.055


def _dec(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def alpha8(alpha):
    """An alpha as GPUI paints it from the hex: 8 bits."""
    return round(alpha * 255) / 255


class Colour:
    """A resolved colour: 8-bit sRGB, alpha, and the OKLCH it came from (chroma fitted)."""

    def __init__(self, rgb, alpha=1.0, oklch=None):
        self.rgb, self.alpha, self.oklch = tuple(rgb), alpha, oklch

    @classmethod
    def oklch_(cls, L, C, h, alpha=1.0):
        h %= 360
        C = fit_chroma(L, C, h)
        return cls([round(_enc(v) * 255) for v in _lin(L, C, h)], alpha, (L, C, h))

    @classmethod
    def hex_(cls, text):
        t = text.lstrip("#")
        alpha = int(t[6:8], 16) / 255 if len(t) == 8 else 1.0
        return cls([int(t[i:i + 2], 16) for i in (0, 2, 4)], alpha)

    def with_alpha(self, alpha):
        return Colour(self.rgb, alpha, self.oklch)

    @property
    def hex(self):
        h = "#" + "".join(f"{v:02x}" for v in self.rgb)
        return h if self.alpha >= 1 else h + f"{round(self.alpha * 255):02x}"

    @property
    def css(self):
        if self.oklch is None:
            return self.hex
        L, C, h = self.oklch
        a = "" if self.alpha >= 1 else f" / {self.alpha:.2f}"
        return f"oklch({L:.3f} {C:.3f} {h:.0f}{a})"

    def over(self, base):
        """This colour laid over an opaque base, with the 8-bit alpha GPUI reads from the hex."""
        a = alpha8(self.alpha)
        return Colour([round(a * f + (1 - a) * b) for f, b in zip(self.rgb, base.rgb)])


def luminance(c):
    r, g, b = (_dec(v / 255) for v in c.rgb)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a, b):
    x, y = sorted((luminance(a), luminance(b)), reverse=True)
    return (x + 0.05) / (y + 0.05)


def hue_distance(a, b):
    d = abs(a - b) % 360
    return min(d, 360 - d)
