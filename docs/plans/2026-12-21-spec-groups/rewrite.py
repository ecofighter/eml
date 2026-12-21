"""spec-groups: rewrite the citations of moved headings to their new files (and finer headings).
Usage: python3 rewrite.py ROOT [--dry]        (runs with the host's python3; flake.nix provides none)
Finds citations exactly as crates/eml_cli/tests/citations.rs does (same files, flattening, three forms, chains) and
rewrites the target path, the link text and, where REPOINT says so, the heading. Exits 1 on anything it cannot rewrite
mechanically (unknown link text, a chain whose members go to different files) and lists it for a manual edit."""
import hashlib, os, re, sys
ROOT = sys.argv[1]; DRY = "--dry" in sys.argv
ROOTFILES = ["CLAUDE.md", "README.md", "flake.nix", "rust-toolchain.toml", ".config/nextest.toml", ".github/workflows/ci.yml"]
DIRS = ["bench", "core", "crates", "docs", "nix", "std", "tests"]
SKIP = ("docs/plans", "docs/reports", "crates/eml_cli/tests/citations")
EXT = {".rs", ".em", ".md", ".py", ".sh", ".nix"}
BARE = ["docs/spec", "docs/implementation", "docs/future"]
# Moved headings (whitespace-free, as the checker compares) -> new file.
MOVED = {("declarations.md", "`extern`"): "internal.md", ("stdlib.md", "externの境界"): "internal.md"}
for h in ["`extern\"C\"`", "Cの名前の規則", "型の対応", "宣言する側の約束", "`unsafe`の許し"]:
    MOVED[("declarations.md", h)] = "unsafe.md"
# Re-points: (citing file, line of the 「, old heading) -> (new file, new heading as written). Lines are at base 6f8cbe6b3;
# declarations.md and stdlib.md are not listed: move.py edits them first, so their line numbers have changed.
REPOINT = {}
def rp(new_file, heading, *locs):
    for loc in locs:
        f, l, old = loc
        REPOINT[(f, l, old)] = (new_file, heading)
X = '`extern"C"`'
rp("unsafe.md", "`blocking`の宣言", ("CLAUDE.md", 126, X), ("docs/implementation/testing.md", 531, X),
   ("docs/implementation/status.md", 240, X), ("docs/implementation/status.md", 242, X), ("docs/implementation/status.md", 243, X),
   ("docs/spec/native.md", 921, X),
   ("crates/eml_runtime/src/rows/blocking/tasks.rs", 238, X), ("crates/eml_jit/tests/ffi.rs", 997, X))
rp("unsafe.md", "ハンドルの型", ("crates/eml_types/src/data.rs", 71, X), ("crates/eml_hir/src/hir.rs", 87, X),
   ("crates/eml_runtime/src/run.rs", 120, X), ("crates/eml_runtime/src/rows/blocking.rs", 75, X),
   ("crates/eml_runtime/src/rows/handle.rs", 61, X), ("crates/eml_jit/tests/ffi_abandon.rs", 259, X),
   ("docs/spec/native.md", 873, X), ("docs/spec/native.md", 896, X), ("tests/ui/run/async/blocking_fixture_cancelled.em", 5, X))
rp("unsafe.md", "`link`", ("crates/eml_hir/src/program.rs", 337, X), ("docs/spec/diagnostics.md", 129, X))
rp("unsafe.md", "Cの名前の規則", ("crates/eml_hir/src/lower/mod.rs", 394, X), ("crates/eml_extern/src/c.rs", 366, X),
   ("crates/eml_extern/src/c.rs", 398, X), ("docs/spec/native.md", 845, X))
rp("unsafe.md", "範囲とnull", ("docs/spec/native.md", 863, X))
rp("unsafe.md", "宣言する側の約束", ("docs/spec/native.md", 866, X))
# A-1 audit: module-heading citations whose subject is a row (internal.md「`std.X`の行」) or a cross-module function.
def rows(mod, *locs): rp("internal.md", f"`{mod}`の行", *[(f, l, f"`{mod}`") for f, l in locs])
rows("std.Async", ("crates/eml_extern/src/lib.rs", 1310), ("crates/eml_extern/src/lib.rs", 1587), ("docs/spec/core-ir.md", 278),
     ("docs/spec/core-ir.md", 279), ("docs/future/async.md", 62), ("std/Async.em", 359))
