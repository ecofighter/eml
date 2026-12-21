"""The analysis half of the SC-4 check of the diag-render plan. sc4.sh calls it; see the plan, section 5.

  sc4.py selftest DIR   DIR holds crates/eml_cli/tests/snapshots and crates/eml_syntax/tests of one revision; parses
                        their rendered diagnostics in the old (ariadne) format
  sc4.py check WORK     WORK is sc4.sh's work directory: base.samples, tree.samples, base/tree, tree/tree,
                        fuzz.txt, fuzz.status

Each leg prints one line and the script exits 1 when any leg fails. Every parser fails on a line it does not classify.
"""
import os
import re
import subprocess
import sys

sys.dont_write_bytecode = True  # keep docs/plans free of __pycache__

HERE = os.path.dirname(os.path.abspath(__file__))
APP = os.path.dirname(HERE)
SNAPS = "crates/eml_cli/tests/snapshots"
INLINE = ["crates/eml_syntax/tests/lexer.rs", "crates/eml_syntax/tests/parser.rs"]
KINDS = {"check-fail": "check_fail", "run": "run", "run-fail": "run_fail"}


def read(path):
    # newline="" keeps every CR: the texts compared here are byte-exact
    with open(path, encoding="utf-8", newline="") as f:
        return f.read()


# ---------------------------------------------------------------- old format (ariadne 0.6, no colour, IndexType::Char)

O_HEAD = re.compile(r"^\[(E\d{4,})\] (Error|Warning): (.*)$")
O_LOC = re.compile(r"^ +(╭|├)─\[ (.+):(\d+):(\d+) \]$")
O_SRC = re.compile(r"^ *\d+ [│┆] .*$|^ *\d+ [│┆]$")
O_GUT = re.compile(r"^ +[│┆](.*)$")
O_NOTE = re.compile(r"^ +│ +(Help|Note|Note \d+): (.*)$")
O_END = re.compile(r"^─+╯$")
O_LBL = re.compile(r"╰─*(?:▶)? (.*)$")
O_FRAME = re.compile(r"^[ │┬─╭├╰▶┆]*$")


def parse_old(text):
    """Returns (diagnostics, unknown lines). A diagnostic is a dict of the facts B compares."""
    diags, unknown, cur = [], [], None
    for line in text.split("\n"):
        m = O_HEAD.match(line)
        if m:
            cur = dict(code=m[1], sev=m[2].lower(), msg=m[3], loc=None, labels=set(), notes=[], help=[])
            diags.append(cur)
            continue
        if cur is None:
            if line != "":
                unknown.append(line)
            continue
        if O_END.match(line):
            cur = None
            continue
        m = O_LOC.match(line)
        if m:
            if cur["loc"] is None:
                cur["loc"] = "%s:%s:%s" % (m[2], m[3], m[4])
            continue
        m = O_NOTE.match(line)
        if m:
            (cur["help"] if m[1] == "Help" else cur["notes"]).append(m[2])
            continue
        if O_SRC.match(line):
            continue
        m = O_GUT.match(line)
        if m:
            label = O_LBL.search(m[1])
            if label:
                if label[1] != "":
                    cur["labels"].add(label[1])
            elif not O_FRAME.match(m[1]):
                unknown.append(line)
            continue
        unknown.append(line)
    return diags, unknown


def old_region(kind, body):
    """The part of a snapshot body that holds old-format diagnostics."""
    if kind == "check_fail":
        return body
    stderr = body.split("--- stderr ---\n", 1)[1]
    ends = [m.end() for m in re.finditer(r"^─+╯\n", stderr, re.M)]
    return stderr[: ends[-1]] if ends else ""


# ---------------------------------------------------------------- new format (「表示」 R-7..R-12)

N_HEAD = re.compile(r"^(error|warning)\[(E\d{4,})\]:(?: (.*))?$")
N_LOC = re.compile(r"^ *(-->|:::) (.*):(\d+):(\d+)$")
N_GUT = re.compile(r"^ +\|$")
N_SRC = re.compile(r"^ *\d+ \|(?: .*)?$")
N_MARK = re.compile(r"^ +\| +(\^+|-+)(?: (.*))?$")
N_NOTE = re.compile(r"^ += (note|help):(?: (.*))?$")


