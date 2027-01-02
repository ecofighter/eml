use std::collections::BTreeSet;
use std::sync::Arc;

use eml_diagnostics::{TextRange, TextSize};
use eml_extern::{CInt, Extern, ExternEffect, ExternType, FloatBits};
use la_arena::{Arena, ArenaMap, Idx};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::item_tree::Fixity;
use crate::program::Program;

pub use crate::program::{
    BindingId, CDeclId, ClassId, ConstructorId, EffectId, FunctionId, InstanceId, ItemId, MethodId,
    ModuleId, OperationId, TypeDefId, ValueItem,
};

pub type ExprId = Idx<Expr>;
pub type PatId = Idx<Pat>;
pub type LocalId = Idx<Local>;
pub type VarId = Idx<Var>;
pub type TypeRefId = Idx<TypeRef>;

#[derive(Debug)]
pub struct TypeDef {
    pub name: String,
    /// 宣言の型引数。型の型引数は `type_vars` に、row の型引数は `row_vars` に、それぞれの種類の中の順で置く。
    pub generics: Generics,
    /// 型引数の種類を宣言の順に並べたもの。種類ごとに分けた `generics` を、書いた順に戻すのに使う
    /// (docs/spec/types.md の「row の型引数」)。
    pub params: Vec<ParamSort>,
    /// 型の型引数ごとに、領域か (docs/spec/types.mdの「領域の型引数」)。
    pub region_params: Vec<bool>,
    /// 各コンストラクタが隠した領域を、宣言の順に1列に並べたもの。`Constructor::hidden`が範囲を持つ。
    pub hidden: Vec<HiddenVar>,
    /// フィールドの型の注釈。`Constructor::fields` が指す。
    pub types: Arena<TypeRef>,
    pub kind: TypeDefKind,
    /// `data T : Lin` と宣言したか。フィールドによらず `Lin` の型になる (docs/spec/types.md の「`Lin` の宣言」)。
    pub lin: bool,
    /// `pub abstract data` か。コンストラクタとフィールドを宣言したモジュールの外から隠す
    /// (docs/spec/modules.md の「公開の範囲」)。
    pub abstract_ctors: bool,
}

/// `data` の型引数の種類。使い方からは推論せず、宣言の書き方で決まる (docs/spec/types.md の「row の型引数」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamSort {
    Type,
    /// `<e>` と書いた row の型引数。
    Row,
}

/// コンストラクタが`forall h.`で隠した領域 (docs/spec/types.mdの「隠した領域」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiddenVar {
    pub name: String,
    pub range: TextRange,
}

/// 宣言の順に並べ直した型引数の1つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortedArg<T, R> {
    Type(T),
    Row(R),
}

/// 種類ごとに分けて持つ型引数 (`types` と `rows`) を、`sorts` の宣言の順に混ぜ直す。表示が宣言の順で書くのに使う
/// (docs/spec/types.md の「row の型引数」)。
pub fn in_declaration_order<'a, T, R>(
    sorts: &'a [ParamSort],
    types: &'a [T],
    rows: &'a [R],
) -> impl Iterator<Item = SortedArg<&'a T, &'a R>> {
    debug_assert_eq!(
        sorts
            .iter()
            .filter(|&&sort| sort == ParamSort::Type)
            .count(),
        types.len()
    );
    debug_assert_eq!(
        sorts.iter().filter(|&&sort| sort == ParamSort::Row).count(),
        rows.len()
    );
    let (mut types, mut rows) = (types.iter(), rows.iter());
    sorts.iter().filter_map(move |sort| match sort {
        ParamSort::Type => types.next().map(SortedArg::Type),
        ParamSort::Row => rows.next().map(SortedArg::Row),
    })
}

#[derive(Debug)]
pub enum TypeDefKind {
    /// `extern data`。値の表し方と Kind は extern の表の行が決める。ユーザーのモジュールの extern (E1033) は行を
    /// 持たず、型引数のない `Unr` の型として扱う。
    Extern(Option<ExternType>),
    /// 宣言した順のコンストラクタ。
    Data { constructors: Vec<ConstructorId> },
    /// `extern "C" data T drop "f"`。型引数のない不透明な `Lin` のハンドルで、`dtor` は物体を解放するときに呼ぶ C の
    /// 関数の記号である (docs/spec/unsafe.mdの「ハンドルの型」)。
    CHandle { dtor: Option<String> },
}

#[derive(Debug)]
pub struct Constructor {
    /// 中置のコンストラクタは演算子 (`:+`) が名前である。
    pub name: String,
    pub ty: TypeDefId,
    /// 宣言の中の順の番号。Core IR のタグになる。
    pub tag: u32,
    /// 隠した領域。属する`TypeDef`の`hidden`の番号の並びである (docs/spec/types.mdの「隠した領域」)。
    pub hidden: std::ops::Range<u32>,
    /// フィールドの型。属する `TypeDef` の `types` と `generics` で解決する。
    pub fields: Vec<TypeRefId>,
    /// 中置のコンストラクタの fixity。宣言がなければ `Fixity::DEFAULT` で、前置のコンストラクタは `None` である。
    /// 導出した `Show` が括弧の位置を決めるのに使う
    /// (docs/spec/declarations.md の「`deriving`」)。
    pub fixity: Option<Fixity>,
    /// 名前付きのフィールドの名前。宣言の順で、`fields` と同じ数である。位置のコンストラクタは `None`、`{}` で宣言した
    /// コンストラクタは `Some([])` である (docs/implementation/architecture.md の「`eml_hir` の内部」)。
    pub field_names: Option<Vec<FieldName>>,
    /// フィールドの名前から、宣言の中の最初の番号への索引。位置のコンストラクタでは空である。射影と更新の名前の
    /// 解決、宣言の重複の確かめ(E1045)、作る式とパターンが同じ索引を引くので、n個のフィールドへのn個の参照が
    /// nの2乗にならない。
    pub field_indices: FxHashMap<String, u32>,
}

