# order dependence in the built compiler: permute top-level order of row entries, parameters (with arguments) and statements
import re,sys,os,glob,subprocess,random,itertools
from concurrent.futures import ThreadPoolExecutor
# 使い方: python3 -I perm.py EML LIMIT SEED DIR...
# DIRの.emを読み、並べ替え、名前を替えた形を一時ディレクトリで1本ずつ走らせる。判定か出力が変わった形を挙げ、その.emを残す
import tempfile
B=os.path.abspath(sys.argv[1]); LIMIT=int(sys.argv[2]); random.seed(int(sys.argv[3]))
K=''; W=tempfile.mkdtemp()+'/'
files=sorted(f for d in sys.argv[4:] for f in glob.glob(d+'/**/*.em',recursive=True))
files=[f for f in files if 'Arena' in open(f).read()]
files=[f for f in files if os.path.getsize(f)<20000]
def split(s,sep=','):
    out=[];d=0;cur=''
    for c in s:
        if c in '<([{': d+=1
        if c in '>)]}': d-=1
        if c==sep and d==0: out.append(cur);cur=''
        else: cur+=c
    return out+[cur]
def rows(t):
    # each row <..> with two or more labels: shuffled
    def one(m):
        body,bar,tail=m.group(1).partition('|')
        ls=[x.strip() for x in split(body)]
        keep=[x for x in ls if not x.startswith('Heap ')]; random.shuffle(ls); it=iter(keep); ls=[x if x.startswith('Heap ') else next(it) for x in ls]; return '<'+', '.join(ls)+(' | '+tail.strip() if bar else '')+'>'
    return re.sub(r'<([A-Z][^<>\n]*,[^<>\n]*)>',one,t)
def toks(s):
    # top-level atoms of an application
    out=[];d=0;cur=''
    for c in s:
        if c in '([{': d+=1
        if c in ')]}': d-=1
        if c==' ' and d==0:
            if cur: out.append(cur)
            cur=''
        else: cur+=c
    return out+([cur] if cur else [])
def params(t):
    # reverse the first two parameters of a top-level function of two or more plain equations, at every full call
    sigs=re.findall(r'^([a-z]\w*) : (.*)$',t,re.M); random.shuffle(sigs)
    for name,ty in sigs:
        parts=arrows(ty)
        if len(parts)<3 or re.match(r'.*=>',ty): continue
        if len(re.findall(r'^%s [^:]*='%name,t,re.M))!=1: continue
        a,b=parts[0],parts[1]
        rowa=re.match(r'\s*(<[^>]*>)?\s*(.*)$',b)
        if rowa.group(1): continue
        res=[]; ok=True; i=0
        for line in t.split('\n'):
            if line.startswith(name+' : '):
                line=name+' : '+' -> '.join([b.strip(),a.strip()]+[p.strip() for p in parts[2:]])
            elif not line.startswith('--') and re.search(r'\b%s\b'%name,line) and not line.startswith('import'):
                new='';j=0
                for m in re.finditer(r'(?<![\w.])%s (?=\S)'%name,line):
                    if m.start()<j: ok=False;break
                    rest=line[m.end():]; ats=[];k=0
                    while len(ats)<2 and k<len(rest):
                        if rest[k]==' ': k+=1; continue
                        d=0;s0=k
                        while k<len(rest):
                            c=rest[k]
                            if c in '([{': d+=1
                            if c in ')]}':
                                if d==0: break
                                d-=1
                            if c==' ' and d==0: break
                            if c==',' and d==0: break
                            k+=1
                        if k==s0: break
                        ats.append(rest[s0:k])
                    if len(ats)<2 or ats[0] in '+-*=|' or ats[1] in ('+','-','*','=','|','==','then','else','/'): ok=False;break
                    new+=line[j:m.end()]+ats[1]+' '+ats[0]; j=m.end()+k
                if not ok: break
                if len(re.findall(r'(?<![\w.])%s\b'%name,line))!=len(re.findall(r'(?<![\w.])%s (?=\S)'%name,line)): ok=False;break
                line=new+line[j:]
            res.append(line)
        if ok: return '\n'.join(res)
    return None
