# JT-3c, second fix round (staged on d1e1da51; do not commit)

Read `jt/unit-brief-common.md` first (the common rules: wrappers, one cargo at a time, Japanese under the `natural-japanese` skill, stage and do not commit). All paths below without a root are under `/home/arakaki/Projects/eml/.git/nc-keep/`.

The unit "Enter task and job items" is staged whole (18 files). A second review (`jt/JT-3c-review-2.md`, findings G-1 to G-8) and a Fable advisor (`jt/JT-3c-advice-2.md`) have answered. You apply the advisor's texts and the small fixes below. The plan file is already amended and staged: do not edit `docs/plans/`.

## What to do

1. **G-1 (text only; no change to any stub, to `enter`'s writes or to the CLIF pin).** Apply `JT-3c-advice-2.md` section 3 (a) in full: `Entrances.start`, `Entrances.resume` and the type doc in `crates/eml_nrt/src/image.rs`; `Stub`, `Stub::Start`, `Stub::Resume` in `crates/eml_native/src/thunk.rs`; the `SAFETY` comment at `run_in` in `crates/eml_native/src/jit.rs`; docs/spec/native.md 「`Image`」; the comment of `the_task_and_job_stubs` in `crates/eml_native/tests/clif.rs`; the optional line above the three writes in `opened_entry`. And section 2's clause in `run`'s `# Safety` (the Reprs of `argv`). After this, no text anywhere says the emitted `start` or `resume` stub is a right entrance of a compiled item: grep native.md, testing.md and the two crates for such a sentence and fix any you find.
2. **G-2.** Section 3 (c): the paragraph added to K-1 in `run`'s `# Safety` (and wherever native.md restates K-1, keep the two in step); `opened`'s and `opened_entry`'s `# Safety`; `enter`'s comment at the call of `opened`; the `transfer_back` comment; the `SAFETY` comments of the three tests that schedule a hand-built `Runnable`.
3. **G-3.** Section 3 (d): `returned`'s `# Safety`, the comment at `finished_task`, `enter`'s comment at the call of `returned`, one `# Safety` line on each of the test thunks `trampoline`, `result_unit`, `records`, `nothing`.
4. **G-4 (the only code change to production code).** Section 4: `NativeExec` stores `entrances: Entrances` by value; `new` takes it by value; `enter` reads it with a copy of the field place and the comment reduces to SM-5; `NativeWorkers` passes `*self.entrances`; test call sites follow. Check that `placement::enter_holds_no_reference_across_eml_enter` and the Miri test `exec::tests::with_then_an_entry_then_with` still pass and still kill their mutants as before (run the placement tests; say what you ran).
5. **G-7.** Section 3 (e): the clause at the end of K-3; `deposit`'s doc; native.md's sentence literal if it reads as if the rows existed.
6. **G-5.** One comment sentence in each of the two latch tests: a peer that stops before its stand-in is a hang, not a failure.
7. **G-6.** Rename `an_exit_in_a_job_item_leaves_no_end` to `an_exit_in_a_job_item_does_not_finish_the_job` and make its comment say only what is asserted. Update any mention (testing.md, native.md).
8. **G-8.** `.github/workflows/ci.yml` lines about 393-395: remove the spaces between Japanese and Latin in the edited comment paragraph. `exec.rs` about line 733: the count of entrances in `Stands`' doc matches its fields. Beside `ARGV_WORDS`: `const _: () = assert!(ARGV_WORDS == 3);` with a one-line reason (the stubs read offsets 0 and 8 and the docs say three words). `run.rs` about line 146: wrap the over-long comment line. `addr_of_mut!` stays.

Nothing else. No new test is required; if a text of the advisor contradicts the code as it stands, stop and say so rather than adapt it.

## Rules specific to this round

- Every function, private ones included, whose `unsafe` block relies on a parameter or on state the caller sets up is an `unsafe fn` with a `# Safety` section; each call site names the clause that discharges it.
- Code comments and docs are Japanese, written under the skill; no space between Japanese and Latin or inline code in any paragraph you edit; no mention of a plan, a unit, a stage or a review finding's ID in code or `docs/`.
- No `docs/` edit while a test run is going.

## Completion

Through the wrappers, on the staged tree: `cargo build`; `cargo nextest run -p eml_nrt -p eml_native -p eml_cli`; `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; the Miri line of `eml_nrt`'s lib in both borrow models and the TSan line `-p eml_nrt --lib -- exec::tasks::` (both in `jt/gates.md`); `bash sc/ja-space.sh` (path `/home/arakaki/Projects/eml/.git/nc-keep/sc/ja-space.sh`). `git add -A`. Leave no cargo process behind.

## Report

Write `jt/JT-3c-fix2-report.md`: per item what changed and where (file and line); any advisor text you changed and why; the commands and their results; the English drafts of the Japanese sentences. Then create the empty file `jt/JT-3c-fix2-report.done`. Your final message: a short summary.
