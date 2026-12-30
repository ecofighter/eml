# Changes to tests

Approving the plan is the agreement to every change listed here (docs/implementation/testing.md 「テストの変更の運用」). A test that changes and is not listed stops the work.

- Paths are under `crates/`. Where a cell shows a cut of the line ("and N more lines", "..."), the patch of the unit has it in full; `~/.cache/eml-keep/pass-safety/int/test-changes.txt` has every removed and added line of every changed test, by unit.
- **Pass/fail changes, all in unit 1:** four tests and two cases are deleted, because the instruction `resume` and the wrapper `$cont$` they test no longer exist:
  - `eml_core_ir/tests/instances.rs::continuation_wrappers_are_per_type_instances`
  - `eml_core_ir/tests/origins.rs::a_resume_becomes_an_apply_with_its_origin`
  - `eml_core_ir/tests/translate.rs::a_dropped_continuation_is_not_wrapped`
  - `eml_core_ir/tests/translate.rs::a_partial_continuation_is_wrapped_with_the_state_wrapper`
  - one case each in `eml_core_ir/tests/text.rs::a_yields_mark_on_anything_but_apply_is_an_error` and `eml_core_ir/tests/verify.rs::effect_instructions`
- The counters `ui__run_counts` and `SCOPE` grow with the new UI programs. No expected output or diagnostic of an existing UI program changes.

Kinds after docs/implementation/testing.md 「テストの変更の運用」. No test moves between `run`, `run-fail` and `check-fail`, and no UI program is deleted.

- **deleted**, **case deleted**: pass/fail change. Only in unit 1, where the tested instruction or wrapper no longer exists.
- **expected value**: a snapshot or a compared text changes. In unit 1 this also covers hand-written Core IR inputs, because the text `resume k(v, s)` and `handle E((), ...)` no longer parses.
- **input**: the program of the test changes and the expected value does not.
- **extended**: the old check stays and one more is made (fast mode).
- **mechanical**: names, imports, comments, helpers; every expected value stays byte-identical.
- **moved case**: a case of one test becomes a test of its own, with the same expected value.
- **new**: added with the unit.

Two kinds in one cell mean that both apply.

## Unit 1: Make continuations ordinary function values

