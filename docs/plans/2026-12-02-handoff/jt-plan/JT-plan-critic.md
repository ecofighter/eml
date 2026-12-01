# jit-tasks executable plan draft: the Critic's findings

2026-12-01, main @ b93a0080. Read only, no cargo process. Reviewed: `jt-plan/jit-tasks-plan.md` against `JT-reexam.md` (rev 2), `JT-architect.md`, `JT-critic.md`, `JT-decisions.md`, 00 (D-10, D-15, D-21, D-22), the design-level plan it replaces, `sc/cp-a.md` / `cp-b.md` "Freeze", direction.md (DIR-2, 9, 13, 14, RA-16, RA-17) and the tree. Tags: [V] read by me in the tree today, [U] not verified.

**Verdict: not ready for `Start jit-tasks` as written.** Two blocking items (B-1 is a five-line edit, B-2 needs a design paragraph and probably an Architect ruling). The Architect's rules (A-1 to A-6, replaced A-5, B-2's five points, the order change, S-8) and the user's Q-1 to Q-3 are carried, the verbatim ones exactly; every accepted finding of `JT-critic.md` is present. What is wrong is below.

## Blocking

### B-1 JT-3 must edit `eml_sched`, which the plan forbids before JT-4 and outside `core.rs` / `run.rs`
- Where: section 2 ("`eml_sched` (two additive items, A-1)"), 5.4 (`eml_sched/src/{core, run}.rs` | JT-4 | "A-1's two items only"), JT-4 ("the only `eml_sched` change of the stage"), K-3 ("lists only `core.rs` and `run.rs` (from JT-4; nothing before)"), 9.6 ("a file enters or leaves 5.4" is an escalation); against JT-3's Work "`Finished.{claims, join_waits, reorders}` and the six literals".
- What: `Finished` is defined in `eml_sched` [V: `crates/eml_sched/src/config.rs:95 pub struct Finished`], and one of the six literals is `Finished::not_run` in the same file (the design-level plan names it: `config.rs:124`).
- Consequence: the first Fable unit fails standing check K-3 and trips 9.6 on its first edit. `config` is not frozen (`cp-b.md` "Not frozen"), so this is a plan error, not a freeze question.
- Fix: add `eml_sched/src/config.rs` (JT-3: `Finished`'s three fields) to section 2, 5.4 and K-3; reword JT-4's sentence to "the only change to a frozen type"; JT-3's gates name the full `cargo nextest run` (G item 2 already implies it).

### B-2 The root split (JT-2, H-11) cannot be implemented from the plan: the root rows, the `Task` handle, `std`, the REPL wrapper and the VM arm are not decided
- Where: 5.3 H-11, JT-2, 5.4, section 2, 7.4.2 row 1, 10.1 item 5.
- What: the plan writes `root$main () = root_start (bottom main)` and `entry$main () = <after> (root_result ())`. Today `root_start : (Unit -> <IO, Async> Unit) -> <IO> Task a` and `root_result : Task a -> <IO, Panic> a` [V: `std/Async.em:369, 378`], `Task a` is `Lin`, and `root f = root_result (root_start (bottom f))` [V: `std/Async.em:361`]. `root_result ()` takes no handle, so one of these must happen and the plan says none: the two rows change signature (then `eml_extern`'s table, `std/Async.em`, the held-argument list of stdlib.md 「extern の境界」 with its count of 20, core-ir.md's row at line 215, and both VM arms change), or the handle is passed some other way. `Std.Async.root` is still what `entry$input$N` calls until `jit-repl` JR-5 splits it (00 A-43), so the old and the new use of the rows coexist in this stage. "The VM compiles a call of the start function at the head of the entry" does not say what the VM's `AsyncRootResult` arm does without its argument; K1-b covers "the call of the root start function" only. The design-level plan listed "the rows `root_start` / `root_result`" in this work and D-10 (b) says "JT-1 confirms this default"; the draft drops both. Nothing else specifies it [V: no hit for `root_result ()`, `root$main`, `Program.root` in 01, 02 or the `jit-repl` plan].
- Also false after JT-2 and not in JT-2's Docs: stdlib.md 「`Std.Async`」 ("エントリの関数は、`main`か入力の関数を ... `root` ... に渡す。`root`を呼ぶのはエントリの関数だけである", line 1064), core-ir.md lines 327, 337, 436 [V]. Section 2 has `eml_extern` only for `TypeRow.address` and no `std/`.
- Consequence: an Opus implementer with an Opus + Steward review designs a row-signature change, the ownership of a `Lin` handle across two engine calls, and a VM change under K1, in the second commit of the stage; `Item::Root(Main)` / `Root(Result)` of JT-3 and JT-7's "`root_start` calls `set_root`" build on whatever it picks.
- Fix: before Start (it is read-only design), or as an explicit JT-1 deliverable with the Architect's ruling before JT-2: the two rows' signatures after the split; who owns the root `Task` between the two functions on each engine; what `Std.Async.root` and `entry$input$N` look like until JR-5; the `eml_vm/src` files and their K1 clauses; the docs sections; the kind-2 scope (extern table tests, std signature tests, the held-argument tests). JT-2 then gets a Fable review if a handle's reference count is involved.

## Should-fix

### S-1 The Fable-limit fallback (Q-3 (a)) cannot run as written: every non-Fable unit still needs the Steward, and the run-ahead list ignores order and CP-B
- Where: 9.3 last bullet; 7.1's review column; 9.1 step 4.
- What: the Steward is Fable (`JT-reexam.md` "Roles"). JT-2, 5, 10, 18, 19, 21 are "Opus, then Steward", JT-1 and JT-20 "Steward", and 9.1 has the Steward judge every review finding. So with the limit reached no unit can be committed, or Opus judges in the Steward's place, which the plan does not authorize. The run-ahead list names JT-18 with no condition, though it depends on JT-15 (`gui_park`, `cli::native_opens_the_stub_gui`) and sits after CP-B, whose Critic and Architect are Fable; "JT-20's bench scaffolding" and "JT-21's pruning" are partial units that would lie uncommitted in the one working tree (9.5) or be committed out of order ("one unit = one commit", K-1's per-unit diff, the snapshots "in steps").
- Fix: state (i) what an Opus-reviewed unit does without the Steward (staged and held, or committed with the Steward's review owed as a listed follow-up before the next checkpoint); (ii) that only the next unit in order may run, or that run-ahead work lives on a side branch and is re-gated when its turn comes; (iii) whether JT-18 to JT-21 may pass CP-B's Critic and Architect while Fable is out (I would say no).

### S-2 Three success criteria cannot pass, or check nothing, as written
- S-1's grep: `grep -rn 'Unsupported\|fn unsupported\|compile_native' crates --include='*.rs'` hits `io::ErrorKind::Unsupported` in `eml_io/src/{sys/iocp, sys/unix, test}.rs`, `eml_sched/src/cells.rs:6537`, `eml_native/src/abi.rs:56`, `eml_vm/src/{hosts, vm}.rs` and tests [V: grep today]. It never prints "nothing outside `eml_clink`, `eml_types`, `eml_rt`". Fix: `grep -rnw 'Form\|compile_native' ...` plus `struct Unsupported\|eml_native::unsupported`, or a placement test. The design-level condition "`bench/native.sh` ... `differs` 0" is also gone from S-1.
- S-6: `placement::a_test_that_reaches_eml_fatal_is_in_a_fatal_module` does not exist [V: grep over `crates/*/tests`, `crates/*/src`]; 10.1 item 12 is answered. Decide now: a new test (which unit, and how it knows a test reaches `eml_fatal`), or S-6 is "the ASan lines pass with `--skip fatal::`".
- S-15 / JG-1: "lists only the files 7.4 names". 7.4 names `eml_vm/tests/spawns.rs` and `tests/bench.rs` only; `eml_vm/src/lib.rs` (K1-a, JT-3) is named in 7.2, JT-2's K1-b files are "named in the unit's report", and the VM dumps of 7.4.2 row 1 are unnamed. Fix: one K1 table (file, clause, unit) that JT-1 completes, and S-15 cites it.

### S-3 Test changes misclassified or missing
- `api.rs compile_native_reports_each_rejected_form_once`: its program has `par` only and the test asserts `compiled.program.is_none()` and one message "support `par` yet" [V: `eml_cli/tests/api.rs:1357-1397`]. Nothing changes at JT-7; at JT-8 the test fails outright. 7.4.2 row 9 ("snapshot, JT-7, JT-8") and 7.4.1 ("deleted at JT-16") are both wrong. Fix: at JT-8 its program is re-pointed to blocking C like the two `cli.rs` tests (kind 2, named), or it is deleted at JT-8 (kind 1).
- `eml_native/tests/placement.rs` `the_stack_limit_is_set_once` exists and pins `set_stack_limit(` to one call in `run.rs` [V: line 529]. The plan adds `limits::the_stack_limit_has_one_writer` (S-5, JT-4) for the same fact and never names the existing test. Fix: the existing test is the one; its expected file changes (kind 2, JT-3 and JT-4), no second test (testing.md: one place per fact).
- `placement::unsupported_reads_lowering` is added at JT-6 and must go at JT-16; 7.4.5 allows a stage-added test to change a value, not to be deleted. List it.
- K2's stop rule (00 D-21 (b): "a restated test that needs another expected value natively stops the unit ... the two copies never carry different values") is in neither section 6, 7.4.4, 9.6 nor 9.7. Add it to 7.4.4 and 9.6.

### S-4 Tests and items assigned to a unit before their mechanism exists, or to two units
- `stack::a_small_calling_thread_refuses_a_pinned_start` is among "5.3's tests for H-1", which JT-3 takes whole; a pinned start exists natively at JT-15, whose Work has "SC-4's error at the first pinned start". Assign it to JT-15.
- The two RA-16 mutation tests are in H-2's test list (so JT-3, where `enter` implements `started` / `transfer_back` / `resumed` for stand-ins) and in JT-7's Tests. Name one unit; the mechanism lands at JT-3.
- `NativeMachine::with_driver` (a `pub unsafe fn`) and the seat choice land at JT-3 with no test until JT-13 (5.6: "JT-3 (API), JT-13 (tests)"). Either give JT-3 one stand-in run through an injected driver plus the refusal at N = 2, or move `with_driver` and lir.md R-3's change to JT-13.
- `Program`'s three stubs are "emitted once per machine" at JT-7, but JT-3 implements and tests `Entry` and `Job` items. The plan does not say what `eml_native` puts in those fields from JT-3 to JT-7. Say it (for example the fields arrive at JT-3 and the code generator emits the stubs then, unused by compiled code until JT-7).

### S-5 The sized threads of 01 section 11.1 and the Architect's B-1 are dropped
- Where: H-1, JT-3, JT-13, JT-15.
- What: 01 section 11.1's "`execute_native` runs on a 16 MiB scoped thread" and the Architect's "the native test helper runs injected-driver tests on its own sized thread" appear nowhere [V: grep `16 MiB`, `helper`]. After JT-15 the UI harness runs files with pinned tasks natively through `eml_cli::execute_on` from libtest threads (2 MiB by default); in the separate seat that thread is the main worker and the run ends with `the calling thread's stack is too small for main-thread tasks`.
- Fix: name which helper and harness threads are sized, to what, in which unit (the `eml_native` helper at JT-3 or JT-13; `ui.rs` and the restated `pinned` / `gui` files at JT-15), and that architecture.md 「CLI と lib API」 states the caller's stack requirement of the native `execute_on`.

### S-6 The Miri lines are written as integration tests, which forces the unsafe core public
- Where: 7.3.3 (`cargo miri test -p eml_nrt --test integration -- exec::`, `-- scripts::`), 5.5 ("`pub(crate)` (or `#[doc(hidden)] pub` only where `eml_nrt/tests` needs them)"), 10.1 item 11.
- What: a test in `eml_nrt/tests` "on a real `NativeExec`" that calls `Exec::with`, and row scripts that call `fn(&mut TaskCx<M>, ..)` bodies, need `NativeExec` with a constructor, `TaskCx`, `Current` and the bodies exported. That is a public door to the unsafe core made for tests (JG-10, the user's no-back-door rule) and new `surface.rs` reasons (an escalation in 9.6). Today's `eml_nrt` Miri line is `--lib` [V: ci.yml:338], and `eml_nrt` has no dev-dependency, so `#[cfg(test)] mod tests` in `src/` can use `eml_sched::Scripts` freely.
- Fix: decide now: `exec::` and the row scripts are unit tests (`--lib`); nothing becomes `pub` for a test; the stand-in tests in `eml_nrt/tests` use only `run::run`, `Image` / `Program` and the exported entries.

### S-7 Q-2's mechanism leaves two decisions open, one of them not answerable the way 10.1 says
- Where: H-1 "Q-2", JT-18, 10.1 item 9.
- (a) Both engines or native only? "`eml run` runs the whole run from one thread it starts" changes the VM's main worker too. vm.md says "`eml run`ではプロセスのメインスレッド" [V: vm.md:405]; that becomes false on Linux and Windows, which is DIR-13 against K1 (an escalation). Native-only keeps vm.md true at the cost of one engine branch in `main.rs`. Decide before Start.
- (b) "Whether Qt on Linux accepts a non-first GUI thread in the tests' backend": every test runs the stub backend, so no test answers it; Qt on a thread other than the first is outside what Qt documents [U]. No default is given if it does not work. State the default (Linux with `--gui native` stays on the first thread; or a manual check of testing.md 「GUIの手での確認」 at JT-18 with a user stop on failure).
- (c) The first thread, which then only joins, must block SIGINT and SIGTERM for the join (vm.md 「上限と割り込み」), and the started thread is masked as the `Machine`'s thread is; "`spawn_masked` or its equal" does not say so. `spawns.rs` gains both sites.

### S-8 A-3's stop condition can be discharged today, and the same fact is owed at two places the plan dropped
- Where: H-3, JT-8, P-8; JT-14; `enter`'s `Job` arm.
- What: the rule exists. object-model.md 「evidence の3つの物体」: "値 (閉包、データ、根) から届くevidenceは、退いたevidenceだけである ... この不変条件があるので、`par`のforkが値に呼ぶ`share` ... は、前提でrcが正であることを求める物体に届かない" [V: lines 194-197], repeated in 「基本操作の契約」 (line 1041) and in vm.md 「`par` の fork と join」 step 3 (line 633). The Architect wrote "I did not find the sentence". So point 1 has its citation and the unit need not carry a stop that can cost seven units of rework.
- The same clause is in `fork_cell`'s `# Safety` (JT-14's closure) and in SM-5 for the word a job item leaves with `set_end` [V: `fork.rs:126-129`, `send_back`'s `# Safety`, runtime.md:310]. The design-level plan stated the `set_end` clause for JT-8; the draft has only "`Done::Join` items end with `set_end`".
- Fix: put the citation in H-3 now (the Architect confirms it); P-8 and the review lines of JT-8 and JT-14 name all three words (`g` of `fork`, `g` of `fork_cell`, the end of a job item) with that section.

### S-9 The N = 8 checked stress run lands after CP-B, and the first native UI runs at N workers are reviewed by Opus
- Where: JT-17 ("the stress test of JT-19 run by hand if it exists by then": by order it does not), CP-B, JT-19, P-11.
- What: P-11 (isolation across workers) is held by "checked-mode audits; the stress test", and no sanitizer sees generated code. The stress test and the first runs of `par/` and `async/` at 2 and 8 workers arrive at JT-19, after the checkpoint whose Critic is "adversarial on concurrency", under an Opus + Steward review.
- Fix: move the stress test and its CI line to JT-17 so CP-B's full G has it; state that a change to `eml_nrt` / `eml_native` `src/` made in JT-18 to JT-21 to fix a failure gets a Fable review.

### S-10 `fatal::` placement at N workers
- Where: section 6 ("a test whose run ends through an entry's error is under `fatal::`"), JT-16, JT-17.
- What: at N workers a stop, an `exit` or another worker's error cuts every worker that is running code through `eml_fatal`, whether or not the test's own entry failed; which worker is running is schedule-dependent. `ffi_abandon`'s tests abandon by `exit 3` from a task, at one and at two workers [V: `eml_vm/tests/ffi_abandon.rs:115-121`]. ASan runs everything outside `fatal::`.
- Fix: the rule is "any test whose run ends early (error, stop, interrupt or `exit`) at more than one worker, or through an entry's error at one, is under `fatal::`"; H-5's ASan test is stated as a one-worker test whose abandoning `exit` is an abort that reaches no `eml_fatal` (JT-16 confirms that path before relying on it).

### S-11 The plan cites the file it replaces
- Where: H-10 ("As the design-level plan's §4 D-15"), JT-15 Docs ("sentences of the design-level plan's §7"), JT-20 ("the design-level plan's JT-14 rows", "as the design-level plan's §8 says").
- What: JT-1 overwrites that file; a brief written from 7.2 then points at text only git has. D-15's content is also 00 section D, but the bench rows, the roadmap handling and the stdlib.md sentences are not.
- Fix: inline them (about 25 lines), or cite `git show b93a0080:docs/plans/2026-11-17-jit-tasks.md` with section numbers. The conditional "below 2^32 elements adds the three-level split of D-SP-2" is silently gone from JT-20: say it is a roadmap item, not code in a Steward-reviewed unit.

### S-12 JT-3 has no split rule and is the largest unit
- Where: JT-3; section 10 ("JT-7 or JT-13 exceeds a reviewable diff ... split at a row-group boundary").
- What: JT-3 holds H-1, H-2 and H-6 whole, the factory, `Engine::end` over N heaps, `Finished`'s fields in four crates, the deletion of `masked`, `with_driver`, the `Program` rename, `stack.rs` on three OSes, two item kinds with stand-ins, six docs files, a Miri line and the TSan probe. It has no row-group boundary to split at.
- Fix: a default split: a preparatory unit (the `Finished` fields with their literals, the rename, `stack.rs` with its bracket test: mechanical, green on the old run path) and the swap; or state that JT-3 is reviewed as one diff whatever its size.

### S-13 Open items that should be closed before Start, not at JT-1
The 16 items are complete against the tags in the body. These are read-only today and change the plan's text, a user-facing list or an Architect ruling:
- Item 5 (and B-2): which spec text the root split makes false. Answered in part above: stdlib.md 1064 and core-ir.md 327, 337, 436 change; vm.md 343 stays true.
- Item 4 (A-2's duty): vm.md 「タスクの上限」 has `Polled::Limit { collect }` and "安全点は`limit_hit`を呼んでから..." [V: vm.md:980], a sign that the VM does collect at a safepoint inside a task. If so 7.4.2 row 16 and a 9.7 user stop are live from JT-9; settle it before the user approves 7.4.
- Item 9: S-7.
- Item 11: S-6.
- Item 12, first part: answered, no such test (S-2).
- Item 8: answered, `Session::compile` returns `Compiled<eml_lir::Trusted>` [V: `eml_cli/src/lib.rs:217`]; Y-13 stands.
- Item 16: "rebases onto it before JT-3" conflicts with nothing only because JT-1 and JT-2 are unpushed; simpler and safer: Start waits for the docs-trim merge.
- New: vm.md:1141 lists `Finished`'s fields by name; JT-3 adds three. Rule now that vm.md stays (the VM's values are zeros) so JT-3 does not stop on 9.6's "vm.md must change".
Items 1, 2, 3, 6, 7, 10, 13, 14, 15 are right for JT-1 (they need a build or change nothing outside the plan). Item 6 needs a default in section 10 if the new window rule rejects LIR the passes emit today.

## Nits

- N-1 JT-1's Completion lists `M` this plan, 00, 02 and two test files; section 12 has it commit three other plan files, and item 6 perhaps roadmap.md.
- N-2 `NativeMachine::with_driver` names `IoDriver` in `eml_native`'s public signature; 5.5 settles the re-export for `Seat` only (`only_mem_names_eml_rt` is a placement test).
- N-3 Section 8 lacks native.md 「エントリ」 (「記述子の表」: the table function `task_rows!` adds, the three `par` entries, `eml_x_c_submit` / `take`) and 「止める手順」, both in the design-level plan's section 7.
- N-4 JT-15 does not say the harness honours the gui marks natively (JT-13 has clock and signal).
- N-5 JT-1 should output the table "each of the 101 task rows -> unit"; JT-9's row list is by exclusion and `park_drain` is named nowhere.
- N-6 00 D-21 names K1-b "at JT-5", K1-e "JT-14's pin", the GUI restatement "at JT-6" and the TSan line "at JT-14" in the old numbering; D-23 should map them (5.2 says old numbers appear only in 5.2 and section 12).
- N-7 H-2 does not carry SM-5's "`with` stays callable after an unwind out of `with` or `enter` and after `Halt::Panicked`", and the guard that clears `ctx.runtime` writes a `Ctx` that H-6 says is "never ... read" after `Halt::Panicked`; name it as the one allowed write.
- N-8 `cli.rs`'s two E0004 tests re-pointed to blocking C at JT-8 need a `link` item; confirm at JT-1 that E0004 comes before the library is opened (with `--load-only` too).

## What I checked and found right
The 301 + 21 count and its 13 files (`machine.rs` is `jit-repl`'s) [V]; the frozen signatures used by H-3, H-5, H-7 and 5.6 against `cp-a.md` / `cp-b.md`; `own_driver` as `unsafe fn` with H-7's dropped borrow and JG-7; H-5 against vm.md's section and the Architect's "and"; the settle table against A-4 and the sequence's catch of an unwind out of `enter` (`run` returns `Halt::Panicked`); the pointer rule's five points verbatim and its consistency under Stacked Borrows (all raw pointers share `this`'s tag; each `&mut` is popped by the next raw use); `eml_rows::gui` needs no cfg at its callers, so `gate.rs` needs no feature in `eml_nrt`; the `HoldingDriver` tests use `Net` rows, so JT-13 is their unit; CI has `workflow_dispatch`; the 13 Fable units, the checkpoints and the 25-commit stop.

## Not checked
The prototype patch; whether `exit` under a task natively reaches `eml_fatal` (S-10); Qt's behaviour off the first thread; `pthread_get_stacksize_np` on the macOS first thread with `-stack_size`; the VM's collect at a safepoint beyond the one line cited; the UI-file-to-row-group matrix; `nix/crate-graph.sh`'s dev-edge rows.

---

# Re-check of revision 2

2026-12-01. Read: the diff of `jit-tasks-plan.r1.md` against `jit-tasks-plan.md` (every added line), the Architect's "Before Start" rulings at the end of `JT-architect.md`. Read only, no cargo.

**Verdict: ready for `Start jit-tasks`** once the user approves section 11's seven items and docs-trim merges. Both blocking items are closed; nothing the revision introduced is wrong. Four small leftovers below can be fixed in the JT-1 amendment or before; none needs a ruling.

## Findings of the first pass

| Finding | State | Note |
|---|---|---|
| B-1 | closed | `config.rs` in section 2, 5.4, K-3 (three stages), JT-3a; JT-4 reads "the only change to a frozen type" |
| B-2 | closed | the Architect's design: the handle is a value, `entry$main t`, the rows and `std` unchanged, the VM changes its run entry only (K1-b), verifier rule, docs listed, JT-2 Fable, P-13, an escalation if the VM needs more. Simpler than the sketch I assumed, and it removes the signature question |
| S-1 | closed | 9.3 (i) to (iii); section 11 item 4 |
| S-2 | closed | the new grep cannot hit `io::ErrorKind::Unsupported`; `differs` 0 back; S-6 reworded; the K1 table 7.4.6 |
| S-3 | closed | rows 9 and 9b, 7.4.1, 7.4.5, K2's stop rule in 7.4.4 and 9.6 (one leftover: R-1 below) |
| S-4 | closed | pinned-start test at JT-15; RA-16 tests at JT-3 only; two `with_driver` tests at JT-3; the stubs from JT-3 |
| S-5 | closed | `eml_test_support::execute_native` [V: it exists, `lib.rs:487`] on 16 MiB from JT-3a; JT-15 routes the UI harness and `pinned` / `gui` through it; architecture.md |
| S-6 | closed | `--lib` for `exec::` and `scripts::`; 5.5 |
| S-7 | closed | native only; GUI defaults; masks; section 11 item 3 (one gap: R-2) |
| S-8 | closed | citation in H-3 for the three words; the stop condition withdrawn everywhere I grepped |
| S-9 | closed | stress test and its CI line at JT-17; Fable for `src/` fixes in JT-18 to JT-21 |
| S-10 | closed | section 6's rule; H-5's test with its fallback |
| S-11 | closed | 00 D-15 cited; JT-15 and JT-20 inlined; D-SP-2 a roadmap item |
| S-12 | closed | JT-3a / JT-3b (one note: R-3) |
| S-13 | closed | 10.1 "Settled before Start"; the collect difference is Y-14 and section 11 item 2 |
| N-1 to N-8 | closed | each at the place the revision table names |

## Leftovers and what the revision added

- R-1 (nit) JT-4's Completion still says "`the_stack_limit_has_one_writer`" (line 387). S-5, H-8 and row 9b now make `placement::the_stack_limit_is_set_once` the one test; fix the name there.
- R-2 (nit) H-1 (b) "only when no native GUI backend will run on it" has no stated predicate. `--gui` defaults to `native`, and a default build has no native backend (`gui-native` is not a default feature). State it: the first thread keeps the run when the binary has `gui-native` and the chosen backend is `native` (and always on macOS). JT-18's deep-recursion `cli::` test then passes on Linux only in a build without `gui-native`, or with `--gui stub`; say which the test uses.
- R-3 (nit) JT-3a is "Opus, then Steward" and holds `stack.rs`, which is per-OS `unsafe` FFI. Its first consumer is JT-3b; add `stack.rs` to JT-3b's Fable review list.
- R-4 (note, no change needed) 「VMとの違い」 goes from four items to five (Y-14), which restates 00 A-47 / UJ-19; it is in section 11 item 2 for the user, which is the right place. S-6's "a test outside `fatal::` that reaches `eml_fatal` fails the ASan line" is a likely, not a certain, detection; section 6's placement rule is what actually holds it.

## Not re-checked
The unchanged text of revision 1; the VM's run entry (JT-1 (h)); Qt and WinUI threading (manual checks as the plan now says).
