# par-lockfree: the final design (the deck, the kit and the hand)

This file and its three companion files are the whole design; nothing else is needed to plan or build the stage.

- `R-final-vx.rs`: the Verus experiment the gate G-0P builds on (822 lines, 30 verified, 0 errors). Section 5.1.
- `R-final-vx-fr.rs`: the Verus experiment of fallback F-R only (1,490 lines, 61 verified, 0 errors). Appendix C.
- `R-final-proto2-A.rs`: a verified copy of `proto.rs` with a deque in it, written for a neighbouring design (3,793 lines, 183 verified, 0 errors [V: rerun, Appendix D]). It is the proof scaffold for G-0P and the whole of fallback F-2's machine. Appendix D.

Base: main @ 7fbfaf74. Tags: [V: how] verified for this file, [D] taken from a document of the repository or from a measurement whose raw data is not in this appendix, [I] inferred. Times are on an i7-13700K under WSL2. MUST, MUST NOT and MAY are used in the conformance rows as requirements.

## 0. What is built

1. **The deck.** Each worker's pending forks live in a deck: one `SeqCst` atomic word (`top`, `bottom`) and one cell per level. A fork is a cell write, one `fetch_add` and one load. A join that finds its job is one `fetch_sub`. A thief takes the oldest level by one compare-and-swap, in a section of the victim's slot.
2. **The kit, the seat and the hand.** A worker's owner-only state (position, held job, depth, `owing`, serial counter, its cell handles, and their tokens) is its **kit**. The kit rests in the worker's **seat** in the board, behind today's grip. The worker's **hand** lifts the kit (one `swap`) for a run of forks and joins and lays it down (one `store`) before the worker next makes a kernel call that names it by index.
3. **Rule K.** No public kernel function takes two kernel values, and none has a `requires` beyond its value's `wf`. So a hand cannot be used with another board's or another worker's state: a call that pairs a hand with a second kernel value cannot be written, and a hand of another board acts on its own board only. No trust row, no run-time identity check.
4. **Not in the stage:** join-help, the result through the cell, lock-free cell jobs, any spin, linger or wake rule (C-26).

Settled; do not reopen:

