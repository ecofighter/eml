# Stage sched-proofs: the wake-up protocol and the verdict for every number of workers

- Created: 2026-11-17 (design-level plan).
- Base: the `Close jit-repl` commit (the stage needs only `sched-core`; it is the last of the order `jit-tasks` -> `vm-retire` -> `jit-repl` -> `sched-proofs` the user approved on 2026-12-06 (`jit-tasks` S-101), which replaces 00 UJ-21's: the protocol is no longer proved before the VM is deleted). Facts in 01 describe main @ 4a2954c1; the refresh re-checks them.
- Status: design-level. `Start sched-proofs` replaces this file with an executable plan in the model of `2026-11-17-engine-trust.md` (deleted at its Close; read it with `git show 97cd579c:docs/plans/2026-11-17-engine-trust.md`).
- Appendices: `docs/plans/2026-11-17-runtime/`; 00 wins; the design is 01 §12.3 and §14.1 P-4b, with 01 §10 D-SC-7 (the three assertions), §14.3, §22 U-4. This stage's Close deletes only its own plan file; `docs/plans/2026-11-17-runtime/` is deleted at `native-prof`'s Close (00 UJ-21, §D D-2).

## 1. Goal and completion conditions

- Goal: a Verus proof, in `crates/eml_steps/src/proto.rs`, that a spec state machine whose `next` is the specs of `idle::step`, `verdict::step`, `Sleepers` and `Open` has an inductive invariant implying the safety assertions of D-SC-7 for any number of workers and publishes.
- Completion conditions:
  - `init ==> inv`, `inv && next ==> inv'`, `inv ==> safe` verified (`cargo verus verify -p eml_steps`), with no `external_body`, `assume` or `assume_specification` (`trust.rs` unchanged).
  - The Close states which of D-SC-7's three assertions the invariant covers ((1) no listed job with every taker asleep and no wake in flight; (2) worker 0 never reaches the verdict's end while work remains; (3) every state with no enabled step is the verdict's end).
  - If the invariant is not found within the stage's four units (U-4), P-4a (the explorer) stays the standing check, the item returns to the roadmap's 「その後の項目」 with what was learned, and the Close says so.
  - The roadmap item 「協調的な配置のVerusの証明」's wake-up half is closed (the roadmap item 「協調的な配置のVerusの証明」 in 「その後の項目」「マルチコア対応」 now holds only its placement half).

## 2. Scope

- In: `proto.rs`; the paper invariant; the proof.
- Out: a refinement proof of the scheduler's shell (01 §14.4 "Not proposed"); `rt-concurrent-proofs` (deferred); the later stages' kernels: `vm-retire`, `ir-origins` and `native-prof` are not expected to change them (`native-prof` adds the sampler, the monitor's tick and the `Io` phase guard, none of them in `eml_steps`), and a stage that changes a step function keeps `cargo verus verify -p eml_steps` passing.

## 3. Received from earlier stages

- `sched-core`: `eml_steps` with `idle::step`, `verdict::step`, `Sleepers`, `Open` and their specs; the explorer.
- `jit-tasks`, `vm-retire`, `jit-repl`: the kernels as these stages leave them; the proof is over the step functions at the base.
- Notes from `jit-tasks` (its fix `Hold a rise of the main worker while worker 0 advances the clock`, scheduler.md 「判定」「時計」「メインのworkerの待ち」; and its whole-branch review), for PR-1's invariant on paper and PR-2's model:
  - The explorer has no clock value (testing.md 「`eml_steps`の検証」), so it does not check that no worker is counted when `Advance` jumps the virtual clock. A model of that fact needs `Advance` as two transitions: the driver's wait with no deadline (a completion or a rung waker ends it without advancing), then the hold of the main worker after `running` is read again in its slot section (`Run::hold_main`) and the jump; the main worker's `Run::rise` waits while the hold is set, and the hold ends after the collect (`Run::free_main`).
  - A worker among 1..N-1 woken by `wake_due` can race a scheduled signal that fires in the same millisecond; PR-1 states the race on paper, and PR-2's model has it or the proof covers it.

## 4. Decisions

- 01 §14.1 P-4b; the proof is tied to the code by using the shipped functions' specs as `next` (01 §14.1 "How the proofs are tied to the code"); ST-1..ST-3 stay trust items of scheduler.md 「信頼の一覧」.

## 5. Units (in order)

1. PR-1 `Start sched-proofs`: plan and the invariant on paper. The invariant on paper states the send to a sleeping worker for every sender the shell has on either clock: a task placed or woken on another worker from inside an item, a cancel, a forwarded operation, the dropper's ring, `wake_due` and `WorkerCore::wake`. The explorer has no notice sent from inside an item (testing.md 「`eml_steps`の検証」, the list of what the model leaves out), so PR-2's model either has that transition or the proof covers it.
2. PR-2: the model over `idle::step`, `verdict::step` and the publish steps.
3. PR-3: the inductive proof.
4. PR-4 `Close sched-proofs` (the roadmap item's wake-up half closed; only this plan file deleted).

## 6. Test changes by kind (scope)

- None. The explorer stays.
- A kind 1 or kind 2 change found during execution that the executable plan does not list stops the unit for a plan amendment approved by the user.

## 7. docs/spec sections written

scheduler.md 「信頼の一覧」 (what P-4b proves and what stays trusted); docs/future/verification.md (the scheduler's kernels as the precedent of a proved leaf crate, if not already written by `sched-core`).

## 8. Acceptance checks

- `cargo verus verify -p eml_steps`; `verusfmt --verus-only --check` over `crates/eml_steps/src`; CLAUDE.md's gates.
- `ls docs/plans` → no `2026-11-17-sched-proofs.md` after the Close; `docs/plans/2026-11-17-runtime/` and `2026-11-17-vm-retire.md` remain (00 UJ-21).

## 9. Risks with defaults

| Item | Default |
|---|---|
| U-4: no invariant within 4 units | P-4a stands; the roadmap item returns with its condition |
| The spec functions are too weak for the invariant | strengthen their `ensures` in `eml_steps` (a proof change of `sched-core`'s code, with its tests), never an `assume` |

## 10. Refresh at the stage's first commit

Re-read `sched-core`'s kernels and specs as they are after `jit-repl` (the base); record the Verus count.