def arrows(ty):
    out=[];d=0;cur='';i=0
    while i<len(ty):
        if ty.startswith('->',i) and d==0: out.append(cur);cur='';i+=2;continue
        c=ty[i]
        if c in '<([{': d+=1
        if c in '>)]}': d-=1
        cur+=c;i+=1
    return out+[cur]
def stmts(t):
    # exchange two adjacent one-line lets of one block that do not use each other's names, and whose right sides are pure to the reader
    ls=t.split('\n'); c=[]
    for i in range(len(ls)-1):
        a=re.match(r'^(\s+)let (\(?[\w, ()_]*?\)?) = (.*)$',ls[i]); b=re.match(r'^(\s+)let (\(?[\w, ()_]*?\)?) = (.*)$',ls[i+1])
        if not a or not b or a.group(1)!=b.group(1): continue
        if i+2<len(ls) and re.match(r'^%s\s'%a.group(1),ls[i+2]): continue
        na=set(re.findall(r'\b[a-z]\w*',a.group(2))); nb=set(re.findall(r'\b[a-z]\w*',b.group(2)))
        if na&nb or na&set(re.findall(r'\b[a-z]\w*',b.group(3))) or nb&set(re.findall(r'\b[a-z]\w*',a.group(3))): continue
        if re.search(r'^\s+let \(?[\w, ]*[A-Z]',ls[i]) or re.search(r'^\s+let \(?[\w, ]*[A-Z]',ls[i+1]): continue
        if re.search(r'\b(set|print|println|modify|swap)\b',ls[i]+ls[i+1]): continue
        c.append(i)
    if not c: return None
    i=random.choice(c); ls[i],ls[i+1]=ls[i+1],ls[i]; return '\n'.join(ls)

KEY=set('when let in fn if then else match with handle do import data effect class instance where forall once deriving as ctl return never fun type use var mask par try extern unsafe opaque infixl infixr infix main and or not true false pub linear hiding scoped override'.split())
def tyshuffle(line,names):
    vs=sorted(set(re.findall(r'(?<![\w.])[a-z]\w*',line))-KEY)
    if not vs: return line
    pool=vs+[c+'q' for c in 'zma'[:len(vs)]]; to=dict(zip(vs,random.sample(pool,len(vs))))
    # two row variables always exchange their names
    rv=sorted(set(re.findall(r'\|\s*([a-z]\w*)\s*>',line)))
    if len(rv)>1: to[rv[0]],to[rv[1]]=rv[1],rv[0]; 
    if len(set(to.values()))<len(vs): to=dict(zip(vs,random.sample(pool,len(vs))))
    return re.sub(r'(?<![\w.])[a-z]\w*',lambda m:to.get(m.group(0),m.group(0)),line)
def tyvars(t):
    # rename the variables of a signature whose function has no annotation inside, and of a data declaration without record fields
    ls=t.split('\n'); hit=False
    starts=[i for i,l in enumerate(ls) if l and not l[0].isspace() and not l.startswith('--')]+[len(ls)]
    for n,i in enumerate(starts[:-1]):
        m=re.match(r'^([a-z]\w*) : (.*)$',ls[i])
        if m:
            j=n+1; end=starts[n+1]
            if ls[i+1:end] and any(l.strip() and not l.strip().startswith('--') for l in ls[i+1:end]): continue
            while j<len(starts)-1 and re.match(r'^%s\b'%m.group(1),ls[starts[j]]): end=starts[j+1]; j+=1
            if any(' : ' in l for l in ls[i+1:end]): continue
            new=m.group(1)+' : '+tyshuffle(m.group(2),None)
        elif re.match(r'^data .*=.*\S',ls[i]) and '{' not in ls[i] and all(not l.strip() for l in ls[i+1:starts[n+1]]): new=tyshuffle(ls[i],None)
        else: continue
        hit|=new!=ls[i]; ls[i]=new
    return '\n'.join(ls) if hit else None
