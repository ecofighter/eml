#!/usr/bin/env python3
"""SP-2: rename the names `Std.X` to `std.X` in code, tests, snapshots, scripts, comments and docs (S3, SP-2).
Run from the repository root.  usage: sp2_std.py [--skip FILE=TEXT]... [--check]
--skip FILE=TEXT leaves every line of FILE that contains TEXT (eml source or echoed written text).
Never touched: written imports (`import Std.X`, SP-4 and SP-5), eml code lines (only `--` comment lines of .em and `#`
lines of .repl are read, and ```haskell blocks of .md are skipped), source lines echoed in snapshots,
docs/reports, docs/plans, docs/briefs, and lines that already write a new name `std.X` (X not Prelude): such a
line states the rename itself (the roadmap's `std-prefix` row) and keeps its old spelling.
docs/future follows the same rules as docs/spec and docs/implementation.
Also renames the regex form `Std\\.` (bench/compiler.sh's awk patterns).
--check rewrites nothing, prints each line it would change, and exits 1 if there is one."""
import re, subprocess, sys

NAME = re.compile(r"(?<![A-Za-z0-9_.'])(?<!import )Std\.(?=[A-Z])")
ESCAPED = re.compile(r"(?<![A-Za-z0-9_.'])Std\\\.(?=[A-Z(])")
BOTH = re.compile(r"(?<![A-Za-z0-9_.'])std\.(?!Prelude\.)[A-Z{]")   # a line that already names the new form
ECHO = re.compile(r'^\s*\d*\s*│|^> ')     # a source line echoed in a snapshot, or a REPL input
KEEP = ('.rs', '.md', '.snap', '.sh', '.py', '.nix', '.toml', '.yml', '.txt', '.lir', '.em', '.repl')

def tracked():
    out = subprocess.run(['git', 'ls-files'], capture_output=True, text=True, check=True).stdout.split()
    return [f for f in out if f.endswith(KEEP) and not f.startswith(('docs/reports/', 'docs/plans/', 'docs/briefs/'))]

def eml_blocks(text):
    """Line indices (0-based) inside ```haskell blocks: the only Markdown blocks that hold eml (as in the other tools)."""
    lines, inside = set(), None
    for i, line in enumerate(text.split('\n')):
        if line.startswith('```'):
            inside = None if inside is not None else line[3:].strip()
        elif inside == 'haskell':
            lines.add(i)
    return lines

def eligible(path, line):
    if BOTH.search(line):
        return False
    if path.endswith('.em'):
        return line.lstrip().startswith('--')
    if path.endswith('.repl'):
        return line.startswith('#')
    if path.endswith('.snap'):
        return not ECHO.match(line)
    return True

def renamed(line):
    return ESCAPED.sub(r'std\\.', NAME.sub('std.', line))

def main():
    args, skips = sys.argv[1:], {}
    check = '--check' in args
    args = [a for a in args if a != '--check']
    while args and args[0] == '--skip':
        f, t = args[1].split('=', 1)
        skips.setdefault(f, []).append(t)
        args = args[2:]
    total, binary = 0, []
    for path in tracked():
        try:
            text = open(path, encoding='utf-8', newline='').read()
        except UnicodeDecodeError:
            binary.append(path)
            continue
        lines = text.split('\n')
        code = eml_blocks(text) if path.endswith('.md') else set()
        for i, line in enumerate(lines):
            if i in code or any(s in line for s in skips.get(path, [])) or not eligible(path, line):
                continue
            new = renamed(line)
            if new != line:
                total += 1
                if check:
                    print(f'{path}:{i + 1}: {line.strip()}')
                lines[i] = new
        if not check and '\n'.join(lines) != text:
            open(path, 'w', encoding='utf-8', newline='').write('\n'.join(lines))
    for f in binary:
        print(f'not UTF-8, skipped: {f}', file=sys.stderr)
    print(f'{total} lines {"to change" if check else "changed"}', file=sys.stderr)
    sys.exit(1 if check and total else 0)

main()
