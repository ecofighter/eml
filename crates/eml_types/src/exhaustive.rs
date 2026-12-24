//! パターンの網羅性と到達可能性の検査 (docs/spec/exhaustiveness.md)。型推論と使用回数のパスの後に、型付きHIRの
//! 上で別のパスとして動かす。アルゴリズムはMarangetのusefulnessで、行列を1回たどり、届かない行と漏れている値の
//! 例を同じたどりで求める。
//!
//! パターンはアリーナ(`Pats`)の節点で、行はセルのアリーナ(`Cells`)の中の持続する列である。列を1つ落とすのは
//! 後ろの列を指すだけで、特殊化は頭の引数を後ろの列の前に積むだけなので、行の写しはパターンを写さない。たどりは
//! フレームのスタックの上のループで、パターンの行列の深さはRustのスタックを使わない
//! (docs/implementation/architecture.mdの「再帰してよいデータ」)。

use std::iter;

use eml_diagnostics::{Diagnostic, ErrorCode, FileId, Label, TextRange, TextSize};
use eml_hir::{
    Body, Closure, ConstructorId, ExprId, ExprKind, Function, FunctionId, Literal, MatchArm,
    MatchSource, NamesView, PatId, PatKind, Program, Stmt, TypeDefId, TypeDefKind,
};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::{BodyTypes, TypeStore, TypedProgram, codes};

/// note に並べる漏れの例の数。1つ多く集めて、ほかにもあるかを知る。
const SHOWN: usize = 3;

const LET_LABEL: &str = "`let` needs a pattern that matches every value";
/// ガードを持つ腕があるE4001とE4002の注記 (docs/spec/exhaustiveness.mdの「検査パス」)。
const GUARD_NOTE: &str = "an arm with a guard does not count toward covering a value";
const PARAMETER_LABEL: &str = "a parameter needs a pattern that matches every value";

pub(crate) fn check(program: &Program, typed: &TypedProgram) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for (id, function) in program.functions() {
        let (Some(body), Some(types)) = (program.body(id), typed.bodies.get(id)) else {
            continue;
        };
        let mut pass = Exhaustive {
            program,
            names: program.names.view(Some(id.module)),
            file: program.file(id.module),
            body,
            store: &typed.types,
            types,
            diagnostics: Vec::new(),
        };
        pass.equation(id, function);
        pass.positions();
        diagnostics.extend(pass.diagnostics);
    }
    diagnostics
}

/// `Pats`の中の節点の添字。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PatRef(u32);

/// 何にでも合うパターン。`Pats`の添字0にただ1つ置き、変数、`_`、`()`も、特殊化で足す`_`も、例の`_`もこれを指す。
/// だから`_`かどうかは添字だけで分かる。
const WILD: PatRef = PatRef(0);

/// 検査に使うパターンの節点。子は先に作った節点の添字なので、型は自分を持たない。`Or`は選択肢とそのHIRの
/// パターンを持ち、漏れの例には現れない。漏れの例も、`Wild`と`Con`の節点で同じアリーナに作る。
#[derive(Debug)]
enum PatNode {
    Wild,
    Con(Ctor, Vec<PatRef>),
    Or(Vec<(PatId, PatRef)>),
}

/// パターンのアリーナ。
struct Pats {
    nodes: Vec<PatNode>,
}

impl Pats {
    fn new() -> Self {
        Pats {
            nodes: vec![PatNode::Wild],
        }
    }

    fn add(&mut self, node: PatNode) -> PatRef {
        self.nodes.push(node);
        PatRef(u32::try_from(self.nodes.len() - 1).expect("fewer pattern nodes than u32::MAX"))
    }

    fn node(&self, pat: PatRef) -> &PatNode {
        &self.nodes[pat.0 as usize]
    }
}

/// 行の列。`Cols(0)`は空の列で、`Cols(n)`は`Cells`の`n - 1`番目のセルから始まる列である。
#[derive(Debug, Clone, Copy)]
struct Cols(u32);

const EMPTY: Cols = Cols(0);

/// 列の先頭の1つ。`solid`は、このセルから後ろの列のうち`_`でないパターンの数で、行がすべて`_`かを定数の時間で
/// 答える。
struct Cell {
    head: PatRef,
    tail: Cols,
    solid: u32,
}

/// 行の列のアリーナ。セルは足すだけで、同じ後ろの列を多くの行が共有する。
struct Cells {
    cells: Vec<Cell>,
}

impl Cells {
    fn new() -> Self {
        Cells { cells: Vec::new() }
    }

    fn cell(&self, cols: Cols) -> &Cell {
        &self.cells[cols.0 as usize - 1]
    }

    fn head(&self, cols: Cols) -> PatRef {
        self.cell(cols).head
    }

    fn tail(&self, cols: Cols) -> Cols {
        self.cell(cols).tail
    }

    fn all_wild(&self, cols: Cols) -> bool {
        cols.0 == 0 || self.cell(cols).solid == 0
    }

    fn cons(&mut self, head: PatRef, tail: Cols) -> Cols {
        let below = if tail.0 == 0 {
            0
        } else {
            self.cell(tail).solid
        };
        self.cells.push(Cell {
            head,
            tail,
            solid: below + u32::from(head != WILD),
        });
        Cols(u32::try_from(self.cells.len()).expect("fewer cells than u32::MAX"))
    }

    /// `pats`を左から順に並べ、`tail`の前に置いた列。
    fn prepend(&mut self, pats: &[PatRef], tail: Cols) -> Cols {
        pats.iter()
            .rev()
            .fold(tail, |cols, &pat| self.cons(pat, cols))
    }

    /// `_`を`count`個、`tail`の前に置いた列。
    fn wilds(&mut self, count: usize, tail: Cols) -> Cols {
        (0..count).fold(tail, |cols, _| self.cons(WILD, cols))
    }

    fn iter(&self, cols: Cols) -> impl Iterator<Item = PatRef> + '_ {
        let mut cols = cols;
        iter::from_fn(move || {
            if cols.0 == 0 {
                return None;
            }
            let cell = self.cell(cols);
            cols = cell.tail;
            Some(cell.head)
        })
    }
}

/// パターンの頭。タプルは要素の数だけのフィールドを持つコンストラクタが1つの型として、`Int`、`Char`、`String` の
/// リテラルは引数のないコンストラクタが無限にある型として扱う (docs/spec/exhaustiveness.md)。どれも同じ
/// usefulness の手続きに乗せるため、コンストラクタの一種にする。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Ctor {
    Data(ConstructorId),
    Tuple(usize),
    Literal(Literal),
}

/// 行列の行。`index`は腕の番号である。`relevant`が偽の行は、`_`の頭のまま完全でない列で特殊化された行で、
/// その到達は既定の行列のほうで決まる。だから、例を求めずに`relevant`な行を持たない部分行列はたどらなくてよい。
/// `alt`は、この行がorパターンを開いて選んだ選択肢の、`Reached::alts`への添字である (0は選んでいない)。
/// `guarded`はガードを持つ腕の行で、値を覆わない。
#[derive(Clone, Copy)]
struct Line {
    cols: Cols,
    index: usize,
    relevant: bool,
    guarded: bool,
    alt: u32,
}

