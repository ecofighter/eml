# leak.py SEED N JOBS EML: random bodies of `top` between two regions: accepted + a stale cell touched at run time = a hole
import tempfile,random,subprocess,os,sys,re,collections
from concurrent.futures import ThreadPoolExecutor
P=sys.argv[4]; H=os.path.dirname(os.path.abspath(__file__))
seed,N,J=map(int,sys.argv[1:4]); W=tempfile.mkdtemp(prefix="leak")
base=open(H+"/programs/uaf.em").read()
pre,rest=base.split("top : ",1); post=rest[rest.index("inner : "):]
EXTRA='''effect Put3 a where
  put3 : a -> Int

wrap : (Unit -> <e> Int) -> Unit -> <e> Int
wrap f = f

both : (Unit -> <e> Int) -> (Unit -> <e> Int) -> Int
both f g = 0

late : (Unit -> <Put3 (Unit -> <e> Int) | k> Int) -> (Unit -> <e> Int) -> <k> Int
late f g = handle f () with | fn put3 h -> 1

say : Option (Unit -> <e> Int) -> <Put3 (Unit -> <e> Int)> Int
say o = match o with
  | None -> 0
  | Some f -> put3 f

'''
def body(r):
    n=r.randint(1,4); loc=[]; defs=[]
    fns=["w","w2"]+r.choice([[],[],["p"],["p","q"]])
    def val(vs,d=0):
        k=r.randrange(8)
        if k<5: return r.choice(vs)
        if k==5: return f"(fn () -> {r.choice(vs)} ())"
        if k==6: return f"(wrap {r.choice(vs)})"
        return f"(fn () -> {expr(vs,d+1)})" if d<2 else r.choice(vs)
    def expr(vs,d=0):
        k=r.randrange(15)
        if k<3: return f"put {val(vs,d)}"
        if k==3: return f"put2 {val(vs,d)}"
        if k==4: return f"put3 {val(vs,d)}"
        if k==5: return f"both {val(vs,d)} {val(vs,d)}"
        if k in(6,7): return f"{r.choice(rel)} (fn () -> {expr(vs,d+1)})" if d<3 else "0"
        if k==8 and loc: return f"{r.choice(loc)} ()"
        if k==9: return f"{r.choice(vs)} ()"
        if k==10: return f"({expr(vs,d+1)} + {expr(vs,d+1)})" if d<3 else "1"
        if k==11: return f"say (Some {val(vs,d)})"
        if k==12: return f"late (fn () -> {expr(vs,d+1)}) {val(vs,d)}" if d<3 else "1"
        if k==13 and loc: return f"{r.choice(loc)} ()"
        return f"put {val(vs,d)}"
    rel=["later1","later2","later3"]
    out=["  let w () = p ()","  let w2 () = q ()"]
    for x in rel: out.append(f"  let {x} k =\n    let z () = k ()\n    z ()")
    groups=[]
    for i in range(n):
        e=expr(fns); groups.append((f"l{i}",f"l{i} () = {e}")); loc.append(f"l{i}")
    g=[x for _,x in groups]; r.shuffle(g)
    out.append("  let "+"\n  and ".join(g))
    def handler(e,eff,vs,d):
        nv=vs+["f"]
        act=r.choice([lambda:f"put2 f",lambda:f"{r.choice(rel)} (fn () -> put2 f)",lambda:expr(nv,1),lambda:f"{r.choice(rel)} (fn () -> put2 (fn () -> f ()))"])()
        h=f"| fn {eff} f -> {act}" if r.random()<.6 else f"| ctl {eff} f k -> ({act}) + k 1"+(" + k 2" if r.random()<.4 else "")
        return f"(handle {e} with {h})"
    def calls(): 
        t=[f"{r.choice(loc)} ()" if r.random()<.5 else f"{r.choice(rel)} (fn () -> put {r.choice(['w','w2','(wrap w)','(wrap w2)'])})" for _ in range(r.randint(2,3))]
        return " + ".join(t)
    e=handler("("+calls()+")","put",fns,0)
    if r.random()<.5: e=handler(e,"put3",fns,0)
    else: e=f"(handle {e} with | fn put3 f -> 0)"
    out.append("  "+e)
    return "\n".join(out)+"\n"
SIG="top : Ref h Int -> Ref g Int -> (Unit -> <Heap h> Int) -> (Unit -> <Heap g> Int) -> <Put2 (Unit -> <Heap h> Int), Heap h%s, Panic> Int\ntop r s p q =\n"
def run(*a):
    p=subprocess.run(["timeout","10","prlimit","--as=6000000000","--",P,*a],stdin=subprocess.DEVNULL,capture_output=True,text=True,errors="replace"); return p.returncode,p.stdout+p.stderr
def job(n):
    r=random.Random(seed*100003+n); g=r.random()<.3
    s=pre+EXTRA+SIG%(", Heap g" if g else "")+body(r)+"\n"+post
    f=f"{W}/{n}.em"; open(f,"w").write(s)
    c,o=run("check","--manifest","none",f)
    if "panicked" in o or c not in(0,1): return "CHECK-PANIC",f,o[-300:]
    if c==1:
        k=" ".join(sorted(set(re.findall(r"error\[(E\d+)\]",o)))); os.remove(f); return "no "+k,f,""
    c,o=run("run","--debug","--manifest","none","--workers","1",f)
    if "internal error" in o or "panicked" in o or c not in(0,1,124): return "HOLE",f,o[-300:]
    os.remove(f); leak="q" in s; return "ok" if c==0 else f"ok rc{c}",f,""
c=collections.Counter()
with ThreadPoolExecutor(J) as ex:
    for k,f,o in ex.map(job,range(N)):
        c[k]+=1
        if k in("HOLE","CHECK-PANIC") and c[k]<6: print(k,f,o,flush=True)
print(c)
