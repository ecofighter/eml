use super::*;
use crate::MaskIdx;
use crate::context::{Context, test_context};
use crate::kind::solve::{residual_of, solve};
use crate::store::TYPE_TEXT_LIMIT;

/// Prelude だけのプログラムの表示名で型を書く。Prelude の名前は重ならないので、修飾しない。
fn shown(table: &Table, ty: Ty) -> String {
    table.show(ty, &crate::test_program(""))
}

fn effect_named(program: &eml_hir::Program, name: &str) -> EffectId {
    program
        .effects()
        .find(|(_, effect)| effect.name == name)
        .map(|(id, _)| id)
        .unwrap()
}

/// 表を借りずに作るrow。引数の中で表を書き換えられる。
fn row_of(context: &Context, labels: Vec<Label>, tail: Tail) -> Row {
    Table::new(context).row(labels, tail)
}

impl Row {
    /// 解決したrowのラベル。
    pub fn list(&self) -> Vec<Label> {
        self.labels()
            .map(|(effect, args)| Label {
                effect,
                args: args.to_vec(),
            })
            .collect()
    }
}

/// 今のrowを1回だけ使う包含。
impl Table<'_> {
    fn missing(&self, effects: Vec<EffectId>) -> UnifyError {
        UnifyError::MissingEffects(self.context.collect(effects))
    }

    fn labelled(&self, labels: Vec<Label>) -> Labels {
        self.row(labels, Tail::Closed).with_tail(())
    }

    fn effect_multiplicity(&self, effect: EffectId) -> Multiplicity {
        self.context.effects[effect].multiplicity
    }

    fn include_row(&mut self, callee: &Row, ambient: &Row) -> Result<Vec<MaskItem>, UnifyError> {
        let mut masks = MaskTable::default();
        let mask = self.include_callee(callee, ambient, &mut masks)?;
        let items = masks.into_items();
        Ok(mask.map_or_else(Vec::new, |mask| items[mask.0 as usize].clone()))
    }

    fn open_spine(&mut self, ty: Ty) -> Ty {
        self.open_spine_prefix(ty, usize::MAX)
    }

    fn missing_labels(&self, callee: &Row, ambient: &Row) -> Vec<Label> {
        let (callee, ambient) = (self.resolve_row(callee), self.resolve_row(ambient));
        self.only(&callee, &ambient).with_tail(Tail::Closed).list()
    }

    /// 本体を読み終えた後の、1つの包含とその`mask`。
    fn include_callee(
        &mut self,
        callee: &Row,
        ambient: &Row,
        masks: &mut MaskTable,
    ) -> Result<Option<MaskIdx>, UnifyError> {
        let included = self.include(callee, ambient, Some(0));
        self.run_deferred();
        self.end_rows();
        let late = self.late_failures().pop();
        included.and(late.map_or(Ok(()), |late| Err(late.error)))?;
        Ok(self.call_mask(callee, ambient, masks))
    }

    /// `row`の末尾にラベルを、`row`に許しを足す。`row`が伸びないrowなら偽を返す。
    fn add_labels(&mut self, row: &Row, labels: Labels) -> Result<bool, UnifyError> {
        let end = Row::end(self.resolved_tail(row));
        let handled = self.handled(&labels).with_tail(Tail::Closed);
        let permits = self.permitted(&labels).with_tail(Tail::Closed);
        let added = self.include(&handled, &end, None);
        match added.and_then(|()| self.include(&permits, row, None)) {
            Ok(()) => Ok(true),
            Err(UnifyError::MissingEffects(_)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// シグネチャのrow変数`rigid`で終わる呼び出しを、本体を読み終えた後に`row`に含める。
    fn extend_to_rigid(&mut self, row: &Row, rigid: RowVar) -> bool {
        let open = matches!(self.resolved_tail(row), Tail::Var(end) if !self.is_rigid_row(end));
        let included = self.include_row(&Row::end(Tail::Var(rigid)), row);
        open && included.is_ok()
    }

    fn holds_sets(&self, a: &Row, b: &Row) -> bool {
        self.absent_set_labels(a, b).is_empty()
    }
}

#[test]
fn constructors_unify_only_with_themselves() {
    let context = test_context();
    let mut table = Table::new(&context);
    assert_eq!(table.unify(table.int, table.int), Ok(()));
    assert_eq!(
        table.unify(table.int, table.string),
        Err(UnifyError::Mismatch)
    );
    assert_eq!(table.unify(table.error, table.string), Ok(()));
}

#[test]
fn variables_are_bound_by_unification() {
    let context = test_context();
    let mut table = Table::new(&context);
    let v = table.fresh_var();
    let f = table.function(table.int, Row::pure(), v);
    let g = table.function(table.int, Row::pure(), table.bool);
    assert_eq!(table.unify(f, g), Ok(()));
    assert_eq!(shown(&table, v), "Bool");
}

#[test]
fn the_occurs_check_rejects_infinite_types() {
    let context = test_context();
    let mut table = Table::new(&context);
    let v = table.fresh_var();
    let f = table.function(v, Row::pure(), table.int);
    assert_eq!(table.unify(v, f), Err(UnifyError::Occurs));
}

#[test]
fn closed_rows_unify_regardless_of_order() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let a = row_of(table.context, vec![Label::plain(io)], Tail::Closed);
    assert_eq!(table.unify_row(&a, &a.clone()), Ok(()));
    assert_eq!(
        table.unify_row(&a, &Row::pure()),
        Err(table.missing(vec![io]))
    );
}

#[test]
fn an_open_row_absorbs_the_missing_labels() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let r = table.fresh_row_var();
    let open = row_of(table.context, vec![], Tail::Var(r));
    assert_eq!(
        table.unify_row(
            &open,
            &row_of(table.context, vec![Label::plain(io)], Tail::Closed)
        ),
        Ok(())
    );
    assert_eq!(
        table.resolve_row(&open),
        row_of(table.context, vec![Label::plain(io)], Tail::Closed)
    );
    // 許しは束縛に入らず、多重度を上げない
    let sigma = table.row_multiplicity_var(r);
    assert_eq!(
        solve(&table.multiplicity).0[sigma.index()],
        Multiplicity::Never
    );
}

#[test]
fn an_open_row_cannot_add_labels_to_a_closed_row() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let r = table.fresh_row_var();
    let open = row_of(table.context, vec![Label::plain(io)], Tail::Var(r));
    assert_eq!(
        table.unify_row(&open, &Row::pure()),
        Err(table.missing(vec![io]))
    );
}

#[test]
fn two_open_rows_share_a_fresh_tail() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let r1 = table.fresh_row_var();
    let r2 = table.fresh_row_var();
    let a = row_of(table.context, vec![Label::plain(io)], Tail::Var(r1));
    let b = row_of(table.context, vec![], Tail::Var(r2));
    assert_eq!(table.unify_row(&a, &b), Ok(()));
    let a = table.resolve_row(&a);
    let b = table.resolve_row(&b);
    assert_eq!(a.list(), vec![Label::plain(io)]);
    assert_eq!(b.list(), vec![Label::plain(io)]);
    assert_eq!(a.tail, b.tail);
}

#[test]
fn rows_with_the_same_tail_and_different_labels_report_the_missing_effects() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (io, var) = (table.context.externs.io, context.var());
    let r = table.fresh_row_var();
    let a = row_of(table.context, vec![Label::plain(var)], Tail::Var(r));
    let b = row_of(table.context, vec![], Tail::Var(r));
    assert_eq!(table.unify_row(&a, &b), Err(table.missing(vec![var])));
    // 許しは対にならないので、末尾が持てばよい (docs/spec/types.mdの「許しのラベルを決める」)
    let a = row_of(table.context, vec![Label::plain(io)], Tail::Var(r));
    assert_eq!(table.unify_row(&a, &b), Ok(()));
    assert_eq!(table.resolve_row(&b).list(), vec![Label::plain(io)]);
}

#[test]
fn a_variable_unified_with_error_becomes_error() {
    let context = test_context();
    let mut table = Table::new(&context);
    let v = table.fresh_var();
    assert_eq!(table.unify(v, table.error), Ok(()));
    assert_eq!(table.unify(v, table.int), Ok(()));
    assert_eq!(table.unify(v, table.string), Ok(()));
}

#[test]
fn export_keeps_an_open_row() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let r = table.fresh_row_var();
    let f = table.function(
        table.int,
        row_of(table.context, vec![Label::plain(io)], Tail::Var(r)),
        table.int,
    );
    assert_eq!(shown(&table, f), "Int -> <IO | _> Int");
    let v = table.fresh_var();
    assert_eq!(shown(&table, v), "_");
}

#[test]
fn rigid_variables_unify_only_with_themselves_and_flexible_variables() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (a, _) = table.fresh_rigid("a");
    let (b, _) = table.fresh_rigid("b");
    assert_eq!(table.unify(a, a), Ok(()));
    assert_eq!(table.unify(a, b), Err(UnifyError::Mismatch));
    assert_eq!(table.unify(a, table.int), Err(UnifyError::Mismatch));
    let v = table.fresh_var();
    assert_eq!(table.unify(v, a), Ok(()));
    assert_eq!(shown(&table, v), "a");
}

#[test]
fn a_rigid_row_variable_cannot_be_bound() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let e = table.fresh_rigid_row("e");
    let rigid = row_of(table.context, vec![], Tail::Var(e));
    assert_eq!(
        table.unify_row(
            &rigid,
            &row_of(table.context, vec![Label::plain(io)], Tail::Closed)
        ),
        Err(UnifyError::Mismatch)
    );
    let f = table.function(table.int, rigid.clone(), table.int);
    assert_eq!(shown(&table, f), "Int -> <e> Int");
}

#[test]
fn a_closed_callee_row_is_included_in_a_larger_row() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io_effect = table.context.externs.io;
    let io = row_of(table.context, vec![Label::plain(io_effect)], Tail::Closed);
    assert_eq!(table.include_row(&Row::pure(), &io), Ok(Vec::new()));
    assert_eq!(table.include_row(&io, &io), Ok(Vec::new()));
    assert_eq!(
        table.include_row(&io, &Row::pure()),
        Err(table.missing(vec![io_effect]))
    );
}

#[test]
fn a_rigid_callee_row_needs_the_same_variable_in_the_ambient_row() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let e = table.fresh_rigid_row("e");
    let callee = row_of(table.context, vec![], Tail::Var(e));
    let wider = row_of(table.context, vec![Label::plain(io)], Tail::Var(e));
    assert_eq!(table.include_row(&callee, &wider), Ok(Vec::new()));
    assert_eq!(table.include_row(&callee, &callee.clone()), Ok(Vec::new()));
    assert_eq!(
        table.include_row(
            &callee,
            &row_of(table.context, vec![Label::plain(io)], Tail::Closed)
        ),
        Err(UnifyError::MissingRowVar("e".to_string()))
    );
}

#[test]
fn open_spine_opens_only_the_rows_on_the_return_side() {
    let context = test_context();
    let mut table = Table::new(&context);
    let param = table.function(table.int, Row::pure(), table.int);
    let inner = table.function(table.int, Row::pure(), table.int);
    let f = table.function(param, Row::pure(), inner);
    let opened = table.open_spine(f);
    assert_eq!(shown(&table, opened), "(Int -> Int) -> <_> Int -> <_> Int");
}

#[test]
fn open_spine_prefix_opens_only_the_first_arrows() {
    let context = test_context();
    let mut table = Table::new(&context);
    let inner = table.function(table.int, Row::pure(), table.int);
    let f = table.function(table.int, Row::pure(), inner);
    assert_eq!(table.spine_len(f), 2);
    let opened = table.open_spine_prefix(f, 1);
    assert_eq!(shown(&table, opened), "Int -> <_> Int -> Int");
    assert_eq!(table.open_spine_prefix(f, 0), f);
}

#[test]
fn a_rigid_callee_row_extends_a_flexible_ambient_row() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let e = table.fresh_rigid_row("e");
    let fresh = table.fresh_row_var();
    let ambient = row_of(table.context, vec![Label::plain(io)], Tail::Var(fresh));
    let callee = row_of(table.context, vec![], Tail::Var(e));
    assert_eq!(table.include_row(&callee, &ambient), Ok(Vec::new()));
    let resolved = table.resolve_row(&ambient);
    assert_eq!(resolved.list(), vec![Label::plain(io)]);
    assert_eq!(resolved.tail, Tail::Var(e));
}

#[test]
fn binding_a_variable_passes_the_kind_of_its_type_to_the_variable() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (a, ra) = table.fresh_rigid("a");
    let v = table.fresh_var();
    // v の Kind は Unr でなければならない。v を a に束縛すると、a の Kind も Unr になる
    table.kind_at_most_when_solved(v, Bound::Const(Linearity::Unr));
    assert_eq!(table.unify(v, a), Ok(()));
    table.solve_kinds();
    let mu = table.rigid_linearity(ra);
    assert_eq!(
        residual_of(&table.linearity, &[mu]),
        vec![(Bound::Var(mu), Bound::Const(Linearity::Unr))]
    );
}

#[test]
fn closure_kinds_bound_each_partial_application() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (a, ra) = table.fresh_rigid("a");
    let m = table.fresh_arrow_lin();
    let inner = table.function_with(a, m, Row::pure(), a);
    let f = table.function(a, Row::pure(), inner);
    table.closure_kinds(f, 2, &[]);
    let ArrowLin::Var(m) = m else { unreachable!() };
    let mu = table.rigid_linearity(ra);
    assert_eq!(
        residual_of(&table.linearity, &[mu, m]),
        vec![(Bound::Var(mu), Bound::Var(m))]
    );
}

#[test]
fn an_error_row_unifies_with_any_row_without_binding() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let e = table.fresh_rigid_row("e");
    assert_eq!(
        table.unify_row(
            &Row::error(),
            &row_of(table.context, vec![Label::plain(io)], Tail::Closed)
        ),
        Ok(())
    );
    let rigid = row_of(table.context, vec![Label::plain(io)], Tail::Var(e));
    assert_eq!(table.unify_row(&rigid, &Row::error()), Ok(()));
    assert_eq!(table.resolve_row(&rigid), rigid);
}

#[test]
fn a_flexible_row_unified_with_an_error_row_becomes_an_error_row() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let r = table.fresh_row_var();
    let open = row_of(table.context, vec![], Tail::Var(r));
    let error = row_of(table.context, vec![Label::plain(io)], Tail::Error);
    assert_eq!(table.unify_row(&open, &error), Ok(()));
    assert_eq!(table.resolve_row(&open), error);
}

#[test]
fn an_error_row_is_included_and_includes_any_row() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    assert_eq!(
        table.include_row(&Row::error(), &Row::pure()),
        Ok(Vec::new())
    );
    assert_eq!(
        table.include_row(
            &row_of(table.context, vec![Label::plain(io)], Tail::Closed),
            &Row::error()
        ),
        Ok(Vec::new())
    );
    let e = table.fresh_rigid_row("e");
    let rigid = row_of(table.context, vec![], Tail::Var(e));
    assert_eq!(table.include_row(&rigid, &Row::error()), Ok(Vec::new()));
}

#[test]
fn an_error_row_keeps_its_own_labels() {
    // 末尾 `Error` が受け入れるのは相手の側にしかないラベルだけである。自分の側の既知のラベルは、閉じた row に
    // 含まれなければ報告する。綴り誤りの E1002 と無関係なエフェクトの誤りを隠さないため
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let io_error = row_of(table.context, vec![Label::plain(io)], Tail::Error);
    assert_eq!(
        table.unify_row(&io_error, &Row::pure()),
        Err(table.missing(vec![io]))
    );
    assert_eq!(
        table.include_row(&io_error, &Row::pure()),
        Err(table.missing(vec![io]))
    );
    let e = table.fresh_rigid_row("e");
    let rigid = row_of(table.context, vec![], Tail::Var(e));
    assert_eq!(
        table.unify_row(&io_error, &rigid),
        Err(table.missing(vec![io]))
    );
}

#[test]
fn io_is_once() {
    // 操作の多重度の最大を取ると、extern のエフェクトは `Never` になってしまう (docs/spec/types.md の「Kind」)
    let context = test_context();
    let table = Table::new(&context);
    assert_eq!(
        table.effect_multiplicity(table.context.externs.io),
        Multiplicity::Once
    );
}

#[test]
fn panic_is_never() {
    // `Panic` の操作は `never` だけで、起こすと呼び出し元へ戻らない (docs/spec/types.md の「Kind」)
    let context = test_context();
    let table = Table::new(&context);
    assert_eq!(
        table.effect_multiplicity(table.context.externs.panic),
        Multiplicity::Never
    );
}

#[test]
fn a_repeated_io_label_resolves_to_one() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = Label::plain(table.context.externs.io);
    let tail = table.fresh_row_var();
    let row = row_of(table.context, vec![io.clone()], Tail::Var(tail));
    assert_eq!(
        table.unify_row(
            &row_of(table.context, Vec::new(), Tail::Var(tail)),
            &row_of(table.context, vec![io.clone()], Tail::Closed)
        ),
        Ok(())
    );
    assert_eq!(
        table.resolve_row(&row),
        row_of(table.context, vec![io], Tail::Closed)
    );
}

#[test]
fn a_repeated_io_label_keeps_the_other_labels_in_place() {
    let program = crate::test_program("effect Fail where\n  fail : Unit -> Unit");
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let io = Label::plain(table.context.externs.io);
    let fail = Label::plain(effect_named(&program, "Fail"));
    let tail = table.fresh_row_var();
    let row = row_of(
        table.context,
        vec![io.clone(), fail.clone()],
        Tail::Var(tail),
    );
    assert_eq!(
        table.unify_row(
            &row_of(table.context, Vec::new(), Tail::Var(tail)),
            &row_of(table.context, vec![io.clone()], Tail::Closed)
        ),
        Ok(())
    );
    assert_eq!(
        table.resolve_row(&row),
        row_of(table.context, vec![io, fail], Tail::Closed)
    );
}

#[test]
fn a_rigid_callee_row_masks_the_handleable_labels_before_its_variable() {
    let program = crate::test_program("effect State s where\n  get : Unit -> s");
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let state = effect_named(&program, "State");
    let label = Label {
        effect: state,
        args: vec![table.int],
    };
    let e = table.fresh_rigid_row("e");
    let callee = row_of(table.context, Vec::new(), Tail::Var(e));
    let ambient = row_of(
        table.context,
        vec![label, Label::plain(table.context.externs.io)],
        Tail::Var(e),
    );
    assert_eq!(
        table.include_row(&callee, &ambient),
        Ok(vec![MaskItem {
            effect: state,
            keep: 0,
            skip: 1
        }])
    );
}

#[test]
fn a_mask_keeps_the_labels_the_callee_names() {
    let program = crate::test_program("effect State s where\n  get : Unit -> s");
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let state = effect_named(&program, "State");
    let label = Label {
        effect: state,
        args: vec![table.int],
    };
    let e = table.fresh_rigid_row("e");
    let callee = row_of(table.context, vec![label.clone()], Tail::Var(e));
    let ambient = row_of(table.context, vec![label.clone(), label], Tail::Var(e));
    assert_eq!(
        table.include_row(&callee, &ambient),
        Ok(vec![MaskItem {
            effect: state,
            keep: 1,
            skip: 1
        }])
    );
}

#[test]
fn labels_of_one_effect_pair_up_in_order() {
    let program = crate::test_program("effect State s where\n  get : Unit -> s");
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let state = effect_named(&program, "State");
    let label = |args: Vec<Ty>| Label {
        effect: state,
        args,
    };
    let a = row_of(
        table.context,
        vec![label(vec![table.int]), label(vec![table.string])],
        Tail::Closed,
    );
    let x = table.fresh_var();
    let y = table.fresh_var();
    let b = row_of(
        table.context,
        vec![label(vec![x]), label(vec![y])],
        Tail::Closed,
    );
    assert_eq!(table.unify_row(&a, &b), Ok(()));
    assert_eq!(shown(&table, x), "Int");
    assert_eq!(shown(&table, y), "String");
}

#[test]
fn labels_with_different_type_arguments_do_not_unify() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    let left = Label {
        effect: io,
        args: vec![table.string],
    };
    let right = Label {
        effect: io,
        args: vec![table.int],
    };
    assert_eq!(
        table.unify_row(
            &row_of(table.context, vec![left.clone()], Tail::Closed),
            &row_of(table.context, vec![right.clone()], Tail::Closed)
        ),
        Err(UnifyError::EffectArgs { left, right })
    );
}

#[test]
fn a_row_variable_cannot_occur_in_a_label_argument_of_its_row() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    let r = table.fresh_row_var();
    let open = row_of(table.context, Vec::new(), Tail::Var(r));
    let int = table.int;
    let g = table.function(int, open.clone(), int);
    let with_g = row_of(
        table.context,
        vec![Label {
            effect: io,
            args: vec![g],
        }],
        Tail::Var(table.fresh_row_var()),
    );
    assert_eq!(table.unify_row(&open, &with_g), Err(UnifyError::Occurs));
}

