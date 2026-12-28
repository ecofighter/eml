# Effect rows: one shared representation

Design of units 1 to 5 and of the row part of unit 10. Work, commands and order: `units.md`. Test changes: `tests.md`. Line numbers are those of commit 2ef9f1251. "Ir" is executed instructions; "M" is a million. "inc" is `(c - b) / (b - a)` over three doubled sizes: about 2 is linear, about 4 is quadratic.

## 1. What changes

- A row is one generic type, `EffectRow<A, T>`: a shared set of effects, the type arguments of its labels in one flat shared slice, and a tail. The inference table, `Shape` and `TypeStore` use three instantiations. `ShapeRow` and `RowType` stop being separate definitions; `AmbientRow` and `CalleeRow` go.
- `EffectSet` is an immutable, hash-consed, canonical **multiset** of effects: a big-endian Patricia trie over a 32-bit rank. There is one notion of identity, **the node** (`Arc::ptr_eq`). `Eq`, `minus` and every memo use it.
- Labels have a canonical order: declared name of the effect, formal name of its module, order of declaration. Labels of one effect keep their order, innermost first. `MaskItem`s come in the same order. The order is final after unit 3.
- The language keeps its meaning, with one agreed exception: the type arguments of labels are matched in canonical order, so a few programs change between accepted and E2001 (section 7, types.md 161).

## 2. Cost

n = distinct effects of a row, k = type arguments held by its labels (0 for plain rows).

| Operation | How | Cost |
|---|---|---|
| create from a written list | `Context::written`, remembered by the list's address | O(n log n) once per written list; O(k) per use |
| one label in front (`handle`, `var`) | `concat(row([label]), outer)` | O(log n) nodes; the arguments are shared if one side has none, else a copy of k arguments |
| resolve a tail | resolved row cached per variable (`RowVarInfo::end`) | O(1) amortised; plus O(k) only if both sides of a link have arguments |
| unify, include a callee | `minus`, tails, then argument pairs | O(1) for the same set, else the parts where the tries differ, remembered; plus O(k) |
| mask | `ambient - callee`, remembered by the two sets | as above |
| instantiate, substitute, export | `EffectRow::map` | O(1), plus O(k) |
| level walk, cycle pass | arguments, tail, and only the `var` leaves | O(1), plus O(k) and the number of `var` effects |
| multiplicity, `row_yield`, repeat limit | summary of the root | O(1) |
| display | canonical walk | O(shown) |
| name hash, from unit 10 | hash of the set, remembered per set (`masks.md` section 7) | O(n) once per distinct set, O(k) per type node |
| name hash, before unit 10 | canonical walk, as today | O(n) once per type node |

## 3. Types and signatures

`crates/eml_types/src/effects.rs` (new):

