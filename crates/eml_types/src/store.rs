//! 型検査が後の段階に渡す型の表。型は部分を共有するので、木ではなく同じ形を1つにまとめた表に置き、`TypeId` で指す
//! (docs/implementation/architecture.md の「`eml_types` の内部」)。

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasher, BuildHasherDefault, Hasher};
use std::sync::Arc;

use eml_extern::ExternType;
use eml_hir::{EffectId, ItemMap, NamesView, ParamSort, Program, TypeDef, TypeDefId};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use crate::data::DataKind;
use crate::effects::EffectRow;
use crate::walk::{PostOrder, Step};

/// 1つの型のテキストの文字数の上限。文字はUnicodeのスカラー値で数える。長いテキストは最初の
/// `TYPE_TEXT_LIMIT - 1`文字と`…`になる(docs/implementation/diagnostics.mdの「表示」)。
pub const TYPE_TEXT_LIMIT: usize = 1024;

/// 誤りの型と、誤りの末尾のrowの表示。
pub(crate) const ERROR_TEXT: &str = "{error}";

/// 書き出した型の矢印の線形性と、決まらなかった型変数の Kind
/// (docs/spec/types.md の「書き出す型の形」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lin {
    Unr,
    Lin,
    /// 呼び出し側が決める。instance の代入の後の型、推論の途中で書き出す型、結果の型だけに現れる `OpVar` (と、
    /// 代入でそれから作る `Flexible`)、一様な位置、entry、導出とタプルの生成器の鍵の `Flexible` に現れる。
    Poly,
    /// 宣言の Kind 変数。番号は宣言の `Shape` の番号と同じである。
    Var(u32),
}

impl Lin {
    /// 結び。`Lin` > `Poly` > `Unr` の順で、`Var` は評価した後の値だけを結ぶので受けない。宣言の順と結びの順が違うので、
    /// `Ord` は持たせない。
    pub(crate) fn join(self, other: Lin) -> Lin {
        match (self, other) {
            (Lin::Var(_), _) | (_, Lin::Var(_)) => {
                unreachable!("an unevaluated Kind variable is joined")
            }
            (Lin::Lin, _) | (_, Lin::Lin) => Lin::Lin,
            (Lin::Poly, _) | (_, Lin::Poly) => Lin::Poly,
            (Lin::Unr, Lin::Unr) => Lin::Unr,
        }
    }
}

/// 2つの線形性が食い違わないか。`Unr` と `Lin` の組だけが食い違う。`Var` は宣言の型と比べる操作の検査のために、
/// `Poly` と同じに扱う。
fn meets(a: Lin, b: Lin) -> bool {
    !matches!((a, b), (Lin::Unr, Lin::Lin) | (Lin::Lin, Lin::Unr))
}

/// `lin_compatible`が2つの矢印の下で比べる型の組。引数、結果と、2つのrowのエフェクトが等しいときの型引数である。
/// 型引数は正規順に並ぶので、エフェクトの集合が等しければ、同じ位置の型引数は同じラベルのものである。
fn arrow_pairs(
    (param, row, ret): (TypeId, &RowType, TypeId),
    (other_param, other_row, other_ret): (TypeId, &RowType, TypeId),
) -> Vec<(TypeId, TypeId)> {
    let mut pairs = vec![(param, other_param), (ret, other_ret)];
    if row.effects() == other_row.effects() {
        pairs.extend(
            row.args()
                .iter()
                .copied()
                .zip(other_row.args().iter().copied()),
        );
    }
    pairs
}

/// 型の表の ID。同じ ID は同じ型を指す。宣言に対して相対的な型 (値が `Rigid` か `Var` に依存する型) では、
/// 同じ宣言の中で比べたときにだけ成り立つ (docs/implementation/architecture.md の「`eml_types` の内部」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeId(u32);

impl TypeId {
    fn index(self) -> usize {
        self.0 as usize
    }
}

/// 外に出す型のrowのラベル。表示名は`display`が場所の表示名の表 (`NamesView`) から引く。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EffectLabel {
    pub id: EffectId,
    pub args: Vec<TypeId>,
}

impl EffectLabel {
    pub fn display<'a>(
        &'a self,
        types: &'a TypeStore,
        names: &'a dyn TypeNames,
    ) -> impl fmt::Display + 'a {
        types.shown(Root::Label(self), names, Show::Plain)
    }
}

/// 型の表に置く型の形。推論用の変数は解決済みで、解けずに残った変数は `Flexible` になる。子は表の中の型を指す。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TypeKind {
    /// 型構成子とその型引数。`Int` などの組み込みの型は引数を持たない。型の同一性は ID で決まり、表示名は `display` が
    /// 場所の表示名の表 (`NamesView`) から引く。型の型引数`args`とrowの型引数`rows`は、それぞれの種類の中の順で分けて持つ
    /// (docs/spec/types.md の「row の型引数」)。
    Con {
        id: TypeDefId,
        args: Vec<TypeId>,
        rows: Vec<RowType>,
    },
    /// タプル。`Unit` は要素のないタプルである (docs/spec/records.md の「構成」)。
    Tuple(Vec<TypeId>),
    /// 関数型。書き出す矢印は線形性 `lin` を持つ。宣言の型の中では `Lin::Var` もありうる
    /// (docs/spec/types.md の「書き出す型の形」)。
    Fn {
        param: TypeId,
        lin: Lin,
        row: RowType,
        ret: TypeId,
    },
    /// 関数のシグネチャの型変数。名前で登録するので、同じ名前の変数は同じ型になる。
    Rigid(String),
    /// handler の節で、操作ごとに量化した型変数。節は操作がどの型で呼ばれても動くので、単相化でも一様に扱う。関数の
    /// 型変数と名前が同じでも別の型である (docs/implementation/architecture.md の「`eml_types` の内部」)。
    OpVar(String, Lin),
    /// 推論で解けなかった変数。`_` と表示する。
    Flexible(Lin),
    /// 空の領域。どの`Arena`もこの領域を持たないので、セルもない。ソースには書けない
    /// (docs/spec/types.mdの「許しのラベルを決める」)。
    EmptyRegion,
    Error,
}

/// 外に出す型のrow。末尾が`None`なら閉じたrowである。
pub type RowType = EffectRow<TypeId, Option<RowTail>>;

/// rowの末尾。シグネチャのrow変数は名前を持つ。推論で解けなかったrow変数は`_`と表示する。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RowTail {
    Rigid(String),
    Flexible,
    /// 未定義のエフェクトか解決できない row 変数の跡。どのエフェクトも受け入れる。
    Error,
}

impl TypeKind {
    /// 直接の子の型を、引数、row のラベルの型引数、戻り値の順に `f` に渡す。型構成子では、型の型引数の後に row の
    /// 型引数のラベルの型引数を渡す。row の末尾は型ではないので渡さない。欄を足したときに直し忘れないよう、
    /// `..` を使わずにすべての欄を名前で受ける。
    pub(crate) fn for_each_child(&self, mut f: impl FnMut(TypeId)) {
        match self {
            TypeKind::Con { id: _, args, rows } => {
                args.iter().copied().for_each(&mut f);
                for row in rows {
                    row.args().iter().copied().for_each(&mut f);
                }
            }
            TypeKind::Tuple(elements) => elements.iter().copied().for_each(f),
            TypeKind::Fn {
                param,
                lin: _,
                row,
                ret,
            } => {
                f(*param);
                row.args().iter().copied().for_each(&mut f);
                f(*ret);
            }
            TypeKind::Rigid(_)
            | TypeKind::OpVar(_, _)
            | TypeKind::Flexible(_)
            | TypeKind::EmptyRegion
            | TypeKind::Error => {}
        }
    }
}

/// シグネチャの型変数への代入。代入した結果を型ごとに覚えるので、部分を共有する型を何度たどっても、1つの代入では
/// 各節点を1回だけ書き換える (docs/implementation/architecture.md の「`eml_types` の内部」)。
#[derive(Debug)]
pub struct Substitution {
    vars: FxHashMap<String, TypeId>,
    /// 宣言の Kind 変数の値。`None` は `partial` で、`Var` をそのまま残す。
    kinds: Option<Vec<Lin>>,
    done: FxHashMap<TypeId, TypeId>,
}

impl Substitution {
    /// `kinds` は宣言のすべての `Var` の値を持つ。足りないときに黙って `Poly` にすると instance の写しの誤りが隠れるので、
    /// 置き換えるところで止める (docs/spec/core-ir.md の「変換の規則」)。
    pub fn new(vars: impl IntoIterator<Item = (String, TypeId)>, kinds: Vec<Lin>) -> Substitution {
        Substitution {
            vars: vars.into_iter().collect(),
            kinds: Some(kinds),
            done: FxHashMap::default(),
        }
    }

    /// 型引数だけを置き換え、Kind 変数は残す。宣言の型の一部の型引数だけを置き換えるテストと、Kind の値を求められない
    /// 相対的な型引数で、Repr だけを読む型を作る所 (translate の構造体の判定) が使う。
    pub fn partial(vars: impl IntoIterator<Item = (String, TypeId)>) -> Substitution {
        Substitution {
            vars: vars.into_iter().collect(),
            kinds: None,
            done: FxHashMap::default(),
        }
    }

