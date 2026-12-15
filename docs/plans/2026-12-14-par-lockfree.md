# Stage par-lockfree: fork and join on a proved deck ("the deck, the kit and the hand")

- Created: 2026-12-14
- Base: `main` @ `7fbfaf74`
- Status: planned with orchestrated-planning; all decisions are settled, and every open item has a default (section 10). The design was chosen by a Fable judge from three independent redesigns, then reviewed adversarially, ruled on twice more, checked for conformance twice, and re-examined by a fresh Fable planner, whose work stopped part way at a usage limit, then by an Opus planner, and then by the Fable planner again, which checked the Opus edits and ruled on what they left open (execution flow, gates, test lists, health; their changes are in the appendix at the end). After Start, CP-1's Fable rulings changed the machine and these texts; T-0's criteria were rerun on the changed machine (appendix).
- Source: the roadmap item `par-lockfree` (`docs/future/roadmap.md:37`). Its line: the run part of `pfib 30` at N = 1 with cutoff 2 falls at least 10%, or the stage closes without implementation. The roadmap also requires the design to settle first how a lock-free procedure is proved.
- Appendix: [`2026-12-14-par-lockfree/`](2026-12-14-par-lockfree/). Close deletes it together with this file.
  - **`design.md`.** The design, self-contained and binding. This plan cites it as **DS §n**.
  - **`R-final-vx.rs`.** The Verus experiment that G-0P builds on (30 verified, 0 errors; DS §5.1).
  - **`R-final-vx-fr.rs`.** The experiment for fallback F-R (61 verified; DS Appendix C).
  - **`R-final-proto2-A.rs`.** The proof scaffold: a verified `proto` that already carries a deque (183 verified; DS Appendix D).

  All three counts were rerun in the re-examination on an archive of `7fbfaf74` [V].

Tags: [V] means verified by measurement, a Verus run or reading, with how; [I] means inferred.

