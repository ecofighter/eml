use crate::MaskItem;
use crate::context::Context;
use crate::data::DataKind;
use crate::effects::{EffectRow, EffectSet};
use crate::kind::problem::{Bounds, Instance, KindProblem, OwnVars};
use crate::kind::{Bound, Carry, KindVar, Provenance};
use crate::store::{EffectLabel, Lin, RowTail, RowType, TypeId, TypeKind, TypeStore};
use crate::ty::{Linearity, Multiplicity};
use eml_extern::ExternType;
use eml_hir::{EffectId, ItemMap, LangItems, OperationId, TypeDef, TypeDefId};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::sync::Arc;

mod agree;
mod ambient;
mod export;
mod flow;
mod kinds;
mod level;
mod permit;
mod regions;
mod row;
#[cfg(test)]
mod tests;
mod unify;
mod yields;

pub(crate) use agree::Use;
pub(crate) use ambient::MaskTable;
pub(crate) use export::{ExportMemo, Exporter, VarNames};
use flow::Inclusions;
pub(crate) use flow::LateFailure;
use level::EffectLevel;
#[cfg(test)]
use level::Member;
#[cfg(test)]
use level::OPEN;
use level::Suspect;
pub(crate) use level::{Binding, Escape};
use permit::Permits;
pub(crate) use permit::Refusal;
use regions::Regions;
pub(crate) use row::Token;
use unify::Classes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Ty(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TyVar(u32);

/// シグネチャの型変数。本体の中では固定された型として扱う (docs/spec/types.md の「推論」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct RigidVar(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct RowVar(u32);

/// 関数型の矢印の線形性 `m`。多重度 (`Multiplicity`) と取り違えないよう、名前に矢印を入れる。内部では最初から Kind 変数を扱う
/// (docs/spec/types.md)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArrowLin {
    Known(Linearity),
    Var(KindVar),
}

/// row の末尾。`Error` は未定義のエフェクトか解決できない row 変数の跡で、型の `Error` と同じく、どのエフェクトも
/// 受け入れて束縛されない (docs/spec/types.md の「エラーの扱い」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Tail {
    Closed,
    Var(RowVar),
    Error,
}

/// row のラベル。エフェクトとその型引数である (docs/spec/types.md の「関数型」)。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Label {
    pub effect: EffectId,
    pub args: Vec<Ty>,
}

#[cfg(test)]
impl Label {
    /// 型引数のないラベル。表の単体テストで row を組み立てるために使う。
    pub fn plain(effect: EffectId) -> Label {
        Label {
            effect,
            args: Vec::new(),
        }
    }
}

/// エフェクトの row。
pub(crate) type Row = EffectRow<Ty, Tail>;

/// 末尾のないラベルの集まり。
pub(crate) type Labels = EffectRow<Ty, ()>;

impl Row {
    /// ラベルのないrow。
    pub fn end(tail: Tail) -> Row {
        EffectRow::new(EffectSet::default(), Arc::default(), tail)
    }

    pub fn pure() -> Row {
        Row::end(Tail::Closed)
    }

    pub fn error() -> Row {
        Row::end(Tail::Error)
    }
}

#[derive(Debug, Clone)]
pub(crate) enum TyShape {
    /// 型の型引数と row の型引数を、それぞれの種類の中の順で分けて持つ (docs/spec/types.md の「row の型引数」)。
    Con(TypeDefId, Vec<Ty>, Vec<Row>),
    Tuple(Vec<Ty>),
    Fn {
        param: Ty,
        lin: ArrowLin,
        row: Row,
        ret: Ty,
    },
    Var(TyVar),
    Rigid(RigidVar),
    Error,
}

/// 型の直接の子。
#[derive(Debug, Clone, Copy)]
pub(crate) enum Child<'a> {
    Ty(Ty),
    Row(&'a Row),
}

