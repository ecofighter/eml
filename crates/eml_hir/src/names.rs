//! 型、エフェクト、コンストラクタ、クラスの表示名。修飾するかどうかはプログラム全体で1度決め、修飾子は表示する場所から
//! 綴る。HIRの診断、型検査の診断、`dump`、`pretty`が、プログラム全体で1つの表を引く。

use std::borrow::Cow;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::package::{PackageId, PackageNames, Place};
use crate::program::{ClassId, ConstructorId, EffectId, ModuleId, ModuleOrigin, TypeDefId};

/// IDから表示名を引く表。2つ以上のモジュールが定義する名前だけを、`core.Prelude.Bool`のようにモジュールで修飾する。
/// 修飾子は、表示する場所 (`view`) から定義したモジュールを綴ったものである (docs/spec/modules.mdの「標準ライブラリ」)。
/// ダンプは場所によらない正式な名前で修飾する (`NamesView::canonical`)。
///
/// REPL のセッションは1つの定義元と数え、セッションの item は修飾しない。定義し直された item の古いバージョンには、定義した
/// 入力の番号を付ける (`T#1`)。最新のバージョンには付けない。利用者が今その名前で書けるものを、印なしで見せるためである
/// (docs/spec/modules.md の「REPL のセッション」)。
#[derive(Debug, Clone)]
pub struct DisplayNames {
    types: FxHashMap<TypeDefId, Shown>,
    effects: FxHashMap<EffectId, Shown>,
    constructors: FxHashMap<ConstructorId, Shown>,
    classes: FxHashMap<ClassId, Shown>,
    /// モジュールが修飾子でだけ引けるエフェクトの、修飾子を付けた綴り (`Arena.Heap`)。ソースに足す名前を示す診断が使う。
    qualified_effects: FxHashMap<(ModuleId, EffectId), String>,
    /// Preludeの`Unit`。要素のないタプルの表示はこの型の表示名である。
    unit: TypeDefId,
    /// モジュールごとの綴りの材料。添字は`ModuleId`である。
    modules: Vec<Spelling>,
    /// 要求のパッケージの表の、許しのビットを除いた写し。場所に見えるキーを引く。
    packages: PackageNames,
    /// エントリがテストのエントリか。エントリとセッションの入力の場所に、根のテストだけの依存を見せる。
    test: bool,
}

/// 1つのitemの表示。
#[derive(Debug, Clone)]
enum Shown {
    /// 修飾しない名前か、セッションの古いバージョン (`T#1`)。
    Plain(String),
    /// 定義したモジュールで修飾する名前。
    Qualified { module: ModuleId, name: String },
}

/// 1つのモジュールを綴るのに要るもの。
#[derive(Debug, Clone)]
pub(crate) struct Spelling {
    /// 正式な名前。
    pub(crate) name: String,
    /// パッケージの中のパス。エントリとセッションの入力では`None`である。
    pub(crate) path: Option<String>,
    pub(crate) origin: ModuleOrigin,
}

/// item を定義したもの。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Definer {
    /// 定義したモジュール。
    Module(ModuleId),
    /// セッションの入力の番号。
    Session(u32),
    /// 標準ライブラリのモジュールの `pub` でない item。利用者が書けないので名前の衝突に数えず、ほかの定義元と同じ名前
    /// なら自分だけを修飾する (docs/spec/modules.md の「標準ライブラリ」)。
    Hidden(ModuleId),
}

