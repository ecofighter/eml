# Typing design of `heap-refs`: `run_heap`, `Heap h`, the escape rule

Tags: [V] verified (how), [I] inferred. Base: `main` @ efcc2e99; `file:line` references are to that commit. Probes were run with a release build of the day before in a scratch directory that is not kept.

This is the revised typing design the plan `docs/plans/2026-12-17-heap-refs.md` implements. It rests on `ruling.md` (SD-1..SD-7, H-1..H-6, G-1..G-18) and `ruling-lookup.md` (F/G/H, G-15 amended, G-19..G-24). Its companion for the extern table, IR and runtime is `runtime.md`.

Precedence. Where this file and the plan differ, the plan governs. The known differences are already applied below:
- `region_new` is `Stateful`, not `Pure` (`ruling-lookup.md` §5.2).
- Check-fail tests are filed by error range under `tests/ui/check-fail/{types,names,linearity,ffi}/` with the prefix `heap_`, not in a `heap/` directory (plan 7, U4 and U6).
- The `eml_hir` last-arrow rule for `Stateful` rows uses `EffectKind::Defined` with `abstract_ops` (plan 7.0, E-1).

Unit names used below map to the plan's units: T1 = U2; T2 is part of U4 (with `runtime.md`'s R2); T3 = U6; T4 is split between U6 (first run tests) and U8.

## 1. Conclusion

### 1.1 Mechanism: a lang item and the existing call/path split; no new syntax

**HIR**
- `LangItems::run_heap: Option<FunctionId>` (hir.rs:191). It is `Some` when `Std.Heap` is loaded.
  - `def_map::lang_items` takes `&[ModuleScope]` (call site def_map.rs:265).
  - It looks up `run_heap` in the std scope named `Std.Heap`, the same way `extern_index`'s `find` does (def_map.rs:1090-1105).
- `Body::heap_sites: Vec<HeapSite>`, with `pub struct HeapSite { pub head: ExprId, pub outer_locals: Vec<LocalId>, pub outer_vars: Vec<VarId> }`.
  - `BodyLowering::call` (expr.rs:586) builds the final `Call`. If its head is `Path(Res::Item(ValueItem::Function(f)))` with `Some(f) == self.lang.run_heap`, and that head has no record yet, `call` records it.
  - The bindings come from `outer_bindings()`. This helper is factored out of `lower_var` (expr.rs:699-713) and used by both.
  - The record is keyed by the head `Path`. That node survives the flattening of `(run_heap f) x`.
  - Sort the list by `head` when the body is finished. Sites are recorded inner-first, and sorting by `head` gives source order.

**Forms**

| Accepted (applications) | Rejected (E2025) |
|---|---|
| `run_heap e` | `let f = run_heap` |
| `(run_heap) e` (paren is transparent, expr.rs:360) | `map run_heap xs` |
| `run_heap e x` | `x \|> run_heap` |
| `(run_heap e) x` | `run_heap <\| f` |
| `use run_heap` (expr.rs:872, after the scope is truncated) | sections |
| qualified heads `H.run_heap e` | `(run_heap : T) e` |
| | `:type run_heap` |

`fn f -> run_heap f` is an application, but E2024 path 3 then rejects it.

**Typing (body.rs)**
- `path()` (body.rs:702): if `res` is `Res::Item(Function(f))` with `Some(f) == program.lang.run_heap`, and `id` is no site's `head`, push E2025 and return `table.error`.
- `call()` (body.rs:769): in the arm `ExprKind::Path(res @ Res::Item(_))`, after `path(callee, …, false)`, if the callee is a site head, call `self.open_region(id, callee, site_index, args[0], ty)`.

**`open_region`** (new `crates/eml_types/src/check/heap.rs`):
1. From the instantiated `Fn { param: Fn { row: <Heap ?h | ?e>, ret: ?a }, row: R, ret: ?a }`, take `?h` as the first argument of the parameter row's only label. `debug_assert` that the row has exactly that one label.
2. `Table::fresh_region_rigid(format!("h{}", site_index + 1), lin_of(?h)) -> (Ty, RigidVar)`.
3. Unify `?h` with the rigid. `?h` is fresh, so this cannot fail.
4. Push `HeapScope { site, rigid, value: ?a, ambient: self.ambient.clone(), call: id, arg: args[0] }` to `BodyTyping::heaps`.

