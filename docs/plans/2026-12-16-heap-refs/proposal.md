# S3 response r2: the ruling `heap-refs` needs (cell lifetime and region end; the in-place update primitive)

Tags: [V] means verified, with how. [I] means inferred.

This revision follows the review `S3-review-r1.md` and the user's instruction. That instruction says the safety decisions are not settled here: each one is presented as 2 to 4 options with a recommendation in §9, "Safety decisions for Fable". The parts that do not bear on safety stay decided: the measurements, the in-place primitive (`swap`), and the rejection of a region-array container type. Wherever §1 depends on a safety decision, it names the decision ID (SD-n) and assumes the recommended option. If Fable rules otherwise, those lines change as §9 describes.

## 1. Conclusion (proposed ruling)

### 1.1 Decided (not safety)

- **N1. The in-place update primitive is take-and-return.** It is the exchange `swap : Ref h a -> a -> <Heap h> a`, and the caller supplies the placeholder. The idiom is `let v = swap r hole in set r (Array.set v i x)`. The value leaves the cell with rc 1, so `array_set` updates it in place. The cell never holds a hole.
  - Placeholders cost nothing to allocate when the container is a std type: for `Array a` the placeholder is `Array.empty ()` (a frozen immortal constant), and for a generic `a` it is `Ref h (Option a)` holding `None`, an immediate.
  - If a `Panic` aborts between `swap` and `set`, the cell keeps the placeholder. That is a defined state, not UB, and the std documentation for `swap` says so.
- **N2. No region-array container type.** There is no `RArray` and no multi-slot allocation in the region.
- **N3. Operations.**
  - `new : a -> <Heap h> Ref h a` with `a : Type<Unr>`.
  - `get : Ref h a -> <Heap h> a`.
  - `set : Ref h a -> a -> <Heap h> Unit`.
  - `swap : Ref h a -> a -> <Heap h> a`.
  - `run_heap : (forall h. Unit -> <Heap h | e> a) -> <e> a`.
  - `Eq (Ref h a)` compares addresses. There is no `Ord`, `Hash` or `Show` instance, and no conversion between `Int` and `Ref`.
  - `get`, `set` and `swap` need a new purity class for extern rows: they may not be removed, merged, or reordered relative to one another or to `new`, and they are not `IO`.
- **N4. Slot semantics.** Each slot owns one reference to its value.
  - `new` moves its argument into a fresh slot.
  - `get` loads the value and `dup`s it, so the caller gets an owned value. Borrow inference never elides that `dup`.
  - `set` loads the old value, stores the new one, and `decref`s the old one.
  - `swap` loads the old value, stores the new one, and returns the old one with no RC operation.
- **N5. Typing of the run_heap row.** The typing rule of run_heap states `σ ≤ Once` for its outer row explicitly (`e : Row<σ>`). Under SD-1 option 1 this constraint is also what the carry rule derives for the region state; stating it makes it independent of how run_heap is implemented. The check covers both a row variable and concrete `multi` labels.
- **N6. Retention.** A cell keeps its value until the region ends, and the region never reuses a cell. The std documentation for `Ref` says three things:
  - write `set r hole` to release a large payload early;
  - prefer one `run_heap` per unit of work;
  - a single long-lived region grows with every `new`.
- **N7. Benches and the roadmap figure.**
  - The roadmap's "今の0.22秒" has no artifact: `bench/uf.em` does not exist anywhere in the repository's history [V]. The heap-refs plan amends that requirement in a plan row and commits two files: `bench/uf_var.em`, the baseline, and `bench/uf.em`, which allocates one `Ref` per node.
  - Both are sized so that the baseline runs about 0.2 s on the dev machine, and the plan records both times.
  - Gate: `uf.em` ≤ 1.25× `uf_var.em`.

### 1.2 Safety-dependent decisions (recommended options; Fable rules in §9)

- **D1 (SD-7). `Ref` representation.** `Ref h a` is an uncounted address type row.
  - It is `Unr` with `Repr::Int` and takes 2 parameters, and its Kind does not follow them.
  - It uses `address: Some(Address { made_by: [new], used_by: [get, set, swap] })`, the same mechanism as `Counter` [V: `crates/eml_extern/src/lib.rs` `Counter`].
  - Its word is the address of one slot. In a generic position it boxes to an immediate.
