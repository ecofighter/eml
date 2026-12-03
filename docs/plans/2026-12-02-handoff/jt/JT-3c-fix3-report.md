# JT-3c, third fix round: no stub is emitted (staged on a8ec6254, not committed)

## For the Architect / the user first

- Nothing blocking. No soundness question was met: the absent-door check returns an internal error before any `unsafe` operation for the item, so it adds no new `unsafe` block.
- One mutant can't be killed by a test, by design: moving the absent-door check after the `cells` call (`started`/`resumed`) or after `transfer_back` gives the same run result (the run still ends with the same internal error). Only reading the code shows the check comes first. Details in "Mutants".
- `git add -A` also staged the Steward's own edit to `docs/plans/2026-11-17-jit-tasks.md` (it was in the tree when I started; I did not touch it).
- Beyond the brief's file list (consequences of the type change, each mechanical): the root-only test runs in `crates/eml_nrt/src/stack.rs`, `tests/end.rs`, `tests/hooks.rs`, `tests/run.rs`, `tests/services.rs` went back to their d1e1da51 text plus `start: None, resume: None, job: None` (they had dummy `Door`s at HEAD). `worker.rs` (two doc lines, H-5).

## Per item

1. `crates/eml_nrt/src/image.rs`: `Entrances.start`, `.resume`, `.job` are `Option<Door>`. The type doc gains: a door is present only when the program holds the code it enters; an item entering an absent one is refused by the run with an internal error. `start`/`resume` field docs unchanged (what `argv` holds and the Reprs). `job`'s doc no longer names a stub: "the job item's entrance; `argv[0]` is the job's closure and the door leaves the job's end in `argv[0]`".
2. `crates/eml_nrt/src/exec.rs`:
   - The check is in `opened`. In the `Item::Entry` arm it runs before `opened_entry`: `Start` uses `entrances.start`, and `Resume`/`ResumeIo` use `entrances.resume`. In the `Item::Job` arm it runs before the `argv` write. Messages: `"a task start has no entry"`, `"a task resumption has no entry"`, `"a job has no entry"`, all through `internal(..)` = `RuntimeError::Fault { fault: RunFault::Internal(..), function: "<native code>", at: None }`. That is the same kind as `"the root's result has no entry"`, the d1e1da51 refusal `"native code runs no task or job item"`, and the `cell_fault` refusals of `started`/`resumed`. `enter` turns the `Err` into `stop(this, error)` → `Halt::Stopped`, as before. `eml_enter` is never reached, so no reference to the owner can cross it. The placement test passes unchanged.
   - What happens to the item's word: it isn't released or touched. For an `Entry`, that's the closure (still the shared reference under the task's ID, not moved back) or the continuation. For a `Job`, it's the marked closure. It stays in the heap, and the failed run drops the heaps with everything else (`settle` runs no census on a failed run). The d1e1da51 refusal did the same ("語の参照は、失敗したrunのヒープとともに捨てる"), and so do the `started`/`resumed` refusal paths today. No `cells` state changes for the item: the cell stays as it was. The comment at the check says this.
   - `opened_entry` no longer takes `&Entrances` and returns `Result<(), _>`; `opened` passes the door it chose.
   - The `Entry` and `Job` arms, the per-item `argv` local, K-1 to K-4, every stand-in test and the two-worker test are kept.
   - `ARGV_WORDS`'s doc and the const-assert comment no longer speak of generated stubs. "それをstubに渡す" became "`door`に渡す" / "`Door`に渡す" in `opened`/`opened_entry`.
   - Test helpers: `run_doors` delegates to the new `run_entrances(main, [Option<Door>; 3], result, workers, sched)`. The new `run_stands_without(stands, absent: [bool; 3])` runs one worker and checks for stand-in panics whatever the result.
   - New tests in `exec::tasks::absent::`:
     - `a_task_start_without_its_door_stops_the_run` (the closure is a heap object, so the test also shows the failed run ends with the internal error and not a census error)
     - `a_task_resumption_without_its_door_stops_the_run`
     - `a_job_without_its_door_stops_the_run`
     - In the last two, the `start` stand-in asserts it runs once, so a mutant that sends the item to another door fails fast instead of hanging.
