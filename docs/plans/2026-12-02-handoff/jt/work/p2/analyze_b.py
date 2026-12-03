#!/usr/bin/env python3
"""JT-1 part 2 (b): analyse matrix-raw.txt (jt1_matrix's output) against i-rows.md's row -> unit table."""
import re, sys, os, collections, json
d = os.path.dirname(os.path.abspath(__file__))
irows = open(os.path.join(d, '..', '..', 'i-rows.md')).read()
UNIT = {}
for m in re.finditer(r'^\| \d+ \| `(\w+)` \| (JT-\d+)', irows, re.M):
    UNIT[m.group(1)] = m.group(2)
assert len(UNIT) == 101, len(UNIT)
un = lambda u: int(u.split('-')[1])

files = []
cur = None
for line in open(os.path.join(d, 'matrix-raw.txt')):
    p = line.rstrip('\n').split('\t')
    if p[0] == 'FILE':
        marks = dict(kv.split('=') for kv in p[5].split())
        cur = dict(top=p[1], suffix=p[2], entry=int(p[3]), first=p[4], marks=marks, fns={})
        files.append(cur)
    elif p[0] == 'FN':
        idx, name, rows, pars, blocking, refs = int(p[1]), p[2], p[3], int(p[4]), int(p[5]), p[6]
        cur['fns'][idx] = dict(name=name, rows=[r for r in rows.split(',') if r], par=pars, blocking=blocking,
                               refs=[int(x) for x in refs.split(',') if x])
refused = [f for f in files if f['first'] != 'accepted']
assert len(refused) == 183, len(refused)

def is_std(name):
    return name.startswith('Std.') or name.startswith('Prelude.')

def reach(f, start, only_std=False):
    seen, stack = set(), [start]
    while stack:
        i = stack.pop()
        if i in seen:
            continue
        seen.add(i)
        for j in f['fns'][i]['refs']:
            if j in f['fns'] and j not in seen:
                if only_std and not is_std(f['fns'][j]['name']):
                    continue
                stack.append(j)
    return seen

def rows_of(f, idxs):
    s = set()
    for i in idxs:
        s.update(f['fns'][i]['rows'])
    return s

MARK_UNIT = {}
out = []
for f in refused:
    allfn = set(f['fns'])
    reachable = reach(f, f['entry'])
    f['rows'] = rows_of(f, allfn)
    f['rows_reach'] = rows_of(f, reachable)
    f['unreached_fns'] = sorted(f['fns'][i]['name'] for i in allfn - reachable)
    f['par'] = any(f['fns'][i]['par'] for i in allfn)
    f['blocking'] = any(f['fns'][i]['blocking'] for i in allfn)
    units = {UNIT[r] for r in f['rows']}
    if f['par']:
        units.add('JT-8')
    if f['blocking']:
        units.add('JT-16')
    f['units'] = units
    f['on_rows'] = max(units, key=un)
    m = f['marks']
    mark_unit = None
    if m['gui'] == 'true':
        mark_unit = 'JT-15'
    elif m['real'] == 'true' or m['signals'] != '0':
        mark_unit = 'JT-13'
    f['mark_unit'] = mark_unit
    f['on'] = max([f['on_rows']] + ([mark_unit] if mark_unit else []), key=un)
    # rows reached from the entry through the entry and std functions only (the wrappers)
    wrap = reach(f, f['entry'], only_std=True)
    f['wrapper_rows'] = rows_of(f, wrap)

json.dump([{k: (sorted(v) if isinstance(v, set) else v) for k, v in f.items() if k != 'fns'} for f in refused],
          open(os.path.join(d, 'b-files.json'), 'w'), indent=0)

# summary
print('refused', len(refused), 'run', sum(f['top'] == 'run' for f in refused))
print('reachability differs (rows outside the entry closure):', sum(f['rows'] != f['rows_reach'] for f in refused))
for f in refused:
    if f['rows'] != f['rows_reach']:
        print('  ', f['top'], f['suffix'], sorted(f['rows'] - f['rows_reach']))
byon = collections.Counter(f['on'] for f in refused)
byrows = collections.Counter(f['on_rows'] for f in refused)
print('on (with marks):', sorted(byon.items(), key=lambda x: un(x[0])))
print('on (rows only):', sorted(byrows.items(), key=lambda x: un(x[0])))
print('marks:', collections.Counter(f['mark_unit'] for f in refused))
print('blocking files:', sum(f['blocking'] for f in refused))
# wrapper rows
wr = collections.Counter()
for f in refused:
    wr[tuple(sorted(f['wrapper_rows']))] += 1
print('wrapper row sets:')
for k, v in wr.items():
    print('  ', v, [(r, UNIT[r]) for r in k])

# ---- second pass: the ten rows every Async-loading program holds, and the alternative maps
HANDLER = ['AsyncPark', 'AsyncReady', 'AsyncParkTime', 'AsyncParkDrain', 'AsyncParkSend', 'AsyncParkRecv',
           'AsyncParkIo', 'AsyncParkIoUntil', 'AsyncParkSignal', 'AsyncOpReady']
def on_with(f, umap):
    units = {umap[r] for r in f['rows']}
    if f['par']: units.add('JT-8')
    if f['blocking']: units.add('JT-16')
    if f['mark_unit']: units.add(f['mark_unit'])
    return max(units, key=un)
P1 = dict(UNIT); P1.update({r: 'JT-7' for r in HANDLER})
for f in refused:
    f['on_p1'] = on_with(f, P1)
    f['groups'] = sorted({UNIT[r] for r in f['rows'] if r not in HANDLER}, key=un)
    f['handler'] = all(r in f['rows'] for r in HANDLER) if f['rows'] else False
print('\nP1 (the ten rows at JT-7):', sorted(collections.Counter(f['on_p1'] for f in refused).items(), key=lambda x: un(x[0])))
print('files with task rows but not all ten:', [f['suffix'] for f in refused if f['rows'] and not f['handler']])
cr = [f for f in refused if 'AsyncCancelRaw' in f['rows']]
print('AsyncCancelRaw files:', len(cr), collections.Counter(f['on'] for f in cr), collections.Counter(f['on_p1'] for f in cr))
P2 = dict(P1); P2['AsyncCancelRaw'] = 'JT-7'
print('P1 + CancelRaw at JT-7:', sorted(collections.Counter(on_with(f, P2) for f in refused).items(), key=lambda x: un(x[0])))
# smallest sets
for f in sorted(refused, key=lambda f: (len(f['rows']), f['suffix']))[:8]:
    print('small', f['top'], f['suffix'], len(f['rows']), f['par'], f['blocking'], f['mark_unit'], sorted(set(f['rows']) - set(HANDLER)))
json.dump([{k: (sorted(v) if isinstance(v, set) else v) for k, v in f.items() if k != 'fns'} for f in refused],
          open(os.path.join(d, 'b-files.json'), 'w'), indent=0)