- **D2 (SD-1, SD-3). Region and cells.**
  - The region is a `Lin` heap object with the `lin` bit set. It has two fields: the newest chunk (a scanned word) and the number of slots used in that chunk (a raw word).
  - Chunks are array-shaped `Data` objects (tag 0, scan 255). Each chunk's element 0 holds the previous chunk, or `()` for the first. The usable slots are elements 1 onward.
  - The first chunk has 15 usable slots. Each new chunk doubles, up to 4095 usable slots.
  - Every chunk therefore has exactly one counted reference.
- **D3 (SD-1). Ownership of the region.** The region is the `Lin` state of run_heap's built-in parameterized handler.
  - `new` is that handler's `fn` clause. It receives the region as its state, writes it, and returns it.
  - The `return` clause releases the region.
  - This reuses the machinery that already carries a `Lin` `MutArray` as the state of an array `var` [V: linearity.md 「配列の変数」].
- **D4 (SD-1, SD-6). End of the region.** The region ends in one of these ways:
  - the `return` clause releases it;
  - an abort unwinds the handle frame, which holds the evidence and therefore the state [V: effects.md 「handler の意味」, last bullet but one];
  - a continuation whose `rewind$` closure holds the state is dropped [V: core-ir.md 「handle と `prompt$`」, state 3].

  In every case the release is the ordinary free cascade, which runs on a work list [V: object-model.md 「核の操作」]. On a fatal error the whole heap is dropped or recovered from the session roots, and no session root can reach a region (SD-6).
- **D5 (SD-2). Threads.** A region moves to another worker only inside a `once` continuation, by `share`'s `lin`-bit ownership transfer.
- **D6 (SD-4). `get`, `set` and `swap` in native code.** In fast mode they are lowered inline. In checked mode they are out-of-line entries that validate the address (the `Atomic` lowering pattern [V: native.md 「行の下ろし方」]).
- **D7 (SD-5). Escape check.** `h` is a fresh rigid constant with a creation stamp. No type older than the stamp may contain `h`. Labels are identified by the existing positional pairing, which unifies their type arguments.

### 1.3 Ruling text to record (English draft; the options are the ones recommended in §9)

> `heap-refs` ruling. Cells: `Ref h a` is an uncounted `Unr` word holding the address of a slot (an address type row made by `new`, read by `get`, `set` and `swap`). Each `run_heap` installs a built-in parameterized handler whose `Lin` state is the region: a `lin`-bit object holding a single chain of chunk arrays whose slots are the cells. `new` is that handler's `fn` clause and writes only objects it owns. The region ends when the state is released: by the `return` clause, by an abort unwinding the handle frame, or by dropping a continuation that holds the state. That release is the ordinary free cascade, so every stored value is released exactly once, no RC cycle runs through a `Ref`, and closures that outlive `run_heap` end without leaks. `run_heap`'s outer row has `σ ≤ Once`, so no `multi` continuation contains a region; `multi` handlers inside the region share cell state. A region moves to another worker only inside a `once` continuation, by `share`'s ownership transfer of `lin` objects. `h` is a fresh rigid constant that no older type may contain. Labels pair positionally with unified type arguments, so code inside a nested `run_heap` cannot name an outer `Ref`'s region except through a row variable, where masks route it. In-place update: take-and-return via `swap`. No region-array container type. Measured on prototypes: per-node uncounted cells ran at 0.81× the `var`/`MutArray` union-find baseline and counted cell objects at 3.35×; take-and-return and region-array vector pushes ran at the same speed; `get`+`set` without `swap` is quadratic.

## 2. Rationale

### 2.1 Measurements

Unchanged from r1; I did not re-measure. Scope of the evidence (A-4):
- These numbers rank counted cells against uncounted slots, and take-and-return against the region array.
- They do not measure the D2 chunk geometry, the cost of `new`, the full-chunk path, or slot RC on boxed values (all values were immediates).
- The N7 gate measures the real design.

Setup:
- Scratch worktree at 4eebf3c3 with `/tmp/claude-1000/-home-arakaki-Projects-eml/904bcbc4-e46b-4561-9559-8192c66ebd2a/scratchpad/s3bench/prototype.diff`. The diff adds two unsound test-only externs: `Std.Array.poke` (an in-place store that ignores uniqueness) and `Std.Array.swap` (an exchange). Both are out-of-line calls.
- Built with `nix --extra-experimental-features 'nix-command flakes' develop /home/arakaki/Projects/eml#base -c cargo build --release -p eml_cli`.
- `s3bench/t.sh FILE [--load-only]` runs `EML_WORKERS=1 timeout 20 eml run FILE` five times and prints the median wall time. Allocation counts come from `eml run --stats`.
- The machine is WSL2 Linux with 24 CPUs. Valgrind is not available, so there are no instruction counts.