    fn evaluate(&self, lin: Lin) -> Lin {
        match (lin, &self.kinds) {
            (Lin::Var(index), Some(kinds)) => {
                debug_assert!(
                    (index as usize) < kinds.len(),
                    "Kind variable {index} has no value"
                );
                kinds.get(index as usize).copied().unwrap_or(Lin::Poly)
            }
            _ => lin,
        }
    }
}

/// プログラム全体で追記だけする型の登録表。同じ形の型を1つにまとめる (hash consing) ので、部分を共有する型も表の
/// 大きさに比例する場所しか使わない。後の段階が型を足すのは、`substitute` での代入だけである。
#[derive(Debug, Clone)]
pub struct TypeStore {
    kinds: Vec<TypeKind>,
    /// 型ごとの、登録するときに子から求めた印。引くたびに型をたどらずに済む。
    info: Vec<Info>,
    data_kinds: Arc<ItemMap<TypeDef, DataKind>>,
    /// 形のハッシュから、そのハッシュを持つ型の鎖の先頭。鎖は `Info::next` がつなぐ。形を `kinds` だけに持ち、
    /// 登録のたびに形を1回だけハッシュするため。
    buckets: HashMap<u64, TypeId, BuildHasherDefault<HashHasher>>,
    unit: TypeId,
    int: TypeId,
    string: TypeId,
    bool: TypeId,
    error: TypeId,
}

/// 型ごとの印 (`TypeStore::info`)。
#[derive(Debug, Clone)]
struct Info {
    /// 型が `Error` を含むか。
    error: bool,
    /// 型が型変数 (`Rigid` か `OpVar`) を含むか。代入が、型変数を含まない型をたどらずに返すために使う。
    vars: bool,
    /// 型が宣言の Kind 変数 (`Fn` の `Var` か `Flexible(Var(_))`) を含むか。
    kind_vars: bool,
    /// 型が空の領域を含むか。
    empty_region: bool,
    /// 型の値が `Rigid` か `Var` に依存するか。依存する型は宣言に対して相対的で、`linearity`は`Poly`以上の値になり、
    /// 型を比べる`walk_lin_pairs`だけがそれを読む。
    relative: bool,
    linearity: Lin,
    resource: Lin,
    /// 同じハッシュを持つ、前に登録した型。
    next: Option<TypeId>,
}

/// すでにハッシュした値をそのまま使うハッシュ。`TypeStore::buckets` の鍵は形のハッシュなので、もう一度混ぜない。
#[derive(Debug, Clone, Default)]
struct HashHasher(u64);

impl Hasher for HashHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, _: &[u8]) {
        unreachable!("only u64 hashes are keys")
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = value;
    }
}

impl TypeStore {
    /// 決まった型を先に登録した表。決まった型のない表を作れないよう、空の表は作らせない。`data_kinds` は型検査の
    /// 前提 (`Context`) と共有する。
    pub(crate) fn new(program: &Program, data_kinds: Arc<ItemMap<TypeDef, DataKind>>) -> TypeStore {
        let mut store = TypeStore {
            kinds: Vec::new(),
            info: Vec::new(),
            data_kinds,
            buckets: HashMap::default(),
            unit: TypeId(0),
            int: TypeId(0),
            string: TypeId(0),
            bool: TypeId(0),
            error: TypeId(0),
        };
        let con = |id| TypeKind::Con {
            id,
            args: Vec::new(),
            rows: Vec::new(),
        };
        store.unit = store.intern(TypeKind::Tuple(Vec::new()));
        store.int = store.intern(con(program.extern_type(ExternType::Int)));
        store.string = store.intern(con(program.extern_type(ExternType::String)));
        store.bool = store.intern(con(program.lang.bool));
        store.error = store.intern(TypeKind::Error);
        store
    }

    /// 前提を作らずに型の表だけを使う単体テストのための表。
    #[cfg(test)]
    pub(crate) fn for_program(program: &Program) -> TypeStore {
        TypeStore::new(program, Arc::new(crate::data::data_kinds(program)))
    }

    /// `kind` の型の ID。同じ形の型がすでにあればその ID を返す。型を作るのは型検査と `substitute` だけである。
    pub(crate) fn intern(&mut self, kind: TypeKind) -> TypeId {
        let hash = FxBuildHasher.hash_one(&kind);
        let first = self.buckets.get(&hash).copied();
        let mut at = first;
        while let Some(id) = at {
            if self.kinds[id.index()] == kind {
                return id;
            }
            at = self.info[id.index()].next;
        }
        let mut error = match &kind {
            TypeKind::Error => true,
            TypeKind::Fn { row, .. } => row.tail == Some(RowTail::Error),
            TypeKind::Con { rows, .. } => rows.iter().any(|row| row.tail == Some(RowTail::Error)),
            _ => false,
        };
        let mut var = matches!(kind, TypeKind::Rigid(_) | TypeKind::OpVar(_, _));
        let mut kind_vars = matches!(
            kind,
            TypeKind::Fn {
                lin: Lin::Var(_),
                ..
            } | TypeKind::Flexible(Lin::Var(_))
        );
        let mut empty_region = kind == TypeKind::EmptyRegion;
        kind.for_each_child(|child| {
            let info = &self.info[child.index()];
            empty_region |= info.empty_region;
            error |= info.error;
            var |= info.vars;
            kind_vars |= info.kind_vars;
        });
        let (linearity, relative) = self.linearity_of(&kind);
        let resource = self.resource_of(&kind);
        // 資源は線形性を超えない。超えれば、型検査が2回使わせる値に`lin`の印が付く (docs/spec/types.mdの「資源」)
        debug_assert_eq!(
            linearity.join(resource),
            linearity,
            "the resource of a type exceeds its linearity"
        );
        let id = TypeId(self.kinds.len() as u32);
        self.kinds.push(kind);
        self.info.push(Info {
            error,
            vars: var,
            kind_vars,
            empty_region,
            relative,
            linearity,
            resource,
            next: first,
        });
        self.buckets.insert(hash, id);
        id
    }

    /// 型の値の線形性と、それが`Rigid`か`Var`に依存するか (依存するときの値は`Poly`以上)。`Fn`は自分の`lin`だけで
    /// 決まるので子を見ない。`Con`と`Tuple`は効く型引数 (`DataKind::params`) だけを見る。rowの型引数はKindに効かない
    /// (docs/spec/types.mdの「row の型引数」)。
    fn linearity_of(&self, kind: &TypeKind) -> (Lin, bool) {
        let join_of = |children: &mut dyn Iterator<Item = TypeId>| {
            let mut value = Lin::Unr;
            let mut relative = false;
            for child in children {
                let info = &self.info[child.index()];
                value = value.join(info.linearity);
                relative |= info.relative;
            }
            (value, relative)
        };
        match kind {
            TypeKind::Con { id, args, rows: _ } => {
                let data = &self.data_kinds[*id];
                if data.lin {
                    return (Lin::Lin, false);
                }
                join_of(
                    &mut args
                        .iter()
                        .zip(&data.params)
                        .filter(|&(_, &effective)| effective)
                        .map(|(&arg, _)| arg),
                )
            }
            TypeKind::Tuple(elements) => join_of(&mut elements.iter().copied()),
            TypeKind::Fn {
                lin: Lin::Var(_), ..
            }
            | TypeKind::Flexible(Lin::Var(_))
            | TypeKind::Rigid(_) => (Lin::Poly, true),
            TypeKind::Fn { lin, .. } | TypeKind::Flexible(lin) | TypeKind::OpVar(_, lin) => {
                (*lin, false)
            }
            TypeKind::EmptyRegion | TypeKind::Error => (Lin::Unr, false),
        }
    }

    /// 誤りのないプログラムの型では、領域の位置に型変数か、`Unit`に消した領域の定数だけがあることを確かめる
    /// (docs/spec/types.mdの「領域の型引数」)。
    pub fn check_regions(&self, program: &Program) {
        let check = |regions: &[bool], args: &[TypeId], within: TypeId| {
            for (&region, &arg) in regions.iter().zip(args) {
                assert!(
                    !region
                        || arg == self.unit
                        || *self.kind(arg) == TypeKind::EmptyRegion
                        || matches!(
                            self.kind(arg),
                            TypeKind::Rigid(_) | TypeKind::OpVar(..) | TypeKind::Flexible(_)
                        ),
                    "a region is neither a variable nor a constant: {:?} in {:?}",
                    self.kind(arg),
                    self.kind(within)
                );
            }
        };
        for (index, kind) in self.kinds.iter().enumerate() {
            let within = TypeId(index as u32);
            let rows = match kind {
                TypeKind::Con { id, args, rows } => {
                    check(&program[*id].region_params, args, within);
                    &rows[..]
                }
                TypeKind::Fn { row, .. } => std::slice::from_ref(row),
                _ => continue,
            };
            for row in rows {
                for (effect, args) in row.labels() {
                    check(&program[effect].region_params, args, within);
                }
            }
        }
    }

    pub fn kind(&self, id: TypeId) -> &TypeKind {
        &self.kinds[id.index()]
    }

