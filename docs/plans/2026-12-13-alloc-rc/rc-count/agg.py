# Aggregate one probe file by call site.
# Usage: python3 -I agg.py TREE PROBE LOAD PREFIX
#   TREE has rc-probe.diff applied; its test zz_resolve resolves return addresses through LOAD.
#   Writes PREFIX.addrs and PREFIX.res; prints counts per kind and site (first return address inside JIT code).
import sys, collections, subprocess, os
tree, probe, load, pre = sys.argv[1:5]
chains = []; addrs = set()
for line in open(probe):
    p = line.split(); kind = int(p[0]); n = int(p[1]); ras = [a for a in p[2:] if a != '0']
    chains.append((kind, n, ras)); addrs.update(ras)
open(pre + '.addrs', 'w').write('\n'.join(sorted(addrs)) + '\n')
env = dict(os.environ, EML_LOAD=load, EML_ADDRS=pre + '.addrs', EML_RESOLVED=pre + '.res')
r = subprocess.run(['cargo', 'test', '-q', '-p', 'eml_cli', '--test', 'integration', 'zz_resolve'],
                   env=env, cwd=tree, capture_output=True, text=True)
if r.returncode:
    print(r.stdout[-3000:], r.stderr[-3000:]); sys.exit(1)
res = {}
for line in open(pre + '.res'):
    a, _, d = line.rstrip('\n').split('\t', 2); res[a] = d
agg = collections.Counter()
for kind, n, ras in chains:
    jit = [a for a in ras if res.get(a, '?') != '?']
    agg[(kind, jit[0] if jit else 'none')] += n
names = {0: 'generated dup (counted)', 1: 'release, shared path', 2: 'release, all calls',
         3: 'kept-child dup in the shared path (counted)', 4: 'generated dup of an immortal (not counted)',
         5: 'kept-child dup of an immortal (not counted)'}
for kind in sorted({k for k, _ in agg}):
    print(f'== {names[kind]}: total {sum(v for (k, _), v in agg.items() if k == kind)}')
    for (k, a), v in sorted(agg.items(), key=lambda x: -x[1]):
        if k == kind:
            print(f'{v:8d}  {res.get(a, a)}')
