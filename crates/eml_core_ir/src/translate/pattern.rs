//! `match`、分解する `let`、分解する引数のパターンを決定木にし、ブロックに出す (docs/spec/core-ir.md)。
//! 値は出現 (`Occs`の`OccNode`) で表し、頭のコンストラクタかリテラルが分かっている出現では、`switch` を出さずにその場で case を
//! 選ぶ。scrutinee は値をそのまま調べる文脈 (`Ctx::Match`) で変換する。枝の終わりの値が、値を調べずに1つの枝に行き着けば、
//! その枝のラベルへ直接向かう (case-of-case)。行き着かない枝の終わりだけを集め、そこで決定木を出す。
//! 出現、行列、決定木は、どれも添字で指し合う平らな表に持つ。決定木を作るのも出すのも作業の列の上のループなので、
//! パターンの大きさにも木の深さにも比例してRustのスタックを使わない
//! (docs/implementation/architecture.mdの「再帰してよいデータ」)。

use std::collections::BTreeMap;
use std::mem;

use eml_hir::{
    Body, ConstructorId, ExprId, ExprKind, Literal, LocalId, MatchArm, PatId, PatKind,
    Program as HirProgram, Res, TypeDefKind, ValueItem,
};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::{Call, Rhs, StmtKind, TermKind};
use eml_lir::origins::SourceKind;
use eml_lir::{
    Atom, BlockId, Case, CasePattern, Ctor, FnIdx, LayoutId, Mark, Repr, TUPLE, VarId, VarInfo,
};
use eml_types::TypeId;

use super::{Ctx, CtxId, Exit, FnLowering, lifted_captures};
use crate::builder::Label;

/// 出現の添字。指す先は、それを作った関数の`Occs`にある。
#[derive(Clone, Copy)]
pub(super) struct OccId(usize);

/// 出現の欄の並び。`Occs::fields`の中の連続した範囲である。
#[derive(Clone, Copy)]
struct Fields {
    start: usize,
    len: usize,
}

/// 値の出現 (docs/spec/core-ir.md)。`Con` は頭のコンストラクタが分かっている値で、タプルはタグ 0 の
/// コンストラクタである。値全体が要る葉でだけ値を作る。出現は型を持たない。値を作るときの Repr は `ConValue` から
/// 決まり、フィールドの変数の Repr はパターンの型から決まる (docs/implementation/architecture.md の
/// 「translate の組み立て」)。`Con` の `mark` は値を作るときの印で、検査した式の型か、開いた変数から決まる
/// (docs/spec/core-ir.md の「translate が決める印」)。引数の印の結びにすると、
/// `Option (List FileIn)` の `Some []` が `unr` になるためである。欄は出現の添字で持つので、この型は自分を含まない
/// (docs/implementation/architecture.mdの「再帰してよいデータ」)。
#[derive(Clone, Copy)]
enum OccNode {
    Atom(Atom),
    Con {
        tag: u32,
        fields: Fields,
        value: ConValue,
        mark: Mark,
    },
}

/// 1つの関数の出現の表。出現は作った後に変えないので、決定木の列、名前の束縛、道の上の開いた値が同じ出現を共有する。
#[derive(Default)]
pub(super) struct Occs {
    nodes: Vec<OccNode>,
    fields: Vec<OccId>,
}

impl Occs {
    pub(super) fn atom(&mut self, atom: Atom) -> OccId {
        self.push(OccNode::Atom(atom))
    }

    fn con(&mut self, tag: u32, fields: &[OccId], value: ConValue, mark: Mark) -> OccId {
        let start = self.fields.len();
        self.fields.extend_from_slice(fields);
        let fields = Fields {
            start,
            len: fields.len(),
        };
        self.push(OccNode::Con {
            tag,
            fields,
            value,
            mark,
        })
    }

    /// 欄がどれもアトムの出現である、頭の分かっている出現。
    fn con_of_atoms(
        &mut self,
        tag: u32,
        atoms: impl IntoIterator<Item = Atom>,
        value: ConValue,
        mark: Mark,
    ) -> OccId {
        let fields: Vec<OccId> = atoms.into_iter().map(|atom| self.atom(atom)).collect();
        self.con(tag, &fields, value, mark)
    }

    fn push(&mut self, node: OccNode) -> OccId {
        self.nodes.push(node);
        OccId(self.nodes.len() - 1)
    }

    fn node(&self, occ: OccId) -> OccNode {
        self.nodes[occ.0]
    }

    fn fields(&self, fields: Fields) -> &[OccId] {
        &self.fields[fields.start..fields.start + fields.len]
    }

    /// 項目`item`を出現の形で見る。アトムの項目は、そのアトムの出現と同じである。
    fn view(&self, item: Item) -> OccNode {
        match item {
            Item::Occ(occ) => self.node(occ),
            Item::Atom(atom) => OccNode::Atom(atom),
        }
    }

    /// アトムの出現なら、そのアトム。
    pub(super) fn as_atom(&self, occ: OccId) -> Option<Atom> {
        match self.node(occ) {
            OccNode::Atom(atom) => Some(atom),
            OccNode::Con { .. } => None,
        }
    }
}

/// 歩きの作業の列の項目。出現か、出現にしていないアトム (`con`の引数と道の欄の変数) である。
#[derive(Clone, Copy)]
enum Item {
    Occ(OccId),
    Atom(Atom),
}

/// 頭の分かる出現の値。まだ作っていない値は値の型を持ち、作るときに配置と Repr を引く。構造体にする型かどうかは
/// コンストラクタでなく型で決まり (docs/spec/core-ir.md の「構造体にする型」)、
/// 構造体の Repr を引くと配置も表に入る。決定木が値を作らずに枝を選べば、その配置は IR に現れないので表に入れない。
#[derive(Clone, Copy)]
pub(super) enum ConValue {
    Made(Atom),
    Data(ConstructorId, TypeId),
    Tuple(TypeId),
    /// ガードの節点が開いた変数 (`Path`)。作るときは、その変数の構築子とReprと印で組み直す。
    Opened(Ctor, VarId),
}

/// 決定木で作った`con`の命令。同じ命令は同じ値を作るので、`unr`の値はこれで1つにまとめる。
#[derive(PartialEq)]
struct BuiltCon {
    ctor: Ctor,
    args: Vec<Atom>,
    repr: Repr,
}

/// 同じ関数の中で `con` で作った変数の中身。変数は1回だけ定義され、定義は使う位置を支配するので、変数を見れば
/// いつでもこの値である (docs/spec/core-ir.md)。
pub(super) struct Known {
    pub(super) tag: u32,
    pub(super) args: Vec<Atom>,
}

/// scrutineeを値をそのまま調べる文脈。枝と、値の分からなかった枝の終わりを持つ。
pub(super) struct MatchCtx {
    /// 枝の順の枝。
    arms: Vec<Arm>,
    /// `let x = S`の直後の本体が`match x`である形の`x`。
    alias: Option<LocalId>,
    /// 値の分からなかった枝の終わり。開いたままのブロックと、そこで渡す出現。
    unknown: Vec<(BlockId, OccId)>,
}

/// `match`の枝。
struct Arm {
    pat: PatId,
    guard: Option<ExprId>,
    /// 枝のラベル。引数はパターンの変数 (`Body::pat_bindings`の順) で、`aliased`なら、その後に`alias`を受ける。
    label: Label,
    /// 枝のガードか本体が`alias`を使うか。使う枝では、`alias`は根の出現に結んだ名前になる
    /// (docs/spec/core-ir.mdの「変換の規則」)。
    aliased: bool,
}

/// 調べる値の入り方。`match` と分解する `let` は式を、分解する引数は引数の変数を調べる。出現の `Repr` と印は、
/// 値の分からない枝の終わりをまとめるラベルの引数に使う。
pub(super) enum Scrutinee {
    Expr(ExprId),
    Occ(OccId, Repr, Mark),
}

/// 決定木を作る試み。`unr` でない `con` の変数を開くかどうかが、試みによって変わる
/// (docs/spec/core-ir.md の「translate が決める印」)。
#[derive(Clone, Copy)]
enum Attempt<'a> {
    /// 枝の終わりの値を調べずに1つの枝に行き着くかの試み (`select_arm`)。値を調べる必要が出たら諦める。行き着く葉は1つなので、
    /// どの `con` の変数も開いてよい。
    Static,
    /// 値を調べる決定木。`received` は、ある枝が受け取るので開かない `con` の変数である。
    Full { received: &'a FxHashSet<VarId> },
}

/// 決定木の節点の添字。指す先は`Tree::nodes`にある。
#[derive(Clone, Copy)]
struct DecisionId(usize);

/// 名前の束縛の添字。指す先は`Tree::bound`にある。
#[derive(Clone, Copy)]
struct BoundId(usize);

/// 決定木 (docs/spec/core-ir.md)。節点は子を添字で指すので、木の深さによらずに作り、出し、捨てられる。`bound`は
/// 行と葉が共有する名前の束縛のconsの表である。
struct Tree {
    /// 節点。親が子の添字を取ってから子を作るので、作り終えるまでは空いている。
    nodes: Vec<Option<Node>>,
    bound: Vec<Bound>,
}

/// 決定木の節点。
enum Node {
    Switch {
        scrutinee: Atom,
        layout: Option<LayoutId>,
        cases: Vec<(CasePattern, Vec<VarId>, DecisionId)>,
        default: Option<DecisionId>,
    },
    Unpack {
        value: VarId,
        ctor: Ctor,
        fields: Vec<VarId>,
        next: DecisionId,
    },
    Leaf(Leaf),
    /// ガードの節点の鎖。節点を順に試し、腕のガードが真なら節点の葉へ、偽なら次の節点へ進む。最後の節点が偽なら
    /// 下の行の決定木`next`へ進む。
    Guards {
        nodes: Vec<Leaf>,
        next: DecisionId,
    },
}

/// 名前の束縛。`rest`は、同じ行がそれより前に結んだ束縛である。
struct Bound {
    local: LocalId,
    occ: OccId,
    rest: Option<BoundId>,
}

impl Tree {
    /// 最初に取る節点で、木の根である。
    const ROOT: DecisionId = DecisionId(0);

    fn new() -> Tree {
        Tree {
            nodes: Vec::new(),
            bound: Vec::new(),
        }
    }

    fn reserve(&mut self) -> DecisionId {
        self.nodes.push(None);
        DecisionId(self.nodes.len() - 1)
    }

    fn set(&mut self, id: DecisionId, node: Node) {
        debug_assert!(self.nodes[id.0].is_none(), "a node is built once");
        self.nodes[id.0] = Some(node);
    }

