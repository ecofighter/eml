"""Reads a file in the sample format (「表示の見本」 F-4, F-5), renders every sample with render.py and compares.

usage: python3 -I samples.py --width WIDTH_TXT FILE
prints `samples: <n> ok, <k> failed`; exits 1 when k > 0. Each failing sample is written to stderr with its
expected and actual text. The reader checks enough syntax to build the input; the Rust reader enforces all of F-7.
"""
import os
import re
import sys

sys.dont_write_bytecode = True  # keep docs/plans free of __pycache__
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import render as R  # noqa: E402


def unescape(s, allow_nonl=False):
    out, i, nonl = [], 0, False
    while i < len(s):
        c = s[i]
        if c != "\\":
            out.append(c); i += 1; continue
        if i + 1 == len(s):
            if not allow_nonl or i == 0:
                raise ValueError("lone backslash")
            nonl = True; i += 1; continue
        n = s[i + 1]
        if n == "\\": out.append("\\"); i += 2
        elif n == "t": out.append("\t"); i += 2
        elif n == "r": out.append("\r"); i += 2
        elif n == "u":
            m = re.match(r"\\u\{([0-9A-F]{1,6})\}", s[i:])
            if not m: raise ValueError("bad \\u")
            cp = int(m.group(1), 16)
            if 0xD800 <= cp <= 0xDFFF or cp > 0x10FFFF: raise ValueError("not a scalar")
            out.append(chr(cp)); i += m.end()
        else:
            raise ValueError("bad escape " + n)
    return "".join(out), nonl


def content(line):
    if line == "|": return ""
    if line.startswith("| "): return line[2:]
    raise ValueError("bad content line " + repr(line))


def split_rest(line, kw, nfields):
    rest = line[len(kw):]
    if rest == "" and nfields == 0: return [], ""
    if not rest.startswith(" "): raise ValueError("bad line " + repr(line))
    parts = rest[1:].split(" ", nfields)
    if len(parts) < nfields: raise ValueError("bad line " + repr(line))
    fields = parts[:nfields]
    text = parts[nfields] if len(parts) > nfields else ""
    return fields, text


def parse(path):
    lines = open(path, encoding="utf-8").read().split("\n")
    if lines[-1] != "": raise ValueError("the file must end with LF")
    lines = lines[:-1]
    samples, i = [], 0
    while i < len(lines):
        l = lines[i]
        if l == "" or l.startswith("#"): i += 1; continue
        if not l.startswith("sample "): raise ValueError("line %d: %r" % (i + 1, l))
        name = l[7:]; i += 1
        files, diags = [], []
        while lines[i] == "file" or lines[i].startswith("file "):
            p, _ = unescape(lines[i][5:]); i += 1
            buf = []
            while lines[i].startswith("|"):
                t, nonl = unescape(content(lines[i]), True)
                if nonl and lines[i + 1].startswith("|"):
                    raise ValueError("line %d: a final \\ only on the last content line" % (i + 1))
                buf.append(t + ("" if nonl else "\n")); i += 1
            files.append(R.File(p, "".join(buf)))
        while lines[i] != "expect":
            l = lines[i]; i += 1
            kw = l.split(" ", 1)[0]
            if kw in ("error", "warning"):
                (code,), text = split_rest(l, kw, 1)
                diags.append(dict(severity=kw, code=code, message=unescape(text)[0], secondary=[], notes=[], help=[]))
            elif kw in ("primary", "secondary", "edit"):
                (f, rng), text = split_rest(l, kw, 2)
                a, b = map(int, rng.split(".."))
                if a > b: raise ValueError("line %d: start > end" % i)
                lab = {"file": int(f) - 1, "range": (a, b), "text": unescape(text)[0]}
                if not 0 <= lab["file"] < len(files): raise ValueError("line %d: undeclared file" % i)
                if kw == "primary": diags[-1]["primary"] = lab
                elif kw == "secondary": diags[-1]["secondary"].append(lab)
            elif kw in ("note", "help"):
                _, text = split_rest(l, kw, 0)
                diags[-1]["notes" if kw == "note" else "help"].append(unescape(text)[0])
            elif kw == "fix":
                pass
            else:
                raise ValueError("line %d: %r" % (i, l))
        i += 1
        exp = []
        while lines[i] != "end":
            exp.append(content(lines[i]) + "\n"); i += 1
        i += 1
        samples.append((name, files, diags, "".join(exp)))
    return samples


def main():
    args = sys.argv[1:]
    if len(args) != 3 or args[0] != "--width":
        raise SystemExit("usage: samples.py --width WIDTH_TXT FILE")
    R.init(args[1])
    ok = failed = 0
    for name, files, diags, exp in parse(args[2]):
        got = R.render(diags, files)
        if got == exp:
            ok += 1
            continue
        failed += 1
        print("FAIL " + name, file=sys.stderr)
        for title, text in (("expected", exp), ("actual", got)):
            print("  " + title + ":", file=sys.stderr)
            for l in text.split("\n")[:-1]:
                print("  | " + l if l else "  |", file=sys.stderr)
    print("samples: %d ok, %d failed" % (ok, failed))
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
