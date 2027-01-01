"""p2-orders.py NAME=BINARY...: the roadmap's `run` in its 120 orders (checked, and the accepted ones run), and its `:type` query in 36 orders"""
import sys,subprocess,os,collections
from itertools import permutations
import tempfile; W=tempfile.mkdtemp(prefix='orders')
PRE='''effect E a where
  opE : Unit -> a

effect F a where
  opF : Unit -> a

fE : (Unit -> <e> Int) -> <E (Unit -> <Panic | e> Int)> Int
fE k = (let x = opE () in 1)

fF : (Unit -> <e> Int) -> <F (Unit -> <e> Int)> Int
fF k = (let x = opF () in 2)

needE : (Unit -> <E (Unit -> <Panic> Int)> Int) -> Int
needE f = handle f () with
  | fn opE () -> (fn () -> 1)

needF : (Unit -> <F (Unit -> <Panic> Int)> Int) -> Int
needF f = handle f () with
  | fn opF () -> (fn () -> 1)

'''
def sh(b,*a,inp=None):
    p=subprocess.run(["timeout","20","prlimit","--as=8000000000","--",b,*a],capture_output=True,text=True,**({'input':inp} if inp else {'stdin':subprocess.DEVNULL})); return p.returncode,p.stdout+p.stderr
fs=dict(b='fE v',d='fF v',c='d ()',j='needE (fn () -> b ())',i='needF (fn () -> c ())')
qs=dict(i='k () + needE (fn () -> c ()) + needF (fn () -> d ())',c='fE k',d='fF k')
for a in sys.argv[1:]:
    n,b=a.split('='); c=collections.Counter()
    for via in (0,1):
        for o in permutations(fs):
            t=PRE+"run : Unit -> <Panic> Int\nrun () =\n"+("  let w () = 1\n" if via else "")+"  let v = fn () -> "+("w ()" if via else "1")+"\n"+"".join(f"  {'let' if k==0 else 'and'} {x} () = {fs[x]}\n" for k,x in enumerate(o))+"  i () + j ()\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (run ()))\n"
            p=f"{W}/r.em"; open(p,'w').write(t); r,out=sh(b,"run","--workers","1","--manifest","none",p); c[(via,r,out.strip()[:30])]+=1
    print(n,'run',dict(c)); c=collections.Counter()
    for o in permutations(qs):
        for body in permutations(qs['i'].split(' + ')):
            e=dict(qs,i=' + '.join(body)); q="fn k -> (let "+" and ".join(f"{x} () = {e[x]}" for x in o)+" in i ())"
            r,out=sh(b,"repl","--manifest","none",inp=PRE.replace('\n\n','\n\n')+":type "+q+"\n"); c[out.strip().splitlines()[-1][-90:] if 'error' not in out else 'error '+out[out.index('error'):][:70]]+=1
    print(n,'query',dict(c))
