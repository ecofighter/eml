#!/usr/bin/env bash
# フロントエンドの7つのcrateの再帰の循環を登録簿の表に持ち、LLVM IRから取った循環と比べる
# (docs/implementation/architecture.mdの「各段階の規律」、docs/implementation/testing.mdの「再帰の登録簿」)。
# 使い方: nix/recursion.sh [--check]
# 引数なしは、今の循環の行を表の形で書き出す(表に貼る用)。表にある行は印を保ち、新しい行は印`?`になる。
# --checkは表と比べ、表にない循環の要素、循環のない行、知らない印の行、拒む接頭辞の下で印が`open`でない行を
# 名指して1で終わる
set -euo pipefail

cd "$(dirname "$0")/.."

CRATES='eml_extern eml_diagnostics eml_syntax eml_hir eml_types eml_lir eml_core_ir'

# 「各段階の規律」が型の歩きを禁じるモジュールと、深さを抑えられない自分を持つ型(拒む接頭辞)。この下の行は
# 印`open`しか持てない
DENY='eml_types::table
eml_types::store
eml_types::shape
eml_types::kind
eml_types::uniform
eml_types::walk
eml_types::check::query
eml_core_ir::optimize
eml_core_ir::evidence
eml_core_ir::translate::names
eml_core_ir::translate::types
eml_core_ir::scc
eml_lir::borrow
eml_lir::boxing
eml_lir::check
eml_lir::contract
eml_lir::liveness
eml_lir::liveset
eml_lir::origins
eml_lir::perceus
eml_lir::pipeline
eml_lir::prim
eml_lir::reuse
eml_lir::trusted
eml_lir::unwind
eml_lir::variants
eml_lir::verify
drop eml_types::shape::ShapeTy
drop eml_types::shape::ShapeRow
drop eml_types::shape::Shape
drop eml_core_ir::translate::pattern::Decision
drop eml_core_ir::translate::pattern::Occ'