| Question | Answer | Why |
|---|---|---|
| Kernel calls that take `&mut Hand` beside a slot | No | Verus cannot prove the two are of one board: vstd has no run-time identity primitive with a specification. The function is rejected with `precondition not satisfied` at the transition call [V] |
| A permanent hand with the position left in the seat (shut bit, carry mark, tray) | Not the design; fallback F-R only | It verifies in the small [V: `R-final-vx-fr.rs`] but needs 11 new transitions against 3, two more bits, a second flag per seat, and a changed claim. It repairs exactly one failure (section 7) |
| Segments that double, or a shared directory of cells | No | One allocation per level verifies with no arithmetic |
| A cap on a thief's repeats after `Raced` | No | No other continuation is a run of `proto`; measured rate is low (5.3) |
| A hand-over place for hands in `Run`, or an `issued` flag | No | A hand is a board handle, an index and an empty kit place; a second hand for one worker lifts nothing while the first holds the kit |
| M5 (the flat loop) at N >= 4 as a pass condition; a spin or back-off to help M5 | No | Its cost is operating-system sleeps and wakes around a steal, which the later stage `par-linger` removes (5.4) |
| The serial as the loan key | Level is the key; the serial is compared as a check | `stolen` makes a level below `top` name one stolen fork at a time |
| Cells | One allocation per level, with one handle in the kit and one in the slot | This form verifies in the kit experiment; segments were never verified |
| Unit order | One unit for the switch (U2). There is no separate "hand first" unit and no M1 number of the hand's own | With the kit behind today's grip, the hand alone changes no measured path, so it has no M1 number of its own, and level keys cannot coexist with serial keys in one `lent` |
| Cell memory | The cells are outside the eml heap and `max_bytes`; the spec says so; `Full` at 2^30 levels is `Internal` in every build | A level's cell holds a job the eml heap already counts (its closure word); the cell itself is scheduler state, like a slot's inbox |
| The M1 bar | M1 MUST fall at least 10% against both copies in every round (the roadmap's line). 20% is the design bar: if any round is under 20%, U2 stops before its commit and the user decides (F-4); the Close's commit message records that decision | Stated once; it is C-15 and F-4 |

## 1. The design

### 1.1 Three kinds of state


| State | Today | This design |
|---|---|---|
| Owner-only: position, held join job, pending forks' depth, serial counter | In the seat behind the grip (position, held job), or under the slot's lock (join jobs) | **The kit.** It rests in the seat behind the grip, or is lifted by the worker's hand. |
| The pending forks | `Open.joins` under the slot's lock, mirrored in `listed` | **The deck**: one `SeqCst` word per worker and one cell per level. |
| Shared by nature: inbox, `sleeping`, `woken`, `joining`, `lent`, cell jobs (`compute`), the ends | Under the slot's lock | Unchanged. |

### 1.2 The deck

- **The word.** `Board.seats[k].deck`: one `AtomicU64` (vstd `atomic_ghost`, so `SeqCst`), in its own 128-byte aligned struct (`#[repr(align(128))]` on a `struct_with_invariants!` struct is already used for `Seat` [V: `board.rs:144`]). Value `top * 2^32 + bottom`.
  - `bottom`: the number of the worker's pending forks. Only the owner changes it.
  - `top`: the number of those that are stolen and not yet settled.
  - A fork's **level** is `bottom` at its offer. Levels `top..bottom` are on offer; levels `0..top` are stolen.
- **The cells.** Level `i` has one cell, `Arc<PCell<Option<(u64, J)>>>` (serial, job), allocated the first time a worker reaches that level in a run and kept until the run ends. The slot's handle drops with the slot. The kit's handle drops with the kit: a lifted kit drops with its hand, and a resting kit is taken out of its seat and dropped by `Board::retire`, which `Run`'s drop calls (1.3). The kit holds one handle of each cell (`kit.cells: Vec<Arc<..>>`) and the slot holds another (`slot.cells`). Neither vector is shared. A cell whose permission is in the kit or in a slot's stash holds `None`, and a cell whose permission is in the word holds a job. `kit_ok` and `Slot::wf` state the first, the word's invariant the second, so `offer`'s write overwrites no job.
- **The permissions.** The word's ghost state holds the machine's token `deck[k]` and the permissions of the cells on offer. The kit holds the permissions of the levels at or above `depth` (above it while it owes). The slot holds the permissions of the stolen levels (`spare`).

The four operations, each one atomic operation on the word and one transition:

| Operation | Who, with what | Atomic operation | Result |
|---|---|---|---|
| `offer` | owner, kit lifted, no lock | `fetch_add(1)` | level `bottom` is on offer |
| `take` | owner, kit lifted, no lock | `fetch_sub(1)`; the old value decides | old `top < bottom`: the job. Otherwise `Stolen`; the word is `top == bottom + 1` and the kit **owes** |
| steal | thief, in a section of the victim's slot | load, then `compare_exchange(w, w + 2^32)` if `top < bottom` | the job at level `top`; `Empty`; or `Raced` |
| `settle` | owner, kit in the seat, in the section of its own slot that takes the `Joined` | `fetch_sub(2^32)` | `top` steps back; the level is free |

### 1.3 The kit, the seat and the hand

- **Kit** (`eml_steps`, crate-private fields). Exec: `at: At`, `held: Option<(u32, u32, u64)>` (owner, level, serial of the job the worker holds for another), `depth: u32`, `owing: bool`, `owed: u64` (the serial of the fork it owes for), `next: u64` (serial counter, only grows), `cells: Vec<Arc<Cell<J>>>`. Tracked: `hands[k]`, `held[k]`, `fork[k]`, and the kit's cell permissions. It replaces today's `Grip` and `Perm` (`board.rs:27-30`), which already carry `hands[k]` and `held[k]` together [V].
- **Seat.** `Seat.cell: PCell<Kit>` and `Seat.at: AtomicBool` whose ghost state is the cell's permission while the kit rests. The invariant on `at` says the resting kit is well-formed for this board and this index. `Seat.owner` is merged into the kit. `Board::pick` and `Board::place` stay, crate-private as today.
- **The end of the board.** vstd's `PCell` never drops its contents, so a kit resting in its seat would leak its vector and its cell handles. `Board::retire(&self)` picks every seat whose kit rests there, swaps an empty kit in, drops the old kit with its tokens and permissions, and leaves the seat picked. It fires no transition: worker `k` takes no further step, as when a lifted hand is dropped. It is total and may be called at any time and more than once; every later call that names a worker answers `At::Out` (`Misuse`, or `false` from `lift`). It follows Rule K: one kernel value, no `requires`.
- **Hand** (`eml_steps::hand::Hand`): `board: Arc<Board>`, `k`, and the lifted kit with the cell's permission, or nothing. `Board::hand(k)` is an ordinary constructor (it clones the board handle and makes an empty kit place); `WorkerCore::new` calls it. A second hand for one worker is harmless: its `lift` answers `false` while the first holds the kit. Public functions, each taking `&mut self` and plain data only:

| Function | Does | Answers |
|---|---|---|
| `lift()` | `pick` on its own board's seat, if not lifted | `bool`; `false` if the kit is not in the seat |
| `lay()` | `place`, if lifted | nothing |
| `offer(job)` | section 1.4 | `Done { serial, next }`, `Grow(job)`, `Misuse(job)` |
| `take(serial)` | section 1.4 | `Here(job)`, `Stolen`, `Misuse` |
| `lifted()` | reads its own field | `bool` |

- `At::Out` stays: it is the answer of a call that names a worker whose kit is lifted or already picked.
- **Rule K.** Every public function of `eml_steps` takes at most one kernel value (`Slot`, `Set`, `Hand`, or the shared `Board`), and its `requires` is that value's `wf` and nothing else. A value reaches another worker's or another party's state only through its own `Arc<Board>`.
  - A hand of another board lifts and lays on that board only.
  - A slot call that names worker `k` picks `k`'s kit from the slot's own board. If the kit is lifted, the call finds the seat empty and answers `Misuse`. If the caller's hand is of another board, the call finds its own board's kit and performs a step of that board's worker `k`. Either is a run of `proto`. No permission is used with a cell it does not belong to.

### 1.4 The operations


**Fork** (`fork::fork`): `fork_worker` and `mark` as now. Then `core.hand().lift()`, then `Hand::offer(job)`:

1. not lifted, or `kit.at != Work`, or `kit.owing`: `Misuse(job)`.
2. `kit.depth == kit.cells.len()`: `Grow(job)`. The shell lays the hand, calls `Slot::grow` on its own slot, lifts, and offers again.
3. `idle::step` from `Publish`, as `Slot::publish` does.
4. `s = kit.next; kit.next += 1`; write `(s, job)` into `kit.cells[depth]`.
5. `fetch_add(1)` on the word: transition `offer`. The position is `Idle { Pushed }`.
6. Load `waiting`: transition `probe`, unchanged.
7. `idle::step` with the probe. The position is `Work` or `Idle { PassOn }`. `kit.depth += 1`.

It answers `Done { serial: s, next }`. With `next == Work` the fork is over. Otherwise the shell continues as `idle::publish` does today (`PassOn`, `Wake`), through the laying accessor of section 1.6. `Policy::at(Label::Idle(Push))` is announced as today.

**Left** (`fork::take_own(core, s)`): `lift()`, then `Hand::take(s)`:

- not lifted, or `kit.at != Work`, or `kit.depth == 0`, or `kit.owing`: `Misuse`. Nothing changed.
- `fetch_sub(1)`: transition `pop`. `kit.depth -= 1`.
- old `top < bottom`: move `(serial, job)` out of the cell. `serial == s`: `Here(job)`. Otherwise `Misuse`: the kit is consistent (the level is popped and not owed), the job is not returned, and the shell ends the run with `Internal("a join's own job is behind a newer one")`. The job's closure word stays with the heap, as a listed job's does at a fatal end.
- otherwise: `kit.owing = true; kit.owed = s`; `Stolen`.

**Join after `Stolen`** (`fork::wait_join(core, s)`): as today, through the laying accessor.

- `Slot::join_begin(s)` picks the kit. It refuses (`Misuse`) unless `kit.owing && kit.owed == s`. The level is `kit.depth`. The rest is as today, with the level as the key of `want`.
- `Slot::join_take(at, s)` picks the kit, takes the `Joined` whose tag is `(kit.depth, s)`, moves that level's cell permission from the slot to the kit, does `settle` (`fetch_sub(2^32)`), and sets `kit.owing = false`, all in the one section.
- `Slot::join_stop` is unchanged. The kit still owes; the run is ending.

**Steal** (`Slot::scan_visit(k)`, in `Scan` and in `Foreign`; `k` is the thief's index, as today). In the one section of the victim's slot:

1. Pick the thief's kit and check its position, as today.
2. If the slot has a cell job, take the oldest, as today (`listed` is written in the section).
3. Otherwise load the victim's word.
   - `top >= bottom`: `Visit::Empty` (transition `scan_miss`, which now also needs the word read empty).
   - Otherwise one `compare_exchange`. Failure: place the thief's kit back unchanged and answer `Visit::Raced`. No transition fired; nothing changed.
   - Success: transition `scan_take_join` or `foreign_join`, in the compare-and-swap. Then, still in the section: move `(serial, job)` out of `slot.cells[top]`, keep the cell's permission in the slot, `lent.add(top)`, set the thief's `kit.held = (victim, top, serial)`.

- **`Raced`.** The shell repeats the visit of the same slot in a new section, after whatever it checks between two visits. The kernel's scan position did not advance (`visits` in `proto` fixes the order of a scan, so no other continuation is a run of `proto`). There is no cap and no constant.
- **Order rule change.** A visit takes the victim's oldest cell job first and a fork only if there is none. Today it takes the older of the two by a shared serial. An owner always takes its own fork back at its join, so a slot with a steady supply of cell jobs delays a thief's help with its forks and nothing else.
- A visit to an ended slot takes from its deck as it takes from its list today. Jobs left in cells at a fatal end are never run.

**Send of the result** (`Slot::send_joined(h, notice)`): as today. The tag the kernel keeps beside the notice is `(level, serial)` from the thief's `kit.held`.

The owner is never in the sleeping form when a `Joined` is sent: a sleeping worker has depth 0 and owes nothing (`rests`), so no worker holds a job of its (`stolen`, `holders`). The property `lent_has` gives the kernel this fact, `Slot::send_joined` has no branch for a sleeping owner, and the machine has one step, `send_joined`.

**Growth** (`Slot::grow()`, on the worker's own slot, kit in the seat): picks the kit; at `2^30` levels answers `Full`; otherwise makes one cell, pushes one handle to `kit.cells` and one to `slot.cells`, fires `grow`, and gives the kit the cell's permission. The shell turns `Full` into `Internal("a deck ran out of levels")`.

**Item close**: `fork::unjoined` is `Board::pending(k)`: one load of the word, non-zero. No lock, no kit.

- **What the check now finds.** The word is non-zero while a level is on offer, stolen and not yet settled, or owed. So the check also finds an item that returns `Ok` after one of its forks was stolen and never joined. Today such an item passes this check: `Run::unjoined` reads `newest_join`, and a stolen job has left the list [V: `run.rs:1011-1013`]. It is found later by the `Joined` rules: the loop's `Internal("a joined notice reaches the loop")` (`core.rs:544`), the last pass counting the `Joined` as left work, and `finish`'s `"a joined notice is left at the end"`. After the stage the item close records `Internal("an item returns with a fork it did not join")` first, and `Run::record` keeps it.
- **No `Joined` reaches a take of the inbox.** A worker's notices are taken only at depth 0 with nothing owed (`drain`, 3.2). Then `agree` gives `top == 0`, and `stolen` says that no level is a key of `lent[k]` or the level of a `Joined` in `joined[k]`. This is a proved statement of its own, the claim `a_worker_without_a_fork_has_no_loan` (3.3), so that the spec's sentences and the tests below do not rest on a reading of `stolen` [I: G-0P proves it]. A take with a fork pending is refused before it reads the inbox (Notices, above). So three paths of the shell are not reached in any run: the loop's `Joined` arm (`core.rs:544`), the last pass's counting of a `Joined`, and `finish`'s `"a joined notice is left at the end"`. For `finish`: it checks only a run without a stop, and a `Joined` in an inbox means `top > 0` for its worker, whose item then either returned `Ok` (the item close recorded a stop) or returned a `Halt` (`drive.rs:375` recorded one).
- **The three arms stay, with their code and messages unchanged.** The notice type keeps `Joined`, which a join takes, so each `match` needs the arm. The arm's answer stays `Internal`, not a panic and not `unreachable!`: the claim is about the machine, and the shell's answer to a kernel that broke it is a run error (C-27). The spec keeps the sentences that say what the arms do and gains the reason they are not reached (section 2; section 8, U2).
- **An `exit` with a fork taken and not joined still does not fail.** Real code ends such an item with `Halt::Stopped`, so `drive.rs:375` records `Cause::Halt` first. The thief's `Joined` arrives later or never. The worker's last pass is refused, because its deck is not zero, and that refusal is recorded after the item's stop (Notices, above). The run keeps its stop and its exit code. The spec's sentence at `scheduler.md:373` keeps this promise with the new reason, and `end.rs` `a_late_joined_notice_does_not_fail_an_exit` keeps pinning it (section 10).
- **Programs are not affected.** Generated code joins every fork before its item returns `Ok`. `exit` and an uncaught `Panic` end an item with `Halt::Stopped`, and item close runs only after `Ok` [V: `drive.rs:342-380`; docs/spec/native.md:213-214].
- `fork::take_own` keeps returning its fault to its caller, as today. So `tests/par.rs` `a_none_behind_a_newer_join_is_an_internal_error` keeps its expected values: `take_own` gives `Err(Internal("a join's own job is behind a newer one"))`, and the run's stop is the item's `Halt`.

**Roam, park, verdict entry**: `Slot::roam`, `Slot::park` and worker 0's park read `kit.depth` and `kit.owing` where they read `open.join_count()` today, and answer `Misuse` unless both are zero. The rule is the same for every worker, the main worker included. An item that returns with a fork pending is already an `Internal` error [V: `drive.rs:348`], and a join wait is not a park.

**Run end**: `open_left` also loads every word.

**Notices**: `Slot::take_notices` picks the kit and answers `None` unless its depth is 0 and it owes nothing, as it does today while the worker waits at a join. A worker takes its notices between items, where both hold.

- **The last pass is the one caller that is not between items.** `Run::last_pass` (`run.rs:366`) takes the inbox once after the loop returned, and so also after a cut that left levels pending or owed. There the kernel refuses, and `last_pass` records `Internal` and drops the inbox unread, as it does today for a refused take (docs/spec/scheduler.md 「runの終わり」: the last pass records nothing "except when the kernel refuses it").
- **That record never becomes the run's stop.** After its loop a worker's kit has depth above 0 or owes only if its item was cut, panicked, or returned without joining. Each of these records the worker's own stop before the Leave step: `drive.rs:375` records `Cause::Halt` for every `Halt` an item returns, `end_of_loop` records the panic (`sequence.rs:884`), and `drive.rs:348` records the unjoined fork. `Run::record` keeps the first cause (`run.rs:328`) [V: read]. So a run that ends by `exit`, by a stop bit or by another worker's error while this worker has forks pending ends with the cause it has today.
- **The message.** The shell's text for the refusal becomes `"a worker takes its notices with a fork pending"` (today `"a worker takes its notices while it waits at a join"`), because the refusal now also fires at depth above 0. Section 10 lists the tests that read it.

**Cell jobs**: `Open` keeps only `cells`. `Slot::publish` and `take_detached` stay sections. `listed[k]` counts cell jobs.

### 1.5 What each party sees


| Party | Sees |
|---|---|
| Thieves | Every pending fork of every worker, the main worker's included, oldest first, at any moment: during a C call, a long built-in, a `decref` cascade, or while the OS has descheduled the owner. |
| The owner | Its kit and its own word. It takes its slot's lock on this path only to grow and after `Stolen`. |
| Sleepers, wakers, senders, cancellation, monitor | Unchanged calls. |
| The verdict | `Lists` unchanged. A worker with pending forks is inside an item. The machine carries "a sleeping, roaming or judging worker has depth 0 and owes nothing" (`rests`, section 3.2). |
| The main worker | No exception. It offers on its own deck, never steals, and parks only at depth 0. |

### 1.6 The shell (`eml_sched`)

- `WorkerCore::new` calls `Board::hand(k)` and keeps the hand as a field. `Run` holds no hand and has no hand-over place.
- **The laying accessor, and what it guards.** Every call of worker-thread code that reaches an index function of `Slot`, `Set` or `Board` goes through one accessor of `WorkerCore` that takes `&mut self` and lays the hand if it is lifted. Today's `core.run()` (`core.rs:423`, used 26 times in `drive.rs`, `fork.rs` and `idle.rs` [V: grep]) becomes that accessor.
  - A read of `Run` that makes no kernel call (a policy hook, a counter, `record`) may bypass it through a second, plain accessor.
  - The fork path uses `core.hand()` and does not go through it.
  - A handle cloned from the accessor (`let run = core.run().clone()`, `idle.rs:64, 213, 259, 335`) stays valid for index calls until the function returns, because no function of `idle.rs` runs an item, a job or a fork while it holds one [V: read]. U2 keeps that true and section 9 lists the sites.
  - A breach (an index call with the kit lifted) is `Misuse`, which the shell records as `Internal`. It is never unsafe.
- `WorkerCore`'s drop lays the hand. The Leave step (`sequence.rs:890`) lays, through `E::with(this, ..)`, before `Run::leave(k)`.
- `Run`'s `Drop` calls `Board::retire`, and nothing else calls it. Every `WorkerCore` and its `Mailer` hold an `Arc<Run>`, and `WorkerCore`'s `Drop` lays the hand before any of its fields drops. So when `Run` drops, every kit of the run rests in its seat, and no slot call can follow, because the slots are `Run`'s own. `Run` does not need the board to be unique.
- `left_without_running` (`sequence.rs:905`) needs nothing: no core exists and the kit was never lifted.
- The fatal path: the cut returns to `drive`, which goes on through the accessor; a Rust panic reaches the Leave step or the core's drop.
- The full table of index sites, with each index argument's origin and thread, is section 9. No site names another worker whose kit can be lifted [V: section 9]. If U2 finds one, that is fallback F-R.

### 1.7 What does not change


Language, IR, code generator, frames, `Ctx`, `eml_heap`, `eml_extern`, `eml_native`, `eml_jit`, `eml_aot`, the ABI, `Record` (56 bytes, its serial), `Job` and `Done` (the thief's serial travels in its kit, not in the job), the sleep protocol, the verdict, the code of the end of the run (1.4, Item close, says which of its `Joined` paths a fork no longer reaches), cell jobs, the trust list.

### 1.8 Roadmap texts written at Close, not built

Into docs/future/roadmap.md, in Japanese.

**The rule for their figures.**
- A figure that describes the build is measured on the Close's tree by the Close's own measurements, and replaces the value in square brackets below. The bracketed values are the base's (7fbfaf74) and are here for comparison only.
- A figure from a throwaway or from a build with counters stays as written, and the text calls it that.
- The written text names no closed stage and no "before". After the Close deletes its own bullet from 「段の列」, the name `par-lockfree` appears nowhere under `docs/` (roadmap 「進め方」, Close steps 1 and 5; U4's grep checks it). So `par-linger` is written with no premise, and its measurements are stated as measurements of the build.

1. 「段の列」: the stage `par-linger`, as the first entry of the list:

   > `par-linger`: a worker does not sleep for a wait it can expect to be shorter than a sleep. Two rules. A join whose child was taken looks again for the child's value for a bounded stretch before it waits. A taker that has just run a job taken from another worker, or that a carried wake woke, searches for a bounded stretch before it enlists as a sleeper; it is counted in `searching` while it does, and it reads the other workers' decks and `listed` counts without a lock. Measured with a loop of 1,000,000 flat `par`s of two constant children: the whole process takes [78 ms] at N = 1, [433 ms] at N = 2, [13.1 s] at N = 4 and [17.0 s] at N = 8. On a build with counters, the owner's join waits and the wakes it passes on are 80% of the time at N = 2 and 97% at N = 4 and 8; these are the ceilings. A throwaway with both lingers in the shell takes 82 ms at N = 2, 110 ms at N = 4 and 423 ms at N = 8, and moves no nested row (`pfib 30`, the coarse recursion, the `Std.Par` rows) and no CPU time of a program that steals nothing. Line: the run part of the flat loop falls at least 70% at N = 2 and at least 95% at N = 4 and N = 8 against the build the stage starts from, in each of three rounds; the nested rows and `fib 38` at N = 8 are not slower, and their CPU time is not higher, beyond `max(5%, 2 x floor)`. The design re-measures the ceilings before the prototype, and closes the stage without building if a ceiling is under its line. Design questions: the one new entry edge of `idle::step` and its proof, with the shell-only form as the fallback; the two bounds; which wakes arm the linger; whether a `Raced` visit counts against the bound. Premise: none. Design: docs/spec/scheduler.md 「眠りと起こし」 and 「`par`のforkとjoin」.

   The four bracketed times are replaced by the Close's own: the median of 5 whole-process runs of `m5_flat.em` (section 13) at each N, in one scope. This is a record, not a gate: M5 at N >= 4 is no pass condition (C-26). The counters' shares and the throwaway's times were taken on the base and are not re-measured; the entry's own design re-measures them before it builds anything.

2. 「その後の項目」, under the scheduler's entries:

   > Latent forks (a fork stays private to its worker until a clock of function entries promotes it): the fork then costs neither a mark nor a publication.
   > - 後に回した理由: it taxes every function entry (`fib 38` +4.4%), moves `Heap::share` from the fork statement to a safepoint, pins a register across every entry into generated code, and leaves forks hidden during stretches without a function entry, which no claim covers. The slowness of flat `par` at N >= 2 is not its reason: that is the sleeps and wakes around a steal, and `par-linger` removes them.
   > - 計測: on a throwaway, the run part of cutoff-2 `pfib 30` at N = 1 falls 47% against a build whose fork takes the slot's lock (the deck: [23.7 to 24.3%]), and the flat loop takes 35 ms at every N (the deck: [78 ms] at N = 1).
   > - 見直す条件: after `par-linger`, a measured program whose run part at N = 1 is more than 20% fork and take-back, or a flat loop that is still more than 3 times its N = 1 time at N = 8.

   The Close replaces the first bracket by the shipped deck's M1 range from its own G-M run, and the second by its own flat-loop time at N = 1.

3. 「その後の項目」, under 「ネイティブ化」: splitting the entry check's `bor` chain. The entry check reads several conditions through one chain of `bor`s, and splitting the chain is a code-generator change.
   > - 後に回した理由: it is independent of `par`'s fork and join, and it changes generated code, which the work on the deck does not touch.
   > - 計測: on a throwaway, splitting the chain made `fib 38` 3.3% faster.
   > - 見直す条件: when a stage changes the entry check or the code of a function's entry.

   Roadmap 「進め方」 requires both nested bullets for every item put off. The text names no stage. The 3.3% is a throwaway's figure, and it stays as written (the rule above).

Not written: the result through the cell and lock-free cell jobs. They are not work this stage put off: no measured row asks for them (`cnap8`, `cnap`, `scan8` are at base, 5.3), so they get no 「その後の項目」 entry, and the Close's commit message says so. 「joinでの手伝い」 keeps its existing entry; the Close updates a figure in it that the stage moved.

## 2. The spec rules


What docs/spec/scheduler.md 「仕事の一覧」, 「`par`のforkとjoin」 and 「眠りと起こし」 say after the stage:

1. **The deck.** Each worker has a deck: one word holding `top` and `bottom`, and one cell per level. Levels `top..bottom` are on offer. The word is read and written only by `SeqCst` operations of the kernel.
2. **The kit and the hand.** A worker's position, the job it holds for another, its depth, its serial counter and its handles of the cells are its kit. The kit rests in the worker's seat or is lifted by the worker's hand. Only a lifted kit forks and joins; every other kernel call picks the kit from the seat and answers misuse if it is not there.
3. **Fork.** A fork writes its job into cell `bottom` and adds 1 to the word. Then it reads `waiting` once and passes a wake on if a worker sleeps and none searches.
4. **Join.** A join subtracts 1 from the word. If the old value had `top < bottom`, the job is the join's and runs in the parent's frame. Otherwise another worker took it, and the join waits for its `Joined`.
5. **Steal.** A visit, in one section of the visited slot, takes the oldest cell job if there is one. Otherwise it reads the deck's word and, if `top < bottom`, adds 1 to `top` by one compare-and-swap and takes the job at level `top`. If the compare-and-swap fails the visit changed nothing and is made again. The repeat has no bound.
6. **The stolen join.** The section that takes the `Joined` of level `bottom` subtracts 1 from `top`. Until then the owner forks nothing.
7. **Rest.** A worker roams, parks or judges only with no pending fork and nothing owed.
8. **Growth.** A level's cell is made the first time the worker reaches it, in a section of the worker's slot, and stays until the run's state is dropped. A deck has at most `2^30` levels. The cells are outside the eml heap and `max_bytes`: about 80 bytes for each level a worker ever had pending at once.

Sentences that go away: "一覧のどの操作も、その欄のlockの1つの区間でのカーネルの呼び出しである" (for join jobs); "ほかのworkerがもう持つ仕事と同じ通し番号のjoinの仕事を取ること" in the list of refusals (a level below `top` cannot be stolen again, by `stolen`); the age order across the two kinds of job; the two sentences that say a `Joined` an item left without joining is found by the `Joined` rules (`scheduler.md:151`, from "ループが受け箱を取るとき" to the end of the paragraph, and the last sentence of `:153`), because the item close now finds every fork that was not joined (1.4, Item close). Section 8 (U2) gives what replaces them. The sentences that say what the three `Joined` arms do stay (`scheduler.md:64`, `:374`), and `:373` keeps its promise with a new reason. docs/future/multicore.md:44 ("There is no deque") and :407 ("There are no lock-free structures") are rewritten.


## 3. The proof plan

### 3.1 Method

Unchanged: one transition is at most one operation on one state-carrying atomic word, plus state under the one lock the caller holds, plus the caller's kit [D: docs/implementation/architecture.md 「`eml_steps`の内部」]. The deck's part of the machine is taken from `R-final-vx.rs` (its machine `gk`: fields `edge`, `own`, `shelf`; invariants `stolen`, `agree`, `cells`; transitions `push`, `pop_here`, `pop_stolen`, `back`, `steal`, `grow`).

### 3.2 The machine (`proto`)


Fields:

| Field | Sharding | Held by |
|---|---|---|
| `deck: Map<nat, DeckG>`, `DeckG { top, bottom, ids: Map<nat, CellId> }` | map | the word's ghost state |
| `fork: Map<nat, ForkG>`, `ForkG { depth, owing, cells: Seq<CellId> }` | map | the kit |
| `SlotG`: loses `joins`; gains `cells: Seq<CellId>` and `spare: Set<nat>`; `lent`, `joined`, `want` keyed by level | | the slot |
| `held: Map<nat, Option<(nat, nat)>>` (owner, level) | map | the kit, as today |
| `deck1: Map<nat, DeckG>` | not tokenized | nobody; the decks when the last `Own` read `running` |

Transitions. Today: **64** [V: `grep -c '^\s*transition!{' crates/eml_steps/src/proto.rs`]. After: **66**: 3 new, 13 of today's changed, 1 deleted, 50 unchanged. The key of a loan is the fork's **level**, a `nat`, where today it is the serial `sr: u64`.

| Transition | Change | Fired in |
|---|---|---|
| `offer(k)` (new) | `remove hands -= [k => Pos::Work]`; `remove fork -= [k => let f]`, needs `!f.owing`, `f.depth < f.cells.len()`; `remove deck -= [k => let d]`; `bottom + 1`, `ids[bottom] = f.cells[depth]`, `depth + 1`; position `Idle { Pushed }`, exactly as `push` leaves it | the `fetch_add` |
| `pop(k)` (new) | `have hands >= [k => Pos::Work]`; needs `depth >= 1`, `!owing`; `bottom - 1`, `depth - 1`, `owing = (top >= bottom)` (the old values) | the `fetch_sub` |
| `grow(k, c)` (new) | appends `c` to `fork[k].cells` and `slots[k].cells` | the section, no atomic |
| 1. `push(k, join)` | loses the `join` parameter and the `joins` update: cell jobs only | as today |
| 2. `take(k, join)` | loses the `join` parameter, `join ==> s.joins > 0` and the `joins` update: cell jobs only | as today |
| 3. `scan_take_join(k, j, sr)` | no `sr`. Needs `deck[j].top < deck[j].bottom` in place of `s.open > 0 && s.joins > 0 && !s.lent.dom().contains(sr)`; `top + 1` on `deck[j]`, `slots[j].spare += {top}`, `lent += {top => k}`, `held[k] = Some((j, top))`. `open` and `listed[j]` are not touched (they count cell jobs) | the compare-and-swap |
| 4. `foreign_join(k, j, sr)` | the same changes | the compare-and-swap |
| 5. `scan_miss(k, j)` | also `have deck >= [j => let d]` and `d.top >= d.bottom` | the load of the word |
| 6. `send_joined_sleeping(h, t, sr)` | deleted. It cannot fire: `lent_has` proves the owner of a held job is not sleeping | |
| 7. `send_joined_awake(h, t, sr)` | renamed `send_joined(h, t, lv)`; parameter `lv: nat` in place of `sr`; `held[h] == Some((t, lv))`, `joined.push(Some(lv))`, `lent.remove(lv)`; nothing else | as today |
| 8. `join_begin(k, sr)` | no `sr`. `have fork >= [k => let f]`, needs `f.owing`; `s.lent.dom().contains(f.depth)` in place of `contains(sr)`; `want = f.depth` | the section |
| 9. `join_take(k, at, sr)` | no `sr`. `remove fork`, needs `f.owing` and `s.joined[at] == Some(f.depth)`; `remove deck`, `top - 1`; `spare -= {depth}`; `owing = false` | the `fetch_sub(2^32)` |
| 10. `drain(k)` | also `have fork >= [k => let f]` and `f.depth == 0 && !f.owing`. Without it a drain could drop the `Joined` of a stolen level and break `stolen`'s second sentence [I]. The exec `Slot::take_notices` picks the kit and refuses otherwise | the section |
| 11. `roam(k)` | `s.joins == 0` becomes `have fork >= [k => let f]`, `f.depth == 0 && !f.owing`; `s.lent.len() == 0` stays | as today |
| 12. `park_begin(k)` | also `have fork >= [k => let f]`, `f.depth == 0 && !f.owing`, for every `k` (the main worker's park from `Work` is this transition) | as today |
| 13. `park_zero()` | also `have fork >= [0 => let f]`, `f.depth == 0 && !f.owing` | as today |
| `own_running()` | also `update deck1 = pre.deck` | as today |
| the other 50 | unchanged. Where one writes the type `Option::<(nat, u64)>` for `held`, the annotation becomes `Option::<(nat, nat)>` and nothing else | |

Types that change: `held: Map<nat, Option<(nat, nat)>>`; `SlotG.lent: Map<nat, nat>`; `SlotG.joined: Seq<Option<nat>>`; `SlotG.want: nat`; `SlotG.joins` is deleted; `SlotG.open` counts cell jobs only; `SlotG` gains `cells` and `spare`. The lemmas of `proto.rs` that mention `joins` (`proto.rs:1184, 1204, 1215`) lose those conjuncts.

Other items of `proto.rs` that change with the key's type or with `joins`, beside the transitions [V: grep of `sr: u64`, `(nat, u64)` and `joins` in `proto.rs`]:
- the property `lent_has(h, t, sr: u64)` (`proto.rs:2541`, one of the file's four `property!` items): its parameter becomes `lv: nat`, and its `have held >= [h => Some((t, lv))]` follows. It also asserts `!s.sleeping` for the owner's slot;
- the lemmas `lend_kept` (`:1108`) and `joined_kept` (`:1236`): their `sr: u64` parameter becomes a level, and `lend_kept`'s `joins - 1` and `joins > 0` (`:1125, 1129`) go with the field;
- the `*_inductive` functions of the changed transitions: their parameter lists follow the transitions';
- `SlotG`'s initial value (`joins: 0`, `:46`) and the doc comment at `:16`, which names `joins`. G-names and G-0P's `joins` grep print nothing only when the comment is rewritten too.

Invariants. Today: **26** [V: `grep -c '#\[invariant\]' crates/eml_steps/src/proto.rs`]. After: **32**: 6 new, 6 rewritten, 20 carried. Origin is against today's `proto.rs`: **carried** (text unchanged), **rewritten** (today's invariant with a changed statement), **new**.

| Invariant | Statement after the stage | Origin | Status |
|---|---|---|---|
| `agree` | `deck[k].bottom == fork[k].depth`; `depth <= cells.len()`; `!owing ==> top <= bottom`; `owing ==> top == bottom + 1 && depth < cells.len()` | new | [V: `R-final-vx.rs`] |
| `cells` | `fork[k].cells == slots[k].cells`; for `top <= i < bottom`, `deck[k].ids[i] == fork[k].cells[i]` | new | [V: `R-final-vx.rs`] |
| `stolen` | `slots[k].spare` is exactly the levels below `deck[k].top`. Every level below `top` is a key of `lent[k]` or the level of a `Joined` in `joined[k]`, never both, and no other level is either. No level's `Joined` is in `joined[k]` twice (`once`) | new. It is the named invariant of the thief's section: it holds from the instant of the compare-and-swap, because the steal's transition changes the word, `spare`, `lent` and `held` together | first sentence [V: `R-final-vx.rs`]; second [I: G-0P] |
| `owes` | `slots[k].joining ==> fork[k].owing && slots[k].want == fork[k].depth` | new. With `agree` it gives "a join wait has no level on offer". The second half is what lets `world::blocked`, which reads `want`, mean that the waiter cannot take its `Joined`. | [I: G-0P] |
| `rests` | `slots[k].sleeping`, or `roaming(hands[k])`, or `hands[k]` is a verdict position, implies `fork[k].depth == 0 && !fork[k].owing` | new. It is what makes the verdict's "every list is empty" cover the decks | [I: G-0P]. A weaker form (`dasleep`: takers only, emptiness; `shuts`: roaming, emptiness) verifies in `R-final-proto2-A.rs` [D] |
| `rests1` | `k < n && slots1[k].sleeping ==> deck1[k].top == 0 && deck1[k].bottom == 0` | new. `rests` and `agree` at t1 | [V: G-0P] |
| `shape` | today's text, plus `forall\|k: nat\| self.deck.dom().contains(k) <==> k < self.n` and the same for `fork` | rewritten | [I: G-0P] |
| `guard` | `j < n && (slots[j].open > 0 \|\| deck[j].top < deck[j].bottom) ==>` today's three disjuncts, unchanged | rewritten (hypothesis widened). `offer` leaves the position at `Idle { Pushed }`, so `carrying(hands[j])` holds between the fork's `fetch_add` and its probe, as it does for `push` today | [I: G-0P]. `dguard` in `R-final-proto2-A.rs` is the form with a `fresh` disjunct [D] |
| `holders` | `t < n && held[t] is Some ==> { let (o, lv) = held[t]->Some_0; o < n && slots[o].lent.dom().contains(lv) && slots[o].lent[lv] == t && !slots[t].sleeping && stamp.dom().contains(t) && stamp[t] < tick }` | rewritten: `lv: nat` (a level) in place of `sr: u64`; nothing else | [I: G-0P] |
| `lenders` | `forall\|o: nat, lv: nat\| o < n && slots[o].lent.dom().contains(lv) ==> slots[o].lent[lv] < n && held[slots[o].lent[lv]] == Some((o, lv))` | rewritten: the binder's type | [I: G-0P] |
| `joiners` | `k < n && slots[k].joining ==> slots[k].lent.dom().contains(slots[k].want) \|\| slots[k].joined.contains(Some(slots[k].want))` | rewritten in types only (`want: nat`, `joined: Seq<Option<nat>>`); the text is today's | [I: G-0P] |
| `roams` | `k < n && roaming(hands[k]) ==> slots[k].lent.len() == 0` | rewritten: `slots[k].joins == 0` is deleted; `rests` says the rest | [I: G-0P] |
| `stamps` | today's text | carried. It reads only the owner half of `held` | |
| `asleep`, `lists`, `lengths` | today's text | carried. `open` now counts cell jobs only; the decks are covered by `rests` | |
| `counts`, `waits`, `members`, `popped`, `wakes`, `carriers`, `scans`, `hold_rests`, `calm_means`, `left_means`, `join`, `rouse`, `trace`, `trace1`, `at_t1`, `ends` | today's text | carried | |

Known from `R-final-proto2-A.rs` (Appendix D) [D], to save the implementer the search:

- The fork needs `hands[k] == Work`: without it the machine is not inductive (a sleeping taker could fork). Here `offer` removes `hands[k] => Pos::Work`, so it has the fact.
- `scan_miss` needs the visited deck read empty, and `roam` needs the own deck empty (here: depth 0 and nothing owed).
- A lemma that a thief's take keeps the predicate `rescued` is needed for `guard` over the two steal transitions: `dlend_kept` in that file.

How ended and left slots are treated: as today. `guard`'s first disjunct ("`j` is a taker that is not asleep") holds for a worker that left the loop with levels on offer, because it is not in the sleeping form; the claim excludes that state by its hypothesis "no worker has left the loop", as it does for listed jobs [V: read the comment on `guard`, `proto.rs`]. `rests` speaks of sleeping, roaming and judging positions only, so the leaving path, which goes from `Work` at any depth, is not constrained. `park_begin` and `park_zero` keep `!s.ended`.

### 3.3 The world and the claims (`world.rs`, `claims.rs`)

**`world.rs`.** It proves `world::agrees` over every step of `proto`, and `claims.rs` reads it (1,611 lines, 71 proof functions [V: grep]). It names no `joins`, but it matches steps by name and arity and reads `lent`, `held`, `joined` and `want` [V: grep: `Step::push(_, _)`, `Step::take(_, _)`, `Step::scan_take_join(_, _, _)`, `Step::foreign_join(_, _, _)`, `Step::join_begin(_, _)`, `Step::join_take(_, _, _)`; `the_rest_frames` (`world.rs:369`), which sends each named step to a group lemma and every other step to a default arm; `lent_to` at `world.rs:1509`]. The stage changes this and nothing else in it:

- the patterns of the six steps whose arity changes;
- the three new steps are carried by each dispatch over steps: `offer` as `push` is (it moves `hands[k]` exactly as `push` does, so it joins `push`'s group where `push` is named), and `pop` and `grow` by the default arm or by a group of steps that move no position, whichever verifies. They change `deck`, `fork` and the slots' `cells` and `spare` only, which `World`, `frames` and `agrees` do not read [I: G-0P];
- `lent_to` and its callers take the level's type (`want: nat`); their text is today's.

`World` gains no field and `agrees` keeps its text [I: G-0P]. The costs of `world.rs`'s proofs move when declarations are added to the crate (docs/implementation/testing.md 「`eml_steps`の検証」), so G-0P verifies and measures `world.rs` and `claims.rs` over the new machine, not `proto` alone.

**The claims.**

1. `no_listed_job_is_stranded`: hypothesis widened to "a cell job is listed or a level is on offer" (`s.slots[j].open > 0 || s.deck[j].top < s.deck[j].bottom`); `ensures` text unchanged. Coverage is every pending job: a pending fork is on offer or stolen, and no third state exists.
2. `the_verdict_ends_only_when_quiet`: one `ensures` row is added after row 3's `slots1[j].open == 0`, which now speaks of cell jobs only: `forall k. k < s.n && !(s.hands1[k] is Left) ==> s.deck1[k].top == 0 && s.deck1[k].bottom == 0`. It follows from `rests1` and row 1. The other verdict claims are unchanged. The per-state form is a claim of its own:
   - **New claim `a_resting_worker_has_no_fork(s, k)`.** `requires`: `s.invariant()`, `k < s.n`, and `s.slots[k].sleeping`, or `proto::roaming(s.hands[k])`, or `s.hands[k]` is a verdict position. `ensures`: `s.fork[k].depth == 0 && !s.fork[k].owing && s.deck[k].top == 0 && s.deck[k].bottom == 0`. It follows from `rests` and `agree` [I: G-0P].
   - **What it does not cover.** The deck of a worker that has left the loop. Today row 3 covers such a worker's join jobs through `open`; after the stage the levels a left worker still has are read by the shell at the end of the run (`open_left`, 1.4), not by a claim. A worker leaves only after END is up (ST-1), and a verdict after END decides nothing a run's success rests on. The new row of the verdict claim excludes a left worker for the same reason. The spec's 「証明すること」 says this in these words; it is the one place where a proved statement gets narrower.
3. **New claim `a_worker_without_a_fork_has_no_loan(s, k)`.** `requires`: `s.invariant()`, `k < s.n`, `s.fork[k].depth == 0 && !s.fork[k].owing`. `ensures`: `s.deck[k].top == 0 && s.deck[k].bottom == 0`, `s.slots[k].lent.len() == 0`, and no element of `s.slots[k].joined` is `Some`. It follows from `agree` and from `stolen`'s second sentence [I: G-0P]. It is the statement 1.4 (Item close) rests on: `drain` requires its hypothesis, so a take of the inbox never finds a `Joined`. It also keeps `stolen`'s clause "no other level is either" from being weakened unnoticed, because without that clause this claim does not verify.
4. The other claims are untouched.

### 3.4 The exec level

- `Kit::wf(board, k)`: its tokens are of the board's instance and of key `k`; exec fields equal the tokens' values; `cells[i].id() == fork[k].cells[i]`; the permissions it holds are exactly those of levels `depth + (owing ? 1 : 0) ..`, with matching ids. [V: `R-final-vx.rs`: `Kit::wf`]
- The word's invariant: the value encodes `deck[k]`; the permissions in the ghost state are exactly those of `top..bottom`, each with id `ids[i]` and a job in the cell. [V: `R-final-vx.rs`]
- The seat's invariant: the word `at` is true exactly while the ghost state holds the cell's permission, and then the cell holds a kit with `wf(board, k)`. [V: `R-final-vx.rs`: `Seat`]
- `Slot::wf`: `slot.cells[i].id() == slots[k].cells[i]`; the stash holds exactly the permissions of `spare`; exec `lent` and the inbox tags equal the token's. [V: `R-final-vx.rs` for the cells and the stash]
- `Hand::wf`: a lifted kit is `wf(self.board, self.k)` and the permission is of that seat's cell. [V: `R-final-vx.rs`]

What follows, proved:

1. **Exactly once.** A job written at a level is returned by exactly one of the owner's `take` and one thief's visit. [V: `R-final-vx.rs`]
2. **No type confusion.** Jobs move by value through `PCell`; the kernel stays generic in `J`. A `Joined` is matched by level, and `stolen` says a level below `top` names one stolen fork at a time. The serial is compared as well, in every build.
3. **No value is used with another board's or another worker's state** (Rule K). [V: `R-final-vx.rs`: no public function has a `requires` beyond `wf`; the mutation that drops the seat's identity fails]
4. **No pending job is stranded** (3.3). [I: G-0P]

### 3.5 Unproved, trusted, explorer

- **Argued:** nothing new.
- **Trusted:** no new row. ST-2's clause "the shell calls worker k's steps only on worker k's thread" keeps its meaning (which worker a step belongs to); it was never needed for memory safety and is not now.
- **Unproved, as today:** that an idle taker reaches an offered job in bounded time. Verus proves the safety half; the explorer checks progress under weak fairness.
- **Unproved, new:** that a thief's repeated visit ends. Each `Raced` is a completed step of the victim, so the system makes progress, and the thief is awake and counted as searching. A thief that loses forever to one victim, while a third worker's job waits, is not excluded. Measured: 100 to 1,500 `Raced` against 16,000 to 18,000 steals at N = 2 and under 200 against 420,000 at N = 4 on the flat loop, the case built to provoke it (section 5.3).
- **Explorer:** the model's join jobs move to a model deck (two counters per worker). The steal is two transitions, the read and the compare-and-swap, so a victim's step between them gives `Raced`, which returns the thief to the state before the read. The owner's take is a step no section excludes. The cells-first order is modelled. Checks (6) and (7) are unchanged: every `Raced` cycle contains a victim's step, so it is not a non-progress cycle.
  - What the explorer still drives through shipped code after U1: `plan::next`, `idle::step`, `verdict::step`, `Sleepers`, and `Open` for cell jobs. The fork half is a test-local model deck, because the shipped deck is an atomic word in a shared board and the explorer needs states it can copy and hash.
  - Why that is enough, and what links the model to the shipped code: the explorer's subject is the order of protocol steps (lost wakeups, stuck states, non-progress cycles), and each shipped deck operation is proved in Verus to fire exactly its `proto` transition. To pin that the model's deck computes what the shipped one does, U2 adds the test `kernel::the_deck_agrees_with_the_explorers_model`: it drives the same sequences of offer, take, visit, settle and grow through the shipped `Hand` and `Slot` on one thread and through the model's functions (exported from `tests/explore.rs` to `tests/kernel.rs`; both are modules of the one `integration` binary), and compares every answer (`Done` level, `Here` or `Stolen`, `Took` level, `Empty`) and the word's `top` and `bottom`. The sequences are every sequence of up to 8 operations over 3 levels.

## 4. Risks

| ID | Risk | Ruled out by |
|---|---|---|
| R-1 | A job hidden during a C call, a long built-in, a `decref` cascade or while the owner is descheduled | Structure: a pending fork is on offer from its `fetch_add`. Whether the kit is lifted does not matter to a thief: it needs the victim's slot lock and word only. |
| R-2 | A job runs twice or never | 3.4, item 1. |
| R-3 | ABA on the thief's compare-and-swap | The thief reads the cell only after its compare-and-swap succeeds, and then owns it. If the owner popped and pushed in between, the swap succeeds only if the word is equal again, and then level `top` holds a job on offer. [V: `R-final-vx.rs`, without a version count] |
| R-4 | A join takes another fork's closure (fast mode: every ID is 0) | The cell carries the fork's serial; `Hand::take` compares it. |
| R-5 | A join takes another fork's result | `stolen`, and the serial in the notice's tag compared by `join_take`. |
| R-6 | Lost wakeup | `offer` then `probe` is today's `push` then `probe`. Same proof shape [I: G-0P], same explorer rows. Fallback F-2. |
| R-7 | A hand used with another board's slot, or a second hand for one worker | Rule K; 1.3. |
| R-8 | An index call while the kit is lifted | `Misuse`, recorded as `Internal`. The laying accessor makes it unreachable from the worker's own thread; U3 tests the refusals; section 9 lists the sites. |
| R-9 | A fatal end with levels on offer or owed, or with the kit lifted | The board lives as long as any slot or hand, so a late thief touches valid cells. A cell's contents are never dropped (`PCell` is `ManuallyDrop`). That leaks nothing, because `Job` has no drop glue and owns no Rust memory (`Marked(Word)`, `u32`, `u64`, `Done`, which is `Copy` [V: `job.rs:53`]). The kit is a `PCell`'s contents too: `Run`'s drop calls `Board::retire`, which drops every resting kit, so the kit's vector and cell handles are freed and each cell goes with its slot's handle. C-13 pins it and G-miri's leak check observes it. Hands and decks are per run, so the REPL accumulates nothing. |
| R-10 | A child's `Panic` unwinds past a fork | It ends at the child's bottom and reaches the parent at the join [D: docs/spec/native.md 「`par`」]. |
| R-11 | A thief repeats a visit forever | 3.5. |
| R-12 | The owner waits behind a thief's section | Only after `Stolen` or to grow. |
| R-13 | The proof does not fit the cost rules | G-0P before Start, with today's margin recorded (5.2). |
| R-14 | The order change breaks a test | Section 10. |
| R-15 | Halves of the word overflow | `bottom <= 2^30` by `Full`; `top <= bottom + 1`. [V: `R-final-vx.rs`] |
| R-16 | Lift and lay slow a path | A pick moves about 80 bytes instead of an `At`, and each alternation between forks and index calls is one `swap` and one `store`. Not measured on any prototype. G-M runs on the real build, with the lift count of G-lift. |
| R-17 | M5 at N = 2 misses its bound | The row measures the join block and the pusher's wake, which this stage does not change (5.4). A miss is reported and goes to the user; nothing is added to repair it (C-26). |

## 5. Evidence

### 5.1 The Verus experiment (`R-final-vx.rs`)

To run it: make a crate directory outside the repository with `R-final-vx.rs` as `src/lib.rs` and this `Cargo.toml`, then, from that directory, `nix --extra-experimental-features 'nix-command flakes' develop <base> -c cargo verus verify` (the `<dev>` wrapper needs a `flake.nix` in the current directory, so it does not work there). Result: `30 verified, 0 errors`, about 30 s with the build of vstd [V: rerun].

```toml
[package]
name = "vx2"
version = "0.1.0"
edition = "2024"

[workspace]

[lib]
doctest = false

[dependencies]
vstd = "=0.0.0-2026-12-06-0432"
verus_state_machines_macros = "=0.0.0-2026-12-06-0432"

[package.metadata.verus]
verify = true

[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ['cfg(verus_keep_ghost)', 'cfg(verus_keep_ghost_body)', 'cfg(verus_only)'] }
```

What it has: the machine `gk` (3.1); `Deck` (the word with its ghost state); `Kit` (`push`, `pop`); `Stash` (the slot's handles and stolen permissions, `visit`); `Seat` (`pick`, `place`); `Hand` (`lift`, `lay`, `offer`, `take`); `Bench` (the slot's side: `visit`, `grow`, `settle`, none taking a hand). No public function has a `requires` beyond `wf`. No `assume`, `admit` or `external_body`.

Mutations, each applied alone as an exact text replacement, each rejected [V]:

| Mutation | Replace | By | Result |
|---|---|---|---|
| the thief's test removed | `if t >= b \|\| w > 0x7fff_ffff_ffff_ffff {` | `if w > 0x7fff_ffff_ffff_ffff {` | 29 verified, 1 error |
| the seat's invariant loses the deck identity | the line `&&& h.deck == deck` after `&&& h.wf()` | nothing | 29 verified, 1 error |
| `settle` without the `owing` test | `let done = if h.owing {` | `let done = if true {` | 29 verified, 1 error |
| `push` while owing | `if self.owing \|\| d >= self.cells.len() {` | `if d >= self.cells.len() {` | 29 verified, 1 error |
| `grow` adds the cell to the owner only | the line `update shelf = Shelf { cells: pre.shelf.cells.push(c), ..pre.shelf };` | nothing | rejected by the state-machine macro before verification |

It differs from the design in scale, not in mechanism: one worker, no position or `probe`, no `lent`, and the deck in its own `Arc` instead of a field of the board.

What is checked and what is not:

| Claim | Status |
|---|---|
| The word protocol, the owing state, exactly once, per-level growth with ids in the machine, the thief through the slot's handles, the seat, `lift` and `lay`, slot-side `grow` and `settle` with no hand argument | [V: `R-final-vx.rs`] |
| The embedding in `proto`: `offer` with the position, `guard`, `rests`, `owes`, the second sentence of `stolen`, the claims | [I]. G-0P |
| The explorer with the deck | [I]. U1 |
| Speed of the fork and join on the word | [V: 5.3, throwaway prototype] |
| Cost of `lift` and `lay` | [I]. G-M and G-lift |

### 5.2 Today's verification cost

On a fresh archive of 7fbfaf74 with an empty target directory, in the dev shell:

```
cargo verus verify -p eml_steps -- --time-expanded --output-json > cost.json
python3 nix/verus-cost.py cost.json
```

- `509 verified, 0 errors`; `real 1m1.972s` including the build of vstd. [V]
- The five costliest functions (limit 15,000,000) [V]:

| rlimit | Function |
|---|---|
| 6,351,104 | `proto::State::scan_take_inductive` |
| 6,242,520 | `proto::State::pass_on_inductive` |
| 5,867,739 | `proto::State::count_inductive` |
| 5,052,657 | `proto::State::foreign_inductive` |
| 4,679,876 | `proto::State::probe_inductive` |

Two of the five are functions this stage edits (`scan_take`, `foreign`), and `probe` is the one `offer` leans on.

### 5.3 Measurements on a throwaway prototype

The prototype had the word, the fork as cell write, `fetch_add` and load of `waiting`, with depth, a position copy, `owing` and the serial counter read from a per-worker struct, `(serial, job)` in the cell compared at the join, and one allocation per level. It had no ghost code, no `lift` or `lay`, and not the design's steal. Protocol of section 13, three rounds. Change of the run part against the two base copies; negative is faster [V]:

| Row | Base run part | Floor | Prototype |
|---|---|---|---|
| M1 `pfib 30`, N = 1 | 107 ms | -0.2 to +0.7% | -23.7 to -24.3% |
| M2 N = 2 / 4 / 8 | 65 / 31 / 18 ms | within 2.1% | -22.8 to -23.4 / -20.6 to -22.7 / -16.3 to -21.1% |
| M5 flat, N = 1 | 66 ms | within 0.4% | -30.5 to -31.0% |
| M5 flat, N = 2 | | within 2.3% | -1.2 to +5.3% (two variants of the stolen join) |
| `pfib_cos` N = 2 / 8 | 76 / 22 ms | within 2.2% | -19.5 to -31.6 / -15.5 to -18.5% |
| `cnap8` N = 8, `cnap` N = 4, `scan8` N = 8 | 205, 303, 389 ms | within 0.8% | -0.2 to +2.0% |
| M3 coarse N = 4, M4 unbalanced N = 2 | 140, 70 ms | -2.9 to +4.8% | inside the floor |

On the flat loop the prototype counted 16,000 to 18,000 steals in 1,000,000 forks at N = 2 with 100 to 1,500 `Raced`, and 420,000 steals with under 200 `Raced` at N = 4.

A standalone loop of the locked instructions only ([D]; no gate depends on it): `fetch_add`, load, call, `fetch_sub` costs 10.5 to 10.6 ns per pair on one core.

### 5.4 The flat loop is not evidence about the deck

At N = 1 the flat loop's run part is 66 ms on base. At N = 2 it is 350 to 400 ms more, with 16,000 to 18,000 steals: about 20 microseconds per steal. That is the owner's blocking join wait and the pusher's wake: operating-system sleeps and wakes. At N = 4 and 8 the loop takes 13 to 17 s on base, on the prototype, and on every other deck tried. The later stage `par-linger` (1.8) addresses it. Consequences here: M5 is a G-M row at N = 1 and N = 2 only; M5 at N >= 4 MUST NOT become a pass condition; a miss at N = 2 is reported, not repaired (C-26).

## 6. The gates

`<dev>` is the dev shell (`nix develop`, or the direnv shell); `<base>` the repository; `<scratch>` a scratch directory outside it. One command at a time. Every eml process runs under `systemd-run --user --scope -q -p MemoryMax=8G timeout 60` (measurement batches: one scope for the batch, `timeout 60` on each process; section 13).

### 6.1 Known before Start (the Start commit records them)

| Item | Result |
|---|---|
| The mechanisms verify | 5.1 [V] |
| The speed of the word's fork and join | 5.3 [V] |
| The verification baseline | 5.2 [V] |
| `Job` has no drop glue and owns no Rust memory | [V: `job.rs:53-61`] |

### 6.2 G-0P: the machine proof (before Start, no commit, bounded)

- **Scope.** Three new module files in a scratch worktree of `<base>`, each declared in `lib.rs` beside its original:
  - `crates/eml_steps/src/proto2.rs`: a copy of `proto.rs` with section 3.2 applied;
  - `crates/eml_steps/src/world2.rs`: a copy of `world.rs` that reads `proto2`, with 3.3's changes;
  - `crates/eml_steps/src/claims2.rs`: a copy of `claims.rs` that reads `proto2` and `world2`, with 3.3's claims.

  Nothing else in the crate changes, so the crate still builds. `R-final-proto2-A.rs` (Appendix D) is the scaffold for `proto2.rs`: it is such a module, verified, for a neighbouring design; 3.2 says what differs. The gate covers the three files because the proof is the three together: `world.rs` and `claims.rs` are proved over every step of the machine (3.3).
- **Commands.**
  1. `<dev> cargo verus focus -p eml_steps -- --verify-module proto2 --verify-module world2 --verify-module claims2`. The flag repeats [V: `--verify-module world --verify-module claims` on the base reports `83 verified, 0 errors`; `--verify-module proto` alone reports 167].
  2. `<dev> cargo verus verify -p eml_steps -- --time-expanded --output-json > <scratch>/cost.json`, then `python3 nix/verus-cost.py <scratch>/cost.json`.
  3. `command grep -n 'assume\|admit\|external_body\|rlimit' crates/eml_steps/src/proto2.rs crates/eml_steps/src/world2.rs crates/eml_steps/src/claims2.rs`.
- **Pass.**
  - 1: `0 errors`.
  - 2: `0 errors`; `verus-cost.py` exits 0 (its limit is 15,000,000); and each of the five rows the script prints (the crate's five costliest functions) is at or below 12,000,000 (the base's costliest is 6,351,104).
  - 3: no `assume`, `admit` or `external_body`; no `rlimit` above 20.
  - `proto2` has 66 transitions and 32 invariants by the two `grep -c` commands of 3.2, no `sr` parameter on any transition, no `joins` field (`command grep -nE '\bjoins\b' crates/eml_steps/src/proto2.rs crates/eml_steps/src/world2.rs crates/eml_steps/src/claims2.rs` prints nothing), and the invariants `agree`, `cells`, `stolen`, `owes`, `rests`, `rests1` and the widened `guard` by those names.
  - In `claims2.rs`, the claim of 3.3 item 1 has its `ensures` text identical to `claims::no_listed_job_is_stranded`'s, `the_verdict_ends_only_when_quiet` has its `requires` unchanged and its `ensures` unchanged but for the one added row of 3.3 item 2; every other claim of `claims.rs` has its `requires` and `ensures` text unchanged, and `a_resting_worker_has_no_fork` and `a_worker_without_a_fork_has_no_loan` are there as 3.3 states them.
  - In `world2.rs`, `World` and `agrees` have today's text (`diff` of the two definitions against `world.rs` shows only `proto` renamed to `proto2`).
  - Four mutations, each applied alone to `proto2.rs`, each make command 1 report at least one error:
    - M-a: delete the added `require` of `park_begin` (`fork[k].depth == 0 && !fork[k].owing`).
    - M-c: in `scan_miss`, delete the added `require` on `deck[j]`.
    - M-g: delete the added `require` of `roam` (`fork[k].depth == 0 && !fork[k].owing`).
    - M-k: in `offer`, replace the text `remove hands -= [k => Pos::Work];` by `remove hands -= [k => let h0];` (an offer from any position). The replacement is the syntax today's `park_begin` uses (`remove hands -= [k => let h];`) [V: read], so it parses.
- **Bound.** At most two implementer sessions (one launch and one resume), and at most 8 hours of wall-clock from the first run of command 1 to the last. If neither a pass nor a named failure of section 7 is reached inside the bound, the gate has failed by cost (F-3's row). On a cost miss, only the remedies of docs/implementation/testing.md 「`eml_steps`の検証」 (split the heavy query; move reasoning into a proof function with narrow `requires`; write an all-slots invariant as a recursive predicate with a frame lemma). No other change of design inside the gate.
- **Output.** Three patches, each file against its original with the module's name set back (`proto2.patch`, `world2.patch`, `claims2.patch`), and the cost table (`cost.txt`: the verified count, the time, and `verus-cost.py`'s five rows). They are kept for the plan's appendix directory.
- **On failure:** section 7.

### 6.3 Gates inside the units

- **G-std** (every committing unit): `cargo fmt --check`; `cargo clippy --all-targets -- -D warnings`; `cargo test --workspace -q`; `bash nix/crate-graph.sh --check`.
- **G-verus** (U2):
  1. With `CARGO_TARGET_DIR` set to a new, empty directory under `<scratch>` (the repository's own `target/` is not deleted): `time <dev> cargo verus verify -p eml_steps -- --time-expanded --output-json > <scratch>/cost.json`.
  2. `python3 nix/verus-cost.py <scratch>/cost.json`.
  3. `<dev> cargo verus verify -p eml_steps` once more without the two flags, to read its text output.
  4. `command grep -rn rlimit crates/eml_steps/src`.
  5. `<dev> verusfmt --verus-only --check crates/eml_steps/src/*.rs` (CI's `verus` job runs it; the shell glob also sees files not yet added to git).
  6. `<dev> cargo test -p eml_steps trust::`.

  Pass: 1 reports `0 errors` with `real` under 5 minutes; 2 exits 0; 3 prints no warning and no trigger note (testing.md 「`eml_steps`の検証」); 4 shows no `rlimit` above 20; 5 exits 0; 6 passes with `PATTERNS` in `src/trust.rs` unchanged and `FILES` listing the new files.
- **G-mut** (U2): each of these, applied alone, makes `cargo verus verify -p eml_steps` report at least one error:
  - M-a, M-c, M-g, M-k of G-0P, on `proto.rs`;
  - M-d: in `Slot::scan_visit`, delete the `top >= bottom` test that answers `Empty`;
  - M-e: in the seat's invariant, delete the conjunct that says the resting kit is `wf` for this board and index;
  - M-f: in `Slot::join_take`, delete the `kit.owing` test.
  - M-l: in `Hand::offer`, delete the `kit.at != Work` test that answers `Misuse` (the exec form of M-k).
- **G-rule-K** (U2): `grep -nE '\b(Slot|Set)\b' crates/eml_steps/src/hand.rs` prints nothing, and `grep -nw 'Hand' crates/eml_steps/src/slot.rs crates/eml_steps/src/set.rs` prints nothing (whole word, so that a `Handle` or a `Handler` is not a hit; on the base both greps print nothing [V]). The greps read comments too: a comment in these files describes the other side without its type's name ("the worker's own slot", "the worker's hand" in Japanese), so that a hit is always code. CP-2 reads every `pub fn` of `hand.rs`, `deck.rs` and `board.rs` against C-7.
- **G-explore** (U1, U2): `cargo nextest run -p eml_steps -j 1` (0 failed, each `explore::` test under 1 s); `cargo nextest run -p eml_steps --release --run-ignored only -E 'test(/^explore::exhaustive_/)'`. Pass: 0 failed, and the two tests together under 120 s on the dev machine (today 14 s [D: testing.md]).
  - **The `long_` rows.** U1 and U2 also run the two rows CI does not run, one at a time: `cargo test -p eml_steps --release --test integration -- --ignored --test-threads=1 explore::long_` (testing.md; today 42 s and 33 s, 8.1 GB and 5.7 GB peak). The table needs each row's own time and peak, so each row is also run alone, after the release test binary is built: `/usr/bin/time -v <dev> cargo test -p eml_steps --release --test integration -- --ignored --exact explore::long_the_main_worker_keeps_progress`, and the same with `explore::long_three_workers_keep_progress_with_two_publishes`. The time is the test's, and the peak is `Maximum resident set size` (it covers the waited-for test process). The two `exhaustive_` rows are measured alone in the same way, with `--exact` and their names, because testing.md's table gives each row's time and peak when it runs alone. Their state counts are pins of the same kind as the others', and nothing else would notice a stale one. Pass: both pass. A row that needs more than 16 GB or more than 10 minutes is a stop: the model's bound for that row goes to a Fable ruling.
  - U1 and U2 each replace the times and peak sizes of the four rows in testing.md's table with their own tree's.
  - **The ordinary rows' bound.** The gate is the 1 s rule of CLAUDE.md. testing.md 「`eml_steps`の検証」 also says that each ordinary explorer row ends within 500 ms. On the base, one row already passes that: `explore::a_wake_passed_on_without_one_taken_is_found` takes 0.56 to 0.58 s [V: `cargo nextest run -p eml_steps -j 1 -E 'test(/^explore::/)'`, three runs on an archive of 7fbfaf74; every other row is at most 0.31 s]. U1 makes that sentence true of its tree: it names the bound the rows meet, or the rows meet 500 ms. It does not leave a figure the tree does not meet.
- **G-miri** (U2, U3): the fork path and the tests of `par::` are inside the Miri rows of docs/implementation/testing.md 「Miri」, which have a budget. In the `.#miri` shell, the three rows of `eml_sched`'s scheduler tests under `/usr/bin/time -p`, each once with `MIRIFLAGS="-Zmiri-strict-provenance"` and once with `-Zmiri-tree-borrows` added: `cargo miri test -p eml_sched --test integration -- drive:: root:: jobs:: par::`, `... -- pool:: policy:: io:: clock:: signals:: owners:: seat::` and `... -- gates:: claims:: workers:: end:: panics:: hooks::`. All three rows fork: `owners::`, `seat::`, `policy::`, `end::` and `hooks::` have tests that fork through `fork::fork` or `par.rs`'s helper `fork_at` [V: grep of `crates/eml_sched/tests`]. Then the row of `eml_runtime`'s lib that names `par::` (CI's job `miri runtime`), the same two ways. Pass: 0 failed, and each `eml_sched` row's `user` time within its budget of 120 s in each of its two runs. The `eml_runtime` row has no budget (testing.md); its interpretation takes about 9 minutes. An `eml_sched` row above 100 s is split as testing.md says, in the same commit, in testing.md and in `.github/workflows/ci.yml`. A test Miri cannot run gets `cfg_attr(miri, ignore = "...")` with its reason; no test's size depends on `cfg!(miri)`.
- **G-aot** (U2): `bash nix/runtime.sh`, then `cargo nextest run -p eml_cli --run-ignored only --no-tests fail -E 'test(/^aot::/)'` (CI's `aot` job). Pass: 0 failed. The runtime libraries an app links contain `eml_sched` and `eml_steps`.
- **G-par** (U2): `cargo nextest run -p eml_cli --test integration -E 'test(ui::run_workers::par)'` and `cargo nextest run -p eml_cli --release --run-ignored only -E 'test(stress::par_at_eight_workers_checked)'`. Both pass. These are what "`RunStats` equal at N = 1, 2, 8" means: they compare the fields `eml_test_support::schedule_independent` keeps, summed or maximised over workers, with the N = 1 run [V: testing.md 「workerとseed」]. No raw `--stats` output is compared by hand.
- **G-names** (U2): each of these prints nothing:
  - `command grep -rnwE 'push_join|join_count|newest_join|nth_join' crates/eml_steps/src crates/eml_steps/tests crates/eml_sched/src`;
  - `command grep -rn 'fn take_own' crates/eml_steps/src`;
  - `command grep -rnE '\bjoins\b' crates/eml_steps/src/proto.rs crates/eml_steps/src/slot.rs crates/eml_steps/src/open.rs`.

  These are `Open`'s join half and its callers on the base [V: grep]: `Open::push_join`, `take_own`, `newest_join`, `join_count` and `nth_join` (the explorer reads `nth_join`, `explore.rs:228`), and `Slot::take_own` (`slot.rs:802`). There is no `take_join`. `fork::take_own` in `eml_sched` stays (1.4), so the second grep is limited to `eml_steps`.
- **G-M** (U2 before its commit, and again at Close on the Close's tree): the protocol of section 13 on the real build (with `lift` and `lay`), three rounds, rows and pass conditions:

| Row | Pass |
|---|---|
| M1 (`bench/pfib.em 30`, N = 1, `taskset -c 0-7`) | falls at least 10% against both base copies in every round. Under 20% in any round: F-4 |
| M2 (the same, N = 2, 4, 8) | falls at least 10% against both copies in at least two rounds of three |
| M5 (`m5_flat.em`) **N = 1 and N = 2 only**; `cnap8.em` N = 8; `cnap.em` N = 4; `scan8.em` N = 8; `pfib_cos.em` N = 2 and 8; `m3_coarse40.em` N = 4; `m4_unbalanced.em` N = 2 | in at least two rounds of three, not slower than base by more than `max(5%, 2 x the row's largest floor)` |
| `fib.em` (`fib 38`), N = 1 | within `max(2%, 2 x floor)` |
| outputs | `batch.sh` prints no `OUTPUT-DIFF` line: for every row it runs the candidate and the base once and compares the output (standard output and standard error together, trailing newlines ignored) and the exit status |

  Definitions, so that each row is decidable from `batch.sh`'s output:
  - A row has three printed lines per round: `<id>-floor` (base against its copy), `<id>-vs-base` and `<id>-vs-bas2`. The number of a line is its `run_change_permille` divided by 10, in percent, signed; negative is faster.
  - **The row's largest floor** is the largest absolute value among the three rounds' `<id>-floor` numbers.
  - **A round meets a bound** when both its `-vs-base` and its `-vs-bas2` number meet it. "In at least two rounds of three" means at least two rounds meet the bound; "in every round" means all three do.
  - "Falls at least 10%" is a number of -10.0 or lower. "Not slower by more than x" is a number of +x or lower.
  - The `fib 38` row uses `max(2%, 2 x floor)` because 2% is the bound of testing.md's fork-path rule.

  M5 at N >= 4 MUST NOT be a row. A miss of M5 at N = 2 is handled by C-26.
- **G-lift** (U2 before its commit): a throwaway edit, not committed, adds one process-wide counter of successful `Hand::lift` calls to the shell and prints it at exit. On `bench/pfib.em 30` at N = 1 (1,346,268 forks) the count MUST be under 1,000. It pins that no call between two forks of M1 goes through the laying accessor.
- **G-inline** (U2): testing.md's fork-path rule with the names changed. On the release build (`cargo build --release -p eml_cli`):
  1. `objdump -d -C --no-show-raw-insn target/release/eml | grep -E 'call.*eml_steps::hand::Hand<.*>::(offer|take|lift|lay)\b'` prints nothing: the four are folded into every caller.
  2. `objdump -d -C --no-show-raw-insn target/release/eml | sed -n -E '/^[0-9a-f]+ <(eml_sched::fork::fork::|eml_runtime::par::eml_rt_fork::)<.*>>:$/,/^$/p' > <scratch>/forkpath.txt`. The file holds at least one function, and `command grep -E 'call.*eml_steps::idle::step' <scratch>/forkpath.txt` prints nothing.
     - The range takes every instance of `fork::fork` and of `eml_rt_fork`. On the base, the `Fast` instance of `fork::fork` is folded into `eml_rt_fork::<Fast>`, and only the `Checked` instance keeps a symbol. The earlier pattern `/<eml_sched::fork::fork.*>:$/` was never empty, so its fallback never fired: it read only the `Checked` instance and `fork::fork_cell`, and missed the path M1 measures.
     - [V: `nm -C` and `objdump -d -C` of a release `eml` of 7fbfaf74. The headers are `eml_runtime::par::eml_rt_fork::<eml_heap::mode::Fast>` (two copies), `eml_runtime::par::eml_rt_fork::<eml_heap::mode::Checked>` and `eml_sched::fork::fork::<eml_heap::mode::Checked, eml_sched::policy::Standard>`. The range is 1,021 lines, and its calls into the scheduler are to `eml_sched::idle::publish`, today's fork path. `eml_steps::idle::step` has no symbol in that binary.]
  The rule's text in testing.md is rewritten in U2 to name `Hand::offer`, `Hand::take` and `idle::step` with these two commands.

## 7. The fallbacks

| Failure | Goes to |
|---|---|
| G-0P fails where `offer` reuses `probe` (`guard` or `asleep` not inductive over `offer` or `probe`) | **F-2**. One rerun of G-0P |
| G-0P fails in `stolen`'s second sentence, in the claim `a_worker_without_a_fork_has_no_loan`, in `join_take` with `settle`, or in `owes` | **F-1** |
| G-0P fails in `rests` for the main worker's park only | Keep `rests` for the other workers; for the main worker take the weaker form (it may park with levels on offer; `rests` and `park_begin`'s requirement speak of takers only, and the claim keeps its main-worker case). The kernel then refuses nothing new for the main worker. Report it; this is the one place where the main worker would differ |
| G-0P fails by cost only (time, `verus-cost.py`, `rlimit`), after testing.md's remedies | **F-3**. This is already the smallest machine of the family; F-R is larger and is not a remedy for cost |
| U2 finds an index call that must name a worker from another thread while that worker's kit can be lifted, or a path on which the worker's own thread cannot lay first | **F-R**: stop U2 and report the site first |
| G-0P fails in `world2.rs` or `claims2.rs` only (a step's frame, `agrees`, a claim) | Stop and report the obligation. `World`, `agrees` and the claims' statements do not change inside the gate. A failure there means a new step moves something the world reads, which 3.3 says it does not; it goes to a Fable ruling |
| U2's G-verus fails after G-0P passed | Stop and report. The failure is in the exec glue; the remedies are the cost rule's. No fallback changes the design |
| U1's or U2's G-explore fails | Stop and report the trace. A stuck state or a non-progress cycle goes to a Fable ruling before any fix |
| G-M's M1 between 10% and 20% | **F-4** |
| G-M's M1 under 10% in any round | The stage closes by the roadmap's rule |
| G-lift fails | Stop and report which call laid the hand; the fix is to move that call off the accessor if it makes no kernel call, else the user decides |
| Any other G-M row fails | Stop and report; the user decides. For M5 at N = 2: C-26 |
| G-miri reports undefined behaviour or a data race in a cell, the seat or the word | Stop. It is a soundness finding and goes to a Fable advisor before any fix (CLAUDE.md) |
| G-miri passes over its budget | Split the row as testing.md says, in the same commit |
| G-aot fails, or a `long_` explorer row passes its bound | Stop and report |
| U1 or U2 finds a test outside section 10's lists that needs a kind-1 or kind-2 change | Stop and report: the list is amended in the plan before the change (CLAUDE.md, Testing) |

- **F-1.** Keep the kit, the seat, the hand, `offer` and `pop`. Change the loan key back to the fork's serial, so that `lent`, `joined`, `want`, `held` and the transitions 6 to 9 of 3.2 keep today's text, and `stolen`'s second sentence is not needed. What that takes (none of it is in `R-final-proto2-A.rs`'s machine or verified anywhere):
  - **What F-1 undoes outside the machine.** With a monotone `top` the word is not zero between items, so `Board::pending` cannot be "the word is non-zero", and the claim `a_worker_without_a_fork_has_no_loan` does not hold. The item close's check, the three `Joined` arms, the spec sentences of section 2 and the four tests of section 10 that 1.4 (Item close) changes are then settled again by the Fable ruling that takes F-1, and the plan is amended before U2.
  - **Serial keys at the steal.** The steal's transition takes the serial `sr` read from the cell and must show `!slots[j].lent.dom().contains(sr)`. That needs a new invariant: the serials in the cells on offer are pairwise distinct and distinct from every key of `lent[j]` and every `Joined` in `joined[j]`. It holds because the owner's counter only grows; the machine must carry the counter (`fork[k].next`) and the serial of each level on offer (`deck[k].srs: Map<nat, u64>`, each below `next`).
  - **A monotone `top`.** With serial keys nothing ties a stolen level to its loan, so a level below `top` cannot be reused while its loan is out: `top` only grows within one buffer of cells, there is no `settle`, and `owing` is "the join's `fetch_sub` found `top >= bottom`" with the word left at `top == bottom`. The owner's next offer then goes to level `bottom` again only after the stolen job's cell permission is back, which the steal returns at once (the thief moves the job out and puts the permission back into the word's ghost state under a **`busy` bit**).
  - **The `busy` bit.** One more bit of the word (bit 32 in that design: `top` in bits 33 and up, `bottom` in bits 0 to 31). A steal is `compare_exchange(v, v + TOP1 + BUSY)` if `top < bottom && !busy`, then the cell read, then `fetch_sub(BUSY)`. While `busy` is set the owner's `offer` and the fold below wait or answer `Raced`.
  - **The fold.** Because `top` never steps back, a buffer of cells runs out at `bottom == capacity` even when few levels are pending. The owner then **folds**: one compare-and-swap that needs `!busy` and takes every level on offer off the word, moves the jobs to a fresh, larger buffer at indices from 0, stores the new word (**unfold**), and probes `waiting` again as after a fork. In `proto` the fold is pop-all and the unfold is offer-all, as two new transitions, with the claim covering the window through the position (`Idle { Pushed }`).
  Bound: one more run of G-0P with its own bound. If it fails: F-3.
- **F-2.** `offer` does not move the position. It needs `have hands >= [k => Pos::Work]` (available: the kit is lifted and holds the token) and sets a flag `fork[k].fresh`. Two transitions replace the reuse of `probe`, also fired by the hand: `dprobe(k)` (`have hands >= [k => Pos::Work]`; needs `fresh` and not "a sleeper and no searcher" in `waiting`; clears `fresh`; fired in the load of `waiting`) and `dcarry(k)` (needs `fresh`; clears it; moves `hands[k]` from `Work` to `norm(idle::step_spec(entry(k, virt, idle::At::Publish).0, idle::Seen { probe: true, ..unread() }))`). The five transitions that leave `Work` (`push`, `roam`, `park_refuse`, `park_begin`, `swept_seen`) also require `!fork[k].fresh`. Invariants: `freshes` (`fresh ==> hands[k] is Work`); `guard` for decks gains the disjunct `fork[j].fresh`; the claim's `ensures` gains the same disjunct, and C-9 is reworded to say so, and C-21's first and third sentences apply (its second sentence names the design's own form, which F-2 replaces). This whole shape, with those names (`fork`, `dprobe`, `dcarry`, `freshes`, `dguard`, `dasleep`, and the claim `no_deck_job_is_stranded`), is `R-final-proto2-A.rs`, 183 verified, 0 errors [D]; Appendix D maps its names to this design's.
- **F-3.** Do not start. Do not return to the kept-list design with shows, nudges and flushes. The user chooses between:
  - closing the stage without building, with the reason written into docs/future/roadmap.md 「その後の項目」; and
  - **K0**, a narrower stage with its own design and plan: a fork is kept in a list only its worker touches, with no publication, only while the run has no other worker that could take it (`others == 0`); in every other run the fork is today's, unchanged. A kept fork runs in place at its join. K0 adds no nudge, no show point, no flush, no `eml_heap` edit and no argued liveness, because there is nobody to hide a job from. It gains only at N = 1 (the kept-list prototype measured the run part of `pfib 30` about 29 to 30% lower there) and nothing at N >= 2, so it is narrower than the roadmap's sentence. Its plan must show that `others` cannot change during a run, and must give each kept row a number from a counter that only grows, compared at the join.

  Nothing of this plan carries over to K0 except the measurement scripts.
- **F-4.** The stage line is met. U2 stops before its commit and reports the six M1 numbers; the user decides between going on to the Close as is and spending on the fork path. The Close's conformance row is 10% (C-15), so a Close at, say, 15% conforms once the user has decided.
- **F-R.** Appendix C. It needs its own G-0P before U2 continues.

## 8. The units

Linear. One commit each. Checkpoints are not commits.

| ID | Unit | Depends on |
|---|---|---|
| G-0P | The machine proof (no commit; 6.2) | - |
| U0 | `Start par-lockfree`: the plan and its appendix directory (this file, `R-final-vx.rs`, `R-final-vx-fr.rs`, `R-final-proto2-A.rs`, and G-0P's output: `proto2.patch`, `world2.patch`, `claims2.patch`, `cost.txt`). Nothing else: the roadmap is not edited at Start (its entry is the existing bullet), and the scripts and programs of section 13 are in this file. The message records 6.1 and G-0P's numbers | G-0P |
| CP-1 | Fable soundness review of the `proto2` patch and sections 1 and 3. Subject: that the proved statements are the intended ones: exactly once; a stolen level is reused only after the settle; Rule K; a fork only with the kit lifted and at `Work`. The stage does not go on until it rules | U0 |
| U1 | `Model the deck in the explorer` | CP-1 |
| U2 | `Fork and join on the deck` | U1 |
| CP-2 | Fable soundness review of U2's `eml_steps` diff, same subject, and of section 9's table against U2's `eml_sched` | U2 |
| U3 | `Test the refusals of the hand and the deck` | CP-2 |
| U4 | `Close par-lockfree` | U3 |

**U1** (tests and one doc only).
- `crates/eml_steps/tests/explore.rs`: the model of 3.5. The model stops using `Open` for join jobs and keeps driving the shipped `plan::next`, `idle::step`, `verdict::step`, `Sleepers`, and `Open` for cell jobs. Its deck functions are written so that `tests/kernel.rs` can call them (3.5).
- Test changes: the explorer's pins of section 10, kind 2. No other test changes in U1.
- Writes: docs/implementation/testing.md 「`eml_steps`の検証」: the paragraph that describes the model's transitions; the table of the four rows' times and peak sizes; and, in the paragraph that names the tests a weakened kernel fails (`testing.md:205`), any name or count the new model moves; and the ordinary rows' 500 ms sentence (6.3, G-explore).
- Done when: G-std; G-explore, with its `long_` rows.
- Stop: 7.

**U2** (one commit: deleting `Open`'s join half breaks `eml_sched` otherwise).
- `eml_steps`: `hand.rs` (new), `deck.rs` (new: the word's struct and its four operations), `board.rs` (the kit in the seat; `hand`, `pending`, `retire`), `slot.rs` (`scan_visit`, `join_begin`, `join_take`, `send_joined`, `take_notices`, `grow`, `roam`, `park`; the slot's cells and stash), `open.rs` (cells only), `proto.rs` (the `proto2` patch), `world.rs` (the `world2` patch), `claims.rs` (the `claims2` patch), `trust.rs` (`FILES`), `tests/kernel.rs` (with `a_retired_board_lifts_no_kit`), `tests/explore.rs` (only what the shipped signatures force).
- `eml_sched`: `core.rs` (the hand; the laying accessor and the plain one; the drop; the lay before the collect's `take_notices`), `run.rs` (`scan_visit` with `Raced`; `open_left`; `impl Drop for Run` calling `Board::retire`; no `take_own`, `unjoined` by `pending`; the text of the refused `take_notices`), `fork.rs`, `idle.rs` (the fork's publish; the repeat on `Raced` in `Scan` and `Foreign`), `drive.rs`, `sequence.rs` (the lay before `leave`), `job.rs` (the compile-time assertion of C-13), tests (with the pin `("board.retire(", &["run.rs"])` in `tests/placement.rs`).
- `eml_runtime`: `par.rs` (`eml_rt_left` matches `Here` and `Stolen`).
- Test changes: section 10, kinds 1 to 3, and U2's new tests.
- Writes, each in this commit [V: the sections were found by grep of `take_own`, `newest_join`, `Slot::publish`, 「joinの仕事」 and 「開いた一覧」 under `docs/`]:
  - docs/spec/scheduler.md:
    - 「用語」: "worker" gains the deck, and "仕事" says that a fork's job waits in a cell of its worker's deck (today: "開いた一覧の中にだけある"). Four spec files borrow "worker" word for word: `io.md:21`, `native.md:21`, `object-model.md:25` and `tasks.md:19`. They change with it, because `citations::every_borrowed_term_equals_its_owner` requires a borrowed term to equal its owner's [V: grep of `^- worker: ` under `docs/`];
    - 「もの」: what `Run`, the kernel's `Board` and `Slot`, and `WorkerCore` hold (the deck, the kit in the seat, the hand);
    - 「workerのループ」: the `Inbox` step's sentence that a `Joined` in the inbox is an internal error (`scheduler.md:64`) stays as it is. The arm is unchanged (1.4, Item close);
    - 「眠りと起こし」: rule 7; the fork's probe; the list of kernel calls that are not effects and of reads (rule 5 of that section names `take_own` and `newest_join` today);
    - 「仕事の一覧」: the deck; cell jobs only in the list; the order rule;
    - 「`par`のforkとjoin」: rules 2 to 6 and 8 of section 2; the refusals and their messages; and, by 1.4 (Item close), two paragraphs:
      - `scheduler.md:153`: the item close reads the worker's deck word, and a word that is not zero is the `Internal`. This covers a fork that is on offer and a fork that another worker took and the item did not join. The last sentence ("閉じる前にほかのworkerが取った仕事は、`Joined`の規則が見つける") goes;
      - `scheduler.md:151`: from "ループが受け箱を取るとき" on, the text becomes: a worker takes its inbox only with no fork pending, and then no `Joined` is in it (「証明すること」, the claim of 3.3 item 3). The loop's arm stays `Internal("a joined notice reaches the loop")` and answers only a kernel that broke that promise. The sentence that sends a late `Joined` to the last pass and the end checks goes;
    - 「runの終わり」: the last pass's refusal (1.4, Notices), `open_left`'s reading of the decks, and the sentence on a late `Joined` at `scheduler.md:373`. Its promise stays: a `Joined` that arrives late in a run ended by `exit` does not fail the run. Its reason becomes the one of 1.4 (Item close): the item's stop is recorded before the last pass, and a last pass with a fork pending is refused and takes nothing. The list of what a last pass counts keeps `Joined`, and `:374` keeps `"a joined notice is left at the end"`, because the code of both is unchanged; one sentence there says that neither is reached (「証明すること」);
    - 「lockの順位」 only if a sentence there says which lock a fork takes;
    - 「証明すること」: 3.2's invariants, 3.3 with its narrowed row, the verdict claim's new row and its two new claims, 3.5. The order of a visit (cell jobs first) is not listed as proved: the machine allows either order, and tests and the explorer pin it. The list of position-free steps beside ST-2 (`scheduler.md:521`) gains 「deckを伸ばすこと」;
    - 「信頼の一覧」: ST-1 loses its clause on the `join` argument of `Slot::publish`; ST-2's wording; no new row;
  - docs/spec/native.md 「`par`」 where it names the list or the serial (`native.md:779`: `eml_rt_left` takes its job with `fork::take_own` "仕事がまだ自分の一覧にあれば");
  - docs/spec/stdlib.md 「`Std.Par`」: the sentence that says where the right child waits (`stdlib.md:997`);
  - docs/implementation/architecture.md 「`eml_steps`の内部」 (the files, Rule K), 「`eml_sched`の内部」 (the hand, the two accessors), 「公開の面と`unsafe`」 if a surface entry changes;
  - docs/implementation/testing.md 「`eml_steps`の検証」 (the explorer's table and the fork-path rule with G-inline's two commands), 「`eml_sched`のテスト」, and 「Miri」 if a row is split;
  - docs/future/multicore.md: row 14 of 「確定した設計判断」 (`:44`, "dequeはなく") and item 8 at `:407` ("ロックフリーの構造はない").
  None of these names the stage, a date, or what the code was before.
- Before the commit: G-M and G-lift, with the throwaway counter removed afterwards.
- Done when: G-std; G-verus; G-mut; G-rule-K; G-explore with its `long_` rows; G-par; G-names; G-inline; G-miri; G-aot; G-M; G-lift. The message records the cost table, every G-M number and the lift count, and the test changes by kind with their reasons.
- Stop: 7.

**U3** (tests only, and one doc paragraph). The new tests of section 10. Writes: docs/implementation/testing.md 「`eml_sched`のテスト」 or 「`eml_steps`の検証」 where it lists what the tests pin. Done when: G-std; `cargo nextest run -p eml_steps -p eml_sched -j 1` with every new test under 1 s; `cargo nextest run -p eml_cli --test integration -E 'test(/^ui::run(_workers)?::par$/) | test(=ui::run_counts)'`; G-par's stress command; G-miri.

**U4** (`Close par-lockfree`), in the order of roadmap 「進め方」:
1. **The spec.** Read the sections U2 wrote once more: no stage name, no "now ..., later ...".
2. **Measurements**, on the tree of the last code commit (U3), on a quiet machine:
   - `bench/run.sh` and `bench/aot.sh` (it builds the runtime libraries itself).
   - G-M again, against the two base copies.
   - The rows of benchmarks.md 「`par`の計測」 by that section's own method (the times at N = 1, 2, 4, 8, and the callgrind breakdown of N = 1 `pfib 30` on a build with line tables), with `cnap8`, `scan8` and `pfib_cos` added.
   - The flat loop's whole-process times at N = 1, 2, 4 and 8 (1.8).
   - **Which tables.** The roadmap makes the table of `bench/aot.sh` and the table of 「組んだアプリの大きさ」 due for this stage, because it changes `eml_sched` and `eml_runtime`. It does not make the three other tables due: none of `eml_heap`, `eml_lir`, `eml_core_ir`, `std/` and `bench/` changed since the tables' commit [V: `git diff --stat e1c946b7 7fbfaf74` over those paths is empty] and the stage touches none. So the tables of `bench/heap.sh` and `bench/scripts.sh` are not measured and keep their commit, and no row is resized. The table of `bench/run.sh` is replaced although the rule does not require it: eight of its rows (`pfib`, `pfib_coarse`, `par_tree`, `par_map`, `par_map_unboxed`, `par_reduce` and the two `par_tabulate_*`) count the fork path's instructions at N = 1, which is what the stage changes, and the 所見 and 「`par`の計測」 that the Close writes beside it would give a different cost of a fork than the table. The roadmap's rule names the stages that must measure; a table carries its own commit, so measuring one more is within it. If U3's tree does change `bench/` (it should not: the flat loop is a UI file), all three tables are due and the resize step of the roadmap applies.
   - **The app's size.** The table has, for each of the four targets, the hello-world size, the limit and the size of `tls_client.em`. Its notes also give the same CI run's `ubuntu-24.04` hello-world and `tls_client.em` sizes [V: benchmarks.md 「組んだアプリの大きさ」]. x86_64 Linux: the values `aot::link::size` prints in G-aot's run on the tree of U3, through the devShell's `cc`, as the table's note says. The three other targets and the `ubuntu-24.04` pair: the `aot` job's logs of the CI run of U3's commit. `LOADED_LIMIT` changes only if the test fails.
   - **The 所見.** 「`par`のforkの費用」 rests on the mutex's share of a fork; it is rewritten from the new breakdown. A 所見 that only cites a row is left.
3. docs/implementation/status.md: the sentences on where a fork's right child waits (`status.md:155`) and on where an idle worker takes it from (`status.md:178`, "空いたworkerが開いた一覧から取る") [V: grep of 「開いた一覧」].
4. docs/implementation/architecture.md: read once more; U2 wrote it.
5. docs/future/roadmap.md: delete the stage's bullet; add the three texts of 1.8 with the Close's figures; update a figure in 「joinでの手伝い」 that the stage moved.
6. docs/overview.md's table of settled decisions and docs/README.md's map, only where a row's text is no longer true.
7. `CLAUDE.md`: the invariant on where native code places work ("goes on its worker's open list") and the `eml_steps` row of the crate table (`Board`, `Slot`, `Set`), which gain the deck and the hand. Nothing else.
8. Delete the plan and its appendix directory, after checking that every decision the spec needs is in `docs/`.
9. The commit message: what moved where in the docs; the test changes by kind with their reasons; the G-M numbers and the tables' notable differences; that `bench/run.sh`'s table was replaced beyond the roadmap's rule and why; the user's decision under F-4 or C-26 if one was made; that the result through the cell and lock-free cell jobs got no entry (1.8).

## 9. The index sites of `eml_sched`

Built by reading `crates/eml_sched/src` at 7fbfaf74 [V: grep of every call of a `Run` wrapper outside tests, and of every `pick`, `take_idle`, `take_verdict`, `take_effect` in `crates/eml_steps/src`]. "Picks" is the worker whose position (after the stage: whose kit) the kernel call picks. "Own" is `core.index()` of the calling worker's own core. Line numbers are the base's.

Calls that pick a kit:

| `Run` wrapper (`run.rs`) | Kernel call, in whose slot's section | Picks | Called from | Index origin | Thread | Reaches `Run` by |
|---|---|---|---|---|---|---|
| `roam` :881 | `Slot::roam`, own | own | `idle.rs:74, 339` | own | the worker's | accessor (cloned handle) |
| `unroam` :892 | `Board::unroam` | own | `idle.rs:348` | own | the worker's | accessor |
| `raise_sleepers`, `lower_sleepers`, `raise_searching`, `lower_searching` :903-918 | `Board::*` | own | `idle.rs:102-105` | own | the worker's | accessor |
| `enlist`, `delist`, `pass_on` :923-937 | `Set::*` under the set's lock | own | `idle.rs:106-109, 304` | own | the worker's | accessor |
| `carry_wake(k, t)` :947 | `Slot::carry_wake(k)`, slot `t` (the woken worker's) | own (`k`), not `t` | `idle.rs:115, 309` | own; `t` from `pass_on` | the worker's | accessor |
| `push` :957 | `Slot::publish`, own (cell jobs only after the stage) | own | `idle.rs:298` | own | the worker's | accessor |
| `scan_visit(k, from)` :974 | `Slot::scan_visit(k)`, slot `from` (the victim's) | own (`k`), not the victim: the victim's word and slot only | `idle.rs:342, 364` | own; `from` from the scan order | the worker's | accessor |
| `scan_end` :985 | `Board::scan_end` | own | `idle.rs:369` | own | the worker's | accessor |
| `park` :632 | `Slot::park`, own | own | `idle.rs:125, 234` | own | the worker's | accessor |
| `wake_zero(k)` :536 | `Slot::wake_zero(k)`, slot 0 | own (`k`), not 0 | `idle.rs:136, 237` | own | the worker's | accessor |
| `sleep`, `woke` :651, :667 | `Slot::sleep_exit`, `Slot::woke`, own | own | `idle.rs:410, 412, 544, 550, 563` | own | the worker's | accessor |
| `pass` :741 | `Slot::pass(k)`, own | own | `idle.rs:178, 264` | own | the worker's | accessor |
| `rise(k, ready)` :697 | `Slot::rise`, own | own | `sequence/main_worker.rs:162`, inside `Park::wait` through `E::with(this, ..)` | `self.k`, the main worker's own index | the main worker's | its own `Arc<Run>`, **not the accessor**. The kit is in the seat: the park before it (`idle::main_park`) went through the accessor, and no item runs between a park and its rise |
| `join_wait` :559-577 | `Slot::join_begin`, `Slot::join_take`, own (after the stage they pick the kit) | own | `fork.rs:68` | own | the worker's | accessor |
| `joined(from, k, ..)` :468 | `Slot::send_joined(from)`, slot `k` (the parent's) | `from` (the sender), not `k` | `fork.rs:106` | `from` is own; `k` is the job's owner | the thief's | accessor |
| `leave(k)` :770 | `Slot::leave`, own; then `Slot::close` on every slot (picks nothing) | own | `sequence.rs:900` | the worker's own `k` | the worker's | its own `Arc<Run>`, **not the accessor**: U2 adds the lay through `E::with(this, ..)` before it |
| `leave(k)` :770 | the same | `k` | `sequence.rs:917` (`left_without_running`) | the worker whose factory returned without running | the thread that ran the factory | its own `Arc<Run>`. No core exists; the kit was never lifted |
| `rest`, `hold`, `free`, `end`, `running`, `any_listed`, `registry`, `after_wait`, `own` :679-820 | `Slot::rest`, `hold`, `free`, `end`, `own_counts`, `own_facts` on slot 0; `Board::count`, `lists`, `registry`, `after_wait` | worker 0 (`pick(0)`) | `idle.rs:478-479, 496, 549, 555, 595-635`, all inside `judge`, which runs only where `k == 0` (`idle.rs:137`) | the constant 0 | worker 0's | accessor (handle passed into `judge`) |
| new: `Slot::grow` | own | own | `fork.rs`, on `Offer::Grow` | own | the worker's | accessor |
| `take_notices` :428 | `Slot::take_notices`, own (after the stage it picks the kit: 3.2, `drain`) | own | `core.rs:510` (the collect of a turn), `run.rs:367` (`last_pass`, after the loop returned) | own | the worker's | `core.rs:510` uses the core's own `run` field, **not the accessor**: U2 lays there first. The collect is between items [V: `command grep -rnE '\.(receive|collect|take_inbox)\(' crates/eml_sched/src crates/eml_runtime/src`. The callers are `drive.rs:199` (the `Inbox` step), `drive.rs:299` (the `Look` step), `idle.rs:384` (`collect_woken`) and `idle.rs:460` (worker 0's wait in `judge`), all steps of the loop, and `eml_runtime` calls none]. If U2 adds a collect that runs inside an item, the kernel answers `Misuse` while a fork is pending, and U2 stops and reports. `last_pass` runs after the loop returned and also after a cut with levels pending; its refusal is expected and harmless (1.4, Notices). It needs no lay: the Leave step laid before it |
| `Drop for Run` | `Board::retire` | every worker whose kit rests | `run.rs`, `impl Drop for Run` | none: every seat | whichever thread drops the last `Arc<Run>` | `&mut Run`, **not the accessor**. Every `WorkerCore`'s `Drop` has laid its hand, or the worker never ran; no slot call can follow |

Calls that name a worker (possibly another) and pick nothing; a lifted kit does not matter to them:

| `Run` wrapper | Kernel call | Called from | Thread |
|---|---|---|---|
| `send(from, k, notice)` :449 | `Slot::send`, slot `k` | `Mailer::notify` (`run.rs:1179`) | any worker's or host's |
| `wake(t)` :529 | `Slot::wake`, slot `t` | `run.rs:296` (`ring_hosts`), `:621`; `idle.rs:580`; `core.rs:386` | any worker's |
| `leave`'s sweep :767 | `Slot::close`, every slot | `sequence.rs:900, 917` | the leaving worker's |
| `swap_holds`, `holds` :827-855 | `Board::raise_holds`, `Slot::lower_holds` on slot 0, `Board::holds` | `core.rs:368, 372`; `sequence/main_worker.rs:325` | any worker's; the main worker's |
| `notices`, `open_len`, `sleeps` :390-423, :712 | the slot's own reads | `run.rs`, `idle.rs` | the worker's |
| `take_detached` :991 | `Slot::take_detached`, own | `idle.rs:325` | the worker's |

Calls that go away: `take_own` (`fork.rs:50`) becomes `Hand::take`; `unjoined` (`fork.rs:56`) becomes `Board::pending(k)`, one load.

What the table shows: every call that picks a kit picks the calling thread's own worker, or worker 0 on worker 0's thread, or a worker that never ran, or, in `Run`'s drop, every worker after every core has laid. Five sites reach `Run` without the accessor (`rise`, the two `leave`s, the collect's `take_notices`, `Run`'s drop); each is covered as its row says. U2 rebuilds this table on its own tree (`grep -nE '\.(pick|take_idle|take_verdict|take_effect)\(' crates/eml_steps/src` and the callers of each `Run` wrapper), and CP-2 checks it. A new row that fails the sentence above is F-R.

Whether F-R is reachable is decided by review, not by a gate: G-lift covers only the fast path at N = 1, and U3's refusal tests cover the answer, not the reachability. **CP-2 decides it**, on U2's rebuilt table: it either confirms the sentence above for every row or names the row that sends the stage to F-R.

## 10. The test changes, by kind

The lists were completed by grep on the base tree, 7fbfaf74 [V: the command is under each list]. U1 and U2 run the same greps on their own trees. A test they find that is on no list below and needs a kind-1 or kind-2 change stops the unit until the plan is amended; a kind-3 change needs no agreement. Greps are run as `command grep` (in an agent's shell `grep` is a wrapper that skips ignored files).

**Kind 1, pass/fail changes (each one listed). All in U2.**

| Test | Change | Reason |
|---|---|---|
| `eml_steps` `open::tests::a_join_job_comes_back_by_its_serial` | deleted | `Open` has no join jobs. Replaced by `kernel::a_fork_comes_back_at_its_join` |
| `open::tests::an_older_join_is_not_taken_behind_a_newer_one` | deleted | the same. Replaced by `kernel::a_join_with_another_forks_serial_is_refused` |
| `open::tests::the_oldest_of_both_lists_is_taken_first` | deleted | the order rule changes. Replaced by `kernel::a_visit_takes_a_cell_job_before_a_fork` |
| `open::tests::len_counts_both_lists` | deleted | `Open` has one list; `open::tests::detached_jobs_leave_oldest_first` reads `len` |
| `eml_sched` `tests/end.rs` `a_joined_notice_at_the_last_pass_is_counted` | deleted | It pins that a last pass counts a `Joined` as left work. After the stage a `Joined` is in an inbox only while its worker's deck is not zero, and a last pass is then refused and counts nothing (1.4, Item close). Its run becomes the run of `an_item_that_returns_with_a_fork_still_lent_is_an_internal_error` (below) with the same expected stop, so it would pin nothing of its own |

No other test is deleted or moved between `run`, `run-fail` and `check-fail`. No test expects the refusal "a join job with a serial another worker holds", so none goes with it [V: `command grep -rn 'lent' crates/eml_steps/tests crates/eml_sched/tests crates/eml_sched/src` finds the set-up helper `kernel.rs` `lend` and `a_join_waits_only_for_a_lent_job`, and no assertion on that `Misuse`]. The five unit tests of `open.rs` are all of that file's [V: read].

**Kind 2, expected-value changes (a scope).**

- **U1, `eml_steps/tests/explore.rs`.** The pinned state counts of every row whose model has a fork: the ordinary rows, the two `exhaustive_` rows and the two `long_` rows. Also the row a weakened kernel must fail, if the new model moves which rows fail (`testing.md:205` names them).
- **U2, `eml_steps`.**
  - `open::tests::detached_jobs_leave_oldest_first`: its join job goes, so its last `len` is 0, not 1.
  - `tests/kernel.rs`, the tests that make or take a fork [V: `command grep -n 'publish(.*true)\|take_own\|newest_join\|join_begin\|join_take\|send_joined\|scan_visit' crates/eml_steps/tests/kernel.rs`, by enclosing function]: the helper `lend`, `a_publish_passes_a_wake_on_to_a_sleeper`, `a_close_wakes_a_sleeper_and_a_joiner`, `a_join_takes_its_own_notice`, `a_sleeper_does_not_join_and_a_joiner_does_not_park`, `an_ended_slot_neither_parks_nor_joins`, `a_worker_with_a_fork_out_does_not_roam`, `a_foreign_visit_needs_roam`, `a_holder_does_not_park`, `only_the_holder_sends_joined`, `a_join_waits_only_for_a_lent_job`, `a_joiner_does_not_take_its_notices`, `a_join_waits_for_its_own_job`. A fork is made through a hand, the answers are `Hand`'s (`Done`, `Here`, `Stolen`), a taken fork's key is its level, and where a test listed a cell job and a join job in one slot the visit's order is the new one. What each test pins does not change. `a_sleeper_does_not_join_and_a_joiner_does_not_park` runs with worker 1 as the main worker: a worker that is not the main worker reaches `Park` only through `roam`, which refuses while it owes, so the main worker's park from `Work` is the only park a joiner can attempt. The same grep also finds `a_listed_job_keeps_its_owner_awake`, `an_effect_other_than_the_pending_one_is_misuse`, `a_scan_does_not_visit_its_own_slot` and the helper `scan`. They publish cell jobs only, and they change by kind 3 [V: read].
  - `src/trust.rs` `every_machine_step_is_called_by_the_kernel`: it looks for each transition's call `inst.borrow().<name>(` in `board.rs`, `slot.rs` and `set.rs` only [V: `trust.rs:300-315`]. `offer` and `pop` fire in `deck.rs` or `hand.rs`, so its list of kernel files gains the new files that fire a transition. The test's statement (every transition is called by the kernel) does not change. architecture.md 「`eml_steps`の内部」, which the test cites, names the kernel's files (U2 writes it).
- **U2, `eml_sched`.**
  - The unit tests of `src/run.rs` that set a join job up with `Run::push(.., true)` [V: grep, `run.rs:1444, 1463, 1545`]: `a_park_holding_a_join_job_is_internal`, `a_refused_take_notices_is_internal`, `a_join_at_an_ended_slot_stops`. The set-up goes through a hand made with `Board::hand`; `a_refused_take_notices_is_internal` expects the new text (1.4, Notices). `a_refused_join_take_is_internal` (`:1478`) sets nothing up and keeps its expected value: `join_wait` tries `join_take` first (`run.rs:559`), which refuses because the kit owes nothing.
  - `tests/jobs.rs` `a_cell_job_behind_a_join_job_is_found`: it pins that a cell job is not hidden behind a join job, which the new order makes true by rule. It is kept. Its expected `ran` becomes `["cell", "join"]` (today `["join", "cell"]`). Worker 1 forks and then submits a cell job, and worker 0's scan is held until both are listed, so the first visit now takes the cell job [I: read of the test; U2 confirms].
  - The three tests that 1.4 (Item close) changes and keeps. In each, an item forks and another worker takes the child. The fourth test of that shape is deleted (kind 1, above).
    - `tests/par.rs` `a_joined_notice_that_reaches_the_loop_is_an_internal_error`. The item returns `Ok` after the thief sent its `Joined`. The stop becomes `Internal("an item returns with a fork it did not join")` at worker 0 (today `"a joined notice reaches the loop"`) [I: read; U2 confirms]. New name: `an_item_that_returns_without_taking_its_joined_notice_is_an_internal_error`. It pins the `Joined` side of `stolen`: the word is not zero while a `Joined` waits.
    - `tests/end.rs` `a_joined_notice_left_at_a_successful_end_is_an_error`. The item returns `Ok` while the thief still holds the child. The stop becomes the same `Internal` at worker 0 (today `"a joined notice is left at the end"`); its `claims` count stays 1 [I: read; U2 confirms]. New name: `an_item_that_returns_with_a_fork_still_lent_is_an_internal_error`. It pins the `lent` side, and that a `Joined` sent to a worker past its last pass changes nothing.
    - `tests/end.rs` `a_late_joined_notice_does_not_fail_an_exit`. It keeps its name and what it pins. Its script changes so that the item ends as an `exit` ends in real code: after `cells::end_with_exit(core.control(), 5)` the item returns `Err(Halt::Stopped)`, as the other exits of `end.rs` and `pool.rs` do [V: `end.rs:241-242`, `pool.rs:664-665`]. Today the script returns `Ok` after the exit, which no generated code does; after the stage that script would stop at the item close and no longer test an exit. Expected: `(stopped(0, Cause::Halt), Some(5))` (today `(None, Some(5))`) [I: read of `drive.rs:375`; U2 confirms]. The helper `a_late_joined` loses its `exit` parameter, because its other caller is deleted. The test pins that the refused last pass, with the `Joined` in the inbox, does not replace the item's stop.

    Each doc comment is rewritten to what the test pins. The reason these are kept and one is deleted: after the stage two states differ at the item close (the child is still lent; its `Joined` waits), and the exit is a third rule. A fourth test would repeat the second.
  - [V: a scan of every `fn` in `crates/eml_sched/tests` for a fork without a join (`fork::fork`, `fork_at` without `take_own`, `wait_join`, `join_of` or `fork::join`): only the four tests above (three kept, one deleted) and `an_item_that_returns_with_an_unjoined_fork_is_an_internal_error` (whose child nobody takes: unchanged) fork and return without joining.]
  - `tests/placement.rs` `each_kernel_function_has_one_caller_module`: its table loses `push_join(`, `take_own(` and `newest_join(` as `Open`'s operations and gains the hand's functions with the modules that may call them (`fork.rs`, `core.rs`).
  - The other tests that read the source of `eml_sched` or `eml_runtime` (`placement.rs`, `layers.rs`, `scan.rs`, `imports.rs`, `trust.rs`, and `crates/eml_runtime/tests/source.rs`), where a name or a count they pin is in code U2 rewrites (`fork.rs`, `run.rs`, `core.rs`, `idle.rs`, `par.rs`).
  - Which job a visit returns when a slot has both kinds is pinned only by `jobs.rs`'s test above. `placement.rs` and `scan.rs` read source, and no other test in `crates/eml_sched/tests`, `crates/eml_runtime/src` or `crates/eml_runtime/tests` puts a fork and a cell job on one list at once [V: a scan for tests that call both a fork (`fork::fork`, `fork_at`, `eml_rt_fork`) and a cell job (`fork_cell`, `submit`, `AsyncForkJob`). It finds this test and `eml_runtime`'s `par::tests::a_join_wait_with_a_compute_and_a_task`, whose fork comes only after the cell job has run].
- **Messages.** Two `Internal` texts change: the refused `take_notices` (1.4), and the refused `roam`, which becomes `"a worker roams with a fork pending or a job held"` (today `"a worker roams with a join job listed, lent or held"`), because no join job is listed any more. `run.rs`'s `a_refused_roam_is_internal` reads it (kind 2). Two are new: `"a worker forks out of its turn"` and `"a deck ran out of levels"`. `"a join's own job is behind a newer one"`, `"an open list ran out of serials"` (cell jobs) and `"a worker publishes out of its turn"` (cell jobs) keep their text [V: `command grep -rn 'takes its notices\|behind a newer one\|ran out of serials' crates tests docs/spec`: `run.rs`, `tests/par.rs`, and scheduler.md 「`par`のforkとjoin」 and 「runの終わり」, which U2 writes].
- **U3, `ui::run_counts`.** The snapshot's `run` count goes from 656 to 657 for the new file `run/par/flat_loop.em`.
- **U3, `aot.rs` `SCOPE`.** The `par` row goes from 26/26 to 27/27 for the same file (`build::the_end_to_end_scope_matches_its_table`).
- No other UI output, diagnostic, stage dump or `RunStats` snapshot changes: the stage changes no generated code and nothing the heap counts, and `crates/eml_cli/tests/bench.rs` pins the `RunStats` of `pfib` and the `par_*` programs. If one changes, U2 stops.

**Kind 3, mechanical follow-ups (expected values byte-identical).**

- `Slot::publish(job, false)` loses its second argument at every call [V: 16 lines of `tests/kernel.rs` name `publish(`].
- Tests of `eml_sched` that fork through `fork::fork`, `fork::take_own` and `fork::wait_join` keep those calls, whose signatures stay (`tests/par.rs`, `owners.rs`, `hooks.rs`, `jobs.rs`, `end.rs`, `policy.rs`, `seat.rs`, `support.rs`). A test that reaches under them changes its set-up only.
- `trust.rs` `FILES`.
- `tests/kernel.rs`: the helper `scan` and every `match` on `Visit` gain the `Raced` arm, which a test on one thread never sees.
- The unit tests in `eml_sched/src` that call `Run::scan_visit` or `Run::push(.., false)` (`idle.rs:701, 756, 762`, `monitor.rs:114`, `run.rs:1276`) take the new answer and lose the `join` argument [V: grep]. The three of `run.rs` that set up a join job are kind 2 (above).

**New tests** (not changes; named in the units).

- U2, `eml_steps` `kernel::`: the three replacements above; `a_stolen_fork_is_settled_at_its_join`; `a_level_is_made_once_and_reused`; `the_deck_agrees_with_the_explorers_model` (3.5). In one thread no visit answers `Raced`, and that last test asserts it for every sequence it drives.
- U2, `eml_steps` `kernel::a_retired_board_lifts_no_kit`: after `Board::retire`, a fresh hand's `lift` is `false`, `Slot::grow` for that worker answers `Grown::Misuse`, and a second `retire` changes nothing. A hand that held its kit across `retire` still lays and lifts it.
- U3, `eml_steps` `kernel::`:
  - `an_index_call_with_the_kit_lifted_is_misuse` (`roam`, `park`, `scan_visit` as thief, `join_begin`, `grow`, `take_notices`, each after `lift`);
  - `a_second_hand_for_one_worker_lifts_nothing` (two hands from `Board::hand(k)`; the second's `lift` is `false` while the first holds the kit, and `true` after the first lays);
  - `a_hand_of_another_board_does_not_reach_this_board` (two boards; a hand of board B is lifted; board A's slot calls for the same index succeed on A's own kit, and A's word and cells are unchanged by B's forks);
  - `a_lifted_hand_refuses_out_of_turn` (`offer` when owing, `take` at depth 0, `take` when owing, `take` with a wrong serial leaves the kit consistent);
  - `a_worker_does_not_rest_with_a_fork_pending` (`roam`, `park`, worker 0's park, the main worker's park, `take_notices`, each at depth 1 and when owing);
  - the two `Raced` tests below.
- U3, `eml_sched`:
  - `a_worker_that_panics_with_forks_pending_ends_the_run` (the kit is lifted at the panic; `leave` still sweeps; the run's stop is the panic's, not the refused last pass's);
  - `a_cut_with_forks_pending_keeps_its_cause` (an item forks twice and returns `Err(Halt::Stopped)`; the run's stop is `Cause::Halt` for that worker, with the last pass refused);
  - `a_fork_past_the_last_level_is_an_internal_error` (the shell's mapping tested against the kernel's `Full` value; no test-only field).
- U3, UI: `tests/ui/run/par/flat_loop.em`, below.

**How `Raced` is tested (C-12, C-24).** No test can place a step between the two halves of a shipped visit: the load and the compare-and-swap are one call under the victim's lock (C-5), the owner's `offer` and `take` take no lock, and a seam in `src/` for a test is not allowed. So no test makes one visit answer `Raced` on demand. The rule is pinned in three parts, none with a hook and none whose verdict depends on the machine's speed:

1. **What a `Raced` visit leaves behind, on one thread.** By C-12's first sentence the kernel's state after a `Raced` visit is its state before the visit, in which that slot has no answer yet. `kernel::a_scan_does_not_end_or_park_past_a_slot_without_an_answer` (`eml_steps`): on a board of three workers, worker 1 scans. After slot 2 answers `Empty` and before any visit of slot 0, `Board::scan_end(1)` is `None`, worker 1's `Slot::park` is `Misuse`, and a second visit of slot 2 is `Misuse`. After slot 0 answers `Empty`, `scan_end(1)` is `Some(Park)`. The same with a fork on offer in slot 0, where the visit answers `Took`. The kernel's scan position enforces this today [V: `board.rs:755-774`, `slot.rs:954-963`; `kernel::an_effect_other_than_the_pending_one_is_misuse` pins the two-worker case]; the test pins that the deck's visits keep it. It follows that a shell which went on past a `Raced` slot cannot park: its `scan_end` is refused, and the run ends with `Internal("a worker ends a scan out of its turn")`.
2. **A real `Raced`, on two threads.** `kernel::a_raced_visit_changes_nothing` (`eml_steps`): the shipped `Board`, one `Hand` and two `Slot`s, each slot behind a test-local `Mutex` as in `tests/kernel.rs` today, and no shell.
   - The owner's thread does a fixed 2,000 rounds: `offer`, then `take`; after `Stolen` it does the join (`join_begin`, a wait on a test-local `Condvar` for the thief's ring, `join_take`).
   - The thief's thread visits the owner's slot from `Roam` (the `Foreign` form, in which no idle step of the owner is involved) until the owner has finished: on `Took` it sends the job back with `send_joined` and roams again; on `Empty` and on `Raced` it visits again.
   - Checked: no answer is `Misuse`, so a visit after a `Raced` one finds the thief's position and held job as they were; every round's job comes back exactly once, to the owner's `take` or through one `Joined`; at the end the word is 0 and `Board::pending` is false.
   - The verdict does not depend on how many visits raced. The count of rounds is fixed and not timed; U3 lowers it if the test nears 1 s in the debug build.
3. **The shell's repeat, in real runs.** `tests/ui/run/par/flat_loop.em`: `m5_flat.em` of section 13 with 2,000 iterations and a header comment in Japanese; it prints `6000`. It runs in `ui::run::par`, in `ui::run_workers::par` (N = 2 and 8, with the `RunStats` comparison) and 20 times per mode in the stress row of G-par. The flat loop is the program that makes visits race (5.3). A shell that mishandles `Raced` ends such a run with `Internal` (part 1) or with a wrong sum. [V: on the base binary 2,000 iterations take 0.01 s at N = 2 and 0.04 to 0.06 s at N = 8, so the file is far inside the 1 s rule.]

CP-2 also reads `idle::scan` and `idle::foreign` against C-12 and C-24: both go through `idle::visit`, whose loop repeats the same slot and has no other exit; the point between two visits does nothing today, which C-12 allows.

## 11. Conformance criteria

| ID | Rule |
|---|---|
| C-1 | With the kit lifted, a fork and a join that finds its job MUST NOT take a lock or touch the grip, and MUST perform exactly one read-modify-write each, on the deck's word. The fork MUST read `waiting` after its `fetch_add`. |
| C-2 | Every pending fork MUST be on offer from the fork's `fetch_add` until its own join's `fetch_sub` or a successful steal. No code path MAY hold a pending join job anywhere else. |
| C-3 | Every access to a deck's word MUST be a vstd `atomic_ghost` operation that fires its transition in the operation. No `Ordering` other than `SeqCst` MAY appear in `eml_steps`, and the stage MUST NOT add or change an `Ordering` in `eml_sched`, `eml_runtime` or `eml_heap`. |
| C-4 | A cell MUST be read or written only with its permission. A thief MUST NOT read a cell before its compare-and-swap succeeds. |
| C-5 | A steal MUST be one call with `&mut Slot` of the victim: the compare-and-swap, moving the job out, keeping the cell's permission, `lent`, and the thief's held job. The machine's `stolen` MUST hold from the compare-and-swap. The exec `lent` MUST be reachable only through the slot. |
| C-6 | `settle` MUST run in the call that takes the `Joined` of the owed level, and nowhere else. `offer` and `take` MUST refuse while the kit owes. |
| C-7 | **Rule K.** Every public function of `eml_steps` MUST take at most one kernel value, and its `requires` MUST be that value's `wf` only. No function MAY take a `Hand` together with a `Slot`, a `Set` or a `Board`. A `Hand` MUST be owned by one `WorkerCore` and MUST NOT be shared or put behind a lock. `Run` MUST NOT hold a hand, and the seat MUST NOT have an `issued` flag: `Board::hand(k)` is an ordinary constructor. |
| C-8 | `eml_steps` MUST stay without `unsafe` and without trusted items: `PATTERNS` in `src/trust.rs` unchanged, every new file in `FILES`. The stage MUST NOT add a row to the trust list. |
| C-9 | `claims::no_listed_job_is_stranded` MUST cover every pending fork and every cell job, with its present `ensures`. The stage MUST NOT replace any part of a proved claim by an argument. |
| C-10 | `fork_worker` and `mark` MUST stay at the fork. G-par MUST pass. |
| C-11 | `Hand::take` MUST compare the cell's serial with the caller's, and `join_take` the notice's tag with the kit's `owed`, in every build. The serial counter MUST only grow. |
| C-12 | `Visit::Raced` MUST leave the slot, the word's machine state and the thief's position unchanged, and the shell MUST repeat that visit. No count of repeats MAY exist. A scan MUST NOT reach `Park` past a slot whose last visit answered `Raced`. The stop point of C-24 MAY end the repeat only to act on the worker's own stop word or to start the scan again; it MUST NOT continue the scan as if the slot were empty. |
| C-13 | A cell MUST stay allocated while its slot or a kit holds a handle of it. `Run`'s `Drop` MUST call `Board::retire`, and nothing else MAY call it; it drops every kit resting in its seat, so that no kit's vector or cell handle outlives the run. `Job` MUST have no drop glue: `const _: () = assert!(!core::mem::needs_drop::<Job>());` in `eml_sched`. G-miri's rows MUST report no leak. |
| C-14 | The stage MUST NOT add: a per-worker flag that generated code reads, a rule naming call sites or built-ins, a constant chosen by measurement, an exception for the main worker (except the one case of section 7, reported), or a mode that depends on the number of workers. |
| C-15 | The Close MUST pass G-M, except that a miss of M5 at N = 2 is handled by C-26. U2 MUST pass G-lift. M1 MUST fall at least 10% against both copies in every round. If it falls less than 20% in any round, the Close's commit message MUST record the user's decision under F-4. |
| C-16 | testing.md's fork-path rule MUST name `Hand::offer`, `Hand::take` and `idle::step`, and G-inline MUST pass. |
| C-17 | Every call of worker-thread code in `eml_sched` that reaches an index function of `Slot`, `Set` or `Board` MUST go through the laying accessor, or be one of the five sites of section 9 that reach `Run` without it. Three of them need no lay, and their rows say why the kit is in the seat: `rise`, the `leave` of `left_without_running`, and `Run`'s drop (`Board::retire`). The other two MUST lay first, and U2 adds the lay: the Leave step's `leave`, and the collect's `take_notices` (`core.rs:510`). A read of `Run` that makes no kernel call MAY bypass it. `sequence.rs` MUST lay before `Run::leave`. A breach MUST be `Misuse` recorded as `Internal`. |
| C-18 | The kernel MUST refuse `roam`, every park and worker 0's verdict entry unless the kit's depth is 0 and it owes nothing, for every worker, except the main worker, and only if the main-worker row of section 7 was taken and reported. |
| C-19 | If G-0P or U2's G-verus cannot pass, the stage MUST stop and report. It MUST NOT ship a fork that goes through the slot's lock or the grip on every fork, and MUST NOT weaken a gate. |
| C-20 | The deck word MUST stay an atomic in `Board` that any thread can load without a lock, without a kit and without a hand. A read-only kernel accessor for "worker k has a level on offer" (`top < bottom`) with no `ensures` MUST be addable without touching `proto`. `listed[k]` MUST stay such a word for cell jobs. |
| C-21 | The fork MUST decide whether to pass a wake on from one load of `waiting` that reads `sleepers` and `searching` together, made after the fork's job is on offer, and MUST NOT pass a wake on while `searching > 0`. In the design this is today's `probe`, unchanged. Under F-2 it is `dprobe`, with the same load and the same condition. |
| C-22 | `agree`, `owes`, `rests` and the widened `guard` MUST be stated over a worker's position, its deck and its sleeping shape. They MUST NOT assume that a worker enters the idle steps only by `IncSleepers`, or that a searcher's `Scan` follows its `IncSearching` at once. A searching worker at depth 0 that owes nothing MUST be allowed to take from a deck. |
| C-23 | `join_take` MUST stay callable in a section of the worker's own slot before any `join_begin` for that level, leaving `joining` unset, and `send_joined`'s shell MUST keep setting the parent's `NOTICE` after its section. |
| C-24 | The shell's repeat after `Visit::Raced` MUST stay a loop in the shell with a point between two visits where the shell may stop. The kernel MUST NOT require the repeat. |
| C-25 | `Hand::offer` MUST stay the only way a fork becomes visible to another worker. It MUST take the serial at the offer. It MUST NOT require that the offered fork is the worker's newest fork (only that it is the newest offered one), and nothing in the deck MAY require that `fork_worker` and `mark` ran in the same call as the offer. |
| C-26 | The stage MUST NOT add a spin, a back-off constant or a wake rule of its own to make an M5 row pass. M5 at N >= 4 MUST NOT be a pass condition. If M5 at N = 2 misses G-M's bound, the report MUST say so and name the join block and the pusher's wake as the row's cost (5.4). On such a miss U2 stops before its commit and reports the row with its floor; the user decides whether the stage goes on. The commit message records the decision. A repeat of the miss at the Close is recorded in benchmarks.md and does not block the Close. |
| C-27 | The shell MUST keep its three `Joined` arms (the loop's take of the inbox, the last pass's count, `finish`'s check) with today's answers and messages. It MUST NOT turn one into a panic or `unreachable!`, and MUST NOT delete `Notice::Joined` from what a last pass counts. The claim `a_worker_without_a_fork_has_no_loan` MUST be proved with the `ensures` of 3.3. |

C-20 to C-26 keep the two later items of 1.8 buildable (C-27 is 1.4's): `par-linger`'s new idle edge is an index call, so the kit is laid there as at any other; a latent fork's promotion at a safepoint lifts and offers.

## 12. Unresolved items, each with a default

| ID | Item | Default |
|---|---|---|
| Q-1 | Whether the kit is moved out of the seat's cell at a pick or borrowed in place (`PCell::borrow_mut` exists [V: vstd `pcell.rs:168`]) | Moved, as verified in `R-final-vx.rs`. In place only if G-M's probe rows show the moves |
| Q-2 | Whether a level's cell is one allocation or cells come in blocks | One per level, as verified. Blocks only if G-M's M1 is under 20% and the profile points at the handle's indirection |
| Q-3 | Whether the cell is `PCell<Option<(u64, J)>>` or vstd's `pcell_maybe_uninit::PCell<(u64, J)>` (no discriminant write) | `Option`, as verified. The other under the same condition as Q-2 |
| Q-4 | Whether `Slot::grow` adds one level or several per call | One |
| Q-5 | The names of the laying accessor and the plain one, and which of today's 26 `core.run()` uses make no kernel call | The implementer's; functions that take `&WorkerCore` and reach an index call change to `&mut WorkerCore` |
| Q-6 | Whether the kernel's `J` bound for sharing a cell across threads needs stating | Stated where `Slot<N, J>` states its own today; `Deck` is generic in `J` |

## 13. The measurement protocol

- **Two base copies.** Build the stage's parent commit twice, in two directories whose paths have the same length (for example `<scratch>/b5/base` and `<scratch>/b5/bas2`), with `cargo build --release -p eml_cli`, and use each `target/release/eml` in place. The difference between the two copies on a row is that row's **floor**. The candidate is compared with both.
- **One round** of one row: 21 alternating runs of binaries A and B (whole process), then 21 alternating `--load-only` runs. The **run part** of a binary is the difference of its two medians. The row's number is the change of B's run part against A's. Three rounds per row.
- **Scope.** The whole batch runs inside one `systemd-run --user --scope -q -p MemoryMax=8G`, and each eml process under `timeout 60`, one at a time. A scope per process makes the N = 4 times bimodal [V]. Start only on a quiet machine (load average under 2); if rows move by tens of percent between rounds, discard the batch.
- **`taskset -c 0-7`** on the three rows at N = 1 only: M1, M5 at N = 1 and `fib 38`.
- **Outputs.** Before measuring a row, `batch.sh` runs the candidate and the first base copy once each on that row's program, arguments and worker count, and compares the output (standard output and standard error together; `$(...)` drops trailing newlines) and the exit status. A difference prints a line starting with `OUTPUT-DIFF`; G-M fails if any such line is printed.

`measure.sh` (set `REPO` to the repository; run from anywhere):

```bash
#!/usr/bin/env bash
# usage: measure.sh LABEL BIN_A BIN_B WORKERS TASKSET(yes|no) ROUNDS FILE [ARGS...]
# Must run inside one `systemd-run --user --scope -q -p MemoryMax=8G` scope (see batch.sh).
set -u
label=$1; a=$2; b=$3; n=$4; ts=$5; rounds=$6; file=$7; shift 7
cd "$REPO" || exit 1
runs=21

one() { # bin, extra flag ("" or --load-only); prints microseconds
  local bin=$1 flag=$2 t0 t1 pre=(timeout 60)
  shift 2
  [ "$ts" = yes ] && pre+=(taskset -c 0-7)
  t0=$EPOCHREALTIME
  if [ -n "$flag" ]; then
    "${pre[@]}" "$bin" run --workers "$n" "$flag" "$file" "$@" >/dev/null 2>&1 || echo "FAIL $bin" >&2
  else
    "${pre[@]}" "$bin" run --workers "$n" "$file" "$@" >/dev/null 2>&1 || echo "FAIL $bin" >&2
  fi
  t1=$EPOCHREALTIME
  echo $(( (${t1/./} - ${t0/./}) ))
}

median() { sort -n | sed -n "$(( (runs + 1) / 2 ))p"; }

for r in $(seq 1 "$rounds"); do
  fa=$(mktemp); fb=$(mktemp); la=$(mktemp); lb=$(mktemp)
  for i in $(seq 1 $runs); do
    one "$a" "" "$@" >>"$fa"; one "$b" "" "$@" >>"$fb"
  done
  for i in $(seq 1 $runs); do
    one "$a" --load-only "$@" >>"$la"; one "$b" --load-only "$@" >>"$lb"
  done
  ma=$(median <"$fa"); mb=$(median <"$fb"); lda=$(median <"$la"); ldb=$(median <"$lb")
  ra=$((ma - lda)); rb=$((mb - ldb))
  whole=$(( (mb - ma) * 1000 / ma )); run=$(( (rb - ra) * 1000 / ra ))
  echo "$label N=$n round=$r whole_us A=$ma B=$mb load_us A=$lda B=$ldb run_us A=$ra B=$rb whole_change_permille=$whole run_change_permille=$run"
  rm -f "$fa" "$fb" "$la" "$lb"
done
```

`batch.sh` (run as `systemd-run --user --scope -q -p MemoryMax=8G bash batch.sh`; `B1`, `B2` the two base binaries, `C` the candidate, `P` the directory of the programs below, `M` the path of `measure.sh`):

```bash
#!/usr/bin/env bash
set -u
cd "$REPO" || exit 1
check() { # n file args...: the candidate's output and exit status equal the base's
  local n=$1 oc ob sc sb; shift
  oc=$(timeout 60 "$C" run --workers "$n" "$@" 2>&1); sc=$?
  ob=$(timeout 60 "$B1" run --workers "$n" "$@" 2>&1); sb=$?
  if [ "$oc" != "$ob" ] || [ "$sc" != "$sb" ]; then echo "OUTPUT-DIFF N=$n $*"; fi
}
row() { # id n taskset file args...
  local id=$1 n=$2 ts=$3; shift 3
  check "$n" "$@"
  bash "$M" "$id-floor"   "$B1" "$B2" "$n" "$ts" 3 "$@"
  bash "$M" "$id-vs-base" "$B1" "$C"  "$n" "$ts" 3 "$@"
  bash "$M" "$id-vs-bas2" "$B2" "$C"  "$n" "$ts" 3 "$@"
}
check 8 bench/pfib.em 30
row M1 1 yes bench/pfib.em 30
for n in 2 4 8; do row M2 $n no bench/pfib.em 30; done
row M5n1 1 yes "$P/m5_flat.em"
row M5n2 2 no "$P/m5_flat.em"
row cnap8 8 no "$P/cnap8.em"
row cnap 4 no "$P/cnap.em"
row scan8 8 no "$P/scan8.em"
row pfib_cos 2 no "$P/pfib_cos.em"
row pfib_cos 8 no "$P/pfib_cos.em"
row M3 4 no "$P/m3_coarse40.em"
row M4 2 no "$P/m4_unbalanced.em"
row fib38 1 yes "$P/fib.em"
echo DONE
```

A row's printed `run_change_permille` is in tenths of a percent. `bench/pfib.em` is in the repository. The other programs:

`m5_flat.em`:

```

import Std.Par

loop : Int -> Int -> <Panic> Int
loop i acc =
  if i == 0 then acc
  else
    let (a, b) = Par.par (fn () -> 1) (fn () -> 2)
    loop (i - 1) (acc + a + b)

main : Unit -> <IO, Panic> Unit
main () = println (show (loop 1000000 0))
```

`cnap8.em`:

```
import Std.Par

link on linux "libc.so.6"

extern "C" pure symbol "usleep" nap : Int as int -> <Panic> Int as int

go : Int -> <Panic> Int
go n =
  if n == 0 then nap 200000
  else
    let (a, b) = Par.par (fn () -> go (n - 1)) (fn () -> nap 200000)
    a + b

main : Unit -> <IO, Panic> Unit
main () = println (show (go 7))
```

`cnap.em`:

```
import Std.Par

link on linux "libc.so.6"

extern "C" pure symbol "usleep" nap : Int as int -> <Panic> Int as int

main : Unit -> <IO, Panic> Unit
main () =
  let (abc, d) =
    Par.par
      (fn () ->
        let (ab, c) =
          Par.par
            (fn () ->
              let (a, b) = Par.par (fn () -> nap 300000) (fn () -> nap 300000)
              a + b)
            (fn () -> nap 300000)
        ab + c)
      (fn () -> nap 300000)
  println (show (abc + d))
```

`scan8.em`:

```
import Std.Par
import Std.Bytes
import Std.Byte

leaf : Bytes -> Bytes -> <Panic> Int
leaf needle big =
  match Bytes.find needle big with
    | Some i -> i
    | None -> 0 - 1

go : Int -> Bytes -> Bytes -> <Panic> Int
go n needle big =
  if n == 0 then leaf needle big
  else
    let (a, b) = Par.par (fn () -> go (n - 1) needle big) (fn () -> leaf needle big)
    a + b

main : Unit -> <IO, Panic> Unit
main () =
  let big = Bytes.make 1000000000 (Byte.wrap 0)
  let needle = Bytes.push (Byte.wrap 2) (Bytes.make 3 (Byte.wrap 1))
  println (show (go 7 needle big))
```

`pfib_cos.em`:

```
import Std.Par
import Std.Float

link on linux "libm.so.6"

extern "C" pure symbol "cos" ccos : Float -> Float

pfib : Int -> <Panic> Float
pfib n =
  if n < 2 then ccos (Float.of_int n)
  else
    let (a, b) = Par.par (fn () -> pfib (n - 1)) (fn () -> pfib (n - 2))
    a + b

main : Unit -> <IO, Panic> Unit
main () = println (Float.to_fixed 3 (pfib 30))
```

`m3_coarse40.em`:

```
-- `pfib.em`と同じ`par`の再帰を、カットオフ20で動かす。forkするのは20以上の呼び出しだけで、子はそれぞれ`fib`の
-- 逐次の仕事を持つ。釣り合った再帰の速さの伸びを測る行である (docs/implementation/benchmarks.mdの「基準のプログラム」)。
-- 引数がなければ大きさ20 (回数のテストと`bench/run.sh`の大きさ)、引数があれば何であれ大きさ30で動く。
import Std.Par
import Env

fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

pfib : Int -> Int -> <Panic> Int
pfib cutoff n =
  if n < cutoff then fib n
  else
    let (a, b) = Par.par (fn () -> pfib cutoff (n - 1)) (fn () -> pfib cutoff (n - 2))
    a + b

size : Unit -> <IO, Panic> Int
size () =
  match Env.args () with
    | Nil -> 20
    | _ -> 30

main : Unit -> <IO, Panic> Unit
main () = println (show (pfib 20 40))
```

`m4_unbalanced.em`:

```
import Std.Par

fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

main : Unit -> <IO, Panic> Unit
main () =
  let (abc, d) =
    Par.par
      (fn () ->
        let (ab, c) =
          Par.par
            (fn () ->
              let (a, b) = Par.par (fn () -> fib 36) (fn () -> fib 33)
              a + b)
            (fn () -> fib 33)
        ab + c)
      (fn () -> fib 33)
  println (show (abc + d))
```

`fib.em`:

```
-- 呼び出しと `Int` の算術。
fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

main : Unit -> <IO, Panic> Unit
main () = println (show (fib 38))
```

## Appendix C. Fallback F-R: the permanent hand

Taken only for the one failure of section 7. Its experiment is `R-final-vx-fr.rs` (same `Cargo.toml` and command as 5.1; `61 verified, 0 errors` [V: rerun]; 14 mutations each rejected [D]). It is a different mechanism for the same deck; sections 1.2 (cells), 1.8, 5.2 to 5.4, 8, 13 and rows C-2 to C-5, C-8, C-10 to C-16, C-19, C-20, C-22 to C-26 stand, and the rest is replaced as follows.

- **The hand is permanent.** It is issued once per seat (`Board::hand(k) -> Option<Hand>`, one `swap` of a flag `Seat.issued` whose ghost state holds the token until then) and keeps the deck's owner side for the whole run: `depth`, `st: Has | Lacks | Due`, `fresh`, the serial counter, its cell handles, the token `own[k]` and the free cells' permissions. There is no kit, no `lift`, no `lay` and no laying accessor.
- **The position stays in the seat** behind today's grip. Every index call keeps its signature. A token `stowed[k]` joins the position in the grip's permission.
- **The word** gains bit 63 **shut** and bit 62 **carry mark**; `top` is bits 32 to 61, so a deck has at most `2^29` levels. Initial value: shut.
- **Invariant `opens`**: a worker not at `Work` has `stowed[k]`, and `stowed[k]` implies shut and unmarked. So an open deck's worker is at `Work`, and the hand's compare-and-swap on an open word is its proof of `Work`.
- **The tray**: `Seat.tray: PCell<Option<Tray>>` behind `Seat.tray_at: AtomicBool`. It holds the slot side's cell handles, the stolen cells' permissions and the token `shelf[k]`. A thief takes it inside its visit; the hand takes it in `regain` and `grow`, which the shell calls in a section of its own slot.

| Operation | Who | Atomic operation | Transition |
|---|---|---|---|
| `Hand::offer` | hand | `compare_exchange(seen, seen + 1)` on an open word; failure answers `Shut(job)` or `Raced(job)` | `offer`: needs `!shut`, `st is Has`; sets `fresh` |
| `Hand::probe` | hand | load of `waiting`; if a worker sleeps and none searches, `compare_exchange(seen, seen + 2^63 + 2^62)` | `dprobe` (clears `fresh`), or `hand_over` (clears `fresh`, sets shut and the mark), answer `Carry` |
| `Slot::carry` | index call, own slot | `compare_exchange(w, w - 2^62)` | `carry`: takes the mark, sets `stowed`, moves the position as F-2's `dcarry` |
| `Hand::take` | hand | `fetch_sub(1)` | `pop`; `st = Lacks` if stolen |
| steal | thief, victim's slot | load; tray; `compare_exchange(w, w + 2^32)` | as the design, with `shelf[j].spare` |
| settle | `Slot::join_take` | `compare_exchange(w, w - 2^32)` when `top == bottom + 1` | `join_take` with `top - 1` |
| `Hand::regain` | hand | load (`top <= bottom`), then the tray | `due`, then `regain` (`spare -= {depth}`, `st = Has`) |
| `Hand::grow` | hand | the tray | `grow` |
| `Hand::close` | hand, before the worker leaves `Work` | `compare_exchange(w, w + 2^63)` | `close`: needs `!fresh` |
| `Slot::stow` | index call, own slot | load | `stow`: needs shut and no mark; `stowed[k] = Shut`, or `Bare` if `top == 0 && bottom == 0` |
| `Slot::open` | index call, own slot, on `Offer::Shut` | `compare_exchange(w, w - 2^63)` | `open`: needs `hands[k] == Work`, no mark; clears shut and `stowed[k]` |

- The five transitions that leave `Work` (`push`, `roam`, `park_refuse`, `park_begin`, `swept_seen`) require `stowed[k]`; `roam`, the parks and worker 0's verdict entry require `Bare`.
- Invariants beyond the design's: `opens`, `stows`, `marks` (`mark ==> shut`), `freshes` (`fresh ==> !shut`), `working` (`fresh || mark` implies `hands[k] == Work`), `guard` for decks with the disjunct `own[j].fresh || deck[j].mark`. The claim's `ensures` gains that disjunct. `proto` goes from 64 to 75 transitions.
- The shell calls `Hand::close` then `Slot::stow` at the idle entry, before a cell job's publish and before `Run::leave`; `Slot::open` on `Shut`; `Slot::carry` on `Carry`.
- Its G-0P is 6.2 with those invariant names, the claim's one added disjunct, and the mutations: `park_begin` without `Bare`; `offer` without `!shut`; `scan_miss` without the read; `roam` without `stowed`; `open` without `!mark`.
- The invariants it names, stated (each verifies in `R-final-vx-fr.rs` in the one-worker form, except the `Bare` half of `stows` and `guard`):
  - `opens`: `hands[k]` is not `Work` implies `stowed[k]` is not `No`.
  - `stows`: `stowed[k]` not `No` implies `deck[k].shut && !deck[k].mark`; `stowed[k] is Bare` implies `deck[k].top == 0 && deck[k].bottom == 0`.
  - `marks`: `deck[k].mark ==> deck[k].shut`.
  - `freshes`: `own[k].fresh ==> !deck[k].shut`.
  - `working`: `own[k].fresh || deck[k].mark` implies `hands[k] == Work`. It follows from the four above and is what `offer` and `dprobe` use in place of `have hands >= [k => Pos::Work]`.
  - `guard` for decks (`dguard` in `R-final-proto2-A.rs`): a deck with `top < bottom` has an awake taker, or `own[j].fresh || deck[j].mark`, or `carrying(hands[j])`, or a rescuer.
  - `agree`: `deck[k].bottom == own[k].depth`; `depth <= cells.len()`; `top <= bottom + 1`; `top == bottom + 1 ==> st is Lacks`; `st is Has or Due ==> top <= bottom`; `st is not Has ==> depth < cells.len()`.
  - `cells`: `own[k].cells == shelf[k].cells`; for `top <= i < bottom`, `deck[k].ids[i] == own[k].cells[i]`.
  - `stolen`: `shelf[k].spare` is exactly the levels below `top`, and level `depth` while `st` is not `Has`; its second sentence is the design's.
  - `owes`: `slots[k].joining ==> deck[k].top == deck[k].bottom + 1`. `rests`: a sleeping, roaming or judging worker has `stowed[k] is Bare`.
- The shell's duties, by site:
  - `WorkerCore::new`: `Board::hand(k)`, once; `None` is `Internal`.
  - `fork::fork`: `offer`; on `Shut`, `Slot::open()` on its own slot and offer again (`open` answers `Misuse` if the worker is not at `Work`); on `Raced`, offer again; on `Grow`, `Hand::grow` in a section of its own slot; then `probe`; on `Carry`, `Slot::carry()` and then today's `PassOn` and `Wake`.
  - `fork::wait_join`: `join_begin`, `join_take`, then `Hand::regain` in the same section.
  - The idle entry (before `roam` and before a park), a cell job's publish, the Leave step and `WorkerCore`'s drop: `Hand::close`, repeated on `false`, then `Slot::stow` (not in the drop).
  - `left_without_running`: nothing; the deck's initial value is shut, and `Run::leave` stows.
- The conformance rows it replaces:

| ID | Text under F-R |
|---|---|
| C-1 | A fork and a join that finds its job MUST NOT take a lock, touch the grip or touch the tray, and MUST perform exactly one read-modify-write each, on the deck's word. The fork MUST read `waiting` after its exchange succeeds. |
| C-6 | The settle MUST run in the call that takes the `Joined` of the owed level, and nowhere else. `offer` and `take` MUST refuse while the hand lacks its level. |
| C-7 | Rule K as in the design. No function MAY take a `Hand` together with a `Slot`, a `Set` or a `Board`. `Board::hand(k)` MUST be the only way to make a hand and MUST answer `None` after the first call (the `issued` flag). A `Hand` MUST be owned by one `WorkerCore` and MUST NOT be shared or put behind a lock. |
| C-9 | `claims::no_listed_job_is_stranded` MUST cover every pending fork and every cell job. Its `ensures` MUST be today's with exactly one disjunct added: the owner's probe is due or its carry mark is set (`own[j].fresh \|\| deck[j].mark`). |
| C-17 | The shut bit MUST be set only by the hand and cleared only by `Slot::open`, which MUST require the worker's position to be `Work`. The five transitions that leave `Work` MUST require `stowed[k]`. The worker's thread MUST call `Hand::close` and `Slot::stow` before an index call that leaves `Work`, and `sequence.rs` MUST do so before `Run::leave`. There is no laying accessor. |
| C-18 | The kernel MUST refuse `roam`, every park and worker 0's verdict entry unless the deck was stowed bare (shut, no mark, `top == 0`, `bottom == 0`), for every worker, except the main worker, and only if the main-worker row of section 7 was taken and reported. |
| C-21 | The first sentence of the design's C-21, unchanged. Under F-R it is `Hand::probe`: `dprobe` fires on every other reading, and the carry mark is set only when that one load says a worker sleeps and none searches. |

  The level limit in spec rule 8 and R-15 is `2^29`. Section 9's table loses its "reaches `Run` by" column: no site lays anything.
- Not verified for it: its embedding in `proto`, the `Bare` half of `stows`, the explorer, any prototype.

## Appendix D. The proof scaffold `R-final-proto2-A.rs`

- **What it is.** A copy of `crates/eml_steps/src/proto.rs` at 7fbfaf74 with a deque added, written as a module `proto2` of `eml_steps` (it uses `crate::idle` and `crate::verdict`). Every transition and invariant of today's `proto` is in it, plus the deque's.
- **How to run it.** Copy it to `crates/eml_steps/src/proto2.rs` in a scratch worktree, add `pub mod proto2;` beside `pub mod proto;` in `lib.rs`, and run `<dev> cargo verus focus -p eml_steps -- --verify-module proto2`. Result: `183 verified, 0 errors`, 59 s [V: rerun on an archive of 7fbfaf74 with exactly these two steps]. `cargo verus verify` refuses `--verify-module`; partial runs need `cargo verus focus`.
- **What it is used for.** G-0P starts from it instead of from `proto.rs` where that saves work; fallback F-2 is its machine as it stands, with this design's cells, `stolen`, `owes` and `rests` added.
- **Its names and this design's.**

| In the file | In this design |
|---|---|
| `span[k]` (`SpanP { top, bot, closed }`) | `deck[k]` (`top`, `bottom`, `ids`). `closed` is not used by this design and is not taken |
| `own[k]` (`OwnP { bot, fresh }`) | `fork[k]` (`depth`, `owing`, `cells`); `fresh` only under F-2 |
| `fork(k)`: `have hands >= [k => Pos::Work]`, `bot + 1`, `fresh = true` | `offer(k)`: removes the position and leaves it at `Idle { Pushed }`; no `fresh` |
| `pop(k)` | `pop(k)`, with `owing` |
| `dprobe(k)`, `dcarry(k)` | today's `probe` and the steps after it, unchanged; these two only under F-2 |
| `dscan_take_join`, `dforeign_join` (the old list forms `scan_take_join`, `foreign_join` are still beside them, with `SlotG.joins`) | `scan_take_join`, `foreign_join` of 3.2; the list forms and `joins` are deleted |
| `decks` (`top <= bot`, `own.bot == span.bot`) | `agree` (which allows `top == bottom + 1` while owing) |
| `dasleep` (a sleeping taker's deque is empty), `shuts` (a roaming worker's deque is empty) | `rests` (every worker; depth 0 and nothing owed) |
| `dguard` (with the disjunct `own[j].fresh`) | the widened `guard` (no `fresh` disjunct) |
| `freshes` (`fresh ==> hands[k] is Work`) | not taken; under F-2 as it stands |
| the lemma `dlend_kept` | the same lemma, for `guard` over the two steals |
| the claim `no_deck_job_is_stranded` | 3.3 item 1, with `ensures` unchanged; under F-2 with the `fresh` disjunct |

- **What it does not have:** levels as loan keys (it keeps the serial `sr` and proves nothing about a stolen level's reuse), `owing`, the cells' ids, `grow`, `stolen`, `owes`, `rests` for the main worker, and the requirement on `drain`. Those are this design's [I] rows of 3.2.
- **Recorded when it was written [D]:** a first attempt without the `Work` fact failed on exactly two obligations (`dasleep` in `fork`, the rescuer in `dprobe`); with the fact, the change needed four short new inductive proofs and the one adapted lemma, and every other transition's proof went through unchanged.
