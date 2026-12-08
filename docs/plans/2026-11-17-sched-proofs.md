# Stage sched-proofs: the scheduler's kernel owns the protocol state, and its idle protocol and verdict are proved for every number of workers

- Created: 2026-11-17 (design level). Rewritten 2026-12-08 into this executable plan.
- Base: main @ e322d411 (`Align the docs with the native REPL after the final review`, one commit after `Close jit-repl` dbc1c885). Every `path:line` below describes this commit.
- Status: plan finalized; every open item of section 10 has a default. The user's decisions of 2026-12-08 are folded in: the challenges C-1..C-11 of the design round (resolved as Appendix C states), the proposals P-1..P-11 of the second design round with their defaults (a 2 % cost gate at SP-2; the fallback is a `Hand` per worker with the trust row ST-7), the rulings I-1, I-2, I-5 of the conformance round.
- Appendix directory: `docs/plans/2026-11-17-sched-proofs/` (prototype files, written by SP-1; deleted by SP-9 with this file). This stage is the only reader.
- Notation: [V: how] verified during planning (by reading the base or in a scratch clone with the prototype); [I] inferred. `<dev>` is `nix --extra-experimental-features 'nix-command flakes' develop -c`; `<base>` and `<miri>` are the same with `.#base` and `.#miri`. All commands run from the repository root (this machine has no direnv). `<first>` is the parent of a unit's first commit: at the start of each unit run `git rev-parse HEAD` and record the SHA (in the unit's first commit message); a unit that splits into several commits keeps the same `<first>`. IDs: G-n are the long-term guidelines (5.1), D-n the decisions, SP-n the units, CP-n the checkpoints, ST-n the trust rows (these are repository names: they stay in `docs/`), SR the shell rule (D-1), P1, P2-core, P3-core, P3-world, P5, P2-full, P4 the claims (D-14; in code they are `claims::` functions with the names of D-14, never these IDs), K1-n/K2-n/K3-n the test-change ledger (Appendix A), A-n/Q-n the risks (10).
- Branch: `plan/sched-proofs`, created from e322d411 by SP-1. One commit per unit; a unit may split into several commits and the commit limit may grow (execution decisions).
- Execution decisions (the user, 2026-12-08):
  1. The frozen crates `eml_heap`, `eml_sched`, `eml_steps` may be edited and redesigned where a unit needs it. Each edit is recorded in the unit's commit message and as a row of 6.1. This stage plans no `eml_heap` edit other than SP-U's (F-7).
  2. Units may split and the commit limit may grow instead of stopping.
  3. A protocol defect found later (by a proof unit, a review, or a test) stops the unit; a Fable advisor is consulted; the fix lands as a further SP-D unit (SP-D3, ...) before the stopped unit resumes.
  4. Fable advice and Fable reviews are pre-authorized for soundness questions, including CP-2 and CP-3.
  5. Pushing `plan/sched-proofs` is allowed at the checkpoints CP-1 and CP-4 (no further ask); pushing or merging to `main` is always asked.
  6. At every stop where this plan says "the user chooses" or "the user decides" (Q-1, A-3, A-5, Appendix B), the default when the user cannot be reached is to stop and wait. No unit proceeds on a default there: each option changes the trust list or the cost.
  7. The user (2026-12-08): 「必要であればflakeを更新してください。同時にfenixやverusもバージョンを上げてください。」 and 「他のクレートもある程度リリースから時間が経っていたらアップデートしておいて」. This adds the unit SP-U (bump the flake inputs, Rust, Verus, vstd and verusfmt; update the other crates). It runs after SP-2, so SP-2's cost gate compares builds of one toolchain, and before SP-3a, so SP-3a pins `verus_state_machines_macros` at the new version. The prototype diffs of the appendix directory keep the old pin; SP-3a writes the version of 3a's Work step 2.

## 1. Goal and success criteria

- Goal: the scheduler's protocol state (the run-wide counters, the slots' sleeping form, the open lists' lengths, the sleeper set, every worker's position in the idle protocol and the verdict) is owned and performed by verified kernel code in `eml_steps`, bound by VerusSync tokens to one state machine; on that machine Verus proves, for any number of workers and publishes and on both clocks, that no listed job is stranded while every taker sleeps (P1) and that the verdict ends the run or advances the clock only when nothing is left (P2-core), with P5 and P3-core alongside; P2-full, P3-world and P4 are goals. On the way, two protocol defects of the base are fixed: the order of `wake_due` against worker 0's collect (SP-D) and a peer running while worker 0 advances the virtual clock (SP-D2).
- Success criteria:
  - P1 and P2-core are proved in `crates/eml_steps/src/claims.rs` (the success condition; Appendix B states what happens otherwise).
  - G-1..G-16 (5.1) hold at the Close; each unit's completion criteria (7) held at its commit; CP-1..CP-4 (8) passed; the overall verification of 9 passes.
  - scheduler.md 「証明すること」 names exactly the verified claims, and 「信頼の一覧」 group A is ST-1..ST-6 (D-15).

## 2. Scope

- In:
  - `eml_sched` (frozen; 6.1): the U5 fix (SP-D), the clock gate (SP-D2), the move of every protocol-state field and access into kernel calls (SP-2), call-site changes in SP-3a..SP-3c.
  - `eml_steps` (frozen; 6.1): `idle::step` changes (`Push` answers the probe, `Probe` removed, `Gate` added; SP-2), `Label`, new files `board.rs`, `slot.rs`, `set.rs` (SP-2), `proto.rs` (SP-3a), `claims.rs` (SP-4), `world.rs` (SP-6), `trust.rs`, the explorer `tests/explore.rs`, a new test file `tests/kernel.rs`, the dependency `verus_state_machines_macros`.
  - Documents: scheduler.md (「眠りと起こし」「仕事の一覧」「判定」「時計」「メインのworkerの待ち」「ゲート」, new 「証明すること」, 「信頼の一覧」), testing.md (「`eml_steps`の検証」「`eml_sched`のテスト」), architecture.md (repository tree, crate list, 「`eml_steps`の内部」「`eml_sched`の内部」), `docs/future/verification.md` 「スケジューラの決めること」 (its dependency clause in SP-3a, the rest in SP-8), `docs/future/multicore.md`:67 and `README.md`:134 (the dependency clause, SP-3a), `CLAUDE.md` (the `eml_steps` line), testing.md 「CI」 (SP-8), roadmap at the Close, the CI job `explore`.
- Out:
  - A refinement proof of the rest of the shell (locks, Condvars, wakers, drivers, `cells`, the registry); what the kernel cannot see stays in ST-1..ST-6.
  - Progress: explorer assertions (6) and (7) stay with the explorer (`exhaustive_the_end_stays_reachable`, `long_the_main_worker_keeps_progress`, the ordinary tests).
  - The placement half of 「協調的な配置のVerusの証明」 and `rt-concurrent-proofs` (roadmap 「その後の項目」).
  - Any `eml_heap` edit; any change to `cells.rs` semantics; `limit::hit`; bench tables (no `eml_heap`, `eml_lir`, `eml_core_ir`, `std/`, `bench/` change, so the Close does not remeasure).

## 3. Background