| Kind | Test | Change |
|---|---|---|
| expected value | `eml_cli` snapshot `integration__ui__run_counts` | run 770 -> 778 |
| new | UI program `run/effects/continuations_of_three_handlers` | with its snapshot |
| new | UI program `run/effects/outer_continuation_beside_a_kept_one` | with its snapshot |
| new | UI program `run/effects/outer_continuation_from_a_long_clause` | with its snapshot |
| new | UI program `run/effects/outer_continuation_from_a_never_clause` | with its snapshot |
| new | UI program `run/effects/outer_continuation_from_a_never_clause_on_tail_paths` | with its snapshot |
| new | UI program `run/effects/outer_continuation_from_a_stateful_clause` | with its snapshot |
| new | UI program `run/effects/outer_continuation_from_a_stateless_clause` | with its snapshot |
| new | UI program `run/effects/shadowed_handler_in_a_dropped_function` | with its snapshot |
| new | REPL transcript `declarations/clause_copy.repl` | with its snapshot |
| mechanical | `eml_jit/tests/ir/mask.lir`, `multi_resume.lir` | the helper trio takes the names with `$state` |
| deleted | `eml_core_ir/tests/instances.rs::continuation_wrappers_are_per_type_instances` | deleted: the wrapper `$cont$` is gone |
| deleted | `eml_core_ir/tests/origins.rs::a_resume_becomes_an_apply_with_its_origin` | deleted: the instruction `resume` is gone |
| deleted | `eml_core_ir/tests/translate.rs::a_dropped_continuation_is_not_wrapped` | deleted: the wrapper is gone |
| deleted | `eml_core_ir/tests/translate.rs::a_partial_continuation_is_wrapped_with_the_state_wrapper` | deleted: the wrapper is gone |
| case deleted | `eml_core_ir/tests/text.rs::a_yields_mark_on_anything_but_apply_is_an_error` | "expected `apply` after `yields`, found `resume`": the instruction is gone |
| case deleted | `eml_core_ir/tests/verify.rs::effect_instructions` (helper) | "a resume remains after the evidence pass": the instruction is gone |
| expected value | `eml_cli/tests/aot.rs` `SCOPE` | `effects` 98 -> 106 in both columns |
| expected value | `eml_cli/tests/bench.rs::owned_variants` | two hashes in names of `csv2jsonl`: `c81e0c50...`, `d0303c00...` -> `178054f7...`, `3c79bc02...` |
| expected value | `eml_cli/tests/bench.rs::unwind_points` | `scripts/deploy: 139` -> `scripts/deploy: 140` |
| expected value | `eml_core_ir/src/evidence/tests.rs::assert_trio` (helper) | `yields fn prompt$(ev.0: ev lin, ` -> `yields fn prompt$state(ev.0: ev lin,` (and 6 more lines) |
| expected value | `eml_core_ir/src/evidence/tests.rs::helpers_have_their_final_form` | the trio without state: `resume$` takes no state (`ev_renew(h, ())`), `prompt$` passes `()` and reads no `ev_last_state`; `rewind$` is gone from this family |
| expected value | `eml_core_ir/src/evidence/tests.rs::no_context_variable_is_live_at_a_yield_point` | `handle Ask((), &body)` -> `handle Ask(&body)` for three handlers; `resume k.1(t.3, s.2)` -> `yields apply k.1(t.3, s.2)`, twice |
| expected value | `eml_core_ir/src/evidence/tests.rs::prompt_requested_first_numbers_the_trio_as_prompt_resume_rewind` | `prompt$`, `resume$`, `rewind$` -> `prompt$state`, `resume$state`, `rewind$state` |
| expected value | `eml_core_ir/src/evidence/tests.rs::resume_requested_first_numbers_the_trio_as_resume_prompt_rewind` | `prompt$`, `resume$`, `rewind$` -> `prompt$state`, `resume$state`, `rewind$state` |
| expected value | `eml_core_ir/src/evidence/tests.rs::rewind_requested_first_numbers_the_trio_as_rewind_resume_prompt` | `prompt$`, `resume$`, `rewind$` -> `prompt$state`, `resume$state`, `rewind$state` |
| expected value | `eml_core_ir/src/optimize/handlers/tests.rs` a constant with a program | `resume $k.2(1, t.0)` -> `yields apply $k.2(1, t.0)` |
| expected value | `eml_core_ir/src/optimize/handlers/tests.rs::a_copy_cut_at_a_perform_carries_no_dead_scope` | `let t.1: int = handle E((), &f) { a: &ca, ` -> `let t.1: int = handle E(&f) { a: &ca, b` (and 2 more lines) |
| expected value | `eml_core_ir/src/optimize/handlers/tests.rs::layers` (helper) | `let t.1: int = handle E{k}((), &b{k}) {{ op{k` -> `let t.1: int = handle E{k}(&b{k}) {{ op{k}` (and 2 more lines) |
| expected value | `eml_core_ir/tests/boxing.rs::is_shared_wrapper` (helper) | `["$op$", "$con$", "$cont$"]` -> `["$op$", "$con$"]` |
| expected value | `eml_core_ir/tests/boxing.rs::shared_wrappers_are_never_called_directly` | `(names, ["$op$ask", "$con$P", "$cont$@[Int, Int]"]);` -> `(names, ["$op$ask", "$con$P"]);` |
| expected value | `eml_core_ir/tests/evidence.rs::a_par_in_an_immediate_clause_runs_it_under_the_handler` | `let t.4: obj = handle Ask((), b.0) { ask: c.` -> `let t.4: obj = handle Ask(b.0) { ask: c.3` (and 1 more lines) |
| expected value | `eml_core_ir/tests/evidence.rs::a_resume_becomes_an_apply` | `let t.3: int = apply k.1(10, ())` -> `let t.3: int = apply k.1(10)` |
| expected value | `eml_core_ir/tests/evidence.rs::a_resume_in_a_yielding_function_becomes_a_yielding_apply` | `3: int = yields apply k.1(10, ())` -> `3: int = yields apply k.1(10)` |
| expected value | `eml_core_ir/tests/evidence.rs::ep_calls_closures_through_apply` | four function names -> three; `$cont$@[Int, Int]` goes |
| expected value | `eml_core_ir/tests/optimize.rs::a_clause_copy_is_copied_for_each_continuation` | `on\| function.name.contains("{k}"))` -> `on\| function.name.contains("ask{1="))` (and 3 more lines) |
| expected value | `eml_core_ir/tests/optimize.rs::a_clause_copy_with_a_handle_is_not_copied_for_its_continuation` | `n\| !function.name.contains("{k}{")),` -> `n\| !function.name.contains("$ask{1=")),` (and 1 more lines) |
| expected value | `eml_core_ir/tests/optimize.rs::a_clause_in_its_handlers_component_is_copied_after_its_rewrite` | `nested$handle1$ask{k}{2=nested$handl` -> `nested$handle1$ask{2=nested$handle` |
| expected value | `eml_core_ir/tests/optimize.rs::a_compatible_return_value_reaches_the_tuple_through_a_block` | `let t.4: tobj = resume k.1((), n.3)` -> `let t.4: tobj = yields apply k.1((), n.3)` |
| expected value | `eml_core_ir/tests/optimize.rs::a_copy_takes_the_captures_in_the_order_of_the_clauses` | ` int = call "main$handle0$c{k}{2=down{H=main$handle0$return}$h0/5}"(q.4, acc.0, n.1, p.2, w.3, q.4,...` -> ` int = call "main$handle0$c{2=down{H=main$handle0$return}$h0/5}"(q.4, acc.0, n.1, p.2, w.3, q.4, v....` |
| expected value | `eml_core_ir/tests/optimize.rs::a_handle_whose_path_reaches_a_holder_of_its_component_stays` | `@"let t.2: int = handle Get((), c.1) { get: &q$handle0$get } re...` -> `@"let t.2: int = handle Get(c.1) { get: &q$handle0$get } return...` |
| expected value | `eml_core_ir/tests/optimize.rs::a_long_clause_shares_one_copy_among_its_performs` | the shared function is `main$handle0$op`, was `main$handle0$op{k}`; the counts stay |
| expected value | `eml_core_ir/tests/optimize.rs::a_resume_value_of_another_repr_keeps_the_handle` | `let t.4: tobj = resume k.2(c.0, ())` -> `let t.4: tobj = yields apply k.2(c.0)` (and 1 more lines) |
| expected value | `eml_core_ir/tests/optimize.rs::a_shared_continuation_takes_the_marks_of_its_captures` | the dump loses its three `"run$handle0$op{k}"` lines, because the clause itself is called |
| expected value | `eml_core_ir/tests/optimize.rs::a_tail_call_across_result_shapes_is_adapted` | `let t.4: tobj = resume k.1((), n.3)` -> `let t.4: tobj = yields apply k.1((), n.3)` |
| expected value | `eml_core_ir/tests/optimize.rs::a_tail_call_to_a_copy_with_another_tuple_shape_is_received` | `let t.4: tobj = resume k.1((), n.3)` -> `let t.4: tobj = yields apply k.1((), n.3)` |
| expected value | `eml_core_ir/tests/optimize.rs::handler_specialization_functions_are_typed` | `on\| function.name.contains("{k}{"))` -> `on\| function.name.contains("$ask{1="))` (and 1 more lines) |
| expected value | `eml_core_ir/tests/optimize.rs::iter_generate_has_no_yield_left` | the check for the absence of `$cont$` goes; the rest is unchanged |
| expected value | `eml_core_ir/tests/origins.rs::an_entry_function_is_unplaced_under_its_clauses_source` | `let t.3: int = apply k.1(10, ()) @"test.em":1` -> `let t.3: int = apply k.1(10) @"test.em":15` |
| expected value | `eml_core_ir/tests/origins.rs::translate_gives_every_user_statement_a_position` | `let t.2: int = handle Ask((), c.1) { ask: &m` -> `let t.2: int = handle Ask(c.1) { ask: &ma` (and 1 more lines) |
| expected value | `eml_core_ir/tests/text.rs::a_clause_call_takes_no_mask` | ` mask is only on call, apply, resume and par"` -> ` mask is only on call, apply and par"` |
| expected value | `eml_core_ir/tests/text.rs::a_handle_round_trips` | `let t.6: int = handle Done((), b.1) {} return` -> `let t.6: int = handle Done(b.1) {} return ` (and 1 more lines) |
| expected value | `eml_core_ir/tests/text.rs::a_handle_without_a_return_clause_is_an_error` | the `handle E((), ...)` in the input text -> `handle E(...)` |
| expected value | `eml_core_ir/tests/text.rs::a_mask_on_handle_perform_or_a_non_call_is_an_error` | three messages: "a mask is only on call, apply, resume and par" -> "a mask is only on call, apply and par"; `handle Ask((), ...)` -> `handle Ask(...)` in the input |
| expected value | `eml_core_ir/tests/text.rs::a_mask_reads_back` | `let t.3: int = mask #1 resume k.1(t.2, ())` -> `let t.3: int = mask #1 yields apply k.1(t.2)` |
| expected value | `eml_core_ir/tests/text.rs::a_resume_round_trips` | `resume k.0(1, s.1)` -> `yields apply k.0(1, s.1)`, `resume ()(t.2, ())` -> `yields apply ()(t.2)`; `Call::Resume { k, arg, state }` -> `Call::Apply { callee, args, prompt: None, yields: true }` |
| expected value | `eml_core_ir/tests/text.rs::an_operation_number_outside_the_effect_round_trips` | `let t.5: int = handle Ask((), b.0) { ask: a.` -> `let t.5: int = handle Ask(b.0) { ask: a.1` |
| expected value | `eml_core_ir/tests/text.rs::every_core_ir_instruction_round_trips` | `let v.11: tobj = resume k.3(q.10, ())` -> `let v.11: tobj = yields apply k.3(q.10)` |
| expected value | `eml_core_ir/tests/text.rs::malformed_declarations_names_and_strings_are_errors_with_their_lines` | the `handle E((), ...)` in the input text -> `handle E(...)` |
| expected value | `eml_core_ir/tests/text.rs::the_return_after_the_return_clause_is_the_terminator` | `let t.3: int = handle Ask((), b.0) { ask: a.` -> `let t.3: int = handle Ask(b.0) { ask: a.1` |
| expected value | `eml_core_ir/tests/translate.rs::a_continuation_applied_to_extra_arguments_is_resumed_then_applied` | `resume k.1(1, ())` -> `apply k.1(1)`; the check for no `$cont$` goes |
| expected value | `eml_core_ir/tests/translate.rs::a_continuation_call_in_its_clause_has_no_mask` | `let t.3: int = resume k.1(st.2, st.` -> `let t.3: int = apply k.1(st.2, st.` |
| expected value | `eml_core_ir/tests/translate.rs::a_continuation_call_inside_an_inner_handle_is_masked` | `let t.2: int = mask #0 resume k.0(1, ())` -> `let t.2: int = mask #0 yields apply k.0(1)` |
| expected value | `eml_core_ir/tests/translate.rs::a_continuation_called_directly_is_resumed` | `assert!(shown.contains("resume k.1(1, ())"), "{shown}"` -> `assert!(shown.contains("apply k.1(1)"), "{shown}"` (and 1 more lines) |
| expected value | `eml_core_ir/tests/translate.rs::a_continuation_called_inside_an_inner_handle_is_resumed` | `assert!(shown.contains("resume k"), "{shown}` -> `assert!(shown.contains("apply k"), "{shown}` (and 1 more lines) |
| expected value | `eml_core_ir/tests/translate.rs::a_continuation_called_saturated_in_a_lambda_is_resumed_there` | `assert!(shown.contains("resume k"), "{shown}` -> `assert!(shown.contains("apply k"), "{shown}` (and 1 more lines) |
| expected value | `eml_core_ir/tests/translate.rs::a_continuation_passed_to_a_function_is_wrapped` | renamed to `a_continuation_passed_to_a_function_is_the_function_value`; value: `closure "$cont$@[Int, Int]"(k.1)`, `call twice(c.3)` -> `call twice(k.1)` |
| expected value | `eml_core_ir/tests/translate.rs::a_continuation_with_an_expression_argument_is_resumed_once` | `assert_eq!(shown.matches("resume ").count(), 1,` -> `assert_eq!(shown.matches("apply k").count(), 1,` (and 2 more lines) |
| expected value | `eml_core_ir/tests/translate.rs::a_handle_body_and_clause_closures_take_the_join_of_their_captures` | `let t.6: int = handle Ask((), c.4) { ask: c.` -> `let t.6: int = handle Ask(c.4) { ask: c.5` |
| expected value | `eml_core_ir/tests/translate.rs::a_handler_with_a_state_passes_its_initial_value_and_takes_the_state_from_its_clauses` | `let t.4: int = resume k.1(st.2, t.3` -> `let t.4: int = apply k.1(st.2, t.3` |
| expected value | `eml_core_ir/tests/translate.rs::a_stateful_continuation_called_inside_an_inner_handle_carries_its_mask` | ` && shown.contains("mask #0 resume k"),` -> ` && shown.contains("mask #0 yields apply k"),` |
| expected value | `eml_core_ir/tests/translate.rs::a_var_lowers_to_a_handle` | `let t.3: unit = resume k.1(st.2, st.` -> `let t.3: unit = apply k.1(st.2, st.` (and 1 more lines) |
| expected value | `eml_core_ir/tests/translate.rs::as_names_of_a_continuation_take_their_own_form` | renamed to `as_names_of_a_continuation_name_one_value`; value: two forms -> one variable |
| expected value | `eml_core_ir/tests/translate.rs::constructor_patterns_in_handler_clause_parameters` | `let t.4: int = resume k.1(n.3, ())` -> `let t.4: int = apply k.1(n.3)` |
| expected value | `eml_core_ir/tests/translate.rs::effects_are_numbered_in_declaration_order` | `let t.1: int = handle A((), &main$handle0)` -> `let t.1: int = handle A(&main$handle0) ` (and 3 more lines) |
| expected value | `eml_core_ir/tests/translate.rs::handlers_are_lifted_with_their_return_reprs` | `let t.2: int = handle Ask((), &main$handle0)` -> `let t.2: int = handle Ask(&main$handle0) ` (and 1 more lines) |
| expected value | `eml_core_ir/tests/translate.rs::names_outside_the_entry_are_qualified_with_their_module` | `} = handle Report.Csv.Parse((), &main$handle0) { next: &main$handle0$next } retu...` -> `} = handle Report.Csv.Parse(&main$handle0) { next: &main$handle0$next } return &...` (and 1 more lines) |
| expected value | `eml_core_ir/tests/translate.rs::reads_in_lifted_bodies_neither_split_nor_are_replaced` | `let t.3: tobj = handle Ask((), c.2) { ask: &b` -> `let t.3: tobj = handle Ask(c.2) { ask: &bo` (and 6 more lines) |
| expected value | `eml_core_ir/tests/translate.rs::user_effects_are_numbered_after_io` | `let t.1: int = handle B((), &main$handle1)` -> `let t.1: int = handle B(&main$handle1) ` (and 3 more lines) |
| expected value | `eml_core_ir/tests/verify.rs::a_clause_of_a_never_operation_receives_the_arguments_and_the_state` | `let t.2: int = handle Fail((), &body) { fail:` -> `let t.2: int = handle Fail(&body) { fail: ` |
| expected value | `eml_core_ir/tests/verify.rs::a_clause_outside_its_scope_is_rejected_before_its_parameters_are_counted` | `let t.2: int = handle Ask((), &body) { ask: ` -> `let t.2: int = handle Ask(&body) { ask: c` |
| expected value | `eml_core_ir/tests/verify.rs::a_clause_receives_the_arguments_k_and_the_state_after_its_captures` | `let t.0: int = handle Ask((), &body) { ask: ` -> `let t.0: int = handle Ask(&body) { ask: &` (and 1 more lines) |
| expected value | `eml_core_ir/tests/verify.rs::a_mask_on_handle_or_perform_is_rejected` | the `handle E((), ...)` in the input text -> `handle E(...)` |
| expected value | `eml_core_ir/tests/verify.rs::a_return_clause_receives_the_value_and_the_state_after_its_captures` | `let t.2: int = handle Ask((), &body) { ask: ` -> `let t.2: int = handle Ask(&body) { ask: &` (and 1 more lines) |
| expected value | `eml_core_ir/tests/verify.rs::handler_program` (helper) | `let r.2: int = handle Ask((), c.0) {{ ask: c` -> `let r.2: int = handle Ask(c.0) {{ ask: c.` (and 1 more lines) |
| expected value | `eml_lir/tests/unwind.rs::ep_helper_names_only_the_ep_helpers` | six names -> eight: `prompt$state`, `resume$state`, `rewind$state` new, plain `rewind$` gone |
| expected value, input | `eml_core_ir/tests/evidence.rs::the_ep_helpers_keep_their_names` | six names of `mask_multi.em` -> eight names (`prompt$state`, `resume$state`, `rewind$state` new; plain `rewind$` gone) of `mask_behind_state.em` |
| input | `eml_core_ir/tests/evidence.rs::clause_local_function_resumes_once` | the program hides the body behind `hide` and gives `finish` 40 more lines, because a short one is now inlined; the value checked is unchanged |
| input | `eml_core_ir/tests/evidence.rs::evidence_is_lin_evv_is_unr_and_state_is_poly` | the handler gets a state (`from 1`), so that the dump still has state variables |
| new | `eml_cli/tests/common/mod.rs::core_output` (helper) |  |
| new | `eml_cli/tests/unoptimized.rs::a_program_prints_the_same_without_optimize` |  |
| mechanical | `eml_cli/tests/common/mod.rs` | imports, comments or blank lines outside the functions |
| mechanical | `eml_cli/tests/depth/shapes/flat.rs::shared_ctl_clause` (helper) | comment only |
| mechanical | `eml_cli/tests/masks.rs` | imports, comments or blank lines outside the functions |
| mechanical | `eml_cli/tests/masks.rs::an_operation_reaches_the_handler_its_row_names` | the helper `output` moved to `common::core_output` |
| mechanical | `eml_cli/tests/masks.rs::output` (helper) | moved to `common::core_output` |
| mechanical | `eml_cli/tests/scaling.rs::a_resume_loop_through_a_clause_copy_stays_flat` | comment only |
| mechanical | `eml_core_ir/src/evidence/tests.rs::prompt_calls_nothing_before_yield_finish` | `efault().prompt(&mut program);` -> `efault().prompt(&mut program, false);` |
| mechanical | `eml_core_ir/src/evidence/tests.rs::prompt_drops_x_on_its_yield_paths_and_ret_on_abort` | `efault().prompt(&mut program);` -> `efault().prompt(&mut program, false);` |
| mechanical | `eml_core_ir/tests/evidence.rs` | imports, comments or blank lines outside the functions |
| mechanical | `eml_core_ir/tests/evidence.rs::an_immediate_clause_becomes_its_entry` | comment only |
| mechanical | `eml_core_ir/tests/instances.rs` | imports, comments or blank lines outside the functions |
| mechanical | `eml_core_ir/tests/instances.rs::wrappers_are_per_type_instances` | comment only |
| mechanical | `eml_core_ir/tests/optimize.rs` | imports, comments or blank lines outside the functions |
| mechanical | `eml_core_ir/tests/optimize.rs::a_clause_copy_drops_the_captures_instead_of_k` | comment only |
| mechanical | `eml_core_ir/tests/optimize.rs::a_clause_is_decided_before_its_handler` | comment only |
| mechanical | `eml_core_ir/tests/optimize.rs::a_continuation_called_only_by_its_clause_copy_is_typed` | comment only |
| mechanical | `eml_core_ir/tests/optimize.rs::a_long_resuming_clause_becomes_one_function` | comment only |
| mechanical | `eml_core_ir/tests/optimize.rs::a_shared_clause_resumes_with_the_shape_of_its_performs` | comment only |
| mechanical | `eml_core_ir/tests/origins.rs` | imports, comments or blank lines outside the functions |
| mechanical | `eml_core_ir/tests/origins.rs::the_jump_that_replaces_a_resume_keeps_its_origin` | comment only |
| mechanical | `eml_core_ir/tests/translate.rs` | imports, comments or blank lines outside the functions |
| mechanical | `eml_core_ir/tests/verify.rs` | imports, comments or blank lines outside the functions |
| mechanical | `eml_jit/tests/checked.rs` the constants with the hand-written helper trio | `prompt$`, `resume$`, `rewind$` and their calls -> `prompt$state`, `resume$state`, `rewind$state` |
| mechanical | `eml_jit/tests/checked.rs::an_abort_through_a_marked_apply_of_a_refused_frame_releases_nothing` | `tail call prompt$(ev.3, &return$` -> `tail call prompt$state(ev.3, &return` |
| mechanical | `eml_jit/tests/effects.rs` the constants with the hand-written helper trio | `prompt$`, `resume$`, `rewind$` and their calls -> `prompt$state`, `resume$state`, `rewind$state` |
| mechanical | `eml_jit/tests/effects.rs::an_abort_through_a_handler_frame_releases_its_state` | `let r.7: tobj = call prompt$(ev.2, x.6)` -> `let r.7: tobj = call prompt$state(ev.2, x.6)` (and 2 more lines) |
| mechanical | `eml_jit/tests/effects.rs::an_abort_through_a_never_clause_entry_across_a_never_clause_call` | `tail call prompt$(ev.2, &ret, x.` -> `tail call prompt$state(ev.2, &ret, x` |
| mechanical | `eml_jit/tests/effects.rs::an_abort_unwinds_three_frames_and_lands` | `let r.7: obj = call prompt$(ev.2, &ret, x.` -> `let r.7: obj = call prompt$state(ev.2, &ret, x` |
| mechanical | `eml_jit/tests/effects.rs::yield_status_reads_as_the_runtime_does` | `let g.17: int = call prompt$(e.1, u.16)` -> `let g.17: int = call prompt$state(e.1, u.16)` (and 1 more lines) |
| mechanical | `eml_jit/tests/par.rs` the constants with the hand-written helper trio | `prompt$`, `resume$`, `rewind$` and their calls -> `prompt$state`, `resume$state`, `rewind$state` |
| mechanical | `eml_jit/tests/raise.rs` the constants with the hand-written helper trio | `prompt$`, `resume$`, `rewind$` and their calls -> `prompt$state`, `resume$state`, `rewind$state` |
| mechanical | `eml_lir/tests/verify.rs` the constants with the hand-written helper trio | `prompt$`, `resume$`, `rewind$` and their calls -> `prompt$state`, `resume$state`, `rewind$state` |
| mechanical | `eml_lir/tests/verify.rs::a_landing_enters_a_function_that_returns_in_flight_only_when_it_is_marked_yields` | `t call = " tail call prompt$(ev.3, &return$` -> `t call = " tail call prompt$state(ev.3, &return` (and 2 more lines) |
| mechanical | `eml_lir/tests/verify.rs::landing_on` (helper) | `t r.{r}: tobj = call prompt$(ev.{ev}, x.{x}` -> `t r.{r}: tobj = call prompt$state(ev.{ev}, x.{x` (and 1 more lines) |
| mechanical | `eml_lir/tests/verify.rs::prompt_marker_is_accepted` | `let r.4: tobj = call prompt$(ev.2, x.3)` -> `let r.4: tobj = call prompt$state(ev.2, x.3)` |
| mechanical | `eml_lir/tests/verify.rs::prompt_marker_on_an_unowned_variable_is_rejected` | `call prompt$` -> `call prompt$state` in the text |
| mechanical | `eml_lir/tests/verify.rs::the_owner_of_an_evidence_is_linear` | `prompt$` -> `prompt$state` in the text and in the quoted message |

