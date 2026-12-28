# Units 1 to 11, with 5b

Each unit is one commit with the workspace green. It carries its own spec and docs text and its own changes to tests. Definitions, rules, criteria and docs text are in `rows.md` and `masks.md`; the changes to tests are in `tests.md`. Line numbers are those of commit 2ef9f1251.

**Prototype.** The numbers in these files were measured on an uncommitted prototype of units 1 to 10 together, not split by unit. These files are complete without it. It had no docs, no tables in `nix/`, no hand-written expected values and none of the tests marked "to write" in `tests.md`. On it, `bench/compile.sh`, `bench/compiler.sh`, `bench/heap-gate.sh` (+0 instructions), Verus, the two Miri lines of unit 7 in both flag sets, `eml_jit` in release and the 65 `aot::` tests passed; the workspace tests and the profiling build failed only in the expected values of `tests.md`. Not run: macOS, Windows, the sanitizers, and the guard-size depth cases outside the list of unit 3 and the new rows.

**Boundaries.** Units 2 and 4 were tried alone, and the state after unit 9 was built and tested. The boundaries between units 6, 7, 8 and 9 are inferred. If one does not hold, move the smallest piece into the later unit and say so in the commit message.

| # | Content | Depends on | Difficulty |
|---|---|---|---|
| 1 | `TypeKind::Fn` holds a `RowType` | - | standard, mechanical |
| 2 | `Context::effects` with `EffectFacts` | - | standard, mechanical |
| 3 | `EffectSet`, `EffectRow`; six catalogue rows | 1, 2 | hard: the core of the stage; a wrong mask is memory unsafety |
| 4 | remove `row_alias`, `shared_rows` | 3 | standard, deletion |
| 5 | `WrittenLabels`; `allowing_arrow`; rows `wide_row_instances`, `wide_row_method` | 3 | standard |
| 5b | the type arguments of a row are a shared slice | 5 | standard |
| 6 | mask table per program, interned once per body | 3 | standard: text format and verifier, wide but mechanical |
| 7 | run-time form of a mask | 6 | hard: `unsafe`, pointer provenance, `eml_heap` |
| 8 | the mask as a value; guard of `wide_row_live` | 7 | hard: a verifier rule stands between the IR and an unchecked dereference |
| 9 | bounded data names in CLIF text | 7 | standard, display only |
| 10 | name hash; row `wide_row_nested` | 3 | hard: "same name, same code" rests on it |
| 11 | Close | all | standard |

Unit 9 and the per-body part of unit 6 may be dropped without breaking another unit. Units 1 to 5 go first because the guard case of `wide_row_live` takes 34 s after unit 3 and 81 s without it. `DIGEST` and the mask tests change twice (units 6 and 8); `abi::ID`, the order of labels and the `@#` names change once each (units 7, 3, 10).

**Common checks**, every unit, in `nix develop .#base` from the repository root:

```sh
cargo test --workspace -q                       # 0 failures
cargo clippy --all-targets -- -D warnings       # exit 0
cargo fmt --check                               # exit 0
bash nix/recursion.sh --check                   # exit 0
bash nix/crate-graph.sh --check                 # exit 0
```

"**No expected value changes**" means that `git diff --stat HEAD~1 -- '*.snap' 'crates/*/tests/golden'` prints nothing.

## Unit 1: a row type in `TypeKind::Fn`

- Work: `TypeKind::Fn { param, lin, row: RowType, ret }` with today's `RowType { effects: Vec<EffectLabel>, tail }`, in place of the separate `effects` and tail fields.
- Files: `eml_types/src/store.rs` and every match on `TypeKind::Fn` in `eml_types` and `eml_core_ir`; `eml_core_ir/tests/externs.rs`.
- Check: no expected value changes.

## Unit 2: the facts of an effect

- Work: `Context::effects: ItemMap<EffectDef, EffectFacts>`, `EffectFacts { external, multiplicity }` with a method `may_yield()`, only these two fields. Removes `extern_effects`, `effect_multiplicities`, `is_extern_effect`, `Context::may_yield`.
- Files: `eml_types/src/context.rs` and its readers.
- Checks: no expected value changes; `grep -rnwE "extern_effects|effect_multiplicities|is_extern_effect" crates/eml_types` prints nothing.

## Unit 3: effect sets and rows

**Work**: `rows.md` sections 3 to 6, except `Written`, `Context::written`, `WrittenLabels`, `allowing_arrow` (unit 5) and `EffectSet::counts` (unit 10). `EffectFacts` gets `key`, `arity`, `scoped`. Removed: `AmbientRow`, `CalleeRow`, `resolved_labels`, `skip_links`, `row_link`, `LabelCounts`, `Pairing`, the per-effect limit map.

- `row_alias` stays until unit 4 and keeps its meaning. Body: assert that the set is not empty; `let var = self.fresh_row_var(); self.row_vars[var].binding = Some(row); var`. `shared_rows` returns the row itself for an empty set, else `Row::end(Tail::Var(table.row_alias(row)))`.
- `written.rs::lower_labels` still reads `&[EffectRef]` and calls `Table::row`. `allowing_arrow` keeps its scan.
- `test_context()` declares `effect Cell a` and a function with one `var`; `Context::{cell, var}` (`#[cfg(test)]`) find these two effects. Unit tests that gave `IO` a type argument use `cell()`; tests that scoped `Panic`, `IO` or `Log` use `var()`.