Everything else is ordinary:
- the argument is checked against `Unit -> <Heap h | ?e> ?a`;
- `<?e>` is included into the ambient row;
- `instantiations[head]` keeps `(run_heap, [h, ?a], [?e])`.

### 1.2 The rigid `h`
- `RigidInfo` (table/mod.rs:187) gains `region: bool`.
- There is one `RigidVar` per site. Recursion and loops re-enter the same static constant, as `L` does for `var`.
- Identity matters only up to export:
  - the escape check, the U6 labels (1.6), the `Withheld` keys and the sweep all run on the `Table`;
  - `Exporter::solved` (export.rs:46) gets `erase_regions: true`, so a region rigid exports to `types.unit()` (store.rs:730);
  - `diagnostic` and `named` export `TypeKind::Rigid(name)`.
- Why erase [V]:
  - a surviving `Rigid` trips "an instance body keeps no type variable" (instances.rs:501-516);
  - `substitute` replaces `Rigid` by name (store.rs:565-578);
  - `h` has no values, and instance heads are Haskell-98 (E1039, declarations.md:372), so neither code nor instance choice changes.
- Every diagnostic exports through `Exporter::diagnostic` (report.rs:112, 117; var.rs:309, 399; usage.rs:843; constraints.rs:221, 259; check/mod.rs:410) [V grep]. `Exporter::solved` is used only for `BodyTypes` (check/mod.rs:641). The `:type` query uses `Exporter::named` (query.rs:140) and renders before export. So no message shows `Unit` for `h`; only the typed dump (dump.rs:65-75) does.

### 1.3 One escape check for two tokens (E2019 and E2024)

**Token** (table/row.rs). Add `pub(crate) enum Token { Effect(EffectId), Rigid(RigidVar) }`. `effect_occurs*` (row.rs:346-377) become `token_occurs(token, ty)` and `token_occurs_in_row(token, row)`:
- a label matches when `token == Token::Effect(label.effect)`;
- after `resolve`, a node matches when `token == Token::Rigid(r)` and its shape is `Rigid(r)`; this test comes before `first_visit`;
- the only callers today are in var.rs [V grep].

**Core** (new `check/scope.rs`):
```rust
pub(crate) enum ScopeKey { Var(VarId), Heap(usize) }
pub(super) enum EscapePath { Value, Row(Label), Var(VarId), Local(LocalId) }
pub(super) fn escape_path(table: &Table<'_>, typing: &BodyTyping, body: &Body, token: Token,
    value: Option<Ty>, row: Option<&Row>, outer_vars: &[VarId], outer_locals: &[LocalId]) -> Option<EscapePath>
pub(super) fn release_withheld(typing: &mut BodyTyping, escaped: &FxHashSet<ScopeKey>, diagnostics: &mut Vec<Diagnostic>)
```
- The path order is today's (var.rs:373-435).
- `var::escape` builds E2019 from the result and is byte-identical.
- Inputs per scope:

  | Scope | `value` | `row` | Bindings |
  |---|---|---|---|
  | `var` | `typing.exprs[node]` | `CallRows::Handle.outer` | the `Var` lists |
  | `run_heap` site | `HeapScope.value` | `HeapScope.ambient` | the `HeapSite` lists |

**Path 2 reads only the ambient row** [V read].
- The site's `<?e>` has a non-rigid tail, so `include_row` unifies it with the ambient (row.rs:393-396).
- So `e`'s labels are the ambient's.
- Any other label carrying `h` is also an escape, because `h` is fresh.

**`Withheld` generalised to scope keys.**
- `Withheld { scopes: Vec<ScopeKey>, diagnostic }`.
- In the `MissingEffects` arm (report.rs:220-246), a missing effect counts as held back:
  - when `escaped_var(effect, range)` gives a `var` (unchanged); or
  - when the resolved callee `row` has a label of that effect whose arguments contain a region rigid of this body, and that site's argument range does not contain `range` (`escaped_region(&row, range) -> Option<usize>`).
- `var::classify` no longer releases withheld diagnostics.
- `finish_body` runs `var::classify`, then `heap::escapes`, then `scope::release_withheld` with the union of the keys that got E2019 or E2024.

