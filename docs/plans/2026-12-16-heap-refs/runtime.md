# Extern, IR and runtime design of `heap-refs`

Tags: [V] = read at the cited file:line or grep; [I] = inferred. Base: `main` @ efcc2e99; `file:line` references are to that commit. No build was run for this design.

This is the revised runtime design the plan `docs/plans/2026-12-17-heap-refs.md` implements. It rests on `ruling.md` (SD-1..SD-7, H-1..H-6, G-1..G-18) and on `ruling-lookup.md` (F/G/H), which replaced this design's first proposal for the checked-mode lookup. Its companion for typing is `typing.md`.

Precedence. Where this file and the plan differ, the plan governs. Already applied below:
- The checked lookup is `ruling-lookup.md` §1.4's `block_at` (F1 simplified, no zeroed pages), not a `checked_block_at` with a locked map.
- One index domain for chunk slots: the physical payload index `p` (plan 5.2, D-14). The entries read with `field`, not `scanned` (plan P-9).
- The fast-mode entries are the same code and return `Internal` (G-22).
- The reading of G-12 for fast `get` is the plan's P-8: the `dup` slow path returns normally in some cases (1.5).

Unit names used below map to the plan's units: R1 = U3, R2 = U4 (with `typing.md`'s T2), R3 = U5, R4 = U8 (part of it lands in U6).

## 1. Conclusion

### 1.0 Interface with the typing side
- The std names are `typing.md` §1.8's: `pub extern data Ref h a`; private `extern data Region`; `pub abstract effect Heap h where alloc : a -> Ref h a`; `pub extern get/set/swap` with `<Heap h>`; private `extern region_new : Unit -> Region` and `extern region_alloc : Region -> a -> (Ref h a, Region)`; `instance Eq (Ref h a) where extern (==)`.
- Release is `drop region` (linearity.md:9-13 [V]); there is no `region_free` row:
  ```
  run_heap body =
    handle body () from region_new () with
      | fn alloc x region -> region_alloc region x
      | return v region ->
        drop region
        v
  ```
- Fallback if typing cannot express this: `region_free => kinded("Std.Heap.region_free", &[Obj], &[Lin], Unit, Unr, Stateful)`, with body `decref`.

### 1.1 Extern rows (`crates/eml_extern/src/lib.rs`)
- `HeapRef => TypeRow { params: 2, kind_follows_params: false, address: Some(Address { made_by: &[Extern::HeapRegionAlloc], used_by: &[Extern::HeapGet, Extern::HeapSet, Extern::HeapSwap, Extern::HeapRefEq] }), ..type_row("Std.Heap.Ref", Linearity::Unr, Repr::Int) }`
- `HeapRegion => type_row("Std.Heap.Region", Linearity::Lin, Repr::Obj)`

| Variant | name | params Repr/mark | ret Repr/mark | purity | faults | borrowed | with_args | writes |
|---|---|---|---|---|---|---|---|---|
| `HeapRegionNew` | `Std.Heap.region_new` | Unit/Unr | Obj/Lin | `Stateful` | false | - | - | false |
| `HeapRegionAlloc` | `Std.Heap.region_alloc` | Obj/Lin, TObj/Unr | Int/Unr | `Stateful` | false | [true, false] | [0] | true |
| `HeapGet` | `Std.Heap.get` | Int/Unr | TObj/Unr | `Stateful` | false | - | - | false |
| `HeapSet` | `Std.Heap.set` | Int/Unr, TObj/Unr | Unit/Unr | `Stateful` | false | - | - | false |
| `HeapSwap` | `Std.Heap.swap` | Int/Unr, TObj/Unr | TObj/Unr | `Stateful` | false | - | - | false |
| `HeapRefEq` | `Std.Heap.Eq Ref.==` | `row(.., &[Int, Int], Enum, Pure)` | | `Pure` | false | - | - | false |

- No row holds an argument.
- Value arguments are consumed (H-5).
- `get` returns an owned `TObj`; its entry body or inline code does the `dup`.
- `HeapSet`'s value parameter is `TObj`, so `set` on a `Ref h Int` boxes the `Int` (`BoxInt`, counted in `boxes`).

### 1.2 Purity class (G-12)
`Purity::Stateful` is appended after `Effectful`, so the cause codes 0/1/2 are unchanged (native.md:649 [V]).
- Meaning: the row makes or touches a region, never fails, and performs no extern effect.
- `kinded()`: `faults: matches!(purity, Purity::Panics | Purity::Effectful)`.