## Unit 2: Take the marks of a type from its resources

| Kind | Test | Change |
|---|---|---|
| expected value | `eml_cli` snapshot `integration__ui__run_counts` | run 778 -> 784, run-fail 87 -> 88 |
| new | UI program `run/linearity/lin_data_without_a_resource_as_a_result` | with its snapshot |
| new | UI program `run/linearity/lin_data_without_a_resource_as_an_argument` | with its snapshot |
| new | UI program `run/linearity/lin_struct_without_a_resource_in_a_pair` | with its snapshot |
| new | UI program `run/linearity/record_with_one_resource` | with its snapshot |
| new | UI program `run/linearity/wide_environment_in_a_uniform_instance` | with its snapshot |
| new | UI program `run/linearity/wide_environments_of_resources` | with its snapshot |
| new | UI program `run-fail/panic/lin_data_without_a_resource_in_polymorphic_recursion` | with its snapshot |
| expected value | `eml_cli/tests/aot.rs` `SCOPE` | `linearity` 35 -> 41 in both columns; `run-fail` 87, 50 -> 88, 51 |
| expected value | `eml_core_ir/tests/perceus.rs::a_field_projected_from_a_linear_value_is_dupped_before_the_drop` | renamed to `a_field_projected_from_a_lin_value_without_a_resource_moves_out`; value: `l.1: obj lin` -> `obj`; `dup f.3`, `drop l.1` -> `release l.1 Ledger #0(f.3, ...)` |
| expected value | `eml_core_ir/tests/perceus.rs::a_projected_linear_field_moves_out_with_a_release` | `j.1: obj lin`, `f.3: tobj lin` and the result lose `lin` |
| expected value | `eml_core_ir/tests/translate.rs::a_leaf_below_a_guard_drops_a_value_without_linear_fields` | `d.0: obj lin` -> `obj`; three `drop`s and the rebuilt `con` go |
| expected value | `eml_core_ir/tests/translate.rs::a_lin_enum_variable_is_unr` | `o.0: tobj lin` -> `tobj`; two `drop`s go |
| expected value | `eml_core_ir/tests/translate.rs::a_lin_environment_of_unr_fields_is_dropped_after_it_is_opened` | renamed to `an_environment_takes_the_marks_of_its_fields`; value: `finish.0: obj lin` -> `obj`; its `drop` goes |
| expected value | `eml_core_ir/tests/translate.rs::a_lin_struct_without_rc_leaves_is_unr_and_its_owner_is_dropped` | renamed to `a_lin_type_without_a_resource_is_unr`; value: `j.1: obj lin` -> `obj`; `drop j.1` goes or becomes a `release`; `rewrap` returns `tobj`, was `tobj lin` |
| expected value | `eml_core_ir/tests/translate.rs::taking_only_unr_fields_out_of_a_lin_value_drops_it` | renamed to `projecting_from_a_lin_value_without_a_resource_drops_nothing`; value: `l.0: obj lin` -> `obj`; its `drop` goes |
| expected value | `eml_types/src/store.rs::linearity_or_poly_reads_a_relative_type_without_stopping` | renamed to `a_resource_does_not_come_from_an_annotation`; value: the table reads `resource`; `(a, FileIn)`: `Lin::Poly` -> `Lin::Lin`; new rows `Token`, `Held Int` `Unr`, `Held a` `Poly`, `Held FileIn`, `Open`, `Once` `Lin` |
| new | `eml_types/tests/data.rs::the_resource_of_a_single_constructor_type_is_the_join_of_its_fields` |  |
| mechanical | `eml_core_ir/tests/externs.rs` | imports, comments or blank lines outside the functions |
| mechanical | `eml_core_ir/tests/externs.rs::declared_mark` (helper) | removed, not used any more |
| mechanical | `eml_core_ir/tests/externs.rs::every_extern_function_row_has_the_marks_of_its_std_signature` | compares with `TypeStore::resource`; the table is unchanged |
| mechanical | `eml_core_ir/tests/externs.rs::mark_of` (helper) | comment only |
| mechanical | `eml_core_ir/tests/translate.rs::taking_only_unr_fields_out_of_a_lin_struct_drops_nothing` | comment only |
| mechanical | `eml_types/tests/data.rs` | imports, comments or blank lines outside the functions |