**Files**: `eml_types/src/effects.rs` (new), `context.rs`, `table/*`, `shape.rs`, `shape/fields.rs`, `store.rs`, `written.rs`, `lib.rs`, `carry.rs`, `data.rs`, `diverge.rs`, `ffi.rs`, `uniform.rs`, `check/{body,handle,heap,inclusion,input,mod,query,report,scope,var}.rs`; `eml_core_ir/src/translate/{names,instances,mod}.rs`; `eml_cli/tests/depth/shapes/{flat,mod}.rs`; `eml_cli/tests/aot.rs` (`SCOPE`); `nix/recursion.sh`; the docs of `rows.md` section 7.

**Tests first**

1. The two UI tests of "UI programs" below. Before the change the first gives E2001 at the two calls in `go_reversed`, and the second gives E2001 only at the two calls in `go`.
2. The rows `wide_row_handles`, `wide_row_join`, `wide_row_half`, `wide_row_record`, `wide_row_missing`, `row_arg_projections`, in a scratch worktree of the parent commit with all six at `Gated(1_024)`. Never commit that size. `bash bench/compile.sh --only '^cat_(wide_row_(handles|join|half|record|missing)|row_arg_projections)$'` exits 1, and its failure list names **all six** rows.

**Checks**

- `grep -rnwE "AmbientRow|CalleeRow|resolved_labels|skip_links|row_link" crates/eml_types crates/eml_hir crates/eml_core_ir docs/spec docs/implementation` prints nothing. (`eml_native/src/origins.rs` has an unrelated `CalleeRow`.)
- The `--only` command above at the final sizes: exit 0. If only `wide_row_record` fails, move that row to unit 5: that it passes before unit 5 is inferred.
- `cargo nextest run -p eml_types --release --run-ignored only -E 'not test(/^scaling::/)'`: 0 failures. It includes the 200,000-seed comparison.
- `cargo nextest run --release -p eml_types --test integration --run-ignored ignored-only -j 1 scaling::`: 0 failures. These are time tests; side by side they can fail by chance.
- `cargo test --release -p eml_cli --test integration -q -- --include-ignored --test-threads 1 effects_limit depth::guard::wide_row depth::guard::row_arg depth::guard::effect depth::guard::label depth::guard::open_label depth::guard::deep_label depth::guard::nested_label`: 0 failures, about 7 minutes. Release and one thread only: a debug or parallel run reached 21.5 GB.

**Expected values**: `tests.md` section 2, unit 3. **Left to the implementer**: the wording of the Japanese docs.

## Unit 4: remove the row alias

- Work: remove `Table::row_alias`, `shared_rows`, `FieldNodes::rows`, their test, and the mention of `row_alias` in the header comment of `table/level.rs`. A field type takes the row argument itself.
- Files: `eml_types/src/table/*`, `shape/fields.rs`; types.md 392; architecture.md 374.
- Checks: no expected value changes; `grep -rnwE "row_alias|shared_rows" crates/eml_types docs/spec docs/implementation` prints nothing.

## Unit 5: written labels

- Work: `WrittenLabels` and `Context::written` (`rows.md` sections 3 and 4); `lower_labels` takes the arguments through `places`; `EffectRef` goes; `allowing_arrow` compares two sets (`rows.md` section 5). It is here because it needs `Context::written`: building the set per diagnostic would be as slow as the scan.
- Files: `eml_hir/src/hir.rs`, `lower/{handler,instance,types}.rs`, `pretty.rs`, `eml_hir/tests/externs.rs`; `eml_types/src/{written,context,effects,ffi,diverge}.rs`, `check/{mod,report}.rs`; `eml_cli/tests/depth/shapes/{flat,mod}.rs`; `nix/recursion.sh`; architecture.md.
- Tests first:
  1. In a scratch worktree of unit 4's commit, the row `wide_row_instances` at `Gated(4_096)` fails (inc about 3.5), and the row `wide_row_method` at its **final** `Gated(32_768)` fails (inc 3.2). At 1,024 `wide_row_method` is not red (2.1).
  2. The arm with `Cut::All` in `sums_and_differences_match_counts`: expected is a without every key that b has. It is green at once; check that it fails when the `Cut::All` leaf case returns the difference of the counts.
- Checks:
  - No expected value changes.
  - `grep -rnw "EffectRef" crates/eml_types crates/eml_hir crates/eml_core_ir docs/spec docs/implementation` prints nothing.
  - `bash bench/compile.sh --only '^cat_wide_row_(instances|method)$'`: exit 0.
  - `cargo nextest run -p eml_cli --release --run-ignored only -E 'test(/^depth::guard::wide_row_(instances|method)$/)'`: 2 passed.
  - `cargo nextest run -p eml_types --lib -E 'test(sums_and_differences_match_counts)'`: 1 passed.

## Unit 5b: shared type arguments

