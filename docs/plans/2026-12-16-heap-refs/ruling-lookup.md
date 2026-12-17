# Ruling X: the checked-mode cell lookup (decisions F, G, H of S2-r2)

Tags: [V] verified (how), [I] inferred. Base: HEAD efcc2e99. Nothing in the repository was changed; every check was a read. `docs/plans/2026-12-16-heap-refs/ruling.md` (SD-1..7, H-1..6, G-1..18) is taken as settled; this ruling adds to it and amends G-15 only.

Names in this file: "S1-r2" is `typing.md` and "S2-r2" is `runtime.md` in this directory (both already revised to follow this ruling); `ruling.md` is the earlier ruling.

## 0. Summary

| Decision | Ruling |
|---|---|
| F | **F1, simplified**: the one `PageMap` stores each page's allocation pointer instead of a bit. No second table, no lock, no change of atomic ordering, no move of the registration point, no zeroed pages. F2, F3, F4 rejected. |
| G | **G1**: `tag == CHUNK_TAG (u16::MAX) && scan == EXTENDED_SCAN`, constants in `eml_runtime`. No `eml_heap` change. |
| H | **A constructed option, narrower than H1 and with no new mechanism**: the lookup is an `unsafe fn` whose safety premise is the one every checked operation on a `Word` already has (`word_in`): the address lies in a block some heap of the run carved. Everything else (liveness, owner, kind, tag, index) is a checked premise, checked by the existing verified operations. H2 rejected: it does not deliver what it claims. |

Consequences for S2-r2: the helper shrinks to "address to block word" and reads only the page map and the immutable page header; S2's steps 4 (prefix reads in the helper), the `kind_of`/`store_passes` ensures, the zeroed checked pages (T1 change) and the "uncarved address" test are dropped.

