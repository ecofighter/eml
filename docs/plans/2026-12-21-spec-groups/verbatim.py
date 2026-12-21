"""spec-groups SC-3/SC-6: the four spec files equal move.py's template, and code changes are comment-only.
Usage: python3 verbatim.py ROOT BASE [--s2]        (runs with the host's python3; flake.nix provides none)
  BASE  the commit the stage branch starts from (`git merge-base main HEAD`); its declarations.md and stdlib.md must
        be the blobs of 6f8cbe6b3.
  --s2  after the FFI-author unit: every @@SLOT must equal, line for line (blank lines ignored), its block in
        slots.md next to this script (without --s2, every @@SLOT must be empty).
The template is move.py's output built from BASE. Each file must match it line by line (blank lines ignored), where
  - a line matches when equal after mapping every citation prefix (`[t](x.md)の「`, `x.md の「`, `上の「`, `下の「`) to
    one mark and the cited heading to a wildcard (rewrite.py's re-points), and a `位置づけ:` line is compared up to its
    first `。` (the group sentence comes in a later unit);
  - an `@@NEW id` line matches one or more new lines, and an `@@SLOT id` line zero (or, with --s2, one or more) new
    lines, up to the next template line. New lines hold no heading, except a slot's own heading (SLOT_HEAD).
It prints each placeholder's lines (file:first-last) and checks the citations NEW_CITES requires. Exit 0 iff every
file matches, every placeholder holds its required citations, every in-file 上の/下の reference names a heading on
that side, and every changed line of a code file outside docs/ differs only in its comment."""
import os, re, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fill, move

ROOT, BASE = sys.argv[1], sys.argv[2]; S2_DONE = "--s2" in sys.argv
SLOTS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "slots.md")
FILES = ("internal.md", "unsafe.md", "declarations.md", "stdlib.md")
# Required citations of each new text: (file named in the text, heading or None). A file of None means the same file.
INT = "internal.md"
NEW_CITES = {
    "I-label": [(None, "internalの群")], "N-I4": [(None, "[標準ライブラリ](stdlib.md)")], "U-label": [(None, "unsafeの群")],
    "I-hidden": [("modules.md", "標準ライブラリ"), ("effects.md", "組み込みの`IO`"), (None, "組み込みの`Panic`")],
    "U-tools": [("native.md", "ライブラリと記号"), (None, "`--link`"), (None, "`--load-only`"), (None, "実行系のライブラリ"),
                (None, "Cの関数の呼び出し"), (None, "`blocking`の呼び出し"), ("build.md", "利用者のライブラリ"),
                ("modules.md", "ライブラリの検査")],
    "D-scope": [(INT, "`extern`"), ("unsafe.md", None)],
    "S-prelude": [(INT, "`core.Prelude`の行")], "S-proc": [(INT, "stdのモジュールをまたぐ面")],
    "S-async": [(INT, "`std.Async`の行」と「stdのモジュールをまたぐ面")],   # one chain, so the checker sees both
    **{f"S-{m.lower()}": [(INT, f"`std.{m}`の行")] for m in ["Chan", "Net", "Stream", "Exec", "Tls", "Gui"]},
}
SLOT_HEAD = {"扱わないもの": "## 扱わないもの", "安全なAPIで包む": "## 安全なAPIで包む"}

def git(*args): return subprocess.run(["git", "-C", ROOT, *args], check=True, capture_output=True).stdout
def tree(name): return open(os.path.join(ROOT, "docs/spec", name), encoding="utf-8").read().split("\n")

def flat(s): return re.sub(r"\s", "", s)

failed = False
def fail(msg):
    global failed
    print("FAIL " + msg); failed = True

