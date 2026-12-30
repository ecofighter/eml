# S4: the fixes for the mistakes the generator found (r7)

> Appendix of the plan `pass-safety`. Patches, logs and repros named here are in `~/.cache/eml-keep/pass-safety/` on the machine where the plan was made. Where this text and `units.md` disagree on numbers, `units.md` holds: it describes the integrated series.

Base: main c2ed3c38a. Reference code and text: `s4/unit-1.patch` … `s4/unit-9.patch` (each applies on the one before, `cargo fmt` applied, spec text and tests included); all together `s4/fixes.patch`. Paths are relative to `/home/arakaki/.cache/eml-keep/pass-safety/` (`s2/`, `s4/`) or to the repository; line numbers in section 3 are those of the tree of unit 8. Unit 2 has the test and the programs of the second ruling (Q7); units 3 to 8 differ from r6 only in the counters `ui__run_counts` and `SCOPE`; unit 9 is F18 (3.11) and the roadmap item for F17 (3.10). The same patches are in `s4/final/`.
V = Verified (how), I = Inferred. "Ruling" is `X-ruling-r1.md`, "second ruling" `X-ruling-r2.md`.

## 1. Conclusion

- **F7, F10, F16: no raw continuations.** `k` is an ordinary function value of its surface type, called by `apply`. `Call::Resume`, the wrappers `$cont$` and the copy form `<g>{k}` go away.
- **F4, F5: the mark of a type is `TypeStore::resource`**, the resources it holds; neither `: Lin` nor the layout counts. `resource <= linearity` is asserted for every interned type.
- **F2:** after a guard, a value taken apart exists in one form: as its fields if one of them holds a resource, else as itself.
- **F1, F14:** one function, `dropped_before`, says which locals a non-returning call drops; the captures of a `var` scope use it too.
- **F13:** a layout field whose type can be a struct at some instance is `tobj`.
- **F11:** borrow, Perceus and the LIR verifier ask one predicate, `VarInfo::counted`, whether a variable may be lent. This closes the jump and the tail call.
- **F3, F8, F9, F12:** small rules (3.6 to 3.8). **F15:** roadmap item only.
- **F17:** no fix; roadmap item only (3.10). The type checker refuses a valid program in some orders of local functions. It is rare, has a workaround, and is not a safety problem.
- **F18** (new, on main, not memory unsafe): a debug assertion of `optimize` is too narrow; one line (3.11, unit 9).
- Nine units, F7 first; each builds and passes `cargo test --workspace` alone (V, section 6).
- Evidence and its limit: 17,528 generated programs on the final tree (seed 9401, 20 minutes) and 82,256 on the tree of round 1, 0 findings. The generator makes no records, classes with their own instances, arrays, `std.Heap`, `Stream`, C functions or REPL inputs (`S2-response-r2.md` section 7), and it did not find F16 or the tail-call half of F11. For those shapes the evidence is the UI suite and the hand-written programs.

## 2. Decisions

| ID | What | Why | Rejected |
|---|---|---|---|
| D-S4-1 | F7, F10, F16: no raw continuations (ruling R1) | nothing left has a calling convention that its Repr does not show | rewrite only `resume` on the own `k`; `keeps_k` refuses such clauses; a Repr for raw continuations; every raw continuation takes `(v, s)` |
| D-S4-2 | F4, F5: mark = `TypeStore::resource(ty)` (ruling R2) | stable under substitution; one function instead of four | min of own mark and greatest leaf mark (refuses `b5.em`); a weaker V2; marks from the declared type everywhere |
| D-S4-3 | F2: one form after a guard | no IR or verifier change | read the fields again after the guard; Perceus or EP derives them; refuse yielding guards |
| D-S4-4 | F1, F14: one function `dropped_before` | both are "a name used only by an implicit drop" | two rules; record drops as uses in the type checker |
| D-S4-5 | F13: `layout_field_repr` is `tobj` when the type can be a struct at some instance | a layout is shared by all instances | count `unit` as 1; a lenient exact-position rule |
| D-S4-6 | F3: flatten turns `box` of a known tag into that tag | a nullary constructor has one writing | relax the `unpack`/`switch` check |
| D-S4-7 | F8: a rebuilt closure takes the join of the marks of its captures; block merging accepts an argument whose mark is at most the parameter's | the mark is right by construction | store the mark in the copy's key |
| D-S4-8 | F9: delete the `never_bound` exemption of the inliner | nothing needs it (V: no snapshot, no bench row changes) | keep it when the Reprs agree |
| D-S4-9 | F11: one predicate `VarInfo::counted` at every lending site (ruling R3) | borrow and the verifier cannot drift apart again | borrow owns the parameter; replace `unit` variables by `()` |
| D-S4-10 | F12: translate ends with `drop_dead_pure_lets`, as optimize does; a debug assertion after both | the input contract of `evidence` is true of both outputs | a clean-up in the generator only; strong liveness in EP's split |
| D-S4-11 | F15: roadmap item | the bound tried costs run time | see 3.9 |
| D-S4-12 | Marks of generated owners come from their fields: the environment of local functions takes the join of its fields' marks; `drop_unbound` is deleted | with D-S4-2, a value none of whose bound fields holds a resource is itself `unr`, so nothing is left to drop | keep the environment at the mark of the function's type (V: `wide_captures.em` is then refused: "`finish.0` (lin) is released, but only unr can be in …") |
| D-S4-13 | **Withdrawn.** F17: roadmap item and one bullet each in types.md and status.md | two rules failed: one refuses programs main accepts, the other does not end on some wrong programs and refuses a `:type` query main answers (3.10). The cause needs a design of its own | a third patch in this stage |
| D-S4-14 | F18: the assertion asks for a Repr compatible with `unit` | the code behind it is right for `tobj` | let `()` fit a `tobj` exact position (a new rule, and nothing reaches it); bind the value through a block parameter (a jump with no use) |

## 3. Design

### 3.1 Continuations are function values (F7, F10, F16) — unit 1

**Rule.** `k` has the type the clause sees: `v -> r` without state, `v -> s -> r` with state. Its value is a function value of that arity. Calling it is `apply`.

**The invariant** (normative text in core-ir.md 「変換の規則」, three bullets, in the patch):
1. *The argument list of an `apply` depends only on the form of the called value.* translate matches it to the arrows of the callee's type. A later pass keeps that `apply` or rewrites it through `known::apply_known`, which compares the argument count with the callee's arity. The `apply`s that EP writes have fixed lists, the same with and without state: `body(())`, `c(k, st)` (`c(st)` for a `never` operation), `ret(x, st)`, `κ(v)`. A clause and a `return` clause of a handler without state take `()` as the last parameter.
2. *A function value passed as `k` takes exactly as many arguments as `k`'s surface type has arrows down to the type of the `handle`:* one without state, two with state. EP (the closure of `resume$` or `resume$state`) and optimize (`f{H}$hN`, as `Rhs::MakeClosure` or `Atom::Fn`) derive this number from `init`. That is right because `init` is present exactly when the type has the state arrow. No verifier sees this number.
3. Statefulness may decide three things only: the helper family, how the arguments of a tail resumption are read, and whether a copy that a pass makes has the state parameter and result.