/// 関数を渡すラベル`Run`と、関数が起こす`Log`と`Tick`。
const RUN: &str = "effect Run a where\n  run : a -> Unit\n\neffect Log where\n  log : Unit -> Unit\n\neffect Tick where\n  tick : Unit -> Unit\n\nf : Unit -> Unit\nf () =\n  var x = 0\n  ()";

/// 自由な変数だけのrow。
fn free_row(table: &mut Table) -> Row {
    row_of(table.context, Vec::new(), Tail::Var(table.fresh_row_var()))
}

/// ラベル`Run (Int -> <row> Int)`。
fn run_label(table: &mut Table, program: &eml_hir::Program, row: Row) -> Label {
    let int = table.int;
    Label {
        effect: effect_named(program, "Run"),
        args: vec![table.function(int, row, int)],
    }
}

#[test]
fn a_tail_inside_a_label_argument_is_the_tail_of_the_row() {
    // `<Run (Int -> <e> Int) | e>`と`<Run (Int -> <Log> Int)>`。末尾から`e`は空になり、型引数の`<Log>`と合わない
    let program = crate::test_program(RUN);
    let context = Context::new(&program);
    for flipped in [false, true] {
        let mut table = Table::new(&context);
        let e = free_row(&mut table);
        let logs = row_of(
            table.context,
            vec![Label::plain(effect_named(&program, "Log"))],
            Tail::Closed,
        );
        let left = run_label(&mut table, &program, e.clone());
        let right = run_label(&mut table, &program, logs);
        let a = row_of(table.context, vec![left.clone()], e.tail);
        let b = row_of(table.context, vec![right.clone()], Tail::Closed);
        let (result, error) = if flipped {
            let error = UnifyError::EffectArgs {
                left: right,
                right: left,
            };
            (table.unify_row(&b, &a), error)
        } else {
            (
                table.unify_row(&a, &b),
                UnifyError::EffectArgs { left, right },
            )
        };
        assert_eq!(result, Err(error));
        assert_eq!(table.resolve_row(&e), Row::pure());
    }
}

#[test]
fn a_label_argument_extends_the_shared_tail_of_both_rows() {
    // `<Run (Int -> <e> Int) | e>`と`<Run (Int -> <Log> Int) | r>`。末尾を先につなぐので、型引数が`e`に足す`Log`は
    // `r`にも入る
    let program = crate::test_program(RUN);
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let e = free_row(&mut table);
    let r = free_row(&mut table);
    let logs = row_of(
        table.context,
        vec![Label::plain(effect_named(&program, "Log"))],
        Tail::Closed,
    );
    let left = run_label(&mut table, &program, e.clone());
    let right = run_label(&mut table, &program, logs.clone());
    let a = row_of(table.context, vec![left], e.tail);
    let b = row_of(table.context, vec![right], r.tail);
    assert_eq!(table.unify_row(&a, &b), Ok(()));
    assert_eq!(table.resolve_row(&e), logs);
    assert_eq!(table.resolve_row(&r), logs);
}

#[test]
fn a_tail_inside_the_arguments_of_repeated_labels_is_the_tail_of_the_row() {
    // `<Run (Int -> <e> Int), Run (Int -> <Tick | e> Int) | e>`と
    // `<Run (Int -> <Log> Int), Run (Int -> <Tick, Log> Int)>`。2つの型引数は互いに合うが、末尾とは合わない
    let program = crate::test_program(RUN);
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let e = free_row(&mut table);
    let log = Label::plain(effect_named(&program, "Log"));
    let tick = Label::plain(effect_named(&program, "Tick"));
    let ticks = row_of(&context, vec![tick.clone()], e.tail);
    let left = run_label(&mut table, &program, e.clone());
    let left_ticks = run_label(&mut table, &program, ticks);
    let right = run_label(
        &mut table,
        &program,
        row_of(&context, vec![log.clone()], Tail::Closed),
    );
    let right_ticks = run_label(
        &mut table,
        &program,
        row_of(&context, vec![tick, log], Tail::Closed),
    );
    let a = row_of(&context, vec![left.clone(), left_ticks], e.tail);
    let b = row_of(&context, vec![right.clone(), right_ticks], Tail::Closed);
    assert_eq!(
        table.unify_row(&a, &b),
        Err(UnifyError::EffectArgs { left, right })
    );
}

#[test]
fn a_tail_inside_a_nested_label_argument_is_the_tail_of_the_row() {
    // `<Run (Int -> <Run (Int -> <e> Int) | e> Int) | e>`と`<Run (Int -> <Run (Int -> <Log> Int), Log> Int)>`。
    // 内側のrowどうしは`e`が`<Log>`なら合うが、外側の末尾は`e`を空にする
    let program = crate::test_program(RUN);
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let e = free_row(&mut table);
    let log = Label::plain(effect_named(&program, "Log"));
    let inner = run_label(&mut table, &program, e.clone());
    let left = run_label(&mut table, &program, row_of(&context, vec![inner], e.tail));
    let inner = run_label(
        &mut table,
        &program,
        row_of(&context, vec![log.clone()], Tail::Closed),
    );
    let right = run_label(
        &mut table,
        &program,
        row_of(&context, vec![inner, log], Tail::Closed),
    );
    let a = row_of(&context, vec![left.clone()], e.tail);
    let b = row_of(table.context, vec![right.clone()], Tail::Closed);
    assert_eq!(
        table.unify_row(&a, &b),
        Err(UnifyError::EffectArgs { left, right })
    );
}

#[test]
fn an_infinite_label_argument_is_not_an_argument_mismatch() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    let int = table.int;
    let x = table.fresh_var();
    let label = |args: Vec<Ty>| Label { effect: io, args };
    let f = table.function(
        int,
        row_of(table.context, vec![label(vec![x])], Tail::Closed),
        int,
    );
    assert_eq!(
        table.unify_row(
            &row_of(table.context, vec![label(vec![x])], Tail::Closed),
            &row_of(table.context, vec![label(vec![f])], Tail::Closed)
        ),
        Err(UnifyError::Occurs)
    );
}

#[test]
fn children_of_arrows_are_the_parameter_the_row_and_the_result() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let string = table.string;
    let function = table.function(int, Row::pure(), string);
    let mut seen = Vec::new();
    table.shape(function).for_each_child(|child| {
        seen.push(match child {
            Child::Ty(ty) if ty == int => "param",
            Child::Ty(ty) if ty == string => "ret",
            Child::Ty(_) => "other",
            Child::Row(_) => "row",
        })
    });
    assert_eq!(seen, ["param", "row", "ret"]);
}

/// 共有する型の段の数。各段は1つ下の段を2回使うので、木として書き下すと 2^60 個の節点になる。代表ごとに1回だけ
/// 訪れる実装でなければ終わらない。
const SHARED_DEPTH: usize = 60;

/// 各段が `下の段 -> 下の段` である型。
fn shared_functions(table: &mut Table, bottom: Ty) -> Ty {
    let mut ty = bottom;
    for _ in 0..SHARED_DEPTH {
        ty = table.function(ty, Row::pure(), ty);
    }
    ty
}

/// 各段が `Int -> <IO 下の段> 下の段` である型。下の段をラベルの型引数と戻り値の2か所で使う。
fn shared_through_labels(table: &mut Table, bottom: Ty) -> Ty {
    let io = table.context.cell();
    let int = table.int;
    let mut ty = bottom;
    for _ in 0..SHARED_DEPTH {
        let row = row_of(
            table.context,
            vec![Label {
                effect: io,
                args: vec![ty],
            }],
            Tail::Closed,
        );
        ty = table.function(int, row, ty);
    }
    ty
}

#[test]
fn a_binder_far_below_a_shared_type_is_deferred_and_cut() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let y = table.fresh_var();
    let shared = shared_functions(&mut table, y);
    let v = table.fresh_var();
    assert_eq!(table.unify(v, shared), Ok(()));
    assert_eq!(table.resolve(v), shared);
    assert!(table.window.is_empty());
    // 束ね手は、最初の束ねがcapを付けた節点の60段下にある。探索は予算で止まり、束ねを先送りする
    let f = table.function(shared, Row::pure(), int);
    assert_eq!(table.unify(y, f), Ok(()));
    assert_eq!(table.window.len(), 1);
    assert!(
        marked(&table) <= BUDGET_MARKS,
        "{} nodes walked",
        marked(&table)
    );
    // 断った束ねは容疑者でない
    let w = table.fresh_var();
    let g = table.function(shared, Row::pure(), w);
    assert_eq!(table.unify(w, g), Err(UnifyError::Occurs));
    assert_eq!(table.resolve(w), w);
    assert_eq!(table.window.len(), 1);
    assert_eq!(table.cut_cycles(), vec![None]);
    assert_eq!(table.resolve(y), table.error);
    assert!(table.window.is_empty());
}

#[test]
fn the_row_occurs_check_visits_a_shared_type_once() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    let int = table.int;
    let shared = shared_functions(&mut table, int);
    let r = table.fresh_row_var();
    let open = row_of(table.context, Vec::new(), Tail::Var(r));
    let g = table.function(shared, open.clone(), int);
    let with_g = row_of(
        table.context,
        vec![Label {
            effect: io,
            args: vec![g],
        }],
        Tail::Var(table.fresh_row_var()),
    );
    assert_eq!(table.unify_row(&open, &with_g), Err(UnifyError::Occurs));
    let s = table.fresh_row_var();
    let other = row_of(table.context, Vec::new(), Tail::Var(s));
    let with_shared = row_of(
        table.context,
        vec![Label {
            effect: io,
            args: vec![shared],
        }],
        Tail::Closed,
    );
    assert_eq!(table.unify_row(&other, &with_shared), Ok(()));
    assert_eq!(table.resolve_row(&other), with_shared);
}

#[test]
fn unifying_two_equal_shared_types_visits_each_pair_once() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let x = table.fresh_var();
    let a = shared_functions(&mut table, x);
    let b = shared_functions(&mut table, int);
    assert_eq!(table.unify(a, b), Ok(()));
    assert_eq!(shown(&table, x), "Int");
}

#[test]
fn unifying_equal_shared_records_visits_each_pair_once() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let build = |table: &mut Table, bottom: Ty| {
        let mut ty = bottom;
        for _ in 0..SHARED_DEPTH {
            ty = table.tuple(vec![ty, ty]);
        }
        ty
    };
    let x = table.fresh_var();
    let a = build(&mut table, x);
    let b = build(&mut table, int);
    assert_eq!(table.unify(a, b), Ok(()));
    assert_eq!(shown(&table, x), "Int");
}

#[test]
fn the_walk_generation_restarts_after_wraparound() {
    let context = test_context();
    let mut table = Table::new(&context);
    table.marks.borrow_mut().generation = u32::MAX;
    let v = table.fresh_var();
    let f = table.function(v, Row::pure(), table.int);
    assert_eq!(table.unify(v, f), Err(UnifyError::Occurs));
    assert_eq!(table.marks.borrow().generation, 1);
    let w = table.fresh_var();
    assert_eq!(table.unify(w, table.int), Ok(()));
}

#[test]
fn unifying_label_arguments_remembers_the_unified_pairs() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let x = table.fresh_var();
    let a = shared_through_labels(&mut table, x);
    let b = shared_through_labels(&mut table, int);
    assert_eq!(table.unify(a, b), Ok(()));
    assert_eq!(shown(&table, x), "Int");
}

#[test]
fn a_kind_bound_of_a_shared_type_is_one_bound() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (int, string) = (table.int, table.string);
    let mx = table.fresh_lin_var();
    let x = table.fresh_var_with(mx);
    let my = table.fresh_lin_var();
    let y = table.fresh_var_with(my);
    // `Int`と`String`の上限はどちらも`Unr`なので落ちる。上の段はどれも子の上限が1つなので、それをそのまま持つ
    let mut shared = table.tuple(vec![x, int, y, string]);
    for _ in 0..SHARED_DEPTH {
        shared = table.tuple(vec![shared, shared]);
    }
    table.solve_kinds();
    let before = table.linearity.constraints.len();
    let Bound::Var(joint) = table.kind_bound(shared) else {
        panic!("two variables join into a variable")
    };
    assert_eq!(
        table.linearity.constraints[before..],
        [
            (Bound::Var(mx), Bound::Var(joint)),
            (Bound::Var(my), Bound::Var(joint))
        ]
    );
    // 2度目は覚え書きから読み、制約を足さない
    assert_eq!(table.kind_bound(shared), Bound::Var(joint));
    assert_eq!(table.linearity.constraints.len(), before + 2);
}

#[test]
fn kind_vars_of_a_shared_type_list_each_variable_once() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (a, ra) = table.fresh_rigid("a");
    let mut shared = a;
    let mut arrows = Vec::new();
    for _ in 0..SHARED_DEPTH {
        let m = table.fresh_lin_var();
        arrows.push(m);
        shared = table.function_with(shared, ArrowLin::Var(m), Row::pure(), shared);
    }
    // 外側の矢印から順に並び、最後に一番内側の rigid 変数が来る
    arrows.reverse();
    arrows.push(table.rigid_linearity(ra));
    assert_eq!(table.kind_vars(shared), (arrows, Vec::new()));
}

#[test]
fn each_walk_ends_before_the_next_one_starts() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let x = table.fresh_var();
    let pair = table.tuple(vec![x, int]);
    // エントリごとに印の処理を終えていなければ、次のエントリの開始で debug ビルドが止まる
    let v = table.fresh_var();
    assert_eq!(table.unify(v, pair), Ok(()));
    table.solve_kinds();
    assert!(matches!(table.kind_bound(pair), Bound::Var(_)));
    assert_eq!(table.kind_vars(pair), (Vec::new(), Vec::new()));
    assert!(matches!(table.kind_bound(pair), Bound::Var(_)));
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a marking walk started inside another")]
fn a_walk_cannot_start_inside_another() {
    let context = test_context();
    let table = Table::new(&context);
    let _outer = table.start_walk();
    let _inner = table.start_walk();
}

#[test]
fn unsolved_lists_free_variables_and_open_rows_once() {
    let context = test_context();
    let mut table = Table::new(&context);
    let a = table.fresh_var();
    let b = table.fresh_var();
    let tail = table.fresh_row_var();
    let open = row_of(table.context, Vec::new(), Tail::Var(tail));
    let f = table.function(a, open, b);
    let pair = table.tuple(vec![f, a]);
    assert_eq!(table.unify(b, table.int), Ok(()));
    let (vars, rows) = table.unsolved([pair, f]);
    assert_eq!(vars, vec![table.resolve(a)]);
    assert_eq!(rows, vec![tail]);
}

#[test]
fn a_closed_row_variable_reads_as_the_empty_row() {
    let context = test_context();
    let mut table = Table::new(&context);
    let tail = table.fresh_row_var();
    let open = row_of(table.context, Vec::new(), Tail::Var(tail));
    let f = table.function(table.int, open, table.int);
    table.close_row(tail);
    assert_eq!(shown(&table, f), "Int -> Int");
    assert_eq!(table.unsolved([f]), (Vec::new(), Vec::new()));
}

#[test]
fn missing_labels_pairs_same_effect_labels_in_order() {
    let program = crate::test_program("effect Ask where\n  ask : Unit -> Int");
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let ask = effect_named(&program, "Ask");
    let io = table.context.externs.io;
    let r = table.fresh_row_var();
    let callee = row_of(
        table.context,
        vec![Label::plain(ask), Label::plain(io), Label::plain(ask)],
        Tail::Closed,
    );
    let ambient = row_of(table.context, vec![Label::plain(ask)], Tail::Var(r));
    assert_eq!(
        table.missing_labels(&callee, &ambient),
        vec![Label::plain(ask), Label::plain(io)]
    );
    assert_eq!(table.missing_labels(&ambient, &callee), Vec::new());
    // 数えるだけで、今の row の末尾は束縛しない
    assert_eq!(table.resolve_row(&ambient).tail, Tail::Var(r));
}

/// 型引数を1つ取る`S`と、型引数のない`A`、`B`を宣言するプログラム。
fn row_program() -> eml_hir::Program {
    crate::test_program(
        "effect S s where\n  get : Unit -> s\n\neffect A where\n  a : Unit -> Unit\n\neffect B where\n  b : Unit -> Unit",
    )
}

#[test]
fn a_closed_callee_binds_and_makes_no_row_variable() {
    let program = row_program();
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let s = effect_named(&program, "S");
    let a = Label::plain(effect_named(&program, "A"));
    let arg = table.fresh_var();
    let with = |ty| Label {
        effect: s,
        args: vec![ty],
    };
    let tail = table.fresh_row_var();
    let ambient = row_of(
        table.context,
        vec![a.clone(), with(table.int)],
        Tail::Var(tail),
    );
    let mut masks = MaskTable::default();
    let before = table.row_vars.len();
    for callee in [
        row_of(table.context, vec![with(arg)], Tail::Closed),
        row_of(table.context, vec![a], Tail::Closed),
    ] {
        assert_eq!(
            table.include_callee(&callee, &ambient, &mut masks),
            Ok(None)
        );
    }
    assert_eq!(table.row_vars.len(), before);
    assert_eq!(table.resolved_tail(&ambient), Tail::Var(tail));
    assert_eq!(table.resolve(arg), table.int);
}

#[test]
fn an_ambient_index_grows_with_the_tail() {
    let program = row_program();
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let a = effect_named(&program, "A");
    let b = effect_named(&program, "B");
    let io = Label::plain(table.context.externs.io);
    let e = table.fresh_rigid_row("e");
    let tail = table.fresh_row_var();
    let ambient = row_of(
        table.context,
        vec![io.clone(), Label::plain(a)],
        Tail::Var(tail),
    );
    let mut masks = MaskTable::default();
    assert_eq!(table.resolved_tail(&ambient), Tail::Var(tail));
    // 伸びた部分のexternのラベルは、前の部分のものと重なる
    let grown = row_of(
        table.context,
        vec![io.clone(), Label::plain(b), Label::plain(a)],
        Tail::Var(e),
    );
    assert_eq!(table.unify_row(&open_row(tail), &grown), Ok(()));
    let callee = |labels: Vec<Label>| row_of(table.context, labels, Tail::Var(e));
    let item = |effect, keep, skip| MaskItem { effect, keep, skip };
    let mut mask = |labels| {
        table
            .include_callee(&callee(labels), &ambient, &mut masks)
            .unwrap()
    };
    let all = mask(vec![io]);
    let one = mask(vec![Label::plain(a)]);
    assert_eq!(mask(vec![Label::plain(a)]), one);
    assert_eq!(mask(Vec::new()), all);
    assert_eq!((all, one), (Some(MaskIdx(0)), Some(MaskIdx(1))));
    assert_eq!(
        masks.into_items(),
        vec![
            vec![item(a, 0, 2), item(b, 0, 1)],
            vec![item(a, 1, 1), item(b, 0, 1)],
        ]
    );
}

#[test]
fn a_label_argument_that_extends_the_ambient_tail_is_counted_in_the_mask() {
    // 今のrow`<S (Int -> <| t> Int) | t>`に`<S (Int -> <A | e> Int) | e>`を含めると、型引数が今のrowの末尾を伸ばす
    let program = row_program();
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let int = table.int;
    let a = effect_named(&program, "A");
    let s = effect_named(&program, "S");
    let e = table.fresh_rigid_row("e");
    let tail = table.fresh_row_var();
    let inner = row_of(table.context, vec![Label::plain(a)], Tail::Var(e));
    let performs = |table: &mut Table, row: &Row| Label {
        effect: s,
        args: vec![table.function(int, row.clone(), int)],
    };
    let callee = row_of(
        table.context,
        vec![performs(&mut table, &inner)],
        Tail::Var(e),
    );
    let ambient = row_of(
        table.context,
        vec![performs(&mut table, &open_row(tail))],
        Tail::Var(tail),
    );
    assert_eq!(
        table.include_row(&callee, &ambient),
        Ok(vec![MaskItem {
            effect: a,
            keep: 0,
            skip: 1
        }])
    );
    assert_eq!(table.resolve_row(&open_row(tail)), inner);
}

#[test]
fn a_resolved_row_is_read_again_after_a_cut() {
    let program = row_program();
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let a = Label::plain(effect_named(&program, "A"));
    let s = effect_named(&program, "S");
    let int = table.int;
    let tail = table.fresh_row_var();
    // 今のrowの変数と、伸びる変数を分ける。間をたどった結果だけが覚え書きに残る
    let ambient = open_row(table.fresh_row_var());
    assert_eq!(table.unify_row(&ambient, &open_row(tail)), Ok(()));
    let function = table.function(int, open_row(tail), int);
    let tower = list_tower(&mut table, function, 60);
    tie(&mut table, tower);
    let holding = Label {
        effect: s,
        args: vec![tower],
    };
    assert_eq!(
        table.add_labels(&open_row(tail), table.labelled(vec![a.clone(), holding])),
        Ok(true)
    );
    let callee = row_of(table.context, vec![a.clone()], Tail::Closed);
    assert_eq!(table.missing_labels(&callee, &ambient), Vec::new());
    assert_eq!(table.cut_cycles().len(), 1);
    assert_eq!(table.missing_labels(&callee, &ambient), vec![a]);
    assert_eq!(table.resolved_tail(&ambient), Tail::Error);
}