rows("std.Chan", ("crates/eml_extern/src/lib.rs", 1593))
rows("std.Net", ("crates/eml_sched/src/cells.rs", 3686), ("crates/eml_sched/src/cells.rs", 3812), ("crates/eml_sched/src/cells.rs", 3835),
     ("crates/eml_sched/src/cells.rs", 4059), ("crates/eml_sched/src/cells.rs", 4120), ("crates/eml_runtime/src/rows/task/stream.rs", 203),
     ("crates/eml_extern/src/lib.rs", 1640), ("docs/spec/core-ir.md", 280))
rows("std.Stream", ("crates/eml_sched/src/cells.rs", 3707), ("crates/eml_sched/src/cells.rs", 3856), ("crates/eml_sched/src/cells.rs", 4563),
     ("crates/eml_extern/src/lib.rs", 1831))
rows("std.Exec", ("crates/eml_sched/src/cells.rs", 4673), ("crates/eml_runtime/src/rows/task/exec.rs", 41), ("crates/eml_extern/src/lib.rs", 1984))
rows("std.Tls", ("crates/eml_runtime/src/rows/sync.rs", 348), ("crates/eml_extern/src/lib.rs", 2122), ("docs/spec/core-ir.md", 281),
     ("docs/spec/native.md", 767), ("docs/spec/tasks.md", 124))
rows("std.Gui", ("docs/spec/native.md", 782), ("std/Gui.em", 141))
# Second audit pass (whole comment blocks, statement located in the moved text): row implementations and row facts.
rows("std.Gui", ("crates/eml_runtime/src/gui.rs", 1), ("crates/eml_runtime/src/rows/sync.rs", 361))
rows("std.Tls", ("crates/eml_runtime/src/tls.rs", 1), ("crates/eml_runtime/src/rows/task/tls.rs", 86), ("std/Tls.em", 39))
CROSS = "stdのモジュールをまたぐ面"
rp("internal.md", CROSS, ("docs/spec/core-ir.md", 349, "`std.Async`"), ("docs/spec/tasks.md", 81, "`std.Async`"),
   ("docs/future/multicore.md", 105, "`std.Async`"), ("docs/future/async.md", 212, "`std.Gui`"), ("std/Async.em", 326, "`std.Net`"),
   ("crates/eml_extern/src/lib.rs", 2344, "`std.Async`"), ("crates/eml_core_ir/tests/externs.rs", 812, "`std.Async`"))