```rust
pub(crate) const KEY_BITS: u32 = u32::BITS;   // bounds the trie, plus, minus and the drop glue
pub(crate) struct EffectFacts {
    pub key: u32,             // rank in the canonical order
    pub arity: u32,           // number of type arguments
    pub external: bool,       // an extern effect: at most once in a set
    pub scoped: bool,         // the effect of a `var` site
    pub multiplicity: Multiplicity,
}

pub struct EffectSet(Option<Arc<Node>>);      // Clone, Default (empty); Eq = Arc::ptr_eq; Hash = the node's id
struct Node {
    id: u32,
    labels: u32,              // with repeats
    effects: u32,             // distinct
    args: u32,                // type arguments of all labels
    repeat: u32,              // largest count of one effect
    multiplicity: Multiplicity, yields: bool, scoped: bool,
    kind: Kind,
}
enum Kind { Leaf(Leaf), Branch { prefix: u32, width: u32, zero: EffectSet, one: EffectSet } }
pub(crate) struct Leaf { effect: EffectId, count: u32, facts: EffectFacts }

impl EffectSet {
    pub fn is_empty(&self) -> bool;
    pub fn len(&self) -> usize;                                          // labels, with repeats
    pub fn iter(&self) -> impl ExactSizeIterator<Item = EffectId>;       // distinct, canonical order
    pub fn counts(&self) -> impl Iterator<Item = (EffectId, u32)>;       // distinct with counts, canonical order (unit 10)
    pub(crate) fn distinct(&self) -> usize;                              // this and the next four are O(1)
    pub(crate) fn args(&self) -> usize;
    pub(crate) fn repeat(&self) -> usize;
    pub(crate) fn multiplicity(&self) -> Multiplicity;                   // Never for the empty set
    pub(crate) fn may_yield(&self) -> bool;
    pub(crate) fn count(&self, key: u32) -> u32;
    pub(crate) fn find(&self, key: u32) -> (u32, usize);                 // count, and start (or insertion point) of its arguments
    pub(crate) fn leaves(&self) -> impl Iterator<Item = Leaf>;           // canonical order
    pub(crate) fn parametric(&self) -> impl Iterator<Item = Leaf>;       // these three skip subtrees by summary
    pub(crate) fn scoped(&self) -> impl Iterator<Item = Leaf>;
    pub(crate) fn multi(&self) -> impl Iterator<Item = Leaf>;
}

pub(crate) enum Cut { Count, All }            // remove as many labels as the other set has, or all of its effects
pub(crate) struct EffectSets {                // the interner; the memos `sums` and `differences` hold the sets themselves
    next: u32,
    leaves: FxHashMap<(u32, u32), EffectSet>,                 // (rank, count): the content of a leaf
    branches: FxHashMap<(EffectSet, EffectSet), EffectSet>,
    sums: FxHashMap<(EffectSet, EffectSet), EffectSet>,
    differences: FxHashMap<(EffectSet, EffectSet, Cut), EffectSet>,
}
impl EffectSets {
    pub fn single(&mut self, effect: EffectId, facts: EffectFacts, count: u32) -> EffectSet;
    pub fn plus(&mut self, a: &EffectSet, b: &EffectSet) -> EffectSet;
    pub fn minus(&mut self, a: &EffectSet, b: &EffectSet, cut: Cut) -> EffectSet;
    pub fn collect(&mut self, effects: impl IntoIterator<Item = (EffectId, EffectFacts)>) -> EffectSet;
}

pub struct EffectRow<A, T> { effects: EffectSet, args: Arc<[A]>, pub tail: T } // `effects` and `args` are private
pub(crate) fn share<A>(args: Vec<A>) -> Arc<[A]>;                               // an empty list takes `Arc::default()`
impl<A, T> EffectRow<A, T> {
    pub(crate) fn new(effects: EffectSet, args: Arc<[A]>, tail: T) -> Self;     // the only constructor outside effects.rs
    pub(crate) fn shared_args(&self) -> Arc<[A]>;
    pub fn effects(&self) -> &EffectSet;
    pub fn args(&self) -> &[A];
    pub fn label(&self, index: usize) -> Option<(EffectId, &[A])>;
    pub fn labels(&self) -> impl Iterator<Item = (EffectId, &[A])>;
    pub(crate) fn parametric(&self) -> impl Iterator<Item = (EffectId, &[A])>; // only labels with type arguments
    pub fn map<B, U>(&self, arg: impl FnMut(&A) -> B, tail: U) -> EffectRow<B, U>;
    pub fn with_tail<U>(self, tail: U) -> EffectRow<A, U>;
}
```

Instantiations:

```rust
type Row = EffectRow<Ty, Tail>;  type Labels = EffectRow<Ty, ()>;       // table
type ShapeRow = EffectRow<ShapeId, ShapeTail>;                          // shape
pub type RowType = EffectRow<TypeId, Option<RowTail>>;                  // store
TypeKind::Fn { param, lin, row: RowType, ret }                          // the field `row` comes in unit 1
```

`crates/eml_types/src/context.rs`:

