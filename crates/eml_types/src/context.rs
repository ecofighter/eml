//! プログラム全体で1回だけ求める、型検査の前提。関数ごとの推論の表はこれを借りるだけにして、表を作る費用を関数の
//! 大きさに比例させる (docs/implementation/architecture.mdの「`eml_types` の内部」)。

use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

use eml_extern::EffectMultiplicity;
use eml_hir::{
    EffectDef, EffectId, EffectKind, ExternIndex, ItemMap, LangItems, OpMultiplicity, Operation,
    Program, TypeDef,
};

use crate::data::{DataKind, data_kinds};
use crate::effects::{Cut, EffectFacts, EffectSet, EffectSets};
use crate::ty::Multiplicity;
use rustc_hash::FxHashMap;

pub(crate) struct Context {
    pub lang: LangItems,
    pub externs: ExternIndex,
    pub effects: ItemMap<EffectDef, EffectFacts>,
    /// エフェクトの集合の作り手。検査の間に1つだけなので、中身が同じ集合は、どの表や型のものでも同じ節である。
    sets: RefCell<EffectSets>,
    /// 書いたラベルの並びごとに、1回だけ作る集合 (`Context::written`)。
    written: RefCell<FxHashMap<ByAddress, Rc<Written>>>,
    /// 型構成子ごとの、Kindの決まり方 (`crate::data`)。不動点で求めるので、型の表 (`TypeStore`)と共有して1回だけ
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
        // ラベルの正規順 (docs/spec/types.mdの「推論」)。2つのエフェクトの順はその2つだけで決まり、読み込みの順にも、
        // 後の入力が足すエフェクトにもよらない
        let mut order: Vec<_> = program
            .effects()
            .map(|(id, effect)| {
                let module = program.modules[id.module].name.as_str();
                let key = (effect.name.as_str(), module, id.local.into_raw());
                (key, id, effect)
            })
            .collect();
        order.sort_unstable_by_key(|&(key, ..)| key);
        // 同点があると、読み込みの順が型の文字列とinstanceの名前に出る
        assert!(
            order.is_sorted_by(|a, b| a.0 < b.0),
            "two modules have the same name (docs/spec/modules.md)"
        );
        let effects = (0..)
            .zip(order)
            .map(|(key, (_, id, effect))| {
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
                // externのラベルは集合が1つにまとめるので、型引数があると、どれを残すかで意味が変わる。型引数を書いた
                // externのエフェクトは誤り (E0011) で、ここではふつうのエフェクトとして扱う
                let arity = effect.generics.type_vars().len() as u32;
                assert!(
                    arity == 0 || !matches!(effect.kind, EffectKind::Extern(Some(_))),
                    "a built-in extern effect has no type arguments"
                );
                let facts = EffectFacts {
                    key,
                    arity,
                    external: arity == 0 && matches!(effect.kind, EffectKind::Extern(_)),
                    scoped: matches!(effect.kind, EffectKind::Var { .. }),
                    multiplicity,
                };
                (id, facts)
            })
            .collect();
        Context {
            lang,
            externs: program.externs.clone(),
            effects,
            sets: RefCell::default(),
            written: RefCell::default(),
            data_kinds: Arc::new(data_kinds(program)),
            operation_multiplicities,
        }
    }

    /// 並べたエフェクトの多重集合。
    pub fn collect(&self, effects: impl IntoIterator<Item = EffectId>) -> EffectSet {
        let facts = |effect| (effect, self.effects[effect]);
        self.sets
            .borrow_mut()
            .collect(effects.into_iter().map(facts))
    }

    /// 書いたラベルの並びの集合と、型引数の並べ替え方。並びのアドレスを鍵に覚えるので、写しを持つinstanceのrowも含めて、
    /// 1つの並びを読むのは1回である。鍵が並びを持つので、アドレスは使い回されない。
    pub fn written(&self, effects: &Arc<[EffectId]>) -> Rc<Written> {
        let key = ByAddress(effects.clone());
        if let Some(written) = self.written.borrow().get(&key) {
            return written.clone();
        }
        let mut args = Vec::new();
        for &effect in effects.iter() {
            let facts = self.effects[effect];
            for _ in 0..facts.arity {
                args.push((facts.key, args.len() as u32));
            }
        }
        // 同じエフェクトのラベルは書いた順を保つ (内側が先)
        args.sort_by_key(|&(key, _)| key);
        let written = Rc::new(Written {
            effects: self.collect(effects.iter().copied()),
            places: args.into_iter().map(|(_, place)| place).collect(),
        });
        self.written.borrow_mut().insert(key, written.clone());
        written
    }

    /// 多重集合の和。externのエフェクトは1つにまとめる。
    pub fn plus(&self, a: &EffectSet, b: &EffectSet) -> EffectSet {
        self.sets.borrow_mut().plus(a, b)
    }

    /// 多重集合の差`a - b`。
    pub fn minus(&self, a: &EffectSet, b: &EffectSet) -> EffectSet {
        self.sets.borrow_mut().minus(a, b, Cut::Count)
    }

    /// `a`のラベルのうち、`b`にないエフェクトのもの。
    pub fn without(&self, a: &EffectSet, b: &EffectSet) -> EffectSet {
        self.sets.borrow_mut().minus(a, b, Cut::All)
    }

    pub fn contains(&self, set: &EffectSet, effect: EffectId) -> bool {
        set.count(self.effects[effect].key) > 0
    }
}

/// 並びそのものの同一性。中身が同じでも別の並びは別の鍵になる。
struct ByAddress(Arc<[EffectId]>);

impl PartialEq for ByAddress {
    fn eq(&self, other: &ByAddress) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ByAddress {}

impl Hash for ByAddress {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).cast::<u8>().hash(state);
    }
}

/// 書いたラベルの並びを正規順にしたもの。
pub(crate) struct Written {
    pub effects: EffectSet,
    /// `places[i]`は、正規順で`i`番の型引数の、書いた型引数を並べた列の中の位置である。
    pub places: Box<[u32]>,
}

fn multiplicity(multiplicity: OpMultiplicity) -> Multiplicity {
    match multiplicity {
        OpMultiplicity::Never => Multiplicity::Never,
        OpMultiplicity::Once => Multiplicity::Once,
        OpMultiplicity::Multi => Multiplicity::Multi,
    }
}

/// Preludeに、型引数を持つエフェクト`Cell`と`var`を1つ足したプログラムの前提。表と閉じた形の単体テストが使う。
#[cfg(test)]
pub(crate) fn test_context() -> Context {
    Context::new(&crate::test_program(
        "effect Cell a where\n  cell : a -> Unit\n\nf : Unit -> Unit\nf () =\n  var x = 0\n  ()",
    ))
}

#[cfg(test)]
impl Context {
    fn effect(&self, holds: impl Fn(&EffectFacts) -> bool) -> EffectId {
        let mut effects = self.effects.iter();
        let (id, _) = effects
            .find(|(_, facts)| holds(facts))
            .expect("an effect of the test");
        id
    }

    /// 型引数を1つ取るエフェクト。
    pub fn cell(&self) -> EffectId {
        self.effect(|facts| facts.arity == 1)
    }

    /// `var`の地点のエフェクト。
    pub fn var(&self) -> EffectId {
        self.effect(|facts| facts.scoped)
    }
}