impl Constructor {
    /// 名前`name`のフィールドの、宣言の中の番号。宣言で重複した名前(E1045)は、最初の番号である。
    pub fn field_index(&self, name: &str) -> Option<u32> {
        self.field_indices.get(name).copied()
    }
}

/// 宣言に書いたフィールドの名前と、その位置。フィールドの名前は値の名前空間に入れない
/// (docs/spec/records.md の「構文」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldName {
    pub name: String,
    pub range: TextRange,
}

/// 射影が指すフィールドと、書いた名前か番号の位置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldUse {
    pub field: FieldKey,
    pub range: TextRange,
}

/// 名前付きのフィールドは名前で、タプルの要素は番号で指す。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKey {
    Name(String),
    Index(u32),
}

#[derive(Debug)]
pub struct EffectDef {
    pub name: String,
    /// 宣言の型引数。エフェクトの引数は型だけで、row 変数は持たない (docs/spec/declarations.md の「`effect`」)。
    pub generics: Generics,
    /// 型引数ごとに、領域か (docs/spec/types.mdの「領域の型引数」)。
    pub region_params: Vec<bool>,
    /// 宣言した順の操作。番号の昇順でもある。externのエフェクトは、Preludeの`IO`の`io_failed`のように操作を持てる。
    pub operations: Vec<OperationId>,
    pub kind: EffectKind,
    /// `pub abstract effect` か。操作を宣言したモジュールの外から隠す (docs/spec/effects.md の「抽象エフェクト」)。
    pub abstract_ops: bool,
}

/// エフェクトの種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectKind {
    /// `where` と操作を持つ `effect` の宣言。
    Defined,
    /// `extern effect`。extern の関数が起こすラベルで、操作は宣言したモジュールの外から見えない。ユーザーのモジュールの
    /// extern (E1033) は行を持たない。
    Extern(Option<ExternEffect>),
    /// `var` の地点ごとに HIR が作るエフェクト。名前空間に入らず、型引数も操作も持たない。変数の型は `var` のノードの
    /// 側の表に持つ (docs/spec/expressions.md の「`var`」)。`function` は地点を本体に持つ関数である。
    Var { function: FunctionId, var: VarId },
}

/// 操作の多重度 (docs/spec/effects.md)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpMultiplicity {
    Never,
    Once,
    Multi,
}

#[derive(Debug)]
pub struct Operation {
    pub name: String,
    pub name_range: TextRange,
    pub effect: EffectId,
    pub multiplicity: OpMultiplicity,
    /// `generics` の先頭の `effect_params` 個は、エフェクトの型引数を写したものである。シグネチャで同じ名前の型変数は
    /// それを指し、ほかの型変数は操作ごとに暗黙に量化する。
    pub signature: Signature,
    pub effect_params: usize,
    /// シグネチャの一番外側の `->` の数 (docs/spec/declarations.md の「`effect`」)。
    pub arity: usize,
}

/// 処理系が名前ではなく役割で引く、extern でない item。extern の宣言は `ExternIndex` か関数の種類で引く。
#[derive(Debug, Clone, Copy)]
pub struct LangItems {
    pub bool: TypeDefId,
    /// `&&` と `||` の脱糖が使う `Bool` のコンストラクタ。ユーザーが同じ名前のコンストラクタで隠しても、脱糖は
    /// Prelude のものを指す。
    pub true_ctor: ConstructorId,
    pub false_ctor: ConstructorId,
    /// HIR が短絡して評価するために脱糖する演算子 `&&` と `||`。
    /// ユーザーが同じ演算子を定義すれば、それに解決して普通の呼び出しになる。
    pub and: FunctionId,
    pub or: FunctionId,
    /// 処理系が役割で知る Prelude のクラス。`deriving` で導出できるのはこの3つである
    /// (docs/spec/declarations.md の「`deriving`」)。
    pub eq: ClassId,
    pub ord: ClassId,
    pub show: ClassId,
    /// `compare` の結果の型。extern の行と導出した `compare` は、宣言の順のタグで値を作る。
    pub ordering: TypeDefId,
    /// リストの構文 (`[…]`) が名前を引かずに指す、Prelude の `List` とそのコンストラクタ
    /// (docs/spec/expressions.md の「リスト」)。
    pub list: TypeDefId,
    pub nil: ConstructorId,
    pub cons: ConstructorId,
    /// 補間の穴が名前を引かずに呼ぶ `Show` のメソッド。ユーザーが同じ名前を定義しても、補間は Prelude のものを呼ぶ
    /// (docs/spec/expressions.md の「補間」)。
    pub display: MethodId,
    /// REPL が式の入力の結果を表示する `Show` の `show`。ユーザーが同じ名前を定義しても、Prelude のものを呼ぶ
    /// (docs/spec/core-ir.md の「REPL の入力」)。
    pub show_method: MethodId,
    /// 前置の `-` の脱糖が呼ぶ `Num` のメソッド。ユーザーが同じ名前を定義しても、脱糖は Prelude のものを呼ぶ
    /// (docs/spec/expressions.md の「演算子の列と単項マイナス」)。
    pub negate: MethodId,
    /// コマンドリテラルの脱糖が呼ぶ、`pub`でないPreludeの関数。`cmd_new`が`Cmd`を組み、`cmd_args`が
    /// 引数の語の列と`\{..xs}`のリストを順につなぐ(docs/spec/expressions.mdの「コマンドリテラル」)。
    pub cmd_new: FunctionId,
    pub cmd_args: FunctionId,
}

/// extern の表の行から、標準ライブラリの宣言を引く索引。使い手のある行 (extern の型、`IO`、`Panic`) だけを
/// 持つ。型は、読み込んだモジュールが宣言するものだけを持つ (docs/spec/modules.md の「標準ライブラリ」)。
#[derive(Debug, Clone)]
pub struct ExternIndex {
    pub(crate) types: FxHashMap<ExternType, TypeDefId>,
    /// 最初の型引数が領域の型 (`TypeRow::region`)。
    pub(crate) regions: Vec<TypeDefId>,
    /// `main` の型と REPL の入力の row の検査が引く。
    pub io: EffectId,
    /// `IO` と同じく、`main` の型と REPL の入力の row の検査が引く (docs/spec/modules.md の「モジュール」)。
    pub panic: EffectId,
}