```rust
pub effects: ItemMap<EffectDef, EffectFacts>,                 // unit 2: only `external` and `multiplicity`, and `may_yield()`
sets: RefCell<EffectSets>,                                    // unit 3
written: RefCell<FxHashMap<ByAddress, Rc<Written>>>,          // unit 5; ByAddress(Arc<[EffectId]>): Eq = Arc::ptr_eq, Hash = the address
pub struct Written { pub effects: EffectSet, pub places: Box<[u32]> }
//   places[i]: position, in the flat list of written arguments, of the i-th argument in canonical order
impl Context {
    pub fn collect(&self, effects: impl IntoIterator<Item = EffectId>) -> EffectSet;
    pub fn plus(&self, a: &EffectSet, b: &EffectSet) -> EffectSet;
    pub fn minus(&self, a: &EffectSet, b: &EffectSet) -> EffectSet;     // Cut::Count
    pub fn without(&self, a: &EffectSet, b: &EffectSet) -> EffectSet;   // Cut::All
    pub fn contains(&self, set: &EffectSet, effect: EffectId) -> bool;
    pub fn written(&self, effects: &Arc<[EffectId]>) -> Rc<Written>;    // unit 5
}
```

`crates/eml_types/src/table/`:

```rust
pub fn row(&self, labels: Vec<Label>, tail: Tail) -> Row;
pub fn with_label(&self, label: Label, outer: &Row) -> Row;
pub fn concat<T, U: Copy>(&self, front: &EffectRow<Ty, T>, back: &EffectRow<Ty, U>) -> EffectRow<Ty, U>;
pub fn missing_from(&self, a: &Row, b: &Row) -> Labels;
fn pairs(&self, a: &Row, b: &Row) -> Vec<(Label, Label)>;
// RowVarInfo: `skip` becomes `end: RefCell<Option<Row>>`, cleared in `forget_memos`
// MaskTable gains `known: FxHashMap<(EffectSet, EffectSet), Option<MaskIdx>>`   (callee, ambient)
```

`crates/eml_hir/src/hir.rs`, unit 5; `EffectRef` goes:

```rust
pub struct WrittenLabels { pub effects: Arc<[EffectId]>, pub args: Vec<TypeRefId> }   // args flat, as written
impl WrittenLabels { pub fn iter<'a>(&'a self, program: &'a Program) -> impl Iterator<Item = (EffectId, &'a [TypeRefId])>; }
pub enum RowRef { Omitted, Closed { labels: WrittenLabels, range }, Open { labels: WrittenLabels, tail, range }, Error }
```

## 4. Algorithms

**Ranks.** `Context::new` sorts all effects by (`EffectDef::name`, formal module name, index in the module), each compared as bytes, and numbers them from 0. It asserts, in every build, that the order is strict and that a built-in extern effect has arity 0. An extern effect that a user writes with parameters is an error (E1033, E0011) and counts as an ordinary effect in the type checker, so such a program may also show an E2002.

**Trie.** A node covers a range of keys: `prefix` with the low `width` bits cleared. A leaf has width 0. A branch has width 1 to `KEY_BITS` and splits on bit `width - 1`: `zero` holds the keys with that bit clear, `one` the others. Both children are non-empty and narrower. `above(key, width)` clears the low `width` bits, and must give 0 for `width == 32`.

- `branch(prefix, width, zero, one)`: if one side is empty, return the other side. Else assert, in every build, `width <= KEY_BITS` and that both children are narrower; then look up `(zero, one)` in `branches`, or make the node.
- `join(a, b)` for two ranges that do not overlap: `width = 32 - (prefix_a ^ prefix_b).leading_zeros()`, `prefix = above(prefix_a, width)`, the smaller prefix goes to `zero`.
- `single`: an extern effect has its count clamped to 1. Count 0 is the empty set.

**`plus(a, b)`.** If one is empty, the other. Look up `sums` with the pair ordered by node id. Else, with (p, m) and (q, n) the prefix and width of a and b:

| Case | Result |
|---|---|
| two leaves, p = q | `single` with the checked sum of the counts |
| two branches, (p, m) = (q, n) | `branch(p, m, plus(zero, zero), plus(one, one))` |
| a is a branch, m > n, `above(q, m) == p` | b goes into the side of a that bit `m - 1` of q names; the other side is shared |
| the same with a and b exchanged | the same |
| otherwise | `join(a, b)` |