template = move.build(*(move.check(n, git("show", f"{BASE}:docs/spec/{n}")) for n in ("declarations.md", "stdlib.md")))
blocks = fill.read(SLOTS) if S2_DONE else {}
for name in FILES:
    spans, error = move.align(template[name], tree(name))
    for kind, pid, content, _ in spans:
        t = f"@@{kind} {pid}"
        span = f"{name}:{content[0][0]}-{content[-1][0]}" if content else f"{name}: (none)"
        print(f"{kind} {pid}: {len(content)} lines, {span}")
        if (kind == "NEW" or S2_DONE) and not content: fail(f"{name}: {t} is empty")
        if kind == "SLOT" and content and not S2_DONE: fail(f"{name}: {t} must stay empty before the FFI-author unit")
        allowed = SLOT_HEAD.get(pid) if kind == "SLOT" else None
        if allowed and content and content[0][1] != allowed: fail(f"{name}: {t} must start with `{allowed}`")
        for n, l in content:
            if l.startswith("#") and not (allowed and (n, l) == content[0]): fail(f"{name}:{n}: a new heading in {t}: {l}")
        text, last = flat(" ".join(l for _, l in content)), None
        for f, h in NEW_CITES.get(pid, []):
            f = f or last; last = f
            if f and f + ")" not in text and f + "の「" not in text: fail(f"{name}: {t} does not cite {f}")
            if h and (("「" + flat(h) + "」") if f else flat(h)) not in text: fail(f"{name}: {t} does not name {h}")
        if kind == "SLOT" and S2_DONE:
            for x in sorted(set(re.findall(r"「([^」]+)」", text))): print(f"    cites 「{x}」")
            want = [l.rstrip() for l in blocks[pid] if l.strip()] if pid in blocks else None
            got = [l.rstrip() for _, l in content]
            if want is None: fail(f"{SLOTS} has no block {pid}")
            elif got != want:
                at = next((k for k, (g, w) in enumerate(zip(got, want)) if g != w), min(len(got), len(want)))
                where = f"{content[at][0]}" if at < len(content) else "end"
                fail(f"{name}:{where}: {t} differs from its block in {SLOTS} at its non-blank line {at + 1}")
    if error: fail(f"{name}:{error}")

# In-file references (上の「X」, 下の「X」), which citations.rs does not check: in the four files, when X is a heading
# of any of them, it must be a heading of the same file on that side.
heads = {f: [(n, flat(l.lstrip("#"))) for n, l in enumerate(tree(f), 1) if l.startswith("#")] for f in FILES}
anyhead = {h for hs in heads.values() for _, h in hs}
for f in FILES:
    for n, l in enumerate(tree(f), 1):
        for side, x in re.findall(r"([上下])の「([^」]+)」", l):
            x = flat(x)
            if x in anyhead and not any(h == x and (m < n if side == "上" else m > n) for m, h in heads[f]):
                fail(f"in-file reference {f}:{n}: {side}の「{x}」")

# SC-6: outside docs/, a changed line of a code file differs only in its comment, and no line is added or removed.
MARK = {".rs": "//", ".em": "--", ".nix": "#", ".sh": "#", ".py": "#", ".toml": "#", ".yml": "#"}
for rel in git("diff", "--name-only", BASE, "--", ".", ":!docs", ":!*.md").decode().split():
    if rel == "crates/eml_cli/tests/citations.rs" or rel.startswith("crates/eml_cli/tests/citations/"):
        continue                                    # the group check and its sample (P-9) are code by design
    mark = MARK.get(os.path.splitext(rel)[1])
    old = git("show", f"{BASE}:{rel}").decode().split("\n")
    new = open(os.path.join(ROOT, rel), encoding="utf-8").read().split("\n")
    if mark is None or len(old) != len(new): fail(f"code change: {rel}"); continue
    for a, b in zip(old, new):
        if a != b and (a.find(mark) < 0 or a[:a.find(mark)] != b[:b.find(mark)]):
            fail(f"code change: {rel}: {b.strip()[:120]}")
print("FAIL" if failed else "OK")
sys.exit(1 if failed else 0)
