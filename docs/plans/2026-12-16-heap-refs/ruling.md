# S3 ruling: cell lifetime, the end of the region, and the in-place update primitive (`heap-refs`)

Tags: [V] verified (how), [I] inferred. Input: `S3-response-r2.md` (the proposal), `S3-review-r1.md`, the repository at 4eebf3c3. Nothing in the repository was changed and no experiment was run; every check was a read.

## 0. Summary

The proposal's overall design stands: uncounted slot addresses, a region that is the `Lin` state of `run_heap`'s handler, `swap` as the in-place primitive, no region array. I found no simpler sound design inside the settled premises. I found six holes that no SD option closes; each is closed by a criterion below, and none changes the design's shape.

| Item | Ruling |
|---|---|
| SD-1 owner of the region | Option 1: the region is the `Lin` state of a parameterized handler written in `Std.Heap`. |
| SD-2 region moving to another worker | Option 1: allowed inside a `once` continuation, by `share`'s `lin` transfer. No new mechanism. |
| SD-3 what `new` uses | Option 1: an `eml_runtime` row composed of public `eml_heap` operations. Option 2 only if the bench gate fails. |
| SD-4 `get`/`set`/`swap` | Option 1: inline in fast mode, validating out-of-line entries in checked mode. A checked-mode-only `eml_heap` helper (interior address to block) is allowed, with its gate. |
| SD-5 escape of `h` | A constructed option: reuse the `var`-scope escape rule (types.md 「範囲の外へ出る閉包」, E2019's three paths) for `h`, plus a debug-build sweep. No stamp machinery. Label identity: the existing positional pairing. |
| SD-6 fatal, cancel, REPL | Option 1: existing paths only, plus an amendment of object-model.md's rule S and of the closed list of `Unr` extern types. |
| SD-7 representation and trusted base | Option 1: uncounted address; memory safety rests on typing. The enlarged trusted base is stated and gets a strong-advisor review of the implemented rule before Close. |

Holes closed by new criteria (section 2): `run_heap` used as a first-class value (H-1); `Heap` handled or declared the wrong way (H-2); the `Unr` bound missing on `get`/`set`/`swap` (H-3); rule S and the closed `Unr` list (H-4); borrowed aliases to slot values breaking the transfer argument (H-5); cell reclamation before the region ends (H-6).

Non-safety: `swap`, uncounted slots owned by the region, and "no region array" are confirmed. Corrections: the gate gains a vector-push time bound and a recorded table-in-one-cell figure with a stop condition; the missing `bench/uf.em` baseline is handled by committing the `var` baseline before any `heap-refs` code and amending roadmap.md's sentence; boxed `Float` cells and per-site `h` in instance names are added as things the plan must decide.

## 1. Rulings on SD-1 to SD-7

### SD-1. Option 1

The region is the `Lin` state of a parameterized handler in `Std.Heap`; `new` is its `fn` clause; the `return` clause releases the region.

Argument a reviewer checks the code against:
- The state lives in the evidence while the body runs, in the clause during `new`, and in the `rewind$` closure while an outer handler holds the continuation [V: effects.md 「パラメータ付き handler」 last bullet; core-ir.md line 1029, state 3]. No Perceus last-use applies to it.
- An abort drops the state with the frames it unwinds [V: core-ir.md line 810 "中断は、状態をほかの値と一緒に、巻き戻すフレームから捨てる"].
- The carry rule applies to a `Lin` state against the outer row [V: effects.md, same section: "handle の外側の row に `multi` の操作があれば、状態は `Unr` でなければならない"]. So `σ ≤ Once` on `run_heap`'s outer row is derived when `Std.Heap` is checked. N5's explicit statement is kept as a spec sentence and a test, not as a second mechanism.
- `new` goes through the evidence, so a `mask` on a rigid tail routes it to the right region. `get`/`set`/`swap` read no evidence and need none (section 3, L).

Options 2 and 3 are rejected for the reasons the proposal gives. Option 3 would also break `mask` routing.

### SD-2. Option 1

A region moves only inside a `once` continuation, by the existing `lin` transfer.

Argument:
- `share` transfers every local `lin`-bit object it reaches and the rc-1 objects under it, and marks the first rc > 1 object and everything below [V: object-model.md 「`share`」, fourth bullet]. A `lin` child inside a non-`lin` EP continuation closure is the documented case [V: same section, "EP の継続のクロージャ … 中の `FileIn` はビットを持つ"].
- The region has the `lin` bit and one reference. Each chunk has rc 1 and is reached through exactly one path. So the region and all chunks are transferred, never marked, and the receiver may write them in place.
- Slot values with rc 1 are transferred too. That is sound only if the sender holds no uncounted pointer to them. A `Ref` is not such a pointer for this purpose (the sender has no `Heap h`; section 3, X), but a borrowed `get` result would be. H-5 forbids it.
- The way back (`transfer_back` at a `par` join, a channel receive, a task result) is the existing owner rewrite of `lin` parts [V: object-model.md 「`transfer_back`」].

Option 2 needs a row-constraint form the language does not have. Option 3 makes well-typed programs fail at run time and forbids generators around a region. Option 4 changes proved code. All three give up something to avoid a path that is already proved.

Cost to document in stdlib.md: a move walks the region once, and every slot value with rc > 1 at that moment becomes shared for good (atomic RC, no reuse; the next in-place update of it copies once).

### SD-3. Option 1

`region_new` and `region_alloc` are `eml_runtime` rows built from public `eml_heap` operations. `eml_heap` is not changed for `new`.

Obligations:
- `region_new` creates the region with the `lin` bit set [V: object-model.md 「`lin` ビット」: extern resources set the bit when made]. Without the bit, `share` would mark the region and its chunks shared, and `region_alloc`'s `set_field` precondition would fail.
- `region_alloc` never `dup`s a chunk and never stores a chunk anywhere except `region.chunk` and element 0 of the next chunk.
- On a full chunk: make the new chunk, store the old chunk into its element 0, then store the new chunk into the region. The region never points at a chunk whose element 0 is not yet the previous chunk.
- The row follows object-model.md 「誤りのときの約束」 for its argument `x` like every other row that consumes a value.
- Option 2 (a verified `Ctx::region_alloc`) is allowed only if G-17's bench gate fails and a profile shows `new`; it then runs the `eml_heap` gate.

### SD-4. Option 1

Fast mode: inline. Checked mode: out-of-line entries that validate before touching memory.

Obligations:
- Fast `get` is load then `dup` with no call, safepoint or unwinding point between them. Fast `set` is load old, store new, then `decref` old. Fast `swap` is load and store, no RC.
- Checked entries receive an integer address and MUST NOT turn it into a pointer themselves. They find the block through the page table and the page header and use the heap's own pointer [V: object-model.md 「語」: words keep provenance for Miri; 「ページの表」]. If no public operation does this, add one proved, checked-mode-only `eml_heap` helper and run its gate. That cost is accepted.
- The entry checks: registered page, live block, a `Data` array, owner is the current logical worker ID, rc is 1 and local, slot index at least 1 and in range, address aligned to a slot. Then it goes through `scanned`/`set_field`/`dup`/`decref`.
- Known limit, to be written in object-model.md: checked mode cannot tell a chunk from a user `Array` of the same shape, nor a freed chunk whose block was reused by another chunk. Checked mode is a debugging aid here, not the safety argument. If `eml_heap` can mark chunks cheaply (a reserved tag), do it; it is not required.
- object-model.md 「`unsafe` の核」 gains one trusted row: inline slot access through a `Ref` address, with condition L and X of section 3.

Option 2 contradicts "直接のロード" for reads. Option 3 breaks the one-word address and costs every access.

### SD-5. Constructed option: the `var`-scope rule, generalised

The repository already has this check, with its completeness argument in the spec. `var` makes one synthetic effect `L` per site, the same site is re-entered by recursion and loops, and E2019 rejects `L` in three places [V: types.md 「範囲の外へ出る閉包」; `crates/eml_types/src/check/var.rs` `escape`]. `run_heap`'s `h` is the same situation: one rigid constant per site, many dynamic instances.

Rule. At each `run_heap` application the checker makes a fresh rigid type constant `h` for that site, checks the argument against `Unit -> <Heap h | e> a`, and after the body's inference, inclusions and class constraints are solved, rejects the program if `h` occurs (looking inside label type arguments) in any of:
1. `a`, the type of the application;
2. `e`, the row outside the application;
3. the type of anything bound outside the argument expression and visible at the site: locals (parameters, pattern variables, local functions) and outer `var`s.

Completeness [V for the cited facts, I for the composition]: a value leaves the argument only as the result, through an operation of an outer effect (its types are label arguments of `e`, or per-operation rigid variables the clause cannot inspect or store, since types are rank-1 with no existentials [V: types.md 396, 462]), or through an outer binding. Top-level names have mandatory signatures and cannot name this `h`. Local `let`s and lambdas are monomorphic [V: types.md 131, 189], so a local function used as the argument or called from it carries `h` in its own type and is caught by path 3. A top-level function quantified over `h` is instantiated per use and is accepted.

Why not stamps: they would be a second escape mechanism beside E2019 for the same property. One implementation, parameterised by "the scope's token" (`L` or `h`), is the refined form. As defence in depth for SD-7, debug builds sweep the side tables after the check and assert that no expression or binding outside the argument's range has `h` in its type or row.

Label identity: `Heap` is an ordinary scoped label, so a callee's `Heap x` pairs with the innermost `Heap` of the current row and unifies type arguments [V: types.md 145]. Direct use of an outer `Ref` in a nested `run_heap` therefore fails between two rigid constants. Through a rigid row tail it is allowed and sound: `new` is routed by `mask` [V: types.md 147, effects.md 「健全性」], and `get`/`set`/`swap` need only that the outer region is alive, which it is. This holds only if `Heap` is not an extern effect (H-2).

Option 2's syntactic rule is unnecessary given path 3. Option 3 is not needed for soundness.

### SD-6. Option 1, with one amendment

- Fatal error under `eml run`: heaps are dropped whole; no slot is touched.
- REPL: `recover` copies from the session roots and discards the rest [V: object-model.md 「回復」]. Roots are `Unr` (E2016), so no root reaches a region; if one did, recovery returns `Unrecoverable`, which is defined behaviour. Copying moves objects, so it matters that nothing copied can be dereferenced as a `Ref`: a `Ref` word reachable from a root is an immediate with no live `Heap h` anywhere.
- Cancellation drops `k` on the task's own worker (tasks never move), which releases the state.
- Amendment (H-4): rule S in object-model.md 「セッションの根」 and the closed list of `Unr` extern types change in the same commit that adds `Ref`.

### SD-7. Option 1

`Ref h a` is an uncounted `Unr` address. The premises ("直接のロード", "領域として持ち、終わるときにすべて解放") leave no cheaper sound alternative: counted cells measured 4.1x slower and still confuse types on a stale read; generations cost every access.

Stated plainly for the docs: memory safety of `get`/`set`/`swap` now depends on the type checker (the escape rule, scoped-label pairing, the carry rule, abstractness of `Heap`, closed rows on every primitive that runs a closure elsewhere). lir.md 「実行の前提」 gains that item. Before Close, a strong advisor reviews the implemented rule against G-1 to G-12, not only the plan.

## 2. Holes no option closes

- **H-1. `run_heap` as a value.** Inside `Std.Heap` the handler function necessarily has a rank-1 type in which the caller chooses `h`. If `run_heap` could be named unapplied (`let f = run_heap`, passed as an argument, eta-reduced, used in a section, or queried by `:type` and then applied), two regions could get one `h` and the escape rule would never run. Ruling: `run_heap` is legal only as the head of an application to its argument; every other occurrence is an error. The rank-1 worker is private to `Std.Heap`. Which surface forms (`$`, pipelines) count as application is the plan's choice, but each must reach the rank-2 rule.
- **H-2. Who can discharge `Heap`.** If user code could write a handler for `Heap`, `handle (get r) with …` would give a function that dereferences with no `Heap h` in its row, and it could go to a `par` child: a data race. If `Heap` were an extern effect like `IO`, duplicate labels would collapse and no `mask` would be made [V: effects.md 「組み込みの `IO`」], and `new` would reach the wrong region. Ruling: `Heap h` is a `pub abstract effect` (ordinary scoped label, operations hidden, E1058 outside [V: effects.md 「抽象エフェクト」]); the only handler is the one in `Std.Heap`.
- **H-3. `Unr` on every operation.** `get` duplicates the stored value. The proposal puts `a : Type<Unr>` on `new` only. Put it on all four operations (or make it a well-formedness condition of `Ref h a`), so no instantiation at a `Lin` type exists even if a `Ref h FileIn` type is written.
- **H-4. Rule S.** `the_unr_extern_types_are_the_closed_list` fails until the rule is revisited [V: object-model.md 「セッションの根」]. The new clause: a `Ref` word reachable from a root is inert, because root types cannot contain `h` and an input's row cannot contain `Heap`. A closure may capture a `Ref` and escape with a type that does not mention `h` (the `Ref` is unused in it); that is legal and harmless.
- **H-5. No borrowed alias to a slot value.** SD-2 and the RC argument assume the slot's reference is the only way to reach an rc-1 slot value. `get` must return an owned value in LIR and the value arguments of `new`/`set`/`swap` must be consumed, never borrowed. U4 (borrowing `get`'s result) is forbidden in `heap-refs`; it needs its own ruling later.
- **H-6. No cell or chunk reclamation before the region ends.** Reusing a cell or freeing a chunk early would make live `Ref`s alias (type confusion at different `a`) and break address `Eq`. N6 already says this as a policy; it is a safety rule.

