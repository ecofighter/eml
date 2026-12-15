# Stage par-linger: workers do not sleep for waits shorter than a sleep

- Created: 2026-12-15.
- Base: main @ 35a540ad (the merge of `plan/par-lockfree`). Every `file:line` here describes 35a540ad. Tags: [V] verified (how is said), [I] inferred.
- Stage branch: `plan/par-linger`, from 35a540ad. One unit is one commit. Every unit is reviewed (section 4).
- Appendix: `docs/plans/2026-12-15-par-linger/`, committed with this file by `Start par-linger` and deleted by `Close par-linger`:

  | File | What it is |
  |---|---|
  | `U1-join-linger.diff` | L-1, the join linger (`crates/eml_sched`: `fork.rs`, `policy.rs`, `run.rs`, `tests/par.rs`, `tests/placement.rs`) |
  | `U2-kernel.diff` | The kernel edit (`crates/eml_steps`: `idle.rs`, `board.rs`, `proto.rs`, `deck.rs`, `tests/explore.rs`, `tests/kernel.rs`). This exact edit passed Verus |
  | `U3-search-linger.diff` | L-2, the search linger, on top of U1 and U2 (`crates/eml_sched`: `drive.rs`, `idle.rs`, `policy.rs`, `run.rs`, `tests/{par,placement,seat,support}.rs`) |
  | `full.diff` | The three in order, for reference |
  | `gate.sh` | The measurement gate G1-G3 (section 3). Usage: `gate.sh REPO BASE BASE2 CAND CAND0 > raw.txt` |
  | `summary.py` | The gate verdicts from `raw.txt`, with the line as amended (AM-1) |
  | `bench.py` | The alternating measurement: whole, load-only, run part, CPU (rusage sum), voluntary context switches |
  | `forkpath.py` | testing.md's fork-path timing check (`pfib 30 --workers 1`, 21 runs × 3 rounds, alternating). Run from the repo root |
  | `count-patch.py` | The throwaway counting build for Close. Never committed |
  | `programs/*.em` | `m5_flat`, `pfib_cos`, `m3_coarse40`, `m4_unbalanced`, `cnap8`, `scan8` (about 1 GB), `fib38`, `naps`, `sparse`. All type-check on 35a540ad |