impl ExternIndex {
    /// 型を宣言したモジュールを読み込んでいなければ `None` である。Prelude の型はいつもある。
    pub fn ty(&self, ty: ExternType) -> Option<TypeDefId> {
        self.types.get(&ty).copied()
    }
}

/// 関数の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionKind {
    /// 等式で定義した関数。等式のないもの (E1005) も含む。
    Defined,
    /// `extern` のシグネチャ。本体を持たず、実装は extern の表の行が指す。ユーザーのモジュールの extern (E1033) は
    /// 行を持たない。
    Extern(Option<Extern>),
    /// クラスの既定のメソッド。等式で定義し、名前の表には入らない。
    DefaultMethod(MethodId),
    /// instance のメソッド。等式で定義し、名前の表には入らない。
    InstanceMethod(InstanceId, MethodId),
    /// REPL の `let` の束縛か式の入力を実行する関数 `input$N`。問い合わせも同じ形の関数にし、検査だけをする。
    /// シグネチャを持たず、引数 `()` を1つ受ける。名前の表には入らない (docs/spec/modules.md の「REPL のセッション」)。
    Input(InputKind),
    /// `extern "C"` のシグネチャ。本体を持たず、宣言したモジュールの `link` から解決する C の関数を呼ぶ
    /// (docs/spec/unsafe.mdの「`extern "C"`」)。
    C(CDeclId),
}

/// `extern "C"` の関数の記号、属性、`as` の幅。引数と結果の型はシグネチャが持つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CDecl {
    /// `symbol` に書いた記号。書かなければ宣言した名前である。
    pub symbol: String,
    pub pure: bool,
    /// `blocking` の語の位置。型の検査がこの位置に診断を出す。
    pub blocking: Option<TextRange>,
    /// シグネチャに書いた `as` の幅。書いた順で、どの位置に書いてよいかは型検査が決める。
    pub widths: Vec<CWidth>,
}

/// `Int as int32_t` の幅。`ty` は関数のシグネチャの型の注釈の番号で、`TypeRef` 自身は普通の `Int` のままである。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CWidth {
    pub ty: TypeRefId,
    pub int: CInt,
    /// `as int32_t` の範囲。
    pub range: TextRange,
}

/// REPL の入力の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    /// 式。値を表示する。
    Expr,
    /// `let` の束縛。値を束縛の根に置く。
    Let(BindingId),
    /// `:type` の問い合わせ。検査だけをし、lowering しない (docs/spec/types.md の「REPL の入力」)。
    Query,
}

/// REPL の `let` の束縛。値の名前空間に置くトップレベルの値で、値は根に置く。束縛した入力のモジュールからは見えない。
/// 右辺の同じ名前は前のバージョンを指すためである。
#[derive(Debug)]
pub struct Binding {
    pub name: String,
    pub name_range: TextRange,
    /// 値を置く根の番号。
    pub root: u32,
    /// 右辺を評価して根に置く関数。
    pub input: FunctionId,
}

impl FunctionKind {
    /// 等式で本体を定義する関数か。
    pub fn has_equations(self) -> bool {
        !matches!(self, FunctionKind::Extern(_) | FunctionKind::C(_))
    }
}

/// クラスの宣言 (docs/spec/declarations.md の「`class`」)。
#[derive(Debug)]
pub struct ClassDef {
    pub name: String,
    pub name_range: TextRange,
    /// クラスの型変数の名前。メソッドのシグネチャの型変数の先頭に写す。
    pub var: String,
    /// 解決できた直接の上位クラス。循環 (E1042) を閉じたクラスは空にする。
    pub superclasses: Vec<ClassId>,
    /// 宣言の順のメソッド。
    pub methods: Vec<MethodId>,
}

/// クラスのメソッド。値の名前空間に置くトップレベルの値である。
#[derive(Debug)]
pub struct Method {
    pub name: String,
    pub name_range: TextRange,
    pub class: ClassId,
    /// 型変数の先頭 (`TypeVarId` の番号 0) はクラスの型変数である。`constraints` はメソッド自身の型変数への制約だけを
    /// 持つ。クラスの制約 `C a` は、メソッドの参照ごとに型検査が足す。
    pub signature: Signature,
    pub default: Option<FunctionId>,
}

/// instance がメソッドに与える定義。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MethodImpl {
    Function(FunctionId),
    /// `extern (==)`。std だけが書ける (E1033)。
    Extern(Extern),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceOrigin {
    Written,
    /// `deriving` のクラスの名前の位置。
    Derived(TextRange),
}

#[derive(Debug)]
pub struct InstanceDef {
    pub class: ClassId,
    pub head: TypeDefId,
    /// 頭の型の範囲。instance についての診断が指す。
    pub head_range: TextRange,
    /// 頭の型変数。`data` の宣言の型引数の順である。
    pub generics: Generics,
    /// 文脈。型変数は `generics` を指す。
    pub context: Vec<Constraint>,
    /// instanceが定義したメソッド。`method_slots`と揃えるため、`set_methods`だけが書き換える。
    pub(crate) methods: Vec<(MethodId, MethodImpl)>,
    /// メソッドから`methods`の中の番号。型検査はメソッドごとにinstanceを引くので、列を端から探すとメソッドの数の
    /// 2乗になる。
    pub(crate) method_slots: FxHashMap<MethodId, u32>,
    pub origin: InstanceOrigin,
}

impl InstanceDef {
    /// instanceが定義したメソッド。書いた順で、省いたメソッドは入らない。
    pub fn methods(&self) -> &[(MethodId, MethodImpl)] {
        &self.methods
    }

    pub fn method(&self, method: MethodId) -> Option<MethodImpl> {
        let &slot = self.method_slots.get(&method)?;
        Some(self.methods[slot as usize].1)
    }

    pub(crate) fn set_methods(&mut self, methods: Vec<(MethodId, MethodImpl)>) {
        let mut slots = FxHashMap::default();
        for (slot, &(method, _)) in (0..).zip(&methods) {
            slots.entry(method).or_insert(slot);
        }
        self.methods = methods;
        self.method_slots = slots;
    }
}