Checked and found closed [V unless tagged]:
- Two threads on one region. `par` children are `<Panic>` (`std/Par.em:11`); task closures are `<IO, Async>` (`std/Async.em:360-398`); a continuation whose frames can dereference has `Heap h` in its answer row unless it contains the `run_heap` frame; a `multi` continuation cannot contain it (carry rule); a `once` one is `Lin`, so one holder. Inner `multi` continuations and closures with `Heap h` can be stored only where the type mentions `h`, and can be called only under `Heap h`.
- `Ref` after its region. Section 3, L.
- RC of stored values. One counted reference per slot, one per chunk, none per `Ref`; release is the ordinary cascade on a work list; stored values are `Unr`, so the cascade runs no eml code and no close action. No RC cycle passes through a `Ref`, and the handler state is not reachable from a cell (cells are `Unr`; a `once` continuation is `Lin`; an inner `multi` continuation is delimited inside the region).
- Fatal and cancel paths: SD-6.
- Class constraints: classes are single-parameter with no existential packaging and no run-time dictionaries [V: declarations.md 357]; a user instance at `Ref h a` cannot dereference, since method rows are fixed by the class.
- Dummies: a `Ref` read in a yield window would be address 0. The existing address-row rule (`reads_address`, as for `Counter`) forbids it; G-10 of the proposal is kept as a safety criterion.

