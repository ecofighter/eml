# Test changes for agreement

Approving the plan is the agreement for sections 1 and 2 (CLAUDE.md 「Testing」). Unit numbers are those of `units.md`. No test moves between `run`, `run-fail` and `check-fail`.

## 1. Pass/fail: tests deleted, replaced, or changed in what they accept

| Unit | Test | Change | Reason |
|---|---|---|---|
| 3 | `eml_types` `table::tests::a_callee_row_is_read_from_where_the_last_reading_ended` | deleted | tests `CalleeRow`, which goes |
| 3 | `eml_types` `an_ambient_index_is_read_again_after_a_cut` | renamed `a_resolved_row_is_read_again_after_a_cut` | the index goes; the same property holds for the cached end of a row |
| 3 | `eml_cli` `depth::guard::row_arg_projections`, `depth::guard::row_arg_update` | **expected outcome changes**: guard 8,192 becomes 65,536, and "the program is accepted" becomes "the load refuses at the effect limit" (`Limit::Effects`). `small` goes from 512 to 2,048, outcome unchanged | the growth that kept them small is gone; the neighbouring shapes have this form |
| 4 | `eml_types` `shape::fields::tests::the_fields_of_a_value_share_the_labels_of_a_row_argument` | deleted | tests the sharing mechanism that goes |
| 6 | `eml_core_ir` `text::an_empty_mask_is_an_error`, `eml_lir` `text::an_evv_mask_masks_some_effect` | the empty mask moves to the line of the program | masks are written there now |
| 8 | `eml_cli` `depth::guard::wide_row_live` | **expected outcome changes** in the same way: guard 4,096 becomes 65,536 | the text no longer grows with the square |
| 8 | `eml_core_ir` `evidence::tests::a_mask_with_kept_handlers_is_named_by_its_items` | deleted | such names no longer exist |
| 8 | `eml_core_ir` `evidence::tests::a_mask_names_its_items` | replaced by `every_mask_shares_one_helper` | there is one helper, `mask$` |
| 8 | `eml_core_ir` `evidence::tests::no_context_variable_is_live_at_a_yield_point` | accepts a live `mask` variable | a mask is a constant and may cross a yield point |
| 8 | `eml_lir` `text::a_prim_has_the_immediates_of_its_kind` | the `evv_mask` cases go | the mask is an operand |

The three guards run `check`, every dump and the passes to LIR at their full size, before and after the change. Neither form reaches native lowering, so no native coverage is lost. Today no UI program runs a mask of more than 2 items; the new UI test `mask_of_many_effects` runs one of 32.

## 2. Expected values

**Unit 3.** Scope: the order of labels in a row, the order of mask items, and which effect a message names first.

- UI `check-fail/types/`: `compute_in_par_child`, `compute_performs_async`, `extern_label_beside_row_variable_in_label_argument`.
- `eml_types/tests/check.rs`: `a_group_through_a_higher_order_function_types_like_sequential_lets`, `main_with_a_repeated_async_is_rejected`, `main_with_async_and_another_effect_is_rejected`, `many_missing_effects_are_listed_without_an_example_or_a_fix`, `only_the_labels_other_than_a_second_async_are_suggested_for_main`.
- `eml_types/tests/effects.rs`: `a_continuation_cannot_pass_through_a_polymorphic_operation_parameter`, `a_group_effect_reaches_every_member`, `a_linear_closure_cannot_enter_an_arrow_in_a_row_label_of_the_result`, `a_nested_group_calls_the_enclosing_recursive_function`, `a_three_member_fixpoint`, `type_parameters_of_an_effect_are_not_fixed_to_unr`.
- `eml_types/tests/masks.rs`: `two_effects_are_masked_with_their_own_counts`. `eml_types/tests/vars.rs`: `a_self_referencing_var_has_no_infinite_type`.
- `eml_types/src`: `check::input::tests::{an_input_may_perform_async, a_second_async_in_an_input_is_not_suggested_to_be_handled}`; `table::tests::{add_labels_extends_only_a_free_tail, an_ambient_index_grows_with_the_tail, missing_labels_pairs_same_effect_labels_in_order}`.
- `eml_types/tests/golden/carries.txt` (37 lines).
- An escape message that could name either of two labels names the first in canonical order. No test shows this today.