- Work: `EffectRow` holds its arguments as `Arc<[A]>`; an empty list takes `Arc::default()`; `concat` shares the slice of one side when the other has none. Since unit 4 every field type had its own copy of the arguments of the row argument (memory n*k).
- Files: `eml_types/src/effects.rs`, `table/{mod,row}.rs`, `check/{mod,input}.rs`, `shape/fields.rs` (test); types.md, architecture.md, status.md.
- Tests first: `shape::fields::tests::the_field_types_of_a_value_share_the_arguments_of_its_row_argument`. It fails when `concat` copies the slice (`to_vec`).
- Checks: the common checks; the ignored tests of `eml_types` and `scaling::` in release (`-j 1`); `bash bench/compile.sh --only '^cat_(wide_row|row_arg)'` exits 0, and no row is more than 2 % above unit 5 in instructions at its largest size.
- No catalogue row: the program that shows the memory (`pfields`, `rows.md` section 8) stays quadratic in instructions because of the export.
- No expected value changes.

## Unit 6: one mask table per program

- Work: `masks.md` section 3 except the atom, and the parts of section 2 marked unit 6. Uses keep today's forms: `prim evv_mask[#0](w)` and helpers named `mask$[..]`. Delete `MaskFault` and `mask_faults`; `check::masks` replaces them in both `verify_at`. The per-body part saves about 3 % of the load of a function that has an n-item mask and is used at n types; it has no gate.
- Files: `eml_lir/src/{check,lib,syntax,text,verify}.rs` and its tests; `eml_core_ir/src/{text,verify}.rs`, `translate/mod.rs` and its tests; `eml_types/src/lib.rs`, `check/mod.rs`; `eml_jit/tests/{effects,append,evidence}.rs`, `tests/ir/mask.lir`; `eml_cli/tests/seam/sample/*.lir`, `src/seam.rs` (`DIGEST`), `tests/aot.rs` (`SCOPE`); lir.md, core-ir.md.
- Tests first:
  1. UI `mask_of_many_effects` ("UI programs" below). It passes before the change too. It goes in here so that units 7 to 9 change the mask under it.
  2. The reader tests: `text::mask_lines_are_numbered_by_first_use` for the new place of the lines; new `text::a_repeated_mask_list_is_refused` and `text::an_unused_mask_is_accepted`.
- Checks:
  - `cargo nextest run -p eml_lir -E 'test(/^text::(a_repeated_mask_list_is_refused|an_unused_mask_is_accepted|mask_lines_are_numbered_by_first_use)$/)'`: 3 passed.
  - `cargo nextest run -p eml_cli -E 'test(=ui::run::effects)'`: passes.
  - `git grep -nE 'MaskFault|mask_faults' -- crates docs ':!docs/plans'` prints nothing.
- Expected values: `tests.md` section 2, unit 6.

## Unit 7: the run-time form of a mask

- Work: `masks.md` sections 4 and 5 and the parts of section 2 marked unit 7. The text of the IRs does not change. The `REEXPORTS` table of `nix/crate-graph.sh` gets `crates/eml_runtime/src/image.rs: pub use eml_heap::MaskItem as MaskRow;`.
- Files: `eml_heap/src/heap/ctx.rs`; `eml_runtime/src/{abi,constants,effects,entries,image,run,session}.rs`, `tests/run.rs`; `eml_native/src/lower/{consts,effects,names}.rs`, `tests/abi.rs`; `eml_jit/tests/effects.rs`, `tests/common/native.rs`; `nix/crate-graph.sh`; native.md; object-model.md. The comments that describe a mask's slot or its bytes change in `image.rs`, `run.rs`, `constants.rs`, `session.rs` and at the head of `lower/consts.rs`. Read `crates/eml_heap/CLAUDE.md` first.
- Test first: `masks_under_awkward_effect_names_have_their_own_data`. The program declares the effects `A`, `B`, `C`, has the table `mask #0 = [<items>]`, `mask #1 = [C]`, and a function that applies both masks with `prim evv_mask`, in the form of the text before unit 8. After parsing, `C` is renamed in memory. Cases (new name, items): (`A, B`, `A, B`), (`A@1`, `A@1`), (`A*2`, `A*2`), (`1:A`, `A`). Each load succeeds and the machine has two data symbols that begin with `m:`. With today's key the first three fail with `Duplicate definition`; the fourth passes today and guards the length prefix of the new key.
- Checks:
  - `cargo verus verify -p eml_heap`: 0 errors.
  - `verusfmt --verus-only --check $(git ls-files 'crates/eml_heap/src/*.rs')`: exit 0.
  - `bash bench/heap-gate.sh <commit of unit 6>`, after the commit, in the stage's own worktree (the script refuses a tree with untracked files; do not delete those of the main tree): exit 0. The expected sum over the gated rows is +0 instructions.
  - For each of `F="-Zmiri-strict-provenance"` and `F="-Zmiri-strict-provenance -Zmiri-tree-borrows"`:
    - `nix develop .#miri -c env MIRIFLAGS="$F" cargo miri test -p eml_runtime --lib -- entries:: census:: constants:: stack:: exec:: limits:: rows::task:: rows::region:: par:: image:: run::c_data::`: 0 failed, 11 to 13 minutes.
    - `nix develop .#miri -c env MIRIFLAGS="$F" cargo miri test -p eml_heap trusted::`: 0 failed; `user` at most 280 s, and 365 s with Tree Borrows (about 100 to 115 s seen).
  - `cargo nextest run -p eml_jit -E 'test(awkward)'`: 1 passed.
  - `git grep -n 'mask_bytes' -- crates docs ':!docs/plans'` prints nothing.
  - **Built apps**: `bash nix/runtime.sh`, `bash nix/runtime.sh --prof`, then `cargo nextest run -p eml_cli --run-ignored only --no-tests fail -E 'test(/^aot::/)'`: 65 passed.
  - **Profiling build**: `cargo test --config .cargo/prof.toml --target-dir target/prof -p eml_prof -p eml_sched -p eml_runtime -p eml_native -p eml_jit -p eml_cli -p eml_test_support -q`: 0 failures.