## Unit 3: Drop the locals of a call that does not return

| Kind | Test | Change |
|---|---|---|
| expected value | `eml_cli` snapshot `integration__ui__run_counts` | run-fail 88 -> 90 |
| new | UI program `run-fail/panic/diverging_call_in_a_var_scope` | with its snapshot |
| new | UI program `run-fail/panic/fused_scrutinee_before_a_diverging_arm` | with its snapshot |
| expected value | `eml_cli/tests/aot.rs` `SCOPE` | `run-fail` 88, 51 -> 90, 53 |

## Unit 4: Keep a value that a guard may still need

| Kind | Test | Change |
|---|---|---|
| expected value | `eml_cli` snapshot `integration__ui__run_counts` | run 784 -> 785 |
| new | UI program `run/patterns/guards_that_yield_over_a_lin_value` | with its snapshot |
| expected value | `eml_cli/tests/aot.rs` `SCOPE` | `patterns` 18 -> 19 in both columns |

## Unit 5: Lay out a field by its instantiated type

| Kind | Test | Change |
|---|---|---|
| expected value | `eml_cli` snapshot `integration__ui__run_counts` | run 785 -> 787 |
| new | UI program `run/data/struct_that_shrinks_at_an_instance` | with its snapshot |
| new | UI program `run/data/struct_that_shrinks_with_unit` | with its snapshot |
| expected value | `eml_cli/tests/aot.rs` `SCOPE` | `data` 37 -> 39 in both columns |
| expected value | `eml_core_ir/tests/translate.rs::a_scheme_variable_is_a_tobj_leaf` | `"layout Wide { Wide(obj), Gone }"` -> `"layout Wide { Wide(tobj), Gone }"` |