    fn bind(&mut self, local: LocalId, occ: OccId, rest: Option<BoundId>) -> BoundId {
        self.bound.push(Bound { local, occ, rest });
        BoundId(self.bound.len() - 1)
    }
}

/// 束縛の鎖`head`の出現。
fn bound_occs(bound: &[Bound], head: Option<BoundId>) -> impl Iterator<Item = OccId> + '_ {
    let mut at = head;
    std::iter::from_fn(move || {
        let link = &bound[at?.0];
        at = link.rest;
        Some(link.occ)
    })
}

/// 束縛の鎖`head`の、名前ごとに最初に結んだ出現。鎖は新しい束縛から古い束縛へ並ぶので、後に読んだ方で上書きする。
fn first_bound(bound: &[Bound], head: Option<BoundId>) -> FxHashMap<LocalId, OccId> {
    let mut first = FxHashMap::default();
    let mut at = head;
    while let Some(id) = at {
        let link = &bound[id.0];
        first.insert(link.local, link.occ);
        at = link.rest;
    }
    first
}

/// 決定木の葉。腕`arm`と、その名前が受ける出現の鎖`bound`。ガードの節点も、ガードを呼んでから同じ葉へ進むので、
/// この形で持つ。
#[derive(Clone, Copy)]
struct Leaf {
    arm: usize,
    bound: Option<BoundId>,
}

/// 決定木を出している道 (docs/spec/core-ir.mdの「変換の規則」)。今のブロックまでに`switch`の場合と`unpack`で分けた
/// 開ける変数と、その構築子と欄の変数を、外から順に持つ。部分木の前に積み、後で降ろす。`open`は、ガードの節点が
/// 開いた道の長さである。開いた道の上の変数は、ガードの呼び出しの前に死んでいなければならないので、`emit`はその
/// 変数を名指さず、欄から組み直す。開ける変数は、欄の変数を持つ`unr`でない変数である。`unr`の変数は2つの列に
/// 現れて1本の道で2度分けられうるが、ガードの呼び出しをまたいで生きてよいので、道に積まない。葉の`drop`も道を読み、
/// 分けた値の欄から分けた値へさかのぼり、この道で分けた構造体と、枝が一部だけを受け取る値を、欄ごとに扱う。
#[derive(Default)]
pub(super) struct Path {
    steps: Vec<Step>,
    index: FxHashMap<VarId, usize>,
    /// 今のブロックを支配するブロックで作った`unr`の`con`の命令と、その値。葉とガードの節点が、同じ値を作り直さず
    /// に使う (`materialize_once`)。
    built: Vec<(BuiltCon, Atom)>,
    /// 道の上で分けた値の欄の変数から、分けた値への表。葉の`drop`が、枝の受けた変数を中に持つ値をたどるのに使う
    /// (docs/spec/core-ir.mdの「決定木の葉の`drop`」)。
    owner: FxHashMap<VarId, VarId>,
    open: usize,
}

/// 道の1段。分けた値の欄の変数と、ガードの節点がその値を開いたときに使う構築子の出現。
struct Step {
    fields: Vec<VarId>,
    opened: OccId,
}

/// 欄の先頭の形。ワイルドカードが束縛する名前は`Binders`が持つ。`Or`は選択肢である。`decide`は列を選んだら
/// まずその列の`Or`を選択肢ごとの行に開くので、列を読む処理は`Or`に出会わない。
enum Head<'a> {
    Any,
    Con(ConstructorId, &'a [PatId]),
    Tuple(&'a [PatId]),
    Literal(&'a Literal),
    Or(&'a [PatId]),
}

/// 欄の出現を受ける局所変数。ほとんどの欄は0個か1個なので、1個目は割り当てなしで持つ。
#[derive(Default)]
struct Binders {
    first: Option<LocalId>,
    rest: Vec<LocalId>,
}

impl Binders {
    fn push(&mut self, local: LocalId) {
        if self.first.is_none() {
            self.first = Some(local);
        } else {
            self.rest.push(local);
        }
    }

    fn iter(&self) -> impl Iterator<Item = LocalId> + '_ {
        self.first.into_iter().chain(self.rest.iter().copied())
    }
}

/// 欄の先頭の形と、その欄の出現を受ける変数を取り出す。注釈と`as`は剥がす。`as`の名前は欄の出現を受け、中の
/// パターンが木を進める (docs/spec/core-ir.mdの「変換の規則」)。名前は外の`as`から順に並ぶ。
fn peel<'a>(body: &'a Body, hir: &HirProgram, mut pat: PatId) -> (Head<'a>, Binders) {
    let mut binders = Binders::default();
    loop {
        match &body.pats[pat].kind {
            PatKind::Annot { pat: inner, .. } => pat = *inner,
            PatKind::As { pat: inner, local } => {
                binders.push(*local);
                pat = *inner;
            }
            PatKind::Bind(local) => {
                binders.push(*local);
                return (Head::Any, binders);
            }
            // フィールドのない唯一のコンストラクタは値が1つしかないので、`()` と同じくワイルドカードである
            // (docs/spec/core-ir.md)
            PatKind::Con { ctor, args } if args.is_empty() && single_constructor(hir, *ctor) => {
                return (Head::Any, binders);
            }
            PatKind::Con { ctor, args } => return (Head::Con(*ctor, args), binders),
            PatKind::Tuple(elements) => return (Head::Tuple(elements), binders),
            PatKind::Literal(literal) => return (Head::Literal(literal), binders),
            PatKind::Or(alternatives) => return (Head::Or(alternatives), binders),
            PatKind::Wildcard | PatKind::Unit | PatKind::Missing => return (Head::Any, binders),
        }
    }
}

fn head<'a>(body: &'a Body, hir: &HirProgram, pat: PatId) -> Head<'a> {
    peel(body, hir, pat).0
}

/// 行の欄の先頭の形。行が持たない欄はワイルドカードである。
fn cell_head<'a>(body: &'a Body, hir: &HirProgram, cell: Option<PatId>) -> Head<'a> {
    cell.map_or(Head::Any, |pat| head(body, hir, pat))
}

fn single_constructor(hir: &HirProgram, ctor: ConstructorId) -> bool {
    matches!(&hir[hir[ctor].ty].kind, TypeDefKind::Data { constructors } if constructors.len() == 1)
}

/// パターンが値を調べるか分解するか。どちらもしなければ、値をそのまま局所変数に対応させればよく、決定木は要らない。
/// orパターンは、どれかの選択肢が値を調べるか分解するときだけそうする。どの選択肢も同じ局所変数を結ぶので、
/// `(k | k)`は引数をそのまま名前に対応させればよく、節の継続もその道で包む (docs/spec/core-ir.mdの「変換の規則」)。
pub(super) fn destructures(body: &Body, hir: &HirProgram, pat: PatId) -> bool {
    match head(body, hir, pat) {
        Head::Any => false,
        Head::Or(alternatives) => alternatives
            .iter()
            .any(|&alternative| destructures(body, hir, alternative)),
        Head::Con(..) | Head::Tuple(_) | Head::Literal(_) => true,
    }
}

/// パターンを、orパターンでない選択肢に平らにして`out`に足す。途中の`as`の名前を見たら真を返す。
fn flatten_alternatives(body: &Body, hir: &HirProgram, pat: PatId, out: &mut Vec<PatId>) -> bool {
    let (head, binders) = peel(body, hir, pat);
    let mut binds = binders.first.is_some();
    match head {
        Head::Or(alternatives) => {
            for &alternative in alternatives {
                binds |= flatten_alternatives(body, hir, alternative, out);
            }
        }
        _ => out.push(pat),
    }
    binds
}

/// 欄の出現を受ける最初の名前。orパターンは選択肢の中も見る。
fn first_binder<'a>(body: &'a Body, hir: &HirProgram, pat: PatId) -> Option<&'a str> {
    let (head, binders) = peel(body, hir, pat);
    if let Some(local) = binders.first {
        return Some(body.locals[local].name.as_str());
    }
    match head {
        Head::Or(alternatives) => alternatives
            .iter()
            .find_map(|&alternative| first_binder(body, hir, alternative)),
        _ => None,
    }
}

/// 欄の先頭が、タグ `tag` のコンストラクタ (タプル) なら、その引数のパターン。
fn shape_args<'a>(hir: &HirProgram, head: Head<'a>, tag: u32) -> Option<&'a [PatId]> {
    match head {
        Head::Con(ctor, args) if hir[ctor].tag == tag => Some(args),
        Head::Tuple(args) => Some(args),
        _ => None,
    }
}

/// 行列の行。欄は、根から欄までの道 (段ごとのフィールドの添字の列) を鍵にした疎な表に持ち、名前のないワイルドカードの
/// 欄は持たない。特殊化は欄をその場でフィールドの欄の並びに置き換えるので、道の辞書順は欄の左からの順と同じである。
#[derive(Clone)]
struct RowState {
    arm: usize,
    guard: Option<ExprId>,
    /// 値を調べる欄 (先頭がワイルドカードでない欄) のパターン。
    tests: BTreeMap<Vec<u32>, PatId>,
    /// 先頭がワイルドカードで、名前を持つ欄のパターン。
    names: BTreeMap<Vec<u32>, PatId>,
    /// これまでに通った欄で、名前が受けた出現の鎖。
    bound: Option<BoundId>,
}

/// 欄を置いた表。
#[derive(Clone, Copy)]
enum Placed {
    Test,
    Name,
}

/// パターン`pat`を、行`row`の道`path`の欄に置き、置いた表を返す。名前のないワイルドカードは置かない。
fn place(
    body: &Body,
    hir: &HirProgram,
    row: &mut RowState,
    path: Vec<u32>,
    pat: PatId,
) -> Option<Placed> {
    let (head, binders) = peel(body, hir, pat);
    match head {
        Head::Any if binders.first.is_none() => None,
        Head::Any => {
            row.names.insert(path, pat);
            Some(Placed::Name)
        }
        _ => {
            row.tests.insert(path, pat);
            Some(Placed::Test)
        }
    }
}

/// 決定木を作る間の行列。行と列は1つの表に持ち、部分木に入るときにその場で書き換え、出るときに書き換えの記録を
/// 巻き戻す。部分木ごとに行と出現を写さないためである。
struct Matrix {
    rows: Vec<RowState>,
    /// 今の列の出現。鍵は行の欄と同じ道である。
    columns: FxHashMap<Vec<u32>, OccId>,
    undo: Vec<Undo>,
    tree: Tree,
}

/// 決定木が調べる列。出現は`expand`が開いた後のものである。
struct Column {
    occ: OccId,
    path: Vec<u32>,
}