**The assertion for 2** (unit 1, `translate/expr.rs::handle_value`): for each clause with a `k`, `skip_arrows(type of k, 1 + (1 if init is present)) == type of the handle`. It stands where a source `handle` becomes `Call::Handle`, not where a closure is built: every later place reads the same `init`, no pass changes whether it is present, and `k`'s type exists only in translate. The handler of a `var` scope is made by `var_scope`, always has a state, and its `k` is not a source variable. V: holds in the whole suite on all eight trees and on handlers whose result is itself a function.

**IR.** Delete `Call::Resume`, `Callee::Continuation`/`ContinuationForm`, `Wrapper::Resume`, the names `$cont$` and `$cont$state`, and the keyword `resume` in `eml_core_ir/src/text.rs` (call keywords, the words that take `mask`, the comment). `Call::Handle.init: Option<Atom>`, `None` without state; text `handle E(init, body) {…}` and `handle E(body) {…}`. `mask` stands only on `call`, `apply` and `par`.

**translate.** `expr.rs::resumption` lowers `k a…` with at least `k`'s arity of arguments to one `apply k(v)` or `apply k(v, s)`, with the `mask` of the last arrow; further arguments go to the result. Anything else is an ordinary partial application or the variable. `Body::continuations` decides only whether one `apply` or two are written.

**evidence helpers**, two families, because `resume$`'s closure *is* `k`:
- without state: `prompt$(ev, ret, x)`, `resume$(h, ret, κ, v)`;
- with state: `prompt$state(ev, ret, x)`, `resume$state(h, ret, κ, v, s)`, `rewind$state(h, ret, s, κ, v)`.
- `eml_lir::ep_helper` knows eight names; `eml_lir::ep_prompt` is true for both prompts and is what the LIR verifier's landing rule and `eml_native/src/lower/function.rs` ask.

**Recognizing resumption** (`tail.rs`). `tail_resumption(block, k, stateful, c_functions) -> Option<(usize, Atom, Atom)>` finds a tail `apply k(v[, s])` with exactly `k`'s arity and no `mask`; `resumes_at_every_return` adds "every `return` does it and `k` has no other use". They replace every test on `Call::Resume`. `into_entry` drops the statements after the tail resumption (F10).

**optimize.** A clause copied per `perform` site that does not resume at once is `<g>{<i>=<f{H}$hN>/<captures>}`, a copy on a known closure (`piece::clause_with_continuation`). Its `k` parameter is opened into the captures; each `apply` of `k` goes through `known::apply_known`; other uses rebuild the closure. `keeps_k`, `clause_with_k`, `<g>{k}` and the `$cont$` recognition are deleted. `<g>{r}` stays.

**`eml_core_ir::lower_from(core)`** runs the rest of `lower` on the output of `core_until`. S2's unit drops this part of its own patch.

**Every use of `stateful` and `init.is_some()` after this unit.** (a) selects a helper family; (b) says how to *read* the arguments of a tail `apply` of the clause's own `k`; (c) says whether a copy the pass itself builds has a state parameter and result.

| Kind | Places |
|---|---|
| (a) | `evidence/handlers.rs:160` (`helpers.prompt`), `:624` (`init.unwrap_or(())`, the state the evidence holds); `evidence/mod.rs:89-90`; `evidence/helpers.rs:142-175` |
| (b) | `tail.rs:47,66,79,89`; `evidence/handlers.rs:32-48,248` (carry it to `runs_in_place` and `into_entry`), `:286-288`, `:321-335`; `optimize/handlers/mod.rs:74-75, 686/705, 796-797, 1343-1352`; `optimize/handlers/piece.rs:158,175,214,238`; `optimize/handlers/passing.rs:481-488` |
| (c) | `optimize/handlers/mod.rs:138-139,161,188` (the `Shape`), `:326, :523-526, :700` (compares Repr and mark of the state), `:729, :1105, :1357`; `optimize/handlers/passing.rs:360, 436, 473, 493, 526` |

Criterion C2 of the ruling names (a) and (b) only; kind (c) is a third permitted use. For `<g>{r}` and `f{H}`, which are called by a direct `call`, the verifier checks the argument count. `f{H}$hN` is also a function value: it is passed as `k` when the clause is not copied, and rebuilt for the other uses of `k` in a copied clause. There property 2 above is what makes its arity right.

**If a count were wrong anyway:** a function value's Repr says nothing about its arity, so no verifier would see it. At run time it is memory-safe but gives a wrong result: `eml$apply$m` reads the callee's tag and takes the exact, partial or over-application arm (ruling R1).

**Audit** (V: each program gives the expected output in release and assertion builds, with and without `--debug`, and without `optimize`; `s4/audit/`):

| Place | Assumption it made | Now | Programs |
|---|---|---|---|
| `piece.rs` `clause_with_k` | every resume is on the own `k` | gone | g1–g3, a01, a02, a05, a06, a09 |
| `known.rs`, `$cont$` recognized by `captures == [k]` | only translate makes that shape | gone | a03, a04 |
| `keeps_k` | a clause's `k` is the only raw one | gone | a01, a13 |
| `clause_blocks`, `inline_clause`, `resumes_at_once`, `<g>{r}` | the tail resumption is on the own `k` | asks for the variable `k` | a06, a12 |
| `passing::resumes_fit`, `clause_function` | same | same test | a02, a11, a14 |
| `runs_in_place`, `into_entry` | same | same test; the tail is cut | a05, a10, m1 |
| EP `lower` of `handle`/`perform` | the clause gets a raw `k` | `resume$`/`resume$state` have the surface arity | all |

**Spec** (text in `unit-1.patch`). core-ir.md: 「Core IR の命令」, 「型の Repr」, 「translate が決める印」, 「EP が足す変数の印」, 「変換の規則」 (with the invariant), 「ローカル関数の持ち上げ」, 「`var` の変換」, 「`yields` の印」, 「`apply` の印と分け方」, 「位置」, 「REPL の入力」, 「テキストの形」, 「パス」, 「最適化」, 「包む関数」, 「handler への特殊化」, 「入れ子の handler」, 「handler の節の形」, 「handler の複製」, 「節の関数の、継続についての複製」 (heading renamed, body rewritten), 「インライン化」, 「`yields` の付け直し」, 「直接だけ呼ばれる持ち上げた関数」, 「evidence passing」, 「EP が作る補助の関数」, 「継続の組み立て」, 「handle と `prompt$`」, 「再開と状態」, 「`perform` と節の3つの形」, 「`mask` の包み」, 「Core IR から LIR への変換」, 「verifier」. lir.md: 「LIR の命令」, 「位置の規則」, 「関数の ABI」, 「エフェクトの位置」, 「着地の印」, 「box の挿入」, 「Kind の印の検査」. effects.md 「パラメータ付き handler」. object-model.md 「evidence の3つの物体」. native.md 「バックトレース」. architecture.md 「`eml_core_ir`、`eml_lir`の内部」, 「継続と evidence」. status.md 「最適化が扱わない形」. benchmarks.md 「状態を渡す形にしない handler」, 「呼び出しの規約の引き換え」. testing.md 「crate の中の置き方」. roadmap.md 「フロントエンドとパス」. verification.md 「価値と難しさ」.
Check, in docs and comments: `grep -rnE 'resume k[.(]|Call::Resume|cont\$|<g>\{k\}|生の継続|生の`multi`|rewind\$([^s]|$)' crates docs --exclude-dir=reports --exclude-dir=briefs`. Allowed hits, two (V): `eml_lir/tests/text.rs:1813` (LIR refuses the word) and `eml_core_ir/tests/evidence.rs:1537` (name prefixes).

