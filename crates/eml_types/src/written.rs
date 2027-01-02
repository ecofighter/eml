//! 書いた型(HIRの`TypeRef`)を推論の表に下ろす処理(docs/spec/types.mdの「推論」)。本体の注釈も、シグネチャを
//! 閉じた形にする前の使い捨ての表も、ここを通る。ここの関数は`TypeRef`の入れ子をたどって再帰するが、その深さは
//! E0013の上限で抑えられる(docs/implementation/architecture.mdの「再帰してよいデータ」)。

use eml_extern::ExternType;
use eml_hir::{
    Constructor, Operation, RowRef, TypeDef, TypeRef, TypeRefId, TypeRefKind, WrittenLabels,
};
use la_arena::Arena;

use crate::data::Variance;
use crate::shape::Rigids;
use crate::table::{ArrowLin, Label, Row, Table, Tail, Ty, TyShape};
use crate::ty::Linearity;

/// 型の注釈の矢印の線形性の決め方。
#[derive(Clone, Copy)]
pub(crate) enum Arrows {
    /// Kind変数にして推論する。
    Inferred,
    /// 一番外側の矢印だけを`Unr`にし、内側は推論する。トップレベルの関数のシグネチャに使う。
    OutermostUnr,
    /// すべて`Unr`にする。`data`のフィールドの型に使う。表面の構文で`m`を書けないので、操作の引数の型と同じく
    /// `Unr`に固定する(docs/spec/types.mdの「Kind」)。
    Unr,
    /// クラスのメソッドのシグネチャと、既定のメソッドとinstanceのメソッドの関数のシグネチャ。戻り値の側に並ぶ矢印
    /// だけを推論し、ほかの位置の関数型の矢印は`Unr`に固定する。メソッドは本体を持たず、引数の矢印の線形性を推論
    /// できないためである(操作の引数とフィールドの関数型と同じ規則。docs/spec/types.mdの「Kind」)。`outermost`は
    /// 一番外側の矢印か。
    Method { outermost: bool },
    /// 操作のシグネチャの、引数の個数の分の外側の矢印。引数の矢印は推論し、操作のスキームが`Unr`に固定する
    /// (`declaration_schemes`)。`remaining`はこの矢印を含めて残っている外側の矢印の数である。
    Operation { remaining: usize, outermost: bool },
    /// 操作の結果の型。持つ変位は、節から見たこの位置の向きである。操作を呼ぶ側から節へ渡る位置(受け取る側と両方向)の矢印は、
    /// 節が値をどう使うかを推論できないので、引数と同じく`Unr`に固定する。節が作って渡す位置の矢印は推論し、節の
    /// 中で`Unr`以下にする(docs/spec/effects.mdの「handler の意味」)。
    OperationResult(Variance),
}

impl Arrows {
    /// 引数の位置の決め方。
    fn param(self) -> Arrows {
        match self {
            Arrows::Unr | Arrows::Method { .. } => Arrows::Unr,
            Arrows::Inferred | Arrows::OutermostUnr | Arrows::Operation { .. } => Arrows::Inferred,
            Arrows::OperationResult(at) => Arrows::OperationResult(at.then(Variance::Contra)),
        }
    }

    /// 戻り値の位置の決め方。
    fn ret(self) -> Arrows {
        match self {
            Arrows::Unr => Arrows::Unr,
            Arrows::Inferred | Arrows::OutermostUnr => Arrows::Inferred,
            Arrows::Method { .. } => Arrows::Method { outermost: false },
            Arrows::Operation { remaining, .. } if remaining <= 1 => {
                Arrows::OperationResult(Variance::Co)
            }
            Arrows::Operation { remaining, .. } => Arrows::Operation {
                remaining: remaining - 1,
                outermost: false,
            },
            Arrows::OperationResult(at) => Arrows::OperationResult(at),
        }
    }

    /// 変位が`variance`の型引数の位置の決め方。
    fn arg(self, variance: Variance) -> Arrows {
        match self {
            Arrows::OperationResult(at) => Arrows::OperationResult(at.then(variance)),
            _ => self.param(),
        }
    }

    /// タプルの要素の位置の決め方。
    fn element(self) -> Arrows {
        match self {
            Arrows::OperationResult(at) => Arrows::OperationResult(at),
            _ => self.param(),
        }
    }

