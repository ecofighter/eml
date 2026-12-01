# For the Architect (9.6: a reordering of rows between units), from JT-1's matrix (2026-12-02)

Fact (JT-1 part 2, `jt/b-matrix.md`, derived from the compiled programs with `eml_native::unsupported`): every program that loads `Std.Async` contains `start_task` and `io_wait`, whose bodies hold ten task rows from five units: `AsyncPark`, `AsyncReady` (JT-7); `AsyncParkTime`, `AsyncParkDrain` (JT-9); `AsyncParkSend`, `AsyncParkRecv` (JT-11); `AsyncParkIo`, `AsyncParkIoUntil`, `AsyncOpReady` (JT-12); `AsyncParkSignal` (JT-13). All 159 refused files with a task row hold all ten.

Consequences under the plan as written (one predicate, JG-12: a program is accepted when every row it holds has a lowering):
- No UI file with a task row turns on before JT-13 (per unit: JT-6 0, JT-7 0, JT-8 24 `par`-only files, JT-9 to JT-12 0, JT-13 133, JT-14 9, JT-15 10, JT-16 7).
- JT-6's test "`std_atomic.em` natively" and S-13 cannot pass at JT-6 (`std_atomic.em` and `counter.em` hold `AsyncParkSignal`).
- [I] the restatements of JT-10 (`tasks`) and JT-11 (`chan`) cannot load natively before JT-13; CP-0 would examine task code that no compiled program has run.

The implementer's proposal P1: the eight park rows of later units (`AsyncParkTime`, `AsyncParkDrain`, `AsyncParkSend`, `AsyncParkRecv`, `AsyncParkIo`, `AsyncParkIoUntil`, `AsyncOpReady`, `AsyncParkSignal`) move to JT-7. UI files per unit then: JT-7 8, JT-8 24, JT-9 42, JT-11 14, JT-12 10, JT-13 59, JT-14 9, JT-15 10, JT-16 7.

The Steward's view: P1 in substance. `start_task`'s handler is one function and its clauses are the whole set of ways a task parks, so "run a task natively" is not true of any compiled program until all of them lower. I would rather not weaken JG-12 (no per-function or reachability predicate: a function's name fixes its code). What I ask you to rule:
1. P1 as stated, or a narrower form (the park rows land at JT-7 as rows whose bodies hand the continuation to `cells` and whose first compiled user is the later unit's tests; each later unit still owns the stand-in tests, Miri scripts and review of "its" park row's behaviour with real waits). JT-7 grows by eight rows; it is Fable-marked and near section 10's 1,500-line risk row, and with JT-3c approved a split of JT-7 would stop for the user.
2. JT-6's line "`std_atomic.em` natively" (and S-13's two UI files) moves to JT-7's Tests; JT-6 keeps the CLIF pins, the verifier tests and the stand-ins. Or JT-6 and JT-7 swap.
3. `AsyncCancelRaw` (named by no unit's list): JT-9, as proposed.
4. `AsyncOpReady` at JT-7 makes H-9's "answer 2 if JT-12 shows..." a JT-12 change to a JT-7 row; fine by me, noted.

Nothing here blocks JT-1's commit: JT-1 records the matrix and P1 as `PROPOSED` in the plan's section 13.2 and does not reorder 7.2. It blocks JT-6 and JT-7 (not JT-2 to JT-5).
