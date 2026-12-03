# JT-3c review 3: the second fix round (staged on d1e1da51)

Reviewer: fresh, read-only. Nothing was built or run. Every statement is from reading the staged tree (index == working tree, 18 files). "Unverified" marks what only a run could settle.

Verdict: **ready to commit.** No blocking and no should-fix finding. Six nits (H-1..H-6); three touch contract wording, none is reachable by any code at this commit. Every row the previous review marked "No" or "Partly" is now "Yes".

## Answers in short

1. Every advisor text landed where it should, and the Japanese says what the English draft says. I compared sentence by sentence:
   - `crates/eml_nrt/src/image.rs:224-246` (`Entrances` type doc, `start`, `resume`).
   - `crates/eml_native/src/thunk.rs:60-73` (`Stub`, `Stub::Start`, `Stub::Resume`).
   - `crates/eml_native/src/jit.rs:757-764` (SAFETY at `run_in`; the `lower::program` sentence kept).
   - docs/spec/native.md:150 (「`Image`」), :155 (the restatement of `run`'s contract), :163 (the deposit sentence).
   - `crates/eml_native/tests/clif.rs:4868-4872`.
   - `crates/eml_nrt/src/run.rs:71-72` (the Repr clause), :74-83 (K-1 with the new paragraph), :88-92 (K-3's end).
   - `crates/eml_nrt/src/exec.rs`: `opened` (:176-181), `opened_entry` (:231-236), the `transfer_back` comment (:253-256), the line above the three writes (:268), `returned` (:286-297), the `finished_task` call (:338-340), `enter`'s two comments (:139-142, :156-159), the three tests' comments, the four thunks, `deposit` (:985-986).
   - Nothing is weaker or stronger than the draft. The two places where the round turned a parenthesis into a sentence (the Repr clause, native.md:163) keep the content.
2. Advice section 5, condition 1: met. No text in `crates/eml_nrt`, `crates/eml_native`, native.md, testing.md or the plan says the emitted `start` or `resume` stub is a right entrance of a compiled item. Every mention now says the opposite. The plan still says in three older phrases that compiled code "reaches" those stubs at JT-7 (H-4); that is not a claim of rightness.
3. K-1 as written does give `Heap::transfer_back` both preconditions for a `Start` closure that a thunk scheduled (`crates/eml_rt/src/heap/transfer.rs:905-907`):
   - First precondition (immediate, or live with everything reachable live): C2 at the hand-over plus "the entry holds its one reference".
   - Second precondition (references to the flipped rc -1 objects exist only inside the caller's value): an rc -1 object has one counted reference, so only an uncounted pointer could break it, and the new sentence "数えないポインタを持たない" forbids exactly that.
   - The three hand-built `Runnable`s are in the second case as their comments claim: the cell is `current(worker)` or what `ready(me, ..)` returned, `worker` is the task's ID, and the word is an immediate (`exec.rs:1388-1394`, `:1589-1593`, `:1616-1621`).
   - Two wording gaps remain: H-1 (entries the engine and the loop schedule themselves) and H-2 (one Miri test calls `opened` outside its literal clause).
4. G-4: closed.
   - `NativeExec.entrances: Entrances` (`exec.rs:38`); `new` takes it by value; `run.rs:255` passes `*self.entrances`.
   - `enter` reads `unsafe { (*this).entrances }` (`exec.rs:129`): a copy from a field place, no `&`, no `&mut *this` / `&*this`, so the pointer rule holds. `placement::enter_holds_no_reference_across_eml_enter` rejects any `&` between `unsafe fn enter(` and `eml_enter(`, and I found none in that span by reading (unverified by a run; the round's report says it passes and kills its mutant).
   - The comment is SM-5 only. No `# Safety` mentions the liveness of a borrowed `Entrances`. `opened`'s "`entrances`は`run`に渡したものである" is about which value it is, not about liveness.
   - `NativeWorkers` keeps a real `&'r Entrances`, and `Entrances: Sync` is still needed for it.
5. Checklist: every `unsafe fn` in `exec.rs`, `run.rs` and `jit.rs` that relies on a parameter or caller-set state has a `# Safety` section, and the production call sites name their clauses. Only the Miri test's two calls do not (H-2). The re-walked rows are below.
6. Nothing broken.
   - Japanese-Latin spaces: the only hits in added lines are the two citations of the real heading 「evidence の3つの物体」 (docs/spec/object-model.md:186).
   - No plan, unit, stage or finding ID in any added line outside `docs/plans/`.
   - `an_exit_in_a_job_item_does_not_finish_the_job` (`exec.rs:1441`): its comment says only what is asserted, and neither the old nor the new name is cited anywhere else.
   - `const _: () = assert!(ARGV_WORDS == 3);` is at `exec.rs:30` with its reason.
   - The ci.yml comment (:393-395) has no such space and matches the seventh step.
   - All cited section names exist.

## Findings

### H-1 (nit; soundness: yes, wording only) `enter` discharges the entry's provenance by K-1 alone, but K-1 is a promise about the thunks; entries the engine and the loop schedule themselves are covered by no cited text

Where: `crates/eml_nrt/src/exec.rs:139-141` (`enter`), `:178-180` (`opened`), `:253-256` (the `transfer_back` comment); `crates/eml_nrt/src/run.rs:79-83` (K-1).

Evidence:
- K-1's new paragraph sits under "`entrances`のどのthunkも、それが呼ぶものも". Its conclusion "だから`Start`のエントリの閉包は、`Registry::start`がタスクのIDへ`share`した語か即値で…" follows only for a `Runnable` a thunk passed to `schedule`.
- Entries also come from the engine's own `core.schedule(run)` in `finished_task` (`exec.rs:379-381`) and from the loop (`crates/eml_sched/src/drive.rs:424`; a `Place` that arrives for a task another worker started).
- `a_closure_placed_on_another_worker_is_moved_back` reaches `transfer_back` through such a loop-made entry.
- `enter` says "`run`のK-1により、`Entry`のもとの`Runnable`はK-1が許すものである". For those entries the fact is the engine's and `eml_sched`'s own conduct, not the caller's promise.

Why it matters: the next reader re-deriving `transfer_back`'s precondition for a cross-worker start finds no cited sentence for it. Nothing is unsound: the engine and the loop schedule only what `cells` returned.

Fix: one clause in `enter`'s comment and in `opened`'s entry sentence: "…K-1が許す`Runnable`、またはエンジンかループが`cells`の関数から受け取ってそのまま積んだ`Runnable`から作ったもの (docs/spec/runtime.mdの「workerのループ」)".

### H-2 (nit; soundness: no, test code; checklist) `an_entry_is_opened_and_finished_through_cells` calls `opened` and `returned` outside their literal `# Safety`, and its SAFETY comment names neither clause

Where: `crates/eml_nrt/src/exec.rs:606-607` (the comment), `:635` (`opened`), `:643` (`returned`).

Evidence:
- `opened` requires "ループが`WorkerCore::schedule`で…作ったもの" and "ループは`item`を、その項のIDの下で開いた". The test builds the `Entry` by hand from the `Runnable::Start` that `Registry::start` returned and switches the ID itself.
- `returned` requires "`cur.outcome`を書いたのは、項が入った`Door`とそれが呼ぶものだけである". The test writes `(*w).cur.outcome` itself.
- The one SAFETY comment says only "`cells`には`with`が貸した核と`Ctx`だけを渡し、閉包はその`Ctx`に作った物体である".
- The test's doc comment does say it stands in for the loop and the stub, and the entry is field for field what `schedule` would make.

Fix: extend the SAFETY comment: the test stands in for the loop (the `Entry` has the fields `schedule` makes from the `Runnable` that `Registry::start` returned, K-1's first case, and the `Ctx` is switched to its ID) and for the stub (it writes `cur.outcome` where the entrance would).

### H-3 (nit; soundness: yes, wording only) native.md's restatement of K-1 gained the `Runnable` clause but not the uncounted-pointer clause, which is the one that carries `transfer_back`'s second precondition

Where: docs/spec/native.md:155.

Evidence: the line now has "`WorkerCore::schedule`には`cells`の関数が返した`Runnable`をそのまま1回だけ渡すか、自分のセルとIDで語が即値の`Runnable`だけを渡し" and nothing for "`cells`の関数か`schedule`が語を受け取った後は…数えないポインタを持たない" (`run.rs:81-82`). The sentence does end by pointing at "`run`の`# Safety`のK-1からK-4", so the spec is a summary and not wrong.

Fix: add "渡した語の物体と、それだけが生かす物体への数えないポインタを持たず、" after the `Runnable` clause, or leave it and accept the summary.

### H-4 (nit; soundness: no) The plan still says in three older phrases that compiled code reaches the emitted `start` and `resume` stubs at JT-7, beside the new text that says no task row becomes loadable on them

Where: docs/plans/2026-11-17-jit-tasks.md:
- 5.3 H-2's `Entrances` bullet: "compiled code first reaches them at JT-7 (start, resume) and JT-8 (job)".
- JT-7 Work: "compiled code reaches the `start` and `resume` stubs;".
- JT-7 Review: "JT-7b … the stubs reached by compiled code".

Evidence: the same bullet and the same Work line now end with "The emitted `start` and `resume` stubs are a correct entrance of no compiled task item …; the doors are JT-7's" and "the emitted `eml$apply$1` stubs do neither, and no task row becomes loadable on them". Read together the later sentence wins, but a brief cut from the Work line's first half would tell JT-7's implementer to wire compiled code to the stubs.

Fix: in the three phrases write "doors" for "stubs" ("compiled code first reaches the `start` and `resume` doors at JT-7"), a plan edit for the Steward.

### H-5 (nit; soundness: no) The deposit is described literally in two places and as "the task row deposited" in four

Where:
- Literal: `crates/eml_nrt/src/run.rs:88-92` (K-3's end), docs/spec/native.md:163.
- Not literal: docs/spec/native.md:195 ("タスクの行が預けた終わり方"), `crates/eml_nrt/src/worker.rs` (`Current`'s doc and its `outcome` field, same words), `crates/eml_nrt/src/exec.rs:321` ("終わり方は行が`Current`に預けてある"), `:369-370` ("タスクの行がタスクのIDの下で預け").

Evidence: G-7's fix made K-3 and native.md:163 say that no such entry exists and only the tests' stand-ins deposit. The other four still read as if the rows existed.

Fix: none needed for the commit; if wanted, "タスクの行 (今は代役)" in `finished_task`'s C2 comment, the one that is a SAFETY discharge.

### H-6 (nit; soundness: no) Two `# Safety` paragraphs carry a rewrap leftover

Where: `crates/eml_nrt/src/exec.rs:181-182` (`opened`: a line ends after "`run`に渡したものである。" and the next sentence starts a new line) and `:288-289` (`returned`: "`argv`はその項が" breaks mid-sentence at about two thirds of the width).

Fix: rewrap the two paragraphs. Cosmetic.

## The re-walked rows (those review 2 marked "No" or "Partly", plus the checklist failures)

File is `crates/eml_nrt/src/exec.rs`. Line numbers are the staged tree's.

| Line | Call | Review 2 | Now | Why |
|---|---|---|---|---|
| 129 | `(*this).entrances` (was `*(*this).entrances`) | Yes, but liveness set up through safe `new` (G-4) | Yes | By value; a copy read of a field place; SM-5 is the whole reason; no liveness fact is left |
| 143 | `opened(this, entrances, item, argv)` | No | Yes | Cites runtime.md 「workerのループ」 for "opened under its ID, `Entry` made by `schedule`, `Job` taken", K-1 for the `Runnable`, SM-5 for the borrows. Residue: H-1 |
| 160-163 | `&mut *ctx_of(this)`, `&mut *worker_of(this)`, `returned(..)` | Partly | Yes | Names SM-5, "`opened` returned `Ok` and wrote `worker.cur`", the root `argv` promise or K-2, `result_rc`, K-4, K-3, K-1: every clause of `returned`'s `# Safety` |
| 257 | `ctx.heap_mut().transfer_back(word, spawner)` | Not derivable from K-1 (G-2) | Yes | K-1 now says what the closure is, that the entry holds its one reference and that no uncounted pointer to it or to what only it keeps alive exists; the comment cites K-1 for each. Residue: H-1 |
| 341 | `finished_task(ctx, worker, cell)` | Clause for `cell` missing (G-3) | Yes | `returned`'s `# Safety` has the `worker.cur` sentences; the site cites them for `cell` and runtime.md for "still under the task's ID" |
| 39-49 | `NativeExec::new` (safe, erased a lifetime) | Fail (G-4) | Yes | Takes `Entrances` by value; no `unsafe` block relies on it |
| tests | `nothing`, `trampoline`, `result_unit`, `records` | No `# Safety` section (G-3) | Yes | One `# Safety` line each (:497-498, :726-727, :809-810, :1512-1513), citing `Thunk`'s type doc |
| tests | the `run_stands` calls of the three hand-built `Runnable` tests (:1408-1410, :1599-1601, :1627-1629) | Outside "`cells`の`Runnable`から作ったもの" (G-2) | Yes | Each names K-1's second case; I checked the cell, the ID and the word against it |
| `run.rs` 71-72 | `run`'s `# Safety` on the doors' `argv` | Silent on the Repr (G-1) | Yes | States the Reprs; `Entrances.start` / `.resume` give them per word |
| `jit.rs` 757-764 | `run_in::<..>` | Silent on the `Resume` Repr (G-1) | Yes | Says unreachability is the only discharge and why neither stub would be a valid call |

Rows review 2 marked "Yes" were re-read for drift only. None changed, except that `opened_entry`'s site comment (:205-206) now names K-1 for the `Runnable`.

## Not checked

- Nothing was built or run. The gates, the placement tests, Miri, TSan and the G-4 mutants are the round's claims; I read the placement test's source and the code it scans.
- `Heap::transfer_back`'s first precondition says "このヒープか付けた塊の生きている物体". For a task placed on another worker the closure's pages belong to the spawner's heap. The VM makes the same call (`crates/eml_vm/src/vm.rs:3666`) and I took that as the established reading of the logical-ID model; I did not read the Verus `word_in` spec against it. It predates this unit.
- That every `cells` function returning `Runnable::Start` returns the word `Registry::start` shared (I read `Registry::start`'s doc and `WorkerCore::schedule`, not each function).
- How the loop turns a `Place` into an `Entry` (I read `drive.rs:400-426` only).
- `eml_enter`'s per-ABI files, the bench, `nix/crate-graph.sh`, `surface.rs`, the cross-target lines.
- The staged plan beyond the H-2 bullet and Shape, JT-7 Work and Review, JT-8 Review, the TSan row and the checklist line.