# 循環の要素ごとに`<関数の道> <印>`。印はE0013、const:<NAME>、openのどれか
ROWS=$(
  cat <<'EOF'
<eml_core_ir::evidence::Helpers>::get_or_build open
<eml_core_ir::evidence::Helpers>::prompt open
<eml_core_ir::evidence::Helpers>::resume open
<eml_core_ir::evidence::Helpers>::rewind open
<eml_core_ir::optimize::fuse::Fuser>::copy open
<eml_core_ir::optimize::fuse::Fuser>::fuse_at open
<eml_core_ir::optimize::fuse::Fuser>::rewrite open
<eml_core_ir::translate::FnLowering>::along open
<eml_core_ir::translate::FnLowering>::atom E0013
<eml_core_ir::translate::FnLowering>::atom_here E0013
<eml_core_ir::translate::FnLowering>::block_value E0013
<eml_core_ir::translate::FnLowering>::branch E0013
<eml_core_ir::translate::FnLowering>::call E0013
<eml_core_ir::translate::FnLowering>::compare_literals open
<eml_core_ir::translate::FnLowering>::decide open
<eml_core_ir::translate::FnLowering>::deliver E0013
<eml_core_ir::translate::FnLowering>::destructure E0013
<eml_core_ir::translate::FnLowering>::destructure_here E0013
<eml_core_ir::translate::FnLowering>::emit E0013
<eml_core_ir::translate::FnLowering>::field_value E0013
<eml_core_ir::translate::FnLowering>::guard_function E0013
<eml_core_ir::translate::FnLowering>::guard_node E0013
<eml_core_ir::translate::FnLowering>::guarded open
<eml_core_ir::translate::FnLowering>::guards open
<eml_core_ir::translate::FnLowering>::handle_value E0013
<eml_core_ir::translate::FnLowering>::index E0013
<eml_core_ir::translate::FnLowering>::interpolation_value E0013
<eml_core_ir::translate::FnLowering>::lambda_value E0013
<eml_core_ir::translate::FnLowering>::lift E0013
<eml_core_ir::translate::FnLowering>::lift_clause E0013
<eml_core_ir::translate::FnLowering>::list_value E0013
<eml_core_ir::translate::FnLowering>::lower E0013
<eml_core_ir::translate::FnLowering>::lower_lifted E0013
<eml_core_ir::translate::FnLowering>::lower_match E0013
<eml_core_ir::translate::FnLowering>::materialize_once E0013
<eml_core_ir::translate::FnLowering>::occurrence E0013
<eml_core_ir::translate::FnLowering>::record_value E0013
<eml_core_ir::translate::FnLowering>::scrutinize E0013
<eml_core_ir::translate::FnLowering>::select E0013
<eml_core_ir::translate::FnLowering>::select_arm E0013
<eml_core_ir::translate::FnLowering>::single open
<eml_core_ir::translate::FnLowering>::split_path E0013
<eml_core_ir::translate::FnLowering>::split_reads E0013
<eml_core_ir::translate::FnLowering>::stmts E0013
<eml_core_ir::translate::FnLowering>::switch_constructors open
<eml_core_ir::translate::FnLowering>::tail_expr E0013
<eml_core_ir::translate::FnLowering>::tail_expr_here E0013
<eml_core_ir::translate::FnLowering>::through_continuation E0013
<eml_core_ir::translate::FnLowering>::tuple_value E0013
<eml_core_ir::translate::FnLowering>::update_value E0013
<eml_core_ir::translate::FnLowering>::var_scope open
<eml_core_ir::translate::names::Hasher>::children open
<eml_core_ir::translate::names::Hasher>::hash open
<eml_core_ir::translate::names::Hasher>::row open
<eml_core_ir::translate::pattern::Occ as <[_]>::to_vec_in::ConvertVec>::to_vec open
<eml_core_ir::translate::pattern::Occ as core::clone::Clone>::clone open
<eml_core_ir::translate::program::ProgramBuilder>::repr const:MAX_STRUCT_DEPTH
<eml_core_ir::translate::program::ProgramBuilder>::struct_repr const:MAX_STRUCT_DEPTH
<eml_core_ir::translate::types::StructTypes>::count open
<eml_hir::hir::Body>::collect_bindings E0013
<eml_hir::hir::Body>::walk_child_exprs E0013
<eml_hir::lower::expr::BodyLowering>::binary E0013
<eml_hir::lower::expr::BodyLowering>::climb E0013
<eml_hir::lower::expr::BodyLowering>::climb_pat E0013
<eml_hir::lower::expr::BodyLowering>::contains_missing E0013
<eml_hir::lower::expr::BodyLowering>::display_hole E0013
<eml_hir::lower::expr::BodyLowering>::field_pat E0013
<eml_hir::lower::expr::BodyLowering>::field_value E0013
<eml_hir::lower::expr::BodyLowering>::keyword_args E0013
<eml_hir::lower::expr::BodyLowering>::lower_assign E0013
<eml_hir::lower::expr::BodyLowering>::lower_block E0013
<eml_hir::lower::expr::BodyLowering>::lower_command E0013
<eml_hir::lower::expr::BodyLowering>::lower_command_word E0013
<eml_hir::lower::expr::BodyLowering>::lower_discarded E0013
<eml_hir::lower::expr::BodyLowering>::lower_drop E0013
<eml_hir::lower::expr::BodyLowering>::lower_expr E0013
<eml_hir::lower::expr::BodyLowering>::lower_field_expr E0013
<eml_hir::lower::expr::BodyLowering>::lower_handle E0013
<eml_hir::lower::expr::BodyLowering>::lower_infix_pat E0013
<eml_hir::lower::expr::BodyLowering>::lower_left_section E0013
<eml_hir::lower::expr::BodyLowering>::lower_list_pat E0013
<eml_hir::lower::expr::BodyLowering>::lower_local_functions E0013
<eml_hir::lower::expr::BodyLowering>::lower_match E0013
<eml_hir::lower::expr::BodyLowering>::lower_op_seq E0013
<eml_hir::lower::expr::BodyLowering>::lower_or_pat E0013
<eml_hir::lower::expr::BodyLowering>::lower_pat_in_group E0013
<eml_hir::lower::expr::BodyLowering>::lower_pat_tree E0013
<eml_hir::lower::expr::BodyLowering>::lower_record E0013
<eml_hir::lower::expr::BodyLowering>::lower_record_pat E0013
<eml_hir::lower::expr::BodyLowering>::lower_right_section E0013
<eml_hir::lower::expr::BodyLowering>::lower_stmts open
<eml_hir::lower::expr::BodyLowering>::lower_string E0013
<eml_hir::lower::expr::BodyLowering>::lower_tree E0013
<eml_hir::lower::expr::BodyLowering>::lower_update E0013
<eml_hir::lower::expr::BodyLowering>::lower_use E0013
<eml_hir::lower::expr::BodyLowering>::lower_var open
<eml_hir::lower::expr::BodyLowering>::negate E0013
<eml_hir::lower::expr::BodyLowering>::op_clause E0013
<eml_hir::lower::expr::BodyLowering>::operand E0013
<eml_hir::lower::expr::BodyLowering>::record_continuation E0013
<eml_hir::lower::expr::BodyLowering>::record_pat_fields E0013
<eml_hir::lower::expr::BodyLowering>::return_clause E0013
<eml_hir::lower::expr::BodyLowering>::section E0013
<eml_hir::lower::expr::BodyLowering>::string_hole E0013
<eml_hir::lower::instance::SignatureCopy>::effects E0013
<eml_hir::lower::instance::SignatureCopy>::row E0013
<eml_hir::lower::instance::SignatureCopy>::ty E0013
<eml_hir::lower::numbering::Walk>::closure E0013
<eml_hir::lower::numbering::Walk>::expr open
<eml_hir::lower::numbering::Walk>::pat E0013
<eml_hir::lower::types::TypeLowering>::applied E0013
<eml_hir::lower::types::TypeLowering>::lower E0013
<eml_hir::lower::types::TypeLowering>::lower_written_args E0013
<eml_hir::lower::types::TypeLowering>::row E0013
<eml_hir::lower::types::TypeLowering>::row_arg E0013
<eml_hir::pretty::Printer>::cons_pat E0013
<eml_hir::pretty::Printer>::expr open
<eml_hir::pretty::Printer>::local_function E0013
<eml_hir::pretty::Printer>::pat E0013
<eml_hir::pretty::Printer>::pat_atom E0013
<eml_hir::pretty::Printer>::row E0013
<eml_hir::pretty::Printer>::ty E0013
<eml_hir::pretty::Printer>::ty_atom E0013
<eml_hir::pretty::Printer>::ty_operand E0013
<eml_lir::Structs>::same const:MAX_STRUCT_DEPTH
<eml_lir::canon::Canon>::repr const:MAX_STRUCT_DEPTH
<eml_lir::canon::Canon>::structure const:MAX_STRUCT_DEPTH
<eml_lir::canon::Collect>::use_repr const:MAX_STRUCT_DEPTH
<eml_lir::flatten::Flattener>::build_box const:MAX_STRUCT_DEPTH
<eml_lir::flatten::Flattener>::unbox_struct const:MAX_STRUCT_DEPTH
<eml_lir::syntax::Reader>::list const:MAX_STRUCT_DEPTH
<eml_lir::syntax::Reader>::repr const:MAX_STRUCT_DEPTH
<eml_lir::syntax::Reader>::struct_repr const:MAX_STRUCT_DEPTH
<eml_lir::syntax::Writer>::use_repr const:MAX_STRUCT_DEPTH
<eml_syntax::grammar::expressions::atom as core::ops::function::FnOnce>::call_once E0013
<eml_syntax::grammar::expressions::element as core::ops::function::FnOnce>::call_once E0013
<eml_syntax::grammar::expressions::expr_inner as core::ops::function::FnOnce>::call_once E0013
<eml_syntax::grammar::expressions::operand as core::ops::function::FnOnce>::call_once E0013
<eml_syntax::grammar::expressions::stmt_inner as core::ops::function::FnOnce>::call_once E0013
<eml_syntax::grammar::patterns::as_pat as core::ops::function::FnOnce>::call_once E0013
<eml_syntax::grammar::patterns::cpat as core::ops::function::FnOnce>::call_once E0013
<eml_syntax::grammar::patterns::pattern_inner as core::ops::function::FnOnce>::call_once E0013
<eml_syntax::lexer::Raw as logos::Logos>::lex::state0 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state1 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state10 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state11 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state12 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state13 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state14 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state15 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state16 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state17 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state18 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state19 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state2 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state20 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state21 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state22 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state23 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state24 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state25 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state26 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state27 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state28 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state29 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state3 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state30 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state31 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state32 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state33 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state34 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state4 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state5 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state6 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state7 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state8 open
<eml_syntax::lexer::Raw as logos::Logos>::lex::state9 open
<eml_syntax::parser::Parser>::measure E0013
<eml_types::carry::Carrying>::expr open
<eml_types::carry::Carrying>::function E0013
<eml_types::carry::Carrying>::interpolation E0013
<eml_types::carry::Carrying>::list E0013
<eml_types::carry::Carrying>::parts E0013
<eml_types::check::body::BodyCheck>::assign E0013
<eml_types::check::body::BodyCheck>::bind_pat E0013
<eml_types::check::body::BodyCheck>::block E0013
<eml_types::check::body::BodyCheck>::broken_handle E0013
<eml_types::check::body::BodyCheck>::call E0013
<eml_types::check::body::BodyCheck>::check_against_error E0013
<eml_types::check::body::BodyCheck>::check_argument E0013
<eml_types::check::body::BodyCheck>::check_expr E0013
<eml_types::check::body::BodyCheck>::check_index E0013
<eml_types::check::body::BodyCheck>::check_lambda E0013
<eml_types::check::body::BodyCheck>::check_postponed E0013
<eml_types::check::body::BodyCheck>::clause_scope E0013
<eml_types::check::body::BodyCheck>::constructor_pattern E0013
<eml_types::check::body::BodyCheck>::handle E0013
<eml_types::check::body::BodyCheck>::if_expr E0013
<eml_types::check::body::BodyCheck>::index E0013
<eml_types::check::body::BodyCheck>::index_assign E0013
<eml_types::check::body::BodyCheck>::infer_expr E0013
<eml_types::check::body::BodyCheck>::list E0013
<eml_types::check::body::BodyCheck>::local_functions E0013
<eml_types::check::body::BodyCheck>::match_expr E0013
<eml_types::check::body::BodyCheck>::op_clause E0013
<eml_types::check::body::BodyCheck>::projection E0013
<eml_types::check::body::BodyCheck>::record E0013
<eml_types::check::body::BodyCheck>::region_argument E0013
<eml_types::check::body::BodyCheck>::stmts E0013
<eml_types::check::body::BodyCheck>::tuple_pattern E0013
<eml_types::check::body::BodyCheck>::update E0013
<eml_types::check::body::BodyCheck>::var_scope open
<eml_types::check::body::BodyCheck>::with_ambient E0013
<eml_types::check::body::BodyCheck>::with_scope E0013
<eml_types::exhaustive::Exhaustive>::atomic E0013
<eml_types::exhaustive::Exhaustive>::pat E0013
<eml_types::exhaustive::Exhaustive>::row open
<eml_types::exhaustive::Exhaustive>::show E0013
<eml_types::exhaustive::Exhaustive>::show_cons E0013
<eml_types::exhaustive::Exhaustive>::show_record E0013
<eml_types::exhaustive::Exhaustive>::walk open
<eml_types::exhaustive::Pat as <[_]>::to_vec_in::ConvertVec>::to_vec E0013
<eml_types::exhaustive::Pat as core::clone::Clone>::clone E0013
<eml_types::ffi::Checker>::atom E0013
<eml_types::ffi::Checker>::display E0013
<eml_types::ffi::Checker>::same_type E0013
<eml_types::ffi::Checker>::show_row E0013
<eml_types::shape::ClauseWalk>::visit open
<eml_types::shape::Closer>::labels open
<eml_types::shape::Closer>::ty open
<eml_types::shape::Shape>::collect_names open
<eml_types::shape::Shape>::export_row open
<eml_types::shape::Shape>::export_ty open
<eml_types::shape::ShapeTy>::for_each_child open
<eml_types::store::Atomic as core::fmt::Display>::fmt open
<eml_types::store::Bounded as core::fmt::Write>::write_fmt open
<eml_types::store::LabelDisplay as core::fmt::Display>::fmt open
<eml_types::store::TypeDisplay as core::fmt::Display>::fmt open
<eml_types::store::TypeDisplay>::row open
<eml_types::store::TypeKind>::for_each_child open
<eml_types::store::TypeStore>::substitute open
<eml_types::store::TypeStore>::substitute_labels open
<eml_types::table::Table>::label_carries_within open
<eml_types::table::Table>::open_spine open
<eml_types::table::Table>::push_kind_bounds open
<eml_types::table::Table>::reaches_row open
<eml_types::table::Table>::reaches_ty open
<eml_types::table::Table>::row_occurs_in open
<eml_types::table::Table>::row_occurs_within open
<eml_types::table::Table>::scrub open
<eml_types::table::Table>::token_occurs_in open
<eml_types::table::Table>::token_occurs_within open
<eml_types::table::Table>::unify_in open
<eml_types::table::Table>::unify_row_in open
<eml_types::table::TyShape>::any_child open
<eml_types::table::TyShape>::for_each_child open
<eml_types::table::export::Exporter>::export open
<eml_types::table::export::Exporter>::export_shape open
<eml_types::table::export::Exporter>::label open
<eml_types::table::export::Exporter>::row open
<eml_types::table::level::LevelWalk>::row open
<eml_types::table::level::LevelWalk>::ty open
<eml_types::usage::Usage>::block E0013
<eml_types::usage::Usage>::call E0013
<eml_types::usage::Usage>::closure E0013
<eml_types::usage::Usage>::expr E0013
<eml_types::usage::Usage>::expr_kind open
<eml_types::usage::Usage>::field E0013
<eml_types::usage::Usage>::guard E0013
<eml_types::usage::Usage>::handle E0013
<eml_types::usage::Usage>::if_expr E0013
<eml_types::usage::Usage>::in_order E0013
<eml_types::usage::Usage>::local_functions E0013
<eml_types::usage::Usage>::match_expr E0013
<eml_types::usage::Usage>::nested E0013
<eml_types::usage::Usage>::pattern E0013
<eml_types::usage::Usage>::update E0013
<eml_types::usage::Usage>::var open
drop eml_core_ir::translate::pattern::Decision open
drop eml_core_ir::translate::pattern::Occ open
drop eml_hir::lower::expr::PatTree E0013
drop eml_hir::lower::ops::Tree E0013
drop eml_types::exhaustive::Pat E0013
drop eml_types::shape::ShapeRow open
drop eml_types::shape::ShapeTy open
eml_core_ir::optimize::fuse::copies::redirect open
eml_core_ir::translate::pattern::destructures E0013
eml_core_ir::translate::pattern::first_binder E0013
eml_core_ir::translate::pattern::flatten_alternatives E0013
eml_core_ir::translate::pattern::split_or E0013
eml_core_ir::translate::types::leaf_words open
eml_hir::lower::types::visit_row_type_vars E0013
eml_hir::lower::types::visit_type_vars E0013
eml_lir::syntax::repr_text const:MAX_STRUCT_DEPTH
eml_syntax::debug_dump::write_element E0013
eml_syntax::grammar::block_of E0013
eml_syntax::grammar::expressions::and_binding E0013
eml_syntax::grammar::expressions::app E0013
eml_syntax::grammar::expressions::arrow_value E0013
eml_syntax::grammar::expressions::atom E0013
eml_syntax::grammar::expressions::body E0013
eml_syntax::grammar::expressions::element E0013
eml_syntax::grammar::expressions::expr E0013
eml_syntax::grammar::expressions::expr_form E0013
eml_syntax::grammar::expressions::expr_inner E0013
eml_syntax::grammar::expressions::expr_without_assignment E0013
eml_syntax::grammar::expressions::field E0013
eml_syntax::grammar::expressions::guard E0013
eml_syntax::grammar::expressions::handle_expr E0013
eml_syntax::grammar::expressions::handler_clause E0013
eml_syntax::grammar::expressions::if_expr E0013
eml_syntax::grammar::expressions::interp E0013
eml_syntax::grammar::expressions::lambda E0013
eml_syntax::grammar::expressions::let_expr E0013
eml_syntax::grammar::expressions::let_head_and_body E0013
eml_syntax::grammar::expressions::let_stmt E0013
eml_syntax::grammar::expressions::list_expr E0013
eml_syntax::grammar::expressions::match_arm E0013
eml_syntax::grammar::expressions::match_expr E0013
eml_syntax::grammar::expressions::misplaced E0013
eml_syntax::grammar::expressions::op_expr E0013
eml_syntax::grammar::expressions::op_expr_inner E0013
eml_syntax::grammar::expressions::op_seq E0013
eml_syntax::grammar::expressions::operand E0013
eml_syntax::grammar::expressions::paren_expr E0013
eml_syntax::grammar::expressions::postfix E0013
eml_syntax::grammar::expressions::stmt E0013
eml_syntax::grammar::expressions::stmt_inner E0013
eml_syntax::grammar::expressions::string_lit E0013
eml_syntax::grammar::expressions::update_expr E0013
eml_syntax::grammar::expressions::use_stmt E0013
eml_syntax::grammar::expressions::var_stmt E0013
eml_syntax::grammar::nested E0013
eml_syntax::grammar::patterns::apat E0013
eml_syntax::grammar::patterns::as_pat E0013
eml_syntax::grammar::patterns::cpat E0013
eml_syntax::grammar::patterns::field_pat E0013
eml_syntax::grammar::patterns::infix_con_pat E0013
eml_syntax::grammar::patterns::list_pat E0013
eml_syntax::grammar::patterns::paren_pat E0013
eml_syntax::grammar::patterns::pattern E0013
eml_syntax::grammar::patterns::pattern_inner E0013
eml_syntax::grammar::patterns::record_pat E0013
eml_syntax::grammar::types::arrow_result E0013
eml_syntax::grammar::types::btype E0013
eml_syntax::grammar::types::effect E0013
eml_syntax::grammar::types::effect_row E0013
eml_syntax::grammar::types::row_and_type E0013
eml_syntax::grammar::types::type_ E0013
eml_syntax::grammar::types::type_atom E0013
eml_syntax::grammar::types::type_in E0013
eml_syntax::grammar::types::type_in_inner E0013
eml_syntax::lexer::number_kind open
eml_types::check::has_error E0013
eml_types::check::query::walk open
eml_types::check::query::walk_row open
eml_types::check::row_has_error E0013
eml_types::check::visit_outside_handles E0013
eml_types::data::collect E0013
eml_types::data::collect_label_variance E0013
eml_types::data::collect_variance E0013
eml_types::diverge::occurrences E0013
eml_types::exhaustive::expand E0013
eml_types::shape::build open
eml_types::shape::build_row open
eml_types::shape::closed_row open
eml_types::shape::closed_ty open
eml_types::shape::lower open
eml_types::shape::lower_labels open
eml_types::shape::lower_row open
eml_types::shape::with_effect open
eml_types::uniform::vars_in open
EOF
)