def parse_new(text):
    diags, unknown, cur = [], [], None
    for line in text.split("\n"):
        m = N_HEAD.match(line)
        if m:
            cur = dict(code=m[2], sev=m[1], msg=m[3] or "", loc=None, labels=set(), notes=[], help=[])
            diags.append(cur)
            continue
        if line == "":
            continue
        if cur is None:
            unknown.append(line)
            continue
        m = N_LOC.match(line)
        if m:
            if m[1] == "-->":
                if cur["loc"] is not None:
                    unknown.append(line)
                cur["loc"] = "%s:%s:%s" % (m[2], m[3], m[4])
            continue
        if N_GUT.match(line) or line == "...":
            continue
        m = N_NOTE.match(line)
        if m:
            (cur["help"] if m[1] == "help" else cur["notes"]).append(m[2] or "")
            continue
        m = N_MARK.match(line)
        if m:
            if m[2]:
                cur["labels"].add(m[2])
            continue
        if N_SRC.match(line):
            continue
        unknown.append(line)
    return diags, unknown


def facts(d):
    return (d["code"], d["sev"], d["msg"], frozenset(d["labels"]), tuple(d["notes"]), tuple(d["help"]), d["loc"])


# ---------------------------------------------------------------- snapshot files and inline snapshots


def snapshot(path):
    """(header, body) of an insta file snapshot."""
    text = read(path)
    _, header, body = text.split("---\n", 2)
    return header, body


def kind_of(name):
    m = re.match(r"^integration__ui__(check_fail|run|run_fail)@", name)
    return m[1] if m else None


INLINE_LIT = re.compile(r'@r(#*)"(.*?)"\1\)', re.S)


def inline_blocks(path):
    """The rendered parts (after a `---` line) of the inline snapshots of one test file, in order."""
    out = []
    for m in INLINE_LIT.finditer(read(path)):
        lines = m[2].split("\n")
        if lines and lines[0].strip() == "":
            lines = lines[1:]
        if lines and lines[-1].strip() == "":
            lines = lines[:-1]
        indent = min((len(l) - len(l.lstrip(" ")) for l in lines if l.strip()), default=0)
        lines = [l[indent:] for l in lines]
        if "---" in lines:
            rest = "\n".join(lines[lines.index("---") + 1:])
            out.append(rest)
    return out


# ---------------------------------------------------------------- dumps (facts.rs output)


def parse_dump(path):
    """{snapshot file name: (input text, expect text, name)} in dump order."""
    out = {}
    lines = read(path).split("\n")
    assert lines[-1] == ""
    i, rel = 0, None
    while i < len(lines) - 1:
        line = lines[i]
        if line.startswith("# ") and not line.startswith("# sc4"):
            rel = line[2:]
            i += 1
            continue
        if not line.startswith("sample "):
            i += 1
            continue
        start = i
        while lines[i] != "expect":
            i += 1
        given = "\n".join(lines[start:i]) + "\n"
        i += 1
        expect = []
        while lines[i] != "end":
            expect.append(("" if lines[i] == "|" else lines[i][2:]) + "\n")
            i += 1
        i += 1
        parts = rel.split("/")
        snap = "integration__ui__%s@%s__%s.snap" % (KINDS[parts[0]], parts[1], parts[2])
        assert snap not in out, snap
        out[snap] = (given, "".join(expect), line[7:])
    return out


# ---------------------------------------------------------------- the legs