- The diffs are the verified reference. The implementer re-applies them with `git apply` and may change only what the unit block allows (mostly the Japanese wording of comments). [V: applying `U1-join-linger.diff`, `U2-kernel.diff` and `U3-search-linger.diff` in that order to a `git archive 35a540ad` export succeeds, and the result equals the export with `full.diff` applied (`diff -r` empty), checked while this plan was written. On a worktree of 35a540ad the three states pass `cargo test -p eml_sched` (after U1) and `cargo test -p eml_sched -p eml_steps` (after U2 and after U3); the final tree passes `cargo fmt --check` and clippy for both crates. The S2 design's tree, which differs from the final tree only in comments and in the flow test of R1, passed `cargo test --workspace -q` (6,230 passed, 0 failed).]
- Machine for every number: x86_64 i7-13700K (8 P + 8 E cores, 24 threads), WSL2 Linux 6.18, 31 GB.

---

## 0. Goal, scope, rulings, and the decisions on one page

### 0.1 Goal

A worker does not sleep for a wait that is likely shorter than a sleep and a wake. There are two lingers:
- **L-1, the join linger.** A join whose right child another worker took spins for a bounded time on its own stop word before it blocks on the condition variable.
- **L-2, the search linger.** A worker that has just run a job it took from another worker enters the idle steps as a searcher. It is counted in `searching` and spins for a bounded time on the decks and open lists of the other workers before it scans.

The line (roadmap 「段の列」, `par-linger`, as amended by AM-1): on `programs/m5_flat.em` (a flat `par` with two constant children, 1,000,000 times), against the build the stage starts from, in each of 3 rounds:
- the run part falls by 60% or more at N = 2, and by 95% or more at N = 4 and at N = 8;
- the voluntary context switches fall by 95% or more at N = 2, 4 and 8;
- the nested rows (`pfib 30`, coarse recursion, the `Std.Par` rows) and `fib 38` at N = 8 are not slower and take no more CPU beyond `max(5%, 2 × floor)`.

The completion conditions are in 7.4.

Self-hosting (roadmap 「最終の目標」): a compiler forks deeply and joins often. The lingers cut the sleep-and-wake pair from short joins and steals without a clock or a lock, and leave programs that never steal unchanged.

### 0.2 Scope

In this stage:
- `crates/eml_sched`: `wait_join` (L-1), the idle steps' entry and L-2, the loop's `Pass.took`, `ShellPoint::Linger`, `Run::{linger_join, work_shown}`, `run::{linger, LINGER, PACE}`, and the meaning of `join_waits`;
- `crates/eml_steps`: the entry `idle::At::Search`, `inc_searching` from `Roam`, and the read `Board::shows_work`, with the explorer mirror and its counts;
- docs/spec (scheduler.md, profile.md, stdlib.md), architecture.md, testing.md, status.md, benchmarks.md, roadmap.md.

Out of this stage:
- `eml_heap`, `eml_runtime`, `eml_native`, `std/`, `bench/`, and any code generation;
- latent forks and the cost that is left at N >= 2 (AM-3);
- join help, lock-free cell jobs;
- a time-based bound (a roadmap entry is added at Close);
- arming L-2 on a carried wake (AM-2; it is the fallback of 3.4 only).

### 0.3 User rulings (2026-12-15)

- **UR-1 (arming).** L-2 arms only after the worker ran a job it took. The carried-wake arm is the fallback if the gate fails (3.4). The spec states the rule (U3). The roadmap's stage text, which also names carried wakes, is deleted at Close; the Close commit message records the departure (6.2 step 9).
- **UR-2 (latent-fork condition).** The latent-fork entry's re-look condition "the flat loop at N = 8 still above 3 × N = 1" is outside this stage's line. Close re-measures, writes the cause into that roadmap entry, and reports to the user before it commits (6.2 step 5).
- **UR-3 (the N = 2 line).** The N = 2 line becomes "the run part falls by at least 60%" (was 70%). N = 4 and N = 8 stay at 95%. A new judged row: the voluntary context switches of the flat loop fall by 95% or more at N = 2, 4 and 8. This amends the roadmap's line and is approved with this plan (AM-1).
- **UR-4 (GF and code placement, ruled during U2).** U2's GF against its parent missed +2.00% by a fraction (+1.6 to +2.2%) while its fork path was the same instructions and it passed against 35a540ad (−1.1%). The user ruled that this passes in substance, and that GF passes under the placement rule of 0.6.
- Approving this plan also approves: AM-1..AM-3 (7.3); the test changes of section 5; pushing `plan/par-linger` and dispatching `ci.yml` on it at CP-2 and CP-3 (4.2).

### 0.4 The design on one page (short-term; may be adjusted only as the unit blocks allow)

| ID | Area | Decision |
|---|---|---|
| D-10 | Kernel shape of L-2 | A new entry `idle::At::Search` beside `Publish`, `Idle` and `MainPark`, whose one step is `Search → (RaisedSearching, IncSearching)`. Everything after it is the existing search path: `Scan`; if it took, `Found → DecSearching → PassOn`; if not, `RaisedSleepers{rescan: true} → Enlist → DecSearching → Scan → Park`. The machine's `inc_searching` accepts a worker at `Roam`, exactly as `inc_sleepers` does for the entry `Idle`. `board.rs`: `entered` gains `v is Roam && entry == Some(idle::At::Search)`; `idle_on`'s `to_idle` matches `Idle | Search`; `wait_count` accepts `IncSearching` with `entry == Some(Search)`; `raise_searching` passes `Some(idle::At::Search)`. `proto.rs`: `inc_searching` requires `h is Roam || (h is Idle && h->Idle_e == IncSearching)`, with `pc` taken from `entry(k, pre.virt, idle::At::Search)` at `Roam`; its inductive proof mirrors `inc_sleepers`. No new transition, no new claim; `set.rs`, `claims.rs`, `trust.rs` untouched. Measured Verus cost: `inc_searching_inductive` 4.16M, largest function unchanged (`offer_inductive` 10.18M), fresh run 1m24s |
| D-11 | The peek | `Board::shows_work(j)` (`deck.rs`): two lock-free loads, the deck word's `top < bottom` (top in the high 32 bits), then `listed != 0`. No transition. `Run::work_shown(k) = worker_bits(k) != 0 || (0..workers).any(|j| j != k && board.shows_work(j))` |
| D-12 | Arming (UR-1) | `perform` (`drive.rs`) writes `pass.took = serial.is_some();` just before its common `run_item`; only the `Foreign` arm and the idle `Took` arm give a serial. `Step::Idle` reads it with `let took = std::mem::take(&mut pass.took);`, placed before the `// SAFETY:` comment (else `trust::every_unsafe_block_has_its_reason` fails). `idle()` starts at `Search` if `took`, else at `Idle`; a local `lingers = took` is consumed by the first `IncSearching` arm. No wake arms a linger |
| D-13 | L-1 | `wait_join`: `ring_hosts`; `at(Shell(JoinWait))`; one section `join_try` (returns the value or a stop if found); `at(Shell(Linger))`; `linger_join(k)`; then `join_wait` (today's sections and block). `join_try` and `join_wait` share `join_found` (one section; `Found::{Value, Stop, Misread}`), and `join_out` records `Misread` as `Internal("a join takes a notice that is not the joined value of its job")` after the lock is dropped. Phase stays `Run`, `joining` stays down while it lingers. `join_waits` counts the calls that blocked, once per call |
| D-14 | Why `join_try` precedes L-1 | The worker's own safepoint lowers `NOTICE` without taking the notice (`eml_runtime/src/services.rs` 189-200 [V by Fable]), so a `Joined` that arrived while the owner ran its left child may have no `NOTICE` left. A linger-first shape let 220-368 of about 15,500 lingers run their full bound with the value already in the inbox, against 4-9 for this shape [V: counting builds, N = 8] |
| D-15 | Bounds | `pub(crate) const LINGER: u32 = 1000;` and `pub(crate) const PACE: u32 = 16;` in `run.rs`, each with its doc comment, after `STOP_BITS` and before the `PANICKED` doc comment. `pub(crate) fn linger(seen) -> bool` makes `LINGER / PACE` (62) reads with `PACE` `spin_loop`s after each read that sees nothing (992 pauses, about 37 µs here). It is the only spin loop in the shell. No `RunConfig` knob, no clock. On other machines a pause is shorter or longer; correctness never depends on it |
| D-16 | One shell point | One `ShellPoint::Linger` for both lingers. The point before it (`Shell(JoinWait)` or `Kernel(Idle(IncSearching))`) tells them apart |
| D-17 | Phases | L-1 runs in phase `Run` (the profiler samples it). L-2 runs in phase `Idle`, which `idle()` sets before its first effect (the profiler records the state, not samples) |
| D-18 | Liveness | A lingerer is in `running` and `searching`, so the verdict waits at most one linger and a fork's probe passes no wake. OS preemption can stretch that by a scheduler quantum; the `Scan` that follows still finds any job pushed meanwhile (rule 3), so a wake can be late, never lost. Stop, exit, cancel, signals and notices all set a bit in the worker's own stop word, which both lingers read first. A lingerer does not look at its I/O driver; its completions wait at most one linger. The main worker never reaches `Step::Idle` and never lingers in L-2 |

Rejected (do not reopen): a `Pc` bit or an `At::Linger` in the kernel; a nondeterministic entry in the explorer; a new transition `enter_search`; a shell hint word for "woken" (it goes stale); peeking without being counted in `searching` (forks wake sleepers at N = 8); linger-first L-1 without `join_try` (D-14); a per-read hook point or a clock in the spin; a `RunConfig` knob.

### 0.5 Lasting rules (conformance criteria)

These outlive the plan. If implementation conflicts with one, stop (4.3). The column "Kept in" names where the rule lives after Close and the unit that writes it.

| # | MUST / MUST NOT | Why | How to check | Kept in |
|---|---|---|---|---|
| C-1 | L-2 MUST arm only from the entry `Search`, and the entry `Search` only after the loop ran a taken item. `Pass.took` is written only by `perform`'s `pass.took = serial.is_some();` and read only by `Step::Idle`'s `take` | idle CPU; UR-1 | `placement::the_search_entry_comes_only_from_the_item_just_run`; the flow test's handed-wake assertion | scheduler.md 「眠りと起こし」 (U3); the test's doc |
| C-2 | MUST NOT add shared state that records woken, took or lingering | stale hints | no new `Atomic*` field in `crates/eml_sched/src` (`git diff 35a540ad -- crates/eml_sched/src \| grep -E '^\+.*Atomic'` prints nothing); `Pass.took` is a plain `bool` | scheduler.md 「眠りと起こし」 rule 1 (exists) and the new paragraph's "no other thread writes that fact" (U3) |
| C-3 | MUST keep the main worker out of L-2 | GUI responsiveness | its entry stays `MainPark`; `drive.rs` never reaches `Step::Idle` for it | scheduler.md 「眠りと起こし」 opening (U3) |
| C-4 | Every linger MUST be bounded by `LINGER / PACE` reads with `PACE` pauses between them, with no clock and no lock | liveness, the verdict | `grep -rn spin_loop crates/eml_sched/src` finds only `run::linger`; `run::tests::a_linger_reads_until_it_sees_or_its_bound_passes` | scheduler.md (U1, U3); `run.rs` docs |
| C-5 | Both lingers MUST end on a non-zero own stop word | stop, cancel, signals, notices | `run::tests::a_join_linger_ends_on_its_own_notice_or_stop`, `run::tests::a_searcher_sees_another_deck_or_its_own_word` | scheduler.md (U1, U3) |
| C-6 | A linger MUST NOT write any word | the safepoint owns `NOTICE` | review: both closures only load; `linger`'s doc says "何も書かない" | `run.rs` doc of `linger` (U1); spec "lowers nothing", "decides nothing" (U1, U3) |
| C-7 | L-2 MUST sit between `IncSearching` and `Scan`, counted in `searching` | the no-wake fork path | the placement pin's exact `IncSearching` arm; the flow test's point order and its second `Push` | scheduler.md 「眠りと起こし」 (U3) |
| C-8 | `Board::shows_work` MUST make no transition. Only `Run::work_shown` calls it, and only the `IncSearching` arm calls that | rules 1, 2 | `placement::listed_is_read_without_a_lock_only_by_the_verdict_and_the_peek`; `kernel::shows_work_reads_the_deck_and_the_list` | scheduler.md 「証明すること」 (U2) and 「判定」 (U3); architecture.md (U2) |
| C-9 | `wait_join` MUST take one section (`join_try`) before it lingers | D-14 | the text pin in `placement::a_worker_lingers_only_after_the_point_linger`; `par::a_join_wait_takes_only_its_own_serial` shows no `Linger` when the value is already there | scheduler.md 「`par`のforkとjoin」 (U1); the comment above `join_try` in `fork.rs` (U1) |
| C-10 | The kernel MUST gain no proto transition and no claim; `claims.rs`, `trust.rs`, `set.rs` stay untouched | "one edge" | `git diff --stat` of U2 | scheduler.md 「証明すること」 (U2) |
| C-11 | `join_waits` counts the `wait_join` calls that blocked on the condition variable, once per call | new meaning | `par.rs` `a_join_wait_takes_only_its_own_serial` (1) | scheduler.md 「runの手順」 step 6, 「`par`のforkとjoin」 (U1); `config.rs` doc (U1) |
| C-12 | Tests MUST NOT rely on a linger's length, and a flow test MUST hold, at a hook point, every worker that could take a job before that job is forked | machine-speed independence; the loop's `Foreign` comes before `Idle` | review of each hold; the 300-run loop (U3) prints nothing | the flow test's comment (U3) |
| C-13 | MUST NOT add test-only hooks or seams | CLAUDE.md | tests use only announced points; `Hook::points` is in `tests/support.rs` | CLAUDE.md (exists) |
| C-14 | The `cand0` column of G1 is the only check that the lingers do something; it stays in this stage's gate | no timing-free test can see a no-op linger | `summary.py` prints "vs cand0" per round | this plan (stage-local) |

### 0.6 Gates used in every unit

- **G0** (every code unit; each exits 0):
  - `cargo build`
  - `cargo test --workspace -q`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo fmt --check`
  - `bash nix/crate-graph.sh --check` (no table changes in this stage)
- **GP** (profiling build; U1, U3): `cargo test --config .cargo/prof.toml --target-dir target/prof -p eml_prof -p eml_sched -p eml_runtime -p eml_native -p eml_jit -p eml_cli -p eml_test_support -q`
- **GT** (the 1 s rule; every code unit): `cargo nextest run --profile timing -j 1 -p eml_sched -p eml_steps` → exit 0, no test terminated.
- **GM** (Miri and TSan; the rows each unit names), from testing.md 「よく使うコマンド」, each in both settings (`MIRIFLAGS="-Zmiri-strict-provenance"` and with `-Zmiri-tree-borrows` added), recording `/usr/bin/time -p` `user`:
  - row 1: `nix develop .#miri -c env MIRIFLAGS="-Zmiri-strict-provenance" cargo miri test -p eml_sched --test integration -- drive:: root:: jobs:: par::`
  - row 2: the same with `-- pool:: policy:: io:: clock:: signals:: owners:: seat::`
  - row 3: the same with `-- gates:: claims:: workers:: end:: panics:: hooks::`
  - budget: `user` ≤ 120 s per row and setting. Above 100 s, split the row as testing.md 「`eml_sched`のテスト」 says, in the same unit (a mechanical follow-up, recorded in the commit message).
  - TSan: `nix develop .#miri -c env RUSTFLAGS=-Zsanitizer=thread TSAN_OPTIONS=halt_on_error=1 CARGO_TARGET_DIR=target/tsan cargo test -Zbuild-std --target $(rustc -vV | sed -n 's/^host: //p') -p eml_sched --test integration`
- **GV** (Verus; U2): `cargo verus verify -p eml_steps -- --time-expanded --output-json > "$BINS/cost.json" 2> "$BINS/verus.err" && python3 nix/verus-cost.py "$BINS/cost.json"` → exit 0, `grep -c warning "$BINS/verus.err"` prints 0, every function ≤ 15M; a fresh run, `time env CARGO_TARGET_DIR="$BINS/verus-fresh" cargo verus verify -p eml_steps`, finishes under 5 min (delete `$BINS/verus-fresh` afterwards). `verusfmt --verus-only --check $(git ls-files 'crates/eml_steps/src/*.rs')` → exit 0.
- **GF** (the fork-path check; U2, U3, U4), from testing.md 「`eml_steps`の検証」, with `NEW` the release `eml` of the unit and `OLD` the named comparison binary (builds: 0.7):
  ```sh
  objdump -d -C --no-show-raw-insn NEW | grep -E 'call.*eml_steps::hand::Hand<.*>::(offer|take|lift|lay)\b'      # prints nothing
  objdump -d -C --no-show-raw-insn NEW | sed -n -E '/^[0-9a-f]+ <(eml_sched::fork::fork::|eml_runtime::par::eml_rt_fork::)<.*>>:$/,/^$/p' > "$BINS/forkpath.txt"
  test -s "$BINS/forkpath.txt"                                                                                 # at least one function
  grep -E 'call.*eml_steps::idle::step' "$BINS/forkpath.txt"                                                   # prints nothing
  python3 -I docs/plans/2026-12-15-par-linger/forkpath.py OLD NEW                                              # from the repo root
  ```
  Pass: the two greps print nothing, `forkpath.txt` is not empty, and every one of the 3 rounds prints `change` ≤ +2.00%. Measured on the final tree: −1.29, −1.25, −0.69% against 35a540ad.
  Placement rule (UR-4): if a round against the parent prints more than +2.00% while the greps pass, every round against `$BINS/base` (35a540ad) prints `change` ≤ +2.00%, and the disassembly of the fork-path functions (`forkpath.txt`) of OLD and NEW is the same instructions once addresses, rip-relative displacements and anonymous constant names are masked, GF passes. The commit message records both comparisons and the disassembly check.
- **GS** (stress of the hook tests; U1, U3):
  ```sh
  BIN=$(cargo test -p eml_sched --test integration --no-run 2>&1 | sed -n 's/.*(\(target\/debug\/deps\/integration-[0-9a-f]*\)).*/\1/p')
  for i in $(seq 300); do timeout 8 "$BIN" par:: placement:: policy:: >/dev/null 2>&1 || echo FAIL $i; done
  ```
  Pass: prints nothing.
- Every nextest filter in a criterion carries `--no-tests fail`.

### 0.7 Builds and scratch places

- `BINS` is one directory outside the repository (for example the session's scratchpad), made once at the baseline and kept until Close ends. It holds release binaries, gate output and scratch worktrees. Nothing in it is committed.
- A release `eml` at a commit is built in a throwaway worktree with its own target directory, and copied out:
  ```sh
  git worktree add --detach "$BINS/wt-NAME" COMMIT
  cargo build --release -q -p eml_cli --manifest-path "$BINS/wt-NAME/Cargo.toml" --target-dir "$BINS/target-NAME"
  cp "$BINS/target-NAME/release/eml" "$BINS/NAME"
  git worktree remove --force "$BINS/wt-NAME"
  ```
  The binaries: `base` (35a540ad, at the baseline), `cand` (U3's commit; U4), `base2` (35a540ad again, another path and target dir; U4), `cand0` (U3's commit with `LINGER` set to 0 in the worktree before the build; U4), `close` (the last code commit; it equals `cand` unless a `Fix` commit followed U3, in which case build it; Close), `diag` (the last code commit with `python3 -I docs/plans/2026-12-15-par-linger/count-patch.py "$BINS/wt-diag"` applied to the worktree before the build; Close).
- `u1` and `u2` are copies of the repository's own release build on the clean tree of U1's and U2's commits: `cargo build --release -p eml_cli && cp target/release/eml "$BINS/u1"` (or `u2`), done as the last step of that unit.
- Run every `eml` under `timeout` and, for the gate and Close measurements, under `systemd-run --user --scope -q -p MemoryMax=14G` (Linux). Run measurements one at a time.

---

## 1. Units

### 1.1 Overview

| ID | Purpose (one line) | Decisions | Depends on | Implementer | Review | Commit |
|---|---|---|---|---|---|---|
| S | Commit the plan and the appendix | — | baseline (7.2) | orchestrator | user approval (done) | `Start par-linger` |
| U1 | L-1: the join linger, `ShellPoint::Linger`, `join_waits` meaning; its docs | D-13..D-17; C-4..C-6, C-9, C-11 | S | Sonnet (`general-purpose`) | Opus | `Linger before a join blocks` |
| U2 | Kernel: entry `Search`, `inc_searching` from `Roam`, `Board::shows_work`; explorer counts; its docs | D-10, D-11; C-8, C-10 | U1 | Opus (`general-purpose`) | Opus, then CP-1 | `Enter the idle steps as a searcher` |
| — | CP-1: fresh review of U2 | | U2 | | Fable if available, else Opus high | |
| U3 | L-2: arming, the search linger, `work_shown`; its docs | D-11, D-12, D-15..D-18; C-1..C-8, C-12 | CP-1 | Opus (`general-purpose`) | Opus | `Linger as a searcher after a steal` |
| — | CP-2: push and CI | | U3 | | | |
| U4 | The measurement gate (section 3). No commit | AM-1; C-14 | CP-2 | Sonnet | orchestrator reads the summary | — |
| Close | Roadmap 「進め方」 steps 1-9 (6.2) | UR-1..UR-3 | U4 passed | Opus (`general-purpose`) | Opus; then CP-3 | `Close par-linger` (and possibly `Measure par-linger`) |
| — | CP-3: final review of `git diff 35a540ad..HEAD`; push and CI | | Close | | Fable if available, else Opus high | |

Japanese text: every unit writes Japanese (spec, docs, comments). It follows the `natural-japanese:natural-japanese` style: the plain style, comments say why and not what, and no space between Japanese and Latin text or inline code (`` `wait_join`が待つ ``, not `` `wait_join` が待つ ``; remove such spaces in every paragraph a unit edits). The ecoskills implementer has no Skill tool. So each unit runs as a `general-purpose` agent at the model named in 1.1, which invokes `natural-japanese:natural-japanese` before it writes Japanese. If an implementer without the Skill tool is used, the orchestrator pastes the skill's rules into the brief, and the reviewer proofreads every Japanese line of the diff. The Japanese comments in the appendix diffs were drafted without the skill; the implementer re-reads them under these rules before commit. Code and docs never cite `docs/plans/`.

### 1.2 Unit details

#### S: `Start par-linger`

- Purpose: put the approved plan and its appendix on the stage branch.
- Files: `docs/plans/2026-12-15-par-linger.md`, `docs/plans/2026-12-15-par-linger/` (every file of the header table).
- Work: `git switch -c plan/par-linger 35a540ad`; copy the files; commit.
- Completion:
  - `git show --stat HEAD` lists the plan and the 18 appendix files (3 diffs, `full.diff`, 5 scripts, 9 programs);
  - `for f in U1-join-linger U2-kernel U3-search-linger; do git apply --check docs/plans/2026-12-15-par-linger/$f.diff || echo BAD $f; git apply docs/plans/2026-12-15-par-linger/$f.diff; done; git checkout -- crates; git status --short crates` → prints nothing (all three apply in order on S, and the tree is restored);
  - `for f in docs/plans/2026-12-15-par-linger/programs/*.em; do timeout 60 cargo run -q -p eml_cli -- check "$f" || echo BAD $f; done` → prints no `BAD`.

#### U1: L-1, the join linger

- Purpose: a join whose child was taken spins briefly on its own stop word before it blocks (D-13..D-15).
- Files: `crates/eml_sched/src/{fork.rs, policy.rs, run.rs, config.rs}`, `crates/eml_sched/tests/{par.rs, placement.rs}`; docs of 6.1 (U1 rows).
- Work:
  1. `git apply docs/plans/2026-12-15-par-linger/U1-join-linger.diff`.
  2. In `run.rs`, the doc of `LINGER` and the doc of the test `a_linger_reads_until_it_sees_or_its_bound_passes` cite 「眠りと起こし」, which gets the linger only in U3. Change those two citations to 「`par`のforkとjoin」 (the section U1 writes). U3's diff does not touch these lines.
  3. `config.rs` (the `join_waits` doc at :112): "the number of `fork::wait_join` calls that waited on the condition variable" (in Japanese, keeping the existing citation of 「runの手順」).
  4. Docs: the U1 rows of 6.1.
  5. Re-read the diff's Japanese comments under the rules of 1.1.
- Left to the implementer: the Japanese wording of comments and docs. Nothing else; any other code change is stop 6.
- Tier: Sonnet. The code is a verbatim apply.
- Completion:
  - G0 → exit 0.
  - `cargo test -p eml_sched -q --lib -- run::tests::a_linger_reads_until_it_sees_or_its_bound_passes run::tests::a_join_linger_ends_on_its_own_notice_or_stop` → 2 passed.
  - `cargo nextest run -p eml_sched --test integration --no-tests fail -E 'test(=par::a_join_wait_takes_only_its_own_serial) | test(=placement::a_worker_lingers_only_after_the_point_linger)'` → 2 passed.
  - GP, GT → exit 0.
  - GM row 1 in both settings → pass, `user` ≤ 120 s each; TSan → pass.
  - GS → prints nothing.
  - `git diff HEAD~1 --stat -- crates` lists only the five `eml_sched` files of the diff plus `config.rs`.
  - After the commit: `$BINS/u1` exists (0.7).
  - `git diff HEAD~1 -- crates docs ':!docs/plans' | grep -E '^\+.*docs/plans'` → prints nothing (no code or doc cites the plan; apply the same check in every unit).
- Commit message: what L-1 does; the kind-2 change of `par.rs` with its reason (section 5); the Miri `user` times.

#### U2: the kernel edit

- Purpose: give the idle steps the entry `Search` and the read `Board::shows_work`, verified (D-10, D-11).
- Files: `crates/eml_steps/src/{idle.rs, board.rs, proto.rs, deck.rs}`, `crates/eml_steps/tests/{explore.rs, kernel.rs}`; docs of 6.1 (U2 rows).
- Work:
  1. `git apply docs/plans/2026-12-15-par-linger/U2-kernel.diff`.
  2. Docs: the U2 rows of 6.1, including testing.md's timing table (section 5, kind 2).
  3. Re-read the diff's Japanese comments.
- Left to the implementer: the Japanese wording of comments (formatting by `verusfmt` and `cargo fmt` is allowed). No change to any line inside `verus!` other than comment wording. If Verus needs any other change, stop 2.
- Tier: Opus.
- Completion:
  - G0 → exit 0. (`cargo test -p eml_steps -p eml_sched -q` passes with the shell not yet taking the entry.)
  - GV → exit 0, no warning, fresh run under 5 min, `inc_searching_inductive` ≤ 15M (measured 4,159,347).
  - `cargo test -p eml_steps -q --test integration -- kernel::a_roaming_taker_enters_as_a_searcher kernel::a_search_entry_is_refused_out_of_turn kernel::shows_work_reads_the_deck_and_the_list` → 3 passed.
  - `cargo nextest run -p eml_steps --release --run-ignored only --no-tests fail -E 'test(/^explore::exhaustive_/)'` → 2 passed.
  - `cargo test -p eml_steps --release --test integration -- --ignored --test-threads=1 explore::long_three_workers_keep_progress_with_two_publishes`, then, separately, `… explore::long_the_main_worker_keeps_progress` → each 1 passed; record time and peak RSS (`/usr/bin/time -v`). Expected: 38.6 s / 5.28 GB and 41.9 s / 6.57 GB.
  - The explorer counts equal section 5's table. A different count is not edited to pass: the reviewer finds the cause first (stop 3 if the kernel, not the mirror, differs).
  - GT → exit 0.
  - GF with `NEW` = this commit's `target/release/eml` (`cargo build --release -p eml_cli`), `OLD` = `$BINS/u1` (the parent, testing.md's rule) and again with `OLD` = `$BINS/base` (35a540ad) → pass both.
  - `git diff HEAD~1 --stat` touches no file in `crates/eml_steps/src/{claims.rs, trust.rs, set.rs}` and no file outside `crates/eml_steps` and `docs/`.
  - `git diff HEAD~1 -- crates/eml_steps` differs from `U2-kernel.diff` only in comment wording and formatting (reviewer checks with `interdiff` or a side-by-side read).
  - After the commit: `$BINS/u2` exists (0.7).
- Commit message: the edge and the read; the Verus numbers (fresh time, largest functions, `inc_searching_inductive`); the explorer counts and times (kind 2); that the entry `Search` and `shows_work` have no shell caller until the next commit (architecture.md's 「シェルが使わない入口はカーネルに置かない」 is met again by U3).

#### CP-1: review of the kernel

- A fresh reviewer (Fable if available, else Opus at high effort) reads U2's diff against D-10, D-11, C-8, C-10 and the Verus output. No push here (O-3).
- Pass: no open finding that changes D-10 or D-11. A finding that does is stop 7.

#### U3: L-2, the search linger

- Purpose: a worker that has run a taken job enters as a searcher and lingers before its scan (D-11, D-12, D-15..D-18).
- Files: `crates/eml_sched/src/{drive.rs, idle.rs, policy.rs, run.rs}`, `crates/eml_sched/tests/{par.rs, placement.rs, seat.rs, support.rs}`; docs of 6.1 (U3 rows).
- Work:
  1. `git apply docs/plans/2026-12-15-par-linger/U3-search-linger.diff`.
  2. Docs: the U3 rows of 6.1.
  3. Re-read the diff's Japanese comments.
- Left to the implementer: the Japanese wording of comments and docs. The exact code texts pinned by the placement tests (`pass.took=serial.is_some();`, the `IncSearching` arm) stay as they are.
- Tier: Opus.
- Completion:
  - G0 → exit 0.
  - `cargo test -p eml_sched -q --lib -- run::tests::a_searcher_sees_another_deck_or_its_own_word` → 1 passed.
  - `cargo nextest run -p eml_sched --test integration --no-tests fail -E 'test(=par::a_lingering_searcher_keeps_a_fork_off_the_wake_path) | test(=placement::listed_is_read_without_a_lock_only_by_the_verdict_and_the_peek) | test(=placement::the_search_entry_comes_only_from_the_item_just_run) | test(=placement::a_worker_lingers_only_after_the_point_linger) | test(=seat::a_handle_dropped_in_a_scanned_job_rings_its_host)'` → 5 passed.
  - `cargo test -p eml_steps -q` → pass. The entry `Search` and `Board::shows_work` now have their shell caller (architecture.md's rule that the kernel keeps no entry the shell does not use holds again).
  - GP, GT → exit 0.
  - GM rows 1, 2 and 3 in both settings → pass, `user` ≤ 120 s each (the idle path changed for every scheduler test); TSan → pass.
  - GS → prints nothing.
  - GF with `NEW` = this commit's release `eml`, `OLD` = `$BINS/u2` → pass (`perform` gained a store).
  - `grep -rn spin_loop crates/eml_sched/src` → only `run.rs` inside `linger`.
  - No Verus run: U3 does not touch `eml_steps`.
- Commit message: what L-2 does and when it arms (UR-1); the kind-2 changes (`placement.rs` rename, `seat.rs` hook point) with reasons; the Miri times; GS and GF results.

#### CP-2: push and CI

- `git push origin plan/par-linger && gh workflow run ci.yml --ref plan/par-linger`, then `gh run watch`. Green means every job of `ci.yml`, including `verus`, `explore`, `miri`, `tsan`, `asan`.
- A red job: fix in a commit `Fix <what> (after U3)` through the same implementer and reviewer path, or stop if the fix changes a decision or an expected value outside section 5.

#### U4: the measurement gate (no commit)

- Purpose: judge the line (0.1) on the U3 commit (section 3).
- Work: section 3.1-3.3.
- Left to the implementer: nothing. A failed verdict is not retried with another build (C-14, 3.3).
- Tier: Sonnet.
- Completion: `summary.txt` ends with `GATE PASS`; its `LOAD start` line shows a 1-minute load average below 1.0; `raw.err` has no line starting with `FAIL`; GF against `$BINS/base` passes. Otherwise stop 1.

#### Close: `Close par-linger`

- Purpose and work: 6.2, roadmap 「進め方」 steps 1-9 in order, with the stop-and-report of step 5.
- Left to the implementer: the Japanese wording; nothing else.
- Tier: Opus.
- Completion: 7.4 and 7.5.

---

## 2. The order

```
baseline (7.2) → S → U1 → U2 → CP-1 → U3 → CP-2 → U4 → Close (stops at step 5 for the user) → CP-3
```

- Strictly sequential. L-1 comes first: it needs nothing from the kernel, and so the kernel's unused entry lives for one commit only (U2).
- No unit runs in parallel with a measurement. U4 and Close's measurements run with no other build, test or agent work on the machine.

---

## 3. The measurement gate (U4)

### 3.1 Builds

From 0.7: `base` (kept from the baseline), `base2`, `cand` (U3's commit), `cand0`. For `cand0`, after `git worktree add`, run `sed -i 's/^pub(crate) const LINGER: u32 = 1000;$/pub(crate) const LINGER: u32 = 0;/' "$BINS/wt-cand0/crates/eml_sched/src/run.rs"` and check `grep -c 'const LINGER: u32 = 0;' "$BINS/wt-cand0/crates/eml_sched/src/run.rs"` prints 1 before the build.

### 3.2 Command

On a quiet machine (no other build, test or agent work; `uptime`'s 1-minute load below 1.0), from the repo root on U3's commit with a clean tree:

```sh
mkdir -p "$BINS/gate"
systemd-run --user --scope -q -p MemoryMax=14G timeout 5400 \
  bash docs/plans/2026-12-15-par-linger/gate.sh "$PWD" "$BINS/base" "$BINS/base2" "$BINS/cand" "$BINS/cand0" \
  > "$BINS/gate/raw.txt" 2> "$BINS/gate/raw.err"
python3 -I docs/plans/2026-12-15-par-linger/summary.py "$BINS/gate/raw.txt" > "$BINS/gate/summary.txt"
```

It takes about 45 minutes (base at N = 4 and 8 dominates). Then GF with `NEW` = `$BINS/cand`, `OLD` = `$BINS/base`.

What `gate.sh` runs (bench.py arguments: label, N, rounds, runs per condition, load-only):

| Row | Program | N | Rounds × runs | Conditions |
|---|---|---|---|---|
| G1 | `programs/m5_flat.em` | 1 | 1 × 7, with load-only | base, cand (reported) |
| G1 | `programs/m5_flat.em` | 2 | 3 × 7, with load-only | base, cand, cand0 |
| G1 | `programs/m5_flat.em` | 4, 8 | 3 × 3, with load-only | base, cand, cand0 |
| G2 | `programs/fib38.em`; `bench/pfib.em 30`; `programs/pfib_cos.em`; `programs/m3_coarse40.em`; `programs/m4_unbalanced.em`; `bench/par_map.em`; `bench/par_reduce.em`; `bench/par_tree.em` | 8 | 3 × 7 | base, base2, cand, cand0 |
| G3 | `programs/naps.em`; `bench/async/chan_pingpong.em`; `programs/cnap8.em`; `programs/scan8.em` | 8 | 1 × 5 | base, cand |
| G3 | `programs/sparse.em` | 4, 8 | 3 × 5 | base, cand |

### 3.3 Verdicts (`summary.py`)

- **G1, run part.** In every round, cand's run part ≤ 0.40 × base's and ≤ 0.40 × cand0's at N = 2; ≤ 0.05 × at N = 4 and N = 8.
- **G1, context switches.** In every round at N = 2, 4 and 8, cand's median `nvcsw` ≤ 0.05 × base's and ≤ 0.05 × cand0's.
- **G2.** Per row and per measure (wall, CPU): F = the median over the 3 rounds of |base2 − base| / base; A = max(5%, 2F); the median over the rounds of cand/base ≤ 1 + A.
- **G3.** Reported. A sparse CPU above +10% goes to the user as an open item; it does not fail the gate.
- **Quiet machine.** `LOAD start` below 1.0, else the whole run is repeated.
- **No pass by rebuild.** A failed row is a failure whatever a semantically identical rebuild does. Such a rebuild may be attached to the report as evidence. No build trick is committed to pass the gate.

Expected [V on the final design; `summary.py` re-run on S2's gate output at load 2-4, and Fable's quiet-machine sessions]:

| Row | Expected | Line |
|---|---|---|
| G1 N = 2 run part | 0.25-0.29 of base | ≤ 0.40 |
| G1 N = 4, 8 run part | 0.021-0.029 | ≤ 0.05 |
| G1 N = 2 nvcsw | about 0.002 (36,000 → 55-75) | ≤ 0.05 |
| G1 N = 4, 8 nvcsw | 0.018-0.022 (1.6-1.9 M → 33-37 k) | ≤ 0.05 |
| G2 | worst 1.020 (`par_reduce` CPU); per-row floors give A = 5.0-5.4% | ≤ 1 + A |
| G3 | sparse CPU +4.0-4.1%, wall −2.9%; chan_pingpong CPU +2.6%; naps, cnap8, scan8 CPU −2 to −3% | reported |
| GF | −1.29, −1.25, −0.69% | ≤ +2% |

Builds that differ only in code placement move m5_flat a lot (at N = 4, 152-362 ms for semantically equal builds), through the steal count: a steal is a race between the owner's take-back and the lingerer's poll. Machine load moved one binary 147-354 ms at N = 8. This is why the gate runs on a quiet machine and why the N = 2 line is 60%.

### 3.4 If a verdict fails

The orchestrator stops, keeps `raw.txt`, `raw.err` and `summary.txt`, and reports to the user. The user decides. The fallbacks on offer:
- **The carried-wake arm** (UR-1), for a G1 failure at N = 4 or 8. `Set::delist` answers whether the worker was still in the set (`present`); `idle()` arms its linger for the next `IncSearching` when a `Delist` answers `present == false` (a `PassOn` took it out). It changes `set.rs`, so it is a plan amendment that re-runs GV, the explorer rows (their counts change) and the whole gate. It does not help N = 2, where no sleeper exists (0 handed-on wakes measured).
- **`LINGER` 300 or 3000**, for G2 or G3.

If the user rules to continue with an amendment, the amendment commit also adds `docs/plans/2026-12-15-par-linger/results.md` with the raw output and the summary.

---

## 4. Execution flow

### 4.1 Per unit

1. The implementer (tier and agent kind of 1.1) works on `plan/par-linger`.
2. G0 and the unit's criteria pass. The unit report lists every command, its result, and each configuration run (GP, GM, GT) with its result.
3. A fresh reviewer reads the diff against this plan: the decisions and conformance rows the unit carries, the allowed deviations from the appendix diff, the Japanese text, and that no code or doc cites `docs/plans/`.
4. Commit with an English message: the decisions carried, the test changes by kind with their reasons, and the numbers the unit block asks for.

A soundness gap found in review is fixed in the stage. If the fix changes a decision of 0.4 or a row of 0.5, stop 7.

### 4.2 Checkpoints

| CP | After | What | Pass |
|---|---|---|---|
| CP-1 | U2 | fresh review of the kernel (Fable if available, else Opus high) | no open finding that changes D-10/D-11 |
| CP-2 | U3 | `git push origin plan/par-linger && gh workflow run ci.yml --ref plan/par-linger`; `gh run watch` | every job green |
| CP-3 | Close | final review of `git diff 35a540ad..HEAD` (Fable if available, else Opus high); then push and CI as CP-2 | no open finding; every job green |

### 4.3 Stop conditions

Stop and report to the user (the orchestrator decides nothing beyond this plan):
1. A gate verdict of U4 fails (3.4), or GF fails in U4.
2. GV fails: an error, a warning, a function above 15M, or a fresh run of 5 min or more; or Verus needs a change beyond comment wording.
3. An explorer count differs from section 5 and the cause is in the kernel, not in the mirror.
4. A test change outside section 5, including one found by GP, GM, GT or CI. The change goes into the plan as an amendment with its kind before it is accepted.
5. GS prints `FAIL`, or a new test fails in GM or TSan, and the cause is not a test hold that C-12 covers.
6. GF fails in U2 or U3, or a unit needs a change to `eml_heap`, `eml_runtime`, `eml_native`, `std/`, `bench/`, `claims.rs`, `trust.rs` or `set.rs`, or any code change beyond the unit's "left to the implementer".
7. A review finding changes a decision of 0.4 or a row of 0.5.
8. A missing prerequisite (7.1).
9. Close step 5's report (always; the user rules, then Close commits).

A unit that is only too large is split; the commit limit may grow, and the split is recorded in the commit message.

---

## 5. Test changes by kind

Greps on 35a540ad that find every site:
```
grep -rn "join_waits" crates --include=*.rs
grep -rn "hook.shell(\|ShellPoint::" crates/*/tests
grep -rn "Idle::IncSleepers\|Idle::IncSearching" crates/*/tests
grep -n "states, \|_[0-9][0-9][0-9]\]" crates/eml_steps/tests/explore.rs
grep -rn "listed_is_read_only\|until_joining" crates
```

### (a) Pass/fail changes

None.

### (b) Expected-value changes (scopes, approved with this plan)

1. `crates/eml_sched/tests/par.rs` `a_join_wait_takes_only_its_own_serial` (U1): `join_waits` 2 → 1, and the shell list becomes `[JoinWait, Linger, JoinWait, Leave]`. Reason: `join_waits` counts blocked calls only, and the new point `Linger`. `par.rs:160` (0), `par.rs:200` (1) and `policy.rs:411` (1) keep their values: their job sides call `until_joining`, which waits until the owner has blocked.
2. `crates/eml_steps/tests/explore.rs` pinned state counts (U2). Reason: the explorer mirrors the new entry (`W.took` in the state hash, set by `start_item` for `Visit::Took` and for the idle `Work` that starts a taken job, cleared by `Root::Result`; `Step::Idle` enters at `Search` if `take(&mut took)`):

   | Row | Before | After | Release time / peak RSS |
   |---|---|---|---|
   | `two_workers_two_publishes` | [48_168, 48_773] | [51_177, 51_885] | |
   | `a_stopped_worker_with_a_listed_job` | [56_244, 56_673] | [59_333, 59_865] | |
   | `the_labels_are_the_kernel_alphabet` | [5_794, 5_910, 1_000, 8_609] | [6_164, 6_299, 1_000, 8_690] | |
   | `a_dropped_probe_is_found` | 7_375 | 7_456 | |
   | `a_verdict_that_never_waits_is_found` | 22_954 | 23_669 | |
   | `exhaustive_the_end_stays_reachable` | [3_499_032, 3_516_037] | [3_718_884, 3_772_898] | 14.6 s, 2.42 GB |
   | `exhaustive_three_workers_keep_progress_past_a_stop` | [651_794, 647_986] | [780_610, 778_592] | 4.1 s, 0.62 GB |
   | `long_three_workers_keep_progress_with_two_publishes` | [6_364_814, 6_255_923] | [6_871_783, 6_755_820] | 38.6 s, 5.28 GB |

   Unchanged, checked: `the_main_worker_parks_and_returns` [15_330, 14_859], `two_workers_with_every_source_real` (breadth 129_089), `long_the_main_worker_keeps_progress` (41.9 s, 6.57 GB). None of them has a taker that takes.
3. `crates/eml_sched/tests/placement.rs` (U3): `listed_is_read_only_by_the_verdict_and_under_its_lock` becomes `listed_is_read_without_a_lock_only_by_the_verdict_and_the_peek`, extended as in `U3-search-linger.diff`. Reason: the rule it pins changes (a second lock-free reader of `listed`).
4. `crates/eml_sched/tests/seat.rs` `a_handle_dropped_in_a_scanned_job_rings_its_host` (U3): the hook point it reads at changes from `Idle::IncSleepers` to `Idle::IncSearching`, and its doc names the first point of the entry `Search`. Reason: a worker that ran a taken job now enters at `Search`. The asserted difference stays 1, but what the test observes changes.
5. docs/implementation/testing.md 「`eml_steps`の検証」 timing table (U2): `exhaustive_the_end_stays_reachable` 15 s / 2.4 GB; `exhaustive_three_workers_keep_progress_past_a_stop` 4.1 s / 0.62 GB; `long_the_main_worker_keeps_progress` 46 s / 6.6 GB (unchanged); `long_three_workers_keep_progress_with_two_publishes` 39 s / 5.3 GB. The sentence at :209 "約5 GBを使うので手で流す" becomes "約5.3 GB". Use the times U2 measures if they differ.

### (c) Mechanical follow-ups

- The explorer mirror code in `explore.rs` (U2).
- `Hook::points(k) -> Vec<Point>` in `crates/eml_sched/tests/support.rs` (U3), test support only.

### (d) New tests (all in the diffs, all passing on the final tree)

| Test | Unit | What fails it |
|---|---|---|
| `run::tests::a_linger_reads_until_it_sees_or_its_bound_passes` | U1 | `linger` reading other than `LINGER / PACE` times, or not stopping at the first true |
| `run::tests::a_join_linger_ends_on_its_own_notice_or_stop` | U1 | `linger_join` reading another worker's word, or missing `NOTICE` or a stop bit |
| `placement::a_worker_lingers_only_after_the_point_linger` | U1 (join half), U3 (full) | a linger removed, moved or added; `wait_join`'s order `join_try` < `at(Linger); linger_join; join_wait`; the exact `IncSearching` arm |
| `kernel::a_roaming_taker_enters_as_a_searcher` | U2 | the entry edge refused, or not reaching `Scan` |
| `kernel::a_search_entry_is_refused_out_of_turn` | U2 | `raise_searching` accepted from `Work` or before `Enlist` |
| `kernel::shows_work_reads_the_deck_and_the_list` | U2 | a wrong read; a transition by the read |
| `run::tests::a_searcher_sees_another_deck_or_its_own_word` | U3 | `work_shown` missing a deck, counting its own deck, or ignoring its own word |
| `placement::the_search_entry_comes_only_from_the_item_just_run` | U3 | `Pass.took` written anywhere but `perform`'s `pass.took = serial.is_some();`, or read anywhere but `Step::Idle`'s `take` |
| `par::a_lingering_searcher_keeps_a_fork_off_the_wake_path` | U3 | arming on a handed wake; no `Search` entry after a taken job; a fork waking a sleeper while a searcher lingers. It holds worker 2 at its first `Idle(IncSleepers)` (`two_held`) before the root forks, since the loop's `Foreign` comes before `Idle`; its only bounded wait is `lingering.wait_for(WATCH)` (20 s) |

A mutation that removes the L-2 linger fails the flow test [V]. No timing-free test can see a no-op L-1 poll: what is pinned is the read count, the word read, the call order, the point and `join_waits`; the gate's `cand0` column covers the rest (C-14).

---

## 6. Docs

English drafts. The implementer writes the Japanese (1.1). Each spec section lands in the unit that implements its rule.

### 6.1 Written per unit

| Doc | Where | Unit | Draft |
|---|---|---|---|
| scheduler.md 「`par`のforkとjoin」 | :149, the first sentence (「`wait_join`は…その後で自分の欄の区間で待つ。」); the text from 「各区間は」 follows unchanged | U1 | D-1 below |
| scheduler.md 「`par`のforkとjoin」 | :151, last sentence | U1 | "`Counts.join_waits` counts the `wait_join` calls that waited on the condition variable, once per call." |
| scheduler.md 「フック」 | the shell-point list (:512 onward) | U1 | "`Point::Shell(point)` is one of five shell points that no kernel decides: `JoinWait`, before `wait_join` takes its first section; `Linger`, before a join's linger; `Submit`; `HandBack`; `Leave`." The sentence on phase `Join` stays |
| scheduler.md 「runの手順」 step 6 | `join_waits` | U1 | "…the number of `wait_join` calls that waited on the condition variable (`join_waits`)…" |
| profile.md phase table | row 2 `join` (:95) | U1 | "Waiting on the condition variable in a join for a taken right child. The linger before that wait is in phase `run`, and the profiler samples it." |
| stdlib.md 「`Std.Par`」 | the bullet 「タスクの中の`par`は…」 (:1003), append | U1 | "A join whose right child another worker took spins for a short bounded time, about 1,000 pause instructions, before it sleeps ([Scheduler] 「`par`のforkとjoin」)." |
| `crates/eml_sched/src/config.rs` | `join_waits` doc (:112) | U1 | "the number of `fork::wait_join` calls that waited on the condition variable" |
| architecture.md 「`eml_sched`の内部」 | the `run.rs` bullet (:565), append | U1 | "the linger helper `linger` and what the join's linger reads (`Run::linger_join`)" |
| scheduler.md 「証明すること」 | after the machine paragraph | U2 | "The idle steps have the entry `Search`. Its first effect, `IncSearching`, is taken by the machine's `inc_searching` from `Roam`, as `inc_sleepers` takes the `IncSleepers` of the entry `Idle`. `Board::shows_work` is a plain read of a deck word and of `listed`. It makes no transition and decides nothing, so no claim mentions it." |
| scheduler.md 「証明すること」 | 「証明が捕まえないもの」 (:539), new bullet | U2 | "That a linger ends within its bound, and which entry a worker takes (`Search` or `Idle`). Either entry is an execution of the machine, and a wrong one costs one extra search or one linger (ST-1)." |
| architecture.md 「`eml_steps`」 | :538, "deckの4つの操作 (`deck.rs`)" | U2 | "the deck's four operations and the read `Board::shows_work`, which tells whether a deck or an open list shows work (`deck.rs`)" |
| architecture.md 「`eml_steps`」 | :547, the reads that do not move a position (`Board::holds()`, `Slot::sleeps()`, `Slot::open_len()`など) | U2 | add `Board::shows_work()` |
| testing.md 「`eml_steps`の検証」 | timing table, :209 | U2 | section 5 (b) 5 |
| scheduler.md 「眠りと起こし」 | opening paragraph, after its first sentence | U3 | D-2 below |
| scheduler.md 「眠りと起こし」 | rule 5 (:108), the reads that change no state | U3 | add `Board::shows_work` |
| scheduler.md 「眠りと起こし」 | new paragraph after the four bullets of 「4つの規則がこの手順を支える。」 | U3 | D-3 below |
| scheduler.md 「眠りと起こし」 | rule 1 (:104) and the 4th bullet's last sentence (「集合の外のworkerはどれも…`Park`する前に集合に入って走査する」) | U3 | re-read only; both stay true (a lingerer is in `running` and reaches `Enlist` before any `Park`) |
| scheduler.md 「判定」 | the `Lists` bullet (:200), last sentence | U3 | "Only two reads of `listed` take no lock: this one, after `Count`, and the `Board::shows_work` of a lingering searcher (「眠りと起こし」). That read decides nothing." |
| scheduler.md 「フック」 | the `Linger` item | U3 | "…and before a searcher's linger, after its `IncSearching`." |
| profile.md phase table | row 1 `idle` (:94) | U3 | "…including a searcher's linger after a taken job ([Scheduler] 「眠りと起こし」)" |
| stdlib.md 「`Std.Par`」 | the same bullet, replace U1's sentence | U3 | "Two kinds of worker spin for a short bounded time, about 1,000 pause instructions, before they sleep: a join whose right child another worker took, and a worker that has just run a taken child. A short wait costs less than a sleep and a wake ([Scheduler] 「眠りと起こし」, 「`par`のforkとjoin」). A program in which no worker takes a child never spins." |
| architecture.md 「`eml_sched`の内部」 | the `run.rs` bullet | U3 | add `Run::work_shown` to the list U1 wrote ("what the two lingers read") |
| architecture.md 「`eml_sched`の内部」 | the `idle.rs` bullet (:568), append | U3 | "the linger after the entry `Search` and before the scan" |

native.md needs no change: it cites only `fork::wait_join`, and :248 stays true. scheduler.md :447 points to 「runの手順」 and stays true.

**D-1 (U1, scheduler.md 「`par`のforkとjoin」):** "`wait_join` announces `Point::Shell(ShellPoint::JoinWait)` and takes one section of its own slot. If its own serial's `Joined` notice is in the inbox, it takes it (`Slot::join_take`) and returns the value. If a stop bit other than `NOTICE` is set, it returns that stop. The section comes before the linger because the word does not show that the value is there: the worker's safepoint lowers `NOTICE` without taking the notice ([Native] 「安全点」), so the `NOTICE` of a `Joined` that arrived while the worker ran its left child may already be down. Otherwise the worker lingers before it waits. It announces `Point::Shell(ShellPoint::Linger)`. Then it reads its own stop word without a lock, at most `LINGER / PACE` times, with `PACE` (16) pause instructions after each read that sees zero; `LINGER` is 1,000. It stops lingering at the first read that sees a non-zero word; the section that sends `Joined` sets `NOTICE` after it. The linger lowers nothing, so a `NOTICE` left from an earlier notice ends it at once. The bound is a number of pause instructions, not a time. A pause has a different length on each machine, so the linger does too, and nothing depends on its length. The phase stays `Run` and `joining` stays down while it lingers. Then the worker waits in sections of its own slot."

**D-2 (U3, 「眠りと起こし」 opening):** "The idle steps have four entries: `Publish`, `Idle`, `Search` and `MainPark`. A taker enters at `Search` when the last item its loop ran was a job it took from another worker (the loop's `Foreign` step or a `Scan` of the idle steps). Its first effect is then `IncSearching`, and it searches before it enlists. Otherwise a taker enters at `Idle`, and its first effect is `IncSleepers`. The loop knows which entry applies from its own pass, and no other thread writes that fact. The main worker enters at `MainPark`."

**D-3 (U3, 「眠りと起こし」 new paragraph):** "A taker that entered at `Search` lingers once, after its `IncSearching` and before its `Scan`. It announces `Point::Shell(ShellPoint::Linger)`. Then it reads, without a lock, its own stop word and, for every other worker, `Board::shows_work`, at most `LINGER / PACE` times, with `PACE` (16) pause instructions after each read that sees nothing; `LINGER` is 1,000. A worker shows work when its deck holds a stage no one has taken, or when its open list is not empty. The lingering worker goes on to its `Scan` at the first read that finds its stop word non-zero or a worker showing work, or after the last read. It reads no clock. The bound is a number of pause instructions, not a time. A pause has a different length on each machine, so the linger does too, and nothing depends on its length. No wake leads to a linger: a worker that searches after a wake, including a wake handed on by `PassOn`, goes straight to its `Scan`. While it lingers, the worker is counted in `running` and in `searching`. A `Push` that reads it therefore passes no wake, and the verdict waits at most one linger for it. An OS thread preemption can stretch that wait, and the `Scan` that follows still finds any job pushed meanwhile (rule 3). A lingering worker does not look at its driver. Its driver's completions wait at most one linger, and the `Sleep` that follows waits in the driver as before. The linger decides nothing. The `Scan` after it visits each slot under that slot's lock, as every search does, and a worker that takes nothing enlists, scans again and parks. A linger is time between two effects, which the protocol allows any worker, so it adds no transition (「証明すること」). The phase stays `Idle`."

### 6.2 Close: roadmap 「進め方」 steps 1-9 in order

1. **spec:** no stage name and no 「今は〜、後で〜」 notice is left in `docs/spec/`. `grep -rn "par-linger" docs/spec docs/implementation crates` → nothing.
2. **Measure:**
   - `bench/run.sh`, `bench/heap.sh`, `bench/scripts.sh` are not due: nothing under `crates/eml_heap`, `crates/eml_lir`, `crates/eml_core_ir`, `std/` or `bench/` changed.
   - `crates/eml_sched` changed, so the `bench/aot.sh` table and the app-size table are re-measured: `bash nix/runtime.sh`, then `bench/aot.sh` (valgrind, default devShell) on the last code commit's tree; the x86_64 Linux app-size row from `aot::link::size`'s stderr; the other three rows from CP-2's CI run (job `aot`), naming that run. If a table cannot be measured, the table replacement goes into a following commit `Measure par-linger`.
   - benchmarks.md 「`par`の計測」 (measured on this machine, i7-13700K, as its tables say [V: benchmarks.md:690 "機種、OS、rustc、valgrindは上の表と同じである" and the par-lockfree Close message]):
     - add an item for the flat loop: `m5_flat` whole, run part, CPU and voluntary context switches at N = 1, 2, 4 and 8, for 35a540ad and for the stage, from U4's `raw.txt`, with one sentence on the CPU method (the rusage sum of the child; exact to the microsecond, only the user/sys split is tick-based) and one sentence that builds differing only in code placement moved the flat loop at N = 4 by up to 2× through the steal count;
     - add the `sparse` row (CPU and wall, N = 4 and 8) from U4;
     - re-measure the wall-time items of the section (`bench/pfib.em 30`, `bench/pfib_coarse.em 30`, the size-40 copy `programs/m3_coarse40.em`, `programs/cnap8.em`, `programs/scan8.em`, `programs/pfib_cos.em`) at N = 1, 2, 4, 8 with `python3 -I docs/plans/2026-12-15-par-linger/bench.py ROW N 1 7 1 FILE [30] -- base="$BINS/base" close="$BINS/close"` (`m3_coarse40` with 21 runs), and replace their numbers with the `close` medians, naming the commit. The lingers change how these rows steal, so the 55fa70a7 wall numbers no longer describe the code. The instruction counts and the callgrind breakdown at N = 1 keep their commit (55fa70a7): the fork path at N = 1 is unchanged within GF's 2%.
     - If the size-40 row's N = 4 speedup changes, update the figures of the roadmap entry 「joinでの手伝い」 (計測) in step 5. If its 見直す条件 (below 0.8 N at N = 4) becomes met, add that to step 5's report.
   - If Close runs on the Mac (aarch64 macOS) as well: run `bench.py M5 N 1 7 1 programs/m5_flat.em -- base=<35a540ad> close=<Close tree>` for N = 1, 2, 4, 8 there and put the numbers in a separate aarch64 block of 「`par`の計測」. Report only; no line applies. Default: Close runs here only, and this item is skipped.
3. **status.md** :155: "取られた子を待つjoinは自分のworkerを止めて待ち" becomes "取られた子を待つjoinは、限った間回ってから自分のworkerを止めて待ち".
4. **architecture.md:** updated in U1-U3. Re-read the `eml_steps` and `eml_sched` sections only.
5. **roadmap.md:**
   - Delete the `par-linger` stage text (:37).
   - Rewrite the entry 「遅らせたfork」 (:364-367) without the stage name:
     - 後に回した理由, its last two sentences become (draft): "The slowness of a flat `par` at N >= 2 is the sleep and wake around steals. The join and search lingers removed most of it. What is left is the stealing of tiny children and one sleep and one wake per steal."
     - 計測: add the flat-loop numbers of U4 and of step 2, and the counting build's numbers at N = 2, 4 and 8 on the last code commit: build `diag` (0.7), then `for n in 2 4 8; do for i in 1 2 3; do timeout 120 "$BINS/diag" run --workers $n docs/plans/2026-12-15-par-linger/programs/m5_flat.em 2>&1 >/dev/null | grep DIAG; done; done`. Expected shape: at N = 8 about 32,000-37,000 steals per 1,000,000 forks, as many sleeps and handed-on wakes, 99.8-99.9% of L-2 lingers ending by seeing work, 7-15 joins blocking; at N = 2 no handed-on wake, and the run part following the steal count (92 ms at 25,800 steals, 118 ms at 46,900).
     - 見直す条件: delete "`par-linger`の後に、" from the first clause. Keep both clauses. The second (N = 8 above 3 × N = 1) is met: 6.1-6.9× whole and 7.3-8.2× run part were measured; write the Close numbers.
   - Add an entry under 「マルチコア対応」 (draft): "The linger's bound by time: the two lingers count pause instructions, and a pause has a different length on each machine." — 後に回した理由: "On x86_64, 1,000 pauses are close to the cost of one sleep and wake. A shorter pause only makes a worker sleep sooner and changes no result. Other machines are not measured." — 見直す条件: "On an aarch64 machine, the flat loop's run part at N = 2 is above 40%, or at N = 4 or 8 above 5%, of the same loop on the build before the lingers."
   - **Then stop and report to the user before committing:** the N = 8 / N = 1 ratio; the cause (one sleep and one handed-on wake per steal at N >= 4; steals of tiny children at N = 2, about 2 µs each, whose count decides the N = 2 time); the gate's N = 2 margin; any 「joinでの手伝い」 change from step 2; the open question of whether the next stage takes the latent-fork entry. The user decides; Close then commits.
6. **overview.md and README.md:** no change expected; check `grep -n "join" docs/overview.md` for a sentence the stage made false.
7. **CLAUDE.md:** no change (no rule or pointer changed).
8. **Delete** `docs/plans/2026-12-15-par-linger.md` and `docs/plans/2026-12-15-par-linger/`. First confirm that every row of 0.5 lives where its "Kept in" says.
9. **Commit message:**
   - what moved where in the docs;
   - the test changes by kind with reasons (section 5), naming the commits that made them;
   - the gate numbers (G1 per round, G1 context switches, G2 floors and ratios, G3) and GF;
   - the aot and app-size differences;
   - the line amendment AM-1 (UR-3, 2026-12-15): N = 2 at 60% and the judged context-switch row;
   - the arming departure (UR-1, 2026-12-15): arming after a taken job only; the carried-wake arm was measured and dropped (r1 data: sparse CPU +11-13% with both arms against +6% took-only; m5 N = 8 CPU 628-680 against 449-481 ms);
   - the latent-fork finding and the user's ruling on it (UR-2 and the step 5 report);
   - the 「段の列」 change: the stage text is deleted.

---

## 7. Prerequisites and acceptance

### 7.1 Prerequisites

| What | For | How to check | If missing |
|---|---|---|---|
| The default devShell (Verus, verusfmt, nextest, valgrind) | all; GV; Close step 2 | `nix develop -c cargo verus --version`; `nix develop -c verusfmt --version`; `nix develop -c cargo nextest --version`; `nix develop -c valgrind --version` → each prints a version | stop |
| `.#miri` devShell (nightly, Miri, TSan) | GM | `nix develop .#miri -c cargo miri --version` | stop |
| `objdump` | GF | `nix develop -c objdump --version`; else `nix shell nixpkgs#binutils -c objdump --version` | stop |
| `systemd-run --user`, `taskset`, `python3`, `uptime` | U4, GF, Close | `systemd-run --user --scope -q true && taskset -c 0 true && python3 --version` → exit 0 | stop |
| 14 GB of free memory for the gate and the long explorer rows | U2, U4 | `free -g` shows ≥ 16 GB available | stop |
| A quiet machine during U4 and Close's measurements | U4, Close | `uptime` 1-minute load < 1.0 before the run | wait |
| `gh` with push and `workflow` scope | CP-2, CP-3 | `gh auth status` | stop at CP-2 |
| The runtime libraries for `bench/aot.sh` | Close step 2 | `bash nix/runtime.sh` exits 0 | `Measure par-linger` later |

### 7.2 Baseline

On `main` @ 35a540ad with a clean tree, before S:
- G0 → exit 0. Known: `cargo test --workspace -q` passes (6,230 passed on the S2 tree, which adds tests; the base count is whatever it prints, with 0 failed).
- `cargo test -p eml_steps -p eml_sched -q` → pass.
- Build `$BINS/base` (0.7). After S: `timeout 60 "$BINS/base" run --workers 1 docs/plans/2026-12-15-par-linger/programs/m5_flat.em` exits 0.

If any is red, stop.

### 7.3 Amendments carried (approved with the plan)

- **AM-1 (UR-3):** the roadmap's line for this stage is amended. N = 2: the flat loop's run part falls by 60% or more in each of 3 rounds (was 70%). N = 4 and N = 8 stay at 95%. Added for N = 2, 4 and 8: the flat loop's voluntary context switches fall by 95% or more in each round. Both are judged against base and against `cand0` (C-14). The nested-row and `fib 38` line is unchanged (G2, with per-row floors).
- **AM-2 (UR-1):** the roadmap's stage text arms L-2 also on a carried wake. This stage arms it only after a taken job; the carried-wake arm is the fallback of 3.4.
- **AM-3 (UR-2):** the latent-fork entry's second re-look condition is not part of this stage's line; Close reports on it (6.2 step 5).

### 7.4 Completion conditions

- CC-1 U4: `GATE PASS` on a quiet machine, and GF against 35a540ad passes.
- CC-2 Kernel: GV passes on U2 and CI's `verus` and `explore` jobs are green; no new transition or claim.
- CC-3 Tests: section 5 exactly; every new test of 5(d) passes; GS clean in U1 and U3; GM rows and TSan pass with budgets met.
- CC-4 Docs: every row of 6.1 and the Close steps of 6.2 done; every row of 0.5 lives where "Kept in" says.
- CC-5 CI green at CP-2 and CP-3; the final review has no open finding.
- CC-6 The plan file and the appendix directory are deleted by Close.

### 7.5 Overall verification after Close

- G0, GP, GT on HEAD → exit 0.
- `git diff 35a540ad..HEAD --stat` touches only `crates/eml_sched`, `crates/eml_steps` and `docs/` (and nothing under `docs/plans/` at HEAD).
- `git diff 35a540ad..HEAD -- crates docs | grep -E '^\+.*docs/plans'` → nothing.
- CP-3: CI green and the final review closed.

### 7.6 Manual checks for the user

- Read step 5's report and rule on the latent-fork entry (UR-2).
- Optional: on the Mac, run `bench.py` for `m5_flat` at N = 2 (6.2 step 2) to see whether the linger helps there (O-5).

---

## 8. Risks and open points

| ID | Item | Impact | Settled by | Default |
|---|---|---|---|---|
| K-1 | G1 at N = 2 misses by code placement or load | U4 fails | quiet machine; 60% line (AM-1); measured 0.25-0.29 against 0.40 | stop 1; the user rules |
| K-2 | G1 fails at N = 4 or 8 | U4 fails | 3.4 | stop 1; carried-wake arm, then `LINGER` 3000, as an amendment if the user takes it |
| K-3 | G1 passes against base but not against `cand0` | the lingers would not be what helps | 3.3 | stop 1 |
| K-4 | G2 CPU above 1 + A | nested rows pay | read `join_waits` and claims with `count-patch.py`; try `LINGER` 300 | stop 1 |
| K-5 | sparse CPU above +10% (G3) | occasional stealers pay | reported (measured +4%) | open item to the user |
| K-6 | Verus cost of a variant a reviewer asks for | GV fails | keep the verified edit | stop 2 |
| K-7 | Explorer memory | `long_three…` above 8 GB | measured 5.28 GB | run under `MemoryMax=14G`, one at a time |
| K-8 | A new hook test is flaky | CI red | GS (300 runs); Fable's fix of R1 ran 900 group runs clean | stop 5 |
| K-9 | The flow test hangs on a regression elsewhere | 60 s nextest timeout instead of a named failure | only `lingering` is bounded; the others open on `Leave` (`Hook::opening`) | accept (O-1) |
| K-10 | GP, Miri, TSan or `nextest -j 1` shows an expected-value change nobody has run yet | unit stops | stop 4 | amendment with its kind |
| K-11 | The aot or app-size tables cannot be measured here | Close incomplete | `Measure par-linger` | separate commit |

Open points (each with a default):
- **O-1** Bound every latch wait of the new flow test with `WATCH` and a message, as `gates.rs` does (about 10 lines and a new 300-run stress). Default: not done; the hang cause is fixed by `two_held` and only `lingering` needs a bound.
- **O-2** One `WATCH` constant in `tests/support.rs` instead of three copies (`gates.rs`, `end.rs`, `par.rs`). Default: not done in this stage.
- **O-3** Push after U2 so CI's `verus` and `explore` jobs run during CP-1. Default: no; U2 runs GV and the explorer rows locally.
- **O-4** `forkpath.py` with `base2` as a control (void the check if `base2` against `base` is outside ±2%). Default: not done; GF's rounds alternate and were −0.7 to −1.3%.
- **O-5** The pause length and the stage's benefit on aarch64 and macOS are unmeasured. Default: accept; Close adds the time-bound roadmap entry with its condition, and the Mac block of 6.2 step 2 only if Close runs there.
- **O-6** The first clause of the latent-fork 見直す条件 (fork and take-back above 20% of N = 1) is not measured. Default: leave it; the fork path is unchanged.
- **O-7** `join_waits` changes meaning in `Finished`. Default: accept (unreleased).
- **O-8** `bench/run.sh`'s table is not re-measured (not due; its rows run at N = 1 and the fork path is within GF). Default: keep.

---

## Appendix A: main changes from review

Only what stops relitigation.

| Finding | Outcome |
|---|---|
| Re-measure the ceilings before building (roadmap 「進め方」) | Done on 35a540ad with a counting build: owner join waits plus fork wakes are 83.2% (N = 2), 96.6% (N = 4) and 96.5% (N = 8) of the run part; every ceiling reaches its line |
| The final kernel edit was not the verified one | `U2-kernel.diff` is exactly the edit Verus passed (fresh 1m24s, 0 warnings, cost check passed); the prototype's `Set::delist` change is gone |
| L-1 hook tests passed with a no-op linger | Dropped; replaced by unit tests of `linger`, `linger_join`, `work_shown`, the call-order text pin, and the gate's `cand0` column |
| Remove `join_try` and linger first (simpler) | Rejected by measurement (D-14) |
| The new flow test hung about 1 run in 30 with its neighbours | Fixed with `two_held`; C-12; GS in U1 and U3 |
| Kernel first left the unused entry for two commits | Order L-1, kernel, L-2 |
| G2's pooled floor let one noisy row widen every allowance | Per-row floors |
| N = 2 decided by placement and load more than by the design | Quiet-machine rule, no pass by rebuild, and the amended line with judged context switches (UR-3, AM-1) |
| Arm L-2 on carried wakes too | Took-only (UR-1): both arms pass the line, but the carried-wake arm costs CPU on sparse stealing (+11-13% against +6%) and at N = 8 |
| Benchmarks mixing machines | Not an issue: 「`par`の計測」 is measured on this same x86_64 machine; the Mac gets a separate block only if Close runs there |
| `Pass.took` could drift from the explorer mirror | Pinned by `the_search_entry_comes_only_from_the_item_just_run` |
