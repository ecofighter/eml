//! 領域の型変数 (docs/spec/types.mdの「領域の型引数」)。型変数は、領域か型のどちらかだけを表す。宣言の型変数
//! (`data`とエフェクトの型引数、クラスの型変数、隠した領域) がどちらかを、ここで宣言の全体で1度に解く。その結果で書いた型を
//! 検査するのは`check`である。型のアリーナを平らに歩くので、再帰しない。

mod check;

pub(super) use check::check;

use eml_diagnostics::TextRange;
use la_arena::{Arena, RawIdx};

use super::types::has_error;
use crate::def_map::DefMap;
use crate::hir::{
    ClassDef, ClassId, Constraint, EffectDef, EffectKind, RowRef, Signature, TypeDef, TypeDefKind,
    TypeRef, TypeRefId, TypeRefKind, TypeVarId,
};
use crate::program::{EffectId, ItemMap, Module, TypeDefId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Region,
    Type,
}

/// 型変数を使う所。その置き場所が、型変数が領域か型かを決める。
#[derive(Clone, Copy)]
enum Owner {
    /// 型の`usize`番目の型の型引数。
    Type(TypeDefId, usize),
    /// エフェクトの`usize`番目の型引数。
    Effect(EffectId, usize),
    /// クラスの制約か、instanceの頭。
    Class(ClassId),
    /// 値の型の位置。
    Value,
}

/// 型の中で型変数を使う1か所。`var`は型変数の番号で、隠した変数は宣言の型引数の後に続ける。
struct Use {
    var: usize,
    owner: Owner,
    range: TextRange,
}

/// 節点`ty`の直接の子を、その置き場所と一緒に渡す。
fn each_child(def_map: &DefMap, ty: &TypeRef, mut visit: impl FnMut(Owner, TypeRefId)) {
    match &ty.kind {
        TypeRefKind::Error | TypeRefKind::Var(_) | TypeRefKind::Hidden(_) => {}
        TypeRefKind::Con(id, args, rows) => {
            for (index, &arg) in args.iter().enumerate() {
                visit(Owner::Type(*id, index), arg);
            }
            for row in rows {
                each_label(def_map, row, &mut visit);
            }
        }
        TypeRefKind::Tuple(elements) => {
            for &element in elements {
                visit(Owner::Value, element);
            }
        }
        TypeRefKind::Fn {
            param, row, ret, ..
        } => {
            visit(Owner::Value, *param);
            each_label(def_map, row, &mut visit);
            visit(Owner::Value, *ret);
        }
    }
}

fn each_label(def_map: &DefMap, row: &RowRef, visit: &mut impl FnMut(Owner, TypeRefId)) {
    // instanceのメソッドのシグネチャはクラスのrowを共有する。型引数のないラベルをたどると、instanceの数とラベルの数の積になる
    if let RowRef::Closed { labels, .. } | RowRef::Open { labels, .. } = row
        && !labels.args.is_empty()
    {
        let mut args = labels.args.iter();
        for &effect in labels.effects.iter() {
            for (index, &arg) in args
                .by_ref()
                .take(def_map.effect_params(effect))
                .enumerate()
            {
                visit(Owner::Effect(effect, index), arg);
            }
        }
    }
}

/// `ty`が型変数なら、その番号。隠した変数の番号は`hidden`から始める。
fn var_of(ty: &TypeRef, hidden: usize) -> Option<usize> {
    match ty.kind {
        TypeRefKind::Var(var) => Some(var_index(var)),
        TypeRefKind::Hidden(index) => Some(hidden + index as usize),
        _ => None,
    }
}

fn type_var(index: usize) -> TypeVarId {
    TypeVarId::from_raw(RawIdx::from(index as u32))
}

fn var_index(var: TypeVarId) -> usize {
    u32::from(var.into_raw()) as usize
}

/// アリーナ`types`の型変数を使う所をすべて渡す。`roots`は値の型である。隠した変数の番号は`hidden`から始める。
fn each_use(
    def_map: &DefMap,
    types: &Arena<TypeRef>,
    roots: impl IntoIterator<Item = TypeRefId>,
    hidden: usize,
    mut visit: impl FnMut(Use),
) {
    let mut occurs = |owner: Owner, child: TypeRefId| {
        if let Some(var) = var_of(&types[child], hidden) {
            visit(Use {
                var,
                owner,
                range: types[child].range,
            });
        }
    };
    for (_, ty) in types.iter() {
        each_child(def_map, ty, &mut occurs);
    }
    for root in roots {
        occurs(Owner::Value, root);
    }
}