**Where it runs.** `heap::escapes(program, file, body, &table, types, &mut typing, &mut diagnostics, &mut escaped)` runs in `finish_body` (check/mod.rs:588) right after `var::classify`. It reports at most one E2024 per site, and skips sites whose argument is `ExprKind::Missing`.

**Sweep (G-4)** in heap.rs:
```rust
pub(super) fn sweep<'r>(table: &Table<'_>, h: RigidVar, inside: TextRange,
    types: impl IntoIterator<Item = (TextRange, Ty)>, rows: impl IntoIterator<Item = (TextRange, &'r Row)>) -> Option<TextRange>
```
- Types: `typing.exprs` except the site's head, plus `locals`, `pats` and `vars[*].ty`.
- Rows: `calls` (call arrows and `Handle` body/outer), `arrows` and `lambdas`.
- Ranges come from `body`.
- The plan (P-8b) puts the assertion in `heap::assert_contained(table, h, inside, types, rows)`, which panics with a message containing "escaped past E2024" when `sweep` returns `Some`. `finish_body` calls it for each site except when the body has an error diagnostic (`diagnostics.iter().any(Diagnostic::is_error)`), when the site got E2024, or when the argument is `ExprKind::Missing`. Exhaustiveness warnings come after `finish_body` (check/mod.rs:258) [V], so warnings never skip it.

**Expected values.** E2019's output and the withheld-E2002 behaviour for `var` are unchanged, so there is no expected-value scope.

### 1.4 `Heap h`, `new`, `Unr` (G-2, G-6)
- `pub abstract effect Heap h where alloc : a -> Ref h a`. The public `new` wraps `alloc`, because an abstract effect's operations can be performed only inside their module (E1058, effects.md:103).
- **`new` is `Unr`** [V probe]. Operation parameters are fixed `Unr` (check/mod.rs:812-831). A user op `mk : a -> Option a` gave E3001 for a `FileIn` argument. So `alloc`'s `a ≤ Unr` flows into `new`'s scheme.
- **`get`/`set`/`swap`** are externs whose types put `a` only inside the handle type `Ref h a`. That position is skipped today (check/mod.rs:787-790, 892).
  - Change the `handle` predicate to `ty.row().params > 0 && !ty.row().kind_follows_params && ty.row().address.is_none()`.
  - Text for declarations.md:127: an address type's rows read and write the value at the address.
  - No existing type has both parameters and an address [V lib.rs:292].
  - The predicate also fixes `h` for `get`/`set`/`swap`; `h` has no values, so that is harmless. `new` is fixed through `alloc`, not through the extern rule.
- `Ref` keeps `kind_follows_params: false` (`runtime.md` §1.1). That makes it `Unr` for every `a`, and both parameters invariant (declarations.md:127).
- The G-6 tests use `forall a` wrappers (`keep`, `read`, `write`, `exchange`), each applied at `FileIn`. The error then comes only from the wrapper's scheme, which shows that the row (or `alloc`) fixes `a`.

### 1.5 σ ≤ Once (G-7)
Derived by the carry rule; nothing new is added [V probe]. A user copy of the handler with a `Lin` state gave:
- E3006 for a concrete `multi` label;
- E3006 through a row-polymorphic function ("through this use of `run_h`").

The scheme keeps `carry(Lin, <e>)` (carry.rs:229-243, types.md:140-141).

### 1.6 Nested regions (G-5) and routing
- **Direct use.** `get r1` inside an inner region pairs `Heap h1` with the innermost `Heap h2`. That gives the existing E2001 "`get` performs `Heap h1`, but the row allows `Heap h2`" (report.rs:257-271).
- **Passing an outer `Ref` as the argument** (`run_heap (go r1)` inside another region, where `go : Ref h Int -> Unit -> <Heap h | e> Int` is top-level) is E2001 at the argument, because `h1` and `h2` do not unify. Accepting it would make the inner `h` equal the outer one.
- **Labels for the nested-region diagnostic ("U6").** `region_labels(&self, diagnostic, tys) -> Diagnostic` adds a secondary label at each site's head for every region rigid in the shown types or labels: "`h2` is the region of this `run_heap`". If there is at least one, it also adds the note "a `Ref` of one `run_heap` cannot be used directly inside another". It is applied in the `EffectArgs` arm and in `mismatch()` (report.rs:588), and is a no-op without region rigids.
- **Routing through a rigid tail** works unchanged. Example helper:
  ```
  skip : (Unit -> <e> a) -> <Heap h | e> a
  skip cb = cb ()
  ```
  - Inside the inner region, `skip (fn () -> set r1 (get r1 + 1); new 5)` is accepted. `cb`'s call inside `skip` gets mask `(Heap, 0, 1)`, so `alloc` reaches the outer handler.
  - **Rule for an unconstrained `?h`.** In `skip (fn () -> new 5)`, `new`'s `Heap ?h` stays in the lambda's row `e`. `skip`'s call row `<Heap ?hs, Heap ?h | ρ>` pairs `?hs` with `h2`, and `Heap ?h` flows into the inner run_heap's `?e`. When the inclusions are solved, that `?e` pairs with the outer `Heap h1`, so `?h = h1`. This is the handler the mask routes to [I from types.md:145-147].
  - An inner region may return an outer `Ref`.

