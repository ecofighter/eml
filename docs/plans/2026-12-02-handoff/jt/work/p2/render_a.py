#!/usr/bin/env python3
"""Render a-classification.md's tables from tests.json (extract.py) and classes.py. Usage: render_a.py <dir> <listed...>"""
import json, sys, os, collections
d = sys.argv[1]
sys.path.insert(0, d)
from classes import C
rows = json.load(open(os.path.join(d, 'tests.json')))
NATIVE = {'run': 'vm_run', 'api': 'vm_api', 'roots': None}
ORDER = 'run api tasks roots par chan io signal pinned seat gui ffi ffi_abandon workers'.split()
PLAN = dict(run=20, api=33, tasks=29, roots=8, par=19, chan=17, io=41, signal=11, pinned=34, seat=9, gui=21, ffi=34, ffi_abandon=12, workers=34)
listed = collections.Counter()
for f in sys.argv[2:]:
    for line in open(f):
        p = line.split()
        if len(p) == 2 and p[0].endswith('integration') and ('eml_vm' in p[0] or p[1].startswith('gui::')):
            listed[p[1].split('::')[0]] += 1
missing = [r['test'] for r in rows if r['test'] not in C]
extra = [t for t in C if t not in {r['test'] for r in rows}]
assert not missing and not extra, (missing, extra)
by = collections.defaultdict(list)
for r in rows:
    by[r['file']].append(r)
out = []
summary = []
tot = collections.Counter()
for f in ORDER:
    rs = by[f]
    cnt = collections.Counter(C[r['test']][0] for r in rs)
    units = collections.Counter(C[r['test']][1] for r in rs if C[r['test']][0] == 'R')
    nn = sum(1 for r in rs if C[r['test']][0] == 'R' and C[r['test']][3] == 'N>1')
    fat = sum(1 for r in rs if C[r['test']][2] == 'Y')
    real = sum(1 for r in rs if C[r['test']][4] == 'Y')
    nat = NATIVE.get(f, f)
    src = ('crates/eml_rows/tests/gui.rs' if f == 'gui' else 'crates/eml_vm/tests/%s.rs' % f)
    summary.append((src, len(rs), PLAN[f], listed[f], cnt['R'], cnt['L'], cnt['N'], ', '.join('%s %d' % (u, n) for u, n in sorted(units.items(), key=lambda x: int(x[0].split('-')[1]))), nn, fat, real,
                    ('`%s.rs`' % nat) if nat and cnt['R'] else '(none)'))
    for k in 'RLN':
        tot[k] += cnt[k]
    tot['all'] += len(rs)
    out.append('\n### `%s` (%d)\n' % (src, len(rs)))
    out.append('| # | Test | Class | Unit | Native path | N | Real time | Note |')
    out.append('|---|---|---|---|---|---|---|---|')
    for i, r in enumerate(rs, 1):
        cls, unit, fatal, n, real, note = C[r['test']]
        rest = r['test'].split('::', 1)[1]
        if cls == 'R':
            path = '`%s::%s%s`' % (nat, 'fatal::' if fatal == 'Y' else '', rest)
            k = 'restated'
        elif cls == 'L':
            path, k, unit, n = '', 'jit-repl', '', ''
        else:
            path, k, unit, n = '', 'not restated', '', ''
        out.append('| %d | `%s` | %s | %s | %s | %s | %s | %s |' % (i, rest, k, unit, path, n, 'yes' if real == 'Y' else '', note.replace('|', '\\|')))
hdr = ['| VM file | Tests (source) | Plan | `nextest list` (Linux) | Restated | `jit-repl` | Not restated | Restated by unit | of them N > 1 | of them `fatal::` | Real time (all classes) | Native file |',
       '|---|---|---|---|---|---|---|---|---|---|---|---|']
for s in summary:
    hdr.append('| `%s` | %d | %d | %d | %d | %d | %d | %s | %d | %d | %d | %s |' % s)
hdr.append('| total | %d | 322 | %d | %d | %d | %d | | %d | %d | %d | |' % (tot['all'], sum(listed[f] for f in ORDER), tot['R'], tot['L'], tot['N'],
           sum(s[8] for s in summary), sum(s[9] for s in summary), sum(s[10] for s in summary)))
open(os.path.join(d, 'a-summary.md'), 'w').write('\n'.join(hdr) + '\n')
open(os.path.join(d, 'a-tables.md'), 'w').write('\n'.join(out) + '\n')
# lists
real = [r['test'] for r in rows if C[r['test']][4] == 'Y']
nn = [r['test'] for r in rows if C[r['test']][0] == 'R' and C[r['test']][3] == 'N>1']
open(os.path.join(d, 'a-lists.md'), 'w').write(
    '### Real-time tests (%d)\n\n' % len(real) + '\n'.join('- `%s` (%s)' % (t, {'R': 'restated', 'L': 'jit-repl', 'N': 'not restated'}[C[t][0]]) for t in real) +
    '\n\n### Restated at N > 1 (%d, all JT-17)\n\n' % len(nn) + '\n'.join('- `%s`%s' % (t, ' (`fatal::`)' if C[t][2] == 'Y' else '') for t in nn) + '\n')
print('\n'.join(hdr))