impl DisplayNames {
    /// `(ID, 定義したもの, 名前)`の並びから作る。`modules`は添字が`ModuleId`のモジュールの綴りの材料である。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new<'a>(
        types: impl IntoIterator<Item = (TypeDefId, Definer, &'a str)>,
        effects: impl IntoIterator<Item = (EffectId, Definer, &'a str)>,
        constructors: impl IntoIterator<Item = (ConstructorId, Definer, &'a str)>,
        classes: impl IntoIterator<Item = (ClassId, Definer, &'a str)>,
        unit: TypeDefId,
        modules: Vec<Spelling>,
        packages: PackageNames,
        test: bool,
    ) -> DisplayNames {
        let types: Vec<(TypeDefId, Definer, &str)> = types.into_iter().collect();
        let effects: Vec<(EffectId, Definer, &str)> = effects.into_iter().collect();
        let constructors: Vec<(ConstructorId, Definer, &str)> = constructors.into_iter().collect();
        let classes: Vec<(ClassId, Definer, &str)> = classes.into_iter().collect();
        // 型、エフェクト、クラスは同じ名前空間にあるので合わせて数える (docs/spec/modules.md の「名前空間」)
        let type_definers = Definers::new(
            types
                .iter()
                .map(|&(_, definer, name)| (definer, name))
                .chain(effects.iter().map(|&(_, definer, name)| (definer, name)))
                .chain(classes.iter().map(|&(_, definer, name)| (definer, name))),
        );
        let constructor_definers = Definers::new(
            constructors
                .iter()
                .map(|&(_, definer, name)| (definer, name)),
        );
        DisplayNames {
            types: types
                .iter()
                .map(|&(id, definer, name)| (id, type_definers.shown(definer, name)))
                .collect(),
            effects: effects
                .iter()
                .map(|&(id, definer, name)| (id, type_definers.shown(definer, name)))
                .collect(),
            constructors: constructors
                .iter()
                .map(|&(id, definer, name)| (id, constructor_definers.shown(definer, name)))
                .collect(),
            classes: classes
                .iter()
                .map(|&(id, definer, name)| (id, type_definers.shown(definer, name)))
                .collect(),
            qualified_effects: FxHashMap::default(),
            unit,
            modules,
            packages,
            test,
        }
    }

    pub(crate) fn set_qualified_effects(&mut self, names: FxHashMap<(ModuleId, EffectId), String>) {
        self.qualified_effects = names;
    }

    /// `module`のソースに書くエフェクトの綴り。修飾した表示名と`E#1`のほかに綴りがなければ`None`である。importで名前を
    /// 持ち込んでいないエフェクトも、宣言の名前で答える (docs/implementation/diagnostics.mdのE2002)。
    pub fn written_effect<'a>(
        &'a self,
        module: ModuleId,
        id: EffectId,
        declared: &'a str,
    ) -> Option<&'a str> {
        let qualified = self.qualified_effects.get(&(module, id));
        qualified
            .map(String::as_str)
            .or_else(|| match &self.effects[&id] {
                Shown::Plain(text) if text == declared => Some(declared),
                Shown::Plain(_) | Shown::Qualified { .. } => None,
            })
    }

    /// 場所`at`から見た表示名。`at`は診断の主のラベルを持つモジュールで、`None`はエントリの場所である。主のラベルが
    /// どのモジュールのファイルにもない診断とREPLの出力が使う (docs/spec/modules.mdの「標準ライブラリ」)。
    pub fn view(&self, at: Option<ModuleId>) -> NamesView<'_> {
        let place = match at {
            Some(module) => self.place(module),
            None => Place::new(
                &self.packages,
                ModuleOrigin::Package(PackageId::ROOT),
                true,
                self.test,
            ),
        };
        NamesView {
            names: self,
            place: Some(place),
        }
    }

    /// モジュール`module`を場所とした、キーを引き名前を綴る`Place`。
    pub(crate) fn place(&self, module: ModuleId) -> Place<'_> {
        let own = &self.modules[module_index(module)];
        Place::new(&self.packages, own.origin, own.path.is_none(), self.test)
    }

    /// HIR が合成したエフェクトの表示名。`var` の地点のエフェクトは名前空間に入らないので、名前の衝突を数えない。
    pub fn insert_effect(&mut self, id: EffectId, text: String) {
        self.effects.insert(id, Shown::Plain(text));
    }
}

/// instanceのメソッドの名前 (`Show Int.show`)。HIRの名前と診断の表示が同じ形を使う (docs/spec/core-ir.mdの「メソッドの解決」)。
pub(crate) fn instance_method_name(
    names: NamesView<'_>,
    class: ClassId,
    ty: TypeDefId,
    method: &str,
) -> String {
    format!("{} {}.{method}", names.class(class), names.ty(ty))
}