Union-find (path halving, union by size, n = 3,000,000, m = 6,000,000; every variant printed 5747):

| Program | Stands for | Median (s) | `--load-only` (s) |
|---|---|---|---|
| `uf_var.em` | today's `var` + `MutArray` | 0.782 | 0.012 |
| `uf_ra.em` | one uncounted slot per node, or a region array | 0.635 | 0.010 |
| `uf_tr.em` | the whole table in one cell, updated by take-and-return (7 allocations, so the updates were in place) | 1.067 | 0.012 |
| `uf_cells.em` | one counted cell object per node | 2.616 | 0.013 |

Vector push:

| Program | N | Median (s) | Allocations |
|---|---|---|---|
| `vec_tr.em` (take-and-return) | 20,000,000 | 0.636 | 27 |
| `vec_ra.em` (in-place store into the block) | 20,000,000 | 0.645 | 26 |
| `vec_get.em` (`get` + `set`) | 30,000 / 60,000 | 1.585 / 6.215 | 30,005 for 30k: quadratic |

What the numbers show:
- **Uncounted slots beat counted cells by 4.1× on per-node union-find.** This favours D1/D2, subject to SD-7.
- **Take-and-return matches the region array on vectors.** It is 1.68× slower when a whole table sits in one cell. Part of that gap is the proxy itself: each take-and-return write makes two out-of-line calls where the region-array write makes one. This gives N1/N2.
- **Without a take primitive, every update is a copy** (`vec_get` is quadratic).

### 2.2 Soundness argument (under the recommended options)

- **S1. No access to a freed slot.**
  - `get`, `set` and `swap` carry `Heap h` in their row. By the effect-safety invariant [V: effects.md 「健全性」], they therefore run only inside the dynamic extent of the run_heap instance that bound `h`.
  - That instance's handle frame holds the region state, either in its evidence or, while the state is in transit, in its clause or its `rewind$` closure. So the region and its chunks are alive.
  - `h` is rigid and fresh, and no older type may contain it (SD-5). Local `let`s and lambdas are monomorphic, and only top-level bindings, which must have signatures, are generalised [V: types.md 「制約の解決」, 「方式を選んだ理由」]. Therefore every `Ref h a` reachable inside the instance was made by `new` under that same instance.
  - A `Ref` that has escaped is never dereferenced, because no handler for its `h` is visible. It is uncounted, so it is never touched at all.
- **S2. No data race.**
  - `par` children, task closures, `compute` jobs and channels have closed rows without `Heap` [V: multicore.md 「不変条件」].
  - A continuation hides `Heap h` in its type. **Example of the gap:** `| ctl choose () k -> par (fn () -> k True) (fn () -> k False)`, with `choose` performed inside run_heap. The current multicore.md text overlooks this case.
  - N5 excludes `multi` continuations from containing a region.
  - A `once` continuation reaches another worker only through `share`, which transfers ownership of the `lin`-bit region and its rc-1 chunks. This is the same path that `FileIn` uses inside EP continuation closures [V: object-model.md 「`share`」: "EP の継続のクロージャ…は `lin` ビットを持たないが、中の `FileIn` はビットを持つ"].
  - The receiver may write the transferred objects in place [V: "移した物体は受け手の局所の物体なので、受け手はその場で書き換えられる"]. Freeing them later goes through the existing remote-free path.
  - `Ref`s that stay on the sender are inert there.
- **S3. RC correctness.**
  - Each slot owns one reference (N4).
  - Each chunk has exactly one counted reference (D2), so the cascade releases each slot exactly once.
  - `Ref`s are uncounted, so no RC cycle can pass through one.
  - `new` writes only objects whose only reference it holds (SD-3).
- **S4. "No safe function reaches UB".**
  - One new item joins lir.md 「実行の前提」: a word that reaches `get`, `set` or `swap` is a slot that `new` made, in a region that is alive and owned by the current worker.
  - That item follows from source typing. The existing 「実行の前提」 already relies on typing in the same way: "どの`clause E.op`…も、そのevidenceを見つける" [V: lir.md].
  - What is new in the trusted base is the rank-2 escape check (SD-7, §9).
  - C cannot forge a `Ref` (E2022). Hand-written LIR reaches the engine only through P6.

## 3. Alternatives rejected (not safety)