### 1.7 `h` in instance names and dumps
- `h` is erased to `Unit`, giving names such as `run_heap@[Unit, Int]<e>` and `helper@[Unit]`.
- Sites, bodies and REPL inputs share instances, so lir.md 「追記」 holds.
- The typed dump (`dump.rs`) and LIR dumps show `Ref Unit Int`; diagnostics show `h1`.

### 1.8 `std/Heap.em` and the tie tests

Comments are English drafts to translate (CLAUDE.md). The file lands in two commits:
- U4 adds everything except `run_heap` and `new`;
- U6 adds `run_heap` and `new`.

```
-- Cells in a region that ends with its run_heap (docs/spec/stdlib.md 「`Std.Heap`」). The application rule of
-- run_heap is in docs/spec/types.md 「`run_heap`の適用」. The region, the raw operation and the externs are the ABI with
-- the runtime; change their shapes together with it.

-- The address of one slot of a region. `Unr` whatever `a` is; every row that reads it fixes `a` to `Unr`.
pub extern data Ref h a

-- The region: the `Lin` state of run_heap's handler. Dropping it releases every cell and every stored value.
extern data Region

-- The raw operation. Only this module performs it (in `new`) and handles it (in `run_heap`).
pub abstract effect Heap h where
  alloc : a -> Ref h a

-- Runs `body` with a new region. Every cell ends when run_heap returns or aborts, or when a continuation that holds
-- the region is dropped; all three release the region the same way. Only an application counts:
-- `run_heap (fn () -> ...)` or `use run_heap`.
pub run_heap : (Unit -> <Heap h | e> a) -> <e> a
run_heap body =
  handle body () from region_new () with
    | fn alloc x region -> region_alloc region x
    | return v region ->
      drop region
      v

-- A new cell holding `x`, in the region of the innermost `Heap`.
pub new : a -> <Heap h> Ref h a
new x = alloc x

-- The value of the cell. The cell keeps its own reference.
pub extern get : Ref h a -> <Heap h> a
-- Replaces the value of the cell and releases the old one.
pub extern set : Ref h a -> a -> <Heap h> Unit
-- Puts `x` in the cell and returns the old value without copying it. The in-place update is
-- `let v = swap r hole in set r (f v)`.
pub extern swap : Ref h a -> a -> <Heap h> a

-- Two `Ref`s are equal when they are the same cell.
instance Eq (Ref h a) where
  extern (==)

extern region_new : Unit -> Region
extern region_alloc : Region -> a -> (Ref h a, Region)
```

**Release.** The region is released by `drop region`. Typing can express it: `drop x` counts as the one use of a `Lin` value (linearity.md:9-13), and std already does this (Http.em:254). There is no `region_free` row.

**Rows** (`runtime.md` §1.1).
- `Ref`: `params: 2`, `Unr`, `kind_follows_params: false`, `address: { made_by: [region_alloc], used_by: [get, set, swap, Eq Ref.==] }`.
- `Region`: `Lin`.
- `region_new`, `region_alloc`, `get`, `set`, `swap`: `Stateful`, `faults: false`.
- `==`: `Pure`.
- `region_alloc` borrows the region, `with_args: [0]`, and returns `(Ref, Region)`.
- Value arguments are consumed and never held.