## Unit 6: Let uncounted values be lent and passed as unit

| Kind | Test | Change |
|---|---|---|
| expected value | `eml_cli` snapshot `integration__ui__run_counts` | run 787 -> 790 |
| new | UI program `run/borrow/unit_lent_by_a_jump` | with its snapshot |
| new | UI program `run/borrow/unit_lent_by_a_tail_call` | with its snapshot |
| new | UI program `run/effects/unreachable_struct_of_a_never_operation` | with its snapshot |
| expected value | `eml_cli/tests/aot.rs` `SCOPE` | `borrow` 3 -> 5, `effects` 106 -> 107 in both columns |
| new | `eml_lir/tests/verify.rs::an_uncounted_variable_is_lent_without_being_borrowed` |  |
| new | `eml_lir/tests/verify.rs::only_unit_is_compatible_with_a_counted_repr_without_a_count` |  |
| mechanical | `eml_lir/tests/verify.rs` | imports, comments or blank lines outside the functions |

## Unit 7: Keep the marks and the scope of a value that fusion moves

| Kind | Test | Change |
|---|---|---|
| expected value | `eml_cli` snapshot `integration__ui__run_counts` | run 790 -> 792 |
| new | UI program `run/kinds/closure_captured_across_a_diverging_branch` | with its snapshot |
| new | UI program `run/kinds/once_functions_in_a_rebuilt_closure` | with its snapshot |
| input | UI program `run/effects/struct_result_while_yielding` | its functions come from a recursive function, because better block merging inlined `pair_of` and `data::the_yielding_struct_program_releases_the_dummy` needs the yielding form; the output is unchanged |
| expected value | `eml_cli/tests/aot.rs` `SCOPE` | `kinds` 20 -> 22 in both columns |