/// 呼び出し先の末尾を新しい変数`rest`にして今のrow全体と単一化し、`mask`を残りのrowのラベルから数える包含。
/// `Table::include_callee`は、これと同じ解、同じ誤り、同じ`mask`を出さなければならない。
fn include_by_unifying(
    table: &mut Table,
    callee: &Row,
    ambient: &Row,
) -> Result<Vec<MaskItem>, UnifyError> {
    let callee = table.resolve_row(callee);
    let (labels, tail) = (callee.list(), callee.tail);
    let rest = open_row(table.fresh_row_var());
    let opened = row_of(table.context, labels.clone(), rest.tail);
    table.unify_row(&opened, ambient)?;
    let Tail::Var(rigid) = tail else {
        return Ok(Vec::new());
    };
    let rest = table.resolve_row(&rest);
    match rest.tail {
        Tail::Error => return Ok(Vec::new()),
        Tail::Var(open) if open == rigid => {}
        Tail::Var(open) if !table.is_rigid_row(open) => {
            table.unify_row(&open_row(open), &open_row(rigid))?;
        }
        _ => {
            return Err(UnifyError::MissingRowVar(table.row_name(rigid).to_string()));
        }
    }
    let count = |labels: &[Label], effect| {
        labels.iter().filter(|label| label.effect == effect).count() as u32
    };
    let mut mask: Vec<MaskItem> = Vec::new();
    for &Label { effect, .. } in &rest.list() {
        if !table.context.effects[effect].external && mask.iter().all(|item| item.effect != effect)
        {
            mask.push(MaskItem {
                effect,
                keep: count(&labels, effect),
                skip: count(&rest.list(), effect),
            });
        }
    }
    Ok(mask)
}

struct RowGen {
    state: u64,
    /// 型引数を取る`S`が先頭である。
    effects: Vec<EffectId>,
    types: Vec<Ty>,
    free: Vec<RowVar>,
    rigid: Vec<RowVar>,
}

impl RowGen {
    fn below(&mut self, bound: usize) -> usize {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        (self.state % bound as u64) as usize
    }

    fn pick<T: Copy>(&mut self, from: impl Fn(&Self) -> &Vec<T>) -> T {
        let index = self.below(from(self).len());
        from(self)[index]
    }

    fn row(&mut self, table: &Table, width: usize, free: bool) -> Row {
        let labels = (0..self.below(width + 1))
            .map(|_| {
                let effect = self.pick(|this| &this.effects);
                let args = if effect == self.effects[0] {
                    vec![self.pick(|this| &this.types)]
                } else {
                    Vec::new()
                };
                Label { effect, args }
            })
            .collect();
        let tail = match self.below(8) {
            0 | 1 => Tail::Closed,
            2 => Tail::Error,
            3..=5 if free => Tail::Var(self.pick(|this| &this.free)),
            _ => Tail::Var(self.pick(|this| &this.rigid)),
        };
        row_of(table.context, labels, tail)
    }
}

/// 包含を解く手順が今のrowにする操作。`which`は今のrowの番号である。
trait Ambients {
    fn include(
        &mut self,
        table: &mut Table,
        callee: &Row,
        which: usize,
    ) -> Result<Vec<MaskItem>, UnifyError>;
    fn missing(&mut self, table: &Table, callee: &Row, which: usize) -> Vec<Label>;
    /// ラベルか末尾を足す先のrow。
    fn end(&mut self, table: &Table, which: usize) -> Row;
}

/// 包含を、今のrow全体との単一化で解くモデル。
struct Whole(Vec<Row>);

impl Ambients for Whole {
    fn include(
        &mut self,
        table: &mut Table,
        callee: &Row,
        which: usize,
    ) -> Result<Vec<MaskItem>, UnifyError> {
        include_by_unifying(table, callee, &self.0[which])
    }

    fn missing(&mut self, table: &Table, callee: &Row, which: usize) -> Vec<Label> {
        let mut left = table.resolve_row(&self.0[which]).list();
        let mut missing = table.resolve_row(callee).list();
        missing.retain(|label| {
            let pair = left.iter().position(|other| other.effect == label.effect);
            pair.map(|place| left.remove(place)).is_none()
        });
        missing
    }

    fn end(&mut self, _: &Table, which: usize) -> Row {
        self.0[which].clone()
    }
}

/// `Table::include_callee`による包含。足りないラベルは、ラベルを1つずつ対にした答えとも比べる。
struct Indexed {
    rows: Whole,
    ambients: Vec<Row>,
    masks: MaskTable,
}

impl Ambients for Indexed {
    fn include(
        &mut self,
        table: &mut Table,
        callee: &Row,
        which: usize,
    ) -> Result<Vec<MaskItem>, UnifyError> {
        let mask = table.include_callee(callee, &self.ambients[which], &mut self.masks)?;
        Ok(mask.map_or_else(Vec::new, |mask| self.masks.item(mask).to_vec()))
    }

    fn missing(&mut self, table: &Table, callee: &Row, which: usize) -> Vec<Label> {
        let missing = table.missing_labels(callee, &self.ambients[which]);
        assert_eq!(missing, self.rows.missing(table, callee, which));
        missing
    }

    fn end(&mut self, _: &Table, which: usize) -> Row {
        self.ambients[which].clone()
    }
}

/// 切った後の今のrowを読み、末尾が同じ表で今のrow全体を解決した末尾と等しいことを確かめる。
fn read_after_a_cut(
    table: &mut Table,
    rows: &mut RowGen,
    state: &mut impl Ambients,
    ambients: &[Row],
) {
    for (which, ambient) in ambients.iter().enumerate() {
        state.missing(table, &rows.row(table, 6, true), which);
        let end = state.end(table, which);
        assert_eq!(table.resolved_tail(&end), table.resolved_tail(ambient));
    }
}

/// 種`seed`のプログラムを流し、操作ごとの結果と、すべての変数と今のrowの解を文字列にする。閉路を切ったら、そこまでの
/// 文字列を返す。モデルの`rest`は先送りの束ねを増やすので、切る変数がモデルと変わり、切ったrowに残るラベルも変わる。
/// それが起きるのは、必ずE2005を得る本体だけである。切った後のrowは、`Indexed`が同じ表で確かめる。
fn run_inclusions<A: Ambients>(
    seed: u64,
    program: &eml_hir::Program,
    context: &Context,
    start: impl FnOnce(&[Row]) -> A,
) -> String {
    let mut table = Table::new(context);
    let vars: Vec<Ty> = (0..3).map(|_| table.fresh_var()).collect();
    let mut rows = RowGen {
        state: seed.wrapping_mul(0x2545_f491_4f6c_dd1d) | 1,
        effects: ["S", "A", "B", "IO"]
            .map(|name| effect_named(program, name))
            .to_vec(),
        types: vec![table.int, table.string, vars[0], vars[1], vars[2]],
        free: (0..3).map(|_| table.fresh_row_var()).collect(),
        rigid: ["e", "f"].map(|name| table.fresh_rigid_row(name)).to_vec(),
    };
    for _ in 0..3 {
        let (row, param) = (rows.row(&table, 2, true), rows.pick(|this| &this.types));
        let function = table.function(param, row, table.int);
        rows.types.push(function);
    }
    if rows.below(4) == 0 {
        // 予算より深い型。自分を含む束ねは先送りになり、途中の閉路のパスが切る
        let function = table.function(table.int, open_row(rows.free[0]), table.int);
        let tower = list_tower(&mut table, function, 60);
        tie(&mut table, tower);
        rows.types.extend([tower; 4]);
    }
    let ambients: Vec<Row> = (0..2).map(|_| rows.row(&table, 6, true)).collect();
    let mut state = start(&ambients);
    let mut out = String::new();
    for _ in 0..8 {
        let which = rows.below(2);
        match rows.below(12) {
            0 | 1 => {
                let (left, right) = (
                    open_row(rows.pick(|this| &this.free)),
                    rows.row(&table, 2, true),
                );
                out += &format!("{:?}\n", table.unify_row(&left, &right));
            }
            2..=4 => {
                let callee = rows.row(&table, 3, true);
                let missing = state.missing(&table, &callee, which);
                out += &format!("missing {missing:?}\n");
                let end = state.end(&table, which);
                if table.resolved_tail(&callee) != table.resolved_tail(&end) {
                    out += &format!(
                        "add {:?}\n",
                        table.add_labels(&end, table.labelled(missing))
                    );
                }
            }
            5 => {
                let rigid = rows.pick(|this| &this.rigid);
                let end = state.end(&table, which);
                out += &format!("extend {:?}\n", table.extend_to_rigid(&end, rigid));
            }
            6 => {
                let cut = table.cut_cycles();
                out += &format!("cut {}\n", cut.len());
                if !cut.is_empty() {
                    read_after_a_cut(&mut table, &mut rows, &mut state, &ambients);
                    return out;
                }
            }
            _ => {
                let callee = rows.row(&table, 3, false);
                let included = state.include(&mut table, &callee, which);
                out += &format!("{included:?}\n");
                // 失敗した包含が残す束縛は、モデルと違ってよい
                if included.is_err() {
                    return out;
                }
            }
        }
    }
    let int = table.int;
    let solved: Vec<Row> = ambients
        .iter()
        .cloned()
        .chain(rows.free.iter().map(|&var| open_row(var)))
        .collect();
    let mut shown: Vec<Ty> = solved
        .into_iter()
        .map(|row| table.function(int, row, int))
        .collect();
    shown.extend(vars);
    let cut = table.cut_cycles();
    out += &format!("cut {}\n", cut.len());
    if !cut.is_empty() {
        read_after_a_cut(&mut table, &mut rows, &mut state, &ambients);
        return out;
    }
    for ty in shown {
        out += &table.show(ty, program);
        out.push('\n');
    }
    out
}

fn compare_inclusions(seeds: std::ops::Range<u64>) {
    let program = row_program();
    let context = Context::new(&program);
    // モデルの出力がそれを含む種の数。どの操作も通ったことを確かめる
    let mut reached = [
        "MaskItem",
        "EffectArgs",
        "missing [L",
        "add Ok(true)",
        "extend true",
        "cut 1",
    ]
    .map(|wanted| (wanted, 0));
    for seed in seeds {
        let model = run_inclusions(seed, &program, &context, |rows| Whole(rows.to_vec()));
        let indexed = run_inclusions(seed, &program, &context, |rows| Indexed {
            rows: Whole(rows.to_vec()),
            ambients: rows.to_vec(),
            masks: MaskTable::default(),
        });
        assert_eq!(indexed, model, "seed {seed}");
        for (wanted, seeds) in &mut reached {
            *seeds += usize::from(model.contains(*wanted));
        }
    }
    assert!(reached.iter().all(|&(_, seeds)| seeds > 0), "{reached:?}");
}

/// 種`seed`の包含1つの項目を、書いたラベルをそのまま数えた答えと比べる。今のrowは、束縛したrow変数の鎖に分けて書き、末尾の
/// 半分は、包含が`e`に束縛する自由な変数である。
fn compare_mask(seed: u64, program: &eml_hir::Program, context: &Context) -> usize {
    let mut table = Table::new(context);
    let effects = ["S", "A", "B", "IO"].map(|name| effect_named(program, name));
    let mut state = seed.wrapping_mul(0x2545_f491_4f6c_dd1d) | 1;
    let mut below = |limit: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % limit
    };
    let rigid = Tail::Var(table.fresh_rigid_row("e"));
    let mut written: Vec<Vec<EffectId>> = Vec::new();
    for limit in [4, 4, 4, 4] {
        let count = below(limit);
        written.push((0..count).map(|_| effects[below(4) as usize]).collect());
    }
    let labels = |table: &mut Table, effects: &[EffectId]| -> Vec<Label> {
        let args = |table: &mut Table, effect: EffectId| {
            let arity = table.context.effects[effect].arity;
            (0..arity).map(|_| table.fresh_var()).collect()
        };
        let label = |&effect: &EffectId| Label {
            effect,
            args: args(table, effect),
        };
        effects.iter().map(label).collect()
    };
    let own = labels(&mut table, &written[0]);
    let callee = table.row(own, rigid);
    // 呼び出し先のラベルをすべて持つ今のrowだけを試す
    let mut tail = if below(2) == 0 {
        Tail::Var(table.fresh_row_var())
    } else {
        rigid
    };
    for part in &written {
        let own = labels(&mut table, part);
        let row = table.row(own, tail);
        let var = table.fresh_row_var();
        table.unify_row(&Row::end(Tail::Var(var)), &row).unwrap();
        tail = Tail::Var(var);
    }
    let count = |written: &[Vec<EffectId>], effect: EffectId| {
        let all = written.iter().flatten();
        all.filter(|&&own| own == effect).count() as u32
    };
    let mut expected: Vec<MaskItem> = effects[..3]
        .iter()
        .map(|&effect| {
            let keep = count(&written[..1], effect);
            MaskItem {
                effect,
                keep,
                skip: count(&written, effect) - keep,
            }
        })
        .filter(|item| item.skip > 0)
        .collect();
    expected.sort_by_key(|item| context.effects[item.effect].key);
    let found = table.include_row(&callee, &Row::end(tail)).unwrap();
    assert_eq!(found, expected, "seed {seed}");
    found.len()
}

#[test]
fn a_mask_agrees_with_counting_the_written_labels() {
    let program = row_program();
    let context = Context::new(&program);
    let items: usize = (0..2_000)
        .map(|seed| compare_mask(seed, &program, &context))
        .sum();
    assert!(items > 1_000, "{items}");
}

#[test]
fn an_indexed_inclusion_agrees_with_unifying_the_whole_row() {
    compare_inclusions(1..1_000);
}

#[test]
#[ignore = "full differential set"]
fn an_indexed_inclusion_agrees_with_unifying_the_whole_row_full() {
    compare_inclusions(1..200_000);
}

/// 型引数が合わない呼び出しに、足りている許しを足りないと言わない。合わなかった型引数は、`IO`を受け取れないrowへの関係を
/// 残して終わるので、呼び出しの許しを先に流さないと、`IO`がそこで断られる。
#[test]
fn a_call_with_wrong_label_arguments_lacks_no_permission() {
    let program = row_program();
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let io = Label::plain(table.context.externs.io);
    let a = Label::plain(effect_named(&program, "A"));
    let state = |arg| Label {
        effect: effect_named(&program, "S"),
        args: vec![arg],
    };
    let end = Tail::Var(table.fresh_rigid_row("e"));
    let open = Tail::Var(table.fresh_row_var());
    assert_eq!(
        table.include(&Row::end(end), &Row::end(open), Some(0)),
        Ok(())
    );
    let (unit, int) = (table.unit, table.int);
    let through = table.function(unit, Row::end(open), int);
    let closed = row_of(table.context, vec![a], Tail::Closed);
    let closed = table.function(unit, closed, int);
    let callee = row_of(table.context, vec![io, state(through)], end);
    let ambient = row_of(table.context, vec![state(closed)], open);
    assert_eq!(
        table.include(&callee, &ambient, Some(1)),
        Err(UnifyError::EffectArgs {
            left: state(through),
            right: state(closed),
        })
    );
}

#[test]
fn add_labels_extends_only_a_free_tail() {
    let program = crate::test_program("effect Ask where\n  ask : Unit -> Int");
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let ask = Label::plain(effect_named(&program, "Ask"));
    let io = Label::plain(table.context.externs.io);
    let free = table.fresh_row_var();
    let open = row_of(table.context, vec![io.clone()], Tail::Var(free));
    assert_eq!(
        table.add_labels(&open, table.labelled(vec![ask.clone()])),
        Ok(true)
    );
    let resolved = table.resolve_row(&open);
    assert_eq!(resolved.list(), vec![ask.clone(), io.clone()]);
    let Tail::Var(rest) = resolved.tail else {
        panic!("the extended row keeps a free tail")
    };
    assert_ne!(rest, free);
    assert!(!table.is_rigid_row(rest));

    let e = table.fresh_rigid_row("e");
    let rigid = row_of(table.context, Vec::new(), Tail::Var(e));
    assert_eq!(
        table.add_labels(&rigid, table.labelled(vec![ask.clone()])),
        Ok(false)
    );
    assert_eq!(table.resolve_row(&rigid), rigid);
    let closed = row_of(table.context, vec![io], Tail::Closed);
    assert_eq!(
        table.add_labels(&closed, table.labelled(vec![ask])),
        Ok(false)
    );
    assert_eq!(table.resolve_row(&closed), closed);
}

#[test]
fn extend_to_rigid_binds_only_a_free_tail() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = Label::plain(table.context.externs.io);
    let e = table.fresh_rigid_row("e");
    let free = table.fresh_row_var();
    let open = row_of(table.context, vec![io.clone()], Tail::Var(free));
    assert!(table.extend_to_rigid(&open, e));
    let resolved = table.resolve_row(&open);
    assert_eq!(resolved.list(), vec![io.clone()]);
    assert_eq!(resolved.tail, Tail::Var(e));

    let closed = row_of(table.context, vec![io], Tail::Closed);
    assert!(!table.extend_to_rigid(&closed, e));
    assert_eq!(table.resolve_row(&closed), closed);
    let f = table.fresh_rigid_row("f");
    let rigid = row_of(table.context, Vec::new(), Tail::Var(f));
    assert!(!table.extend_to_rigid(&rigid, e));
    assert_eq!(table.resolve_row(&rigid), rigid);
}

#[test]
fn token_occurs_finds_a_rigid_in_a_label_argument_and_in_a_function_type() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    let (h, h_rigid) = table.fresh_rigid("h");
    let (_, other_rigid) = table.fresh_rigid("g");
    let token = Token::Rigid(h_rigid);
    assert!(table.token_occurs(token, h));
    assert!(!table.token_occurs(Token::Rigid(other_rigid), h));
    assert!(!table.token_occurs(token, table.int));
    // 関数の型の引数と結果の中
    let function = table.function(h, Row::pure(), table.int);
    assert!(table.token_occurs(token, function));
    let function = table.function(table.int, Row::pure(), h);
    assert!(table.token_occurs(token, function));
    let function = table.function(table.int, Row::pure(), table.bool);
    assert!(!table.token_occurs(token, function));
    // ラベルの型引数の中は、rowからも、rowを持つ関数の型からも見つかる
    let site = table.context.var();
    let carrying = Label {
        effect: io,
        args: vec![h],
    };
    let carrying = row_of(
        table.context,
        vec![carrying, Label::plain(site)],
        Tail::Closed,
    );
    let function = table.function(table.int, carrying, table.int);
    assert!(table.token_occurs(token, function));
    // エフェクトの印はラベルにだけ当たり、型の節点には当たらない
    assert!(table.token_occurs(Token::Effect(site), function));
    assert!(!table.token_occurs(Token::Effect(site), h));
}

/// 範囲の中の深さで作った定数と、外の深さの変数を作る。
fn scoped_region(table: &mut Table) -> (Ty, RigidVar) {
    table.level = 1;
    let linearity = table.fresh_lin_var();
    let region = table.fresh_region_rigid("h1", linearity);
    table.level = 0;
    region
}

/// 外の深さの変数を範囲の定数を持つ型に束縛すると、脱出を記録し、変数を`Error`に束縛する
/// (docs/spec/types.mdの「範囲の外へ出る閉包」)。
#[test]
fn binding_an_outer_variable_to_a_scoped_constant_escapes() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (h, rigid) = scoped_region(&mut table);
    let v = table.fresh_var();
    let pair = table.tuple(vec![h, table.int]);
    assert_eq!(table.unify(v, pair), Ok(()));
    let escapes = table.take_escapes();
    assert_eq!(escapes.len(), 1);
    assert_eq!(escapes[0].token, Token::Rigid(rigid));
    assert!(!table.token_occurs(Token::Rigid(rigid), v));
    assert_eq!(table.resolve(v), table.error);
}

/// 外の深さのrow変数を、範囲のエフェクトのラベルを持つrowに束縛すると脱出する。
#[test]
fn binding_an_outer_row_to_a_scoped_effect_escapes() {
    let context = test_context();
    let mut table = Table::new(&context);
    let panic = context.var();
    table.level = 1;
    table.scope_effect(panic);
    table.level = 0;
    let var = table.fresh_row_var();
    let outer = row_of(table.context, Vec::new(), Tail::Var(var));
    let inner = row_of(table.context, vec![Label::plain(panic)], Tail::Closed);
    assert_eq!(table.unify_row(&outer, &inner), Ok(()));
    let escapes = table.take_escapes();
    assert_eq!(escapes.len(), 1);
    assert_eq!(escapes[0].token, Token::Effect(panic));
}