Conventions:
- The plan is in English, and so is `design.md`.
- All Japanese written into `docs/` and code comments follows CLAUDE.md. On this machine that means the `natural-japanese` style (no PLaMo): the plain style, with no space between Japanese and Latin text or inline code.
- No stage name, date or plan ID enters `docs/` or code outside `docs/plans/`. Docs and code never cite `docs/plans/`.
- `$DEV` is `/home/arakaki/.cache/eml-tmp/alloc-rc/dev`. It runs a command inside `nix develop` with flakes enabled, and must be run from a directory that holds `flake.nix`. The design writes `<dev>` for it.
- Use `command ls`, not `ls` (here `ls` is eza and can hang). Run the gates' greps as `command grep` (in an agent's shell `grep` is a wrapper that skips ignored files).
- **The branch.** The stage's commits go on `plan/par-lockfree`, made from `main` at T-1. After a pushed commit is amended (CP-1, CP-2), push with `--force-with-lease=plan/par-lockfree:<old-sha>` and wait for CI again. After T-6's CI is green the branch is merged into `main` and deleted locally and on origin.
- **Japanese spacing.** Every committing task checks its own added lines: `git diff -U0 HEAD~1 -- docs crates tests CLAUDE.md | command grep '^+' | command grep -P '[\p{Han}\p{Hiragana}\p{Katakana}] [A-Za-z`]|[A-Za-z`] [\p{Han}\p{Hiragana}\p{Katakana}]'` → prints nothing.
- Run every ad-hoc eml process under `systemd-run --user --scope -q -p MemoryMax=8G timeout 60`, one at a time. A measurement batch runs in one scope (DS §13).

## 1. Goal and success criteria

- **Goal.** A worker's `par` fork and join reach their own pending work without the slot's lock, and nothing becomes less proved, with one stated exception (the last bullet).
  - Every pending fork stays visible to every thief from its offer until its join or its steal.
  - `claims::no_listed_job_is_stranded` keeps its `ensures` text and covers every pending fork and cell job.
  - No row is added to the trust list.
  - Nothing changes in `eml_heap`, `eml_native`, `eml_extern`, the IRs or the ABI.
  - **The exception.** Row 3 of `claims::the_verdict_ends_only_when_quiet` ("every list is empty, also of workers that left the loop") keeps its text and now speaks of cell jobs only. For workers that have not left the loop the forks' half is proved by a new claim, `a_resting_worker_has_no_fork`. For a worker that has left the loop it is no longer a claim: the shell reads those decks at the end of the run. A worker leaves only after END is up, so no verdict that follows decides a run's success (DS §3.3).
- **Success criteria.**
  - G-M's M1 row (DS §6.3): the run part of `bench/pfib.em 30` at N = 1 falls at least 10% against both base copies in every round. The design bar is 20%; F-4 handles a result between the two.
  - Every gate of DS §6 that its unit names passes, and the conformance criteria C-1 to C-27 (DS §11) hold on the final tree.

## 2. Scope

**In scope:**
- **`eml_steps`:** the deck word and its cells, the kit and the hand, the four operations (`offer`, `take`, steal, `settle`), the `proto` changes of DS §3.2, and the `world.rs` and `claims.rs` changes of DS §3.3.
- **`eml_sched`:** the shell, the laying accessor, and the repeat on `Raced`.
- **`eml_runtime`:** `eml_rt_left` in `par.rs`.
- The explorer model and the new tests, with one new UI file (`tests/ui/run/par/flat_loop.em`).
- The spec and implementation docs listed in DS §8.
- At Close: the three roadmap texts of DS §1.8, `docs/implementation/status.md`, and the two places of `CLAUDE.md` that say where a fork's job waits.

**Out of scope:**
- join-help.
- Returning the result through the cell.
- Lock-free cell jobs.
- Any spin, linger or wake rule (C-26). That work goes to the next stage, `par-linger`, which this stage's Close writes into the roadmap.
- Latent forks. They become an 「その後の項目」 entry.

## 3. Background context

- **Today's list.** Each worker's list is `eml_steps::open::Open` (`open.rs:19`). It holds two `VecDeque`s, `joins` and `cells`. It lives in the kernel `Slot`, under that worker's rank-2 `Ranked<Mutex>` (`eml_sched/src/run.rs:129-131`).
- **Today's fork and join.** Per fork, `Slot::publish` and `Slot::take_own` cost 8 locked instructions: 2 mutex pairs plus `swap(at)`, `store(listed)`, `store(at)` and `store(listed)` [V: read].
- **The kernel's atomics.**
  - The kernel already proves atomic steps: the `Board` words are vstd `atomic_ghost`, which is `SeqCst` only, and each transition fires inside its atomic operation.
  - `proto` is a `tokenized_state_machine!` with 64 transitions and 26 invariants [V: `grep -c`; DS §3.2].
  - `world.rs` proves `world::agrees` over every step of `proto`, and `claims.rs` reads both. They match steps by name and arity, so they change with the machine and belong to the proof gate [V: read; DS §3.3].
- **The verification baseline.** `cargo verus verify -p eml_steps` reports 509 verified, 0 errors, in 62 s from a fresh target. The costliest function is `scan_take_inductive`, at 6,351,104 of the 15,000,000 limit [V; DS §5.2].
- **The measured ceiling of this design's family.** A throwaway of the deck with the kit's costs (`rc04`) gave these changes in run part [V; DS §5.3]:

  | Row | Change |
  |---|---|
  | M1 | −23.7 to −24.3% (six rounds) |
  | M2 at N = 2, 4, 8 | −16 to −23% |
  | `pfib_cos` | −16 to −32% |
  | `cnap8`, `cnap`, `scan8`, M3, M4 | at base |

- **Flat `par`.** The flat loop M5 is far slower at N ≥ 2 than at N = 1 on main itself: 78 ms at N = 1, 433 ms at N = 2, 17 s at N = 8. The cost is operating-system sleeps and wakes around a steal, not the deck [V; DS §5.4]. A separate ruling decided that this goes to the stage `par-linger` (DS §1.8), and C-20 to C-26 keep that stage buildable.
- **A measurement trap.** Two byte-identical copies of one binary at paths of different lengths differed by 2 to 5% on some rows. Every comparison is made against two base copies at equal-length paths (DS §13).

## 4. Prerequisites

| Needed | For | How to check | If missing |
|---|---|---|---|
| The dev wrapper | every build and test | `test -x /home/arakaki/.cache/eml-tmp/alloc-rc/dev` → exit 0 | Use `nix develop --extra-experimental-features 'nix-command flakes' -c <cmd>` from the repository |
| Verus (`cargo verus`) in the dev shell | G-0P, G-verus, G-mut | `$DEV verus --version` → prints `Version: 0.2026.12.06.d8ac11a` (`cargo verus` has no `--version`: it exits 2 with its usage) | Stop and report |
| `cargo nextest` | G-explore, G-par | `$DEV cargo nextest --version` → prints a version | Stop and report |
| `objdump` | G-inline | `$DEV objdump --version` → prints a version | Run G-inline from the default devShell; if it is absent there too, stop and report |
| The Miri shell | G-miri | `$DEV .#miri cargo miri --version` → prints a version | Stop and report |
| `valgrind` | T-5's bench scripts | `$DEV valgrind --version` → prints a version | Stop and report |
| 16 GB of free memory | the explorer's `long_` rows | `free -g` → `available` at least 16 | Close other work; run the rows one at a time |
| `systemd-run --user`, `taskset` | every eml run, G-M | `systemd-run --user --scope -q true; echo $?` → 0; `taskset -c 0 true` → exit 0 | Stop and report |
| A quiet machine | G-M | `cat /proc/loadavg` → first field under 2 | Wait. Never measure beside a build or another batch |
| Fable | CP-1, CP-2, and the rulings named in DS §7 | — | Follow memory `fable-limit-fallback`: Opus does non-Fable units; CP-1 and CP-2 wait |

## 5. Decisions

### 5.1 Long-term guidelines (changing these requires re-examination)

If implementation runs into a conflict with any of these, stop and report.

#### D-1: The pending forks live in a proved deck, and nothing is hidden

- **Decision.** Each worker has a deck: one `SeqCst` word `top·2^32 + bottom` and one cell per level (DS §1.2). There are four operations, each one atomic operation and one `proto` transition:

  | Operation | Who | Atomic operation |
  |---|---|---|
  | `offer` | the owner | `fetch_add(1)` |
  | `take` | the owner | `fetch_sub(1)`; the old value decides the result |
  | steal | a thief, in a section of the victim's slot | one compare-and-swap |
  | `settle` | the owner | `fetch_sub(2^32)`, in the section that takes the `Joined` |

  A fork is visible from its `fetch_add` until its join or its steal.
- **Rationale.**
  - It is the only family in which every pending job is covered by a machine-checked claim.
  - It needs no show point, nudge, flush, `Ctx` word or `grows` table.
  - The spec is eight rules (DS §2) with no constant.
- **Rejected alternatives.**
  - **The kept list (K).** Liveness was argued, and it needed six patches, including a flush before every C call.
  - **Latent forks on a clock (B).** A 4.4% tax on every function entry, `Heap::share` at a safepoint, a pinned register, and a hiding residue no claim covers.
  - **A's deque form.** The same speed, with more mechanism: a `busy` bit, a fold, and serial loan keys. It is kept as F-1.
- **Scope of impact.** `eml_steps`, `eml_sched`, `eml_runtime/src/par.rs`.
- **Revisit when.** G-0P fails in a way DS §7 sends to F-3, or M1 falls under 10%.
- **Conformance checks.** C-1 to C-6, C-9, C-11, C-12 (DS §11).
- **Kept in the repository.** docs/spec/scheduler.md 「仕事の一覧」, 「`par`のforkとjoin」 and 「証明すること」, written by T-3.

#### D-2: The kit, the seat and the hand, under Rule K

- **Decision.**
  - A worker's owner-only state is its **kit**: position, held job, depth, `owing`, serial counter and cell handles. The kit rests in its seat behind today's grip.
  - The worker's hand lifts the kit (one `swap`) for a run of forks and joins, and lays it down (one `store`) before any kernel call that names the worker by index.
  - **Rule K:** no public function of `eml_steps` takes two kernel values, and none has a `requires` beyond its value's `wf`.
  - `Board::hand(k)` is an ordinary constructor. `Run` holds no hand, and there is no `issued` flag.
- **Rationale.**
  - A function taking a hand beside a slot cannot be proved to have both from one board: vstd has no run-time identity primitive with a specification [V: Verus rejects it].
  - Under Rule K, a foreign hand cannot reach another worker's state, and no trust row or run-time check is needed.
  - The kit is the smallest verified form: 66 transitions, against 75 for the permanent hand.
- **Rejected alternatives.**
  - **`&mut Hand` beside a slot.** It cannot be proved.
  - **The permanent hand with a shut bit, a carry mark and a tray.** It verifies, but it needs 11 new transitions and a changed claim. It is kept as F-R.
- **Scope of impact.** Every kernel call site in `eml_sched` (DS §9).
- **Revisit when.** U2 finds an index call that must name another worker whose kit can be lifted (F-R).
- **Conformance checks.** C-7, C-17, C-18; G-rule-K.
- **Kept in the repository.** docs/implementation/architecture.md 「`eml_steps`の内部」 (Rule K) and 「`eml_sched`の内部」 (the hand and the two accessors), written by T-3.

#### D-3: No timing mechanism in this stage; later stages stay buildable

- **Decision.** The stage adds no spin, back-off, linger, wake rule, per-worker flag read by generated code, call-site rule, measured constant, or mode that depends on N (C-14, C-26). C-20 to C-25 keep `par-linger` and latent forks buildable on the deck.
- **Rationale.** The flat-`par` cost is sleeps and wakes, which is a separate policy with its own proof gate. Measured on a throwaway: 17 s falls to 0.4 s at N = 8.
- **Kept in the repository.** The roadmap entries of DS §1.8, written by T-6.

### 5.2 Short-to-mid-term design

#### D-10: The proof plan

Follow DS §3. In summary:
- `proto` goes from 64 to 66 transitions: 3 new, 13 changed, 1 deleted and 50 unchanged, each change listed in DS §3.2.
- The invariants go from 26 to 32: 6 new, 6 rewritten with their new text, and 20 carried.
- `drain` now requires depth 0 and nothing owed.
- `world.rs` follows the machine: the changed arities, the three new steps, the level's type. `World` and `agrees` keep their text (DS §3.3).
- `no_listed_job_is_stranded` keeps its `ensures` (C-9). `the_verdict_ends_only_when_quiet` gains one `ensures` row on the decks at t1. Every other claim keeps its statement. Two claims are new: `a_resting_worker_has_no_fork` and `a_worker_without_a_fork_has_no_loan`.

#### D-11: The order of a visit

A visit takes the oldest cell job first, then the oldest fork. This changes the expected value of a few tests (DS §10, kind 2) and deletes one (`open::tests::the_oldest_of_both_lists_is_taken_first`, kind 1).

#### D-12: `Raced`

A failed compare-and-swap answers `Raced`, changes nothing, and is repeated, with no count (C-12, C-24). A scan never parks past a slot whose last visit answered `Raced`: the kernel's scan order refuses it. No test produces a `Raced` on demand, because that needs a hook; DS §10 says how the rule is pinned without one.

#### D-13: The fallbacks are fixed

DS §7 maps each failure to F-1, F-2, F-3, F-4 or F-R, or to stop-and-report. Do not invent another. F-3 is the user's choice between closing the stage without building and K0, a narrower stage defined in DS §7.

#### D-14: Measurement

Follow DS §13:
- two base copies at equal-length paths;
- 21 alternating runs plus 21 `--load-only` runs per round;
- three rounds;
- one scope per batch;
- the `batch.sh` row list.

## 6. Implementation constraints and conventions

- Every unit runs G-std (DS §6.3): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace -q` and `bash nix/crate-graph.sh --check`.
- `eml_steps` keeps `#![forbid(unsafe_code)]` and gains no trusted item. `src/trust.rs` `PATTERNS` stays unchanged (C-8).
- The stage adds or changes no `Ordering` outside `eml_steps`'s vstd atomics (C-3).
- Each unit writes its `docs/spec` text in the same commit as the code it describes (DS §8).
- The test changes follow their kinds in DS §10. Approving this plan is the agreement for kinds 1 and 2: every kind-1 row is listed there and here, and there is no other:
  - `eml_steps` `open::tests::a_join_job_comes_back_by_its_serial`, deleted;
  - `eml_steps` `open::tests::an_older_join_is_not_taken_behind_a_newer_one`, deleted;
  - `eml_steps` `open::tests::the_oldest_of_both_lists_is_taken_first`, deleted;
  - `eml_steps` `open::tests::len_counts_both_lists`, deleted;
  - `eml_sched` `tests/end.rs` `a_joined_notice_at_the_last_pass_is_counted`, deleted (what it pins cannot happen after the stage, and its run would repeat a kept test's: DS §1.4, Item close; DS §10).

  The reasons and the replacements are in DS §10, and the scope of kind 2 is stated there by unit. A test outside those lists that needs a kind-1 or kind-2 change stops the unit until this plan is amended. The only UI expected values that change are the `run` count of `ui::run_counts` (656 to 657, for T-4's new file) and the `par` row of `aot.rs`'s `SCOPE` (26/26 to 27/27, from the same file). If any other UI output, diagnostic, stage dump or `RunStats` snapshot changes, the unit stops.
- Every commit message records its test changes by kind with their reasons (CLAUDE.md, Testing).
- No doc or code comment written by the stage names the stage, a date, the plan, or what the code was before. T-3 and T-6 check it by grep.
- T-3 (U2) is one large commit by necessity. Deleting `Open`'s join half breaks `eml_sched` otherwise. Raise a unit-commit size limit rather than split it (memory `commit-limit-may-grow`).
- Soundness questions that arise in a unit go to a Fable advisor (CLAUDE.md), not to the implementer's judgment.

## 7. Implementation tasks

| ID | Task (DS unit) | Based on | Depends on | Parallelizable |
|---|---|---|---|---|
| T-0 | G-0P, the machine proof; no commit | D-1, D-2, D-10, D-13 | - | no |
| T-1 | `Start par-lockfree` (U0) | - | T-0 | no |
| CP-1 | Fable soundness review | D-1, D-2 | T-1 | no |
| T-2 | `Model the deck in the explorer` (U1) | D-1, D-10 | CP-1 | no |
| T-3 | `Fork and join on the deck` (U2) | D-1, D-2, D-10 to D-14 | T-2 | no |
| CP-2 | Fable soundness review | D-1, D-2 | T-3 | no |
| T-4 | `Test the refusals of the hand and the deck` (U3) | D-2, D-12 | CP-2 | no |
| T-5 | Close measurements | D-14 | T-4 and its green CI | no |
| T-6 | `Close par-lockfree` (U4) | D-3, D-14 | T-5 | no |

Every gate's command is in DS §6. A command written with `<dev>` there is run with `$DEV`, from the repository or the scratch worktree.

### T-0: G-0P, the machine proof (before Start, no commit)

- **Purpose.** Know that the machine with the deck, the world over it and the claims verify within the cost rules before anything is committed.
- **Targets.** A scratch worktree of `7fbfaf74`, with three new modules beside their originals (DS §6.2):
  - `crates/eml_steps/src/proto2.rs`: `proto.rs` with DS §3.2 applied;
  - `crates/eml_steps/src/world2.rs`: `world.rs` over `proto2`, with DS §3.3's changes;
  - `crates/eml_steps/src/claims2.rs`: `claims.rs` over `proto2` and `world2`, with DS §3.3's claims.
- **Work.** As DS §6.2 states. Use `R-final-vx.rs` and `R-final-proto2-A.rs` as the scaffold.
- **Left to the implementer.** How to state the invariants' proofs, within the remedies of docs/implementation/testing.md 「`eml_steps`の検証」. Whether `pop` and `grow` pass `world2.rs`'s dispatches by the default arm or by a group.
- **Condition.** Always. Bound: two sessions and 8 hours of wall-clock (DS §6.2).
- **Completion criteria** (all from DS §6.2):
  - `$DEV cargo verus focus -p eml_steps -- --verify-module proto2 --verify-module world2 --verify-module claims2` → `0 errors` [V: the command form runs on the base: `--verify-module proto` reports 167 verified in 51 s, and two repeated flags are accepted].
  - `$DEV cargo verus verify -p eml_steps -- --time-expanded --output-json > <scratch>/cost.json` → `0 errors`; `python3 nix/verus-cost.py <scratch>/cost.json` → exit 0, and each of the five rows it prints is at or below 12,000,000.
  - `command grep -n 'assume\|admit\|external_body\|rlimit'` over the three files → no `assume`, `admit` or `external_body`, and no `rlimit` above 20.
  - `proto2.rs` has 66 transitions and 32 invariants by DS §3.2's two `grep -c` commands, and the invariants `agree`, `cells`, `stolen`, `owes`, `rests` and `rests1` under those names; `command grep -nE '\bjoins\b'` over the three files → prints nothing.
  - In `claims2.rs`: `no_listed_job_is_stranded`'s `ensures` text is identical to today's; `the_verdict_ends_only_when_quiet` has one added `ensures` row (DS §3.3 item 2) and is otherwise unchanged; every other claim's `requires` and `ensures` are unchanged; `a_resting_worker_has_no_fork` is there as DS §3.3 states it.
  - In `world2.rs`: `World` and `agrees` have today's text.
  - Each of the mutations M-a, M-c, M-g and M-k, applied alone → at least one error.
- **Output.** `proto2.patch`, `world2.patch`, `claims2.patch` and `cost.txt` (DS §6.2). T-1 adds them to the appendix directory.
- **On failure.** DS §7. A failure in `world2.rs` or `claims2.rs` alone is a stop and a Fable ruling, not a fallback.
- **Pitfalls.** The costs of `proto.rs` and `world.rs` can double from unrelated declarations (testing.md). Do not change the design, `World`, `agrees` or a claim's statement inside the gate.

### T-1: `Start par-lockfree` (U0)

- **Purpose.** Commit the plan as the stage's first commit, on the new branch `plan/par-lockfree`.
- **Targets.**
  - `docs/plans/2026-12-14-par-lockfree.md`
  - `docs/plans/2026-12-14-par-lockfree/`: the four files above plus T-0's three patches and `cost.txt`
- **Work.**
  - Commit only these files. The roadmap is not edited at Start: its entry is the existing bullet at `roadmap.md:37`.
  - The commit message records DS §6.1 and T-0's numbers: verified count, time and the top five costs.
- **Left to the implementer.** None.
- **Completion criteria.**
  - `git show --stat --format= HEAD` → only files under `docs/plans/`.
  - `git grep -n 'plans/2026-12-14' -- ':!docs/plans'` → prints nothing. (`docs/plans` alone is named by `CLAUDE.md`, the roadmap and testing.md as a place, so a grep for it always prints.)
  - `$DEV cargo nextest run -p eml_cli --test integration -E 'test(/^citations::/)'` → 0 failed (the citation check skips `docs/plans`).
- **After.** Push the branch and wait for green CI.

### CP-1: Fable soundness review (no commit)

- The subject is DS §8 CP-1: the three patches and DS §1 and §3. The review checks that the proved statements are the intended ones:
  - exactly once;
  - a stolen level is reused only after the settle;
  - Rule K;
  - a fork happens only with the kit lifted and at `Work`;
  - the new claim and the narrowed row of the verdict claim say what DS §3.3 says, and nothing else got narrower.
- The stage does not go on until the review rules. A required change is applied, T-0's affected criteria are rerun, and the result is amended into T-1's appendix before T-2.

### T-2: `Model the deck in the explorer` (U1)

- **Purpose.** Give the explorer the deck model before the switch, so U2's change is checked against it.
- **Targets.** `crates/eml_steps/tests/explore.rs`. docs/implementation/testing.md 「`eml_steps`の検証」: the paragraph on the model's transitions, the table of the four rows' times and peak sizes, and the paragraph at `testing.md:205` where a name or count moves.
- **Work.** As DS §8 U1 and DS §3.5 state. The model keeps driving the shipped `plan::next`, `idle::step`, `verdict::step`, `Sleepers`, and `Open` for cell jobs.
- **Test changes.** Kind 2 only: the explorer's pinned state counts (DS §10, U1).
- **Left to the implementer.** The model's internal data layout.
- **Completion criteria.**
  - G-std.
  - `$DEV cargo nextest run -p eml_steps -j 1` → 0 failed, each `explore::` test under 1 s. testing.md's sentence on the ordinary rows' 500 ms is made true of this tree (DS §6.3, G-explore: one row already takes 0.56 to 0.58 s on the base).
  - `$DEV cargo nextest run -p eml_steps --release --run-ignored only -E 'test(/^explore::exhaustive_/)'` → 0 failed, both together under 120 s.
  - `$DEV cargo test -p eml_steps --release --test integration -- --ignored --test-threads=1 explore::long_` → both pass.
  - Each of the four rows run alone with `--exact` under `/usr/bin/time -v` (DS §6.3, G-explore): each `long_` row within 16 GB and 10 minutes.
  - testing.md's table carries this tree's four times and peak sizes, from those single runs.
- **On failure.** DS §7: a stuck state or a non-progress cycle goes to a Fable ruling before any fix. A `long_` row past its bound is a stop.
- **After.** Push; T-3 does not wait for this CI run, but reads its `explore` job before T-3 commits.

### T-3: `Fork and join on the deck` (U2)

- **Purpose.** The switch.
- **Targets.** The file lists of DS §8 U2, in `eml_steps` (with `world.rs`), `eml_sched` and `eml_runtime/src/par.rs`. The docs listed there.
- **Work.**
  - Implement DS §1, §3 and §9.
  - Apply the test changes of DS §10, kinds 1 to 3, and add U2's new tests from DS §10.
  - Write the docs DS §8 U2 lists in the same commit.
  - Before committing, run G-M and G-lift (DS §6.3) on the real build. Base copies are built from `7fbfaf74`. The G-lift counter is a throwaway edit that is not committed.
- **Left to the implementer.** Q-1 to Q-6 (section 10, with their defaults). The names of the two accessors.
- **Completion criteria.** Every gate DS §8 U2 lists, with the commands of DS §6.3:
  - G-std
  - G-verus: `0 errors`; `real` under 5 minutes from an empty `CARGO_TARGET_DIR`; `verus-cost.py` exit 0; no warning and no trigger note; `verusfmt --verus-only --check` exit 0; `PATTERNS` unchanged
  - G-mut: M-a, M-c, M-g, M-k, M-d, M-e, M-f, M-l
  - G-rule-K
  - G-explore, with its two `long_` rows
  - G-par
  - G-names
  - G-inline
  - G-miri
  - G-aot
  - G-M: M1 falls at least 10% in every round against both copies, with the other rows as DS §6.3's table
  - G-lift: under 1,000 lifts on `pfib 30` at N = 1
  - `git diff HEAD~1 -- docs crates ':!docs/plans' | command grep '^+' | command grep -n 'par-lockfree\|docs/plans\|2026-12'` → prints nothing.

  The commit message records the cost table, every G-M number, the lift count, and the test changes by kind.
- **Stop rules.** DS §7:
  - M1 under 20% → F-4. Stop before the commit; the user decides.
  - M5 at N = 2 misses → C-26. Stop before the commit; the user decides.
  - An index call that F-R names → stop and report the site.
  - A test outside DS §10's lists needs a kind-1 or kind-2 change → stop; the plan is amended first.
  - G-miri reports undefined behaviour or a data race → stop; a Fable advisor rules before any fix.
- **Pitfalls.**
  - DS §9 lists the five sites that reach `Run` outside `core.run()` (the fifth is `Run`'s drop, which calls `Board::retire`). The Leave step's `leave` in `sequence.rs` and the collect's `take_notices` in `core.rs` need an explicit lay.
  - The `drain` requirement rests on notices being taken only between items. If a collect runs inside an item with a fork pending, the kernel answers `Misuse`; stop and report. The last pass after a cut is the expected exception and is harmless (DS §1.4, Notices).
  - Cloned `Arc<Run>` handles in `idle.rs` must not run an item, job or fork while held.
  - `Board::pending` reads the whole word, so the item close now also finds a stolen fork that was never joined. For that reason three tests of `eml_sched` change (two get a new expected stop and a new name; `a_late_joined_notice_does_not_fail_an_exit` gets a script that exits as real code does) and one is deleted (DS §10). The three `Joined` arms of the shell stay as they are (C-27). The spec keeps the sentences on what the arms do and changes `scheduler.md:151`, `:153` and `:373` as DS §8 U2 says. One more test that changes this way is outside the list: stop.
  - G-rule-K's greps read comments too.
- **After.** Push and wait for green CI. CP-2 can start meanwhile.

### CP-2: Fable soundness review (no commit)

- The subject is the same as CP-1's, applied to T-3's `eml_steps` diff.
- The review also checks DS §9's table against T-3's `eml_sched`, and decides whether F-R is reachable.
- It reads `idle::scan` and `idle::foreign` against C-12 and C-24 (DS §10, "How `Raced` is tested").
- It confirms the expected values of the three tests that DS §1.4 (Item close) changes (DS §10), which are marked [I] there, and that the three `Joined` arms are unchanged (C-27). It does not decide which tests stay: DS §10 has settled that.
- A required change is amended into T-3; T-3's affected gates are rerun, the branch is pushed with `--force-with-lease`, and CI is awaited again.

### T-4: `Test the refusals of the hand and the deck` (U3)

- **Purpose.** Pin the refusals that make Rule K and D-12 hold at run time.
- **Targets.** `eml_steps` `tests/kernel.rs`; `eml_sched` tests; `tests/ui/run/par/flat_loop.em` with its snapshot; the snapshot of `ui::run_counts`; the paragraph of testing.md that lists what these tests pin.
- **Work.** Add the U3 tests named in DS §10:
  - `eml_steps` `kernel::`:
    - `an_index_call_with_the_kit_lifted_is_misuse`
    - `a_second_hand_for_one_worker_lifts_nothing`
    - `a_hand_of_another_board_does_not_reach_this_board`
    - `a_lifted_hand_refuses_out_of_turn`
    - `a_worker_does_not_rest_with_a_fork_pending`
    - `a_scan_does_not_end_or_park_past_a_slot_without_an_answer` (one thread)
    - `a_raced_visit_changes_nothing` (two threads, the shipped kernel only, a fixed count of rounds)
  - `eml_sched`:
    - `a_worker_that_panics_with_forks_pending_ends_the_run`
    - `a_cut_with_forks_pending_keeps_its_cause`
    - `a_fork_past_the_last_level_is_an_internal_error`
  - UI: `tests/ui/run/par/flat_loop.em` (2,000 flat `par`s; prints `6000`).
- **Test changes.** Kind 2: the `run` count of `ui::run_counts`, 656 to 657, and the `par` row of `aot.rs`'s `SCOPE`, 26/26 to 27/27, both from the new `flat_loop.em`. Nothing else.
- **Left to the implementer.** Test-local helpers. No test-only fields or hooks in `src/` (memory `no-hacks-to-keep-tests`).
- **Completion criteria.**
  - G-std.
  - `$DEV cargo nextest run -p eml_steps -p eml_sched -j 1` → 0 failed, every new test listed by name and under 1 s.
  - `$DEV cargo nextest run -p eml_cli --test integration -E 'test(/^ui::run(_workers)?::par$/) | test(=ui::run_counts)'` → 0 failed.
  - G-par's stress command → passes.
  - G-miri → passes, each `eml_sched` row within its budget.
- **After.** Push and wait for green CI. T-5 reads the `aot` job's log of this run.

### T-5: Close measurements (no commit of its own)

- **Purpose.** The numbers the Close writes.
- **Work**, on the tree of T-4's commit, on a quiet machine, in DS §8 U4's order:
  - `bench/run.sh` and `bench/aot.sh`. `bench/heap.sh` and `bench/scripts.sh` are not run: roadmap 「進め方」 step 2 makes their tables due only when `eml_heap`, `eml_lir`, `eml_core_ir`, `std/` or `bench/` changed, and the stage changes none. `bench/run.sh`'s table is not due by that rule either; it is replaced because eight of its rows count the fork path (DS §8 U4, "Which tables"). First check `git diff --stat 7fbfaf74 HEAD -- crates/eml_heap crates/eml_lir crates/eml_core_ir std bench` → empty. If it is not empty, all three tables are due, with the roadmap's resize step: stop and report, since the plan expects no such change.
  - G-M again, against base copies of `7fbfaf74`.
  - The rows of docs/implementation/benchmarks.md 「`par`の計測」 by that section's own method, with `cnap8`, `scan8` and `pfib_cos` from DS §13.
  - The flat loop's whole-process time at N = 1, 2, 4 and 8: the median of 5 runs each, in one scope (DS §1.8). A record, not a gate.
  - The app's size (DS §8 U4): for each of the four targets, the hello-world and `tls_client.em` sizes. x86_64 Linux comes from `aot::link::size` in G-aot's run on this tree. The three other targets come from the `aot` job's logs of T-4's CI run, together with that run's `ubuntu-24.04` pair, which the table's note cites.
- **Completion criteria.**
  - Every script exits 0.
  - G-M passes as in T-3, or the user has decided under F-4 or C-26.
  - The table's sizes are in hand: the hello-world and `tls_client.em` sizes of the four targets and the `ubuntu-24.04` pair.

### T-6: `Close par-lockfree` (U4)

- **Purpose.** Close the stage.
- **Work**, in the order of docs/future/roadmap.md 「進め方」 (DS §8 U4 has the detail of each step):
  1. Read the spec sections T-3 wrote: no stage name, no "now ..., later ...".
  2. docs/implementation/benchmarks.md:
     - Replace the tables of `bench/run.sh` and `bench/aot.sh` in 「今の数値」 (the tables of `bench/heap.sh` and `bench/scripts.sh` keep their commit and their numbers), the table of 「組んだアプリの大きさ」 and the text of 「`par`の計測」 with T-5's numbers, each with its commit.
     - Rewrite the 所見 「`par`のforkの費用」 from the new breakdown.
     - Rewrite the sentence at `benchmarks.md:688` so that it names no stage.
  3. docs/implementation/status.md: the sentences on where a fork's right child waits (`status.md:155`) and where an idle worker takes it from (`status.md:178`).
  4. docs/implementation/architecture.md: read once more.
  5. docs/future/roadmap.md:
     - Delete the `par-lockfree` bullet from 「段の列」.
     - Add the three texts of DS §1.8, in Japanese in the plain style, with every bracketed figure replaced by T-5's. The two 「その後の項目」 entries each carry 「後に回した理由」 and 「見直す条件」 (roadmap 「進め方」).
     - Re-read the 「その後の項目」 entries that cite `par` figures, such as 「joinでの手伝い」, and update a figure the stage moved.
  6. docs/overview.md and docs/README.md, only where a row is no longer true.
  7. `CLAUDE.md`: the invariant "a `par` right child or a `compute` job goes on its worker's open list" and the `eml_steps` row of the crate table.
  8. Delete this plan and its appendix directory.
  9. The commit message, as DS §8 U4 step 9 lists.
- **Completion criteria.**
  - G-std.
  - `git grep -n 'par-lockfree' -- docs crates bench tests CLAUDE.md` → prints nothing.
  - `test ! -e docs/plans/2026-12-14-par-lockfree.md && test ! -e docs/plans/2026-12-14-par-lockfree` → exit 0.
  - Read the `par-linger` bullet and the latent-fork entry of roadmap.md: no figure of DS §1.8 is left in square brackets; each of the four flat-loop times, the M1 range and the flat-loop time at N = 1 is T-5's.
  - The Japanese-spacing check of the conventions → prints nothing.
  - `$DEV cargo nextest run -p eml_cli --test integration -E 'test(/^citations::/)'` → 0 failed.
- **After.** Push, wait for green CI, merge into `main`, delete the branch locally and on origin.

## 8. Execution order

Linear:

T-0 → T-1 → CP-1 → T-2 → T-3 → CP-2 → T-4 → T-5 → T-6

Nothing runs in parallel, except that CP-2 may read while T-3's CI runs:
- G-M and T-5 need a quiet machine.
- Each unit builds on the previous one's tree.

CI on `plan/par-lockfree`:

| After | Wait for green? | Why |
|---|---|---|
| T-1 | yes | the branch and the citation check |
| T-2 | no; read before T-3 commits | the `explore` job on the runner |
| T-3 | yes | every job; again after an amendment from CP-2 |
| T-4 | yes | every job; its `aot` log gives T-5 the app's sizes |
| T-6 | yes | before the merge |

## 9. Verification plan

- **Baseline, before T-0.** On `7fbfaf74`:
  - `$DEV cargo test --workspace -q` → all pass.
  - `$DEV cargo verus verify -p eml_steps` → 509 verified, 0 errors.

  Build the two base copies of DS §13 once, at equal-length paths, and keep them for T-3 and T-5.
- **Overall, after T-6:**
  - G-std.
  - G-verus.
  - `$DEV cargo nextest run --workspace` → 0 failed.
  - `$DEV cargo nextest run -p eml_steps --release --run-ignored only -E 'test(/^explore::exhaustive_/)'` → 0 failed.
  - G-par.
  - CI green on the branch, including the `verus`, `explore`, `stress`, `aot`, `miri`, `miri-runtime`, `tsan` and `asan` jobs.
- **Manual checks by the user.** The decisions F-4, C-26 and F-3, if one is triggered. Nothing else.

## 10. Risks and unresolved items

| ID | Item | Impact | How or when it is resolved | Default if unresolved |
|---|---|---|---|---|
| R-1 | G-0P does not verify within the cost rules | Stage start | T-0, then DS §7 | F-1, F-2 or F-3 as DS §7 maps the failure |
| R-2 | M1 with the real lift and lay falls under 20% (the throwaway gave about 24%) | T-3 | T-3's G-M | F-4: the user decides |
| R-3 | M5 at N = 2 misses its bound (the throwaway gave +2 to +5%; the cost is the join block and the pusher's wake) | T-3 | T-3's G-M | C-26: the user decides; it does not block the Close |
| R-4 | An index call that must name another worker | D-2 | T-3 and CP-2 | F-R (DS Appendix C) |
| R-5 | `drain` is called inside an item with a fork pending | T-3 | T-3 | The kernel answers `Misuse`; stop and report |
| R-6 | `world.rs` or a claim does not verify over the new machine, or its cost doubles | Stage start | T-0, which now covers the three files | Stop; a Fable ruling (DS §7) |
| R-7 | The deck model makes an explorer row too large (the steal is two transitions) | T-2 | T-2's bounds: 120 s for the `exhaustive_` pair; 16 GB and 10 minutes for a `long_` row | Stop; a Fable ruling on the row's bound |
| R-8 | The Miri row with `par::` passes its 120 s budget | T-3, T-4 | G-miri | Split the row as testing.md says |
| Q-1 to Q-6 | Kit moved or borrowed; cell layout; `Option` or uninit cell; growth step; accessor names; the `J` bound | T-3 | The implementer, within DS §12's conditions | DS §12's defaults |

## Appendix: main changes from review (to prevent relitigation)

- **The kept-list design.** It met the line (−30%), but its liveness was argued and each review added a mechanism. A Fable ruling found that `pure` C calls hide jobs (a 2.9x loss). The user asked for a fundamental redesign with proved soundness, and the kept list was dropped.
- **Three independent redesigns** were made: A (a deque in the kernel), B (latent forks on a clock) and C (the deck and the hand). A Fable judge chose C's structure on A's proof base. The reasons are in D-1.
- **The `&mut Hand` form cannot be proved.** The kit was introduced instead. The user asked whether the kit could go. A permanent hand verifies (61 verified), and a Fable ruling still chose the kit as the smaller machine. The permanent hand is F-R.
- **Flat `par`.** A Fable ruling found the cause to be operating-system sleeps and wakes, not the deck. The remedy is a separate stage, `par-linger` (D-3).
- **The conformance checks** fixed F-3 (K0), the M5 rule (C-26), the `Raced` rule (C-12), the `proto` change list, and self-containment.
- **The re-examination before approval** (a fresh Fable planner; Verus and the repository were read and run, nothing was redesigned):
  - `world.rs` and `claims.rs` were outside the proof gate and outside U2's file list, although both are proved over every step of `proto`. G-0P now covers the three files.
  - The verdict claim's row 3 would have narrowed silently. It is now stated, with the new claim `a_resting_worker_has_no_fork` for the part that can be proved (DS §3.3).
  - The last pass after a cut with forks pending is refused by the kernel. It is harmless because the worker's own stop is recorded first; the reasons and the message are in DS §1.4.
  - `Raced` cannot be produced on demand without a hook. It is pinned in three parts: the kernel's scan order on one thread, a two-thread kernel test, and a flat-loop UI file (DS §10).
  - The roadmap texts named `par-lockfree` four times and would have failed T-6's own grep. They now name no closed stage, and their figures of the build are the Close's (DS §1.8).
  - The Close lacked `bench/aot.sh`, the app-size table, `status.md`, `CLAUDE.md` and the 所見 that rests on the mutex figures.
  - Gates that could not run as written were fixed: T-1's `docs/plans` grep, G-verus's target directory, and the missing `verusfmt`, Miri, `aot` and `long_` checks.
  - The test lists were completed by grep (DS §10): one more deletion in `open.rs`, the unit tests of `run.rs`, the source-reading tests, and the explorer's pins in U1.
- **The Opus re-examination after it** (commands run on an archive of `7fbfaf74`; nothing redesigned; the log of each edit is kept outside the repository):
  - `Board::pending` reads the whole word, so the item close now also finds a stolen fork that was never joined. The `Joined` paths that found it before cannot be reached from a fork any more. DS §1.4 says so, and DS §8 and §10 add the spec sentences and the tests it changes.
  - More tests were found by running the lists' greps: `eml_steps`'s `trust::every_machine_step_is_called_by_the_kernel` (its list of kernel files), the concrete new order of `jobs.rs`'s mixed test, and the kind-3 follow-ups in `kernel.rs` and in `eml_sched`'s unit tests. A wrong file list (`scan.rs` and `placement.rs` pin no visit order) was replaced.
  - The terms "worker" and "仕事" in scheduler.md 「用語」, the four borrowed copies of "worker", `status.md:178` and `native.md:779` were added to the docs to write.
  - Gate commands fixed: G-inline's second command missed the measured fork path (the `Fast` instance is folded into `eml_rt_fork`); G-names named a function that does not exist and missed two that do; G-rule-K's grep matches whole words; G-miri covers all three `eml_sched` rows, which all fork; the `long_` and `exhaustive_` rows are timed one by one, as testing.md's table needs; the Verus prerequisite used a flag `cargo verus` does not have.
  - The `bor`-chain entry of DS §1.8 got its 「後に回した理由」 and 「見直す条件」. The app-size step names every value of the table.
- **The Fable check of the Opus edits, and its rulings** (it read the diff of both files against the state before them, and the evidence of each edit that carries a gate or soundness; it ran nothing new):
  - No Opus edit was reversed. Two were corrected: `scheduler.md:373`'s promise is kept and not dropped, and the choice among the four tests is settled here and not left to CP-2.
  - **The item close.** Reading the whole word is right: a fork that was taken and not joined is the same fault as one that was not taken, and it is found one step earlier. The text was not complete in one place: it rested on a reading of `stolen`. The claim `a_worker_without_a_fork_has_no_loan` now states it (DS §3.3), G-0P proves it, and a failure of it leads to F-1, which also undoes these changes (DS §7).
  - **The bench tables.** Only `bench/run.sh`'s and `bench/aot.sh`'s tables and the app sizes are replaced. `bench/heap.sh` and `bench/scripts.sh` are not due and are not run, and no row is resized (T-5).
  - **The four tests.** Two are kept under new names, the exit test keeps its name with a script that exits as real code does, and `a_joined_notice_at_the_last_pass_is_counted` is deleted (kind 1, section 6).
  - **The unreachable `Joined` arms** stay as `Internal`, with their code unchanged (C-27).
  - **`Raced`** is pinned in three parts, in place of the one test an earlier ruling asked for, which needs a hook. What stays uncovered on demand is the shell's repeat after a `Raced`; the flat-loop file and CP-2's reading cover it.
  - **`scheduler.md:373`.** The sentence that a late `Joined` does not fail an exit stays true for every program, by a new reason (DS §1.4), and stays in the spec.
- **CP-1: the Fable soundness review of the G-0P machine** (an Opus review first, then Fable's rulings; T-0's criteria rerun on the ruled files, and T-1's appendix amended):
  - **`owes`** also says `slots[k].want == fork[k].depth`. Without it the deadlock claim would say less than today under the same text, because `world::blocked` reads `want`. The conjunct `inbox == joined.len()` was rejected: it verifies but takes `offer_inductive` above `verus-cost.py`'s limit, and the gap is today's, not this stage's.
  - **`send_joined_sleeping` is deleted** and `send_joined_awake` is renamed `send_joined`. The step cannot fire in any invariant state; `lent_has` now proves the owner is awake, so `Slot::send_joined` has no sleeping branch to leave untested (DS §1.4, §3.2).
  - **The decks at the verdict are proved, not read.** Combining `a_resting_worker_has_no_fork` with the verdict claim outside Verus broke C-9. The machine gains the snapshot `deck1` and the invariant `rests1`, and `the_verdict_ends_only_when_quiet` gains one `ensures` row (DS §3.3 item 2). A left worker's deck stays outside, as announced.
  - **The visit order (cell jobs first) is policy, not a proved statement.** The machine allows either order; tests and the explorer pin it, and U2's 「証明すること」 does not list it.
  - **Text fixes.** DS §3.2 row 3 names the guard the steal really replaces, `stolen` names `once`, and 「deckを伸ばすこと」 joins the position-free steps beside ST-2.
  - The counts became 66 transitions and 32 invariants, and the top cost rose from 7,982,585 to 10,839,945, still under 12,000,000. T-3 should expect to use testing.md's remedies when the kernel files land.
- **CP-2** (a Fable ruling on the Opus review of T-3): `Run::grow`'s mapping is the function `grown`, so T-4 tests the `Full` arm with no hook. `kit_ok` and `Slot::wf` state that an off-deck cell holds `None`. The refused `roam` has a new text. The `Raced` repeat has no stop exit: C-12's MAY stands, and DS §2 rule 5 no longer says otherwise. The plan's history grep excludes `docs/plans`.