def selftest(root):
    snaps = os.path.join(root, SNAPS)
    nfiles = ndiags = nunknown = 0
    for name in sorted(os.listdir(snaps)):
        kind = kind_of(name)
        if kind is None:
            continue
        _, body = snapshot(os.path.join(snaps, name))
        region = old_region(kind, body)
        if not any(O_HEAD.match(l) for l in region.split("\n")):
            continue
        diags, unknown = parse_old(region.rstrip("\n"))
        nfiles += 1
        ndiags += len(diags)
        nunknown += len(unknown)
        for line in unknown[:3]:
            print("unknown in %s: %r" % (name, line), file=sys.stderr)
    ifiles = idiags = 0
    for rel in INLINE:
        blocks = inline_blocks(os.path.join(root, rel))
        n = 0
        for block in blocks:
            diags, unknown = parse_old(block)
            n += len(diags)
            nunknown += len(unknown)
            for line in unknown[:3]:
                print("unknown in %s: %r" % (rel, line), file=sys.stderr)
        if n:
            ifiles += 1
            idiags += n
    print("old format: %d files, %d diagnostics, %d unknown lines; inline: %d files, %d diagnostics"
          % (nfiles, ndiags, nunknown, ifiles, idiags))
    return nunknown == 0


def check(work):
    ok = True
    base = parse_dump(os.path.join(work, "base.samples"))
    tree = parse_dump(os.path.join(work, "tree.samples"))
    base_tree = os.path.join(work, "base", "tree")
    tree_tree = os.path.join(work, "tree", "tree")

    # A: the data the renderer receives is the same
    same = list(base) == list(tree) and all(base[k][0] == tree[k][0] for k in base)
    print("A facts: %d entries, %s" % (len(tree), "identical" if same else "DIFFERENT"))
    if not same:
        ok = False
        for k in base:
            if k not in tree or base[k][0] != tree[k][0]:
                print("  A differs: " + k, file=sys.stderr)

    # D: the prototype renders every real diagnostic as the Rust renderer of TREE does
    run = subprocess.run(
        [sys.executable, "-I", os.path.join(APP, "proto", "samples.py"), "--width",
         os.path.join(tree_tree, "crates", "eml_diagnostics", "width.txt"), os.path.join(work, "tree.samples")],
        capture_output=True, text=True)
    m = re.search(r"samples: (\d+) ok, (\d+) failed", run.stdout)
    if m and run.returncode == 0:
        print("D python: %s samples ok, 0 failed" % m[1])
    else:
        ok = False
        print("D python: FAILED " + (m[0] if m else run.stdout.strip()))
        sys.stderr.write(run.stderr[:20000])

    # F: random samples (sc4.sh ran the Rust sample test on them)
    status = read(os.path.join(work, "fuzz.status")).strip()
    count = sum(1 for l in read(os.path.join(work, "fuzz.txt")).split("\n") if l.startswith("sample "))
    if status == "ok":
        print("F fuzz: %d samples ok, 0 failed" % count)
    else:
        ok = False
        print("F fuzz: FAILED (see %s)" % os.path.join(work, "fuzz.log"))

    # S: the changed snapshots are exactly those with diagnostics, and they equal the dumps
    bs, ts = os.path.join(base_tree, SNAPS), os.path.join(tree_tree, SNAPS)
    bnames, tnames = set(os.listdir(bs)), set(os.listdir(ts))
    added, deleted = sorted(tnames - bnames), sorted(bnames - tnames)
    changed = sorted(n for n in bnames & tnames if read(os.path.join(bs, n)) != read(os.path.join(ts, n)))
    expected = sorted(k for k in base if base[k][1] != "")
    problems = []
    if changed != expected:
        problems.append("changed set != snapshots with diagnostics: extra %s, missing %s"
                        % (sorted(set(changed) - set(expected))[:5], sorted(set(expected) - set(changed))[:5]))
    # insta writes the current expression into a rewritten file's header, so `expression:` may change to the
    # expression an unchanged snapshot of the same kind already has; every other header line stays
    current = {}
    for n in sorted(tnames - set(changed)):
        kind = kind_of(n)
        if kind:
            current.setdefault(kind, set()).update(l for l in snapshot(os.path.join(ts, n))[0].split("\n")
                                                   if l.startswith("expression: "))
    for n in changed:
        kind = kind_of(n)
        bh, bb = snapshot(os.path.join(bs, n))
        th, tb = snapshot(os.path.join(ts, n))
        bl, tl = bh.split("\n"), th.split("\n")
        drop = lambda ls: [l for l in ls if not l.startswith("expression: ")]
        if drop(bl) != drop(tl):
            problems.append(n + ": header")
        texp = [l for l in tl if l.startswith("expression: ")]
        bexp = [l for l in bl if l.startswith("expression: ")]
        if texp != bexp and not (len(texp) == 1 and texp[0] in current.get(kind, set())):
            problems.append(n + ": expression line")
        if n not in base or n not in tree:
            problems.append(n + ": no dump entry")
            continue
        bexpect, texpect = base[n][1], tree[n][1]
        if kind == "check_fail":
            if bb.rstrip() != bexpect.rstrip() or tb.rstrip() != texpect.rstrip():
                problems.append(n + ": body != dump")
        else:
            bout, berr = bb.split("--- stderr ---\n", 1)
            tout, terr = tb.split("--- stderr ---\n", 1)
            if bout != tout:
                problems.append(n + ": stdout")
            if not berr.startswith(bexpect) or not terr.startswith(texpect):
                problems.append(n + ": stderr does not start with the dump")
            elif berr[len(bexpect):].rstrip() != terr[len(texpect):].rstrip():
                problems.append(n + ": rest of stderr")
    if added or deleted:
        problems.append("added %s, deleted %s" % (added[:5], deleted[:5]))
    nc = sum(1 for n in changed if kind_of(n) == "check_fail")
    nr = sum(1 for n in changed if kind_of(n) == "run")
    other = len(changed) - nc - nr
    if problems or other:
        ok = False
        print("S snapshots: FAILED")
        for p in problems[:40]:
            print("  S " + p, file=sys.stderr)
    else:
        print("S snapshots: %d changed (%d check_fail, %d run), %d added, %d deleted, all equal to the dumps"
              % (len(changed), nc, nr, len(added), len(deleted)))

    # B: the same facts in the old text (BASE snapshot) and the new text (TREE snapshot)
    bad = []
    nfiles = ndiags = 0
    for n in changed:
        kind = kind_of(n)
        _, bb = snapshot(os.path.join(bs, n))
        _, tb = snapshot(os.path.join(ts, n))
        old_text = old_region(kind, bb)
        new_text = tb if kind == "check_fail" else tb.split("--- stderr ---\n", 1)[1][: len(tree.get(n, ("", ""))[1])]
        od, ou = parse_old(old_text.rstrip("\n"))
        nd, nu = parse_new(new_text.rstrip("\n"))
        nfiles += 1
        ndiags += len(nd)
        if ou or nu or [facts(d) for d in od] != [facts(d) for d in nd]:
            bad.append((n, ou[:2], nu[:2]))
    ifiles = idiags = 0
    for rel in INLINE:
        ob = inline_blocks(os.path.join(base_tree, rel))
        nb = inline_blocks(os.path.join(tree_tree, rel))
        od = [d for b in ob for d in parse_old(b)[0]]
        nd = [d for b in nb for d in parse_new(b)[0]]
        unknown = [u for b in ob for u in parse_old(b)[1]] + [u for b in nb for u in parse_new(b)[1]]
        if od or nd:
            ifiles += 1
            idiags += len(nd)
        if unknown or [facts(d) for d in od] != [facts(d) for d in nd]:
            bad.append((rel, unknown[:2], []))
    if bad:
        ok = False
        print("B old/new: FAILED in %d files" % len(bad))
        for b in bad[:20]:
            print("  B %s %r %r" % b, file=sys.stderr)
    else:
        print("B old/new: %d files, %d diagnostics agree; inline: %d files, %d diagnostics agree"
              % (nfiles, ndiags, ifiles, idiags))
    return ok


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "selftest":
        sys.exit(0 if selftest(sys.argv[2]) else 1)
    if len(sys.argv) == 3 and sys.argv[1] == "check":
        sys.exit(0 if check(sys.argv[2]) else 1)
    raise SystemExit("usage: sc4.py selftest DIR | sc4.py check WORK")


if __name__ == "__main__":
    main()