/// orパターンを開いて選んだ選択肢の鎖の1節。`parent`は、開いた行がそれまでに選んでいた選択肢の節である。行を
/// 写しても添字を写すだけで済むよう、鎖は表に置く。節は開いたフレームのもので、そのフレームが終わると捨てる。
struct Alt {
    pat: PatId,
    parent: u32,
    reached: bool,
}

/// たどりが届いた腕と選択肢。選択肢の節の添字`n`は`chain[n - 1]`を指し、0は選択肢を選んでいないことを表す。
struct Reached {
    arms: Vec<bool>,
    /// スタックの上のフレームがorパターンを開いて選んだ選択肢の節。選んだ選択肢ごとに1つある。
    chain: Vec<Alt>,
    /// 届いた選択肢のパターン。
    pats: FxHashSet<PatId>,
    /// 選択肢のパターンと腕と、親の節のパターンの組。初めて開いた順に、同じ組は1度だけ置く。
    pairs: Vec<(PatId, usize, Option<PatId>)>,
    seen: FxHashSet<(PatId, Option<PatId>)>,
}

impl Reached {
    fn new(arms: usize) -> Self {
        Reached {
            arms: vec![false; arms],
            chain: Vec::new(),
            pats: FxHashSet::default(),
            pairs: Vec::new(),
            seen: FxHashSet::default(),
        }
    }

    /// `line`の行のorパターンを開いて選んだ選択肢`pat`の節を足し、その添字を返す。
    fn push(&mut self, pat: PatId, line: &Line) -> u32 {
        let parent = (line.alt != 0).then(|| self.chain[line.alt as usize - 1].pat);
        if self.seen.insert((pat, parent)) {
            self.pairs.push((pat, line.index, parent));
        }
        self.chain.push(Alt {
            pat,
            parent: line.alt,
            reached: false,
        });
        u32::try_from(self.chain.len()).expect("fewer alternatives than u32::MAX")
    }

    /// 行に届いた印を付ける。選択肢の鎖もたどり、印の付いた節で止まる。その先の鎖はもう印が付いている。
    fn mark(&mut self, line: &Line) {
        self.arms[line.index] = true;
        let mut alt = line.alt;
        while alt != 0 && !self.chain[alt as usize - 1].reached {
            let node = &mut self.chain[alt as usize - 1];
            node.reached = true;
            self.pats.insert(node.pat);
            alt = node.parent;
        }
    }

    /// 届かない選択肢。どれかの節が届いた選択肢は届いたとする。腕が届かないときと、親の選択肢が届かないときは、
    /// その腕か親を報告するので、ここでは挙げない。1つの原因は1度だけ報告する
    /// (docs/spec/exhaustiveness.mdの「検査パス」)。この条件は、節の選択肢と腕と親のパターンだけで決まるので、
    /// 同じ組の節は初めのものだけを`pairs`に置けば足りる。
    fn unreachable_alternatives(&self) -> Vec<PatId> {
        let mut seen = FxHashSet::default();
        let mut out = Vec::new();
        for &(pat, arm, parent) in &self.pairs {
            if self.arms[arm]
                && parent.is_none_or(|parent| self.pats.contains(&parent))
                && !self.pats.contains(&pat)
                && seen.insert(pat)
            {
                out.push(pat);
            }
        }
        out
    }
}

/// コンストラクタを並べられない型 (`extern`の型や`CHandle`) に当たった。網羅性の検査をやめる。
struct Mixed;

/// 行列の先頭の列に現れるコンストラクタの種類。
#[derive(Clone, Copy)]
enum Kind<'a> {
    /// どの行も先頭が`_`である。
    Wild,
    Data {
        all: &'a [ConstructorId],
    },
    /// タプルのコンストラクタは1つなので、現れればつねにそろっている。
    Tuple,
    /// リテラルの値は無限にあるので、どれだけ現れてもそろわない。
    Literal,
}

struct Column<'a> {
    kind: Kind<'a>,
    /// 現れたコンストラクタと、それを頭に持つ行の添字 (昇順)。最初に現れた順に並べる。
    groups: Vec<(Ctor, Vec<usize>)>,
    /// 頭が`_`の行の添字 (昇順)。
    wild: Vec<usize>,
}

/// たどりの1つの部分行列。`limit`は、この行列で作る長さ`width`の漏れの例の数の上限である。
/// `mark`は、このフレームが作るセルの始まりの、セルのアリーナの長さである。特殊化の子では、親が子の行を作る前に
/// 取る。既定の行列の子と根では、セルを作らずに行を作った後に取る。フレームが終わると、セルのアリーナをここまで
/// 切り詰める。たどりはパターンの節点を作らない。`alts`は、積んだときの選択肢の節の数である。このフレームが
/// 開いた節を指すのはこのフレームとその子の行だけなので、終わるとそこまで捨てる。
struct Frame<'a> {
    rows: Vec<Line>,
    width: usize,
    limit: usize,
    mark: usize,
    alts: usize,
    phase: Phase<'a>,
}

/// 積む子のフレーム。`Start`のフェーズで始まる。
struct Child {
    rows: Vec<Line>,
    width: usize,
    limit: usize,
    mark: usize,
}

/// 漏れの例を作るアリーナ。行のアリーナを指さず、足すだけで捨てない。だから行のセルのアリーナは、フレームが
/// 終わるたびにそのまま切り詰められる。例のセルの頭は`pats`の節点である。
struct Examples {
    pats: Pats,
    cells: Cells,
}

/// フレームがどこまで進んだか。子のフレームを積んだフレームは、子が終わるとその例を受け取って次へ進む。
enum Phase<'a> {
    /// 行列をまだ読んでいない。
    Start,
    /// 完全な列のコンストラクタを順に特殊化し、例を`found`に集めている。`next`は次に特殊化する`groups`の添字である。
    Complete {
        groups: Vec<(Ctor, Vec<usize>)>,
        wild: Vec<usize>,
        next: usize,
        found: Vec<Cols>,
    },
    /// 完全でない列の、現れたコンストラクタを順に特殊化している。届く行に印を付けるためだけなので、例は求めない。
    Incomplete {
        kind: Kind<'a>,
        groups: Vec<(Ctor, Vec<usize>)>,
        wild: Vec<usize>,
        next: usize,
    },
    /// 完全でない列の既定の行列の例を待っている。`seen`は列に現れたコンストラクタである。
    Default { kind: Kind<'a>, seen: Vec<Ctor> },
}

/// ループの1歩の結果。
enum Step {
    /// 子のフレームを積む。
    Push(Child),
    /// 上のフレームがこの例で終わった。
    Done(Vec<Cols>),
    /// 同じフレームをもう1度進める。
    Again,
}

/// パターンの中の1つの位置に置かれた頭の種類。混ざりの検査が位置ごとに1つ持つ。
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Data(TypeDefId),
    Tuple(usize),
    Literal,
}

