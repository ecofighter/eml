"""A second renderer, written from the clause text of 「表示」 alone, and a differential check against render.py.

usage: python3 -I check.py --width WIDTH_TXT [SEED [COUNT]]   (defaults: seed 1, 20000 cases)
prints `mismatches <n>`; exits 1 when n > 0.
"""
import os, sys, random
W=[]
def load(path):
    for l in open(path,encoding='utf-8'):
        if l.startswith('#'): continue
        r,w=l.split(' '); a,b=r.split('..'); W.append((int(a,16),int(b,16),int(w)))
def tw(cp):
    for a,b,w in W:
        if a<=cp<=b: return w
    return 1
B=set([0x61C,0x200E,0x200F,0x2028,0x2029])|set(range(0x202A,0x202F))|set(range(0x2066,0x206A))
def M(c):
    cp=ord(c)
    if cp==9: return '    ',4
    if cp<=0x1F: return chr(0x2400+cp),1
    if cp==0x7F: return '\u2421',1
    if 0x80<=cp<=0x9F or cp in B: return '\ufffd',1
    return c,tw(cp)
def Ms(s): return ''.join(M(c)[0] for c in s)
def Wd(s): return sum(M(c)[1] for c in s)
def render(diags, files):  # files: list of (path, bytes)
    blocks=[]
    for d in diags:
        labs=[d['primary']]+d['secondary']
        L=[]
        for l in labs:
            t=files[l['file']][1]; n=len(t)
            def cl(o):
                o=min(o,n)
                while 0<o<n and 0x80<=t[o]<=0xBF: o-=1
                return o
            s=cl(l['range'][0]); e=max(s,cl(l['range'][1]))
            L.append((l['file'],s,e,l['text']))
        def info(fid):
            t=files[fid][1]
            st=[0]+[i+1 for i,x in enumerate(t) if x==10]
            def line(o):
                k=0
                while k+1<len(st) and st[k+1]<=o: k+=1
                return k
            def tend(k):
                if k+1<len(st):
                    e=st[k+1]-1
                    if e-1>=st[k] and t[e-1]==13: e-=1
                    return e
                return len(t)
            return t,st,line,tend
        order=[]
        for (f,_,_,_) in L:
            if f not in order: order.append(f)
        secs=[]; maxn=0
        for fid in order:
            t,st,line,tend=info(fid)
            marks=[]
            for i,(f,s,e,tx) in enumerate(L):
                if f!=fid: continue
                Ls=line(s); Le=Ls if e==s else line(e-1)
                if Ls==Le: marks.append((Ls,s,e,i))
                else:
                    marks.append((Ls,s,st[Ls+1],i))
                    p=None
                    q=st[Le]
                    while q<tend(Le):
                        if t[q] not in (0x20,9): p=q; break
                        q+=1
                    if p is None or p>=e: p=st[Le]
                    marks.append((Le,p,e,i))
            if fid==L[0][0]: loc=L[0][1]
            else: loc=min((s,e,i) for i,(f,s,e,tx) in enumerate(L) if f==fid)[0]
            shown=sorted(set(m[0] for m in marks))
            maxn=max(maxn,shown[-1]+1)
            secs.append((fid,loc,shown,marks))
        w=len(str(maxn)); G=' '*(w+1)
        rows=[('error[' if d['severity']=='error' else 'warning[')+d['code']+']: '+Ms(d['message'])]
        for i,(fid,loc,shown,marks) in enumerate(secs):
            t,st,line,tend=info(fid)
            def dc(k,o): return Wd(t[st[k]:min(o,tend(k))].decode())
            def src(k): return str(k+1).rjust(w)+' | '+Ms(t[st[k]:tend(k)].decode())
            if i>0: rows.append(G+'|')
            k=line(loc)
            rows.append(' '*w+('-->' if i==0 else ':::')+' '+Ms(files[fid][0])+':'+str(k+1)+':'+str(1+len(t[st[k]:loc].decode())))
            rows.append(G+'|')
            prev=None
            for k in shown:
                if prev is not None and k>prev+1:
                    rows.append(src(prev+1) if k==prev+2 else '...')
                rows.append(src(k))
                for (_,a,b,ix) in sorted([m for m in marks if m[0]==k], key=lambda m:(m[1],m[2],m[3])):
                    r=G+'| '+' '*dc(k,a)+('^' if ix==0 else '-')*max(1,dc(k,b)-dc(k,a))
                    if L[ix][3]: r+=' '+Ms(L[ix][3])
                    rows.append(r)
                prev=k
        if d['notes'] or d['help']:
            rows.append(G+'|')
            rows+= [G+'= note: '+Ms(x) for x in d['notes']]
            rows+= [G+'= help: '+Ms(x) for x in d['help']]
        blocks.append(''.join(r.rstrip(' ')+'\n' for r in rows))
    return '\n'.join(blocks)
if __name__=='__main__':
    args=sys.argv[1:]
    if len(args) not in (2,3,4) or args[0]!='--width':
        raise SystemExit('usage: check.py --width WIDTH_TXT [SEED [COUNT]]')
    load(args[1])
    seed=int(args[2]) if len(args)>2 else 1
    count=int(args[3]) if len(args)>3 else 20000
    sys.dont_write_bytecode = True  # keep docs/plans free of __pycache__
    sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
    import render as R
    R.init(args[1])
    rnd=random.Random(seed)
    alphabet=['a','b',' ',' ','\t','\n','\n','\r\n','\r','\u3042','e\u0301','\u200b','\x00','\u202e','\U0001F600','(',')','\u00e9','\x7f','\u0085','\u2028','\u2029','\uff21']
    bad=0
    for it in range(count):
        nf=rnd.randint(1,3)
        texts=[''.join(rnd.choice(alphabet) for _ in range(rnd.randint(0,30))) for _ in range(nf)]
        def lab():
            f=rnd.randrange(nf); n=len(texts[f].encode())
            a=rnd.randint(0,n+2); b=a+(rnd.randint(0,n+2) if rnd.random()<0.3 else rnd.randint(0,6))
            return {'file':f,'range':(a,b),'text':rnd.choice(['','x','t\tq',' lead'])}
        d={'severity':rnd.choice(['error','warning']),'code':'E0001','message':rnd.choice(['m','','a\nb ']),'primary':lab(),'secondary':[lab() for _ in range(rnd.randint(0,4))],'notes':[rnd.choice(['n','',' ']) for _ in range(rnd.randint(0,2))],'help':['h']*rnd.randint(0,2)}
        d2={'severity':'error','code':'E12345','message':'z','primary':lab(),'secondary':[],'notes':[],'help':[]}
        ds=[d,d2][:rnd.randint(0,2)]
        mine=render(ds,[('p%d'%i,t.encode()) for i,t in enumerate(texts)])
        theirs=R.render(ds,[R.File('p%d'%i,t) for i,t in enumerate(texts)])
        if mine!=theirs:
            bad+=1
            if bad<4: print(repr(texts),ds); print(mine); print('---'); print(theirs)
    print('mismatches',bad)
    sys.exit(1 if bad else 0)