# Base blobs (6f8cbe6b3) of the files REPOINT keys by line: a pending re-point in a file that changed since is refused.
BASE_BLOB = {
    "CLAUDE.md": "6fed5dc132449628842ef4bc8e30a3405ee18f0e",
    "crates/eml_core_ir/tests/externs.rs": "ae1f804196ea98472667f240ed7510435c63ff56",
    "crates/eml_extern/src/c.rs": "8dd85424694a0dc5254ec3895960d5b1cb97dc61",
    "crates/eml_extern/src/lib.rs": "58011bf1b027ebca69df23fb1aedeee6a94e06db",
    "crates/eml_hir/src/hir.rs": "507bb3b012c70111987bbe9d4dd8eb69add5f11b",
    "crates/eml_hir/src/lower/mod.rs": "3050d311ebf46b1e3f2135193809799e816a3cac",
    "crates/eml_hir/src/program.rs": "edad7ef393d5609cb6e0f5d57ba5041e004a69e2",
    "crates/eml_jit/tests/ffi.rs": "4f652eaf736801f4782b86e4b961422a14beb5c5",
    "crates/eml_jit/tests/ffi_abandon.rs": "ba641b854821f5b678256c8dda1a85ef8cd4130e",
    "crates/eml_runtime/src/gui.rs": "c36405e34ee6ee9dba2a858a73b656ed4c17ad85",
    "crates/eml_runtime/src/rows/blocking.rs": "ad879f8e57bacffb950dc1b1f66e68845b08f65e",
    "crates/eml_runtime/src/rows/blocking/tasks.rs": "f9624aecf1016f65d9f595a56a80c5e2632d3d0e",
    "crates/eml_runtime/src/rows/handle.rs": "cd498d3d7b6e21b3edb1cb055bc53069c7307847",
    "crates/eml_runtime/src/rows/sync.rs": "157f9a855d10bdb417798e7fc20a5fd8f2a38c41",
    "crates/eml_runtime/src/rows/task/exec.rs": "15b7cdc566fca5b1e141643916dd1b5e85d0d4ea",
    "crates/eml_runtime/src/rows/task/stream.rs": "411bf6380ec825f286d9a9d91dd2fb80a7f2d211",
    "crates/eml_runtime/src/rows/task/tls.rs": "4ebf3a566efe9ad855a3aaa0ca614f34b0df8c27",
    "crates/eml_runtime/src/run.rs": "79f435a8644a7ec2315fc9325d2ace37b39d64e4",
    "crates/eml_runtime/src/tls.rs": "0031f24d65f0c6350b9fede67fa719ba272c9111",
    "crates/eml_sched/src/cells.rs": "00e61da04fb71ffc719455999cef89d92ca5a657",
    "crates/eml_types/src/data.rs": "0a2550f85aeb774a049673baf79f690950fe15e4",
    "docs/future/async.md": "a4bfbca3a6d15855f221058ae9d8ee34acb471e1",
    "docs/future/multicore.md": "0d04b523afa0eec6af8d2e26da4019c86f9b1466",
    "docs/implementation/status.md": "4f96ed5b032b8afe60d1c3223e4c9483b404c2ef",
    "docs/implementation/testing.md": "7381b64cb0a8d1262646dff18f47a4df5b57aae5",
    "docs/spec/core-ir.md": "fb18cebde4fc878f2a4a98757e9abd690f577399",
    "docs/spec/diagnostics.md": "f05b5e392195ea06d7849f9dd5ba6d06fa165dc1",
    "docs/spec/native.md": "5d19fb8d44f3580e3ea55668424d640ae1afd3da",
    "docs/spec/tasks.md": "5e31e771fccdab5fbff7c5a00d54c2937d0fd4fe",
    "std/Async.em": "827b36fd30b0b5f56a1a73777392db695ab185d9",
    "std/Gui.em": "efce84de160c2a9fd6032d43c2ec7ec16491a3f5",
    "std/Tls.em": "6b8ff134980cddbc98fc844ab4f6b5ef5ee5561f",
    "tests/ui/run/async/blocking_fixture_cancelled.em": "8b335ebba722018cd22a21e8f3816be9e7e04022",
}
TITLE = {"declarations.md": "宣言", "stdlib.md": "標準ライブラリ", "internal.md": "内部の機能", "unsafe.md": "unsafeの機能"}

def sources():
    out = [os.path.join(ROOT, f) for f in ROOTFILES if os.path.isfile(os.path.join(ROOT, f))]
    for d in DIRS:
        for dp, dns, fns in os.walk(os.path.join(ROOT, d)):
            rel = os.path.relpath(dp, ROOT)
            dns[:] = [x for x in dns if x != "target" and os.path.join(rel, x) not in SKIP]
            out += [os.path.join(dp, f) for f in fns if os.path.splitext(f)[1] in EXT]
    return out

def code_spans(line):
    code = [False] * len(line); frm = 0
    while (s := line.find("`", frm)) >= 0:
        run = len(line[s:]) - len(line[s:].lstrip("`"))
        e = line.find(line[s:s + run], s + run)
        if e < 0: break
        e += run
        code[s:e] = [True] * (e - s); frm = e
    return code

def flatten(path, text):
    """Like citations.rs's flatten, plus the offset in `text` of every kept character and its line number."""
    md = path.endswith(".md"); flat, code, at, lno = [], [], [], []; fenced = False; base = 0
    for n, raw in enumerate(text.split("\n"), 1):
        line = raw.lstrip(); off = base + len(raw) - len(line); prose = True
        if not md:
            prose = False
            for m in ["///", "//!", "//", "--", "#"]:
                if line.startswith(m): line = line[len(m):]; off += len(m); prose = True; break
        fence = prose and line.lstrip().startswith("```")
        if fence: fenced = not fenced
        spans = code_spans(line)
        for m in re.finditer(r"\S+", line):
            for i in range(m.start(), m.end()):
                flat.append(line[i]); code.append(fence or fenced or spans[i]); at.append(off + i); lno.append(n)
        base += len(raw) + 1
    return "".join(flat), code, at, lno