Every `Purity` consumer, from a full grep [V]:

| Site | Rule for `Stateful` | Change |
|---|---|---|
| `FunctionRow::removable` (eml_extern lib.rs:2398-2400) | only `Pure` is removable | none |
| `removable` callers: `core_ir/src/tail.rs:45-48`, `optimize/fuse/mod.rs:348`, `lir/src/contract.rs:150,219`, `lir/src/boxing.rs:96` | delete-only uses; `Stateful` is never deleted or skipped as pure | none |
| `lir/src/unwind.rs:84`, `core_ir/src/evidence/handlers.rs:555` | keyed on `faults` (false) | none |
| `eml_native/src/lower/unwind.rs:152-154` `cause_word` | exhaustive | add `Purity::Stateful => unreachable!("a stateful row does not fault")` |
| `eml_native/src/lower/rows.rs:220,248`; `lower/c.rs:71,162,216,294` | purity is passed only for faulting rows or C rows | none |
| `eml_runtime/src/services.rs:328-333` | cause codes only | none |
| `eml_extern/src/c.rs:165-167` | C rows only | none |
| tests: `eml_hir/tests/externs.rs:133,145`; `eml_core_ir/tests/externs.rs:464-471,480`; `eml_extern/tests/c.rs:199-207`; `eml_core_ir/tests/c_functions.rs:226-240` | plan 7.0 E-1 | first two change; C tests unchanged |

- No pass merges, hoists or reorders extern statements [V grep for `cse`/`gvn`/`hoist`/`licm` in core_ir, lir and native: nothing; inlining copies whole bodies, fuse/inline.rs]. lir.md 「縮約」 gains: no pass removes, merges, duplicates or reorders a `Stateful` row, and every `Std.Heap` row that makes or touches a region is `Stateful`.
- Borrow inference, Perceus and reuse need no change. No `Stateful` row borrows a value argument or lends its result.

### 1.3 Region, chunk, row bodies (SD-3, G-9, G-10)
New `crates/eml_runtime/src/rows/region.rs`: `rows! { pub(crate) export const REGION_ENTRIES; type Error = RunFault; … }`, registered in `entries::<M>()`. The entries are `region_new`, `region_alloc`, `get`, `set`, `swap` and `==` (the last as `int_eq`, like rows/sync.rs:81 [V]).

Index facts [V by reading]:
- layout.rs: `COUNT_WORD = 0`; `EXTENDED_FIRST = COUNT_WORD + 1 = 1` (:30-33); `data_first(scanned, force)` is `EXTENDED_FIRST` when extended (`force` or scanned ≥ 255), else 0 (:174-182); `slot_offset_spec(i) = 8 * (HEADER_WORDS + i)`, the byte offset of payload word `i` (:103).
- `alloc_data_ext(tag, scanned, raw, lin, force)` gives `count_of == scanned` and `scan_of == data_scan_spec(scanned, force)` (heap/mod.rs:1376-1393), and fills every scanned word with `imm(0)` = `()` (mod.rs:1400-1401; word.rs:51 `IMM_TAG = 1`). A chunk made with `force = true` is extended, with its count word at payload 0.
- `field(w, i)` and `set_field(w, i, v)` take a **physical** payload index: they require or check `scanned_at(w, i)` = `p_first <= i < p_first + p_count` (heap/mod.rs:4653-4660, 4706-4740; inv.rs:175-177). Runtime code passes `data_first(1, false)` to them (entries.rs:833).
- `scanned(w, i)` takes a **logical** index and adds `first` itself (heap/mod.rs:4934-4975). The entries do not use it.

Shapes, all in the physical payload index `p`:
- **Region**: `alloc_data(0, 1, 1, true)`, not extended, `lin` bit set.
  - `p = data_first(1, false) = 0`: the newest chunk (`()` at first);
  - raw `data_raw_first(1, false) = 1`: `used` (set to 0).
- **Chunk**: `alloc_data_ext(CHUNK_TAG, cap + 1, 0, false, true)`, filled with `()`.
  - `p = 0`: count word (`cap + 1`);
  - `p = EXTENDED_FIRST`: link to the previous chunk;
  - `p = EXTENDED_FIRST + j` for `j = 1..=cap`: slot `j`.
  - `pub const CHUNK_TAG: u16 = u16::MAX`, defined here only (G-24).
  - `cap`: 15, then `min(2 * cap + 1, 4095)`, derived from `scanned_len - 1`.
