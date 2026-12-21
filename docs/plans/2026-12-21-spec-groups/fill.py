"""spec-groups U3: fill the @@SLOT places of docs/spec/unsafe.md from slots.md (the FFI-author text).
Usage: python3 fill.py ROOT BASE [SLOTS]        (runs with the host's python3; flake.nix provides none)
  BASE   as for verbatim.py: the commit the stage branch starts from (`git merge-base main HEAD`).
  SLOTS  defaults to slots.md next to this script.
slots.md: text outside blocks is free. A block starts with a line `@@BLOCK <slot-id>` and ends with a line `@@END`.
The slot ids are exactly N1, G5, 扱わないもの, G0, G4-N4-G2-G3 and 安全なAPIで包む, each once. The blocks 扱わないもの
and 安全なAPIで包む start with their own heading line (`## 扱わないもの`, `## 安全なAPIで包む`).
The script finds each slot by aligning unsafe.md with move.py's template built from BASE, refuses unless every slot
is still empty, and inserts each block (leading and trailing blank lines dropped) right before the line that follows
the slot; a block that ends before a heading gets one blank line after it. Afterwards `verbatim.py ROOT BASE --s2`
must print OK."""
import os, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import move

IDS = ["N1", "G5", "扱わないもの", "G0", "G4-N4-G2-G3", "安全なAPIで包む"]
HEAD = {"扱わないもの": "## 扱わないもの", "安全なAPIで包む": "## 安全なAPIで包む"}

def read(path):
    """The blocks of `path` as {slot id: [lines]}, with leading and trailing blank lines dropped."""
    blocks, current, lines = {}, None, []
    for n, line in enumerate(open(path, encoding="utf-8").read().split("\n"), 1):
        s = line.strip()
        if s.startswith("@@BLOCK "):
            if current is not None: sys.exit(f"{path}:{n}: @@BLOCK inside the block {current}")
            current, lines = s[len("@@BLOCK "):].strip(), []
            if current not in IDS: sys.exit(f"{path}:{n}: unknown slot id {current}")
            if current in blocks: sys.exit(f"{path}:{n}: a second block {current}")
        elif s == "@@END":
            if current is None: sys.exit(f"{path}:{n}: @@END outside a block")
            while lines and not lines[0].strip(): lines.pop(0)
            while lines and not lines[-1].strip(): lines.pop()
            if not lines: sys.exit(f"{path}:{n}: the block {current} is empty")
            if current in HEAD and lines[0].rstrip() != HEAD[current]:
                sys.exit(f"{path}: the block {current} must start with `{HEAD[current]}`")
            blocks[current] = [l.rstrip() for l in lines]; current = None
        elif current is not None:
            lines.append(line)
    if current is not None: sys.exit(f"{path}: the block {current} has no @@END")
    missing = [i for i in IDS if i not in blocks]
    if missing: sys.exit(f"{path}: no block for {', '.join(missing)}")
    return blocks

if __name__ == "__main__":
    root, base = sys.argv[1], sys.argv[2]
    path = sys.argv[3] if len(sys.argv) > 3 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "slots.md")
    blocks = read(path)
    show = lambda n: subprocess.run(["git", "-C", root, "show", f"{base}:docs/spec/{n}"], check=True, capture_output=True).stdout
    template = move.build(move.check("declarations.md", show("declarations.md")), move.check("stdlib.md", show("stdlib.md")))
    target = os.path.join(root, "docs/spec/unsafe.md")
    lines = open(target, encoding="utf-8").read().split("\n")
    spans, error = move.align(template["unsafe.md"], lines)
    if error: sys.exit(f"unsafe.md does not match the template: {error}")
    slots = [(pid, content, anchor) for kind, pid, content, anchor in spans if kind == "SLOT"]
    if [pid for pid, _, _ in slots] != IDS: sys.exit(f"unexpected slots {[pid for pid, _, _ in slots]}")
    filled = [pid for pid, content, _ in slots if content]
    if filled: sys.exit(f"already filled: {', '.join(filled)}")
    for pid, _, anchor in reversed(slots):            # bottom up, so earlier line numbers stay valid
        at = anchor - 1 if anchor is not None else len(lines)
        new = blocks[pid] + ([""] if at < len(lines) and lines[at].startswith("#") else [])
        lines[at:at] = new
    open(target, "w", encoding="utf-8").write("\n".join(lines))
    print(f"filled {len(slots)} slots from {path}")
