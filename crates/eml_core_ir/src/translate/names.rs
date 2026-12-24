//! instance の名前と生成する関数の名前に使う、item の名前の表と型のハッシュ (docs/spec/core-ir.md の「変換の規則」)。
//! 名前は、同じ名前の関数がいつも同じコードになるように、型引数と item だけで決める。診断の表示名 (`DisplayNames`) は
//! 名前が重なるときだけ修飾するので、後の入力が同じ名前を定義すると表示が変わり、ここには使えない。

use std::borrow::Cow;
use std::cell::RefCell;

use eml_hir::{ClassId, EffectId, ModuleId, ModuleOrigin, Program as HirProgram, TypeDefId};
use rustc_hash::{FxHashMap, FxHashSet};

use super::program::versioned;
use crate::fnv::Fnv;
use eml_types::{EffectLabel, Lin, RowTail, TypeId, TypeKind, TypeNames, TypeStore};

/// 型、エフェクト、クラスの名前の表。2つのPrelude (`core.Prelude`と`std.Prelude`) のitemは修飾しない。2つは公開の
/// 名前を共有しないので、素の名前でも1つに決まる。エントリのモジュールのitemは修飾しないが、Preludeの型、エフェクト、
/// クラスと同じ名前のものは`Main.`で修飾する。ほかのモジュールのitemは、いつもモジュール名で修飾する。Preludeは固定
/// なので、どの名前が重なるかは入力で変わらない (docs/spec/core-ir.mdの「変換の規則」)。
pub(super) struct NameTable {
    types: FxHashMap<TypeDefId, String>,
    effects: FxHashMap<EffectId, String>,
    classes: FxHashMap<ClassId, String>,
    unit: String,
    /// 型のハッシュは`TypeStore`の項とこの表の名前だけで決まる。`TypeStore`は追記だけで (`StructTypes::new`と
    /// `substitute`は項を足すだけで、既存のidの`kind()`は変わらない)、idに覚えたハッシュは翻訳の間ずっと正しい。
    /// 呼び出しごとに覚え直すと、入れ子が1つずつ深くなる型引数の列で費用が2乗になる。
    hashes: RefCell<FxHashMap<TypeId, u64>>,
}

impl NameTable {
    pub(super) fn new(hir: &HirProgram) -> NameTable {
        // 型、エフェクト、クラスは同じ名前空間にあるので合わせて数える (docs/spec/modules.md の「名前空間」)
        let prelude: FxHashSet<&str> = hir
            .types()
            .map(|(id, def)| (id.module, def.name.as_str()))
            .chain(
                hir.effects()
                    .map(|(id, def)| (id.module, def.name.as_str())),
            )
            .chain(
                hir.classes()
                    .map(|(id, def)| (id.module, def.name.as_str())),
            )
            .filter(|&(module, _)| is_prelude(hir, module))
            .map(|(_, name)| name)
            .collect();
        let name = |module: ModuleId, name: &str| qualified(hir, &prelude, module, name);
        let unit = hir
            .types()
            .find(|(id, def)| id.module == hir.prelude && def.name == "Unit")
            .map(|(_, def)| def.name.clone())
            .expect("the Prelude declares `Unit`");
        NameTable {
            types: hir
                .types()
                .map(|(id, def)| (id, name(id.module, &def.name)))
                .collect(),
            effects: hir
                .effects()
                .map(|(id, def)| (id, name(id.module, &def.name)))
                .collect(),
            classes: hir
                .classes()
                .map(|(id, def)| (id, name(id.module, &def.name)))
                .collect(),
            unit,
            hashes: RefCell::default(),
        }
    }

    pub(super) fn class(&self, id: ClassId) -> &str {
        &self.classes[&id]
    }
}

impl TypeNames for NameTable {
    fn ty(&self, id: TypeDefId) -> Cow<'_, str> {
        Cow::Borrowed(&self.types[&id])
    }

    fn effect(&self, id: EffectId) -> Cow<'_, str> {
        Cow::Borrowed(&self.effects[&id])
    }

    fn unit(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.unit)
    }
}

/// REPL のセッションのモジュールは、エントリと同じく修飾せず、バージョンを付けた中段の名前で書く。Prelude の名前と重なれば
/// `Main.` で修飾する。セッションのモジュールの名前 (`<input N>`) は入力の番号を含むので、修飾には使わない
/// (docs/spec/core-ir.md の「REPL の入力」)。
fn qualified(hir: &HirProgram, prelude: &FxHashSet<&str>, module: ModuleId, name: &str) -> String {
    if is_prelude(hir, module) {
        return name.to_string();
    }
    let session = matches!(hir.modules[module].origin, ModuleOrigin::Session(_));
    if module != hir.entry.expect("Core IR takes a program with an entry") && !session {
        return format!("{}.{name}", hir.modules[module].name);
    }
    let local = versioned(hir, module, name);
    if prelude.contains(name) {
        format!("Main.{local}")
    } else {
        local
    }
}