/// 子の位置を引く鍵の親。`Data`はコンストラクタごとに子の位置を分ける。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Parent {
    Data(ConstructorId),
    Tuple(usize),
}

struct Exhaustive<'a> {
    program: &'a Program,
    /// 本体のモジュールから見た表示名。診断は本体を指す。
    names: NamesView<'a>,
    /// 検査している本体のモジュールのファイル。診断が指す。
    file: FileId,
    body: &'a Body,
    store: &'a TypeStore,
    types: &'a BodyTypes,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Exhaustive<'a> {
    /// 等式の引数の並びを行列の行にして調べる。等式が1つなら引数のパターンを1行に、2つ以上なら脱糖した `match` の
    /// 枝を1行ずつにする。spec の「引数のタプルに対する `match`」と同じ結果になる (docs/spec/exhaustiveness.md)。
    fn equation(&mut self, id: FunctionId, function: &Function) {
        let Some(signature_name) = function.signature_name_range else {
            return;
        };
        let mut pats = Pats::new();
        let mut unknown_guard = false;
        let (rows, patterns, guarded) = match &self.body.exprs[self.body.root].kind {
            ExprKind::Match {
                arms,
                source: MatchSource::Equations,
                ..
            } => {
                // 引数の数の違う等式は E1020 で枝から外れている。残りだけで調べると E4001 や E4002 が連鎖する
                if arms.len() < function.equation_ranges.len() {
                    return;
                }
                unknown_guard = arms.iter().any(|arm| self.lost_guard(arm));
                let mut rows = Vec::new();
                for arm in arms {
                    let Some(row) = self.equation_row(&mut pats, arm.pat) else {
                        return;
                    };
                    rows.push(row);
                }
                (
                    rows,
                    arms.iter().map(|arm| arm.pat).collect(),
                    arms.iter().map(|arm| arm.guard.is_some()).collect(),
                )
            }
            _ => match self.row(&mut pats, &self.body.params) {
                Some(row) => (vec![row], Vec::new(), Vec::new()),
                None => return,
            },
        };
        let width = self.body.params.len();
        let Some((reached, arena, missing)) = self.analyze(&pats, rows, &guarded, width) else {
            return;
        };
        let unreachable: Vec<PatId> = reached
            .arms
            .iter()
            .zip(&patterns)
            .filter(|(reached, _)| !**reached)
            .map(|(_, &pat)| pat)
            .collect();
        for pat in unreachable {
            self.unreachable_equation(pat);
        }
        for pat in reached.unreachable_alternatives() {
            self.unreachable_alternative(codes::UNREACHABLE_EQUATION, pat);
        }
        if missing.is_empty() || unknown_guard {
            return;
        }
        let name = self.program.shown_function_name(id, self.names);
        let examples: Vec<String> = missing
            .iter()
            .map(|&args| {
                iter::once(name.to_string())
                    .chain(
                        arena
                            .cells
                            .iter(args)
                            .map(|arg| self.atomic(&arena.pats, arg)),
                    )
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        let file = self.file;
        let several = function.equation_ranges.len() > 1;
        let message = if several {
            format!("the equations of `{name}` do not cover every argument")
        } else {
            format!("the equation of `{name}` does not cover every argument")
        };
        let mut diagnostic = Diagnostic::error(
            codes::NON_EXHAUSTIVE_EQUATION,
            message,
            Label::new(
                file,
                signature_name,
                format!("`{name}` is not defined for some arguments"),
            ),
        );
        if several {
            for &range in &function.equation_ranges {
                diagnostic = diagnostic.with_secondary(Label::new(
                    file,
                    range,
                    format!("an equation of `{name}`"),
                ));
            }
        } else {
            diagnostic = diagnostic.with_secondary(Label::new(
                file,
                function.name_range,
                "this equation does not match every argument",
            ));
        }
        diagnostic = diagnostic.with_note(not_covered(&examples));
        if guarded.contains(&true) {
            diagnostic = diagnostic.with_note(GUARD_NOTE);
        }
        self.diagnostics.push(diagnostic);
    }

    /// パーサが読み残したガード。ガードの位置の`if`などで腕や等式が途中で切れると、HIRはガードを誤りの跡
    /// (`Missing`) にする。そのガードが値を覆うかは分からない。
    fn lost_guard(&self, arm: &MatchArm) -> bool {
        arm.guard
            .is_some_and(|guard| matches!(self.body.exprs[guard].kind, ExprKind::Missing))
    }

    /// 等式の `match` の枝のパターンを、引数ごとの欄の行にする。脱糖は、引数が2つ以上ならタプル、1つならその
    /// パターン、0個なら `()` を置く (docs/spec/declarations.md)。
    fn equation_row(&self, pats: &mut Pats, pat: PatId) -> Option<Vec<PatRef>> {
        match (&self.body.pats[pat].kind, self.body.params.len()) {
            (_, 0) => Some(Vec::new()),
            (_, 1) => self.pat(pats, pat).map(|pat| vec![pat]),
            (PatKind::Tuple(elements), _) => self.row(pats, elements),
            _ => None,
        }
    }

    /// 届かないorパターンの選択肢。等式ではE4005、それ以外ではE4004である。
    fn unreachable_alternative(&mut self, code: ErrorCode, pat: PatId) {
        self.diagnostics.push(Diagnostic::warning(
            code,
            "unreachable alternative of an or-pattern",
            Label::new(
                self.file,
                self.body.pats[pat].range,
                "this alternative is never reached",
            ),
        ));
    }

    fn unreachable_equation(&mut self, pat: PatId) {
        self.diagnostics.push(Diagnostic::warning(
            codes::UNREACHABLE_EQUATION,
            "unreachable equation",
            Label::new(
                self.file,
                self.body.pats[pat].range,
                "the equations above already match these arguments",
            ),
        ));
    }

    /// 本体の中の `match` と、値を1つ受けるだけの束縛のパターン。式はアリーナを順に見るので、木を再帰しない。
    fn positions(&mut self) {
        let body = self.body;
        for (_, expr) in body.exprs.iter() {
            match &expr.kind {
                ExprKind::Match {
                    scrutinee,
                    arms,
                    source: MatchSource::Expr,
                } => self.match_expr(expr.range, *scrutinee, arms),
                ExprKind::Block { stmts, .. } => {
                    for stmt in stmts {
                        if let Stmt::Let { pat, .. } = stmt {
                            self.irrefutable(*pat, LET_LABEL);
                        }
                    }
                }
                ExprKind::Lambda(Closure { params, body: _ }) => {
                    for &param in params {
                        self.irrefutable(param, PARAMETER_LABEL);
                    }
                }
                // 節の引数もラムダの引数と同じく、値を1つ受けるだけの束縛である
                ExprKind::Handle {
                    body: _,
                    init: _,
                    effect: _,
                    clauses,
                    ret,
                } => {
                    for clause in clauses {
                        for &pat in &clause.closure.params {
                            self.irrefutable(pat, PARAMETER_LABEL);
                        }
                    }
                    for &pat in &ret.closure.params {
                        self.irrefutable(pat, PARAMETER_LABEL);
                    }
                }
                _ => {}
            }
        }
    }

    fn match_expr(&mut self, range: TextRange, scrutinee: ExprId, arms: &[MatchArm]) {
        // 腕のない `match` は構文の誤りの後にしか現れず、報告済みである。ここで網羅性を調べると `_` の漏れを重ねて
        // 報告してしまう (docs/spec/diagnostics.md の「連鎖する診断の抑止」)
        if arms.is_empty() {
            return;
        }
        // scrutinee の型の誤りは報告済みである。パターンの型が期待する型のまま残っていても、検査しない
        if self
            .types
            .exprs
            .get(scrutinee)
            .is_some_and(|&ty| self.store.contains_error(ty))
        {
            return;
        }
        let mut pats = Pats::new();
        let mut rows = Vec::with_capacity(arms.len());
        for arm in arms {
            let Some(pat) = self.pat(&mut pats, arm.pat) else {
                return;
            };
            rows.push(vec![pat]);
        }
        let guarded: Vec<bool> = arms.iter().map(|arm| arm.guard.is_some()).collect();
        let Some((reached, arena, missing)) = self.analyze(&pats, rows, &guarded, 1) else {
            return;
        };
        let unknown_guard = arms.iter().any(|arm| self.lost_guard(arm));
        let unreachable: Vec<PatId> = reached
            .arms
            .iter()
            .zip(arms)
            .filter(|(reached, _)| !**reached)
            .map(|(_, arm)| arm.pat)
            .collect();
        for pat in unreachable {
            let range = self.body.pats[pat].range;
            self.diagnostics.push(Diagnostic::warning(
                codes::UNREACHABLE_ARM,
                "unreachable `match` arm",
                Label::new(
                    self.file,
                    range,
                    "the arms above already match every value of this pattern",
                ),
            ));
        }
        for pat in reached.unreachable_alternatives() {
            self.unreachable_alternative(codes::UNREACHABLE_ARM, pat);
        }
        // 読み残したガードが値を覆っていたかもしれないので、漏れは報告しない
        if missing.is_empty() || unknown_guard {
            return;
        }
        // `match` 式の範囲は `match` のキーワードから始まる
        let keyword = TextRange::at(range.start(), TextSize::of("match"));
        let examples: Vec<String> = missing
            .iter()
            .map(|&row| self.show(&arena.pats, arena.cells.head(row)))
            .collect();
        let mut diagnostic = Diagnostic::error(
            codes::NON_EXHAUSTIVE_MATCH,
            "`match` does not cover every value",
            Label::new(self.file, keyword, "no arm matches some values"),
        )
        .with_note(not_covered(&examples));
        if guarded.contains(&true) {
            diagnostic = diagnostic.with_note(GUARD_NOTE);
        }
        self.diagnostics.push(diagnostic);
    }

    /// 値を1つ受けるだけの束縛のパターン。届かないorの選択肢は、`match`の腕と同じくE4004にする。
    fn irrefutable(&mut self, pat: PatId, label: &str) {
        let mut pats = Pats::new();
        let Some(root) = self.pat(&mut pats, pat) else {
            return;
        };
        let Some((reached, arena, missing)) = self.analyze(&pats, vec![vec![root]], &[], 1) else {
            return;
        };
        for pat in reached.unreachable_alternatives() {
            self.unreachable_alternative(codes::UNREACHABLE_ARM, pat);
        }
        if missing.is_empty() {
            return;
        }
        let examples: Vec<String> = missing
            .iter()
            .map(|&row| self.show(&arena.pats, arena.cells.head(row)))
            .collect();
        self.diagnostics.push(
            Diagnostic::error(
                codes::REFUTABLE_PATTERN,
                "this pattern does not match every value",
                Label::new(self.file, self.body.pats[pat].range, label),
            )
            .with_note(not_covered(&examples)),
        );
    }

    fn row(&self, pats: &mut Pats, ids: &[PatId]) -> Option<Vec<PatRef>> {
        let mut row = Vec::with_capacity(ids.len());
        for &id in ids {
            row.push(self.pat(pats, id)?);
        }
        Some(row)
    }

    /// HIRのパターンをアリーナの節点にする。HIRのパターンの入れ子に沿って再帰するので、深さは`E0013`が抑える
    /// (docs/implementation/architecture.mdの「再帰してよいデータ」)。
    /// `Missing` のパターンと、型が `Error` を含むパターンは `None` にする。構文や型の誤りを報告済みの位置から、
    /// 網羅性の診断を連鎖させない (docs/spec/types.md の「エラーの扱い」)。
    fn pat(&self, pats: &mut Pats, id: PatId) -> Option<PatRef> {
        if self
            .types
            .pats
            .get(id)
            .is_some_and(|&ty| self.store.contains_error(ty))
        {
            return None;
        }
        let (ctor, args) = match &self.body.pats[id].kind {
            PatKind::Missing => return None,
            PatKind::Bind(_) | PatKind::Wildcard | PatKind::Unit => return Some(WILD),
            PatKind::Annot { pat, .. } | PatKind::As { pat, .. } => return self.pat(pats, *pat),
            PatKind::Con { ctor, args } => (Ctor::Data(*ctor), args),
            PatKind::Tuple(elements) => (Ctor::Tuple(elements.len()), elements),
            PatKind::Literal(literal) => {
                return Some(pats.add(PatNode::Con(Ctor::Literal(literal.clone()), Vec::new())));
            }
            PatKind::Or(alternatives) => {
                let mut out = Vec::with_capacity(alternatives.len());
                for &alternative in alternatives {
                    out.push((alternative, self.pat(pats, alternative)?));
                }
                return Some(pats.add(PatNode::Or(out)));
            }
        };
        let mut out = Vec::with_capacity(args.len());
        for &arg in args {
            out.push(self.pat(pats, arg)?);
        }
        Some(pats.add(PatNode::Con(ctor, out)))
    }

    fn arity(&self, ctor: &Ctor) -> usize {
        match ctor {
            Ctor::Data(id) => self.program[*id].fields.len(),
            Ctor::Tuple(width) => *width,
            Ctor::Literal(_) => 0,
        }
    }

    /// コンストラクタの型と、その型のすべてのコンストラクタ (宣言の順)。
    fn constructors_of(
        &self,
        ctor: ConstructorId,
    ) -> Result<(TypeDefId, &'a [ConstructorId]), Mixed> {
        let ty = self.program[ctor].ty;
        match &self.program[ty].kind {
            TypeDefKind::Data { constructors } => Ok((ty, constructors)),
            TypeDefKind::Extern(_) | TypeDefKind::CHandle { .. } => Err(Mixed),
        }
    }

    /// 行ごとの到達と、漏れの例。混ざった位置があれば`None`である。漏れの例は、例のアリーナの中の長さ`width`の列である。
    /// `guarded`は、行ごとの、ガードを持つかの印である。
    fn analyze(
        &self,
        pats: &Pats,
        rows: Vec<Vec<PatRef>>,
        guarded: &[bool],
        width: usize,
    ) -> Option<(Reached, Examples, Vec<Cols>)> {
        if self.mixed(pats, &rows, width) {
            return None;
        }
        let mut reached = Reached::new(rows.len());
        let mut cells = Cells::new();
        let lines = lines(&mut cells, &rows, guarded);
        let (examples, missing) = self.walk(pats, &mut cells, lines, width, &mut reached);
        Some((reached, examples, missing))
    }

    /// 同じ位置に別の型の頭 (違う型のコンストラクタ、違う幅のタプル、リテラルとコンストラクタ) を置くパターンが
    /// あるか。たどる前に一度に調べるので、たどりは混ざった列に出会わない。
    fn mixed(&self, pats: &Pats, rows: &[Vec<PatRef>], width: usize) -> bool {
        let mut shapes: Vec<Option<Shape>> = vec![None; width];
        let mut places: FxHashMap<(usize, Parent, usize), usize> = FxHashMap::default();
        let mut work: Vec<(usize, PatRef)> = Vec::new();
        for row in rows {
            work.extend(row.iter().copied().enumerate());
            while let Some((place, pat)) = work.pop() {
                let (ctor, args) = match pats.node(pat) {
                    PatNode::Wild => continue,
                    // 選択肢はどれも同じ位置に置かれる
                    PatNode::Or(alternatives) => {
                        work.extend(
                            alternatives
                                .iter()
                                .map(|&(_, alternative)| (place, alternative)),
                        );
                        continue;
                    }
                    PatNode::Con(ctor, args) => (ctor, args),
                };
                let (shape, parent) = match ctor {
                    Ctor::Data(id) => match self.constructors_of(*id) {
                        Ok((ty, _)) => (Shape::Data(ty), Some(Parent::Data(*id))),
                        Err(Mixed) => return true,
                    },
                    Ctor::Tuple(w) => (Shape::Tuple(*w), Some(Parent::Tuple(*w))),
                    Ctor::Literal(_) => (Shape::Literal, None),
                };
                match shapes[place] {
                    None => shapes[place] = Some(shape),
                    Some(known) if known == shape => {}
                    Some(_) => return true,
                }
                let Some(parent) = parent else { continue };
                for (field, &arg) in args.iter().enumerate() {
                    let next = shapes.len();
                    let child = *places.entry((place, parent, field)).or_insert(next);
                    if child == next {
                        shapes.push(None);
                    }
                    work.push((child, arg));
                }
            }
        }
        false
    }

    fn column(&self, pats: &Pats, cells: &Cells, rows: &[Line]) -> Column<'a> {
        let mut kind = Kind::Wild;
        let mut groups: Vec<(Ctor, Vec<usize>)> = Vec::new();
        let mut slots: FxHashMap<&Ctor, usize> = FxHashMap::default();
        let mut wild = Vec::new();
        for (at, row) in rows.iter().enumerate() {
            let ctor = match pats.node(cells.head(row.cols)) {
                PatNode::Wild => {
                    wild.push(at);
                    continue;
                }
                PatNode::Con(ctor, _) => ctor,
                PatNode::Or(_) => {
                    unreachable!("or-patterns are expanded before the column is read")
                }
            };
            if matches!(kind, Kind::Wild) {
                kind = match ctor {
                    Ctor::Data(id) => {
                        let (_, all) = self.constructors_of(*id).ok().expect("checked by mixed");
                        Kind::Data { all }
                    }
                    Ctor::Tuple(_) => Kind::Tuple,
                    Ctor::Literal(_) => Kind::Literal,
                };
            }
            let slot = *slots.entry(ctor).or_insert_with(|| {
                groups.push((ctor.clone(), Vec::new()));
                groups.len() - 1
            });
            groups[slot].1.push(at);
        }
        Column { kind, groups, wild }
    }

    /// 行列を1回たどり、届く行に`reached`の印を付け、長さ`width`の漏れの例を`SHOWN + 1`個まで作る。完全な列は
    /// コンストラクタごとに調べる。そうでない列は、現れたコンストラクタごとに届く行のためだけに調べ、既定の行列で
    /// 残りの列の例を作り、欠けたコンストラクタか`_`を頭に付ける。
    /// 先頭の列にorパターンがあれば、列を読む前にその行を選択肢ごとの行に開き、開いた行列をたどり直す。
    /// ガードを持つ行は、届けば印を付けるが値を覆わないので、すべて`_`の行でも次の腕の行へ進む。
    /// 部分行列はフレームのスタックに積み、上のフレームから深さ優先に、行列を再帰でたどるのと同じ順に進める。
    fn walk(
        &self,
        pats: &Pats,
        cells: &mut Cells,
        rows: Vec<Line>,
        width: usize,
        reached: &mut Reached,
    ) -> (Examples, Vec<Cols>) {
        let mut examples = Examples {
            pats: Pats::new(),
            cells: Cells::new(),
        };
        let mut stack = vec![Frame {
            rows,
            width,
            limit: SHOWN + 1,
            mark: cells.cells.len(),
            alts: reached.chain.len(),
            phase: Phase::Start,
        }];
        // 最後に終えたフレームの例。そのフレームを積んだ親のフレームが、次の1歩で受け取る
        let mut done: Option<Vec<Cols>> = None;
        loop {
            let frame = stack
                .last_mut()
                .expect("the loop returns when the stack empties");
            let inner = done.take();
            let step = match frame.phase {
                Phase::Start => self.start(pats, cells, &mut examples, frame, reached),
                Phase::Complete { .. } => self.complete(pats, cells, &mut examples, frame, inner),
                // 完全でない列の特殊化は例を求めないので、子の例は空である
                Phase::Incomplete { .. } => self.incomplete(pats, cells, frame),
                Phase::Default { .. } => {
                    let rest = inner.expect("the default matrix has finished");
                    Step::Done(self.default_examples(&mut examples, frame, rest))
                }
            };
            match step {
                Step::Push(Child {
                    rows,
                    width,
                    limit,
                    mark,
                }) => stack.push(Frame {
                    rows,
                    width,
                    limit,
                    mark,
                    alts: reached.chain.len(),
                    phase: Phase::Start,
                }),
                Step::Done(found) => {
                    // 例は別のアリーナにあるので、このフレームが行のアリーナに作ったものはすべて捨ててよい
                    let finished = stack.pop().expect("the finished frame");
                    cells.cells.truncate(finished.mark);
                    reached.chain.truncate(finished.alts);
                    if stack.is_empty() {
                        return (examples, found);
                    }
                    done = Some(found);
                }
                Step::Again => {}
            }
        }
    }

    /// 行列を読む。すべて`_`の行で終わるか、orパターンを開いてもう1度読むか、先頭の列で次のフェーズを決める。
    fn start(
        &self,
        pats: &Pats,
        cells: &mut Cells,
        examples: &mut Examples,
        frame: &mut Frame<'a>,
        reached: &mut Reached,
    ) -> Step {
        let mut skip = 0;
        while let Some(first) = frame.rows.get(skip)
            && cells.all_wild(first.cols)
        {
            reached.mark(first);
            if !first.guarded {
                return Step::Done(Vec::new());
            }
            // ガードが偽なら次の腕へ進むので、同じ腕の後の選択肢は試されない。orパターンを開いた行は並んでいる
            let arm = first.index;
            skip += frame.rows[skip..]
                .iter()
                .position(|row| row.index != arm)
                .unwrap_or(frame.rows.len() - skip);
        }
        frame.rows.drain(..skip);
        if frame.rows.is_empty() {
            return Step::Done(if frame.limit > 0 {
                vec![examples.cells.wilds(frame.width, EMPTY)]
            } else {
                Vec::new()
            });
        }
        if frame.limit == 0 && !frame.rows.iter().any(|row| row.relevant) {
            return Step::Done(Vec::new());
        }
        if frame
            .rows
            .iter()
            .any(|row| matches!(pats.node(cells.head(row.cols)), PatNode::Or(_)))
        {
            let mut expanded = Vec::with_capacity(frame.rows.len());
            for &row in &frame.rows {
                expand(pats, cells, row, reached, &mut expanded);
            }
            frame.rows = expanded;
            return Step::Again;
        }
        let Column {
            kind,
            mut groups,
            wild,
        } = self.column(pats, cells, &frame.rows);
        let complete = match kind {
            Kind::Data { all } => groups.len() == all.len(),
            Kind::Tuple => true,
            Kind::Wild | Kind::Literal => false,
        };
        frame.phase = if complete {
            groups.sort_by_key(|(ctor, _)| match ctor {
                Ctor::Data(id) => self.program[*id].tag,
                _ => 0,
            });
            Phase::Complete {
                groups,
                wild,
                next: 0,
                found: Vec::new(),
            }
        } else {
            Phase::Incomplete {
                kind,
                groups,
                wild,
                next: 0,
            }
        };
        Step::Again
    }

    /// 完全な列。前に特殊化したコンストラクタの例(`inner`)を受け取り、その頭の引数をコンストラクタの例に
    /// まとめて`found`に足し、次のコンストラクタを特殊化する。
    fn complete(
        &self,
        pats: &Pats,
        cells: &mut Cells,
        examples: &mut Examples,
        frame: &mut Frame<'a>,
        inner: Option<Vec<Cols>>,
    ) -> Step {
        let Phase::Complete {
            groups,
            wild,
            next,
            found,
        } = &mut frame.phase
        else {
            unreachable!("called on a complete column");
        };
        if let Some(inner) = inner {
            let ctor = &groups[*next - 1].0;
            let arity = self.arity(ctor);
            for values in inner {
                let mut args = Vec::with_capacity(arity);
                let mut rest = values;
                for _ in 0..arity {
                    args.push(examples.cells.head(rest));
                    rest = examples.cells.tail(rest);
                }
                let head = examples.pats.add(PatNode::Con(ctor.clone(), args));
                found.push(examples.cells.cons(head, rest));
            }
        }
        let Some((ctor, members)) = groups.get(*next) else {
            let mut found = std::mem::take(found);
            found.truncate(frame.limit);
            return Step::Done(found);
        };
        *next += 1;
        let arity = self.arity(ctor);
        let mark = cells.cells.len();
        Step::Push(Child {
            rows: specialize(pats, cells, &frame.rows, arity, members, wild, true),
            width: arity + frame.width - 1,
            limit: frame.limit.saturating_sub(found.len()),
            mark,
        })
    }

    /// 完全でない列。現れたコンストラクタを順に特殊化し、終えたら既定の行列を積む。
    fn incomplete(&self, pats: &Pats, cells: &mut Cells, frame: &mut Frame<'a>) -> Step {
        let Phase::Incomplete {
            kind,
            groups,
            wild,
            next,
        } = &mut frame.phase
        else {
            unreachable!("called on an incomplete column");
        };
        if let Some((ctor, members)) = groups.get(*next) {
            *next += 1;
            let arity = self.arity(ctor);
            let mark = cells.cells.len();
            return Step::Push(Child {
                rows: specialize(pats, cells, &frame.rows, arity, members, wild, false),
                width: arity + frame.width - 1,
                limit: 0,
                mark,
            });
        }
        let rows: Vec<Line> = wild
            .iter()
            .map(|&at| {
                let row = frame.rows[at];
                Line {
                    cols: cells.tail(row.cols),
                    ..row
                }
            })
            .collect();
        let seen = groups.drain(..).map(|(ctor, _)| ctor).collect();
        let kind = *kind;
        frame.phase = Phase::Default { kind, seen };
        // 既定の行列を積んだ後は、この行列の行を読まない
        frame.rows = Vec::new();
        Step::Push(Child {
            rows,
            width: frame.width - 1,
            limit: frame.limit,
            mark: cells.cells.len(),
        })
    }

    /// 完全でない列の既定の行列の例(`rest`)に、列に現れなかったコンストラクタか`_`を頭に付ける。
    fn default_examples(
        &self,
        examples: &mut Examples,
        frame: &Frame<'a>,
        rest: Vec<Cols>,
    ) -> Vec<Cols> {
        let Phase::Default { kind, seen } = &frame.phase else {
            unreachable!("called on a default matrix");
        };
        let limit = frame.limit;
        let mut found = Vec::new();
        if rest.is_empty() {
            return found;
        }
        let heads: Vec<PatRef> = match *kind {
            Kind::Data { all } => {
                let seen: FxHashSet<&Ctor> = seen.iter().collect();
                let mut heads = Vec::new();
                for &id in all {
                    if heads.len() * rest.len() >= limit {
                        break;
                    }
                    let ctor = Ctor::Data(id);
                    if seen.contains(&ctor) {
                        continue;
                    }
                    let arity = self.arity(&ctor);
                    heads.push(examples.pats.add(PatNode::Con(ctor, vec![WILD; arity])));
                }
                heads
            }
            Kind::Wild | Kind::Tuple | Kind::Literal => vec![WILD],
        };
        'outer: for &head in &heads {
            for &values in &rest {
                if found.len() >= limit {
                    break 'outer;
                }
                found.push(examples.cells.cons(head, values));
            }
        }
        found.truncate(limit);
        found
    }

    /// 例を書く。例の入れ子はパターンの入れ子より1段深いまでなので、再帰の深さは`E0013`が抑える
    /// (docs/implementation/architecture.mdの「再帰してよいデータ」)。
    fn show(&self, pats: &Pats, pat: PatRef) -> String {
        match pats.node(pat) {
            PatNode::Wild => "_".to_string(),
            PatNode::Con(Ctor::Data(ctor), _) if *ctor == self.program.lang.nil => "[]".to_string(),
            PatNode::Con(Ctor::Data(ctor), args) if *ctor == self.program.lang.cons => {
                self.show_cons(pats, args)
            }
            PatNode::Con(Ctor::Data(ctor), args) if self.program[*ctor].field_names.is_some() => {
                self.show_record(pats, *ctor, args)
            }
            PatNode::Con(Ctor::Data(ctor), args) => {
                let name = self.names.constructor(*ctor);
                // 中置のコンストラクタは `:` で始まる演算子である (docs/spec/declarations.md の「`data` と `type`」)。
                // 表示名は修飾されうるので、宣言の名前で見分ける
                let infix = self.program[*ctor].name.starts_with(':');
                match args.as_slice() {
                    [] => name.to_string(),
                    &[left, right] if infix => {
                        format!(
                            "{} {name} {}",
                            self.atomic(pats, left),
                            self.atomic(pats, right)
                        )
                    }
                    args => iter::once(name.to_string())
                        .chain(args.iter().map(|&arg| self.atomic(pats, arg)))
                        .collect::<Vec<_>>()
                        .join(" "),
                }
            }
            PatNode::Con(Ctor::Tuple(_), elements) => {
                let elements: Vec<String> = elements
                    .iter()
                    .map(|&element| self.show(pats, element))
                    .collect();
                format!("({})", elements.join(", "))
            }
            PatNode::Con(Ctor::Literal(_), _) => {
                unreachable!("a literal column is never complete, so examples hold `_` there")
            }
            PatNode::Or(_) => unreachable!("examples are built from wildcards and constructors"),
        }
    }

    /// 名前付きのフィールドを持つコンストラクタは、レコードのパターンの形 `Rect { high = False }` で書く。パターンは
    /// フィールドを省けるので、例が `_` のフィールドは書かない。すべて `_` なら `Circle {}` と書く
    /// (docs/spec/exhaustiveness.md の「検査パス」)。
    fn show_record(&self, pats: &Pats, ctor: ConstructorId, args: &[PatRef]) -> String {
        let name = self.names.constructor(ctor);
        let fields: Vec<String> = self.program[ctor]
            .field_names
            .iter()
            .flatten()
            .zip(args)
            .filter(|&(_, &arg)| arg != WILD)
            .map(|(field, &arg)| format!("{} = {}", field.name, self.show(pats, arg)))
            .collect();
        if fields.is_empty() {
            format!("{name} {{}}")
        } else {
            format!("{name} {{ {} }}", fields.join(", "))
        }
    }

    /// Prelude の `::` の鎖。`[]` で終わればリストの形、それ以外は右結合の `::` で書く。`::` は Prelude だけが
    /// 定義できるので、表示の表によらず修飾しない (docs/spec/exhaustiveness.md の「検査パス」)。
    fn show_cons(&self, pats: &Pats, args: &[PatRef]) -> String {
        let (heads, tail) = self.cons_chain(pats, args);
        if self.is_nil(pats, tail) {
            let items: Vec<String> = heads.iter().map(|&head| self.show(pats, head)).collect();
            return format!("[{}]", items.join(", "));
        }
        let mut parts: Vec<String> = heads.iter().map(|&head| self.atomic(pats, head)).collect();
        parts.push(self.show(pats, tail));
        parts.join(" :: ")
    }

    /// Prelude の `::` の鎖を、頭の並びと、`::` でない最後の残りに分ける。`args` は `::` の引数である。
    /// HIR がコンストラクタの引数の個数を確かめ (E1016)、例はどれも引数をすべて持つので、`::` の引数はいつも2つある。
    fn cons_chain(&self, pats: &Pats, args: &[PatRef]) -> (Vec<PatRef>, PatRef) {
        let mut heads = vec![args[0]];
        let mut tail = args[1];
        while let PatNode::Con(Ctor::Data(ctor), args) = pats.node(tail) {
            if *ctor != self.program.lang.cons {
                break;
            }
            heads.push(args[0]);
            tail = args[1];
        }
        (heads, tail)
    }

    fn is_nil(&self, pats: &Pats, pat: PatRef) -> bool {
        matches!(pats.node(pat), PatNode::Con(Ctor::Data(ctor), _) if *ctor == self.program.lang.nil)
    }

    /// 引数の位置に置く書き方。引数を持つコンストラクタは括弧で囲む。タプルは自分の括弧を持つ。
    /// リストの形は `[...]` で、レコードの形は `{...}` で閉じているので囲まない。
    fn atomic(&self, pats: &Pats, pat: PatRef) -> String {
        match pats.node(pat) {
            PatNode::Con(Ctor::Data(ctor), args)
                if !args.is_empty()
                    && !self.is_list_literal(pats, pat)
                    && self.program[*ctor].field_names.is_none() =>
            {
                format!("({})", self.show(pats, pat))
            }
            _ => self.show(pats, pat),
        }
    }

    /// `[]` で終わる Prelude の `::` の鎖か。リストの形で書くので括弧が要らない。
    fn is_list_literal(&self, pats: &Pats, pat: PatRef) -> bool {
        match pats.node(pat) {
            PatNode::Con(Ctor::Data(ctor), args) if *ctor == self.program.lang.cons => {
                self.is_nil(pats, self.cons_chain(pats, args).1)
            }
            _ => self.is_nil(pats, pat),
        }
    }
}

