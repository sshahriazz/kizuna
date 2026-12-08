"""Small helpers the docs checks share: a counter of compared values, markdown sections
and tables, and number formats as docs/04 writes them (a real minus sign)."""
import re


class Checker:
    def __init__(self):
        self.compared, self.diffs = 0, []

    def eq(self, where, got, want):
        self.compared += 1
        if got != want:
            self.diffs.append(f"{where}: doc has {got!r}, generated {want!r}")


def section(doc, start, end):
    i = doc.index(start)
    j = doc.index(end, i) if end else len(doc)
    return doc[i:j]


def sections(text, prefix):
    """{heading text: body} for every line that starts with prefix ("## ")."""
    out, cur = {}, None
    for line in text.split("\n"):
        if line.startswith(prefix):
            cur = line[len(prefix):].strip()
            out[cur] = ""
        elif cur is not None:
            out[cur] += line + "\n"
    return out


def tables(text):
    """Every markdown table: (header cells, rows of cells)."""
    out, cur = [], None
    for line in text.split("\n"):
        if line.startswith("|"):
            cells = [c.strip() for c in line.strip().strip("|").split("|")]
            if cur is None:
                cur = (cells, [])
                out.append(cur)
            elif not all(set(c) <= set("-: ") for c in cells):
                cur[1].append(cells)
        else:
            cur = None
    return out


def table(text, first_header):
    for head, rows in tables(text):
        if head[0] == first_header:
            yield head, rows


def tick(cell):
    m = re.match(r"`([^`]+)`", cell)
    return m.group(1) if m else None


def num(s):
    return float(s.replace("−", "-"))


def fmt(v):
    return f"{v:g}"


def num_text(v):
    """A number as docs/04 writes it: −6, not -6."""
    return f"{v:g}".replace("-", "−")