/// 制約 `C a`。`var` は、制約を持つ宣言の `Generics` の型変数である。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Constraint {
    pub class: ClassId,
    pub var: TypeVarId,
    pub range: TextRange,
}

#[derive(Debug)]
pub struct Function {
    pub name: String,
    /// 最初の等式の名前の位置。等式がなければシグネチャの名前の位置。
    pub name_range: TextRange,
    /// シグネチャの名前の位置。網羅されていない等式の診断 (E4002) は、ここを primary にする
    /// (docs/implementation/diagnostics.md の「網羅性の診断」)。
    pub signature_name_range: Option<TextRange>,
    /// 等式の関数名の位置。ソースの順である。網羅されていない等式の診断 (E4002) の secondary が指す。
    pub equation_ranges: Vec<TextRange>,
    /// なければ `None` で、E1004 は報告済み。
    pub signature: Option<Signature>,
    pub kind: FunctionKind,
}

pub type TypeVarId = Idx<TypeVarDecl>;
pub type RowVarId = Idx<RowVarDecl>;

/// シグネチャの型変数。本体の注釈からも同じ変数を指す (docs/spec/types.md の「推論」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeVarDecl {
    pub name: String,
}

/// シグネチャの row 変数。型変数とは別の名前空間に置く (docs/spec/types.md の「推論」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowVarDecl {
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct Signature {
    pub ty: TypeRefId,
    /// シグネチャの型の範囲。
    pub range: TextRange,
    /// シグネチャの型の注釈。
    pub types: Arena<TypeRef>,
    pub generics: Generics,
    /// 文脈の制約。型変数は `generics` を指す。
    pub constraints: Vec<Constraint>,
}

impl Signature {
    /// 一番外側の `->` の数。
    pub fn arity(&self) -> usize {
        let mut arity = 0;
        let mut id = self.ty;
        while let TypeRefKind::Fn { ret, .. } = &self.types[id].kind {
            arity += 1;
            id = *ret;
        }
        arity
    }
}

/// 型変数と row 変数の表。関数と操作のシグネチャ、エフェクトと `data` の宣言が持つ。
#[derive(Debug, Default, Clone)]
pub struct Generics {
    type_vars: Arena<TypeVarDecl>,
    row_vars: Arena<RowVarDecl>,
    /// 名前から変数への索引。名前を引くたびに表をなめると、型引数の多い宣言で型引数の数の2乗の時間がかかる。
    /// 同じ名前が2つあれば、先に足した変数を指す。そのため、足すのは`add_type_var`と`add_row_var`だけにする。
    type_names: FxHashMap<String, TypeVarId>,
    row_names: FxHashMap<String, RowVarId>,
}

impl Generics {
    pub fn type_vars(&self) -> &Arena<TypeVarDecl> {
        &self.type_vars
    }

    pub fn row_vars(&self) -> &Arena<RowVarDecl> {
        &self.row_vars
    }

    /// 名前`name`の型変数。同じ名前の変数が2つあれば、先に足したものである。
    pub fn type_var(&self, name: &str) -> Option<TypeVarId> {
        self.type_names.get(name).copied()
    }

    /// 名前`name`のrow変数。同じ名前の変数が2つあれば、先に足したものである。
    pub fn row_var(&self, name: &str) -> Option<RowVarId> {
        self.row_names.get(name).copied()
    }

    pub fn add_type_var(&mut self, decl: TypeVarDecl) -> TypeVarId {
        let name = decl.name.clone();
        let id = self.type_vars.alloc(decl);
        self.type_names.entry(name).or_insert(id);
        id
    }

    pub fn add_row_var(&mut self, decl: RowVarDecl) -> RowVarId {
        let name = decl.name.clone();
        let id = self.row_vars.alloc(decl);
        self.row_names.entry(name).or_insert(id);
        id
    }
}