Other points (section 5): one gap that needs a rule (what the fast-mode `get`/`set`/`swap` entries do), one inconsistency between S1 and S2 to settle (`region_new`'s purity), one test-shape constraint. I found no soundness hole in S1-r2 or S2-r2 that the existing ruling plus this one leaves open.

## 1. Decision F: F1, simplified

### 1.1 Ruling

- `PageMap`'s leaf entry becomes `AtomicPtr<PageHeader>`: null = not registered, non-null = the pointer `alloc_page` returned for that page (its full allocation provenance). `contains(a)` is "entry non-null". There is one table.
- `register_page` takes the page pointer (not a `usize`) and stores it; `unregister_page` and `forget_page` store null. Their call sites and order are unchanged: `register_page` stays right after `alloc_page` (alloc.rs:2114), `unregister_page` before `dealloc_page` (alloc.rs:2675), `forget_page` in `Pages::drop` (alloc.rs:3436).
- Load and store stay `Relaxed`.
- Checked pages are **not** zeroed. `alloc_page` (T1) is unchanged.
- One new trusted read of the table: `page_at(control, a) -> Option<*mut PageHeader>` (T15), which touches the table only.

### 1.2 Soundness argument (what a reviewer checks the code against)

1. **Provenance.** The pointer in the table is the one `alloc_page` returned [V: alloc.rs:2109-2114, `base` is passed on to `register_page` by address today; it must be passed by pointer]. Every pointer the lookup produces is derived from it by offset arithmetic. No `usize as *mut`, `with_exposed_provenance`, `from_bits`-then-deref or transmute appears on the path.
2. **Visibility under `Relaxed`.** The existing rule is: the entry is set before any word of the page is handed to another thread and cleared before the page is returned, so a thread that received a word sees the entry through the hand-off's happens-before edge [V: comment at control.rs:645-646]. A cell address is a word of the page in this sense (it reaches another worker only inside a transferred continuation, i.e. through `share`'s hand-off). So the same argument gives: a caller that satisfies H's premise sees the pointer, or sees a later null (page returned: `UnknownPage`, nothing touched).
3. **The page header read.** The lookup reads `class`, `block_words`, `bytes` (and may read `sink`) of the `PageHeader`. These are written before the page is published and never after [V: object-model.md T14, "ページを公開する前に書いたページの頭の欄 (`class`、`block_words`、`bytes`、`sink`) だけを読み"; object-model.md 287]. Under H's premise the page's header write happens-before the call. This is why the registration point need not move after the header write (S2's F1 "Release insert after the header write" is not needed).
4. **The page stays mapped during the call.** No heap of a run is dropped while a worker of that run runs: `sequence::run` joins every thread, and a `Ctx` is retired, then dropped or recovered by the caller after the run [V: scheduler.md 369, 372, 343]. In checked mode no page is returned before its heap drops except through `unregister_page`'s path, and freed blocks and large pages are kept [V: object-model.md 760]. This is T14's reliance (iii) restated; F2's lock adds nothing to it. F2 would also not protect the accepting path: after `checked_block_at` returns, `scanned`/`set_field` run outside the lock.
5. **Arithmetic.** Block header = `page + FIRST_BLOCK + i * block_bytes + prefix_words * 8` for small classes, `page + FIRST_BLOCK + prefix_words * 8` for a `LARGE` page [V: alloc.rs:499-500, 2252]. The lookup must take these from the allocator's own definitions, not restate them.

### 1.3 Why not the others

- **F2**: a second table that must agree with `PageMap` at three sites, a new lock with a rank, and a lock on every checked cell access, to close a race (heap drop during a lookup) that the run sequence already excludes for every other checked operation [V: `checked_live` at check.rs:199-204 has the same "bit, then prefix read" shape with no lock]. It violates "one mechanism" and buys nothing (item 4).
- **F3**: contradicts G-15 and the strict-provenance Miri run.
- **F4**: a moved chunk stays on its first heap's page (`share` rewrites the owner in place, share.rs:1810-1822 [V]), so G-14 would fail in checked mode.

### 1.4 `eml_heap` change, proof obligations, gate

This is the helper ruling.md §7 item 5 allows; it is not a stop condition. Scope, all in one unit (S2's R1):

| File | Change | Trust / proof |
|---|---|---|
| `control.rs` | leaf = `AtomicPtr<PageHeader>`; `insert(ptr)`, `remove`, `contains`, new `get`; `register_page(control, page: *mut u8, d)` with `requires d.addr() == page@.addr`; `map_insert` takes the pointer; new `external_body` `page_at` | T15. `register_page`/`unregister_page` keep their `ensures` verbatim. `page_known`'s `ensures` is unchanged and must still verify. `page_at` promises only `r matches Some(p) ==> p@.addr == page_base(a)`. |
| `remote.rs` (beside `foreign_header`) | the trusted read: table lookup, then the immutable header fields | T14. It MUST NOT read a prefix, an rc, a `meta` or a payload word. |
| `heap/check.rs` or `heap/mod.rs` | `pub unsafe fn block_at(&self, a: usize) -> Result<(Word, usize), HeapError>` (name is the implementer's) | see below |
| `trust.rs` | the new `external_body` rows under T14 and T15; no new T number | pinned list |
| `heap/tests/trusted.rs` | Miri tests of 3.3 | |
| object-model.md | 「ページの表」 (leaf holds the pointer; why), 「検査モードの約束」 (H's sentence), 「`unsafe` の核」 T14 and T15 rows | same commit |

Contract of the lookup:

```rust
/// # Safety
/// (H) If `a`'s page is registered in this heap's `Control`, the block that the page's geometry assigns to `a` was
/// carved by a heap of this `Control`, and that carving happens-before this call. No heap of this `Control` is
/// dropped during the call.
pub unsafe fn block_at(&self, a: usize) -> (r: Result<(Word, usize), HeapError>)
    requires self.wf(),
    ensures
        r matches Ok((w, i)) ==> w.is_ptr_spec() && self.word_in(w)
            && w.bits_spec() + slot_offset_spec(i as int) == a,
        // no state change: &self
```

- `Err(UnknownPage)`: page not registered; `a >= page + min(bytes, PAGE_BYTES)`; `a < page + FIRST_BLOCK`; in fast mode always (the table is empty: fast heaps register nothing, alloc.rs:2111-2117 [V]). No memory beyond the table is touched in the first and last case, and only the page header in the others.
- `Err` (a new or existing variant, the implementer's choice, reported as "a cell address is not a slot of a region chunk"): `a` falls in the block's prefix or header, before the first payload word, or is not word-aligned relative to the payload.
- `word_in(w)` is the trusted part of the `ensures`: it holds by the `# Safety` premise under T14's reading ("モデルのブロックを run のすべてのヒープのブロックと読む") [V: `word_in` is "このヒープが確保したブロック … 検査モードでは、空けたブロックも含む", mod.rs:563-567]. Whether the arithmetic sits inside the `external_body` item or in verified code around it is the implementer's choice; if verified, the equation in `ensures` must be proved, not assumed.
- No `requires M::CHECKED`: one body for both modes (see 5.1).

Gate (crates/eml_heap/CLAUDE.md), each must pass on the unit's commit:
- `cargo verus verify -p eml_heap`; `verusfmt --verus-only --check $(git ls-files 'crates/eml_heap/src/*.rs')`;
- `cargo test -p eml_heap -q`; `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`;
- `bash bench/heap-gate.sh <commit before the unit>` on a clean tree: no regression (fast mode does not touch the table);
- Miri `trusted::` under `-Zmiri-strict-provenance` and under `-Zmiri-tree-borrows`, within 280 s / 365 s plus 5 s per new test.

Leaf size: one leaf becomes 16384 pointers (128 KiB per GiB of address space, checked mode only). Keep the single-level leaf. Only if the Miri budget above is exceeded, split the low 14 bits 8 + 6 (a 256-entry `OnceLock` node over 64-pointer leaves) and say so in 「ページの表」; no other fallback is authorised.

## 2. Decision G: G1

- `CHUNK_TAG: u16 = u16::MAX` and the check `kind == Data && scan == EXTENDED_SCAN && tag == CHUNK_TAG && !lin` live in `eml_runtime` (`rows/region.rs`); `region_alloc` is the only code that allocates with `CHUNK_TAG` and extended scan.
- Soundness role: none. Under L and X (ruling.md §3) every address that reaches an entry is a slot of a live chunk; the tag check is diagnostics. So the residual needs no closing, only stating.
- Residual to document in object-model.md 「検査モード」 (correcting S2's wording, which names only constructors): checked mode also accepts a slot of any other `Data` object with tag 65535 and an extended scan that the current worker owns with rc 1. Candidates [V: object-model.md 178-185, 207; `eml_native/src/lower/mod.rs:296`, `lower/apply.rs:118`]: a constructor of index 65535 with more than 254 scanned fields; a closure waiting for 65535 arguments with more than 254 captured references. Evidence and `evv` nodes can carry tag 65535 but have 3 and 2 unextended scanned words, so they are rejected. User arrays have tag 0 (arrays.rs:1025, per S2 [I: not reread]) and are rejected.
- G2 is rejected: an `eml_heap` allocation op and a `Meta` bit for a diagnostic is the stop condition of ruling.md §7 item 10 with nothing gained for safety. G3 is rejected: G1 costs nothing and makes the "user `Array` element" rejection testable.
- `eml_heap` obligations and gate: none.

## 3. Decision H: the lookup's premise is `word_in`, for an address

### 3.1 Ruling

`block_at` is an `unsafe fn` (as every `eml_heap` function that reads through a word already is [V: architecture.md 「公開の面と`unsafe`」, last paragraph; mod.rs:2360, 4417, 4480, 4706, 4902, 4934]). Its `# Safety` premise is the text in 1.4. In the terms of object-model.md 「検査モードの約束」:

- **Safety premise** (assumed in both modes, not checked): the address is not registered, or it lies in a block that a heap of the run carved before the call.
- **Checked premises** (checked mode returns `Err`, heap unchanged): the block is alive; its owner is the current logical worker; rc is 1; it is a chunk (G1); the address is a slot with scanned index at least 1 and below `scanned_len`; the address is aligned.

What supplies the safety premise: typing (L of ruling.md §3 gives a live chunk; G-13 gives no forged word; the verifier's address-row rule gives no dummy). Checked mode therefore detects, with defined behaviour, every violation that still points into a carved block: a stale address (the freed chunk is quarantined [V: object-model.md 760]), a chunk owned by another logical worker, a chunk that became shared, a non-chunk object, index 0, an index past the chunk's scanned words that stays inside the block, a misaligned address. It also rejects, touching no block memory, address 0 (the dummy), any address at or above 2^48, and any address on an unregistered page.

### 3.2 Argument

1. **It is the existing class, not a new one.** Every checked operation takes a `Word` under `word_in` and checks the rest [V: `is_unique`, `meta`, `scanned_len`, `scanned` require only `wf` and `word_in` in checked mode, mod.rs:4417-4470, 4480-4500, 4902-4960]. An integer address needs the same thing said once more: "the block exists". After `block_at`, the entry holds a `Word` with `word_in` and calls the same verified operations; nothing in the entry reasons about raw memory.
2. **Why the premise cannot be dropped (H2 does not work).** H2 claims race freedom for any integer by guarding the carve. Carving is not the only writer: `share` stores the receiver's ID into a moved node's prefix while the sender is still walking and still writing rcs of nodes below it [V: share.rs:1803-1830: `set_owner(node, receiver)` then `push_children`, and `set_rc` on later nodes; graph.rs:863-872]. A forged address into an in-flight chunk passes "alive, owner == me, rc == 1" on the receiver and then `dup`s a slot value the sender is marking: a data race that no page lock sees. [I: that the receiver's logical ID is running on another thread during the walk; true for a channel send to a running task.] Closing this for arbitrary integers would need a lock around every transfer; the language cannot produce such an integer, so the cost has no buyer.
3. **Why S2's H1 wording is too wide.** "Offset variants" of a real address can leave the chunk's block. On a foreign small-class page the next block may be being carved by the page's owner at that moment, and `init_prefix` writes non-atomically [V: check.rs:46-59]. The premise is therefore stated on the block the address lands in, not on where the address came from.
4. **No zeroed pages.** With the premise on the block, an uncarved block is outside it in every case, so zeroing would be a second mechanism for a case the premise already excludes, at the cost of a T1 change. S2's "uncarved address" test is dropped with it.

### 3.3 `eml_heap` obligations and gate

Same unit and gate as F (1.4). Miri tests in `src/heap/tests/trusted.rs`, `both_modes!` where the mode matters, each on addresses that satisfy the premise:

1. own page, small class: `block_at(header + offset of payload word k)` returns that block and `k`;
2. own `LARGE` page: the same;
3. two heaps on one `Control`: heap B looks up a slot of a block on heap A's page (the pointer comes from the table, not from A's word) and reads it through `scanned` after the owner was moved to B by `share`;
4. a freed block: `block_at` is `Ok`, the following `meta` is `Err(UseAfterFree)`;
5. an address in the page head, in a block's prefix and in its header: `Err`, no block returned;
6. an address past `bytes` on a `LARGE` page, address 0, an address at 2^48, an address on a page of a dropped heap: `Err(UnknownPage)`;
7. fast mode: `Err(UnknownPage)` for a live block's slot.

## 4. Criteria

G-15 is replaced; G-19 to G-23 are new.

| ID | MUST / MUST NOT | Why | Applies to | How to check |
|---|---|---|---|---|
| G-15 (amended) | The `get`/`set`/`swap` entries MUST validate in this order and return before any slot access on failure: (1) `a % 8 == 0`; (2) `block_at(a)`; (3) `meta`: `Data`, extended scan, `CHUNK_TAG`, no `lin` bit; (4) `is_unique` is `Ok(true)`; (5) scanned index `k` with `1 <= k < scanned_len`; then `scanned`/`set_field`/`dup`/`decref` only. The entries MUST NOT turn the integer into a pointer and MUST NOT read block memory except through those operations. A failed validation MUST be `RunFault::Internal` with the heap unchanged | SD-4, F, H | eml_runtime | `rows::region::tests` in checked mode, each asserting `Err(Internal)`, unchanged live count and a passing `check_invariants`: stale (after the region's `decref`); foreign logical worker (second `Ctx` on one `Control`); `a + 4`; index 0; past-cap (see G-21); element of a user `Array`; address 0. Miri strict provenance on `rows::region::` |
| G-19 | The page table MUST be one structure whose entry is the page's allocation pointer. Every pointer the lookup dereferences MUST derive from that entry. `eml_heap` MUST NOT gain a second page index, a lock on the lookup, `with_exposed_provenance`, or an integer-to-pointer cast | F | eml_heap | review; grep `exposed`, `as \*mut`, `as \*const` in the diff; Miri `-Zmiri-strict-provenance` on `trusted::` and `rows::region::` |
| G-20 | `block_at` MUST be `unsafe fn` with the `# Safety` text of 1.4. Its trusted part MUST read only the page table and the `PageHeader` fields `class`, `block_words`, `bytes`, `sink`; it MUST NOT read a prefix, rc, `meta` or payload. Block geometry MUST come from the allocator's definitions (`FIRST_BLOCK`, the class's block size, `prefix_words`), not a restatement | H, F item 3, 5 | eml_heap | review against T14's sentence; `trust.rs` lists exactly the new `external_body` items under T14/T15; tests 3.3 |
| G-21 | Every test address MUST lie in a carved block or on an unregistered page. The past-cap case MUST use a chunk on a `LARGE` page (capacity 255 or more) and an address past its last slot | H item 3 | eml_runtime, eml_heap tests | review of the test bodies; no test reads an address computed past a small-class block |
| G-22 | In fast mode the `get`/`set`/`swap` entries MUST be the same code and so return `Internal` (`block_at` gives `UnknownPage`); they MUST NOT dereference. Fast generated code MUST NOT call them, including where `get`, `set` or `swap` is used as a value | 5.1 | eml_runtime, eml_native | unit test: fast-mode entry on a live cell is `Err(Internal)`; CLIF snapshot of R3 plus one snapshot of `map get refs` (the value wrapper) with no call to `eml_x_HeapGet`; one run test that crosses three chunk boundaries and reads every cell back under a fast-mode run (the harness's fast run of a G-14 directory qualifies) |
| G-23 | A moved chunk MUST be readable and writable through the checked entries on the receiving worker | F4's failure case | eml_runtime | `rows::region::tests`: two `Ctx` on one `Control`, `share` the region to the second, then `get`/`set`/`swap` and one `region_alloc` across a chunk boundary there; under Miri |
| G-24 | `CHUNK_TAG` and the chunk predicate MUST be defined once, in `eml_runtime`; `region_alloc` MUST be the only allocation with that tag and extended scan in the runtime. `eml_heap` MUST NOT learn the tag | G | eml_runtime | grep `CHUNK_TAG`; grep `u16::MAX`/`65535` in `eml_heap/src` shows no new use |
| G-18 (addition) | object-model.md MUST gain, in the commits that implement them: 「ページの表」 (the entry is the pointer; the lookup by address); 「検査モードの約束」 (the safety premise and the checked premises of 3.1); 「検査モード」 limit (accepts a slot of another live chunk of the same worker, a slot past `used`, and the G residual); T14 and T15 rows | docs rule | docs | review |

## 5. Other points in S2-r2 and S1-r2

### 5.1 Gap: what the fast-mode entries do (needs a rule; closed by G-22)

S2 1.3 says "the fast-mode entry is the same code; generated fast code does not call it". The same code cannot work in fast mode: fast heaps register no pages, so no lookup can succeed, and S2's unit tests "both modes: … every early address reading back" cannot pass through the entries in fast mode.

| Option | Effect |
|---|---|
| a. same code; in fast mode it always returns `Internal` | no cast anywhere; fast read-back is tested through generated code |
| b. do not register the three entries in fast mode | the entry tables differ by mode; the row-count tests fork |
| c. a fast body that casts the address | an exposed-provenance dereference in a function nothing calls; contradicts G-15's reason |

Pick: **a**. The read-back and chunk-boundary unit tests of S2's R2 run in checked mode only; fast mode gets the unit test and the run test of G-22. `region_new`, `region_alloc` and `==` are unaffected (they take words or compare integers) and keep their both-mode tests, with addresses read back only in checked mode.

### 5.2 Inconsistency: `region_new`'s purity

S1-r2 §1.8 says `region_new: Pure`; S2-r2 §1.1 and B-2 say `Stateful`. With `Pure` the row is `removable()` and the only thing between two sites and one shared region (a double release) is the absence of a merging pass, which S2 established by grep, not by a rule. Pick: `Stateful`, as S2 has it, and S2's rule "every `Std.Heap` row that makes or touches a region is `Stateful`" goes into lir.md with `stateful_rows_are_never_removable`. Not a hole today [V per S2's grep: every `removable()` caller only deletes]; it becomes one the day a CSE pass lands, so it is fixed now.

### 5.3 Not holes (checked)

- **Registration before the header write** (alloc.rs:2114 registers right after `alloc_page`): harmless under H's premise (1.2 item 3). No reorder.
- **Address 0 in checked mode**: rejected by the table without touching memory (`map_slot`/leaf lookup) [V: control.rs:648-657].
- **Stale address after its page's heap was dropped and the address range reused** (REPL, across runs): outside the premise only if such a `Ref` is dereferenced, which rule S's clause excludes (a root's `Ref` is inert). Same limit as object-model.md 「ページの表」 already states for words.
- **`h` erased to `Unit` at export** (S1 1.2): routing is fixed by masks computed before export, and direct use of an outer `Ref` in an inner region is rejected before export, so erasure merges no two labels that typing distinguished by `h` alone [I: argued from S1's description, not from reading translate]. Keep it on the pre-Close advisor review list.
- **`Eq (Ref h a)`**: S1's C-1 argument holds; no memory is read.
- **Checked `set`'s `set_field`/`decref` and `get`'s `dup`** on slot values: their own checked premises; values are `Unr` (H-3), so no `LinDup`.

## 6. Changes to S2-r2 that follow

- 1.4: replace the `checked_block_at` contract and steps by 1.4 of this ruling; the entry order by G-15.
- 1.3 "The fast-mode entry is the same code": keep, with G-22's consequence.
- Assumption A-4' is no longer an assumption: 1.2 item 4. Assumption A-1 stays (a chunk lies in its page's first 64 KiB; the `min(bytes, PAGE_BYTES)` guard enforces it).
- R1: drop `alloc.rs` zeroing, the `BTreeMap`, the T1 item and the "uncarved address" test; add `register_page`'s pointer parameter and the tests of 3.3.
- R2: tests per G-15, G-21, G-22, G-23; "both modes" restricted as in 5.1.
- §8 U-1..U-3 defaults become: F1 (simplified), G1, H as 3.1.
- Stop condition (ruling.md §7 item 10) stays as written; the `eml_heap` change authorised is exactly 1.4.

## 7. Checks behind this ruling

- [V] `PageMap` holds bits, `Relaxed`, with the hand-off ordering comment: control.rs:84-92, 645-673.
- [V] `register_page`/`unregister_page`/`forget_page` sites and that fast mode registers nothing: alloc.rs:2109-2117, 2675, 3432-3438.
- [V] Checked ops require `wf` + `word_in` only and check liveness and owner themselves: mod.rs:4417-4442, 4480-4500, 4902-4960; `checked_live`, `checked_owner`: check.rs:183-238.
- [V] `word_in` includes freed blocks in checked mode: mod.rs:563-567.
- [V] `Word` is a pointer; `from_bits` has null provenance: word.rs:25, 171-177.
- [V] `init_prefix` is a non-atomic write: check.rs:46-59. `set_owner` is an atomic store made during the walk: graph.rs:863-872, share.rs:1803-1830.
- [V] `foreign_header` is the existing pattern "table, then raw read" as an `external_body` T14 item: remote.rs:270-288.
- [V] Page header fields and geometry: alloc.rs:133-141, 189, 499-500, 2252; small classes end at 128 words: alloc.rs:68.
- [V] Heaps outlive the run's threads: scheduler.md 343, 369, 372. Quarantine and kept large pages: object-model.md 760.
- [V] Every `eml_heap` function that reads through a word is `unsafe fn`: architecture.md 「公開の面と`unsafe`」.
- [V] Tag ranges: object-model.md 178-185, 207; `eml_native/src/lower/mod.rs:296-297`, `lower/apply.rs:118`.
- [I] Miri cost of a 16384-pointer leaf is within budget; the gate decides, with the one authorised fallback.
- [I] The receiver's logical ID can be running during a sender's `share` walk (3.2 item 2); it only strengthens the case against H2 and nothing in the ruling depends on it.
- [I] Fast generated code never calls the three entries, including for value wrappers; G-22's snapshots are its check.
- Not run: no build, no Verus, no Miri. The Verus shape of `block_at`'s `ensures` (how `word_in` is discharged) is unproven; if it cannot be stated as in 1.4 without a new trust number or a change to `word_in`, stop and return to the advisor.
