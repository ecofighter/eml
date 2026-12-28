//! プログラム全体で1回だけ求める、型検査の前提。関数ごとの推論の表はこれを借りるだけにして、表を作る費用を関数の
//! 大きさに比例させる (docs/implementation/architecture.md の「`eml_types` の内部」)。

use std::sync::Arc;

use eml_extern::EffectMultiplicity;
use eml_hir::{
    EffectDef, EffectKind, ExternIndex, ItemMap, LangItems, OpMultiplicity, Operation, Program,
    TypeDef,
};

use crate::data::{DataKind, data_kinds};
use crate::ty::Multiplicity;

/// エフェクトごとの性質。
#[derive(Debug, Clone, Copy)]
pub(crate) struct EffectFacts {
    /// extern のエフェクト。ユーザーのモジュールの extern (E1033) も含め、誤りを重ねない。
    ///
    /// `IO` の失敗は実行の時点で最も近い `try_io` に届くので、どちらの `IO` に届いても同じである
    /// (docs/spec/effects.md の「健全性」)。そこで extern のエフェクトは、row の中で重なったら1つにまとめ、`mask` に入れない
    /// (docs/spec/types.md の「推論」)。
    pub external: bool,
    /// エフェクトがその row に入れる操作の上限。操作の多重度の最大で、extern のエフェクトは表の行が決める (`IO` は
    /// `Once`、`Panic` は `Never`。docs/spec/types.md の「Kind」)。
    pub multiplicity: Multiplicity,
}

impl EffectFacts {
    /// row のラベルとして yield しうるか。`IO` の失敗と `never` の操作は、巻き戻しで継続を作らずに中断するので
    /// yield しない (docs/spec/types.md の「row の具体化の記録」)。
    pub fn may_yield(&self) -> bool {
        !self.external && self.multiplicity != Multiplicity::Never
    }
}

pub(crate) struct Context {
    pub lang: LangItems,
    pub externs: ExternIndex,
    pub effects: ItemMap<EffectDef, EffectFacts>,
    /// 型構成子ごとの、Kind の決まり方 (`crate::data`)。不動点で求めるので、型の表 (`TypeStore`) と共有して1回だけ
    /// 求める。
    pub data_kinds: Arc<ItemMap<TypeDef, DataKind>>,
    pub operation_multiplicities: ItemMap<Operation, Multiplicity>,
}

impl Context {
    /// プログラム全体の型、コンストラクタ、エフェクト、操作から表を作る。
    pub fn new(program: &Program) -> Context {
        let lang = program.lang;
        let operation_multiplicities = program
            .operations()
            .map(|(id, operation)| (id, multiplicity(operation.multiplicity)))
            .collect();
        let effects = program
            .effects()
            .map(|(id, effect)| {
                // `IO` の操作は `never` の `io_failed` だけなので、操作から求めると `Never` になってしまう。
                // extern のエフェクトの多重度は表の行が決める (docs/spec/types.md の「Kind」)
                let multiplicity = match effect.kind {
                    EffectKind::Extern(extern_effect) => {
                        match extern_effect.map(|e| e.row().multiplicity) {
                            Some(EffectMultiplicity::Never) => Multiplicity::Never,
                            // `None` は知らない extern で、HIR がすでに誤りを出している
                            Some(EffectMultiplicity::Once) | None => Multiplicity::Once,
                        }
                    }
                    // `var` のエフェクトは操作を持たないが、変数の操作はどれもすぐに再開する。`Never` にすると、
                    // yield しないラベルとして扱われてしまう (docs/spec/expressions.md の「`var`」)
                    EffectKind::Var { .. } => Multiplicity::Once,
                    EffectKind::Defined => effect
                        .operations
                        .iter()
                        .map(|&op| multiplicity(program[op].multiplicity))
                        .max()
                        .unwrap_or(Multiplicity::Never),
                };
                let facts = EffectFacts {
                    external: matches!(effect.kind, EffectKind::Extern(_)),
                    multiplicity,
                };
                (id, facts)
            })
            .collect();
        Context {
            lang,
            externs: program.externs.clone(),
            effects,
            data_kinds: Arc::new(data_kinds(program)),
            operation_multiplicities,
        }
    }
}

fn multiplicity(multiplicity: OpMultiplicity) -> Multiplicity {
    match multiplicity {
        OpMultiplicity::Never => Multiplicity::Never,
        OpMultiplicity::Once => Multiplicity::Once,
        OpMultiplicity::Multi => Multiplicity::Multi,
    }
}

/// Prelude だけのプログラムの前提。表と閉じた形の単体テストが使う。
#[cfg(test)]
pub(crate) fn test_context() -> Context {
    Context::new(&crate::test_program(""))
}