def rename(t,names,tag):
    bad=set(re.findall(r'\.([a-z]\w*)',t))|set(re.findall(r'\b([a-z]\w*)',' '.join(re.findall(r'"[^"\n]*"',t))))|set(re.findall(r'\b([a-z]\w*)',' '.join(l for l in t.split('\n') if l.startswith('import') or '{' in l or re.match(r'\s*\| (ctl|fn) ',l) or l.startswith(('effect','class','instance','extern')))))|KEY
    names=sorted(n for n in set(names)-bad); 
    if not names: return None
    pool=names+[random.choice('zyxab')+'%d'%k+tag for k in range(len(names))]
    to=dict(zip(names,random.sample(pool,len(names))))
    out=[]
    for l in t.split('\n'):
        out.append(l if l.startswith('--') else re.sub(r'(?<![\w.])[a-z]\w*',lambda m:to.get(m.group(0),m.group(0)),l))
    return '\n'.join(out)
def intypes(t): return set(re.findall(r'(?<![\w.])[a-z]\w*',' '.join([m.group(1) for m in re.finditer(r'(?m) : (.*)$',t)]+[l for l in t.split('\n') if l.startswith('data')])))
def funs(t): return rename(t,[n for n in re.findall(r'(?m)^([a-z]\w*) : ',t) if n not in intypes(t)],'f')
def locals_(t):
    top=set(re.findall(r'(?m)^([a-z]\w*) : ',t)); c=set()
    for m in re.finditer(r'\blet ([^=\n]*?) =',t): c|=set(re.findall(r'(?<![\w.])[a-z]\w*',m.group(1)))
    for m in re.finditer(r'\bfn ([^>\n]*?) ->',t): c|=set(re.findall(r'(?<![\w.])[a-z]\w*',m.group(1)))
    for m in re.finditer(r'(?m)^([a-z]\w*) ([^:=\n]*)=',t): c|=set(re.findall(r'(?<![\w.])[a-z]\w*',m.group(2)))
    return rename(t,c-top-intypes(t),'v')
KINDS=(('tyvars',tyvars),('funs',funs),('locals',locals_),('names',lambda s:locals_(funs(tyvars(s) or s) or s)))
def run(path):
    r=subprocess.run(['timeout','20','prlimit','--as=8000000000','--',B,'run','--manifest','none','--workers','1',path],stdin=subprocess.DEVNULL,capture_output=True,text=True)
    return (tuple(sorted(re.findall(r'^error\[(E\d+)\]',r.stderr+r.stdout,re.M))), r.stdout if r.returncode==0 else '', 'panicked' in r.stderr)
jobs=[]
def variants(f):
    t=open(f).read(); seen={t}
    for n in range(LIMIT):
        for kind,g in KINDS+((('names+order',lambda s:(lambda u:rows(stmts(params(u) or u) or u))(locals_(funs(tyvars(s) or s) or s) or s)),)):
            v=g(t)
            if v is None or v in seen: continue
            seen.add(v); yield kind,v
def job(a):
    i,f=a; base=run(f); out=[];n={}
    for k,(kind,v) in enumerate(variants(f)):
        p='%s%d_%d.em'%(W,i,k); open(p,'w').write(v); r=run(p); n[kind]=n.get(kind,0)+1
        if r!=base: out.append((f,kind,p,base,r))
        else: os.remove(p)
    return bool(base[0]),n,out
tot={};bad=[];ref=0
with ThreadPoolExecutor(1) as ex:
    for e,n,out in ex.map(job,enumerate(files)):
        ref+=e; bad+=out
        for k,v in n.items(): tot[k]=tot.get(k,0)+v
print('files',len(files),'refused',ref,'variants',tot,'differences',len(bad))
for f,kind,p,b,r in bad: print(f[len(K):] if f.startswith(K) else f.split('/')[-1],kind,p.split('/')[-1],b[0],repr(b[1][:50]),'->',r[0],repr(r[1][:50]),'PANIC' if r[2] else '')
print('kept in',W)
