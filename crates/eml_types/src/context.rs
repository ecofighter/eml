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
use crate::effects::{Cut, EffectFacts, EffectSet, EffectSets, Leaf};
use crate::ty::Multiplicity;
use rustc_hash::FxHashMap;

pub(crate) struct Context {
    pub lang: LangItems,
    pub externs: ExternIndex,
    pub effects: ItemMap<EffectDef, EffectFacts>,
    /// エフェクトの集合の作り手。検査の間に1つだけなので、中身が同じ集合は、どの表や型のものでも同じ節である。
    sets: RefCell<EffectSets>,
    /// すべての許し (externのエフェクト)。
    permits: EffectSet,
    /// 書いたラベルの並びごとに、1回だけ作る集合 (`Context::written`)。
    written: RefCell<FxHashMap<ByAddress, Rc<Written>>>,
    /// 型構成子ごとの、Kindの決まり方 (`crate::data`)。不動点で求めるので、型の表 (`TypeStore`)と共有して1回だけ
    /// 求める。
    pub data_kinds: Arc<ItemMap<TypeDef, DataKind>>,
    pub operation_multiplicities: ItemMap<Operation, Multiplicity>,
    /// 型構成子とエフェクトの型引数ごとの、領域か (docs/spec/types.mdの「許しのラベルを決める」)。
    pub type_regions: ItemMap<TypeDef, Vec<bool>>,
    pub effect_regions: ItemMap<EffectDef, Vec<bool>>,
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
                let arity = effect.generics.type_vars().len() as u32;
                let external = match effect.kind {
                    EffectKind::Extern(row) => arity == 0 || row.is_some(),
                    EffectKind::Defined | EffectKind::Var { .. } => false,
                };
                if let EffectKind::Extern(Some(row)) = effect.kind {
                    assert_eq!(
                        arity as usize,
                        row.row().params,
                        "an extern effect is declared with the parameters of its row"
                    );
                    assert!(arity <= 1, "a label of an extern effect names one region");
                }
                let facts = EffectFacts {
                    key,
                    arity,
                    external,
                    scoped: matches!(effect.kind, EffectKind::Var { .. }),
                    multiplicity,
                };
                (id, facts)
            })
            .collect();
        let mut sets = EffectSets::default();
        let permits = sets.collect(permits_of(&effects));
        Context {
            lang,
            externs: program.externs.clone(),
            effects,
            sets: RefCell::new(sets),
            permits,
            written: RefCell::default(),
            data_kinds: Arc::new(data_kinds(program)),
            operation_multiplicities,
            type_regions: program
                .types()
                .map(|(id, def)| (id, def.region_params.clone()))
                .collect(),
            effect_regions: program
                .effects()
                .map(|(id, def)| (id, def.region_params.clone()))
                .collect(),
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

    /// `a`のラベルがどれも`b`にあるか。小さい`a`では、差を作らずに1つずつ探す。
    pub fn covers(&self, b: &EffectSet, a: &EffectSet) -> bool {
        a == b
            || if a.distinct() <= 4 {
                a.leaves().all(|leaf| b.count(leaf.facts.key) >= leaf.count)
            } else {
                self.minus(a, b).is_empty()
            }
    }

    /// `a`のラベルのうち、`b`にないエフェクトのもの。
    pub fn without(&self, a: &EffectSet, b: &EffectSet) -> EffectSet {
        self.sets.borrow_mut().minus(a, b, Cut::All)
    }

    /// `set`から許しを除いたもの。handlerが扱うラベルだけが残る (docs/spec/types.mdの「許しのラベルを決める」)。
    pub fn handled(&self, set: &EffectSet) -> EffectSet {
        match set.permits() {
            0 => set.clone(),
            count if count == set.distinct() => EffectSet::default(),
            _ => self.without(set, &self.permits),
        }
    }

    /// `set`の許しだけ。
    pub fn permitted(&self, set: &EffectSet) -> EffectSet {
        match set.permits() {
            0 => EffectSet::default(),
            count if count == set.distinct() => set.clone(),
            _ => self.without(set, &self.handled(set)),
        }
    }

    /// `set`の`leaf`のエフェクトのラベルを`count`個にした集合。
    pub fn with_count(&self, set: &EffectSet, leaf: Leaf, count: u32) -> EffectSet {
        let own = self.collect([leaf.effect]);
        let mut sets = self.sets.borrow_mut();
        let rest = sets.minus(set, &own, Cut::All);
        let own = sets.single(leaf.effect, leaf.facts, count);
        sets.plus(&rest, &own)
    }

    pub fn contains(&self, set: &EffectSet, effect: EffectId) -> bool {
        set.count(self.effects[effect].key) > 0
    }
}

fn permits_of(
    effects: &ItemMap<EffectDef, EffectFacts>,
) -> impl Iterator<Item = (EffectId, EffectFacts)> {
    let permits = effects.iter().filter(|(_, facts)| facts.external);
    permits.map(|(id, &facts)| (id, facts))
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
        "effect Cell a where\n  cell : a -> Unit\n\neffect Ask a where\n  ask : Unit -> a\n\neffect Tick where\n  tick : Unit -> Unit\n\nf : Unit -> Unit\nf () =\n  var x = 0\n  ()",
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

    /// `effect`を許しにする。
    pub fn permit(&mut self, effect: EffectId) {
        self.effects[effect].external = true;
        self.permits = self.sets.get_mut().collect(permits_of(&self.effects));
    }

    /// 型引数を1つ取るエフェクト。
    pub fn cell(&self) -> EffectId {
        self.effect(|facts| facts.arity == 1)
    }

    /// 型引数を1つ取る、`cell`と別のエフェクト。
    pub fn ask(&self) -> EffectId {
        let cell = self.cell();
        let mut effects = self.effects.iter();
        let other = effects.find(|&(id, facts)| facts.arity == 1 && id != cell);
        other.expect("an effect of the test").0
    }

    /// 型引数のない、handleできるエフェクト。
    pub fn tick(&self) -> EffectId {
        self.effect(|facts| facts.arity == 0 && !facts.external && !facts.scoped)
    }

    /// `var`の地点のエフェクト。
    pub fn var(&self) -> EffectId {
        self.effect(|facts| facts.scoped)
    }
}