- **`region_alloc(rg, x)`**:
  1. `c = field(rg, 0)`; `used = raw(rg, data_raw_first(1, false))`.
  2. If `c` is `()` or `used == cap(c)`:
     1. `n = alloc_data_ext(CHUNK_TAG, next + 1, 0, false, true)`.
     2. If `c` is a chunk:
        - `set_field(rg, 0, UNIT)`: the region's reference to `c` passes to the caller;
        - then `set_field(n, EXTENDED_FIRST, c)`: linked.
     3. `set_field(rg, 0, n)`: published.
     4. `used = 0`.
     - The region points at `()` or at a linked chunk, never at an unlinked one (SD-3); there is no `dup` (G-9); each `set_field` gets a `v` with `ext >= 1` (see 6, "clear, then link").
  3. `j = used + 1`; `set_field(chunk, EXTENDED_FIRST + j, x)`; `set_raw(rg, …, j)`.
  4. Return `(chunk.bits() + slot_byte_offset(EXTENDED_FIRST + j)) as i64` (word.rs:208, layout.rs:250 [V]).
- Nothing writes an older chunk's slot back to `()` or clears a link before release (G-10).
- **Release**: `drop region` → `decref` → cascade through the chunks. Abort and `drop k` reach the same cascade (linearity.md:36 [V]).

### 1.4 The `get`/`set`/`swap` entries (SD-4, G-15 as amended, G-22)

The lookup is `ruling-lookup.md` §1.4: `pub unsafe fn block_at(&self, a: usize) -> Result<(Word, usize), HeapError>` in `eml_heap`, returning the block word `w` and the physical payload index `p` with `w.bits_spec() + slot_offset_spec(p) == a`. Its `# Safety` text, its trusted reads and its tests are there; this design adds nothing to `eml_heap`.

Entry, in this order; each failure returns `RunFault::Internal` before any slot access, with the heap unchanged:
1. `a % 8 == 0`;
2. `block_at(a)?`;
3. `meta(w)?`: `Data`, `scan == EXTENDED_SCAN`, `tag == CHUNK_TAG`, not `lin`;
4. `is_unique(w)? == true` (heap/mod.rs:4417 [V]);
5. `n = scanned_len(w)?` and `EXTENDED_FIRST + 1 <= p < EXTENDED_FIRST + n`;
6. `get`: `v = field(w, p)?`, `dup(v)`, return `v`. `set`: `old = field(w, p)?`, `set_field(w, p, x)?`, `decref(old)`. `swap`: `old = field(w, p)?`, `set_field(w, p, x)?`, return `old`.

The entries read block memory through `meta`, `is_unique`, `scanned_len`, `field`, `set_field`, `dup` and `decref` only, and never turn the integer into a pointer. `field` is `scanned`'s physical-index twin with the same checked premises (`checked_live`, then `scanned_check`, heap/mod.rs:4653-4693); neither checks the owner, which step 4's `is_unique` does (`checked_live`, `rc_get`, `checked_owner`, mod.rs:4417-4442).

G-15's "index 0" and G-21's cases in this domain: logical `k = 0` is the link word at `p = EXTENDED_FIRST`; the count word `p = 0` is tested too; step 5 rejects both. Past-cap is `p = EXTENDED_FIRST + n`.

Fast mode. The fast instantiation is the same code. `block_at` returns `UnknownPage` because fast heaps register no pages, so the entry returns `Internal` and touches no memory (G-22). Generated fast code never calls the three entries, including where `get`, `set` or `swap` is used as a value (1.5).

Errors: `RunFault::Internal`. Messages:
- "a cell address is not aligned to a slot"
- "a cell address is not on a live block of this worker"
- "a cell address is not a slot of a region chunk"

A non-faulting row's `Err` becomes a recorded fatal internal error (rows/task/mod.rs `aside`), so a rejection ends the run. Well-typed programs cannot reach it.

Documented limit (object-model.md 「検査モード」): checked mode accepts a slot of any live chunk of the current worker, including another region's, and a slot past `used`, which holds `()`. It also accepts a slot of another `Data` object of the current worker with tag 65535, extended scan and rc 1 (`ruling-lookup.md` §2). Stale addresses are always caught, because freed blocks are quarantined (object-model.md:760).