fn module_index(module: ModuleId) -> usize {
    u32::from(module.into_raw()) as usize
}

/// 1つの場所から見た表示名の表。修飾した名前を見せるときだけ文字列を作る。
#[derive(Debug, Clone, Copy)]
pub struct NamesView<'a> {
    names: &'a DisplayNames,
    /// `None`は正式な名前で修飾するダンプの表示である。
    place: Option<Place<'a>>,
}

impl<'a> NamesView<'a> {
    /// 修飾子に正式な名前を使う表示。ダンプは場所を持たないので、これを使う (docs/spec/modules.mdの「標準ライブラリ」)。
    pub fn canonical(names: &'a DisplayNames) -> NamesView<'a> {
        NamesView { names, place: None }
    }

    pub fn ty(&self, id: TypeDefId) -> Cow<'a, str> {
        self.show(&self.names.types[&id])
    }

    pub fn effect(&self, id: EffectId) -> Cow<'a, str> {
        self.show(&self.names.effects[&id])
    }

    pub fn constructor(&self, id: ConstructorId) -> Cow<'a, str> {
        self.show(&self.names.constructors[&id])
    }

    pub fn class(&self, id: ClassId) -> Cow<'a, str> {
        self.show(&self.names.classes[&id])
    }

    /// 要素のないタプルの表示 (Prelude の `Unit` の表示名)。
    pub fn unit(&self) -> Cow<'a, str> {
        self.ty(self.names.unit)
    }

    /// モジュール`module`の名前。場所から見た綴りで、ダンプでは正式な名前である (docs/spec/modules.mdの「名前の解決」)。
    pub fn module(&self, module: ModuleId) -> Cow<'a, str> {
        let own = &self.names.modules[module_index(module)];
        match self.place {
            Some(place) => place.spell(&own.name, own.path.as_deref(), own.origin),
            None => Cow::Borrowed(own.name.as_str()),
        }
    }

    fn show(&self, shown: &'a Shown) -> Cow<'a, str> {
        match shown {
            Shown::Plain(text) => Cow::Borrowed(text),
            Shown::Qualified { module, name } => {
                Cow::Owned(format!("{}.{name}", self.module(*module)))
            }
        }
    }
}

/// 1つの名前空間の、名前ごとの定義元。
struct Definers<'a> {
    /// 名前を定義するモジュール。セッションは `None` の1つと数える。同じモジュールの中の重複 (E1003) も1つと数える。
    modules: FxHashMap<&'a str, FxHashSet<Option<ModuleId>>>,
    /// 名前を定義するセッションの入力の、最も新しい番号。
    latest: FxHashMap<&'a str, u32>,
}

impl<'a> Definers<'a> {
    fn new(items: impl Iterator<Item = (Definer, &'a str)>) -> Definers<'a> {
        let mut modules: FxHashMap<&str, FxHashSet<Option<ModuleId>>> = FxHashMap::default();
        let mut latest: FxHashMap<&str, u32> = FxHashMap::default();
        for (definer, name) in items {
            match definer {
                Definer::Module(module) => {
                    modules.entry(name).or_default().insert(Some(module));
                }
                Definer::Session(number) => {
                    modules.entry(name).or_default().insert(None);
                    let newest = latest.entry(name).or_insert(number);
                    *newest = (*newest).max(number);
                }
                Definer::Hidden(_) => {}
            }
        }
        Definers { modules, latest }
    }

    fn shown(&self, definer: Definer, name: &str) -> Shown {
        let qualified = |module| Shown::Qualified {
            module,
            name: name.to_string(),
        };
        match definer {
            Definer::Session(number) if number < self.latest[name] => {
                Shown::Plain(format!("{name}#{number}"))
            }
            Definer::Session(_) => Shown::Plain(name.to_string()),
            Definer::Module(module) if self.modules[name].len() > 1 => qualified(module),
            Definer::Module(_) => Shown::Plain(name.to_string()),
            Definer::Hidden(module) if self.modules.contains_key(name) => qualified(module),
            Definer::Hidden(_) => Shown::Plain(name.to_string()),
        }
    }
}