- Expected values: `tests.md` section 2, unit 7.

## Unit 8: the mask as a value

- Work: `masks.md` section 2 (unit 8), the atom of section 3, and the rules of section 9, G-S2-1 to G-S2-3, G-S2-8, G-S2-9. The catalogue: `wide_row_live` gets the guard 65,536.
- Files: `eml_extern/src/lib.rs`; `eml_lir/src/{boxing,canon,check,flatten,lib,prim,reuse,syntax,text,verify}.rs` and tests; `eml_core_ir/src/{builder,text,verify}.rs`, `evidence/{handlers,helpers,mod,split,tests}.rs`, `optimize/{blocks,yields}.rs` and tests; `eml_native/src/lower/{consts,data,effects,function,mod,unwind}.rs`; `eml_runtime` (the token `mask` stays); `eml_jit/tests/*`; `eml_cli/tests/{seam.rs, citations.rs, depth/mod.rs, depth/shapes/mod.rs, seam/sample/*.lir}`, `src/seam.rs` (`DIGEST`); lir.md, core-ir.md, native.md; testing.md, architecture.md, status.md in docs/implementation. In `citations.rs:476` the comment quotes the old form; quote `unpack v L #t[k](f)`.
- Tests first:
  1. `depth::the_text_of_masked_calls_grows_with_the_program`, in `depth/mod.rs`: write `flat::wide_row_live` at 64, 128 and 256, load it as the other cases do, and take the byte lengths of `dump_core(Pass::Evidence)` and `dump_lir(Pass::Reuse)`. Require `(len(256) - len(128)) / (len(128) - len(64)) < 2.2` for both. Before the change: 3.10 and 3.06. After: 2.00 and 1.99.
  2. The verifier tests and the capture test of `tests.md` section 3. In a verifier test, first accept a correct program built from the same frame, so that a mistake in the frame cannot hide the rule. Use the final `verify`: `verify_lowered` accepts many of the wrong uses before boxing.
- Checks:
  - `git grep -nE 'EP_MASK_PREFIX|MaskFault|Immediates|mask\$\[|evv_mask\[' -- crates docs ':!docs/plans'` prints nothing.
  - `cargo nextest run -p eml_lir -p eml_jit -E 'test(/^verify::a_mask/) or test(captured_mask) or test(a_clause_parameter_is_not_a_mask) or test(an_entered_function_takes_no_mask)'`: 5 passed. Remove each rule once and see its test fail: `mask` a context Repr, `mask` compatible only with itself, `check::masks` called.
  - `cargo nextest run -p eml_cli -E 'test(the_text_of_masked_calls)'`: 1 passed.
  - `cargo nextest run -p eml_cli --release --run-ignored only -E 'test(=depth::guard::wide_row_live)'`: passes (34 s, 1.6 GB).
  - `bash bench/compile.sh --only '^cat_wide_row_live$'`: exit 0.
  - Built apps and profiling build, as in unit 7.
- Expected values: `tests.md` section 2, unit 8.

## Unit 9: bounded data names

- Work: `masks.md` section 6. `symbol_name` in `lower/mod.rs` calls `shown_data_name`; nothing else does.
- Files: `eml_native/src/lower/{names,mod}.rs`; native.md.
- Test first, in `lower/names.rs`: `a_long_data_name_is_shown_as_its_hash_and_head`. A name of 128 bytes is shown whole; a longer one as `#<32 hex>:<head>`; two long names with one head are shown differently; a string literal whose text is a shown form is shown differently from it; a head never splits a character.
- Checks: `cargo nextest run -p eml_native --lib -E 'test(a_long_data_name_is_shown)'`: 1 passed. `git grep -n 'shown_data_name(' -- crates` shows the definition, one call in `lower/mod.rs`, and the test.
- Expected values: none change.

## Unit 10: the name hash

