#!/usr/bin/env python3
"""SP-4: rewrite std imports to `import std.X` (S3, unit SP-4). Run from the repository root.
usage: sp4_imports.py em|rs|docs [--check]
  em:   tracked .em outside std/ and core/, .repl transcripts and their snapshots, bench/compile/gen.sh
  rs:   Rust test sources (crates/*/tests/**, and the #[cfg(test)] files listed in SRC_TESTS)
  docs: the ```haskell blocks (the only Markdown blocks that hold eml) of docs/spec, docs/implementation, README.md;
        docs/future belongs to S4 and is never touched
--check rewrites nothing and prints every remaining old-form std import (exit 1 if any is not allowed)."""
import os, re, subprocess, sys

STD = sorted(f[:-3] for f in os.listdir('std') if f.endswith('.em') and f != 'Prelude.em')
NAMES = '|'.join(STD)
# the head of a std import: `import X` or `import Std.X`, X not followed by a name character or `.`
# `\n` before `import` is the escaped newline of a Rust string, so a later line of the same string also counts
HEAD = re.compile(r"(?:(?<![A-Za-z0-9_.])|(?<=\\n))import (Std\.)?(%s)(?![A-Za-z0-9_'.])" % NAMES)
FMT = re.compile(r'import Std\.\{')
SRC_TESTS = ['crates/eml_types/src/check/input.rs', 'crates/eml_types/src/check/mod.rs',
             'crates/eml_types/src/kind/mod.rs', 'crates/eml_types/src/store.rs']
# loader tests of the fallback and the hidden help: rewritten by hand in SP-5
SKIP_RS = {'crates/eml_hir/tests/load.rs', 'crates/eml_hir/tests/session.rs'}
# test functions whose source has a user module named like a std module (MemorySource `("X.em", …)`)
SKIP_FN = {'crates/eml_core_ir/tests/origins.rs': ['a_user_module_named_like_a_std_one_is_not_std'],
           'crates/eml_hir/tests/lower.rs': ['qualified_names_resolve_in_every_position',
                                             'a_std_module_spells_the_import_help_without_the_prefix']}

def tracked(*pats):
    return subprocess.run(['git', 'ls-files', *pats], capture_output=True, text=True, check=True).stdout.split()

def user_module(path, name):
    """A file or directory `name` in the file's directory or an ancestor: under today's fallback the import may
    read a user module, so the tool leaves it for review."""
    d = os.path.dirname(path)
    while True:
        if os.path.exists(os.path.join(d, name + '.em')) or os.path.isdir(os.path.join(d, name)):
            return True
        if not d:
            return False
        d = os.path.dirname(d)

def skipped_lines(path, text):
    lines = set()
    for fn in SKIP_FN.get(path, []):
        start = text.find('fn ' + fn + '(')
        end = text.find('\nfn ', start + 1)
        end = text.find('\n#[test]', start + 1) if end < 0 else end
        lines.update(range(text.count('\n', 0, start) + 1, text.count('\n', 0, end if end > 0 else len(text)) + 2))
    return lines

def eml_blocks(text):
    """Line numbers inside ```haskell blocks: the only Markdown blocks that hold eml (the same rule in all three tools)."""
    lines, inside = set(), None
    for no, line in enumerate(text.split('\n'), 1):
        if line.startswith('```'):
            inside = None if inside is not None else line[3:].strip()
        elif inside == 'haskell':
            lines.add(no)
    return lines

def rewrite(path, text, scan_user, only_line=None):
    skip, out, kept = skipped_lines(path, text), [], []
    code = eml_blocks(text) if path.endswith('.md') else None
    for no, line in enumerate(text.split('\n'), 1):
        # an expected help or fix text is the code's output, which SP-5 changes together with the code
        output = 'help:' in line.lower() or re.match(r'\s*\d+:\d+\.\.\d+:\d+ "', line)
        if (only_line and not only_line(line)) or (code is not None and no not in code) or output:
            out.append(line); continue
        def sub(m):
            if not m.group(1) and (no in skip or (scan_user and user_module(path, m.group(2)))):
                kept.append(f'{path}:{no}: {line.strip()}')
                return m.group(0)
            return 'import std.' + m.group(2)
        line = HEAD.sub(sub, line)
        out.append(FMT.sub('import std.{', line))
    return '\n'.join(out), kept

def files(mode):
    if mode == 'em':
        em = [f for f in tracked('*.em') if not f.startswith(('std/', 'core/'))]
        repl = tracked('crates/eml_cli/tests/repl/*.repl', 'crates/eml_cli/tests/repl/**/*.repl')
        snaps = tracked('crates/eml_cli/tests/snapshots/integration__repl__transcripts@*.snap')
        return [(f, True, None) for f in em + ['bench/compile/gen.sh']] + \
               [(f, True, lambda l: l.startswith('> ')) for f in repl] + \
               [(f, False, lambda l: l.startswith('> ')) for f in snaps]
    if mode == 'rs':
        rs = tracked('crates/*/tests/*.rs', 'crates/*/tests/**/*.rs') + SRC_TESTS
        return [(f, False, None) for f in rs if f not in SKIP_RS]
    if mode == 'docs':
        md = tracked('docs/spec/*.md', 'docs/implementation/*.md') + ['README.md']
        return [(f, False, None) for f in md]
    sys.exit(__doc__)

def main():
    mode, check = sys.argv[1], '--check' in sys.argv
    kept_all, changed = [], 0
    for path, scan_user, only in files(mode):
        text = open(path, encoding='utf-8', newline='').read()
        new, kept = rewrite(path, text, scan_user, only)
        kept_all += kept
        if new != text:
            changed += 1
            if check:
                for no, (a, b) in enumerate(zip(text.split('\n'), new.split('\n')), 1):
                    if a != b:
                        print(f'old form: {path}:{no}: {a.strip()}')
            else:
                open(path, 'w', encoding='utf-8', newline='').write(new)
    for k in kept_all:
        print('kept: ' + k)
    print(f'{changed} files {"to change" if check else "changed"}', file=sys.stderr)
    sys.exit(1 if check and changed else 0)

main()