/// 行列の書き換えの記録。巻き戻すときは、書き換える前の値に戻す。
enum Undo {
    Test(usize, Vec<u32>, Option<PatId>),
    Name(usize, Vec<u32>, Option<PatId>),
    Bound(usize, Option<BoundId>),
    Column(Vec<u32>, Option<OccId>),
}

/// 行列を巻き戻す先。
#[derive(Clone, Copy)]
struct Saved {
    undo: usize,
    rows: usize,
}

impl Matrix {
    fn save(&self) -> Saved {
        Saved {
            undo: self.undo.len(),
            rows: self.rows.len(),
        }
    }

    /// `saved`の後の書き換えを新しい方から戻し、その後に足した行を捨てる。
    fn restore(&mut self, saved: Saved) {
        while self.undo.len() > saved.undo {
            match self.undo.pop().expect("the length is checked above") {
                Undo::Test(row, path, previous) => match previous {
                    Some(pat) => self.rows[row].tests.insert(path, pat),
                    None => self.rows[row].tests.remove(&path),
                },
                Undo::Name(row, path, previous) => match previous {
                    Some(pat) => self.rows[row].names.insert(path, pat),
                    None => self.rows[row].names.remove(&path),
                },
                Undo::Bound(row, previous) => {
                    self.rows[row].bound = previous;
                    None
                }
                Undo::Column(path, previous) => {
                    match previous {
                        Some(occ) => self.columns.insert(path, occ),
                        None => self.columns.remove(&path),
                    };
                    None
                }
            };
        }
        self.rows.truncate(saved.rows);
    }

    /// 行`row`の道`path`の欄。持たなければワイルドカードである。
    fn cell(&self, row: usize, path: &[u32]) -> Option<PatId> {
        let row = &self.rows[row];
        row.tests.get(path).or_else(|| row.names.get(path)).copied()
    }

    /// 行`row`から道`path`の欄を除く。
    fn take_cell(&mut self, row: usize, path: &[u32]) {
        if let Some(pat) = self.rows[row].tests.remove(path) {
            self.undo.push(Undo::Test(row, path.to_vec(), Some(pat)));
        }
        if let Some(pat) = self.rows[row].names.remove(path) {
            self.undo.push(Undo::Name(row, path.to_vec(), Some(pat)));
        }
    }

    /// `place`の、巻き戻せる形。置く道はどれも空いている。
    fn place(&mut self, body: &Body, hir: &HirProgram, row: usize, path: Vec<u32>, pat: PatId) {
        match place(body, hir, &mut self.rows[row], path.clone(), pat) {
            Some(Placed::Test) => self.undo.push(Undo::Test(row, path, None)),
            Some(Placed::Name) => self.undo.push(Undo::Name(row, path, None)),
            None => {}
        }
    }

    /// 行`row`の道`path`の欄がorパターンか。
    fn is_or(&self, body: &Body, hir: &HirProgram, row: usize, path: &[u32]) -> bool {
        matches!(
            cell_head(body, hir, self.rows[row].tests.get(path).copied()),
            Head::Or(_)
        )
    }

    /// 行`row`の名前`local`を出現`occ`に結ぶ。
    fn bind(&mut self, row: usize, local: LocalId, occ: OccId) {
        let previous = self.rows[row].bound;
        self.rows[row].bound = Some(self.tree.bind(local, occ, previous));
        self.undo.push(Undo::Bound(row, previous));
    }

    fn set_column(&mut self, path: Vec<u32>, occ: Option<OccId>) {
        let previous = match occ {
            Some(occ) => self.columns.insert(path.clone(), occ),
            None => self.columns.remove(&path),
        };
        self.undo.push(Undo::Column(path, previous));
    }

    /// 行`rows`の、道`path`の欄と列を除く。
    fn take_column(&mut self, rows: &[usize], path: &[u32]) {
        for &row in rows {
            self.take_cell(row, path);
        }
        self.set_column(path.to_vec(), None);
    }

    /// タグ `tag` のコンストラクタ (タプル) で、`path`の列を特殊化する。そのコンストラクタの行の欄はフィールドの
    /// パターンに、ワイルドカードの行の欄は `fields` の数のワイルドカードに置き換え、ほかのコンストラクタの行は落とす。
    /// フィールドの列の出現は`fields`である。残る行を行列の順に返す。
    fn specialize(
        &mut self,
        body: &Body,
        hir: &HirProgram,
        rows: impl IntoIterator<Item = usize>,
        path: &[u32],
        tag: u32,
        fields: &[OccId],
    ) -> Vec<usize> {
        let mut kept = Vec::new();
        for row in rows {
            let args = match cell_head(body, hir, self.cell(row, path)) {
                Head::Any => &[][..],
                other => match shape_args(hir, other, tag) {
                    Some(args) => args,
                    None => continue,
                },
            };
            self.take_cell(row, path);
            for (index, &arg) in args.iter().enumerate() {
                self.place(body, hir, row, field_path(path, index), arg);
            }
            kept.push(row);
        }
        self.set_column(path.to_vec(), None);
        for (index, &field) in fields.iter().enumerate() {
            self.set_column(field_path(path, index), Some(field));
        }
        kept
    }

    /// `path` の欄が `literal` の行とワイルドカードの行を残し、その欄と列を除いた行列。分かっているリテラルの列に使う。
    fn remove_column(
        &mut self,
        body: &Body,
        hir: &HirProgram,
        rows: &[usize],
        path: &[u32],
        literal: &Literal,
    ) -> Vec<usize> {
        let kept: Vec<usize> = rows
            .iter()
            .copied()
            .filter(|&row| match cell_head(body, hir, self.cell(row, path)) {
                Head::Any => true,
                Head::Literal(other) => other == literal,
                Head::Con(..) | Head::Tuple(_) => false,
                Head::Or(_) => unreachable!("or-patterns are expanded before the column is read"),
            })
            .collect();
        self.take_column(&kept, path);
        kept
    }

    /// すべてワイルドカードの行`row`の葉。欄の名前は、その欄の出現に結ぶ。
    fn leaf(&mut self, body: &Body, hir: &HirProgram, row: usize) -> Leaf {
        let state = &self.rows[row];
        let mut bound = state.bound;
        for (path, &pat) in &state.names {
            let occ = self.columns[path];
            for local in peel(body, hir, pat).1.iter() {
                bound = Some(self.tree.bind(local, occ, bound));
            }
        }
        Leaf {
            arm: state.arm,
            bound,
        }
    }
}

/// 道`path`の欄の`index`番目のフィールドの道。
fn field_path(path: &[u32], index: usize) -> Vec<u32> {
    let mut field = Vec::with_capacity(path.len() + 1);
    field.extend_from_slice(path);
    field.push(u32::try_from(index).expect("a pattern has fewer than 2^32 fields"));
    field
}

/// 道`path`の欄がorパターンの行`row`を、選択肢ごとの行にして`out`に足す。orパターンを囲む`as`の名前はここで
/// 出現`occ`を受ける。入れ子のorパターンも開く。新しい欄は選択肢のパターンなので、外の名前を2度受けない。
/// 選択肢の順は行の順に保つ。上の選択肢が先に当たるためである。
fn split_or(
    body: &Body,
    hir: &HirProgram,
    tree: &mut Tree,
    row: RowState,
    path: &[u32],
    occ: OccId,
    out: &mut Vec<RowState>,
) {
    let Some(&pat) = row.tests.get(path) else {
        out.push(row);
        return;
    };
    let (Head::Or(alternatives), binders) = peel(body, hir, pat) else {
        out.push(row);
        return;
    };
    let mut base = row;
    base.tests.remove(path);
    for local in binders.iter() {
        base.bound = Some(tree.bind(local, occ, base.bound));
    }
    for &alternative in alternatives {
        let mut alternative_row = base.clone();
        place(body, hir, &mut alternative_row, path.to_vec(), alternative);
        split_or(body, hir, tree, alternative_row, path, occ, out);
    }
}

/// 昇順の2つの添字の並びを、昇順に混ぜる。
fn merged<'a>(left: &'a [usize], right: &'a [usize]) -> impl Iterator<Item = usize> + 'a {
    let (mut l, mut r) = (0, 0);
    std::iter::from_fn(move || {
        if l < left.len() && (r == right.len() || left[l] < right[r]) {
            l += 1;
            Some(left[l - 1])
        } else if r < right.len() {
            r += 1;
            Some(right[r - 1])
        } else {
            None
        }
    })
}

/// 最初の行がすべてワイルドカードでガードを持つ行列の、ガードの節点の鎖。そうした行が続く間、行ごとにガードの節点を作り、
/// その腕の続く行 (orパターンのほかの選択肢)も飛ばす。ガードが偽なら同じ腕のほかの選択肢を試さないためである。節点と、
/// 残りの行の始まりの位置を返す。残りの行の決定木が、節点の偽の辺になる (docs/spec/core-ir.mdの「変換の規則」)。
fn guard_nodes(
    matrix: &mut Matrix,
    body: &Body,
    hir: &HirProgram,
    rows: &[usize],
) -> (Vec<Leaf>, usize) {
    let mut nodes = Vec::new();
    let mut at = 0;
    while let Some(&row) = rows.get(at)
        && matrix.rows[row].guard.is_some()
        && matrix.rows[row].tests.is_empty()
    {
        let arm = matrix.rows[row].arm;
        nodes.push(matrix.leaf(body, hir, row));
        at += 1;
        while rows
            .get(at)
            .is_some_and(|&next| matrix.rows[next].arm == arm)
        {
            at += 1;
        }
    }
    (nodes, at)
}

/// 決定木を作る作業。
enum Task<'p> {
    /// 行`rows` (行列の行の添字を、行列の順に並べたもの) の行列で、節点`id`から下を作る。
    Decide { id: DecisionId, rows: Vec<usize> },
    /// `switch`の場合の部分木を1つ作り終えた。行列を巻き戻し、次の場合を作る。
    Branch(Box<Branch<'p>>),
}

/// 作っている`switch`。場合を1つずつ、前の場合の部分木を作り終えてから作る。変数、配置、文字列の定数を作る順が、
/// 場合ごとに部分木を作り終える深さ優先の順になるためである。
struct Branch<'p> {
    id: DecisionId,
    /// 場合に入る前の行列。どの場合も、これに巻き戻してから作る。
    saved: Saved,
    column: Column,
    layout: Option<LayoutId>,
    /// 節点の行列の行。`wild`と`Heads`の行は、この中の位置である。
    rows: Vec<usize>,
    /// 列がワイルドカードの行。
    wild: Vec<usize>,
    heads: Heads<'p>,
    /// 次に作る場合。
    next: usize,
    cases: Vec<(CasePattern, Vec<VarId>, DecisionId)>,
    /// 作り終えたリテラルの場合の部分木。場合のパターンは部分木を作った後に作る。
    pending: Option<DecisionId>,
    default: Option<DecisionId>,
}