## Unit 8: Remove unused pure lets before optimize

| Kind | Test | Change |
|---|---|---|
| expected value | `eml_cli` snapshot `integration__ui__run_counts` | run 792 -> 793 |
| new | UI program `run/linearity/con_captured_by_a_continuation` | with its snapshot |
| expected value | `eml_cli/tests/aot.rs` `SCOPE` | `linearity` 41 -> 42 in both columns |
| expected value | `eml_cli/tests/api.rs::compile_with_core_until_stops_after_the_named_pass` | looks for `call twice(` after translate and for its absence after optimize; was `"unused"` |
| expected value | `eml_core_ir/tests/translate.rs::a_condition_true_on_every_path_meets_at_one_block` | `const "other"` goes; later variables get smaller numbers |
| expected value | `eml_core_ir/tests/translate.rs::a_constructor_bound_by_let_is_known_later` | unused `con Option #1(x.0)`, `con Job`, `con core.Prelude.Option #1(xs.0)` and the unused pair go; renumbered |
| expected value | `eml_core_ir/tests/translate.rs::a_generic_update_keeps_the_fields_at_their_instantiated_types` | `con Box #0(f.2, 2)` goes; renumbered |
| expected value | `eml_core_ir/tests/translate.rs::a_linear_constructor_variable_is_opened_when_no_arm_receives_it` | unused `con Job #0(name.1, l.0)` and `con core.Prelude.Option #1(xs.0)` go; renumbered, two blocks change places |
| expected value | `eml_core_ir/tests/translate.rs::a_linear_constructor_variable_received_by_an_arm_is_taken_apart` | unused `con (,) #0(d.2, n.1)` goes; renumbered |
| expected value | `eml_core_ir/tests/translate.rs::a_non_returning_call_drops_the_open_file_first` | `const "b"` goes; renumbered |
| expected value | `eml_core_ir/tests/translate.rs::lower_until_stops_after_the_named_pass` | `const "unused"` goes; renumbered |
| expected value | `eml_test_support/tests/support.rs::core_until_stops_after_the_named_pass` | as in `compile_with_core_until_stops_after_the_named_pass` |
| input | `eml_core_ir/tests/translate.rs::externs_are_called_by_their_canonical_name` | the program prints its values instead of leaving them unused |
| new | `eml_cli/tests/unoptimized.rs` the list `PROGRAMS` | one more program: `linearity/con_captured_by_a_continuation.em` |