fn signature_uses(def_map: &DefMap, signature: &Signature, mut visit: impl FnMut(Use)) {
    each_use(def_map, &signature.types, [signature.ty], 0, &mut visit);
    constraint_uses(&signature.constraints, visit);
}

fn constraint_uses(constraints: &[Constraint], mut visit: impl FnMut(Use)) {
    for constraint in constraints {
        visit(Use {
            var: var_index(constraint.var),
            owner: Owner::Class(constraint.class),
            range: constraint.range,
        });
    }
}

fn data_uses(def_map: &DefMap, modules: &Arena<Module>, def: &TypeDef, visit: impl FnMut(Use)) {
    let TypeDefKind::Data { constructors } = &def.kind else {
        return;
    };
    let roots = constructors.iter().flat_map(|ctor| {
        modules[ctor.module].items.constructors[ctor.local]
            .fields
            .iter()
            .copied()
    });
    let hidden = def.generics.type_vars().len();
    each_use(def_map, &def.types, roots, hidden, visit);
}

/// エフェクトの型引数を使う所。操作のシグネチャの先頭の型変数が、エフェクトの型引数である。
fn effect_uses(
    def_map: &DefMap,
    modules: &Arena<Module>,
    def: &EffectDef,
    mut visit: impl FnMut(Use),
) {
    let params = def.generics.type_vars().len();
    if params == 0 {
        return;
    }
    for operation in &def.operations {
        let signature = &modules[operation.module].items.operations[operation.local].signature;
        signature_uses(def_map, signature, |used| {
            if used.var < params {
                visit(used);
            }
        });
    }
}

/// クラスの型変数を使う所。メソッドのシグネチャの先頭の型変数が、クラスの型変数である。
fn class_uses(
    def_map: &DefMap,
    modules: &Arena<Module>,
    def: &ClassDef,
    mut visit: impl FnMut(Use),
) {
    for &class in &def.superclasses {
        visit(Use {
            var: 0,
            owner: Owner::Class(class),
            range: def.name_range,
        });
    }
    for method in &def.methods {
        let signature = &modules[method.module].items.methods[method.local].signature;
        signature_uses(def_map, signature, |used| {
            if used.var == 0 {
                visit(used);
            }
        });
    }
}

/// 型変数の使われ方の集まり。`REGION | TYPE`は両方に使った誤りである。
type Bits = u8;
const UNKNOWN: Bits = 0;
const REGION: Bits = 1;
const TYPE: Bits = 2;

/// 宣言の型変数の使われ方。`data`は型引数、隠した変数の順に、エフェクトは型引数、クラスは型変数を1列に並べる。表が持つのは
/// 宣言の最初の番号である。
struct Kinds<'a> {
    def_map: &'a DefMap,
    types: ItemMap<TypeDef, usize>,
    effects: ItemMap<EffectDef, usize>,
    classes: ItemMap<ClassDef, usize>,
    found: Vec<Bits>,
    /// どこにも使わないので型とみなした型変数。
    unused: Vec<bool>,
}

