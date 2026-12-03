# JT-3c, second fix round: report (staged on d1e1da51, not committed)

## For the Architect and the user first

- Told, not asked (the advisor's section 5, item 3): H-2's stub shape, approved in the plan, does not fit compiled `Start` and `Resume` items with today's std. The `start` stub runs the closure with no `Async` handler. The `resume` stub passes the raw `Wake` tag where a continuation takes a boxed word, and it ignores `argv[2]`. JT-7 settles the doors. If JT-7 replaces the stubs with doors over the compiled `Std.Async` entry functions, that amends H-2's `Entrances` bullet when JT-7 is planned. Nothing reaches the stubs at this commit, so the closure here is text only.
- No advisor text contradicted the code. Where I changed an advisor text, the reason is listed under "Advisor texts changed".
- I left `docs/plans/` alone, as the brief says. The plan's amendments in advice sections 3 (b) and 4 were already staged.

## Per item

1. **G-1** (text only)
   - `crates/eml_nrt/src/image.rs`:
     - The `Entrances` type doc (lines 224-227) now says the three fields are where task and job items enter, and that each field says what `argv` holds and in which Repr.
     - `Entrances.start` (234-237) and `Entrances.resume` (238-243) carry the advisor's texts.
   - `crates/eml_native/src/thunk.rs`:
     - The `Stub` type doc (60-63) gains the `eml$apply$1` sentence and says that `Start` and `Resume` are a correct entrance of no compiled item yet.
     - `Stub::Start` (65-66) and `Stub::Resume` (68-70) carry the advisor's texts.
   - `crates/eml_native/src/jit.rs`, the `SAFETY` comment at `run_in` (about 758-764): the two sentences are replaced with the advisor's text. The sentence about `lower::program` panicking stays.
   - docs/spec/native.md 「`Image`」 (line 150):
     - "…に入るstubである" becomes "…がコードに入る所である".
     - The `start`/`resume` texts are replaced with the two field texts.
     - The `job`, `define_stub`, `Thunk` and `eml$apply$1` sentences are unchanged.
     - The final two sentences are replaced with the advisor's text.
   - `crates/eml_native/tests/clif.rs`, the comment of `the_task_and_job_stubs`, carries the advisor's text.
   - `crates/eml_nrt/src/exec.rs` `opened_entry`: the optional line above the three writes is added.
   - `crates/eml_nrt/src/run.rs`, `run`'s `# Safety`: a sentence after the `start`/`resume`/`job` clause gives the Reprs of `argv`.
   - native.md line 155 restates this; it now says "「`Image`」の`argv`で、そこに書くReprで".
   - Grep check: I searched native.md, testing.md, `crates/eml_nrt` and `crates/eml_native` for stub, entrance and `Resume` wording. No remaining text says the emitted `start` or `resume` stub is a right entrance. The "継続は起こしを取る" in `Entrances.resume` describes the item, not the stub.
2. **G-2**
   - `run.rs` K-1: the advisor's paragraph is appended to K-1's text.
   - native.md:155 (the restatement of K-1) gains the matching clause: "`WorkerCore::schedule`には`cells`の関数が返した`Runnable`をそのまま1回だけ渡すか、自分のセルとIDで語が即値の`Runnable`だけを渡し".
   - `exec.rs`:
     - `opened`'s `# Safety` and `opened_entry`'s `# Safety` both get the entry sentence.
     - The `SAFETY` comment at `opened`'s call of `opened_entry` now names K-1 in place of "`cells`の`Runnable`".
     - `enter`'s comment at the call of `opened` is the advisor's text.
     - The `transfer_back` comment is the advisor's text.
   - The three tests' `SAFETY` comments: `a_task_resumed_from_an_operation_receives_its_number`, `a_task_that_starts_twice_stops_the_run` and `a_task_that_resumes_without_waiting_stops_the_run`.
3. **G-3** (`exec.rs`)
   - `returned`'s `# Safety` gains the `worker.cur` sentences.
   - The comment at `finished_task` is the advisor's text.
   - `enter`'s comment at the call of `returned` names SM-5, that `opened` returned `Ok` and wrote `worker.cur`, the `argv` clauses, `result_rc`, K-4, K-3 and K-1.
   - `# Safety` lines are added on `nothing`, `trampoline`, `result_unit` and `records`.
4. **G-4** (the only production-code change)
   - `exec.rs`: `NativeExec.entrances` is now `Entrances` and `new` takes it by value. `enter` reads `unsafe { (*this).entrances }`, and its comment is reduced to SM-5 (a copy read from a field place; no reference is made).
   - `run.rs:248` passes `*self.entrances`.
   - The test call sites (`with_then_an_entry_then_with` and `an_entry_is_opened_and_finished_through_cells`) pass `entrances` by value.
5. **G-7**
   - `run.rs` K-3 gains the clause at its end.
   - `exec.rs` `deposit`'s doc gains the sentence.
   - native.md (the 「実行の始めと終わり」 item 4 sub-bullet) now reads literally. It names no specific depositor in the first sentence. A second sentence says the depositor is the task rows' runtime entry, which does not exist yet, so for now only the tests' stand-ins deposit.
6. **G-5**: one sentence each in the doc comments of `two_workers_enter_task_items_at_once` and `a_task_on_another_worker_leaves_the_roots_word`.
7. **G-6**: `an_exit_in_a_job_item_leaves_no_end` is renamed to `an_exit_in_a_job_item_does_not_finish_the_job`. Its comment is now "仕事の項の中の`exit`は、その終了コードでrunを終え、仕事を待つタスクは再開しない。" A grep found no mention in testing.md or native.md.
8. **G-8**
   - `ci.yml`:
     - Lines 394-395: the spaces between Japanese and Latin are removed.
     - Line 393 already had none.
   - `exec.rs` `Stands`' doc: "runの4つの入口の代役。"
   - `exec.rs` beside `ARGV_WORDS`: `const _: () = assert!(ARGV_WORDS == 3);` with the comment "生成したstubは`argv`のずれ0と8を読み、文書は3語と書くので、数を変えたらこれらも見直す".
   - `run.rs:146`: the comment is rewrapped.
   - `addr_of_mut!` stays.
   - I also rewrapped every changed comment line wider than 120 columns (display width, a full-width character counting as 2), so no added line in the diff is wider than that.

## Advisor texts changed

- I wrote "door" as "入る所" (entrance/door). The document already uses that term for `Entrances` ("runがコードに入る所"), and "入口" already means the entry function.
- In "correct entrance", "入口" is kept, as in the existing `Stub` doc.
- The advisor's `run` clause was an inserted parenthesis. I made it a separate sentence after the clause; the content is the same.
- The test `SAFETY` text for the two refusal tests: "The stand-in schedules a hand-built `Runnable` for its own cell and ID with an immediate word, K-1's second case; the registry refuses it before any heap operation." I kept its meaning and wrote it in Japanese.
- G-7 in native.md: the advisor offered "(the stand-ins of the tests, until the rows exist)" as an optional parenthesis. I wrote it as a sentence instead, because the skill keeps content out of parentheses.

## Commands and results (all through the wrappers, on the staged tree)

- `D cargo build`: exit 0.
- `D cargo nextest run --no-fail-fast -p eml_nrt -p eml_native -p eml_cli`: exit 0, `694 tests run: 694 passed, 2 skipped`. This includes `eml_native`'s `placement::` (25 tests, among them `enter_holds_no_reference_across_eml_enter`).
- `D cargo clippy --all-targets -- -D warnings`: exit 0.
- `D cargo fmt --check`: exit 0, no output.
- Miri, `-p eml_nrt --lib -- entries:: census:: constants:: stack:: exec:: rows:: worker::`:
  - Strict provenance: 61 passed, 2 ignored (user 10.5 s).
  - Strict provenance plus tree borrows: 61 passed, 2 ignored (user 13.4 s).
- TSan, `-p eml_nrt --lib -- exec::tasks::`: exit 0, 16 passed. The run includes the renamed `an_exit_in_a_job_item_does_not_finish_the_job`.
- `bash .git/nc-keep/sc/ja-space.sh`: no output, exit 0.
- G-4 mutants. I applied each one to `src/` by script, ran it, and restored it from a copy; `git diff --stat` was empty after each restore.
  - Placement, `let entrances = unsafe { *&(*this).entrances };` in `enter`: `placement::enter_holds_no_reference_across_eml_enter` FAILS (24 passed, 1 failed).
  - Miri mutant A (`Published::new` publishes `(&mut (*this).worker as *mut Worker<'_>).cast()`), test `exec::tests::with_then_an_entry_then_with`:
    - Stacked Borrows: UB, "trying to retag from <319465> for Unique permission … does not exist in the borrow stack".
    - Tree Borrows: UB, "reborrow through <308062> … is forbidden".
  - Miri mutant B (`run` takes `this = &mut self` and writes `self.worker.counts[2] = 1` after `Published::new`):
    - Stacked Borrows: UB, "trying to retag from <319463> …".
    - Tree Borrows: UB, "reborrow through <308061> … is forbidden".
  - So both mutants are killed in both models, as before.
  - An extra mutant that the Miri test does not kill (and never did): `with` reborrowing through `&mut *this`. JT-3b's F-1 records the same result, and `enter` is not exercised under Miri.
- I ran the Japanese lint (`ja-lint.sh docs/spec/native.md`); it only listed paragraphs.
- No cargo, rustc or nextest process is left (`pgrep` empty). No background task.
- `git diff --cached --name-status`: the same 18 files as at the start, M only.

## Japanese: written under the natural-japanese skill

I read SKILL.md in full, since there is no Skill tool here. The English drafts are below; Japanese is as staged.

- `Entrances` type doc. EN: "`start`, `resume` and `job` are where task and job items enter the code. What `argv` holds and in which Repr is written on each field."
- `Entrances.start`, `Entrances.resume`, `Stub`, `Stub::Start`, `Stub::Resume`, the `jit.rs` `SAFETY` comment, the native.md 「`Image`」 replacement, the `clif.rs` comment, the K-1 paragraph, the K-3 clause, `deposit`, `opened` / `opened_entry` / `enter` / `transfer_back` / `returned` / `finished_task`, the test thunks' `# Safety`, the three test `SAFETY` comments: the advisor's English texts in `JT-3c-advice-2.md` sections 2 and 3 (a), (c), (d), (e).
- `enter`'s comment at `returned`. EN: "By SM-5 the entry returned and no borrow derived from `this` is live; these two borrows last only for `returned`. `opened` returned `Ok` for this item and wrote `worker.cur`. `argv` is where the item entered, and `argv[0]` is initialised (for a root item `run`'s `argv` promise, otherwise K-2). The root's result is by `run`'s `result_rc` promise, a job's result by K-4, a deposited end by K-3, and `cells` and the core by K-1."
- `enter`'s `entrances` read. EN: "By SM-5, `this` is the pointer the run's callback received, and no borrow derived from `this` is live. It only reads a copy from a field place and makes no reference."
- The `run` `argv` sentence. EN: "The words of `argv` are in the Reprs that doc gives: the wake is the raw `Wake` tag and the operation the raw number, neither a boxed word."
- native.md:155 addition. EN: "they give `WorkerCore::schedule` only a `Runnable` a `cells` function returned, once and unchanged, or a `Runnable` for their own cell and ID whose word is an immediate".
- native.md item 4 sub-bullet. EN: "A task item passes the end deposited in the worker structure's `Current` to `cells::finish` … The task rows' runtime entry is what deposits the end; it does not exist yet, so for now only the tests' stand-ins deposit."
- G-5. EN: "If the other worker (worker 1) stops before it reaches its stand-in, this test hangs rather than fails."
- G-6. EN: "An `exit` in a job item ends the run with its code, and the task waiting for the job is not resumed."
- `Stands`. EN: "Stand-ins for the run's four entrances."
- `ARGV_WORDS` assert. EN: "The emitted stubs read `argv` at offsets 0 and 8 and the docs say three words, so if the number changes, review those too."
- ci.yml: only spaces removed.

## Files changed in this round

- `crates/eml_nrt/src/exec.rs`, `run.rs` and `image.rs`.
- `crates/eml_native/src/thunk.rs` and `jit.rs`.
- `crates/eml_native/tests/clif.rs`.
- `docs/spec/native.md`.
- `.github/workflows/ci.yml`.

All are within the 18 already staged.

## Lines no local run covered

None new; no per-OS code was touched.

## Deviations and open questions

- Deviations: none beyond "Advisor texts changed".
- Open: none.