### 1.5 Native lowering (SD-4, G-12, G-22)
- `eml_native/src/lower/rows.rs`:
  - `pub enum Cell { Get, Set, Swap }`, `Lowering::Cell(Cell)`, `pub const CELL: &[(Extern, Cell)]`;
  - checked → `called_row`; fast → `cell_row`;
  - `HeapRefEq` in `INLINE` as `Inline::Cmp(IntCC::Equal)` (rows.rs:96 [V]);
  - region rows are `Called`.
- `eml_native/src/mem.rs`: `slot_load(b, addr)` / `slot_store(b, addr, v)`, `MemFlagsData::trusted()` at offset 0. `placement.rs::mem_flags_are_trusted` (placement.rs:380-395) forbids `readonly` and `can_move` there.
- Fast code:
  - `get`: `slot_load`; `self.dup(v, TObj)`.
  - `set`: `slot_load` old; `slot_store`; `self.decref(old, TObj)`; `UNIT`.
  - `swap`: `slot_load`; `slot_store`; return old.
- Between the load and the end of `dup` there is no call except `dup`'s own slow path `eml_rt_dup_slow`. That call runs no eml code, writes no slot, is neither an unwinding point nor a yield point, and either returns (shared, immortal and stuck counts) or ends the run with a fatal error. (This design's first version said the slow path only ends fatally; that was wrong, and the plan's P-8 states the property G-12 needs.)
- `lower/audit.rs`: the three inline accesses join the audited list of `every_inline_access_has_its_audit`. Checked mode uses the full call arm (native.md:1056 [V]).
- At the CLIF level, X (one worker) makes sequential semantics sufficient: the ISA uses `opt_level=speed` (eml_native/src/abi.rs:43), and [I] Cranelift's load/store forwarding preserves single-thread semantics and treats calls as barriers, as existing inline heap field loads rely on.

### 1.6 Verifier and E2022 (G-13)
- The verifier needs no code: `crosses()` covers `reads_address()` rows (verify.rs:608-632 [V]).
- Window tests in `crates/eml_lir/tests/verify.rs`: copies of the `Std.Atomic.load(n.1)` cases with `Std.Heap.get(n.1)` and `Std.Heap.set(n.1, m)`. They kill the "drop the address arm" mutant for non-faulting rows (externs.rs:968 comment).
- E2022 needs no code: unknown extern types fall to `unsupported_none` (eml_types/src/ffi.rs:214, 295 [V]).
  - Test `tests/ui/check-fail/ffi/heap_ref.em` covers an argument and a result `Heap.Ref Unit Int`.
  - lir.md 「実行の前提」's `Counter` sentence is generalised to address types.

### 1.7 Rule S, closed `Unr` list (G-16, H-4)
- `crates/eml_extern/tests/kinds.rs`: `"Std.Heap.Ref"` after `"Std.Chan.Chan"`.
- object-model.md 「セッションの根」:
  - `Std.Heap.Region` joins the `Lin` list.
  - `Ref` joins the closed `Unr` list with the clause: a `Ref` word reachable from a root is inert. Root types cannot contain a region `h` (E2024) and an input's row cannot contain `Heap`, so no later input can use it. A closure may hold it under an `h`-free type. No release, `share`, `transfer_back` or recovery follows an immediate. (The E2024 sentence lands in U6, when E2024 exists.)
- REPL recovery needs no code: the region is reached only from frames and continuations and is released like any `Lin` state.

### 1.8 Spec text owned by this side
- stdlib.md 「`Std.Heap`」 costs (U6):
  - boxed cells (`Ref h Float`, and every `Int` stored by `set`);
  - a move walks the region once, and slot values with rc > 1 become shared for good;
  - values are retained until the region ends;
  - `hole` stays in the cell after a `Panic` caught inside, between `swap` and `set`.
- object-model.md: region and chunk shapes (the 「種類」 table gains the chunk row: `Data`, `CHUNK_TAG`), the checked limit (1.4), the trusted row "inline slot access through a `Ref` address; holds under L and X".
- native.md: `CELL`, counts.
- lir.md: `Stateful`, the address-row generalisation, `region_alloc`'s `writes`.
- multicore.md 「不変条件」: the continuation case.

