"""p-compare.py A B JOBS LIST...: `check` and `debug types` of two binaries over files (directories are walked for .em).
Prints each file whose exit code, error codes, diagnostics or dumped types differ, or that panics."""
import sys,os,re,subprocess,hashlib
from concurrent.futures import ThreadPoolExecutor
A,B,J=sys.argv[1],sys.argv[2],int(sys.argv[3]); seen={}
for r in sys.argv[4:]:
    r=os.path.expanduser(r)
    for f in ([r] if os.path.isfile(r) else [os.path.join(d,x) for d,_,xs in os.walk(r) for x in xs if x.endswith('.em')]):
        seen.setdefault(hashlib.md5(open(f,'rb').read()).digest(),f)
def run(b,*a):
    p=subprocess.run(["timeout","20","prlimit","--as=8000000000","--",b,*a],capture_output=True,stdin=subprocess.DEVNULL)
    return p.returncode,p.stdout.decode(errors='replace'),p.stderr.decode(errors='replace')
def one(f):
    r=[]
    for b in (A,B):
        c=run(b,"check","--manifest","none",f); o=c[1]+c[2]
        t=run(b,"debug","types","--manifest","none",f)[1] if c[0]==0 else ''
        r.append((c[0],tuple(sorted(re.findall(r"^error\[(E\d+)\]",o,re.M))),o,t,'panicked' in o))
    return r
n=dict(files=0,acceptedA=0,refusedNew=0,acceptedNew=0,codes=0,text=0,types=0,panic=0)
fs=sorted(seen.values())
with ThreadPoolExecutor(J) as ex:
    for f,(a,b) in zip(fs,ex.map(one,fs)):
        n['files']+=1; n['acceptedA']+=a[0]==0
        k=None
        if b[4] or b[0] in (101,124,134,139): k='panic'
        elif a[0]==0!=b[0]: k='refusedNew'
        elif a[0]!=0==b[0]: k='acceptedNew'
        elif a[1]!=b[1]: k='codes'
        elif a[2]!=b[2]: k='text'
        elif a[3]!=b[3]: k='types'
        if k: n[k]+=1; print(k,f,a[1],b[1] if k!='panic' else b[2][-300:].replace('\n',' '),flush=True)
print(n)