/// 節のrigidなrow変数が、外の深さのrowの末尾になっても脱出する。
#[test]
fn a_scoped_row_variable_as_an_outer_tail_escapes() {
    let context = test_context();
    let mut table = Table::new(&context);
    table.level = 1;
    let e = table.fresh_rigid_row("e");
    table.level = 0;
    let var = table.fresh_row_var();
    let outer = row_of(table.context, Vec::new(), Tail::Var(var));
    let inner = row_of(table.context, Vec::new(), Tail::Var(e));
    assert_eq!(table.unify_row(&outer, &inner), Ok(()));
    let escapes = table.take_escapes();
    assert_eq!(escapes.len(), 1);
    assert_eq!(escapes[0].token, Token::Row(e));
}

/// 範囲の中の変数は、外の変数の束縛に入ると外の深さに下がる。その後で範囲の定数に束縛すると脱出する。範囲の中の
/// 変数のまま束縛するなら脱出しない。
#[test]
fn a_lowered_variable_escapes_when_it_is_bound_later() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (h, rigid) = scoped_region(&mut table);
    table.level = 1;
    let inner = table.fresh_var();
    let kept = table.fresh_var();
    table.level = 0;
    let outer = table.fresh_var();
    let list = table.tuple(vec![inner, table.int]);
    assert_eq!(table.unify(outer, list), Ok(()));
    assert_eq!(table.escape_count(), 0);
    assert_eq!(table.unify(kept, h), Ok(()));
    assert_eq!(table.escape_count(), 0);
    assert_eq!(table.unify(inner, h), Ok(()));
    let escapes = table.take_escapes();
    assert_eq!(escapes.len(), 1);
    assert_eq!(escapes[0].token, Token::Rigid(rigid));
}

/// 解く間に作る変数は深さを持たず、どの定数にも束縛できる。外の深さの変数の束縛に入れば、そこで外の深さに下がる。
#[test]
fn a_solving_variable_is_lowered_by_a_binding() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (h, rigid) = scoped_region(&mut table);
    table.level = u32::MAX;
    let free = table.fresh_var();
    let solving = table.fresh_var();
    assert_eq!(table.unify(free, h), Ok(()));
    assert_eq!(table.escape_count(), 0);
    table.level = 0;
    let outer = table.fresh_var();
    table.level = u32::MAX;
    let pair = table.tuple(vec![solving, table.int]);
    assert_eq!(table.unify(outer, pair), Ok(()));
    assert_eq!(table.unify(solving, h), Ok(()));
    let escapes = table.take_escapes();
    assert_eq!(escapes.len(), 1);
    assert_eq!(escapes[0].token, Token::Rigid(rigid));
}

#[test]
fn a_read_of_a_tuple_of_functions_allocates_no_node() {
    let context = test_context();
    let mut table = Table::new(&context);
    let elements = (0..1_000)
        .map(|_| table.function(table.int, Row::pure(), table.int))
        .collect();
    let tuple = table.tuple(elements);
    let before = table.shapes.len();
    assert_eq!(table.widen_outer_lin(tuple), tuple);
    assert_eq!(table.widen_outer_lin(tuple), tuple);
    assert_eq!(table.shapes.len(), before);
}

#[test]
fn flow_into_of_a_wide_tuple_copies_nothing() {
    let context = test_context();
    let mut table = Table::new(&context);
    let tuple = table.tuple(vec![table.int; 100_000]);
    let found: Vec<Ty> = (0..1_000).map(|_| table.fresh_var()).collect();
    let before = table.shapes.len();
    for &var in &found {
        assert_eq!(table.flow_into(var, tuple), Ok(()));
    }
    assert_eq!(table.shapes.len(), before);
}

#[test]
fn a_read_of_a_function_widens_its_own_arrow() {
    let context = test_context();
    let mut table = Table::new(&context);
    let f = table.function(table.int, Row::pure(), table.int);
    let widened = table.widen_outer_lin(f);
    assert_ne!(widened, f);
    assert!(matches!(
        table.shape(widened),
        TyShape::Fn {
            lin: ArrowLin::Var(_),
            ..
        }
    ));
    let once = table.function_with(
        table.int,
        ArrowLin::Known(Linearity::Lin),
        Row::pure(),
        table.int,
    );
    assert_eq!(table.widen_outer_lin(once), once);
}

/// テストのスレッドのスタックでは、再帰する歩きなら溢れる深さ
const DEEP: usize = 1 << 18;

/// `bottom`を深さ`DEEP`に包む。型の子、ラベルの型引数、rowの束縛、型変数の束縛のどの辺も通る
fn deep_chain(table: &mut Table, bottom: Ty) -> Ty {
    let io = table.context.cell();
    let int = table.int;
    let mut ty = bottom;
    for level in 0..DEEP {
        let labels = vec![Label {
            effect: io,
            args: vec![ty],
        }];
        ty = match level % 5 {
            0 => table.function(int, row_of(table.context, labels, Tail::Closed), int),
            1 => table.function(int, Row::pure(), ty),
            2 => table.tuple(vec![ty]),
            3 => {
                let row = table.fresh_row_var();
                table.row_vars[row.0 as usize].binding =
                    Some(row_of(table.context, labels, Tail::Closed));
                let open = row_of(table.context, Vec::new(), Tail::Var(row));
                table.function(int, open, int)
            }
            _ => {
                let var = table.fresh_var();
                let TyShape::Var(id) = table.shapes[var.0 as usize] else {
                    unreachable!("a fresh variable")
                };
                table.ty_vars[id.0 as usize].binding = Some(ty);
                var
            }
        };
    }
    ty
}

#[test]
fn deep_occurs_walks_do_not_recurse() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    let (rigid_ty, rigid) = table.fresh_rigid("a");
    let (_, other) = table.fresh_rigid("b");
    let row_var = table.fresh_row_var();
    let absent = table.fresh_row_var();
    let var = table.fresh_var();
    let TyShape::Var(id) = table.shapes[var.0 as usize] else {
        unreachable!("a fresh variable")
    };
    let tuple = {
        let site = Label::plain(table.context.var());
        let row = table.row(vec![site], Tail::Var(row_var));
        let function = table.function(table.int, row, var);
        table.tuple(vec![rigid_ty, function])
    };
    let chain = deep_chain(&mut table, tuple);

    assert!(table.token_occurs(Token::Rigid(rigid), chain));
    assert!(!table.token_occurs(Token::Rigid(other), chain));
    assert!(table.token_occurs(Token::Effect(table.context.var()), chain));
    let carrying = Label {
        effect: io,
        args: vec![chain],
    };
    assert!(table.label_carries(Token::Row(row_var), &carrying));
    assert!(!table.label_carries(Token::Row(absent), &carrying));

    let binding = Binding::Ty(id, table.int);
    assert!(table.reaches(chain, &binding));
    let binding = Binding::Row(absent, Row::pure());
    assert!(!table.reaches(chain, &binding));
}

#[test]
fn deep_open_spine_does_not_recurse() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let mut chain = int;
    for _ in 0..DEEP {
        chain = table.function(int, Row::pure(), chain);
    }
    let mut opened = table.open_spine(chain);
    let mut arrows = 0;
    while let TyShape::Fn { row, ret, .. } = table.shape(opened) {
        assert!(matches!(row.tail, Tail::Var(_)));
        opened = *ret;
        arrows += 1;
    }
    assert_eq!((arrows, opened), (DEEP, int));
}

#[test]
fn open_spine_ends_on_a_cycle() {
    let context = test_context();
    let mut table = Table::new(&context);
    let var = table.fresh_var();
    let function = table.function(table.int, Row::pure(), var);
    let TyShape::Var(id) = table.shapes[var.0 as usize] else {
        unreachable!("a fresh variable")
    };
    table.ty_vars[id.0 as usize].binding = Some(function);
    let opened = table.open_spine(function);
    let TyShape::Fn { row, ret, .. } = table.shape(opened) else {
        panic!("a function stays a function")
    };
    assert!(matches!(row.tail, Tail::Var(_)));
    assert_eq!(*ret, var);
}

#[test]
fn deep_export_does_not_recurse() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (rigid_ty, _) = table.fresh_rigid("a");
    let chain = deep_chain(&mut table, rigid_ty);
    let program = crate::test_program("");
    let mut types = TypeStore::for_program(&program);
    let mut exported = Exporter::diagnostic(&table, &mut types).export(chain);
    // `deep_chain`の型変数の段は書き出すと消え、ほかの段は1つずつ節点になる
    let mut nodes = 0;
    loop {
        exported = match types.kind(exported) {
            TypeKind::Fn { row, ret, .. } => match row.labels().next() {
                Some((_, args)) => args[0],
                None => *ret,
            },
            TypeKind::Tuple(elements) => elements[0],
            _ => break,
        };
        nodes += 1;
    }
    assert_eq!(nodes, (0..DEEP).filter(|level| level % 5 != 4).count());
    assert_eq!(types.kind(exported), &TypeKind::Rigid("a".to_string()));
}

/// 表示のための書き出しは、深い型でも上限の文字数に入る節点しか書き出さない。`List`の段は、最初の子より前に
/// 5文字(`List `)を使う。
#[test]
fn a_text_export_of_a_deep_type_visits_at_most_the_limit() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let tower = list_tower(&mut table, int, DEEP);
    let program = crate::test_program("");
    let names = program.names.view(None);
    let mut types = TypeStore::for_program(&program);
    let before = types.ids().count();
    let id = Exporter::for_text(&table, &mut types, &names).export(tower);
    let grown = types.ids().count() - before;
    assert!(grown <= TYPE_TEXT_LIMIT / 5 + 2, "{grown} new types");
    let text = types.display(id, &names).to_string();
    assert!(text.starts_with("List (List (") && text.ends_with('…'));
}

/// 表示のための書き出しを表示したテキストは、全体の書き出しを表示したテキストに等しい。上限で切った後の最初の
/// 1,023文字が、どちらも予算の中の節点から来るからである。
#[test]
fn a_text_export_equals_the_full_export_in_its_first_1023_characters() {
    let program = crate::test_program(
        "effect State s where\n  get : Unit -> s\n\ndata Iter <e> a =\n  | Done\n  | More a (once Unit -> <e> Iter <e> a)\n\ndata AVeryLongTypeConstructorName a =\n  | Mk a",
    );
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let state = effect_named(&program, "State");
    let named = |name: &str| {
        program
            .types()
            .find(|(_, def)| def.name == name)
            .map(|(id, _)| id)
            .unwrap()
    };
    let (iter, long) = (named("Iter"), named("AVeryLongTypeConstructorName"));
    let (int, string, unit) = (table.int, table.string, table.unit);
    let mut shapes = Vec::new();
    // 倍になる型。木として書くと2^200の長さである
    let (mut pair, mut arrow) = (int, int);
    for _ in 0..200 {
        pair = table.tuple(vec![pair, pair]);
        arrow = table.function(arrow, Row::pure(), arrow);
    }
    shapes.extend([pair, arrow]);
    // 2,000個の要素のタプルと、2,000個のラベルのrow
    let elements: Vec<Ty> = (0..2_000)
        .map(|k| list_tower(&mut table, int, k % 7))
        .collect();
    shapes.push(table.tuple(elements));
    let labels = (0..2_000)
        .map(|k| Label {
            effect: state,
            args: vec![list_tower(&mut table, string, k % 5)],
        })
        .collect();
    shapes.push(table.function(unit, row_of(table.context, labels, Tail::Closed), unit));
    // 引数の位置のタプルの最初の要素の矢印は括弧を持たず、自分の引数より前に何も書かない
    let mut nested = int;
    for _ in 0..2_000 {
        let param = table.tuple(vec![nested, int]);
        nested = table.function(param, Row::pure(), int);
    }
    shapes.push(nested);
    // 型構成子は宣言の順に書くので、rowの型引数を型の型引数より先に書く
    let row_arg = list_tower(&mut table, string, 2_000);
    let type_arg = list_tower(&mut table, int, 2_000);
    let row = row_of(
        table.context,
        vec![Label {
            effect: state,
            args: vec![row_arg],
        }],
        Tail::Closed,
    );
    shapes.push(table.alloc(TyShape::Con(iter, vec![type_arg], vec![row])));
    // 自分を引数に持つ長い名前の型構成子の200個の閉路。閉路を閉じる辺は、名前でなく`{error}`と書く
    let cycles: Vec<Ty> = (0..200)
        .map(|_| {
            let var = table.fresh_var();
            let con = table.alloc(TyShape::Con(long, vec![var], Vec::new()));
            let TyShape::Var(id) = table.shapes[var.0 as usize] else {
                unreachable!()
            };
            table.ty_vars[id.0 as usize].binding = Some(con);
            con
        })
        .collect();
    shapes.push(table.tuple(cycles));
    let names = program.names.view(None);
    for ty in shapes {
        let mut types = TypeStore::for_program(&program);
        let full = Exporter::diagnostic(&table, &mut types).export(ty);
        let full = types.display(full, &names).to_string();
        let mut types = TypeStore::for_program(&program);
        let cut = Exporter::for_text(&table, &mut types, &names).export(ty);
        assert_eq!(types.display(cut, &names).to_string(), full);
    }
}

#[test]
fn a_diagnostic_export_of_a_cyclic_type_ends_with_an_error_inside() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (rigid_ty, _) = table.fresh_rigid("a");
    let var = table.fresh_var();
    let function = table.function(rigid_ty, Row::pure(), var);
    let TyShape::Var(id) = table.shapes[var.0 as usize] else {
        unreachable!("a fresh variable")
    };
    table.ty_vars[id.0 as usize].binding = Some(function);
    let program = crate::test_program("");
    let mut types = TypeStore::for_program(&program);
    let before = types.ids().count();
    let exported = Exporter::diagnostic(&table, &mut types).export(function);
    let TypeKind::Fn { param, ret, .. } = types.kind(exported) else {
        panic!("a function stays a function")
    };
    assert_eq!(types.kind(*param), &TypeKind::Rigid("a".to_string()));
    assert_eq!(*ret, types.error());
    // 書き出した`Rigid`と矢印だけが増え、閉路のために型を作らない
    assert_eq!(types.ids().count() - before, 2);
}

/// `bottom`を深さ`DEEP`に包む。矢印の戻り、型構成子の引数、rowのラベルの引数の辺を順に通る
fn deep_unify_chain(table: &mut Table, bottom: Ty) -> Ty {
    let io = table.context.cell();
    let list = table.lang.list;
    let int = table.int;
    let mut ty = bottom;
    for level in 0..DEEP {
        ty = match level % 3 {
            0 => table.function(int, Row::pure(), ty),
            1 => table.alloc(TyShape::Con(list, vec![ty], Vec::new())),
            _ => {
                let labels = vec![Label {
                    effect: io,
                    args: vec![ty],
                }];
                table.function(int, row_of(table.context, labels, Tail::Closed), int)
            }
        };
    }
    ty
}

#[test]
fn deep_unify_does_not_recurse() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let x = table.fresh_var();
    let left = deep_unify_chain(&mut table, x);
    let right = deep_unify_chain(&mut table, int);
    assert_eq!(table.unify(left, right), Ok(()));
    assert_eq!(table.resolve(x), int);
}

/// 由来を区別するための、位置だけを持つ由来。
fn origin_at(file: eml_diagnostics::FileId, start: u32) -> Provenance {
    Provenance::Unattributed(crate::kind::Span {
        file,
        range: eml_diagnostics::TextRange::new(start.into(), (start + 1).into()),
    })
}

#[test]
fn a_pair_unified_at_two_origins_reports_its_kind_violation_at_the_first() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let m = table.fresh_lin_var();
    table.require_lin(Bound::Const(Linearity::Lin), Bound::Var(m));
    let f = table.function_with(int, ArrowLin::Var(m), Row::pure(), int);
    let g = table.function(int, Row::pure(), int);
    let file = eml_diagnostics::SourceFiles::new().add("test.em", "");
    table.set_kind_origin(origin_at(file, 0));
    assert_eq!(table.unify(f, g), Ok(()));
    table.set_kind_origin(origin_at(file, 1));
    assert_eq!(table.unify(f, g), Ok(()));
    let (_, violated) = solve(&table.linearity);
    let origins: Vec<Provenance> = violated
        .iter()
        .map(|&index| table.linearity.origins[index].clone())
        .collect();
    assert_eq!(origins, vec![origin_at(file, 0)]);
}

#[test]
fn a_pair_unified_once_adds_no_constraint_the_second_time() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let m = table.fresh_arrow_lin();
    let f = table.function_with(int, m, Row::pure(), int);
    let g = table.function(int, Row::pure(), int);
    let (f, g) = (table.tuple(vec![f, int]), table.tuple(vec![g, int]));
    assert_eq!(table.unify(f, g), Ok(()));
    let constraints = table.linearity.constraints.len();
    assert_eq!(table.unify(f, g), Ok(()));
    assert_eq!(table.unify(g, f), Ok(()));
    assert_eq!(table.linearity.constraints.len(), constraints);
}

#[test]
fn types_equal_through_a_third_add_no_constraint() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let mut arrow = || {
        let m = table.fresh_arrow_lin();
        table.function_with(int, m, Row::pure(), int)
    };
    let (a, b, c) = (arrow(), arrow(), arrow());
    assert_eq!(table.unify(a, c), Ok(()));
    assert_eq!(table.unify(b, c), Ok(()));
    let constraints = table.linearity.constraints.len();
    assert_eq!(table.unify(a, b), Ok(()));
    assert_eq!(table.linearity.constraints.len(), constraints);
}

#[test]
fn a_failed_unification_unites_nothing() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (int, string) = (table.int, table.string);
    let f = table.function(int, Row::pure(), int);
    let g = table.function(int, Row::pure(), int);
    let a = table.tuple(vec![f, int]);
    let b = table.tuple(vec![g, string]);
    assert_eq!(table.unify(a, b), Err(UnifyError::Mismatch));
    let classes = &table.classes;
    assert!(classes.trail.is_empty());
    assert!(
        classes
            .parent
            .iter()
            .enumerate()
            .all(|(index, &parent)| parent as usize == index)
    );
    assert!(classes.size.iter().all(|&size| size == 1));
    // 何も結ばなかったので、同じ組はまた同じ所で失敗する
    assert_eq!(table.unify(a, b), Err(UnifyError::Mismatch));
}

/// 長さ`len`の閉路。各節点は`Int -> 次の節点`で、戻りは次の節点に束ねた型変数である。
fn cycle(table: &mut Table, len: usize) -> Ty {
    let int = table.int;
    let vars: Vec<Ty> = (0..len).map(|_| table.fresh_var()).collect();
    let nodes: Vec<Ty> = vars
        .iter()
        .map(|&var| table.function(int, Row::pure(), var))
        .collect();
    for (index, &var) in vars.iter().enumerate() {
        let TyShape::Var(id) = table.shapes[var.0 as usize] else {
            unreachable!("a fresh variable")
        };
        table.ty_vars[id.0 as usize].binding = Some(nodes[(index + 1) % len]);
    }
    nodes[0]
}

#[test]
fn unifying_two_cyclic_types_ends() {
    let context = test_context();
    let mut table = Table::new(&context);
    let five = cycle(&mut table, 5);
    let seven = cycle(&mut table, 7);
    assert_eq!(table.unify(five, seven), Ok(()));
    let united = table
        .classes
        .parent
        .iter()
        .enumerate()
        .filter(|&(index, &parent)| parent as usize != index)
        .count();
    assert!(united <= 12, "{united} nodes left their own class");
}

#[test]
fn an_error_inside_nested_rows_names_the_outermost_label() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    let (int, string) = (table.int, table.string);
    let label = |args: Vec<Ty>| Label { effect: io, args };
    let inner_left = table.function(
        int,
        row_of(table.context, vec![label(vec![int])], Tail::Closed),
        int,
    );
    let inner_right = table.function(
        int,
        row_of(table.context, vec![label(vec![string])], Tail::Closed),
        int,
    );
    let left = label(vec![inner_left]);
    let right = label(vec![inner_right]);
    assert_eq!(
        table.unify_row(
            &row_of(table.context, vec![left.clone()], Tail::Closed),
            &row_of(table.context, vec![right.clone()], Tail::Closed)
        ),
        Err(UnifyError::EffectArgs { left, right })
    );
}

#[test]
fn occurs_inside_a_row_stays_occurs() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    let int = table.int;
    let x = table.fresh_var();
    let label = |args: Vec<Ty>| Label { effect: io, args };
    let f = table.function(
        int,
        row_of(table.context, vec![label(vec![x])], Tail::Closed),
        int,
    );
    let inner_left = table.function(
        int,
        row_of(table.context, vec![label(vec![x])], Tail::Closed),
        int,
    );
    let inner_right = table.function(
        int,
        row_of(table.context, vec![label(vec![f])], Tail::Closed),
        int,
    );
    assert_eq!(
        table.unify_row(
            &row_of(table.context, vec![label(vec![inner_left])], Tail::Closed),
            &row_of(table.context, vec![label(vec![inner_right])], Tail::Closed)
        ),
        Err(UnifyError::Occurs)
    );
}