def citations(path, t, code):
    """(flat index of the path start, of the path end, of the link text start or None, heading start, heading end, chain)."""
    found = []
    for m in re.finditer("の「", t):
        a = m.start(); before = t[:a]; end = t.find("」", a + 2)
        if end < 0: continue
        if before.endswith(")"):
            o = before[:-1].rfind("](")
            if o < 0 or not before[o + 2:-1].endswith(".md"): continue
            ls = before.rfind("[", 0, o)
            target = os.path.normpath(os.path.join(os.path.dirname(path), before[o + 2:-1]))
            ps, pe = o + 2, a - 1; link = (ls + 1, o)
        elif before.endswith(".md"):
            i = len(before)
            while i > 0 and before[i - 1].isascii() and (before[i - 1].isalnum() or before[i - 1] in "_./-"): i -= 1
            p = before[i:]
            if p.startswith("docs/"): target = os.path.join(ROOT, p)
            elif len(p) > 3 and "/" not in p and not code[a - 1]:
                target = next((os.path.join(ROOT, d, p) for d in BARE if os.path.isfile(os.path.join(ROOT, d, p))), None)
                if not target: continue
            else: continue
            ps, pe = i, a; link = None
        else: continue
        group = [(target, ps, pe, link, a + 2, end)]
        nxt = end + 1
        while not code[nxt] if nxt < len(t) else False:
            j = next((j for j in ["と「", "、「", "「"] if t.startswith(j, nxt)), None)
            if j is None: break
            e = t.find("」", nxt + len(j))
            if e < 0: break
            group.append((target, None, None, None, nxt + len(j), e)); nxt = e + 1
        found.append(group)
    return found

manual, edits_total, files_changed, used, present = [], 0, 0, set(), set()
kinds = {"path": 0, "link text": 0, "heading": 0}
def blob(data): return hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()
for path in sorted(sources()):
    rel = os.path.relpath(path, ROOT)
    text = open(path, encoding="utf-8").read()
    at_base = blob(text.encode()) == BASE_BLOB.get(rel)
    t, code, at, lno = flatten(path, text)
    edits = []  # (start offset, end offset, replacement)
    for group in citations(path, t, code):
        target = os.path.relpath(group[0][0], ROOT)
        if not target.startswith("docs/spec/"): continue
        old_file = target[len("docs/spec/"):]
        dests = []
        for (_, _, _, _, hs, he) in group:
            h = t[hs:he]
            present.add((rel, lno[hs], old_file, h))
            key = (rel, lno[hs], h)
            if key in REPOINT:
                if not at_base: manual.append(f"{rel}:{lno[hs]}: changed since 6f8cbe6b3; re-derive the re-point")
                dests.append(REPOINT[key]); used.add(key)
            elif (old_file, h) in MOVED: dests.append((MOVED[(old_file, h)], None))
            else: dests.append((old_file, None))
        if all(d == (old_file, None) for d in dests): continue
        if len({d[0] for d in dests}) > 1:
            manual.append(f"{rel}:{lno[group[0][4]]}: chain goes to {sorted({d[0] for d in dests})}"); continue
        new_file = dests[0][0]
        _, ps, pe, link, _, _ = group[0]
        path_text = text[at[ps]:at[pe - 1] + 1]
        assert path_text.endswith(old_file), (rel, path_text)
        edits.append((at[pe - 1] + 1 - len(old_file), at[pe - 1] + 1, new_file)); kinds["path"] += 1
        if link:
            lt = text[at[link[0]]:at[link[1] - 1] + 1] if link[1] > link[0] else ""
            stem = old_file[:-3]
            if lt == TITLE[old_file]: new_lt = TITLE[new_file]
            elif lt == stem: new_lt = new_file[:-3]
            else: manual.append(f"{rel}:{lno[link[0]]}: link text [{lt}]"); continue
            edits.append((at[link[0]], at[link[1] - 1] + 1, new_lt)); kinds["link text"] += 1
        for (_, _, _, _, hs, he), (_, nh) in zip(group, dests):
            if nh is not None:
                edits.append((at[hs], at[he - 1] + 1, nh)); kinds["heading"] += 1
    if edits:
        edits.sort(reverse=True)
        for s, e, r in edits: text = text[:s] + r + text[e:]
        edits_total += len(edits); files_changed += 1
        if not DRY: open(path, "w", encoding="utf-8").write(text)
for k in sorted(set(REPOINT) - used):
    f, l, _ = k; nf, nh = REPOINT[k]
    if (f, l, nf, re.sub(r"\s", "", nh)) not in present: manual.append(f"unused re-point {k}")   # neither pending nor applied
print(f"{files_changed} files, {edits_total} edits (" + ", ".join(f"{v} {k}" for k, v in kinds.items()) + ")")
for m in manual: print("MANUAL", m)
sys.exit(1 if manual else 0)