    /// 型が `Error` か、row の末尾の `Error` を含むか。報告済みの誤りの跡から診断を連鎖させないために引く
    /// (docs/spec/types.md の「エラーの扱い」)。
    pub(crate) fn contains_error(&self, id: TypeId) -> bool {
        self.info[id.index()].error
    }

    /// 型と子に `Rigid` か `OpVar` があるかを返す。行の末尾 (`RowTail::Rigid`) は型でないので数えない。`substitute` も行の末尾を変えない。
    pub fn contains_type_vars(&self, id: TypeId) -> bool {
        self.info[id.index()].vars
    }

    /// 型の値の線形性 (docs/spec/types.mdの「型の線形性」)。宣言に対して相対的な型 (`Rigid`か`Var`に値が依存する型)
    /// は値が1つに決まらないので、debugビルドでは止める。
    pub fn linearity(&self, ty: TypeId) -> Lin {
        debug_assert!(
            !self.info[ty.index()].relative,
            "the linearity of a declaration-relative type is read"
        );
        self.info[ty.index()].linearity
    }

    /// 型の値の資源(docs/spec/types.mdの「資源」)。`Rigid`と`Var`は`Poly`と読み、Kindが`Unr`の型変数に入る型は
    /// 型検査が`Unr`に限る。そのため、宣言の型の答えとinstanceの型の答えは、一方が`Lin`で他方が`Unr`になることがない。
    pub fn resource(&self, ty: TypeId) -> Lin {
        self.info[ty.index()].resource
    }

    fn resource_of(&self, kind: &TypeKind) -> Lin {
        let join_of = |children: &mut dyn Iterator<Item = TypeId>| {
            children.fold(Lin::Unr, |value, child| value.join(self.resource(child)))
        };
        match kind {
            TypeKind::Con { id, args, rows: _ } => {
                let data = &self.data_kinds[*id];
                if data.resource {
                    return Lin::Lin;
                }
                join_of(
                    &mut args
                        .iter()
                        .zip(&data.params)
                        .filter(|&(_, &effective)| effective)
                        .map(|(&arg, _)| arg),
                )
            }
            TypeKind::Tuple(elements) => join_of(&mut elements.iter().copied()),
            TypeKind::Fn {
                lin: Lin::Var(_), ..
            }
            | TypeKind::Flexible(Lin::Var(_))
            | TypeKind::Rigid(_) => Lin::Poly,
            TypeKind::Fn { lin, .. } | TypeKind::Flexible(lin) | TypeKind::OpVar(_, lin) => *lin,
            TypeKind::EmptyRegion | TypeKind::Error => Lin::Unr,
        }
    }

    /// 型の値の線形性が宣言に対して相対的か (`Rigid` か `Var` に依存するか)。`linearity` を読めない型を分けるのに使う。
    pub fn is_relative(&self, ty: TypeId) -> bool {
        self.info[ty.index()].relative
    }

    /// 登録したすべての型の ID。登録した順に並ぶので、後で足した型だけを読むときは先頭を飛ばせばよい。
    pub fn ids(&self) -> impl Iterator<Item = TypeId> + use<> {
        (0..self.kinds.len() as u32).map(TypeId)
    }

    /// 型に宣言の Kind 変数 (`Var`) が残っているか。
    pub fn contains_kind_vars(&self, ty: TypeId) -> bool {
        self.info[ty.index()].kind_vars
    }

    /// 2つの型の対応する線形性が、一方が `Unr`、他方が `Lin` になっていないか。`Poly` はどちらとも食い違わない。片方が
    /// `Flexible(k)` か `OpVar(_, k)` で他方が別の形なら、`k` と他方の値を比べる。`Rigid` はどの型とも合う。形が一致しない
    /// 所 (誤りの跡) は比べない (docs/spec/core-ir.md の「食い違いがないことの検査」)。row の型引数は Kind に効かないので
    /// 比べない。
    pub fn lin_compatible(&self, a: TypeId, b: TypeId) -> bool {
        self.lin_compatible_with(a, b, &mut FxHashSet::default())
    }

    /// `proven`の組を確かめ済みとして飛ばす`lin_compatible`。食い違わなければ、たどった組を`proven`に足し、食い違えば
    /// `proven`を呼ぶ前のままにする。だから`proven`には食い違わないと分かった組だけが入る。同じ表の型を何度も比べる
    /// 呼び手は1つの集合を渡す。深い型を共有する型を繰り返し比べても、どの組も1回しかたどらないためである。
    pub fn lin_compatible_with(
        &self,
        a: TypeId,
        b: TypeId,
        proven: &mut FxHashSet<(TypeId, TypeId)>,
    ) -> bool {
        self.pairs_lin_compatible(vec![(a, b)], proven)
    }

    /// 一番外側の矢印の線形性だけを比べない`lin_compatible_with`。宣言の参照は、一番外側の矢印が参照ごとの
    /// 変数で、呼ばれる側のシグネチャの`Unr`と違ってよいため(docs/spec/types.mdの「値を読む式の矢印の線形性」)。
    /// 一番外側の組は線形性を比べないので、`proven`には入れない。
    pub fn lin_compatible_inner(
        &self,
        reference: TypeId,
        callee: TypeId,
        proven: &mut FxHashSet<(TypeId, TypeId)>,
    ) -> bool {
        match (self.kind(reference), self.kind(callee)) {
            (
                TypeKind::Fn {
                    param, row, ret, ..
                },
                TypeKind::Fn {
                    param: other_param,
                    row: other_row,
                    ret: other_ret,
                    ..
                },
            ) => self.pairs_lin_compatible(
                arrow_pairs((*param, row, *ret), (*other_param, other_row, *other_ret)),
                proven,
            ),
            _ => self.lin_compatible_with(reference, callee, proven),
        }
    }

    fn pairs_lin_compatible(
        &self,
        stack: Vec<(TypeId, TypeId)>,
        proven: &mut FxHashSet<(TypeId, TypeId)>,
    ) -> bool {
        let mut walked = Vec::new();
        let compatible = self.walk_lin_pairs(stack, proven, &mut walked);
        if !compatible {
            for pair in walked {
                proven.remove(&pair);
            }
        }
        compatible
    }

    /// 組を深さ優先にたどり、初めて会った組を`proven`と`walked`に足す。食い違う組に会ったところで偽を返す。
    fn walk_lin_pairs(
        &self,
        mut stack: Vec<(TypeId, TypeId)>,
        proven: &mut FxHashSet<(TypeId, TypeId)>,
        walked: &mut Vec<(TypeId, TypeId)>,
    ) -> bool {
        while let Some((a, b)) = stack.pop() {
            if !proven.insert((a, b)) {
                continue;
            }
            walked.push((a, b));
            let pairs = match (self.kind(a), self.kind(b)) {
                (TypeKind::Rigid(_), _) | (_, TypeKind::Rigid(_)) => continue,
                (TypeKind::Flexible(k) | TypeKind::OpVar(_, k), _) => {
                    if !meets(*k, self.info[b.index()].linearity) {
                        return false;
                    }
                    continue;
                }
                (_, TypeKind::Flexible(k) | TypeKind::OpVar(_, k)) => {
                    if !meets(self.info[a.index()].linearity, *k) {
                        return false;
                    }
                    continue;
                }
                (
                    TypeKind::Con { id, args, rows: _ },
                    TypeKind::Con {
                        id: other,
                        args: other_args,
                        rows: _,
                    },
                ) if id == other && args.len() == other_args.len() => args
                    .iter()
                    .copied()
                    .zip(other_args.iter().copied())
                    .collect(),
                (TypeKind::Tuple(elements), TypeKind::Tuple(others))
                    if elements.len() == others.len() =>
                {
                    elements
                        .iter()
                        .copied()
                        .zip(others.iter().copied())
                        .collect()
                }
                (
                    TypeKind::Fn {
                        param,
                        lin,
                        row,
                        ret,
                        ..
                    },
                    TypeKind::Fn {
                        param: other_param,
                        lin: other_lin,
                        row: other_row,
                        ret: other_ret,
                        ..
                    },
                ) => {
                    if !meets(*lin, *other_lin) {
                        return false;
                    }
                    arrow_pairs((*param, row, *ret), (*other_param, other_row, *other_ret))
                }
                _ => continue,
            };
            stack.extend(pairs);
        }
        true
    }

