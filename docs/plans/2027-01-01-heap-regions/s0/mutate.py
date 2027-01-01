"""mutate.py EML SEED N DIR...: N programs made from the .em files of the DIRs that name `Arena`, by changing one to three
tokens; runs the accepted ones in checked mode. `ICE` and `HOLE?` are findings."""
import tempfile,random,subprocess,os,sys,re,glob,collections
from concurrent.futures import ThreadPoolExecutor
E,seed,N=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]); W=tempfile.mkdtemp(prefix='mutate')
DIRS=sys.argv[4:]  # directories of .em files
fs=[f for d in DIRS for f in sorted(glob.glob(d+'/**/*.em',recursive=True)) if 'Arena' in open(f).read()]
T=[open(f).read() for f in fs]
def groups(s):
    st=[];o=[]
    for i,c in enumerate(s):
        if c=='(':st.append(i)
        elif c==')' and st:o.append((st.pop(),i+1))
    return o
def mut(r,s):
    for _ in range(r.choice([1,1,2,3])):
        g=[x for x in groups(s) if x[1]-x[0]<200]
        ids=[m.span() for m in re.finditer(r'(?<![\w.])[a-z]\w*(?![\w.])',s)]
        pool=(g if r.random()<.5 and g else ids)
        if not pool: return s
        a,b=r.choice(pool); k=r.randrange(8)
        if k==0: t='(panic "x")'
        elif k==1: t='None'
        elif k==2: t='[]'
        elif k==3: t='1'
        elif k==4: t='()'
        elif k==5: t='(fn () -> 1)'
        else:
            c,d=r.choice(g if g and r.random()<.5 else ids); t=s[c:d]
        s=s[:a]+t+s[b:]
    return s
def run(*a):
    p=subprocess.run(['timeout','20','prlimit','--as=8000000000','--',E,*a],stdin=subprocess.DEVNULL,capture_output=True,text=True,errors='replace'); return p.returncode,p.stdout+p.stderr
def job(n):
    r=random.Random(seed*1000003+n); i=r.randrange(len(fs)); s=mut(r,T[i]); f=f'{W}/{n}.em'; open(f,'w').write(s)
    c,o=run('check','--manifest','none',f)
    if 'panicked at ' in o: return 'ICE '+re.sub(r'\d+','N',o.split('panicked at ')[1][:90]),f
    if c==1: os.remove(f); return 'refused',f
    if c!=0: return f'rc{c}',f
    if 'readLine' in s or 'std.Net' in s or 'std.Exec' in s or 'std.File' in s or 'std.Gui' in s: os.remove(f); return 'ok-norun',f
    c,o=run('run','--debug','--manifest','none','--workers','1',f)
    if 'panicked at ' in o or 'region' in o and 'error' in o or 'internal error' in o or c in (-4,-11,101,132,139): return f'HOLE? {c} '+o[-160:].replace('\n',' '),f
    os.remove(f); return 'ok',f
c=collections.Counter(); ex1={}
with ThreadPoolExecutor(4) as ex:
    for k,f in ex.map(job,range(N)): c[k]+=1; ex1.setdefault(k,f)
for k,v in c.most_common(): print(v,k,ex1[k])