## 3. The soundness argument, in the form to record

- **L (lifetime).** Every `get`/`set`/`swap` on a `Ref` made in dynamic instance I of a `run_heap` site runs inside I's extent, and I's region is alive there. Because: the operation needs `Heap h` in its row; only `Std.Heap`'s handler discharges `Heap` (H-2); `h` is rigid per site and reaches the handler only through the application rule (H-1); a `Ref` of I cannot be held by code of another instance of the same site, by the escape rule (SD-5); I holds its region in evidence, clause or `rewind$` for as long as any of its body can run (SD-1); nothing frees a cell earlier (H-6).
- **X (exclusion).** At any time at most one worker runs code inside I's extent, and it owns the region and chunks. Because: closures run elsewhere have closed rows without `Heap`; the continuation containing I's frame is `Lin`; when it moves, `share` transfers the region and chunks (SD-2, SD-3).
- **R (counts).** Each chunk and each stored value is released exactly once, by the cascade from the region, on return, abort, or drop of the continuation (SD-1). No operation leaves a borrowed pointer to a slot value (H-5). `Ref` words are immediates: no traversal (free, `share`, `transfer_back`, `recover`) follows them.

## 4. Non-safety decisions

- **`swap` (N1): confirmed.** A function-taking `modify` would need the same placeholder while the function runs, and would hide it. Note for the plan: when the placeholder is an immortal object (`Array.empty ()`), each `set` that overwrites it takes `decref`'s slow path [V: object-model.md 「局所の速い道」]. The vector-push gate below measures the real idiom; if it fails, prefer an immediate placeholder.
- **Uncounted slots owned by the region (D1, D2): confirmed.**
- **No region array (N2): confirmed, with a stop condition.** The self-hosted containers (vectors, hash tables) keep a whole `Array` in one cell. That shape measured 1.37x the `var` baseline on the proxy. The plan records it on the real implementation (G-17).
- **Gate (N7): corrected.**
  - `bench/uf.em` has never existed [V: `git log --all -- bench/uf.em` is empty; `command ls bench`]. The roadmap's "今の0.22秒" has no artifact. The plan lists this as an amendment, commits `bench/uf_var.em` (`var` + `MutArray`) and records its time before any `heap-refs` code lands, and rewrites roadmap.md's sentence at Close.
  - Gates: `uf.em` (one `Ref` per node) at most 1.25x `uf_var.em`; a `swap` vector push at most 1.25x the same loop on a `var` `MutArray`.
  - Recorded, not gated: union-find with the table in one cell. Above 1.5x, the stage stops and the region-array question returns to the advisor.