/// `members` (頭がそのコンストラクタの行) と`wild` (頭が`_`の行) を行の順に合わせて特殊化する。`keep`が偽なら
/// 列は完全でなく、`_`の行の到達は既定の行列で決まるので、その行の`relevant`を落とす。頭の引数は後ろの列の前に
/// 積み、`_`の頭は`arity`個の`_`にする。
fn specialize(
    pats: &Pats,
    cells: &mut Cells,
    rows: &[Line],
    arity: usize,
    members: &[usize],
    wild: &[usize],
    keep: bool,
) -> Vec<Line> {
    let mut out = Vec::with_capacity(members.len() + wild.len());
    let (mut m, mut w) = (0, 0);
    while m < members.len() || w < wild.len() {
        let at = if w == wild.len() || (m < members.len() && members[m] < wild[w]) {
            m += 1;
            members[m - 1]
        } else {
            w += 1;
            wild[w - 1]
        };
        let row = rows[at];
        let rest = cells.tail(row.cols);
        let (cols, relevant) = match pats.node(cells.head(row.cols)) {
            PatNode::Con(_, args) => (cells.prepend(args, rest), row.relevant),
            PatNode::Wild => (cells.wilds(arity, rest), row.relevant && keep),
            PatNode::Or(_) => unreachable!("or-patterns are expanded before specializing"),
        };
        out.push(Line {
            cols,
            relevant,
            ..row
        });
    }
    out
}

