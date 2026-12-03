p='/home/arakaki/Projects/eml/.git/nc-keep/jt-plan/jit-tasks-plan.md'; s=open(p).read()
def rep(old,new):
    global s
    assert s.count(old)==1,(old,s.count(old)); s=s.replace(old,new)
rep("entrances: *const Entrances }`;","entrances: Entrances }`;")
rep("The emitted `resume` stub is the entrance of `Resume` items only; how a `ResumeIo` item's continuation receives the pair is JT-7's [A 17.3].",
"The emitted `start` and `resume` stubs are a correct entrance of no compiled task item (`start` installs no `Async` handler; `resume` passes the raw `Wake` tag to a uniform parameter and ignores `argv[2]`); the doors are JT-7's [A 17.3; JT-3c review 2, G-1].")
rep("(one stub that reads the kind is the alternative the unit may argue for) [A 17.3];",
"(one stub that reads the kind is the alternative the unit may argue for) [A 17.3]; how the wake reaches a `Resume` continuation in its box (`argv[1]` is the raw `Wake` tag: the door calls the compiled `Std.Async.resume_task`, or boxes it), and what runs a started task's closure under the `Async` handler (the door calls the compiled `Std.Async.start_task` with the closure the start row passed, as the VM does, or the row passes a closure that installs it); the emitted `eml$apply$1` stubs do neither, and no task row becomes loadable on them [JT-3c review 2, G-1];")
rep("the `ResumeIo` door; whether a value","the `ResumeIo` door; the `start` and `resume` doors: each word of `argv` reaches compiled code in the Repr of the parameter that receives it (the wake boxed for a continuation), and a started closure runs under the `Async` handler, with a compiled test in which a cancelled task's resume receives `Cancelled`; whether a value")
i=s.index("#### JT-8: `Run par natively`"); j=s.index("- Review: Fable.",i); assert j-i<6000
s=s[:j]+"- Review: Fable (the `job` stub is a correct entrance of the closure a job carries: argument and result Reprs)."+s[j+len("- Review: Fable."):]
open(p,'w').write(s)