    /// rowのラベルの型引数の位置の決め方。
    fn label(self) -> Arrows {
        self.arg(Variance::Both)
    }

    fn lin(self, table: &mut Table) -> ArrowLin {
        match self {
            Arrows::Inferred
            | Arrows::Method { outermost: false }
            | Arrows::Operation {
                outermost: false, ..
            }
            | Arrows::OperationResult(Variance::Co | Variance::Absent) => table.fresh_arrow_lin(),
            Arrows::OutermostUnr
            | Arrows::Unr
            | Arrows::Method { outermost: true }
            | Arrows::Operation {
                outermost: true, ..
            }
            | Arrows::OperationResult(Variance::Contra | Variance::Both) => {
                ArrowLin::Known(Linearity::Unr)
            }
        }
    }
}

/// 本体の注釈を推論の表に変換する。
pub(crate) fn lower_type(
    table: &mut Table,
    types: &Arena<TypeRef>,
    rigids: &Rigids,
    id: TypeRefId,
) -> Ty {
    lower(table, types, rigids, id, Arrows::Inferred)
}

/// 矢印の線形性は`arrows`に従う。推論するものはKind変数にする(docs/spec/types.mdの「関数型」)。
pub(crate) fn lower(
    table: &mut Table,
    types: &Arena<TypeRef>,
    rigids: &Rigids,
    id: TypeRefId,
    arrows: Arrows,
) -> Ty {
    match &types[id].kind {
        TypeRefKind::Error => table.error,
        // `Unit`は要素のないタプルである(docs/spec/records.mdの「構成」)
        TypeRefKind::Con(id, _, _) if *id == table.extern_type(ExternType::Unit) => table.unit,
        TypeRefKind::Con(id, _, _) if *id == table.extern_type(ExternType::Int) => table.int,
        TypeRefKind::Con(id, _, _) if *id == table.extern_type(ExternType::Float) => table.float,
        TypeRefKind::Con(id, _, _) if *id == table.extern_type(ExternType::Char) => table.char,
        TypeRefKind::Con(id, _, _) if *id == table.extern_type(ExternType::Byte) => table.byte,
        TypeRefKind::Con(id, _, _) if *id == table.extern_type(ExternType::String) => table.string,
        TypeRefKind::Con(id, _, _) if *id == table.lang.bool => table.bool,
        TypeRefKind::Con(id, args, rows) => {
            let variance = &table.data_kinds()[*id].variance;
            let mut lowered = Vec::new();
            for (&arg, &variance) in args.iter().zip(variance) {
                lowered.push(lower(table, types, rigids, arg, arrows.arg(variance)));
            }
            // rowの型引数は変位を両方とするので、ラベルの型引数と同じ決め方にする
            // (docs/spec/types.mdの「row の型引数」)
            let rows = rows
                .iter()
                .map(|row| lower_row(table, types, rigids, row, arrows.label()))
                .collect();
            table.alloc(TyShape::Con(*id, lowered, rows))
        }
        TypeRefKind::Tuple(elements) => {
            let mut lowered = Vec::new();
            for &element in elements {
                lowered.push(lower(table, types, rigids, element, arrows.element()));
            }
            table.tuple(lowered)
        }
        TypeRefKind::Var(var) => rigids.ty(*var),
        TypeRefKind::Hidden(index) => rigids.hidden(*index),
        TypeRefKind::Fn {
            param,
            once,
            row,
            ret,
        } => {
            let param = lower(table, types, rigids, *param, arrows.param());
            let ret = lower(table, types, rigids, *ret, arrows.ret());
            let row = lower_row(table, types, rigids, row, arrows.label());
            // `once`の矢印はどの位置でも`Lin`である(docs/spec/types.mdの「1回だけ呼べる関数の型」)
            let lin = if *once {
                ArrowLin::Known(Linearity::Lin)
            } else {
                arrows.lin(table)
            };
            table.function_with(param, lin, row, ret)
        }
    }
}