/// 行列の行を、セルのアリーナの中の列にする。`guarded`は、行ごとの、ガードを持つかの印である。
fn lines(cells: &mut Cells, rows: &[Vec<PatRef>], guarded: &[bool]) -> Vec<Line> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| Line {
            cols: cells.prepend(row, EMPTY),
            index,
            relevant: true,
            guarded: guarded.get(index).copied().unwrap_or(false),
            alt: 0,
        })
        .collect()
}

/// 先頭の列がorパターンの行を、選択肢ごとの行にして`out`に足す。選択肢の行は後ろの列を共有し、頭だけを選択肢の
/// 節点にする。入れ子のorパターンも開き、選択肢ごとに表の項目を作る。親は開いた行の選択肢である。そうでない行は
/// そのまま足す。orパターンの入れ子に沿って再帰するので、深さは`E0013`が抑える
/// (docs/implementation/architecture.mdの「再帰してよいデータ」)。
fn expand(pats: &Pats, cells: &mut Cells, row: Line, reached: &mut Reached, out: &mut Vec<Line>) {
    let PatNode::Or(alternatives) = pats.node(cells.head(row.cols)) else {
        out.push(row);
        return;
    };
    let rest = cells.tail(row.cols);
    for &(pat, alternative) in alternatives {
        let line = Line {
            cols: cells.cons(alternative, rest),
            alt: reached.push(pat, &row),
            ..row
        };
        expand(pats, cells, line, reached, out);
    }
}