    /// `ty` の `Rigid` を `subst` の型に置き換え、`OpVar` を `Flexible` に置き換えた型。`subst` にない名前の `Rigid`は
    /// 残す。空の領域は、ほかの領域と同じく`Unit`にし、1つのinstanceを使わせる。rowの末尾は変えない。単相化がinstanceの
    /// 型を作るのに使う (docs/spec/core-ir.mdの「変換の規則」)。
    pub fn substitute(&mut self, root: TypeId, subst: &mut Substitution) -> TypeId {
        if !self.is_rewritten(root) {
            return root;
        }
        if let Some(&done) = subst.done.get(&root) {
            return done;
        }
        let mut walk = PostOrder::new(root);
        let mut children = Vec::new();
        while let Some(step) = walk.next() {
            match step {
                Step::Enter(ty) => {
                    if !self.is_rewritten(ty) || subst.done.contains_key(&ty) {
                        continue;
                    }
                    let lin = match self.kind(ty) {
                        TypeKind::Rigid(name) => {
                            let replaced = subst.vars.get(name).copied().unwrap_or(ty);
                            subst.done.insert(ty, replaced);
                            continue;
                        }
                        // 節は操作がどの型で呼ばれても動くので、関数の型引数と名前が同じでも置き換えず、一様にする
                        TypeKind::OpVar(_, lin) => *lin,
                        TypeKind::Flexible(lin) => subst.evaluate(*lin),
                        kind
                        @ (TypeKind::Con { .. } | TypeKind::Tuple(_) | TypeKind::Fn { .. }) => {
                            kind.for_each_child(|child| children.push(child));
                            walk.expand(ty, children.drain(..));
                            continue;
                        }
                        TypeKind::EmptyRegion => {
                            subst.done.insert(ty, self.unit);
                            continue;
                        }
                        TypeKind::Error => {
                            unreachable!("a type without variables is returned on entry")
                        }
                    };
                    let flexible = self.flexible(lin);
                    subst.done.insert(ty, flexible);
                }
                Step::Leave(ty) => {
                    let substituted = |child: TypeId| {
                        if self.is_rewritten(child) {
                            subst.done[&child]
                        } else {
                            child
                        }
                    };
                    let row = |row: &RowType| row.map(|&arg| substituted(arg), row.tail.clone());
                    let kind = match self.kind(ty) {
                        TypeKind::Con { id, args, rows } => TypeKind::Con {
                            id: *id,
                            args: args.iter().map(|&arg| substituted(arg)).collect(),
                            rows: rows.iter().map(row).collect(),
                        },
                        TypeKind::Tuple(elements) => TypeKind::Tuple(
                            elements
                                .iter()
                                .map(|&element| substituted(element))
                                .collect(),
                        ),
                        TypeKind::Fn {
                            param,
                            lin,
                            row: arrow_row,
                            ret,
                        } => TypeKind::Fn {
                            param: substituted(*param),
                            lin: subst.evaluate(*lin),
                            row: row(arrow_row),
                            ret: substituted(*ret),
                        },
                        TypeKind::Rigid(_)
                        | TypeKind::OpVar(_, _)
                        | TypeKind::Flexible(_)
                        | TypeKind::EmptyRegion
                        | TypeKind::Error => unreachable!("a leaf is substituted on entry"),
                    };
                    let substituted = self.intern(kind);
                    subst.done.insert(ty, substituted);
                }
            }
        }
        subst.done[&root]
    }

    /// 代入が書き換えうる型か。型変数もKind変数も空の領域も含まない型は、そのまま使う。
    fn is_rewritten(&self, ty: TypeId) -> bool {
        let info = &self.info[ty.index()];
        info.vars || info.kind_vars || info.empty_region
    }

    /// 表示が`limit`文字以下ならその文字列、超えたら`None`。
    #[cfg(test)]
    pub(crate) fn display_bounded(
        &self,
        id: TypeId,
        names: &dyn TypeNames,
        limit: usize,
    ) -> Option<String> {
        let (text, whole) = self.write_text(Root::Type(id), names, Show::Plain, limit);
        whole.then_some(text)
    }

    /// instanceの名前に使う上限つきの表示。矢印の線形性に加えて、`Flexible`と`OpVar`のKindも書く。Kindだけが
    /// 違う型を同じ文字列にしないためである。itemの名前は、後の入力で変わらない表`names`から引く
    /// (docs/spec/core-ir.mdの「変換の規則」)。表示が`limit`文字を超えたら`None`を返す。切ったテキストは名前に
    /// できないからである。
    pub fn display_name_bounded(
        &self,
        id: TypeId,
        names: &dyn TypeNames,
        limit: usize,
    ) -> Option<String> {
        let (text, whole) = self.write_text(Root::Type(id), names, Show::Kinds, limit);
        whole.then_some(text)
    }

    /// 診断の表示と違い、矢印の線形性を書く。
    pub fn display_linear<'a>(
        &'a self,
        id: TypeId,
        names: &'a dyn TypeNames,
    ) -> impl fmt::Display + 'a {
        self.shown(Root::Type(id), names, Show::Arrows)
    }

    /// `display_linear` に加えて、`Flexible` と `OpVar` の Kind も名前の後に同じ印で書く。テストのダンプが使う。
    pub(crate) fn display_kinds<'a>(
        &'a self,
        id: TypeId,
        names: &'a dyn TypeNames,
    ) -> impl fmt::Display + 'a {
        self.shown(Root::Type(id), names, Show::Kinds)
    }

    pub fn display<'a>(&'a self, id: TypeId, names: &'a dyn TypeNames) -> impl fmt::Display + 'a {
        self.shown(Root::Type(id), names, Show::Plain)
    }

    fn shown<'a>(&'a self, root: Root<'a>, names: &'a dyn TypeNames, show: Show) -> Shown<'a> {
        Shown {
            root,
            types: self,
            names,
            show,
        }
    }

    /// `root`のテキストを`limit`文字まで書き、テキストと、それが全体かを返す。型は部分を共有するので、木として
    /// 書いたテキストは表の大きさの指数の長さになりうる。そのため、フレームのスタックの上の1つのループで書き、上限に
    /// 届いたら止める。どのフレームも定数個のフレームを積むか文字を書き、文字を書かずに続けて下りるのは定数段までなので、
    /// 時間もスタックも`limit`に比例する(docs/implementation/architecture.mdの「`eml_types`の内部」)。
    fn write_text<'a>(
        &'a self,
        root: Root<'a>,
        names: &'a dyn TypeNames,
        show: Show,
        limit: usize,
    ) -> (String, bool) {
        let mut text = Text {
            text: String::new(),
            chars: 0,
            limit,
        };
        let mut frames = Vec::new();
        match root {
            Root::Type(id) => frames.push(Frame::Type(id, Place::Bare)),
            Root::Label(label) => push_label(&mut frames, label.id, &label.args, names),
        }
        while let Some(frame) = frames.pop() {
            let written = match frame {
                Frame::Lit(lit) => text.push(lit),
                Frame::Name(name) => text.push(&name),
                Frame::Type(id, place) => {
                    self.expand(id, place, names, show, &mut frames, &mut text)
                }
                Frame::List(sep, items) => match items.split() {
                    None => Some(()),
                    Some((item, rest)) => {
                        frames.push(Frame::List(sep, rest));
                        match item {
                            Item::Type(id, place) => frames.push(Frame::Type(id, place)),
                            Item::Label(effect, args) => {
                                push_label(&mut frames, effect, args, names)
                            }
                            Item::Row(row) => push_row(&mut frames, row, names),
                        }
                        text.push(sep)
                    }
                },
            };
            if written.is_none() {
                return (text.text, false);
            }
        }
        (text.text, true)
    }

    /// 型のフレームを開く。頭のテキストをすぐ書き、残りを逆の順にフレームに積む。
    fn expand<'a>(
        &'a self,
        id: TypeId,
        place: Place,
        names: &'a dyn TypeNames,
        show: Show,
        frames: &mut Vec<Frame<'a>>,
        text: &mut Text,
    ) -> Option<()> {
        let kind = self.kind(id);
        let parens = match (place, kind) {
            (Place::Bare, _) => false,
            (_, TypeKind::Fn { .. }) => true,
            (Place::Param, _) => false,
            (Place::Arg, TypeKind::Con { args, rows, .. }) => !args.is_empty() || !rows.is_empty(),
            (Place::Arg, _) => false,
        };
        if parens {
            frames.push(Frame::Lit(")"));
            text.push("(")?;
        }
        match kind {
            TypeKind::Con { id, args, rows } => {
                frames.push(Frame::List(
                    " ",
                    Items::Args(&self.data_kinds[*id].sorts, args, rows),
                ));
                text.push(&names.ty(*id))
            }
            TypeKind::Tuple(elements) => match elements.split_first() {
                None => text.push(&names.unit()),
                Some((&first, rest)) => {
                    frames.push(Frame::Lit(")"));
                    frames.push(Frame::List(", ", Items::Types(rest, Place::Bare)));
                    frames.push(Frame::Type(first, Place::Bare));
                    text.push("(")
                }
            },
            TypeKind::Fn {
                param,
                lin,
                row,
                ret,
            } => {
                frames.push(Frame::Type(*ret, Place::Bare));
                // 空の閉じたrowは書かない。省略したrowが`<>`だから(docs/spec/types.md)
                if !row.effects().is_empty() || row.tail.is_some() {
                    frames.push(Frame::Lit(" "));
                    push_row(frames, row, names);
                }
                frames.push(Frame::Lit(" -> "));
                frames.push(Frame::Type(*param, Place::Param));
                // 印は関数型の頭に書く。`Plain`が書くのは表面の構文にある`once`だけ
                match (show, *lin) {
                    (Show::Plain, Lin::Lin) => text.push("once "),
                    (Show::Plain, _) | (_, Lin::Unr) => Some(()),
                    _ => text.push(&format!("{} ", mark(*lin))),
                }
            }
            TypeKind::OpVar(name, kind) if show == Show::Kinds => {
                text.push(name)?;
                text.push(&kind_mark(*kind))
            }
            TypeKind::Flexible(kind) if show == Show::Kinds => {
                text.push("_")?;
                text.push(&kind_mark(*kind))
            }
            TypeKind::Rigid(name) | TypeKind::OpVar(name, _) => text.push(name),
            // 空の領域は、決まらなかった領域が受け取るものなので、書ける名前がない
            TypeKind::Flexible(_) | TypeKind::EmptyRegion => text.push("_"),
            TypeKind::Error => text.push(ERROR_TEXT),
        }
    }

    pub(crate) fn unit(&self) -> TypeId {
        self.unit
    }

    pub fn int(&self) -> TypeId {
        self.int
    }

    pub fn string(&self) -> TypeId {
        self.string
    }

    pub fn bool(&self) -> TypeId {
        self.bool
    }

    pub fn flexible(&mut self, kind: Lin) -> TypeId {
        self.intern(TypeKind::Flexible(kind))
    }

    pub(crate) fn error(&self) -> TypeId {
        self.error
    }
}