## Unit 9: State the shape of a unit result in a uniform instance

| Kind | Test | Change |
|---|---|---|
| expected value | `eml_cli` snapshot `integration__ui__run_counts` | run 793 -> 794 |
| new | UI program `run/effects/state_result_of_unit_in_a_uniform_instance` | with its snapshot |
| expected value | `eml_cli/tests/aot.rs` `SCOPE` | `effects` 107 -> 108 in both columns |

## Unit 10: Stop a yield that reaches an unmarked call

| Kind | Test | Change |
|---|---|---|
| expected value | `eml_aot/tests/symbols.rs::the_object_names_only_the_runtime_its_c_symbols_and_eml_app` | + `eml_rt_misplaced_yield` |
| expected value | `eml_jit/tests/clif.rs::a_call_and_its_unwind_check` | `load.i8 v0+24; brif` -> `load.i64 v0; icmp ne 1; brif`; new cold blocks: `load.i8 v0+24`, `call eml_rt_misplaced_yield`, `trap user1`; renumbered |
| expected value | `eml_jit/tests/clif.rs::a_landing_point` | the same change |
| expected value | `eml_jit/tests/clif.rs::a_landing_point` | `clif::checked`: the same change |
| expected value | `eml_jit/tests/clif.rs::a_wide_clause_call` | `clif::checked`: the same change |
| expected value | `eml_jit/tests/clif.rs::an_apply_site` | the same change |
| expected value | `eml_jit/tests/clif.rs::an_apply_site` | `clif::checked`: the same change |
| expected value | `eml_jit/tests/clif.rs::an_effect_lookup` | the same change |
| expected value | `eml_jit/tests/clif.rs::an_effect_lookup` | `clif::checked`: the same change |
| expected value | `eml_jit/tests/clif.rs::an_over_application` | `eml$apply$2`: the two checks after the inner part (`load.i8 v0+24`, then `load.i64 v0`) are one, `load.i64 v0`; the cold side reads the abort byte and calls `eml_rt_misplaced_yield`, then `trap user1`; one more import and signature, renumbered |
| expected value | `eml_jit/tests/clif.rs::an_over_application` | `clif::checked`: the same change |
| input | `eml_jit/tests/effects.rs::yield_status_reads_as_the_runtime_does` | the yield starts in a marked function and is read in `prompt$`; expected output unchanged |
| input | `eml_jit/tests/effects.rs::yielding_is_one_while_a_yield_is_in_flight` | the same change |
| input | `eml_jit/tests/evidence.rs::a_yield_reaches_the_status_of_its_target` | the same change |
| input | `eml_jit/tests/structs.rs::a_dummy_box_gives_every_leaf_a_value_of_its_repr` | the same change |
| input | `eml_jit/tests/structs.rs::a_struct_unbox_on_a_dummy_gives_leaf_dummies` | the same change |
| new | `eml_jit/tests/effects.rs` the constant `ASKS` | a program text for the new test |
| new | `eml_jit/tests/effects.rs::a_misplaced_yield_ends_the_run` |  |
| mechanical | `eml_core_ir/src/evidence/tests.rs::prompt_calls_nothing_before_yield_finish` | comment only |