/// `switch`の場合の頭。
enum Heads<'p> {
    /// コンストラクタの列。タグの順の場合とその行と、型のコンストラクタの数。
    Tags {
        tags: Vec<(u32, Vec<usize>)>,
        constructors: usize,
    },
    /// リテラルの列。上の行から現れる順のリテラルとその行。
    Literals(Vec<(&'p Literal, Vec<usize>)>),
}

/// 決定木を出す作業。
enum Emission {
    /// 節点`id`から下を今のブロックに出す。
    Node(DecisionId),
    /// `target`があればそのブロックを開き、`step`を道に積んで、節点`next`から下を出す。
    Along {
        target: Option<BlockId>,
        step: Option<(VarId, Ctor, Vec<VarId>)>,
        next: DecisionId,
    },
    /// 道に積んだ`value`の段を降ろす。
    Leave(VarId),
    /// ガードの節点の鎖の下を出し終えた。`Path::built`と`Path::open`を鎖の前に戻す。
    GuardsEnd { outer: usize, opened: usize },
}

impl<'a> FnLowering<'a> {
    /// `match` を変換する。枝は枝の順に、そこへ向かうブロックがあるときだけ変換する。向かうブロックが1つなら
    /// そのブロックで、2つ以上ならラベルを置いたブロックで変換する (docs/spec/core-ir.md)。
    pub(super) fn lower_match(
        &mut self,
        scrutinee: ExprId,
        alias: Option<LocalId>,
        arms: &[MatchArm],
        exit: Exit,
    ) {
        let branches = arms
            .iter()
            .map(|arm| {
                let used = alias.filter(|&alias| {
                    self.uses(arm.body, alias)
                        || arm.guard.is_some_and(|guard| self.uses(guard, alias))
                });
                self.arm(arm.pat, arm.guard, used)
            })
            .collect();
        let labels = self.scrutinize(Scrutinee::Expr(scrutinee), branches, alias);
        for (arm, label) in arms.iter().zip(labels) {
            if let Some(args) = self.builder.resolve(label) {
                self.bind_arm(arm.pat, alias, args);
                self.tail_expr(arm.body, exit);
            }
        }
    }

    /// 値を調べるか分解する `let` と引数のパターン。枝が1つの `match` と同じに変換し、葉が1つなら今のブロックで、
    /// 2つ以上なら変数を引数にした続きのブロックで、後を続ける (docs/spec/core-ir.md)。
    pub(super) fn destructure(&mut self, pat: PatId, scrutinee: Scrutinee) {
        let previous = self.enter(self.ctx.body.pats[pat].range.start());
        self.destructure_here(pat, scrutinee);
        self.builder.set_at(previous);
    }

    /// `destructure`の本体。決定木の文と終端は、パターンの位置を持つ。
    fn destructure_here(&mut self, pat: PatId, scrutinee: Scrutinee) {
        let arm = self.arm(pat, None, None);
        let [label] = self.scrutinize(scrutinee, vec![arm], None)[..] else {
            unreachable!("one pattern has one label");
        };
        let args = self
            .builder
            .resolve(label)
            .expect("some exit of the value reaches its only pattern");
        self.bind_arm(pat, None, args);
    }

    /// パターンの変数 (と、渡されていれば `alias`) を、枝のラベルの引数の値に対応させる。
    fn bind_arm(&mut self, pat: PatId, alias: Option<LocalId>, args: Vec<Atom>) {
        let locals = self.ctx.body.pat_bindings(pat);
        let mut args = args.into_iter();
        for local in locals {
            let value = args.next().expect("one argument per pattern variable");
            self.bind_local(local, value);
        }
        if let Some(value) = args.next() {
            let alias = alias.expect("only an alias is passed after the pattern variables");
            self.bind_local(alias, value);
        }
    }

    /// パターン`pat`とガード`guard`の枝。`alias`は、枝が使うときだけ渡す`let x = S`の`x`で、ラベルはパターンの
    /// 変数の後にそれを受ける。
    fn arm(&mut self, pat: PatId, guard: Option<ExprId>, alias: Option<LocalId>) -> Arm {
        let params: Vec<VarInfo> = self
            .ctx
            .body
            .pat_bindings(pat)
            .into_iter()
            .chain(alias)
            .map(|local| self.local_info(local))
            .collect();
        Arm {
            pat,
            guard,
            label: self.builder.new_label(params),
            aliased: alias.is_some(),
        }
    }

    /// scrutinee を文脈 `Ctx::Match` で変換し、値の分からなかった枝の終わりで決定木を出す。枝のラベルを返す。
    /// 分からない枝の終わりが1つならそのブロックに戻り、出現のまま決定木を作るので、タプルのリテラルの要素はそのまま
    /// 決定木の列になる。2つ以上なら値を作って未知の値のラベルに集め、その引数で決定木を作る
    /// (docs/spec/core-ir.md)。
    fn scrutinize(
        &mut self,
        scrutinee: Scrutinee,
        arms: Vec<Arm>,
        alias: Option<LocalId>,
    ) -> Vec<Label> {
        // 値の分からない枝の終わりが2つ以上のときだけ、まとめるラベルの引数の Repr を引く。構造体の Repr は配置を表に入れる
        // ので、作らずに分解するだけのタプルの配置を表に入れないためである
        let merged = match &scrutinee {
            Scrutinee::Expr(expr) => Err(self.ty(*expr)),
            Scrutinee::Occ(_, repr, mark) => Ok((*repr, *mark)),
        };
        let labels = arms.iter().map(|arm| arm.label).collect();
        self.contexts.push(Ctx::Match(MatchCtx {
            arms,
            alias,
            unknown: Vec::new(),
        }));
        let ctx = CtxId(self.contexts.len() - 1);
        match scrutinee {
            Scrutinee::Expr(expr) => self.tail_expr(expr, Exit::Scrutinize(ctx)),
            Scrutinee::Occ(occ, _, _) => self.select(ctx, occ),
        }
        let mut unknown = mem::take(&mut self.match_ctx(ctx).unknown);
        let root = match unknown.len() {
            0 => None,
            1 => {
                let (block, occ) = unknown.pop().expect("one exit");
                self.builder.reopen(block);
                Some(occ)
            }
            _ => {
                let name = alias.map_or("c", |alias| self.ctx.body.locals[alias].name.as_str());
                let (repr, mark) = merged.unwrap_or_else(|ty| self.typed(ty));
                let merge = self.builder.new_label(vec![VarInfo::new(name, repr, mark)]);
                for (block, occ) in unknown {
                    self.builder.reopen(block);
                    let value = self.materialize(occ);
                    self.builder.jump(merge, vec![value]);
                }
                let args = self.builder.resolve(merge).expect("two exits reach it");
                let [value] = args[..] else {
                    unreachable!("the unknown label takes the value");
                };
                Some(self.occs.atom(value))
            }
        };
        if let Some(root) = root {
            let received = self.received(root, ctx);
            let attempt = Attempt::Full {
                received: &received,
            };
            let tree = self
                .decide(ctx, root, attempt)
                .expect("a full decision tree always exists");
            self.emit(tree, ctx, root, attempt);
        }
        labels
    }

    fn match_ctx(&mut self, ctx: CtxId) -> &mut MatchCtx {
        let Ctx::Match(context) = &mut self.contexts[ctx.0] else {
            unreachable!("the context matches data");
        };
        context
    }

    /// 根の出現`root`を調べる行列。`alias`を使う枝の行は、`alias`を`root`に結んで始める。以後`alias`はパターンの
    /// 名前と同じに扱われ、葉とガードの節点は束縛から引く。
    fn matrix(&mut self, ctx: CtxId, root: OccId) -> Matrix {
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        let context = self.match_ctx(ctx);
        let alias = context.alias;
        let mut matrix = Matrix {
            rows: Vec::with_capacity(context.arms.len()),
            columns: FxHashMap::default(),
            undo: Vec::new(),
            tree: Tree::new(),
        };
        matrix.columns.insert(Vec::new(), root);
        for (index, arm) in context.arms.iter().enumerate() {
            let bound = match alias {
                Some(alias) if arm.aliased => Some(matrix.tree.bind(alias, root, None)),
                _ => None,
            };
            let mut row = RowState {
                arm: index,
                guard: arm.guard,
                tests: BTreeMap::new(),
                names: BTreeMap::new(),
                bound,
            };
            place(body, hir, &mut row, Vec::new(), arm.pat);
            matrix.rows.push(row);
        }
        matrix
    }

    /// 文脈 `Ctx::Match` に枝の終わりの値を渡す。値を調べずに1つの枝に行き着けば、その枝のラベルへ向かい、コンストラクタは
    /// 作らない。行き着かなければ、今のブロックを開いたまま、値の分からない枝の終わりとして残す。
    pub(super) fn select_arm(&mut self, ctx: CtxId, occ: OccId) {
        match self.decide(ctx, occ, Attempt::Static) {
            Some(tree) => self.emit(tree, ctx, occ, Attempt::Static),
            None => {
                let block = self.builder.suspend();
                self.match_ctx(ctx).unknown.push((block, occ));
            }
        }
    }

    /// 出現の値のアトム。値をまだ作っていなければ、ここで作る。
    pub(super) fn materialize(&mut self, occ: OccId) -> Atom {
        self.materialize_once(occ, &mut Vec::new())
    }

    /// `built`は、今のブロックか、それを支配するブロックでもう作った`con`の命令とその値である。同じ値を何度
    /// 渡しても、`con`は1回だけ作る (docs/spec/core-ir.mdの「変換の規則」)。コンストラクタとフィールドのアトムとReprが同じ出現は、作る`con`の
    /// 命令も同じなので、型が違っても1つにまとめる。型引数が違う値や、引数のないコンストラクタを違う型でフィールドに
    /// 持つ値もここで1つになる。まとめるのは印が `unr` の出現だけで、`unr` でない出現は `built` に入れない。`unr` で
    /// ない値を2か所で使うと Perceus が `dup` し、`built` に入れると同じ形の `unr` の出現がその `con` を使い回すため
    /// である (docs/spec/core-ir.md の「translate が決める印」)。`unr` の値のフィールドも `unr` なので、フィールドを
    /// 先に作っても、まとめる値のフィールドは `built` から引くだけである。
    fn materialize_once(&mut self, occ: OccId, built: &mut Vec<(BuiltCon, Atom)>) -> Atom {
        match self.occs.node(occ) {
            OccNode::Atom(Atom::Var(var)) => match self.opened(var) {
                Some(opened) => self.materialize_once(opened, built),
                None => Atom::Var(var),
            },
            OccNode::Atom(atom) => atom,
            OccNode::Con {
                value: ConValue::Made(value),
                ..
            } => value,
            OccNode::Con {
                tag,
                fields,
                value,
                mark,
            } => {
                let args: Vec<Atom> = (0..fields.len)
                    .map(|index| {
                        let field = self.occs.fields(fields)[index];
                        self.materialize_once(field, built)
                    })
                    .collect();
                let (ctor, repr) = match value {
                    ConValue::Data(ctor, ty) => {
                        let layout = self.program.ctor(self.ctx.hir, self.ctx.store, ctor).layout;
                        (Ctor { layout, tag }, self.type_repr(ty))
                    }
                    ConValue::Tuple(ty) => {
                        let layout = self.program.tuple_layout(args.len());
                        (Ctor { layout, tag }, self.type_repr(ty))
                    }
                    ConValue::Opened(ctor, var) => (ctor, self.builder.repr(var)),
                    ConValue::Made(_) => unreachable!("a made value is returned above"),
                };
                let key = BuiltCon { ctor, args, repr };
                let shared = mark == Mark::Unr;
                if shared && let Some(&(_, atom)) = built.iter().find(|(done, _)| *done == key) {
                    return atom;
                }
                let atom = self.bind(
                    "d",
                    repr,
                    mark,
                    Rhs::Con {
                        ctor,
                        args: key.args.clone(),
                    },
                );
                if shared {
                    built.push((key, atom));
                }
                atom
            }
        }
    }

    /// 式の出現。scrutinee の位置にあるタプルのリテラルとコンストラクタの適用は、値を作らずに要素の出現を持つ。
    /// 要素は左から評価する (docs/spec/expressions.md の「関数適用」)。
    pub(super) fn occurrence(&mut self, id: ExprId) -> OccId {
        let body = self.ctx.body;
        let saturated = match &body.exprs[id].kind {
            ExprKind::Call { callee, args } => match body.exprs[*callee].kind {
                ExprKind::Path(Res::Item(ValueItem::Constructor(ctor)))
                    if self.ctx.hir[ctor].fields.len() == args.len() =>
                {
                    Some((ctor, args))
                }
                _ => None,
            },
            _ => None,
        };
        if let Some((ctor, args)) = saturated {
            let fields: Vec<OccId> = args.iter().map(|&arg| self.occurrence(arg)).collect();
            let ty = self.ty(id);
            return self.occs.con(
                self.ctx.hir[ctor].tag,
                &fields,
                ConValue::Data(ctor, ty),
                self.program.mark(self.ctx.hir, self.ctx.store, ty),
            );
        }
        match &body.exprs[id].kind {
            ExprKind::Annot { expr, .. } => self.occurrence(*expr),
            ExprKind::Tuple(elements) => {
                let fields: Vec<OccId> = elements
                    .iter()
                    .map(|&element| self.occurrence(element))
                    .collect();
                let ty = self.ty(id);
                self.occs.con(
                    TUPLE,
                    &fields,
                    ConValue::Tuple(ty),
                    self.program.mark(self.ctx.hir, self.ctx.store, ty),
                )
            }
            _ => {
                let atom = self.atom(id);
                self.occs.atom(atom)
            }
        }
    }

    /// アトムの出現を、分かっている範囲で開く。引数のないコンストラクタのタグと、同じ関数で `con` で作った変数は、
    /// 頭のコンストラクタが分かる。フィールドは開かずにアトムのまま持ち、決定木がその欄を選んだときに開く。
    /// 長い `con` の連なりで再帰しないためである。`con` で作った変数は `opens` が許すときだけ開く。
    fn expand(&mut self, occ: OccId, attempt: Attempt) -> OccId {
        match self.occs.node(occ) {
            OccNode::Atom(Atom::Tag(tag)) => {
                self.occs
                    .con(tag, &[], ConValue::Made(Atom::Tag(tag)), Mark::Unr)
            }
            OccNode::Atom(Atom::Var(var))
                if self.cons.contains_key(&var) && self.opens(var, attempt) =>
            {
                let known = &self.cons[&var];
                let mark = self.builder.mark(var);
                self.occs.con_of_atoms(
                    known.tag,
                    known.args.iter().copied(),
                    ConValue::Made(Atom::Var(var)),
                    mark,
                )
            }
            _ => occ,
        }
    }

    /// 行列から決定木を作る。最初の行がすべてワイルドカードなら葉にし、ガードを持てばガードの節点にする。そうでなければ、
    /// 最初の行で値を調べるいちばん左の欄を選ぶ。出現の頭が分かっていれば、その場でcaseを選んで続ける。
    /// `Attempt::Static`なら、値を調べる必要が出たところで`None`を返し、変数を作らない。行列は網羅性の検査を
    /// 通っていて、ガードのある行は値を覆わないので、空にならない (docs/spec/core-ir.mdの「変換の規則」)。
    /// 節点は作業の列の上で、親から子へ深さ優先に作る。`switch`の場合は前の場合の部分木を作り終えてから作るので、
    /// 変数、配置、文字列の定数を作る順は、場合ごとの部分木を順に作り終える順になる。
    fn decide(&mut self, ctx: CtxId, root: OccId, attempt: Attempt<'_>) -> Option<Tree> {
        let mut matrix = self.matrix(ctx, root);
        let id = matrix.tree.reserve();
        let mut work = vec![Task::Decide {
            id,
            rows: (0..matrix.rows.len()).collect(),
        }];
        while let Some(task) = work.pop() {
            match task {
                Task::Decide { id, rows } => {
                    self.decide_node(&mut matrix, &mut work, id, rows, attempt)?;
                }
                Task::Branch(branch) => {
                    matrix.restore(branch.saved);
                    self.next_case(&mut matrix, &mut work, branch);
                }
            }
        }
        Some(matrix.tree)
    }

    /// 節点`id`から、`switch`か葉に着くまでを作る。`switch`の場合は作業の列に積む。
    fn decide_node(
        &mut self,
        matrix: &mut Matrix,
        work: &mut Vec<Task<'a>>,
        mut id: DecisionId,
        mut rows: Vec<usize>,
        attempt: Attempt<'_>,
    ) -> Option<()> {
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        loop {
            let first = *rows.first().expect("type-checked patterns are exhaustive");
            let Some(path) = matrix.rows[first].tests.keys().next().cloned() else {
                if matrix.rows[first].guard.is_none() {
                    let leaf = matrix.leaf(body, hir, first);
                    matrix.tree.set(id, Node::Leaf(leaf));
                    return Some(());
                }
                // 静的な試みは葉を1つと仮定するので、何も作らずに諦める
                if matches!(attempt, Attempt::Static) {
                    return None;
                }
                let (nodes, at) = guard_nodes(matrix, body, hir, &rows);
                let next = matrix.tree.reserve();
                matrix.tree.set(id, Node::Guards { nodes, next });
                rows.drain(..at);
                id = next;
                continue;
            };
            // 列のorパターンは、何よりも先に選択肢ごとの行に開く。ほかの処理は`Or`を見ない。開いた行は行列の終わりに
            // 足し、orパターンでない行はそのまま使う
            if rows.iter().any(|&row| matrix.is_or(body, hir, row, &path)) {
                let occ = self.expand(matrix.columns[&path], attempt);
                let mut expanded = Vec::with_capacity(rows.len());
                for &row in &rows {
                    if !matrix.is_or(body, hir, row, &path) {
                        expanded.push(row);
                        continue;
                    }
                    let mut split = Vec::new();
                    let state = matrix.rows[row].clone();
                    split_or(body, hir, &mut matrix.tree, state, &path, occ, &mut split);
                    for state in split {
                        expanded.push(matrix.rows.len());
                        matrix.rows.push(state);
                    }
                }
                rows = expanded;
                continue;
            }
            let pat = matrix.rows[first].tests[&path];
            let occ = self.expand(matrix.columns[&path], attempt);
            // 変数のパターンはこの欄の出現を受け、以後はワイルドカードとして扱う
            for &row in &rows {
                if let Some(cell) = matrix.cell(row, &path) {
                    for local in peel(body, hir, cell).1.iter() {
                        matrix.bind(row, local, occ);
                    }
                }
            }
            let column = Column { occ, path };
            match (head(body, hir, pat), self.occs.node(occ)) {
                (Head::Con(..) | Head::Tuple(_), OccNode::Con { tag, fields, .. }) => {
                    let fields = self.occs.fields(fields).to_vec();
                    rows = matrix.specialize(body, hir, rows, &column.path, tag, &fields);
                }
                (Head::Literal(_), OccNode::Atom(Atom::Int(n))) => {
                    let literal = Literal::Int(n);
                    rows = matrix.remove_column(body, hir, &rows, &column.path, &literal);
                }
                _ if matches!(attempt, Attempt::Static) => return None,
                (Head::Tuple(elements), OccNode::Atom(value)) => {
                    let ctor = Ctor {
                        layout: self.program.tuple_layout(elements.len()),
                        tag: TUPLE,
                    };
                    (id, rows) = self.single(matrix, id, &rows, &column.path, ctor, value);
                }
                (Head::Con(ctor, _), OccNode::Atom(value)) if single_constructor(hir, ctor) => {
                    let ctor = self.program.ctor(hir, self.ctx.store, ctor);
                    (id, rows) = self.single(matrix, id, &rows, &column.path, ctor, value);
                }
                (Head::Con(ctor, _), OccNode::Atom(_)) => {
                    self.switch_constructors(matrix, work, id, rows, column, ctor);
                    return Some(());
                }
                (Head::Literal(_), OccNode::Atom(_)) => {
                    self.compare_literals(matrix, work, id, rows, column);
                    return Some(());
                }
                (Head::Literal(_), OccNode::Con { .. }) => {
                    unreachable!("a literal pattern never meets a constructor")
                }
                (Head::Any, _) => unreachable!("the chosen column is not a wildcard"),
                (Head::Or(_), _) => unreachable!("or-patterns are expanded above"),
            }
        }
    }

    /// コンストラクタが1つだけの型 (タプルを含む) の欄。値を調べずに `unpack` で分解する (docs/spec/core-ir.md)。
    /// 節点`id`を`unpack`にし、その下の節点と行を返す。
    fn single(
        &mut self,
        matrix: &mut Matrix,
        id: DecisionId,
        rows: &[usize],
        path: &[u32],
        ctor: Ctor,
        value: Atom,
    ) -> (DecisionId, Vec<usize>) {
        // フィールドを持つ値は定数にならない。パターンが型をその data かタプルに決めるので、値の Repr は `obj` か
        // 構造体である。構造体の値を分けるのはいつも `unpack` で、フィールドの Repr はパターンの型、つまり形の
        // フィールドの型から決まる (docs/spec/core-ir.md の「構造体にする型」)
        let Atom::Var(value) = value else {
            unreachable!("a value with fields is a variable")
        };
        let fields = self.field_vars(rows.iter().map(|&row| matrix.cell(row, path)), ctor.tag);
        let occs: Vec<OccId> = fields
            .iter()
            .map(|&field| self.occs.atom(Atom::Var(field)))
            .collect();
        let rows = matrix.specialize(
            self.ctx.body,
            self.ctx.hir,
            rows.iter().copied(),
            path,
            ctor.tag,
            &occs,
        );
        let next = matrix.tree.reserve();
        matrix.tree.set(
            id,
            Node::Unpack {
                value,
                ctor,
                fields,
                next,
            },
        );
        (next, rows)
    }

    /// コンストラクタの欄。欄に現れるコンストラクタの case と、現れないコンストラクタがあればそれを受ける `default`
    /// を持つ `switch` にする。現れないコンストラクタは、どれもワイルドカードの行だけの同じ行列に進むので、1つの
    /// `default` にまとめる。
    fn switch_constructors(
        &mut self,
        matrix: &mut Matrix,
        work: &mut Vec<Task<'a>>,
        id: DecisionId,
        rows: Vec<usize>,
        column: Column,
        ctor: ConstructorId,
    ) {
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        let TypeDefKind::Data { constructors } = &hir[hir[ctor].ty].kind else {
            unreachable!("constructor patterns belong to data types")
        };
        let layout = self.program.data_layout(hir, self.ctx.store, hir[ctor].ty);
        // タグの定数は `expand` が開くので、`switch` で調べる値は変数である
        debug_assert!(
            matches!(self.occs.as_atom(column.occ), Some(Atom::Var(_))),
            "a switched constructor value is a variable"
        );
        // 行は一度の走査で、タグごとの仲間とワイルドカードに分ける。仲間でもワイルドカードでもない行は、
        // `shape_args`と`head`がワイルドカードか別のタグを返すことに依って、特殊化でも落ちる。orパターンは
        // `decide`が先に開くので、ここには来ない。
        let mut by_tag: FxHashMap<u32, Vec<usize>> = FxHashMap::default();
        let mut wild = Vec::new();
        for (at, &row) in rows.iter().enumerate() {
            match cell_head(body, hir, matrix.cell(row, &column.path)) {
                Head::Con(other, _) => by_tag.entry(hir[other].tag).or_default().push(at),
                Head::Any => wild.push(at),
                Head::Tuple(_) | Head::Literal(_) => {}
                Head::Or(_) => unreachable!("or-patterns are expanded before the column is read"),
            }
        }
        #[expect(clippy::disallowed_methods, reason = "直後に整列する")]
        let mut tags: Vec<u32> = by_tag.keys().copied().collect();
        tags.sort_unstable();
        let tags = tags
            .into_iter()
            .map(|tag| (tag, by_tag.remove(&tag).expect("a tag of the column")))
            .collect();
        let branch = Branch {
            id,
            saved: matrix.save(),
            column,
            layout: Some(layout),
            rows,
            wild,
            heads: Heads::Tags {
                tags,
                constructors: constructors.len(),
            },
            next: 0,
            cases: Vec::new(),
            pending: None,
            default: None,
        };
        self.next_case(matrix, work, Box::new(branch));
    }

    /// リテラルの欄。上の行から現れる異なるリテラルの順に case を並べた1つの `switch` にする。リテラルは無限にあるので、
    /// 網羅性の検査を通った行列では `default` の行列が空にならない (docs/spec/exhaustiveness.md)。
    fn compare_literals(
        &mut self,
        matrix: &mut Matrix,
        work: &mut Vec<Task<'a>>,
        id: DecisionId,
        rows: Vec<usize>,
        column: Column,
    ) {
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        let mut literals: Vec<(&Literal, Vec<usize>)> = Vec::new();
        let mut slots: FxHashMap<&Literal, usize> = FxHashMap::default();
        let mut wild = Vec::new();
        for (at, &row) in rows.iter().enumerate() {
            match cell_head(body, hir, matrix.cell(row, &column.path)) {
                Head::Literal(literal) => {
                    let slot = *slots.entry(literal).or_insert_with(|| {
                        literals.push((literal, Vec::new()));
                        literals.len() - 1
                    });
                    literals[slot].1.push(at);
                }
                Head::Any => wild.push(at),
                Head::Con(..) | Head::Tuple(_) => {}
                Head::Or(_) => unreachable!("or-patterns are expanded before the column is read"),
            }
        }
        let branch = Branch {
            id,
            saved: matrix.save(),
            column,
            layout: None,
            rows,
            wild,
            heads: Heads::Literals(literals),
            next: 0,
            cases: Vec::new(),
            pending: None,
            default: None,
        };
        self.next_case(matrix, work, Box::new(branch));
    }

    /// `switch`の次の場合を作る。前の場合の部分木を作り終え、行列を巻き戻した所で呼ぶ。場合の行列に書き換え、
    /// 部分木を作る作業の下にこの`switch`の続きを積む。場合と`default`を作り終えたら節点を置く。
    fn next_case(
        &mut self,
        matrix: &mut Matrix,
        work: &mut Vec<Task<'a>>,
        mut branch: Box<Branch<'a>>,
    ) {
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        // リテラルの場合のパターンは、その部分木を作った後に作る。文字列の定数の表に入る順を保つためである
        if let Some(child) = branch.pending.take() {
            let Heads::Literals(literals) = &branch.heads else {
                unreachable!("only a literal case waits for its pattern")
            };
            let pattern = self.literal_pattern(literals[branch.next - 1].0);
            branch.cases.push((pattern, Vec::new(), child));
        }
        let complete = branch.default.is_some()
            || match &branch.heads {
                Heads::Tags { tags, constructors } => {
                    branch.next == tags.len() && branch.cases.len() == *constructors
                }
                Heads::Literals(_) => false,
            };
        if complete {
            let Branch {
                id,
                column,
                layout,
                cases,
                default,
                ..
            } = *branch;
            let scrutinee = self
                .occs
                .as_atom(column.occ)
                .expect("a switched value is an atom");
            matrix.tree.set(
                id,
                Node::Switch {
                    scrutinee,
                    layout,
                    cases,
                    default,
                },
            );
            return;
        }
        let path = branch.column.path.clone();
        let (rows, case) = match &branch.heads {
            Heads::Tags { tags, .. } if branch.next < tags.len() => {
                let (tag, members) = &tags[branch.next];
                let fields = self.field_vars(
                    members
                        .iter()
                        .map(|&at| matrix.cell(branch.rows[at], &path)),
                    *tag,
                );
                let occs: Vec<OccId> = fields
                    .iter()
                    .map(|&field| self.occs.atom(Atom::Var(field)))
                    .collect();
                let rows = merged(members, &branch.wild).map(|at| branch.rows[at]);
                let rows = matrix.specialize(body, hir, rows, &path, *tag, &occs);
                (rows, Some((CasePattern::Tag(*tag), fields)))
            }
            Heads::Literals(literals) if branch.next < literals.len() => {
                let rows: Vec<usize> = merged(&literals[branch.next].1, &branch.wild)
                    .map(|at| branch.rows[at])
                    .collect();
                matrix.take_column(&rows, &path);
                (rows, None)
            }
            // 列に現れないコンストラクタとリテラルは、ワイルドカードの行だけの行列に進む
            _ => {
                let rows: Vec<usize> = branch.wild.iter().map(|&at| branch.rows[at]).collect();
                matrix.take_column(&rows, &path);
                let child = matrix.tree.reserve();
                branch.default = Some(child);
                work.push(Task::Branch(branch));
                work.push(Task::Decide { id: child, rows });
                return;
            }
        };
        let child = matrix.tree.reserve();
        match case {
            Some((pattern, fields)) => branch.cases.push((pattern, fields, child)),
            None => branch.pending = Some(child),
        }
        branch.next += 1;
        work.push(Task::Branch(branch));
        work.push(Task::Decide { id: child, rows });
    }

    /// 決定木をブロックに出す。`switch` の行き先は case の順、`default` の順に作る。葉は、枝のパターンの変数と、
    /// 枝が使えば値全体 (`root`) を作り、枝が使わない値を drop して、枝のラベルへ向かう。節点は作業の列の上で
    /// 深さ優先に出し、道に積んだ段を降ろす作業は部分木の作業の下に積む。
    fn emit(&mut self, tree: Tree, ctx: CtxId, root: OccId, attempt: Attempt) {
        let Tree { mut nodes, bound } = tree;
        let mut work = vec![Emission::Node(Tree::ROOT)];
        while let Some(item) = work.pop() {
            match item {
                Emission::Node(id) => match nodes[id.0].take().expect("every node is built") {
                    Node::Switch {
                        scrutinee,
                        layout,
                        cases,
                        default,
                    } => {
                        debug_assert!(
                            !matches!(scrutinee, Atom::Var(var) if self.opened(var).is_some()),
                            "an opened value is not switched again"
                        );
                        let targets: Vec<BlockId> =
                            cases.iter().map(|_| self.builder.new_block()).collect();
                        let default_target = default.map(|_| self.builder.new_block());
                        let mut nexts = Vec::with_capacity(cases.len());
                        let cases = cases
                            .into_iter()
                            .zip(&targets)
                            .map(|((pattern, fields, next), &target)| {
                                let step = match (pattern, scrutinee, layout) {
                                    (CasePattern::Tag(tag), Atom::Var(value), Some(layout))
                                        if !fields.is_empty() =>
                                    {
                                        Some((value, Ctor { layout, tag }, fields.clone()))
                                    }
                                    _ => None,
                                };
                                nexts.push((next, step));
                                Case {
                                    patterns: vec![pattern],
                                    fields,
                                    target,
                                }
                            })
                            .collect();
                        self.builder.terminate(TermKind::Switch {
                            scrutinee,
                            layout,
                            cases,
                            default: default_target,
                        });
                        if let (Some(next), Some(target)) = (default, default_target) {
                            work.push(Emission::Along {
                                target: Some(target),
                                step: None,
                                next,
                            });
                        }
                        for ((next, step), target) in nexts.into_iter().zip(targets).rev() {
                            work.push(Emission::Along {
                                target: Some(target),
                                step,
                                next,
                            });
                        }
                    }
                    Node::Unpack {
                        value,
                        ctor,
                        fields,
                        next,
                    } => {
                        debug_assert!(
                            self.opened(value).is_none(),
                            "an opened value is not unpacked again"
                        );
                        let step = (value, ctor, fields.clone());
                        self.builder.emit(StmtKind::Unpack {
                            value,
                            ctor,
                            fields: eml_lir::Fields::every(fields),
                        });
                        work.push(Emission::Along {
                            target: None,
                            step: Some(step),
                            next,
                        });
                    }
                    Node::Leaf(leaf) => self.leaf(ctx, &bound, leaf, root, attempt),
                    // ガードの節点の鎖。道の上の変数をすべて開き、節点ごとにガードの関数を呼んで、真なら腕の葉へ進み、
                    // 偽の辺で次の節点を続ける。最後の偽の辺は`next`へ進む。開くので、ガードの呼び出しをまたいで生きる
                    // 持ち主はなく、`Lin`の欄と持ち主が同時に生きることもない。節点がガードに作った値は、偽の辺の先が
                    // すべて支配されるので、`next`を出し終えるまで`Path::built`に残す (docs/spec/core-ir.mdの「変換の規則」)
                    Node::Guards { nodes: chain, next } => {
                        let opened = mem::replace(&mut self.path.open, self.path.steps.len());
                        let outer = self.path.built.len();
                        for node in chain {
                            self.guard_node(ctx, &bound, node, root, attempt);
                        }
                        work.push(Emission::GuardsEnd { outer, opened });
                        work.push(Emission::Node(next));
                    }
                },
                Emission::Along { target, step, next } => {
                    if let Some(target) = target {
                        self.builder.reopen(target);
                    }
                    if let Some(value) = self.push_step(step) {
                        work.push(Emission::Leave(value));
                    }
                    work.push(Emission::Node(next));
                }
                Emission::Leave(value) => self.pop_step(value),
                Emission::GuardsEnd { outer, opened } => {
                    self.path.built.truncate(outer);
                    self.path.open = opened;
                }
            }
        }
    }

    /// 開ける値の`step`なら道に積み、積んだ値を返す。葉の`drop`は、枝が一部を受け取る値の欄を道からたどり、
    /// 受け取らない欄を手放す (docs/spec/core-ir.mdの「決定木の葉の`drop`」)。`unr`でない値は1つの列にしか現れない
    /// ので、1本の道で2度分けない。
    fn push_step(&mut self, step: Option<(VarId, Ctor, Vec<VarId>)>) -> Option<VarId> {
        let (value, ctor, fields) = step?;
        if self.builder.mark(value) == Mark::Unr {
            // 葉の`drop`は道に積んだ値の欄しかたどらない。`unr`の値の欄は`unr`で、手放すものを持たないので、
            // たどらなくてよい
            debug_assert!(
                fields
                    .iter()
                    .all(|&field| self.builder.mark(field) == Mark::Unr),
                "a `unr` value has only `unr` fields"
            );
            return None;
        }
        let at = self.path.steps.len();
        let previous = self.path.index.insert(value, at);
        debug_assert!(previous.is_none(), "a value is split once on a path");
        for &field in &fields {
            self.path.owner.insert(field, value);
        }
        let mark = self.builder.mark(value);
        let opened = self.occs.con_of_atoms(
            ctor.tag,
            fields.iter().map(|&field| Atom::Var(field)),
            ConValue::Opened(ctor, value),
            mark,
        );
        self.path.steps.push(Step { fields, opened });
        Some(value)
    }

    /// `push_step`が積んだ`value`の段を降ろす。
    fn pop_step(&mut self, value: VarId) {
        let step = self
            .path
            .steps
            .pop()
            .expect("the step pushed by `push_step`");
        for field in step.fields {
            self.path.owner.remove(&field);
        }
        self.path.index.remove(&value);
    }

    /// ガードの節点で開いた変数なら、その構築子の出現。欄はアトムのまま持ち、読む所がまたこの関数で開く
    /// (docs/spec/core-ir.mdの「変換の規則」)。
    fn opened(&self, var: VarId) -> Option<OccId> {
        let &at = self.path.index.get(&var)?;
        (at < self.path.open).then(|| self.path.steps[at].opened)
    }

    /// 葉。枝の名前 (パターンの変数と、枝が使えば`alias`)の値を作り、使わない値をdropして、枝のラベルへ向かう。
    /// 作った`unr`の値は、この葉を支配するブロックで作った値 (`Path::built`)と1つにまとめる。葉の後に出すブロックを
    /// この葉は支配しないので、ここで作った値は表から降ろす。
    fn leaf(&mut self, ctx: CtxId, bound: &[Bound], leaf: Leaf, root: OccId, attempt: Attempt) {
        let context = self.match_ctx(ctx);
        let alias = context.alias;
        let arm = &context.arms[leaf.arm];
        let (pat, label, aliased) = (arm.pat, arm.label, arm.aliased);
        let mut locals = self.ctx.body.pat_bindings(pat);
        locals.extend(alias.filter(|_| aliased));
        let first = first_bound(bound, leaf.bound);
        let mut built = mem::take(&mut self.path.built);
        let outer = built.len();
        let mut args = Vec::with_capacity(locals.len());
        for local in locals {
            let occ = *first
                .get(&local)
                .expect("every name of the arm is bound on the way to its leaf");
            args.push(self.materialize_once(occ, &mut built));
        }
        built.truncate(outer);
        self.path.built = built;
        // 値全体を受ける枝は値を使い切るので、dropするものはない。根をたどる手間も省ける
        if !aliased {
            self.drop_matched_away(root, bound, leaf.bound, attempt);
        }
        self.builder.jump(label, args);
    }

    /// ガードの節点を1つ出す。ガードの関数を呼び、真の辺に腕の葉を出して、偽の辺のブロックで終わる。ガードの引数に
    /// 作った値は`Path::built`に足すので、真の辺の葉も偽の辺の先も、同じ値を使う。
    fn guard_node(
        &mut self,
        ctx: CtxId,
        bound: &[Bound],
        node: Leaf,
        root: OccId,
        attempt: Attempt,
    ) {
        let guard = self.match_ctx(ctx).arms[node.arm]
            .guard
            .expect("a guard node belongs to a guarded arm");
        let (function, captured) = self.guard_function(guard);
        let first = first_bound(bound, node.bound);
        let mut built = mem::take(&mut self.path.built);
        let mut args = Vec::with_capacity(captured.len());
        for &local in &captured {
            let arg = match first.get(&local) {
                Some(&occ) => self.materialize_once(occ, &mut built),
                None => self.locals[&local],
            };
            args.push(arg);
        }
        self.path.built = built;
        // 呼び出しと`switch`はガードの式の位置を持ち、値を作る文と葉は`match`の位置のままである
        let previous = self.enter(self.ctx.body.exprs[guard].range.start());
        let result = self.bind(
            "c",
            Repr::Enum,
            Mark::Unr,
            Rhs::Call {
                call: Call::Direct(function, args),
                mask: Vec::new(),
            },
        );
        let layout = self
            .program
            .data_layout(self.ctx.hir, self.ctx.store, self.ctx.hir.lang.bool);
        let (on_false, on_true) = self.builder.branch_bool(result, layout);
        self.builder.set_at(previous);
        self.builder.reopen(on_true);
        self.leaf(ctx, bound, node, root, attempt);
        self.builder.reopen(on_false);
    }

    /// ガード`guard`を持ち上げた関数`<instance>$guardN`と、その捕まえる変数。ガードごとに1度だけ持ち上げる。捕まえる
    /// 変数は、ガードが使うガードの外の局所変数 (腕のパターンの変数を含む)で、ローカル関数はその持ち上げの捕まえる
    /// 変数に置き換え、変数の番号の順に並べる。どれも`Unr`なので、引数をそのまま渡し、呼び出しの後も使える。持ち上げた
    /// ローカル関数と同じく直接呼ばれるために生まれるので、内部の関数でない (docs/spec/core-ir.mdの「変換の規則」)。
    fn guard_function(&mut self, guard: ExprId) -> (FnIdx, Vec<LocalId>) {
        if let Some(lifted) = self.guards.get(&guard) {
            return lifted.clone();
        }
        let ctx = self.ctx;
        let name = format!("{}$guard{}", ctx.root_name, ctx.numbering.guards[guard]);
        let locals = lifted_captures(ctx.lifted, ctx.body.scope_captures(guard));
        let captured = ctx.typed_captures(self.program, &locals);
        debug_assert!(
            captured.iter().all(|&(_, _, mark)| mark == Mark::Unr),
            "a guard takes only unr values"
        );
        let ret = self.typed(self.ty(guard));
        let source =
            ctx.nested_source(self.program, SourceKind::Guard, ctx.body.exprs[guard].range);
        let function = self.program.reserve(captured.len());
        // ガードはそれを含む関数のrowで動くので、その関数と同じ印にする
        let core = FnLowering::new(ctx, &mut *self.program, self.yields).lower(
            &name,
            false,
            &captured,
            &[],
            guard,
            ret,
            source,
        );
        self.program.finish(function, core);
        self.guards.insert(guard, (function, locals.clone()));
        (function, locals)
    }

    /// 列の欄`cells`のうちタグ `tag` のコンストラクタ (タプル) の欄の、フィールドの変数。その位置を変数のパターンで受ける行が
    /// あれば、その変数の名前にする。Repr は、そのコンストラクタが最初に現れる行の引数のパターンの型から決める。
    /// 型検査は入れ子のパターンにも受けた値の型を記録し、case はどれかの行に現れるコンストラクタにだけ作るので、
    /// 引数のパターンはいつもある (docs/implementation/architecture.mdの「translate の組み立て」)。
    fn field_vars(&mut self, cells: impl Iterator<Item = Option<PatId>>, tag: u32) -> Vec<VarId> {
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        let shapes: Vec<&[PatId]> = cells
            .filter_map(|cell| shape_args(hir, cell_head(body, hir, cell), tag))
            .collect();
        let first = shapes
            .first()
            .expect("some row has the constructor of the case");
        first
            .iter()
            .enumerate()
            .map(|(index, &pat)| {
                let name = shapes
                    .iter()
                    .find_map(|args| first_binder(body, hir, args[index]))
                    .unwrap_or("x");
                let ty = self.pat_type(pat);
                let repr = self.type_repr(ty);
                self.builder.var(VarInfo::new(
                    name,
                    repr,
                    self.program.mark(self.ctx.hir, self.ctx.store, ty),
                ))
            })
            .collect()
    }

    /// 決定木が `con` で作った変数 `var` を開いて、引数を直接読むか。`unr` の変数はいつも開く。`unr` でない変数は、
    /// この検査が変数の唯一の使用で (`shared` に入っていない)、かつ葉が1つの静的な試みか、どの枝も受け取らないときだけ
    /// 開く。ある葉や別の制御の道が変数そのものを使い、ほかの葉が引数を読むと、`con` が生き残ったまま引数を2か所で使い、
    /// Perceus が `unr` でない値を `dup` するためである
    /// (docs/spec/core-ir.md の「translate が決める印」)。`con` の変数は、
    /// 局所変数に束縛しなければ、それを作った式の位置でだけ使われる。
    fn opens(&self, var: VarId, attempt: Attempt) -> bool {
        self.builder.mark(var) == Mark::Unr
            || !self.shared.contains(&var)
                && match attempt {
                    Attempt::Static => true,
                    Attempt::Full { received } => !received.contains(&var),
                }
    }

    /// 根の出現 `root` の中で、ある枝が受け取る `con` で作った変数。決定を作る前に、すべての枝のパターンを各位置に
    /// 照らして調べる。変数の位置かその祖先の位置を変数のパターンで受ける枝か、値全体を別名で受ける枝があれば、
    /// 変数は受け取られる。到達できるかは見ないので保守的である。部分行列でなくすべての枝を見るのは、変数を開く部分行列に
    /// 変数を受け取る枝が入らないことがあるためである (`match (p, n) with | (x, 0) -> take x | ((a, []), _) -> ..`)。
    /// 受け取られた変数は開かれないので、その下は調べない。パターンがもう届かない位置で、受け取られていない値の下も
    /// 調べない。どちらも長い `con` の連なりをたどらないためである。
    fn received(&self, root: OccId, ctx: CtxId) -> FxHashSet<VarId> {
        let Ctx::Match(context) = &self.contexts[ctx.0] else {
            unreachable!("the context matches data");
        };
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        let aliased = context.arms.iter().any(|arm| arm.aliased);
        let pats: Vec<PatId> = context.arms.iter().map(|arm| arm.pat).collect();
        let mut received = FxHashSet::default();
        let mut work = vec![(Item::Occ(root), pats, aliased)];
        while let Some((item, written, above)) = work.pop() {
            // orパターンは選択肢に平らにする。どれかの選択肢か`as`がこの位置を名前で受ければ、受け取られる
            let mut pats = Vec::with_capacity(written.len());
            let mut here = above;
            for pat in written {
                here |= flatten_alternatives(body, hir, pat, &mut pats);
            }
            let (tag, fields): (u32, Vec<Item>) = match self.occs.view(item) {
                OccNode::Con {
                    tag, fields, value, ..
                } => {
                    // 根は `occurrence` が作る式の出現か合流の変数で、`con` で作った変数の中身はアトムのまま積むので、
                    // `expand` が作る `Made` の出現はここに来ない。来れば、その変数を受け取るかを調べずに下へ進んでしまう
                    debug_assert!(
                        !matches!(value, ConValue::Made(_)),
                        "the root and the known arguments are not expanded"
                    );
                    let fields = self.occs.fields(fields);
                    (tag, fields.iter().map(|&field| Item::Occ(field)).collect())
                }
                OccNode::Atom(Atom::Var(var)) => match self.cons.get(&var) {
                    Some(_) if here => {
                        received.insert(var);
                        continue;
                    }
                    Some(known) => (
                        known.tag,
                        known.args.iter().map(|&arg| Item::Atom(arg)).collect(),
                    ),
                    None => continue,
                },
                OccNode::Atom(_) => continue,
            };
            if !here && pats.is_empty() {
                continue;
            }
            for (index, field) in fields.into_iter().enumerate() {
                let inner = pats
                    .iter()
                    .filter_map(|&pat| shape_args(hir, head(body, hir, pat), tag))
                    .map(|args| args[index])
                    .collect();
                work.push((field, inner, here));
            }
        }
        received
    }

    /// 決定木の葉で、枝が受け取らない`unr`でない値をdropする (docs/spec/core-ir.mdの「決定木の葉の`drop`」)。
    /// 根は、検査した値の出現から、決定が開いた頭の分かる値をたどって着く変数である。根から下へ、印が`unr`でなく
    /// ReprがRCの対象 (`unr`でないRCの葉を持つ構造体を含む) の値`v`ごとに決める。枝が`v`か`v`を中に持つ値を受け取る
    /// なら何もしない。枝が`v`から取り出した`unr`でない変数を束縛しないなら、`v`をdropする。そうでなければ枝は`v`の
    /// 一部を受け取るので、この道で`v`を分けた欄に同じ規則を当てる。`None`や`[]`と照合した欄は、ここでdropする。
    /// 残すと、最適化が`v`の`con`を開いた後に欄が持ち主のない変数になり、Perceusはそれを`decref`できない
    /// (docs/spec/core-ir.mdの「既知のコンストラクタ」)。枝が値全体を受け取るときは呼ばない。
    /// この道で分けた構造体は、枝が何も受け取らなくても欄ごとにたどる。構造体は開いた後に葉の変数の並びになり、
    /// `release`で解く物体がないためである (docs/spec/lir.mdの「構造体の形」)。
    fn drop_matched_away(
        &mut self,
        root: OccId,
        bound: &[Bound],
        chain: Option<BoundId>,
        attempt: Attempt,
    ) {
        let mut whole = FxHashSet::default();
        let mut kept = FxHashSet::default();
        let mut work: Vec<Item> = bound_occs(bound, chain).map(Item::Occ).collect();
        while let Some(item) = work.pop() {
            match self.resolve(item) {
                OccNode::Con { fields, value, .. } => {
                    if let ConValue::Made(made) = value {
                        work.push(Item::Atom(made));
                    }
                    work.extend(
                        self.occs
                            .fields(fields)
                            .iter()
                            .map(|&field| Item::Occ(field)),
                    );
                }
                // `unr` の変数は `unr` でない値を中に持たず、`unr` でない根を生かしておく理由にもならない
                OccNode::Atom(Atom::Var(var)) if self.builder.mark(var) != Mark::Unr => {
                    whole.insert(var);
                    kept.insert(var);
                    let mut child = var;
                    while let Some(&parent) = self.path.owner.get(&child) {
                        kept.insert(parent);
                        child = parent;
                    }
                    if let Some(known) = self.cons.get(&var)
                        && self.opens(var, attempt)
                    {
                        work.extend(known.args.iter().map(|&arg| Item::Atom(arg)));
                    }
                }
                OccNode::Atom(_) => {}
            }
        }
        // 左のフィールドから drop するよう、積む順を逆にする
        let mut work = vec![Item::Occ(root)];
        while let Some(item) = work.pop() {
            match self.resolve(item) {
                OccNode::Con { fields, .. } => work.extend(
                    self.occs
                        .fields(fields)
                        .iter()
                        .rev()
                        .map(|&field| Item::Occ(field)),
                ),
                // `unr`の変数は`unr`でない値を中に持たないので、下に手放すものはない。既知の構築子の欄をたどると、
                // `let`で入れ子に作った値の深さだけ葉ごとに歩き、腕の数と深さの積の時間になる
                OccNode::Atom(Atom::Var(var)) if self.builder.mark(var) == Mark::Unr => {}
                OccNode::Atom(Atom::Var(var)) => match self.cons.get(&var) {
                    Some(known) if self.opens(var, attempt) => {
                        work.extend(known.args.iter().rev().map(|&arg| Item::Atom(arg)));
                    }
                    // この道で分けた値のうち、枝が一部を受け取るものと構造体。道に積むのは`unr`でない値だけだが、
                    // `unr`の構造体は`unr`の欄しか持たず、手放すものがない
                    _ if !whole.contains(&var)
                        && self.path.index.contains_key(&var)
                        && (matches!(self.builder.repr(var), Repr::Struct(_))
                            || kept.contains(&var)) =>
                    {
                        let fields = &self.path.steps[self.path.index[&var]].fields;
                        work.extend(
                            fields
                                .iter()
                                .rev()
                                .map(|&field| Item::Atom(Atom::Var(field))),
                        );
                    }
                    _ => {
                        if self.builder.mark(var) != Mark::Unr
                            && self.program.rc_target(self.builder.repr(var))
                            && !kept.contains(&var)
                        {
                            self.bind("u", Repr::Unit, Mark::Unr, Rhs::Drop(Atom::Var(var)));
                        }
                    }
                },
                OccNode::Atom(_) => {}
            }
        }
    }

    /// 項目`item`の出現。開いた変数なら、その構築子の出現 (`opened`)。
    fn resolve(&self, item: Item) -> OccNode {
        match self.occs.view(item) {
            OccNode::Atom(Atom::Var(var)) => self
                .opened(var)
                .map_or(OccNode::Atom(Atom::Var(var)), |opened| {
                    self.occs.node(opened)
                }),
            other => other,
        }
    }

    /// 局所変数を受けるラベルの引数。
    fn local_info(&mut self, local: LocalId) -> VarInfo {
        let ty = *self
            .ctx
            .types
            .locals
            .get(local)
            .expect("every local is typed");
        let body = self.ctx.body;
        self.var_info(&body.locals[local].name, ty)
    }

    /// 式 `root` の中で局所変数 `local` を使うか。`let x = S; match x` の枝が `x` を使うかを決める。
    fn uses(&self, root: ExprId, local: LocalId) -> bool {
        let mut work = vec![root];
        while let Some(id) = work.pop() {
            if matches!(self.ctx.body.exprs[id].kind, ExprKind::Path(Res::Local(used)) if used == local)
            {
                return true;
            }
            self.ctx.body.walk_child_exprs(id, |child| work.push(child));
        }
        false
    }

    /// リテラルのパターンの case。`String` は文字列定数の表に入れる。
    fn literal_pattern(&mut self, literal: &Literal) -> CasePattern {
        match literal {
            Literal::Int(n) => CasePattern::Int(*n),
            Literal::Char(c) => CasePattern::Int(i64::from(u32::from(*c))),
            Literal::Byte(b) => CasePattern::Int(i64::from(*b)),
            Literal::String(text) => CasePattern::String(self.program.strings.intern(text)),
            Literal::Unit => unreachable!("`()` is a wildcard pattern, not a literal pattern"),
            Literal::Float(_) => unreachable!("HIR reports a floating-point literal pattern"),
        }
    }
}