/// どの節点も自分の類にいる。
fn unites_nothing(table: &Table) -> bool {
    table
        .classes
        .parent
        .iter()
        .enumerate()
        .all(|(index, &parent)| parent as usize == index)
}

#[test]
fn error_does_not_make_two_types_equal_through_it() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (int, string, error) = (table.int, table.string, table.error);
    let a = table.tuple(vec![error, int]);
    let b = table.tuple(vec![int, int]);
    let d = table.tuple(vec![string, int]);
    assert_eq!(table.unify(a, b), Ok(()));
    assert!(unites_nothing(&table));
    assert_eq!(table.unify(a, d), Ok(()));
    assert_eq!(table.unify(b, d), Err(UnifyError::Mismatch));
}

#[test]
fn error_does_not_make_two_types_equal_within_one_call() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (int, string, error) = (table.int, table.string, table.error);
    let x = table.tuple(vec![error]);
    let ti = table.tuple(vec![int]);
    let ts = table.tuple(vec![string]);
    let left = table.tuple(vec![x, x, ti]);
    let right = table.tuple(vec![ti, ts, ts]);
    assert_eq!(table.unify(left, right), Err(UnifyError::Mismatch));
}

#[test]
fn an_error_row_tail_does_not_make_two_rows_equal_through_it() {
    let context = test_context();
    let mut table = Table::new(&context);
    let program = crate::test_program("");
    let panic = effect_named(&program, "Panic");
    let io = effect_named(&program, "IO");
    let int = table.int;
    let context = table.context;
    let row = |labels: Vec<Label>, tail| row_of(context, labels, tail);
    let e = table.function(int, row(vec![], Tail::Error), int);
    let p = table.function(int, row(vec![Label::plain(panic)], Tail::Closed), int);
    let i = table.function(int, row(vec![Label::plain(io)], Tail::Closed), int);
    assert_eq!(table.unify(e, p), Ok(()));
    assert_eq!(table.unify(e, i), Ok(()));
    assert!(table.unify(p, i).is_err());
}

/// `Panic`を深さ1の範囲のエフェクトにし、深さ0の`Int -> <Panic | ρ> Int`と`ρ`を返す。外の変数をこの型に束縛
/// すると、`escape_checked`が変数を`Error`に束縛する。
fn scoped_panic_arrow(table: &mut Table) -> (Ty, RowVar) {
    let panic = table.context.var();
    table.level = 1;
    table.scope_effect(panic);
    table.level = 0;
    let int = table.int;
    let rho = table.fresh_row_var();
    let row = row_of(table.context, vec![Label::plain(panic)], Tail::Var(rho));
    (table.function(int, row, int), rho)
}

fn resolved_tail_of(table: &Table, var: RowVar) -> Tail {
    table
        .resolve_row(&row_of(table.context, Vec::new(), Tail::Var(var)))
        .tail
}

#[test]
fn a_pair_above_an_escape_is_remembered() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (t, rho) = scoped_panic_arrow(&mut table);
    let v = table.fresh_var();
    let left = table.tuple(vec![v]);
    let right = table.tuple(vec![t]);
    assert_eq!(table.unify(left, right), Ok(()));
    assert_eq!(table.take_escapes().len(), 1);
    assert_eq!(table.resolve(v), table.error);
    assert!(table.settled.contains(&(left, right)));
    assert!(unites_nothing(&table));
    assert_eq!(table.unify(left, right), Ok(()));
    assert_eq!(resolved_tail_of(&table, rho), Tail::Var(rho));
}

/// 片側の末尾が脱出で`Error`になったら、2つのrowの共通の残りも`Error`になる。同じ組の2度目の単一化は何も束縛しない。
#[test]
fn an_escaping_tail_gives_its_error_to_the_other_row() {
    let context = test_context();
    let panic = context.var();
    for escaping_first in [false, true] {
        let mut table = Table::new(&context);
        let outer = table.fresh_row_var();
        table.level = 1;
        table.scope_effect(panic);
        let inner = table.fresh_row_var();
        let scoped = row_of(table.context, vec![Label::plain(panic)], Tail::Var(inner));
        let (a, b) = if escaping_first {
            (open_row(outer), scoped)
        } else {
            (scoped, open_row(outer))
        };
        assert_eq!(table.unify_row(&a, &b), Ok(()));
        assert_eq!(table.escape_count(), 1);
        assert_eq!(resolved_tail_of(&table, outer), Tail::Error);
        assert_eq!(resolved_tail_of(&table, inner), Tail::Error);
        let binds = table.binds;
        assert_eq!(table.unify_row(&a, &b), Ok(()));
        assert_eq!(table.binds, binds);
    }
}

#[test]
fn a_pair_met_through_error_is_remembered() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (mut a, mut b) = (table.error, table.int);
    let mut pairs = Vec::new();
    for k in 1..=1_000 {
        a = table.tuple(vec![a]);
        b = table.tuple(vec![b]);
        pairs.push((a, b));
        assert_eq!(table.unify(a, b), Ok(()));
        assert_eq!(table.settled.len(), k);
        assert!(unites_nothing(&table));
    }
    for (a, b) in pairs {
        assert_eq!(table.unify(a, b), Ok(()));
    }
    assert_eq!(table.settled.len(), 1_000);
}

#[test]
fn a_pair_skipped_as_settled_does_not_unite_its_parent() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (int, string, error) = (table.int, table.string, table.error);
    let t1 = table.tuple(vec![error]);
    let t2 = table.tuple(vec![int]);
    let t3 = table.tuple(vec![string]);
    let twice = |table: &mut Table, ty: Ty| {
        let once = table.tuple(vec![ty]);
        table.tuple(vec![once])
    };
    assert_eq!(table.unify(t1, t2), Ok(()));
    let (outer1, outer2) = (twice(&mut table, t1), twice(&mut table, t2));
    assert_eq!(table.unify(outer1, outer2), Ok(()));
    assert!(unites_nothing(&table));
    let (outer2, outer3) = (twice(&mut table, t2), twice(&mut table, t3));
    assert_eq!(table.unify(outer2, outer3), Err(UnifyError::Mismatch));
}

/// 同じ深い組の2度目の単一化は、覚えた衝突ですぐに失敗する。組の数は1度目の後から増えない。逆の向きの単一化は
/// 歩き直し、その向きの組を覚える。
#[test]
fn a_repeated_deep_clash_fails_the_same_way() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (int, string) = (table.int, table.string);
    let a = list_tower(&mut table, int, 1_000);
    let b = list_tower(&mut table, string, 1_000);
    assert_eq!(table.unify(a, b), Err(UnifyError::Mismatch));
    // 開いていた`List`の組の1,000個
    assert_eq!(table.clashes.len(), 1_000);
    assert!(unites_nothing(&table));
    assert_eq!(table.unify(a, b), Err(UnifyError::Mismatch));
    assert_eq!(table.clashes.len(), 1_000);
    assert_eq!(table.unify(b, a), Err(UnifyError::Mismatch));
    assert_eq!(table.clashes.len(), 2_000);
}

/// 覚えた組を囲む組は、その組で失敗し、自分と、間にある囲む組を覚える。
#[test]
fn an_enclosing_pair_of_a_clashed_pair_fails_at_it() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (int, string) = (table.int, table.string);
    let a = list_tower(&mut table, int, 100);
    let b = list_tower(&mut table, string, 100);
    assert_eq!(table.unify(a, b), Err(UnifyError::Mismatch));
    assert_eq!(table.clashes.len(), 100);
    let outer_a = list_tower(&mut table, a, 7);
    let outer_b = list_tower(&mut table, b, 7);
    assert_eq!(table.unify(outer_a, outer_b), Err(UnifyError::Mismatch));
    assert_eq!(table.clashes.len(), 107);
    assert!(table.clashes.contains_key(&(outer_a, outer_b)));
}

/// ラベルの中で起きた衝突は、外から組に届けばそのラベルで、別のラベルの中から届けば外のラベルで報告する。どちらも
/// 歩き直したときと同じ誤りである。
#[test]
fn a_clash_inside_a_label_is_reported_with_that_label_when_reached_from_outside_and_with_the_outer_label_when_inside_one()
 {
    let program = crate::test_program(
        "effect State s where\n  get : Unit -> s\n\neffect Out s where\n  put : s -> Unit",
    );
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let (state, out) = (
        effect_named(&program, "State"),
        effect_named(&program, "Out"),
    );
    let (int, string, unit) = (table.int, table.string, table.unit);
    let deep_int = list_tower(&mut table, int, 50);
    let deep_string = list_tower(&mut table, string, 50);
    let with = |table: &mut Table, effect: EffectId, arg: Ty| {
        let label = Label {
            effect,
            args: vec![arg],
        };
        (
            table.function(
                unit,
                row_of(table.context, vec![label.clone()], Tail::Closed),
                unit,
            ),
            label,
        )
    };
    let (f, left) = with(&mut table, state, deep_int);
    let (g, right) = with(&mut table, state, deep_string);
    let inner = UnifyError::EffectArgs {
        left: left.clone(),
        right: right.clone(),
    };
    assert_eq!(table.unify(f, g), Err(inner.clone()));
    assert!(table.clashes.contains_key(&(f, g)));
    assert_eq!(table.unify(f, g), Err(inner));
    assert_eq!(
        table.unify(g, f),
        Err(UnifyError::EffectArgs {
            left: right,
            right: left
        })
    );
    let (outer_f, outer_left) = with(&mut table, out, f);
    let (outer_g, outer_right) = with(&mut table, out, g);
    let outer = UnifyError::EffectArgs {
        left: outer_left,
        right: outer_right,
    };
    assert_eq!(table.unify(outer_f, outer_g), Err(outer.clone()));
    assert_eq!(table.unify(outer_f, outer_g), Err(outer));
}

/// 無限の型の失敗は頭の衝突ではないので、覚えない。後の束ねで同じ組が通りうるからである。
#[test]
fn an_occurs_failure_is_not_remembered() {
    let context = test_context();
    let mut table = Table::new(&context);
    let v = table.fresh_var();
    let inner = list_tower(&mut table, v, 3);
    let a = table.tuple(vec![v]);
    let b = table.tuple(vec![inner]);
    assert_eq!(table.unify(a, b), Err(UnifyError::Occurs));
    assert!(table.clashes.is_empty());
}

/// 逆の向きの組は覚えた衝突に当たらず、歩き直す。左のrowの順でラベルを対にするので、2つのラベルが衝突する組では、
/// 向きによって誤りが名指すラベルが違う。
#[test]
fn a_reversed_clashed_pair_fails_as_a_fresh_walk_does() {
    let program = crate::test_program(
        "effect State s where\n  get : Unit -> s\n\neffect Out s where\n  put : s -> Unit",
    );
    let context = Context::new(&program);
    let (state, out) = (
        effect_named(&program, "State"),
        effect_named(&program, "Out"),
    );
    let build = |table: &mut Table| {
        let (int, string, unit) = (table.int, table.string, table.unit);
        let label = |effect, ty| Label {
            effect,
            args: vec![ty],
        };
        let f = table.function(
            unit,
            row_of(
                table.context,
                vec![label(state, int), label(out, int)],
                Tail::Closed,
            ),
            unit,
        );
        let g = table.function(
            unit,
            row_of(
                table.context,
                vec![label(out, string), label(state, string)],
                Tail::Closed,
            ),
            unit,
        );
        (f, g)
    };
    let mut fresh = Table::new(&context);
    let (f, g) = build(&mut fresh);
    let expected = fresh.unify(g, f);
    let mut table = Table::new(&context);
    let (f, g) = build(&mut table);
    assert!(table.unify(f, g).is_err());
    assert_eq!(table.unify(g, f), expected);
}

#[test]
fn an_equal_pair_beneath_an_absorbed_pair_is_remembered_as_a_pair() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (int, error) = (table.int, table.error);
    let absorbing = table.tuple(vec![error]);
    let plain = table.tuple(vec![int]);
    let c = table.tuple(vec![int]);
    let d = table.tuple(vec![int]);
    let left = table.tuple(vec![absorbing, c]);
    let right = table.tuple(vec![plain, d]);
    assert_eq!(table.unify(left, right), Ok(()));
    assert!(table.settled.contains(&(c, d)));
    assert_ne!(table.classes.find(c), table.classes.find(d));
}

#[test]
fn unifying_two_cyclic_types_through_error_ends() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (int, error) = (table.int, table.error);
    let five = cycle(&mut table, 5);
    let seven = cycle(&mut table, 7);
    let left = table.tuple(vec![error, five]);
    let right = table.tuple(vec![int, seven]);
    assert_eq!(table.unify(left, right), Ok(()));
    assert!(
        table.settled.len() <= 13,
        "{} settled pairs",
        table.settled.len()
    );
    assert!(unites_nothing(&table));
}

#[test]
fn a_failed_inclusion_unites_nothing() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    let int = table.int;
    let f = table.function(int, Row::pure(), int);
    let g = table.function(int, Row::pure(), int);
    let rigid = table.fresh_rigid_row("e");
    let callee = row_of(
        table.context,
        vec![Label {
            effect: io,
            args: vec![f],
        }],
        Tail::Var(rigid),
    );
    let ambient = row_of(
        table.context,
        vec![Label {
            effect: io,
            args: vec![g],
        }],
        Tail::Closed,
    );
    // rowの単一化は`f`と`g`を結んで成功し、その後で閉じた今のrowが`e`を持たないので失敗する
    assert_eq!(
        table.include_row(&callee, &ambient),
        Err(UnifyError::MissingRowVar("e".to_string()))
    );
    assert!(unites_nothing(&table));
}

#[test]
fn an_error_from_the_outer_tails_keeps_its_own_kind() {
    let context = test_context();
    let mut table = Table::new(&context);
    let program = crate::test_program("");
    let panic = effect_named(&program, "Panic");
    let io = table.context.cell();
    let int = table.int;
    let with_int = Label {
        effect: io,
        args: vec![int],
    };
    let left = row_of(
        table.context,
        vec![with_int.clone(), Label::plain(panic)],
        Tail::Closed,
    );
    let right = row_of(table.context, vec![with_int], Tail::Closed);
    assert_eq!(
        table.unify_row(&left, &right),
        Err(table.missing(vec![panic]))
    );
}

/// 型変数の今の深さ。束縛は見ない。
fn level_of(table: &Table, var: Ty) -> u32 {
    let TyShape::Var(id) = table.shapes[var.0 as usize] else {
        unreachable!("a type variable")
    };
    table.ty_vars[id.0 as usize].level.get()
}

fn var_of(table: &Table, var: Ty) -> TyVar {
    let TyShape::Var(id) = table.shapes[var.0 as usize] else {
        unreachable!("a type variable")
    };
    id
}

fn open_row(tail: RowVar) -> Row {
    Row::end(Tail::Var(tail))
}

/// 最後の走査の世代の印を持つ節点の数。
fn marked(table: &Table) -> usize {
    let marks = table.marks.borrow();
    marks
        .stamp
        .iter()
        .filter(|stamp| **stamp == marks.generation)
        .count()
}

/// `bottom`を`List`で1,000段包む。
fn list_chain(table: &mut Table, bottom: Ty) -> Ty {
    let list = table.lang.list;
    let mut ty = bottom;
    for _ in 0..1_000 {
        ty = table.alloc(TyShape::Con(list, vec![ty], Vec::new()));
    }
    ty
}

fn cap_of(table: &Table, ty: Ty) -> u64 {
    table.caps[table.resolve(ty).0 as usize]
}

#[test]
fn deep_bind_walk_does_not_recurse() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    let int = table.int;
    let context = table.context;
    let carrying = |ty| {
        row_of(
            context,
            vec![Label {
                effect: io,
                args: vec![ty],
            }],
            Tail::Closed,
        )
    };
    table.level = 1;
    let inner = table.fresh_var();
    table.level = 0;
    let chain = deep_chain(&mut table, inner);
    let outer = table.fresh_row_var();
    assert_eq!(table.unify_row(&open_row(outer), &carrying(chain)), Ok(()));
    assert_eq!(level_of(&table, inner), 0);
    // 底に束縛する変数を持つ鎖は、底まで歩いて断る
    let binder = table.fresh_row_var();
    let bottom = table.function(int, open_row(binder), int);
    let chain = deep_chain(&mut table, bottom);
    assert_eq!(
        table.unify_row(&open_row(binder), &carrying(chain)),
        Err(UnifyError::Occurs)
    );
}

#[test]
fn a_bind_stops_at_a_ground_type_and_at_a_lower_level() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let ground = list_chain(&mut table, int);
    for _ in 0..2 {
        let var = table.fresh_var();
        let binding = Binding::Ty(var_of(&table, var), ground);
        assert!(table.escape_checked(binding).is_ok());
    }
    assert!(marked(&table) <= 2, "{} nodes walked", marked(&table));
    // 下の深さの変数だけを持つ鎖は、上の深さの束縛する変数には飛ばす
    let bottom = table.fresh_var();
    let chain = list_chain(&mut table, bottom);
    let outer = table.fresh_var();
    let binding = Binding::Ty(var_of(&table, outer), chain);
    assert!(table.escape_checked(binding).is_ok());
    table.level = 1;
    let inner = table.fresh_var();
    let binding = Binding::Ty(var_of(&table, inner), chain);
    assert!(table.escape_checked(binding).is_ok());
    assert!(marked(&table) <= 2, "{} nodes walked", marked(&table));
}

#[test]
fn an_occurs_check_is_not_skipped_after_lowering() {
    let context = test_context();
    // 鎖のcapは`x`の深さの重みで、`x`を束縛する変数とする走査の重みに等しいので、飛ばさずに探索する。予算の中の
    // `x`は束ねで断り、予算より下の`x`は束ねを先送りして閉路のパスが切る
    for (depth, refused) in [(30, true), (1_000, false)] {
        let mut table = Table::new(&context);
        table.level = 1;
        let x = table.fresh_var();
        table.level = 0;
        let chain = list_tower(&mut table, x, depth);
        let outer = table.fresh_var();
        assert_eq!(table.unify(outer, chain), Ok(()));
        assert_eq!(level_of(&table, x), 0);
        assert_eq!(cap_of(&table, chain), 1);
        if refused {
            assert_eq!(table.unify(x, chain), Err(UnifyError::Occurs));
        } else {
            assert_eq!(table.unify(x, chain), Ok(()));
            assert_eq!(table.window.len(), 1);
            assert_eq!(table.cut_cycles().len(), 1);
            assert_eq!(table.resolve(x), table.error);
        }
    }
}

#[test]
fn a_lower_binder_still_lowers_a_cached_type() {
    let context = test_context();
    let mut table = Table::new(&context);
    table.level = 2;
    let x = table.fresh_var();
    let chain = list_chain(&mut table, x);
    table.level = 1;
    let middle = table.fresh_var();
    assert_eq!(table.unify(middle, chain), Ok(()));
    assert_eq!((level_of(&table, x), cap_of(&table, chain)), (1, 3));
    table.level = 0;
    let outer = table.fresh_var();
    assert_eq!(table.unify(outer, chain), Ok(()));
    assert_eq!((level_of(&table, x), cap_of(&table, chain)), (0, 1));
}

#[test]
fn an_escape_below_a_cached_node_is_found() {
    let context = test_context();
    let mut table = Table::new(&context);
    table.level = 1;
    let (rigid_ty, rigid) = table.fresh_rigid("a");
    let chain = list_chain(&mut table, rigid_ty);
    let inner = table.fresh_var();
    assert_eq!(table.unify(inner, chain), Ok(()));
    assert_eq!(table.escape_count(), 0);
    assert_eq!(cap_of(&table, chain), 2);
    table.level = 0;
    let outer = table.fresh_var();
    assert_eq!(table.unify(outer, chain), Ok(()));
    let escapes = table.take_escapes();
    assert_eq!(escapes.len(), 1);
    assert_eq!(escapes[0].token, Token::Rigid(rigid));
}

/// 束ねで記録した脱出の定数。
fn escaped_tokens(table: &mut Table) -> Vec<Token> {
    table
        .take_escapes()
        .into_iter()
        .map(|escape| escape.token)
        .collect()
}

#[test]
fn a_second_escaping_bind_of_one_type_walks_no_node_of_it() {
    let context = test_context();
    let mut table = Table::new(&context);
    table.level = 1;
    let (rigid_ty, rigid) = table.fresh_rigid("a");
    let chain = list_chain(&mut table, rigid_ty);
    table.level = 0;
    let (first, second, third) = (table.fresh_var(), table.fresh_var(), table.fresh_var());
    assert_eq!(table.unify(first, chain), Ok(()));
    let shapes = table.shapes.len();
    assert_eq!(table.unify(second, chain), Ok(()));
    assert_eq!(marked(&table), 0);
    let above = table.tuple(vec![chain]);
    assert_eq!(table.unify(third, above), Ok(()));
    assert_eq!(marked(&table), 1);
    assert_eq!(table.shapes.len(), shapes + 1);
    for var in [first, second, third] {
        assert_eq!(table.resolve(var), table.error);
    }
    // 同じ定数の脱出は1度だけ記録する
    assert_eq!(escaped_tokens(&mut table), vec![Token::Rigid(rigid)]);
}