fn is_prelude(hir: &HirProgram, module: ModuleId) -> bool {
    module == hir.prelude || module == hir.std_prelude
}

/// 型引数の並びのハッシュ。名前の表示 (`TypeStore::display_name_bounded`) が上限を超えた instance の名前に使う。表示と
/// 同じ情報 (item の名前、矢印の線形性、row、`Flexible` と `OpVar` の Kind) を混ぜ、`TypeId` の値は混ぜない。部分を
/// 共有する型でも費用が表の大きさに比例するように、型ごとに1回だけ計算し、覚えたハッシュは`NameTable`に残す。
pub(super) fn args_hash(store: &TypeStore, names: &NameTable, args: &[TypeId]) -> u64 {
    // `Hasher`は`args_hash`を呼ばないので、借りは重ならない
    let mut memo = names.hashes.borrow_mut();
    let mut hasher = Hasher {
        store,
        names,
        memo: &mut memo,
        stack: Vec::new(),
    };
    let mut state = Fnv::new();
    state.number(args.len() as u64);
    for &arg in args {
        let hash = hasher.hash(arg);
        state.number(hash);
    }
    state.0
}

struct Hasher<'a> {
    store: &'a TypeStore,
    names: &'a NameTable,
    memo: &'a mut FxHashMap<TypeId, u64>,
    /// 後順の歩きの作業。`false`の項はまだ子を積んでいない型で、`true`の項は子をすべて覚えた後に混ぜる型である。
    stack: Vec<(TypeId, bool)>,
}

impl Hasher<'_> {
    /// 型の深さは入力の大きさで決まるので、再帰せずに明示のスタックで後順に歩く(docs/implementation/architecture.mdの
    /// 「再帰してよいデータ」)。型を混ぜるのは子のハッシュをすべて覚えた後なので、ハッシュは子を混ぜる順だけで決まる。
    fn hash(&mut self, root: TypeId) -> u64 {
        if let Some(&hash) = self.memo.get(&root) {
            return hash;
        }
        self.stack.push((root, false));
        while let Some((id, ready)) = self.stack.pop() {
            if self.memo.contains_key(&id) {
                continue;
            }
            if ready {
                let hash = self.mix(id);
                self.memo.insert(id, hash);
                continue;
            }
            self.stack.push((id, true));
            self.push_children(id);
        }
        self.memo[&root]
    }

    /// まだ覚えていない子を積む。積む順はハッシュを変えない。
    fn push_children(&mut self, id: TypeId) {
        let (memo, stack) = (&*self.memo, &mut self.stack);
        let mut push = |child: &TypeId| {
            if !memo.contains_key(child) {
                stack.push((*child, false));
            }
        };
        match self.store.kind(id) {
            TypeKind::Con { args, rows, .. } => {
                args.iter().for_each(&mut push);
                for row in rows {
                    label_args(&row.effects).for_each(&mut push);
                }
            }
            TypeKind::Tuple(elements) => elements.iter().for_each(&mut push),
            TypeKind::Fn {
                param,
                effects,
                ret,
                ..
            } => {
                push(param);
                label_args(effects).for_each(&mut push);
                push(ret);
            }
            TypeKind::Rigid(_) | TypeKind::OpVar(..) | TypeKind::Flexible(_) | TypeKind::Error => {}
        }
    }

    /// 子のハッシュをすべて覚えた型を混ぜる。
    fn mix(&self, id: TypeId) -> u64 {
        let mut state = Fnv::new();
        match self.store.kind(id) {
            TypeKind::Con {
                id: def,
                args,
                rows,
            } => {
                state.number(0);
                state.text(&self.names.ty(*def));
                self.children(&mut state, args);
                // row の型引数の数は型の名前で決まるので混ぜない
                for row in rows {
                    self.row(&mut state, &row.effects, &row.tail);
                }
            }
            TypeKind::Tuple(elements) => {
                state.number(1);
                self.children(&mut state, elements);
            }
            TypeKind::Fn {
                param,
                lin,
                effects,
                tail,
                ret,
            } => {
                state.number(2);
                state.number(self.memo[param]);
                state.lin(*lin);
                self.row(&mut state, effects, tail);
                state.number(self.memo[ret]);
            }
            TypeKind::Rigid(name) => {
                state.number(3);
                state.text(name);
            }
            TypeKind::OpVar(name, kind) => {
                state.number(4);
                state.text(name);
                state.lin(*kind);
            }
            TypeKind::Flexible(kind) => {
                state.number(5);
                state.lin(*kind);
            }
            TypeKind::Error => state.number(6),
        }
        state.0
    }

    fn row(&self, state: &mut Fnv, effects: &[EffectLabel], tail: &Option<RowTail>) {
        state.number(effects.len() as u64);
        for label in effects {
            state.text(&self.names.effect(label.id));
            self.children(state, &label.args);
        }
        match tail {
            None => state.number(0),
            Some(RowTail::Rigid(name)) => {
                state.number(1);
                state.text(name);
            }
            Some(RowTail::Flexible) => state.number(2),
            Some(RowTail::Error) => state.number(3),
        }
    }

    fn children(&self, state: &mut Fnv, children: &[TypeId]) {
        state.number(children.len() as u64);
        for child in children {
            state.number(self.memo[child]);
        }
    }
}