- **A region-array container type.** No gain on vectors, a second family of mutable arrays, and blocks retained after growth.
- **`take` with an empty marker.** `get` would become partial or could read a dummy value.
- **Compiler fusion of `set r (f (get r))`.** Fragile; when it fails to fire, an update silently becomes a copy (`vec_get`).
- **Gating the cost with `Never` instead of `σ ≤ Once`.** It would forbid `IO`, which is `Once`, inside run_heap.

The rejected safety mechanisms are listed under each SD in §9.

## 4. Assumptions

- **A1** [V: spec text, quoted in S2]. `share` transfers a `lin` object reached through a non-`lin` EP continuation closure.
- **A2** [V: effects.md]. A `Lin` handler state is released when an abort unwinds the handle frame, and it travels in `rewind$` when an outer handler captures the continuation. The plan adds tests for both with the region state.
- **A3** [I]. The prototype proxies carry the relevant costs (§2.1 scope).
- **A4** [V: std/Async.em]. `Async` operations are `once`, so N5 still lets a task wait inside run_heap.

## 5. Implications for the heap-refs plan

- **Fable rulings come first.** The plan carries Fable's rulings on SD-1 to SD-7. The review items for Fable are listed under SD-7.
- **Components:**
  - `eml_extern`: the `Ref` address row, the four operation rows, and the new purity class (N3).
  - `std/Heap.em` (module `Std.Heap`): run_heap as a built-in parameterized handler, a private `Lin` type `Region`, `Eq`.
  - `eml_types`: the rank-2 rule, the stamped rigid `h` (SD-5), and N5.
  - `eml_core_ir`: run_heap's handle and its `fn` clause `new`.
  - `eml_lir`: `get` stays owned; address rows in the verifier.
  - `eml_native`: inline fast paths and checked-mode entries (SD-4).
  - `eml_runtime`: the `new` row, composed of `eml_heap` operations (SD-3).
  - `eml_heap`: only what SD-3 and SD-4 choose. If it changes, run its gate (`crates/eml_heap/CLAUDE.md`).
- **Docs (`docs/spec/`).** Each change lands in the commit that implements its rule:
  - types.md: run_heap and escape;
  - effects.md: `Heap`;
  - stdlib.md: `Std.Heap`;
  - object-model.md: region and chunk shapes, the end of a region, and the trusted-list row if SD-4 adds one;
  - lir.md: the 「実行の前提」 item and the address rows;
  - native.md: lowering.
  - Outside `docs/spec/`: correct multicore.md 「不変条件」 with the continuation case, and update roadmap.md.
- **Tests.** G-1 to G-16 in §8. Only mechanical test changes are expected (the extern table tie and the std tie).
- **Benches and close.** The benches of N7, plus a vector-push bench that uses `swap`. At close, remeasure `bench/run.sh`, `bench/heap.sh` and `bench/scripts.sh`.

## 6. Unresolved items, with defaults (not safety)