/// 脱出を記録した節点を、その定数より深い束ね手はそのまま保つ。より浅い束ね手は、歩かずに脱出とする。
#[test]
fn a_recorded_escape_holds_for_shallower_binders_only() {
    let context = test_context();
    let mut table = Table::new(&context);
    table.level = 2;
    let (rigid_ty, rigid) = table.fresh_rigid("a");
    let chain = list_chain(&mut table, rigid_ty);
    let inside = table.fresh_var();
    table.level = 1;
    let middle = table.fresh_var();
    table.level = 0;
    let outer = table.fresh_var();
    assert_eq!(table.unify(outer, chain), Ok(()));
    assert_eq!(table.unify(inside, chain), Ok(()));
    assert_eq!(table.resolve(inside), table.resolve(chain));
    assert_eq!(table.unify(middle, chain), Ok(()));
    assert_eq!(table.resolve(middle), table.error);
    assert_eq!(escaped_tokens(&mut table), vec![Token::Rigid(rigid)]);
}

/// `Occurs`で断った束ねは脱出を記録しないので、歩いた節点を記録済みとしない。次の束ねが歩き直して記録する。
#[test]
fn a_refused_bind_records_no_escaping_node() {
    let context = test_context();
    let mut table = Table::new(&context);
    let x = table.fresh_var();
    let y = table.fresh_var();
    table.level = 1;
    let (rigid_ty, rigid) = table.fresh_rigid("a");
    let carrying = table.tuple(vec![rigid_ty]);
    let both = table.tuple(vec![carrying, x]);
    assert_eq!(table.unify(x, both), Err(UnifyError::Occurs));
    assert_eq!(table.escape_count(), 0);
    assert_eq!(table.unify(y, both), Ok(()));
    assert_eq!(escaped_tokens(&mut table), vec![Token::Rigid(rigid)]);
}

#[test]
#[should_panic(expected = "no variable is bound after the escapes are reported")]
fn a_bind_after_the_report_of_the_escapes_panics() {
    let context = test_context();
    let mut table = Table::new(&context);
    assert!(table.take_escapes().is_empty());
    let (var, int) = (table.fresh_var(), table.int);
    let _ = table.unify(var, int);
}

#[test]
fn a_cap_made_before_the_region_opens_counts_the_scope() {
    let context = test_context();
    let mut table = Table::new(&context);
    let h = table.fresh_var();
    table.deepen_for_region(h, 0);
    assert_eq!(level_of(&table, h), 1);
    let pair = table.tuple(vec![h, table.int]);
    table.level = 1;
    let inner = table.fresh_var();
    assert_eq!(table.unify(inner, pair), Ok(()));
    assert_eq!(cap_of(&table, pair), 3);
    assert!(table.awaits_region(h));
    let linearity = table.var_linearity(h).unwrap();
    let (region, rigid) = table.fresh_region_rigid("h1", linearity);
    assert_eq!(table.unify(h, region), Ok(()));
    assert_eq!(table.escape_count(), 0);
    table.level = 0;
    let outer = table.fresh_var();
    assert_eq!(table.unify(outer, pair), Ok(()));
    let escapes = table.take_escapes();
    assert_eq!(escapes.len(), 1);
    assert_eq!(escapes[0].token, Token::Rigid(rigid));
}

#[test]
fn a_bind_that_reaches_a_region_variable_before_its_scope_is_seen_at_the_opening() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let outer = table.fresh_var();
    let n = table.tuple(vec![outer, int]);
    let w = table.fresh_var();
    assert_eq!(table.unify(w, n), Ok(()));
    assert_eq!(cap_of(&table, n), 1);
    let h = table.fresh_var();
    table.deepen_for_region(h, 0);
    let pair = table.tuple(vec![h, int]);
    assert_eq!(table.unify(outer, pair), Ok(()));
    assert_eq!(level_of(&table, h), 0);
    table.level = 1;
    assert!(!table.awaits_region(h));
}

#[test]
fn a_region_variable_bound_before_its_scope_is_seen_at_the_opening() {
    let context = test_context();
    let mut table = Table::new(&context);
    let h = table.fresh_var();
    table.deepen_for_region(h, 0);
    let int = table.int;
    let chain = list_chain(&mut table, int);
    assert_eq!(table.unify(h, chain), Ok(()));
    table.level = 1;
    assert!(!table.awaits_region(h));
}

#[test]
fn the_bind_walk_ends_on_a_cycle() {
    let context = test_context();
    let mut table = Table::new(&context);
    let five = cycle(&mut table, 5);
    let var = table.fresh_var();
    let binding = Binding::Ty(var_of(&table, var), five);
    assert!(table.escape_checked(binding).is_ok());
    assert!(cap_of(&table, five) < OPEN);
}

#[test]
fn a_row_bind_lowers_a_variable_under_a_capped_label_argument() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    table.level = 2;
    let x = table.fresh_var();
    let chain = list_chain(&mut table, x);
    table.level = 1;
    let middle = table.fresh_var();
    assert_eq!(table.unify(middle, chain), Ok(()));
    assert_eq!(cap_of(&table, chain), 3);
    table.level = 0;
    let outer = table.fresh_row_var();
    let carrying = row_of(
        table.context,
        vec![Label {
            effect: io,
            args: vec![chain],
        }],
        Tail::Closed,
    );
    assert_eq!(table.unify_row(&open_row(outer), &carrying), Ok(()));
    assert_eq!(level_of(&table, x), 0);
}

#[test]
fn adding_a_label_lowers_under_a_capped_argument() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    table.level = 2;
    let x = table.fresh_var();
    let chain = list_chain(&mut table, x);
    table.level = 1;
    let middle = table.fresh_var();
    assert_eq!(table.unify(middle, chain), Ok(()));
    assert_eq!(cap_of(&table, chain), 3);
    table.level = 0;
    let outer = table.fresh_row_var();
    let label = Label {
        effect: io,
        args: vec![chain],
    };
    assert_eq!(
        table.add_labels(&open_row(outer), table.labelled(vec![label])),
        Ok(true)
    );
    assert_eq!(level_of(&table, x), 0);
}

#[test]
#[should_panic(expected = "a var's effect gets its level before any walk weighs it")]
fn scope_effect_after_a_walk_weighed_the_effect_panics() {
    let context = test_context();
    let mut table = Table::new(&context);
    let panic = context.var();
    let outer = table.fresh_row_var();
    let with_panic = row_of(table.context, vec![Label::plain(panic)], Tail::Closed);
    assert_eq!(table.unify_row(&open_row(outer), &with_panic), Ok(()));
    table.level = 1;
    table.scope_effect(panic);
}

/// 具体化の前に作った変数は、領域の変数として深くできない。前に作った変数には、束縛を通して古いcapが届きうる。
#[test]
#[should_panic(expected = "the region variable is an unbound variable of this instantiation")]
fn deepening_a_variable_made_before_the_instantiation_panics() {
    let context = test_context();
    let mut table = Table::new(&context);
    let h = table.fresh_var();
    let made_from = table.ty_var_count();
    table.deepen_for_region(h, made_from);
}

/// 底の変数を深さ`DEEP`に包む。タプルの要素、型構成子の引数、型変数の束縛の辺を順に通る
fn deep_kind_chain(table: &mut Table, bottom: Ty) -> Ty {
    let list = table.lang.list;
    let mut ty = bottom;
    for level in 0..DEEP {
        ty = match level % 3 {
            0 => table.tuple(vec![ty, table.int]),
            1 => table.alloc(TyShape::Con(list, vec![ty], Vec::new())),
            _ => {
                let var = table.fresh_var();
                let TyShape::Var(id) = table.shapes[var.0 as usize] else {
                    unreachable!("a fresh variable")
                };
                table.ty_vars[id.0 as usize].binding = Some(ty);
                var
            }
        };
    }
    ty
}

#[test]
fn deep_kind_bound_does_not_recurse() {
    let context = test_context();
    let mut table = Table::new(&context);
    let mx = table.fresh_lin_var();
    let x = table.fresh_var_with(mx);
    let chain = deep_kind_chain(&mut table, x);
    table.solve_kinds();
    assert_eq!(table.kind_bound(chain), Bound::Var(mx));
}

/// 変数を束ねる前に問うても、束ねた型で答える。`y`のKind変数に足した下限の`Lin`は値のKindではないので、`y`を`Int`に
/// 束ねれば、組は`Unr`である。
#[test]
fn a_kind_asked_before_a_variable_is_bound_reads_the_bound_type() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    // `residual_of`は残す変数を0から数え直すので、残す`μ`を最初に作る
    let (b, rb) = table.fresh_rigid("b");
    let x = table.fresh_var();
    let my = table.fresh_lin_var();
    let y = table.fresh_var_with(my);
    let pair = table.tuple(vec![x, y]);
    let v = table.fresh_var();
    table.require_lin(Bound::Const(Linearity::Lin), Bound::Var(my));
    assert_eq!(table.unify(v, pair), Ok(()));
    table.kind_at_most_when_solved(pair, Bound::Const(Linearity::Unr));
    assert_eq!(table.unify(x, b), Ok(()));
    assert_eq!(table.unify(y, int), Ok(()));
    table.solve_kinds();
    assert_eq!(solve(&table.linearity).1, Vec::<usize>::new());
    let mu = table.rigid_linearity(rb);
    assert_eq!(
        residual_of(&table.linearity, &[mu]),
        vec![(Bound::Var(mu), Bound::Const(Linearity::Unr))]
    );
}

/// 制約の由来は、解いた時点でなく問うた時点のものである。
#[test]
fn a_kind_question_keeps_the_origin_it_was_asked_with() {
    let context = test_context();
    let mut table = Table::new(&context);
    let ml = table.fresh_lin_var();
    let linear = table.fresh_var_with(ml);
    table.require_lin(Bound::Const(Linearity::Lin), Bound::Var(ml));
    let file = eml_diagnostics::SourceFiles::new().add("test.em", "");
    table.set_kind_origin(origin_at(file, 0));
    table.kind_at_most_when_solved(linear, Bound::Const(Linearity::Unr));
    table.set_kind_origin(origin_at(file, 1));
    table.solve_kinds();
    let (_, violated) = solve(&table.linearity);
    let origins: Vec<Provenance> = violated
        .iter()
        .map(|&index| table.linearity.origins[index].clone())
        .collect();
    assert_eq!(origins, vec![origin_at(file, 0)]);
}

/// 型が解けた後の問いは、列に残らず、その場で制約になる。
#[test]
fn a_kind_asked_after_the_types_are_solved_is_a_constraint_at_once() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (a, ra) = table.fresh_rigid("a");
    table.solve_kinds();
    table.kind_at_most_when_solved(a, Bound::Const(Linearity::Unr));
    let mu = table.rigid_linearity(ra);
    let problem = table.into_problem(Vec::new(), OwnVars::default());
    assert_eq!(
        residual_of(&problem.lin, &[mu]),
        vec![(Bound::Var(mu), Bound::Const(Linearity::Unr))]
    );
}

#[test]
#[should_panic(expected = "a Kind was asked but never solved")]
fn a_problem_taken_with_an_open_kind_question_panics() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let v = table.fresh_var();
    assert_eq!(table.unify(v, int), Ok(()));
    table.into_problem(Vec::new(), OwnVars::default());
}

/// 捕まえた値と前の引数の上限を1つのjoinに持つので、制約は捕まえた値ごとに2つ、矢印ごとに3つまでである。
#[test]
fn a_closure_over_many_values_adds_three_constraints_per_arrow() {
    const ARROWS: usize = 1_000;
    const CAPTURED: usize = 1_000;
    let context = test_context();
    let mut table = Table::new(&context);
    let mut ty = table.int;
    for _ in 0..ARROWS {
        let param = table.fresh_var();
        let lin = table.fresh_arrow_lin();
        ty = table.function_with(param, lin, Row::pure(), ty);
    }
    let captured: Vec<Ty> = (0..CAPTURED).map(|_| table.fresh_var()).collect();
    table.solve_kinds();
    let before = table.linearity.constraints.len();
    table.closure_kinds(ty, ARROWS, &captured);
    assert!(table.linearity.constraints.len() - before <= 2 * CAPTURED + 3 * ARROWS);
}

/// 変数の鎖の長さ。どの変数からも終わりまで歩くと、2乗の時間になる。
const LONG_CHAIN: usize = 1 << 16;

#[test]
fn a_long_binding_chain_resolves_to_the_same_type_after_compression() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let int = table.int;
    // v0が束縛でv1を指し、…、最後の変数が`Int`を指す
    let vars: Vec<Ty> = (0..LONG_CHAIN).map(|_| table.fresh_var()).collect();
    for (k, &var) in vars.iter().enumerate() {
        let TyShape::Var(id) = table.shapes[var.0 as usize] else {
            unreachable!("a fresh variable")
        };
        table.ty_vars[id.0 as usize].binding = Some(vars.get(k + 1).copied().unwrap_or(int));
    }
    for &var in &vars {
        assert_eq!(table.resolve(var), int);
    }
    assert_eq!(table.resolve(vars[0]), int);
    // rowの変数の鎖も同じ。ラベルのない束縛は次の変数への輪で、最後の変数だけがラベルを持つ
    let rows: Vec<RowVar> = (0..LONG_CHAIN).map(|_| table.fresh_row_var()).collect();
    for (k, &row) in rows.iter().enumerate() {
        table.row_vars[row.0 as usize].binding = Some(match rows.get(k + 1) {
            Some(&next) => open_row(next),
            None => row_of(table.context, vec![Label::plain(io)], Tail::Closed),
        });
    }
    for &row in &rows {
        assert_eq!(
            table.resolve_row(&open_row(row)),
            row_of(table.context, vec![Label::plain(io)], Tail::Closed)
        );
    }
    // 束縛のない変数で終わる鎖の末尾は、その変数である
    let last = table.fresh_row_var();
    let links: Vec<RowVar> = (0..LONG_CHAIN).map(|_| table.fresh_row_var()).collect();
    for (k, &row) in links.iter().enumerate() {
        table.row_vars[row.0 as usize].binding =
            Some(open_row(links.get(k + 1).copied().unwrap_or(last)));
    }
    for &row in &links {
        assert_eq!(table.resolved_tail(&open_row(row)), Tail::Var(last));
        assert!(table.resolve_row(&open_row(row)).effects().is_empty());
    }
}

/// 閉路のある表でも歩きは終わる。開いたままの節点の2度目の訪れは、`Enter`で書いた`Unr`を読む。
#[test]
fn a_kind_bound_ends_on_a_cycle() {
    let context = test_context();
    let mut table = Table::new(&context);
    let mx = table.fresh_lin_var();
    let x = table.fresh_var_with(mx);
    let v = table.fresh_var();
    let tuple = table.tuple(vec![v, x]);
    let TyShape::Var(id) = table.shapes[v.0 as usize] else {
        unreachable!("a fresh variable")
    };
    table.ty_vars[id.0 as usize].binding = Some(tuple);
    table.solve_kinds();
    assert_eq!(table.kind_bound(tuple), Bound::Var(mx));
}

/// `ArrowLin::Var`の矢印を引数`params`の上に重ねる。外の矢印から順に、作った矢印の線形性の変数を返す。
fn arrows_over(table: &mut Table, params: &[Ty]) -> (Ty, Vec<KindVar>) {
    let mut ty = table.int;
    let mut lins = Vec::new();
    for &param in params.iter().rev() {
        let lin = table.fresh_lin_var();
        lins.push(lin);
        ty = table.function_with(param, ArrowLin::Var(lin), Row::pure(), ty);
    }
    lins.reverse();
    (ty, lins)
}

#[test]
fn closure_kinds_returns_its_join_variables() {
    let context = test_context();
    // (a) 3つの別々の上限。κ1は2つ目の矢印で、κ2は3つ目の矢印で作る
    let mut table = Table::new(&context);
    let bs: Vec<KindVar> = (0..3).map(|_| table.fresh_lin_var()).collect();
    let params: Vec<Ty> = bs.iter().map(|&b| table.fresh_var_with(b)).collect();
    let (ty, m) = arrows_over(&mut table, &params);
    table.solve_kinds();
    let before = table.linearity.constraints.len();
    let joins = table.closure_kinds(ty, 3, &[]);
    let [k1, k2] = joins[..] else {
        panic!("two joins, found {joins:?}")
    };
    let v = Bound::Var;
    assert_eq!(
        table.linearity.constraints[before..],
        [
            (v(bs[0]), v(m[1])),
            (v(bs[0]), v(k1)),
            (v(bs[1]), v(k1)),
            (v(k1), v(m[2])),
            (v(k1), v(k2)),
            (v(bs[2]), v(k2)),
        ]
    );
    // (b)どの上限も`Unr`なら、joinは変数を作らない
    let mut table = Table::new(&context);
    let params = [table.int, table.string, table.unit];
    let (ty, _) = arrows_over(&mut table, &params);
    assert_eq!(table.closure_kinds(ty, 3, &[]), Vec::new());
    // (c)同じ上限はそのまま保つ
    let mut table = Table::new(&context);
    let b1 = table.fresh_lin_var();
    let params: Vec<Ty> = (0..3).map(|_| table.fresh_var_with(b1)).collect();
    let (ty, _) = arrows_over(&mut table, &params);
    table.solve_kinds();
    assert_eq!(table.closure_kinds(ty, 3, &[]), Vec::new());
    // (d)捕まえた値と引数の上限を1つのjoinにする
    let mut table = Table::new(&context);
    let b0 = table.fresh_lin_var();
    let captured = table.fresh_var_with(b0);
    let b1 = table.fresh_lin_var();
    let param = table.fresh_var_with(b1);
    let (ty, m) = arrows_over(&mut table, &[param]);
    table.solve_kinds();
    let before = table.linearity.constraints.len();
    let joins = table.closure_kinds(ty, 1, &[captured]);
    let [k] = joins[..] else {
        panic!("one join, found {joins:?}")
    };
    assert_eq!(
        table.linearity.constraints[before..],
        [(v(b0), v(m[0])), (v(b0), v(k)), (v(b1), v(k)),]
    );
}

/// 1回の束ねの探索が印を付ける節点の上限。束ねる節点、結んだ節点、見た辺ごとに1つである。
const BUDGET_MARKS: usize = level::OCCURS_BUDGET as usize + 2;

/// 単一化の由来。窓の容疑者は、束ねたときの由来の位置を持つ。
fn unified_at(file: eml_diagnostics::FileId, start: u32) -> Provenance {
    Provenance::At(
        crate::kind::KindOrigin {
            span: span_at(file, start),
            reason: crate::kind::KindReason::Unified,
        }
        .into(),
    )
}

fn span_at(file: eml_diagnostics::FileId, start: u32) -> crate::kind::Span {
    crate::kind::Span {
        file,
        range: eml_diagnostics::TextRange::new(start.into(), (start + 1).into()),
    }
}

fn test_file() -> eml_diagnostics::FileId {
    eml_diagnostics::SourceFiles::new().add("test.em", "")
}

/// `bottom`を`List`で`depth`段包む。
fn list_tower(table: &mut Table, bottom: Ty, depth: usize) -> Ty {
    let list = table.lang.list;
    let mut ty = bottom;
    for _ in 0..depth {
        ty = table.alloc(TyShape::Con(list, vec![ty], Vec::new()));
    }
    ty
}

/// 新しい変数を`ty`に束ねる。同じ深さの変数を持つ`ty`の節点は、束ね手の重みに等しいcapを持つ。
fn tie(table: &mut Table, ty: Ty) {
    let v = table.fresh_var();
    assert_eq!(table.unify(v, ty), Ok(()));
}

/// 表のグラフが閉路を持たないか。節点はどの`Ty`と束縛したrowの変数で、辺は生の束縛から読む(閉路のパスと同じ)。
fn acyclic(table: &Table) -> bool {
    #[derive(Clone, Copy)]
    enum Node {
        Ty(Ty),
        Row(RowVar),
    }
    let index = |node: Node| match node {
        Node::Ty(ty) => ty.0 as usize,
        Node::Row(var) => table.shapes.len() + var.0 as usize,
    };
    let row_edges = |row: &Row, out: &mut Vec<Node>| {
        for label in &row.list() {
            out.extend(label.args.iter().map(|&arg| Node::Ty(arg)));
        }
        if let Tail::Var(var) = row.tail
            && table.row_vars[var.0 as usize].binding.is_some()
        {
            out.push(Node::Row(var));
        }
    };
    let edges = |node: Node| {
        let mut out = Vec::new();
        match node {
            Node::Ty(ty) => match &table.shapes[ty.0 as usize] {
                TyShape::Var(var) => {
                    out.extend(table.ty_vars[var.0 as usize].binding.map(Node::Ty))
                }
                shape => shape.for_each_child(|child| match child {
                    Child::Ty(child) => out.push(Node::Ty(child)),
                    Child::Row(row) => row_edges(row, &mut out),
                }),
            },
            Node::Row(var) => row_edges(
                table.row_vars[var.0 as usize].binding.as_ref().unwrap(),
                &mut out,
            ),
        }
        out
    };
    // 0は未訪問、1は道の上、2は済み
    let mut state = vec![0u8; table.shapes.len() + table.row_vars.len()];
    let roots = (0..table.shapes.len())
        .map(|ty| Node::Ty(Ty(ty as u32)))
        .chain(
            (0..table.row_vars.len())
                .filter(|&var| table.row_vars[var].binding.is_some())
                .map(|var| Node::Row(RowVar(var as u32))),
        );
    for root in roots {
        if state[index(root)] != 0 {
            continue;
        }
        let mut stack = vec![(root, edges(root), 0usize)];
        state[index(root)] = 1;
        while let Some((node, next, cursor)) = stack.last_mut() {
            let Some(&child) = next.get(*cursor) else {
                state[index(*node)] = 2;
                stack.pop();
                continue;
            };
            *cursor += 1;
            match state[index(child)] {
                0 => {
                    state[index(child)] = 1;
                    stack.push((child, edges(child), 0));
                }
                1 => return false,
                _ => {}
            }
        }
    }
    true
}