3. `crates/eml_nrt/src/run.rs`: the `# Safety` sentence on the three doors now reads "`start`、`resume`、`job`のうちあるものを…". K-1 says "`entrances`にあるどのthunkも". K-2, K-3 and K-4 say "`start`があれば…" / "`start`か`resume`があってそれが戻ったとき" / "`job`があれば". The argv paragraph says "`start`、`resume`、`job`のうちあるものは…". The Repr clause is unchanged.
4. `crates/eml_native/src/thunk.rs`, `tests/clif.rs`, `tests/machine.rs` are back to d1e1da51 exactly. In `jit.rs` only two things differ from d1e1da51:
   - the `Entrances` literal with `start: None, resume: None, job: None`;
   - the `SAFETY` comment at `run_in`. It now says the machine passes no `start`/`resume`/`job` door, so the clauses about them hold because nothing calls them. It keeps the `lower::program` sentence (task rows and `Par` panic, so no task or job is made), which still carries K-1 for `main`'s code.
5. `crates/eml_native/tests/common/native.rs`: d1e1da51 plus the three `None`s. `git --no-pager diff --no-ext-diff d1e1da51 --cached -- crates/eml_native/tests/machine.rs` prints nothing.
6. Docs:
   - `docs/spec/native.md` 「`Image`」: the stub sentences are removed. It now says when each door is present (only when the program holds its code; `NativeMachine` passes `None` for all three) and that the run refuses an item entering an absent one before any `cells` or heap use. `job` is described as an entrance. The `argv`/Repr text for `start`/`resume` is unchanged.
   - Item 4 of 「実行の始めと終わり」: "生成したstubは…CLIFのテストが固定する。代役のテストは、stubの代わりに…" is replaced by the absent-door refusal, what happens to the word, and "`NativeMachine`は3つとも渡さず、代役のテストは自分のRustの関数を渡す".
   - The restatement of `run`'s contract now says "のうちあるもの" twice and gains H-3's clause.
   - `docs/implementation/testing.md`:
     - In the `an_entry_is_opened…` entry, "stubなしに" became "`Door`なしに" and "stubの代わりに" became "`Door`の代わりに".
     - "代役のstubで" became "代役の`Door`で".
     - One sentence on `exec::tasks::absent` was added.
   - grep for `stub$`, `Stub::`, `define_stub`, `the_task_and_job_stubs` in `crates` and `docs` outside `docs/plans/`: no hit.
7. Review nits:
   - H-1: done in `enter`'s SAFETY comment, `opened`'s `# Safety`, `opened`'s Entry-arm SAFETY, `opened_entry`'s `# Safety`, and the `transfer_back` SAFETY: "`run`のK-1が許す`Runnable`か、エンジンかループが`cells`の関数から受け取ってそのまま積んだ`Runnable`".
   - H-2: the test's SAFETY comment now names both stand-in roles and the clauses.
   - H-3: done (native.md).
   - H-5: the SAFETY discharge in `finished_task` (C2) is now literal: "the end's word is what the item's `Door` or what it calls deposited under the task's ID with one reference; as K-3 says, the depositing runtime entry doesn't exist yet, so only this crate's stand-ins deposit now". The other places changed from "タスクの行が預けた" to "項が預けた": `finished_task`'s doc, `returned`'s arm comment, `worker.rs` `Current` doc and `outcome` doc, and native.md 「`Current`」.
   - H-6: `opened`'s and `returned`'s `# Safety` paragraphs are rewrapped (comment only; after it `cargo fmt --check`, `cargo build`, `cargo nextest run -p eml_nrt` (151 passed) and `ja-space.sh` (no output) were run again on the staged tree).

## Red step

The tests and helper went in first, with `opened` reading the doors through a temporary `.expect("red")`. Run: `cargo nextest run -p eml_nrt --lib -E 'test(/exec::tasks::absent::/)'` gave 3 run, 0 passed, 3 failed. Each failed with `left: Err(Fault { fault: Internal("a worker thread panicked"), .. })` against `right: Err(Fault { fault: Internal("a task start has no entry" / "a task resumption has no entry" / "a job has no entry"), .. })`.

## Mutants of the new check (each run against `exec::tasks::absent::`)

