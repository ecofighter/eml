//! プログラム全体の HIR と、プログラム全体で一意な item の ID
//! (docs/implementation/architecture.md の「`eml_hir` の内部」)。

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::VecDeque;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::{Index, IndexMut};

use eml_diagnostics::FileId;
use la_arena::{Arena, ArenaMap, Idx, RawIdx};
use rustc_hash::FxHashMap;

use eml_extern::{CLink, ExternType};

use crate::hir::{
    Binding, Body, CDecl, ClassDef, Constructor, EffectDef, ExternIndex, Function, FunctionKind,
    InstanceDef, LangItems, Method, Operation, Signature, TypeDef,
};
use crate::item_tree::ModulePath;
use crate::names::{DisplayNames, NamesView, instance_method_name};
use crate::package::PackageId;

pub type ModuleId = Idx<Module>;

/// モジュールの出どころ。標準ライブラリのモジュールは、import の探し方、`pub` でない名前の扱いがユーザーのモジュールと
/// 違う (docs/spec/modules.md の「モジュール」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleOrigin {
    /// 埋め込んだ標準ライブラリのパッケージのモジュール。
    Builtin(Builtin),
    /// 要求のパッケージのモジュール。
    Package(PackageId),
    /// REPL のセッションの入力のモジュール。値は入力の番号である
    /// (docs/spec/modules.md の「REPL のセッション」)。
    Session(u32),
}

/// 組み込みのパッケージ。`core`はプロセスの外に届かない部分で、`std`はほかのすべてである
/// (docs/spec/stdlib.mdの「`core`の境界」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Builtin {
    Core,
    Std,
}

impl Builtin {
    /// パッケージの名前。モジュールの正式な名前の前置きである (`core.Prelude`)。
    pub fn name(self) -> &'static str {
        match self {
            Builtin::Core => "core",
            Builtin::Std => "std",
        }
    }
}

impl ModuleOrigin {
    /// 標準ライブラリ (`core`か`std`) のモジュールか。
    pub fn is_builtin(self) -> bool {
        matches!(self, ModuleOrigin::Builtin(_))
    }

    /// REPL のセッションの入力のモジュールなら、その入力の番号。
    pub fn session(self) -> Option<u32> {
        match self {
            ModuleOrigin::Session(number) => Some(number),
            ModuleOrigin::Builtin(_) | ModuleOrigin::Package(_) => None,
        }
    }
}

/// item の ID。モジュールと、モジュールの中の番号の組で、プログラム全体で一意である。
pub struct ItemId<T> {
    pub module: ModuleId,
    pub local: Idx<T>,
}

impl<T> ItemId<T> {
    pub fn new(module: ModuleId, local: Idx<T>) -> ItemId<T> {
        ItemId { module, local }
    }
}

// `derive` は `T` にも同じ trait を求めるので、手で書く
impl<T> Clone for ItemId<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ItemId<T> {}

impl<T> PartialEq for ItemId<T> {
    fn eq(&self, other: &Self) -> bool {
        (self.module, self.local) == (other.module, other.local)
    }
}

impl<T> Eq for ItemId<T> {}

impl<T> Hash for ItemId<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.module, self.local).hash(state);
    }
}

impl<T> PartialOrd for ItemId<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for ItemId<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.module.into_raw(), self.local.into_raw())
            .cmp(&(other.module.into_raw(), other.local.into_raw()))
    }
}

impl<T> fmt::Debug for ItemId<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}",
            u32::from(self.module.into_raw()),
            u32::from(self.local.into_raw())
        )
    }
}

pub type FunctionId = ItemId<Function>;
pub type TypeDefId = ItemId<TypeDef>;
pub type ConstructorId = ItemId<Constructor>;
pub type EffectId = ItemId<EffectDef>;
pub type OperationId = ItemId<Operation>;
pub type ClassId = ItemId<ClassDef>;
pub type MethodId = ItemId<Method>;
pub type InstanceId = ItemId<InstanceDef>;
pub type BindingId = ItemId<Binding>;
pub type CDeclId = ItemId<CDecl>;

/// 値の名前空間の item (docs/spec/modules.md の「名前空間」)。名前解決の結果、HIR の参照 (`Res::Item`)、型検査の
/// 宣言ごとの表のキーが、同じ型を使う。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueItem {
    Function(FunctionId),
    Operation(OperationId),
    Constructor(ConstructorId),
    Method(MethodId),
    /// REPL の `let` の束縛。
    Binding(BindingId),
}