| # | Item | Default |
|---|---|---|
| U1 | Names | `swap` (as in Haskell's `swapMVar`); the module is `Std.Heap` |
| U2 | Chunk geometry | 15 usable slots, doubling up to 4095 |
| U3 | `Eq` on `Ref` | yes, by address |
| U4 | Optimization: borrow `get`'s result when no `Heap` operation runs before its last use | not in heap-refs |
| U5 | The `uf` gate | 1.25× |
| U6 | Diagnostic for using an outer `Ref` inside a nested run_heap | the positional unification error, with a note that names run_heap |

## 7. Additional checks

The r1 checks still stand. New in r2:
- Local `let`s and lambdas are monomorphic, and only top-level bindings are generalised [V: types.md, lines 396 and 462].
- Labels pair positionally and unify their type arguments [V: types.md:145 「推論」].
- When an outer yield passes, `prompt$` moves the handler state into `rewind$` [V: core-ir.md 「handle と `prompt$`」, state 3].
- A `Lin` handler state is subject to the carry rule against the outer row [V: effects.md 「パラメータ付き handler」].
- In checked mode, the page table and the page header (block size) map an interior address to its block [V: object-model.md 「ページ」, 「ページの表」].
- `Atomic` rows are inline in fast mode, and their entries are called only by checked-mode code [V: native.md:669].
- The free cascade runs on a work list [V: object-model.md:457].

## 8. Conformance criteria (G-n)

Rows that depend on a safety decision name the SD they assume, using its recommended option.

| ID | MUST / MUST NOT | Why | Applies to | How to check |
|---|---|---|---|---|
| G-1 | `Ref h a` MUST be the address row of D1. Copying or dropping a `Ref` MUST NOT emit RC operations (SD-7) | direct load; inert after its region ends | eml_extern, eml_lir | extern table test; UI check-fail: `extern "C"` taking a `Ref` gives E2022; LIR dump |
| G-2 | The region MUST be the `Lin` state of run_heap's handler. Its only counted reference is that state. Each chunk has exactly one counted reference (SD-1) | release exactly once; one path for `share` | eml_core_ir, eml_runtime | `--debug-heap` run tests (G-3), with no `LinDup` |
| G-3 | Each of the following MUST release every chunk and every slot value exactly once: a normal return; a caught `Panic` from inside; an outer `ctl` handler doing `drop k`; a cycle through two `Ref`s; a closure that captures a `Ref` and escapes | leak-free end | runtime | `--debug-heap`: no leaks, stable `peak_objects` |
| G-4 | `get` MUST return an owned value. `get`/`set`/`swap`/`new` MUST NOT be removed, merged or reordered | no use-after-free | optimize, eml_lir | run test `let a = get r in set r x; f a` under `--debug-heap`; optimize unit test |
| G-5 | A `multi` operation performed inside run_heap and handled outside it MUST be a type error, whether it arrives through a row variable or a concrete label (N5) | no region inside a copied continuation | eml_types | two UI check-fail tests |
| G-6 | `h` MUST NOT escape into the result, the outer row, an outer `let`/`var`/parameter, or a `handle`'s type arguments (SD-5) | Refs stay inside | eml_types | one UI check-fail test per path; run test: a top-level function with `h` in its signature passed as the argument |
| G-7 | `get` on an outer `Ref` written directly inside a nested run_heap MUST be a type error. The same access through a row-polymorphic helper MUST run correctly | the settled restriction | eml_types, EP | UI check-fail test; `--debug-heap` run test |
| G-8 | A `once` continuation that holds a region and is resumed in a `par` right child on another worker MUST run without `WrongOwner`, `NotWritable` or a leak (SD-2) | migration | runtime | `--workers 2 --debug-heap` |
| G-9 | A `multi` handler inside the region MUST share cell state across resumptions | premise | runtime | run test |
| G-10 | `get`/`set`/`swap` MUST be address rows. The verifier MUST reject them inside yield windows | dummy `0` | eml_lir | verifier unit test |
| G-11 | lir.md 「実行の前提」 MUST gain the `Ref` item. Each spec section MUST land with its code | docs rule | docs | review |
| G-12 | N pushes through `swap` MUST make O(log N) allocations | in-place | std, runtime | `RunStats` snapshot; the vector-push bench is linear in N |
| G-13 | The N7 benches MUST be committed, with `uf.em` ≤ 1.25× the baseline | roadmap | bench | `bench/run.sh` |
| G-14 | `Ref` MUST NOT get `Ord`, `Hash`, `Show`, or any conversion to or from `Int` | determinism; no forged addresses | std | grep; UI check-fail test |
| G-15 | Checked mode MUST validate a `Ref` address before touching memory: live block, a chunk, a slot index of 1 or more, owned by the current worker. It MUST report an error instead of touching memory (SD-4) | debugging | runtime/eml_heap | unit test: a stale or foreign address under P6 |
| G-16 | The REPL MUST stay usable after a fatal error inside run_heap and after cancelling a task that waits inside run_heap (SD-6) | recovery | eml_cli | REPL session test |

## 9. Safety decisions for Fable

Fable decides each item. Under each one: the options (mechanism, soundness argument, cost, what it rules out, and the effect on `eml_heap` and its gate) and my recommendation.

### SD-1. Who owns the region, and what keeps it alive across the body (B-1, part of C-2)

- **Option 1 (recommended): the region is the `Lin` state of a built-in parameterized handler.** `run_heap f = handle f () from region_new () with | fn new x rg -> region_alloc rg x | return v rg -> region_release rg; v`. The handler is written in std; only its typing is special.
  - Alive across the body: while the body runs, the state sits in the evidence; while an outer handler holds the continuation, it sits in the clause or in `rewind$`. No Perceus last-use applies, because the state is a handler state and not a local [V: core-ir.md 「handle と `prompt$`」].
  - The carry rule already applies to `Lin` states, and lin.md checks every clause. Abort, `drop k` and `rewind$` are existing paths. `MutArray` `var` states are the direct precedent.
  - Cost: `new` is a perform. Handler specialization turns it into a state-passing call.
  - Rules out nothing beyond N5.
  - `eml_heap`: no change.
- **Option 2 (r1's design): a hidden `Lin` local in a built-in frame, with the uncounted address in the evidence.**
  - Needs an explicit keep-alive, for example a `region_release rg` emitted after the body call and marked so Perceus cannot move it.
  - Needs a new rule for unwinding a built-in frame.
  - `new` writes through an uncounted alias. That needs a new `eml_heap` operation whose precondition is "w is live, owned and writable, though uncounted here", which is a new trusted-list row and a gate run.
  - Higher cost than option 1, for no gain.
- **Option 3: a per-worker region stack in `Ctx`.**
  - run_heap pushes, and `new` uses the top of the stack.
  - Every yield and resume must save and restore the stack. That is new work in `prompt$`/`resume$`, and the stack breaks whenever continuations interleave regions.
  - Not recommended.

### SD-2. A region moving to another worker (A-1, C-1)

- **Option 1 (recommended): allow it, inside a `once` continuation, by `lin`-bit transfer.**
  - The region carries the `lin` bit, and its chunks form one chain, each chunk with rc 1 (D2), so `share` never reaches a chunk twice.
  - Soundness: the transfer machinery is proved, and it already covers `lin` objects inside EP continuation closures (A1). The receiver owns, and may write, objects that physically sit on the sender's pages; frees go back through the remote-free path.
  - The sender keeps `Ref`s, but it has no `Heap h` handler, so it never dereferences them.
  - Cost, paid only on that rare move:
    - an O(size) walk of the region's local part;
    - every slot value with rc > 1 becomes shared, so the next `swap`/`set` on it copies once, and later updates of that copy are in place again. A-1's "a copy per update" overstates this: the cost is one copy per shared value per move.
  - Rules out nothing.
  - `eml_heap`: no change.
- **Option 2: a static ban.** run_heap's outer row may contain only extern effects (`IO`, `Panic`), `Async`, `var` labels, and labels whose operations are all `never`.
  - No continuation would cross run_heap except an `Async` one, and those never leave their worker (multicore.md 「不変条件」 1).
  - Needs a new row-constraint form, the deferred 「row 要素ごとの捕捉 Kind」 (roadmap:165). A row cannot tell a `fn` clause from a `ctl` clause, so the ban also rejects harmless outer `once` effects such as `State` and `Yield`/generators.
  - Cost: a type-system extension.
  - `eml_heap`: no change.
- **Option 3: a dynamic barrier.** run_heap's `prompt$` rejects, with a fatal run error (deterministic), any yield that passes through it unless the yield targets the task's `Async` handler.
  - No continuation then contains a region, apart from `Async` ones that stay on their worker. Chunks stay local forever, and `share` never sees a region.
  - Rules out, at run time, outer `ctl` handlers of `once` operations around a region (generators, coroutine-style handlers). Immediate `fn` clauses never yield, so they are unaffected.
  - Cost: one test on the state-3 path.
  - `eml_heap`: no change. It is a well-typed program that fails at run time.
- **Option 4: `share` refuses a region.** It returns "pinned"; `par` then keeps the child local, and a send or a task start fails.
  - Changes both the proved `share` traversal and the scheduler kernel's promotion.
  - Not recommended.

### SD-3. Which heap operations `new` uses, and their preconditions (C-2)

Under SD-1 option 1, the clause owns the region (rc 1, `lin` bit, local). The current chunk has rc 1 and can be reached only through the region. Neither object is ever marked shared: `share` transfers `lin` objects and their rc-1 descendants instead of marking them.

- **Option 1 (recommended): an `eml_runtime` row composed of existing public `eml_heap` operations.**
  - The row is `region_alloc(rg, x) -> (int, rg)`.
  - Its body:
    1. reads the count with `raw`;
    2. if the chunk is full, makes a new chunk with `array_make(n, (), false)`, then `set_field(new, EXTENDED_FIRST, old_chunk)` and `set_field(rg, CHUNK, new)`;
    3. stores the value with `set_field(chunk, EXTENDED_FIRST + i, x)`, then `set_raw(rg, COUNT, i + 1)`;
    4. returns the slot address from `slot_byte_offset`.
  - Each call meets the stated preconditions of `set_field`/`set_raw`: the object is writable and owned, and the stored word is held.
  - The `SAFETY` comments cite D2.
  - `eml_heap`: no change and no gate run. The prototype used the same calls [V: prototype.diff].
- **Option 2: a new verified `Ctx::region_alloc` inside `eml_heap`.** Proved with Verus. It is faster only through inlining, and it costs a gate run. Choose it only if `new` shows up in profiles.

### SD-4. `get`, `set` and `swap` on raw addresses versus `eml_heap`'s checked writes (B-2)

- **Option 1 (recommended): inline in fast mode, an out-of-line validating entry in checked mode.** This is the `Atomic` row pattern [V: native.md:669].
  - The fast path emits: `get` = load plus the inline `dup`; `set` = load, store, inline `decref`; `swap` = load and store. Native code already writes object fields inline in `con` and reuse.
  - The checked-mode entry turns the address into a block: page table, then page header, then block size, then block start. It checks that the block is a live `Data` array owned by the current worker and not shared, with a slot index ≥ 1. It then calls `scanned`/`set_field`/`decref`, so the checked heap's ownership and writability checks apply [V: object-model.md 「ページの表」].
  - Add one row to object-model.md 「`unsafe`の核」's trusted list: "inline slot access through a `Ref` address", with the S4 condition.
  - `eml_heap`: no change, or at most a public "block of an interior address" helper (checked mode only, proved). A gate run is needed only if that helper is added.
- **Option 2: always out of line, through a new verified `eml_heap` operation `slot_get/slot_set/slot_swap(addr)`.**
  - It would be proved against a ghost map from address to (block, index) built from the page header.
  - Measured proxy: out-of-line writes cost little (`uf_ra` with out-of-line pokes still ran at 0.81×), but each read becomes a call.
  - Needs a gate run and new Verus models.
  - Contradicts "直接のロード" only for reads.
- **Option 3: validate in every build.** A generation word per chunk, and every `Ref` encodes the chunk generation. That costs a load and a compare on every access, adds a word, and breaks the single-word address. Not recommended.

### SD-5. Escape of `h` and label identity (A-2, A-3)

- **Option 1 (recommended): a stamp check plus the existing positional pairing.**
  - At each run_heap call, `h` is a fresh rigid constant with stamp t.
  - The argument's type is unified with `Unit -> <Heap h | e> a`. Here `e` and `a` are inference variables created before t.
  - After the enclosing top-level body is solved, `h` MUST NOT occur in `a`, in `e`, or in any inference variable whose stamp is below t. That covers locals, parameters, `var`s, `handle` type arguments and the types of deferred constraints.
  - This is complete because locals are monomorphic and only top-level bindings, which have mandatory signatures, are generalised [V: types.md 396, 462].
  - Accepted arguments: a lambda literal, or a top-level function whose signature quantifies `h` (instantiated afresh at each use). A local `let f = fn () -> new 1 in run_heap f` is rejected, because the variable for `f`'s `h` predates t.
  - Class constraints: the `Eq (Ref h a)` instance matches any `h` and never binds it.
  - Label identity: callee labels pair positionally and unify their type arguments [V: types.md:145]. A `<Heap h1>` requirement against `<Heap h2, Heap h1>` therefore unifies `h1` with `h2` and fails between two rigid constants. A mask arises only for rigid tails, and it skips by count to the right handler [V: effects.md 「健全性」]. `get`/`set`/`swap` read no evidence at all. So the nested restriction falls out of scoped labels, and no extra check is needed (G-7).
  - Cost: stamps on inference variables. `eml_heap`: no change.
- **Option 2: a syntactic argument rule plus option 1's check.** The argument must be a lambda literal or a top-level function name. This gives simpler errors and closes off partial application; it rules out passing a local function.
- **Option 3: full "lacks `Heap`" constraints on row variables.** This would forbid even mask-routed access to an outer region. It is a type-system extension (roadmap:165), and soundness does not need it.

### SD-6. Fatal errors, cancellation and REPL recovery (C-3)

- **Option 1 (recommended): existing paths only.**
  - **Fatal error:** no frame cleanup. For `eml run` the heaps are dropped whole, so pages are freed and no slot is decref'd. That is correct, because the whole heap goes.
  - **REPL:** `recover` copies only from the session roots. The types of roots cannot mention `h`, and `Ref`s are inert immediates. A `Lin` continuation kept as a root would reach the `lin`-bit region; recovery reports that as `Unrecoverable` and the session drops the heap, which is the existing R-11 behaviour.
  - **Task cancellation:** drops `k`, which releases the state (D4).
  - No new mechanism; tests G-3 and G-16. `eml_heap`: no change.
- **Option 2: a per-worker list of live regions, released explicitly on fatal errors and cancellation.** Redundant with dropping the heap, and it adds Rust-side state that holds words (invariant 2 of multicore.md). Not recommended.

### SD-7. `Ref` representation and the enlarged trusted base (C-4)

- **Option 1 (recommended): an uncounted address. Memory safety relies on run_heap's typing (SD-5), and checked mode validates (SD-4).**
  - This is the same kind of trust that 「実行の前提」 already places in row typing for evidence lookup.
  - New in the trusted base: the stamp escape check. Fable's review items:
    1. the SD-5 completeness argument;
    2. positional label pairing under masks;
    3. N5 together with SD-2 for continuations;
    4. A1.
- **Option 2: counted cell objects.** A `Ref` is a counted pointer, and run_heap clears the cells at its end to break cycles.
  - If the escape check had a bug, the result would be a stale read of a cleared cell instead of UB. A cleared cell holds `()`, which is still a type confusion at `a`, so this is not fully safe either.
  - Measured 4.1× slower on per-node union-find.
- **Option 3: generation-checked addresses** (SD-4 option 3). A typing bug would become a runtime error, at a cost on every access.

## 10. Response to the review findings

| Finding | Verdict | Reason and change |
|---|---|---|
| A-1 (lin transfer, lost uniqueness, traversal) | Partially accepted | The traversal cost and the one-time copy are real, and are now stated (SD-2 option 1, cost). "A copy per update" is wrong: after the first copy the cell holds a local, unique value, and later updates are in place [V: object-model.md 「reuse」]. The single-path gap is real; D2 now chains chunks so each has rc 1. Alternatives are in SD-2. |
| A-2 (escape check unspecified) | Accepted | SD-5 option 1 gives a stamp algorithm. Its completeness rests on monomorphic locals [V: types.md 396/462]. It states the accepted argument forms and covers deferred constraints and `handle` type arguments. |
| A-3 (label identity with `h`) | Partially accepted | The argument was missing; it is now in SD-5. The worry is unfounded: positional pairing unifies type arguments [V: types.md:145], so `Heap h2` can never satisfy `Heap h1`. The extra nesting check from r1 is dropped as redundant. |
| A-4 (proxy versus the D2 geometry; 0.22 s; immediates) | Accepted | §2.1 now states what the numbers cover. The 0.22 s figure has no artifact; N7 amends it explicitly in a plan row instead of redefining it silently. |
| B-1 (Perceus could free the region early) | Accepted | With r1's hidden local the risk was real. SD-1 option 1 makes the region a handler state, which Perceus does not treat as a local, and which the existing `prompt$`/`rewind$` paths carry [V: core-ir.md]. Option 2 lists the explicit keep-alive it would need. |
| B-2 (inline stores bypass checked writes; no address registry) | Partially accepted | Cost and scope are now in SD-4. A registry already exists: the checked-mode page table and the page header map an address to its block [V: object-model.md 「ページの表」]. Fast inline plus checked out-of-line is the existing `Atomic` pattern [V: native.md:669]. |
| B-3 (carry rule not automatic for a built-in) | Accepted | N5 states `σ ≤ Once` in the typing rule, covering both row variables and concrete labels; G-5 has two tests. |
| B-4 (generic placeholder; `Panic` between `swap` and `set`; purity class) | Accepted | N1 gives allocation-free placeholders and documents the defined state after a `Panic`. N3 requires the new purity class. |
| B-5 (no reuse; unbounded growth) | Accepted as a documented limitation | N6. Reusing cells would need per-cell liveness; the premise fixes the region as the unit of freeing. |
| C-1 (move with raw addresses; reaching a chunk twice) | Partially accepted | Chunks are now a single chain, so each is reached once. The receiver writing objects that sit on the sender's pages is the existing transfer model [V]; remote free returns them. The static and dynamic alternatives the reviewer suggested are SD-2 options 2 and 3, left to Fable. |
| C-2 (which operation `new` uses; preconditions) | Accepted | SD-3 names the operations and the precondition each call meets. Under SD-1 option 1 the region is never written through an uncounted alias. |
| C-3 (fatal, cancel, REPL) | Accepted | SD-6 states what each path does with the region. |
| C-4 (trusted base enlarged) | Accepted | SD-7 states it and lists Fable's review items. |
| C-5 (`σ ≤ Once` cost unstated) | Accepted | N5 now states the cost: no `multi` handler (backtracking, nondeterminism) may surround a run_heap whose body performs that handler's operations. A `multi` handler around a run_heap whose body does not perform them is unaffected. |