## 2. Rationale
- `share` [V share.rs:1651-1825]:
  - `share_walk` uses explicit work lists `mark`/`moves`/`own`, so it does not recurse; a long chain is safe.
  - `to_move = lin || (from_move && rc == 1)` (share.rs:1802). The continuation closure (non-`lin`, root) is marked, and its children go on `mark`. The region is `lin`, so it is moved and its owner rewritten in place (`set_owner(node, receiver)`, share.rs:1810-1822).
  - Its child, the newest chunk (rc 1, reached from a moved node), is moved. Each chunk's link and its rc-1 slot values are moved. Slot values with rc > 1 are marked.
  - Objects are not copied, so the raw word `used` survives.
  - The receiver's `set_field` passes because `store_passes` = `unshared && (rc > 0 ==> owner == self.worker)` (heap/mod.rs:4285-4290).
  - `transfer_back` is the existing reverse. The run test `tests/ui/run/par/lin_through_children.em` already writes a transferred `MutArray` in place by the same route.
- `made_by` must be an extern row returning the type (externs.rs:1028 [V]), so it is `region_alloc` (plan P-2).
- Inline `get`/`set`/`swap` require `faults == false` (1.5).

## 3. Alternatives rejected
- Ops instead of externs for `get`/`set`/`swap`: each access would yield, which contradicts SD-4.
- A runtime side table of chunk words: uncounted Rust-side words (multicore.md 「Rust の側が持つ語」) or a broken rc 1.
- One "address" lowering table for `ATOMIC` and `CELL`: `==` reads an address but lowers inline.
- `dup`/`decref` around the relink instead of clearing the field: G-9 forbids a chunk `dup`.
- `Pure` + flag instead of `Stateful`: see 6.
- A `region_free` row: one release path is enough.
- The lookup by a locked second map (F2), by an exposed-provenance cast (F3) or on own pages only (F4); a chunk bit in `Meta` (G2) or no chunk check (G3); a promise for any integer (H2): `ruling-lookup.md` §1.3, §2, §3.2.
- Two index domains (`scanned(w, k)` for reads, `set_field(w, EXTENDED_FIRST + k, …)` for writes): two domains in one entry.

## 4. Assumptions
- A-1 [I]: a chunk (at most 4097 payload words + header + prefix ≈ 32.8 KB) lies in the first 64 KiB of its page. `block_at`'s `min(bytes, PAGE_BYTES)` guard returns `UnknownPage` if it fails.
- A-3' [I]: an extern call with row `<Heap h>` records no mask. The `debug_assert` at translate/expr.rs:603-607 [V] fails otherwise. The plan's U6 test with a top-level `f : Ref h Int -> <Heap h> Int; f r = get r` exercises it.
- Worker heaps are not dropped while the run's other workers run: no longer an assumption (`ruling-lookup.md` §1.2 item 4).
- B-5' [I]: Cranelift's memory optimisations preserve single-thread semantics and treat calls as barriers.

## 5. Units (the plan's §7 is authoritative for files, tests and commands)
- **R1 (U3)**: `eml_heap` lookup by address, exactly `ruling-lookup.md` §1.4 and §3.3. No zeroed pages, no second table.
- **R2 (U4)**: rows, purity, std declarations without `run_heap`/`new`, the region entries (1.3, 1.4), rule S, the `Unr` predicate (`typing.md` T2). `get`/`set`/`swap` are `Called` in both modes here.
  - `rows::region::tests`: three chunk boundaries in both modes, with `get` read-back in checked mode only (in fast mode the chain is checked with `field` on the chunks); the G-15 rejections in checked mode, each asserting `Err(Internal)`, no live-count change and `check_invariants` passing; G-22's fast-mode entry test; G-23's moved-region test.
  - G-12 IR tests in hand-written LIR (`crates/eml_lir/tests/contract.rs`, `perceus.rs`): an unused `get` is kept; two `get`s keep their order; in `let a = get(r); set(r, m); return a`, `a` is owned and `m` consumed.
  - `stateful_rows_are_never_removable` in `crates/eml_core_ir/tests/externs.rs`.
  - Verifier window tests (1.6), `tests/ui/check-fail/ffi/heap_ref.em`.
  - `rows::region::` joins the `eml_runtime` Miri filter (testing.md:174, 176, 355, 1009, 1113; `.github/workflows/ci.yml:471,473`) and the TSan filter.