fn not_covered(examples: &[String]) -> String {
    let shown: Vec<String> = examples
        .iter()
        .take(SHOWN)
        .map(|example| format!("`{example}`"))
        .collect();
    let more = if examples.len() > SHOWN {
        ", and more"
    } else {
        ""
    };
    format!("not covered: {}{more}", shown.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 型`ty`の`n`個の引数の関数。列`i`だけが`heads`のどれかで、ほかが`_`の等式を、後ろの列から順に並べる。
    /// たどりは列ごとに部分行列を分け、仕事は列の数とともに指数で増える。`missing`が真なら最後の頭の等式を除き、
    /// すべてその頭の引数を漏れの例にする。
    fn diagonal(prelude: &str, ty: &str, heads: &[&str], n: usize, missing: bool) -> String {
        let mut text = format!("{prelude}f : {}Int\n", format!("{ty} -> ").repeat(n));
        let heads = if missing {
            &heads[..heads.len() - 1]
        } else {
            heads
        };
        for i in (0..n).rev() {
            for head in heads {
                let row: Vec<&str> = (0..n).map(|j| if j == i { *head } else { "_" }).collect();
                text.push_str(&format!("f {} = 0\n", row.join(" ")));
            }
        }
        text
    }

    /// `f`の等式の行列をたどった後の、アリーナと表の大きさ。
    struct Sizes {
        /// たどる前の行のセルの数。
        rows: usize,
        /// たどった後の行のセルのアリーナの長さと容量。容量は、たどりの途中の長さの最大以上である。
        cells: usize,
        capacity: usize,
        /// 例のアリーナのセルと節点の数。
        example_cells: usize,
        example_pats: usize,
        examples: usize,
        /// 選択肢の節の容量と、選択肢と親の組の数。
        chain: usize,
        pairs: usize,
    }

    fn arena_sizes(text: &str) -> Sizes {
        let (loaded, load) = eml_hir::load(
            &eml_hir::Request::file("test.em", text),
            &eml_hir::MemorySource(&[]),
        );
        let (def_map, names) = eml_hir::def_map(&loaded);
        let (program, lowering) = eml_hir::lower(&def_map, &loaded.modules);
        assert!(load.is_empty() && names.is_empty() && lowering.is_empty());
        let (typed, _) = crate::check(&program, &loaded.files);
        let (id, _) = program
            .functions()
            .find(|(id, function)| id.module == program.entry.unwrap() && function.name == "f")
            .expect("the function `f`");
        let pass = Exhaustive {
            program: &program,
            names: program.names.view(Some(id.module)),
            file: program.file(id.module),
            body: program.body(id).unwrap(),
            store: &typed.types,
            types: typed.bodies.get(id).unwrap(),
            diagnostics: Vec::new(),
        };
        let mut pats = Pats::new();
        let width = pass.body.params.len();
        let rows: Vec<Vec<PatRef>> = match &pass.body.exprs[pass.body.root].kind {
            ExprKind::Match { arms, .. } => arms
                .iter()
                .map(|arm| pass.equation_row(&mut pats, arm.pat).unwrap())
                .collect(),
            _ => vec![pass.row(&mut pats, &pass.body.params).unwrap()],
        };
        let input = rows.len() * width;
        let mut cells = Cells::new();
        let mut reached = Reached::new(rows.len());
        let lines = lines(&mut cells, &rows, &[]);
        let (arena, missing) = pass.walk(&pats, &mut cells, lines, width, &mut reached);
        Sizes {
            rows: input,
            cells: cells.cells.len(),
            capacity: cells.cells.capacity(),
            example_cells: arena.cells.cells.len(),
            example_pats: arena.pats.nodes.len(),
            examples: missing.len(),
            chain: reached.chain.capacity(),
            pairs: reached.pairs.len(),
        }
    }

    /// 対角の行列は部分行列を何千も作る。どのフレームも終わると自分の作ったセルを捨てるので、行のセルの
    /// アリーナは、たどりの途中でも入力の行の数倍までしか伸びない。最後にだけ切り詰めると長さは戻っても容量は
    /// 残るので、容量を調べる。8個のコンストラクタの列は、子の行を作った後に`mark`を取ると、終えた兄弟の行が親の
    /// 終わりまで残って容量が4倍になるのを見せる。例は別のアリーナにあり、返す例の大きさまでしか作らない。
    #[test]
    fn the_arenas_keep_only_the_rows_and_the_examples() {
        let option = ["(Some _)", "None"];
        let data = "data K =\n  | K0 Unit\n  | K1 Unit\n  | K2 Unit\n  | K3 Unit\n  | K4 Unit\n  \
                    | K5 Unit\n  | K6 Unit\n  | K7 Unit\n\n";
        let k = [
            "(K0 _)", "(K1 _)", "(K2 _)", "(K3 _)", "(K4 _)", "(K5 _)", "(K6 _)", "(K7 _)",
        ];
        for missing in [false, true] {
            for (width, text) in [
                (12, diagonal("", "Option Unit", &option, 12, missing)),
                (6, diagonal(data, "K", &k, 6, missing)),
            ] {
                let sizes = arena_sizes(&text);
                assert_eq!(sizes.examples > 0, missing);
                assert_eq!(sizes.cells, sizes.rows);
                assert!(sizes.capacity <= 4 * sizes.rows, "{}", sizes.capacity);
                // 例の1行は`width`個のセルと、`None`のような節点を列ごとに高々1つ持つ。節点の0番は`_`である
                assert!(sizes.example_cells <= sizes.examples * width);
                assert!(sizes.example_pats <= 1 + sizes.examples * width);
            }
        }
    }

    /// 1つの行に`(True | False)`の列が`c`個ある等式。たどりは選択肢の鎖を2^c通り開くが、節はスタックの上の
    /// フレームのものしか残らない。選択肢と親のパターンの組は、最初の列の2つと、後の列ごとの2×2で、4c − 2個である。
    #[test]
    fn the_alternatives_keep_only_the_live_chains() {
        let c = 12;
        let text = format!(
            "f : {}Int\nf {}= 0\n",
            "Bool -> ".repeat(c),
            "(True | False) ".repeat(c)
        );
        let sizes = arena_sizes(&text);
        assert!(sizes.chain <= 4 * c, "{}", sizes.chain);
        assert_eq!(sizes.pairs, 4 * c - 2);
    }
}
