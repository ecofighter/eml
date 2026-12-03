# JT-3c review 4: the third fix round (staged on a8ec6254; "no stub is emitted")

Reviewer: fresh, read-only. Nothing was built or run. Every statement is from reading the staged tree (index == working tree, 17 files) and `git --no-pager diff --no-ext-diff [d1e1da51] --cached`. "Unverified" marks what only a run could settle.

Verdict: **ready to amend and push.** No blocking and no should-fix finding. Five nits (I-1..I-5); none touches soundness, none is reachable by code at this commit.

## Answers to the six checks

1. The absent-door check (`crates/eml_nrt/src/exec.rs:213-241`).
   - `Item::Entry`: the door is chosen at :218-224 and `?` returns before `opened_entry` (:228), which holds every `cells` call (`started` :270, `resumed` :282/:284), the only heap operation (`transfer_back` :277) and every `argv` write (:279, :293-295). `Item::Job`: `ok_or_else(..)?` at :233-235 precedes the one `argv.write` at :239. No heap or `cells` use exists on the job arm.
   - The error path: `opened` returns `Err` before `worker.cur = ..` (:243), so `Current` is not written at all (it keeps the previous item's value; the only reader of `cur` is `returned`/`finished_task`, which are not reached). `enter` goes to `stop(this, error)` (:150), which writes `Worker.error` and flushes through places derived from `this` in one statement; `eml_enter` is not called, and the two `&mut` of `opened` (:200) end when it returns. No `&` was added between `unsafe fn enter(` and `eml_enter(`.
   - The item's word: `Entry.word` is a `Word` and `Job.g` is a `Marked` (`crates/eml_sched/src/job.rs:33-37, 77`); neither has a `Drop`, so nothing is released, hence nothing can be released twice. The reference the item held is simply lost, exactly as on the `started` refusal (:270, returns before `transfer_back`) and the `resumed` refusal (:289, before the writes). The run then ends by `Cause::Halt` with that worker's error (`run.rs:323-338`; an internal error has no stop bit, so `retired[k].error.take()` is the result), no census runs, and every `Ctx` whose worker did not end with `Halt::Panicked` is dropped after the join (`run.rs:354-359`). That is the row "`Cause::Halt` / あり / その誤り。確かめはしない" of docs/spec/native.md:174 and the sentence at :187. Consistent.
   - Two or more workers: the refusing worker's loop records `Cause::Halt` and switches back to its own ID (`crates/eml_sched/src/drive.rs:359-375`; `evv` is `()` because nothing ran). No task state changed, so a waiter on the refused task is never woken and a parent in `wait_join` never receives `Joined`; what ends both is the run's stop: `RunShared::record` (`crates/eml_sched/src/run.rs:340`), the recording worker leaves at its next step, the others leave on END, and `join_wait` returns `Err(stop)` when a stop bit is up (`run.rs:561-565`). This is the same end as every other `Halt::Stopped` of this engine (the `started`/`resumed` refusals, `eml_fatal`), so no new state is outside the contracts. I did not trace the line that raises END (see "Not checked").
2. `Resume` and `ResumeIo` share `entrances.resume` (:220-222). `argv` is written only after the door is known present, and what is written is what `Entrances.resume` documents per kind (`image.rs:240-244`: `argv[2]` is the raw op number for `ResumeIo`, `()` for `Resume`). A caller of `unsafe fn run` who supplies `resume` promises by the sentence at `run.rs:70-72` that calling it with that `argv` is right for both kinds; K-1..K-4 each carry "あれば" / "にある" / "のうちあるもの" (`run.rs:74, 85-86, 89, 95, 103-104`). True and sufficient; the residue is I-1. Checklist: the round adds no `unsafe` block to production code; `opened`, `opened_entry`, `returned`, `finished_task`, `fatal`, `stop` keep their `# Safety`, and each call site names its clause (:142-147, :225-228, :237-239, :161-167, :368-371). `opened_entry` lost its `&Entrances` parameter and no `unsafe` block in it relied on that parameter. The new test helpers `run_entrances` and `run_stands_without` are `unsafe fn` with `# Safety`, and their call sites have `SAFETY` comments.
3. `git --no-pager diff --no-ext-diff d1e1da51 --cached -- crates/eml_native` is `jit.rs` (three `None`s, the `SAFETY` comment) and `tests/common/native.rs` (three `None`s); `thunk.rs`, `tests/clif.rs`, `tests/machine.rs` are identical to d1e1da51. The comment is true: no door is passed, and `rows::lowering` returns `None` exactly for `is_async()` rows and `Extern::Par` (`crates/eml_native/src/lower/rows.rs:91-94`). `stub$`, `Stub::`, `define_stub`, `the_task_and_job_stubs`, `eml$stub`: no hit in `crates/` or `docs/` outside `docs/plans/`. No sentence about emitted stubs remains in native.md or testing.md (the remaining "stub" there is `eml_enter`'s entry stub or the GUI stub). Residue in test comments: I-2.
4. `exec::tasks::absent::*` (`exec.rs:1564-1637`): each asserts `assert_eq!(ran, Err(internal("<message>")))`, the exact `RuntimeError`, for `start`, `resume`, `job`. One worker, `Sched::Sequential`, no latch, no sleep, no clock: no timing dependence. They cannot hang by reading: the refusal ends the run; under a mis-routing mutant the `start` stand-in's once-assert panics (caught, then `stands.panicked()` fails the test) and the run ends by the deadlock verdict. `ResumeIo` with an absent `resume` has no test of its own; it shares the match arm. H-1 (:142-146, :187-190, :225-227, :253-256, :273-276), H-2 (:638-641), H-3 (native.md:155 "渡した語の物体と、それだけが生かす物体への数えないポインタを持たず"), H-5 (`finished_task` C2 at :402-406 literal; "項が預けた" at :357, :384, `worker.rs`, native.md:195), H-6 (:187-192, :311-320): each landed and is true as far as reading shows.
5. Docs: native.md 「`Image`」 and item 4 of 「実行の始めと終わり」 match the code (I-3 is a wording slip); testing.md:352 names the three tests' module; testing.md:297 says seven steps and ci.yml:433-436 runs `-p eml_nrt --lib -- exec::tasks::`, which matches `pub(crate) mod tasks` at `exec.rs:700` (and `tasks::absent`). Japanese-Latin spaces in added lines of the whole unit: only the real heading 「evidence の3つの物体」. No plan, unit, stage or finding ID in any added line outside `docs/plans/` (K-n, SM-n, C-n, R-n are contract names).
6. The plan: 5.3 H-2's `Entrances` bullet is section 18.1's text word for word plus the kept `argv` sentence; the JT-3 unit text says "`Entrances`' three task and job doors as `Option<Door>`, absent from the machine"; 7.4.2 row 9d is withdrawn; JT-7 Work/Docs/Review and JT-8 Review carry 18.2's direction (three task doors with `resume_io`, the three compiled tests, the cost note, the job door's test). Nothing contradicts the staged code or the ruling in those texts. Three older phrases elsewhere are stale: I-5.

## Findings

### I-1 (nit; soundness: no) One `resume` door serves `Resume` and `ResumeIo`, and nothing says the door must tell them apart without help

Where: `crates/eml_nrt/src/exec.rs:220-222`; `crates/eml_nrt/src/image.rs:240-245`; docs/spec/native.md:150.

Evidence: `EntryKind::Resume { .. } | EntryKind::ResumeIo { .. } => entrances.resume`. The field doc gives each kind's `argv` ("`ResumeIo`の項では、`argv[2]`は操作の番号を生の`int`…`Resume`の項では、`argv[2]`は`()`") but the door receives no kind, and `argv[2]` alone cannot separate them unless `()`'s bits are never an operation number. A thunk over `Std.Async.resume_task` is therefore a wrong entrance of a `ResumeIo` item. The contract does put this on the caller ("`Entrances`の文書のとおりの`argv`で…呼ぶことも同じ"), no caller outside the crate's stand-ins supplies the door, and the plan splits it at JT-7 (`resume_io`), so nothing is unsound or reachable.

Fix: one sentence in the `resume` field doc and native.md 「`Image`」: "`resume`は`Resume`の項と`ResumeIo`の項の両方が入る所で、項の種類は`argv`に渡らない。" Or leave it to JT-7, whose Docs line already covers 「`Image`」.

### I-2 (nit; soundness: no) Fifteen test comment lines still call the doors "stub", among them SAFETY comments

Where: `crates/eml_nrt/src/exec.rs:1076, 1110, 1160, 1173, 1185, 1215, 1231, 1247, 1293, 1336, 1421, 1656, 1673, 1688`; `crates/eml_nrt/src/run.rs:1160`.

Evidence: for example :1076 "// SAFETY: `start`のstubの`argv[0]`はタスクの閉包で、項がその参照を1つ持つ" and :1247 "仕事の項はstubに仕事の閉包を渡し、stubの結果を`WorkerCore::set_end`で置く". The round turned the same word into `Door` in the module doc (:697), in `an_entry_is_opened_and_finished_through_cells` and in testing.md, and no `start`, `resume` or `job` stub exists anywhere now. These lines are added by this unit, so the commit would introduce the name of a thing that never lands.

Fix: mechanical: "`start`のstub" -> "`start`の`Door`" (same for `resume`, `job`), "stubに渡す" -> "`Door`に渡す", "`eml_t_record`を呼ぶstub" -> "…を呼ぶ代役". Comment-only; no expected value moves.

### I-3 (nit; soundness: no) native.md 「`Image`」: "そうした項" lost its antecedent

Where: docs/spec/native.md:150.

Evidence: "…`NativeMachine`は3つとも`None`を渡す。runは、`Door`のない入る所に入る項を、`cells`もヒープも使う前に内部の誤りで止める (「実行の始めと終わり」)。そうした項は`argv`でなく、workerの自分の3語で入る (「実行の始めと終わり」)。" Before the round "そうした項" followed "タスクの項と仕事の項がコードに入る所である"; now it follows the refused items, and reads as if the refused items enter with the three words.

Fix: "そうした項は" -> "タスクの項と仕事の項は".

### I-4 (nit; soundness: no) The comment on the `ARGV_WORDS` assertion names a document that does not say "3語"

Where: `crates/eml_nrt/src/exec.rs:29`.

Evidence: "// `Entrances`の文書とdocs/spec/native.mdの「`Image`」は3語と書くので…". `image.rs` has no "3語" (its type doc says "workerの自分の語で入る"; the fields go up to `argv[2]`). The text that says "workerの自分の3語" is `run`'s `# Safety` (`run.rs:103`) and native.md:150/:160.

Fix: "`run`の`# Safety`、`Entrances`の欄の文書 (`argv[2]`まで) とdocs/spec/native.mdの「`Image`」は3語と書くので…".

### I-5 (nit; soundness: no) Three older phrases of the plan still speak of stubs arriving

Where: docs/plans/2026-11-17-jit-tasks.md:23 (S-4 row: "the stubs arrive at JT-3"), :118 (Y-3: "a job item's engine work is the limit class, `argv`, the stub and `set_end`"), :262 (file map: "lowering, stubs, `with_driver`").

Evidence: section 18.1 and the amended H-2 bullet say no stub is emitted and the doors come at JT-7 and JT-8. A brief cut from these rows would name stubs.

Fix (Steward, plan only): "the doors' fields arrive at JT-3" / "`argv`, the door and `set_end`" / "lowering, the doors' thunks, `with_driver`".

## Not checked

- Nothing was built or run: the three new tests passing, their red step, the mutants, the placement tests, Miri, TSan, clippy, fmt, `ja-space.sh` and the bench gate are the round's claims. I read the tests' source and the code they exercise.
- Who raises END after a worker records `Cause::Halt`, and that every sleeping shape (a `Park`, a `join_wait`, an idle worker) is woken by it. I read `RunShared::record`, `stopped`, `join_wait` and `run_item`'s halt arm, not the step that raises END. It predates this unit and every `Halt::Stopped` relies on it.
- That dropping a `Ctx<Checked>` whose heap holds a live object still marked for another ID (the refused `Start` closure) neither panics nor aborts. `a_task_start_without_its_door_stops_the_run` uses a heap closure and would show it; unverified by a run of mine.
- Whether a non-task row a compiled `main` can call reaches a `cells` function (K-1 for `main`'s own code in `jit.rs`'s `SAFETY` comment). The sentence predates this round and review 3 accepted it.
- `Stand`'s and `fork::fork_cell`'s signatures against the new tests (a build settles it).
- The plan beyond 5.3 H-2's bullet, the JT-3 unit text, row 9d, JT-7 Work/Tests/Docs/Review, JT-8 Review, the TSan row and a search for "stub".
- Line widths of the rewrapped comments (no tool run for it).
