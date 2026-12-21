"""Reference prototype of the rendering rule (docs/implementation/diagnostics.md 「表示」 as written in the plan).

Call init(width_path) once before render(). A second implementation written from the clause text alone is check.py.
"""
import bisect

_starts, _ends, _ws = [], [], []


def init(width_path):
    """Reads the width table (format: the plan's 「文字の幅」 W-4)."""
    _starts.clear(); _ends.clear(); _ws.clear()
    for line in open(width_path, encoding="utf-8"):
        if line.startswith("#"):
            continue
        rng, w = line.split()
        a, b = rng.split("..")
        _starts.append(int(a, 16)); _ends.append(int(b, 16)); _ws.append(int(w))
    if not _starts:
        raise SystemExit("no data lines in " + width_path)

BIDI = {0x2028, 0x2029, 0x061C, 0x200E, 0x200F, 0x202A, 0x202B, 0x202C, 0x202D, 0x202E, 0x2066, 0x2067, 0x2068, 0x2069}

def table_width(cp):
    i = bisect.bisect_right(_starts, cp) - 1
    if i >= 0 and cp <= _ends[i]:
        return _ws[i]
    return 1

def mapchar(c):
    """R-M: returns (display string, display width)."""
    cp = ord(c)
    if cp == 0x09:
        return "    ", 4
    if cp <= 0x1F:
        return chr(0x2400 + cp), 1
    if cp == 0x7F:
        return "\u2421", 1
    if 0x80 <= cp <= 0x9F or cp in BIDI:
        return "\ufffd", 1
    return c, table_width(cp)

def mapstr(s):
    return "".join(mapchar(c)[0] for c in s)

def width(s):
    return sum(mapchar(c)[1] for c in s)

class File:
    def __init__(self, path, text):
        self.path = path
        self.b = text.encode("utf-8")
        self.starts = [0] + [i + 1 for i, x in enumerate(self.b) if x == 0x0A]
    def line_of(self, off):  # 0-based
        return bisect.bisect_right(self.starts, off) - 1
    def line_end(self, ln):  # end of line text, excluding terminator
        end = self.starts[ln + 1] - 1 if ln + 1 < len(self.starts) else len(self.b)
        if ln + 1 < len(self.starts) and end > self.starts[ln] and self.b[end - 1] == 0x0D:
            end -= 1
        return end
    def text(self, a, b):
        return self.b[a:b].decode("utf-8")
    def col(self, off):  # display width from line start to off (clamped to line text)
        ln = self.line_of(off)
        s = self.starts[ln]
        return width(self.text(s, min(off, self.line_end(ln))))
    def line_col(self, off):
        ln = self.line_of(off)
        return ln + 1, len(self.text(self.starts[ln], off)) + 1

def marks_of(f, label, idx):
    """Returns list of (line, mark_start, mark_end, part) ; part in single/first/last."""
    s, e = label["range"]
    ls = f.line_of(s)
    le = ls if e == s else f.line_of(e - 1)
    if ls == le:
        return [(ls, s, e, "single")]
    first = (ls, s, f.starts[ls + 1], "first")
    start_le = f.starts[le]
    p = start_le
    end_text = f.line_end(le)
    while p < end_text and f.b[p] in (0x20, 0x09):
        p += 1
    if p >= e or p >= end_text:
        p = start_le
    return [first, (le, p, e, "last")]

def clamp(f, o):
    o = min(o, len(f.b))
    while 0 < o < len(f.b) and (f.b[o] & 0xC0) == 0x80:
        o -= 1
    return o

def norm(files, l):
    f = files[l["file"]]
    s = clamp(f, l["range"][0]); e = clamp(f, l["range"][1])
    return dict(l, range=(s, max(s, e)))

def render_diag(d, files):
    d = dict(d, primary=norm(files, d["primary"]), secondary=[norm(files, l) for l in d.get("secondary", [])])
    labels = [d["primary"]] + d.get("secondary", [])
    # sections
    order = [d["primary"]["file"]]
    for l in d.get("secondary", []):
        if l["file"] not in order:
            order.append(l["file"])
    sections = []
    maxline = 0
    for fid in order:
        f = files[fid]
        marks = {}
        firsts = []
        for i, l in enumerate(labels):
            if l["file"] != fid:
                continue
            firsts.append((l["range"][0], l["range"][1], i))
            for (ln, a, b, part) in marks_of(f, l, i):
                marks.setdefault(ln, []).append((a, b, i, part))
        if fid == d["primary"]["file"]:
            hdr = d["primary"]["range"][0]
        else:
            hdr = min(firsts)[0]
        lines = sorted(marks)
        maxline = max(maxline, lines[-1] + 1)
        sections.append((f, hdr, lines, marks))
    w = len(str(maxline))
    pad = " " * w
    rows = []
    sev = "error" if d["severity"] == "error" else "warning"
    rows.append(f"{sev}[{d['code']}]: {mapstr(d['message'])}")
    for k, (f, hdr, lines, marks) in enumerate(sections):
        if k > 0:
            rows.append(pad + " |")
        lc = f.line_col(hdr)
        arrow = "-->" if k == 0 else ":::"
        rows.append(f"{pad}{arrow} {mapstr(f.path)}:{lc[0]}:{lc[1]}")
        rows.append(pad + " |")
        prev = None
        for ln in lines:
            if prev is not None and ln > prev + 1:
                if ln == prev + 2:
                    mid = prev + 1
                    rows.append(f"{str(mid + 1).rjust(w)} | {mapstr(f.text(f.starts[mid], f.line_end(mid)))}")
                else:
                    rows.append("...")
            rows.append(f"{str(ln + 1).rjust(w)} | {mapstr(f.text(f.starts[ln], f.line_end(ln)))}")
            for (a, b, i, part) in sorted(marks[ln], key=lambda m: (m[0], m[1], m[2])):
                c0 = f.col(a)
                le = f.line_end(ln)
                n = max(1, width(f.text(min(a, le), min(b, le))))
                ch = "^" if i == 0 else "-"
                row = f"{pad} | " + " " * c0 + ch * n
                text = labels[i]["text"]
                if text:
                    row += " " + mapstr(text)
                rows.append(row)
            prev = ln
    if d.get("notes") or d.get("help"):
        rows.append(pad + " |")
        for n in d.get("notes", []):
            rows.append(f"{pad} = note: {mapstr(n)}")
        for h in d.get("help", []):
            rows.append(f"{pad} = help: {mapstr(h)}")
    return [r.rstrip(" ") for r in rows]

def render(diags, files):
    blocks = ["\n".join(render_diag(d, files)) + "\n" for d in diags]
    return "\n".join(blocks)