/// 本体を関数ごとに持つのは、後でクエリ化したときに関数単位で再計算できるようにするため (rust-analyzer と同じ)。
#[derive(Debug)]
pub struct Body {
    pub params: Vec<PatId>,
    pub root: ExprId,
    pub exprs: Arena<Expr>,
    pub pats: Arena<Pat>,
    pub locals: Arena<Local>,
    /// 本体の型の注釈。型変数と row 変数は、シグネチャの `Generics` を指す。シグネチャのアリーナと分けるのは、本体を
    /// 書き換えてもシグネチャが変わらないようにするため。
    pub types: Arena<TypeRef>,
    /// 本体の変換で診断を報告したか。誤りのある節などは `Missing` を残さずに捨てるので、`Missing` の有無だけでは
    /// 本体に誤りがあったかを判断できない。後の段階が診断の連鎖を止めるのに使う。
    pub has_errors: bool,
    /// handlerの節の継続のパターンが結ぶ局所変数のすべて (`as`の名前とorの選択肢の名前を含む) と、その継続の引数の数
    /// (状態なしは1、状態ありは2)。評価の手順はこれらを引数の数の分かる呼び出し先として扱い、`k v st`を1回の再開にする
    /// (docs/spec/effects.md)。translateは、この引数の数で再開を1つの`apply`にする(docs/spec/core-ir.mdの「変換の規則」)。
    pub continuations: ArenaMap<LocalId, usize>,
    /// レコードのパターンに書かなかったフィールドを受ける `Wildcard` と、そのコンストラクタとフィールドの番号。線形性の
    /// 診断が、書き手の `_` と区別してフィールドの名前で報告するため
    /// (docs/implementation/architecture.md の「`eml_hir` の内部」)。
    pub omitted_fields: ArenaMap<PatId, (ConstructorId, u32)>,
    /// `use` が残りの文を包むために組んだラムダ。型検査は、呼び出しの引数のラムダを後に回すが、これは後に回さない。
    /// 後に回すと、`use` のブロックの型の誤りが、書いていないラムダの中の誤りとして報告されるため
    /// (docs/spec/types.md の「引数のラムダを後で検査する」)。
    pub use_lambdas: FxHashSet<ExprId>,
    /// コマンドリテラルの穴を包んだ型の明示。型検査は、この `Annot` の E2001 を、書いていない型の明示としてではなく
    /// 穴の誤りとして報告する (docs/implementation/diagnostics.md の E2001)。
    pub command_holes: FxHashSet<ExprId>,
    /// コマンドリテラルの広げの穴の式から、`\{..xs}`の範囲への対応。型検査は、この式のE2001で穴を指す
    /// (docs/spec/expressions.mdの「コマンドリテラル」)。
    pub command_spreads: FxHashMap<ExprId, TextRange>,
    /// 関数の形の `let` が定義するローカル関数の、名前の局所変数からラムダへの対応。呼び出しの引数の数を、名前だけから
    /// 引くために使う (docs/spec/expressions.md の「ローカル関数」)。
    pub local_functions: ArenaMap<LocalId, ExprId>,
    /// `local_functions` の逆で、ラムダからそれを定義する名前への対応。ラムダの本体が自分を参照するかを調べるために使う。
    pub defining: ArenaMap<ExprId, LocalId>,
    /// `Stmt::Functions` ごとの組。局所変数の番号の順 (外側の組が、本体に入れ子の組より先) に並ぶ。
    /// 相互再帰の組の捕まえる変数は、メンバーの間で共有する (docs/spec/core-ir.md の「ローカル関数の持ち上げ」)。
    pub local_groups: Vec<LocalGroup>,
    /// 組の関数の局所変数から、その組の`local_groups`の中の番号と、組の中の番号。組を引くたびに組をすべて回ると、
    /// ローカル関数の数の2乗になるので、本体を下ろすときに1度だけ作る。
    pub(crate) group_members: ArenaMap<LocalId, GroupMember>,
    /// 下ろした`fn`の節。型検査が、本体の型の誤りを隠れた`k`の引数の誤りではなく「`fn`の節の本体」の誤りとして
    /// 報告するために使う(docs/spec/expressions.mdの「handler」)。`k`の順に並ぶ。
    pub fn_clauses: Vec<FnClause>,
    /// `var` の変数。地点の順 (合成のエフェクトの番号の順) に並ぶ。
    pub vars: Arena<Var>,
}

/// `var x = e` の変数。局所変数ではないので、閉包は捕まえない。閉包は `effect` のラベルを通して変数に届く
/// (docs/spec/expressions.md の「`var`」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Var {
    pub name: String,
    pub ty: Option<TypeRefId>,
    pub effect: EffectId,
    /// `var` の文の範囲。
    pub range: TextRange,
}

/// 添字 `e[i]` の左側。`var` の名前そのものなら `Var` で、それ以外の式は `Expr` である。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexBase {
    Var(VarId),
    Expr(ExprId),
}

/// `ctl` の節の形に下ろした `fn` の節の記録。`k` は隠れた継続 `$k`、`body` は書いた本体の式 (下ろした節の本体のブロックの
/// `let` の右辺)、`range` は節の範囲である。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FnClause {
    pub k: LocalId,
    pub body: ExprId,
    pub range: TextRange,
}

impl Body {
    /// `k`を継続に持つ`fn`の節。
    pub fn fn_clause(&self, k: LocalId) -> Option<&FnClause> {
        let index = self
            .fn_clauses
            .binary_search_by_key(&k, |clause| clause.k)
            .ok()?;
        Some(&self.fn_clauses[index])
    }