- Work: `masks.md` section 7; `EffectSet::counts` (`rows.md` section 3).
- Files: `eml_core_ir/src/name_hash.rs` (new), `fnv.rs` (deleted), `lib.rs`, `translate/{names,instances}.rs`, `optimize/specialize.rs`; `eml_types/src/effects.rs`; `eml_cli/tests/depth/shapes/{flat,mod}.rs`; core-ir.md, lir.md, status.md.
- Tests first:
  1. `name_hash::tests::the_hash_is_sha_256`, with the seven vectors.
  2. `translate::names::tests::a_row_hash_depends_only_on_its_own_labels`. The program declares `B`, `C a`, `D` and `f : (Unit -> <ROW> Unit) -> Unit`; the value is `args_hash` of the type of `f`. For the 12 rows (empty), `B`, `D`, `B, D`, `B, B, D`, `B, D, D`, `B, D | e`, `C Int`, `C Bool`, `C Int, C Bool`, `C Bool, C Int`, `B, C Int`: 12 distinct hashes; the same hashes when the effects `A`, `BA`, `CA` are declared too; `D, B` gives the hash of `B, D`.
  3. `translate::names::tests::a_set_of_another_check_has_the_same_hash`: check one text twice. The two sets of the row are not equal; `set_hash` of both through one `NameTable`, and `args_hash` of the declared type in both stores, are equal.
  4. The row `wide_row_nested` at `Gated(4_096)`, in a scratch worktree of unit 9's commit: `bash bench/compile.sh --only '^cat_wide_row_nested$'` exits 1 (583 / 1,878 / 6,777 M at 1,024 / 2,048 / 4,096, inc 3.78; after the unit 262 / 500 / 968 M, inc 1.97).
- Checks:
  - `cargo nextest run -p eml_core_ir --lib -E 'test(the_hash_is_sha_256) or test(a_row_hash_depends_only) or test(a_set_of_another_check)'`: 3 passed.
  - `git grep -n 'Fnv' -- crates/eml_core_ir/src` prints nothing.
  - `git grep -n 'Effects = 3' -- crates/eml_core_ir/src/name_hash.rs` prints one line.
  - `git grep -nE '<16 hex>|64字を超え' -- docs/spec/core-ir.md` prints nothing.
  - `bash bench/compile.sh --only '^cat_wide_row_nested$'`: exit 0.
  - `cargo nextest run -p eml_cli --release --run-ignored only -E 'test(=depth::guard::wide_row_nested)'`: passes (16 s, 772 MB).
- Expected values: `tests.md` section 2, unit 10.

## Unit 11: Close

Follow the ten steps of roadmap.md 「進め方」. Measure on the last code commit with nothing else running:

| Command | Table to replace |
|---|---|
| `bash bench/scripts.sh`, `bash bench/run.sh`, `bash bench/heap.sh` | benchmarks.md 「今の数値」, their tables |
| `bash bench/compile.sh`, exit 0 (about 16 min with `--jobs 10`) | the whole table, with nine more rows; the numbers of `cat_wide_row_live` (922 to 924) are replaced too |
| `bash bench/compiler.sh`, exit 0 | its tables |
| `bash bench/aot.sh`, and the sizes of built apps | the table of built apps and the table of app sizes |
| `cargo nextest run -p eml_cli --release --run-ignored only -E 'test(/^depth::/) - test(=depth::measure)'` | "約22分" in testing.md 1113, if it changes. The guard cases of this stage take about 160 s together |
| `cargo nextest run -p eml_cli --run-ignored only -E 'test(=depth::measure)'`, dev and release | testing.md 739, if the maxima change. The new shapes need 48 KiB in dev |

- The docs of `rows.md` section 7, "At the Close", and benchmarks.md: the program of `masks.md` section 7, "Known limit", beside those of `rows.md` section 8.
- status.md: check that lines 100 and 101 are gone and that the two new sentences are there.
- roadmap.md: remove line 50. Nothing else in `docs/` names `row-sharing` outside `docs/reports/`.
- CLAUDE.md does not change. Delete the stage's plan file and this directory.
- The commit message lists the changes of `tests.md` by kind.

## UI programs

`tests/ui/run/effects/label_arguments_in_name_order.em` (unit 3), output `ok`:

```
effect Aa a where
  aa : a -> Unit

effect Zz a where
  zz : a -> Unit

names_order : (Unit -> <Aa (Unit -> <e> Unit), Zz (Unit -> <IO | e> Unit)> Unit) -> Unit
names_order f = ()

names_reversed : (Unit -> <Zz (Unit -> <IO | e> Unit), Aa (Unit -> <e> Unit)> Unit) -> Unit
names_reversed f = ()

go : (Unit -> <Aa (Unit -> <IO> Unit), Zz (Unit -> <IO> Unit)> Unit) -> Unit
go h =
  names_order h
  names_reversed h

go_reversed : (Unit -> <Zz (Unit -> <IO> Unit), Aa (Unit -> <IO> Unit)> Unit) -> Unit
go_reversed h =
  names_order h
  names_reversed h

main : Unit -> <IO> Unit
main () =
  go (fn () -> ())
  go_reversed (fn () -> ())
  println "ok"
```

`tests/ui/check-fail/types/label_arguments_in_name_order.em` (unit 3): the same program with `<IO | e>` under `Aa` and `<e>` under `Zz` in both signatures `names_order` and `names_reversed`. E2001 at all four calls.