/// rowを表に下ろす。`arrows`はラベルの型引数の矢印の決め方である。
fn lower_row(
    table: &mut Table,
    types: &Arena<TypeRef>,
    rigids: &Rigids,
    row: &RowRef,
    arrows: Arrows,
) -> Row {
    match row {
        // 省略したrowは空のrowである(docs/spec/types.mdの「関数型」)
        RowRef::Omitted => Row::pure(),
        RowRef::Closed { labels, .. } => {
            lower_labels(table, types, rigids, labels, arrows, Tail::Closed)
        }
        RowRef::Open { labels, tail, .. } => {
            let tail = Tail::Var(rigids.row(*tail));
            lower_labels(table, types, rigids, labels, arrows, tail)
        }
        // 未定義のエフェクトか、解決できないrow変数の跡。どのエフェクトも受け入れて、診断を連鎖させない
        RowRef::Error => Row::error(),
    }
}

/// 書いたラベルを正規順のrowにする。型引数は書いた順に下ろしてから並べ替える。下ろす順が変数の番号を決めるためで
/// ある。
fn lower_labels(
    table: &mut Table,
    types: &Arena<TypeRef>,
    rigids: &Rigids,
    labels: &WrittenLabels,
    arrows: Arrows,
    tail: Tail,
) -> Row {
    let lowered: Vec<Ty> = labels
        .args
        .iter()
        .map(|&arg| lower(table, types, rigids, arg, arrows))
        .collect();
    let written = table.context.written(&labels.effects);
    let args = written
        .places
        .iter()
        .map(|&place| lowered[place as usize])
        .collect();
    Row::new(written.effects.clone(), args, tail)
}

/// コンストラクタのスキームの型。`Some : a -> Option a`の形で、宣言の型引数で量化する。rowの型引数も宣言のrow変数で
/// 量化する(`Done : Iter <e> a`)。矢印のrowは`<>`である。
/// 一番外側の矢印は、トップレベルの関数と同じく何度でも呼べるので`Unr`にし、内側の矢印は推論する。部分適用の
/// クロージャはそれまでの引数を捕まえるためである(docs/spec/types.mdの「関数型」)。フィールドの型の中の矢印は
/// `Unr`に固定する。
pub(crate) fn lower_constructor(
    table: &mut Table,
    def: &TypeDef,
    constructor: &Constructor,
    rigids: &Rigids,
) -> Ty {
    let args = def
        .generics
        .type_vars()
        .iter()
        .map(|(var, _)| rigids.ty(var))
        .collect();
    let rows = def
        .generics
        .row_vars()
        .iter()
        .map(|(var, _)| Row::end(Tail::Var(rigids.row(var))))
        .collect();
    let mut ty = table.alloc(TyShape::Con(constructor.ty, args, rows));
    for (index, &field) in constructor.fields.iter().enumerate().rev() {
        let field = lower(table, &def.types, rigids, field, Arrows::Unr);
        let lin = if index == 0 {
            ArrowLin::Known(Linearity::Unr)
        } else {
            table.fresh_arrow_lin()
        };
        ty = table.function_with(field, lin, Row::pure(), ty);
    }
    ty
}

/// 操作のスキームの型。シグネチャの、引数の個数の分だけたどった最後の矢印に、操作のエフェクトだけのrowを付ける
/// (docs/spec/effects.md)。操作のシグネチャの外側の矢印にはrowを書けないので(E1007)、ほかの外側の矢印のrowは
/// 空である。
pub(crate) fn lower_operation(table: &mut Table, operation: &Operation, rigids: &Rigids) -> Ty {
    let arrows = match operation.arity {
        0 => Arrows::OperationResult(Variance::Co),
        remaining => Arrows::Operation {
            remaining,
            outermost: true,
        },
    };
    let signature = &operation.signature;
    let ty = lower(table, &signature.types, rigids, signature.ty, arrows);
    let label = Label {
        effect: operation.effect,
        args: rigids.effect_args(operation),
    };
    with_effect(table, ty, operation.arity, label)
}

fn with_effect(table: &mut Table, ty: Ty, arity: usize, label: Label) -> Ty {
    let mut arrows = Vec::new();
    let mut ret = ty;
    while arrows.len() < arity
        && let TyShape::Fn {
            param,
            lin,
            row,
            ret: next,
        } = table.shape(ret)
    {
        arrows.push((*param, *lin, row.clone()));
        ret = *next;
    }
    // 矢印が`arity`に足りなければ、ラベルはどこにも付かない
    if arrows.len() == arity
        && let Some((_, _, row)) = arrows.last_mut()
    {
        *row = table.row(vec![label], row.tail);
    }
    for (param, lin, row) in arrows.into_iter().rev() {
        ret = table.function_with(param, lin, row, ret);
    }
    ret
}
