//! `match`、分解する `let`、分解する引数のパターンを決定木にし、ブロックに出す (docs/spec/core-ir.md)。
//! 値は出現 (`Occ`) で表し、頭のコンストラクタかリテラルが分かっている出現では、`switch` を出さずにその場で case を
//! 選ぶ。scrutinee は値をそのまま調べる文脈 (`Ctx::Match`) で変換する。枝の終わりの値が、値を調べずに1つの枝に行き着けば、
//! その枝のラベルへ直接向かう (case-of-case)。行き着かない枝の終わりだけを集め、そこで決定木を出す。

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

use super::types::mark;
use super::{Ctx, CtxId, Exit, FnLowering, lifted_captures};
use crate::builder::Label;

/// 値の出現 (docs/spec/core-ir.md)。`Con` は頭のコンストラクタが分かっている値で、タプルはタグ 0 の
/// コンストラクタである。値全体が要る葉でだけ値を作る。出現は型を持たない。値を作るときの Repr は `ConValue` から
/// 決まり、フィールドの変数の Repr はパターンの型から決まる (docs/implementation/architecture.md の
/// 「translate の組み立て」)。`Con` の `mark` は値を作るときの印で、検査した式の型か、開いた変数から決まる
/// (docs/spec/core-ir.md の「translate が決める印」)。引数の印の結びにすると、
/// `Option (List FileIn)` の `Some []` が `unr` になるためである。
#[derive(Clone)]
pub(super) enum Occ {
    Atom(Atom),
    Con {
        tag: u32,
        fields: Vec<Occ>,
        value: ConValue,
        mark: Mark,
    },
}

/// 頭の分かっている出現の値。まだ作っていない値は値の型を持ち、作るときに配置と Repr を引く。構造体にする型かどうかは
/// コンストラクタでなく型で決まり (docs/spec/core-ir.md の「構造体にする型」)、
/// 構造体の Repr を引くと配置も表に入る。決定木が値を作らずに枝を選べば、その配置は IR に現れないので表に入れない。
#[derive(Clone, Copy)]
pub(super) enum ConValue {
    Made(Atom),
    Data(ConstructorId, TypeId),
    Tuple(TypeId),
    /// ガードの節点が開いた変数(`Path`)。作るときは、その変数の構築子とReprと印で組み直す。
    Opened(Ctor, VarId),
}

/// 1つの葉で作った `con` の命令。同じ命令は同じ値を作るので、`unr` の値はこれで1つにまとめる。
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

/// scrutinee を値をそのまま調べる文脈。枝ごとのラベルと、値の分からなかった枝の終わりを持つ。
pub(super) struct MatchCtx {
    /// 枝の順のパターン。
    pats: Vec<PatId>,
    /// 枝の順のガード。
    guards: Vec<Option<ExprId>>,
    /// `let x = S`の直後の本体が`match x`である形の`x`。
    alias: Option<LocalId>,
    /// 枝のラベル。引数はパターンの変数 (`Body::pat_bindings` の順) で、`alias` を使う枝はその後に値全体を受ける。
    arms: Vec<Label>,
    /// 枝が、`let x = S` の直後の本体が `match x` である形の `x` を受けるか。
    passes_alias: Vec<bool>,
    /// 値の分からなかった枝の終わり。開いたままのブロックと、そこで渡す出現。
    unknown: Vec<(BlockId, Occ)>,
}

/// 調べる値の入り方。`match` と分解する `let` は式を、分解する引数は引数の変数を調べる。`Occ` の `Repr` と印は、
/// 値の分からない枝の終わりをまとめるラベルの引数に使う。
pub(super) enum Scrutinee {
    Expr(ExprId),
    Occ(Occ, Repr, Mark),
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

/// 決定木 (docs/spec/core-ir.md)。葉の `bound` は、パターンの変数とそれが受ける出現である。
enum Decision {
    Switch {
        scrutinee: Atom,
        layout: Option<LayoutId>,
        cases: Vec<(CasePattern, Vec<VarId>, Decision)>,
        default: Option<Box<Decision>>,
    },
    Unpack {
        value: VarId,
        ctor: Ctor,
        fields: Vec<VarId>,
        next: Box<Decision>,
    },
    Leaf {
        arm: usize,
        bound: Vec<(LocalId, Occ)>,
    },
    /// ガードの節点の鎖。節点`(arm, guard, bound)`を順に試し、腕`arm`のガード`guard`が真なら葉(`bound`は`Leaf`と
    /// 同じ)へ、偽なら次の節点へ進む。最後の節点が偽なら下の行の決定木`next`へ進む。
    Guards {
        nodes: Vec<GuardNode>,
        next: Box<Decision>,
    },
}

/// ガードの節点の、腕とガードと葉で束ねる変数。
type GuardNode = (usize, ExprId, Vec<(LocalId, Occ)>);

/// 決定木を出している道(docs/spec/core-ir.mdの「変換の規則」)。今のブロックまでに`switch`の場合と`unpack`で分けた
/// 開ける変数と、その構築子と欄の変数を、外から順に持つ。部分木の前に積み、後で降ろす。`open`は、ガードの節点が
/// 開いた道の長さである。開いた道の上の変数は、ガードの呼び出しの前に死んでいなければならないので、`emit`はその
/// 変数を名指さず、欄から組み直す。開ける変数は、欄の変数を持つ`unr`でない変数である。`unr`の変数は2つの列に
/// 現れて1本の道で2度分けられうるが、ガードの呼び出しをまたいで生きてよいので、道に積まない。葉の`drop`も道を読み、
/// 分けた値の欄から分けた値へさかのぼり、この道で分けた構造体を欄ごとに扱う。
#[derive(Default)]
pub(super) struct Path {
    steps: Vec<(VarId, Ctor, Vec<VarId>)>,
    index: FxHashMap<VarId, usize>,
    /// 道の上で分けた値の欄の変数から、分けた値への表。葉の`drop`が、枝の受けた変数を中に持つ値をたどるのに使う
    /// (docs/spec/core-ir.mdの「決定木の葉の`drop`」)。
    owner: FxHashMap<VarId, VarId>,
    open: usize,
}

/// 行列の欄。特殊化で増えたワイルドカードは、HIR のパターンを持たない。
#[derive(Clone, Copy)]
enum Cell {
    Pat(PatId),
    Any,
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
/// パターンが木を進める (docs/spec/core-ir.md の「変換の規則」)。名前は外の`as`から順に並ぶ。
fn peel<'a>(body: &'a Body, hir: &HirProgram, cell: Cell) -> (Head<'a>, Binders) {
    let mut binders = Binders::default();
    let Cell::Pat(mut pat) = cell else {
        return (Head::Any, binders);
    };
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

fn head<'a>(body: &'a Body, hir: &HirProgram, cell: Cell) -> Head<'a> {
    peel(body, hir, cell).0
}