#[test]
fn a_tied_bind_walks_at_most_the_budget() {
    let context = test_context();
    let mut table = Table::new(&context);
    let y = table.fresh_var();
    let shared = shared_functions(&mut table, y);
    tie(&mut table, shared);
    let w = table.fresh_var();
    assert_eq!(table.unify(w, shared), Ok(()));
    assert!(
        marked(&table) <= BUDGET_MARKS,
        "{} nodes walked",
        marked(&table)
    );
}

/// 幅の広い節点を順に束ねる。どの辺も、探索が印を付ける違う複合の節点へ行くので、印が見た辺を数える。
fn assert_wide_ties_are_bounded(table: &mut Table, wide: Ty) {
    const BINDS: usize = 1_000;
    for k in 1..=BINDS {
        let v = table.fresh_var();
        assert_eq!(table.unify(v, wide), Ok(()));
        if [2, 500, BINDS].contains(&k) {
            assert!(
                marked(table) <= BUDGET_MARKS,
                "{} nodes walked",
                marked(table)
            );
            assert_eq!(table.window.len(), k - 1);
        }
    }
}

#[test]
fn a_tied_bind_over_a_wide_node_looks_at_no_more_edges_than_the_budget() {
    const WIDTH: usize = 100_000;
    let context = test_context();
    let list = context.lang.list;
    let io = context.cell();
    let elements = |table: &mut Table| -> Vec<Ty> {
        (0..WIDTH)
            .map(|_| {
                let a = table.fresh_var();
                table.alloc(TyShape::Con(list, vec![a], Vec::new()))
            })
            .collect()
    };
    let mut table = Table::new(&context);
    let tuple = elements(&mut table);
    let tuple = table.tuple(tuple);
    assert_wide_ties_are_bounded(&mut table, tuple);
    let mut table = Table::new(&context);
    let args = elements(&mut table);
    let con = table.alloc(TyShape::Con(list, args, Vec::new()));
    assert_wide_ties_are_bounded(&mut table, con);
    let mut table = Table::new(&context);
    let labels = elements(&mut table)
        .into_iter()
        .map(|arg| Label {
            effect: io,
            args: vec![arg],
        })
        .collect();
    let int = table.int;
    let function = table.function(int, row_of(table.context, labels, Tail::Closed), int);
    assert_wide_ties_are_bounded(&mut table, function);
}

#[test]
fn a_binder_in_the_last_element_of_a_wide_tie_is_cut_by_the_pass() {
    let context = test_context();
    let mut table = Table::new(&context);
    let list = table.lang.list;
    let x = table.fresh_var();
    let mut elements: Vec<Ty> = (0..100)
        .map(|_| {
            let a = table.fresh_var();
            table.alloc(TyShape::Con(list, vec![a], Vec::new()))
        })
        .collect();
    elements.push(table.alloc(TyShape::Con(list, vec![x], Vec::new())));
    let tuple = table.tuple(elements);
    tie(&mut table, tuple);
    assert_eq!(table.unify(x, tuple), Ok(()));
    assert_eq!(table.window.len(), 1);
    assert!(!acyclic(&table));
    assert_eq!(table.cut_cycles().len(), 1);
    assert_eq!(table.resolve(x), table.error);
    assert!(acyclic(&table));
}

/// 本体の範囲をもたない表でも、どの束ねも、束ね手を見つけて断るか、確認を済ませるか、窓に積む。閉路の
/// パスの後に閉路は残らない。
#[test]
fn a_scope_free_table_checks_or_defers_every_bind() {
    let context = test_context();
    let mut table = Table::new(&context);
    let mut deferred = 0;
    for depth in 1..80 {
        let x = table.fresh_var();
        let tower = list_tower(&mut table, x, depth);
        tie(&mut table, tower);
        let before = table.window.len();
        match table.unify(x, tower) {
            Err(UnifyError::Occurs) => assert_eq!(table.window.len(), before),
            Ok(()) => {
                assert_eq!(table.window.len(), before + 1);
                deferred += 1;
            }
            other => panic!("{other:?}"),
        }
    }
    // 予算の中の束ね手は断り、予算の外の束ね手は先送りする
    assert!(deferred > 0 && deferred < 79, "{deferred} deferred");
    assert_eq!(table.cut_cycles().len(), deferred);
    assert!(acyclic(&table));
}

#[test]
fn a_deferred_bind_without_a_cycle_is_kept() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let y = table.fresh_var();
    let shared = shared_functions(&mut table, y);
    tie(&mut table, shared);
    let w = table.fresh_var();
    assert_eq!(table.unify(w, shared), Ok(()));
    assert_eq!(table.window.len(), 1);
    let cap = cap_of(&table, shared);
    assert_eq!(table.cut_cycles(), Vec::new());
    assert_eq!(table.resolve(w), shared);
    assert!(table.window.is_empty());
    // 何も切らなかったので、覚え書きは残る
    assert_eq!(cap_of(&table, shared), cap);
    assert_eq!(table.unify(y, int), Ok(()));
}

#[test]
fn a_cycle_behind_the_budget_is_cut_and_reported_once_at_its_last_bind() {
    let context = test_context();
    let mut table = Table::new(&context);
    let file = test_file();
    let int = table.int;
    let x = table.fresh_var();
    let tower = list_tower(&mut table, x, 60);
    tie(&mut table, tower);
    table.set_kind_origin(unified_at(file, 7));
    assert_eq!(table.unify(x, tower), Ok(()));
    // 窓の間の後の束ねも容疑者で、閉路には入らない
    table.set_kind_origin(unified_at(file, 9));
    let z = table.fresh_var();
    assert_eq!(table.unify(z, int), Ok(()));
    assert_eq!(table.window.len(), 2);
    assert_eq!(table.cut_cycles(), vec![Some(span_at(file, 7))]);
    assert_eq!(table.resolve(x), table.error);
    assert_eq!(table.resolve(z), int);
}

#[test]
fn a_cycle_within_the_budget_is_refused_at_the_bind() {
    let context = test_context();
    let mut table = Table::new(&context);
    let x = table.fresh_var();
    let tower = list_tower(&mut table, x, 5);
    tie(&mut table, tower);
    assert_eq!(table.unify(x, tower), Err(UnifyError::Occurs));
    assert!(table.window.is_empty());
    assert_eq!(table.resolve(x), x);
}

#[test]
fn two_knots_are_two_reports() {
    let context = test_context();
    let mut table = Table::new(&context);
    let file = test_file();
    let mut binders = Vec::new();
    for start in [3, 5] {
        let x = table.fresh_var();
        let tower = list_tower(&mut table, x, 60);
        tie(&mut table, tower);
        table.set_kind_origin(unified_at(file, start));
        assert_eq!(table.unify(x, tower), Ok(()));
        binders.push(x);
    }
    assert_eq!(
        table.cut_cycles(),
        vec![Some(span_at(file, 3)), Some(span_at(file, 5))]
    );
    for x in binders {
        assert_eq!(table.resolve(x), table.error);
    }
}

#[test]
fn a_knot_of_many_binds_is_one_report() {
    let context = test_context();
    let mut table = Table::new(&context);
    let file = test_file();
    let x = table.fresh_var();
    let y = table.fresh_var();
    let over_y = list_tower(&mut table, y, 60);
    tie(&mut table, over_y);
    table.set_kind_origin(unified_at(file, 2));
    assert_eq!(table.unify(x, over_y), Ok(()));
    let over_x = list_tower(&mut table, x, 2);
    table.set_kind_origin(unified_at(file, 4));
    assert_eq!(table.unify(y, over_x), Ok(()));
    assert_eq!(table.window.len(), 2);
    // 結び目の最後の束ねで1つだけ報告する
    assert_eq!(table.cut_cycles(), vec![Some(span_at(file, 4))]);
    assert_eq!(table.resolve(x), table.error);
    assert_eq!(table.resolve(y), table.error);
    assert!(acyclic(&table));
}

#[test]
fn a_bind_made_inside_the_window_is_a_suspect() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let y = table.fresh_var();
    let shared = shared_functions(&mut table, y);
    tie(&mut table, shared);
    let w = table.fresh_var();
    assert_eq!(table.unify(w, shared), Ok(()));
    let z = table.fresh_var();
    assert_eq!(table.unify(z, int), Ok(()));
    let suspects: Vec<Member> = table.window.iter().map(|suspect| suspect.var).collect();
    assert_eq!(
        suspects,
        [Member::Ty(var_of(&table, w)), Member::Ty(var_of(&table, z))]
    );
}

#[test]
fn a_cut_drops_every_memo() {
    let context = test_context();
    let mut table = Table::new(&context);
    let x = table.fresh_var();
    let tower = list_tower(&mut table, x, 60);
    tie(&mut table, tower);
    // 類と`settled`にも項目を作る
    let a = table.fresh_var();
    let b = table.fresh_var();
    let (pa, pb) = (table.tuple(vec![a]), table.tuple(vec![b]));
    assert_eq!(table.unify(pa, pb), Ok(()));
    let (error, int) = (table.error, table.int);
    let (ea, eb) = (table.tuple(vec![error]), table.tuple(vec![int]));
    assert_eq!(table.unify(ea, eb), Ok(()));
    // 衝突の覚え書きも作る
    let string = table.string;
    let (ca, cb) = (table.tuple(vec![int]), table.tuple(vec![string]));
    assert_eq!(table.unify(ca, cb), Err(UnifyError::Mismatch));
    assert!(!table.clashes.is_empty());
    // 脱出を記録した節点も作る
    table.level = 1;
    let (rigid_ty, _) = table.fresh_rigid("r");
    let carrying = table.tuple(vec![rigid_ty]);
    table.level = 0;
    let outer = table.fresh_var();
    assert_eq!(table.unify(outer, carrying), Ok(()));
    assert!(!table.escaping.is_empty());
    assert_eq!(table.unify(x, tower), Ok(()));
    assert!(
        table
            .classes
            .parent
            .iter()
            .enumerate()
            .any(|(i, &p)| p as usize != i)
    );
    assert!(!table.settled.is_empty());
    let binds = table.binds;
    assert_eq!(table.cut_cycles().len(), 1);
    assert!(table.caps.iter().all(|&cap| cap == level::UNKNOWN));
    assert!(
        table
            .classes
            .parent
            .iter()
            .enumerate()
            .all(|(i, &p)| p as usize == i)
    );
    assert!(table.classes.size.iter().all(|&size| size == 1));
    assert!(table.settled.is_empty());
    assert!(table.clashes.is_empty());
    assert!(table.escaping.is_empty());
    assert!(table.ty_vars.iter().all(|info| info.skip.get().is_none()));
    assert!(
        table
            .row_vars
            .iter()
            .all(|info| info.end.borrow().is_none())
    );
    assert!(table.window.is_empty());
    assert!(table.binds > binds);
}

#[test]
fn a_bind_between_two_exports_refreshes_the_memo() {
    let context = test_context();
    let mut table = Table::new(&context);
    let x = table.fresh_var();
    let row = table.fresh_row_var();
    let int = table.int;
    let function = table.function(int, open_row(row), x);
    let program = crate::test_program("");
    let mut types = TypeStore::for_program(&program);
    let mut exporter = Exporter::diagnostic_with(&table, &mut types, ExportMemo::default());
    let mut id = exporter.export(function);
    let mut memo = exporter.into_memo();
    // 型変数の束ねとrow変数の束ねの両方が、記録を古くする
    for bind_type in [true, false] {
        if bind_type {
            assert_eq!(table.unify(x, int), Ok(()));
        } else {
            table.close_row(row);
        }
        let mut exporter = Exporter::diagnostic_with(&table, &mut types, memo);
        let after = exporter.export(function);
        memo = exporter.into_memo();
        assert_ne!(id, after);
        assert_eq!(
            after,
            Exporter::diagnostic(&table, &mut types).export(function)
        );
        id = after;
    }
}

#[test]
fn a_suspect_of_a_failed_call_stays_in_the_window() {
    let context = test_context();
    let mut table = Table::new(&context);
    let (int, string) = (table.int, table.string);
    let x = table.fresh_var();
    let tower = list_tower(&mut table, x, 60);
    tie(&mut table, tower);
    let left = table.tuple(vec![x, int]);
    let right = table.tuple(vec![tower, string]);
    assert_eq!(table.unify(left, right), Err(UnifyError::Mismatch));
    assert_eq!(table.window.len(), 1);
    assert_eq!(table.cut_cycles().len(), 1);
}

#[test]
fn a_refused_bind_leaves_the_variable_unbound() {
    let context = test_context();
    let mut table = Table::new(&context);
    let int = table.int;
    let x = table.fresh_var();
    let a = list_tower(&mut table, x, 1);
    let v = table.fresh_var();
    assert_eq!(table.unify(v, a), Ok(()));
    assert_eq!(cap_of(&table, a), 1);
    assert_eq!(table.unify(x, a), Err(UnifyError::Occurs));
    assert_eq!(table.resolve(x), x);
    assert!(table.window.is_empty());
    assert_eq!(table.unify(x, int), Ok(()));
}

#[test]
fn an_escape_is_found_whatever_the_budget() {
    let context = test_context();
    let mut table = Table::new(&context);
    let list = table.lang.list;
    // 予算を使い切らせる、capが束ね手の重みに等しい幅の広い節点
    let elements: Vec<Ty> = (0..100)
        .map(|_| {
            let c = table.fresh_var();
            table.alloc(TyShape::Con(list, vec![c], Vec::new()))
        })
        .collect();
    let wide = table.tuple(elements);
    tie(&mut table, wide);
    table.level = 1;
    let (rigid_ty, rigid) = table.fresh_rigid("a");
    let inner = list_tower(&mut table, rigid_ty, 1);
    table.level = 0;
    let both = table.tuple(vec![wide, inner]);
    let outer = table.fresh_var();
    assert_eq!(table.unify(outer, both), Ok(()));
    assert_eq!(table.window.len(), 1);
    let escapes = table.take_escapes();
    assert_eq!(escapes.len(), 1);
    assert_eq!(escapes[0].token, Token::Rigid(rigid));
}

#[test]
fn a_row_tail_cycle_is_refused_at_the_bind() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.externs.io;
    let r = table.fresh_row_var();
    // 予算より長い、束縛した末尾の鎖で`r`に戻る
    let tails: Vec<RowVar> = (0..100).map(|_| table.fresh_row_var()).collect();
    for (k, &tail) in tails.iter().enumerate() {
        table.row_vars[tail.0 as usize].binding = Some(row_of(
            table.context,
            vec![Label::plain(io)],
            Tail::Var(tails.get(k + 1).copied().unwrap_or(r)),
        ));
    }
    let back = row_of(table.context, vec![Label::plain(io)], Tail::Var(tails[0]));
    assert!(matches!(
        table.escape_checked(Binding::Row(r, back)),
        Err(UnifyError::Occurs)
    ));
    assert!(table.window.is_empty());
}

#[test]
fn adding_labels_that_hold_the_tail_is_refused_or_cut() {
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    let int = table.int;
    let holding = |table: &mut Table, depth: usize, tail: RowVar| {
        let function = table.function(int, open_row(tail), int);
        let tower = list_tower(table, function, depth);
        tie(table, tower);
        Label {
            effect: io,
            args: vec![tower],
        }
    };
    let near = table.fresh_row_var();
    let label = holding(&mut table, 3, near);
    assert_eq!(
        table.add_labels(&open_row(near), table.labelled(vec![label])),
        Err(UnifyError::Occurs)
    );
    assert_eq!(table.resolved_tail(&open_row(near)), Tail::Error);
    assert!(table.window.is_empty());
    let far = table.fresh_row_var();
    let label = holding(&mut table, 60, far);
    assert_eq!(
        table.add_labels(&open_row(far), table.labelled(vec![label])),
        Ok(true)
    );
    assert_eq!(table.window.len(), 1);
    assert_eq!(table.cut_cycles().len(), 1);
    assert_eq!(table.resolved_tail(&open_row(far)), Tail::Error);
}

#[test]
fn the_final_exporter_reports_a_cycle_it_meets() {
    let program = crate::test_program("");
    let context = Context::new(&program);
    let mut table = Table::new(&context);
    let five = cycle(&mut table, 5);
    let mut types = TypeStore::for_program(&program);
    // 診断のための書き出しは閉路を読んでよい
    let id = Exporter::diagnostic(&table, &mut types).export(five);
    assert!(types.contains_error(id));
    assert!(!table.cycle_seen.get());
    let names = VarNames::default();
    let id = Exporter::named(&table, &mut types, &names).export(five);
    assert!(types.contains_error(id));
    assert!(table.cycle_seen.get());
}

#[test]
fn a_bind_that_joins_a_closed_knot_takes_its_report() {
    // `x := List^60 (x, y)`がe1で閉路を閉じ、`y := x`はe2で後から結び目に入る。報告は最後の束ねのe2を指す
    let context = test_context();
    let mut table = Table::new(&context);
    let file = test_file();
    let x = table.fresh_var();
    let y = table.fresh_var();
    let pair = table.tuple(vec![x, y]);
    let tower = list_tower(&mut table, pair, 60);
    tie(&mut table, tower);
    table.set_kind_origin(unified_at(file, 7));
    assert_eq!(table.unify(x, tower), Ok(()));
    table.set_kind_origin(unified_at(file, 9));
    assert_eq!(table.unify(y, x), Ok(()));
    assert_eq!(table.cut_cycles(), vec![Some(span_at(file, 9))]);
}

#[test]
fn a_knot_closed_by_a_later_bind_is_reported_there() {
    // `x := List^60 y`はe1で閉路を作らずに先送りになり、`y := x`がe2で閉路を閉じる。予算の中ならe2が断られるので、
    // 報告はe2を指す
    let context = test_context();
    let mut table = Table::new(&context);
    let file = test_file();
    let x = table.fresh_var();
    let y = table.fresh_var();
    let tower = list_tower(&mut table, y, 60);
    tie(&mut table, tower);
    table.set_kind_origin(unified_at(file, 7));
    assert_eq!(table.unify(x, tower), Ok(()));
    table.set_kind_origin(unified_at(file, 9));
    assert_eq!(table.unify(y, x), Ok(()));
    assert_eq!(table.cut_cycles(), vec![Some(span_at(file, 9))]);
}

#[test]
fn closing_marks_no_node_of_a_label_argument() {
    // 末尾を閉じる判定は末尾だけを読み、ラベルの型引数を歩かない。歩くと、今のrowの型引数が深い本体で、包含の数と
    // 深さの積の時間がかかる
    let context = test_context();
    let mut table = Table::new(&context);
    let io = table.context.cell();
    let mut nodes = Vec::new();
    let mut chain = table.int;
    for _ in 0..1_000 {
        chain = table.tuple(vec![chain]);
        nodes.push(chain);
    }
    let tail = table.fresh_row_var();
    let callee = row_of(
        table.context,
        vec![Label {
            effect: io,
            args: vec![chain],
        }],
        Tail::Var(tail),
    );
    // 世代を1つ進めて、前の処理の印と区別する
    drop(table.start_walk());
    let before = table.marks.borrow().generation;
    table.close_row(tail);
    assert_eq!(table.resolve_row(&callee).tail, Tail::Closed);
    let marks = table.marks.borrow();
    for node in nodes {
        assert!(
            marks
                .stamp
                .get(node.0 as usize)
                .is_none_or(|&stamp| stamp < before)
        );
    }
}

/// 乱数で作る表と、その上の操作の列。深さ1〜3の定数(rigidな型変数とrow変数、範囲を持つエフェクト)、深さ0〜3の変数、
/// 開いた末尾と型引数を持つrow、`Error`を含む。操作は種だけで決まり、単一化の結果によらない。
struct Script {
    state: u64,
    effects: [EffectId; 3],
    types: Vec<Ty>,
    tails: Vec<Tail>,
    constants: Vec<(u32, Token)>,
    /// 初めに作った変数と、作ったときの深さ。
    vars: Vec<(u32, Member)>,
}