**Counts that follow new UI tests.** `ui::run_counts`: run 768 / check-fail 324 becomes 769 / 325 (unit 3) and 770 / 325 (unit 6). `SCOPE` in `crates/eml_cli/tests/aot.rs`: `("effects", 96, 96, 0)` becomes 97 (unit 3) and 98 (unit 6).

**Units 6 and 8.** Scope: every IR text with a `mask` line, `evv_mask` or `mask$`; the messages of the verifier and the reader about masks; the list of Reprs in reader errors (unit 8); the table of the primitives' marks (unit 8).

- `eml_core_ir`, about 45 tests: `src/evidence/tests.rs`, `src/optimize/yields.rs`, `tests/{canonical,evidence,lowering,optimize,origins,text,translate,verify}.rs`.
- `eml_lir`, about 20 tests: `tests/{text,verify}.rs`, with `text::mask_lines_are_numbered_by_first_use` (unit 6); `tests/unwind.rs` `ep_helper_names_only_the_ep_helpers` (unit 8: `mask$[State]` and `mask$[Yield@1]` go, `mask$` comes).
- `eml_jit`, 7 tests: `tests/{append,effects,evidence}.rs`, and `tests/ir/mask.lir`.
- `eml_cli`: `DIGEST` in `src/seam.rs`; the samples `primitives.lir` and `statements.lir`.

**Unit 7.** `abi::ID`; the `m:` data names; the number of immediates that `immediates("evv_mask")` finds in `eml_jit/tests/effects.rs` goes from 2 to 1 (unit 8: to 0).

**Unit 10.** Scope: every pinned `@#` name (16 to 32 digits), and names of copies between 64 and 80 characters, which are now written out.

- `eml_core_ir` `boxing::int_constants_are_boxed_and_other_constants_pass_as_they_are`.
- `eml_core_ir` `instances::{a_closure_with_a_file_passed_as_a_type_variable_lowers, a_hash_name_does_not_depend_on_the_other_instances, a_hash_name_keeps_its_row_bits, a_long_shared_type_argument_gets_a_hash_name}`.
- `eml_core_ir` `optimize::{a_clause_in_its_handlers_component_is_copied_after_its_rewrite, a_conditional_perform_passes_the_state_to_the_join, a_continuation_captures_its_live_variables, a_non_tail_put_is_specialized, a_pair_result_is_built_at_return, a_passing_result_is_received_in_the_shape_of_the_caller, a_stateful_handler_threads_its_state, a_struct_var_state_stays_a_struct, for_each_is_specialized, nested_handler_copies_do_not_depend_on_the_rest_of_the_program, nested_handlers_are_specialized_inside_out, nested_handlers_return_one_tuple, nested_vars_are_specialized_inside_out, passing_returns_a_tuple_struct}`.
- `eml_cli` `bench::owned_variants`, `scaling::{a_cps_chain_of_int_continuations_keeps_the_stack_flat, a_tail_apply_from_lambda_to_lambda_grows_the_heap_only_by_its_closures}`. In the first of the two `scaling` tests the last copy of the chain has a hashed name, because its key is now over 80 characters; the chain keeps its length.
- The `@#` names in the hand-written LIR of `eml_lir/tests` are input and keep 16 digits.

Units 1, 2, 4, 5, 5b and 9 change no expected value.

## 3. New tests