fn label_args(effects: &[EffectLabel]) -> impl Iterator<Item = &TypeId> {
    effects.iter().flat_map(|label| &label.args)
}

impl Fnv {
    fn lin(&mut self, lin: Lin) {
        match lin {
            Lin::Unr => self.number(0),
            Lin::Lin => self.number(1),
            Lin::Poly => self.number(2),
            Lin::Var(index) => {
                self.number(3);
                self.number(u64::from(index));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eml_hir::{MemorySource, ValueItem};

    /// 型の深さはRustのスタックを使わない。2^18段の矢印の型を、テストのスレッドのスタックでハッシュできる。
    #[test]
    fn a_deep_type_is_hashed_without_recursion() {
        let (hir, typed) = checked(
            "ident : a -> a\nident x = x\n\nmain : Unit -> <IO> Unit\nmain () = println (show (ident 5))",
        );
        let ident = function(&hir, "ident");
        let mut store = typed.types.clone();
        let (mut below, mut ty) = (store.int(), store.int());
        for _ in 0..1 << 18 {
            let mut subst = typed.substitution(ident, &[ty], &store);
            (below, ty) = (ty, store.substitute(typed.decls[&ident].ty, &mut subst));
        }
        let names = NameTable::new(&hir);
        assert_ne!(
            args_hash(&store, &names, &[ty]),
            args_hash(&store, &names, &[below])
        );
    }

    fn checked(text: &str) -> (eml_hir::Program, eml_types::TypedProgram) {
        let (loaded, _) =
            eml_hir::load(&eml_hir::Request::file("main.em", text), &MemorySource(&[]));
        let (def_map, _) = eml_hir::def_map(&loaded);
        let (hir, _) = eml_hir::lower(&def_map, &loaded.modules);
        let (typed, diagnostics) = eml_types::check(&hir, &loaded.files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        (hir, typed)
    }

    fn function(hir: &eml_hir::Program, name: &str) -> ValueItem {
        hir.functions()
            .find(|(_, function)| function.name == name)
            .map(|(id, _)| ValueItem::Function(id))
            .unwrap()
    }

    /// 共有の入った深い型のハッシュは、表を使い回しても、新しい表で求めたものと同じである。
    #[test]
    fn a_shared_hash_memo_gives_the_same_hash_as_a_fresh_one() {
        let text = "ident : a -> a\nident x = x\n\npair : a -> b -> (a, b)\npair x y = (x, y)\n\nmain : Unit -> <IO> Unit\nmain () = println (show (ident 5))";
        let (hir, typed) = checked(text);
        let ident = function(&hir, "ident");
        // `a -> a`の`a`に前の型を入れるので、深さ40の型は部分を共有し、`t20`を含む
        let mut store = typed.types.clone();
        let mut ty = store.int();
        let mut chain = vec![ty];
        for _ in 0..40 {
            let mut subst = typed.substitution(ident, &[ty], &store);
            ty = store.substitute(typed.decls[&ident].ty, &mut subst);
            chain.push(ty);
        }
        let (t20, t40) = (chain[20], chain[40]);
        // 部分を共有するタプルを含む型 (`t20 -> t40 -> (t20, t40)`)
        let pair = function(&hir, "pair");
        let mut subst = typed.substitution(pair, &[t20, t40], &store);
        let tupled = store.substitute(typed.decls[&pair].ty, &mut subst);
        let shared = NameTable::new(&hir);
        for args in [vec![t20], vec![t40], vec![t20, t40], vec![tupled, t20]] {
            let fresh = NameTable::new(&hir);
            assert_eq!(
                args_hash(&store, &shared, &args),
                args_hash(&store, &fresh, &args)
            );
        }
        assert_ne!(
            args_hash(&store, &shared, &[t20]),
            args_hash(&store, &shared, &[t40])
        );
    }
}
