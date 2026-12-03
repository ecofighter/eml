import sys
p='/home/arakaki/Projects/eml/crates/eml_nrt/src/exec.rs'
s=open(p).read()
m=sys.argv[1]
if m=='A':
    old='unsafe { (*ctx).set_runtime((&raw mut (*this).worker).cast()) };'
    new="unsafe { (*ctx).set_runtime((&mut (*this).worker as *mut Worker<'_>).cast()) };"
elif m in ('B','Bsb'):
    old='''        let this: *mut NativeExec<'t, M> = &raw mut self;
        let ran = {
            // SAFETY: `this`は上の局所変数を指し、`run`が戻るまで、このフレームはそれに名前で触れない
            let _published = unsafe { Published::new(this) };
'''
    new=old+'            self.worker.counts[2] = 1;\n'
    if m=='B':
        new=new.replace('= &raw mut self;','= &mut self;')
else:
    raise SystemExit('unknown')
assert s.count(old)==1, m
open(p,'w').write(s.replace(old,new))