**`minus(a, b, cut)`.** If one is empty, a. If `a == b`, the empty set. Look up `differences`. Else:

| Case | Result |
|---|---|
| two leaves, p = q | `Cut::Count`: `single` with the saturating difference of the counts. `Cut::All`: the empty set |
| two branches, same (p, m) | `branch(p, m, minus(zero, zero), minus(one, one))` |
| a is a branch, m > n, `above(q, m) == p` | b is taken from one side of a; the other side is shared |
| b is a branch, n > m, `above(p, n) == q` | `minus(a, the side of b that holds p, cut)` |
| otherwise | a |

Both remember their result. The recursion is bounded by `KEY_BITS`, and the comments of both say so.

**`collect`.** Sort by key, one `single` per run of equal keys, then add neighbours pairwise until one set is left. So it does not make one set per prefix of the list.

**`find(key)`.** Walk down, adding `zero.args()` whenever the walk goes to `one`. If the key is not there, the start is the insertion point: `start + set.args()` when `key > prefix` of the subtree the walk stops at, else `start`.

**Labels.** `labels()` and `parametric()` walk the leaves once and take the arguments from the front of the flat list in turn, `count` times `arity`. Neither searches the trie per label.

**`concat(front, back)`.** Effects: `plus`. Arguments: if one list is empty, the other slice is shared, not copied. Else walk the parametric leaves of the row with the shorter list and copy the longer list in slices around them. The arguments of `front` go **before** those of `back` for the same effect (innermost first). So when the longer list is `front`, insert after its own arguments of that effect (`start + count * arity`), and when it is `back`, insert before them (`start`).

**`missing_from(a, b)`.** Effects: `minus(a, b)`. Labels of one effect are paired from the front, so the leftovers are the **last** occurrences in a: skip `min(count_a, count_b) * arity` arguments of each parametric leaf of a and keep the rest.

**`pairs(a, b)`.** For each parametric leaf of a, the i-th occurrence in a with the i-th in b, in canonical order; only pairs whose arguments differ. Return at once if one list is empty, or if both the arguments and the sets are equal.

**`end`.** `resolve_row` follows bound variables to the end of the chain, builds the resolved row from the back with `concat`, and stores it in `end` of every variable on the way. `resolved_tail` reads only tails; after two or more steps it fills `end` for the chain.

**Including a callee** (`include_unsettled`): resolve both rows; compute `pairs` and `missing_from`; supply the missing labels to the ambient tail; then unify the arguments; then resolve the ambient row again and make the mask from the two sets. Just before the mask, `debug_assert!` that the ambient row ends in the callee's rigid variable and has the set the mask is made from.

**Mask.** For each non-extern leaf of `ambient - callee`: `keep` = count in the callee, `skip` = count in the difference, in canonical order. No item: no mask.

**`Context::written`.** On a miss: expand every written label into (key, position) per argument, sort by key with a **stable** sort, and keep the positions.

## 5. Rules for the implementer

- Every sum of a summary goes through one `fn sum(a, b)` with `checked_add`; `args` of a leaf uses `checked_mul`; the node number uses `checked_add`. (`effects` needs none.)
- `select`, the shared walk of `leaves`, `parametric`, `scoped` and `multi`, tests the root before it makes its stack.
- `scope_effect` first asserts `self.context.effects[effect].scoped`, in every build, then keeps its old assertion.
- `report_missing_effects`: collect `mismatched_effects` (now a `Vec<EffectId>`) into one set, then one `Context::without` per report. `labels_to_add` and the `Heap` test use `Context::contains`.
- `allowing_arrow` (unit 5) takes the `Context`. A closed row allows the call if `context.without(missing, &context.written(&labels.effects).effects).is_empty()`. It never scans a written row.
- The escape report in `check/scope.rs`, arm `Binding::Row`, walks `row.parametric()`. The token searched there is a type or a row constant, so only a type argument can carry it.
- `translate/instances.rs:844` has no `Context`; it uses `row.effects().iter().any(..)`. It runs once per program.
- `add_missing_labels` uses one limit: the sum over distinct rows of `effects().repeat()`.
- `arrow_pairs` zips arguments when the two sets are equal, else compares parameter and result only.
- `translate::masks` keeps its sort by effect number. Only its comment changes: the items come in canonical order.
- `Label` lists that arrive in any order go through `Table::row`, which sorts them by key with a stable sort.

