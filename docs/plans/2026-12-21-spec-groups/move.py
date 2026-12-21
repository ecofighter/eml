"""spec-groups: move the blocks of the move map verbatim (base 6f8cbe6b3) and apply the in-file reference rewrites.
Usage: python3 move.py ROOT        (runs with the host's python3; flake.nix provides none)
New text is written as lines starting with "@@NEW " followed by an id; the implementer replaces each with the
Japanese text of the plan's new-text table before committing (verbatim.py fails while any @@NEW remains)."""
import hashlib, os, re, sys
BLOB = {"declarations.md": "82222f275ffdd1043e5411d7ee6252281586a491", "stdlib.md": "f4fdcf7016baf0f73d7ae265644673bccee3ae4c"}

def check(name, data):
    blob = hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()
    assert blob == BLOB[name], f"{name} is not the base blob; the line map applies only to 6f8cbe6b3"
    return data.decode().split("\n")

def read(spec, name): return check(name, open(os.path.join(spec, name), "rb").read())

def build(D, S):
    """The four files as line lists, with @@NEW and @@SLOT placeholder lines."""
    def d(a, b): return D[a - 1:b]          # inclusive, 1-based
    def s(a, b): return S[a - 1:b]

    def sub(lines, old, new, count=1):
        """Replace `old` by `new` in exactly `count` of `lines` (in-file reference rewrites)."""
        out, n = [], 0
        for l in lines:
            if old in l:
                l = l.replace(old, new); n += 1
            out.append(l)
        assert n == count, (old, n)
        return out

    def heading(level, text): return ["#" * level + " " + text, ""]

    # ---- internal.md ----
    I = ["# 内部の機能", "", "@@NEW I-label", ""]
    I += heading(2, "範囲") + ["@@NEW I-scope", ""]
    ext = d(103, 141)
    ext = sub(ext, "(下の「`unsafe`の許し」)", "([unsafeの機能](unsafe.md)の「`unsafe`の許し」)")
    ext = sub(ext, "下の「`instance`」", "[宣言](declarations.md)の「`instance`」")
    ext = sub(ext, "[標準ライブラリ](stdlib.md) の「extern の境界」", "下の「extern の境界」")
    I += heading(2, "`extern`") + ext + [""]
    I += heading(2, "組み込みの表") + ["@@NEW I-table", ""]
    eb = s(34, 44)
    eb = sub(eb, "[宣言](declarations.md)の「`extern`」", "上の「`extern`」", 2)
    I += heading(2, "extern の境界") + eb + [""]
    I += heading(2, "stdのexternの行") + ["@@NEW N-I4", ""]
    I += heading(3, "`core.Prelude`の行") + s(54, 54) + [""]
    asy = s(1134, 1186)
    asy = sub(asy, "[宣言](declarations.md)の「`extern`」", "上の「`extern`」")
    asy = sub(asy, "(下の「操作の予算」)", "([標準ライブラリ](stdlib.md)の「操作の予算」)")
    I += heading(3, "`std.Async`の行") + asy + [""]
    I += heading(3, "`std.Chan`の行") + s(1389, 1437) + [""]
    I += heading(3, "`std.Net`の行") + s(1583, 1610) + [""]
    I += heading(3, "`std.Stream`の行") + s(1661, 1682) + [""]
    exe = s(1731, 1749)
    exe = sub(exe, "(上の「起動」)", "([標準ライブラリ](stdlib.md)の「起動」)")
    I += heading(3, "`std.Exec`の行") + exe + [""]
    I += heading(3, "`std.Tls`の行") + s(1833, 1851) + [""]
    I += heading(3, "`std.Gui`の行") + s(2000, 2018) + [""] + s(1973, 1973) + [""] + s(2020, 2020) + [""]
    cross = s(1133, 1133) + s(1187, 1191) + s(821, 821)
    cross = sub(cross, "(下の「`std.Net`」)", "([標準ライブラリ](stdlib.md)の「`std.Net`」)")
    cross = sub(cross, "下の「`std.Gui`」", "[標準ライブラリ](stdlib.md)の「`std.Gui`」")
    cross = sub(cross, "(下の「`std.Signal`」)", "([標準ライブラリ](stdlib.md)の「`std.Signal`」)")
    cross = sub(cross, "(上の「パイプライン」)", "([標準ライブラリ](stdlib.md)の「パイプライン」)")
    I += heading(2, "stdのモジュールをまたぐ面") + cross + [""]
    I += heading(2, "隠したexternの操作") + ["@@NEW I-hidden"]

    # ---- unsafe.md ----
    U = ["# unsafeの機能", "", "@@NEW U-label", ""]
    U += heading(2, "範囲") + ["@@NEW U-scope", ""]
    perm = sub(d(279, 284), "(上の「宣言する側の約束」)", "(下の「宣言する側の約束」)")
    U += heading(2, "`unsafe`の許し") + perm + [""]
    U += heading(2, '`extern "C"`') + d(145, 175) + [""]
    U += heading(2, "`link`") + d(177, 184) + [""]
    U += heading(2, "ハンドルの型") + d(186, 190) + ["@@SLOT N1"] + d(191, 192) + [""]
    U += heading(2, "Cの名前の規則") + d(196, 209) + [""]
    U += heading(2, "型の対応") + d(213, 236) + ["@@SLOT G5"] + d(237, 246) + [""]
    U += heading(2, "範囲とnull") + d(258, 262) + [""]
    U += heading(2, "`pure`の約束") + d(264, 264) + [""]
    U += heading(2, "`blocking`の宣言") + d(248, 256) + [""]
    U += ["@@SLOT 扱わないもの"]
    U += heading(2, "宣言する側の約束") + d(268, 269) + ["@@SLOT G0"] + d(270, 273) + ["@@SLOT G4-N4-G2-G3"] + d(274, 275) + [""]
    U += ["@@SLOT 安全なAPIで包む"]
    U += heading(2, "道具との関係") + ["@@NEW U-tools"]
    # @@SLOT lines mark where the FFI-author unit inserts S2's text (and the section heads 扱わないもの, 安全なAPIで包む);
    # move.py drops them, verbatim.py --s2 requires them filled.

    # ---- declarations.md ----
    D2 = D[:100] + D[285:]                    # drops l.101-285
    D2[4] = "@@NEW D-scope"                   # l.5, the scope sentence
    D2 = sub(D2, "(下の「`extern`」)", "([内部の機能](internal.md)の「`extern`」)")
    D2 = sub(D2, "(上の「`extern`」)", "([内部の機能](internal.md)の「`extern`」)", 2)

    # ---- stdlib.md ---- (edits from the bottom up so earlier line numbers stay valid)
    S2 = list(S)
    def replace(a, b, new): S2[a - 1:b] = new
    replace(2000, 2021, ["@@NEW S-gui", ""])
    replace(1973, 1974, [])
    replace(1833, 1851, ["@@NEW S-tls"])
    replace(1731, 1749, ["@@NEW S-exec"])
    replace(1661, 1682, ["@@NEW S-stream"])
    replace(1583, 1610, ["@@NEW S-net"])
    replace(1389, 1438, ["@@NEW S-chan", ""])
    replace(1133, 1191, ["@@NEW S-async"])
    replace(821, 821, ["@@NEW S-proc"])
    replace(54, 54, ["@@NEW S-prelude"])
    replace(32, 47, [])                       # extern の境界; l.46 goes to the intro below
    S2[4:5] = [S[4], "", S[45]]               # l.5 intro paragraph, then l.46 (string positions, argument order)
    S2 = sub(S2, "(上の「extern の境界」)", "([内部の機能](internal.md)の「extern の境界」)")   # l.309
    S2 = sub(S2, "(上の「extern の境界」の番兵)", "([内部の機能](internal.md)の「extern の境界」の番兵)", 2)
    S2 = sub(S2, "が包む (下の「`std.Chan`」)", "が包む ([内部の機能](internal.md)の「stdのモジュールをまたぐ面」)")
    S2 = sub(S2, "(上の「`std.Async`」の `io_wait`)", "([内部の機能](internal.md)の「stdのモジュールをまたぐ面」の `io_wait`)")
    S2 = sub(S2, "も同じである ([宣言](declarations.md)の「`extern \"C\"`」)", "も同じである ([unsafeの機能](unsafe.md)の「`blocking`の宣言」)")    # l.1227
    S2 = sub(S2, "デッドロックする ([宣言](declarations.md) の「`extern \"C\"`」)", "デッドロックする ([unsafeの機能](unsafe.md)の「`blocking`の宣言」)")  # l.1659
    S2 = sub(S2, "`signal_wait` を通す (上の「`std.Async`」)", "`signal_wait` を通す ([内部の機能](internal.md)の「stdのモジュールをまたぐ面」)")

    return {"internal.md": I, "unsafe.md": U, "declarations.md": D2, "stdlib.md": S2}