| Unit | Test |
|---|---|
| 3 | UI `run/effects/label_arguments_in_name_order.em`, UI `check-fail/types/label_arguments_in_name_order.em` |
| 3 | `eml_types` `effects::tests::sums_and_differences_match_counts` (4,000 random sums and differences against a map of counts, also `len`, `count`, `find` and equality; keys with arity 0 to 2, some extern), `sets_of_two_makers_are_never_taken_for_each_other` (two sets with one number); `table::tests::a_mask_agrees_with_counting_the_written_labels` (2,000 seeds; it must fail when `keep` is always 0); `an_extern_effect_with_a_parameter_is_only_reported` in `tests/check.rs` (the checker reports the error and does not panic) |
| 3 | depth shapes and catalogue rows `wide_row_handles`, `wide_row_join`, `wide_row_half`, `wide_row_record`, `wide_row_missing`; the catalogue row of `row_arg_projections` |
| 5 | depth shapes and catalogue rows `wide_row_instances`, `wide_row_method`; an arm with `Cut::All` in `sums_and_differences_match_counts` |
| 5b | `eml_types` `shape::fields::tests::the_field_types_of_a_value_share_the_arguments_of_its_row_argument` |
| 6 | UI `run/effects/mask_of_many_effects.em` |
| 6 | `eml_lir` `text::a_repeated_mask_list_is_refused`, `text::an_unused_mask_is_accepted` (to write) |
| 7 | `eml_jit` `effects::masks_under_awkward_effect_names_have_their_own_data` |
| 8 | `eml_lir` `verify::a_mask_comes_only_from_its_constant`, `verify::a_mask_is_in_no_declaration_and_every_table_entry_is_checked` (messages below) |
| 8 | `eml_lir` `verify::a_clause_parameter_is_not_a_mask`, `verify::an_entered_function_takes_no_mask`: each is refused (to write) |
| 8 | `eml_jit` `effects::a_captured_mask_survives_partial_application`: a function `masked(m: mask, f, x)` captured with its mask, then applied with one and one argument, shared, with two at once, and dropped; in both modes the masked operation reaches the outer handler |
| 8 | `eml_cli` `depth::the_text_of_masked_calls_grows_with_the_program` |
| 9 | `eml_native` `lower::names::tests::a_long_data_name_is_shown_as_its_hash_and_head` |
| 10 | `eml_core_ir` `name_hash::tests::the_hash_is_sha_256`; `translate::names::tests::a_row_hash_depends_only_on_its_own_labels`, `a_set_of_another_check_has_the_same_hash` |
| 10 | depth shape and catalogue row `wide_row_nested` |

Refusals that the two verifier tests of unit 8 pin, each ending in `` in `g` ``. `takes` is `fn takes(m.0: mask, w.1: evv) -> unit`, and `keeps` is `uniform from 1 fn keeps(m.0: mask, x.1: tobj) -> tobj`:

| Wrong use | Message |
|---|---|
| `let m.1: mask = <any right side>` | `` `m.1` is mask, but it is not bound by a primitive that returns mask `` |
| `prim evv_mask(7, w.0)` | `` argument 0 of `prim evv_mask` is 7, but the primitive takes mask `` |
| `call takes(&f, w.0)` | `` argument 0 of `takes` is &f, but the function takes mask `` |
| `jump b1(7)` to a `mask` parameter | `` a jump to b1 passes 7 to `m.1` (mask) `` |
| `&takes` as a value | `` `takes` is used as a value with 0 captures, but its later parameters and its result are not all uniform `` |
| `closure keeps(7)` | `` argument 0 of a closure of `keeps` is 7, but the function takes mask `` |
| `apply m.0(1)` | `` the callee of an apply is `m.0` (mask), but an apply takes tobj `` |
| `-> mask` as a result | `the function returns mask` |
| a field bound at `mask` | `` field 0 of `L` #0 is `m.1` (mask), but the layout has tobj `` |
| `dup m.0` | `` `m.0` is duplicated but is not reference counted `` |

Declarations: ``the layout `L` has a field of mask in `L` ``, ``the operation `G.op` takes mask in `G` ``, ``the operation `G.op` returns mask in `G` ``; and the messages of `check::masks` (`masks.md` section 3) on entries that no function uses.

## 4. Mechanical follow-ups

These keep every expected value and need no agreement.

- Unit 1: literals and patterns of `TypeKind::Fn`; `eml_core_ir/tests/externs.rs`.
- Unit 3: about 70 unit tests in `eml_types/src` that build rows, 60 of them in `table/tests.rs`. Tests that gave `IO` a type argument use an effect that has one; tests that scoped `Panic`, `IO` or `Log` use a real `var` effect.
- Unit 5: `eml_hir/tests/externs.rs`.
- Unit 7: `eml_runtime/src/constants.rs` and `tests/run.rs` (a pointer-typed slot); `eml_native/tests/abi.rs` (without `mask_bytes`); `eml_jit/tests/common/native.rs` (`parsed` becomes `pub`).
- Unit 8: `eml_core_ir/tests/canonical.rs` permutes masks through atoms; `eml_cli/tests/seam.rs` uses `root()` instead of `immediates()`.
