# slack.py TREE [--fused]: shared-left copies get doubled capacity.
# Always edits push_unchecked; with --fused also edits the prototype's fused op (needs S4-prototype.diff applied).
import sys
tree=sys.argv[1]; p=tree+'/crates/eml_heap/src/heap/string.rs'
s=open(p).read()
old='''            if need > doubled {
                need
            } else {
                doubled
            }
        } else {
            need
        };'''
assert s.count(old)==1, 'push_unchecked anchor'
s=s.replace(old, old.replace('        } else {\n            need\n        };','        } else {\n            need * 2\n        };'),1)
if '--fused' in sys.argv:
    old2='let want = if unique { if 2 * room > total { 2 * room } else { total } } else { total };'
    assert s.count(old2)==1, 'fused anchor'
    s=s.replace(old2,'let want = if unique { if 2 * room > total { 2 * room } else { total } } else { total * 2 };',1)
open(p,'w').write(s)