impl<'a> Kinds<'a> {
    /// 最小の不動点を求める。使われ方は増えるだけで2ビットしかないので、使う所の数に比例する時間で止まる。
    fn solve(def_map: &'a DefMap, modules: &Arena<Module>) -> Kinds<'a> {
        let mut count = 0;
        let mut take = |len: usize| {
            count += len;
            count - len
        };
        let mut kinds = Kinds {
            def_map,
            types: ItemMap::default(),
            effects: ItemMap::default(),
            classes: ItemMap::default(),
            found: Vec::new(),
            unused: Vec::new(),
        };
        for (module, data) in modules.iter() {
            for (local, def) in data.items.types.iter() {
                if let TypeDefKind::Data { .. } = def.kind {
                    let len = def.generics.type_vars().len() + def.hidden.len();
                    kinds.types.insert(TypeDefId::new(module, local), take(len));
                }
            }
            for (local, def) in data.items.effects.iter() {
                if let EffectKind::Defined = def.kind {
                    let len = def.generics.type_vars().len();
                    kinds
                        .effects
                        .insert(EffectId::new(module, local), take(len));
                }
            }
            for (local, _) in data.items.classes.iter() {
                kinds.classes.insert(ClassId::new(module, local), take(1));
            }
        }
        kinds.found = vec![UNKNOWN; count];
        let mut users: Vec<Vec<usize>> = vec![Vec::new(); count];
        // 解決できない型を持つ宣言は、使われ方を見落としているかもしれないので、型とみなさない
        let mut broken = vec![false; count];
        for (module, data) in modules.iter() {
            for (local, def) in data.items.types.iter() {
                let Some(&base) = kinds.types.get(TypeDefId::new(module, local)) else {
                    continue;
                };
                let len = def.generics.type_vars().len() + def.hidden.len();
                if len > 0 && has_error(&def.types) {
                    broken[base..base + len].fill(true);
                }
                data_uses(def_map, modules, def, |used| {
                    kinds.record(base, used, &mut users)
                });
            }
            for (local, def) in data.items.effects.iter() {
                let Some(&base) = kinds.effects.get(EffectId::new(module, local)) else {
                    continue;
                };
                let len = def.generics.type_vars().len();
                broken[base..base + len].fill(
                    len > 0 && {
                        def.operations.iter().any(|op| {
                            has_error(
                                &modules[op.module].items.operations[op.local]
                                    .signature
                                    .types,
                            )
                        })
                    },
                );
                effect_uses(def_map, modules, def, |used| {
                    kinds.record(base, used, &mut users)
                });
            }
            for (local, def) in data.items.classes.iter() {
                let base = kinds.classes[ClassId::new(module, local)];
                broken[base] = def.methods.iter().any(|method| {
                    has_error(
                        &modules[method.module].items.methods[method.local]
                            .signature
                            .types,
                    )
                });
                class_uses(def_map, modules, def, |used| {
                    kinds.record(base, used, &mut users)
                });
            }
        }
        let used = (0..count)
            .filter(|&slot| kinds.found[slot] != UNKNOWN)
            .collect();
        kinds.propagate(used, &users);
        // どこにも使わない型変数は型である。この既定も、それを使う宣言へ伝える
        kinds.unused = (0..count)
            .map(|slot| kinds.found[slot] == UNKNOWN && !broken[slot])
            .collect();
        let unused: Vec<usize> = (0..count).filter(|&slot| kinds.unused[slot]).collect();
        for &slot in &unused {
            kinds.found[slot] = TYPE;
        }
        kinds.propagate(unused, &users);
        kinds
    }

    /// 番号`base`からの宣言が型変数を使う1か所。ほかの宣言の型変数なら、それが分かったときに伝わるように`users`へ足す。
    fn record(&mut self, base: usize, used: Use, users: &mut [Vec<usize>]) {
        let slot = base + used.var;
        match self.slot(used.owner) {
            Some(owner) => users[owner].push(slot),
            None => self.found[slot] |= self.fixed(used.owner),
        }
    }

    fn propagate(&mut self, mut queue: Vec<usize>, users: &[Vec<usize>]) {
        while let Some(slot) = queue.pop() {
            let from = self.found[slot];
            for &user in &users[slot] {
                if self.found[user] | from != self.found[user] {
                    self.found[user] |= from;
                    queue.push(user);
                }
            }
        }
    }

    fn slot(&self, owner: Owner) -> Option<usize> {
        match owner {
            Owner::Type(id, index) => self.types.get(id).map(|base| base + index),
            Owner::Effect(id, index) => self.effects.get(id).map(|base| base + index),
            Owner::Class(id) => self.classes.get(id).copied(),
            Owner::Value => None,
        }
    }

    /// 宣言で決まる置き場所。externの型とエフェクトの型引数は、表が領域かどうかを決める。
    fn fixed(&self, owner: Owner) -> Bits {
        let region = match owner {
            Owner::Type(id, index) => index == 0 && self.def_map.externs().regions.contains(&id),
            Owner::Effect(id, _) => self.def_map.takes_regions(id),
            Owner::Class(_) | Owner::Value => false,
        };
        if region { REGION } else { TYPE }
    }

    /// 置き場所が`Heap h`のラベルか。
    fn is_entry(&self, owner: Owner) -> bool {
        matches!(owner, Owner::Effect(id, _) if self.def_map.takes_regions(id))
    }

    /// 置き場所が、宣言のどこにも使わないので型とみなした型変数か。
    fn is_unused(&self, owner: Owner) -> bool {
        self.slot(owner).is_some_and(|slot| self.unused[slot])
    }

    /// 置き場所が、両方に使った型変数か。
    fn is_mixed(&self, owner: Owner) -> bool {
        self.slot(owner)
            .is_some_and(|slot| self.found[slot] == REGION | TYPE)
    }

    /// 置き場所が領域か型か。決まらないのは、誤りを報告済みの宣言である。
    fn of(&self, owner: Owner) -> Option<Kind> {
        let bits = match self.slot(owner) {
            Some(slot) => self.found[slot],
            None => self.fixed(owner),
        };
        match bits {
            REGION => Some(Kind::Region),
            TYPE => Some(Kind::Type),
            _ => None,
        }
    }
}
