# jit-tasks planning: the Critic's findings on `JT-reexam.md`

2026-12-01, tree at 07743df6. Read only, no cargo process. Tags: [V] read by me in the tree or a kept file, [U] not verified. `JT-architect.md` appeared (21:39) while I worked; I judged the re-examination first and note where a ruling already covers or inherits a finding.

Verdict first: **not yet a sound base; sound after B-1 and B-2 are settled and the should-fix items are written into the executable plan.** The drift table is accurate where I checked it (D-1, D-4, D-8, D-10, D-11, D-12, D-13, D-14, the six `Finished` literals, the 7 `native: skip` files), and swap-first with vertical slices is the right shape. The two blocking items are both in the seat / stack / `NativeExec` core that every later unit builds on.

## Blocking

### B-1 An injected driver is refused in the separate seat; H-1 / A-5 and section 5.4 / A-6 contradict each other
- Where: H-1 (b), A-5 ("`Seat::Separate` for every native run of this stage"), section 5.4 ("a test that injects a driver ... needs the native helper to pass `Start.driver`"), A-6. `JT-architect.md` A-5 and A-6 accept both.
- What: `sequence::run` refuses it [V: `crates/eml_sched/src/sequence.rs`, `if injected.is_some() && !(n == 1 && merged) { ... return refused("an injected driver runs one worker") }`]. An injected driver needs N = 1 **and the merged seat**. The VM's `with_driver` tests run on `Machine`, whose default seat is merged [V: `config.rs` `seat: Seat::Merged`].
- Consequence: every restated `with_driver` test ends with `an injected driver runs one worker` under the forced separate seat. Sites [V: grep]: `api.rs` 449, 552; `ffi.rs` 528; `io.rs` 384, 436, 610, 660, 1001, 1065, 1071, 1794; `signal.rs` 310; `seat.rs` 68. Among them are the `HoldingDriver` tests (`io.rs` 384, 436), the lent-memory tests the I/O slice most needs. Either (i) they are not restated in this stage: the "not restated / later stage" list grows, `Start.driver` has no consumer here (A-6's table changes), and the native I/O rows have no test against a driver that holds lent memory until `jit-repl`; or (ii) the merged seat is in scope natively for these runs: worker 0 runs on the helper's thread, `eml_nrt` must measure the calling thread's stack for worker 0 (plan JT-5 says so; H-1 drops it), and A-5 / RA-17's "every native run is `Seat::Separate`" is false as written.
- Fix: one ruling of the Architect that replaces A-5 + A-6's `Start.driver` sentence. My recommendation is (ii) narrowly: the forcing site forces `Separate` except when a driver is injected; the helper runs those tests merged on its sized thread; U-1 lists the 13 sites by test. If (i), say so in section 5.4 and name what covers lent memory natively in U-9 instead.

### B-2 H-2's recommended shape (V) is the aliasing pattern that is undefined under Stacked Borrows, and it is declared untestable when it is not
- Where: H-2 hard parts 1 and 2, S-1 ("checked by no tool"), D-17.
- What: (V) is "`Worker { core, .. }` boxed, `ctx.runtime` set once for the worker's life", and "`Exec::with` is `f(&mut worker.core, &mut ctx)`, two reborrows". `ctx.runtime` is a raw pointer taken from the box once; every later `&mut worker.core` taken through the box (in `with`, between items) is a fresh unique borrow from the box's tag and invalidates that raw pointer; the next entry's `worker::of(ctx)` [V: `eml_nrt/src/worker.rs:161-166`, `&mut *ctx.runtime().cast::<Worker>()`] then uses an invalidated pointer. Today this cannot happen because `run` sets the pointer immediately before the one `enter` and clears it after [V: `run.rs:118-122`]. The prototype's (P) avoided it by installing the pointer around each `enter`.
- Consequence: UB by the project's own standard (Miri-clean under both borrow models) in the one path every native run takes; the re-examination's mitigation ("one function around `eml_enter`, a Fable review") looks only at `enter`, not at `with`, which is where the conflicting borrow is made.
- Fix: state the rule in the plan: the `Worker` and the `Ctx` are reached, by `with`, by `enter` and by every entry, only through pointers derived from the one `*mut NativeExec` the `run` callback received (no `Box` deref and no `&mut` to the owner while `ctx.runtime` is set; if boxed, keep the `Box::into_raw` pointer and derive everything from it). And test it: Miri cannot run `eml_enter`, but it can run `with`, then a `plain` / succeeding `shim` entry function called directly with the `Ctx` pointer, then `with` again, on a real `NativeExec`. That is the pattern in question, under both borrow models. D-17's "Miri runs the bodies, not the entries" should become "not the failing entries".

## Should-fix

### S-1 U-3 needs the calling thread's stack before U-4 writes `stack.rs`; `eml_nrt`'s own tests run merged
- Where: section 6, U-3 / U-4; H-1 "Measurement".
- What: after U-3 the main worker's `Ctx` lives on the calling thread (separate seat), and `eml_nrt::run` "honours `config.seat`", so a merged run puts worker 0 there. Both need the measured pair, which is U-4's. `eml_nrt/tests/run.rs` calls `run` with `RunConfig::default()`, that is merged, in all 14 tests [V: lines 62, 104], on 2 MiB test threads, including `the_worker_stack_is_reserved` (recurses into a 1 GiB stack) and `the_stack_limit_is_three_mebibytes_above_the_base`.
- Consequence: U-3 is not green as specified, or it is green only because every `eml_nrt` test is silently switched to `Separate` (an unlisted change to 14 tests) and the merged path of `eml_nrt::run` exists with no limit and no test until `jit-repl` (or until B-1 (ii) gives it one).
- Fix: move the calling-thread query of `stack.rs` into U-3 (or a unit before it); list the 14 tests' configuration change (kind 3) and the two stack tests' fate by name; state what limit the main worker's `Ctx` has in U-3 to U-10, when no pinned task can start.

### S-2 H-5 misdescribes what the pool job writes and leaves out the rules that make the lend sound
- Where: H-5.
- What: "the out-arguments write eml objects on the worker after the take, never on the pool thread" is not the VM's rule. A large `MutUnboxedArray` is lent with a pin and C writes it in place on the pool thread; only small ones are copied and written back [V: docs/spec/vm.md 「`blocking` の呼び出し」: "貸した配列にはCがその場で書いたので、何もしない"; `eml_vm/src/ffi.rs` `Arg::Lent(_, pin)`]. What makes "nobody else writes" true is T16's two rules [V: same section]: every object argument is held by the waiting task's continuation from submit until the take returns, and a task cancelled after the submit resumes only after the job ends; only the take releases the continuation. H-5 states neither as a native obligation. It also drops the Architect's test wording: in checked mode, the bytes read through the pin are compared after the object is freed and after the heap is dropped, because ASan does not see an overwrite of mapped memory [V: `sc/cp-b-architect.md:113`]. And "no scanned field **or** nobody frees it" weakens the rulings: `cp-b-architect.md` requires "no root and no other task reaches" and `sc17-architect.md:49` calls "no scanned field" a further condition.
- Consequence: an implementer following H-5 either copies every mutable array (a divergence from the VM in cost and in what an abandoned call leaves) or lends without knowing which two rules the native take and the native end of a run must keep.
- Fix: rewrite H-5 from vm.md's section: what is lent, what is copied, T16's two rules as the review checklist of U-13, the byte-compare test in checked mode plus the ASan test, and the pin conditions joined with "and".

### S-3 H-9 leaves the seed budget with almost no effect natively, and the Close metric then measures nothing
- Where: H-9, D-10; plan JT-13's "files with `reorders > 0`".
- What: `spend_budget` has one user, `check_cancelled`, and no std function calls `check_cancelled` [V: grep over `std/*.em`: only `Async.em:139-141`]. So with "every spending row drops `spend()`'s answer", a budget that runs out yields only in programs that call `check_cancelled` themselves. `Counts.reorders` still counts every budget below 128 that ran out [V: `core.rs` `spend`]. Also the proposed `AsyncSpendBudget` = "cell budget ran out || `core.spend()`" joins two budgets that runtime.md:191 states are separate, so stdlib.md 「操作の予算」 changes meaning under a seed.
- Consequence: about 90 rows call `spend()` for a counter only; native seed runs differ from `Sequential` only through `pick`; "fewer than half of the files have `reorders > 0`" can be passed with zero yields.
- Fix: say it in the plan (native seed coverage is ready-queue order plus explicit checkpoints); report picks other than the head and actual budget yields separately at the Close, or count yields in `eml_nrt`; list the stdlib.md sentence that changes; put the VM difference in native.md 「VMとの違い」 item 2's text.

### S-4 No mechanism is given for the native tests that need a forced interleaving
- Where: T-2, T-3 against the kept tests `par::` (taken, stop during the wait), `workers::`, `par::a_join_wait_with_a_compute_and_a_task`.
- What: T-2 forbids a test policy, T-3 forbids asserting `claims > 0`, and `par` children are total, so compiled eml code cannot make "the right child was taken" certain.
- Consequence: the tests get written with timing, or assert nothing about the taken path, which is the path A-3 and the fatal-across-join question live on.
- Fix: name the mechanism per test: stand-in thunks in `eml_nrt/tests` whose left child waits on a latch the right child opens (a take is then certain; the prototype's "par taken on worker 1" did this), and the `Signs::phase == Join` spin DIR-8 allows for "stop during the wait"; compiled-program tests assert schedule-free facts only.

### S-5 Section 5.4 undercounts the VM-only constructs
- Where: section 5.4's table and its "VM-only" rule.
- What: `Machine` is named for `api`, `roots`, `seat` only. Lines naming `Machine` [V: grep -c]: `ffi` 8, `ffi_abandon` 9 (12 tests), `workers` 14, `io` 14, `pinned` 5, `signal` 4. The table does not say whether a one-program `Machine` test maps to `NativeMachine` or waits for `jit-repl`.
- Consequence: the restated count per unit (and so the size of U-9, U-13, U-14, and whether the abandoned-call ASan test has a VM original to restate) is unknown; U-13's `ffi_abandon` may be mostly unrestatable under the stated rule.
- Fix: U-1 classifies by construct with a written rule (`Machine::new(..).run` of one program: restated on `NativeMachine`; appending or recovery: `jit-repl`; `with_driver`: B-1), and the table carries the three counts per file.

### S-6 Kind-1 tests missing from the list
- `eml_cli/tests/cli.rs:1925 native_rejects_with_e0004_and_exit_1` and `:1989 load_only_with_native_still_rejects_with_e0004` [V]: both run `PAR` and fail in the `par` unit (which the Architect moved to directly after U-7). Neither is listed.
- `api.rs:1363 compile_native_reports_each_rejected_form_once`: listed at U-13 only; its snapshot has one line per form, so it is a kind-2 change at each unit that accepts a form [U: I did not read its program].
- `eml_cli/tests/ui.rs:846 for_each_native_file` and `NativeTally` read `eml_native::unsupported` [V: 867]; the harness change at U-13 is not in the list. `bench/native.sh`'s `rejected` handling likewise.
- Fix: add them with their units; U-1 greps `E0004`, `unsupported`, `compile_native` over `crates/*/tests`, `bench/` and `docs/`.

### S-7 U-7 is not commit-sized, and R-2's premise is unchecked
- Where: section 6 U-7; R-2; "Not checked: whether any UI file's rows all fall in one slice".
- What: U-7 holds the table macro, about 30 rows, three stubs, the held-argument lowering, `Item::Root(Result)`, a new Miri line, the first TSan and ASan native lines, and the restatement of four VM files (90 tests). The slices assume a program reaches only its slice's rows; nobody checked which rows `Std.Async.root` and the std wrappers pull in.
- Consequence: the largest, most soundness-loaded unit is reviewed as one diff; if the entry wrapper reaches a row of a later group, no UI file turns on until that group, and the slices lose their regression suite.
- Fix: U-1 produces the matrix "rejected UI file -> task-row groups it reaches" from the compiled programs (183 files) and fixes the slice order from it; split U-7 into the mechanism (macro, start / finish / park / ready, stubs, root, with stand-in and a first few UI files), the remaining `Async` rows, and the restatements. The count snapshot reports only the first rejecting form [V: `.snap`: "async row 123 / par 25"], so each slice should also name the files it expects to turn on.

### S-8 Three soundness units are left to an Opus review
- Where: section 6 table: U-6, U-8, U-10 "Opus; Steward".
- What: U-8 (`Chan`: values cross workers, `share` and `reclaim_if_due`), U-10 (`fork_cell`, `transfer_back`, `retire_worker` under the task's ID, `Done::Cell`), U-6 (fast code uses an eml word as an address in an atomic instruction; safety rests on the new verifier rule and `TypeRow.address`).
- Consequence: the table's own rule ("a unit marked Fable is not committed on an Opus review alone") does not protect them; CLAUDE.md's soundness rule asks for more.
- Fix: mark the three Fable.

### S-9 G0 does not establish G-18, and Windows is seen four times in the stage
- Where: "Gates", "Cadence".
- What: G0 runs "the crates the unit touches plus `eml_cli`". A change in `eml_nrt` is not run against `eml_native`'s 244 tests; A-1's change in `eml_sched` is not run against `eml_vm` and `eml_rows`. The full run and CI happen only at CP-0, CP-A, CP-B and Close. Windows-only code (U-4 `stack.rs`, U-9, U-13 with the open IOCP item) is type-checked by cross clippy and run nowhere between checkpoints.
- Consequence: "every commit passes `cargo nextest run`" is asserted, not checked; a Windows failure of U-9 surfaces after U-11.
- Fix: G0 includes the reverse dependencies (or the 23-minute full run per unit, which 20 units can afford); push and one CI run after each Fable-marked unit.

### S-10 The N-worker stop path has no tool on it, and the plan does not say so
- Where: S-8, S-9, R-7.
- What: at N workers a stop ends every running worker through `eml_fatal`. ASan skips `fatal::` because the cut leaves stack marks [V: testing.md:368]; Miri cannot run the stub; whether TSan tolerates the cut is untested [U]. S-9 moves every error-path restatement into `fatal::`, that is, out of ASan.
- Consequence: the factory's handling of `Halt`, the settle table and the leak rules on real entries are covered only by plain test runs; "TSan in full on the native task tests" (U-14) may not be achievable for the tests that matter most.
- Fix: a TSan probe of one `fatal::` test in U-3, the result written into testing.md; the settle table's rows tested with stand-in thunks under TSan if the probe passes; S-8's sentence extended to name this gap.

### S-11 Q-2 omits an option and understates the limit
- Where: section 7, Q-2.
- What: missing option (d): `eml run` starts one large-stack thread to be the calling thread where the toolkit does not need the process's first thread (Windows, Linux with Qt), with no link flag and no `ulimit` note; `eml_nrt` still spawns nothing (G-17's grep is over `eml_nrt/src`). Also not told: on every OS a pinned task gets about 4 MiB (Linux, macOS default) against 1 GiB on the workers, so a program that recurses under `start_on_main` and passes on the VM fails natively; the test helper's 16 MiB thread hides it in the tests.
- Fix: add (d) with its cost (which OS still needs the first thread: macOS), and one sentence on the depth difference with the UI files that run pinned tasks [U: none checked].

## Nits

- N-1 A-3: the re-examination presented the `evv` swap as answering `fork`'s clause; `JT-architect.md` A-3 already corrects it. The executable plan must carry its stop condition for the `par` unit (cite the rule or stop).
- N-2 "New tests 2,000 times before commit" is not feasible for compiled-program multi-worker tests under the one-cargo-process rule (U-14 restates on the order of a hundred); scope it: 2,000 for stand-in tests of `eml_nrt`, a smaller stated count for compiled ones.
- N-3 The `Finished` literal at `eml_vm/src/lib.rs:683` is a VM source edit in U-3; name its K1 clause, or G0's K1 diff check fails.
- N-4 Q-1's count is stale: with the Architect's reorder, S-7's split and U-9's split it is 21 or more, and option (b)'s cut no longer leaves "`par` still refused". Q-3's option (c) contradicts CLAUDE.md's soundness rule and should say so.
- N-5 D-8's "a test thread has 2 MiB" depends on the harness [U]; the test of "the calling thread's stack is too small" must size its own thread.
- N-6 The dev-dependency edges the restatements need in `eml_native` (`eml_io`'s test driver, `eml_rows` with `gui`) and their `nix/crate-graph.sh` rows are not listed [U: not checked against the script].
- N-7 M-1's "about 11,000 lines exist twice" is a DIR-14 duplicate; the ledger row with VR-2 as its deletion date should be named in U-1.

## What I checked and found right
D-1, D-4 (`fork.rs` signatures), D-8 (`sequence.rs` stacks only for `first..n`), D-10 (`std/Async.em:139-141`, runtime.md:187-191), D-11 (no test names `masked` or the hook message; `spawns.rs` scans only `eml_vm`, `eml_io`, `eml_cli`), D-12 (`(45, 189, 1, 101)`, 234, `SHARED.len() == 232`), D-13, D-14 (301 + 21 tests), H-6's row 3 against `cells::end_with_exit`'s use, the two `.snap` totals (148 + 35), the 7 `native: skip` files (all name the depth limit).

## Not checked
The prototype patch itself; `eml_native`'s lowering of held arguments (D-19); whether the verifier's new window rule rejects LIR today's passes emit; TSan and `eml_fatal`; the Windows main-thread default; the per-file row-group matrix of S-7; `nix/crate-graph.sh`.