# The template comparison that verbatim.py and fill.py share.
PREFIX = re.compile(r"(\[[^\]]*\]\([^)]*\.md\)\s*|(?:docs/[\w./-]+|[\w.-]+)\.md\s*|[上下])の「[^」]*」")
def norm(line):
    """A line as the template comparison sees it: every citation is one mark (rewrite.py's re-points change only
    citations), and a `位置づけ:` line counts up to its first `。` (the group sentence comes in a later unit)."""
    line = line.rstrip()
    if line.startswith("位置づけ:"): return line.split("。")[0]
    return PREFIX.sub("§", line)

def align(template, actual):
    """Match a file's lines `actual` (list of str) to its template, blank lines ignored. Returns (spans, error):
    spans is a list of (kind, id, content, anchor) for every placeholder, where content is the [(line number, text)]
    it took and anchor the line number of the next template line (None at the end of the file); error is None or the
    first mismatch."""
    T = [l for l in template if l.strip()]
    A = [(n, l) for n, l in enumerate(actual, 1) if l.strip()]
    spans, i, j = [], 0, 0
    while i < len(T):
        t = T[i]
        if t.startswith(("@@NEW ", "@@SLOT ")):
            kind, pid = t.split(" ", 1)
            anchor = T[i + 1] if i + 1 < len(T) else None
            k = j
            while k < len(A) and (anchor is None or norm(A[k][1]) != norm(anchor)): k += 1
            if anchor is not None and k == len(A): return spans, f"the line after {t} is missing: {anchor[:100]}"
            spans.append((kind[2:], pid, A[j:k], A[k][0] if k < len(A) else None)); j = k; i += 1
            continue
        if j < len(A) and norm(A[j][1]) == norm(t): i += 1; j += 1; continue
        got = f"{A[j][0]}: {A[j][1][:100]}" if j < len(A) else "end of file"
        return spans, f"{got}\n     expected: {t[:100]}"
    if j < len(A): return spans, f"{A[j][0]}: lines after the end of the template: {A[j][1][:100]}"
    return spans, None

if __name__ == "__main__":
    ROOT = sys.argv[1]
    SPEC = os.path.join(ROOT, "docs/spec")
    files = build(read(SPEC, "declarations.md"), read(SPEC, "stdlib.md"))
    for name, lines in files.items():
        open(os.path.join(SPEC, name), "w").write("\n".join(l for l in lines if not l.startswith("@@SLOT ")))
    print("moved")