impl TyShape {
    /// 直接の子を、引数、row、戻り値の順に `f` に渡す。型構成子では、型の型引数の後に row の型引数を渡す。
    /// 型の木をたどる処理はすべてここを通す。欄を足したときに直し忘れないよう、`..` を使わずにすべての欄を
    /// 名前で受ける。矢印の線形性は Kind なので子に含めない。
    pub fn for_each_child<'a>(&'a self, mut f: impl FnMut(Child<'a>)) {
        match self {
            TyShape::Con(_, args, rows) => {
                args.iter().for_each(|&arg| f(Child::Ty(arg)));
                rows.iter().for_each(|row| f(Child::Row(row)));
            }
            TyShape::Tuple(elements) => elements.iter().for_each(|element| f(Child::Ty(*element))),
            TyShape::Fn {
                param,
                lin: _,
                row,
                ret,
            } => {
                f(Child::Ty(*param));
                f(Child::Row(row));
                f(Child::Ty(*ret));
            }
            TyShape::Var(_) | TyShape::Rigid(_) | TyShape::Error => {}
        }
    }

    /// `for_each_child`と同じ順に子を`f`に渡し、`f`が`Break`を返した所で止まる。子の列を写さずに、途中で抜ける
    /// 歩き(束ね手の探索)が使う。
    pub fn try_for_each_child<'a, B>(
        &'a self,
        mut f: impl FnMut(Child<'a>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        match self {
            TyShape::Con(_, args, rows) => {
                for &arg in args {
                    f(Child::Ty(arg))?;
                }
                for row in rows {
                    f(Child::Row(row))?;
                }
            }
            TyShape::Tuple(elements) => {
                for &element in elements {
                    f(Child::Ty(element))?;
                }
            }
            TyShape::Fn {
                param,
                lin: _,
                row,
                ret,
            } => {
                f(Child::Ty(*param))?;
                f(Child::Row(row))?;
                f(Child::Ty(*ret))?;
            }
            TyShape::Var(_) | TyShape::Rigid(_) | TyShape::Error => {}
        }
        ControlFlow::Continue(())
    }

    /// `index`番目の直接の子。順は`for_each_child`と同じである。束縛の走査は、子の列を写さずに番号で進む。
    pub fn child(&self, index: usize) -> Option<Child<'_>> {
        match self {
            TyShape::Con(_, args, rows) => match args.get(index) {
                Some(&arg) => Some(Child::Ty(arg)),
                None => rows.get(index - args.len()).map(Child::Row),
            },
            TyShape::Tuple(elements) => elements.get(index).map(|&element| Child::Ty(element)),
            TyShape::Fn {
                param,
                lin: _,
                row,
                ret,
            } => match index {
                0 => Some(Child::Ty(*param)),
                1 => Some(Child::Row(row)),
                2 => Some(Child::Ty(*ret)),
                _ => None,
            },
            TyShape::Var(_) | TyShape::Rigid(_) | TyShape::Error => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UnifyError {
    Mismatch,
    Occurs,
    /// 呼び出しのrowが限りなく育つ。育つたびに足すエフェクトを持つ。
    Grows(EffectSet),
    /// 閉じた row に含まれないエフェクト。
    MissingEffects(EffectSet),
    /// 呼び出し先の row の末尾にある、シグネチャの row 変数が、今の row に含まれない。
    MissingRowVar(String),
    /// 同じエフェクトのラベルの型引数が一致しない。`left` は単一化の左辺の row のラベルである。
    EffectArgs {
        left: Label,
        right: Label,
    },
}

struct TyVarInfo {
    binding: Option<Ty>,
    /// 変数を表す節点。閉路のパスが、窓の型変数からグラフを歩き始めるために使う(`level.rs`)。
    node: Ty,
    /// `resolve`が縮めた道の終わり。束縛の鎖の先の代表で、`binding`は書き換えない。`resolve`は`&self`で読むので、
    /// 内側から書き換える。
    skip: Cell<Option<Ty>>,
    /// 範囲の深さ。作ったときの`Table::level`で、束縛の走査が下げる (docs/spec/types.mdの「範囲の外へ出る閉包」)。
    /// 束縛の走査は`&self`で型をたどるので、内側から書き換える。
    level: Cell<u32>,
    /// 型変数の Kind `Type<μ>` の `μ`。
    linearity: KindVar,
}

struct RowVarInfo {
    binding: Option<Row>,
    /// 束縛を、前に読んだときに届いた末尾まで解決したrow。`TyVarInfo::skip`と同じく、`binding`は書き換えない。
    end: RefCell<Option<Row>>,
    /// この変数で終わる書いたrowが、書いたもののほかに持つ許し (`permit.rs`)。束縛とは別で、束縛した変数も持つ。
    permits: Labels,
    /// この変数の許しが流れる関係の向き。
    flows: Vec<u32>,
    /// 呼び出し先の末尾がこの変数で、束縛を待つ包含 (`flow.rs`)。
    waiting: Vec<u32>,
    /// `TyVarInfo::level`と同じ。rigidな変数では、節の操作のrow変数なら節の中の深さで、変わらない。
    level: Cell<u32>,
    /// 束縛した後にこの変数を見た、一番浅い範囲の深さ。許しは束縛の後にも入る (`permit.rs`)。
    seen: Cell<u32>,
    /// row 変数の Kind `Row<σ>` の `σ`。
    multiplicity: KindVar,
    /// シグネチャの row 変数なら、その名前。本体の中では束縛できない (docs/spec/types.md の「推論」)。
    rigid: Option<String>,
}

struct RigidInfo {
    name: String,
    /// 範囲の深さ。シグネチャの変数は0で、領域の定数と節の操作の型変数はその範囲の中の深さである。
    level: u32,
    /// 型変数の Kind `Type<μ>` の `μ`。
    linearity: KindVar,
    /// handler の節で、操作ごとに量化した型変数を具体化した変数なら、書き出す `OpVar` の Kind。操作の引数の型に現れれば
    /// `Unr`、結果の型にだけ現れれば `Poly` である
    /// (docs/spec/types.md の「`Flexible` と `OpVar` の Kind」)。
    operation: Option<Lin>,
    /// `run_heap`の適用の地点の領域の定数か。書き出しで`Unit`に消す (docs/spec/types.mdの「`run_heap`の適用」)。
    region: bool,
}

/// 表をたどる処理が訪れた代表の印。呼び出しごとに表の大きさの配列を作ると、呼び出しが多いときに2乗の時間になる。
/// そこで配列を使い回し、`stamp` が今の世代と等しい節点を訪れたとみなす。
#[derive(Default)]
struct Marks {
    stamp: Vec<u32>,
    generation: u32,
    /// 印を使う処理の途中か。途中で別の処理を始めると世代が進み、外側の処理が訪れた節点をもう一度たどる。そうなると
    /// 型の深さの指数の時間になるので、debug ビルドでは入れ子の開始を止める。
    walking: bool,
}

/// 印を使う処理が続いている間だけ持つ。手放すと処理の終わりを記録する。
struct Walk<'t> {
    marks: &'t RefCell<Marks>,
}