### 3.2 The mark is the resource (F4, F5) — unit 2

`eml_types`: `DataKind.resource: bool`, computed in the fixpoint that computes `lin`, without the annotation: true if a field reaches an extern type with `Linearity::Lin` whose Repr is counted, a C handle, a `once` arrow, or a `data` with `resource`. `TypeStore::resource(ty) -> Lin`, stored per interned type like `linearity`:
- `Rigid`, `Var`, and an arrow whose Kind is a variable: `Poly`; other arrows, `Flexible(k)`, `OpVar(_, k)`: their own Kind; `Error`: `Unr`;
- `Con`: `Lin` if `DataKind.resource`, else the join over the arguments that occur in the value; tuple: the join of its elements.

`intern` asserts in debug builds `linearity.join(resource) == linearity`: a value the type checker lets a program use twice never gets a `lin` mark. This is the property that carries memory safety (ruling R2); stability under substitution is what the verifier's V2 needs.

`eml_core_ir`: `translate::types::mark(store, ty) = mark_of(store.resource(ty))` is the only way translate gets a mark from a type. Delete `StructTypes::{mark, declared_mark, mark_by}`, `ProgramBuilder::mark` with its memo and doc comment, `TypeStore::linearity_or_poly`, and the `structs` parameter of `effect_table` and `var_operations`.

Marks of values that translate makes itself (D-S4-12):
- The environment of local functions (more than 160 captures): `Environment.mark` is the join of its fields' marks, set where it is built (`translate/mod.rs`); `typed_capture` returns it. The debug check in `make_environment` goes.
- `FnLowering::drop_unbound` and its three calls go. The type checker lets a pattern or projection leave a field unread only if it is `Unr`, and a type's resource is the join of its fields'; so if no bound field is owned, the value is `unr` and Perceus releases it.

What a `: Lin` value without a resource loses: the `lin` bit, and with it checked mode's report of a second reference. It is counted like any `unr` value. Text in lir.md 「Kind の印」. This is user-visible in checked mode only; it goes to the user (ruling, U5).

Spec (`unit-2.patch`): types.md new 「資源」 (three properties: what counts, `resource <= linearity`, stability under substitution); core-ir.md 「translate が決める印」 (one rule replaces the first two bullets, the struct bullet, the declared-type bullet and the "two ways to read" sub-bullet; of the struct bullet only the sentence on boxed positions stays), 「最適化」 (opening a `con`: "mark not `unr`" instead of "not `Unr`"), 「表の印の列」, 「変換の規則」, 「ローカル関数の持ち上げ」; lir.md 「値の表現」, 「Kind の印」 (the table: "known to hold a resource", "known to hold none"), 「構造体の形」, 「box の挿入」, 「実行の前提」; object-model.md 「`share`」, 「`transfer_back`」, 「`lin` ビット」 (the example of a `poly` parent is a `(a, Int)` whose `a` is a `FileIn`; `(a, FileIn)` is `lin` now); multicore.md, three places (objects with the `lin` bit, not `Lin` objects); architecture.md 「`eml_types` の内部」 and 「translate の組み立て」. Check: `grep -rnE 'linearity_or_poly|declared_mark|mark_by|drop_unbound' crates docs` → empty (V).

### 3.3 Locals a non-returning call drops (F1, F14) — unit 3

`FnLowering::dropped_before(call) -> Vec<LocalId>`: the locals of `BodyTypes::implicit_drops[call]` whose mark at this instance is not `unr`.
- `implicit_drops(call)` emits drops for these only. A local fused with its scrutinee (`let v = S; match v`) has no variable in the arms that do not name it. Such a `v` is `unr`: some arm names it, so that path uses `v` twice, and the type checker demands `Unr` of its type (I). The existing assertion in `implicit_drops` stops if that argument ever has a hole: "the local `{}`, whose mark is not `unr`, has no value to drop".
- The captures of a `var` scope are `Body::scope_captures_and(scope, |id| self.dropped_before(id))`: these locals count as used by the call expression. Guards and closures keep `scope_captures`/`closure_captures`; the type checker records no such drop inside them for an outer local (V: read `droppable`, `captured_once`).

Spec: core-ir.md 「戻らない呼び出しの前の `drop`」, 「`var` の変換」.

### 3.4 Guards (F2) — unit 4

Rule, in core-ir.md 「変換の規則」: from a guard node on, a value on the path that is not `unr` exists in one form. If a field of the constructor it was matched with is not `unr`, it exists as its fields: an arm that takes the whole value gets a `con` of them, and a leaf that does not take it drops the fields. Otherwise it exists as itself. So no two variables alive across a guard call own the same resource.

`translate/pattern.rs`: `Step.opened: Option<OccId>` is `Some` only if some field is not `unr`; `opened()` flattens it; the leaf calls `drop_matched_away` only if the arm does not take the whole value; the drop walk descends into a value for which `opened()` is `Some`. The special case in 「決定木の葉の`drop`」 (drop the original although the arm took a rebuilt one) goes.

### 3.5 Layout fields (F13) — unit 5

`StructTypes::layout_field_repr`: `tobj` if `self.composite(hir, types, ty).is_some()` (a tuple with elements, or a non-recursive `data` with one constructor with fields). Spec: core-ir.md 「translate の配置」. Only layout texts change: `flatten::unbox_struct` and `build_box` look at the struct shape before the declared Repr, and `obj` and `tobj` words are scanned alike (V: read).

### 3.6 LIR rules (F3, F11) — unit 6

**F3.** `flatten.rs::bind`: after substitution `let v = box #N` records `v := #N` and emits nothing. Spec lir.md 「開く」.

**F11.** `eml_lir/src/lib.rs`: `VarInfo::counted(&self, lent: bool) -> bool { self.repr.is_rc() && !lent }`: the variables that may hold a reference of their own. A tail call leaves no frame, and a joining block cannot tell its edges apart, so neither may lend one. Every rule of the two sides that asks "is this lent, borrowed, fresh":