    /// 式の直接の子を、ソースの順に `f` に渡す。子を辿る規則はここだけに置く。
    pub fn walk_child_exprs(&self, id: ExprId, mut f: impl FnMut(ExprId)) {
        match &self.exprs[id].kind {
            ExprKind::Missing | ExprKind::Literal(_) | ExprKind::Path(_) | ExprKind::VarGet(_) => {}
            ExprKind::Call { callee, args, .. } => {
                f(*callee);
                for &arg in args {
                    f(arg);
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                f(*condition);
                f(*then_branch);
                if let Some(else_branch) = else_branch {
                    f(*else_branch);
                }
            }
            ExprKind::Block { stmts, tail, .. } => {
                for stmt in stmts {
                    match stmt {
                        Stmt::Let { init, .. } => f(*init),
                        Stmt::Functions(functions) => {
                            for function in functions {
                                f(function.lambda);
                            }
                        }
                        Stmt::Expr(expr) => f(*expr),
                    }
                }
                if let Some(tail) = tail {
                    f(*tail);
                }
            }
            ExprKind::Annot { expr, .. } => f(*expr),
            ExprKind::Lambda(Closure { params: _, body }) => f(*body),
            ExprKind::Handle {
                body,
                init,
                effect: _,
                clauses,
                ret,
            } => {
                if let Some(init) = init {
                    f(*init);
                }
                f(body.body);
                for clause in clauses {
                    f(clause.closure.body);
                }
                f(ret.closure.body);
            }
            ExprKind::Match {
                scrutinee, arms, ..
            } => {
                f(*scrutinee);
                for arm in arms {
                    if let Some(guard) = arm.guard {
                        f(guard);
                    }
                    f(arm.body);
                }
            }
            ExprKind::Tuple(elements) | ExprKind::List(elements) => {
                for &element in elements {
                    f(element);
                }
            }
            ExprKind::Record { fields, .. } => {
                for &(_, value) in fields {
                    f(value);
                }
            }
            ExprKind::Update { base, fields } => {
                f(*base);
                for &(_, value) in fields {
                    f(value);
                }
            }
            ExprKind::Field { base, .. } => f(*base),
            ExprKind::Interpolation(segments) => {
                segments.iter().filter_map(Segment::hole).for_each(f);
            }
            ExprKind::Drop(value) => f(*value),
            // `last` は `body` の中にあるので、ここでは辿らない
            ExprKind::Var { init, body, .. } => {
                f(*init);
                f(*body);
            }
            ExprKind::Assign { value, .. } => f(*value),
            ExprKind::IndexAssign { index, value, .. } => {
                f(*index);
                f(*value);
            }
            ExprKind::Index { base, index } => {
                if let IndexBase::Expr(base) = base {
                    f(*base);
                }
                f(*index);
            }
        }
    }

    /// パターンが束縛する局所変数。型を明示したパターンは内側を見る。`as`パターンは中のパターンの変数の後に名前を
    /// 置く。この順は下ろしが`LocalId`を作る順と同じである。orパターンは最初の選択肢だけを見る。どの選択肢も同じ
    /// 局所変数を結ぶからである。
    pub fn pat_bindings(&self, pat: PatId) -> Vec<LocalId> {
        let mut out = Vec::new();
        self.collect_bindings(pat, &mut out);
        out
    }

    fn collect_bindings(&self, pat: PatId, out: &mut Vec<LocalId>) {
        match &self.pats[pat].kind {
            PatKind::Bind(local) => out.push(*local),
            PatKind::Annot { pat, .. } => self.collect_bindings(*pat, out),
            PatKind::As { pat, local } => {
                self.collect_bindings(*pat, out);
                out.push(*local);
            }
            PatKind::Or(alternatives) => self.collect_bindings(alternatives[0], out),
            PatKind::Con { args, .. } | PatKind::Tuple(args) => {
                for &arg in args {
                    self.collect_bindings(arg, out);
                }
            }
            PatKind::Missing | PatKind::Wildcard | PatKind::Unit | PatKind::Literal(_) => {}
        }
    }

    pub fn group_of(&self, local: LocalId) -> Option<&LocalGroup> {
        let member = self.group_member(local)?;
        Some(&self.local_groups[member.group as usize])
    }

    /// `local`が組の関数なら、その組と組の中の位置。
    pub fn group_member(&self, local: LocalId) -> Option<GroupMember> {
        self.group_members.get(local).copied()
    }

    /// closure の本体で参照する局所変数のうち、本体の中でも引数でも束縛していないもの。`LocalId` の順に並べる。
    pub fn closure_captures(&self, closure: &Closure) -> Vec<LocalId> {
        self.captures(closure.body, &closure.params, |_| Vec::new())
    }

    /// `var`の範囲か腕のガード`scope`が捕まえる局所変数。Core IRは範囲をhandleの本体と同じく関数に持ち上げる
    /// (docs/spec/core-ir.mdの「`var`の変換」)。ガードでは、腕のパターンの変数も捕まえたものに入る。
    pub fn scope_captures(&self, scope: ExprId) -> Vec<LocalId> {
        self.captures(scope, &[], |_| Vec::new())
    }

    /// `scope_captures`に、範囲の中の式ごとに`dropped`が返す変数も、その式が参照するものとして足す。
    pub fn scope_captures_and(
        &self,
        scope: ExprId,
        dropped: impl Fn(ExprId) -> Vec<LocalId>,
    ) -> Vec<LocalId> {
        self.captures(scope, &[], dropped)
    }

    /// `root` の中で参照する局所変数のうち、`root` の中でも `bound` でも束縛していないもの。`LocalId` の順に並べる。
    /// ラムダと handle の本体と節は、捕まえた変数を先頭の引数に持つ関数に持ち上げるので (docs/spec/core-ir.md)、
    /// 入れ子のラムダや節が捕まえる変数は外側も捕まえる。式の木は作業リストでたどる。
    fn captures(
        &self,
        root: ExprId,
        bound: &[PatId],
        dropped: impl Fn(ExprId) -> Vec<LocalId>,
    ) -> Vec<LocalId> {
        let mut used = BTreeSet::new();
        let mut bound: FxHashSet<LocalId> = bound
            .iter()
            .flat_map(|&pat| self.pat_bindings(pat))
            .collect();
        let mut work = vec![root];
        while let Some(id) = work.pop() {
            used.extend(dropped(id));
            match &self.exprs[id].kind {
                ExprKind::Path(Res::Local(local)) => {
                    used.insert(*local);
                }
                ExprKind::Lambda(Closure { params, body: _ }) => {
                    for &param in params {
                        bound.extend(self.pat_bindings(param));
                    }
                }
                ExprKind::Block { stmts, .. } => {
                    for stmt in stmts {
                        match stmt {
                            Stmt::Let { pat, .. } => bound.extend(self.pat_bindings(*pat)),
                            Stmt::Functions(functions) => {
                                for function in functions {
                                    bound.extend(self.pat_bindings(function.pat));
                                }
                            }
                            Stmt::Expr(_) => {}
                        }
                    }
                }
                ExprKind::Handle {
                    body: _,
                    init: _,
                    effect: _,
                    clauses,
                    ret,
                } => {
                    for clause in clauses {
                        for &pat in &clause.closure.params {
                            bound.extend(self.pat_bindings(pat));
                        }
                    }
                    for &pat in &ret.closure.params {
                        bound.extend(self.pat_bindings(pat));
                    }
                }
                ExprKind::Match { arms, .. } => {
                    for arm in arms {
                        bound.extend(self.pat_bindings(arm.pat));
                    }
                }
                _ => {}
            }
            self.walk_child_exprs(id, |child| work.push(child));
        }
        used.into_iter()
            .filter(|local| !bound.contains(local))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub kind: ExprKind,
    pub range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    /// 構文エラーや未対応の構文、未定義の名前の跡。診断は報告済みなので、後の段階は何も言わない。
    Missing,
    Literal(Literal),
    Path(Res),
    /// `(f a) b` は、引数を並べた1つの呼び出しにしてある。
    Call {
        callee: ExprId,
        args: Vec<ExprId>,
    },
    /// `else` を省略したら `None`。型検査が「`else` のない `if`」として診断できるように、`()` を補わずに残す。
    If {
        condition: ExprId,
        then_branch: ExprId,
        else_branch: Option<ExprId>,
    },
    /// 最後の文が `let` なら `tail` は `None` で、値は `()` である (docs/spec/expressions.md)。
    Block {
        stmts: Vec<Stmt>,
        tail: Option<ExprId>,
        /// 最後の文の開始位置。消費漏れの fix が、この前に `drop x` の行を入れる
        /// (docs/implementation/diagnostics.md の「線形性の診断」)。`let … in` から作ったブロックは `None` である。
        last_start: Option<TextSize>,
    },
    Annot {
        expr: ExprId,
        ty: TypeRefId,
    },
    /// 引数のスコープは本体だけである (docs/spec/expressions.md の「ラムダ」)。
    Lambda(Closure),
    /// `effect` は節から決めたエフェクトで、決められなかったら `None` である。HIR が診断を報告済みなので、型検査は
    /// 連鎖する診断を出さない。誤った節 (引数の個数の誤り、重複、別のエフェクトの節) は `clauses` に入れない。
    Handle {
        /// 引数のない closure。Core IR では `()` を受ける関数になる。
        body: Closure,
        /// `from` の初期値。状態のない handler は `None` で、型検査が `from ()` と区別する (docs/spec/effects.md)。
        init: Option<ExprId>,
        effect: Option<EffectId>,
        clauses: Vec<OpClause>,
        ret: ReturnClause,
    },
    /// 枝のパターンが束縛する変数は、その枝のガードと本体だけで見える (docs/spec/expressions.mdの「`match`」)。
    /// 等式が2つ以上ある関数の本体は、引数のタプル (引数が1つならその変数、0個なら `()`) に対する `Equations` の
    /// `match` である (docs/spec/declarations.md)。
    Match {
        scrutinee: ExprId,
        arms: Vec<MatchArm>,
        source: MatchSource,
    },
    /// 要素は2つ以上である。タプルの型への変換は型検査で行う
    /// (docs/implementation/architecture.md の「`eml_hir` の内部」)。
    Tuple(Vec<ExprId>),
    /// リストのリテラル。`[]` は要素のない `List` である。パターンと違い `::` に組まないのは、要素が多くても後の
    /// 段階の再帰を深くしないため (docs/spec/grammar.md の「文法上の補足」)。
    List(Vec<ExprId>),
    /// フィールドが1つ以上のレコードを作る式。並びはソースの順で、`u32` は宣言の中のフィールドの番号である。ソースの順で
    /// 持つのは、フィールドの式を書いた順に評価するため。フィールドが0個の `A {}` は、コンストラクタの参照 `Path` にする
    /// (docs/spec/expressions.md の「レコード」)。
    Record {
        ctor: ConstructorId,
        fields: Vec<(u32, ExprId)>,
    },
    /// 更新 `{ e | f = v }`。並びはソースの順で、フィールドの式を書いた順に評価するためである。フィールドは名前のまま
    /// 持ち、型検査が `base` の型から引く。HIR が検査するのは重複 (E1045) だけである
    /// (docs/spec/expressions.md の「レコード」)。
    Update {
        base: ExprId,
        fields: Vec<(FieldName, ExprId)>,
    },
    /// 射影 `e.name` と `e.0`。フィールドは型検査が `base` の型から引く。セクション `(.f)` は、隠れた引数に対する
    /// この射影を本体に持つラムダである。
    Field {
        base: ExprId,
        field: FieldUse,
    },
    /// 穴のある文字列。穴は1つ以上ある。`++` の呼び出しにまで脱糖しないのは、連結を translate がまとめて組むため
    /// (docs/spec/expressions.md の「補間」)。
    Interpolation(Vec<Segment>),
    Drop(ExprId),
    /// `var x = e` と、同じブロックの後ろの文。`body` は残りの文と最後の式の `Block` で、値は `body` の値である。
    /// `last` は元のブロックの最後の式で、同じブロックのどの `var` も同じ式を指す。ブロックが文で終われば `None` である
    /// (docs/spec/expressions.md の「`var`」)。
    Var {
        var: VarId,
        init: ExprId,
        body: ExprId,
        last: Option<ExprId>,
    },
    /// `var` の名前の参照。
    VarGet(VarId),
    /// `x <- e`。
    Assign {
        var: VarId,
        value: ExprId,
    },
    /// `x[i] <- e`。
    IndexAssign {
        var: VarId,
        index: ExprId,
        value: ExprId,
    },
    /// `e[i]`。
    Index {
        base: IndexBase,
        index: ExprId,
    },
}

/// 補間の部分。`Hole` は HIR が組んだ `display e` の呼び出しである
/// (docs/spec/expressions.md の「補間」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    Text(String),
    Hole(ExprId),
}

impl Segment {
    pub fn hole(&self) -> Option<ExprId> {
        match self {
            Segment::Text(_) => None,
            Segment::Hole(hole) => Some(*hole),
        }
    }
}

/// `match` の由来。等式から作った `match` は、網羅性の検査が `match` 式ではなく等式として報告する
/// (docs/implementation/diagnostics.md の「網羅性の診断」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchSource {
    Expr,
    Equations,
}