impl Drop for Walk<'_> {
    fn drop(&mut self) {
        self.marks.borrow_mut().walking = false;
    }
}

pub(crate) struct Table<'c> {
    /// プログラム全体の情報。表ごとに作り直さず借りる。
    pub(crate) context: &'c Context,
    shapes: Vec<TyShape>,
    ty_vars: Vec<TyVarInfo>,
    row_vars: Vec<RowVarInfo>,
    rigids: Vec<RigidInfo>,
    /// 線形性の束の制約。段1は集めるだけで、解くのは段2である (docs/implementation/architecture.md の「`eml_types` の内部」)。
    linearity: Bounds<Linearity>,
    kind_origin: Provenance,
    multiplicity: Bounds<Multiplicity>,
    pub int: Ty,
    pub float: Ty,
    pub char: Ty,
    pub byte: Ty,
    pub string: Ty,
    pub bool: Ty,
    pub unit: Ty,
    pub error: Ty,
    pub lang: LangItems,
    /// 持ち越しの制約 (docs/spec/types.md の「推論」)。
    carries: Vec<Carry>,
    /// `occurs` などは `&self` で子をたどるので、印は内側から書き換える。
    marks: RefCell<Marks>,
    /// 今の範囲の深さ。本体の外側は0で、範囲に入るたびに1つ深くなる。包含とクラスの制約を解く間は`u32::MAX`である
    /// (docs/spec/types.mdの「範囲の外へ出る閉包」)。
    pub level: u32,
    /// エフェクトの深さ。`var`の地点のエフェクトはその範囲の中の深さを持ち、ほかは束縛の走査が初めて重みを読んだ
    /// ときに`Weighed`になる。走査は`&self`で読むので、内側から書き換える(`level.rs`)。
    effect_levels: RefCell<FxHashMap<EffectId, EffectLevel>>,
    /// 複合の型の節点ごとの、下の深さの上限(`level.rs`)。`Ty`で引き、まだ歩いていない節点は`UNKNOWN`である。
    caps: Vec<u64>,
    /// 束縛の走査が見つけた脱出。本体の検査の後で`finish_body`が診断にする。
    escapes: Vec<Escape>,
    /// `escapes`を報告のために取り出したか。後は何も束縛できない。
    escapes_taken: bool,
    /// 公開の呼び出しがどれか失敗したか。失敗には必ず診断が続く (`finish_body`)。
    pub failed: bool,
    /// 下に外へ出る定数があり、その脱出をもう記録した複合の節点。脱出のない本体では空である。鍵で引くだけで、回して
    /// 読まない(`level.rs`)。
    escaping: FxHashSet<Ty>,
    /// 単一化が結んだ複合の型の節点の類。表の一生のあいだ持つ(`unify.rs`)。
    classes: Classes,
    /// `Error`越しに合った組。類に入れず、組のまま覚える。鍵で引くだけで、回して読まない(`unify.rs`)。
    settled: FxHashSet<(Ty, Ty)>,
    /// 頭の衝突で失敗した単一化が開いていた組と、その下で最初に入ったラベルの組。鍵で引くだけで、回して読まない
    /// (`unify.rs`)。
    clashes: FxHashMap<(Ty, Ty), Option<(Label, Label)>>,
    /// 複合の型の節点ごとのKindの上限(`kinds.rs`)。`Ty`で引き、まだ求めていない節点は`None`である。
    kind_memo: Vec<Option<Bound<Linearity>>>,
    /// 型が解けるのを待つKindの問い。型、その上限、問うた所の由来である。`solve_kinds`が問うた順に制約にする
    /// (`kinds.rs`)。
    asks: Vec<(Ty, Bound<Linearity>, Provenance)>,
    /// 本体の型が解けたか。`solve_kinds`が立て、後は型変数を束ねない。
    solved: bool,
    /// 閉路の確認がまだ済んでいない束ね(容疑者)の列。次の閉路のパスが読んで空にする(`level.rs`)。
    window: Vec<Suspect>,
    /// 束縛を書いた回数。閉路のパスで切ったときも進める。型を書き出した記録が表より古いかを見分ける(`export.rs`)。
    binds: u64,
    /// 最後のモードの書き出しが閉路に出会ったか。閉路のパスの後には起きないはずの備えで、`finish_body`と`export_body`が
    /// 読む(`export.rs`)。
    cycle_seen: Cell<bool>,
    /// 具体化が作った領域の変数 (`regions.rs`)。
    regions: Regions,
    /// 呼び出しの包含と、もう一度見るものの列 (`flow.rs`)。
    inclusions: Inclusions,
    /// 許しの関係 (`permit.rs`)。
    permits: Permits,
    /// 等しくなければならない矢印の線形性の組。Kindの制約を解いた後で比べる (`agree.rs`)。
    pub arrows: Vec<(ArrowLin, ArrowLin)>,
    /// 本体の読みが使った所に、成り立つと確かめられなかったものがあるか。
    pub unverified: bool,
    /// 型かrowを合わせる公開の呼び出しの数。本体の読みが持つ一覧と比べる (`start_solving`)。
    pub asked: usize,
    /// 空の領域。使うまで作らない (`regions.rs`)。
    empty_region: Option<Ty>,
}