impl Script {
    /// `scoped`が偽なら、定数をどれも深さ0に作る。変数の深さは同じで、脱出は起きない。
    fn new(table: &mut Table, program: &eml_hir::Program, seed: u64, scoped: bool) -> Script {
        let [tick, run] = ["Tick", "Run"].map(|name| effect_named(program, name));
        let effects = [table.context.var(), tick, run];
        let mut script = Script {
            state: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1,
            effects,
            types: vec![table.int, table.string],
            tails: vec![Tail::Closed],
            constants: Vec::new(),
            vars: Vec::new(),
        };
        if seed.is_multiple_of(2) {
            script.types.push(table.error);
        }
        for level in 0..4 {
            table.level = level;
            for _ in 0..2 {
                let ty = table.fresh_var();
                script.types.push(ty);
                script.vars.push((level, Member::Ty(var_of(table, ty))));
                let row = table.fresh_row_var();
                script.tails.push(Tail::Var(row));
                script.vars.push((level, Member::Row(row)));
            }
            if level == 0 {
                continue;
            }
            if !scoped {
                table.level = 0;
            }
            let (ty, rigid) = table.fresh_rigid("r");
            let row = table.fresh_rigid_row("e");
            script.types.push(ty);
            script.tails.push(Tail::Var(row));
            script.constants.push((level, Token::Rigid(rigid)));
            script.constants.push((level, Token::Row(row)));
            if level == 2 {
                table.scope_effect(effects[0]);
                script.constants.push((level, Token::Effect(effects[0])));
            }
        }
        // 解く間と同じく、単一化が作る変数は深さを持たない
        table.level = u32::MAX;
        script
    }

    fn below(&mut self, bound: usize) -> usize {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        (self.state >> 16) as usize % bound
    }

    fn ty(&mut self) -> Ty {
        let index = self.below(self.types.len());
        self.types[index]
    }

    /// 型を1つ作って`types`に足すか、2つの型を単一化してその結果を返す。
    fn step(&mut self, table: &mut Table) -> Option<Result<(), UnifyError>> {
        let (a, b) = (self.ty(), self.ty());
        let made = match self.below(32) {
            0..6 => table.tuple(vec![a, b]),
            6..12 => {
                let mut labels = Vec::new();
                for effect in self.effects {
                    if self.below(3) == 0 {
                        let args = if effect == self.effects[2] {
                            vec![self.ty()]
                        } else {
                            Vec::new()
                        };
                        labels.push(Label { effect, args });
                    }
                }
                let index = self.below(self.tails.len());
                let tail = self.tails[index];
                table.function(a, row_of(table.context, labels, tail), b)
            }
            // 束ね手の探索の予算より深い型。束ねが先送りになり、閉路を閉じうる
            12..14 => list_tower(table, a, 40),
            _ => return Some(table.unify(a, b)),
        };
        self.types.push(made);
        None
    }
}

fn bound_vars(table: &Table) -> Vec<Member> {
    let types = (0..table.ty_vars.len() as u32).map(TyVar);
    let rows = (0..table.row_vars.len() as u32).map(RowVar);
    types
        .filter(|var| table.ty_vars[var.0 as usize].binding.is_some())
        .map(Member::Ty)
        .chain(
            rows.filter(|var| table.row_vars[var.0 as usize].binding.is_some())
                .map(Member::Row),
        )
        .collect()
}

/// 変数`var`の束縛の下に`token`が現れるか。
fn binding_holds(table: &Table, var: Member, token: Token) -> bool {
    match var {
        Member::Ty(var) => table.ty_vars[var.0 as usize]
            .binding
            .is_some_and(|bound| table.token_occurs(token, bound)),
        Member::Row(var) => table.row_vars[var.0 as usize]
            .binding
            .as_ref()
            .is_some_and(|row| {
                let row = table.resolve_row(row);
                let tail = matches!(row.tail, Tail::Var(tail) if token == Token::Row(tail));
                tail || row
                    .list()
                    .iter()
                    .any(|label| table.label_carries(token, label))
            }),
    }
}

/// 束縛した変数の下に、その変数より深い定数が残らない。残れば、範囲の外へ出た定数を見落としている。閉路のある間に
/// した束ねは、閉路の後ろの辺を数えないので除く。その本体は必ずE2005を得る。
#[test]
fn no_binding_holds_a_constant_deeper_than_its_variable() {
    let program = crate::test_program(RUN);
    let context = Context::new(&program);
    let (mut escaping, mut cut) = (0, 0);
    for seed in 0..1_000 {
        let mut table = Table::new(&context);
        let mut script = Script::new(&mut table, &program, seed, true);
        let mut unchecked = Vec::new();
        for step in 1..=60 {
            let _ = script.step(&mut table);
            if step % 20 == 0 && !table.cut_cycles().is_empty() {
                cut += 1;
                unchecked.extend(bound_vars(&table));
            }
        }
        escaping += usize::from(table.escape_count() > 0);
        for var in bound_vars(&table) {
            if unchecked.contains(&var) {
                continue;
            }
            let level = match var {
                Member::Ty(var) => table.ty_vars[var.0 as usize].level.get(),
                Member::Row(var) => table.row_vars[var.0 as usize].level.get(),
            };
            for &(depth, token) in &script.constants {
                assert!(
                    depth <= level || !binding_holds(&table, var, token),
                    "seed {seed}: {var:?} holds {token:?}"
                );
            }
        }
    }
    assert!(escaping > 500, "{escaping} tables escape");
    assert!(cut > 10, "{cut} tables cut a cycle");
}

/// 脱出は、起きたときに、そのときにだけ記録する。同じ操作を、定数をすべて深さ0に置いた表にもする。そこでは脱出が
/// なく、束縛は型をそのまま持つので、変数の下にその変数を作った深さより深い定数があれば脱出である。無限の型が出た
/// 所で止める。
#[test]
fn an_escape_is_recorded_exactly_when_a_constant_reaches_an_outer_variable() {
    let program = crate::test_program(RUN);
    let context = Context::new(&program);
    let (mut escaping, mut contained) = (0, 0);
    for seed in 0..1_000 {
        let mut table = Table::new(&context);
        let mut plain = Table::new(&context);
        let mut script = Script::new(&mut table, &program, seed, true);
        let mut plain_script = Script::new(&mut plain, &program, seed, false);
        for _ in 0..30 {
            let outcome = script.step(&mut table);
            let expected = plain_script.step(&mut plain);
            let infinite = Some(Err(UnifyError::Occurs));
            if outcome == infinite || expected == infinite || !acyclic(&plain) {
                break;
            }
            let escaped = plain_script.vars.iter().any(|&(level, var)| {
                plain_script
                    .constants
                    .iter()
                    .any(|&(depth, token)| depth > level && binding_holds(&plain, var, token))
            });
            assert_eq!(table.escape_count() > 0, escaped, "seed {seed}");
            if escaped {
                escaping += 1;
                break;
            }
            assert_eq!(outcome, expected, "seed {seed}");
        }
        contained += usize::from(table.escape_count() == 0);
    }
    assert!(escaping > 300, "{escaping} tables escape");
    assert!(contained > 100, "{contained} tables do not escape");
}

/// 覚えた組(`settled`と`clashes`)を使う単一化が、毎回歩き直す単一化と同じ結果、同じ束縛、同じ脱出を返す。
#[test]
fn a_remembered_pair_agrees_with_a_fresh_walk() {
    let program = crate::test_program(RUN);
    let context = Context::new(&program);
    let (mut clashed, mut settled) = (0, 0);
    for seed in 0..1_000 {
        let mut kept = Table::new(&context);
        let mut fresh = Table::new(&context);
        let mut script = Script::new(&mut kept, &program, seed, true);
        let mut fresh_script = Script::new(&mut fresh, &program, seed, true);
        for _ in 0..60 {
            fresh.clashes.clear();
            fresh.settled.clear();
            let outcome = script.step(&mut kept);
            assert_eq!(outcome, fresh_script.step(&mut fresh), "seed {seed}");
            if !acyclic(&kept) {
                break;
            }
        }
        clashed += usize::from(kept.clashes.len() > 1);
        settled += usize::from(kept.settled.len() > 1);
        if !acyclic(&kept) {
            continue;
        }
        let state = |table: &mut Table| {
            let types: Vec<Ty> = (0..table.shapes.len() as u32)
                .map(|index| table.resolve(Ty(index)))
                .collect();
            let rows: Vec<Row> = (0..table.row_vars.len() as u32)
                .map(|var| table.resolve_row(&open_row(RowVar(var))))
                .collect();
            (types, rows, escaped_tokens(table))
        };
        assert_eq!(state(&mut kept), state(&mut fresh), "seed {seed}");
    }
    assert!(clashed > 100, "{clashed} tables remember a clash");
    assert!(settled > 100, "{settled} tables remember a settled pair");
}

/// 型引数を持つexternのエフェクトを持つ`test_context`と、そのエフェクト。
fn context_with_set() -> (Context, EffectId) {
    let mut context = test_context();
    let set = context.cell();
    context.permit(set);
    (context, set)
}

/// 領域のラベルを持つ2つの関数の型と、領域`h`と`k`。左は`<S h>`、右は`<S k | e>`で、`S`は
/// 型引数を持つexternのエフェクト、`k`と`e`は決まっていない変数である。
fn waiting_functions(
    table: &mut Table,
    set: EffectId,
    params: [Ty; 2],
) -> ([(Ty, Row); 2], [Ty; 2]) {
    let linearity = table.fresh_lin_var();
    let (h, _) = table.fresh_region_rigid("h", linearity);
    let k = table.fresh_var();
    table.wait_region(k);
    let tail = Tail::Var(table.fresh_row_var());
    let labels = |region| {
        let args = vec![region];
        vec![Label { effect: set, args }]
    };
    let rows = [
        table.row(labels(h), Tail::Closed),
        table.row(labels(k), tail),
    ];
    let int = table.int;
    let functions = [0, 1].map(|at| {
        let row = rows[at].clone();
        (table.function(params[at], row.clone(), int), row)
    });
    (functions, [h, k])
}

/// 外側の単一化が失敗すると、中で足した許しの関係は捨てる。同じ2つの関数の型だけをもう一度合わせれば、関係もまた足さ
/// れ、領域を決めた後に等しくなる (docs/spec/types.mdの「許しのラベルを決める」)。
#[test]
fn a_row_pair_dropped_by_a_failure_waits_again() {
    let (context, set) = context_with_set();
    let mut table = Table::new(&context);
    let params = [table.int, table.int];
    let ([(f, a), (g, b)], [h, k]) = waiting_functions(&mut table, set, params);
    let left = table.tuple(vec![f, table.int]);
    let right = table.tuple(vec![g, table.string]);
    assert_eq!(table.unify(left, right), Err(UnifyError::Mismatch));
    assert!(table.failed);
    assert_eq!(table.unify(f, g), Ok(()));
    assert_eq!(table.unify(h, k), Ok(()));
    solve_rows(&mut table, Vec::new());
    assert!(table.holds_sets(&a, &b) && table.holds_sets(&b, &a));
    assert_eq!(table.unify_row(&a, &b), Ok(()));
}

/// 誤りの跡が違いを吸った型の組は、外側が失敗しても覚えているので、捨てた許しの関係は戻らない。rowは違ったまま残るが、
/// 失敗も残るので、本体の終わりの確認が、診断のない本体を通さない (`Table::settle_permits`)。
#[test]
fn a_row_pair_lost_beside_an_error_leaves_the_failure() {
    let (context, set) = context_with_set();
    let mut table = Table::new(&context);
    let params = [table.error, table.int];
    let ([(f, a), (g, b)], _) = waiting_functions(&mut table, set, params);
    let left = table.tuple(vec![f, table.int]);
    let right = table.tuple(vec![g, table.string]);
    assert_eq!(table.unify(left, right), Err(UnifyError::Mismatch));
    assert_eq!(table.unify(f, g), Ok(()));
    solve_rows(&mut table, Vec::new());
    assert!(!table.holds_sets(&a, &b));
    assert!(table.failed);
}

/// `same`は、領域の型の中のrowを、束縛した末尾の変数が持つ許しまで比べる。落とすと、許しの違う領域を等しいとみなす。
#[test]
fn a_row_inside_a_region_holds_the_permissions_of_its_tail() {
    let (context, set) = context_with_set();
    let mut table = Table::new(&context);
    let linearity = table.fresh_lin_var();
    let (region, _) = table.fresh_region_rigid("h", linearity);
    let end = table.fresh_row_var();
    let label = Label {
        effect: set,
        args: vec![region],
    };
    let held = table.row(vec![label], Tail::Closed);
    let through = Row::end(Tail::Var(end));
    solve_rows(&mut table, vec![flow(held.clone(), through.clone())]);
    table.close_row(end);
    let (unit, int) = (table.unit, table.int);
    let [through, held, pure] =
        [through, held, Row::pure()].map(|row| table.function(unit, row, int));
    assert!(table.same(through, held));
    assert!(!table.same(through, pure));
}

/// 「`from`が`to`に含まれる」という包含。
#[derive(Clone)]
struct Flow {
    from: Row,
    to: Row,
}

/// 包含を積みながら解き、領域を決め終え、許しを流す。包含の誤りを、包含の番号とともに返す。
fn include_all(table: &mut Table, flows: &[Flow]) -> Vec<(u32, UnifyError)> {
    let mut failed = Vec::new();
    for (at, Flow { from, to }) in flows.iter().enumerate() {
        if let Err(error) = table.include(from, to, Some(at as u32)) {
            failed.push((at as u32, error));
        }
    }
    table.run_deferred();
    table.end_rows();
    let late = table.late_failures().into_iter();
    failed.extend(late.map(|late| (late.call, late.error)));
    failed
}

/// 包含と許しの関係を解き終える。誤りはない。
fn solve_rows(table: &mut Table, flows: Vec<Flow>) {
    assert_eq!(include_all(table, &flows), Vec::new());
    assert!(table.solve_regions(&[]).is_empty());
    table.close_regions();
}

fn flow(from: Row, to: Row) -> Flow {
    Flow { from, to }
}

/// `Ask (Unit -> from Int)`を、`allowed`のラベルを持つ`Ask (Unit -> <.. | e> Int)`に含め、`e`を2つの包含でつないだ先の
/// rowを返す。`e`は型引数が対になって初めて決まる。
fn flow_through_an_argument(
    table: &mut Table,
    from: Row,
    allowed: Vec<Label>,
    mut flows: Vec<Flow>,
) -> Row {
    let [e, middle, last] = [(); 3].map(|()| Tail::Var(table.fresh_row_var()));
    let allowed = table.row(allowed, e);
    let [from, allowed] = [from, allowed].map(|row| {
        let (unit, int) = (table.unit, table.int);
        let label = Label {
            effect: table.context.ask(),
            args: vec![table.function(unit, row, int)],
        };
        table.row(vec![label], Tail::Closed)
    });
    flows.push(flow(from, allowed));
    flows.push(flow(Row::end(e), Row::end(middle)));
    flows.push(flow(Row::end(middle), Row::end(last)));
    solve_rows(table, flows);
    table.resolve_row(&Row::end(last))
}

/// 型引数の単一化がrowに入れるラベルは、外のどのrowが持つラベルより多くても流れる。上限が型引数の中のrowも数える
/// ためである。流れないと、正しいプログラムを断る。
#[test]
fn the_label_limit_counts_the_rows_in_label_arguments() {
    let (context, _) = context_with_set();
    let mut table = Table::new(&context);
    let label = Label {
        effect: context.ask(),
        args: vec![table.int],
    };
    let many = table.row(vec![label; 40], Tail::Closed);
    let reached = flow_through_an_argument(&mut table, many, Vec::new(), Vec::new());
    assert_eq!(reached.effects().len(), 40);
}

/// 型引数の単一化は、何も束縛せずに、許しの関係だけを足すこともある。その関係にも領域のラベルを流す。流さないと、正しい
/// プログラムを断る。
#[test]
fn a_row_pair_that_an_argument_adds_flows_too() {
    let (context, set) = context_with_set();
    let mut table = Table::new(&context);
    let linearity = table.fresh_lin_var();
    let [h, g] = ["h", "g"].map(|name| {
        let (region, _) = table.fresh_region_rigid(name, linearity);
        let args = vec![region];
        vec![Label { effect: set, args }]
    });
    let end = Tail::Var(table.fresh_row_var());
    let late = table.row(g, Tail::Closed);
    let flows = vec![flow(late.clone(), Row::end(end))];
    let from = table.row(h.clone(), end);
    let reached = flow_through_an_argument(&mut table, from, h, flows);
    assert!(table.holds_sets(&late, &reached));
}

/// `Ask`が輪をたどるたびに増える包含と、その育つrowを持つ2つの関数型を`Ask`の型引数で等しくする包含。関数型の結果は
/// `results`である。
fn growing_flows(table: &mut Table, set: EffectId, results: [Ty; 2]) -> Vec<Flow> {
    let linearity = table.fresh_lin_var();
    let (h, _) = table.fresh_region_rigid("h", linearity);
    let (ask, int, unit) = (table.context.ask(), table.int, table.unit);
    let [grown, inner, other] = [(); 3].map(|()| Tail::Var(table.fresh_row_var()));
    let asked = |arg| Label {
        effect: ask,
        args: vec![arg],
    };
    let performing = |table: &mut Table, end, result| {
        let label = Label {
            effect: set,
            args: vec![h],
        };
        let row = table.row(vec![label], end);
        let function = table.function(unit, row, result);
        table.row(vec![asked(function)], Tail::Closed)
    };
    let from = performing(table, grown, results[0]);
    let to = performing(table, other, results[1]);
    let more = table.row(vec![asked(int)], inner);
    vec![
        flow(more, Row::end(grown)),
        flow(Row::end(grown), Row::end(inner)),
        flow(from, to),
    ]
}

/// 有限の解のない輪のある本体でも、見直しは終わる。上限が書いたrowで決まるので、育つrowはいつまでも育たない。
#[test]
fn a_growing_cycle_ends_beside_an_argument() {
    let (context, set) = context_with_set();
    let mut table = Table::new(&context);
    let int = table.int;
    let flows = growing_flows(&mut table, set, [int, int]);
    let failed = include_all(&mut table, &flows);
    assert!(
        (failed.iter()).all(|(_, error)| matches!(error, UnifyError::Grows(_))),
        "{failed:?}"
    );
    let grown = table.resolve_row(&flows[0].to).effects().len();
    assert!(grown <= 8, "{grown}");
}

/// 失敗した単一化は束縛を残すので、やり直すと育つrowがまた育つ。失敗した包含はもう見直さず、その誤りを返す。
#[test]
fn the_fixed_point_ends_at_a_failed_argument() {
    let (context, set) = context_with_set();
    let mut table = Table::new(&context);
    let int = table.int;
    let asks = Label {
        effect: context.ask(),
        args: vec![int],
    };
    let asks = table.row(vec![asks], Tail::Closed);
    let results = [
        table.function(int, Row::pure(), int),
        table.function(int, asks, int),
    ];
    let flows = growing_flows(&mut table, set, results);
    let failed = include_all(&mut table, &flows);
    assert!(
        failed
            .iter()
            .any(|(at, error)| *at == 2 && matches!(error, UnifyError::EffectArgs { .. })),
        "{failed:?}"
    );
    assert!(table.failed);
}

/// 領域の変数がなく始まる本体でも、ラベルの型引数の中で初めて出会った2つのrowに、許しの関係を足す。`closed`なら、
/// 片方の関数の末尾を、どのラベルも持たないrowに含める。その末尾には相手の集合のラベルが要るので、断る。
#[test]
fn a_row_pair_first_met_in_an_argument_is_not_lost() {
    for closed in [false, true] {
        let (context, set) = context_with_set();
        let mut table = Table::new(&context);
        let linearity = table.fresh_lin_var();
        let (int, unit, ask) = (table.int, table.unit, context.ask());
        let functions = ["h", "g"].map(|name| {
            let (region, _) = table.fresh_region_rigid(name, linearity);
            let end = Tail::Var(table.fresh_row_var());
            let args = vec![region];
            let row = table.row(vec![Label { effect: set, args }], end);
            (table.function(unit, row.clone(), int), row, end)
        });
        let arg = table.fresh_var();
        let asked = |table: &Table, arg| {
            let args = vec![arg];
            table.row(vec![Label { effect: ask, args }], Tail::Closed)
        };
        let to = asked(&table, arg);
        let mut flows: Vec<Flow> = (functions.iter())
            .map(|(function, ..)| flow(asked(&table, *function), to.clone()))
            .collect();
        if closed {
            flows.push(flow(Row::end(functions[0].2), Row::pure()));
        }
        assert_eq!(include_all(&mut table, &flows), Vec::new());
        let refused = !table.solve_regions(&[]).is_empty();
        table.close_regions();
        assert_eq!(refused, closed);
    }
}
