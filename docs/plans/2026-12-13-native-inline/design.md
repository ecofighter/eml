# native-inline: the design (appendix of `docs/plans/2026-12-13-native-inline.md`)

Written by the design agent (Fable) and reviewed twice. Section numbers here are what the plan calls "S1 <n>". Measured at `77a0aec2`; `9317fd8b` differs only in a CI workflow and two docs lines.

Tags: [V] verified (method given), [I] inferred. Paths are under `/home/arakaki/Projects/eml` at `77a0aec2`. "Prototype" means a release build of `77a0aec2` with the guarded rows and the switch rule in the shapes of 5.1, switched by an environment variable so one binary gives before and after. The guarded-row part of the patch is in `docs/plans/2026-12-13-native-inline/prototype.diff` (applies to `77a0aec2`) (its switch part is the older "at most two cases" form; 5.1 is the rule).

## 1. Conclusion

### Q5 first: the Rust-ratio target (for the user)

**This stage's targets: `wc` within 3.5x of Rust and `csv2jsonl` within 4.0x.** The other three rows are regression guards; the stage `alloc-rc` owns them.

| row | table now | prototype, my harness: before to after [V] | predicted on the table | bound | kind |
|---|---:|---:|---:|---:|---|
| `wc` | 5.4 | 4.80 to 2.79 | 3.1 | **3.5** | target |
| `csv2jsonl` | 4.4 | 4.45 to 3.66 | 3.6 | **4.0** | target |
| `logstat` | 4.9 | 4.67 to 4.15 | 4.4 | 5.0 | guard |
| `logstat --whole` | 4.4 | 4.38 to 4.02 | 4.0 | 4.5 | guard |
| `grep -n` | 2.2 | 2.87 to 2.79 | 2.2 | 2.5 | guard |

- My harness (5-run median from Python, other sessions running) is not the table's method: its baselines differ by 11% for `wc` and 30% for `grep -n`. The prediction scales the table by the measured before/after factor. The 10% margin on the targets is the same size as that uncertainty, so the targets are recorded, not gated; `bench/scripts.sh` at Close decides.
- If the switch unit is cut (5.2), `wc` falls back to a guard of 5.0 (rows alone: 4.80 to 4.01, about 4.5 on the table) and `csv2jsonl` to a guard of 4.5.
- Python: target stays 1.5x. `wc` (1.6 today) is predicted near 0.95 with the switch rule, about 1.35 without.
- Sentences that change: `docs/future/native.md:10` ("約2倍以内" becomes the two targets, plus one sentence that 2x needs `alloc-rc` (and `native-alloc`) and the `wc` items of 5.6); `docs/future/roadmap.md:36` (removed at Close; the numbers go in the plan). Followers at Close: `docs/implementation/benchmarks.md:237`, `:249`, `:409`, `:1197`, `:1203`, `docs/future/native.md:77`.

### Q1 Scope

- 26 rows change lowering: 24 become `Lowering::Guarded`, 2 join `INLINE` as `Inline::Move` (`ChanToCell`, `AsyncJobCell`). `CheckIndex` is included.
- Switch rule: a `switch` on an int or tag that has exactly two cases with adjacent keys (`k`, `k+1`) lowers to compare-and-branch, in both modes. Every other switch is unchanged.

| `Guarded` | rows | guards, in order (each fails to the slow block) | fast path |
|---|---|---|---|
| `Length(Body::Text)` | `StrByteLength`, `BytesLength`, `ShowBytesLength` | none | `load.i64` of the length word |
| `Length(Body::Array)` | `ArrayLength`, `MutArrayLength` | none | `load.i64` of the count word |
| `Length(Body::Unboxed)` | `UnboxedArrayLength`, `MutUnboxedArrayLength` | none | `load.i64` of the count word |
| `Byte` | `StrByteAt`, `BytesGet`, `ShowBytesGet` | `i >=u len` | `uload8.i64` at content + `i` |
| `Char` | `StrCharAt` | `i >=u len`; `b >=u 0x80` | the byte |
| `Get(Elem::Int)`, `Get(Elem::Float)` | `UnboxedArrayGetInt`, `MutUnboxedArrayReadInt`, `UnboxedArrayGetFloat`, `MutUnboxedArrayReadFloat` | `i >=u n` | `load.i64` / `load.f64` of element `i` |
| `Get(Elem::Boxed)` | `ArrayGet`, `MutArrayRead` | `i >=u n` | load the word; `self.dup(w, Repr::TObj)` |
| `Set(Elem::Int)`, `Set(Elem::Float)` | `UnboxedArraySetInt`, `MutUnboxedArrayWriteInt`, `UnboxedArraySetFloat`, `MutUnboxedArrayWriteFloat` | `i >=u n`; `rc != 1` | store; result `a` |
| `Set(Elem::Boxed)` | `ArraySet`, `MutArrayWrite` | `i >=u n`; `rc != 1` | load old; store `x`; `self.decref(old, Repr::TObj)`; result `a` |
| `Index` | `CheckIndex` | `i <s 0 \| i >=s len` | `UNIT` |