# 7つのcrateをLLVM IRに組み、.llのパスを1行に1つ書く。パスはcargoの出力の自分のrmetaから求める。
# 前のビルドの別のハッシュの.llを読まないためである。新しいままのcrateをcargoは組み直さないので、.llがなければ
# そのcrateを消して組み直す
build() {
  local crate rmeta ll attempt
  for crate in $CRATES; do
    for attempt in 1 2; do
      rmeta=$(cargo rustc -q -p "$crate" --lib --target-dir target/recursion --message-format=json \
        --config 'profile.dev.opt-level=0' --config 'profile.dev.debug=false' \
        -- --emit=llvm-ir -C symbol-mangling-version=v0 |
        { grep -o "\"[^\"]*/lib$crate-[0-9a-f]*\\.rmeta\"" || true; } | tr -d '"' | tail -n 1)
      if [ -z "$rmeta" ]; then
        echo "recursion: cargo printed no artifact of $crate" >&2
        exit 1
      fi
      ll="$(dirname "$rmeta")/$(basename "$rmeta" .rmeta).ll"
      ll="${ll%/*}/${ll##*/lib}"
      if [ -f "$ll" ]; then
        echo "$ll"
        break
      fi
      if [ "$attempt" = 2 ]; then
        echo "recursion: cargo wrote no $ll" >&2
        exit 1
      fi
      cargo clean -q -p "$crate" --target-dir target/recursion
    done
  done
}