- **R3 (U5)**: fast inline cell access (1.5); `crates/eml_jit/tests/cell.rs` with CLIF snapshots following `atomic.rs`.
- **R4 (U6, U8)**: run, scaling and REPL tests; the plan lists the files.

## 6. Points settled in review (do not relitigate)
- **Clear, then link, then publish.** `set_field`'s fast-mode precondition is `holds(v)` = `readable(v) && (rc != 0 ==> ext(v) >= 1)` (heap/mod.rs:4706-4715, inv.rs:317-319), with `ext(h) = refs[h] - indeg(h)` (inv.rs:305-306); `field_set` changes the edges but not the counts (field.rs:50-63). Storing `c` into `n` while the region still points at it gives `ext(c) = 0`. So `region_alloc` first clears the region's chunk field to `()`, which hands `c`'s reference to the caller, then links, then publishes. No `dup` is made.
- **The chunk check is `tag == CHUNK_TAG && scan == EXTENDED_SCAN`.** The tag is 16 bits (meta.rs:159). Data tags are constructor index, closure arity, or effect number + 1 up to 65535, so evidence and `evv` nodes can carry 65535 (object-model.md:178-207), but they have 2-3 unextended scanned words. User arrays use tag 0 (arrays.rs:1025). The check is diagnostics only (`ruling-lookup.md` §2).
- **`region_new` is `Stateful`.** With `Pure` it would be `removable()`, and only the absence of a merging pass would stand between two sites and one shared region. Every caller of `removable()` only deletes today (`tail.rs:45-48`, `fuse/mod.rs:348`, `contract.rs:150,219`, `boxing.rs:96`), but the rule is fixed now (`ruling-lookup.md` §5.2).
- **`==`'s place in `used_by`.** `==` on `Ref` compares two operand words and reads no memory, so moving or deleting it cannot change a result. It is in `used_by` for the yield-window dummy (verifier), not for ordering (plan P-7).
- **`Stateful` versus `Pure` + a flag, and versus `writes`.** `Purity` is the class tied to the declared row: the tests require `Pure` rows to have an empty row and non-`Pure` rows to have extern labels (eml_hir externs.rs:133-155; core_ir externs.rs:464-471). `get`'s declared row is `<Heap h>`, a defined abstract effect, which none of the three classes describes; "`Pure` + flag" would need `Pure` rows with a non-empty row. `writes` is a different fact (the row writes a borrowed argument; its only consumer is `removable`, lib.rs:2400 [V]); C rows already combine `writes` with `Effectful` (c_functions.rs:232 [V]). `Stateful` rows set `writes` exactly when they write a borrowed argument (only `region_alloc`). A test pins that every `Stateful` row is non-removable, whatever `writes` is.
- **Rejections are fatal and tested in unit tests.** A rejection mutates nothing (the checked ops' `r is Err ==> *final(self) == *old(self)`); `aside` makes it fatal; a fatal run does not reach the success census. The G-15 tests assert `Err`, an unchanged live count and `check_invariants`. No run or REPL test expects recovery from it: G-16 covers recoverable errors only.
- **The checked-mode limit.** "A freed chunk whose block was reused" cannot occur in checked mode, because of the quarantine (object-model.md:760 [V]). The limit to document is 1.4's.

## 7. Facts read
- `holds`/`ext`/`field_set` (inv.rs:305-319, field.rs:50-63, mod.rs:4706-4730).
- `alloc_data_ext` fill (mod.rs:1390-1404).
- Tag uses (object-model.md:178-207, meta.rs:159).
- `share_walk` (share.rs:1651-1825).
- `store_passes` (mod.rs:4285).
- Quarantine and unregistration (object-model.md:760; alloc.rs:2675, 3436).
- `removable` callers (tail.rs, fuse/mod.rs:348, contract.rs:150, boxing.rs:96); no CSE/GVN/hoist (grep); full `Purity` grep.
- `eml_runtime` Miri filter (testing.md:174, 1113; ci.yml:471).
- `mem_flags_are_trusted` (placement.rs:380); `opt_level` (abi.rs:43).
- eml_hir last-arrow rule (externs.rs:113-176), `EffectKind` (hir.rs:156-165), `abstract_ops` (hir.rs:150).
- Index layout: layout.rs :30-33, :103, :174-182, :250; heap/mod.rs :1376-1393, :4653, :4706-4740, :4902-4975; inv.rs :175-177, :287; entries.rs :833.