**A saturated `<Heap h>` extern call gets no mask and no yield** [V read]:
- `include_row` returns an empty mask for a closed callee tail before it reaches the rigid branch (row.rs:397-409);
- `Callee::Extern` goes straight to `extern_call` and ignores the arrow's yield bit (translate/expr.rs:603-613);
- an extern used as a value is a wrapper with `yields = false` (program.rs:688-693, core-ir.md:319). That is the same as an `IO` extern passed to a callback whose row may yield.

The plan's U6 test (a top-level `f : Ref h Int -> <Heap h> Int; f r = get r` in `crates/eml_core_ir/tests/instances.rs`) exercises the translate `debug_assert`.

**Tie tests these rows change.** The exact list is the plan's 7.0 (E-1). All are expected-value changes (rules widened to admit the new rows; no existing row moves) in U4. No pass/fail change.

### 1.9 Diagnostics (English drafts)

**E2024 `REGION_ESCAPES`**
- Message: "a value of the region `{h}` can escape its `run_heap`".
- Note: "each call of `run_heap` makes a new region; a `Ref` or a function that uses `Heap {h}` must not outlive it".
- Path 1, primary at the call: "the value of `run_heap` has type `{a}`, which mentions `{h}`".
- Path 2, primary at the call: "the effect `{label}` outside `run_heap` can carry a value that mentions `{h}`".
- Path 3, primary at the binding: "`{x}` is bound outside `run_heap`, and its type `{t}` mentions `{h}`". Secondary at the call: "the region `{h}` of this `run_heap`".
- When `args[0]` is `Path(Res::Local(x))` for the same `x`, add the help "write the function as a lambda in the argument, or as a top-level function with a signature".

**E2025 `RUN_HEAP_UNAPPLIED`**
- Message: "`run_heap` must be applied to its argument".
- Label: "`run_heap` is used here as a value".
- Note: "each application of `run_heap` makes a new region; as a value it could run two regions under one type".
- Help: "apply it directly, as in `run_heap (fn () -> ...)`, or write `use run_heap` before the rest of the block".

**Nested regions.** E2001 plus the 1.6 labels and note.

E2020 stays unused (diagnostics.md:168).