- **Additions the plan must decide (not safety).**
  - Cells are uniform slots, so `Ref h Float` boxes on every `set`. Document it in stdlib.md.
  - `h` is a per-site constant, and instance names depend on type arguments. Either erase `h` before instance naming (it is phantom) or accept one instance per site; the REPL's "same name, same code" must hold either way.
  - Functions with `Heap h` in their row are `yields` functions, as with `var`. The gates measure the specialised path; also record one run where `get`/`set` are reached through a row-polymorphic top-level helper.

## 5. Ruling text to record (English; translate at the `heap-refs` stage)

> Cells. `Ref h a` is an uncounted `Unr` word: the address of one slot. `Heap h` is an abstract effect whose only handler is `Std.Heap`'s. `run_heap` is legal only applied to its argument; the application makes a fresh rigid `h` for its site and rejects the program if `h` occurs in the application's type, in the row outside it, or in the type of anything bound outside the argument, the same three paths as a `var` scope. All four operations require `a : Type<Unr>`.
>
> Region. Each `run_heap` owns one region, the `Lin` state of its handler: a `lin`-bit object holding one chain of chunk arrays whose elements are the slots. Each chunk has exactly one counted reference, each slot owns one reference to its value, and a `Ref` owns none. `new` is the handler's `fn` clause. No cell or chunk is reclaimed before the region ends. The region ends when the state is released: by the `return` clause, by an abort unwinding the handle, or by dropping a continuation that holds it. The release is the ordinary free cascade, so every stored value is released once, no count cycle passes through a `Ref`, and a closure that outlives `run_heap` holds only inert words.
>
> Continuations and workers. The row outside `run_heap` has multiplicity at most `Once`, so no `multi` continuation contains a region; `multi` handlers inside a region share its cells. A region changes worker only inside a `once` continuation, by `share`'s transfer of `lin` objects. Every primitive that runs a closure on another worker takes a closed row without `Heap`.
>
> Access. `get` returns an owned value; `set` releases the old value; `swap` exchanges without touching counts and is the in-place update primitive (`let v = swap r hole in set r (f v)`). Fast code performs them inline; checked code validates the address first. Their memory safety rests on typing: an address that reaches them is a slot of a live region owned by the current worker.
>
> Not adopted: a region-array container, counted cell objects, generation-checked addresses, a region stack in `Ctx`, a ban on regions inside continuations. Measured on prototypes: uncounted per-node cells 0.81x the `var`/`MutArray` union-find, counted cells 3.35x; take-and-return and region-array vector pushes equal; `get`+`set` without `swap` quadratic.