## Unit 11: Stop an operation that finds no evidence

| Kind | Test | Change |
|---|---|---|
| moved case | `eml_heap/src/heap/tests/ctx.rs::bad_evidence_is_reported_in_checked_mode` (helper) | the lookup of a missing handler -> `a_lookup_past_the_end_finds_no_handler`, both modes, `NoHandler` as before |
| extended | `eml_heap/src/heap/tests/ctx.rs::a_refused_mask` (helper) | runs in fast mode too; the count of evidence steps is checked in checked mode only, as before |
| extended | `eml_jit/tests/evidence.rs::a_lookup_without_evidence_is_an_error` | renamed to `missing_evidence_is_an_error`; extended: fast mode, and `evv_mask`; the error is `NoHandler` as before |
| extended | `eml_jit/tests/par.rs::a_child_operation_finds_no_evidence_of_the_parents_handler` | fast mode too: the same `NoHandler` text |
| new | `eml_heap/src/heap/tests/ctx.rs::a_lookup_past_the_end_finds_no_handler` (helper) |  |
| mechanical | `eml_heap/src/heap/tests/ctx.rs` | imports, comments or blank lines outside the functions |
| mechanical | `eml_jit/tests/evidence.rs` | imports, comments or blank lines outside the functions |
| mechanical | `eml_jit/tests/par.rs` | imports, comments or blank lines outside the functions |

## Unit 12: Check the evidence each function reads after optimize

| Kind | Test | Change |
|---|---|---|
| expected value | `eml_cli` snapshot `integration__ui__run_counts` | run 794 -> 799 |
| new | UI program `run/effects/par_child_waits_for_more` | with its snapshot |
| new | UI program `run/effects/large_return_clause_at_a_masked_origin` | with its snapshot |
| new | UI program `run/effects/never_handler_outside_a_multi_clause` | with its snapshot |
| new | UI program `run/effects/never_in_a_multi_clause` | with its snapshot |
| new | UI program `run/effects/return_clause_at_a_masked_origin` | with its snapshot |
| expected value | `eml_cli/tests/aot.rs` `SCOPE` | `effects` 108 -> 113 in both columns |
| new | `eml_core_ir/tests/reads.rs::a_call_inlined_out_of_its_mask_reads_no_masked_effect` |  |
| new | `eml_core_ir/tests/reads.rs::a_call_keeps_its_mask_and_its_mark` |  |
| new | `eml_core_ir/tests/reads.rs::a_copy_that_calls_a_return_clause_reads_its_effect` |  |
| new | `eml_core_ir/tests/reads.rs::a_par_child_reads_no_evidence` |  |
| new | `eml_core_ir/tests/reads.rs::an_entry_reads_no_evidence` |  |
| new | `eml_core_ir/tests/reads.rs::calls_mut` (helper) |  |
| new | `eml_core_ir/tests/reads.rs::mutants` (helper) |  |
| new | `eml_core_ir/tests/reads.rs::mutants_are_refused` |  |
| new | `eml_core_ir/tests/reads.rs::verify` (helper) |  |

## Unit 13: Add eml_fuzz, which compares the runs of generated programs

| Kind | Test | Change |
|---|---|---|
| expected value | `eml_cli/tests/spawns.rs` `EXPECTED`, read by `every_thread_but_worker_0_is_masked` | three new rows for `eml_fuzz`: `main.rs` `scope.spawn` 2, `worker.rs` `Command::new.spawn` 1, `thread::spawn` 1; the reason is in its comment. No row of a runtime crate changes |
| new | `eml_fuzz/src/totals.rs::a_run_is_good_only_with_enough_programs_all_shapes_and_no_finding` |  |
| new | `eml_fuzz/src/totals.rs::at_the_floors` (helper) |  |
| new | `eml_fuzz/tests/campaign.rs::a_finding_fails_and_shrinks` |  |
| new | `eml_fuzz/tests/campaign.rs::a_seed_makes_the_same_program` |  |
| new | `eml_fuzz/tests/campaign.rs::file` (helper) |  |
| new | `eml_fuzz/tests/campaign.rs::fuzz` (helper) |  |
| new | `eml_fuzz/tests/campaign.rs::generated_programs_agree` |  |

## Unit 14: Run eml_fuzz in CI, shortly on every push and longer every night

Test changes: none.