### 1.10 Spec sections
Each section lands in the unit that implements it (the plan's per-unit docs lists govern).

| Section | Change | Unit |
|---|---|---|
| declarations.md:127 | address-type exception | U4 |
| types.md, new 「`run_heap`の適用」 after 「範囲の外へ出る閉包」 | text in §5 T3 | U6 |
| types.md 「範囲の外へ出る閉包」 | one sentence: the check is shared with token `h`, and held-back E2002 covers both | U6 |
| effects.md 「抽象エフェクト」 | `Heap` is abstract; its only handler is `run_heap` | U6 |
| diagnostics.md | E2024, E2025 rows | U6 |
| docs/implementation/diagnostics.md | wording rows, as for E2019 at line 80 | U6 |
| stdlib.md 「`Std.Heap`」 | declarations and meanings in U4; `run_heap`, `new`, example and costs in U6 | U4, U6 |
| modules.md 「標準ライブラリ」 | std list | U4 |
| core-ir.md:352-355 | `h` is exported as `Unit` | U6 |
| architecture.md:263 | `LangItems` includes `run_heap`; `eml_types` internals list `check/scope.rs` (U2) and `check/heap.rs` (U6) | U2, U6 |

## 2. Rationale
- **No new syntax.** There is no rank-2 syntax, and `forall` is reserved (lexical.md:40). The existing head/bare split in typing (body.rs:408, 769-796) and HIR's flattening and paren transparency (expr.rs:360, 586-606) deliver every application form to one `Call` [V read].
- **Path 3 is enough for locals.** Locals and lambdas are monomorphic and signatures cannot name a site's `h` (types.md:128-131). So path 3 with the HIR record catches local wrappers, eta forms and recursive locals. A rank-1 top-level wrapper fails E2001.
- **The `Token` is the minimal generalisation.** The walk differs only at the leaf, which is what ruling SD-5 asks for.
- **Probes confirmed** that G-7 and `new`'s `Unr` need nothing new. The extern handle exemption needs the one predicate change.

## 3. Alternatives rejected
- **`ExprKind::RunHeap`.** It would change scc.rs, diverge.rs, eval.rs and translate to no benefit.
- **Rewriting `|>`/`<|` in HIR.** It would add identity rules for two Prelude functions with no usage (see 6).
- **E2025 in HIR.** Bare paths are known only after lowering, and orphaned nodes are a risk; typing walks the live tree.
- **A named per-site `Rigid` or a new `TypeKind`.** See 1.2.
- **Wrapping `get`/`set`/`swap` over row-less externs.** It adds an instance per type per operation, and `Stateful` settles the row model.
- **A `region_free` row.** It would be a second release path.

## 4. Assumptions (all checked by reading except A2)
- **A1** [V read]: a non-`pub` `extern data` in std loads.
  - `extern_index`'s `find` does not filter by visibility (def_map.rs:1090-1105).
  - Display names treat private std types as `Hidden` (def_map.rs:1158).
  - Non-`pub` extern functions exist in std (Prelude.em:165, 438).
  - Fallback: `pub extern data Region` is harmless.
- **A2** [I]: no pass reorders a `Stateful` row with a handler `perform`. This is the G-12 claim written in lir.md 「縮約」.
- **A3** [V read row.rs:393-396]: `<?e>` is unified with the ambient, so path 2 reading the ambient is complete.
- **A4** [V read ops.rs:279-285]: no operator lowering produces a `run_heap` head.
- **A5** [I, strong]: `Repl::type_of` builds a new `Session` per input (repl.rs:189-214), and `Session` keeps no intermediate results, so the `def_map` (and `LangItems`) is rebuilt for every input.
- **A6** [V store.rs:292, 730]: `TypeStore::unit()` is the interned `Unit`.

## 5. Units (the plan's §7 is authoritative for files, tests and commands)

**T1 (U2): one escape check for two tokens (mechanical).**
- Files:
  - table/row.rs (`Token`, `token_occurs*`);
  - new check/scope.rs (`escape_path`, `ScopeKey`, `release_withheld`);
  - check/var.rs (`escape` on the core; `Withheld` keyed by `ScopeKey::Var`; releasing moves to `finish_body`);
  - check/body.rs (`Withheld` type);
  - check/report.rs (the `MissingEffects` partition builds `ScopeKey::Var`);
  - check/mod.rs;
  - crates/eml_hir/src/lower/expr.rs (`outer_bindings()`);
  - architecture.md (`eml_types` internals).
- Tests:
  - table/tests.rs unit test: `token_occurs` finds a rigid inside a label argument and inside a function type, and nothing else;
  - var.rs's two unit tests are adapted to `ScopeKey` (mechanical);
  - every E2019 UI test (`tests/ui/check-fail/types/escape_*.em`, `task_captures_var.em`) is unchanged.

**T2 (in U4): `Unr` on address types (G-6 for `get`/`set`/`swap`).**
- Files: check/mod.rs (the predicate at line 787); declarations.md:127.
- Tests:
  - `tests/ui/check-fail/linearity/heap_unr_rows.em`. Wrappers `read : Ref h a -> <Heap h> a; read r = get r`, plus `write` (set) and `exchange` (swap). Each is used inside a function whose signature has `Ref h FileIn` (and `FileIn` for the value): three E3001-family errors at the wrapper uses.
  - `crates/eml_types/tests/heap.rs` (new, declared in tests/main.rs): `handle_types_still_hold_linear_values`, where `f : Chan FileIn -> <IO> Unit; f c = Chan.close c` checks clean.

**T3 (U6): the application rule.** Covers G-1, G-2, G-3, G-4, G-5 (check-fail), G-6 for `new` and G-7 (check-fail).
- **Step 0**, before code: confirm A1 and A5 by loading U4's `std/Heap.em` with `eml check` and with `:type Heap.get` in `eml repl`.
- **Files:**
  - `std/Heap.em` (`run_heap`, `new`);
  - eml_hir `hir.rs`, `def_map.rs`, `lower/expr.rs`, `lower/mod.rs`;
  - eml_types `lib.rs` (codes);
  - `table/mod.rs` (`RigidInfo.region`, `fresh_region_rigid`);
  - `table/export.rs` (erasure);
  - `check/body.rs` (E2025, `open_region` call, `heaps`);
  - new `check/heap.rs` (`open_region`, `escapes`, `escaped_region`, `sweep`, `assert_contained`);
  - `check/report.rs` (`ScopeKey::Heap` in the partition, `region_labels`);
  - `check/mod.rs` (order in `finish_body`).
- **Check-fail tests:**

  | Criterion | Files |
  |---|---|
  | G-1, E2025 | `types/heap_bare_value.em`; `types/heap_map_argument.em`; `types/heap_pipelines.em` (two errors); `types/heap_section.em`; `types/heap_qualified_value.em` (`import Std.Heap as H` then `let f = H.run_heap`, and `import Heap (run_heap)` then `let g = run_heap`) |
  | G-3 path 1 | `types/heap_escape_ref.em`; `types/heap_escape_closure.em` (with a call of the escaped closure outside, to show the held-back E2002); `types/heap_escape_partial.em` |
  | G-3 path 2 | `types/heap_escape_through_state.em` |
  | G-3 path 3 | `types/heap_escape_through_var.em`; `types/heap_escape_through_chan.em`; `types/heap_local_function_argument.em` (with help); `types/heap_local_recursion.em` (`let go n prev = run_heap (fn () -> let r = new n in if n == 0 then get prev else go (n - 1) r)`); `types/heap_eta.em` |
  | G-3 (partial over an outer `Ref`) | `types/heap_partial_over_outer_ref.em` (`run_heap (go r1)` inside another region, E2001 with the 1.6 labels) |
  | G-1 | `types/heap_rank1_wrapper.em` (E2001) |
  | G-2, E1058 | `names/heap_handle_alloc.em`; `names/heap_perform_alloc.em` |
  | G-5 | `types/heap_nested_direct.em` |
  | G-6 | `linearity/heap_unr_new.em` (`keep : a -> <Heap h> Ref h a; keep x = new x`, used at `FileIn`) |
  | G-7, E3006 | `linearity/heap_multi_label.em`; `linearity/heap_multi_row.em` |

- **`crates/eml_types/tests/heap.rs`**:
  - These check clean: `run_heap (fn () -> …)`, `(run_heap) f`, `run_heap f` with a top-level `f`, `use run_heap`, `run_heap f 1`, nested regions through `skip` (including `skip (fn () -> new 5)` with no typed use), an inner region returning an outer `Ref`, and two sibling sites.
  - `use run_heap` at the end of a block gives only E1024. It is lowered as `call(callee, [Missing])` (expr.rs:851), so a site is recorded; `open_region` runs normally and `Missing` checks to `Error`; `escapes` and the sweep skip the site.
  - A mismatch message shows `h1` and `h2` in source order.
- **`crates/eml_hir/tests/externs.rs`**:
  - `heap_is_not_an_extern_effect` (U4);
  - `std_heap_exports` (U4 list; U6 adds `new` and `run_heap`: pub values `get, new, run_heap, set, swap`; type `Ref`; effect `Heap`).
- **heap.rs `#[cfg(test)]` (G-4):** with a region rigid, `sweep` finds `(h, Int)` outside the range and returns `None` inside it; `assert_contained` panics on a hand-built typing (`#[should_panic(expected = "escaped past E2024")]`).
- **`crates/eml_core_ir/tests/instances.rs`:** two functions using `helper : Ref h Int -> <Heap h | e> Int` give one `helper@[Unit]`, and `run_heap@[Unit, Int]` is named.
- **REPL `crates/eml_cli/tests/repl/heap/type.repl`:** `> import Heap`, `> :type run_heap` (E2025), `> :type run_heap (fn () -> Heap.get (Heap.new 1))` (`Int`).
- **Spec:** the U6 rows of 1.10. Draft of 「`run_heap`の適用」:

  > `Std.Heap.run_heap` is the one function the checker knows by identity (`LangItems`). Its declared type `(Unit -> <Heap h | e> a) -> <e> a` is rank-1, so it is legal only as the head of an application: a call whose head, after parentheses and nested applications, is a path to `run_heap` (`run_heap e`, `(run_heap) e`, `run_heap e x`, `use run_heap`). Any other occurrence is E2025, including an argument of `|>` or `<|`, a section and `:type run_heap`. At each application the checker fixes `h` to a fresh rigid constant of that site, shown `h1`, `h2`, … in the order of the sites in the body. Recursion and loops re-enter a site with the same constant, as with a `var`'s `L`. Right after the variables are classified, E2024 is reported if `h` occurs in the application's value type `a`, in the row at the application's place (inside label arguments), or in the type of a local or `var` visible at the site. These are the three paths of 「範囲の外へ出る閉包」 with `h` as the token. An E2002 at a call outside the argument whose missing label carries `h` is held back as for `L`. A top-level function quantified over `h` may be the argument. The handler's state is `Lin`, so the carry rule leaves `carry(Lin, <e>)` in the scheme, and a `multi` operation performed inside and handled outside is E3006. A `Ref` of an outer `run_heap` used directly inside an inner one, or passed as part of the argument, fails the pairing of labels (E2001), and the diagnostic names the sites. Through a function whose row has a rigid tail, `mask` routes `new` to the outer region, and the pairing gives the result that region's `h`. Debug builds then check that nothing outside the argument mentions `h`. Exporting the body's types replaces `h` by `Unit`; `h` has no values and no instance head can name it.

**T4 (U6 and U8): run tests** in `tests/ui/run/heap/`:

| Criterion | File | Unit |
|---|---|---|
| G-1 | `application_forms.em` | U6 |
| G-3 | `top_level_argument.em` | U6 |
| G-5 | `outer_through_mask.em`: a typed outer use plus `new` through `skip`; reads the outer cell after the inner region ended | U8 |
| G-7 | `multi_inside.em`: a `multi` handler inside, resumed twice, sees one cell (`[1, 2]`); the plan adds a case that stores the `multi` continuation in a `Ref` of the same region | U8 |

## 6. Points settled in review (do not relitigate)
- **`|>` and `<|` are not applications.** `<|` is used nowhere in std/, tests/ui or bench (grep: only its definition, Prelude.em:6 and 330), while `(fn () ->` at the end of a line occurs 167 times and `use f` blocks are common. `run_heap (fn () -> …)` works in the middle of an expression; `use run_heap` covers the block tail. Special-casing `<|`/`|>` would add a second identity rule for two Prelude functions. The E2025 help names both forms.
- **No other route to `run_heap`.** The language has no renaming imports and no re-exports: `import_name` has no `as` (grammar.md), and modules.md has no re-export. Every route reaches the same `FunctionId` through `path()`.
- **`Eq (Ref h a)` stays.** `Std.Heap.Eq Ref.==` is in `used_by`, so the verifier rejects it in yield windows (verify.rs:608-632), the same rule that keeps dummy `Counter`s out. Stale comparisons are impossible: (1) two `Ref`s of different regions cannot be compared, because `h1` and `h2` do not unify; (2) a closure capturing `Ref`s can escape only with an `h`-free type, so it can compare only its own captured words, and their equality does not change after the region ends. This argument is on the pre-Close strong-advisor review list (plan C-F).
- **The sweep's skip conditions** are exactly: an error diagnostic in the body, E2024 at the site, or a `Missing` argument (plan P-8b).
- **No new safety decisions.** Erasure happens after every type-based check, and ruling §4 allows it (`ruling-lookup.md` §5.3 keeps it on the C-F list).

## 7. Unresolved items, with defaults
1. Display names: `h<n>` per body, in head order.
2. `|>`/`<|`: not applications (6).

## 8. Facts read

| Fact | Source |
|---|---|
| A closed callee tail gives an empty mask | row.rs:393-409 |
| Extern calls bypass masks and yields | translate/expr.rs:603-613 |
| The extern value wrapper is `yields = false` | program.rs:688-693 |
| Every diagnostic uses `Exporter::diagnostic`; `solved` only at check/mod.rs:641 | grep |
| Exhaustiveness warnings come after `finish_body` | check/mod.rs:258 |
| `Diagnostic::is_error` exists | eml_diagnostics lib.rs:149 |
| `use` at the end of a block gives `Missing` | expr.rs:838-852 |
| No renaming imports or re-exports | grammar.md `import_name`; modules.md grep |
| `<\|` is unused outside its definition; `(fn () ->` 167 times | grep std/, tests/ui, bench |
| No existing test covers `Chan`/`Task` of `Lin` | grep |
| `drop` of a `Lin` value | linearity.md:9-13, Http.em:254 |
| The `eml_hir` last-arrow tie test | crates/eml_hir/tests/externs.rs:113-176 |
| Probe: operation parameters are `Unr` (E3001) | probe |
| Probe: E3006 both directly and through a row variable; the same handler shape runs | probe |