impl<'c> Table<'c> {
    /// これから作る Kind の制約の由来を設定し、前の由来を返す。呼び出し側は、制約を作る処理の後で前の由来に戻す。
    pub fn set_kind_origin(&mut self, origin: Provenance) -> Provenance {
        std::mem::replace(&mut self.kind_origin, origin)
    }

    /// extern の型を宣言した item。型を宣言したモジュールを読み込んでいなければ panic する。Prelude の型はいつもある。
    pub fn extern_type(&self, ty: ExternType) -> TypeDefId {
        self.context
            .externs
            .ty(ty)
            .unwrap_or_else(|| panic!("`{}` is not loaded", ty.row().name))
    }

    pub fn kind_origin(&self) -> Provenance {
        self.kind_origin.clone()
    }

    /// 集めた Kind の制約を取り出す。型の書き出しは SCC の解が出た後なので、表の形は残す。
    pub fn take_problem(&mut self, instances: Vec<Instance>, own: OwnVars) -> KindProblem {
        // 問いを残したまま取り出すと制約を1つ失い、線形な値を何度も使うプログラムを受理しうる
        assert!(self.asks.is_empty(), "a Kind was asked but never solved");
        KindProblem {
            lin: std::mem::take(&mut self.linearity),
            mult: std::mem::take(&mut self.multiplicity),
            carries: std::mem::take(&mut self.carries),
            instances,
            own,
        }
    }