impl ValueItem {
    pub fn module(self) -> ModuleId {
        match self {
            ValueItem::Function(id) => id.module,
            ValueItem::Operation(id) => id.module,
            ValueItem::Constructor(id) => id.module,
            ValueItem::Method(id) => id.module,
            ValueItem::Binding(id) => id.module,
        }
    }
}

/// 型の名前空間の item (docs/spec/modules.md の「名前空間」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeItem {
    Type(TypeDefId),
    Effect(EffectId),
    Class(ClassId),
}

/// item の ID から値を引く表。モジュールごとに `ArenaMap` を持つ。`ArenaMap` と同じ使い方にして、下流の表の
/// 置き換えを型の名前だけで済ませるため。
pub struct ItemMap<T, V> {
    modules: Vec<ArenaMap<Idx<T>, V>>,
}

impl<T, V> Default for ItemMap<T, V> {
    fn default() -> Self {
        ItemMap {
            modules: Vec::new(),
        }
    }
}

impl<T, V> ItemMap<T, V> {
    pub fn insert(&mut self, id: ItemId<T>, value: V) {
        let module = module_index(id.module);
        if self.modules.len() <= module {
            self.modules.resize_with(module + 1, ArenaMap::default);
        }
        self.modules[module].insert(id.local, value);
    }

    pub fn get(&self, id: ItemId<T>) -> Option<&V> {
        self.modules.get(module_index(id.module))?.get(id.local)
    }

    pub fn get_mut(&mut self, id: ItemId<T>) -> Option<&mut V> {
        self.modules
            .get_mut(module_index(id.module))?
            .get_mut(id.local)
    }

    /// モジュールの順、モジュールの中の番号の順にたどる。
    pub fn iter(&self) -> impl Iterator<Item = (ItemId<T>, &V)> {
        self.modules.iter().enumerate().flat_map(|(module, map)| {
            let module = ModuleId::from_raw(RawIdx::from(module as u32));
            map.iter()
                .map(move |(local, value)| (ItemId::new(module, local), value))
        })
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, value)| value)
    }

    /// `iter` と同じ順に、値を取り出してたどる。
    pub fn into_entries(self) -> impl Iterator<Item = (ItemId<T>, V)> {
        self.modules
            .into_iter()
            .enumerate()
            .flat_map(|(module, map)| {
                let module = ModuleId::from_raw(RawIdx::from(module as u32));
                map.into_iter()
                    .map(move |(local, value)| (ItemId::new(module, local), value))
            })
    }
}

fn module_index(module: ModuleId) -> usize {
    u32::from(module.into_raw()) as usize
}

impl<T, V> Index<ItemId<T>> for ItemMap<T, V> {
    type Output = V;

    fn index(&self, id: ItemId<T>) -> &V {
        self.get(id).expect("the id has a value in the map")
    }
}

impl<T, V> IndexMut<ItemId<T>> for ItemMap<T, V> {
    fn index_mut(&mut self, id: ItemId<T>) -> &mut V {
        self.get_mut(id).expect("the id has a value in the map")
    }
}

impl<T, V> FromIterator<(ItemId<T>, V)> for ItemMap<T, V> {
    fn from_iter<I: IntoIterator<Item = (ItemId<T>, V)>>(iter: I) -> Self {
        let mut map = ItemMap::default();
        for (id, value) in iter {
            map.insert(id, value);
        }
        map
    }
}

impl<T, V: fmt::Debug> fmt::Debug for ItemMap<T, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

/// プログラム全体の HIR。2つのPrelude、エントリ、import でたどった依存先のモジュールからなる。
#[derive(Debug)]
pub struct Program {
    pub modules: Arena<Module>,
    /// `core.Prelude`。lang itemの多くとextern の型を宣言する。
    pub prelude: ModuleId,
    /// `std.Prelude`。`IO`とコマンドリテラルのlang itemを宣言する。
    pub std_prelude: ModuleId,
    /// `eml check`と`eml run`に渡したファイルのモジュール。`main`はここから探す。ライブラリの検査では`None`である。
    pub entry: Option<ModuleId>,
    pub lang: LangItems,
    pub externs: ExternIndex,
    /// 型、エフェクト、コンストラクタ、クラスの表示名。診断、`dump`、`pretty` が引く。
    pub names: DisplayNames,
    /// (クラス, 頭の型) から instance への索引。一貫性があるので、1つの組に instance は高々1つである
    /// (docs/spec/modules.md の「instance の一貫性」)。
    pub instance_index: FxHashMap<(ClassId, TypeDefId), InstanceId>,
}