/// 型の表示が型、エフェクト、`Unit`の名前を引く表。診断は場所から見た表示名 (`NamesView`) を、ダンプは正式な名前で
/// 修飾する表示名を使い、instanceの名前は、後の入力で変わらない別の表を使う (docs/spec/core-ir.mdの「変換の規則」)。
/// 修飾した名前だけを場所ごとに綴るので、`Cow`で返す。
pub trait TypeNames {
    fn ty(&self, id: TypeDefId) -> Cow<'_, str>;
    fn effect(&self, id: EffectId) -> Cow<'_, str>;
    fn unit(&self) -> Cow<'_, str>;
}

impl TypeNames for NamesView<'_> {
    fn ty(&self, id: TypeDefId) -> Cow<'_, str> {
        NamesView::ty(self, id)
    }

    fn effect(&self, id: EffectId) -> Cow<'_, str> {
        NamesView::effect(self, id)
    }

    fn unit(&self) -> Cow<'_, str> {
        NamesView::unit(self)
    }
}

/// 型の表示の方法。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Show {
    /// 診断の表示。表面の構文で書ける `once` だけを `Lin` の矢印に書く。
    Plain,
    /// 矢印の線形性を書く。
    Arrows,
    /// 矢印に加えて、`Flexible` と `OpVar` の Kind も書く。テストのダンプと instance の名前に使う。
    Kinds,
}

/// 矢印の線形性の印。`Lin` を `once`、`Poly` を `poly`、宣言の Kind 変数 `Var(i)` を `poly{i}` と書き、`Unr` は書かない
/// (docs/spec/types.md の「Kind の書き出し」)。
fn mark(lin: Lin) -> String {
    match lin {
        Lin::Unr => String::new(),
        Lin::Lin => "once".to_string(),
        Lin::Poly => "poly".to_string(),
        Lin::Var(index) => format!("poly{index}"),
    }
}

/// `Flexible` と `OpVar` の Kind の印。名前の後ろに `:lin` / `:poly` と書く。
fn kind_mark(lin: Lin) -> String {
    match lin {
        Lin::Unr => String::new(),
        Lin::Lin => ":lin".to_string(),
        Lin::Poly => ":poly".to_string(),
        Lin::Var(index) => format!(":poly{index}"),
    }
}

/// テキストの根。型か、rowのラベル1つである。
#[derive(Clone, Copy)]
enum Root<'a> {
    Type(TypeId),
    Label(&'a EffectLabel),
}

/// 根のテキストを`TYPE_TEXT_LIMIT`文字で切って書く`Display`。
struct Shown<'a> {
    root: Root<'a>,
    types: &'a TypeStore,
    names: &'a dyn TypeNames,
    show: Show,
}

impl fmt::Display for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (mut text, whole) =
            self.types
                .write_text(self.root, self.names, self.show, TYPE_TEXT_LIMIT);
        if !whole {
            text.pop();
            text.push('…');
        }
        f.write_str(&text)
    }
}

/// 型を置いた位置。括弧で囲むかを決める。
#[derive(Clone, Copy)]
enum Place {
    /// 囲まない。テキストの全体、タプルの要素、矢印の結果である。
    Bare,
    /// 矢印の引数。関数型を囲む。
    Param,
    /// 型の適用とラベルの引数。関数型と、引数を持つ型の適用を囲む。
    Arg,
}

