p='/home/arakaki/Projects/eml/.git/nc-keep/jt-plan/jit-tasks-plan.md'; s=open(p).read()
def rep(old,new):
    global s
    assert s.count(old)==1,(old,s.count(old)); s=s.replace(old,new)
rep("compiled code first reaches them at JT-7 (start, resume) and JT-8 (job)","compiled code first reaches the `start` and `resume` doors at JT-7 and the `job` door at JT-8")
rep("compiled code reaches the `start` and `resume` stubs;","compiled code reaches the `start` and `resume` doors;")
rep("the stubs reached by compiled code","the doors reached by compiled code")
open(p,'w').write(s)