The kernel crate [V: R1 read, `wc -l`, the base's `cargo verus verify`]:
- `crates/eml_steps/src`: `idle.rs` 253, `lib.rs` 75, `limit.rs` 133, `open.rs` 408, `plan.rs` 281, `sleepers.rs` 337, `trust.rs` 255, `verdict.rs` 617 lines. Depends only on `vstd = "=0.0.0-2026-10-25-0158"` (`crates/eml_steps/Cargo.toml:13-14`, with the comment line 12). `cargo verus verify -p eml_steps` cold: `55 verified, 0 errors`, real 26.7 s on the dev machine (i7-13700K, 24 threads).
- Every exec step function `ensures r == step_spec(..)`; `Open` and `Sleepers` have full before/after specs; there is no multi-worker state machine or invariant.
- `trust.rs` (`#[cfg(test)]`): `FILES` lists every `src` file (trust.rs:5-13); `PATTERNS` bans 18 words including `external_body`, `assume_specification`, `verus_keep_ghost`, `verus_only`, `global`, `Tracked::assume_new` (trust.rs:15-34); `every_source_file_is_listed` rejects directories (trust.rs:206-212).
- `Label` (lib.rs:27-72): `Loop(plan::Step) | Idle(idle::Effect) | Verdict(verdict::Effect)`, `Label::ALL: [Label; 36]` (10 + 15 + 11); `Label::Idle(idle::Effect::Probe)` at lib.rs:47.
- `idle::Effect` (idle.rs:10-38): `Push, Probe, PassOn, Wake, IncSleepers, DecSleepers, IncSearching, DecSearching, Enlist, Delist, Scan, Park, WakeZero, Sleep, Work`. `idle::Pc { at, worker_0 }`; `At::Pushed -> (Probed, Probe)` (idle.rs:106), `At::Probed -> ..` on `seen.probe` (idle.rs:107).
- `verus_state_machines_macros = 0.0.0-2026-10-25-0158` is already in `Cargo.lock` (line 1768) as vstd's dependency and in `THIRD-PARTY-LICENSES.md:149`, `:2125`; vstd does not re-export `tokenized_state_machine!`.

The explorer `crates/eml_steps/tests/explore.rs` (2197 lines) [V: R1 read]:
- Calls the shipped `plan::next`, `idle::step`, `verdict::step`, `Open`, `Sleepers` with a Rust model of the shell; bounds up to 3 takers plus an optional main worker, up to 3 publishes; assertions (1)-(7). `in_flight` (explore.rs:474-488) is the relay with unread mail or a worker about to perform `Probe`, `PassOn`, `Wake` or `WakeZero`. `Probe` appears at explore.rs:481, :1079, :1762-1775 (`without_probe`, `a_dropped_probe_is_found`, pinned `shipped.states == 6_153`). `the_labels_are_the_kernel_alphabet` pins `counts == [5_364, 5_602, 928, 6_345]` (explore.rs:1759).
- 23 ignored rows: 21 `exhaustive_*` (explore.rs:1972-2192) and 2 `long_*` (:2015, :2025). `exhaustive()` passes `Order::Depth` (explore.rs:1867-1888); (6) and (7) run only under `Order::Breadth` (explore.rs:1428-1437). CI job `explore` runs `cargo nextest run -p eml_steps --release --run-ignored only -E 'test(/^explore::exhaustive_/)' --partition count:${{ matrix.partition }}/2` (`.github/workflows/ci.yml:138-164`).

The shell `crates/eml_sched` [V: R2 read]:
- Protocol state lives in `run.rs`: run-wide `running`, `waiting` (`sleepers << 32 | searching`), `owed`, `holds` (all `SeqCst`); per slot `SlotState { inbox, open, sleeping, woken, joining, advancing }` behind `Ranked` (run.rs:133-160), `Slot.listed: AtomicUsize` (run.rs:846-853); `set: Ranked<Sleepers>` (run.rs:111). The fields are private to `run.rs`.
- Kernel call sites: `plan::next` drive.rs:145; `idle::step` idle.rs:93 (`idle`), :199 (`main_park`), :230 (`main_woke`), :256 (`publish`); `verdict::step` idle.rs:387 (`judge`). The publish: `Push` (idle.rs:260-269, `run.list` own slot then `listed.store`), `Probe` (idle.rs:270, one `waiting` load, run.rs:838-842).
- `Own` (run.rs:757-772): worker 0's slot lock, then `running`, `owed`, `holds` loads, plus `mail.pending()`, `NOTICE`, stopping. Debug assertions on counters at run.rs:822-833.
- Clock: `wait` (idle.rs:429-488): `Advance` first waits in the driver with no deadline; then `run.hold_main()` (run.rs:700-710: in the separate seat, the main worker's slot lock, reread `running`, raise `advancing`; in the merged seat returns true and reads nothing); then the deadline wait jumps the virtual clock; on `Ok(true)` it calls `wake_due` (idle.rs:480-485) before `judge`'s collect (idle.rs:393-401). `free_main` (run.rs:713-721) runs from the `Advancing` guard (idle.rs:391, :413-419). `Run::rise` (run.rs:678-694) waits while `advancing`. `Main::awake` (main_worker.rs:135-159) is the only place that ends the main worker's sleep (`self.asleep = None`); its callers are `wait`, `run_inside` (`Pending::run`) and `Pending::poke` (main_worker.rs:313-331).
- 21 senders can end a sleep (D-12). Only the publish, idle `PassOn`/`Wake` and `WakeZero` go through `idle::step`.
- Defects of record found by the explorer or reviews and fixed: 5606a282 (`owed`; real-clock own-timer livelock), a534e865 (end-of-run cycle; assertion (7)), 40b00859 (relay wakes all), 6e043c2b (three wake gaps), jit-tasks' main-worker hold.

Two defects of the base, found in planning:
- U5 [V: trace and red test in a scratch clone]: on the virtual clock, `wake_due` wakes a peer inside `wait`, before worker 0's collect expires a scheduled signal of the same millisecond; whether the signal reaches a task depends on the schedule, against tasks.md:174. Red: `a_scheduled_signal_fills_before_another_workers_timer_of_the_same_millisecond` fails with `left: Some(Stopped { worker: 0, cause: Fault(Deadlock) })`, 3 of 3 runs.
- U4 [V: red test]: an outside event (a `Pending::poke` of a gate whose waiter is a peer's task, a relay after a direct `Control::defer`) wakes a peer while worker 0 holds the clock; the peer runs a task at the new time before worker 0's collect. Red: `a_peer_woken_in_the_advance_waits_for_the_collect` fails with `left: [(1, 5)]`, 3 of 3 runs, on the code with the U5 fix.

Documents [V: read]: scheduler.md 「眠りと起こし」 :98-113 (`advancing` "only in the main worker's slot" at :102; the `Probe` sentences at :102, :113), 「仕事の一覧」 :115-126, 「判定」 :167-176 (`Own` at :174; `Advance` at :176), 「時計」 :190-200 (:200), 「メインのworkerの待ち」 :274-295 (:289), 「ゲート」 :297-301 (:299), 「フック」 :478-484, 「信頼の一覧」 :486-502 (group A: ST-1..ST-3). testing.md:184 ("crateが信頼するのはVerusとvstdそのものだけである"), :242 (the clock rule the explorer does not explore), 「`eml_steps`の検証」 :180-263. architecture.md:55, :91 ("vstdだけに依存する"), 「`eml_steps`の内部」 :480-490, 「`eml_sched`の内部」 :492-513 (:513 names who may name which `eml_steps` item). `CLAUDE.md` Architecture block: "eml_steps the scheduler's decisions as functions proved with Verus; depends only on vstd". io.md:135 and tasks.md:174 hold after SP-D2 and stay unchanged.

Prototypes (copied to the appendix directory by SP-1) [V: in scratch clones of e322d411]:
- `slice.rs` (the machine slice and its exec binding; 156 verified with the 55 existing, warm 3.9 s; the r1 slice of the same shape cold 27.6 s), `slice-tests.rs` (8 run-time tests), `s3-clone.diff` (SP-D's fix and test, SP-D2's gate and test, the slice's wiring), `s3-red.diff` (the same without the gate: the SP-D2 test is red), `s3-emu-swaps.diff` (the cost emulation; `EMU_SITES` 1, 2, 3 in `run.rs`), `pfib-measure.sh` (the measuring loop).
- `cargo test --workspace -q --offline` on `s3-clone.diff`: exit 0, 29 test binaries, 0 failed, no expected value changed.
- Cost (release, `eml run --workers 1 bench/pfib.em 30`, 1,346,268 forks, `taskset -c 0-7`, median of 21, three alternating rounds): base 283.2/282.9/282.8 ms; one position call per fork +0.2 % (in the noise); two +4.5 %; three +7.2 %.

## 4. Prerequisites

| Needed | For | How to check | If missing |
|---|---|---|---|
| The default dev shell with Verus and verusfmt | every unit | `<dev> bash -c 'cargo verus --help >/dev/null && verusfmt --version'` → exit 0 | stop and ask |
| The base verifies | SP-1 baseline | `<dev> bash -c 'CARGO_TARGET_DIR=$(mktemp -d) cargo verus verify -p eml_steps'` → last result line `verification results:: 55 verified, 0 errors` | stop and report |
| The `.#base` shell | SP-3a (licenses) | `<base> bash -c 'test -x nix/third-party-licenses.sh'` → exit 0 | stop and ask |
| The `.#miri` shell | SP-2..SP-3c (Miri, TSan) | `<miri> cargo miri --version` → prints a version | stop and ask |
| `nix build` works | SP-3a | `nix --extra-experimental-features 'nix-command flakes' build` → exit 0 at the base | stop and ask |
| The bench machine: the dev machine (i7-13700K, 24 threads), idle, with `taskset` | SP-2 (cost gate) | `command -v taskset && nproc` → a path and `24` | stop and ask; the gate is not run elsewhere |
| A clean work tree for the cost gate | SP-2 | `git status --porcelain` → empty | commit first |
| `gh` authenticated, with permission to dispatch workflows on the repository | CP-1, CP-4 | `gh auth status` → logged in | stop and ask |
| valgrind (in the default dev shell; Linux only) | SP-2 (`bench/run.sh`'s instruction counts) | `<dev> bash -c 'command -v valgrind'` → a path [V: the dev shell has valgrind 3.27.1] | skip the `bench/run.sh` record and say so in the commit message; the cost gate does not need it |
| `awk` (in the default dev shell, not on the plain PATH) | SP-3a | `<dev> bash -c 'command -v awk'` → a path [V: gawk 5.4.1 in the dev shell; `awk: command not found` outside it] | stop and ask |
| A Fable advisor (pre-authorized) | CP-2, CP-3, any SP-D3.. | - | the next unit waits (Q-5) |

## 5. Decisions

### 5.1 Long-term guidelines (changing these requires re-examination)

If implementation runs into a conflict with any of these, stop and report. G-1..G-16 are the final, amended texts; each appears once.

#### D-1: The kernel owns and performs all protocol state; the binding is by tokens

- Decision: every word of protocol state is a private field of an `eml_steps` type (`Board`, `Slot<N, J>`, `Set`) and every access to it is performed by kernel code, which performs a transition of the one `tokenized_state_machine!` `proto` with the tokens that transition names. A slot's token lives inside that `Slot`, which the shell reaches only as `&mut` through its own `Mutex` guard; a worker's position token lives in the `Board` (`at[k]`) and is taken and returned inside each call (D-19). `idle::step`, `verdict::step`, `plan::next` stay pure decision functions; the machine's worker transitions take their successor position from their `step_spec`.
- Shell rule (SR), kept in scheduler.md 「眠りと起こし」 by SP-2:
  1. the shell holds no protocol state, no copy and no cache of it;
  2. it changes or reads protocol state only by calling a kernel function;
  3. to end another worker's sleep it calls `Slot::wake` or `Slot::send`, which any thread may call at any time;
  4. every kernel function is total for an unverified caller (G-5); a misuse answer is recorded as `RunFault::Internal` and stops the run;
  5. before each effect of `idle::step`, `verdict::step` and `plan::next` it calls `Policy::at(Point::Kernel(label))` holding no lock; kernel calls that are not effects (`rise`, `take_own`, `take_detached`, `raise_holds`, `lower_holds`, `Slot::wake`, `Slot::send`, `bye`, `leave`) are not announced (the gate needs no exception to SR (5): it is the effect `Gate`);
  6. ST-1 and ST-2.
- Rationale: the defects of record are in what the kernel did not own (the order of `owed` and `running` in `Park`, the main-worker hold, the order of the collect); tokens make the order of accesses the machine's transitions. A run-time identity Verus could use for "same `Board`" does not exist at the vstd pin, so a function never takes two token holders (G-15).
- Rejected alternatives: a plain spec machine with a hand model of the shell (the old plan: the access order is bound only by reading); every sender as an `idle::Effect` (18 senders gain positions with no obligation); a full VerusSync refinement of `eml_sched` (needs `external_body` for `Mutex`/`Condvar`); kernel-owned locks (no vstd spec for a Condvar under them; against G-11); a new crate or a split of `eml_sched` (edges and a cross-crate Verus export for no gain); a `Hand` per worker (needs the "same `Board`" precondition ST-7; kept only as the fallback, Appendix B); a run id compared at run time (an equal id says nothing about the ghost instance).
- Scope of impact: `crates/eml_steps/src/{board,slot,set,proto}.rs`, `crates/eml_sched/src`.
- Revisit when: a vstd release gives an agreement lemma for two holders of one instance; or a kernel change needs a lock the kernel does not see.
- Conformance checks:
  - **G-1** MUST keep all protocol state (the fields of D-10) as private fields of `eml_steps` types; `eml_sched` MUST NOT hold a copy or a cache of any of it.
    - Why: a word the shell can write is a transition outside the proof.
    - Applies to: `crates/eml_sched/src`; not statistics, stop records, `NOTICE`, mail.
    - How to check: design: one owner per field (D-10). Code: SP-2's greps; `crates/eml_sched/tests/placement.rs`.
  - **G-2** MUST make every kernel access that changes the machine's state (the fields of `proto.rs`) perform a transition of that one machine, and every kernel read of it hold the token of what it reads. MUST give every non-environment transition a performing exec function that `eml_sched` calls. Moving a token between its holders performs no transition: a lock guard handing over a `Slot` or the `Set`, and `Board::pick` / `Board::place` taking and returning a worker's position (`at[k]`, `seats[k]`).
    - Why: this is the binding. Verus enforces "some transition with the right tokens"; the table (D-11) and G-9 cover the rest by review and by text.
    - Applies to: `board.rs`, `slot.rs`, `set.rs`, `proto.rs`; `world.rs` steps are exempt (G-7).
    - How to check: design: D-11's table transition -> function -> lock -> atomic, reviewed against the code in each SP-3 unit by a reviewer who did not write it. Code: G-9's test and the `placement.rs` pin (every public kernel function is called from `crates/eml_sched/src`).
  - **G-3** MUST shape each core transition as: at most one operation on one atomic word that carries machine state (`running`, `owed`, `waiting`, `holds`, `listed[k]`), plus state guarded by the one lock the performer holds (one slot or the set), plus the performer's position. A call takes the position with `Board::pick` and returns it with `Board::place`; `at[k]` carries no machine state, and these two operations perform no transition and are not counted.
    - Why: anything larger is not atomic in the code.
    - Applies to: `proto.rs`. The calls that perform several transitions: `Lists` n (one per slot); a peer's `Park` up to 3 (`owed` +1, `running` -1, `owed` -1); `WakeZero` 2 (`running`, then `owed`, in that order: the reverse breaks TRACE [V mutation]); `lower_holds` 2 (`holds`, then `running`); `own_counts` 4 (three loads `running`, `owed`, `holds`, then the slot record); the publish 2 (`listed[k]` store, then `waiting` load).
    - How to check: D-11 has at most one atomic and one lock per row.
  - **G-4** MUST include the transitions of `wake(t)` and of `send(t)` with no performer state, partitioned on slot `t`'s own `sleeping` and requiring nothing else, changing only `woken`, `sleeping`, `running` and the inbox of `t` (and the ghost history fields), and MUST prove every core invariant stable under them. World claims MUST be worded so that such a transition at any time does not falsify them.
    - Why: covers all senders, present and future.
    - Applies to: the core machine and the wording of P2-full, P3-world, P4. A wake that is owed (`WakeZero`, the pass-on, lowering `holds`) is additionally a kernel step.
    - How to check: SP-3a's `awk` command prints exactly the four `require` lines; the 21 senders map to `Slot::wake`/`Slot::send` or a kernel step in D-12.
  - **G-5** MUST NOT give a public exec function of `board.rs`, `slot.rs`, `set.rs` a precondition other than a closed well-formedness predicate that every constructor establishes and every public function preserves. Wrong position, wrong slot index, still sleeping: answered at run time. Counter arithmetic uses the wrapping operations.
    - Why: the caller is unverified; an unmet `requires` voids the proof silently.
    - Applies to: the public exec API; not proof or spec functions, not the private `pick`/`place`.
    - How to check: design: each signature lists its `requires`. Code: SP-3a..SP-3c's `requires` review.
  - **G-15** MUST give every public exec function of the kernel at most one token-carrying argument, its receiver; it reaches every other token through the receiver's `Board`.
    - Why: no run-time identity at the vstd pin can show that two separately owned token holders belong to one instance.
    - Applies to: `board.rs`, `slot.rs`, `set.rs`.
    - How to check: signature grep (SP-2), then review of D-11 (a convention: the grep cannot see inside a receiver).
- Kept in the repository: scheduler.md 「眠りと起こし」 (SR, the kernel functions; SP-2), 「信頼の一覧」 (ST rows; SP-3c), architecture.md 「`eml_steps`の内部」 (G-1..G-5, G-15 as the crate's rules; SP-2, wording completed in SP-3c).

#### D-2: The kernel is complete, total and self-contained

- Decision: the kernel takes positions from the step functions' specs, every transition it does not mark as environment is performed by a function, the hook alphabet stays `Label`, and the kernel calls nothing of the shell.
- Rationale: a change to a step function must change the machine; no transition may exist only on paper; the shell tests stay the evidence for the ST rows.
- Rejected alternatives: new labels for every kernel function (C-9: the alphabet stays the effects; only `Gate` is added, because it is an effect); a hook or flag in the kernel for tests.
- Scope of impact: `crates/eml_steps/src`, `crates/eml_sched/src/{idle,drive}.rs`, `sequence/main_worker.rs`.
- Revisit when: a step function gains an effect.
- Conformance checks:
  - **G-6** MUST take a worker's successor position from `idle::step_spec` / `verdict::step_spec` and list contents from `Open`'s and `Sleepers`' specs; MUST NOT restate them.
    - Why: a change to a step function must change the machine.
    - Applies to: `proto.rs`, `board.rs`, `slot.rs`, `set.rs`. Sub-positions inside one call are ghost and extra.
    - How to check: `step_spec(` appears in the worker transitions; no second `match` over `idle::At`.
  - **G-9** MUST add to `crates/eml_steps/src/trust.rs` a test that every transition name of `proto.rs` not marked environment appears as a call in `board.rs`, `slot.rs` or `set.rs`, and keep the banned-pattern list unchanged. The test shows presence only.
    - Why: no unperformed transition, no trust item.
    - Applies to: `eml_steps`.
    - How to check: `<dev> cargo test -p eml_steps trust::` → 0 failed.
  - **G-10** MUST keep `Label` as the hook alphabet and announce each effect of `idle::step`, `verdict::step`, `plan::next` before it is performed, lock-free; MUST NOT add a hook, flag or accessor to the kernel for a test. The clock gate is the effect `Gate` (`Label::Idle(Gate)`); `Probe` is not an effect (the publish probes inside its `Push`).
    - Why: the shell tests are the evidence for the ST rows.
    - Applies to: `crates/eml_sched/src/{idle,drive}.rs`, `sequence/main_worker.rs`, `eml_steps`.
    - How to check: `crates/eml_sched/tests/{hooks,policy,claims}.rs` pass with the Kind 2 changes of Appendix A only; `Label::ALL` has 36 entries, contains `Label::Idle(idle::Effect::Gate)`, and `idle::Effect` has no `Probe`.
  - **G-11** MUST keep `Mutex`, `Condvar`, wakers, drivers, `NOTICE`, stop bits and mail in the shell; kernel code MUST NOT wait, ring, or call a shell function or closure; every ring the kernel returns is `#[must_use]`.
    - Why: they have no spec; the kernel has no trust item.
    - Applies to: `eml_steps`.
    - How to check: `grep -nE 'std::sync::(Mutex|Condvar)|Fn(Once|Mut)?\(|impl Fn' crates/eml_steps/src/{board,slot,set}.rs` → no output; `cargo test -p eml_steps trust::` passes.
- Kept in the repository: architecture.md 「`eml_steps`の内部」 (G-6, G-9, G-11; SP-2, SP-3a), scheduler.md 「フック」 (G-10; SP-2).

#### D-3: Claims, the environment, and the proof discipline

- Decision: theorem statements live only in `claims.rs`; environment steps and assumed facts only in `world.rs`, each with the ST row it rests on; claims land in the order of 7 and only when proved; verification stays within a budget.
- Rationale: separates what is bound from what is assumed; every commit is green and every landed statement is true; the gate runs on every kernel change and in CI.
- Rejected alternatives: proof first and code last (a found proof could still fail to bind); one commit for the whole binding (too large to review and rework); S1's order P1 before P2-core (P2-core's hard part is verified in the prototype and does not depend on P1; P1 carries the risk; C-6).
- Scope of impact: `crates/eml_steps/src/{proto,claims,world}.rs`, scheduler.md 「証明すること」「信頼の一覧」.
- Revisit when: a claim needs an assumption no ST row states.
- Conformance checks:
  - **G-7** MUST state every environment step and assumed fact in `world.rs` with the ST row it rests on, and MUST keep environment state out of the tokenized machine.
    - Why: separates what is assumed from what is bound.
    - Applies to: `world.rs`, 「信頼の一覧」.
    - How to check: each environment transition's comment names one ST row; each ST row is cited at least once (SP-6 review).
  - **G-8** MUST put the theorem statements only in `claims.rs`, and MUST keep scheduler.md 「証明すること」 equal, at every commit, to the claims verified at that commit plus the list of defect classes not caught (D-16).
    - Why: the documents describe the current state, in the success and in the fallback.
    - Applies to: P1, P2-core, P3-core, P5, P2-full, P3-world, P4; SP-3c onward.
    - How to check: scheduler.md 「証明すること」 names each `claims::` function and no other; `claims.rs` has no helper lemma (helpers live in `proto.rs` or `world.rs`).
  - **G-12** MUST keep `cargo verus verify -p eml_steps` cold (fresh target directory, dev machine) at or under 5 minutes wall, and MUST NOT raise a function's `rlimit` above twice the default. The unit that first adds a quantified witness conjunct (SP-5a, SP-5b) stops for a redesign of the conjunct if the crate's own verification (the warm run right after an edit, vstd already built) passes 2 minutes.
    - Why: the gate runs on every kernel change and in CI.
    - Applies to: every unit from SP-3a.
    - How to check: the cold `time` of the command in the unit's commit message (SP-3a, SP-3c, SP-4, SP-5b, SP-6, SP-7); `grep -rn rlimit crates/eml_steps/src` → no output (or `rlimit(20)` at most, with a reason in a comment).
  - **G-13** MUST prove in the order of 7: the binding SP-3a..SP-3c; then P5, P2-core and P3-core (SP-4); then P1 (SP-5a, SP-5b); then P2-full and P3-world (SP-6); then P4 (SP-7). MUST NOT land a claim whose proof is incomplete.
    - Why: every commit is green and every landed statement is true.
    - Applies to: SP-3a..SP-7.
    - How to check: each unit's completion criteria; `grep -rnE 'assume|external_body|admit' crates/eml_steps/src --include=*.rs | grep -v 'src/trust.rs'` → no output.
  - **G-14** (planning record; met) The design deliverables contained: a prototype binding through tokens `Board::new` for arbitrary N, a peer's `Park` with `owed`, `WakeZero`, `wake`, `send` and `own_counts`, with the slice's invariants stable under `wake`/`send`; the transition table with all ghost state; for each Q1 row the conjunct it preserves or the ST row that excuses it; the claim that replaces each explorer assertion in the stop bound; the answer on "same `Board`"; rulings on U4, U5, U6; the slice's verification time.
    - Why: these settled the transition set, the hole in G-5, and the suspected defects before the plan was fixed.
    - Applies to: planning; in execution only as: SP-3a records the cold verification time of the binding that replaces the slice (I-3).
    - How to check: D-10..D-15 and 3 (the prototype results); SP-3a's commit message.
- Kept in the repository: scheduler.md 「証明すること」 (G-8; SP-3c and every claim unit), testing.md 「`eml_steps`の検証」 (G-12's budget, the claim and verification commands; SP-8), architecture.md 「`eml_steps`の内部」 (G-7; SP-6). G-13 and G-14 are planning rules: not needed after the Close.

#### D-4: One clock gate in worker 0's slot

- Decision: `advancing` lives in worker 0's own slot. `hold`: worker 0, in one section of its own slot, reads `running`; if it is 0 it raises `advancing` in that section (every seat; only on the virtual clock; the kernel answers misuse to a `hold` of a real-clock run). `free`: worker 0 lowers `advancing` in a section of its own slot and the shell notifies that slot's condition variable; every exit of `Advance` frees. `pass` (the effect `Gate`): a worker `k != 0` whose sleep has ended takes worker 0's slot and waits on its condition variable while `advancing` is raised, before its loop does anything else. On the real clock nothing raises `advancing` and no worker reaches the gate. `wake` and `send` stay unconditional; a worker woken during the hold is counted and stops at the gate until the free. `rise` no longer waits.
- Rationale: the simplest true sentence is "from the hold to the free, no other worker moves"; it cannot be about `running` (a wake counts a worker at any time), so it is about positions, and that needs one gate every sleep exit passes, under one lock. Worker 0's slot is that place: worker 0 is its only holder and peers already take it for `WakeZero` and `bye`. It closes U4 [V: red then green].
- Rejected alternatives: correcting scheduler.md:200 and io.md:135 to admit the outside wake (leaves the U5 outcome reachable through an outside wake [V]); `advancing` in every slot (n sections per hold and per free); a run-wide `advancing` atomic (the free must take every slot's lock to notify); a separate gate lock (one more lock rank); routing outside wakes through worker 0 (changes the `Park` contract and the monitor); calling `pass` from the shell without a label (a kernel step with no announcement).
- Scope of impact: `crates/eml_sched/src/{run,idle}.rs`, `sequence/main_worker.rs`; `proto.rs` (`hold`, `free`, `pass`, `rise_self`, HOLD).
- Revisit when: a pool job that runs inside the held wait needs a worker other than worker 0 (A-1).
- Conformance checks:
  - **G-16** MUST land every end of a sleep of a worker other than worker 0, on the virtual clock, in `Risen`; only `pass` and `leave`/`bye` leave `Risen`.
    - Why: P3-core is about positions.
    - Applies to: `proto.rs`.
    - How to check: the transitions with `Risen` on the left (review); the mutations of SP-4 (each rejected).
- Kept in the repository: scheduler.md 「時計」「判定」「眠りと起こし」「メインのworkerの待ち」「ゲート」 (SP-D2, restated in kernel terms by SP-2); testing.md:242 (SP-D2).

Where each guideline is kept once this plan is deleted:

| Guidelines | Kept in | Written by |
|---|---|---|
| G-1, G-2, G-3, G-4, G-5, G-15, SR | scheduler.md 「眠りと起こし」 (SR); architecture.md 「`eml_steps`の内部」 (the crate's rules) | SP-2, completed in SP-3c |
| G-6, G-9, G-11 | architecture.md 「`eml_steps`の内部」; `trust.rs`'s coverage test | SP-2, SP-3a |
| G-10 | scheduler.md 「フック」, 「眠りと起こし」 (`Gate`) | SP-2 |
| G-7, G-8 | scheduler.md 「証明すること」「信頼の一覧」; architecture.md 「`eml_steps`の内部」 | SP-3c, SP-6 |
| G-12 | testing.md 「`eml_steps`の検証」 | SP-8 |
| G-13, G-14 | not needed (planning and order rules) | - |
| G-16 | scheduler.md 「時計」 | SP-D2 (gate), SP-4 (as the claim) |

### 5.2 Short-to-mid-term design

May be adjusted during implementation for good reason; record any adjustment in the unit's commit message. A change that touches 5.1 stops the unit.

#### D-10: Ghost state of `proto`

| Field | Type | Sharding | Token lives in | Code owner at the base |
|---|---|---|---|---|
| `n` | `nat` (slots; `2n <= usize::MAX`) | constant | instance | `Run.slots.len()` (field run.rs:100, built at :220-234) |
| `mw` | `nat`: the main worker of a separate seat, `0` when there is none (worker 0 is never the main worker; a machine field cannot be named `main`) | constant | instance | `Run.main` (field run.rs:122, set at :245: the last slot of a separate seat) |
| `virt` | `bool` (the run is on the virtual clock) | constant | instance | `Run.clock` (field run.rs:93; `Run::virtual_clock` run.rs:269-271) |
| `running` | `nat` | variable | `Board.running` (`atomic_ghost`) | `Run.running` (run.rs:104) |
| `waiting` | `(sleepers: nat, searching: nat)` | variable | `Board.waiting` (one word, one token) | `Run.waiting` (run.rs:107; read by `Run::probe` run.rs:838-842) |
| `owed` | `nat` | variable | `Board.owed` | `Run.owed` (run.rs:109) |
| `holds` | `bool` | variable | `Board.holds` | `Run.holds` (run.rs:127) |
| `listed` | `Map<nat, nat>` (the list's length as published) | map | `Board.listed[k]` | `Slot.listed` (field run.rs:138; written through `Run::list` run.rs:846-853) |
| `slots` | `Map<nat, SlotG>`, `SlotG { sleeping, woken, joining, advancing: bool, inbox: nat, open: nat }`; `advancing` is used only in slot 0 | map | `Slot` (behind the shell's lock) | `SlotState` (run.rs:146-160) |
| `set` | `Seq<nat>` (the view of `Sleepers`) | variable | `Set` (behind the set's lock) | `Run.set` (run.rs:111) |
| `hands` | `Map<nat, Pos>` | map | `Board.at[k]` (with the exec position in `Board.seats[k]`) | the interpreters' local `pc` (idle.rs:69-180, 185-226, 244-290, 373-410) and the loop's place in drive.rs |
| `calm`, `calm1`, `owing1` | `bool` | `not_tokenized` (history only) | none | none |

- `Pos` (ghost): `Work` | `Idle { pc: idle::Pc, sub }` | `Verdict { pc: verdict::Pc, sub }` | `Leaving` | `Left { sleepers: bool, searching: bool, enlisted: bool }`, plus a `Join` position only if `join_wait` takes the worker's position (default: it does not; A-6).
  - idle `sub`: `None` | `Pushed` (inside the publish call, between the push and the probe) | `Scan { start: nat, done: nat, took: bool }` | `Mid1` | `Mid2` | `Owing` | `Carry { t: nat }` (between `PassOn` and `Wake`).
  - The idle position after a sleep's end on the virtual clock is the `idle::At` reached by the `Gate` decision (`Risen` in the slice's names; D-20); `Holding` is worker 0's verdict position between `hold` and `free`.
  - verdict `sub`: `None` | `Counted { zero, seen }` | `Lists { next: nat, any: bool }` | `OwnA { zero }` | `OwnB { zero, owed0 }` | `Owned { quiet }`.
  - The main worker's park positions are S2's `Main*` twins of the peer positions; each twin of a resting position is resting (A-9 default). The slice lets the main worker use the peer positions; either is acceptable if P3-core and G-16 hold for it.
  - The successor `pc` of every worker transition is `idle::step_spec` / `verdict::step_spec` (G-6); `sub` is the ghost extra.
- `inbox` and `open` are lengths; the contents stay exec (`Vec<N>`, `Open<J>`), tied by `Slot::wf` (`tok.inbox == inbox@.len()`, `tok.open == open.spec_len()`). [V for `inbox`, `open` as `Vec` in the slice; I for `Open`]
- `running <= 2n`: a `wake` may count a worker a second time between `park_begin` and `park_dec`; `Board::new` refuses `n > usize::MAX / 2` [V: `running_room`].

#### D-11: The transition table

One row = one transition (or a pair split on the slot's own `sleeping`); at most one atomic and one lock per row (G-3). "Position" is the worker whose position the call takes with `pick` and returns with `place`; "none" means the call uses no position. "Bound" is the unit that binds the row to exec code. Rows marked [V] are machine transitions verified in `slice.rs` (with an exec function there unless marked "machine only").

| Transition | Exec function | Lock | Atomic | Position | Code at the base | Bound |
|---|---|---|---|---|---|---|
| `initialize(n, mw, virt)` | `Board::new(n, main, virt) -> Option<(Arc<Board>, Vec<Slot<N, J>>, Set)>` | none | all (construction) | creates all at their start positions | run.rs:202-250 | SP-3a [V] |
| `wake_sleeping(t)` / `wake_awake(t)` | `Slot::wake(&mut self) -> bool` (the ring) | slot t | `running` +1 (sleeping only) | none | run.rs:537-549 | SP-3a [V] |
| `send_sleeping(t)` / `send_awake(t)` | `Slot::send(&mut self, notice) -> bool` | slot t | `running` +1 (sleeping only) | none | run.rs:453-476 | SP-3a [V] |
| `drain(k)` | `Slot::take_notices(&mut self)` | slot k | none | none [I; A-4 of 10] | run.rs:446 | SP-3a |
| `push(k)` then `probe(k)` | `Slot::publish(&mut self, job) -> Published { Misuse, Done(serial), PassOn(serial) }` (one call; join and cell jobs: one function with the kind or two functions, left to the implementer) | slot k (own) | `listed[k]` store, then `waiting` load | k: from the publish position, through ghost `Pushed`, to `Work` (`Done`) or to the pass-on decision (`PassOn`) | idle.rs:260-270; run.rs:838-853 | SP-3b-2 (`waiting` from SP-3b-1) |
| `pass_on(k)` | `Set::pass_on(&mut self, k) -> Option<u32>` | set | none | k (to `Carry{t}` or onward) | idle.rs:105, :271 | SP-3b-1 |
| `carry_wake(k)` (= `wake(t)` + k's `Carry{t}` ends) | `Slot::carry_wake(&mut self /* slot t */, k) -> bool` | slot t | `running` +1 (sleeping only) | k | idle.rs:109-111, :275-277 | SP-3b-1 |
| `inc_sleepers`, `dec_sleepers`, `inc_searching`, `dec_searching` | `Board::raise_sleepers(&self, k)`, `lower_sleepers`, `raise_searching`, `lower_searching` | none | `waiting` (wrapping add/sub) | k | run.rs:816-835 | SP-3b-1 |
| `enlist(k)`, `delist(k)` | `Set::enlist(&mut self, k)`, `Set::delist(&mut self, k) -> bool` | set | none | k | idle.rs:101-104 | SP-3b-1 |
| `scan_visit(k, j)` (one per other slot, in scan order; also the loop's `Foreign` step, from `Work`) | `Slot::scan_visit(&mut self /* slot j */, k) -> Option<(u64, J)>` | slot j | `listed[j]` store (when it takes) | k | idle.rs:296-315 | SP-3b-2 |
| `take(j)` for `take_own`, `take_detached` | `Slot::take_own(&mut self, serial)`, `Slot::take_detached(&mut self)` | slot k | `listed[k]` store | none [V for `take` in the slice; I in the full invariant, A-5] | fork.rs:50, idle.rs:295 | SP-3b-2 |
| `park_refuse(k)` (`woken := false`) | `Slot::park(&mut self) -> Parked { Misuse, Listed, Awake, Slept, Zero }` | slot k | none | k | run.rs:613-620 | SP-3a [V] |
| (the list test: answers `Listed`, no transition) | same call | slot k | none | k (returned unchanged) | new | SP-3b-2 [V] |
| `park_begin(k)` (`require k != 0`, `!woken && inbox == 0 && (k == mw \|\| open == 0)`; `sleeping := true`; `owed` +1; to `Mid1`) | same call | slot k | `owed` | k | run.rs:621-624 | SP-3a (the `open` clause SP-3b-2) [V] |
| `park_dec(k)` (`running` -1; to `Owing` if it read 1, else `Mid2`) | same call | slot k | `running` | k | run.rs:625 | SP-3a [V] |
| `park_undo(k)` (`owed` -1; to `Slept`) | same call | slot k | `owed` | k | run.rs:626-628 | SP-3a [V] |
| `park_zero()` (worker 0: `require !woken && inbox == 0 && open == 0`; `sleeping := true`; `running` -1; no `owed`) | `Slot::park(&mut self)` on slot 0 (or a separate `park_zero`) | slot 0 | `running` | 0 | run.rs:621, :625 | SP-3a [V] |
| `wake(0)` then `wake_zero_lower(k)` (`require slots[0].woken`; `owed` -1; k from `Owing` to `Slept`) | `Slot::wake_zero(&mut self /* slot 0 */, k) -> Option<bool>` | slot 0 | `running` (+1 if 0 sleeps), then `owed` | k | run.rs:533, :537-552 | SP-3a [V] |
| `sleep_exit(k)` (`require k != 0`, `!sleeping`; `woken := false`; to `Risen` when `virt`, else to its awake position) | `Slot::sleep_exit(&mut self) -> Option<bool>` (the shell waits on the slot's Condvar while it answers "still asleep") | slot k | none | k | run.rs:639-647 | SP-3a [V] |
| `self_wake(k)` (a peer's driver returned on its own; real clock only: `sleeping := false`, `running` +1, `woken := false`) | `Slot::woke(&mut self)` | slot k | `running` | k | run.rs:652-662 | SP-3a |
| `rise_self(m)` (`require m == mw`, sleeping; `running` +1; to `Risen` when `virt`) or `sleep_exit(m)` | `Slot::rise(&mut self, ready) -> Option<bool>` on the main worker's slot: `sleep_exit` if no longer sleeping, `rise_self` if still sleeping and `ready` or stopping, else "stay asleep" with no transition; no wait | slot m | `running` (`rise_self`) | m | run.rs:678-694 | SP-3a [V] |
| `pass(k)` (`require k != 0`, `!advancing_0`; k from `Risen` to the successor of `Gate`) | `Slot::pass(&mut self /* slot 0 */, k) -> Gate { Misuse, Held, Passed }` (`Held` performs no transition) | slot 0 | none | k | SP-D2's `Run::pass` | SP-3a [V] |
| `count()` (`calm := running == 0`) | `Board::count(&self) -> Option<bool>` | none | `running` load | 0 | run.rs:744 | SP-3a [V] |
| `lists_visit(0, j)` | `Board::lists(&self)` (a loop of n loads) | none | `listed[j]` load | 0 | run.rs:750-754 | SP-3c |
| `registry` and the other verdict steps with no state access (entering `Wait`, `WaitUntil`, `Advance`; `after_wait` with `stalled`) | `Board` methods taking the facts the shell read (`verdict::Registered`, the driver's answer), position only; their split is SP-3c's, within G-2, G-3, G-6 [I: not in the prototype tables] | none (the registry lock is the shell's) | none | 0 | idle.rs:526-612 | SP-3c |
| `own_running()`, `own_owed()`, `own_holds()`, `own_slot()` (`calm1 := calm`, `owing1 := some hand at Owing`; the slot record last) | `Slot::own_counts(&mut self) -> Option<Own>` on slot 0 | slot 0 | `running`, `owed`, `holds` loads (in that order), then none | 0 | run.rs:757-764 | SP-3a [V without `own_holds`]; `own_holds` SP-3b-2 |
| `own_facts()` (pure: `verdict::step_spec` with the facts) | `Slot::own_facts(&mut self, mail, notice, stop)` under the same guard | slot 0 | none | 0 | run.rs:765-770, idle.rs:573 | SP-3c |
| `restart_sleeping()` / `restart_awake()` (`Restart`, `RootClosed`: `sleeping := false` and `running` +1 if still sleeping; `woken := false`) | `Slot::restart(&mut self)` on slot 0 | slot 0 | `running` | 0 | idle.rs:591, run.rs:724-731 | SP-3a [V] |
| `hold()` (`require h is Owned`, `virt`, `running == 0`; `advancing_0 := true`; to `Holding`) | `Slot::hold(&mut self) -> Option<bool>` on slot 0 | slot 0 | `running` load | 0 | SP-D2's `Run::hold` | SP-3a [V] |
| `free()` (`advancing_0 := false`; to the next verdict position) | `Slot::free(&mut self) -> bool` (the ring) on slot 0 | slot 0 | none | 0 | SP-D2's `Run::free` | SP-3a [V] |
| `raise_holds` | `Board::raise_holds(&self) -> bool` | none | `holds` swap | none | run.rs:775-783 | SP-3b-2 |
| `lower_holds` then `wake(0)` | `Slot::lower_holds(&mut self) -> bool` on slot 0 | slot 0 | `holds` swap, then `running` | none | main_worker.rs:297-298 | SP-3b-2 |
| `join_begin(k)`, `join_take(k)` (`inbox` -1), `join_stop(k)`; the read `has_join` (drive.rs:343) | `Slot::join_begin`, `join_take`, `join_stop` (the shell waits between calls), `Slot::has_join(&self)` | slot k | none | none [I; A-6] | run.rs:560-584, drive.rs:343 | SP-3b-2 |
| `bye_sleeping(k)` / `bye_awake(k)` (`k != 0`; = `wake(0)`; k to `Leaving`; from any position in which k is not sleeping, `Risen` included) | `Slot::bye(&mut self /* slot 0 */, k) -> Option<bool>` | slot 0 | `running` (+1 if 0 sleeps) | k | sequence.rs:895, :911 | SP-3a [V machine only] |
| `leave_peer(k)` (`require Leaving`; `running` -1; to `Left{..}`, recording the residue in `sleepers`, `searching`, the set) | `Slot::leave(&mut self)` on its own slot | slot k | `running` | k | run.rs:733-741 | SP-3a [V machine only] |
| `leave_zero_sleeping()` / `leave_zero_awake()` (worker 0 from any position, `Holding` included; lowers `advancing`; sleeping: `sleeping := false`, else `running` -1) | `Slot::leave(&mut self)` on slot 0 | slot 0 | `running` (awake only) | 0 | run.rs:733-741 | SP-3a [V] |

- No row models a lock. The machine admits every interleaving the locks forbid; slot-0 fields that `Own` reads under its guard are recorded by the last `Own` transition, sound because the exec function holds `&mut` to slot 0 for the whole call [V: the slice has no "held" state].
- A `leave` of a peer not preceded by `bye` performs no transition and answers misuse (C-4); the shell records `RunFault::Internal`.
- `Run::list` takes a closure at the base; the kernel gets one function per use (G-11).
- `Run::wake_all` has two shapes after SP-2: the monitor's and sequence.rs:517's are "for every slot: lock, `Slot::wake`, ring"; a leaving peer's (sequence.rs:895, :911) is "lock slot 0, `Slot::bye(k)`, ring; then `Slot::wake` on slots 1..n; then lock slot k, `Slot::leave`". Worker 0 leaving uses the first shape and then `Slot::leave`. A worker that never ran (`left_without_running`, sequence.rs:900-913) is at its initial position, which `bye` accepts.

#### D-12: The 21 senders

| Sender (R2 numbering) | Maps to |
|---|---|
| S1 publish; S2 idle `PassOn`/`Wake` | `Slot::publish` (push and probe), `Set::pass_on`, `Slot::carry_wake` |
| S3 `WakeZero` | `Slot::wake_zero(k)` on slot 0 (`wake(0)` then `wake_zero_lower`) |
| S4 `Place`, S5 `Wake`, S6 `Cancel`, S7 `Submit`, S8 `CancelIo`, S9 `Completion`, S10 `Joined` | `Slot::send` |
| S11 `HandleDropped` mail | not core (mail; ST-1 at `Own`) |
| S12 `ring_hosts` (run.rs:315-324) | `Slot::wake` |
| S13 `wake_due` (idle.rs:490-503) | `Slot::wake` (after worker 0's collect, SP-D) |
| S14 `WorkerCore::wake` (core.rs:376-387; gate.rs:50, gui.rs:58, tasks.rs:66) | `Slot::wake` |
| S14 `Pending::set_holds` lowering (main_worker.rs:297-298) | `Slot::lower_holds` |
| S15 monitor relay and stop bits (monitor.rs:83, :86) | `Slot::wake` on every slot |
| S16 END's `wake_all` (sequence.rs:895, :911) | `Slot::bye(k)` on slot 0 (k != 0), `Slot::wake` for the rest |
| S16 the monitor-less panic path (sequence.rs:517) | `Slot::wake` on every slot |
| S17 driver waker | not protocol state (ST-2) |
| S18 `Pending::poke` (main_worker.rs:313-331) | `Slot::send` (a peer's task) or no core step (a local ready task), then the main worker's `Slot::rise`, then `Gate` (`Slot::pass` on slot 0) inside `awake` |
| S19 `rise`, `free` | `Slot::rise`, `Slot::free` |
| S20 channels and the like | S5 (`Slot::send`) or local |
| S21 doorbell | not protocol state (wakes the monitor only) |

#### D-13: The invariant on paper

"Peer" = a worker other than 0 (the main worker included). "Taker" = a worker other than `mw`'s main worker. Positions are `idle::At` values (the last decided step).

| Name | Conjunct | Status | Proved in |
|---|---|---|---|
| SHAPE | domains are `0..n`; `n >= 1`; each hand is at a position of its kind | [V] slice `shape` | SP-3a |
| RUN | `running == sum over k not Left of [!sleeping_k] + [sub_k == Mid1]` | [V] slice `counts` | SP-3a |
| OWE | `owed == number of k with sub_k in {Mid1, Mid2, Owing}` | [V] slice `counts` | SP-3a |
| ASLEEP | `sleeping_k ==>` hand k is at a parked position (`Mid1`, `Mid2`, `Owing`, `Slept`, the `Main*` twins; for k = 0 any verdict position) `&& !woken_k && inbox_k == 0`, and (OWN) `k != mw ==> open_k == 0` | [V] slice `asleep` (OWN included; removing the list test's `require` fails it) | SP-3a; OWN with `open` in SP-3b-2 |
| HOLD | `advancing_0 <==> hand 0 is Holding`; `Holding ==> virt`; `Holding ==>` every other worker not Left rests (`Mid1`, `Mid2`, `Owing`, `Slept`, `Risen`, their `Main*` twins) | [V] slice `hold_rests` (replaces S2's ADV) | SP-3a |
| CALM | `calm ==>` every peer is sleeping or Left | [V] slice `calm_means` | SP-3a |
| TRACE | hand 0 at `Counted{zero}`: `calm \|\| running >= 1 \|\| owing \|\| woken_0`; at `OwnA{zero}`: `calm1 \|\| owing \|\| woken_0`; at `OwnB{zero, owed0}`: `calm1 \|\| woken_0`; at `Owned{quiet}`: `calm1`. `owing` = some hand at `Owing` | [V] slice `trace`, over `bye` and `leave` too | SP-3a |
| LEAVING | some hand is `Leaving` and hand 0 is at `Counted{zero}`, `OwnA{zero}` or `OwnB{zero, _}` `==> woken_0` | [V] slice `leaving` | SP-3a |
| OWING1 | `OwnA{zero}`: `owing1 ==> owing \|\| woken_0`; `OwnB{zero, owed0}`: `owing1 ==> woken_0`; `Owned{quiet}`: `!owing1` | [V] slice `trace1` | SP-3a |
| WAIT | `sleepers`, `searching` equal the number of hands (including `Left` with the flag) between `inc_*` and `dec_*`; `set` has no duplicate and holds only hands between `enlist` and `delist`/a pop (or `Left{enlisted}`) | [I] | SP-3b-1 (counts), SP-5a (the set's membership) |
| LISTED | `listed[j] == open_j` | [I] (the same transition changes both) | SP-3b-2 |
| JOIN | `joining_k ==> !sleeping_k && hand k is not Left` (with a `Join` position if A-6 fails: `joining_k ==>` hand k is `Join`) | [I] | SP-4 |
| LISTS | hand 0 at `Lists{next, any: false}` or later in the same pass, with `calm`: `open_j == 0` for every `j < next` | [I] | SP-4 |
| POPPED | no hand Left: a taker t in a doomed shape (below, flags ignored) satisfies: `t` in `set`, or some hand has `Carry{t}`, or `woken_t`, or `inbox_t > 0` | [I] | SP-5a |
| GUARD | no hand Left or Leaving, `open_j > 0` imply one of: (g0) j is a taker and not sleeping; (g1) hand j is inside its publish call after the push (`Pushed`), has decided a pass-on after a true probe and not performed it, or holds a `Carry`; (g2) some taker `k != j` is not doomed for j | [I] | SP-5b |

- The *sleep scan* of taker k is the `Scan` performed from `Enlisted{rescan: false}` or `LoweredSearching`; it ends at `Scanned`. The *search scan* is the `Scan` performed from `RaisedSearching`; it ends at `Searched`.
- *Doomed shape for j* (k a taker, `k != j`, not Left): (d1) k is in its sleep scan with `sub == Scan{start, done, took: false}` and j is among the first `done` slots after `start`; or (d2) k is at `Scanned` with `took == false`, or mid-`Park` (`Mid1`, `Mid2`, `Owing`); or (d3) `sleeping_k`. *Doomed for j* = doomed shape for j `&& !woken_k && inbox_k == 0`. Every doomed shape lies between `enlist` and `delist`.
- GUARD's induction, row by row [I]:

| Transition | Why GUARD(j) survives |
|---|---|
| the publish's push (j) | g1: hand j is at `Pushed` |
| the publish's probe (j) true | g1 continues (the pass-on is decided) |
| the probe false, j a taker | g0: j is awake (it is publishing) |
| the probe false, j = main | `sleepers == 0`: by WAIT no taker is in a doomed shape, so any taker is g2 (A-8: a taker exists). `searching > 0`: by WAIT some hand is at `RaisedSearching`, in the search scan, at `Searched`, `RaisedSleepers{rescan: true}` or `Enlisted{rescan: true}`; none is a doomed shape; searchers are takers |
| `pass_on(j)` pops t | g1 continues (`Carry{t}`) |
| `pass_on(j)` pops nothing, j = main | if every taker were doomed, POPPED with the empty set gives each a carrier other than main; a carrier is a taker at `PassedOn`, not a doomed shape: contradiction |
| `carry_wake(j -> t)` | t has `woken_t` or left the sleeping form: t is not doomed, g2 (a `Left{enlisted}` residue as t is excluded by the hypothesis) |
| `scan_visit(k, j)` with `open_j > 0` | k takes a job: `took` is true, k is not doomed; or `open_j` becomes 0 |
| `scan_visit(k, j)` with `open_j == 0` | k becomes doomed for j while GUARD(j) is vacuous; the next push gives g1 |
| `scan_visit(k, j')`, `j' != j` | k's status for j is unchanged |
| `park_refuse(k)` | clears `woken_k` and moves k to `Parked` with `quiet` false: not a doomed shape |
| `park_begin/dec/undo(k)` | k was doomed (d2) and stays doomed; for j = k: OWN (`open_k == 0`, the list test) |
| `wake(t)`, `send(t)`, `self_wake`, `sleep_exit`, `rise_self`, `pass` | only make t not doomed, or leave t awake: not a doomed shape |
| `drain(k)` | only at positions that are not a doomed shape (A-4) |
| `delist`, `dec_*`, `inc_*`, `enlist`, `take_own`, `take_detached`, the search scan | positions that are not doomed shapes; `open_j` only falls |
| `bye`, `leave` | make the hypothesis false |
| verdict and clock transitions (`hold`, `free`) | touch no taker's position, flag or list |

- POPPED's induction: `enlist` puts t in `set`; `pass_on` by p moves it to `Carry{t}` at p; `carry_wake` sets `woken_t` or ends the shape; `park_refuse` clears `woken_t` and ends the shape; t's own `delist` happens only outside the shape; a carrier that leaves makes the hypothesis false [I].
- Over-approximation (the missing lock): the machine admits a `wake`/`send` of slot k between `Park`'s steps and of slot 0 between `Own`'s reads. For the [I] conjuncts this is harmless on paper: GUARD, POPPED, LISTS, OWN, JOIN mention neither `running` nor `owed`; a wake only removes workers from "doomed" and clears `calm`; `scan_visit(k, j)` during j's `Park` finds `open_j == 0` by OWN. Fallback if a conjunct fails for this reason: Appendix B (`busy`).
- How each kind of step is covered (the design's Q1 rows):

| Step | Preserves | Excused by |
|---|---|---|
| publish (push, probe, `PassOn`, `Wake`) | LISTED, WAIT, POPPED, GUARD; the `Wake` is `wake(t)` | a run with a publishing main worker has a taker (A-8) |
| notices from inside an item | `send(t)`: RUN, OWE, ASLEEP, CALM (clears `calm` for t != 0), TRACE, LEAVING, OWING1, HOLD [V slice] | |
| same-worker cancel, `HandleDropped`, `Signal` mail | no core state | ST-1 (mail read at `Own`), ST-6 |
| the dropper's ring, `wake_due`, `WorkerCore::wake`, the monitor, END's `wake_all`, `Pending::poke` | `wake(t)`: as `send` [V slice] | that it is made: ST-5 |
| lowering `holds` | `wake(0)` in the same call sets `woken_0`; TRACE unaffected | raising under the `Park` contract: ST-6 |
| `Park`, `WakeZero`, the sleep exits, `bye`, `leave` | RUN, OWE, ASLEEP, TRACE, LEAVING, OWING1, HOLD [V slice] | the stop read at `Park`: ST-1 |
| the main worker's `Park`, `rise`, `Pending::run` | `rise_self`/`sleep_exit` land in `Risen` on the virtual clock: RUN, HOLD [V slice] | what `Pending` changes outside the kernel: ST-6 |
| `Advance`: hold, jump, collect, `wake_due`, free | `hold`/`free`: HOLD; `wake_due`: `wake(t)` | the jump: ST-4; the collect: ST-1, ST-6 |
| signals, stop bits | no core state | ST-1 |

#### D-14: The claims (final wording)

Function names in `claims.rs` are descriptive (defaults below; the implementer may choose others, but never the plan's IDs).

- **P1** (`claims::no_listed_job_is_stranded`; explorer (1)): while no hand is `Left` or `Leaving` and the run has a taker: if `open_j > 0` for some j, then some taker is not sleeping, or a wake is in flight (some hand is inside its publish call after the push, has decided a pass-on after a true probe and not performed it, or holds a `Carry`). For a taker's own list this follows from OWN (a taker never sleeps with a job in its own list: `Park`'s list test); the main worker is exempt from the test and its list is the publish argument (GUARD). After a leave: no claim, exactly as the explorer (`!s.stop`, explore.rs:1213).
- **P2-core** (`claims::the_verdict_ends_only_when_quiet`; explorer (2), (4) without sources): if `own_facts` answers `RootClosed`, `Deadlock` or `Advance`, then at t1, the instant of that `Own`'s read of `running`:
  1. every peer is sleeping or Left, and has been without a break since t0, the `Count` read of the same pass (`calm1`);
  2. no hand is at `Owing` (`!owing1`), and none is inside a publish call or holds a `Carry`;
  3. every list is empty (LISTS + LISTED: nobody pushed in [t0, t1]); lists of Left workers included;
  4. every inbox of a peer not Left is empty (ASLEEP), so no undelivered `Joined` waits there; worker 0's inbox is empty at `own_slot`;
  5. no worker waits at a join (JOIN).
  A `wake` or `send` after t1 does not falsify any line. Lines 1 and the `Owing` half of line 2 hold after a leave for any stop argument [V slice]; lines 3 and 5 after a leave are proved in SP-4 or stated as not covered (Appendix B).
- **P3-core** (`claims::the_clock_is_held_at_rest`): in every reachable state in which worker 0's position is `Holding`, the run is on the virtual clock and every other worker that has not left rests: its position is between the first step of its `Park` and its pass of the gate (`Mid1`, `Mid2`, `Owing`, `Slept`, `Risen`, or a `Main*` twin of these). A `wake` or a `send` at any time does not falsify it. [V slice: `hold_rests`, lemma `the_clock_is_held_at_rest`.]
- **P5** (`claims::a_closed_root_ends_the_verdict`; explorer (5); pure): for `seen` with `running == 0`, nothing listed, own facts quiet, root closed: iterating `verdict::step_spec` from `Start` ends in `RootClosed` for both values of `stalled`.
- **P2-full** (`claims::a_deadlock_has_no_source`; world; explorer (4) "Deadlock with a source raised"): `Deadlock` only when `holds` read false at `own_holds`, the registry's `timer`, `ops`, `signal_waiters` read quiet at `Registry` and unchanged up to t1 (ST-6 with P2-core line 1), and `mail` and `NOTICE` read quiet under slot 0's guard (ST-1).
- **P3-world** (`claims::the_clock_moves_only_while_held`; world, ST-4): the virtual clock's value changes only while worker 0's position is `Holding`. With P3-core and ST-2: the clock changes only while no other worker runs an item or collects.
- **P4** (`claims::every_block_is_the_end_or_waits_on_a_source`; world; explorer (3)): if every worker not Left is blocked (a peer sleeping at `Slept` or its `Main*` twin; a joiner; worker 0 at the verdict's `Wait`/`WaitUntil`), then a source is raised or the root is closed and the next pass ends the run. Stop bound: after a leave, worker 0 is not blocked (`bye` woke it and it reads stop). World lemma `stop_after_leave` (`world.rs`): END is raised before the first leave (sequence.rs:893-896, 909-912) and read at `Own` (ST-1), so `verdict::step_spec` answers `Stop`.
- Counting facts (the binding, SP-3a..SP-3c): `running`, `sleepers`, `searching`, `owed` equal what they count and never wrap; `listed[j]` equals the list's length.
- The explorer's assertions mapped: (1) -> P1; (2), (4) -> P2-core and P2-full; (3) -> P4; (5) -> P5; (6), (7) -> the explorer stays (progress). The explorer's second error text under (5) is the instance of P1 with every taker asleep and no publish in flight.

#### D-15: The trust list after the stage (scheduler.md 「信頼の一覧」 group A)

Written in SP-3c in this wording (English; translate into Japanese per CLAUDE.md); SP-6 adjusts ST-4/ST-6 only if `world.rs` needs a sharper wording.

- ST-1 facts: a fact the shell passes to a kernel function (the stop bits and the stop record, `mail.pending`, `NOTICE`, the registry's `timer`/`ops`/`signal_waiters`/`root`, `ready`, `other`, a driver wait's answer) is true and is read where the spec says. For `Own`, the shell reads mail, `NOTICE` and the stop facts between the two kernel calls, under the same guard of worker 0's slot.
- ST-2 waits, rings and performers: the shell blocks only where a kernel function answers "wait", re-enters the kernel after every return, and after a section whose kernel function returns a ring it rings the slot's Condvar, the `Park` waker and the driver's waker; a waker remembers a ring across a later wait. The shell calls worker `k`'s steps only on worker `k`'s thread, in the order the step functions give. After `Gate` answered `Held` the worker waits on worker 0's slot and asks again, and does nothing else until `Passed`.
- ST-3: `std::sync::Mutex`, `Condvar` and thread park behave as documented (unchanged).
- ST-4 clock: the virtual clock's value changes only inside worker 0's driver wait with a deadline, entered only between a `hold` that answered true and the `free`; a peer on the virtual clock has no driver wait of its own.
- ST-5 outside wakes: `ring_hosts`, `wake_due`, the monitor after a relay and after stop bits, END's `wake_all`, and the gate and GUI wakes are made. Each item names its test (SP-3c reads them; an item with no test gets one in SP-3c).
- ST-6 registry: registry facts change only by a worker counted in `running`, or by a call that ends in a `rise`, a `wake(0)`, mail or `NOTICE`; a poke of a main-worker task from outside is admitted only while `holds` is true (the `Park` contract).
- What the binding rests on besides these: Verus, vstd, and the VerusSync token rules of `verus_state_machines_macros`.
- Gone: the old ST-1 (one section per effect: now `&mut` through the guard plus kernel code) and the old ST-2 (`SeqCst` and the `listed` read order: kernel code on vstd atomics, all `SeqCst`). No ST-7 (unless the fallback of Appendix B is taken). The numbers ST-1..ST-3 are reused with new meanings, so SP-3c rereads every existing citation (seven at the base, all of the old ST-2) and rewrites or removes it.

#### D-16: What the proof does not catch (stays with the shell tests, TSan, Miri)

- a ring not delivered after a section that ended a sleep (ST-2); the kernel returns the ring as a `#[must_use]` value, nothing more;
- a false argument fact, including `Seen.other` and the collect-before-next-effect rules (ST-1): the three wake gaps of 6e043c2b were of this class;
- an outside wake that is never made (ST-5);
- who performs: the machine has no performer identity, so a call with a worker index that is not the caller's own is a run of the machine; it is answered as misuse unless that worker is at exactly that position (ST-2);
- that the `Listed` and other misuse answers never fire (a property of the loop and of generated code: "an item joins its forks before it returns");
- (6), (7): progress;
- `cells` semantics (owner placement; that a woken task gets a notice): the placement half of the roadmap item.

#### D-17: The U5 fix (SP-D)

- Delete the `wake_due` call from `wait` (idle.rs:480-485 keeps `run.woke(k); Ok(false)`); in `judge`, after the collect of a not-stalled `WaitUntil`/`Advance` (after idle.rs:400, inside the scope of the `Advancing` guard), call `wake_due(core, run)` when the effect is `Advance`, and on its error record the fault and return `Ended::Leave`; it is not called when the collect failed. The order becomes: jump, worker 0 collects (signals, its own timers), `wake_due`, free. Exact hunks: the two `crates/eml_sched/src/idle.rs` hunks of `docs/plans/2026-11-17-sched-proofs/s3-clone.diff` at `@@ -398,6 +399,12 @@` and `@@ -479,9 +486,6 @@`:

```rust
            if effect == Effect::Advance
                && let Err(fault) = wake_due(core, run)
            {
                run.record(k, Cause::Fault(fault));
                return Ended::Leave;
            }
```

- Rejected: rewriting tasks.md:174 to admit a schedule-dependent outcome (gives up the determinism the virtual clock exists for); a per-slot hold flag for the order (that is the gate of D-4, which SP-D2 adds for outside wakes).

#### D-18: The clock gate in the shell (SP-D2)

Over SP-D, about 20 lines (`s3-clone.diff`'s `run.rs`, `idle.rs` `sleep`, `main_worker.rs` hunks):
- `run.rs`: `hold_main` and `free_main` become `hold` and `free`, both on `self.state(0)` in every seat; `hold` always reads `running`. `rise` loses its `while state.advancing` wait. New:

```rust
    pub(crate) fn pass(&self) {
        if !self.virtual_clock() {
            return;
        }
        let mut state = self.state(0);
        while state.advancing {
            state.wait(&self.slots[0].ring);
        }
    }
```

  `free` notifies `self.slots[0].ring` when it lowered a raised `advancing`.
- `idle.rs` `sleep`: `run.pass()` right after `let other = run.sleep(k);` (idle.rs:350), the branch a worker without a driver takes. No call after `run.woke(k)` (idle.rs:356): that branch is the driver wait, and on the virtual clock no peer waits in a driver (`io_worker` is 0 there, run.rs:288-293), so the gate there would only ever see a lowered `advancing` [V: `s3-clone.diff` has exactly these two `pass` calls].
- `sequence/main_worker.rs` `awake`: `run.pass()` right after a `rise` that answered true, before `idle::main_woke` (main_worker.rs:148-150).
- These two `run.pass()` calls (one in `idle::sleep`, one in `Main::awake`) are shell-only until SP-2, which removes both and makes the gate the effect `Gate` (D-20).

#### D-19: The kernel API (from SP-2)

- No `Hand`. `Board::new(n, main, virt) -> Option<(Arc<Board>, Vec<Slot<N, J>>, Set)>` (`None` if `n == 0` or `n > usize::MAX / 2`). `WorkerCore` owns no kernel object.
- `Board` keeps, per worker `k`: `seats[k]: PCell<At>` (the exec position; `At` is a plain exec enum, `Copy`, mirroring `Pos` variant by variant with exec field types; `At::pos()` is its only link to the ghost) and `at[k]: AtomicBool<_, Option<(proto::hands, PointsTo<At>)>, _>` ("the position is home"; its ghost state holds the worker's `hands` token and the cell's permission). Private `Board::pick(k)`: `swap(false)`, takes token and permission, reads the cell; answers `At::Out` when `k` is not a worker or the position is not home. `Board::place(k, at, ..)`: writes the cell, `store(true)`. Exec equality by `At::same` (`ensures r == (self == o)`).
- The shape in SP-2, before `proto.rs` exists: `at[k]: AtomicBool<_, Option<PointsTo<At>>, _>` with `invariant on at with (seats) forall |i: int| where (0 <= i < self.at@.len()) specifically (self.at@[i]) is (v: bool, g: Option<PointsTo<At>>) { v == g.is_some() && (g matches Some(p) ==> p.id() == self.seats@[i].id() && p.is_init()) }`; `running`, `waiting`, `owed`, `holds`, `listed[k]` are `atomic_ghost` atomics with ghost type `()` and invariant `true`; `Slot` has no token field and its closed `wf` ties only exec fields (`inbox`, `open`, the flags); `Board::wf` states the lengths and the per-worker invariants. SP-3a migrates: `at[k]`'s ghost becomes `Option<(proto::hands, PointsTo<At>)>` and the invariant gains `inst` and the `hands` key and value; each atomic gets its `proto` token and the invariant that ties the value; `Slot` gains `Tracked<Option<proto::slots>>` and the instance, and `Slot::wf` ties the token to the exec fields; `Set` likewise in SP-3b-1. The public signatures and their `requires ...wf()` (G-5) do not change in the migration; only the bodies of the `wf` functions grow.
- Each worker's `seats[k]`, `at[k]`, `listed[k]` sit on a cache line of their own (default: one `Box` per worker, A-10).
- A step of worker `k` is a method of the object whose lock it holds, taking `k` where the object is not `k`'s own (`slot_j.scan_visit(k)`, `slot0.wake_zero(k)`, `slot0.pass(k)`, `slot0.bye(k)`, `set.enlist(k)`); lock-free steps are `Board` methods (`board.count()`, `board.raise_sleepers(k)`). Rows of D-11 give the names.
- Every public function: `requires old(self).wf()` (or `self.wf()`) and nothing else (G-5); at most one token-carrying argument, its receiver (G-15); misuse answered by a return value; counters with `fetch_add_wrapping`/`fetch_sub_wrapping`.
- `Own` is two calls under one guard of slot 0: `own_counts` (three loads, then the slot record), then the shell reads `mail.pending()`, `NOTICE`, the stop facts, then `own_facts(mail, notice, stop)` runs `verdict::step` (D-11).
- `run.rs` keeps `Run` as the owner of `Arc<Board>`, the slots as `Box<[ShellSlot]>` where `ShellSlot { state: Ranked<eml_steps::slot::Slot<Notice, Job>>, ring: Condvar, waker, bin }`, the set as `Ranked<Set>`, plus `NOTICE`, stop records, statistics, `next_owner`, the end checks; each former protocol method is "lock, kernel call, ring". `run.rs` is the only `eml_sched` file that names `eml_steps::{board, slot, set}` (pinned in `tests/placement.rs`).
- The `debug_assert`s on the counters (run.rs:822-833) go: the wrapping operations plus the proof (from SP-3a) replace them.

#### D-20: `idle::step` and `Label` (SP-2)

- `idle::Pc` gains `virtual_clock: bool`.
- `Push` answers `Seen.probe`: `At::Pushed` steps on `seen.probe` to the pass-on (`PassOn`) or to `Done` (`Work`); `Effect::Probe` and `At::Probed` are removed. The shell performs both in `Slot::publish` (D-11). The explorer keeps the read as a model step of its own after the push (D-21).
- On the virtual clock a worker other than worker 0 gets the effect `Gate` between `Sleep` and what follows: `Slept -> (Risen, Gate)` and `Risen -> (Delisted{..}, Delist)` for peers; `MainSlept -> (MainRisen, Gate)` and `MainRisen -> (Done, Work)` for the main worker. The `Seen.other` the shell read at `Sleep` must still decide the `Delist` step (default: `At::Risen { other: bool }` carries it across `Gate`; left to the implementer, criterion: the `Delisted` successor equals the base's for every `other`). Worker 0 never gets `Gate`; no worker gets it on the real clock.
- `Label::ALL` stays `[Label; 36]`: `Label::Idle(Probe)` out, `Label::Idle(Gate)` in.
- The gate's interpreters (I-2): `idle::sleep` (in the branch of `run.sleep(k)`, where SP-D2's call was; the `run.woke(k)` branch is the driver wait, which a worker on the virtual clock does not take, so `idle::step` emits `Gate` only from a sleep on the virtual clock) and `idle::main_woke` continue `idle::step`; on `Gate` they announce `Label::Idle(Gate)` holding no lock, call `Slot::pass(k)` on slot 0, and while it answers `Held` wait on slot 0's Condvar and call again; then they continue (`Delist` for a peer, `Work` for the main worker). `Main::awake` calls `Slot::rise` (through `Run`), then `idle::main_woke`, which performs `Gate` before `Work`. All three callers of `awake` (`wait`, `run_inside`, `Pending::poke`) end the main worker's sleep only through it [V: read main_worker.rs]. SP-2 removes SP-D2's two shell-only `run.pass()` calls (`idle::sleep`, `Main::awake`).

#### D-21: The explorer

- It stays a model over the pure step functions (token-carrying kernel state cannot be cloned). In SP-2 it follows `idle::step`: the model performs `Push` as two model steps (push, then the probe read) so that the interleaving between them stays explored; `in_flight` counts a worker between those two model steps instead of one about to perform `Probe`; on the virtual clock a peer's `Gate` is a model step that passes at once (the model has no clock; testing.md's omission list says so); `without_probe` becomes a shell that answers `probe = false` to the push and still fails with (1).
- After P1, P2-core, P4, P5 are proved (SP-8): the explorer is the progress check, and the 21 rows of K1 (20 `exhaustive_` rows and one `long_` row) are deleted. The reason for deleting them: each of them runs depth-first only, so it asserts only (1)-(5), which the claims now prove for every N. The two `exhaustive_a_worker_stops_with_a_listed_job_*` rows stay unless the after-leave forms are proved (Appendix A). If P4 is not proved, no row is deleted.

#### D-22: Documents per unit

All texts below are English drafts: translate into Japanese per CLAUDE.md (PLaMo where available, else the `natural-japanese` skill), no space between Japanese and Latin characters or inline code, and remove such spaces from every edited paragraph. Code comments are Japanese too and cite `docs/` sections, never this plan.

| Unit | Document, place | Text |
|---|---|---|
| SP-D | scheduler.md:176 (「判定」) | Replace "worker 0は期限の来たほかの区画の持ち主を起こして集め、それから`advancing`を下ろす (「時計」)" by: "After the jump worker 0 first collects, then wakes the owners of the other sections whose deadline has come, then lowers `advancing` (「時計」)." |
| SP-D | scheduler.md:200 (「時計」) | Replace "時計を進めた後で、worker 0は期限の来たほかの区画の持ち主を起こし、それぞれは起こしの後に集めるときに自分のタイマーを外す。" by: "After advancing the clock, worker 0 first collects, so its own due timers and the scheduled signals fill first; then it wakes the owners of the other sections whose deadline has come, and each drops its own timers when it collects after the wake. So a scheduled signal fills before any other worker's timer of the same millisecond resumes its task." |
| SP-D2 | scheduler.md:102 (「眠りと起こし」) | Replace "`advancing`が立つのはメインのworkerの欄だけである (「時計」)。" by: "`advancing` is used only in worker 0's slot (「時計」)." In :100, after the sentence on workers without a driver ("…起きた後はdriverの待ちの後と同じく集める。"), add: "On the virtual clock a worker other than worker 0 passes the clock gate after the section that ended its `Sleep`, before it collects (「時計」)." |
| SP-D2 | scheduler.md:176 (「判定」, on top of SP-D's text) | "worker 0はメインのworkerの欄の区間で`running`を読み直す" becomes "worker 0 rereads `running` in a section of its own slot"; "`advancing`を立ててメインのworkerが起きるのを止め、" becomes "it raises `advancing` in the same section (「時計」) and". |
| SP-D2 | scheduler.md:200 (「時計」, on top of SP-D's text) | Replace the sentences from "メインのworkerはworker 0を起こさずに" to "新しい時刻で何も動かさない。" (SP-D left them unchanged, so the start phrase still matches) by: "Worker 0 takes the clock in `Advance`. It first waits in its driver with no deadline; pool jobs run and operations settle there. If that wait returned nothing, it reads `running` in one section of its own slot, and if no worker is counted it raises `advancing` there; otherwise the clock does not advance. It lowers `advancing` in a section of the same slot after it has advanced the clock, collected, and woken the owners of the due sections; every exit of `Advance` lowers it. A worker other than worker 0 whose sleep has ended passes the clock gate before its loop does anything else: in a section of worker 0's slot it reads `advancing` and waits on that slot's condition variable while it is raised. Every end of a sleep passes the gate: a wake, a notice, and the main worker's own rise. So while `advancing` is raised every other worker is between its `Park` and the gate: it runs no item and collects nothing. A wake or a notice may end a sleeping form and count the worker in `running` meanwhile; the worker goes on after `advancing` is lowered. On the real clock nothing raises `advancing` and no worker visits the gate." The SP-D sentence that follows stays; the implementer may merge the two as long as both facts (the collect before `wake_due`; the gate) remain. |
| SP-D2 | scheduler.md:289 (「メインのworkerの待ち」) | Replace "仮想の時計では、この区間はまず、worker 0が時計を進めて集め終えるまで待つ (「時計」)。" by: "On the virtual clock the main worker passes the clock gate after this section has ended its sleep (「時計」). What it reads before the section (the ready queue, the driver, its own timers) only decides whether it rises." |
| SP-D2 | scheduler.md:299 (「ゲート」) | Add after the sentence on a `poke` that ends the main worker's sleep: "The sleep a `poke` ends passes the clock gate inside the `poke` call; the fill and its notices are an outside event and may fall while `advancing` is raised." |
| SP-D2 | testing.md:242 | Restate: "The model has no clock value, and `Advance` is a wait that a timer or operation source ends. So it does not explore the rule that the virtual clock advances only while every other worker rests, nor the gate that keeps it: worker 0's hold and free in its own slot, and the gate every other worker passes after its sleep (scheduler.md 「時計」). `eml_sched`'s `clock::a_rise_before_the_advance_stops_it`, `clock::a_rise_in_the_advance_waits_for_the_collect` and `clock::a_peer_woken_in_the_advance_waits_for_the_collect` check it." |
| SP-D2 | io.md:135, tasks.md:174 | unchanged (they hold after this unit) |
| SP-2 | scheduler.md 「眠りと起こし」 :100, :102, :106-113 | The idle effects are performed by kernel functions of `eml_steps` (`Board`, `Slot`, `Set`) that own the protocol state and perform its accesses; SR (D-1) in full; the four rules restated as what the kernel functions do (`Slot::send`, `Slot::park`, `Slot::wake_zero`, the delist and pass-on rule); :102's run-wide numbers are the kernel's `Board` atomics; "出す側の`Probe`は2つを1回の読みで読む" becomes "the publish reads both in one load inside its call"; :113's "`Push`と`Probe`は出す側の効果で" becomes "`Push` is the publisher's effect; it pushes and probes in one kernel call". Add: "On the virtual clock, after `Sleep` a worker other than worker 0 performs the effect `Gate` (`Label::Idle(Gate)`): it calls the kernel's gate on worker 0's slot and waits on that slot's condition variable while the answer is `Held`." |
| SP-2 | scheduler.md:111 (「眠りと起こし」, rule 3) | "起こしを決めるのは出す側の`Probe`と仕事を取ったworkerだけで" becomes "Only the publish (the probe inside its `Push`) and a worker that took a job decide a pass-on" |
| SP-2 | testing.md:198 | "`a_dropped_probe_is_found`は出す側の`Probe`を飛ばすカーネルで" becomes "`a_dropped_probe_is_found` runs a kernel whose publish always reads no sleeper (`probe = false`)"; the rest of the sentence stays |
| SP-2 | architecture.md:482 (「`eml_steps`の内部」) | "出す側の`Probe`と起こしを含む空きの手順" becomes "the idle procedure, including the publish's probe and the wakes" (with the D-22 SP-2 row for :480-490 below) |
| SP-2 | scheduler.md 「仕事の一覧」 :119-121 | The list operations are kernel calls on the slot; publishing is `Push` (push, `listed`, then the probe's one load, in one call of the publisher's own slot section), then `PassOn` and `Wake` |
| SP-2 | scheduler.md 「判定」 :169-176 | Each verdict effect is a kernel call; `Own`: "one section of worker 0's slot with two kernel calls: the first loads `running`, then `owed`, then `holds`, then records the slot's inbox and `woken`; the shell then reads mail, `NOTICE` and the stop facts and passes them to the second call, which decides"; the sentence that states the order names only `running`, `owed`, `holds`. `hold`/`free` are kernel calls on worker 0's slot |
| SP-2 | scheduler.md 「時計」「メインのworkerの待ち」「フック」 | `hold`, `free`, the gate and `rise` named as kernel calls; the gate is the effect `Gate` (「フック」: the loop announces its steps, the idle procedure and the verdict their effects, `Gate` included) |
| SP-2 | scheduler.md 「もの」 :46 (`Run`) | `Run` owns the kernel's `Board`, the slots (each the kernel's `Slot` behind the shell's lock with its Condvar, waker and bin) and the set |
| SP-2 | architecture.md 「`eml_steps`の内部」 :480-490 | the files `board.rs`, `slot.rs`, `set.rs`; the kernel owns the protocol state; the rules G-1..G-5, G-15; the three "rules the kernel cannot state" (:486-489): the order inside `Park` and `WakeZero` is now the kernel's; the collect-before-next-effect and `stalled` rules stay the shell's (ST-1) |
| SP-2 | architecture.md 「`eml_sched`の内部」 :513 | `run.rs` alone names `eml_steps::{board, slot, set}`; the rest as before; `tests/placement.rs` also pins that every public kernel function is called |
| SP-2 | testing.md 「`eml_steps`の検証」 :188-224 | the explorer's model of the publish (two model steps) and of `Gate`; the re-pinned row counts and times |
| SP-3a | every place that says `eml_steps` depends only on vstd: `crates/eml_steps/Cargo.toml` comment (line 12, "vstdのほかには依存しない"), `docs/implementation/architecture.md`:55 and :91, `CLAUDE.md`:64 (the `eml_steps` line of the Architecture block), `README.md`:134, `docs/future/verification.md`:103 (the clause "vstdだけに依存し" only; the rest of that paragraph is SP-8's), `docs/future/multicore.md`:67 (the clause "`eml_steps`は`eml_heap`と同じくvstdだけに依存して" only; the `eml_heap` clause of the same line stays) [V: `git grep -n -E 'vstdのほか\|vstdだけ\|only on vstd' -- . ':!docs/plans'` at the base]; and testing.md:184 | "depends only on vstd" becomes "depends only on vstd and its state-machine macros (`verus_state_machines_macros`)". The Japanese text must contain neither `vstdだけ` nor `vstdのほか` (e.g. "vstdとその状態機械のマクロ (`verus_state_machines_macros`) だけに依存する"), so the completion grep stays exact. testing.md:184: the crate trusts Verus, vstd and the VerusSync token rules |
| SP-3a | architecture.md 「`eml_steps`の内部」 | `proto.rs` (the machine, its invariant, its `#[inductive]` proofs) and the coverage test (G-9) |
| SP-3a | scheduler.md 「眠りと起こし」 | "`WakeZero` wakes worker 0 and then lowers `owed`, in that order"; "a peer's leave is preceded by the wake of worker 0 (`bye`); a leave without it is an internal error" |
| SP-3b-2 | scheduler.md 「眠りと起こし」 rule 2 (:109) | "A taker (a worker other than the main worker) parks only with an empty open list; a taker's `Park` with a listed job is an internal error. The main worker may sleep with its own jobs listed." |
| SP-3c | scheduler.md 「信頼の一覧」 group A | D-15's rows; the intro (:488) names what the kernel's binding covers |
| SP-3c | scheduler.md 「証明すること」 (new section, before 「信頼の一覧」) | "Verus proves, for any number of workers and on both clocks, that every sequence of kernel calls, by any caller and on any mix of kernel objects, is a run of the machine `proto` of each object's own instance, and that `running`, `sleepers`, `searching`, `owed` and the lists' lengths equal what they count and never wrap." Then D-16's list. Then, while P1..P5 are not yet proved: "That no listed job is stranded, that the verdict ends a run only when quiet, and that a closed root ends the verdict are checked by the explorer for up to three takers (testing.md 「`eml_steps`の検証」)." |
| SP-4 | 「証明すること」 | adds `claims::a_closed_root_ends_the_verdict`, `claims::the_verdict_ends_only_when_quiet`, `claims::the_clock_is_held_at_rest` with their statements (D-14), including "a `wake` or a `send` after `Own`'s read of `running` is not excluded" |
| SP-5b | 「証明すること」 | adds `claims::no_listed_job_is_stranded`; the explorer sentence is narrowed to what is still only explored |
| SP-6 | 「証明すること」, 「信頼の一覧」 | adds `claims::a_deadlock_has_no_source`, `claims::the_clock_moves_only_while_held`; ST-4/ST-6 wording as `world.rs` cites them |
| SP-7 | 「証明すること」 | adds `claims::every_block_is_the_end_or_waits_on_a_source` |
| SP-8 | testing.md 「CI」 (:859, the sentence on the explorer's row) | the explorer row runs unpartitioned in one runner of the job `explore`; its measured time and its time limit restated from the SP-8 run (if all of K1 is deleted the row is short; the 15-minute limit per partition becomes one limit for the job) |
| SP-8 | testing.md 「`eml_steps`の検証」「`eml_sched`のテスト」; `docs/future/verification.md` 「スケジューラの決めること」 (:101-103) | the claims and the remaining explorer rows (progress); the verification commands and G-12's budget; verification.md: the scheduler's decisions and the kernel that performs the protocol state are proved for every number of workers (no "その後、…証明する" future sentence) |
| SP-9 | roadmap.md | `sched-proofs` leaves 「段の列」; unproved goals go to 「その後の項目」 with 「後に回した理由」 and 「見直す条件」 |

## 6. Implementation constraints and conventions

- One heavy process at a time: cargo, nextest, Verus, Miri, TSan, the cost measurement.
- Code and `docs/` never cite this plan or its IDs (G-n, D-n, SP-n, CP-n, P1.., K-n, A-n, Q-n, C-n, U-n). ST-n are repository names and may be cited.
- No hacks to keep tests: no test-only hook, flag, field or accessor in the kernel or the shell (G-10). A test change goes into Appendix A with its kind; a kind 1 or kind 2 change found during execution that Appendix A does not list stops the unit for a plan amendment approved by the user; mechanical follow-ups that keep every expected value byte-identical need no agreement.
- A soundness question not settled by 5.1/5.2 goes to a Fable advisor before it is fixed (pre-authorized). Any `unsafe` added to `eml_sched` names its SAFETY reason; `eml_steps` stays without `unsafe` and without trust items (`trust.rs` patterns unchanged, G-9).
- Japanese text: D-22's rule. `verusfmt` formats inside `verus!`, `cargo fmt` the rest.
- Build notes: Appendix D, before writing Verus code.
- Run ad-hoc `.em` programs only under `timeout 20` and an RSS watchdog (4 GiB), one at a time (the cost measurement's `pfib-measure.sh` already wraps each run in `timeout 20`).

### 6.1 Frozen-crate edits

Each unit adds its rows (file, edit, reason) in its own commit and names them in its commit message. Planned rows:

| # | Unit | Crate, files | Edit | Reason |
|---|---|---|---|---|
| F-1 | SP-D | `eml_sched`: `src/idle.rs`, `tests/clock.rs` | `wake_due` after the collect; new test | U5 (D-17) |
| F-2 | SP-D2 | `eml_sched`: `src/run.rs`, `src/idle.rs`, `src/sequence/main_worker.rs`, `tests/clock.rs` | `hold`/`free` on slot 0, `pass`, `rise` without the wait; new test | U4 (D-4, D-18) |
| F-3 | SP-2 | `eml_steps`: `Cargo.toml` (`'cfg(verus_keep_ghost_body)'` in `check-cfg`, needed by the kernel's `struct_with_invariants!`), `src/{idle,lib,trust}.rs`, new `src/{board,slot,set}.rs`, `tests/{explore,main}.rs`, new `tests/kernel.rs`; `eml_sched`: `src/{run,idle,drive,fork,core,sequence,monitor}.rs`, `src/sequence/main_worker.rs` and the call sites the move touches, `tests/*` per Appendix A | the kernel owns the protocol state; `idle::step` changes; `Label` | D-1, D-19, D-20 |
| F-4 | SP-3a..SP-3c | `eml_steps`: `Cargo.toml`, `src/{proto,board,slot,set,trust,lib}.rs`, `tests/kernel.rs`; `eml_sched`: call sites only | the binding | D-1, D-11 |
| F-5 | SP-4..SP-7 | `eml_steps`: `src/{proto,claims,world,trust,lib}.rs` | invariants and claims | D-13, D-14 |
| F-6 | SP-8 | `eml_steps`: `tests/explore.rs` | the K1 deletions (conditional) | D-21 |
| F-7 | SP-U | `eml_heap`: `Cargo.toml` (the vstd pin), `src/heap/{graph,mod,share,transfer}.rs` (the visited set becomes `Seen`, a wrapper whose type invariant carries vstd's `HashSetWithView::well_formed`), `src/heap/{walk,recover}.rs` (`well_formed` in the requires, ensures and loop invariants of the local sets and maps), `src/heap/string.rs` (a proof block reads `tail->0` instead of moving `tail`), `src/heap/ctx.rs` (one `assert(seq![c][0] == c)` hint); `eml_steps`: `Cargo.toml` (the vstd pin) | proofs only: the new vstd requires `well_formed()` of every `HashSetWithView`/`HashMapWithView` operation, the new Verus rejects moving an exec value in a proof block, and one postcondition needs the hint under the new Verus; the exec behaviour is unchanged | execution decision 7 |
| | other units | `eml_heap` | none | out of scope |

### 6.2 Test rules and kinds

Kinds follow testing.md 「テストの変更の運用」: Kind 1 pass/fail changes (listed one by one), Kind 2 expected-value changes (a scope), Kind 3 mechanical follow-ups. New tests are not changes but are named in the units. Appendix A is the ledger.

## 7. Implementation tasks

| ID | Task | Based on | Depends on | Parallelizable |
|---|---|---|---|---|
| SP-1 | `Start sched-proofs`: this plan and the appendix directory; baseline | all | - | no |
| SP-D | Fix the order of `wake_due` and worker 0's collect | D-17 | SP-1 | no |
| SP-D2 | Gate the virtual clock in worker 0's slot | D-4, D-18, G-16 | SP-D | no |
| SP-2 | The kernel owns the protocol state (no proofs yet); `Gate` and the one-call publish; cost gate | D-1, D-2, D-19, D-20, D-21, G-1..G-6, G-9..G-11, G-15 | SP-D2, CP-1 | no |
| SP-U | Bump the flake inputs, Rust, Verus, vstd and verusfmt; update the other crates | execution decision 7 | SP-2 | no |
| SP-3a | Bind the sleeping form, the clock and the leave | D-10, D-11, D-13, G-2..G-5, G-9, G-12, G-14, G-16 | SP-U | no |
| SP-3b-1 | Bind `waiting` and the set | D-11, D-13 | SP-3a | no |
| SP-3b-2 | Bind `listed`, `Open`, `holds`, the joins; the list test | D-11, D-13 | SP-3b-1 | no |
| SP-3c | Bind the verdict; 「信頼の一覧」 and 「証明すること」 | D-11, D-15, D-16, G-8 | SP-3b-2 | no |
| SP-4 | P5, P2-core, P3-core | D-13, D-14, G-13 | SP-3c, CP-2 | no |
| SP-5a | P1, part 1: WAIT (the set), POPPED | D-13 | SP-4 | no |
| SP-5b | P1, part 2: GUARD and the claim | D-13, D-14 | SP-5a | no |
| SP-6 | The world: P2-full, P3-world | D-14, D-15, G-7 | SP-5b, CP-3 | no |
| SP-7 | P4 | D-14 | SP-6 | no |
| SP-8 | The explorer and the documents | D-21, D-22 | SP-7 | no |
| SP-9 | `Close sched-proofs` | D-22 | SP-8, CP-4 | no |

Gates used below (each command exits 0 unless stated; one command at a time):

- G-std (every unit):
  1. `<dev> cargo fmt --check` → no diff
  2. `<dev> cargo clippy --all-targets -- -D warnings` → no warnings
  3. `<dev> cargo test --workspace -q` → 0 failed
  4. `<dev> bash nix/crate-graph.sh --check` → exit 0; `git diff --stat <first> HEAD -- nix/crate-graph.sh` (after the unit's last commit) → no output
  5. `git status --short` → no `*.snap.new`, no untracked file outside the unit
  6. `git diff --stat <first> HEAD -- crates/eml_heap` (after the unit's last commit) → no output
- G-verus (every unit from SP-2):
  1. `<dev> cargo verus verify -p eml_steps` → the last result line is `verification results:: <n> verified, 0 errors`, with no warning and no trigger note; `n` is at least the parent commit's and is recorded in the commit message
  2. `<dev> bash -c "verusfmt --verus-only --check \$(git ls-files 'crates/eml_steps/src/*.rs')"` → exit 0
  3. `<dev> cargo test -p eml_steps` → 0 failed (the `trust::` tests included)
  4. `grep -rn rlimit crates/eml_steps/src` → no output (G-12)
  5. `grep -rnE 'assume|external_body|admit' crates/eml_steps/src --include=*.rs | grep -v 'src/trust.rs'` → no output (G-13)
- G-cold (SP-3a, SP-3c, SP-4, SP-5b, SP-6, SP-7): `<dev> bash -c 'd=$(mktemp -d); time CARGO_TARGET_DIR=$d cargo verus verify -p eml_steps; rm -rf $d'` → `real` at most 5 min; the time in the commit message (G-12).
- G-warm (SP-5a, SP-5b): right after the unit's last edit of `crates/eml_steps/src` (vstd already built; changing only a file's mtime does not re-verify), `<dev> bash -c 'time cargo verus verify -p eml_steps'` → `real` under 2 min; otherwise stop for a redesign of the conjunct (G-12).
- G-sched (units that touch `eml_sched/src`): `<dev> cargo nextest run -p eml_sched` → 0 failed.
- G-sanitize (SP-D2, SP-2, SP-3a, SP-3b-1, SP-3b-2, SP-3c; the `eml_sched` rows of testing.md 「よく使うコマンド」), one command at a time, each with `MIRIFLAGS="-Zmiri-strict-provenance"` and again with `MIRIFLAGS="-Zmiri-strict-provenance -Zmiri-tree-borrows"`:
  1. `<miri> env MIRIFLAGS=… cargo miri test -p eml_sched --test integration -- drive:: root:: jobs:: par::` → 0 failed
  2. `<miri> env MIRIFLAGS=… cargo miri test -p eml_sched --test integration -- pool:: policy:: io:: clock:: signals:: owners:: seat::` → 0 failed
  3. `<miri> env MIRIFLAGS=… cargo miri test -p eml_sched --test integration -- gates:: claims:: workers:: end:: panics:: hooks::` → 0 failed
  4. `<miri> env MIRIFLAGS=… cargo miri test -p eml_sched --lib -- counters::` → 0 failed
  5. once: `<miri> env RUSTFLAGS=-Zsanitizer=thread TSAN_OPTIONS=halt_on_error=1 CARGO_TARGET_DIR=target/tsan cargo test -Zbuild-std --target x86_64-unknown-linux-gnu -p eml_sched --test integration` → 0 failed
  6. once: `<miri> env RUSTFLAGS=-Zsanitizer=thread TSAN_OPTIONS=halt_on_error=1 CARGO_TARGET_DIR=target/tsan cargo test -Zbuild-std --target x86_64-unknown-linux-gnu -p eml_sched --lib -- counters::` → 0 failed
- G-explore (SP-2, and any unit that changes `idle::step`, `verdict::step`, `plan::next`, `Open` or `Sleepers`): `<dev> cargo nextest run -p eml_steps --release --run-ignored only -E 'test(/^explore::exhaustive_/)'` → 0 failed; `<dev> cargo test -p eml_steps --release --test integration -- --ignored explore::long_` → 0 failed (by hand; 7.9 GB and 480 s for the larger row; state counts and times in the commit message and testing.md).

Every unit's completion criteria start with G-std. The lists below give only the further checks.

### SP-1: `Start sched-proofs`

- Purpose: commit the executable plan and the prototypes as the stage's first commit; record the baseline.
- Targets: `docs/plans/2026-11-17-sched-proofs.md` (replaced by this file); `docs/plans/2026-11-17-sched-proofs/` (new): `slice.rs`, `slice-tests.rs`, `s3-clone.diff`, `s3-red.diff`, `s3-emu-swaps.diff`, `pfib-measure.sh`, copied from `.git/nc-keep/sp/plan/proto-s3/` byte-identical except `pfib-measure.sh`'s `cd` line, which becomes `cd "$(git rev-parse --show-toplevel)"` (the original names a scratch clone).
- Work:
  1. `git switch -c plan/sched-proofs e322d411`.
  2. Check every prerequisite of 4.
  3. Baseline: G-std; `<dev> cargo nextest list --workspace | wc -l` and `<dev> cargo nextest list -p eml_steps --run-ignored all | wc -l` recorded in the commit message; the base's cold `cargo verus verify -p eml_steps` (55 verified) recorded.
  4. Commit the plan and the appendix directory. The orchestrator may do this unit itself.
- Test changes: none.
- Left to the implementer: none.
- Condition: always.
- Completion criteria:
  - `git diff --name-only e322d411 HEAD` → `docs/plans/2026-11-17-sched-proofs.md` and the six files under `docs/plans/2026-11-17-sched-proofs/` only.
  - `cmp docs/plans/2026-11-17-sched-proofs/slice.rs .git/nc-keep/sp/plan/proto-s3/slice.rs` → exit 0 (and the same for the four other byte-identical files).
- Review: Sonnet. Checkpoint: none.
- Pitfalls: none beyond `command ls` (eza can hang).

### SP-D: Fix the order of `wake_due` and worker 0's collect

- Purpose: a scheduled signal fills before any other worker's timer of the same millisecond resumes its task (tasks.md:174), U5.
- Targets: `crates/eml_sched/src/idle.rs`; `crates/eml_sched/tests/clock.rs`; scheduler.md:176, :200.
- Work:
  1. Test first: add `clock::a_scheduled_signal_fills_before_another_workers_timer_of_the_same_millisecond` (the first new test of `s3-clone.diff`'s `tests/clock.rs` hunk) on the unedited code; run it red.
  2. D-17's change. Rewrite the doc comment of `wait` (idle.rs:422-425: it no longer wakes due owners) and add a Japanese comment at the new `wake_due` call citing scheduler.md 「時計」.
  3. D-22's SP-D texts.
  4. 6.1 row F-1.
- Test changes: new test only.
- Left to the implementer: comment wording.
- Condition: always.
- Completion criteria:
  - On the base code with only the test added: `<dev> cargo nextest run -p eml_sched --test integration -E 'test(a_scheduled_signal_fills_before_another_workers_timer_of_the_same_millisecond)'` → fails with `left: Some(Stopped { worker: 0, cause: Fault(Deadlock) })`; recorded in the commit message.
  - With the change: the same command → 1 passed, under 1 s.
  - `grep -c 'wake_due(core, run)' crates/eml_sched/src/idle.rs` → `1`.
  - G-sched.
- Review: Opus, hard. Checkpoint: none.
- Pitfalls: the test's 100 ms bound only ends the wait; the fixed code's result does not depend on it. `Label::Verdict(_)` is announced only before `perform` (idle.rs:388), so no announced point lies between `wake_due` and the collect; `ShellPoint::HandBack` is the only point inside the collect before `expire`, and only for a host.

### SP-D2: Gate the virtual clock in worker 0's slot

- Purpose: no other worker runs an item or collects while worker 0 holds the virtual clock, whoever woke it (U4, D-4).
- Targets: `crates/eml_sched/src/{run.rs, idle.rs, sequence/main_worker.rs}`; `crates/eml_sched/tests/clock.rs`; scheduler.md :100, :102, :176, :200, :289, :299; testing.md:242.
- Work:
  1. Test first: add `clock::a_peer_woken_in_the_advance_waits_for_the_collect` (the second new test of `s3-clone.diff`'s `tests/clock.rs` hunk; existing hooks only: `Label::Verdict(Advance)`, `ShellPoint::HandBack`); run it red on SP-D's code.
  2. D-18's change. Rewrite the comments that name the old design: run.rs:156 (the field `advancing`), :676 (`rise`), :696-717 (`hold_main`, `free_main`); idle.rs:390, :412, :426-433 (the `Advancing` guard and `wait`).
  3. D-22's SP-D2 texts.
  4. The two mutations, each by hand and reverted: remove the one `run.pass()` call from `idle.rs` (in `sleep`) → `a_peer_woken_in_the_advance_waits_for_the_collect` fails with `left: [(1, 5)]`; remove the one from `main_worker.rs` (in `awake`) → `a_rise_in_the_advance_waits_for_the_collect` fails with `left: [(1, 5)]`. Record both in the commit message.
  5. 6.1 row F-2.
- Test changes: new test only. No expected value changes [V: workspace run on `s3-clone.diff`].
- Left to the implementer: comment wording.
- Condition: always.
- Completion criteria:
  - On SP-D plus the test only: `<dev> cargo nextest run -p eml_sched --test integration -E 'test(a_peer_woken_in_the_advance_waits_for_the_collect)'` → fails with `left: [(1, 5)]`.
  - With the change: the same command → 1 passed, under 1 s; G-sched; G-sanitize (the gate adds a Condvar wait on slot 0: Miri and TSan see it before the kernel move).
  - `grep -c 'run.pass()' crates/eml_sched/src/idle.rs crates/eml_sched/src/sequence/main_worker.rs` → `crates/eml_sched/src/idle.rs:1` and `crates/eml_sched/src/sequence/main_worker.rs:1`.
  - `git grep -n -E 'hold_main|free_main' -- . ':!docs/plans'` → no output.
  - `grep -n 'advancing' docs/spec/scheduler.md docs/implementation/testing.md crates/eml_sched/src/*.rs crates/eml_sched/src/sequence/*.rs` → every hit names worker 0's slot or the gate (review).
  - The two mutation results in the commit message.
- Review: Opus, hard. Checkpoint: CP-1 after it.
- Pitfalls: `hold` now reads `running` in the merged seat too, where the base returned true without reading: an `Advance` may now be refused there (S3 verified the workspace stays green). Slot 0's Condvar is shared by worker 0's own sleep and the gated workers; every ring of it uses `notify_all` (run.rs:488, :507, :719), so no wake of worker 0 is absorbed by a gated worker. A worker at the gate holds no lock while it waits (idle.rs:350-351, main_worker.rs:144-151).

### SP-2: The kernel owns the protocol state

- Purpose: every protocol-state field and access moves into `eml_steps` (D-1, D-19); the publish is one call; the gate is the effect `Gate` (D-20); no proofs yet: trivial ghost state.
- Targets: `crates/eml_steps/src/{idle.rs, lib.rs, trust.rs}`, new `crates/eml_steps/src/{board.rs, slot.rs, set.rs}`, `crates/eml_steps/tests/{explore.rs, main.rs}`, new `crates/eml_steps/tests/kernel.rs`; `crates/eml_sched/src/{run.rs, idle.rs, drive.rs, fork.rs, core.rs, sequence.rs, sequence/main_worker.rs, monitor.rs}` and the call sites the move touches; `crates/eml_sched/tests/{claims.rs, placement.rs, layers.rs}` and any test with a peer's virtual-clock label trace (Appendix A); the documents of D-22's SP-2 rows.
- Work:
  1. `board.rs`, `slot.rs`, `set.rs` with D-19's types and D-11's functions; ghost state only what exec memory safety needs (the `PointsTo<At>` permissions in `at[k]`); `atomic_ghost` atomics with no machine token yet. Bodies perform the accesses in D-11's order (the order inside `park`, `wake_zero`, `own_counts`, `lower_holds`, `publish` is already final). Counters use the wrapping operations.
  2. D-20 in `idle.rs` and `lib.rs` (`Label::ALL`).
  3. `eml_sched` moved onto the kernel: `Run` per D-19; every former protocol method of `run.rs` becomes "lock, kernel call, ring"; the misuse answers become `RunFault::Internal` records with a short English text each; `Own` as two calls; `idle::sleep` and `idle::main_woke` interpret `Gate` and SP-D2's two `run.pass()` calls (`idle::sleep`, `Main::awake`) go; `publish` performs `Push` with `Slot::publish`.
  4. The explorer follows D-21 (Kind 2, Appendix A); `tests/kernel.rs` (declared in `tests/main.rs`): the run-time tests of `slice-tests.rs` adapted to the API (the misuse answers, two runs that do not mix, a listed job keeps its owner awake, `Send + Sync` of `Mutex<Slot<..>>` and `Arc<Board>`), the `Board::new` refusals.
  5. The cost gate (Work 6) and the records.
  6. Cost gate (I-4), after the unit's last commit. `<first>` here is the CP-1 commit (SP-D2's last). Steps, one at a time:
     - `git worktree add <scratch>/sp-first <first>` (`<scratch>` is the session's scratchpad directory, an absolute path).
     - `<dev> bash -c 'cd <scratch>/sp-first && cargo build --release -p eml_cli'` → `<scratch>/sp-first/target/release/eml`.
     - `<dev> cargo build --release -p eml_cli` in the repository → `$(git rev-parse --show-toplevel)/target/release/eml`.
     - With no other load, three alternating rounds: `bash docs/plans/2026-11-17-sched-proofs/pfib-measure.sh <scratch>/sp-first/target/release/eml 1 21`, then the same with the repository's absolute `target/release/eml`. The script needs an absolute binary path (its usage line) and `cd`s to the repository root, so both binaries run the repository's `bench/pfib.em` (the file is the same at `<first>` and at the unit).
     - Pass: in each round the unit's median is at most 2 % above the parent's (expected under 0.5 %; round-to-round spread measured at 0.2 %). The six medians go in the commit message.
     - Record, not gated: `<dev> bash bench/run.sh` at the unit (needs valgrind, prerequisite 4). It counts instructions (valgrind `Ir`) with `EML_WORKERS=1` and gives three-run wall-time medians for every bench program; record the `par_tree` row's instruction count and the base's from docs/implementation/benchmarks.md 「今の数値」 in the commit message. It shows the per-call cost at one worker; it is not a multi-worker wall-time check.
     - On a miss: stop; the user chooses between accepting the miss and the fallback of Appendix B (a `Hand` with ST-7). If the user cannot be reached: stop and wait (execution decision 6).
     - `git worktree remove <scratch>/sp-first`.
  7. D-22's SP-2 texts; 6.1 row F-3.
- Test changes: Kind 2: K2-1..K2-4 (Appendix A). Kind 3: K3-1, K3-2. New: `tests/kernel.rs`.
- Left to the implementer: the exact names and split of the kernel functions within D-11 and G-5/G-15 (e.g. `publish` with a kind argument or two functions; `park` and `park_zero` as one or two functions); the `RunFault::Internal` texts; how `Seen.other` crosses `Gate` (default D-20).
- Condition: always.
- Completion criteria:
  - G-verus; G-sched; G-sanitize; G-explore.
  - `grep -nE 'AtomicUsize|AtomicU64|AtomicBool' crates/eml_sched/src/run.rs` → no field named `running`, `waiting`, `owed`, `holds`, `listed`.
  - `grep -nE '\.(sleeping|woken|advancing|joining) *=' crates/eml_sched/src -r` → no output.
  - `grep -rnw 'Hand' crates/eml_steps/src crates/eml_sched/src` → no type of that name.
  - `grep -rn 'Probe' crates/eml_steps/src/idle.rs crates/eml_steps/src/lib.rs` → no output; `grep -c 'Label::Idle(idle::Effect::Gate)' crates/eml_steps/src/lib.rs` → `1`.
  - `grep -n 'Probe' docs/spec/scheduler.md docs/implementation/architecture.md` → no output; `grep -n 'Probe' docs/implementation/testing.md` → only lines that describe the explorer's model of the publish (the probe read as a model step of its own, `without_probe`), by review [V: at the base the hits are scheduler.md:102, :111, :113, :121, architecture.md:482, testing.md:198; tasks.md's `Probe` is the I/O stage of a socket read and stays].
  - `grep -n 'pass(' crates/eml_sched/src -r` → the kernel's `pass` is called only where `IdleEffect::Gate` is interpreted (`idle.rs`, in `sleep`'s and `main_woke`'s `Gate` arms). The two mutations of SP-D2, restated (each interpreter's `Gate` arm made a no-op), each turn their named test red; recorded in the commit message.
  - Each public function of `board.rs`, `slot.rs`, `set.rs` has no parameter of type `Slot`, `Set`, `Board` or `Arc<Board>` other than its receiver: `grep -nE 'pub fn [a-z_]+\(' crates/eml_steps/src/{board,slot,set}.rs` reviewed line by line (G-15).
  - `<dev> cargo nextest run -p eml_sched --test integration -E 'test(hooks::) | test(policy::) | test(claims::) | test(placement::) | test(layers::)'` → 0 failed, with only Appendix A's changes.
  - The cost gate passed; its six medians and the `bench/run.sh` `par_tree` record in the commit message.
- Review: Opus, hard. Checkpoint: none.
- Pitfalls: Appendix D (S1, S2, S3 notes). `PCell` is `Send + Sync` for any `T` (`cell/pcell.rs:89-94`); `Mutex<Slot<..>>` and `Arc<Board>` must stay `Send + Sync` (a `tests/kernel.rs` test). Verus cannot see through closures passed to `Option::map`: use `match` (lib.rs:3-9). A `&mut self` method called inside another needs an `ensures` that the slot is the same. The `Foreign` step uses `scan_visit` from `Work`.

### SP-U: Bump the flake inputs, Rust, Verus, vstd and verusfmt; update the other crates

- Purpose: execution decision 7. The toolchain moves to the versions Verus 0.2026.12.06 asks for, and the other dependencies to their current releases, before the binding pins `verus_state_machines_macros`.
- Targets: `flake.nix`, `flake.lock`, `rust-toolchain.toml`, `nix/verus.nix`, `nix/verusfmt.nix`, `crates/eml_heap/Cargo.toml`, `crates/eml_steps/Cargo.toml`, `Cargo.lock`, `THIRD-PARTY-LICENSES.md`, testing.md 「Verus」 (the two version paragraphs); the `eml_heap` proof files of F-7; the `Cargo.toml` files of the crates whose dependencies move.
- Work:
  1. The toolchain (first commit): Verus 0.2026.10.26.d17fbd0 -> 0.2026.12.06.d8ac11a (the two release URLs and `nix/verus.nix`'s `version`), verusfmt v0.7.4 -> v0.7.5 (the two URLs and `nix/verusfmt.nix`'s `version`), Rust 1.99.1 -> 1.100.1 (`rust-toolchain.toml` and the `stable` `sha256`), `nix flake update` (fenix, nixpkgs, flake-parts), vstd =0.0.0-2026-10-25-0158 -> =0.0.0-2026-12-06-0432 in `eml_heap` and `eml_steps` with `Cargo.lock`'s `vstd` and `verus_*` entries; the proof changes the new vstd and Verus need (F-7); testing.md's version text; `THIRD-PARTY-LICENSES.md` regenerated; `dontCargoUseSystemLibs = true` on the `eml` package of `flake.nix` (the new nixpkgs' cargo hook sets `AWS_LC_SYS_USE_SYSTEM=1`, and `nix build` then fails for want of a system AWS-LC; the package keeps building the AWS-LC that `aws-lc-sys` bundles, as the devShell does).
  2. The other crates (a second commit with the same `<first>` if large): `cargo update` (semver-compatible; the vstd family stays at Verus's pin). Then each direct dependency of a workspace crate whose newest crates.io release is incompatible with its requirement (a new major, or a new minor for 0.x): upgrade it when that release is about two weeks old or more and the migration is mechanical; keep an exact pin (`=`) only where the repository already pins one for a reason. Leave it, with the reason, when the migration would change a design, a public API of ours, the crate graph's edges or the run-time behaviour so that tests would change. Cranelift, rustls and the Windows bindings upgrade only when mechanical and every test stays byte-identical. A new license kind stops the unit (no `about.toml` acceptance without the orchestrator). The updated crates (old -> new) and the ones left (with the reason) are recorded below and in the commit message.
- Test changes: none. An expected-value change stops the unit.
- Left to the implementer: how the proofs carry `well_formed` (F-7 records the choice).
- Condition: always.
- Completion criteria:
  - G-verus (the count may differ from SP-2's because the new Verus counts differently; recorded); `<dev> cargo verus verify --check-toolchain -p eml_heap` and `-p eml_steps` → 0 errors.
  - `crates/eml_heap/CLAUDE.md`'s gate: `<dev> bash -c "verusfmt --verus-only --check \$(git ls-files 'crates/eml_heap/src/*.rs')"` → exit 0; `<dev> bash bench/heap-gate.sh <first>` on the clean tree after the commit → exit 0 (both sides built by the new toolchain).
  - `<dev> nix/third-party-licenses.sh --check` → exit 0; `nix --extra-experimental-features 'nix-command flakes' build` → exit 0.
  - G-std, except step 6: this unit edits `eml_heap` (F-7).
- Review: Opus, hard. Checkpoint: none (CI runs at CP-4; the macOS jobs see the new toolchain there first).
- Pitfalls: `HashSetWithView::new()` needs `obeys_key_model` and `obeys_view_eq` for `usize`, which vstd's broadcast axioms give. A type-invariant struct cannot be destructured with a field pattern without clippy's `non_shorthand_field_patterns` firing on Verus's expansion: read the field instead.
- Record:
  - Toolchain commit: `cargo verus verify -p eml_heap` 2368 and 1361 verified, 0 errors (the two targets it verifies); `-p eml_steps` 199 verified, 0 errors (129 under the old Verus at `<first>`; the new Verus counts more items, the source is unchanged).
  - Heap gate: `bench/heap-gate.sh 433c48da` → exit 0 (every gated row's median +0.000 %, the sum of the gated rows' differences +122 instructions).
  - Dependency commit (2026-12-08; crates.io dates). `cargo update`: anstream 1.0.0 -> 1.0.1, anstyle 1.0.14 -> 1.0.15, anyhow 1.0.104 -> 1.0.105, bumpalo 3.20.3 -> 3.20.4, bytes 1.12.1 -> 1.12.2, cc 1.10.0 -> 1.13.0, clap 4.6.7 -> 4.6.10, console 0.16.6 -> 0.16.8, cranelift-* 0.137.1 -> 0.137.4, hashbrown 0.17.1 -> 0.17.2, libloading 0.9.0 -> 0.9.1, log 0.4.34 -> 0.4.35, logos 0.16.1 -> 0.16.2, memchr 2.8.3 -> 2.8.4, nix 0.31.3 -> 0.31.4, regalloc2 0.15.2 -> 0.15.4, rustc-hash 2.1.3 -> 2.1.4, rustls 0.23.46 -> 0.23.48, rustls-pki-types 1.15.1 -> 1.16.0, rustls-webpki 0.103.16 -> 0.103.17, smallvec 1.16.4 -> 1.16.6, syn 3.0.9 -> 3.0.10, target-lexicon 0.13.5 -> 0.13.6, wasmtime-internal-* 50.0.1 -> 50.0.4, zeroize 1.9.1 -> 1.9.2, and the other patch releases in `Cargo.lock`; the vstd family unchanged. Incompatible upgrades: taffy 0.15 -> 0.16 (0.16.0 of 2026-11-23, resolved to 0.16.1 of 2026-11-30; no source change; architecture.md 「外部 crate」's version column). No new license kind in `THIRD-PARTY-LICENSES.md`.
  - Left: cranelift-* 0.137 (0.138.0 of 2026-11-20 builds without a source change, but its CLIF text prints `atomic_rmw.i64 notrap aligned add`, which changes the `eml_native` snapshot `atomic::add_is_one_instruction`: an expected-value change); windows-core, windows-collections, windows-reference, windows-time 0.100 and windows-sys 0.61 (0.101.0 of 2026-11-30, under two weeks old; the WinUI binding is generated by windows-bindgen 0.100 and committed). Every other direct dependency is at its newest release line (ariadne 0.6, clap 4.6, cxx 1.0, insta 1.49, la-arena 0.3, libc 0.2, libloading 0.9, logos 0.16, objc2 0.6, objc2-* 0.3, qt-build-utils =0.10.0, rowan 0.17, rustc-hash 2.1, rustls 0.23, rustls-platform-verifier 0.7, rustyline 19, text-size 1.1).

### SP-3a: Bind the sleeping form, the clock and the leave

- Purpose: `proto.rs` with `running`, `owed`, per-slot `sleeping`/`woken`/`advancing`/inbox, the positions, and the history fields; tokens for every D-11 row bound in SP-3a; the counting invariant and the [V] conjuncts of D-13 (SHAPE, RUN, OWE, ASLEEP without OWN, HOLD, CALM, TRACE, LEAVING, OWING1).
- Targets: `crates/eml_steps/{Cargo.toml, src/proto.rs (new), src/board.rs, src/slot.rs, src/lib.rs, src/trust.rs, tests/kernel.rs}`; `crates/eml_sched/src` call sites; `CLAUDE.md`:64, `README.md`:134, architecture.md:55, :91, 「`eml_steps`の内部」, testing.md:184, `docs/future/verification.md`:103, `docs/future/multicore.md`:67, scheduler.md 「眠りと起こし」.
- Work:
  1. Start from `docs/plans/2026-11-17-sched-proofs/slice.rs`: its machine becomes `proto.rs`, its exec bodies move into `board.rs`/`slot.rs`; SP-2's ghost shape migrates as D-19 says (`at[k]` gains the `hands` token, the atomics and `Slot` gain their tokens); add the rows the slice lacks for this unit (`self_wake`, `drain`, the exec side of `bye`/`leave`, `leave` from `Risen`/`Holding`, the real-clock exits).
  2. Dependency `verus_state_machines_macros = "=0.0.0-2026-12-06-0432"` (the version of vstd's pin after SP-U) in `crates/eml_steps/Cargo.toml`; `'cfg(verus_keep_ghost_body)'` added to its `check-cfg`; `Cargo.lock` gains the line under `eml_steps`.
  3. The G-9 coverage test in `trust.rs`; `proto.rs` in `FILES`.
  4. C-4: a peer's `leave` without a preceding `bye` answers misuse; the shell records `RunFault::Internal`. New kernel test in `tests/kernel.rs`.
  5. Read the three real `eml_io` backends' `IoWaker::wake` and `wait` (epoll, kqueue, IOCP) for "a waker remembers a ring across a later wait"; if no test pins it, add one in `crates/eml_io/tests` (new test); ST-2 (SP-3c) names it.
  6. D-22's SP-3a texts; 6.1 row F-4.
- Test changes: Kind 2: K2-4 (`FILES`). New: the `leave` misuse test; the `eml_io` waker test if added.
- Left to the implementer: the main worker's park positions (twins or shared, D-10), within P3-core and G-16.
- Condition: always.
- Completion criteria:
  - G-verus; G-cold (the cold time recorded: I-3); G-sched; G-sanitize.
  - `<dev> awk '/transition!\{/{f=0} /(wake_sleeping|wake_awake|send_sleeping|send_awake)\(t: nat\)/{f=1} f&&/require/' crates/eml_steps/src/proto.rs` → exactly four lines: `require s.sleeping;` twice and `require !s.sleeping;` twice (G-4) [V: the same filter on `slice.rs` prints exactly these four lines]. The filter assumes the transition after the last of the four starts with `transition!{`; keep the four `wake_*`/`send_*` transitions before another `transition!{` block, or check the output by reading.
  - `grep -n 'requires' -A3 crates/eml_steps/src/{board,slot,set}.rs` → under every `pub fn`, only `wf()` lines (G-5; private `pick`/`place` excluded), reviewed line by line.
  - `<dev> cargo test -p eml_steps trust::` → 0 failed, the coverage test included.
  - `<base> nix/third-party-licenses.sh --check` → exit 0; `nix --extra-experimental-features 'nix-command flakes' build` → exit 0.
  - `git grep -c -E 'vstdのほか|vstdだけ|only on vstd' -- . ':!docs/plans'` → exactly these seven lines, every hit about `eml_heap` or the future Kind-inference crate: `CLAUDE.md:1`, `crates/eml_cli/src/lib.rs:1`, `docs/future/ffi.md:1`, `docs/future/multicore.md:1` (its `eml_heap` clause), `docs/future/roadmap.md:1`, `docs/implementation/architecture.md:2`, `docs/spec/object-model.md:1` [V: the base has these plus the `eml_steps` lines: `CLAUDE.md`:64, `README.md`:134, `crates/eml_steps/Cargo.toml`:12, architecture.md:55, :91, verification.md:103, and the `eml_steps` clause of multicore.md:67].
  - The mutations of S2 and S3 that this unit's invariants reject, each applied by hand and reverted, each failing verification (recorded in the commit message): `wake_zero_lower` without `require s.woken`; `park_begin` without the `owed` raise; a peer's wake keeping `calm`; `Own` not reading `woken`; `leave_peer` from an awake position without `bye`; `pass` without `require !s0.advancing`; `sleep_exit` straight to the awake position on the virtual clock; `rise_self` straight to the awake position; `hold` without `require pre.virt`.
- Review: Opus, hard. Checkpoint: none.
- Pitfalls: Appendix D. A map-sharded token is consumed and returned by a transition: an exec struct holds it as `Tracked<Option<_>>` (`tracked_take`). A transition that changes two map entries (a slot and another worker's hand, as `bye`) needs the sum lemma twice through an intermediate state.

### SP-3b-1: Bind `waiting` and the set

- Purpose: `waiting` (`sleepers`, `searching`) and `set` in the machine; the idle positions that use them (`inc_*`, `dec_*`, `enlist`, `delist`, `pass_on`, `carry_wake`); WAIT's counting part; `Left`'s residue.
- Targets: `crates/eml_steps/src/{proto,board,slot,set}.rs`, `tests/kernel.rs`; `crates/eml_sched/src` call sites.
- Work: D-11's SP-3b-1 rows; `Left { sleepers, searching, enlisted }` records the residue of a worker that leaves mid-protocol (C-4 (i)); `Set` wraps `Sleepers` with its view tied by `Set::wf`.
- Test changes: none planned (Kind 3 call-site follow-ups only).
- Left to the implementer: none.
- Condition: always.
- Completion criteria: G-verus; G-sched; G-sanitize; SP-3a's `requires` review for the touched files; `<dev> cargo test -p eml_steps trust::` → 0 failed.
- Review: Opus, hard. Checkpoint: none.
- Pitfalls: Appendix D (one conjunct per quantified loop invariant).

### SP-3b-2: Bind `listed`, `Open`, `holds`, the joins; the list test

- Purpose: `listed`, the `open` lengths (tied to `Open<J>`), `holds`, `joining`; the publish as one call (push and probe), `scan_visit`, `take_own`, `take_detached`, `raise_holds`, `lower_holds`, the join calls, `own_holds`; LISTED; the list test of `Park` with OWN for takers (C-5 as worded in D-14).
- Targets: `crates/eml_steps/src/{proto,board,slot}.rs`, `tests/kernel.rs`; `crates/eml_sched/src` call sites; scheduler.md 「眠りと起こし」 rule 2.
- Work:
  1. D-11's SP-3b-2 rows. `park_begin` gets `require k == mw || s.open == 0` and `park_zero` `require s.open == 0`; the exec `park` tests its own list in the same section after the refusal test and answers `Listed`, which the shell records as `RunFault::Internal` (text e.g. "a taker parks with a listed job").
  2. New kernel test: a taker with a listed job is answered `Listed` and stays awake; after the take it parks (`tests/kernel.rs`).
  3. D-22's SP-3b-2 text.
- Test changes: new tests only. No `eml_sched` test reaches the `Listed` answer (it would need a test-only hook); the shell's mapping is reviewed.
- Left to the implementer: the publish's signature (D-19).
- Condition: always. If the one-call publish does not verify (A-3 of 10), stop: the user chooses between two calls (+4.5 % measured) and the fallback of Appendix B.
- Completion criteria:
  - G-verus; G-sched; G-sanitize; the `requires` review.
  - `<dev> cargo test --workspace -q` → 0 failed: no existing test meets the `Listed` answer. If one does (A-7), stop: Appendix B's loop-fact row.
  - The mutation "`park_begin` without the list test" fails verification of ASLEEP (recorded).
- Review: Opus, hard. Checkpoint: none.
- Pitfalls: Appendix D; A-7 of S2 (VerusSync generics are not needed: lengths only).

### SP-3c: Bind the verdict; the trust list and 「証明すること」

- Purpose: the verdict positions (`Count`, `Lists`, `Registry`, `Own`'s two calls, the waits, and the `Advance` positions before `hold` and after `free`) bound; the binding complete; the documents state what it covers. `hold`, `free` and `pass` and their tokens are bound in SP-3a (D-11); SP-3c connects them to the verdict, so that `Holding` is reached only from the verdict's `Advance` position and `free` returns to it, and checks the shell's call sites in `judge` and `wait`.
- Targets: `crates/eml_steps/src/{proto,board,slot}.rs`; `crates/eml_sched/src/idle.rs`; scheduler.md 「信頼の一覧」, new 「証明すること」; architecture.md 「`eml_steps`の内部」; the `CLAUDE.md` topic row for the scheduler (add 「証明すること」).
- Work:
  1. D-11's SP-3c rows; every `verdict::step` effect performed through a kernel call.
  2. 「信頼の一覧」 group A as D-15; ST-5's items each name a test (read `crates/eml_sched/tests`; an item with none gets a test in this unit); ST-2 names the waker test of SP-3a.
  3. Sweep the citations of the old rows. The new rows reuse the numbers ST-1..ST-3 with new meanings (D-15), so every citation is reread. At the base the citations outside the list are all of the old ST-2 (`SeqCst`, the lock-free `listed` read): `crates/eml_sched/src/run.rs`:102, :126, :749, `crates/eml_sched/tests/placement.rs`:720, scheduler.md:102, :172, :301 [V: `git grep -n 'ST-[0-9]' -- crates docs ':!docs/plans' ':!crates/eml_heap'`]. Each either goes (the fact is now kernel code: cite 「証明すること」 instead) or is rewritten to cite the new row that covers it.
  4. 「証明すること」 as D-22's SP-3c row (the binding and the counting facts; D-16; the explorer sentence).
- Test changes: new ST-5 tests if any item lacks one.
- Left to the implementer: the split of the position-only verdict steps (D-11).
- Condition: always.
- Completion criteria:
  - G-verus; G-cold; G-sched; G-sanitize; the `requires` review; `<dev> cargo test -p eml_steps trust::` → 0 failed.
  - `grep -n 'ST-7' docs/spec/scheduler.md` → no output; `grep -c 'ST-[1-6]' docs/spec/scheduler.md` → at least 6.
  - `git grep -n -E 'ST-[0-9]' -- crates docs ':!docs/plans' ':!crates/eml_heap' | grep -E 'SeqCst|listed'` → no output (no citation of the old ST-2 meaning survives).
  - `git grep -n -E 'ST-[0-9]' -- crates docs ':!docs/plans' ':!crates/eml_heap'` → every hit outside 「信頼の一覧」 names a row whose D-15 text covers the cited point (review; the list of hits and their rows in the commit message).
  - 「証明すること」 names no `claims::` function yet (G-8).
- Review: Opus, hard. Checkpoint: CP-2 after it.
- Pitfalls: `Own`'s guard: the shell must not release slot 0's lock between `own_counts` and `own_facts`.

### SP-4: P5, P2-core, P3-core

- Purpose: the first claims; P2-core is half of the success condition.
- Targets: `crates/eml_steps/src/{claims.rs (new), proto.rs, lib.rs, trust.rs}`; scheduler.md 「証明すること」.
- Work: LISTS and JOIN (D-13); `claims.rs` with the three statements of D-14; `FILES` gains `claims.rs`; D-22's SP-4 text.
- Test changes: K2-4 (`FILES`).
- Left to the implementer: the proof structure; the claim functions' names (D-14 defaults).
- Condition: always.
- Completion criteria:
  - G-verus; G-cold.
  - `claims.rs` states P2-core's five lines and the after-leave lines that are proved; P3-core; P5; each verifies.
  - The mutations, applied by hand and reverted, each fail verification (recorded in the commit message): the five of the design's slice (`wake_zero_lower` without `require s.woken`; `park_begin` without the `owed` raise; a peer's wake keeping `calm`; `Own` not reading `woken`; `leave_peer` from an awake position without `bye`), the four of the gate (`pass` without `require !s0.advancing`; `sleep_exit` straight to the awake position; `rise_self` straight to the awake position; `hold` without `require pre.virt`), and `park_begin` without the list test.
  - `grep -nE 'claims::' docs/spec/scheduler.md` → exactly the three functions.
- Review: Opus, hard. Checkpoint: none.
- Pitfalls: an unproved P3-core does not block P2-core (Appendix B). An unproved after-leave form of lines 3 and 5 is stated, not claimed.

### SP-5a: P1, part 1

- Purpose: the set's membership part of WAIT and POPPED (D-13).
- Targets: `crates/eml_steps/src/proto.rs`.
- Work: the conjuncts and their induction over every transition.
- Test changes: none.
- Left to the implementer: the proof structure.
- Condition: always.
- Completion criteria: G-verus; G-warm (under 2 min, else stop for a redesign of the conjunct).
- Review: Opus, hard. Checkpoint: none.
- Pitfalls: if a conjunct fails only because of an interleaving the locks exclude, take the `busy` fallback (Appendix B) first.

### SP-5b: P1, part 2

- Purpose: GUARD and the claim P1; with it the success condition is met.
- Targets: `crates/eml_steps/src/{proto,claims}.rs`; scheduler.md 「証明すること」.
- Work: GUARD (D-13); `claims::no_listed_job_is_stranded`; D-22's SP-5b text.
- Test changes: none.
- Left to the implementer: the proof structure.
- Condition: always.
- Completion criteria:
  - G-verus; G-warm; G-cold.
  - The claim verifies; `<dev> cargo test --workspace -q` → 0 failed (no test meets the `Listed` answer).
  - The mutation "the publish without its probe" (the exec `publish` answering `Done` without the `waiting` load) fails verification of P1 (recorded).
- Review: Opus, hard. Checkpoint: CP-3 after it.
- Pitfalls: P1 for the main worker's list rests on GUARD alone (the main worker is exempt from the list test); the sketch is [I].

### SP-6: The world: P2-full, P3-world

- Purpose: the environment model and its claims.
- Targets: `crates/eml_steps/src/{world.rs (new), claims.rs, lib.rs, trust.rs}`; scheduler.md 「証明すること」「信頼の一覧」 (ST-4, ST-6 wording if sharpened); architecture.md 「`eml_steps`の内部」 (`world.rs`, G-7).
- Work: `world.rs` (registry facts, mail, `NOTICE`, stop bits, the clock as environment steps, each citing its ST row; the lemma `stop_after_leave`); P2-full and P3-world (D-14).
- Test changes: K2-4 (`FILES`).
- Left to the implementer: the shape of the world model.
- Condition: always.
- Completion criteria: G-verus; G-cold; each environment transition's comment names one ST row and each of ST-1..ST-6 is cited at least once (review, G-7); the two claims verify and 「証明すること」 names them.
- Review: Opus, hard. Checkpoint: none.
- Pitfalls: G-4: world claims must survive a `wake`/`send` at any time.

### SP-7: P4

- Purpose: explorer (3) for every N.
- Targets: `crates/eml_steps/src/{world,proto,claims}.rs`; scheduler.md 「証明すること」.
- Work: the "reason for `Wait`" ghost (designed here; S2-3 of 10); P4.
- Test changes: none.
- Left to the implementer: the ghost's design.
- Condition: always (P4 is a goal: Appendix B).
- Completion criteria: G-verus; G-cold; the claim verifies and 「証明すること」 names it.
- Review: Opus, hard. Checkpoint: none.

### SP-8: The explorer and the documents

- Purpose: the explorer becomes the progress check; the documents describe the proved state.
- Targets: `crates/eml_steps/tests/explore.rs`; `.github/workflows/ci.yml` (job `explore`: the `matrix.partition` and the job name `explore (${{ matrix.partition }}/2)`, ci.yml:138-164); testing.md 「CI」 (:859), 「`eml_steps`の検証」, 「`eml_sched`のテスト」; `docs/future/verification.md` 「スケジューラの決めること」.
- Work:
  1. K1 (Appendix A), only if its condition holds.
  2. CI: the job `explore` runs unpartitioned (drop the partition matrix and the `--partition` argument; the job name loses `(…/2)`), whether one or three `exhaustive_` rows remain [I: a partition with no test fails nextest's default no-tests check]. If K1 is not applied (its condition fails), CI is unchanged. ci.yml's header comment only points to testing.md 「CI」 and stays.
  3. D-22's SP-8 texts (in the fallback: Appendix B's documents).
- Test changes: Kind 1: K1 (conditional).
- Left to the implementer: none.
- Condition: always; the deletions only under K1's condition.
- Completion criteria:
  - With all of K1 applied: `<dev> cargo nextest run -p eml_steps --release --run-ignored only -E 'test(/^explore::exhaustive_/)'` → exactly 1 test run, passed; `grep -c '^fn exhaustive_\|^fn long_' crates/eml_steps/tests/explore.rs` → `2` (`exhaustive_the_end_stays_reachable`, `long_the_main_worker_keeps_progress`).
  - With K1 applied except the two `exhaustive_a_worker_stops_with_a_listed_job_*` rows: the same nextest command → exactly 3 tests run, passed; the same `grep -c` → `4`.
  - With K1 not applied: the same nextest command → 21 tests run, passed; the `grep -c` → `23` (unchanged).
  - `grep -n 'partition' .github/workflows/ci.yml` → no output if K1 was applied.
  - `<dev> cargo nextest run -p eml_cli --test integration -E 'test(citations::)'` → 0 failed.
- Review: Opus. Checkpoint: CP-4 after it.

### SP-9: `Close sched-proofs`

- Purpose: close the stage.
- Targets: `docs/future/roadmap.md`; this file and `docs/plans/2026-11-17-sched-proofs/` (deleted); `docs/implementation/status.md`, `docs/overview.md`, `docs/README.md` only if they name the explorer as the protocol's proof.
- Work: roadmap per D-22 and Appendix B; check that no decision of this plan lives only here; `git rm -r docs/plans/2026-11-17-sched-proofs.md docs/plans/2026-11-17-sched-proofs`. No bench remeasure (6). The commit message: what moved where, the test changes by kind with reasons, the frozen-crate rows, the verification times.
- Test changes: none.
- Left to the implementer: none.
- Condition: always.
- Completion criteria:
  - The overall verification of 9.
  - `command ls docs/plans | grep -c 'sched-proofs'` → `0`.
- Review: Sonnet. Checkpoint: none.

## 8. Execution order and checkpoints

Linear: SP-1, SP-D, SP-D2, CP-1, SP-2, SP-U, SP-3a, SP-3b-1, SP-3b-2, SP-3c, CP-2, SP-4, SP-5a, SP-5b, CP-3, SP-6, SP-7, SP-8, CP-4, SP-9. Nothing in parallel.

| Checkpoint | After | Condition before the next unit |
|---|---|---|
| CP-1 | SP-D2 | CI green on all jobs for the SP-D2 commit. CI runs on a branch only through `workflow_dispatch` (ci.yml:3-7: `push` on `main`, `pull_request`, `workflow_dispatch`), so the procedure (CP procedure below) dispatches it |
| CP-2 | SP-3c | A fresh Fable soundness review of the binding (`git diff e322d411..HEAD -- crates/eml_steps crates/eml_sched docs/spec`): G-1..G-16 against the code; D-11 against `proto.rs`, `board.rs`, `slot.rs`, `set.rs`; the SAFETY text of every `unsafe` the stage added or touched in `eml_sched`; no `assume`/`external_body`/`admit`; 「信頼の一覧」 against D-15. Accepted findings are fixed in one added commit before SP-4, confirmed by the reviewer |
| CP-3 | SP-5b | A fresh Fable review of the proofs and the claims against scheduler.md 「証明すること」: each `claims::` statement says what 「証明すること」 says; no vacuous hypothesis (each claim's premise is reachable: a witness state or a run-time test); G-4's stability; the after-leave forms. Accepted findings fixed in one added commit before SP-6 |
| CP-4 | SP-8 | CI green on all jobs for the SP-8 commit, by the CP procedure |

CP procedure (CP-1, CP-4; pushing the branch is allowed here, execution decision 5), one command at a time:
1. `git push -u origin plan/sched-proofs` (later: `git push`).
2. `gh workflow run ci.yml --ref plan/sched-proofs`.
3. `gh run list --branch plan/sched-proofs --workflow ci.yml --limit 1 --json databaseId,headSha,status` → `headSha` equals `git rev-parse HEAD` (repeat until the dispatched run appears).
4. `gh run watch <databaseId> --exit-status` → exit 0.
5. `gh run list --branch plan/sched-proofs --workflow ci.yml --limit 1 --json conclusion -q '.[0].conclusion'` → `success`.
A red job: read its log (`gh run view <databaseId> --log-failed`); a timing flake on a slow runner may get a larger allowance once it is confirmed to be timing; anything else is fixed in an added commit and the procedure is repeated.

Checkpoint record (filled in the commit after each checkpoint; CP-4's in SP-9's commit message):

| Checkpoint | Result |
|---|---|
| CP-1 | |
| CP-2 (findings and verdicts) | |
| CP-3 (findings and verdicts) | |
| CP-4 | |

## 9. Verification

- Baseline (SP-1, on e322d411): G-std passes; cold `cargo verus verify -p eml_steps` → `55 verified, 0 errors`; the test counts recorded.
- Overall (SP-9, on the Close commit):
  - G-std, G-verus, G-cold → pass.
  - `<dev> cargo nextest run` → 0 failed.
  - `<dev> cargo nextest run -p eml_steps --release --run-ignored only -E 'test(/^explore::exhaustive_/)'` → 0 failed.
  - `grep -n 'claims::' docs/spec/scheduler.md` → exactly the proved claims (G-8); `grep -rnE 'assume|external_body|admit' crates/eml_steps/src --include=*.rs | grep -v src/trust.rs` → no output.
  - CI green on all jobs (CP-4's run or a run of the Close commit).
- Manual checks by the user: none expected. The measurements (SP-2's cost gate, the verification times) are recorded by the implementer.

## 10. Risks and unresolved items

| ID | Item | Impact | How / when resolved | Default if unresolved |
|---|---|---|---|---|
| A-1 | No pool job that runs inside the held wait needs a worker other than worker 0 [I]. A worker that rises after the un-held wait, submits a job and parks again before the hold reads `running` leaves a job that runs inside the held wait; the window exists at the base for the main worker, the gate extends it to a peer woken from outside | SP-D2 | a deadlock at the gate in a virtual-clock test would show it | no change; if met: `hold` also refuses while worker 0's driver has a job it has not run (a further SP-D) |
| A-2 | The binding scales from the slice (28 transitions) to the full table [I] | SP-3a..SP-3c | the units | a unit splits; the commit limit grows |
| A-3 | The one-call publish verifies in the full machine as `Park` does in the slice [I] | SP-3b-2 | SP-3b-2 | stop; the user chooses two calls (+4.5 %) or the fallback; unreachable: stop and wait |
| A-4 | `drain` is performed only at positions that are not a doomed shape, and needs no position [I] | SP-3a, SP-5b | GUARD's proof | `drain` takes the worker's position (not on the fork path) |
| A-5 | `take_own`, `take_detached` need no position in the full invariant [I] | SP-3b-2, SP-5b | GUARD's proof | `take_own` takes a position: one more position call on a join, so the fork path makes two position calls, the measured 4-swap row (+4.5 %; the +7.2 % row was three separate calls: push, probe, `take_own`); stop, the user decides; unreachable: stop and wait |
| A-6 | `join_wait` needs no position (JOIN without a `Join` position) [I] | SP-3b-2, SP-4 | JOIN's proof | `join_wait` takes the position (only on a stolen join) |
| A-7 | The loop never parks a taker with a listed job (the list test never fires) [I; the flag sites, the `unjoined` check and the two `Park` callers read; I-5 probe: never fired in the workspace] | SP-3b-2 | the workspace run | Appendix B's loop-fact row |
| A-8 | A run whose main worker publishes has at least one taker [I] | SP-5b | the proof | P1 keeps the hypothesis "the run has a taker" (already in its wording) |
| A-9 | The main worker's park positions: S2's `Main*` twins; each twin of a resting position is resting | SP-3a | SP-3a | the twins |
| A-10 | Verus and `#[repr(align(..))]` on a per-worker struct not tried | SP-2 | SP-2 | one `Box` per worker |
| A-11 | The emulation bounds the real kernel calls [I] | SP-2 | the cost gate | the gate decides |
| A-12 | A peer or the main worker never waits in a driver on the virtual clock (ST-4) [V: `io_worker` is 0 there, run.rs:288-293; I that `default_wait` then waits on the Condvar] | SP-6 | P3-world | P3-world cannot be stated: a goal unproved |
| A-13 | A peer woken by stop bits during the hold only leaves [I] | SP-6 | P3-world | covered by the gate (it rests until it leaves) |
| Q-1 | The cost gate misses 2 % | SP-2 | the user at SP-2 | stop and wait for the user's choice between accepting the miss and the fallback (execution decision 6); no default is applied |
| Q-2 | P1's SMT cost (the quantified witness conjuncts) | SP-5a, SP-5b | G-warm's 2-minute alarm | stop for a redesign of the conjunct |
| Q-3 | P4's "reason for `Wait`" ghost is not designed (S2-3) | SP-7 | SP-7 | P4 a goal (Appendix B) |
| Q-4 | `Left` workers' residue in `sleepers`/`searching` may make a probe skip a needed wake after a leave (S2-2) | none | outside P1 (it excludes Left) | no action; the run is stopping |
| Q-5 | The Fable advisor is unavailable at CP-2/CP-3 or for a further SP-D | the next unit | the user | the next unit waits |
| Q-6 | `#[verifier::type_invariant]` on `&mut self` sections (S1-2) | SP-2 | the slice uses it on `Board` and closed `wf` on `Slot` [V] | as the slice |
| Q-7 | `eml_io` wakers "remember a ring" not read (S1-3) | SP-3a | SP-3a reads the three backends | ST-2 trusts it; a test if none pins it |
| Q-8 | 01-design's `LeaveRunning` is stale text (S1-8) | none | - | no action |

## Appendix A: Test-change ledger

Base e322d411. Kinds: K1 pass/fail (listed one by one); K2 expected values (a scope); K3 mechanical; new = a new test.

K1 (SP-8 only; condition: P1, P2-core, P4 and P5 proved in the wording of D-14, with P2-core and P4 holding after a leave; reason: each row runs depth-first and asserts only (1)-(5), which the claims now prove for every N; the progress rows stay). In `crates/eml_steps/tests/explore.rs`:
- K1-1..K1-20: `exhaustive_the_relay_wakes_every_worker_virtual`, `exhaustive_the_relay_wakes_every_worker_real`, `exhaustive_an_inbox_finds_nothing_virtual`, `exhaustive_an_inbox_finds_nothing_real`, `exhaustive_three_workers_three_publishes_virtual`, `exhaustive_three_workers_three_publishes_real`, `exhaustive_a_worker_stops_with_a_listed_job_virtual`, `exhaustive_a_worker_stops_with_a_listed_job_real`, `exhaustive_the_main_worker_publishes_virtual_join_first`, `exhaustive_the_main_worker_publishes_virtual_cell_first`, `exhaustive_the_main_worker_publishes_real_join_first`, `exhaustive_the_main_worker_publishes_real_cell_first`, `exhaustive_two_workers_every_source_virtual`, `exhaustive_two_workers_every_source_real`, `exhaustive_three_workers_every_source_virtual_join_first`, `exhaustive_three_workers_every_source_virtual_cell_first`, `exhaustive_three_workers_every_source_real_join_first`, `exhaustive_three_workers_every_source_real_cell_first`, `exhaustive_the_main_worker_with_every_source_virtual`, `exhaustive_the_main_worker_with_every_source_real`.
- K1-21: `long_three_workers_three_publishes_look`.
- The two `exhaustive_a_worker_stops_with_a_listed_job_*` rows are deleted only if P2-core lines 3 and 5 and P4 are proved in their after-leave form; otherwise they stay.
- Kept: every ordinary test, the four mutation tests, `exhaustive_the_end_stays_reachable`, `long_the_main_worker_keeps_progress`. If P4 is not proved, no row is deleted.

K2 (scope):
- K2-1 (SP-2) `crates/eml_sched/tests/*.rs` label traces and hook points:
  - traces that contain `Label::Idle(Idle::Probe)` lose it: `claims::a_publish_between_scan_and_sleep_wakes` (claims.rs:411-420), `claims::a_take_before_sleep_passes_the_wake_on` (claims.rs:494-501);
  - `claims::the_verdict_waits_for_a_listed_job`: its hook at worker 1's first `Label::Idle(Idle::Probe)` (claims.rs:590) moves to worker 1's first effect announced after `Push` (`PassOn` or `Work`); its assertions stay;
  - traces of a worker other than worker 0 on the virtual clock (the tests' default) gain `Label::Idle(Idle::Gate)` right after `Label::Idle(Idle::Sleep)`: e.g. `claims::a_notice_woken_worker_wakes_nobody` (claims.rs:63-79), `claims::a_searcher_that_gives_up_rescans` (claims.rs:558-563), and every other such trace in `crates/eml_sched/tests` (the implementer lists them in the commit message); worker 0's traces (e.g. hooks.rs:205-230) do not change.
  - Reason: `Probe` is no longer an effect (the publish probes inside `Push`); `Gate` is a new effect (D-20).
- K2-2 (SP-2) `crates/eml_steps/tests/explore.rs`: every pinned state count (ordinary rows, `the_labels_are_the_kernel_alphabet`'s `counts`, `a_dropped_probe_is_found`'s `shipped.states`, the exhaustive and long rows' recorded counts in testing.md), `in_flight`'s set, `without_probe` restated as the shell answering `probe = false` to the push (still fails with (1)). Reason: the model follows `idle::step` (D-21).
- K2-3 (SP-2) `crates/eml_sched/tests/placement.rs`, `tests/layers.rs`: which module may name which `eml_steps` item (`board`, `slot`, `set` only in `run.rs`); the new pin that every public function of `board.rs`, `slot.rs`, `set.rs` is called from `crates/eml_sched/src`; `crates/eml_sched/tests/trust.rs` if a row name it reads changes. Reason: D-19.
- K2-4 (SP-2, SP-3a, SP-4, SP-6) `crates/eml_steps/src/trust.rs` `FILES` gains `board.rs`, `slot.rs`, `set.rs`, `proto.rs`, `claims.rs`, `world.rs`. Reason: every source file is listed.
- No existing expected value changes in SP-D or SP-D2 [V].

K3:
- K3-1 (SP-2..SP-3c) call-site renames in `crates/eml_sched` tests and unit tests (`Run::new`, `Run::separate` callers at core.rs:793, hosting.rs:154, idle.rs:635, monitor.rs:102, run.rs:1133, :1167, sequence.rs:743-744; the run.rs unit tests); unit tests of moved functions follow their function.
- K3-2 (SP-2) `crates/eml_steps/tests/main.rs` declares `kernel`.

New tests: SP-D `clock::a_scheduled_signal_fills_before_another_workers_timer_of_the_same_millisecond`; SP-D2 `clock::a_peer_woken_in_the_advance_waits_for_the_collect`; SP-2 `crates/eml_steps/tests/kernel.rs`; SP-3a the `leave` misuse test and possibly an `eml_io` waker test; SP-3b-2 the list-test kernel test; SP-3c ST-5 tests if needed.

## Appendix B: Fallback rules

- The cost gate (SP-2) misses, or the one-call publish does not verify (SP-3b-2): the unit stops; the user chooses; if the user cannot be reached, the unit waits (no default). Options: accept the miss; push and probe as two calls (+4.5 %); a `Hand` per worker with ST-7 (zero cost). If the `Hand` is taken, in the same unit, by a plan amendment: `proto.rs` is unchanged; `Hand` holds the worker's `hands` token and is owned by `WorkerCore`; G-5 regains its exception ("the single permitted exception is 'same `Board`' for functions that take a `Hand` and a `Slot`: `requires old(self).run() == old(slot).run()`; it is ST-7 and a residual the user sees"); G-15 is suspended for those functions; ST-7 is written in SP-3c ("a `Hand` is used only with the slots of the `Board` that made it"), with the executable pin in `crates/eml_sched/tests/placement.rs`: (1) `Board::new` occurs exactly once in `crates/eml_sched/src`, in `run.rs`; (2) each Hand-with-Slot kernel function name (a table in the test, checked against the kernel files by the G-9 test) occurs only in `run.rs`; (3) in `run.rs` each such call's slot argument is an expression on `self.slots[`.
- A conjunct fails because of an interleaving the locks exclude: add `busy: bool` to `SlotG`, raised by the first transition of a multi-step section (`park_begin`, `own_running`) and lowered by its last; every other transition on that slot gets `require !s.busy`; `Slot::wf` states `!busy`, so `Slot::wake`/`Slot::send` discharge it from `wf` (G-5 kept; G-4's "no enabling condition" then reads "nothing a well-formed slot does not satisfy"; a plan amendment).
- The list test fires in tests (A-7): the loop-fact row instead of the test: no test in `Park`; ST-1 gains "the loop never parks a taker with a job in its own list"; P1 is conditional on it.
- A protocol defect found by a proof unit: stop, Fable consult, a further SP-D, then resume.
- Success condition: P1 and P2-core. P2-core gets SP-4 and one added unit; P1 gets SP-5a, SP-5b and one added unit. If either is unproved: SP-2..SP-3c stay; no incomplete proof lands; the explorer and its CI rows stay whole (no K1); the Close returns the item to roadmap 「その後の項目」 with the obstacle. A proved P2-core (with P5, P3-core) stays when P1 fails only if the user accepts it at the Close; otherwise SP-4's claims are removed in the Close commit. Documents in that fallback: 「証明すること」 says the code refines the machine and the counters are exact, and that (1)-(5) are checked by the explorer for up to three takers only; 「信頼の一覧」 keeps ST-1..ST-6 and adds one row: the explorer's hand model of the shell stands in for the unproved claims; testing.md keeps the explorer text.
- P3-core (if not proved in SP-4), P2-full, P3-world, P4 are goals. Each unproved after its unit plus one added unit is a roadmap item at the Close; an unproved P3-core does not block P2-core in SP-4. 「証明すること」 says in one sentence that `Deadlock`'s source condition (P2-full), the clock (P3-core, P3-world) or (3) (P4) rests on the explorer and the tests. An unproved P4 keeps every explorer row.

## Appendix C: Settled in planning (do not relitigate)

- C-1 P2-core is anchored at `Own`'s read of `running`, with "no peer left the sleeping form since this pass's `Count`" (three history fields), because a `send` between `Own`'s reads is allowed (G-4).
- C-2 The machine follows the code: `send` sets `woken` only when it ends a sleep.
- C-3 The multi-transition calls are G-3's list; `WakeZero`'s order is proved.
- C-4 A peer leaves by `bye` (wake worker 0) then `leave`; a leave without `bye` is misuse; `Left` remembers the residue.
- The list test (C-5, as worded by the user's P-11): `Park` tests a taker's own list and answers misuse; OWN is a core invariant for takers; the main worker is exempt and its list is P1's publish argument. Proving the loop facts instead was rejected: join jobs are a property of generated code. "Answer not quiet" was rejected: a list of join jobs would spin.
- C-6 P2-core (SP-4) before P1 (SP-5a/b).
- C-7, C-8 superseded by the clock gate (D-4): "the hold" has one meaning in every seat; the U4 outcome is a defect, fixed.
- C-9 No label for kernel calls that are not effects; `Gate` is an effect; `Probe` stops being one.
- C-10 superseded: no `Hand`; positions on the `Board` (D-19); "same `Board`" is impossible at the vstd pin by every candidate tried (a `PPtr` address, a tracked proof matched by address, `Arc::ptr_eq`, a global id allocator, an id in an atomic, a lifetime brand, kernel-owned locks).
- C-11 G-4 reads "partitioned on slot t's own `sleeping`".
- U5: a defect, fixed by SP-D. U4: a defect, fixed by SP-D2 (io.md:135 and tasks.md:174 then hold). U6: not a defect; ST-6's wording admits a poke only while `holds` is true.
- I-1: G-2 and G-3 as worded in 5.1. I-2: the gate is interpreted in `idle::sleep` and `idle::main_woke`; all three callers of `awake` pass it. I-5: worker 0 in the merged seat parks only from the loop's `Idle` and takes its own cell jobs back first; only the separate main worker skips `Detached`, which is why only it is exempt [V: probe never fired].

## Appendix D: Build notes [V: the prototypes]

- Add `'cfg(verus_keep_ghost_body)'` to `check-cfg` in `crates/eml_steps/Cargo.toml`; ghost-only fields need `#[allow(dead_code)]` with a reason; `use vstd::cell::CellId` needs `#[allow(unused_imports)]` for the plain build.
- A map-sharded token is consumed and returned by a transition: hold it as `Tracked<Option<_>>` (`tracked_take`). `vstd::modes::tracked_swap` moves the ghost state out in a `swap`.
- At this vstd `Set`/`Map` are finite (`Set::new` returns `Option`; `ISet`/`IMap` are the infinite ones); the map lemma group is `vstd::map::group_map_lemmas`.
- Name the machine in snake case; a machine field cannot be named `main`; do not name parameters `old` or `new`; transition arguments follow the field order of the machine.
- Write one conjunct per quantified loop invariant (`forall k. range ==> #[trigger] m.dom().contains(k)` and `forall k. range ==> m[k] == v` separately).
- A ghost local defined before a loop must be restated in the loop's invariant.
- Derived `PartialEq` has no spec: use `matches!` or an exec `same` with `ensures r == (self == o)`; `#[derive(Clone, Copy)]` on an exec enum inside `verus!` works with `PCell::read`.
- A public `ensures` cannot name a field of an opaque type: add a closed spec function.
- A transition that changes two map entries (a slot and another worker's hand) needs the sum lemma twice through an intermediate state.
- The `at[k]` invariant: `invariant on at with (inst, seats) forall |i: int| where (0 <= i < self.at@.len()) specifically (self.at@[i]) is (v: bool, g: Option<(proto::hands, PointsTo<At>)>) { .. }`.
- A `&mut self` method called inside another needs an `ensures` that the slot is the same.
- Errors after the first under `--multiple-errors` are unreliable; changing only a file's mtime does not re-verify.
- Verus cannot see through closures passed to `Option::map`; use `match`.