/// 表示のスタックのフレーム。
enum Frame<'a> {
    Lit(&'static str),
    Name(Cow<'a, str>),
    Type(TypeId, Place),
    /// 書きかけの列。まだ書いていない要素を、それぞれ`sep`の後に書く。
    List(&'static str, Items<'a>),
}

/// 書きかけの列の、まだ書いていない要素。
#[derive(Clone, Copy)]
enum Items<'a> {
    Types(&'a [TypeId], Place),
    /// rowの、番号から後ろのラベル。
    Labels(&'a RowType, usize),
    /// 型構成子の型の引数とrowの引数。宣言の順に混ぜて書く(docs/spec/types.mdの「rowの型引数」)。
    Args(&'a [ParamSort], &'a [TypeId], &'a [RowType]),
}

enum Item<'a> {
    Type(TypeId, Place),
    Label(EffectId, &'a [TypeId]),
    Row(&'a RowType),
}

impl<'a> Items<'a> {
    fn split(self) -> Option<(Item<'a>, Items<'a>)> {
        match self {
            Items::Types(types, place) => {
                let (&first, rest) = types.split_first()?;
                Some((Item::Type(first, place), Items::Types(rest, place)))
            }
            Items::Labels(row, index) => {
                let (effect, args) = row.label(index)?;
                Some((Item::Label(effect, args), Items::Labels(row, index + 1)))
            }
            Items::Args(sorts, args, rows) => {
                let (sort, sorts) = sorts.split_first()?;
                match sort {
                    ParamSort::Type => {
                        let (&first, args) = args.split_first()?;
                        Some((
                            Item::Type(first, Place::Arg),
                            Items::Args(sorts, args, rows),
                        ))
                    }
                    ParamSort::Row => {
                        let (first, rows) = rows.split_first()?;
                        Some((Item::Row(first), Items::Args(sorts, args, rows)))
                    }
                }
            }
        }
    }
}

/// ラベル`名前 引数…`のフレームを積む。
fn push_label<'a>(
    frames: &mut Vec<Frame<'a>>,
    effect: EffectId,
    args: &'a [TypeId],
    names: &'a dyn TypeNames,
) {
    frames.push(Frame::List(" ", Items::Types(args, Place::Arg)));
    frames.push(Frame::Name(names.effect(effect)));
}

/// rowの`<…>`のフレームを積む。
fn push_row<'a>(frames: &mut Vec<Frame<'a>>, row: &'a RowType, names: &'a dyn TypeNames) {
    frames.push(Frame::Lit(">"));
    let tail = match &row.tail {
        Some(RowTail::Rigid(name)) => Some(Frame::Name(Cow::Borrowed(name))),
        Some(RowTail::Flexible) => Some(Frame::Lit("_")),
        Some(RowTail::Error) => Some(Frame::Lit(ERROR_TEXT)),
        None => None,
    };
    if let Some(tail) = tail {
        frames.push(tail);
        if !row.effects().is_empty() {
            frames.push(Frame::Lit(" | "));
        }
    }
    if let Some((effect, args)) = row.label(0) {
        frames.push(Frame::List(", ", Items::Labels(row, 1)));
        push_label(frames, effect, args, names);
    }
    frames.push(Frame::Lit("<"));
}

/// `limit`文字までのテキスト。
struct Text {
    text: String,
    chars: usize,
    limit: usize,
}

impl Text {
    /// `s`を書く。上限を超える文字があれば、上限までを書いて`None`を返す。
    fn push(&mut self, s: &str) -> Option<()> {
        for c in s.chars() {
            if self.chars == self.limit {
                return None;
            }
            self.text.push(c);
            self.chars += 1;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prelude だけのプログラム。Prelude の名前は重ならないので、修飾せずに表示する。
    fn program() -> Program {
        crate::test_program("effect State s where\n  get : Unit -> s")
    }

    fn effect(program: &Program, name: &str) -> EffectId {
        program
            .effects()
            .find(|(_, effect)| effect.name == name)
            .map(|(id, _)| id)
            .unwrap()
    }

    #[test]
    fn function_types_are_displayed_like_the_surface_syntax() {
        let program = program();
        let mut types = TypeStore::for_program(&program);
        let (int, bool, unit) = (types.int(), types.bool(), types.unit());
        let pure = types.intern(TypeKind::Fn {
            param: int,
            lin: Lin::Unr,
            row: crate::effects::test_row(vec![], None),
            ret: bool,
        });
        let io = types.intern(TypeKind::Fn {
            param: pure,
            lin: Lin::Unr,
            row: crate::effects::test_row(
                vec![EffectLabel {
                    id: program.io(),
                    args: vec![],
                }],
                None,
            ),
            ret: unit,
        });
        let names = &program.names.view(None);
        assert_eq!(types.display(pure, names).to_string(), "Int -> Bool");
        assert_eq!(
            types.display(io, names).to_string(),
            "(Int -> Bool) -> <IO> Unit"
        );
    }

    #[test]
    fn effect_labels_are_displayed_with_their_type_arguments() {
        let program = program();
        let state = effect(&program, "State");
        let mut types = TypeStore::for_program(&program);
        let (int, unit) = (types.int(), types.unit());
        let function = types.intern(TypeKind::Fn {
            param: int,
            lin: Lin::Unr,
            row: crate::effects::test_row(vec![], None),
            ret: int,
        });
        let ty = types.intern(TypeKind::Fn {
            param: unit,
            lin: Lin::Unr,
            row: crate::effects::test_row(
                vec![
                    EffectLabel {
                        id: state,
                        args: vec![int],
                    },
                    EffectLabel {
                        id: state,
                        args: vec![function],
                    },
                ],
                Some(RowTail::Rigid("e".to_string())),
            ),
            ret: int,
        });
        assert_eq!(
            types.display(ty, &program.names.view(None)).to_string(),
            "Unit -> <State Int, State (Int -> Int) | e> Int"
        );
    }

    #[test]
    fn the_same_type_is_interned_once() {
        let program = program();
        let mut types = TypeStore::for_program(&program);
        let int = types.int();
        let pair = |types: &mut TypeStore| types.intern(TypeKind::Tuple(vec![int, int]));
        assert_eq!(pair(&mut types), pair(&mut types));
        assert_eq!(types.intern(TypeKind::Tuple(Vec::new())), types.unit());
    }

    #[test]
    fn errors_are_found_through_children_and_row_tails() {
        let program = program();
        let mut types = TypeStore::for_program(&program);
        let (int, error) = (types.int(), types.error());
        let returning = |types: &mut TypeStore, ret| {
            types.intern(TypeKind::Fn {
                param: int,
                lin: Lin::Unr,
                row: crate::effects::test_row(vec![], None),
                ret,
            })
        };
        let clean = returning(&mut types, int);
        let nested = returning(&mut types, error);
        let tail = types.intern(TypeKind::Fn {
            param: int,
            lin: Lin::Unr,
            row: crate::effects::test_row(vec![], Some(RowTail::Error)),
            ret: int,
        });
        assert!(!types.contains_error(clean));
        assert!(types.contains_error(nested));
        assert!(types.contains_error(tail));
        let labelled = types.intern(TypeKind::Fn {
            param: int,
            lin: Lin::Unr,
            row: crate::effects::test_row(
                vec![EffectLabel {
                    id: effect(&program, "State"),
                    args: vec![error],
                }],
                None,
            ),
            ret: int,
        });
        let tuple = types.intern(TypeKind::Tuple(vec![error]));
        assert!(types.contains_error(labelled));
        assert!(types.contains_error(tuple));
    }

    fn rigid(types: &mut TypeStore, name: &str) -> TypeId {
        types.intern(TypeKind::Rigid(name.to_string()))
    }

    fn function(types: &mut TypeStore, param: TypeId, ret: TypeId) -> TypeId {
        types.intern(TypeKind::Fn {
            param,
            lin: Lin::Unr,
            row: crate::effects::test_row(vec![], None),
            ret,
        })
    }

    #[test]
    fn substitution_replaces_signature_variables_inside_every_child() {
        let program = program();
        let state = effect(&program, "State");
        let mut types = TypeStore::for_program(&program);
        let (int, string) = (types.int(), types.string());
        let a = rigid(&mut types, "a");
        let b = rigid(&mut types, "b");
        let pair = types.intern(TypeKind::Tuple(vec![a, b]));
        let ty = types.intern(TypeKind::Fn {
            param: pair,
            lin: Lin::Unr,
            row: crate::effects::test_row(
                vec![EffectLabel {
                    id: state,
                    args: vec![a],
                }],
                Some(RowTail::Rigid("e".to_string())),
            ),
            ret: a,
        });
        let mut subst = Substitution::new(
            [("a".to_string(), int), ("b".to_string(), string)],
            Vec::new(),
        );
        let substituted = types.substitute(ty, &mut subst);
        assert_eq!(
            types
                .display(substituted, &program.names.view(None))
                .to_string(),
            "(Int, String) -> <State Int | e> Int"
        );
        // 同じ形の型は同じ ID になる
        let expected_pair = types.intern(TypeKind::Tuple(vec![int, string]));
        assert_eq!(types.substitute(pair, &mut subst), expected_pair);
    }

    #[test]
    fn operation_variables_become_flexible_and_unknown_names_stay() {
        let program = program();
        let mut types = TypeStore::for_program(&program);
        let int = types.int();
        let op = types.intern(TypeKind::OpVar("a".to_string(), Lin::Poly));
        let c = rigid(&mut types, "c");
        let ty = function(&mut types, op, c);
        let mut subst = Substitution::new([("a".to_string(), int)], Vec::new());
        let substituted = types.substitute(ty, &mut subst);
        let flexible = types.flexible(Lin::Poly);
        let expected = function(&mut types, flexible, c);
        assert_eq!(substituted, expected);
    }

    #[test]
    fn types_without_variables_are_returned_as_they_are() {
        let program = program();
        let mut types = TypeStore::for_program(&program);
        let int = types.int();
        let ty = function(&mut types, int, int);
        let a = rigid(&mut types, "a");
        assert!(!types.contains_type_vars(ty));
        assert!(types.contains_type_vars(a));
        let mut subst = Substitution::new([("a".to_string(), int)], Vec::new());
        assert_eq!(types.substitute(ty, &mut subst), ty);
    }

    /// テストのスレッドのスタックでは、再帰する歩きなら溢れる深さ
    const DEEP: usize = 1 << 18;

    #[test]
    fn deep_substitute_does_not_recurse() {
        let program = program();
        let state = effect(&program, "State");
        let mut types = TypeStore::for_program(&program);
        let int = types.int();
        let mut ty = rigid(&mut types, "a");
        // 型の子とラベルの型引数の両方の辺を通る
        for level in 0..DEEP {
            ty = match level % 3 {
                0 => function(&mut types, int, ty),
                1 => types.intern(TypeKind::Tuple(vec![ty])),
                _ => types.intern(TypeKind::Fn {
                    param: int,
                    lin: Lin::Unr,
                    row: crate::effects::test_row(
                        vec![EffectLabel {
                            id: state,
                            args: vec![ty],
                        }],
                        None,
                    ),
                    ret: int,
                }),
            };
        }
        let string = types.string();
        let mut subst = Substitution::new([("a".to_string(), string)], Vec::new());
        let mut substituted = types.substitute(ty, &mut subst);
        assert!(!types.contains_type_vars(substituted));
        let mut nodes = 0;
        loop {
            substituted = match types.kind(substituted) {
                TypeKind::Fn { row, ret, .. } => match row.labels().next() {
                    Some((_, args)) => args[0],
                    None => *ret,
                },
                TypeKind::Tuple(elements) => elements[0],
                _ => break,
            };
            nodes += 1;
        }
        assert_eq!((nodes, substituted), (DEEP, string));
    }

    #[test]
    fn a_shared_type_is_substituted_once_per_node() {
        // `t(i) = t(i-1) -> t(i-1)` は木として 2^i の大きさだが、表には i 個の節点しかない。指数の時間なら終わらない
        let program = program();
        let mut types = TypeStore::for_program(&program);
        let mut ty = rigid(&mut types, "a");
        for _ in 0..200 {
            ty = function(&mut types, ty, ty);
        }
        let int = types.int();
        let mut subst = Substitution::new([("a".to_string(), int)], Vec::new());
        let substituted = types.substitute(ty, &mut subst);
        assert!(!types.contains_type_vars(substituted));
    }

    #[test]
    fn a_bounded_display_stops_at_the_limit() {
        let program = program();
        let mut types = TypeStore::for_program(&program);
        let int = types.int();
        let short = function(&mut types, int, int);
        assert_eq!(
            types
                .display_bounded(short, &program.names.view(None), 64)
                .as_deref(),
            Some("Int -> Int")
        );
        assert_eq!(
            types.display_bounded(short, &program.names.view(None), 9),
            None
        );
        // 表示が 2^200 の長さになる型でも、上限で止まる
        let mut ty = int;
        for _ in 0..200 {
            ty = function(&mut types, ty, ty);
        }
        assert_eq!(
            types.display_bounded(ty, &program.names.view(None), 64),
            None
        );
    }

    #[test]
    fn a_text_at_the_limit_is_whole() {
        let program = program();
        let mut types = TypeStore::for_program(&program);
        // `a…a -> b`はちょうど`TYPE_TEXT_LIMIT`文字である
        let param = rigid(&mut types, &"a".repeat(TYPE_TEXT_LIMIT - 5));
        let ret = rigid(&mut types, "b");
        let ty = function(&mut types, param, ret);
        let text = types.display(ty, &program.names.view(None)).to_string();
        assert_eq!(text, format!("{} -> b", "a".repeat(TYPE_TEXT_LIMIT - 5)));
        assert_eq!(text.chars().count(), TYPE_TEXT_LIMIT);
    }

    #[test]
    fn a_text_over_the_limit_ends_with_an_ellipsis() {
        let program = program();
        let mut types = TypeStore::for_program(&program);
        // `TYPE_TEXT_LIMIT + 1`文字の`a…a -> b`は、最初の`TYPE_TEXT_LIMIT - 1`文字と`…`になる
        let param = rigid(&mut types, &"a".repeat(TYPE_TEXT_LIMIT - 4));
        let ret = rigid(&mut types, "b");
        let ty = function(&mut types, param, ret);
        let names = &program.names.view(None);
        let text = format!("{} ->…", "a".repeat(TYPE_TEXT_LIMIT - 4));
        assert_eq!(types.display(ty, names).to_string(), text);
        assert_eq!(text.chars().count(), TYPE_TEXT_LIMIT);
        // どの表示も同じ上限で切る
        assert_eq!(types.display_linear(ty, names).to_string(), text);
        assert_eq!(types.display_kinds(ty, names).to_string(), text);
        let state = effect(&program, "State");
        let label = EffectLabel {
            id: state,
            args: vec![param],
        };
        let shown = label.display(&types, names).to_string();
        assert_eq!(shown.chars().count(), TYPE_TEXT_LIMIT);
        assert!(shown.starts_with("State aaa") && shown.ends_with("a…"));
    }

    #[test]
    fn non_ascii_names_are_counted_as_characters() {
        let program = program();
        let mut types = TypeStore::for_program(&program);
        let names = &program.names.view(None);
        let whole = rigid(&mut types, &"α".repeat(TYPE_TEXT_LIMIT));
        assert_eq!(
            types.display(whole, names).to_string(),
            "α".repeat(TYPE_TEXT_LIMIT)
        );
        let over = rigid(&mut types, &"α".repeat(TYPE_TEXT_LIMIT + 1));
        assert_eq!(
            types.display(over, names).to_string(),
            format!("{}…", "α".repeat(TYPE_TEXT_LIMIT - 1))
        );
    }

    #[test]
    fn a_deep_type_is_displayed_without_recursion() {
        let program = program();
        let state = effect(&program, "State");
        let mut types = TypeStore::for_program(&program);
        let int = types.int();
        let mut ty = rigid(&mut types, "a");
        // 矢印の引数、タプルの要素、ラベルの型引数の3つの位置を通る
        for level in 0..DEEP {
            ty = match level % 3 {
                0 => function(&mut types, ty, int),
                1 => types.intern(TypeKind::Tuple(vec![ty, int])),
                _ => types.intern(TypeKind::Fn {
                    param: int,
                    lin: Lin::Unr,
                    row: crate::effects::test_row(
                        vec![EffectLabel {
                            id: state,
                            args: vec![ty],
                        }],
                        None,
                    ),
                    ret: int,
                }),
            };
        }
        let text = types.display(ty, &program.names.view(None)).to_string();
        assert_eq!(text.chars().count(), TYPE_TEXT_LIMIT);
        assert!(text.starts_with("(Int -> <State ((") && text.ends_with('…'));
    }

    #[test]
    fn a_doubling_type_is_displayed_in_bounded_work() {
        // `t(i) = t(i-1) -> t(i-1)`は木として2^200の長さだが、表示は上限までしか書かない
        let program = program();
        let mut types = TypeStore::for_program(&program);
        let mut ty = rigid(&mut types, "t");
        for _ in 0..200 {
            ty = function(&mut types, ty, ty);
        }
        let text = types.display(ty, &program.names.view(None)).to_string();
        assert_eq!(text.chars().count(), TYPE_TEXT_LIMIT);
        assert!(text.starts_with("((((") && text.ends_with('…'));
    }

    /// 表示のための書き出し(`Exporter::for_text`)が頼る性質。どの節点も、最初の子より前に書き出しが使う文字数以上を
    /// 書く。型構成子は名前と、引数があれば区切りの` `、括弧の要る位置の矢印は`(`、タプルは`(`である。素の位置(根、
    /// タプルの要素、矢印の戻り)の矢印は何も書かずに引数から書き始め、その引数は括弧か名前から始まる。型構成子は、
    /// 型引数とrowの型引数を宣言の順に混ぜて書く。
    #[test]
    fn each_node_but_a_bare_arrow_writes_before_its_first_child() {
        let program = crate::test_program(
            "effect State s where\n  get : Unit -> s\n\ndata Iter <e> a =\n  | Done\n  | More a (once Unit -> <e> Iter <e> a)",
        );
        let state = effect(&program, "State");
        let iter = program
            .types()
            .find(|(_, def)| def.name == "Iter")
            .map(|(id, _)| id)
            .unwrap();
        let mut types = TypeStore::for_program(&program);
        let names = &program.names.view(None);
        let (x, y, unit) = (rigid(&mut types, "x"), rigid(&mut types, "y"), types.unit());
        let error = types.error();
        let flexible = types.flexible(Lin::Poly);
        let arrow = function(&mut types, x, y);
        let list_arrow = con(&mut types, program.lang.list, vec![arrow]);
        let in_param = function(&mut types, arrow, y);
        let in_ret = function(&mut types, x, arrow);
        let in_tuple = types.intern(TypeKind::Tuple(vec![arrow, unit]));
        let in_label = types.intern(TypeKind::Fn {
            param: unit,
            lin: Lin::Unr,
            row: crate::effects::test_row(
                vec![EffectLabel {
                    id: state,
                    args: vec![arrow],
                }],
                None,
            ),
            ret: unit,
        });
        let mixed = types.intern(TypeKind::Con {
            id: iter,
            args: vec![y],
            rows: vec![crate::effects::test_row(
                vec![EffectLabel {
                    id: state,
                    args: vec![x],
                }],
                None,
            )],
        });
        let shown: Vec<String> = [
            list_arrow, in_param, in_ret, in_tuple, in_label, mixed, flexible, error,
        ]
        .into_iter()
        .map(|ty| types.display(ty, names).to_string())
        .collect();
        assert_eq!(
            shown,
            [
                "List (x -> y)",
                "(x -> y) -> y",
                "x -> x -> y",
                "(x -> y, Unit)",
                "Unit -> <State (x -> y)> Unit",
                "Iter <State x> y",
                "_",
                "{error}",
            ]
        );
    }

    fn con(types: &mut TypeStore, id: TypeDefId, args: Vec<TypeId>) -> TypeId {
        types.intern(TypeKind::Con {
            id,
            args,
            rows: Vec::new(),
        })
    }

    fn arrow(types: &mut TypeStore, lin: Lin, param: TypeId, ret: TypeId) -> TypeId {
        types.intern(TypeKind::Fn {
            param,
            lin,
            row: crate::effects::test_row(vec![], None),
            ret,
        })
    }

    #[test]
    fn the_name_display_marks_arrows_and_kinds() {
        let program = program();
        let mut types = TypeStore::for_program(&program);
        let int = types.int();
        let names = &program.names.view(None);
        let show = |types: &TypeStore, ty| types.display_name_bounded(ty, names, 64).unwrap();
        let unr = arrow(&mut types, Lin::Unr, int, int);
        let lin = arrow(&mut types, Lin::Lin, int, int);
        let poly = arrow(&mut types, Lin::Poly, int, int);
        assert_eq!(show(&types, unr), "Int -> Int");
        assert_eq!(show(&types, lin), "once Int -> Int");
        assert_eq!(show(&types, poly), "poly Int -> Int");
        let nested = arrow(&mut types, Lin::Unr, lin, int);
        assert_eq!(show(&types, nested), "(once Int -> Int) -> Int");
        // Kind だけが違う型は、名前で別の文字列になる
        let flexible_unr = types.flexible(Lin::Unr);
        let flexible_lin = types.flexible(Lin::Lin);
        let flexible_poly = types.flexible(Lin::Poly);
        assert_eq!(show(&types, flexible_unr), "_");
        assert_eq!(show(&types, flexible_lin), "_:lin");
        assert_eq!(show(&types, flexible_poly), "_:poly");
        let op = types.intern(TypeKind::OpVar("a".to_string(), Lin::Lin));
        assert_eq!(show(&types, op), "a:lin");
        // 上限を超えた表示は `None` になる
        assert_eq!(types.display_name_bounded(nested, names, 5), None);
        // 診断の表示は、表面の構文にある `once` だけを書く
        assert_eq!(types.display(lin, names).to_string(), "once Int -> Int");
        assert_eq!(types.display(poly, names).to_string(), "Int -> Int");
    }

    #[test]
    fn linearity_joins_the_effective_arguments_and_fields() {
        let program = crate::test_program("import std.FileIn\n\ndata Phantom a = Phantom Int");
        let mut types = TypeStore::for_program(&program);
        let file = con(&mut types, program.extern_type(ExternType::FileIn), vec![]);
        let (int, unit) = (types.int(), types.unit());
        let list = program.lang.list;
        let list_file = con(&mut types, list, vec![file]);
        let list_int = con(&mut types, list, vec![int]);
        let pair = types.intern(TypeKind::Tuple(vec![int, list_file]));
        let unit_pair = types.intern(TypeKind::Tuple(vec![int, unit]));
        let lin_fn = arrow(&mut types, Lin::Lin, int, int);
        let poly_fn = arrow(&mut types, Lin::Poly, file, int);
        let flexible_lin = types.flexible(Lin::Lin);
        let op_poly = types.intern(TypeKind::OpVar("a".to_string(), Lin::Poly));
        let phantom = program
            .types()
            .find(|(_, def)| def.name == "Phantom")
            .map(|(id, _)| id)
            .unwrap();
        let phantom_file = con(&mut types, phantom, vec![file]);
        let table = [
            (file, Lin::Lin),
            (phantom_file, Lin::Unr),
            (list_file, Lin::Lin),
            (list_int, Lin::Unr),
            (int, Lin::Unr),
            (unit, Lin::Unr),
            (pair, Lin::Lin),
            (unit_pair, Lin::Unr),
            (lin_fn, Lin::Lin),
            (poly_fn, Lin::Poly),
            (flexible_lin, Lin::Lin),
            (op_poly, Lin::Poly),
            (types.error(), Lin::Unr),
        ];
        for (ty, expected) in table {
            assert_eq!(types.linearity(ty), expected, "{ty:?}");
        }
    }

    #[test]
    fn a_resource_does_not_come_from_an_annotation() {
        // 資源は注記`: Lin`を見ないので、宣言の型と代入した型の答えは、一方だけが`Lin`になったり`Unr`になったりしない
        // (docs/spec/types.mdの「資源」)
        let program = crate::test_program(
            "import std.FileIn\n\ndata Token : Lin = Token\n\ndata Held a : Lin = Held a Token\n\ndata Open = Open FileIn.FileIn\n\ndata Once = Once (once Int -> Int)",
        );
        let mut types = TypeStore::for_program(&program);
        let file = con(&mut types, program.extern_type(ExternType::FileIn), vec![]);
        let (int, unit) = (types.int(), types.unit());
        let a = rigid(&mut types, "a");
        let list_a = con(&mut types, program.lang.list, vec![a]);
        let file_with_rigid = types.intern(TypeKind::Tuple(vec![a, file]));
        let var_fn = arrow(&mut types, Lin::Var(0), int, int);
        let pair = types.intern(TypeKind::Tuple(vec![int, unit]));
        let mut data = |name: &str, args: Vec<TypeId>| {
            let id = program
                .types()
                .find(|(_, def)| def.name == name)
                .map(|(id, _)| id)
                .unwrap();
            con(&mut types, id, args)
        };
        let token = data("Token", vec![]);
        let held_a = data("Held", vec![a]);
        let held_int = data("Held", vec![int]);
        let held_file = data("Held", vec![file]);
        let open = data("Open", vec![]);
        let once = data("Once", vec![]);
        let table = [
            (a, Lin::Poly),
            (list_a, Lin::Poly),
            (token, Lin::Unr),
            (held_a, Lin::Poly),
            (held_int, Lin::Unr),
            (held_file, Lin::Lin),
            (open, Lin::Lin),
            (once, Lin::Lin),
            (file_with_rigid, Lin::Lin),
            (var_fn, Lin::Poly),
            (file, Lin::Lin),
            (pair, Lin::Unr),
            (int, Lin::Unr),
        ];
        for (ty, expected) in table {
            assert_eq!(types.resource(ty), expected, "{ty:?}");
            let linearity = types.info[ty.index()].linearity;
            assert_eq!(linearity.join(expected), linearity, "{ty:?}");
        }
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "declaration-relative")]
    fn reading_the_linearity_of_a_declaration_relative_type_panics() {
        let program = crate::test_program("");
        let mut types = TypeStore::for_program(&program);
        let a = rigid(&mut types, "a");
        types.linearity(a);
    }

    #[test]
    fn a_type_that_depends_on_a_rigid_or_a_kind_variable_is_relative() {
        let program = crate::test_program("");
        let mut types = TypeStore::for_program(&program);
        let int = types.int();
        let a = rigid(&mut types, "a");
        let list_a = con(&mut types, program.lang.list, vec![a]);
        let var_fn = arrow(&mut types, Lin::Var(0), int, int);
        let var_flexible = types.flexible(Lin::Var(1));
        let unr_fn_of_rigid = arrow(&mut types, Lin::Unr, a, int);
        let op = types.intern(TypeKind::OpVar("a".to_string(), Lin::Unr));
        let table = [
            (a, true),
            (list_a, true),
            (var_fn, true),
            (var_flexible, true),
            (unr_fn_of_rigid, false),
            (op, false),
            (int, false),
        ];
        for (ty, expected) in table {
            assert_eq!(types.is_relative(ty), expected, "{ty:?}");
        }
        assert!(types.contains_kind_vars(var_fn));
        assert!(types.contains_kind_vars(var_flexible));
        assert!(!types.contains_kind_vars(a));
    }

    #[test]
    fn substitution_evaluates_kind_variables() {
        let program = crate::test_program("");
        let mut types = TypeStore::for_program(&program);
        let int = types.int();
        let var_fn = arrow(&mut types, Lin::Var(0), int, int);
        let var_flexible = types.flexible(Lin::Var(1));
        let pair = types.intern(TypeKind::Tuple(vec![var_fn, var_flexible]));
        let mut full = Substitution::new([], vec![Lin::Lin, Lin::Poly]);
        let evaluated = types.substitute(pair, &mut full);
        let lin_fn = arrow(&mut types, Lin::Lin, int, int);
        let poly_flexible = types.flexible(Lin::Poly);
        let expected = types.intern(TypeKind::Tuple(vec![lin_fn, poly_flexible]));
        assert_eq!(evaluated, expected);
        assert!(!types.contains_kind_vars(evaluated));
        let mut partial = Substitution::partial([]);
        assert_eq!(types.substitute(pair, &mut partial), pair);
    }

    #[test]
    fn lin_compatible_rejects_only_unr_against_lin() {
        let program = crate::test_program("import std.FileIn");
        let mut types = TypeStore::for_program(&program);
        let file = con(&mut types, program.extern_type(ExternType::FileIn), vec![]);
        let int = types.int();
        let a = rigid(&mut types, "a");
        let unr = arrow(&mut types, Lin::Unr, int, int);
        let lin = arrow(&mut types, Lin::Lin, int, int);
        let poly = arrow(&mut types, Lin::Poly, int, int);
        let var = arrow(&mut types, Lin::Var(0), int, int);
        let takes_unr = arrow(&mut types, Lin::Unr, unr, int);
        let takes_lin = arrow(&mut types, Lin::Unr, lin, int);
        let takes_poly = arrow(&mut types, Lin::Unr, poly, int);
        let unr_pair = types.intern(TypeKind::Tuple(vec![unr, int]));
        let lin_pair = types.intern(TypeKind::Tuple(vec![lin, int]));
        let flexible_unr = types.flexible(Lin::Unr);
        let flexible_poly = types.flexible(Lin::Poly);
        let op_unr = types.intern(TypeKind::OpVar("a".to_string(), Lin::Unr));
        let table = [
            (unr, lin, false),
            (lin, unr, false),
            (unr, unr, true),
            (lin, lin, true),
            (poly, unr, true),
            (lin, poly, true),
            (var, lin, true),
            (takes_unr, takes_lin, false),
            (takes_poly, takes_lin, true),
            (unr_pair, lin_pair, false),
            (unr_pair, unr_pair, true),
            (flexible_unr, file, false),
            (file, flexible_unr, false),
            (flexible_poly, file, true),
            (op_unr, int, true),
            (flexible_unr, lin, false),
            (a, file, true),
            (unr, a, true),
            (int, file, true),
        ];
        for (x, y, expected) in table {
            assert_eq!(types.lin_compatible(x, y), expected, "{x:?} {y:?}");
        }
    }

    /// 1つの集合を渡し続けても答えは変わらない。食い違ったときは、たどった組を集合に残さないので、2回目も偽になる。
    #[test]
    fn lin_compatible_with_keeps_only_compatible_pairs() {
        let program = crate::test_program("");
        let mut types = TypeStore::for_program(&program);
        let int = types.int();
        let unr = arrow(&mut types, Lin::Unr, int, int);
        let lin = arrow(&mut types, Lin::Lin, int, int);
        let poly = arrow(&mut types, Lin::Poly, int, int);
        let takes_unr = arrow(&mut types, Lin::Unr, unr, int);
        let takes_lin = arrow(&mut types, Lin::Unr, lin, int);
        let takes_poly = arrow(&mut types, Lin::Unr, poly, int);
        let mut proven = FxHashSet::default();
        for _ in 0..2 {
            assert!(!types.lin_compatible_with(takes_unr, takes_lin, &mut proven));
            assert!(types.lin_compatible_with(takes_poly, takes_lin, &mut proven));
        }
        assert!(!proven.contains(&(takes_unr, takes_lin)));
        assert!(!proven.contains(&(unr, lin)));
        assert!(proven.contains(&(takes_poly, takes_lin)));
        assert!(proven.contains(&(poly, lin)));
        // 一番外側の矢印の線形性を比べない`lin_compatible_inner`は、その組を集合に入れない
        assert!(types.lin_compatible_inner(unr, lin, &mut proven));
        assert!(!proven.contains(&(unr, lin)));
        assert!(proven.contains(&(int, int)));
    }
}