/// HIR のノードは `SyntaxNodePtr` ではなく範囲を持つ。演算子の列を組み直した部分式のように、対応する構文ノードの
/// ない式があるため。
#[derive(Debug)]
pub struct Module {
    pub file: FileId,
    /// 標準ライブラリのモジュールは正式な名前 (`core.Prelude`、`std.Fs`) である。
    pub name: String,
    pub origin: ModuleOrigin,
    /// パッケージの木か利用者の根からのモジュールのパス。エントリとセッションの入力では`None`
    /// (`LoadedModule::path`)。
    pub path: Option<ModulePath>,
    /// ほかのモジュールと型検査の段0が見るもの。
    pub items: Items,
    /// 関数の本体。等式のある関数だけを含む。本体を item から分けるのは、本体を書き換えても item が変わらない
    /// ようにするため。
    pub bodies: ArenaMap<Idx<Function>, Body>,
}

impl Module {
    pub fn new(file: FileId, name: &str, origin: ModuleOrigin, path: Option<ModulePath>) -> Module {
        Module {
            file,
            name: name.to_string(),
            origin,
            path,
            items: Items::default(),
            bodies: ArenaMap::default(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Items {
    pub functions: Arena<Function>,
    /// 型の item。`data` の宣言で、標準ライブラリでは extern の型 (`Int` など) も含む。
    pub types: Arena<TypeDef>,
    /// `data` の宣言のコンストラクタ。値の名前空間に置くトップレベルの値である (docs/spec/modules.md の「名前空間」)。
    pub constructors: Arena<Constructor>,
    /// エフェクトの item。`effect` の宣言で、標準ライブラリでは extern のエフェクト (`IO`) も含む。
    pub effects: Arena<EffectDef>,
    /// エフェクトの操作。値の名前空間に置くトップレベルの値である (docs/spec/modules.md の「名前空間」)。
    pub operations: Arena<Operation>,
    pub classes: Arena<ClassDef>,
    /// クラスのメソッド。値の名前空間に置くトップレベルの値である。
    pub methods: Arena<Method>,
    pub instances: Arena<InstanceDef>,
    /// REPL の `let` の束縛。セッションの `let` の入力のモジュールだけが1つ持つ。
    pub bindings: Arena<Binding>,
    /// `extern "C"` の関数の記号と属性。`FunctionKind::C` が指す。
    pub c_decls: Arena<CDecl>,
    /// `link` の item。書いた順で、E1060 にしたものを除いて持つ (docs/spec/declarations.md の「`extern "C"`」)。
    pub links: Vec<CLink>,
}

impl Program {
    fn items<'a, T: 'a>(
        &'a self,
        arena: impl Fn(&'a Items) -> &'a Arena<T> + 'a,
    ) -> impl Iterator<Item = (ItemId<T>, &'a T)> + 'a {
        self.modules.iter().flat_map(move |(module, data)| {
            arena(&data.items)
                .iter()
                .map(move |(local, item)| (ItemId::new(module, local), item))
        })
    }

    /// Prelude、エントリのモジュールの順に、モジュールの中の宣言の順でたどる。
    pub fn functions(&self) -> impl Iterator<Item = (FunctionId, &Function)> {
        self.items(|items| &items.functions)
    }

    pub fn types(&self) -> impl Iterator<Item = (TypeDefId, &TypeDef)> {
        self.items(|items| &items.types)
    }

    pub fn constructors(&self) -> impl Iterator<Item = (ConstructorId, &Constructor)> {
        self.items(|items| &items.constructors)
    }

    pub fn effects(&self) -> impl Iterator<Item = (EffectId, &EffectDef)> {
        self.items(|items| &items.effects)
    }

    pub fn operations(&self) -> impl Iterator<Item = (OperationId, &Operation)> {
        self.items(|items| &items.operations)
    }

    pub fn classes(&self) -> impl Iterator<Item = (ClassId, &ClassDef)> {
        self.items(|items| &items.classes)
    }

    pub fn methods(&self) -> impl Iterator<Item = (MethodId, &Method)> {
        self.items(|items| &items.methods)
    }

    pub fn instances(&self) -> impl Iterator<Item = (InstanceId, &InstanceDef)> {
        self.items(|items| &items.instances)
    }

    pub fn bindings(&self) -> impl Iterator<Item = (BindingId, &Binding)> {
        self.items(|items| &items.bindings)
    }

    /// 2つのモジュールを同じモジュールとみなすか。`DefMap::same_scope` と同じ判定で、セッションのモジュールどうしは
    /// 1つのモジュールとみなす (docs/spec/modules.md の「REPL のセッション」)。
    pub fn same_scope(&self, a: ModuleId, b: ModuleId) -> bool {
        a == b
            || (self.modules[a].origin.session().is_some()
                && self.modules[b].origin.session().is_some())
    }

    pub fn instance(&self, class: ClassId, head: TypeDefId) -> Option<InstanceId> {
        self.instance_index.get(&(class, head)).copied()
    }

    /// 導出した instance とタプルの instance で、処理系が本体を生成するメソッドなら、その種類。ほかのメソッドは
    /// クラスの既定のメソッドを通る
    /// (docs/spec/core-ir.md の「導出とタプルの生成器」)。
    pub fn core_method(&self, method: MethodId) -> Option<CoreMethod> {
        let lang = &self.lang;
        let method = &self[method];
        let core = match method.name.as_str() {
            "==" => (lang.eq, CoreMethod::Eq),
            "compare" => (lang.ord, CoreMethod::Compare),
            "show_prec" => (lang.show, CoreMethod::ShowPrec),
            "show" => (lang.show, CoreMethod::Show),
            _ => return None,
        };
        (core.0 == method.class).then_some(core.1)
    }

    /// 上位クラスの推移的な閉包。自分は含まない。直接の上位クラスから、宣言の順に幅優先で並べる。循環は HIR が E1042 で
    /// 切ってあるが、作業の列は訪れた印で止める。
    pub fn superclasses(&self, class: ClassId) -> Vec<ClassId> {
        let mut seen = vec![class];
        let mut work = VecDeque::from([class]);
        let mut out = Vec::new();
        while let Some(next) = work.pop_front() {
            for &superclass in &self[next].superclasses {
                if !seen.contains(&superclass) {
                    seen.push(superclass);
                    out.push(superclass);
                    work.push_back(superclass);
                }
            }
        }
        out
    }

    /// 値の item の名前。
    pub fn value_name(&self, item: ValueItem) -> &str {
        match item {
            ValueItem::Function(id) => &self[id].name,
            ValueItem::Operation(id) => &self[id].name,
            ValueItem::Constructor(id) => &self[id].name,
            ValueItem::Method(id) => &self[id].name,
            ValueItem::Binding(id) => &self[id].name,
        }
    }

    /// 診断が書く関数の名前。instanceのメソッドは、HIRの名前 (ダンプのための正式な名前) でなく、クラスと頭の型を
    /// `names`の場所から綴る (docs/spec/modules.mdの「標準ライブラリ」)。
    pub fn shown_function_name<'a>(&'a self, id: FunctionId, names: NamesView<'a>) -> Cow<'a, str> {
        match self[id].kind {
            FunctionKind::InstanceMethod(instance, method) => Cow::Owned(instance_method_name(
                names,
                self[instance].class,
                self[instance].head,
                &self[method].name,
            )),
            _ => Cow::Borrowed(&self[id].name),
        }
    }

    pub fn body(&self, id: FunctionId) -> Option<&Body> {
        self.modules[id.module].bodies.get(id.local)
    }

    /// 標準ライブラリの関数を `モジュール名.関数名` で引く。Core IR の関数の名前 (`core_name`) と同じ綴りで、ランタイムが
    /// 名前で呼ぶエントリを探すのに使う。そのモジュールを読み込んでいなければ `None` (docs/spec/core-ir.md の「変換の規則」)。
    pub fn function_by_canonical_name(&self, name: &str) -> Option<FunctionId> {
        let (module, function) = name.rsplit_once('.')?;
        self.modules.iter().find_map(|(id, data)| {
            if !data.origin.is_builtin() || data.name != module {
                return None;
            }
            data.items
                .functions
                .iter()
                .find(|(_, item)| item.name == function)
                .map(|(local, _)| ItemId::new(id, local))
        })
    }

    /// 引数がそろうまで本体が動かない引数の数。extern の関数はシグネチャの一番外側の `->` の数、ほかは等式の引数の
    /// 数である。本体のない関数 (E1005) は `None`。
    pub fn arity(&self, id: FunctionId) -> Option<usize> {
        let function = &self[id];
        match function.kind {
            FunctionKind::Extern(_) | FunctionKind::C(_) => {
                function.signature.as_ref().map(Signature::arity)
            }
            FunctionKind::Defined
            | FunctionKind::DefaultMethod(_)
            | FunctionKind::InstanceMethod(..)
            | FunctionKind::Input(_) => self.body(id).map(|body| body.params.len()),
        }
    }

    pub fn c_decl(&self, id: CDeclId) -> &CDecl {
        &self.modules[id.module].items.c_decls[id.local]
    }

    /// モジュールの `link` の item。C の関数と dtor の記号は、宣言したモジュールのこの並びから解決する
    /// (docs/spec/native.md の「ライブラリと記号」)。
    pub fn links(&self, module: ModuleId) -> &[CLink] {
        &self.modules[module].items.links
    }

    /// extern の型を宣言した item。型を宣言したモジュールを読み込んでいなければ panic する。Prelude の型はいつもある。
    pub fn extern_type(&self, ty: ExternType) -> TypeDefId {
        self.externs
            .ty(ty)
            .unwrap_or_else(|| panic!("`{}` is not loaded", ty.row().name))
    }

    /// `IO` を宣言した item。
    pub fn io(&self) -> EffectId {
        self.externs.io
    }

    /// `Panic` を宣言した item。
    pub fn panic(&self) -> EffectId {
        self.externs.panic
    }

    /// std のモジュール`std.Async`のエフェクト`Async`を宣言したitem。そのモジュールを読み込んでいなければ`None`。rowに
    /// これを持つ`main`は、runの根のタスクとして動く (docs/spec/stdlib.md の「`std.Async`」)。
    pub fn async_effect(&self) -> Option<EffectId> {
        self.std_effect("std.Async", "Async")
    }

    /// stdのモジュール`std.Heap`のエフェクト`Heap`を宣言したitem。そのモジュールを読み込んでいなければ`None`。
    /// `Heap`は抽象エフェクトでhandleできないので、REPLの入力のE2015のhelpは`run_heap`を勧める
    /// (docs/implementation/diagnostics.mdのE2015)。
    pub fn heap_effect(&self) -> Option<EffectId> {
        self.std_effect("std.Heap", "Heap")
    }

    fn std_effect(&self, module: &str, name: &str) -> Option<EffectId> {
        self.modules.iter().find_map(|(id, data)| {
            if data.origin != ModuleOrigin::Builtin(Builtin::Std) || data.name != module {
                return None;
            }
            data.items
                .effects
                .iter()
                .find(|(_, item)| item.name == name)
                .map(|(local, _)| ItemId::new(id, local))
        })
    }

    pub fn file(&self, module: ModuleId) -> FileId {
        self.modules[module].file
    }

    /// ファイル`file`のモジュール。どのモジュールのファイルでもなければ`None`である。診断が主のラベルのファイルから
    /// 表示の場所を決めるのに使う (`DisplayNames::view`)。
    pub fn module_of(&self, file: FileId) -> Option<ModuleId> {
        self.modules
            .iter()
            .find(|(_, module)| module.file == file)
            .map(|(id, _)| id)
    }

    pub fn origin(&self, module: ModuleId) -> ModuleOrigin {
        self.modules[module].origin
    }

    /// `eml run`が実行を始める関数。エントリのモジュールだけから探し、Preludeには置かない
    /// (docs/implementation/architecture.mdの「CLI と lib API」)。同じ名前の関数が重複したときは、最初の定義である。
    /// REPLのセッションは`main`から始めないので、エントリがセッションのモジュールなら`None`である。エントリのない
    /// ライブラリの検査でも`None`である。
    pub fn main(&self) -> Option<FunctionId> {
        let entry = self.entry?;
        if self.origin(entry).session().is_some() {
            return None;
        }
        self.modules[entry]
            .items
            .functions
            .iter()
            .find(|(_, function)| function.name == "main")
            .map(|(local, _)| ItemId::new(entry, local))
    }

    /// REPL が実行する関数。エントリのモジュール (今の入力) の `input$N` で、item の並びの入力とファイルは持たない。
    pub fn input(&self) -> Option<FunctionId> {
        let entry = self.entry?;
        self.modules[entry]
            .items
            .functions
            .iter()
            .find(|(_, function)| matches!(function.kind, FunctionKind::Input(_)))
            .map(|(local, _)| ItemId::new(entry, local))
    }
}

macro_rules! program_index {
    ($($item:ident => $arena:ident,)*) => {$(
        impl Index<ItemId<$item>> for Program {
            type Output = $item;

            fn index(&self, id: ItemId<$item>) -> &$item {
                &self.modules[id.module].items.$arena[id.local]
            }
        }
    )*};
}

program_index! {
    Function => functions,
    TypeDef => types,
    Constructor => constructors,
    EffectDef => effects,
    Operation => operations,
    ClassDef => classes,
    Method => methods,
    InstanceDef => instances,
    Binding => bindings,
}

/// 処理系が本体を生成する、Prelude の `Eq`、`Ord`、`Show` の中心のメソッド。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoreMethod {
    /// `Eq` の `==`
    Eq,
    /// `Ord` の `compare`
    Compare,
    /// `Show` の `show_prec`
    ShowPrec,
    /// `Show` の `show`
    Show,
}