| Mutant | Killed by | How |
|---|---|---|
| M1: `Start` reads `entrances.resume` | `a_task_start_without_its_door_stops_the_run` (and 16 other `exec::tasks::` tests) | fail, fast |
| M2: `Resume`/`ResumeIo` read `entrances.start` | `a_task_resumption_without_its_door_stops_the_run` | fail, fast (the start stand-in's run-once assert). Before that assert was added, a hang (60 s timeout) |
| M3: job check replaced by `entrances.job.unwrap_or(entrances.main)` | `a_job_without_its_door_stops_the_run` | fail, fast (run-once assert). Before the assert, a hang |
| M3b: `entrances.job.or(entrances.start)` | `a_job_without_its_door_stops_the_run` | fail, fast |
| M4: start's message replaced by the resumption message | `a_task_start_without_its_door_stops_the_run` | fail, fast |
| M5: check moved after `opened_entry` (after `started`/`transfer_back`/`resumed`) or after the job's `argv` write | none | not observable: the run ends with the same internal error. Held by code reading only |

## Commands and results (on the staged tree, after `cargo fmt`)

- `D cargo build`: Finished, exit 0.
- `D cargo nextest run --no-fail-fast -p eml_nrt -p eml_native -p eml_cli`: 696 tests run, 696 passed, 2 skipped.
- `D cargo clippy --all-targets -- -D warnings`: exit 0.
- `D cargo fmt --check`: exit 0. The first run reported two formatting diffs in exec.rs; `cargo fmt` fixed them and the file was staged again.
- `D bash nix/crate-graph.sh --check`: exit 0.
- `D cargo nextest run -p eml_cli --test integration -E 'test(/^surface::/) | test(/^citations::/)'`: 8 passed.
- `git status --porcelain | grep '\.snap'`: no output.
- `D cargo nextest run --profile timing -j 1 -p eml_nrt --lib -E 'test(/exec::tasks::absent::/)'`: 3 passed, each about 0.003 s.
- Miri, `MIRIFLAGS=-Zmiri-strict-provenance cargo miri test -p eml_nrt --lib -- entries:: census:: constants:: stack:: exec::`: ok, 61 passed, 2 ignored.
- Miri, the same with `-Zmiri-tree-borrows`: ok, 61 passed, 2 ignored.
- TSan, `-p eml_nrt --lib -- exec::tasks::`: exit 0, 19 passed, the three new tests included, no warning.
- `bash .git/nc-keep/sc/ja-space.sh`: no output.
- No cargo, rustc or nextest process is left. A stray `until` wait loop of mine was killed; no background task is running.

`git --no-pager diff --no-ext-diff --stat d1e1da51 --cached`:
```
 .github/workflows/ci.yml                 |   10 +-
 crates/eml_native/src/jit.rs             |    9 +-
 crates/eml_native/tests/common/native.rs |    3 +
 crates/eml_nrt/src/exec.rs               | 1533 ++++++++++++++++++++++++++++--
 crates/eml_nrt/src/image.rs              |   19 +-
 crates/eml_nrt/src/run.rs                |  119 ++-
 crates/eml_nrt/src/stack.rs              |    3 +
 crates/eml_nrt/src/worker.rs             |   26 +
 crates/eml_nrt/tests/end.rs              |    3 +
 crates/eml_nrt/tests/hooks.rs            |    3 +
 crates/eml_nrt/tests/run.rs              |    6 +
 crates/eml_nrt/tests/services.rs         |    3 +
 docs/implementation/testing.md           |   11 +-
 docs/plans/2026-11-17-jit-tasks.md       |   30 +-
 docs/spec/native.md                      |   24 +-
 15 files changed, 1692 insertions(+), 110 deletions(-)
```
(The exec.rs count above was taken before `cargo fmt`, which changed only line breaks in two statements.)

`git --no-pager diff --no-ext-diff --cached --name-status` (against HEAD) lists: M for the five `crates/eml_native` files (jit.rs, thunk.rs, tests/clif.rs, tests/common/native.rs, tests/machine.rs), M for the nine `crates/eml_nrt` files (exec.rs, image.rs, run.rs, stack.rs, worker.rs, tests/end.rs, tests/hooks.rs, tests/run.rs, tests/services.rs), and M for docs/implementation/testing.md, docs/plans/2026-11-17-jit-tasks.md, docs/spec/native.md.

## Japanese

I wrote it under the natural-japanese skill, loaded by reading `SKILL.md` in full; no PLaMo. `ja-lint.sh` was run on a scratch file with every added Japanese line (`.git/nc-keep/jt/work/fix3-ja.md`). It reported two informational items: low TTR, and the sentence opening 「タスクの」 repeated 8 times, which comes from technical terms. I kept both. The paragraph check found nothing to change. English drafts of the main new sentences:

- `Entrances` doc: "Each of them exists only when the program holds the code it enters; an item entering an absent one is refused by the run with an internal error." → 「どれも、入る先のコードをプログラムが持つときだけあり、ないものに入る項は、runが内部の誤りで断る。」
- `job` field: "Where a job item enters. `argv[0]` is the job's closure, and the `Door` leaves the job's end in `argv[0]`." → 「仕事の項が入る所。`argv[0]`は仕事の閉包で、`Door`は仕事の終わりを`argv[0]`に残す。」
- At the check: "If the entrance's `Door` is absent, refuse before using `cells` or the heap, so no task's state changes. The item's word stays in the heap, and, as when `Registry::started` and `Registry::resumed` refuse, the failed run discards it with the heap." → 「入る所の`Door`がなければ、`cells`もヒープも使う前に断るので、どのタスクの状態も変わらない。項の語はヒープに残り、`Registry::started`と`Registry::resumed`が断ったときと同じく、失敗したrunがヒープとともに捨てる」
- Job arm: "If the entrance's `Door` is absent, refuse before doing anything, as for task items." → 「入る所の`Door`がなければ、タスクの項と同じく、何もする前に断る」
- H-1 clause: "a `Runnable` K-1 of `run` allows, or one the engine or the loop received from a `cells` function and scheduled as it was" → 「`run`のK-1が許す`Runnable`か、エンジンかループが`cells`の関数から受け取ってそのまま積んだ`Runnable`」
- H-2: "The test stands in for the loop and the `Door` and meets `opened`'s and `returned`'s `# Safety`. The `Entry`'s fields are what `schedule` makes from the `Runnable` `Registry::start` returned (the first case of K-1), and the `Ctx` is switched to its ID before `opened`. The test writes `cur.outcome` where the `Door` would." → 「テストはループと`Door`の代わりをして、`opened`と`returned`の`# Safety`を満たす。`Entry`の欄は、`Registry::start`が返した`Runnable`から`schedule`が作るものと同じで (`run`の約束のK-1の1つ目の場合)、`opened`の前に`Ctx`をそのIDに切り替える。`cur.outcome`には、`Door`が書く所でテストが書く」
- H-3: "holds no uncounted pointer to the objects of the words it passed or to what only they keep alive" → 「渡した語の物体と、それだけが生かす物体への数えないポインタを持たず、」
- H-5 (literal): "C2: by the caller's promise (K-3), the end's word is what the `Door` the item entered, or what it calls, deposited under the task's ID, handing over one reference. As K-3 says, the depositing runtime entry doesn't exist yet, so only this crate's stand-ins deposit now." → 「C2: 終わり方の語は、呼ぶ側の約束 (`run`の約束のK-3) により、項が入った`Door`かそれが呼ぶものがタスクのIDの下で預け、参照を1つ渡したものである。K-3のとおり、預けるランタイムのエントリはまだないので、今預けるのはこのcrateの代役だけである。」
- jit.rs SAFETY: "The machine passes no `start`, `resume` or `job` `Door`, so the parts of `run`'s contract about them hold because nothing calls them." → 「マシンは`start`、`resume`、`job`の`Door`を渡さないので、`run`の約束のうちそれらにかかわる所は、呼ぶものがないことで成り立つ。」
- run.rs: "if `start` is present, it takes …" → 「`start`があれば、それは…」; "those of `start`, `resume`, `job` that are present" → 「`start`、`resume`、`job`のうちあるもの」.
- native.md 「`Image`」: "Each exists only when the program holds the code it enters, and `NativeMachine` passes `None` for all three. The run stops, with an internal error before using `cells` or the heap, an item entering an entrance without a `Door`." → 「どれも、入る先のコードをプログラムが持つときだけあり、`NativeMachine`は3つとも`None`を渡す。runは、`Door`のない入る所に入る項を、`cells`もヒープも使う前に内部の誤りで止める (「実行の始めと終わり」)。」
- native.md item 4: "If the item's `Door` is absent, `enter` stops the run with an internal error before using `cells` or the heap. The item's word is discarded with the failed run's heap. `NativeMachine` passes none of the three; the stand-in tests pass their own Rust functions." → 「`enter`は、項が入る所の`Door`がなければ、`cells`もヒープも使う前に内部の誤りでrunを止める。項の語は、失敗したrunのヒープとともに捨てる。`NativeMachine`は3つとも渡さず、代役のテストは自分のRustの関数を渡す。」
- testing.md: "The three tests of module `exec::tasks::absent` check that, in a run missing one of the `start`, `resume`, `job` `Door`s, an item entering that `Door` stops the run with an internal error." → 「module `exec::tasks::absent`の3つのテストは、`start`、`resume`、`job`のどれか1つの`Door`がないrunで、その`Door`に入る項が内部の誤りでrunを止めることを確かめる。」

## New `unsafe` blocks

None in production code. The test helpers `run_doors` → `run_entrances` and `run_stands_without` each have one `unsafe` call, with a SAFETY comment citing the caller's promise (`run_stands`'s `# Safety`). Each new test's `run_stands_without` call names what its stand-ins pass to `cells` and the core.

## Not covered locally

No per-OS code changed; cross lines were not run.

## Deviations

- The old "stub" wording in existing stand-in test comments ("`start`のstubの`argv[0]`…") was left as it was: those comments name the stand-in entrance and claim no emitted stub. The words the brief's grep targets have no hit.