`tests/ui/run/effects/mask_of_many_effects.em` (unit 6), output `528`. A 32-item mask reaches native code and is applied. If the operations reached the inner handlers, the sum would exceed 1,000,000. For every k from 0 to 31 it has:

```
effect E{k} where
  op{k} : Unit -> Int

with{k} : Int -> (Unit -> <E{k} | e> a) -> <e> a
with{k} v f = handle f () with
  | fn op{k} () -> v
```

and once, with `{row}` = `E0, E1, .., E31`:

```
under : (Unit -> <e> Int) -> Unit -> <{row} | e> Int
under g () = g ()

hide : Int -> a -> <Panic> a
hide n x = if n == 0 then x else hide (n - 1) x

ask : Unit -> <{row}, Panic> Int
ask () = op0 () + op1 () + .. + op31 ()

main : Unit -> <IO, Panic> Unit
main () =
  println (show (OUTER))
```

`OUTER` nests 64 handlers, each `with{k} VALUE (fn () -> ..)`: outside, k from 31 down to 0 with the value k + 1; inside these, k from 31 down to 0 with the value 1000000; in the innermost `fn () ->` stands `(hide 3 under) ask ()`. `hide` keeps `under` unknown to the optimizer, so the mask stays. 1 + 2 + .. + 32 = 528.

## The catalogue

### Table entries (`crates/eml_cli/tests/depth/shapes/mod.rs`)

`bench/compile.sh` reads its `cat_` rows from this table, so the script does not change. Unit 3 replaces the comment and the two lines of `row_arg_*`:

```rust
    // 次の2つの守りの大きさは、エフェクトの数の上限を1つ超える65,536である。`multi_lets`と同じ理由である
    row_arg_projections => Shape { small: 2_048, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::row_arg_projections) },
    row_arg_update => Shape { small: 2_048, guard: 65_536, guard_over: Some(Limit::Effects), ..Shape::flat(flat::row_arg_update) },
```

In the block that begins with `multi_lets`, these are the lines after `wide_row_rigid` when unit 10 is done:

```rust
    wide_row_live => Shape { small: 256, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(1_024)), ..Shape::flat(flat::wide_row_live) },
    wide_row_handles => Shape { small: 1_024, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_handles) },
    wide_row_join => Shape { small: 2_048, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_join) },
    wide_row_half => Shape { small: 2_048, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_half) },
    wide_row_record => Shape { small: 2_048, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_record) },
    wide_row_instances => Shape { small: 1_024, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_instances) },
    wide_row_nested => Shape { small: 1_024, guard: 65_536, guard_over: Some(Limit::Effects), growth: Some(Gated(16_384)), ..Shape::flat(flat::wide_row_nested) },
    wide_row_missing => Shape { small: 2_048, expected: Outcome::Diagnostics(&["E2002"]), growth: Some(Gated(32_768)), ..Shape::flat(flat::wide_row_missing) },
    wide_row_method => Shape { small: 2_048, expected: Outcome::Diagnostics(&["E2002"]), growth: Some(Gated(32_768)), ..Shape::flat(flat::wide_row_method) },
```

`wide_row_missing` and `wide_row_method` keep the default guard of 131,072: they end in a diagnostic and never reach the effect limit. The size of an existing row never changes, so `wide_row_live` keeps `Gated(1_024)`.

The comment above `multi_lets` gives the reason for the lowered guards, as testing.md 714 asks, and counts the shapes it covers: "次のN個の守りの大きさは、エフェクトの数の上限を1つ超える65,536である。131,072でも読み込みは同じ上限で断り、`depth-guard`の時間だけが倍になる".

| Unit | Lines added or changed | N |
|---|---|---:|
| today | | 5 |
| 3 | `handles`, `join`, `half`, `record` directly after `wide_row_rigid`; then `wide_row_live`, unchanged, with its own comment; then `missing` | 9 |
| 5 | `instances` after `record`; `method` after `missing` | 10 |
| 8 | `wide_row_live` as above, moved directly after `wide_row_rigid`; its own comment goes | 11 |
| 10 | `nested` after `instances` | 12 |

### Generators (`crates/eml_cli/tests/depth/shapes/flat.rs`)

Unit 3 replaces `wide_row`, `wide_row_calls`, `wide_row_fns` and `wide_row_poly` by the code below, and in `rigid_calls` the loop that writes the effects by `let mut text = effect_decls(n);`. The programs of `calls`, `fns`, `poly`, `rigid` and `live` stay byte-identical. Each later unit adds only the generators of its own rows.