- Stays a call: everything else (`BytesSet`, `FloatOfInt`, `FloatMod`, compare, concat, show, I/O, task rows).
- Checked mode: the 24 guarded rows are `called_row`, as today, `Length` rows included (section 2).

### Q2 The contract

- Guarded row = guards, inline fast path, and the row's own entry as the slow path; the entry's result joins the fast result through a block parameter (5.1).
- A guard only has to be sufficient: when it holds, the fast path equals the row's result and ownership effects.
- Failures: `call eml_x_<Row>` then the existing `After::Faults`. No new cause, no service change.
- Checked mode takes the call arm of `docs/spec/native.md`「検査モード」. No audit kinds or entries are added.
- Unguarded loads rely on 「実行の前提」 (a row receives values of its std signature's type), as the fast-mode entry does.
- Uniqueness guard: `mem::load_rc` (32-bit `load.i32` at `RC_BYTE`) and `mem::is_one_ref`. Immortal (0), shared (negative) and `rc >= 2` fail it.
- `with_args` rows need nothing [V: not named in `eml_lir` or `eml_native`].
- Origins: no new `Role`, no new LIR statement, no rule added to `docs/spec/lir.md`「出どころ」. Guards and loads `Code`; inline `dup`/`decref` `Rc`; slow call `Call` with callee `Entry`; fault check `Check`. `stmt_role` maps `Guarded` to `Code`. The join emits no instruction of its own.

### Q3 Layout constants

- `eml_heap::layout`: `BODY_LENGTH_WORD = 0`, `BODY_FIRST = BODY_LENGTH_WORD + 1` (`String`, `Bytes`); `UNBOXED_COUNT_WORD = 0`, `UNBOXED_FIRST = UNBOXED_COUNT_WORD + 1` (kind `Raw`).
- Helpers (spec fn and exec `const fn` each): `body_room(cap) = WORD_BYTES * (cap - BODY_FIRST)`; `unboxed_slot(i) = UNBOXED_FIRST + i`; `unboxed_words(n) = UNBOXED_FIRST + n`.
- The heap is repointed in this stage. What proves "one source" is a behaviour test, not the scan (5.2 item 2).
- Arrays keep `COUNT_WORD` and `EXTENDED_FIRST`. The four constants join the ABI identity.

### Q4 Cost model and declined optimizations

- 5.5 and 5.6.

### Q5 Completion conditions (rest)

- Hard: tests; heap gate; run gate with `--run-share 'nbody=6'`; zero instructions in guarded entries for ten programs; ceilings on run instructions at prototype plus 3%. A missed ceiling is a stop.

### Q6 Spike

- Done here. The checkpoint after the first guarded unit is a confirmation.

### Q7 Spec and docs

- 5.7. Counts: inline 47, guarded 24, atomic 3, par 1, called 261; entries 335.

## 2. Rationale

- **Slow path = the row.** Bit-identity of every failure and rare case by construction.
- **Checked mode = the row.**
  - Kept: an invalid object at these statements is refused by the entry, which is the fully checked operation.
  - Lost: checked mode never executes the 24 rows' inline instructions. For a dynamic index an audit would not check the emitted address either. For a constant offset (the `Length` rows, and the first load of every other shape) an audit could check the emitted position, as `Audit::Load` does for fields. So the constant-offset loads lose a cross-check they could have had.
  - Why not audit just those: no existing audit can. `eml_rt_audit_raw` refuses `String`, `Bytes` and `Raw` as opaque kinds, and `eml_rt_audit_field` refuses an array's count word (index below the first scanned word) [V, from the heap's `raw_check` and `scanned_check`]. It would take new audit entries and new checked reads in `eml_heap`.
  - Covered instead by: (a) every both-mode test (`agree`, all UI tests) compares inline code against the verified heap function; (b) the per-row differential tests of G-1, in the same commit as each family; (c) for the constant offsets specifically, the `eml_heap` behaviour test of G-5, which reads the length and content at the constants' positions; (d) the unmapped-index tests of G-3; (e) the placement rule that `lower/guarded.rs` is unreachable in checked mode.
  - Most exposed: the seven `Length` rows (no guard, no slow path). Their G-1 tests compare lengths 0, 1 and 1000 in both modes.
