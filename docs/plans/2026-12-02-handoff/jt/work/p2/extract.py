#!/usr/bin/env python3
"""Extract every #[test] of the 13 VM files and eml_rows/tests/gui.rs with its doc and construct flags.
Throwaway harness for JT-1 part 2 (a). Usage: extract.py <repo> <out.tsv>"""
import re, sys, os, json

repo, out = sys.argv[1], sys.argv[2]
files = [("eml_vm", f) for f in "run api tasks roots par chan io signal pinned seat ffi ffi_abandon workers".split()]
files.append(("eml_rows", "gui"))

FLAGS = {
    "Machine::new": r"\bMachine::new\b|AnyMachine::new|Machine::<",
    "with_driver": r"with_driver",
    "extend": r"\.extend\(|extend_with|\.append\(",
    "session": r"session|Session",
    "recover": r"recover",
    "placed": r"\bplaced\b|placed_jobs",
    "preempt": r"preempt",
    "Seeded": r"Seeded|with_seed|seed",
    "Seat": r"\bSeat\b|Seat::",
    "workers": r"workers|run_on\(|run_real_on\(|Limits \{|with_workers",
    "real": r"thread::sleep|Instant::now|real_clock|RealClock|run_real|Clock::Real|real\(",
    "interrupt": r"interrupt|SIGINT|SIGTERM|terminate",
    "exit": r"\bexit\b|Exit",
    "Err": r"Err\(|is_err|RuntimeError::",
    "disasm": r"disassemble|disasm",
    "spawn": r"thread::spawn|thread::scope|Builder::new",
    "should_panic": r"should_panic",
}

rows = []
for crate, name in files:
    path = os.path.join(repo, "crates", crate, "tests", name + ".rs")
    lines = open(path).read().split("\n")
    modstack = []  # (indent, name)
    i = 0
    while i < len(lines):
        l = lines[i]
        m = re.match(r"^(\s*)(pub )?mod (\w+) \{", l)
        if m:
            modstack.append((len(m.group(1)), m.group(3)))
        m2 = re.match(r"^(\s*)\}\s*$", l)
        if m2 and modstack and len(m2.group(1)) == modstack[-1][0]:
            modstack.pop()
        if re.match(r"^\s*#\[test\]", l):
            # collect attributes above and doc
            attrs = []
            j = i - 1
            while j >= 0 and re.match(r"^\s*#\[", lines[j]):
                attrs.append(lines[j].strip()); j -= 1
            doc = []
            while j >= 0 and re.match(r"^\s*///", lines[j]):
                doc.insert(0, re.sub(r"^\s*/// ?", "", lines[j])); j -= 1
            k = i + 1
            while not re.match(r"^\s*(async )?fn ", lines[k]):
                if re.match(r"^\s*#\[", lines[k]): attrs.append(lines[k].strip())
                k += 1
            fm = re.match(r"^(\s*)fn (\w+)", lines[k])
            ind = fm.group(1)
            fname = fm.group(2)
            e = k + 1
            while e < len(lines) and not re.match("^" + ind + r"\}\s*$", lines[e]):
                e += 1
            body = "\n".join(lines[k:e + 1])
            flags = [f for f, rx in FLAGS.items() if re.search(rx, body + "\n" + "\n".join(attrs))]
            path_name = "::".join([name] + [m[1] for m in modstack] + [fname])
            rows.append({"crate": crate, "file": name, "test": path_name, "line": k + 1,
                         "end": e + 1, "attrs": attrs, "doc": " ".join(doc), "flags": flags})
            i = e
        i += 1

json.dump(rows, open(out, "w"), ensure_ascii=False, indent=0)
from collections import Counter
print(Counter(r["file"] for r in rows))
print(len(rows))