| Site | Rule | Asks |
|---|---|---|
| `borrow.rs:271` / `verify.rs:494-503` | which parameters can be borrowed | counted Repr and `unr`, on both sides |
| `borrow.rs:395` (`fresh`) / `verify.rs:1525` | lending to a borrowed block parameter by `jump` | `VarInfo::counted` |
| `borrow.rs:599` (`lends_fresh`, used at `:650` and `:691`) / `verify.rs:2304` | lending by a tail call | `VarInfo::counted` (the verifier's was the missing half) |
| `borrow.rs:400` / `verify.rs` `consume` (`:1695`) | a use that takes the value | counted Repr first |
| `verify.rs:1747` (`valid`), reached from `consume_and_lend` | lending by any other call, an extern row or a primitive | skips an uncounted Repr |
| `liveness.rs:70` (`counted`, read by Perceus) | which variables get RC instructions | `VarInfo::counted` |

Why an uncounted variable may be lent anywhere: it is never `dup`ed, `decref`ed or released; the borrowed parameter that receives it is not released by its owner either; and the only compatible Repr pair with exactly one counted side is `unit` → `tobj`, where the word is the immediate `()` that RC operations skip. The unit test `only_unit_is_compatible_with_a_counted_repr_without_a_count` enumerates the pairs and fails the day a new Repr breaks this.

Spec: lir.md 「借用の推論」 and 「verifier」, for the jump and the tail call.

### 3.7 Fusion (F8, F9) — unit 7

- F8: `fuse/copies.rs::build`: a rebuilt closure gets the join of the marks of its captures. `blocks.rs::substitutable`: same Repr, and the argument's mark is at most the parameter's. Without the second change `Iter.fold` over `Iter.generate` is no longer fused (V: 4 tests of `optimize::` fail). It is safe because V2 refuses only `lin` → `unr`.
- F9: `fuse/inline.rs`: delete `never_bound` and its exemption in `returns_pass`.
- Spec: core-ir.md 「融合」, 「`con` の値の形についての特殊化」, 「インライン化」 (the wrong reason for the equal-mark rule goes; the rule stays).

### 3.8 No unused pure `let` (F12) — unit 8

`drop_dead_pure_lets` and `drops_constant` move from `optimize/fuse/mod.rs` to `tail.rs`; `translate()` runs the first on every function before it returns the program. `pipeline.rs::check` asserts in debug builds after both passes: ``internal error: invalid Core IR after {pass}: `{fn}` holds an unused pure `let` ``.

**What `evidence` may assume of its input**, and so the contract of `lower_from`: the program passes `verify_translated`, and no function holds an unused `let` whose right side is pure (`tail::pure`) or a `drop` of a constant. Nothing else. `core_until(input, Pass::Translate)` and `core_until(input, Pass::Optimize)` satisfy it as they are; the generator puts no step between them and `lower_from`.

Spec: core-ir.md 「変換の規則」, 「融合」, 「evidence passing」.

### 3.9 Roadmap (`docs/future/roadmap.md`)

- Unit 4 replaces 「ガードの前で開いた値を組み直す規則をなくすこと」 by the narrower item: a guarded arm that takes a whole value with a resource in a field gets a rebuilt one, one allocation; avoiding it needs a checked form in the IR; look again when a profile shows the allocation.
- Unit 9 adds F17 (3.10).
- Unit 8 adds F15, "copies of a recursive function whose closure grows": a function with n recursive calls, each with a new lambda around its own closure parameter, gets about n+n²+n³+n⁴ copies up to `MAX_KEY_DEPTH`. Refusing a key that contains the current copy's key brings 10,887 functions to 51, but it also stops the loops whose copies come back to themselves at the depth limit, and `par_reduce` boxes 8% more. A bound must tell the two apart. Look again when a program's load time or memory shows it.
  - The program of S1's campaign (seed 12002, index 33629) is F15, not a new cause (V: traced in a scratch build). Memory runs out in `optimize/specialize.rs`, the first pass of `optimize`, before handlers and fusion; `core --after translate` has 31 functions. `f1` calls itself at 44 places with new lambdas around its two closure parameters, so a key is a pair of closures. At a limit of 3 GB there were 37,343 copies, most of them of `f1` (1,156 statements each): 117, 1,006, 6,972 and more than 10,667 at key depths 1 to 4, and about as many of its second form `f1<e>`. Main does the same. The item's text states this case. No small fix: it needs the same bound.

### 3.10 Local functions in any order (F17) — roadmap item, in unit 9

**What stays** (V: `s2/repros/f17.em` on main). A valid program is refused with E2001 when a local function that installs a handler stands before the function the handler surrounds, and the late label's argument decides the row of a value called elsewhere. Workaround: write the surrounded function first, or write the value's type.

**Cause.** The label reaches the row after the call was queued; its argument is first unified by the check (step 4), after the closing (step 3) has set the value's row to `<>`. Unifying the arguments earlier is not enough: rows with `IO` or `Panic` have no most general unifier, so the moment of the unification changes what is accepted.

**Texts in unit 9.**
- `docs/future/roadmap.md` 「型システム」, after the item on extern labels beside a row variable: the program, the effect, the cause, the four conditions, the test cases, three candidate directions (the first is the candidate of the item above it, so that the two can be one design), why later, when to look again (at the latest before `port-types` freezes `eml_types`). V on main, for the forms written in the item: the program is refused and passes with `back` first; the group passes in 33 of 120 orders, the order written there among them; the `:type` query gives the type written there; the wrong program ends with E2001.
- types.md 「呼び出しの包含を解く」, step 3: main's reason ("nothing demands anything of such a tail any more") is false for tails inside label arguments; one sentence says so and points to the roadmap.
- status.md, the limits of local functions: one bullet with the workaround.

**For the next designer** (not in the repository): `s4/withdrawn/` holds both rules as patches on unit 8 (`unit-9-F17-r4.patch`, `unit-9-F17-r5.patch`) and the tests in `tests/`: `f17.em`, `f17-short.em`, `ext-0.em`, `pre.em` (load it, then the query of the item), `loop.em`, `loop-short.em` (run under a memory limit), and the five UI programs. Tools that compare a fix with main: `s4/f17/perm.py` (all orders of seven families), `s4/f17/eml_fuzz/src/groups.rs` with `gcomp.py` (random groups with extern labels in label arguments), the reviewer's `sig.py` (random signatures; the only one that found the endless case), `typ.py` and `typ2.py` (`:type`), in `/home/arakaki/.cache/s4r3-review/`.

**The nightly run.** Left to show itself; the generator is not changed (second ruling, Q8). F17 showed once in about 1,100,000 programs, so about one night of 10,400 programs in 100 fails for it (I: from one event, so the true rate can be several times higher or lower). How to recognise it: E2001 "performs `E (… -> <Panic> …)`, but the row allows `E (…)`", in every build, and the program is accepted when the local's type is written; S2's testing.md names it beside the job. It leaves the generator, or gets a stage, if it shows on a push run or more than twice in 60 nights.
For that case (V, in a scratch copy, nothing of S2 changed): in the generated program the shape is a `let` that holds a function and has no type (`let v72 = k69 (…)`); with its type written, main accepts the program. If `Gen::annotated` always writes the type when it contains a function, 60,000 programs of the front end alone (seed 41001) are all accepted, and `run --seed 88001 --count 3000` keeps every floor (exit 0). It keeps the orders of local functions; it loses the inference of a `let`'s function type from a later use. A function whose row is open can also reach other places without a `let`, for example a list element (I), so this bounds the shape and does not remove it.

### 3.11 `()` in a uniform variable (F18) — unit 9

Seed 77001 index 3259 of S5T. It is on main (V: main with debug assertions stops at the same assertion), it is none of F1 to F17, and no unit caused it. Entry F18 in `s2/findings.md`; repros `s2/repros/f18.em`, `f18-generated.em`.

- **Cause** (V, Core IR dumps). In a uniform instance (polymorphic recursion), `let r = k ()` binds a `tobj`. When `optimize` knows `k`, the call becomes direct and its callee returns `unit`, which the position rules allow. The state-passing copy (`optimize/handlers/passing.rs`) returns only the state for a `()` result and turns the uses of `r` into `()`. Its assertion wants `r` to be `unit`.
- **Release builds are safe; only the assertion is wrong.** `()` is the same word in `unit` and `tobj` positions. A type with a uniform part never becomes a struct (core-ir.md 「型の Repr」), so `r` never stands in an exact position; `drop ()` releases nothing; `Trusted::new` verifies the LIR in every build. V: main's release build gives the right output for the generated program and five small ones, with and without `--debug`.
- **Fix:** `repr.compatible(Repr::Unit)` in the assertion, a comment, and one sentence in core-ir.md 「handler の複製」.

## 4. Safety questions

Settled by the ruling: R1 (no raw continuations), R2 (`TypeStore::resource`), R3 (uncounted values at lending sites). What reopens each:

| Question | Reopened by |
|---|---|
| F7: E | `eml$apply$m` or a closure entry that is not safe for every argument count. A run cost above 2% on a `bench/` row or 10% on the micro programs of section 6 goes to the user, not back to the other options |
| F4, F5: the mark | the assertion `resource <= linearity` fails, or a runtime path needs the `lin` bit for memory safety |
| F11: lending | the test over the Repr pairs fails |

F13 and F2 are not safety questions: 3.5, and in F2 the verifier stops every wrong case (V1, R2 of the ownership rules).

D-S4-12 is confirmed by the second ruling (Q7), with one test and three programs, all in unit 2 (section 5). Reopened if the verifier refuses a correct program at a projection, an update or an environment, or the test fails for a new form of type. It moves in the safe direction only (I). The environment's mark becomes `unr` where it was `lin`, never the other way: the function's type is `once` whenever a captured type is `Lin`, and resource <= linearity holds for each capture. Deleting `drop_unbound` removes a release; if it were ever needed, the value's mark would be `lin` with no owned field, and the ownership verifier refuses a `lin` value that is not consumed (V: the message quoted at D-S4-12 is the same check from the other side).

## 5. Units

Each is one commit: code, spec text and tests of its patch. Order: memory safety first; 7 before 8 because of a test program. 9 needs no code of another unit; it shares only the counters and one line of core-ir.md.

| # | Findings | Main files | Conditions beyond the common ones |
|---|---|---|---|
| 1 | F7, F10, F16; `lower_from` | `eml_core_ir` (`lib`, `text`, `verify`, `tail`, `pipeline`, `translate`, `optimize/{known,yields,handlers}`, `evidence`), `eml_lir/src/{lib,verify}.rs`, `eml_native/src/lower/function.rs`, docs of 3.1 | criteria 1, 2; the instruction counts of section 6 |
| 2 | F4, F5, D-S4-12 | `eml_types/src/{data,store}.rs`, `translate/{types,program,mod,expr,pattern}.rs` | criterion 3; `eml_core_ir` test `externs.rs` compares with `resource` |
| 3 | F1, F14 | `eml_hir/src/hir.rs`, `translate/expr.rs` | |
| 4 | F2 | `translate/pattern.rs`, roadmap | |
| 5 | F13 | `translate/types.rs` | |
| 6 | F3, F11 | `eml_lir/src/{lib,flatten,borrow,liveness,verify}.rs` | criterion 4 |
| 7 | F8, F9 | `optimize/fuse/{copies,inline}.rs`, `optimize/blocks.rs` | |
| 8 | F12, F15's roadmap item | `tail.rs`, `pipeline.rs`, `optimize/fuse/mod.rs`, `translate/mod.rs` | criterion 6 |
| 9 | F18; F17's roadmap item | `optimize/handlers/passing.rs`, core-ir.md; roadmap.md, types.md, status.md | |

For each unit:
1. Add its test programs and unit tests (table below) and see them fail in `cargo test -p eml_cli --test integration -- ui:: unoptimized::`; then apply the rest.
2. `cargo test --workspace -q` → 0 failed (`ui__run_counts` and `SCOPE` in `crates/eml_cli/tests/aot.rs` grow with the programs; both are in the patch).
3. `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `bash nix/crate-graph.sh --check`, `bash nix/recursion.sh --check` → exit 0.
4. Units 1, 2, 7, 8: `bash bench/compile.sh` and `bash bench/compiler.sh` → exit 0.

### Test programs

All are regressions: each fails in the ordinary test build (debug assertions on) of the tree before its unit (V: run on main for unit 1, on the tree before for the others). The column says what the shipped release build of main does. Controls (programs right on main) are not added, except the three of the second ruling (Q7).

| Unit | Program under `tests/ui/` | From | Main, release build |
|---|---|---|---|
| 1 | `run/effects/outer_continuation_from_a_stateless_clause` | g3 | wrong output or crash; `--debug`: "an object is not of the expected kind" |
| 1 | `run/effects/outer_continuation_from_a_long_clause` | a09 | same |
| 1 | `run/effects/outer_continuation_beside_a_kept_one` | a12 | same |
| 1 | `run/effects/outer_continuation_from_a_never_clause` | a03 | internal error |
| 1 | `run/effects/outer_continuation_from_a_never_clause_on_tail_paths` | a04 | internal error |
| 1 | `run/effects/outer_continuation_from_a_stateful_clause` | g1 | runs right; only the assertion build fails |
| 1 | `run/effects/continuations_of_three_handlers` | a06 | runs right; only the assertion build fails |
| 1 | `run/effects/shadowed_handler_in_a_dropped_function` (F10) | m1 | runs right; fails only without `optimize` |
| 2 | `run/linearity/lin_data_without_a_resource_as_an_argument` | b3 | internal error |
| 2 | `run/linearity/lin_data_without_a_resource_as_a_result` | b4 | internal error |
| 2 | `run-fail/panic/lin_data_without_a_resource_in_polymorphic_recursion` | b5 | internal error |
| 2 | `run/linearity/lin_struct_without_a_resource_in_a_pair` | p10 | runs right; only the assertion build fails |
| 2 | `run/linearity/wide_environments_of_resources` (Q7) | the reviewer's `p/w1.em` | runs right (control) |
| 2 | `run/linearity/wide_environment_in_a_uniform_instance` (Q7) | the reviewer's `p/w2.em` | runs right (control) |
| 2 | `run/linearity/record_with_one_resource` (Q7) | projection and update, at a fixed type and at a type variable | runs right (control) |
| 3 | `run-fail/panic/fused_scrutinee_before_a_diverging_arm` | a3 | internal error ("no entry found for key") |
| 3 | `run-fail/panic/diverging_call_in_a_var_scope` | k6 | same |
| 4 | `run/patterns/guards_that_yield_over_a_lin_value` | z2 | internal error |
| 5 | `run/data/struct_that_shrinks_at_an_instance` | l5 | runs right; only the assertion build fails |
| 5 | `run/data/struct_that_shrinks_with_unit` | l4 | same |
| 6 | `run/effects/unreachable_struct_of_a_never_operation` (F3) | h3 | internal error |
| 6 | `run/borrow/unit_lent_by_a_jump` | n11 | internal error |
| 6 | `run/borrow/unit_lent_by_a_tail_call` | t02 | internal error |
| 7 | `run/kinds/closure_captured_across_a_diverging_branch` | n9 | internal error |
| 7 | `run/kinds/once_functions_in_a_rebuilt_closure` | u6910 | internal error |
| 8 | `run/linearity/con_captured_by_a_continuation` (F12) | r5 | runs right; fails only without `optimize` |
| 9 | `run/effects/state_result_of_unit_in_a_uniform_instance` | f18: returned, in a pair, in a list, dropped, through two handlers | runs right; only the assertion build fails |

**Without `optimize`:** `crates/eml_cli/tests/unoptimized.rs` (`a_program_prints_the_same_without_optimize`) lowers a list of UI programs with `lower_from(core_until(.., Pass::Translate))`, runs them and compares the output with that of the optimized program. Its list holds the F10 and F12 programs. V: the first fails on main and is right from unit 1; the second fails up to unit 7 ("`c.1` (lin) is duplicated") and is right from unit 8.

**REPL:** `crates/eml_cli/tests/repl/declarations/clause_copy.repl` (unit 1): the clause copies `plain$handle0$pick{1=…}` and `counted$handle0$pick{1=…}`, without and with state, are made by the declaring inputs and reached by five later ones; the transcript run uses the debug comparison of appended code and ends with `no leaks`. The clause bodies are long so that the copies are not inlined (V: `eml debug lir --after reuse` of the same program shows both functions).

**Q7's update.** An update that reads the only resource field is not a valid program: the checker refuses overwriting a linear field (E3004) and reading the record again inside its own update (E3002) (V). The program therefore overwrites the `Unr` fields and lets the update move the resource, which is the site where `drop_unbound` stood. Main has related programs already: `projection_takes_the_only_linear_field`, `wide_captures`.

**Unit tests:** `data::the_resource_of_a_single_constructor_type_is_the_join_of_its_fields` (unit 2, `eml_types`, Q7: 13 types; phantom argument, argument only under an arrow, `once` arrow, `: Lin` record, nested, recursive and tuple types; the field types are read from the pattern variables that take the constructor apart; V: fails when a `once` arrow is not counted, and when every argument is counted), `a_resource_does_not_come_from_an_annotation` (unit 2, `eml_types`; compares `resource` with `linearity` over its table), `an_environment_takes_the_marks_of_its_fields` (unit 2), `an_uncounted_variable_is_lent_without_being_borrowed` (unit 6: jump and tail call, the `unit` variable accepted and the counted one refused), `only_unit_is_compatible_with_a_counted_repr_without_a_count` (unit 6).

## 6. Checks done and test changes

### Suites
- V: `cargo test --workspace -q` on a separate copy of each unit's tree, one after another: 37 test binaries ok, 0 failures, for each of units 1 to 9 (`s4/logs/unit-test-<n>.log`). Units 2 to 9 ran on the final trees; unit 1 did not change since its run.
- V: `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `nix/crate-graph.sh --check`, `nix/recursion.sh --check` on each of the nine trees: exit 0 (`s4/logs/clippy-<n>.log`).
- V: the test programs of units 2 to 7, except the three controls of Q7, were seen to fail first: they fail on the build of the unit before; those of unit 1 on main; that of unit 8, without `optimize`, on unit 7; that of unit 9 on unit 8.
- V: every program of `s4/repros` (without x1) and `s4/audit`: same, right output in the release build and the release build with debug assertions, each with and without `--debug` (`s4/logs/classify-r2.log`). The reviewer's probes show no internal error or assertion.
- **Checked and fast mode, `std`:** the UI tests (`ui::`) run each program in checked mode and again in fast mode and compare (`assert_fast_mode_agrees`). So the whole UI suite, with the `std` programs, ran in both modes for every unit.
- **Optimized against plain:** the generator's `check` on the 524 programs of `tests/ui/run` that import no module with outside effects: 481 "the runs agree"; the other 43 are files of multi-module programs, which `check` cannot load (`s4/logs/checkui.log`).
- Miri: not run. None of the changed crates (`eml_types`, `eml_hir`, `eml_core_ir`, `eml_lir`, one function of `eml_native`, tests of `eml_jit` and `eml_cli`) is one the repository runs under Miri.

### Run-time cost
Instruction counts (valgrind, one worker), which do not depend on the load of the machine.

| Program (`s4/micro/`) | main | main again | unit 1 | all units |
|---|---:|---:|---:|---:|
| `resume_plain`: unspecialized handlers without state, resume in a non-tail position | 5918.76 M | 5918.76 M | 5846.68 M (0.988) | 5846.63 M (0.988) |
| `resume_state`: the same with state | 5960.60 M | 5960.60 M | 5960.67 M (1.000) | 5960.64 M (1.000) |
| `guard_whole`: a guarded arm takes the whole value | 97.85 M | | | 41.85 M (0.428) |
| `guard_drop`: a guarded arm drops it | 116.25 M | | | 115.46 M (0.993) |

- **`bench/*.em`** (V, `s4/ir/{base,r2}-final.txt`, run part = run minus `--load-only`): every row within 1.2% except the four named below; load part 0.984 to 1.002. The final LIR of 49 of the 59 programs is byte-identical to main's; in the other ten only the EP helpers differ.
- **The rows above 2%.** Repeated runs of one build with one command line agree to within 0.005 M (V, five runs each of three rows, `s4/ir/rep-*.txt`). Four rows differ more between main and all units: `par_tabulate_int` 1.104 M → 1.302 M (+18%), `sieve_var` 5.73 M → 5.86 M (+2.3%), `empty` 0.03 M → 0.05 M, `pfib_coarse` 1.05 M → 1.00 M. The other two rows of the review are now 0.989 (`par_reduce`) and 0.996 (`push_fold_by_hand`).
  The difference is a fixed amount per process, of either sign. It depends on the build, the command line and the environment, and not on the size of the work. Run minus load, all units minus main:

  | Program | How the size is given | 1x | 10x | 100x |
  |---|---|---:|---:|---:|
  | `par_tabulate_int` (8,192) | argument, reviewer's run | +247,338 (+22.6%) | +250,057 (+2.4%) | +250,477 (+0.25%) |
  | same | argument, my run | +74,039 (+6.7%) | +80,152 (+0.78%) | +79,989 (+0.08%) |
  | same | in the source, my run | -210,853 (-18.3%) | -215,208 (-2.1%) | -94,726 (-0.09%) |
  | `sieve_var` (20,000) | argument, reviewer's run | -102,560 | -103,273 | |
  | same | argument, my run | -46,973 (-0.80%) | -46,032 (-0.08%) | |
  | same | in the source, my run | +79,564 (+1.4%) | +94,280 (+0.16%) | |

  My runs: V, `s4/sweep.sh`, `s4/sweep.py`; the counts per function are in `s4/cg/sweep-*.out`. In them the difference lies in glibc's `malloc` and `free` paths, up to 0.01 M in `memcpy`, and at most 0.003 M in everything else: the compiler leaves another free list, and the run part inherits it.
  **Sentence for the user:** the rows above 2% are a fixed amount per process in the C allocator, at most 0.25 M instructions in either direction, not a cost per step; `par_tabulate_int` shows +18% only because its run part is 1.1 M instructions at the default size.
- **Gates** (V): `bash bench/compile.sh` → exit 0; `bash bench/compiler.sh` → exit 0, run Ir ratio per doubling 2.01, RSS ratio 1.94 to 1.96. No gate of either script reads wall-clock time (V: read); other agents were running, so ignore their seconds columns. Load counts of the 345 rows of `compile.sh` against the table main has in `benchmarks.md`: 0.925 to 1.015.
- **Unit 9:** one debug assertion and documents; no load or run cost, so the counts of units 1 to 8 stand (I).
- `bench/heap.sh` was not run: no file of `eml_heap` or `eml_runtime`, which it measures, changes in any unit (V: diff).

### Generator
V (`s4/logs/fuzz-9401.log`), S2's finished generator (`s2/eml_fuzz` of 00:41) on the final tree, release build with debug assertions, `run --seed 9401 --seconds 1200 --jobs 8 --shrink 60`: 17,528 programs, **0 findings**, exit 0. 52% have a `mask`, 44.7% `multi`, 29.6% take a value apart twice, 21.9% polymorphic recursion, 49.2% yield at run time, 42.8% unwind, 18.3% run a task on another worker. The machine was shared, so the number of programs per second means nothing; the result does not depend on it.
V (`s4/logs/fuzz-77001-r6.log`): the same on the tree of units 1 to 9 before the tests of Q7, which change no code of the compiler, seed 77001, 6,000 programs, **0 findings**; index 3259 (F18) is one of them.
On the tree of round 1 (the same eight units without D-S4-12 and the tail-call half of F11): seeds 9201 (42,811 programs) and 9101 (39,445), 0 findings.
What it does not make, and so does not show: records, classes with their own instances, arrays, `std.Heap`, `Stream`, C functions, the REPL. B-1 of the review (t02) and F16 were found by reading, not by a campaign.

### Test changes

Names are `file::test`; files without a path are in `crates/eml_core_ir/tests/`. In every unit `ui__run_counts` and `SCOPE` in `crates/eml_cli/tests/aot.rs` grow with the new programs.

**Unit 1.**
- Deleted, because what they test is gone:
  - `instances::continuation_wrappers_are_per_type_instances`
  - `origins::a_resume_becomes_an_apply_with_its_origin`
  - `translate::a_partial_continuation_is_wrapped_with_the_state_wrapper`
  - `translate::a_dropped_continuation_is_not_wrapped`
  - the case "expected `apply` after `yields`, found `resume`" in `text::a_yields_mark_on_anything_but_apply_is_an_error`
  - the case "a resume remains after the evidence pass" in `effect_instructions` of `verify.rs`
- Renamed, with a changed value:

  | Old | New | Value |
  |---|---|---|
  | `translate::a_continuation_passed_to_a_function_is_wrapped` | `…_is_the_function_value` | `closure "$cont$@[Int, Int]"(k.1)`, then `call twice(c.3)` → `call twice(k.1)`; the dump of `$cont$` goes |
  | `translate::as_names_of_a_continuation_take_their_own_form` | `translate::as_names_of_a_continuation_name_one_value` | two forms → one variable |

- Expected values, one scope: in every Core IR dump with a handler, `resume k(v, s)` → `apply k(v, s)`, `resume k(v, ())` → `apply k(v)`, `handle E((), …)` → `handle E(…)`; after EP, the two helper families; copies of clauses `<g>{k}{i=…}` → `<g>{i=…}`, `<g>{k}` → the clause itself. This touches tests of `text`, `verify`, `origins`, `translate`, `evidence`, `optimize`, `boxing`, `src/evidence/tests.rs` and `src/optimize/handlers/tests.rs`. Beyond that scope (program or value):

  | Test | Old | New |
  |---|---|---|
  | `text::a_mask_on_handle_perform_or_a_non_call_is_an_error`, `text::a_clause_call_takes_no_mask` | "a mask is only on call, apply, resume and par" | "a mask is only on call, apply and par" |
  | `boxing::shared_wrappers_are_never_called_directly` | `$op$`, `$con$`, `$cont$` | `$op$`, `$con$` |
  | `evidence::the_ep_helpers_keep_their_names` | six names, program `mask_multi.em` | eight names, program `mask_behind_state.em` |
  | `evidence::clause_local_function_resumes_once` | short `finish`, handler in place | value unchanged; the program changes: the body is hidden behind `hide`, and `finish` has 40 more lines, because a short one is now inlined and the clause then ends in a tail resumption |
  | `evidence::evidence_is_lin_evv_is_unr_and_state_is_poly` | the handler has no state | the handler has a state (`from 1`), so that the dump still shows the state's variables |
  | `crates/eml_lir/tests/unwind.rs::ep_helper_names_only_the_ep_helpers` | six names | eight names |
  | `crates/eml_cli/tests/bench.rs` | `scripts/deploy: 139`; two hashed names of `csv2jsonl` | `140`; two other hashes |

- Mechanical: the hand-written helper trio takes the names EP emits with state (`prompt$state`, `resume$state`, `rewind$state`) in `eml_jit/tests/{checked,effects,par,raise}.rs`, `eml_jit/tests/ir/{mask,multi_resume}.lir` and `eml_lir/tests/verify.rs`, with two messages that quote them; `common::core_output` is shared by `masks.rs` and `unoptimized.rs`.

**Unit 2.** No deletion. `lin` → `unr` for `: Lin` data without a resource:

| Old name | New name (— = kept) | Changed value |
|---|---|---|
| `crates/eml_types/src/store.rs::linearity_or_poly_reads_a_relative_type_without_stopping` | `a_resource_does_not_come_from_an_annotation` | the table is kept and reads `resource`; `(a, FileIn)`: `Lin::Poly` → `Lin::Lin`. New rows `Token` and `Held Int` `Unr`, `Held a` `Poly`, `Held FileIn`, `Open` and `Once` `Lin` |
| `translate::a_lin_environment_of_unr_fields_is_dropped_after_it_is_opened` | `translate::an_environment_takes_the_marks_of_its_fields` | `finish.0: obj lin` → `obj`; its `drop` goes |
| `translate::taking_only_unr_fields_out_of_a_lin_value_drops_it` | `translate::projecting_from_a_lin_value_without_a_resource_drops_nothing` | `l.0: obj lin` → `obj`; its `drop` goes |
| `translate::a_lin_struct_without_rc_leaves_is_unr_and_its_owner_is_dropped` | `translate::a_lin_type_without_a_resource_is_unr` | `take`, `take_name`, `rewrap`: `j.1: obj lin` → `obj`; `drop j.1` goes, or becomes a `release`; `take` borrows `j.1`; `rewrap` returns `tobj` instead of `tobj lin` |
| `perceus::a_field_projected_from_a_linear_value_is_dupped_before_the_drop` | `perceus::a_field_projected_from_a_lin_value_without_a_resource_moves_out` | `l.1: obj lin` → `obj`; `dup f.3` and `drop l.1` → `release l.1 Ledger #0(f.3, …)` |
| `translate::a_lin_enum_variable_is_unr` | — | `o.0: tobj lin` → `tobj`; two `drop`s go |
| `translate::a_leaf_below_a_guard_drops_a_value_without_linear_fields` | — | `d.0: obj lin` → `obj`; three `drop`s and the rebuilt `con` go |
| `perceus::a_projected_linear_field_moves_out_with_a_release` | — | `j.1: obj lin`, `f.3: tobj lin` and the result lose `lin` |

Only the comment changes in `translate::taking_only_unr_fields_out_of_a_lin_struct_drops_nothing`. Mechanical: `externs::every_extern_function_row_has_the_marks_of_its_std_signature` compares with `resource`; its helper `declared_mark` goes.

**Units 3, 4, 6.** No existing test changes (new ones: section 5).

**Unit 5.** `translate::a_scheme_variable_is_a_tobj_leaf`: `layout Wide { Wide(obj), Gone }` → `Wide(tobj)`.

**Unit 7.** No expected value changes. `tests/ui/run/effects/struct_result_while_yielding.em` gets its functions from a recursive function: the better block merging inlined `pair_of`, and `data::the_yielding_struct_program_releases_the_dummy` needs its yielding form.

**Unit 8.** Unused `let`s disappear, so later variables get smaller numbers:

| Test (names kept) | What goes, or the changed check |
|---|---|
| `translate::lower_until_stops_after_the_named_pass` | `const "unused"` |
| `translate::a_constructor_bound_by_let_is_known_later` | `con Option #1(x.0)` in `unwrap`; `con Job` in `finish`; `con core.Prelude.Option #1(xs.0)` in `go`; the unused pair in the third function |
| `translate::externs_are_called_by_their_canonical_name` | the program uses its values |
| `translate::a_condition_true_on_every_path_meets_at_one_block` | `const "other"` |
| `translate::a_generic_update_keeps_the_fields_at_their_instantiated_types` | `con Box #0(f.2, 2)` |
| `translate::a_non_returning_call_drops_the_open_file_first` | `const "b"` |
| `crates/eml_cli/tests/api.rs::compile_with_core_until_stops_after_the_named_pass`, `crates/eml_test_support/tests/support.rs::core_until_stops_after_the_named_pass` | look for `call twice(` after translate and its absence after optimize, instead of `"unused"` |

**Unit 9.** No expected value of an existing test changes (V: all snapshots byte-identical), except the counters `ui__run_counts` and `SCOPE` (`effects` 107 → 108).

## 7. Risks and open points

- **For the user (ruling, U5):** a `data D : Lin` without a resource is `unr` in the IR; checked mode no longer reports a second reference to such a value.
- **Marks of a rebuilt closure (F8).** The captures' marks come from the lifted function's parameters. If one were `lin` where the closure's type is `unr`, the verifier would refuse the program (not unsafe). Not seen. If the generator reports it, `con_shape` refuses that shape.
- **The inliner's argument rule** asks for equal marks though "at most" is enough, as in block merging. Relaxing it changes 6 tests that rely on calls staying (V). The rule stays.
- F1 at a call with a `mask` or inside a `par`: read, not tried by hand; the campaigns contain both.
- F15 stays: a well-typed program can make the compiler run out of memory (3.9), as on main. A stop at the limit of memory or time stays a failure of the generator's job (second ruling, Q8); the bound on the shape (`GROWING`) keeps F15 from showing.
- `bench/scripts.sh`, the profiling build and AddressSanitizer were not run on the prototype. The Close of the stage remeasures.

## 8. Conformance criteria

| # | Criterion | Check |
|---|---|---|
| 1 (C1) | MUST: `k` is an ordinary function value with the arity of its surface type. MUST NOT: any instruction, keyword, Repr, wrapper or name that treats a continuation differently | `grep -rnE 'Call::Resume|\$cont\$|ContinuationForm|keeps_k\b|clause_with_k\b' crates docs --exclude-dir=reports --exclude-dir=briefs` → empty; `grep -n resume crates/eml_core_ir/src/text.rs` → empty; the audit programs |
| 2 (C2) | MUST: an `apply` that translate writes is kept, or rewritten by `known::apply_known`; the ones EP writes have the fixed lists of 3.1. MUST: a function value built for `k` has exactly the arity of `k`'s surface type. MUST NOT: a pass that writes the arguments of an `apply` from statefulness, or changes whether `init` is present. `stateful` may only select a helper family, say how to read a tail `apply` of the own `k`, or say whether a copy the pass builds carries a state | the debug assertion in `handle_value`; review against the table in 3.1 |
| 3 (C4) | MUST: a mark from a type is `TypeStore::resource`; a generated owner has the join of its fields' marks. MUST NOT: read `: Lin`, a Repr or a layout for it. MUST: `resource <= linearity`, asserted for every interned type | `grep -rnE 'linearity_or_poly|declared_mark|mark_by|drop_unbound' crates docs` → empty; b3, b4, b5, p10, `wide_captures.em`; review of the texts named in 3.2, because the grep finds only names |
| 4 (C5) | MUST: every lending rule of borrow, Perceus and the verifier asks `VarInfo::counted`, or reads the Repr first | the table in 3.6; the two unit tests of unit 6 |
| 5 | MUST: no two variables that own the same non-`unr` value are alive across a guard call; `dropped_before` alone decides which recorded drops an instance has; the layout field Repr does not depend on struct limits at one instance | z2; k6, a3; l4, l5 |
| 6 | MUST: the outputs of translate and optimize hold no unused pure `let`. MUST NOT: any step between `core_until(input, Pass::Translate)` and `lower_from`, nor a flag or clean-up that only the generator uses | the debug assertion of 3.8; `unoptimized.rs` |
| 7 (C3) | MUST NOT: release-build asserts on the continuation table, or any check that exists because a continuation is special | review; the two asserts of main's translate are deleted in unit 1 |
| 8 | MUST: the final LIR of the `bench/*.em` programs differs from main only in the EP helpers | `eml debug lir --after reuse` before and after, `diff` |
| 9 | MUST: every use of a `()` result that the copy drops becomes `()`, whatever the Repr of its variable | the program of unit 9 in the test build |