    /// 宣言の問題のように、表をそこで捨てるときの取り出し。
    pub fn into_problem(mut self, instances: Vec<Instance>, own: OwnVars) -> KindProblem {
        self.take_problem(instances, own)
    }

    pub(crate) fn require_lin(&mut self, lower: Bound<Linearity>, upper: Bound<Linearity>) {
        self.linearity
            .require(lower, upper, self.kind_origin.clone());
    }

    fn require_mult(&mut self, lower: Bound<Multiplicity>, upper: Bound<Multiplicity>) {
        self.multiplicity
            .require(lower, upper, self.kind_origin.clone());
    }

    pub fn data_kinds(&self) -> &'c Arc<ItemMap<TypeDef, DataKind>> {
        &self.context.data_kinds
    }

    pub fn new(context: &'c Context) -> Table<'c> {
        let lang = context.lang;
        let mut table = Table {
            context,
            shapes: Vec::new(),
            ty_vars: Vec::new(),
            row_vars: Vec::new(),
            rigids: Vec::new(),
            linearity: Bounds::default(),
            kind_origin: Provenance::Declaration,
            multiplicity: Bounds::default(),
            int: Ty(0),
            float: Ty(0),
            char: Ty(0),
            byte: Ty(0),
            string: Ty(0),
            bool: Ty(0),
            unit: Ty(0),
            error: Ty(0),
            lang,
            carries: Vec::new(),
            marks: RefCell::default(),
            level: 0,
            effect_levels: RefCell::default(),
            caps: Vec::new(),
            escapes: Vec::new(),
            escapes_taken: false,
            failed: false,
            escaping: FxHashSet::default(),
            classes: Classes::default(),
            settled: FxHashSet::default(),
            clashes: FxHashMap::default(),
            kind_memo: Vec::new(),
            asks: Vec::new(),
            solved: false,
            window: Vec::new(),
            binds: 0,
            cycle_seen: Cell::new(false),
            regions: Regions::default(),
            inclusions: Inclusions::default(),
            permits: Permits::default(),
            arrows: Vec::new(),
            unverified: false,
            asked: 0,
            empty_region: None,
        };
        table.int = table.alloc(TyShape::Con(
            table.extern_type(ExternType::Int),
            Vec::new(),
            Vec::new(),
        ));
        table.float = table.alloc(TyShape::Con(
            table.extern_type(ExternType::Float),
            Vec::new(),
            Vec::new(),
        ));
        table.char = table.alloc(TyShape::Con(
            table.extern_type(ExternType::Char),
            Vec::new(),
            Vec::new(),
        ));
        table.byte = table.alloc(TyShape::Con(
            table.extern_type(ExternType::Byte),
            Vec::new(),
            Vec::new(),
        ));
        table.string = table.alloc(TyShape::Con(
            table.extern_type(ExternType::String),
            Vec::new(),
            Vec::new(),
        ));
        table.bool = table.alloc(TyShape::Con(lang.bool, Vec::new(), Vec::new()));
        table.unit = table.alloc(TyShape::Tuple(Vec::new()));
        table.error = table.alloc(TyShape::Error);
        table
    }

    /// 操作の多重度。操作を直接呼ぶときは、エフェクトの単位ではなくこれを見る (docs/spec/effects.md の「継続の多重度と持ち越し規則」)。
    pub fn operation_multiplicity(&self, operation: OperationId) -> Multiplicity {
        self.context.operation_multiplicities[operation]
    }

    pub fn alloc(&mut self, kind: TyShape) -> Ty {
        match &kind {
            TyShape::Fn { row, .. } => self.count_labels(row),
            TyShape::Con(_, _, rows) => rows.iter().for_each(|row| self.count_labels(row)),
            _ => {}
        }
        self.shapes.push(kind);
        Ty(self.shapes.len() as u32 - 1)
    }

    /// `Unr` の関数型。表の単体テストで型を組み立てるために使う。
    #[cfg(test)]
    pub fn function(&mut self, param: Ty, row: Row, ret: Ty) -> Ty {
        self.alloc(TyShape::Fn {
            param,
            lin: ArrowLin::Known(Linearity::Unr),
            row,
            ret,
        })
    }

    /// タプルの型 (docs/spec/records.md)。式、パターン、型の注釈のどれも同じ形を作る。
    pub fn tuple(&mut self, elements: Vec<Ty>) -> Ty {
        self.alloc(TyShape::Tuple(elements))
    }

    pub fn fresh_var(&mut self) -> Ty {
        let linearity = self.linearity.fresh();
        self.fresh_var_with(linearity)
    }

    pub fn function_with(&mut self, param: Ty, lin: ArrowLin, row: Row, ret: Ty) -> Ty {
        self.alloc(TyShape::Fn {
            param,
            lin,
            row,
            ret,
        })
    }

    pub fn fresh_lin_var(&mut self) -> KindVar {
        self.linearity.fresh()
    }

    pub fn fresh_mult_var(&mut self) -> KindVar {
        self.multiplicity.fresh()
    }

    pub fn fresh_arrow_lin(&mut self) -> ArrowLin {
        ArrowLin::Var(self.linearity.fresh())
    }

    pub fn fresh_var_with(&mut self, linearity: KindVar) -> Ty {
        self.ty_vars.push(TyVarInfo {
            binding: None,
            // 次に作る節点がこの変数を表す
            node: Ty(self.shapes.len() as u32),
            skip: Cell::new(None),
            level: Cell::new(self.level),
            linearity,
        });
        let var = TyVar(self.ty_vars.len() as u32 - 1);
        self.alloc(TyShape::Var(var))
    }

    pub fn fresh_row_var(&mut self) -> RowVar {
        let multiplicity = self.multiplicity.fresh();
        self.fresh_row_var_with(multiplicity)
    }

    pub fn fresh_row_var_with(&mut self, multiplicity: KindVar) -> RowVar {
        self.row_vars.push(RowVarInfo {
            binding: None,
            end: RefCell::default(),
            permits: Row::pure().with_tail(()),
            flows: Vec::new(),
            waiting: Vec::new(),
            level: Cell::new(self.level),
            seen: Cell::new(u32::MAX),
            multiplicity,
            rigid: None,
        });
        RowVar(self.row_vars.len() as u32 - 1)
    }

    pub fn fresh_rigid(&mut self, name: &str) -> (Ty, RigidVar) {
        let linearity = self.linearity.fresh();
        self.fresh_rigid_with(name, linearity)
    }

    /// Kind 変数 `μ` を決めて rigid 変数を作る。閉じた形を自分の本体のために具体化するときに使う。
    pub fn fresh_rigid_with(&mut self, name: &str, linearity: KindVar) -> (Ty, RigidVar) {
        self.rigids.push(RigidInfo {
            name: name.to_string(),
            level: self.level,
            linearity,
            operation: None,
            region: false,
        });
        let rigid = RigidVar(self.rigids.len() as u32 - 1);
        (self.alloc(TyShape::Rigid(rigid)), rigid)
    }

    /// `run_heap`の適用の地点の領域の定数を作る。`linearity`は、定数と単一化する具体化の変数のKind変数である。
    pub fn fresh_region_rigid(&mut self, name: &str, linearity: KindVar) -> (Ty, RigidVar) {
        self.rigids.push(RigidInfo {
            name: name.to_string(),
            level: self.level,
            linearity,
            operation: None,
            region: true,
        });
        let rigid = RigidVar(self.rigids.len() as u32 - 1);
        (self.alloc(TyShape::Rigid(rigid)), rigid)
    }

    /// 型変数のKind変数。代表が型変数でなければ`None`である。
    pub fn var_linearity(&self, ty: Ty) -> Option<KindVar> {
        match self.shapes[self.resolve(ty).0 as usize] {
            TyShape::Var(var) => Some(self.ty_vars[var.0 as usize].linearity),
            _ => None,
        }
    }

    /// 節のための具体化で、操作ごとに量化した型変数を作る。推論では `fresh_rigid_with` の変数と同じに扱う。`in_params`
    /// は、操作の引数の型に現れるかである。
    pub fn fresh_operation_rigid(
        &mut self,
        name: &str,
        linearity: KindVar,
        in_params: bool,
    ) -> (Ty, RigidVar) {
        self.rigids.push(RigidInfo {
            name: name.to_string(),
            level: self.level,
            linearity,
            operation: Some(if in_params { Lin::Unr } else { Lin::Poly }),
            region: false,
        });
        let rigid = RigidVar(self.rigids.len() as u32 - 1);
        (self.alloc(TyShape::Rigid(rigid)), rigid)
    }

    pub fn rigid_name(&self, rigid: RigidVar) -> &str {
        &self.rigids[rigid.0 as usize].name
    }

    pub fn rigid_linearity(&self, rigid: RigidVar) -> KindVar {
        self.rigids[rigid.0 as usize].linearity
    }

    pub fn fresh_rigid_row(&mut self, name: &str) -> RowVar {
        let multiplicity = self.multiplicity.fresh();
        self.fresh_rigid_row_with(name, multiplicity)
    }

    /// Kind 変数 `σ` を決めて rigid な row 変数を作る。
    pub fn fresh_rigid_row_with(&mut self, name: &str, multiplicity: KindVar) -> RowVar {
        let var = self.fresh_row_var_with(multiplicity);
        self.row_vars[var.0 as usize].rigid = Some(name.to_string());
        var
    }

    /// rigid な row 変数の名前。
    pub fn row_name(&self, var: RowVar) -> &str {
        self.row_vars[var.0 as usize]
            .rigid
            .as_deref()
            .expect("only rigid row variables have names")
    }

    pub fn is_rigid_row(&self, var: RowVar) -> bool {
        self.row_vars[var.0 as usize].rigid.is_some()
    }

    pub fn row_multiplicity_var(&self, var: RowVar) -> KindVar {
        self.row_vars[var.0 as usize].multiplicity
    }

    /// 型変数の束縛をたどった代表。同じ代表の型は同じ型である。2歩以上たどったら、道のどの変数にも代表を覚えさせる。
    /// 束縛の長い鎖を何度たどっても、鎖の長さの2乗の時間にならないようにするためである。
    pub fn resolve(&self, ty: Ty) -> Ty {
        let mut end = ty;
        let mut steps = 0;
        while let Some(next) = self.ty_link(end) {
            end = next;
            steps += 1;
        }
        if steps >= 2 {
            let mut node = ty;
            while let Some(next) = self.ty_link(node) {
                let TyShape::Var(var) = self.shapes[node.0 as usize] else {
                    unreachable!("a link starts at a variable")
                };
                self.ty_vars[var.0 as usize].skip.set(Some(end));
                node = next;
            }
        }
        end
    }

    /// 型変数の節点`ty`の次の1歩。縮めた道があればその終わりで、なければ束縛である。
    fn ty_link(&self, ty: Ty) -> Option<Ty> {
        let TyShape::Var(var) = self.shapes[ty.0 as usize] else {
            return None;
        };
        let info = &self.ty_vars[var.0 as usize];
        info.skip.get().or(info.binding)
    }

    /// 型をたどる処理のエントリで呼び、前の処理の印を無効にする。処理の中の再帰では呼ばない。返す値は処理が終わるまで
    /// 持つ。たどる間は表を変更しないので、配列はここで表の大きさまで伸ばせば足りる。
    fn start_walk(&self) -> Walk<'_> {
        let mut marks = self.marks.borrow_mut();
        debug_assert!(!marks.walking, "a marking walk started inside another");
        marks.walking = true;
        marks.generation = marks.generation.wrapping_add(1);
        if marks.generation == 0 {
            // 一巡した世代は古い印と区別できないので、印を消してからやり直す
            marks.stamp.fill(0);
            marks.generation = 1;
        }
        let len = self.shapes.len();
        marks.stamp.resize(len, 0);
        Walk { marks: &self.marks }
    }

    /// 代表 `ty` をこの処理で初めて訪れたなら、印を付けて真を返す。子をたどる間は借りない。
    fn first_visit(&self, ty: Ty) -> bool {
        let mut marks = self.marks.borrow_mut();
        debug_assert!(marks.walking, "first_visit outside a walk");
        let generation = marks.generation;
        let stamp = &mut marks.stamp[ty.0 as usize];
        let first = *stamp != generation;
        *stamp = generation;
        first
    }

    /// 延ばした束ねの容疑者がないか。ないとき、表は閉路を持たない(docs/implementation/architecture.mdの
    /// 「`eml_types`の内部」)。
    pub fn window_is_empty(&self) -> bool {
        self.window.is_empty()
    }

    /// 束縛を辿った先の形。
    pub fn shape(&self, ty: Ty) -> &TyShape {
        &self.shapes[self.resolve(ty).0 as usize]
    }
}
