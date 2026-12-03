import json, subprocess, sys, shutil, os
R='/home/arakaki/Projects/eml'
W=R+'/.git/nc-keep/jt/work/3b2/mut'
muts=json.load(open(sys.argv[1]))
out=open(W+'/summary.txt','a')
for m in muts:
    p=R+'/'+m['file']; s=open(p).read()
    assert s.count(m['old'])==1, m['id']
    shutil.copy(p, W+'/backup')
    open(p,'w').write(s.replace(m['old'],m['new']))
    try:
        r=subprocess.run(['bash',R+'/.git/nc-keep/jt/dev.sh','cargo','nextest','run','--no-fail-fast']+m['args'],capture_output=True,text=True,timeout=1200)
        txt=r.stdout+r.stderr
        open(W+'/'+m['id']+'.txt','w').write(txt)
        lines=[l.strip() for l in txt.splitlines() if ('FAIL [' in l or 'PASS [' in l or 'Summary' in l or l.startswith('error[') )]
        out.write(m['id']+' exit=%d\n'%r.returncode+'\n'.join('  '+l for l in lines)+'\n'); out.flush()
    finally:
        shutil.copy(W+'/backup', p)
out.write('done\n'); out.close()
open(W+'/done','w').close()