```rust
/// `n`個のエフェクトの宣言。
fn effect_decls(n: usize) -> String {
    joined(n, "", |k| {
        format!("effect E{k} where\n  op{k} : Unit -> Unit\n\n")
    })
}

/// `n`個のエフェクトを宣言し、`before`の宣言の後に、`n`個のエフェクトのrowを持つ`f`の本体として`uses`の行を順に書く。
/// `before`の`{row}`は、そのrowのラベルの並びになる。`f`は`main`から呼ばれないので、幅はLIRに届かない。
fn wide_row(n: usize, before: &str, uses: impl Fn(usize) -> String) -> Source {
    let row = joined(n, ", ", |k| format!("E{k}"));
    program(format!(
        "{}{}f : Unit -> <{row}> Unit\nf () =\n{}  ()\n\n{MAIN_OK}",
        effect_decls(n),
        before.replace("{row}", &row),
        joined(n, "", uses)
    ))
}

/// 幅の広いrowの下で、そのエフェクトの操作を1つずつ呼ぶ。
pub fn wide_row_calls(n: usize) -> Source {
    wide_row(n, "", |k| format!("  op{k} ()\n"))
}

/// 幅の広いrowの下で、エフェクトを1つ持つ閉じたrowの関数を1つずつ呼ぶ。
pub fn wide_row_fns(n: usize) -> Source {
    let callees = joined(n, "", |k| {
        format!("g{k} : Unit -> <E{k}> Unit\ng{k} () = op{k} ()\n\n")
    });
    wide_row(n, &callees, |k| format!("  g{k} ()\n"))
}

/// `wide_row_fns`で、呼ばれる関数のrowが変数で終わる。包含は本体の後で解く。
pub fn wide_row_poly(n: usize) -> Source {
    let callees = joined(n, "", |k| {
        format!("g{k} : Unit -> <E{k} | e> Unit\ng{k} () = op{k} ()\n\n")
    });
    wide_row(n, &callees, |k| format!("  g{k} ()\n"))
}

/// 幅の広いrowの下に、別のエフェクトの`handle`を`n`個並べる。本体のrowは、どれも外側のrowにラベルを1つ足したものである。
pub fn wide_row_handles(n: usize) -> Source {
    wide_row(n, "effect H where\n  h : Unit -> Unit\n\n", |_| {
        "  let _ = handle h () with\n    | fn h () -> ()\n".to_string()
    })
}

/// 1つおきのラベルのrowの関数`g`に、残りのラベルのrowの関数`w`を渡す。呼び出しごとに、2つの集合を足したrowが要る。
pub fn wide_row_join(n: usize) -> Source {
    let before = format!(
        "g : (Unit -> <e> Unit) -> <{} | e> Unit\ng h = h ()\n\nw : Unit -> <{}> Unit\nw () = ()\n\n",
        every_other(n, 0),
        every_other(n, 1)
    );
    wide_row(n, &before, |_| "  g w\n".to_string())
}

/// 1つおきのラベルと変数のrowを持つ関数の値を`n`回呼ぶ。どの呼び出しも、今のrowとの差を求める。
pub fn wide_row_half(n: usize) -> Source {
    let before = format!(
        "w : Unit -> <{} | e> Unit\nw () = ()\n\n",
        every_other(n, 0)
    );
    wide_row(n, &before, |k| {
        let bound = if k == 0 { "  let h = w\n" } else { "" };
        format!("{bound}  h ()\n")
    })
}

/// 幅の広いrowの関数`w`を、1つのrow変数を共有する`n`個のフィールドに入れ、1つずつ呼ぶ。同じ変数を`n`回単一化して読む。
pub fn wide_row_record(n: usize) -> Source {
    let before = format!(
        "data H <e> = | H {{ {} }}\n\n{WIDE_CALLEE}",
        joined(n, ", ", |k| format!("f{k} : Unit -> <e> Unit"))
    );
    let values = joined(n, ", ", |k| format!("f{k} = w"));
    wide_row(n, &before, |k| {
        let bound = if k == 0 {
            format!("  let r = H {{ {values} }}\n")
        } else {
            String::new()
        };
        format!("{bound}  r.f{k} ()\n")
    })
}

/// 幅の広いrowをメソッドの型に書いたクラスの、`n`個のinstance。`f`はどれも使わない。
pub fn wide_row_instances(n: usize) -> Source {
    let instances = joined(n, "", |k| {
        format!("data D{k} =\n  | D{k}\n\ninstance C D{k} where\n  m x = ()\n\n")
    });
    let before = format!("class C a where\n  m : a -> <{{row}}> Unit\n\n{instances}");
    wide_row(n, &before, |_| String::new())
}

/// 幅の広いrowの関数を、純粋な関数から`n`回呼ぶ誤り。どの呼び出しも、足りないエフェクトの名前を書く。
pub fn wide_row_missing(n: usize) -> Source {
    let row = joined(n, ", ", |k| format!("E{k}"));
    program(format!(
        "{}{}f : Unit -> Unit\nf () =\n{}  ()\n\n{MAIN_OK}",
        effect_decls(n),
        WIDE_CALLEE.replace("{row}", &row),
        "  w ()\n".repeat(n)
    ))
}

/// 幅の広いrowをメソッドの型に書いたクラスのinstanceで、メソッドの本体が、rowにないエフェクトの操作を`n`回呼ぶ誤り。
/// どの呼び出しも、メソッドの型にそのエフェクトを許す矢印があるかを調べる。
pub fn wide_row_method(n: usize) -> Source {
    let row = joined(n, ", ", |k| format!("E{k}"));
    program(format!(
        "{}effect Z where\n  z : Unit -> Unit\n\nclass C a where\n  m : a -> <{row}> Unit\n\ndata D =\n  | D\n\ninstance C D where\n  m x =\n{}    ()\n\n{MAIN_OK}",
        effect_decls(n),
        "    z ()\n".repeat(n)
    ))
}

/// 幅の広いrowを型引数に持つ型を`n`段入れ子にした値。型はどの段でも違い、同じrowを持つ。その型で作るinstanceの名前は、
/// 型をすべてハッシュする。
pub fn wide_row_nested(n: usize) -> Source {
    let row = joined(n, ", ", |k| format!("E{k}"));
    let values = joined(n, "", |k| format!("  let t{} = H w t{k}\n", k + 1));
    program(format!(
        "{}data H <e> a = | H (Unit -> <e> Unit) a\n\n{}keep : a -> Unit\nkeep x = ()\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let t0 = ()\n{values}  keep t{n}\n  println \"ok\"\n",
        effect_decls(n),
        WIDE_CALLEE.replace("{row}", &row),
    ))
}

const WIDE_CALLEE: &str = "w : Unit -> <{row}> Unit\nw () = ()\n\n";

/// `first`番から1つおきの、`n`番までのラベルの並び。
fn every_other(n: usize, first: usize) -> String {
    let labels: Vec<String> = (first..n).step_by(2).map(|k| format!("E{k}")).collect();
    labels.join(", ")
}
```

