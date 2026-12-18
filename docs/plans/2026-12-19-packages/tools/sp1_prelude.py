#!/usr/bin/env python3
"""SP-1: rename the names `Prelude.X` to `core.Prelude.X` or `std.Prelude.X` (S1 §5, SP-1). Run from the repository root.
usage: sp1_prelude.py STD_PRELUDE_EM [--skip FILE=TEXT]... [--check] FILE...
STD_PRELUDE_EM is the new std/Prelude.em; its declared names form the std part.
--skip FILE=TEXT leaves every line of FILE that contains TEXT (eml source that writes the qualifier `Prelude.`).
Never touched: ```haskell blocks of .md files (eml), source lines echoed in .snap files, `Prelude.em`.
--check rewrites nothing, prints each line it would change, and exits 1 if there is one."""
import re, sys

def std_part(path):
    names = set()
    for line in open(path, encoding='utf-8'):
        if line.lstrip().startswith('--'):
            continue
        for rx in (r"^(?:pub )?(?:extern )?(?:effect|data) ([A-Z][A-Za-z0-9_']*)",
                   r"^(?:pub )?(?:extern )?([a-z_][A-Za-z0-9_']*) :",
                   r"^\s+\| ([A-Z][A-Za-z0-9_']*)",
                   r"^\s+(?:never |ctl |fn )?([a-z_][A-Za-z0-9_']*) :"):
            m = re.match(rx, line)
            if m:
                names.add(m.group(1))
    return names

CLASSES = {'Num', 'Div', 'Eq', 'Ord', 'Show', 'Bits'}
NAME = re.compile(r"(?<![A-Za-z0-9_.<>/'])Prelude\.")
IDENT = re.compile(r"[A-Za-z_][A-Za-z0-9_']*")
OPER = re.compile(r'[!%&*+/<=>?^|~:\-]+')
ECHO = re.compile(r'^\s*\d*\s*│|^> ')     # a source line echoed in a snapshot, or a REPL input

def eml_blocks(text):
    """Line numbers inside ```haskell blocks: the only Markdown blocks that hold eml (the same rule in all three tools)."""
    lines, inside = set(), None
    for no, line in enumerate(text.split('\n'), 1):
        if line.startswith('```'):
            inside = None if inside is not None else line[3:].strip()
        elif inside == 'haskell':
            lines.add(no)
    return lines

def item(text, i):
    m = re.match(r'([A-Za-z]+) (\S+)', text[i:])
    if m and m.group(1) in CLASSES:
        t = IDENT.match(m.group(2))
        return t.group(0) if t else '('
    m = IDENT.match(text, i) or OPER.match(text, i)
    return m.group(0) if m else ''

def rewrite(path, text, std, skips):
    lines = text.split('\n')
    keep = {no for no, line in enumerate(lines, 1) if any(s in line for s in skips)}
    if path.endswith('.md'):
        keep |= eml_blocks(text)
    if path.endswith('.snap'):
        keep |= {no for no, line in enumerate(lines, 1) if ECHO.match(line)}
    out, last, changed = [], 0, []
    for m in NAME.finditer(text):
        no = text.count('\n', 0, m.start()) + 1
        i = m.end()
        if no in keep or re.match(r'em(?![A-Za-z0-9_])', text[i:]):
            continue
        tok = item(text, i)
        if not tok:
            continue
        out.append(text[last:m.start()])
        out.append(('std.' if tok in std else 'core.') + 'Prelude.')
        last = i
        changed.append(no)
    out.append(text[last:])
    return ''.join(out), sorted(set(changed))

def main():
    args = sys.argv[1:]
    check = '--check' in args
    args = [a for a in args if a != '--check']
    std = std_part(args.pop(0))
    skips = {}
    while args and args[0] == '--skip':
        f, t = args[1].split('=', 1)
        skips.setdefault(f, []).append(t)
        args = args[2:]
    total, binary = 0, []
    for f in args:
        try:
            text = open(f, encoding='utf-8', newline='').read()
        except UnicodeDecodeError:
            binary.append(f)
            continue
        new, nos = rewrite(f, text, std, skips.get(f, []))
        total += len(nos)
        if check:
            for no in nos:
                print(f'{f}:{no}: {text.split(chr(10))[no - 1].strip()}')
        elif nos:
            open(f, 'w', encoding='utf-8', newline='').write(new)
    for f in binary:
        print(f'not UTF-8, skipped: {f}', file=sys.stderr)
    print(f'{total} lines {"to change" if check else "changed"}; std part: {sorted(std)}', file=sys.stderr)
    sys.exit(1 if check and total else 0)

main()
