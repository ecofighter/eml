# JT-3c fix round: report (staged on d1e1da51, not committed)

## For the Architect / Steward first

- No stop. No soundness question was settled by me beyond implementing the advisor's ruling (option (i)).
- Deviation 1 (spelling, not semantics): the ruling says take the address "with `&raw mut`". The existing test `eml_native` `placement::enter_holds_no_reference_across_eml_enter` rejects any `&` character in `enter` before `eml_enter` (grep-based); `&raw mut words` failed it (full nextest run 1: 5657 passed, 1 failed). I did not touch the test; I wrote `std::ptr::addr_of_mut!(words)`, which is defined as `&raw mut words` (no reference made), once, and the array is never named again. The comment says so. If the Architect wants the literal `&raw mut`, the placement test needs a plan entry (kind: test change).
- Plan items left to the Steward (I do not edit the plan): (a) the advisor's one sentence in 5.3 H-2's `Entrances` bullet ("`Entrances.argv` is the root items' only; a task or job item is entered with words in `enter`'s own frame"); (b) the `ResumeIo` debt line in the unit that lowers `AsyncParkIo` (JT-7): "the `resume` entrance delivers the operation number to a `ResumeIo` continuation as `Std.Async.resume_io` does (`k (w, op)`); until then the emitted stub ignores `argv[2]`", with its Review check; (c) review D's limit class `Task` note for the limits unit.
- `crates/eml_sched`, `crates/eml_rt`, `crates/eml_vm`: unchanged (`git diff --cached --stat d1e1da51 -- crates/eml_sched crates/eml_rt crates/eml_vm` empty). No snapshot or expected value outside this unit's own tests changed; `machine::symbols_cover_adapters_and_helpers` kept as accepted.

## Fixes, per item

1. F-1 (`crates/eml_nrt/src/exec.rs`): `const ARGV_WORDS: usize = 3` is private to `exec.rs` (line 27; removed from `image.rs`, from `jit.rs`). `enter` (lines 126-170) has `let mut words = [0u64; ARGV_WORDS];` and `let argv = match item { Item::Root(_) => entrances.argv, Item::Entry(_) | Item::Job(_) => std::ptr::addr_of_mut!(words).cast::<u64>() };` (line 137); `opened(this, entrances, item, argv.cast())`, `eml_enter(.., argv)` (line 151), `returned(ctx, worker, &entrances, argv.cast())`. `opened` and `returned` take `argv` as a parameter; `entrances.argv` is read only in that one `match`. The false comment at the root write (line 199) is rewritten to what is true. `jit.rs`: `results.max(1)` and `params.len().max(rets.len()).max(1)` again, their comment and the `SAFETY` clause ("少なくとも1語") restored. Miri test `exec::tests::an_entry_is_opened_and_finished_through_cells` passes its own `words` to `opened` and `returned`; both Miri tests and the stand-in runs give `Entrances.argv` one word only (root items need one).
   `run`'s `# Safety` (run.rs 61-100): the conditional `ARGV_WORDS` clause is gone; the advisor's `entrances.argv` sentences are in. `Entrances`' doc (image.rs) and native.md 「`Image`」, 「実行の始めと終わり」 (prose contract and step 4) say the same.