/// `match`の腕。`guard`は`if`の後の式で、腕のパターンの名前を見る (docs/spec/expressions.mdの「ガード」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchArm {
    pub pat: PatId,
    pub guard: Option<ExprId>,
    pub body: ExprId,
}

/// ラムダ、handle の本体、操作の節、`return` の節の共通の形。Core IR では、捕まえた変数を先頭の引数に持つ関数に
/// 持ち上げる (docs/spec/core-ir.md)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closure {
    pub params: Vec<PatId>,
    pub body: ExprId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpClause {
    pub op: OperationId,
    /// 操作の引数、`k` (`resumes` のとき) の順。
    pub closure: Closure,
    /// 操作の引数の数。
    pub arity: usize,
    /// `k` を受けるか。`never` の操作の節は受けない (docs/spec/expressions.md の「handler」)。
    pub resumes: bool,
    pub range: TextRange,
}

impl OpClause {
    pub fn args(&self) -> &[PatId] {
        &self.closure.params[..self.arity]
    }

    pub fn k(&self) -> Option<PatId> {
        self.resumes.then(|| self.closure.params[self.arity])
    }

    /// 状態のある handler の節の、最後の引数。
    pub fn state(&self) -> Option<PatId> {
        self.closure
            .params
            .get(self.arity + usize::from(self.resumes))
            .copied()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReturnClause {
    /// 本体の値と、状態のある handler では状態の順。
    pub closure: Closure,
    pub source: ClauseSource,
    pub range: TextRange,
}

impl ReturnClause {
    pub fn value(&self) -> PatId {
        self.closure.params[0]
    }

    /// 状態のある handler の `return` の節の、2つ目の引数。
    pub fn state(&self) -> Option<PatId> {
        self.closure.params.get(1).copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClauseSource {
    Written,
    /// HIR が合成した節。`range` は handle のキーワードを指す。
    Omitted,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Literal {
    Int(i64),
    /// 値をビット列で持ち、`Eq` を導出できるようにする。`0.0` と `-0.0` は別のリテラルである。
    Float(FloatBits),
    Byte(u8),
    Char(char),
    String(String),
    Unit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Res {
    Local(LocalId),
    Item(ValueItem),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Let {
        pat: PatId,
        ty: Option<TypeRefId>,
        init: ExprId,
    },
    /// 関数の形の `let`。名前は自分の本体と以降の文で見える (docs/spec/expressions.md の「ローカル関数」)。
    Functions(Vec<LocalFunction>),
    Expr(ExprId),
}

/// 組の関数の居場所。`group`は`Body::local_groups`の中の番号、`position`は`LocalGroup::members`の中の番号である。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupMember {
    pub group: u32,
    pub position: u32,
}

/// `let … and …`の組。`members`は定義の順で、`and`のない`let`は1つだけの組になる。`recursive`は、あるメンバーの
/// ラムダが組のメンバー(自分を含む)を参照するときに真になる。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalGroup {
    pub members: Vec<LocalId>,
    pub recursive: bool,
}

/// ローカル関数。`pat` は名前を束縛する `PatKind::Bind`、`lambda` は引数と本体を持つ `ExprKind::Lambda` である。
/// ラムダを式として持つのは、型検査と線形性の検査がラムダに使う規則をそのまま使うためである。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalFunction {
    pub pat: PatId,
    pub lambda: ExprId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pat {
    pub kind: PatKind,
    pub range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatKind {
    Missing,
    Bind(LocalId),
    Wildcard,
    Unit,
    /// 型を明示したパターン`(p : T)`。
    Annot {
        pat: PatId,
        ty: TypeRefId,
    },
    /// `p as x`。`local`は`pat`と同じ値を受ける (docs/spec/expressions.mdの「orパターンと`as`パターン」)。
    As {
        pat: PatId,
        local: LocalId,
    },
    /// orパターン`p1 | p2 | …`。選択肢は2つ以上で、どの選択肢も同じ`LocalId`を結ぶ
    /// (docs/spec/expressions.mdの「orパターンと`as`パターン」)。
    Or(Vec<PatId>),
    /// 前置と中置のコンストラクタのパターン。引数の個数はフィールドの数と一致する。違えば E1016 を報告して `Missing`
    /// にする。
    Con {
        ctor: ConstructorId,
        args: Vec<PatId>,
    },
    /// 要素は2つ以上である。
    Tuple(Vec<PatId>),
    /// `Int` (負の数を含む) と `String` のリテラル。`()` は `Unit` である。
    Literal(Literal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    pub name: String,
    pub range: TextRange,
}

impl Local {
    /// 脱糖が作った引数か。名前が `$` で始まり、ソースには現れない。
    pub fn is_hidden(&self) -> bool {
        self.name.starts_with('$')
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeRef {
    pub kind: TypeRefKind,
    pub range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeRefKind {
    Error,
    /// 型の型引数と row の型引数を、それぞれの種類の中の順で分けて持つ。個数と種類は宣言と一致する。個数が違えば E1015、
    /// 種類が違えば E1048 を報告して `Error` にする。
    Con(TypeDefId, Vec<TypeRefId>, Vec<RowRef>),
    Var(TypeVarId),
    /// フィールドの型の中の、隠した領域。属する`TypeDef`の`hidden`の番号である。
    Hidden(u32),
    Fn {
        param: TypeRefId,
        /// 一番外側の矢印に `once` を書いたか (docs/spec/types.md の「1回だけ呼べる関数の型」)。
        once: bool,
        row: RowRef,
        ret: TypeRefId,
    },
    /// 要素は2つ以上である。タプルの型への変換は型検査で行う
    /// (docs/implementation/architecture.md の「`eml_hir` の内部」)。
    Tuple(Vec<TypeRefId>),
}

/// rowに書いたラベル。型引数の個数は宣言と一致する。違えばE1015を報告して、rowを`RowRef::Error`にする。
/// 型検査は書いた並びごとに集合を1回だけ作るので、並びは`Arc`で持ち、写したrowも同じ並びを指す
/// (docs/implementation/architecture.mdの「`eml_hir` の内部」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenLabels {
    pub effects: Arc<[EffectId]>,
    /// `effects`のうち型引数を持つもの。写したシグネチャの型引数だけをたどる段が、広いrowのほかのラベルを読まないために持つ。
    pub with_args: Arc<[EffectId]>,
    /// 全ラベルの型引数を、書いた順に1列に並べる。
    pub args: Vec<TypeRefId>,
}

impl WrittenLabels {
    /// 書いた順のラベルと、その型引数。
    pub fn iter<'a>(
        &'a self,
        program: &'a Program,
    ) -> impl Iterator<Item = (EffectId, &'a [TypeRefId])> {
        let mut args = &self.args[..];
        self.effects.iter().map(move |&effect| {
            let arity = program[effect].generics.type_vars().len();
            let (own, rest) = args.split_at(arity);
            args = rest;
            (effect, own)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowRef {
    /// 省略した row。空の row `<>` である (docs/spec/types.md の「関数型」)。
    Omitted,
    Closed {
        labels: WrittenLabels,
        range: TextRange,
    },
    /// `<e>` と `<IO | e>`。
    Open {
        labels: WrittenLabels,
        tail: RowVarId,
        range: TextRange,
    },
    /// 未定義のエフェクトか、解決できない row 変数の跡。型検査はどのエフェクトも受け入れ、診断を連鎖させない。
    Error,
}
