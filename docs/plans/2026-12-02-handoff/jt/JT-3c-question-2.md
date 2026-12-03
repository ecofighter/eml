# JT-3c: the native bench gate fails on work (2026-12-03). A decision is needed before the push

Status: JT-3c is committed locally as **a8ec6254** `Enter task and job items` on d1e1da51, **not pushed** (it may be amended). Every other gate is green and the third Fable review says "ready to commit" (nits only). The shorter native gate against B = 3033068c fails.

## Verified

- `bash jt/dev.sh bench/native-gate.sh 3033068c 1` on the clean tree at a8ec6254: exit 1. One pass put 32 of the rows over +0.5 %; the script re-measured them in 15 alternating rounds and all 32 stay over (`jt/JT-3c-bench/gate.txt`). The difference is a constant per run: `empty` **+642,849 instructions (+2.69 %)**, every other row between +500,000 and +641,000 (`list` +500,959; `nbody` +612,502 = +0.30 %, under the bound only because the row is large). At JT-3b `empty` stood at +37,859. The mark of 90,000 and the bound (about 120,000) are both passed.
- Attribution on `empty`, cachegrind on both sides, d1e1da51 against a8ec6254 (`jt/JT-3c-bench/cg.diff.txt`): +609,121 in all, all of it in Cranelift and its allocator calls (`regalloc2::ion::...::init` 75,488, `...::run` 39,618, `memcpy`, `malloc`/`free`, `egraph`, `emit`, ...). It is the compilation of the three stubs `eml$stub$start`, `eml$stub$resume`, `eml$stub$job` that `NativeMachine` now defines in every load: about 200,000 instructions each. This is work under G-R, not displacement: new source on the path, new bodies entered.

## Inferred

- Nothing else in the unit adds a per-run cost: the diff shows no runtime function of `eml_nrt` or `eml_sched` above the threshold. (I read the first 35 rows of the diff, not every row.)

## Why it cannot be read away

G-R admits only displacement. The `empty` rule (Architect 12.1) says a per-run constant is split into what nothing needs, which is removed, and what the design needs, which is stated and kept. At this commit nothing needs the three emitted stubs: no compiled program can make a task or job item (the lowering refuses task rows and `par`), and by the second review's G-1 and the advisor (`jt/JT-3c-advice-2.md`) the emitted `start` and `resume` stubs are not a correct entrance of any compiled task item anyway; JT-7 settles the doors.

## Options

A. **The JIT emits no stub at this commit (recommended).** `Entrances.start`, `.resume`, `.job` become `Option<Door>`; `NativeMachine` passes `None`; `enter` answers an internal error for an item whose door is absent (no such item can arise). `eml_nrt` keeps what the unit is about: `enter`'s arms, the per-item `argv`, K-1 to K-4, the stand-in tests, the two-worker test and the TSan step. Removed from the commit: `Stub` and `define_stub` in `thunk.rs`, the stub part of `jit.rs`, `clif::the_task_and_job_stubs`, and the kind 2 row 9d (the symbols test returns to its old expectation). The per-run cost returns to JT-3b's, and the wrong-shaped stubs of G-1 never land. JT-7 and JT-8 add the doors with the first rows that need them; a door over a compiled `Std.Async` function costs a program only when it loads `Std.Async`, which is "what the design needs". Plan: an amendment of class (d) to 5.3 H-2's `Entrances` bullet, the JT-3c unit text and S-33 (which made the three fields plain `Door`), and 7.4.2 row 9d withdrawn. Cost: one Opus fix round, one Fable pass on the difference, the gates, the bench gate again.
B. Keep the stubs but define them only for a program that can reach them. At this commit that is no program, so it is A with more code, and it keeps the wrong-shaped stubs.
C. Keep the commit as it is and accept +2.7 % on `empty` (+0.5 to +2.0 % on 31 other rows) until JT-7 replaces the stubs. This changes how the gate is read and is the user's decision; every later gate of the stage would carry about 600,000 instructions of known work, hiding anything smaller.

## What I did not do

No fix was started. Nothing was pushed. `Read a failed bench gate by attribution` was not started either: it touches testing.md, which JT-3c also changes, and JT-3c will be amended.