- **Switch rule.** `cranelift_frontend::Switch` 0.138.1 (the locked version) emits compare-and-branch for single keys and a `br_table` for any run of adjacent keys [V: `switch.rs` `build_search_branches`]. Every `if` on a `Bool` is a run of two, so it is a `br_table`. The rule removes exactly that shape. It was deferred as "a second lowering of the same statement"; that cost is accepted because the measured gain is 34 of 122 instructions per byte in `wc` and 13% to 19% of run instructions in `fib`, `loop`, `mandelbrot` and `tree`.
- **Uniqueness guard on `Mut` writes.** The row copies a non-unique array in fast mode; a `MutUnboxedArray` moved to another worker is not `rc == 1`.
- **Repoint before `mem.rs`.** `mem.rs` takes positions from `layout` from its first use (G-5); the falsifying measurement is already done.

## 3. Alternatives considered and rejected

- Audits plus `twin` for the 24 rows: new audit entries and checked reads of opaque kinds; no differential check.
- A new cause with index and length passed to `eml$raise`: a second place that builds the fault.
- Cold path that raises unconditionally after the entry: relies on "the entry must fault".
- Inline multi-byte decode: a second decoder outside Verus.
- Constants without repointing: two sources.
- Calling `eml_rt_dup`/`decref` for boxed elements: saves about 58% of the added load instructions [V] but costs run instructions per element.
- A switch rule on the case count ("one or two cases"): one-case and non-adjacent switches are already compare-and-branch; the count rule would change their pins for no gain.
- Dropping the `otherwise` edge of an exhaustive two-case switch: changes what an invalid tag does.
- `--displaced` for `nbody`: it subtracts placement differences of unchanged code and is capped at 1.0%; this is added compile work (1.8%). Raising the cap would let work regressions pass as placement.
- Making `slot_ptr`/`slot_get`/`slot_put` private so only helpers can name a body position: they are the generic accessors for `Data` too.

## 4. Assumptions made, and impact if false

- A1. The two-arm rule of 「検査モード」 applies. If audit-only is required: add audit kinds and entries; the guard and slow-path design is unchanged.
- A2. The implementation's instruction counts match the prototype within 3% [I]. If false: stop, compare CLIF with 5.1; re-derive ceilings only by plan amendment.
- A3. The table's method reproduces the before/after factor of my harness [I]. If false, the two targets are recorded as missed with the measured values.

(Former A2 is now a fact: a statement's own result is not in its unwind point's `owned` list [V: `crates/eml_lir/src/unwind.rs:16`].)

## 5. Implications for implementation

### 5.1 Constraints and exact shapes

`rows::lowering` stays a function of the row alone.

`guarded_row(block, position, var, ext, guarded, args)`:
1. `if self.imports.checked { self.called_row(..); return; }`
2. `values` = atoms in the row's Reprs.
3. `Length`: `bind(var, mem::length(..))`; return. No block, no site, no unwind point.
4. `slow = self.cold_block()`; `join = create_block()`; `p = append_block_param(join, F64 if the row returns Float else I64)`.
5. Each guard: `brif failed, slow, next`; `switch_to_block(next)`.
6. Fast value in the last `next` block; `dup`/`decref` under `in_role(Role::Rc)`; `jump join(fast)`.
7. `switch_to_block(slow)`; under `in_role(Role::Call)`: `r = call_entry("eml_x_<Row>", &values)`. `var` is not bound here.
8. If `row.faults`: `site = self.site()`; `point = self.point(block, position)`; `after_unwind_point(&Point::from(point), After::Faults { site, purity })`; then `set_cold_block` on the block the builder is left in (the `hot` continuation `After::Faults` creates; the raise and cleanup blocks are already cold).
9. `jump join(r)`; `switch_to_block(join)`; `bind(var, p)`.

