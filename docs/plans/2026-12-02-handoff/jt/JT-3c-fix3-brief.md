# JT-3c, third fix round: no stub is emitted (on a8ec6254, local; do not commit)

Read `jt/unit-brief-common.md` first (wrappers, one cargo at a time, Japanese under the `natural-japanese` skill, stage and do not commit). Paths without a root are under `/home/arakaki/Projects/eml/.git/nc-keep/`.

State: branch `plan/jit-tasks`, HEAD a8ec6254 `Enter task and job items` (local, unpushed). The working tree has one modified file, `docs/plans/2026-11-17-jit-tasks.md` (the plan, already amended: do not edit it). You change the code and docs on top of HEAD and stage everything; the Steward amends the commit.

Why: the native bench gate failed. The JIT compiles three stubs (`eml$stub$start`, `resume`, `job`) on every load, about 600,000 instructions per run, and no compiled program can use them; their shape is also wrong for compiled task items. The ruling (`jt-plan/JT-architect.md` section 18.1; read it) is: the machine emits no stub.

## What to do

1. **`crates/eml_nrt/src/image.rs`**: `Entrances.start`, `.resume`, `.job` are `Option<Door>`. This is the final shape, like `root_result`: a door is present only when the program holds the code it enters. Docs of the fields: keep what `argv` holds and in which Repr (the raw `Wake` tag, the raw operation number; these stay true for a door a caller of `run` supplies); say when a door is present; no sentence about emitted stubs.
2. **`crates/eml_nrt/src/exec.rs`**: `enter` answers an internal error for an item whose door is absent, before any `cells` call or heap operation for that item, and without making a reference to the owner across `eml_enter` (the placement tests must hold as they are). The error must be a run error of the kind the engine already uses for its own internal errors (look at how `enter` refused task and job items at d1e1da51 and at what `started`/`resumed` refusals do now); the message names the item kind. Decide where the check sits so that nothing is leaked or left half-done: for an `Entry`, the item's word (the closure or continuation the entry holds) must not be lost silently if the run then ends as an internal error; follow what the existing refusal paths do with it and say in the report what happens to the word. Keep: the `Entry` and `Job` arms, the per-item `argv` local, K-1 to K-4, every stand-in test, the two-worker test. Add tests (stand-in runs, in `exec::tasks::`): a task item with no `start` door ends the run with the internal error; the same for `resume` and for `job`. Red step first.
3. **`crates/eml_nrt/src/run.rs`**: `run`'s `# Safety` and K-1 to K-4 speak of the doors "when present"; the Repr clause stays.
4. **`crates/eml_native/src/thunk.rs`, `jit.rs`**: remove `Stub`, `define_stub`, the stub part of `jit.rs` (the definition, the `transmute`, the symbols entries, the doc of `NativeMachine::clif` naming stubs); `NativeMachine` passes `None` for the three doors. The `SAFETY` comment at `run_in` returns to what is true: the machine supplies no task or job door, so the clauses about them hold vacuously; the sentence on `lower::program` refusing task rows and `par` stays if still needed for K-1 to K-4.
5. **Tests in `eml_native`**: remove `clif::the_task_and_job_stubs`; `machine::symbols_cover_adapters_and_helpers` returns to its expectation at d1e1da51 (`git --no-pager diff --no-ext-diff d1e1da51 -- crates/eml_native/tests/machine.rs` must show no change to that expectation). Any helper in `crates/eml_native/tests/common/native.rs` added only for the stubs goes.
6. **Docs**: docs/spec/native.md 「`Image`」 (the doors, when each is present, what `argv` holds and in which Repr, the absent-door error; nothing about emitted stubs) and every other sentence there or in docs/implementation/testing.md that names the stubs or `eml$stub$`. grep both crates and `docs/` for `stub$`, `Stub::`, `define_stub`, `the_task_and_job_stubs` afterwards: no hit outside `docs/plans/`.
7. **Open nits of the third review** (`jt/JT-3c-review-3.md`): H-1 (the clause for entries the engine or the loop schedule themselves, in `enter`'s comment and `opened`'s entry sentence), H-2 (the `SAFETY` comment of `an_entry_is_opened_and_finished_through_cells`), H-3 (native.md's restatement of K-1 gains the uncounted-pointer clause), H-5 (the four places that say the task row deposited the end: make the one that is a SAFETY discharge literal, and the others consistent with K-3's end), H-6 (rewrap the two paragraphs).

Nothing else. If the diff against d1e1da51 for `crates/eml_native` can become empty except what is still needed (for example `Entrances` construction with three `None`s and doc lines), make it so: this unit is now about `eml_nrt`.

## Rules

- Every function whose `unsafe` block relies on a parameter or on caller-set state is an `unsafe fn` with `# Safety`; each call site names the clause it discharges.
- Code comments and docs in Japanese under the skill; no space between Japanese and Latin or inline code in a paragraph you edit; no plan, unit, stage or finding ID in code or `docs/` outside `docs/plans/`.
- No `docs/` edit while a test run is going. No test-only hook.

## Completion

Through the wrappers: `cargo build`; `cargo nextest run -p eml_nrt -p eml_native -p eml_cli`; `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `bash nix/crate-graph.sh --check`; the Miri line of `eml_nrt`'s lib in both borrow models and the TSan line `-p eml_nrt --lib -- exec::tasks::` (both in `jt/gates.md`); `bash /home/arakaki/Projects/eml/.git/nc-keep/sc/ja-space.sh`. `git add -A`. No cargo process left.

## Report

`jt/JT-3c-fix3-report.md`: per item what changed and where; where the absent-door check sits and what happens to the item's word; the red step; mutants of the new check and the test that kills each; commands and results; `git --no-pager diff --no-ext-diff --stat d1e1da51 --cached` (the whole unit's stat); the English drafts of the Japanese. Then create `jt/JT-3c-fix3-report.done`. Final message: a short summary.