### Numbers to judge a result by

Measured on units 1 to 10 together, x86_64 Linux. "Today" is the inc at 256 / 512 / 1,024 unless noted.

| Row `cat_…` | inc today | Ir at the largest size | inc | RSS | RSS inc | Time | `small`, dev | guard, release |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `wide_row_handles` | 3.88 | 3,202 M | 1.99 | 186 MB | 2.01 | 0.26 s | 0.26 s | 12.9 s, 823 MB |
| `wide_row_join` | 4.00 | 2,535 M | 1.99 | 149 MB | 2.05 | 0.21 s | 0.40 s | 11.4 s, 620 MB |
| `wide_row_half` | 3.97 | 1,932 M | 1.98 | 108 MB | 2.05 | 0.16 s | 0.28 s | 7.6 s, 436 MB |
| `wide_row_record` | 7.32 | 3,297 M | 1.98 | 168 MB | 1.89 | 0.27 s | 0.46 s | 12.8 s, 704 MB |
| `wide_row_instances` | 3.50 | 4,079 M | 1.97 | 225 MB | 1.80 | 0.39 s | 0.31 s | 18.7 s, 936 MB |
| `wide_row_nested` | 3.70 (128 to 512) | 3,758 M | 1.98 | 188 MB | 2.03 | 0.31 s | 0.29 s | 15.9 s, 772 MB |
| `row_arg_projections` | 3.09 | 2,684 M | 2.00 | 130 MB | 1.94 | 0.22 s | 0.36 s | 9.8 s, 600 MB |
| `wide_row_missing` (`check`) | 3.87 | 5,992 M | 1.99 | 263 MB | 2.00 | 0.43 s | 0.31 s | 16.9 s, 1,055 MB |
| `wide_row_method` (`check`) | 3.20 (8,192 to 32,768) | 4,869 M | 2.01 | 236 MB | 1.99 | 0.38 s | 0.26 s | 15.6 s, 1,013 MB |
| `wide_row_live` | 2.08 (load) | 5,907 M | 2.06 | 129 MB | 2.04 | 0.52 s | 0.20 s | 34.3 s, 1,623 MB |
| `row_arg_update` (no row) | | | | | | | 0.28 s | 7.7 s, 481 MB |

The gates are 2.3 for the last ratio and the inc, and 3.0 for the RSS inc. The callgrind rule of benchmarks.md 453 was run for the nine new rows: the only term that grows by more than 2.3 is glibc's `_int_free_maybe_trim`, at most 0.4 % of the run.

### Which row guards what

A row that fails points at these places. Each was found by a mutant that turns off one memo or puts a step per label back; the number is the inc of the row with the mutant.

| Regression | Row |
|---|---|
| memo `sums`; `differences` | `join` 3.94; `half` 3.90 |
| memo `Context::written` | `instances` 3.49 |
| memo `MaskTable::known` | `rigid` 3.76 |
| cache `RowVarInfo::end` | `record` 3.89 |
| rows copied into or out of `Shape`; `written.rs`; `yields.rs` | `instances` 3.24 to 3.54 |
| rows resolved per call in `check/body.rs`, `table/ambient.rs` | `half`, `rigid` 3.85 to 4.18 |
| labels walked in `kinds.rs`; the body row in `check/handle.rs` | `handles` 3.38 to 4.08 |
| rows built or read in `table/row.rs`, `unify.rs`, `level.rs`, `inclusion.rs`, `export.rs` | `record`, `join` 3.09 to 3.96 |
| labels walked in `check/report.rs` | `missing` 3.31 |
| the written row scanned in `allowing_arrow` | `method` 3.21 |
| the set hash computed per type node | `nested` 3.78 |

Eight more shapes were tried: n local functions, n lambdas, n method calls, n instantiations of a row variable, n calls of an open callee, n function values, n handler clauses, and one type error under a wide row. They get no row: every mutant that makes one of them super-linear also makes a catalogue row super-linear.