One site and one unwind point per statement. `called_row` is split so that steps 7 and 8 are shared.

`mem.rs` gains `enum Body { Text, Array, Unboxed }` and `length(b, obj, body)`, `load_byte(b, obj, i)`, `load_word(b, obj, body, i, ty)`, `store_word(b, obj, body, i, v)`, all with `MemFlagsData::trusted()`; offsets from `layout::slot_byte_offset` of the constants.

Switch (`lower/data.rs`, the non-constant, non-string arm): when `cases` is exactly `[c0, c1]` and `|key(c0) - key(c1)| == 1`:
- `h0 = icmp_imm eq v, key(c0)`; `brif h0, B0, n`
- in `n`: `h1 = icmp_imm eq v, key(c1)`; `brif h1, B1, otherwise`
- `v` and the constants have the scrutinee's type: `I32` for a tag (from `tag()`), `I64` for an int.
- `otherwise` is the default block or the existing cold `trap user1` block.
- Anything else goes through `Switch` as today.

No CPU-feature-dependent instruction is added.

### 5.2 Work items in dependency order

1. Switch rule; spec `docs/spec/native.md:497` and `:935`; the 4 pins. **Independent of the rest.** If this unit is cut (its pins or gate fail and the cause is not found in one revision), the stage continues with the "rows only" ceilings of 5.4, the fallback bounds of section 1, no ceilings for `fib`, `loop`, `tree`, `mandelbrot`, `upsert`, and the roadmap item stays with the measurements of 5.5.
2. `eml_heap` constants, helpers and repoint.
   - Rewrites: literal index arguments of `slot_ptr`, `slot_get`, `slot_put`, `p_word`, `p_init`, `word_at` and `slots[..]` on body objects become the constants; `8 * (cap - 1)` becomes `body_room(cap)` / `body_room_spec(cap)`; the words form `.. <= cap - 1` becomes `.. <= cap - BODY_FIRST`; `1 + i`, `i + 1`, `k + 1` as a `Raw` element position become `unboxed_slot(..)`; `n + 1`, `1 + n` as a `Raw` word count become `unboxed_words(n)`.
   - Files: `text.rs`, `heap/string.rs`, `heap/unboxed.rs`, `heap/inv.rs` (`body_wf`, `raw_wf`), `meta.rs` (`holds_body`), `heap/recover.rs:800` (a `Raw` count read [V]), `heap/ctx/{positions,bytes,unboxed}.rs`.
   - Stay: `alloc.rs` (free-list link), `foreign.rs` and `heap/mod.rs:4884` (`Foreign` [V]), `heap/ctx/strings.rs:1328` (a local buffer).
   - Exit check, in three parts with their strength stated:
     - **Proof of what the generator needs** (behaviour, both modes, in `eml_heap`'s tests): for a `String`, a `Bytes`, an unboxed array and a boxed array built through the public operations, the word at `slot_ptr(h, <LENGTH or COUNT constant>)` equals the length, and the bytes or words from `slot_ptr(h, <FIRST constant>)` equal the contents. If a constant and the heap disagree, this fails.
     - **Tripwire** (source scan in `layout.rs`, over `crate::trust::FILES`): the literal-index pattern has zero matches outside `alloc.rs`, `foreign.rs`, `layout.rs`; `cap - 1` has zero matches. It certifies only these spellings.
     - **Review**: the commit message lists every remaining `1 +`, `+ 1`, `- 1`, `slots[1]`, `skip(1)`, `subrange(1, ..)` in the files above with "position" (rewritten) or "not a position".
   - Spec 「語の位置」. Own gate.
3. `mem.rs` helpers; `abi.rs` lines; `eml_native/tests/abi.rs`.
4. `Lowering::Guarded`, `GUARDED`, dispatch, `origin.rs`, `lower/guarded.rs` with `Length` and `Byte`; `Inline::Move` for the two cell rows; spec 「行の下ろし方」 and 「検査モード」; tests. **Checkpoint 5.3.**
5. `Char`, `Index`.
6. `Get`.
7. `Set`; `heap_stores_have_three_sites` gains its fourth site.
8. `bench/run-gate.sh --run-share` (5.4) and its paragraph in `benchmarks.md`「命令の数の測り方」.
9. Measurement, cost model, deferred items, docs, Close.

### 5.3 Checkpoint after item 4

`bash bench/run.sh`, `byte_loop` run column. Base 25,850,768. Proceed at 22,200,000 or less (prototype 21,553,490); 24,050,000 if the switch unit was cut (prototype 23,349,303). Otherwise stop and compare the fast CLIF with 5.1.

### 5.4 Completion criteria

Hard:
- `cargo verus verify -p eml_heap`: 0 errors. `verusfmt --verus-only --check $(git ls-files 'crates/eml_heap/src/*.rs')`: exit 0.
- `bench/heap-gate.sh <commit before item 2>` exits 0 (each gated row's median at most +0.1%, 5 pairs).
- The behaviour test and the scan of item 2 pass.
- `cargo nextest run -p eml_jit --test integration rows::` passes with `(inline, called, par, atomic, guarded) == (47, 261, 1, 3, 24)` and 335 entries.
- `cargo test --workspace -q`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `bash nix/crate-graph.sh --check` pass.
- `bench/run-gate.sh --run-share 'nbody=6' 77a0aec2` exits 0.
- Fast path: for `byte_loop`, `bytes_loop`, `char_loop`, `words_loop`, `sieve_by_hand`, `sieve_var`, `fannkuch_by_hand`, `fannkuch_var`, `spectral_norm`, `nbody`, `cg_annotate --threshold=0` of a fast `EML_WORKERS=1 eml run` prints no `rows::sync::` function of the 24 rows [V for the prototype].
- Ceilings, `bench/run.sh` run column. The implemented shapes are the measured ones, so a value above the ceiling is a defect.

| row | base [V] | prototype [V] | ceiling | rows only: prototype [V] | rows only: ceiling |
|---|---:|---:|---:|---:|---:|
| `byte_loop` | 25,850,768 | 21,553,490 | 22,200,000 | 23,349,303 | 24,050,000 |
| `bytes_loop` | 22,472,187 | 18,166,862 | 18,720,000 | 19,969,134 | 20,570,000 |
| `char_loop` | 33,635,097 | 23,733,396 | 24,450,000 | 26,238,083 | 27,030,000 |
| `words_loop` | 20,496,688 | 13,709,793 | 14,130,000 | 16,649,019 | 17,150,000 |
| `spectral_norm` | 50,817,705 | 38,141,649 | 39,290,000 | 41,017,659 | 42,250,000 |
| `sieve_by_hand` | 10,071,740 | 5,253,039 | 5,420,000 | 6,103,093 | 6,290,000 |
| `sieve_var` | 12,354,946 | 5,870,761 | 6,050,000 | 6,811,641 | 7,020,000 |
| `fannkuch_by_hand` | 31,925,155 | 15,057,725 | 15,510,000 | 16,407,118 | 16,900,000 |
| `fannkuch_var` | 42,009,260 | 15,520,859 | 15,990,000 | 16,826,817 | 17,340,000 |
| `nbody` | 19,965,630 | 14,282,075 | 14,720,000 | 14,534,381 | 14,980,000 |
| `fib` | 12,697,155 | 10,631,576 | 10,960,000 | | |
| `loop` | 24,058,705 | 19,565,378 | 20,160,000 | | |
| `tree` | 31,530,745 | 27,439,003 | 28,270,000 | | |
| `mandelbrot` | 39,636,948 | 32,635,023 | 33,620,000 | | |
| `upsert` | 69,178,386 | 63,952,231 | 65,880,000 | | |

`--run-share`, exactly:
- Usage: `bench/run-gate.sh [--displaced '行=命令 …'] [--run-share '行=上限 …'] BASE [組の数]`; `上限` is a positive number of percent.
- Columns of the `bench/run.sh` table: 3 `命令の数 (Ir)`, 4 `ロード (Ir)`, 5 `実行の分`.
- An unnamed row is judged as today: column 3, median at most +0.5%.
- A named row is judged on two medians: column 5 at most +0.5%, and column 4 greater than 0 and at most its `上限`. Column 3 is printed, not judged.
- The script exits 2 before judging when a named row is not in the table, is also in `--displaced`, or has a column-4 median of 0 or less (a row may be named only when its load grew).
- A named row that fails either median is re-measured at 3 and then 15 pairs like any other row, and judged by the same two medians.
- Named in this stage: `nbody=6` only. Measured: load +5.08%, run share -28.5%, whole +1.79%. The `par_*` rows do not need it: whole-process `par_tabulate_float` +0.46%, `par_tabulate_int` +0.38%, `par_map` -5.5%, `par_map_unboxed` -5.9%, `par_reduce` -0.9%, `par_tree` -0.1%, `pfib` -0.2% [V].
- `benchmarks.md` rule: "a row whose load grows because a stage makes a statement lower to more code is named with `--run-share` and a load bound one point above the measured growth; the plan lists the row, the bound and the measurement."

Recorded: `bash bench/scripts.sh` against the bounds at the top; `wc` instructions per byte (122.3 now; 66.5 in the prototype; 100.3 rows only).

### 5.5 Cost model [V unless tagged] (to `docs/implementation/benchmarks.md`, refreshed at Close)

- `wc`, instructions per byte: 122.3 today; 100.3 guarded rows only; 88.5 switch rule only; 66.5 both.
- `count$let$go` today has 7 `br_table`s, one per `if`.
- A called row costs 19 instructions inside the entry for a byte or word read and 54 for ASCII `char_at`; the saving per site is larger because values live across the call are no longer spilled.
- Run instructions, both changes: the table of 5.4 (-16.6% `byte_loop` to -63.1% `fannkuch_var`; `fib` -16.3%, `loop` -18.7%, `mandelbrot` -17.7%, `tree` -13.0%, `upsert` -7.6%).
- Load instructions: `fannkuch_by_hand` +12.3%, `fannkuch_var` +5.9%, `nbody` +5.1%, `par_map` +2.9%, `sieve_by_hand` +2.4%, `sieve_var` +1.8%, `par_map_unboxed` +1.1%, `spectral_norm` +1.0%; others under 1%. About 58% of the growth is the inline `dup`/`decref` of boxed elements.
- Whole process: `nbody` +1.8%; every other measured row falls or stays under +0.5%.
- Every self tail call passes the entry safepoint [I].

### 5.6 Declined and deferred (roadmap「その後の項目」at Close)

New items:
- Hoisting length and content pointer out of self-tail loops. Revisit: the reload is 10% or more of a measured iteration.
- Bounds-check elimination. Revisit: with loop-ification.
- Inline multi-byte `char_at`. Revisit: `eml_x_StrCharAt` over 10% of a non-ASCII text row.
- `Mut` writes without the uniqueness guard. Revisit: the guard over 10% of a write loop.
- Array element read without `dup`. Revisit: element `dup`/`decref` over 10% of a row.
- `BytesSet`, `FloatOfInt` inline. Revisit: either over 5% of a row.
- Compare-and-branch for runs of three or more adjacent keys. Revisit: a row where such `br_table`s exceed 10% of run instructions.
- Compile cost of guarded sites. Revisit: a row needs a `--run-share` bound above 6, or a script's load share grows by 5% or more.
- `wc`'s remaining gap (`read_all`, the loop's remaining code): cause in 所見; item added if the roadmap has none.

Owned by `alloc-rc`, not items here: per-line allocation and RC (`logstat`, `logstat --whole`, `csv2jsonl`) and the allocation part of `grep -n`'s per-line copy. `benchmarks.md` 所見 records their causes and names that stage.

Existing items naming `native-inline`:
- Compare-and-branch fusion: pulled in for two adjacent keys, tags and ints; replaced by the "three or more" item. If the switch unit is cut, the item stays with the measurements.
- `ctx` in a register, the safepoint items, branch layout of `dup`/`decref`, `apply` forms, closure entry: left; reword "after `native-inline`" to the measurement alone. `fib` becomes about 44 instructions per call (10.63M for 242,785 calls); the Close states the safepoint's share against the item's 20%.
- Inline free of a unique box; SSE2 baseline: not triggered.
- C pointer contents by inline offset: left; reword to name `BODY_FIRST` and `UNBOXED_FIRST`.

### 5.7 Docs

- `docs/spec/native.md`: 「行の下ろし方」 (counts; the guarded contract and table; fast code calls a guarded row's entry only on its slow path); 「検査モード」 (line 974's "the same inline instructions" and the rule at 999: guarded rows take the call arm); 「巻き戻しの地点」 (a slow path that does not fail rejoins); 「出どころの表」; 「ABIの識別子」; lines 497 and 935 (a switch of two adjacent keys is two compare-and-branch pairs; other shapes as `Switch` emits them); line 685.
- `docs/spec/object-model.md`: 「語の位置」, 「バイト列と文字列」, 「配列」.
- `docs/spec/tasks.md:143,146`, `docs/spec/stdlib.md:1117`: the cell rows are inline moves.
- `docs/implementation/testing.md`「ネイティブのコードの検証」, replacing line 317's rule: "Every pin of a function that reads or writes heap objects inline through an audited access has a checked twin (`twin`). A guarded row has no audit: its tests pin the fast CLIF and the checked CLIF of a function that holds no other inline heap access, and `called_in_checked` asserts that the checked CLIF calls `eml_x_<Row>` once per guarded statement, has no `uload8` and no `store`, and loads only from `ctx`."
- `docs/implementation`: `architecture.md` (`lower/guarded.rs`), `benchmarks.md` (tables, cost model, 所見, `--run-share`), `status.md:108`.
- `docs/future`: `native.md` (lines 10, 77 to 83, 88), `roadmap.md`.
- `crates/eml_heap/CLAUDE.md` rule 4 wording.

### 5.8 Affected test groups and kind of change

| group | kind |
|---|---|
| `eml_jit` `clif.rs` pins with a two-entry `br_table`: lines 669, 2341, 2490, 3908 [V: these are all the `br_table`s in `crates/eml_jit/tests`] | expected value |
| `eml_jit` `rows::the_rows_are_partitioned` | expected value (counts, new arm) |
| `eml_jit` `clif::`/`twin` tests containing one of the 26 rows | none exist [V: scan; only two behaviour tests in `par.rs` use `Std.Array.get`] |
| `eml_jit` `origins::the_programs_cover_every_kind` | label for `Lowering::Guarded`; a program in both modes with a guarded row followed by another statement, so the join and what follows it pass the origin check |
| `eml_native` `placement::heap_stores_have_three_sites` | expected value (four sites; `mem.rs` store emitters 2 to 3) |
| `eml_native` `placement::every_inline_access_has_its_audit` | extended: the four new helpers are named only by `lower/guarded.rs`; `guarded_row` starts with the checked return; `guarded.rs` names no audit |
| `eml_native` placement, new | in `mem.rs` and `lower/`, `MemFlagsData::` occurs only as `MemFlagsData::trusted()` |
| `eml_native` `abi`, any pinned ABI text or id | expected value |
| `aot::` tests pinning imported symbols | possible expected value |
| `eml_heap` tests | additions |
| UI outputs, `RunStats` snapshots | none; any diff is a bug |
| new: fast and checked CLIF pin per shape; differential LIR tests per row; unmapped-index tests | additions |

No pass/fail change is expected.

## 6. Unresolved items, with the default

- Whether new `layout` items need a `surface.rs` entry. Default: none; the test decides.
- Why my `grep -n` baseline (2.87) differs from the table (2.2). Default: the table's method decides; the row is a guard.
- Runs of three or four adjacent keys were not measured. Default: unchanged, deferred item.
- The unmapped-index test crashes the whole `integration` binary when it fails. Default: accepted; the failure names the running test.
- Wall times with the final switch shape were not re-measured (instruction counts were). Default: the round-2 wall numbers stand; Close measures.

## 7. Additional checks

- Rebuilt `77a0aec2` with the guarded rows and the exact switch rule of 5.1; cachegrind whole and `--load-only` for 22 bench programs, including seven `par` rows; the tables of 5.4 and 5.5.
- `wc` per byte in four configurations: 122.3, 100.3, 88.5, 66.5.
- Earlier rounds: identical outputs on ten programs and `wc`; `cg_annotate --threshold=0` shows no guarded entry in the ten programs; load-only growth for all 50 `bench/*.em`; wall times against Rust, two passes within 3%.
- `Cargo.lock` at `77a0aec2`: Cranelift 0.138.1. In its `inst_predicates.rs` a load is pure for the egraph only with `readonly && notrap && can_move`. In its `switch.rs` a run of adjacent keys becomes a jump table and a single key a compare-and-branch.
- All `br_table`s in `crates/eml_jit/tests`: four, each with two entries.
- `bench/run.sh` table columns and `bench/run-gate.sh`'s use of column 3.
- Not measured: hot-path machine instruction counts per shape; `bench/scripts.sh` itself.

## 8. Conformance criteria

- **G-1** A guarded row's fast code MUST follow 5.1, and its fast path MUST equal the row's result and ownership effects whenever the guards hold. Why: bit-identity. Applies to: `lower/guarded.rs`. Check: differential LIR tests per row, both modes, in the unit that adds the row: indices -1, 0, len-1, len, `i64::MIN`, `i64::MAX`; lengths 0, 1, 1000; shared and immortal arrays; non-ASCII and continuation bytes; NaN payloads; negative `len` for `Index`.
- **G-2** Checked code of a guarded row MUST be `called_row` and MUST NOT contain an inline heap access. Why: the call arm. Check: `called_in_checked` pins; the placement rule.
- **G-3** Inline accesses MUST be emitted by `mem.rs` with `MemFlagsData::trusted()`, never `readonly` or `can_move`, and MUST NOT execute when a guard fails. Why: an access moved above its guard reads or writes out of bounds. Check:
  - the `MemFlagsData` placement rule;
  - unmapped-index run tests in fast mode, each expecting the `Index` panic: index `1 << 50` on every `Byte` and `Char` row; index `1 << 47` on every `Get` and `Set` row (scaled offset `2^50`). Bit 50 is above every user address on x86_64 and aarch64 and below the aarch64 top byte that the kernel ignores, and `8 * (1 << 47)` does not wrap. An access moved above the range guard is moved for every index, so it faults here and kills the test process, load or store alike;
  - for the `rc` guard of `Set`: a fast-mode test that sets an in-range index through one of two references and then reads the old value through the other.
- **G-4** A failure MUST go through the entry's fault and `After::Faults`; generated code MUST NOT build a fault or add a cause. Check: `CAUSE_*` unchanged; fast CLIF pin.
- **G-5** Every body position MUST come from `eml_heap::layout`, in `eml_heap` and `mem.rs`; every `eml_heap` fact `mem.rs` reads MUST be in the ABI identity. Why: one source. Check: the behaviour test of 5.2 item 2 (the proof), the scan (a tripwire), `eml_native/tests/abi.rs`.
- **G-6** A `Set` fast path MUST be guarded by the 32-bit `rc == 1` compare of `mem::load_rc` and `mem::is_one_ref`. Why: in-place writes only on unique local objects; a 64-bit compare would include `meta`. Check: CLIF pin; G-3's two-reference test; immortal array in G-1.
- **G-7** `rows::lowering` MUST depend on the row alone, and no CPU-feature-dependent instruction is added. Check: review; `bench/aot.sh`.
- **G-8** Every call in a guarded row MUST be under role `Call` or name its callee. Check: `origins::` in both modes, with the program of 5.8.
- **G-9** The stage MUST NOT add an item of 5.6; each is in the roadmap with reason and revisit condition at Close. Check: review of the Close diff.
- **G-10** UI outputs and `RunStats` snapshots MUST NOT change. Checked-mode CLIF changes only by the switch rule and the two cell rows. Check: no pending snapshot outside the groups of 5.8.
- **G-11** The switch rule MUST apply only to exactly two cases with adjacent keys, MUST keep the `otherwise` edge, and MUST compare in the scrutinee's type. Why: every other shape stays as pinned; an invalid tag still traps. Check: CLIF pins of a two-case tag switch without default (shows `I32` constants and the trap edge) and of an int switch on 0 and 1 (`I64`); a pin of a one-case switch and of two non-adjacent keys unchanged from today.