fn single_constructor(hir: &HirProgram, ctor: ConstructorId) -> bool {
    matches!(&hir[hir[ctor].ty].kind, TypeDefKind::Data { constructors } if constructors.len() == 1)
}

/// パターンが値を調べるか分解するか。どちらもしなければ、値をそのまま局所変数に対応させればよく、決定木は要らない。
/// orパターンは、どれかの選択肢が値を調べるか分解するときだけそうする。どの選択肢も同じ局所変数を結ぶので、
/// `(k | k)`は引数をそのまま名前に対応させればよく、節の継続もその道で包む (docs/spec/core-ir.md の「変換の規則」)。
pub(super) fn destructures(body: &Body, hir: &HirProgram, pat: PatId) -> bool {
    match head(body, hir, Cell::Pat(pat)) {
        Head::Any => false,
        Head::Or(alternatives) => alternatives
            .iter()
            .any(|&alternative| destructures(body, hir, alternative)),
        Head::Con(..) | Head::Tuple(_) | Head::Literal(_) => true,
    }
}

/// パターンを、orパターンでない選択肢に平らにして`out`に足す。途中の`as`の名前を見たら真を返す。
fn flatten_alternatives(body: &Body, hir: &HirProgram, pat: PatId, out: &mut Vec<PatId>) -> bool {
    let (head, binders) = peel(body, hir, Cell::Pat(pat));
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
    let (head, binders) = peel(body, hir, Cell::Pat(pat));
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

#[derive(Clone)]
struct Row {
    cells: Vec<Cell>,
    arm: usize,
    guard: Option<ExprId>,
    /// これまでに通った欄で、変数のパターンが受けた出現。
    bound: Vec<(LocalId, Occ)>,
}

impl Row {
    /// `column` の欄を `cells` で置き換える。左から深さ優先で欄を選ぶので、フィールドは元の欄の位置に並べる。
    fn replace(&self, column: usize, cells: impl IntoIterator<Item = Cell>) -> Row {
        let mut row = self.clone();
        row.cells.splice(column..=column, cells);
        row
    }
}

/// `column` の出現を `fields` で置き換えた出現の列。
fn splice(occs: &[Occ], column: usize, fields: impl IntoIterator<Item = Occ>) -> Vec<Occ> {
    let mut occs = occs.to_vec();
    occs.splice(column..=column, fields);
    occs
}

impl FnLowering<'_> {
    /// `match` を変換する。枝は枝の順に、そこへ向かうブロックがあるときだけ変換する。向かうブロックが1つなら
    /// そのブロックで、2つ以上ならラベルを置いたブロックで変換する (docs/spec/core-ir.md)。
    pub(super) fn lower_match(
        &mut self,
        scrutinee: ExprId,
        alias: Option<LocalId>,
        arms: &[MatchArm],
        exit: Exit,
    ) {
        let pats = arms.iter().map(|arm| arm.pat).collect();
        let guards = arms.iter().map(|arm| arm.guard).collect();
        let passes_alias = arms
            .iter()
            .map(|arm| alias.is_some_and(|alias| self.uses(arm.body, alias)))
            .collect();
        let labels = self.scrutinize(
            Scrutinee::Expr(scrutinee),
            pats,
            guards,
            alias,
            passes_alias,
        );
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
        let [label] = self.scrutinize(scrutinee, vec![pat], vec![None], None, vec![false])[..]
        else {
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

    /// scrutinee を文脈 `Ctx::Match` で変換し、値の分からなかった枝の終わりで決定木を出す。枝のラベルを返す。
    /// 分からない枝の終わりが1つならそのブロックに戻り、出現のまま決定木を作るので、タプルのリテラルの要素はそのまま
    /// 決定木の列になる。2つ以上なら値を作って未知の値のラベルに集め、その引数で決定木を作る
    /// (docs/spec/core-ir.md)。
    fn scrutinize(
        &mut self,
        scrutinee: Scrutinee,
        pats: Vec<PatId>,
        guards: Vec<Option<ExprId>>,
        alias: Option<LocalId>,
        passes_alias: Vec<bool>,
    ) -> Vec<Label> {
        // 値の分からない枝の終わりが2つ以上のときだけ、まとめるラベルの引数の Repr を引く。構造体の Repr は配置を表に入れる
        // ので、作らずに分解するだけのタプルの配置を表に入れないためである
        let merged = match &scrutinee {
            Scrutinee::Expr(expr) => Err(self.ty(*expr)),
            Scrutinee::Occ(_, repr, mark) => Ok((*repr, *mark)),
        };
        let arms: Vec<Label> = pats
            .iter()
            .zip(&passes_alias)
            .map(|(&pat, &passes)| {
                let mut params: Vec<VarInfo> = self
                    .ctx
                    .body
                    .pat_bindings(pat)
                    .into_iter()
                    .map(|local| self.local_info(local))
                    .collect();
                if passes {
                    params.push(self.local_info(alias.expect("only an alias is passed")));
                }
                self.builder.new_label(params)
            })
            .collect();
        self.contexts.push(Ctx::Match(MatchCtx {
            pats,
            guards,
            alias,
            arms: arms.clone(),
            passes_alias,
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
                Some(Occ::Atom(value))
            }
        };
        if let Some(root) = root {
            let received = self.received(&root, ctx);
            let attempt = Attempt::Full {
                received: &received,
            };
            let rows = self.rows(ctx);
            let decision = self
                .decide(std::slice::from_ref(&root), rows, attempt)
                .expect("a full decision tree always exists");
            self.emit(decision, ctx, &root, attempt);
        }
        arms
    }

    fn match_ctx(&mut self, ctx: CtxId) -> &mut MatchCtx {
        let Ctx::Match(context) = &mut self.contexts[ctx.0] else {
            unreachable!("the context matches data");
        };
        context
    }

    fn rows(&mut self, ctx: CtxId) -> Vec<Row> {
        let context = self.match_ctx(ctx);
        context
            .pats
            .iter()
            .zip(&context.guards)
            .enumerate()
            .map(|(arm, (&pat, &guard))| Row {
                cells: vec![Cell::Pat(pat)],
                arm,
                guard,
                bound: Vec::new(),
            })
            .collect()
    }

    /// 文脈 `Ctx::Match` に枝の終わりの値を渡す。値を調べずに1つの枝に行き着けば、その枝のラベルへ向かい、コンストラクタは
    /// 作らない。行き着かなければ、今のブロックを開いたまま、値の分からない枝の終わりとして残す。
    pub(super) fn select_arm(&mut self, ctx: CtxId, occ: Occ) {
        let rows = self.rows(ctx);
        match self.decide(std::slice::from_ref(&occ), rows, Attempt::Static) {
            Some(leaf) => self.emit(leaf, ctx, &occ, Attempt::Static),
            None => {
                let block = self.builder.suspend();
                self.match_ctx(ctx).unknown.push((block, occ));
            }
        }
    }

    /// 出現の値のアトム。値をまだ作っていなければ、ここで作る。
    pub(super) fn materialize(&mut self, occ: Occ) -> Atom {
        self.materialize_once(&occ, &mut Vec::new())
    }

    /// `built` は、同じ葉でもう作った `con` の命令とその値である。葉が同じ値を何度渡しても、`con` は1回だけ作る
    /// (docs/spec/core-ir.md の「変換の規則」)。コンストラクタとフィールドのアトムと Repr が同じ出現は、作る `con` の
    /// 命令も同じなので、型が違っても1つにまとめる。型引数が違う値や、引数のないコンストラクタを違う型でフィールドに
    /// 持つ値もここで1つになる。まとめるのは印が `unr` の出現だけで、`unr` でない出現は `built` に入れない。`unr` で
    /// ない値を2か所で使うと Perceus が `dup` し、`built` に入れると同じ形の `unr` の出現がその `con` を使い回すため
    /// である (docs/spec/core-ir.md の「translate が決める印」)。`unr` の値のフィールドも `unr` なので、フィールドを
    /// 先に作っても、まとめる値のフィールドは `built` から引くだけである。
    fn materialize_once(&mut self, occ: &Occ, built: &mut Vec<(BuiltCon, Atom)>) -> Atom {
        match occ {
            Occ::Atom(Atom::Var(var)) => match self.opened(*var) {
                Some(opened) => self.materialize_once(&opened, built),
                None => Atom::Var(*var),
            },
            Occ::Atom(atom) => *atom,
            Occ::Con {
                value: ConValue::Made(value),
                ..
            } => *value,
            Occ::Con {
                tag,
                fields,
                value,
                mark,
            } => {
                let args: Vec<Atom> = fields
                    .iter()
                    .map(|field| self.materialize_once(field, built))
                    .collect();
                let (ctor, repr) = match *value {
                    ConValue::Data(ctor, ty) => {
                        let layout = self.program.ctor(self.ctx.hir, self.ctx.store, ctor).layout;
                        (Ctor { layout, tag: *tag }, self.type_repr(ty))
                    }
                    ConValue::Tuple(ty) => {
                        let layout = self.program.tuple_layout(args.len());
                        (Ctor { layout, tag: *tag }, self.type_repr(ty))
                    }
                    ConValue::Opened(ctor, var) => (ctor, self.builder.repr(var)),
                    ConValue::Made(_) => unreachable!("a made value is returned above"),
                };
                let key = BuiltCon { ctor, args, repr };
                let shared = *mark == Mark::Unr;
                if shared && let Some(&(_, atom)) = built.iter().find(|(done, _)| *done == key) {
                    return atom;
                }
                let atom = self.bind(
                    "d",
                    repr,
                    *mark,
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
    pub(super) fn occurrence(&mut self, id: ExprId) -> Occ {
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
            let fields = args.iter().map(|&arg| self.occurrence(arg)).collect();
            let ty = self.ty(id);
            return Occ::Con {
                tag: self.ctx.hir[ctor].tag,
                fields,
                value: ConValue::Data(ctor, ty),
                mark: mark(self.ctx.store, ty, self.ctx.hir),
            };
        }
        match &body.exprs[id].kind {
            ExprKind::Annot { expr, .. } => self.occurrence(*expr),
            ExprKind::Tuple(elements) => {
                let fields = elements
                    .iter()
                    .map(|&element| self.occurrence(element))
                    .collect();
                let ty = self.ty(id);
                Occ::Con {
                    tag: TUPLE,
                    fields,
                    value: ConValue::Tuple(ty),
                    mark: mark(self.ctx.store, ty, self.ctx.hir),
                }
            }
            _ => Occ::Atom(self.atom(id)),
        }
    }

    /// アトムの出現を、分かっている範囲で開く。引数のないコンストラクタのタグと、同じ関数で `con` で作った変数は、
    /// 頭のコンストラクタが分かる。フィールドは開かずにアトムのまま持ち、決定木がその欄を選んだときに開く。
    /// 長い `con` の連なりで再帰しないためである。`con` で作った変数は `opens` が許すときだけ開く。
    fn expand(&self, occ: Occ, attempt: Attempt) -> Occ {
        match occ {
            Occ::Atom(Atom::Tag(tag)) => Occ::Con {
                tag,
                fields: Vec::new(),
                value: ConValue::Made(Atom::Tag(tag)),
                mark: Mark::Unr,
            },
            Occ::Atom(Atom::Var(var)) => match self.cons.get(&var) {
                Some(known) if self.opens(var, attempt) => Occ::Con {
                    tag: known.tag,
                    fields: known.args.iter().map(|&arg| Occ::Atom(arg)).collect(),
                    value: ConValue::Made(Atom::Var(var)),
                    mark: self.builder.mark(var),
                },
                _ => Occ::Atom(Atom::Var(var)),
            },
            other => other,
        }
    }

    /// 行列から決定木を作る。最初の行がすべてワイルドカードなら葉にし、ガードを持てばガードの節点にする。そうでなければ、
    /// 最初の行で値を調べるいちばん左の欄を選ぶ。出現の頭が分かっていれば、その場でcaseを選んで続ける。
    /// `Attempt::Static`なら、値を調べる必要が出たところで`None`を返し、変数を作らない。行列は網羅性の検査を
    /// 通っていて、ガードのある行は値を覆わないので、空にならない(docs/spec/core-ir.mdの「変換の規則」)。
    fn decide(&mut self, occs: &[Occ], mut rows: Vec<Row>, attempt: Attempt) -> Option<Decision> {
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        let first = rows.first().expect("type-checked patterns are exhaustive");
        let Some(column) = first
            .cells
            .iter()
            .position(|&cell| !matches!(head(body, hir, cell), Head::Any))
        else {
            if first.guard.is_some() {
                return self.guarded(occs, rows, attempt);
            }
            return Some(leaf(body, hir, occs, rows.swap_remove(0)));
        };
        // 列のorパターンは、何よりも先に選択肢ごとの行に開く。ほかの処理は`Or`を見ない
        if rows
            .iter()
            .any(|row| matches!(head(body, hir, row.cells[column]), Head::Or(_)))
        {
            let occ = self.expand(occs[column].clone(), attempt);
            let mut expanded = Vec::with_capacity(rows.len());
            for row in &rows {
                split_or(body, hir, row, column, &occ, &mut expanded);
            }
            return self.decide(occs, expanded, attempt);
        }
        let cell = first.cells[column];
        let occ = self.expand(occs[column].clone(), attempt);
        // 変数のパターンはこの欄の出現を受け、以後はワイルドカードとして扱う
        for row in &mut rows {
            for local in peel(body, hir, row.cells[column]).1.iter() {
                row.bound.push((local, occ.clone()));
            }
        }
        match (head(body, hir, cell), occ) {
            (Head::Con(..) | Head::Tuple(_), Occ::Con { tag, fields, .. }) => {
                let rows = specialize(body, hir, &rows, column, tag, fields.len());
                self.decide(&splice(occs, column, fields), rows, attempt)
            }
            (Head::Literal(_), Occ::Atom(Atom::Int(n))) => {
                let literal = Literal::Int(n);
                let rows = remove_column(body, hir, &rows, column, Some(&literal));
                let remaining = splice(occs, column, []);
                self.decide(&remaining, rows, attempt)
            }
            _ if matches!(attempt, Attempt::Static) => None,
            (Head::Tuple(elements), Occ::Atom(value)) => {
                let ctor = Ctor {
                    layout: self.program.tuple_layout(elements.len()),
                    tag: TUPLE,
                };
                Some(self.single(occs, &rows, column, ctor, value, attempt))
            }
            (Head::Con(ctor, _), Occ::Atom(value)) if single_constructor(hir, ctor) => {
                let ctor = self.program.ctor(hir, self.ctx.store, ctor);
                Some(self.single(occs, &rows, column, ctor, value, attempt))
            }
            (Head::Con(ctor, _), Occ::Atom(value)) => {
                Some(self.switch_constructors(occs, &rows, column, ctor, value, attempt))
            }
            (Head::Literal(_), Occ::Atom(value)) => {
                Some(self.compare_literals(occs, &rows, column, value, attempt))
            }
            (Head::Literal(_), Occ::Con { .. }) => {
                unreachable!("a literal pattern never meets a constructor")
            }
            (Head::Any, _) => unreachable!("the chosen column is not a wildcard"),
            (Head::Or(_), _) => unreachable!("or-patterns are expanded above"),
        }
    }

    /// 最初の行がすべてワイルドカードでガードを持つ行列。そうした行が続く間、行ごとにガードの節点を作り、その腕の
    /// 続く行(orパターンのほかの選択肢)も飛ばす。ガードが偽なら同じ腕のほかの選択肢を試さないためである。残りの行の
    /// 決定木を、節点の偽の辺にする。静的な試みは葉を1つと仮定するので、何も作らずに諦める
    /// (docs/spec/core-ir.mdの「変換の規則」)。
    fn guarded(&mut self, occs: &[Occ], mut rows: Vec<Row>, attempt: Attempt) -> Option<Decision> {
        if matches!(attempt, Attempt::Static) {
            return None;
        }
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        let mut nodes = Vec::new();
        let mut at = 0;
        while let Some(row) = rows.get(at)
            && let Some(guard) = row.guard
            && row
                .cells
                .iter()
                .all(|&cell| matches!(head(body, hir, cell), Head::Any))
        {
            let arm = row.arm;
            let mut bound = row.bound.clone();
            bind_cells(body, hir, occs, row, &mut bound);
            nodes.push((arm, guard, bound));
            at += 1;
            while rows.get(at).is_some_and(|row| row.arm == arm) {
                at += 1;
            }
        }
        let rest = rows.split_off(at);
        let next = self.decide(occs, rest, attempt)?;
        Some(Decision::Guards {
            nodes,
            next: Box::new(next),
        })
    }

    /// コンストラクタが1つだけの型 (タプルを含む) の欄。値を調べずに `unpack` で分解する (docs/spec/core-ir.md)。
    fn single(
        &mut self,
        occs: &[Occ],
        rows: &[Row],
        column: usize,
        ctor: Ctor,
        value: Atom,
        attempt: Attempt,
    ) -> Decision {
        // フィールドを持つ値は定数にならない。パターンが型をその data かタプルに決めるので、値の Repr は `obj` か
        // 構造体である。構造体の値を分けるのはいつも `unpack` で、フィールドの Repr はパターンの型、つまり形の
        // フィールドの型から決まる (docs/spec/core-ir.md の「構造体にする型」)
        let Atom::Var(value) = value else {
            unreachable!("a value with fields is a variable")
        };
        let fields = self.field_vars(rows.iter(), column, ctor.tag);
        let rows = specialize(
            self.ctx.body,
            self.ctx.hir,
            rows,
            column,
            ctor.tag,
            fields.len(),
        );
        let field_occs = fields.iter().map(|&field| Occ::Atom(Atom::Var(field)));
        let next = self
            .decide(&splice(occs, column, field_occs), rows, attempt)
            .expect("a full decision tree always exists");
        Decision::Unpack {
            value,
            ctor,
            fields,
            next: Box::new(next),
        }
    }

    /// コンストラクタの欄。欄に現れるコンストラクタの case と、現れないコンストラクタがあればそれを受ける `default`
    /// を持つ `switch` にする。現れないコンストラクタは、どれもワイルドカードの行だけの同じ行列に進むので、1つの
    /// `default` にまとめる。
    fn switch_constructors(
        &mut self,
        occs: &[Occ],
        rows: &[Row],
        column: usize,
        ctor: ConstructorId,
        scrutinee: Atom,
        attempt: Attempt,
    ) -> Decision {
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        let TypeDefKind::Data { constructors } = &hir[hir[ctor].ty].kind else {
            unreachable!("constructor patterns belong to data types")
        };
        let layout = self.program.data_layout(hir, self.ctx.store, hir[ctor].ty);
        // タグの定数は `expand` が開くので、`switch` で調べる値は変数である
        debug_assert!(
            matches!(scrutinee, Atom::Var(_)),
            "a switched constructor value is a variable"
        );
        // 行は一度の走査で、タグごとの仲間とワイルドカードに分ける。仲間でもワイルドカードでもない行は、
        // `shape_args`と`head`がワイルドカードか別のタグを返すことに依って、特殊化でも落ちる。orパターンは
        // `decide`が先に開くので、ここには来ない。
        let mut by_tag: FxHashMap<u32, Vec<usize>> = FxHashMap::default();
        let mut wild = Vec::new();
        for (at, row) in rows.iter().enumerate() {
            match head(body, hir, row.cells[column]) {
                Head::Con(other, _) => by_tag.entry(hir[other].tag).or_default().push(at),
                Head::Any => wild.push(at),
                Head::Tuple(_) | Head::Literal(_) => {}
                Head::Or(_) => unreachable!("or-patterns are expanded before the column is read"),
            }
        }
        let mut tags: Vec<u32> = by_tag.keys().copied().collect();
        tags.sort_unstable();
        let mut cases = Vec::new();
        for tag in tags {
            let members = &by_tag[&tag];
            let fields = self.field_vars(members.iter().map(|&at| &rows[at]), column, tag);
            let specialized: Vec<Row> = merged(members, &wild)
                .map(|at| {
                    specialize_row(body, hir, &rows[at], column, tag, fields.len())
                        .expect("a member or a wildcard row")
                })
                .collect();
            let field_occs = fields.iter().map(|&field| Occ::Atom(Atom::Var(field)));
            let next = self
                .decide(&splice(occs, column, field_occs), specialized, attempt)
                .expect("a full decision tree always exists");
            cases.push((CasePattern::Tag(tag), fields, next));
        }
        let default = (cases.len() < constructors.len()).then(|| {
            let otherwise = remove_column(body, hir, rows, column, None);
            let next = self
                .decide(&splice(occs, column, []), otherwise, attempt)
                .expect("a full decision tree always exists");
            Box::new(next)
        });
        Decision::Switch {
            scrutinee,
            layout: Some(layout),
            cases,
            default,
        }
    }

    /// リテラルの欄。上の行から現れる異なるリテラルの順に case を並べた1つの `switch` にする。リテラルは無限にあるので、
    /// 網羅性の検査を通った行列では `default` の行列が空にならない (docs/spec/exhaustiveness.md)。
    fn compare_literals(
        &mut self,
        occs: &[Occ],
        rows: &[Row],
        column: usize,
        scrutinee: Atom,
        attempt: Attempt,
    ) -> Decision {
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        let remaining = splice(occs, column, []);
        let mut literals: Vec<(&Literal, Vec<usize>)> = Vec::new();
        let mut slots: FxHashMap<&Literal, usize> = FxHashMap::default();
        let mut wild = Vec::new();
        for (at, row) in rows.iter().enumerate() {
            match head(body, hir, row.cells[column]) {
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
        let mut cases = Vec::new();
        for (literal, members) in literals {
            let specialized: Vec<Row> = merged(&members, &wild)
                .map(|at| rows[at].replace(column, []))
                .collect();
            let next = self
                .decide(&remaining, specialized, attempt)
                .expect("a full decision tree always exists");
            cases.push((self.literal_pattern(literal), Vec::new(), next));
        }
        let otherwise = remove_column(body, hir, rows, column, None);
        let default = self
            .decide(&remaining, otherwise, attempt)
            .expect("a full decision tree always exists");
        Decision::Switch {
            scrutinee,
            layout: None,
            cases,
            default: Some(Box::new(default)),
        }
    }

    /// 決定木をブロックに出す。`switch` の行き先は case の順、`default` の順に作る。葉は、枝のパターンの変数と、
    /// 枝が使えば値全体 (`root`) を作り、枝が使わない値を drop して、枝のラベルへ向かう。
    fn emit(&mut self, decision: Decision, ctx: CtxId, root: &Occ, attempt: Attempt) {
        match decision {
            Decision::Switch {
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
                let default_target = default.as_ref().map(|_| self.builder.new_block());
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
                            pattern,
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
                for ((next, step), target) in nexts.into_iter().zip(targets) {
                    self.builder.reopen(target);
                    self.along(step, |this| this.emit(next, ctx, root, attempt));
                }
                if let (Some(next), Some(target)) = (default, default_target) {
                    self.builder.reopen(target);
                    self.emit(*next, ctx, root, attempt);
                }
            }
            Decision::Unpack {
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
                    fields,
                });
                self.along(Some(step), |this| this.emit(*next, ctx, root, attempt));
            }
            Decision::Leaf { arm, bound } => {
                self.leaf(ctx, arm, &bound, root, attempt, Vec::new());
            }
            Decision::Guards { nodes, next } => self.guards(ctx, nodes, *next, root, attempt),
        }
    }

    /// 開ける値の`step`なら道に積んで`f`を走らせ、降ろす。`unr`でない値は1つの列にしか現れないので、1本の道で
    /// 2度分けない。
    fn along(&mut self, step: Option<(VarId, Ctor, Vec<VarId>)>, f: impl FnOnce(&mut Self)) {
        let Some(step) = step else {
            f(self);
            return;
        };
        if self.builder.mark(step.0) == Mark::Unr {
            // 葉の`drop`は道に積んだ値の欄しかたどらない。`unr`の値の欄は`unr`で、手放すものを持たないので、
            // たどらなくてよい
            debug_assert!(
                step.2
                    .iter()
                    .all(|&field| self.builder.mark(field) == Mark::Unr),
                "a `unr` value has only `unr` fields"
            );
            f(self);
            return;
        }
        let value = step.0;
        let at = self.path.steps.len();
        let previous = self.path.index.insert(value, at);
        debug_assert!(previous.is_none(), "a value is split once on a path");
        for &field in &step.2 {
            self.path.owner.insert(field, value);
        }
        self.path.steps.push(step);
        f(self);
        let (_, _, fields) = self.path.steps.pop().expect("the step pushed above");
        for field in fields {
            self.path.owner.remove(&field);
        }
        self.path.index.remove(&value);
    }

    /// ガードの節点で開いた変数なら、その構築子の出現。欄はアトムのまま持ち、読む所がまたこの関数で開く
    /// (docs/spec/core-ir.mdの「変換の規則」)。
    fn opened(&self, var: VarId) -> Option<Occ> {
        let &at = self.path.index.get(&var)?;
        if at >= self.path.open {
            return None;
        }
        let (_, ctor, fields) = &self.path.steps[at];
        Some(Occ::Con {
            tag: ctor.tag,
            fields: fields
                .iter()
                .map(|&field| Occ::Atom(Atom::Var(field)))
                .collect(),
            value: ConValue::Opened(*ctor, var),
            mark: self.builder.mark(var),
        })
    }

    /// 葉。枝のパターンの変数と、枝が使えば値全体を作り、使わない値をdropして、枝のラベルへ向かう。`built`は、
    /// この葉を支配するブロックでもう作った値である(ガードの引数)。
    fn leaf(
        &mut self,
        ctx: CtxId,
        arm: usize,
        bound: &[(LocalId, Occ)],
        root: &Occ,
        attempt: Attempt,
        mut built: Vec<(BuiltCon, Atom)>,
    ) {
        let context = self.match_ctx(ctx);
        let (pat, label, passes) = (
            context.pats[arm],
            context.arms[arm],
            context.passes_alias[arm],
        );
        let mut args = Vec::new();
        for local in self.ctx.body.pat_bindings(pat) {
            let (_, occ) = bound
                .iter()
                .find(|(bound, _)| *bound == local)
                .expect("every pattern variable is bound on the way to its leaf");
            args.push(self.materialize_once(occ, &mut built));
        }
        if passes {
            args.push(self.materialize_once(root, &mut built));
        } else {
            self.drop_matched_away(root, bound, attempt);
        }
        self.builder.jump(label, args);
    }

    /// ガードの節点の鎖。道の上の変数をすべて開き、節点ごとにガードの関数を呼んで、真なら腕の葉へ進み、偽の辺で次の
    /// 節点を続ける。最後の偽の辺は`next`へ進む。節点の数だけ再帰しないので、鎖が長くてもRustのスタックを使わない。
    /// 開くので、ガードの呼び出しをまたいで生きる持ち主はなく、`Lin`の欄と持ち主が同時に生きることもない。ガードが
    /// 値全体の別名を使うなら、値をその節点で1度だけ作り、そこから先の節点と辺はそれを値全体とする
    /// (docs/spec/core-ir.mdの「変換の規則」)。
    fn guards(
        &mut self,
        ctx: CtxId,
        nodes: Vec<GuardNode>,
        next: Decision,
        root: &Occ,
        attempt: Attempt,
    ) {
        let opened = mem::replace(&mut self.path.open, self.path.steps.len());
        let mut whole = None;
        for (arm, guard, bound) in nodes {
            let made = self.guard_node(
                ctx,
                arm,
                guard,
                &bound,
                whole.as_ref().unwrap_or(root),
                attempt,
            );
            whole = made.map(Occ::Atom).or(whole);
        }
        self.emit(next, ctx, whole.as_ref().unwrap_or(root), attempt);
        self.path.open = opened;
    }

    /// ガードの節点を1つ出す。ガードの関数を呼び、真の辺に腕の葉を出して、偽の辺のブロックで終わる。引数と葉は同じ
    /// `built`の表で作るので、ガードに渡した値を葉も使う。ガードが値全体の別名を使うなら、ここで作った値全体を返す。
    fn guard_node(
        &mut self,
        ctx: CtxId,
        arm: usize,
        guard: ExprId,
        bound: &[(LocalId, Occ)],
        root: &Occ,
        attempt: Attempt,
    ) -> Option<Atom> {
        let alias = self.match_ctx(ctx).alias;
        let (function, captured) = self.guard_function(guard);
        let mut built = Vec::new();
        let mut whole = None;
        let mut args = Vec::with_capacity(captured.len());
        for &local in &captured {
            let arg = if Some(local) == alias {
                let value = self.materialize_once(root, &mut built);
                whole = Some(value);
                value
            } else if let Some((_, occ)) = bound.iter().find(|(bound, _)| *bound == local) {
                self.materialize_once(occ, &mut built)
            } else {
                self.locals[local]
            };
            args.push(arg);
        }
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
        let whole_occ = whole.map(Occ::Atom);
        self.builder.reopen(on_true);
        self.leaf(
            ctx,
            arm,
            bound,
            whole_occ.as_ref().unwrap_or(root),
            attempt,
            built,
        );
        self.builder.reopen(on_false);
        whole
    }

    /// ガード`guard`を持ち上げた関数`<instance>$guardN`と、その捕まえる変数。ガードごとに1度だけ持ち上げる。捕まえる
    /// 変数は、ガードが使うガードの外の局所変数(腕のパターンの変数を含む)で、ローカル関数はその持ち上げの捕まえる
    /// 変数に置き換え、変数の番号の順に並べる。どれも`Unr`なので、引数をそのまま渡し、呼び出しの後も使える。持ち上げた
    /// ローカル関数と同じく直接呼ばれるために生まれるので、内部の関数でない(docs/spec/core-ir.mdの「変換の規則」)。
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

    /// 欄 `column` のタグ `tag` のコンストラクタ (タプル) のフィールドの変数。その位置を変数のパターンで受ける行が
    /// あれば、その変数の名前にする。Repr は、そのコンストラクタが最初に現れる行の引数のパターンの型から決める。
    /// 型検査は入れ子のパターンにも受けた値の型を記録し、case はどれかの行に現れるコンストラクタにだけ作るので、
    /// 引数のパターンはいつもある (docs/implementation/architecture.md の「translate の組み立て」)。
    fn field_vars<'r>(
        &mut self,
        rows: impl Iterator<Item = &'r Row>,
        column: usize,
        tag: u32,
    ) -> Vec<VarId> {
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        let shapes: Vec<&[PatId]> = rows
            .filter_map(|row| shape_args(hir, head(body, hir, row.cells[column]), tag))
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
                    mark(self.ctx.store, ty, self.ctx.hir),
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
    fn received(&self, root: &Occ, ctx: CtxId) -> FxHashSet<VarId> {
        let Ctx::Match(context) = &self.contexts[ctx.0] else {
            unreachable!("the context matches data");
        };
        let body = self.ctx.body;
        let hir = self.ctx.hir;
        // ガードが別名を使っても、ガードの節点が値全体を作る(docs/spec/core-ir.mdの「translateが決める印」)
        let aliased = context.passes_alias.iter().any(|&passes| passes)
            || context.alias.is_some_and(|alias| {
                context
                    .guards
                    .iter()
                    .flatten()
                    .any(|&guard| self.uses(guard, alias))
            });
        let mut received = FxHashSet::default();
        let mut work = vec![(root.clone(), context.pats.clone(), aliased)];
        while let Some((occ, written, above)) = work.pop() {
            // orパターンは選択肢に平らにする。どれかの選択肢か`as`がこの位置を名前で受ければ、受け取られる
            let mut pats = Vec::with_capacity(written.len());
            let mut here = above;
            for pat in written {
                here |= flatten_alternatives(body, hir, pat, &mut pats);
            }
            let (tag, fields) = match occ {
                Occ::Con {
                    tag, fields, value, ..
                } => {
                    // 根は `occurrence` が作る式の出現か合流の変数で、`con` で作った変数の中身はアトムのまま積むので、
                    // `expand` が作る `Made` の出現はここに来ない。来れば、その変数を受け取るかを調べずに下へ進んでしまう
                    debug_assert!(
                        !matches!(value, ConValue::Made(_)),
                        "the root and the known arguments are not expanded"
                    );
                    (tag, fields)
                }
                Occ::Atom(Atom::Var(var)) => match self.cons.get(&var) {
                    Some(_) if here => {
                        received.insert(var);
                        continue;
                    }
                    Some(known) => (
                        known.tag,
                        known.args.iter().map(|&arg| Occ::Atom(arg)).collect(),
                    ),
                    None => continue,
                },
                Occ::Atom(_) => continue,
            };
            if !here && pats.is_empty() {
                continue;
            }
            for (index, field) in fields.into_iter().enumerate() {
                let inner = pats
                    .iter()
                    .filter_map(|&pat| shape_args(hir, head(body, hir, Cell::Pat(pat)), tag))
                    .map(|args| args[index])
                    .collect();
                work.push((field, inner, here));
            }
        }
        received
    }

    /// 決定木の葉で、枝が使わない値を drop する (docs/spec/core-ir.md の「決定木の葉の `drop`」)。
    /// 根は、検査した値の出現から、決定が開いた頭の分かる値をたどって着く変数である。
    /// 根 `v` を drop するのは、印が `unr` でなく Repr が RC の対象 (`unr` でない RC の葉を持つ構造体を含む) で、
    /// 枝が `v` から取り出した `unr` でない変数を束縛せず、`v` か `v` を中に持つ値も受け取らないときである。drop
    /// しないと、Perceus が `unr` でない値を `decref` する。枝が値全体を受け取るときは呼ばない。
    /// この道で分けた構造体は、枝が値ごと受け取らなければ、フィールドごとに同じ規則を当てる。構造体は開いた後に葉の
    /// 変数の並びになり、`release` で解く物体がないので、パターンが調べ尽くしたフィールド (`[]` の葉など) も明示の
    /// `drop` で手放す (docs/spec/lir.md の「構造体の形」)。
    fn drop_matched_away(&mut self, root: &Occ, bound: &[(LocalId, Occ)], attempt: Attempt) {
        let mut whole = FxHashSet::default();
        let mut kept = FxHashSet::default();
        let mut work: Vec<Occ> = bound.iter().map(|(_, occ)| occ.clone()).collect();
        while let Some(occ) = work.pop() {
            match self.resolve(occ) {
                Occ::Con { fields, value, .. } => {
                    if let ConValue::Made(made) = value {
                        work.push(Occ::Atom(made));
                    }
                    work.extend(fields);
                }
                // `unr` の変数は `unr` でない値を中に持たず、`unr` でない根を生かしておく理由にもならない
                Occ::Atom(Atom::Var(var)) if self.builder.mark(var) != Mark::Unr => {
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
                        work.extend(known.args.iter().map(|&arg| Occ::Atom(arg)));
                    }
                }
                Occ::Atom(_) => {}
            }
        }
        // 左のフィールドから drop するよう、積む順を逆にする
        let mut work = vec![root.clone()];
        while let Some(occ) = work.pop() {
            match self.resolve(occ) {
                Occ::Con { fields, .. } => work.extend(fields.into_iter().rev()),
                Occ::Atom(Atom::Var(var)) => match self.cons.get(&var) {
                    Some(known) if self.opens(var, attempt) => {
                        work.extend(known.args.iter().rev().map(|&arg| Occ::Atom(arg)));
                    }
                    // この道で分けた構造体。道に積むのは`unr`でない値だけだが、`unr`の構造体は`unr`の欄しか
                    // 持たず、手放すものがない
                    _ if !whole.contains(&var)
                        && self.path.index.contains_key(&var)
                        && matches!(self.builder.repr(var), Repr::Struct(_)) =>
                    {
                        let fields = &self.path.steps[self.path.index[&var]].2;
                        work.extend(
                            fields
                                .iter()
                                .rev()
                                .map(|&field| Occ::Atom(Atom::Var(field))),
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
                Occ::Atom(_) => {}
            }
        }
    }

    /// 出現`occ`が開いた変数なら、その構築子の出現(`opened`)。
    fn resolve(&self, occ: Occ) -> Occ {
        match occ {
            Occ::Atom(Atom::Var(var)) => self.opened(var).unwrap_or(occ),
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

/// 葉。最初の行の残りの変数を束縛する。
fn leaf(body: &Body, hir: &HirProgram, occs: &[Occ], mut row: Row) -> Decision {
    let mut bound = mem::take(&mut row.bound);
    bind_cells(body, hir, occs, &row, &mut bound);
    Decision::Leaf {
        arm: row.arm,
        bound,
    }
}

/// すべてワイルドカードの行`row`の欄の名前を、その欄の出現に結んで`bound`に足す。
fn bind_cells(
    body: &Body,
    hir: &HirProgram,
    occs: &[Occ],
    row: &Row,
    bound: &mut Vec<(LocalId, Occ)>,
) {
    for (&cell, occ) in row.cells.iter().zip(occs) {
        for local in peel(body, hir, cell).1.iter() {
            bound.push((local, occ.clone()));
        }
    }
}

/// タグ `tag` のコンストラクタ (タプル) で行列を特殊化する。そのコンストラクタの行はフィールドのパターンに、
/// ワイルドカードの行は `arity` 個のワイルドカードに置き換え、ほかのコンストラクタの行は落とす。
fn specialize(
    body: &Body,
    hir: &HirProgram,
    rows: &[Row],
    column: usize,
    tag: u32,
    arity: usize,
) -> Vec<Row> {
    rows.iter()
        .filter_map(|row| specialize_row(body, hir, row, column, tag, arity))
        .collect()
}

/// `specialize`の1行分。落とす行は`None`。
fn specialize_row(
    body: &Body,
    hir: &HirProgram,
    row: &Row,
    column: usize,
    tag: u32,
    arity: usize,
) -> Option<Row> {
    match head(body, hir, row.cells[column]) {
        Head::Any => Some(row.replace(column, (0..arity).map(|_| Cell::Any))),
        other => shape_args(hir, other, tag)
            .map(|args| row.replace(column, args.iter().map(|&arg| Cell::Pat(arg)))),
    }
}

/// 欄`column`がorパターンの行を、選択肢ごとの行にして`out`に足す。orパターンを囲む`as`の名前はここで
/// 出現`occ`を受ける。入れ子のorパターンも開く。新しい欄は選択肢のパターンなので、外の名前を2度受けない。
/// 選択肢の順は行の順に保つ。上の選択肢が先に当たるためである。
fn split_or(
    body: &Body,
    hir: &HirProgram,
    row: &Row,
    column: usize,
    occ: &Occ,
    out: &mut Vec<Row>,
) {
    let (Head::Or(alternatives), binders) = peel(body, hir, row.cells[column]) else {
        out.push(row.clone());
        return;
    };
    let mut base = row.clone();
    for local in binders.iter() {
        base.bound.push((local, occ.clone()));
    }
    for &alternative in alternatives {
        let mut alternative_row = base.clone();
        alternative_row.cells[column] = Cell::Pat(alternative);
        split_or(body, hir, &alternative_row, column, occ, out);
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

/// 欄 `column` が `literal` の行とワイルドカードの行を残し、その欄を除いた行列。`literal` が `None` ならワイルドカード
/// の行だけを残す。リテラルの case と、コンストラクタとリテラルの欄の `default` に使う。
fn remove_column(
    body: &Body,
    hir: &HirProgram,
    rows: &[Row],
    column: usize,
    literal: Option<&Literal>,
) -> Vec<Row> {
    rows.iter()
        .filter(|row| match head(body, hir, row.cells[column]) {
            Head::Any => true,
            Head::Literal(other) => Some(other) == literal,
            Head::Con(..) | Head::Tuple(_) => false,
            Head::Or(_) => unreachable!("or-patterns are expanded before the column is read"),
        })
        .map(|row| row.replace(column, []))
        .collect()
}