2. TSan step: `.github/workflows/ci.yml` `tsan` job gains `cargo test -p eml_nrt --lib -- exec::tasks::` (same form as the others; the job comment lists it). testing.md 「ThreadSanitizer」: 7手順 and the list; 「よく使うコマンド」 line; the `eml_nrt` sentence about one worker rewritten. `--skip fatal::` not needed (shown below).
3. F-2: `run`'s `# Safety` gains K-1 to K-4 (advisor's text, labelled `K-1.` .. `K-4.` paragraphs, run.rs 73-89); the `SAFETY` comment at `sequence::run` (run.rs 141-149) replaced by the advisor's text; `returned`'s `# Safety` cites both halves of K-4, K-3, K-1, K-2; `finished_task`'s `SAFETY` cites K-3 (C2) and K-1 (C3); the comment at `set_end` cites K-4 first and object-model.md as the reason; `transfer_back`'s `SAFETY` cites K-1; `run_stands`' `# Safety` names K-1 to K-4.
4. F-3: `Entrances.resume` doc (advisor's text), `thunk.rs` `Stub::Resume` doc (advisor's text), `jit.rs` `SAFETY` (states discharge by unreachability, `ResumeIo` named, and the check: `lower::program` panics on a task row or `Par`, for which `rows::lowering` is `None`, so a loaded module makes no task or job), native.md 「`Image`」, `clif::the_task_and_job_stubs`' comment (the `resume` stub does not read `argv[2]`). Expected values of the CLIF pin unchanged. New stand-in test of the `ResumeIo` arm.
5. F-4/F-5/F-6: `opened`'s `# Safety` gains entry/job provenance and the `argv` clause (advisor's text); the call site of `opened_entry` names the clause; `enter`'s comments cite SM-5 and `sequence::run`'s `# Safety` instead of `Exec::enter`; `Current` gone from `run`'s contract (K-3 wording). Tests for `exit` in a task item and in a job item. `NativeMachine::clif`'s doc names `eml$stub$start/resume/job`. testing.md: `exec::tests::with_then_an_entry_then_with`, `exec::tests::an_entry_is_opened_and_finished_through_cells` (native.md 「`eml_enter`」's mention of the first fixed too). native.md: the "only stand-in tests call the stubs" sentence made exact. F-6 e: comment on `a_task_without_an_outcome_is_not_finished`.

## New and changed tests (all in `crates/eml_nrt/src/exec.rs`, module `exec::tasks`, lib tests)

- `two_workers_enter_task_items_at_once` (2 workers, `Sched::Sequential`, `Limits.workers` = 2 through `run_doors`). `main` records its `argv` address (the run's), opens the root scope and starts task A (closure `imm(1)`) owned by worker 0 and task B (`imm(2)`) owned by worker 1 (`spawn_on`). The `start` stand-in picks its latches by `worker.core.index()` (not by the closure word, so the red tree cannot hang): records `(index, argv address, argv[0])`, opens `inside[me]`, waits `inside[other]` (both are now inside a task item), writes its markers `imm(100 + 10*me + j)` to `argv[0..3]`, opens `written[me]`, waits `written[other]`, reads the three words back, records whether they equal its markers, deposits. An `Opens` guard opens both of its own latches on every exit of the stand-in (normal or unwind). Asserts: the two addresses differ from each other and from the run's; each read its own closure; each read back its own markers; the run is `Ok`.
- `a_task_on_another_worker_leaves_the_roots_word` (2 workers): `main` (worker 0) starts a task on worker 1, writes `imm(77)` as the root's `Task` to `argv[0]`, opens `root_written`, waits `task_written`; the task (worker 1) waits `root_written`, writes `imm(5)` to its own `argv[0]`, opens `task_written` (guarded), deposits. A recording `root_result` stand-in (new helper `run_stands_and_result`; `run_doors` gained a `result: Door` parameter) asserts it received `imm(77)`.
- `a_job_item_leaves_its_result_as_the_end`: now also asserts the job's `argv` address is not the run's (`main` records it).
- `a_task_resumed_from_an_operation_receives_its_number` (1 worker): the task turns the `Resume` that `ready(me, imm(7))` returns into a hand-built `Runnable::ResumeIo { .., op: 42 }` and schedules it (no `cells` path makes a `ResumeIo` without a driver op; said in the comment). Asserts the resume stand-in saw `[(imm(7), WOKE, 42)]` in `argv[0..3]`.
- `an_exit_in_a_task_item_ends_the_run_with_its_code` (1 worker): the start stand-in sets `worker.exit = Some(3)` and calls `ctx.exit_abort()`; asserts `Ok(Finished { exit: Some(3), .. })`.
- `an_exit_in_a_job_item_leaves_no_end` (1 worker): task forks a job and parks on it; the job stand-in exits with 4; asserts exit `Some(4)` and the resume stand-in never ran. Both exit tests run at one worker and end by `exit`, not by an entry's error, so section 6 does not put them under `fatal::`.
- Helpers added: `Latch`, `Opens` (local copies of `eml_sched/tests/support.rs`'s pattern; `pub(crate)` inside the `cfg(test)` module only), `unit_result`, `run_stands_and_result`.

### Red step (on the staged tree as it was, before the fix; no sanitizer)

`cargo nextest run -p eml_nrt --lib -E 'test(/exec::tasks::/)'`: 16 run, 13 passed, 3 failed:
- `two_workers_enter_task_items_at_once`: "the argvs are 0x78f4b5ffde20 and 0x78f4b5ffde20, the run's is 0x78f4b5ffde20".
- `a_task_on_another_worker_leaves_the_roots_word`: `left: [Word::imm(5)] right: [Word::imm(77)]`.
- `a_job_item_leaves_its_result_as_the_end`: "the job item is entered with the run's argv" (left == right).
Determinism: `--stress-count 50` of the three: `50/50 stress run iterations: 0 passed, 50 failed` (every iteration all three failed).
The other three new tests pin behaviour the staged engine already had (`ResumeIo` layout, `exit` in task/job): they passed on the staged tree; their bite is shown by mutants.

### Mutants (each applied alone to the fixed tree, then restored; `cmp` confirmed)

| Mutant | Killed by |
|---|---|
| every item uses `entrances.argv` (the pre-fix code) | the three red tests above; under TSan the two-worker test stops with `WARNING: ThreadSanitizer: data race` (Write by T2 / previous write by T3), exit 66 |
| `Job` items use `entrances.argv`, `Entry` items the local words | `a_job_item_leaves_its_result_as_the_end` |
| `Entry` items use `entrances.argv`, `Job` the local words | `two_workers_enter_task_items_at_once`, `a_task_on_another_worker_leaves_the_roots_word` and 5 more (the run's argv is 1 word now) |
| `Err(Ended::Exit) => Ok(())` in `enter` | both exit tests (`Deadlock`; "a job item returns without its end") |
| on `exit` in a job, `set_end(argv[0])` and return `Ok` | `an_exit_in_a_job_item_leaves_no_end` (resumed 1 != 0) |
| on `exit` in a job, `set_end(argv[0])` then still `Err(Ended::Exit)` | SURVIVES: on `Halt` the loop delivers no end, so nothing observes it |
| `ResumeIo` arm writes `()` to `argv[2]` | `a_task_resumed_from_an_operation_receives_its_number` (`(imm(7), 0, 1)` vs `(.., 42)`) |
| `ResumeIo` arm calls `resumed(.., false)` | SURVIVES: `io` changes only the budget refill, not observable from a stand-in without a hook |

## Table: call in the new arms, discharged by (final line numbers, `crates/eml_nrt/src/exec.rs` unless named)

| Call | Discharged by |
|---|---|
| `Registry::started(cell)` (246), `resumed(cell, wake, false/true)` (257, 259); safe functions, C3 | the engine: `cell`, `wake`, `op` come from the `Entry` the loop handed to `enter` (SM-5; `opened`'s and `opened_entry`'s `# Safety`), once per item; that the registry was moved only lawfully before: K-1 |
| `heap_mut().transfer_back(word, spawner)` (252) | the engine for the `Ctx` (this worker's, under the task's ID the loop set) and `spawner` (returned by `started`); K-1 for the word (C2 by whoever called `Registry::start`/`schedule`) |
| writes to `argv` (199 root; 215 job; 254, 267-269 entry) | 199: the root-`argv` sentence of `run`'s `# Safety`; 215, 254, 267-269: the engine alone (its own local `words`, line 137) |
| `eml_enter` (151) | the existing `Door` clauses plus K-2 |
| `argv.read()` in `returned` (319) | root items: `run`'s root-`argv` clause; task/job items: K-2 (`argv[0]` left initialised) |
| `cells::finish(.., outcome, ..)` (376) | C1: the engine (this worker's `Ctx` and `Here`, still under the task's ID); C2 for `outcome`: K-3; C3: K-1 |
| `core.here()` (371) | the engine: passed only to `cells::finish` (SM-7) |
| `core.schedule(run)` (380) | the engine: `run` is what `cells::finish` returned |
| `core.set_end(result)` (347) | K-4 (one reference under the job's ID; the `share` clause); once per item and before `Ok`: the engine |
| `decref(result)` of a root item (327) | unchanged (`result_rc` clause) |
| `sequence::run` (`run.rs` 149) | the new `SAFETY` comment (`run.rs` 141-148): the four things the engine does; everything else is K-1 |

## The `# Safety` texts that changed (Japanese in the code; English drafts = the advisor's)

- `run` (run.rs): replaced "`start`と`resume`は…`Current`に預けて戻る。`job`が`argv[0]`に置く結果は…1つ持つ。`entrances.argv`は…タスクを再開するrunでは、少なくとも`ARGV_WORDS`語を指す。" by K-1 to K-4 (advisor 2, verbatim in meaning) and the advisor's `entrances.argv` sentences (advisor 1; "three words" in place of the private constant).
- `opened` (exec.rs 178-182): advisor 4's text plus the existing first sentences.
- `returned` (exec.rs 287-296): `argv` parameter clause (from `opened`), `argv[0]` initialised (root: `run`; others: K-2), K-4 both halves, K-3, K-1.
- `run_stands` (exec.rs tests): "代役は`run`の約束のK-1からK-4を守る…戻った後にそれへのポインタを持たない".
- Unchanged in wording: `opened_entry`, `finished_task`, `fatal`, `stop`, `ctx_of`, `worker_of`.

## Commands and results (all through the wrappers, one at a time)

- `D cargo build`: exit 0.
- `D cargo nextest run --no-fail-fast` (full): first run 5657 passed, 1 failed (`placement::enter_holds_no_reference_across_eml_enter`, see Deviation 1); after the fix: `5658 tests run: 5658 passed (1 slow), 45 skipped`, exit 0.
- `D cargo clippy --all-targets -- -D warnings`: exit 0. `D cargo fmt --check`: exit 0 (re-run at the end: 0).
- `D bash nix/crate-graph.sh --check`: exit 0.
- G5 surface/citations: `8 tests run: 8 passed`.
- UI: `cargo nextest run -p eml_cli --test integration -E 'test(ui::)'`: `55 tests run: 55 passed`; `git status --porcelain | grep '\.snap'`: nothing.
- G7 timing `-j 1`: `-p eml_nrt --lib`: 110 passed (0.273 s total); `clif::the_task_and_job_stubs`: 1 passed. No SLOW.
- Miri `-p eml_nrt --lib -- entries:: census:: constants:: stack:: exec:: rows:: worker::`: strict provenance: 61 passed, 2 ignored (user 9.97 s); strict provenance + tree borrows: 61 passed, 2 ignored (user 12.6 s). Both ran `exec::tests::an_entry_is_opened_and_finished_through_cells` and `exec::tests::with_then_an_entry_then_with`.
- ASAN-nrt: 90 + 19 passed, exit 0. ASAN-native: 5 + 232 passed (1 ignored), exit 0. ASAN-sched: 99 + 254 passed, exit 0.
- TSAN-sched: 254 passed, exit 0. TSAN-nrt (`--test integration`): 38 passed, exit 0. NEW `-p eml_nrt --lib -- exec::tasks::` (gates.md TSan form): `16 passed; 0 failed`, exit 0, `fatal::` included, `two_workers_enter_task_items_at_once ... ok` in it. `--skip fatal::` not needed. Under the pre-fix mutant the same line reports the data race (exit 66).
- Cross clippy X-win, X-linux, X-arm, X-mac: exit 0 each (each re-checked `eml_nrt`).
- actionlint (`nix shell nixpkgs#shellcheck -c nix run nixpkgs#actionlint -- .github/workflows/ci.yml`): exit 0, no findings.
- Stress: `cargo nextest run -p eml_nrt --lib -E 'test(/exec::tasks::/) | test(/run::policy::/)' --stress-count 2000 -j 1`: `2000/2000 stress run iterations: 2000 passed` (17 tests per iteration; 94 s).
- `ja-space.sh`: one hit, from my K-4 line that split 「evidence の3つの物体」 over two lines (the space is part of the section name); I reflowed it so the name is on one line; re-run: no output.
- Standing greps: `strand|Stacks|CreateFiber|thread_local!` empty; `rows::call|#[used]` empty.
- Raw outputs: `/home/arakaki/Projects/eml/.git/nc-keep/jt/JT-3c-fix/` (red-stress, full, miri-sb/tb, asan-*, tsan-*, tsan-mutant, cross-*, actionlint, stress).

## Japanese (natural-japanese: SKILL.md read in full via Read; lint `ja-lint.sh` on the added lines: 4 informational findings only (repeated sentence leads, TTR), no forbidden phrase or translationese; kept: the leads are identifiers and spec vocabulary)

| English draft | Japanese |
|---|---|
| The words of the `argv` a task or job item is entered with. The `Entry` arm writes up to three: ... The emitted `start` and `job` stubs read `argv[0]`, the `resume` stub reads `argv[0]` and `argv[1]`, and each writes its result to `argv[0]`. | タスクの項と仕事の項に入るときの`argv`の語の数。`Entry`の腕は3語まで書く。`argv[0]`に閉包か継続を書き、再開では`argv[1]`に起こしを、`argv[2]`に操作の番号を書く。`Job`の腕は`argv[0]`に閉包を書く。生成した`start`と`job`のstubは`argv[0]`を読み、`resume`のstubは`argv[0]`と`argv[1]`を読み、どれも結果を`argv[0]`に書く。 |
| Task and job items are entered with words of this frame, because workers may enter such items at the same time. The run's `argv` is the root items' only, used only by worker 0's thread. The place is taken once here with `addr_of_mut!` (the same as `&raw mut`); the array is not named again; no reference is made. | タスクの項と仕事の項は、このフレームの語で入る。workerどうしは同時にそうした項に入りうるからである。runの`argv`は根の項だけのもので、それを使うのは根の項を動かすworker 0のスレッドだけである (…)。場所は`&raw mut`と同じ`addr_of_mut!`でここで1回だけ取り、この後は配列を名前で使わない。参照は作らない |
| K-1 .. K-4 (advisor 2) | `run`の`# Safety`のK-1からK-4 (run.rs 73-89) |
| `entrances.argv` sentences (advisor 1) | `entrances.argv`は根の項の引数と結果の場所である。…タスクの項と仕事の項を呼ぶ`argv`は`entrances.argv`でなく、その1回の呼び出しの間だけ生きる、workerの自分の3語である。`start`、`resume`、`job`は、戻った後にも切られた後にも、それへのポインタを持たない。 |
| The `SAFETY` at `sequence::run` (advisor 2) | `NativeWorkers`と`NativeExec`はSM-5とSM-9を守る。エンジンが`WorkerCore`を通して行うのは4つである (SM-7)。… |
| `Entrances.resume` (advisor 3) | 待っていたタスクを再開するstub。`argv[0]`は継続で、`argv[1]`は起こしである。`ResumeIo`の項では、`argv[2]`は操作の番号で、継続は`Std.Async.resume_io`が作るのと同じ、起こしと操作の組を取る。`Resume`の項では、`argv[2]`は`()`で、継続は起こしを取る。 |
| `Stub::Resume` (advisor 3) | `argv[0]`の継続を、`argv[1]`の起こしに適用する。`argv[2]`は読まない。`Resume`の項だけの入口で、継続が組を取る`ResumeIo`の項の正しい入口ではない。 |
| jit.rs: no item calling a stub arises from lowered code yet, so this machine keeps the stub part and K-1..K-4 of `run`'s contract by there being no such item; likewise for `ResumeIo`, for which the `resume` stub would not be a valid call. The lowering panics on a task row or `Par`, so a loaded module makes no task or job. | stubを呼ぶ項は、まだ下ろしたコードからは生まれない。だからこのマシンは、`run`の約束のうちstubとK-1からK-4にかかわる所を、それを呼ぶ項がないことで守る。`resume`のstubが正しい呼び出しにならない`ResumeIo`の項についての約束も、その項がないことで守る。下ろし (`lower::program`) は、`rows::lowering`が`None`を返すタスクの行と`Par`に出会うとpanicするので、`load`を終えたmoduleのコードはタスクも仕事も作らない (…「断る形」) |
| native.md: the emitted stubs are run by no test; their shape is pinned by the CLIF test; the stand-in tests pass their own Rust functions in place of the stubs. | 生成したstubはどのテストも動かさず、その形はCLIFのテストが固定する。代役のテストは、stubの代わりに自分のRustの関数を渡す。 |
| native.md step 4: root items enter with `entrances.argv`, used only by worker 0's thread; task and job items enter with three words in `enter`'s frame as `argv`, because workers may enter such items at the same time. | 根の項は`entrances.argv`で入り、それを使うのは根の項を動かすworker 0のスレッドだけである。タスクの項と仕事の項は、`enter`のフレームの3語を`argv`として入る。workerどうしは同時にそうした項に入りうるからである。 |
| testing.md: the integration tests run code on one worker; the lib's `exec::tasks::` runs stand-in task items on two workers, and CI's `tsan` job runs it with `fatal::`; the runs of `exec::tasks::fatal::` are all at one worker, so no test takes the path that stops N workers through `eml_fatal`. | 結合テストでコードを動かすのは1つのworkerだけである。2つのworkerで代役のタスクの項を動かすのはlibの`exec::tasks::`で、CIの`tsan`のジョブが`fatal::`を含めて流す (「ThreadSanitizer」)。`exec::tasks::fatal::`のrunはどれも1つのworkerなので、Nのworkerを`eml_fatal`で止める道を通るテストはない |
| Test comments (two workers, root word, ResumeIo, exit x2, job argv, Latch/Opens, F-6 e) | in exec.rs, each drafted in English first (as in this report's test section) |

## Files changed in this round

`.github/workflows/ci.yml`, `crates/eml_native/src/jit.rs`, `crates/eml_native/src/thunk.rs`, `crates/eml_native/tests/clif.rs` (comment only), `crates/eml_nrt/src/exec.rs`, `crates/eml_nrt/src/image.rs`, `crates/eml_nrt/src/run.rs`, `docs/implementation/testing.md`, `docs/spec/native.md`.

Cached stat (whole unit): 18 files changed, 1748 insertions(+), 105 deletions(-); `crates/*/src/*`: 7 files, 1583 insertions(+), 81 deletions(-).

## Deviations

1. `addr_of_mut!` instead of the literal `&raw mut` (above).
2. native.md 「`eml_enter`」's `exec::with_then_an_entry_then_with` also got its full path (same shortening as testing.md).
3. `run_doors` gained a `result: Door` parameter; the stand-in runs' `Entrances.argv` is one word (it was `ARGV_WORDS`).
4. The `tsan` job's header comment in ci.yml names the new step's subject.

## Open questions

- Not observable without a hook: `io = true` for `ResumeIo` (budget refill) and "no end set on `exit` in a job" when the worker halts anyway (mutants survive; listed above).
- Lines no local run covered: none new for macOS/Windows (the four cross clippy lines type-check them; no per-OS code changed).

No background task, cargo, nextest or rustc process is left (`pgrep -x cargo; pgrep -x cargo-nextest; pgrep -x rustc` print nothing). Nothing committed; everything staged (`git add -A`).