# 関数(`define`から`}`まで)と大域の値(`@sym = …`)を節点に、本体と初期化子の中の記号の言及すべてを辺にし、
# 循環(大きさ2以上か自己辺のSCC)の要素の記号を書く。Tarjanは明示のスタックで回す。`_R`で始まらない記号は
# モジュールの中の名前なので、ファイルの名前で区別する
# shellcheck disable=SC2016 # awkのプログラムで、シェルは展開しない
GRAPH='
function node(s) {
    if (substr(s, 1, 1) == "\"") s = substr(s, 2, length(s) - 2)
    if (substr(s, 1, 2) != "_R") s = FILENAME ":" s
    if (!(s in idx)) { idx[s] = ++n; name[n] = s; deg[n] = 0 }
    return idx[s]
}
function refs(text, u,   t, v) {
    gsub(/c"[^"]*"/, "", text)
    while (match(text, /@("[^"]*"|[-A-Za-z0-9_.$]+)/)) {
        t = substr(text, RSTART + 1, RLENGTH - 1)
        text = substr(text, RSTART + RLENGTH)
        v = node(t)
        if (!((u, v) in seen)) { seen[u, v] = 1; adj[u, ++deg[u]] = v }
    }
}
/^define / {
    line = $0
    match(line, /@("[^"]*"|[-A-Za-z0-9_.$]+)\(/)
    cur = node(substr(line, RSTART + 1, RLENGTH - 2))
    refs(substr(line, RSTART + RLENGTH), cur)
    body = 1
    next
}
body {
    if (substr($0, 1, 1) == "}") { body = 0; next }
    if (index($0, "@")) refs($0, cur)
    next
}
/^@/ {
    match($0, /^@("[^"]*"|[-A-Za-z0-9_.$]+)/)
    u = node(substr($0, 2, RLENGTH - 1))
    refs(substr($0, RLENGTH + 1), u)
}
END {
    for (r = 1; r <= n; r++) {
        if (r in num) continue
        sp = 0; top = 0
        cs[++sp] = r; ci[sp] = 0
        num[r] = low[r] = ++cnt; st[++top] = r; on[r] = 1
        while (sp > 0) {
            u = cs[sp]
            if (ci[sp] < deg[u]) {
                v = adj[u, ++ci[sp]]
                if (!(v in num)) {
                    num[v] = low[v] = ++cnt; st[++top] = v; on[v] = 1
                    cs[++sp] = v; ci[sp] = 0
                } else if (on[v] && num[v] < low[u]) low[u] = num[v]
                continue
            }
            sp--
            if (sp > 0 && low[u] < low[cs[sp]]) low[cs[sp]] = low[u]
            if (low[u] == num[u]) {
                m = 0
                do { w = st[top--]; on[w] = 0; mem[++m] = w } while (w != u)
                if (m > 1 || ((u, u) in seen))
                    for (i = 1; i <= m; i++) if (substr(name[mem[i]], 1, 2) == "_R") print name[mem[i]]
            }
        }
    }
}'

# 復号した名前を行の鍵にする。crateの区別の印`[…]`、型引数、`{closure#N}`のような`{…}`の段を落とし、単相化の
# 写しとクロージャをその関数の道にまとめる。ワークスペースのcrateの関数、`Self`かtraitがワークスペースのものの
# 実装、ワークスペースの型のdrop glue(`drop <型>`)だけを書く。包み(`Box`、`Vec`、タプル)のdrop glueは書かない
# shellcheck disable=SC2016 # awkのプログラムで、シェルは展開しない
KEYS='
function strip(s,   out, i, c, d, p) {
    out = ""
    for (i = 1; i <= length(s); i++) {
        c = substr(s, i, 1)
        p = substr(out, length(out), 1)
        if (c == "<" && p ~ /[A-Za-z0-9_:]/) {
            d = 1
            while (d > 0 && ++i <= length(s)) {
                c = substr(s, i, 1)
                if (c == "<") d++
                else if (c == ">") d--
            }
            sub(/::$/, "", out)
            continue
        }
        out = out c
    }
    gsub(/::\{[^}]*\}/, "", out)
    return out
}
function ws(p) { return p ~ /^eml_[a-z_]+::/ }
{
    s = $0
    gsub(/\[[0-9a-f]+\]/, "", s)
    if (match(s, /^core::ptr::drop_(in_place|glue)::</)) {
        t = substr(s, RLENGTH + 1)
        t = substr(t, 1, length(t) - 1)
        if (ws(t) && t !~ /\{/) print "drop " strip(t)
        next
    }
    k = strip(s)
    if (substr(k, 1, 1) == "<") {
        self = substr(k, 2)
        sub(/( as |>::).*/, "", self)
        if (!ws(self)) {
            tr = k
            if (!sub(/^<[^ ]* as /, "", tr) || !ws(tr)) next
        }
    } else if (!ws(k)) next
    print k
}'

command -v c++filt > /dev/null || { echo "recursion: c++filt (GNU Binutils) is missing" >&2; exit 1; }

files=$(build)
# shellcheck disable=SC2086 # パスは空白を含まない
found=$(awk "$GRAPH" $files | c++filt | awk "$KEYS" | LC_ALL=C sort -u)

# 表の行は最後の欄が印で、その前が鍵である。引数なしは今の鍵を表の印で書き、--checkは違いを名指す
LC_ALL=C awk -v mode="${1:-}" -v deny="$DENY" -v rows="$ROWS" '
function key(line) { sub(/ [^ ]*$/, "", line); return line }
function tag(line) { sub(/.* /, "", line); return line }
function denied(k,   i, p) {
    for (i = 1; i <= nd; i++) {
        if (substr(d[i], 1, 5) == "drop ") { if (k == d[i]) return 1; continue }
        p = k
        sub(/^drop /, "", p)
        sub(/^</, "", p)
        if (p == d[i] || substr(p, 1, length(d[i]) + 2) == d[i] "::") return 1
    }
    return 0
}
function fail(text) { print "recursion: " text > "/dev/stderr"; failed = 1 }
BEGIN {
    nd = split(deny, d, "\n")
    nr = split(rows, r, "\n")
    for (i = 1; i <= nr; i++) {
        if (r[i] == "") continue
        k = key(r[i]); t = tag(r[i])
        if (k in table) fail("row listed twice: " k)
        table[k] = t
        order[++no] = k
    }
}
$0 != "" { seen[$0] = 1; found[++nf] = $0 }
END {
    if (mode != "--check") {
        for (i = 1; i <= nf; i++) print found[i], (found[i] in table ? table[found[i]] : "?")
        exit 0
    }
    for (i = 1; i <= nf; i++) if (!(found[i] in table)) fail("cycle member not in the table: " found[i])
    for (i = 1; i <= no; i++) {
        k = order[i]; t = table[k]
        if (!(k in seen)) fail("row without a cycle: " k " " t)
        if (t != "E0013" && t != "open" && t !~ /^const:[A-Z][A-Z0-9_]*$/) fail("row with an unknown tag: " k " " t)
        else if (denied(k) && t != "open") fail("row under a denied prefix is not open: " k " " t)
    }
    exit failed
}' <<< "$found"