## 6. Conformance criteria

| ID | MUST / MUST NOT | Why | Applies to | How to check |
|---|---|---|---|---|
| G-1 | `run_heap` MUST be accepted only as the head of an application to its argument. Any other occurrence MUST be an error. The rank-1 worker MUST NOT be nameable outside `Std.Heap` | H-1 | eml_hir, eml_types, std | UI check-fail: `let f = run_heap`, `map run_heap xs`, a section, REPL `:type run_heap`; grep exports of `Std.Heap` |
| G-2 | `Heap` MUST be a `pub abstract effect`, not an extern effect. No module but `Std.Heap` may handle it or perform `new` raw | H-2 | std, eml_extern | UI check-fail: a user `handle` with a `new` clause gives E1058; unit test that `Heap` is not in the extern-effect table |
| G-3 | `h` MUST be a fresh rigid constant per application site. The program MUST be rejected when `h` occurs in the application's type, the outer row (label arguments included), or the type of any local or `var` bound outside the argument. The check MUST share its implementation with E2019 | SD-5, L | eml_types | UI check-fail, one per path: result is a `Ref`; result is a closure with `Heap h`; `Ref` put in an outer `State`; `Ref` assigned to an outer `var`; `Ref` sent on an outer `Chan`; a local function as argument; a local recursive function around the site; partial application over an outer `Ref`. Run test: a top-level `forall h` function as argument |
| G-4 | Debug builds MUST assert, after the check, that no expression or binding outside the argument's range has `h` in its type or row | SD-7 defence | eml_types | unit test that the assertion fires on a hand-built typing; it stays silent on the whole test suite |
| G-5 | `get` of an outer `Ref` written directly in a nested `run_heap` MUST be a type error. Through a top-level helper with a rigid row tail it MUST run, and `new` there MUST allocate in the outer region | settled restriction; `mask` routing | eml_types, EP | UI check-fail; `--debug-heap` run test that reads the outer cell after the inner region ended |
| G-6 | `new`, `get`, `set`, `swap` MUST each require `a : Type<Unr>` | H-3 | std, eml_types | UI check-fail: each at `FileIn` through a `forall a` wrapper |
| G-7 | A `multi` operation performed in the body and handled outside `run_heap` MUST be a type error, for a concrete label and through a row variable. A `multi` handler inside MUST share cells across resumptions | carry rule; premise | eml_types, runtime | two UI check-fail tests; run test |
| G-8 | Every std or runtime primitive that runs a closure on another worker or task MUST take a closed row without `Heap` | X | std | test over `std/` signatures (`par`, `compute`, task starts) pinned as a list; a new one fails until listed |
| G-9 | The region MUST be the handler's `Lin` state, created with the `lin` bit. Its only counted reference is that state. Each chunk MUST have exactly one counted reference; `region_alloc` MUST NOT `dup` a chunk and MUST link a new chunk before publishing it | SD-1, SD-3, R | std, eml_runtime | code review against SD-3; `--debug-heap` tests of G-11 with no `LinDup`; a test crossing two chunk boundaries |
| G-10 | No cell or chunk MUST be reclaimed or reused before the region ends | H-6 | eml_runtime | review; run test: many `new`, then every early `Ref` still reads its value |
| G-11 | Each of these MUST release every chunk and stored value exactly once, with no leak: normal return; `Panic` from inside caught outside; `exit` inside; an outer `ctl` handler doing `drop k`; a cycle through two `Ref`s; a closure capturing a `Ref` that escapes and is called (not dereferencing) later; cancelling a task waiting inside `run_heap` | R, SD-6 | runtime | `--debug-heap` run tests, stable `peak_objects` over a loop |
| G-12 | `get` MUST produce an owned value in LIR; borrow inference MUST NOT elide its `dup`. Value arguments of `new`/`set`/`swap` MUST be consumed. The four rows MUST NOT be removed, merged or reordered among themselves. Fast `get` MUST have no call or unwinding point between load and `dup` | H-5, R | eml_core_ir, eml_lir, eml_native | optimize and borrow unit tests; LIR dump snapshot; run test `let a = get r in set r x; use a` under `--debug-heap`; native lowering test |
| G-13 | `Ref` rows MUST be address rows (`made_by` `new`; `used_by` `get`, `set`, `swap`); the verifier MUST reject them in yield windows. `Ref` MUST NOT get `Ord`, `Hash`, `Show`, a conversion to or from `Int`, or a place in an `extern "C"` signature | dummy 0; no forged address | eml_extern, eml_lir, std | extern table test; verifier unit test; UI check-fail (E2022 and missing instances) |
| G-14 | A `once` continuation holding a region MUST run correctly when resumed in a promoted `par` right child, when sent through a channel and resumed by the receiver, and when returned from a `par` child inside a new continuation and resumed by the parent. No `WrongOwner`, `NotWritable`, `TransferLeak` or leak; later `new` crosses a chunk boundary on the new worker | SD-2, X | runtime | `--workers 2 --debug-heap` run tests, and the same under fast mode with `Census::Check` |
| G-15 | Checked entries MUST validate before touching memory (SD-4's list) and MUST NOT cast the integer address to a pointer. A failed validation MUST be a reported error | SD-4 | eml_runtime, eml_heap | unit tests with a stale, a foreign-worker, a misaligned and an index-0 address through P6; Miri on those tests |
| G-16 | The REPL MUST stay usable after a recoverable error inside `run_heap`, after `exit` inside it, and after cancelling a task waiting inside it; a root holding a closure that captured a `Ref` MUST survive recovery. Rule S and the closed `Unr` list MUST be amended in the commit that adds `Ref` | SD-6, H-4 | eml_cli, eml_extern, docs | REPL session tests; `the_unr_extern_types_are_the_closed_list` |
| G-17 | The benches MUST be committed: `uf_var.em` recorded before any `heap-refs` code; `uf.em` at most 1.25x it; `swap` vector push at most 1.25x the `var` `MutArray` push and O(log N) allocations; table-in-one-cell union-find recorded, and above 1.5x the stage stops for a ruling | roadmap; N2's stop condition | bench | `bench/run.sh`; `RunStats` snapshot |
| G-18 | lir.md 「実行の前提」 MUST gain the `Ref` item with L and X; object-model.md MUST gain the region and chunk shapes, the trusted row, the checked-mode limit and rule S's clause; types.md MUST state the application rule beside 「範囲の外へ出る閉包」; multicore.md 「不変条件」 MUST gain the continuation case. Each lands with its code | docs rule; SD-7 | docs | review |

## 7. What the `heap-refs` plan must contain

1. This ruling's decisions as the design, with G-1 to G-18 as the acceptance list, each mapped to a unit and a test.
2. The roadmap amendment for the missing baseline, as a plan row, and the first unit that commits and measures `bench/uf_var.em`.
3. The surface forms that count as applying `run_heap` (G-1) and the diagnostic for the others; the diagnostic for an outer `Ref` in a nested `run_heap` (the proposal's U6).
4. The generalisation of the E2019 check: what the shared code is keyed on, and the expected-value scope if any E2019 output changes.
5. The `eml_heap` decision for SD-4: whether an existing public operation maps an interior address to its block in checked mode; if not, the helper, its proof obligations and the gate run (`crates/eml_heap/CLAUDE.md`).
6. The purity class for the four rows and where optimize, borrow inference and the LIR passes consult it (G-12).
7. The treatment of `h` in instance names, and the documented costs (boxed `Float` cells, the move's walk and shared marking, retention until the region ends, the placeholder after a `Panic` between `swap` and `set`).
8. The test-change list by kind: the extern-table and std ties and the closed `Unr` list are mechanical or expected-value changes to be named.
9. A strong-advisor review of the implemented typing rule and runtime rows against G-1 to G-16 before Close, and the bench remeasurement at Close (`bench/run.sh`, `bench/heap.sh`, `bench/scripts.sh`).
10. Stop conditions: G-17's 1.5x; any need to borrow `get`'s result; any need for `Heap` to be handled outside `Std.Heap`; any `eml_heap` change beyond item 5.

## 8. Checks behind this ruling

- [V] `share` transfers `lin` objects and rc-1 descendants, marks rc > 1; EP continuation closures carry `lin` children: object-model.md 「`share`」.
- [V] Abort drops a handler's state with the unwound frames: core-ir.md line 810. State moves into `rewind$` on an outer yield: core-ir.md line 1029.
- [V] Carry rule on a `Lin` state against the outer row: effects.md 「パラメータ付き handler」.
- [V] Abstract effects hide operations from `handle` clauses (E1058); extern effects collapse duplicate labels and take no `mask`: effects.md.
- [V] The `var` escape rule and its three paths: types.md 「範囲の外へ出る閉包」; `crates/eml_types/src/check/var.rs`.
- [V] Rank-1 types, monomorphic locals and lambdas, mandatory signatures, single-parameter classes: types.md 131, 189, 396, 462; declarations.md 357.
- [V] Closed rows: `std/Par.em:11`, `std/Async.em:360-398`.
- [V] Session roots are `Unr`; recovery copies from roots and returns `Unrecoverable` on a `lin` object; the closed `Unr` list is pinned by a test: object-model.md 「セッションの根」, 「回復」.
- [V] `Counter` is the existing address row: `crates/eml_extern/src/lib.rs:292`.
- [V] `bench/uf.em` is absent from the tree and from history.
- [I] The measurements of the proposal's section 2.1 were not rerun.
- [I] The completeness of the three-path rule for `h` is argued from the cited facts, not machine-checked; G-3's tests and G-4's sweep are its checks.
- [I] `compute`'s closure row was not read; G-8's pinned list covers it.