**Assumptions**

| Assumption | If it breaks |
|---|---|
| One `TypeStore` holds sets of one `Context` | sets of two interners never compare equal, even with equal contents; `plus` and `minus` still work by rank on the contents. The worst result is a spurious "types differ" |
| Formal module names are unique (docs/spec/modules.md 36) | the assertion in `Context::new` fires |
| HIR turns a label with the wrong number of arguments into an error row (E1015) | the debug assertion in `EffectRow::new` fires |

## 6. Criteria

- **G-S1-1** Sets MUST be made only by `EffectSets` (`make` called from `leaf` and `branch` only; `Node` private), one interner per `check`. `Eq`, `minus` and every memo key MUST use node identity; no remembered result of an operation on sets may be keyed by a number. (`leaves` is the interning table that gives a leaf its identity; its key, rank and count, is the leaf's content.) Why: identity stands for type equality. Check: read the map types; `sets_of_two_makers_are_never_taken_for_each_other`.
- **G-S1-2** Node numbers, leaf counts and every summed summary MUST use checked arithmetic. Why: a wrapped sum misplaces arguments. Check: read `make`, `sum`, `plus`.
- **G-S1-3** A node number MUST NOT reach any output or ordering. Why: numbers follow the order of inference. Check: `id` is read only by `Hash` and by the operand order of `sums`.
- **G-S1-4** A row variable's `binding` MUST be written once; only `end` may be refreshed; `forget_memos` MUST clear every `end`; the cycle pass and the level walk MUST read `binding`, never `end`. Why: a cut changes what a binding means. Check: the assertion in `bind_row`; `a_resolved_row_is_read_again_after_a_cut`.
- **G-S1-5** Tails MUST be matched before label arguments, with nothing bound between resolving and matching. Why: types.md 「関数型」. Applies to `unify_rows`, `include_unsettled`. Check: the 200,000-seed comparison.
- **G-S1-6** Labels of one effect MUST keep their order, innermost first, through `row`, `concat`, `missing_from`, `pairs`, `map` and export; `missing_from` returns the last occurrences; `pairs` pairs the i-th with the i-th. Why: this order picks the handler. Check: `missing_labels_pairs_same_effect_labels_in_order`; the seeded comparison; the UI `run` mask tests.
- **G-S1-7** A mask MUST be made only when the ambient row resolves to the callee's rigid tail, from the sets read after the inclusion's last binding, as section 4 says. Why: a wrong mask is memory unsafety in fast mode. Check: the debug assertion; `a_mask_agrees_with_counting_the_written_labels`; the UI mask tests.
- **G-S1-8** An extern effect without type arguments MUST occur at most once in a set and MUST NOT appear in a mask. A built-in extern effect MUST have no type arguments; one that a user writes with parameters is an error and counts as an ordinary effect. Why: which `IO` label a failure reaches has no meaning. Check: the assertion in `Context::new`; `sums_and_differences_match_counts`.
- **G-S1-9** Every row MUST satisfy `args.len() == effects.args()`. Outside `effects.rs` rows come from `EffectRow::new`, `map` or `with_tail`. Why: positions are computed from the set. Check: the debug assertion.
- **G-S1-10** The level walk MUST weigh every effect whose facts say `scoped`; `scope_effect` MUST assert `scoped` and that no walk weighed the effect before. Why: otherwise a `var`'s effect escapes its scope. Check: `scope_effect_after_a_walk_weighed_the_effect_panics`; the two seeded escape tests, on a real `var` effect.
- **G-S1-11** The canonical order of two effects is a function of those two alone: their declared names (`EffectDef::name`), then the formal names of their modules, then their indices in one module, each compared as bytes. It MUST NOT depend on load order or on any other effect, so two effects have the same order in every input of a session. Rank numbers MUST NOT reach output. The declared name of a `var` effect, `var$<k>$<x>`, holds its number in the module; another `var` before it in the source is a different module text and gives a different name. Why: type text and instance names feed "same name, same code". Check: read `Context::new`; `a_row_hash_depends_only_on_its_own_labels`.
- **G-S1-12** No row operation MAY take a step per label that has no type arguments, on any path that runs once per use, once per type node or once per diagnostic; a one-label extension makes O(log n) nodes. Allowed: work per type argument; work per `scoped` label (G-S1-10), whose number in a row the nesting limit bounds; one walk per distinct set whose result is remembered under the set; one walk per written list. Before unit 10 the name hash is exempt. Why: this is the claim of the stage. Check: the catalogue rows (inc at most 2.3), with `wide_row_method` for diagnostics and `wide_row_nested` for the name hash.
- **G-S1-13** No code MAY choose a path by a threshold on the size of a row, or by recognising a program shape. Allowed: returning early on empty or identical operands, and walking the shorter of two argument lists. Check: review.
- **G-S1-14** Recursion over a set MUST be bounded by `KEY_BITS`, asserted where a branch is made and named in the comments of `plus` and `minus`. Check: `nix/recursion.sh --check` with five rows tagged `const:KEY_BITS`.
- **G-S1-15** Label-argument pairs MUST be solved in canonical order, and types.md states it. Check: the two UI tests `label_arguments_in_name_order`.

## 7. Docs text

English content; translate it into Japanese. Unit numbers and the exemption sentence of G-S1-12 belong to the plan and must not reach `docs/`.

**docs/spec/types.md**

- 113 (unit 3), add: "The order of labels of different effects has no meaning. The type checker keeps the labels of a row in canonical order: by the name of the effect, then by the formal name of the module that declares it, then by the order of declaration in that module. Labels of the same effect keep their order in the row, innermost first. Displayed rows and the items of a `mask` use the canonical order."
- 159 (unit 3): extern labels are merged wherever two sets of labels are added, not when a row is expanded.
- 161 (unit 3), replace: "Which programs are rejected depends on the order in which rows are matched. The arguments of a call are matched from left to right (lambdas are checked later; see 「引数のラムダを後で検査する」). The tail of a row is matched before the type arguments of its labels (「関数型」 above). The type arguments of the labels are matched in the canonical order of the labels. So the order in which labels are written never changes which programs are accepted. The name of an effect can change it, and for two effects with the same name, so can the names of their modules and packages. For example, a parameter with the row `<Aa (Unit -> <e> Unit), Zz (Unit -> <IO | e> Unit)>` accepts an argument with `<IO>` in both places, because `Aa` sets `e` to `<IO>` first. With the two type arguments exchanged, `Aa` sets `e` to `<>`, and `Zz` does not match (E2001)."
- 186 (unit 3), replace the sentences from "2周目からは" to "読んだ包含ごとに数える": "From the second round on, visit only the inclusions whose C had its tail bound after the last visit. The other inclusions have nothing new to add, so this adds the same labels in the same order as visiting all of them. The labels of C that A lacks are the difference of two multisets of effects. The difference of the same two multisets is computed once, so a visit costs the parts where they differ and the type arguments of the labels."
- 189 (unit 3), replace up to "いずれ上限を超える": "An inclusion whose C has more labels of some effect than the limit. The limit is one number: for each different row among all C and A at the start of the fixpoint, take the largest number of labels that one effect has in that row, and add these numbers. Every added label is a copy of a label that some row had at the start, so in the least finite solution no effect has more labels in a row than it has in all starting rows together, and that is at most the limit. When the number of labels grows on each turn of a cycle there is no finite solution, and the limit is passed in the end." Keep the `wrap` example.
- 392 (unit 4), replace the sentences from "ラベルを持つrowの引数には" to "写した型と同じである": "In the inference table, the row of a field type shares the set of effects of the row argument, so the labels are not copied per field. If the declared row has no label with type arguments, the slice of type arguments is shared too." Nothing about exported types.

**docs/spec/core-ir.md** 369 (unit 3), last sentence: "The items of the type checker are in the canonical order of the labels."

**docs/implementation/architecture.md**

- Unit 3: 331, 346, 377, 378, 387, 420, 441, 443 (`EffectSet`, `EffectRow`, `end` instead of `skip` for rows, no index of an ambient row, extern labels merged where sets are added); 345 ("the order of first appearance" becomes canonical order); 400 (the row names become `resolve`, `resolved_tail`, `resolve_row`); 「再帰してよいデータ」 (`KEY_BITS`, 32, beside `MAX_STRUCT_DEPTH`, for the nodes of `EffectSet`: `plus`, `minus`, the drop glue).
- Unit 4: 374 (`row_alias`). Unit 5: 「`eml_hir` の内部」 (`WrittenLabels`).

**docs/implementation/testing.md** 704 (unit 3): "今は`const:MAX_STRUCT_DEPTH`だけ" gets `const:KEY_BITS` too.

**docs/implementation/status.md** (unit 3): from line 100 remove shapes (1) and (2), remove line 101, and add: "An operation on a row in the type checker costs work per type argument of its labels, not per label. n uses of a row whose n labels each have a type argument therefore grow faster than linearly: n `handle`s cost 176 / 414 / 1,123 M instructions at 512 / 1,024 / 2,048, and n calls 170 / 538 / 1,968 M at 256 / 512 / 1,024."

**docs/implementation/status.md** and architecture.md (unit 5b): the slice of type arguments is shared; the numbers of the sentence above are now 172 / 404 / 1,073 and 168 / 535 / 1,944 M; add the export limit of `pfields` (section 8) with the direction "intern rows in `TypeStore`, so that the export copies and hashes a row once".

**nix/recursion.sh**: unit 3 adds the members `EffectSets::minus`, `EffectSets::plus`, `drop EffectSet`, `drop Kind`, `drop Node` of `eml_types::effects`, all `const:KEY_BITS`, and in `DENY` replaces `drop eml_types::shape::ShapeRow` by `drop eml_types::effects::EffectRow`. Unit 5 renames the row `SignatureCopy::effects` to `SignatureCopy::labels`, tag kept.

**At the Close**

- docs/implementation/benchmarks.md: the known limits of section 8, as rows without a gate.
- docs/future/roadmap.md 「型システム」, new item: "A rule for extern labels beside a row variable that does not depend on order: `<IO | e>` and `<IO>` are equal for `e = <>` and for `e = <IO>`, and today the first equation to be solved picks `<>`. Which programs are accepted therefore depends on the order of the arguments and on the names of the effects ([types](../spec/types.md) 「推論」). The candidate: solve a row equation that has an extern label on both sides and a free tail after all the others, and bind labels that are forced first. It needs its own argument for soundness and termination, and a seeded test that compares it with trying every order." 後に回した理由: "wrapping the argument in a lambda always works, and no program in std or the UI tests needs the rule." 見直す条件: "a program has to wrap arguments only because of this order."
- docs/future/roadmap.md 「型システム」, second new item: the two kinds of program of section 8, whose work is still not linear: rows whose labels all have type arguments, and n uses that each have their own set of n effects. For the export (`pfields`), name the direction: intern rows in `TypeStore`, so that the export copies and hashes a row once. 後に回した理由: "no program in std, `bench/` or the UI tests has these shapes." 見直す条件: "a real program has one of them."
- docs/future/selfhost.md 「移植の構成」, after 基準47: a set that crosses the surface of a unit is a structural value, never an interner number (基準47); eml has no address identity, so a written list carries a number for the memo, and sets compare by number within one interner, one interner per check; `Context` holds `RefCell`s and is not `Sync`, so one check runs on one thread; the hash of a set is remembered per set in the name table, and its key is the set.

## 8. Known limits

Every label has a type argument (`check`, M Ir). All four programs declare `effect E{i} a where op{i} : a -> Unit` for i < n, and the row is `<E0 Int, .., E{n-1} Int>`:

- `phandle`: `f : Unit -> <row> Unit`, whose body is n times `let _ = handle hx () with | fn hx () -> ()` for one more effect `Hx`.
- `pcall`: `g : Unit -> <row> Unit` with `g () = ()`, and `f` with the same row calls `g ()` n times.
- `pchain`: `f` with the same row binds `let h = fn u -> ..`, whose body calls `op{i} 1` once for each i, and then calls `h ()`.
- `pfields`: `data H <e> = | H { v : Int, f0 : Unit -> <e> Unit, .., f{n-1} : Unit -> <e> Unit }`, `upd : H <row> -> H <row>` with `upd r = { r | v = 1 }`, and a trivial `main`. The variant with distinct field types declares `data T{i} = | T{i}` and has `f{i} : T{i} -> <e> Unit`.


| Program | sizes | today, at the size given | after | inc |
|---|---|---:|---:|---:|
| `phandle`: n `handle`s under the row | 512 / 1,024 / 2,048 | 9,193 at 1,024 | 171.8 / 404.5 / 1,072.7 | 2.87 |
| `pcall`: n calls under the row | 256 / 512 / 1,024 | 6,939 at 1,024 | 168.1 / 534.8 / 1,943.6 | 3.84 |
| `pchain`: n operations in one lambda with an inferred row | 1,024 / 2,048 / 4,096 | 202.4 / 383.4 / 745.5 | 189.8 / 363.2 / 751.7 | 2.24 |
| `pfields`: n arrow fields under a row argument of n labels | 4,096 / 8,192 / 16,384 | not measured | 3,024 / 10,851 / 39,070 | 3.61 |

`pchain` is no longer a regression: the resolved row shares the slice of arguments.

`pfields` is the export: it walks, copies and hashes the k arguments for each of the n arrow nodes, so the time is n*k. After unit 3 it was 3,054 / 11,212 / 42,145 M, with max RSS 38 / 67 / 124 MB; unit 4 raised the RSS to 99 / 319 / 1,151 MB by copying the arguments into each field type, and unit 5b brings it back to 38 / 68 / 125 MB. With distinct field types the exported types cannot be merged, so memory is n*k too: max RSS 49 / 121 / 364 MB at 2,048 / 4,096 / 8,192, as after unit 3 (61 / 177 / 607 MB with the copies). No catalogue row: the instructions do not grow linearly. A later fix interns rows in `TypeStore` and remembers the result per argument slice in the exporter, since the walk and the mapping come before the store.

A declared field row with type arguments of its own (`f{i} : Unit -> <Q Int | e> Unit`) is a regression that stays: `concat` builds a new slice per field, so max RSS is 98 / 316 / 1,131 MB at 4,096 / 8,192 / 16,384, against 40 / 70 / 130 MB before the stage.

Every use has its own set of n effects (`masks.md` section 7): check stays linear, translate is quadratic.

## 9. Rejected alternatives

- Hash-consed list `<l | rest>`: rows that differ at the far end share nothing, so a call costs O(n).
- Interned flat sorted list: a one-label extension is O(n), so n handles stay n².
- Arguments in the trie's leaves: the three kinds of argument differ, and hash-consing unsolved `Ty` is wrong once variables are bound.
- Arena index instead of `Arc`: every reader (display, Core IR) would need the arena.
- Rank by declaration order: acceptance and names would depend on import order.
- A tag of the interner in each number: a memo can still be asked with the wrong sets.
- Global atomic numbers: they would depend on what else runs in the process.
- No `sums` memo: quadratic when each call adds two halves of a row (`wide_row_join`, inc 3.94).
