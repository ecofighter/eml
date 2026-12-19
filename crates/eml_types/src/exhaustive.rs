//! パターンの網羅性と到達可能性の検査 (docs/spec/exhaustiveness.md)。型推論と使用回数のパスの後に、型付きHIRの
//! 上で別のパスとして動かす。アルゴリズムはMarangetのusefulnessで、行列を1回たどり、届かない行と漏れている値の
//! 例を同じたどりで求める。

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

/// 検査に使うパターン。変数、`_`、`()`はどれも何にでも合うので区別しない。漏れの例もこの形で作る。`Or`は
/// 選択肢とそのHIRのパターンを持ち、漏れの例には現れない。
#[derive(Debug, Clone)]
enum Pat {
    Wild,
    Con(Ctor, Vec<Pat>),
    Or(Vec<(PatId, Pat)>),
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

type Row = Vec<Pat>;

/// 行列の行。`index`は腕の番号である。`relevant`が偽の行は、`_`の頭のまま完全でない列で特殊化された行で、
/// その到達は既定の行列のほうで決まる。だから、例を求めずに`relevant`な行を持たない部分行列はたどらなくてよい。
/// `alt`は、この行がorパターンを開いて選んだ選択肢の、`Reached::alts`への添字である (0は選んでいない)。
/// `guarded`はガードを持つ腕の行で、値を覆わない。
struct Line {
    pats: Vec<Pat>,
    index: usize,
    relevant: bool,
    guarded: bool,
    alt: u32,
}

/// orパターンを開いて作った選択肢。`parent`は、開いた行がそれまでに選んでいた選択肢である。行を写しても添字を
/// 写すだけで済むよう、選択肢の鎖は表に置く。
struct Alt {
    pat: PatId,
    arm: usize,
    parent: u32,
    reached: bool,
}

/// たどりが届いた腕と選択肢。選択肢の添字`n`は`alts[n - 1]`を指し、0は選択肢を選んでいないことを表す。
struct Reached {
    arms: Vec<bool>,
    alts: Vec<Alt>,
}

impl Reached {
    fn new(arms: usize) -> Self {
        Reached {
            arms: vec![false; arms],
            alts: Vec::new(),
        }
    }

    /// 選択肢を表に足し、その添字を返す。
    fn push(&mut self, pat: PatId, line: &Line) -> u32 {
        self.alts.push(Alt {
            pat,
            arm: line.index,
            parent: line.alt,
            reached: false,
        });
        u32::try_from(self.alts.len()).expect("fewer alternatives than u32::MAX")
    }

    /// 行に届いた印を付ける。選択肢の鎖もたどり、印の付いた選択肢で止まる。その先の鎖はもう印が付いている。
    fn mark(&mut self, line: &Line) {
        self.arms[line.index] = true;
        let mut alt = line.alt;
        while alt != 0 && !self.alts[alt as usize - 1].reached {
            self.alts[alt as usize - 1].reached = true;
            alt = self.alts[alt as usize - 1].parent;
        }
    }

    /// 届かない選択肢。同じ選択肢は行列の写しの数だけ表に入るので、どれかの写しが届けば届いたと
    /// する。腕が届かないときと、親の選択肢が届かないときは、その腕か親を報告するので、ここでは挙げない。1つの
    /// 原因は1度だけ報告する (docs/spec/exhaustiveness.mdの「検査パス」)。
    fn unreachable_alternatives(&self) -> Vec<PatId> {
        let reached: FxHashSet<PatId> = self
            .alts
            .iter()
            .filter(|alt| alt.reached)
            .map(|alt| alt.pat)
            .collect();
        let mut seen = FxHashSet::default();
        let mut out = Vec::new();
        for alt in &self.alts {
            let parent_reached =
                alt.parent == 0 || reached.contains(&self.alts[alt.parent as usize - 1].pat);
            if self.arms[alt.arm]
                && parent_reached
                && !reached.contains(&alt.pat)
                && seen.insert(alt.pat)
            {
                out.push(alt.pat);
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
                    let Some(row) = self.equation_row(arm.pat) else {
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
            _ => match self.row(&self.body.params) {
                Some(row) => (vec![row], Vec::new(), Vec::new()),
                None => return,
            },
        };
        let width = self.body.params.len();
        let Some((reached, missing)) = self.analyze(rows, &guarded, width) else {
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
            .map(|args| {
                iter::once(name.to_string())
                    .chain(args.iter().map(|arg| self.atomic(arg)))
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
    fn equation_row(&self, pat: PatId) -> Option<Row> {
        match (&self.body.pats[pat].kind, self.body.params.len()) {
            (_, 0) => Some(Vec::new()),
            (_, 1) => self.pat(pat).map(|pat| vec![pat]),
            (PatKind::Tuple(elements), _) => self.row(elements),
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
        let Some(rows) = arms
            .iter()
            .map(|arm| self.pat(arm.pat).map(|pat| vec![pat]))
            .collect::<Option<Vec<Row>>>()
        else {
            return;
        };
        let guarded: Vec<bool> = arms.iter().map(|arm| arm.guard.is_some()).collect();
        let Some((reached, missing)) = self.analyze(rows, &guarded, 1) else {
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
        let examples: Vec<String> = missing.iter().map(|row| self.show(&row[0])).collect();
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
        let Some(row) = self.pat(pat).map(|pat| vec![pat]) else {
            return;
        };
        let Some((reached, missing)) = self.analyze(vec![row], &[], 1) else {
            return;
        };
        for pat in reached.unreachable_alternatives() {
            self.unreachable_alternative(codes::UNREACHABLE_ARM, pat);
        }
        if missing.is_empty() {
            return;
        }
        let examples: Vec<String> = missing.iter().map(|row| self.show(&row[0])).collect();
        self.diagnostics.push(
            Diagnostic::error(
                codes::REFUTABLE_PATTERN,
                "this pattern does not match every value",
                Label::new(self.file, self.body.pats[pat].range, label),
            )
            .with_note(not_covered(&examples)),
        );
    }

    fn row(&self, pats: &[PatId]) -> Option<Row> {
        pats.iter().map(|&pat| self.pat(pat)).collect()
    }

    /// `Missing` のパターンと、型が `Error` を含むパターンは `None` にする。構文や型の誤りを報告済みの位置から、
    /// 網羅性の診断を連鎖させない (docs/spec/types.md の「エラーの扱い」)。
    fn pat(&self, id: PatId) -> Option<Pat> {
        if self
            .types
            .pats
            .get(id)
            .is_some_and(|&ty| self.store.contains_error(ty))
        {
            return None;
        }
        match &self.body.pats[id].kind {
            PatKind::Missing => None,
            PatKind::Bind(_) | PatKind::Wildcard | PatKind::Unit => Some(Pat::Wild),
            PatKind::Annot { pat, .. } | PatKind::As { pat, .. } => self.pat(*pat),
            PatKind::Con { ctor, args } => Some(Pat::Con(Ctor::Data(*ctor), self.row(args)?)),
            PatKind::Tuple(elements) => {
                Some(Pat::Con(Ctor::Tuple(elements.len()), self.row(elements)?))
            }
            PatKind::Literal(literal) => Some(Pat::Con(Ctor::Literal(literal.clone()), Vec::new())),
            PatKind::Or(alternatives) => alternatives
                .iter()
                .map(|&alternative| Some((alternative, self.pat(alternative)?)))
                .collect::<Option<_>>()
                .map(Pat::Or),
        }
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

    /// 行ごとの到達と、漏れの例。混ざった位置があれば`None`である。
    /// `guarded`は、行ごとの、ガードを持つかの印である。
    fn analyze(
        &self,
        rows: Vec<Row>,
        guarded: &[bool],
        width: usize,
    ) -> Option<(Reached, Vec<Row>)> {
        if self.mixed(&rows, width) {
            return None;
        }
        let mut reached = Reached::new(rows.len());
        let lines: Vec<Line> = rows
            .into_iter()
            .enumerate()
            .map(|(index, pats)| Line {
                pats,
                index,
                relevant: true,
                guarded: guarded.get(index).copied().unwrap_or(false),
                alt: 0,
            })
            .collect();
        let missing = self.walk(&lines, width, SHOWN + 1, &mut reached);
        Some((reached, missing))
    }

    /// 同じ位置に別の型の頭 (違う型のコンストラクタ、違う幅のタプル、リテラルとコンストラクタ) を置くパターンが
    /// あるか。たどる前に一度に調べるので、たどりは混ざった列に出会わない。
    fn mixed(&self, rows: &[Row], width: usize) -> bool {
        let mut shapes: Vec<Option<Shape>> = vec![None; width];
        let mut places: FxHashMap<(usize, Parent, usize), usize> = FxHashMap::default();
        let mut work: Vec<(usize, &Pat)> = Vec::new();
        for row in rows {
            work.extend(row.iter().enumerate());
            while let Some((place, pat)) = work.pop() {
                let (ctor, args) = match pat {
                    Pat::Wild => continue,
                    // 選択肢はどれも同じ位置に置かれる
                    Pat::Or(alternatives) => {
                        work.extend(
                            alternatives
                                .iter()
                                .map(|(_, alternative)| (place, alternative)),
                        );
                        continue;
                    }
                    Pat::Con(ctor, args) => (ctor, args),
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
                for (field, arg) in args.iter().enumerate() {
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

    fn column(&self, rows: &[Line]) -> Column<'a> {
        let mut kind = Kind::Wild;
        let mut groups: Vec<(Ctor, Vec<usize>)> = Vec::new();
        let mut slots: FxHashMap<&Ctor, usize> = FxHashMap::default();
        let mut wild = Vec::new();
        for (at, row) in rows.iter().enumerate() {
            let ctor = match &row.pats[0] {
                Pat::Wild => {
                    wild.push(at);
                    continue;
                }
                Pat::Con(ctor, _) => ctor,
                Pat::Or(_) => unreachable!("or-patterns are expanded before the column is read"),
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

    /// 行列を1回たどり、届く行に`reached`の印を付け、長さ`width`の漏れの例を`limit`個まで作る。完全な列は
    /// コンストラクタごとに調べる。そうでない列は、現れたコンストラクタごとに届く行のためだけに調べ、既定の行列で
    /// 残りの列の例を作り、欠けたコンストラクタか`_`を頭に付ける。
    /// 先頭の列にorパターンがあれば、列を読む前にその行を選択肢ごとの行に開き、開いた行列をたどり直す。
    /// ガードを持つ行は、届けば印を付けるが値を覆わないので、すべて`_`の行でも次の腕の行へ進む。
    fn walk(&self, rows: &[Line], width: usize, limit: usize, reached: &mut Reached) -> Vec<Row> {
        let mut rows = rows;
        while let Some(first) = rows.first()
            && first.pats.iter().all(|pat| matches!(pat, Pat::Wild))
        {
            reached.mark(first);
            if !first.guarded {
                return Vec::new();
            }
            // ガードが偽なら次の腕へ進むので、同じ腕の後の選択肢は試されない。orパターンを開いた行は並んでいる
            let arm = first.index;
            let next = rows.iter().position(|row| row.index != arm);
            rows = &rows[next.unwrap_or(rows.len())..];
        }
        if rows.is_empty() {
            return if limit > 0 {
                vec![vec![Pat::Wild; width]]
            } else {
                Vec::new()
            };
        }
        if limit == 0 && !rows.iter().any(|row| row.relevant) {
            return Vec::new();
        }
        if rows.iter().any(|row| matches!(row.pats[0], Pat::Or(_))) {
            let mut expanded = Vec::with_capacity(rows.len());
            for row in rows {
                expand(row, reached, &mut expanded);
            }
            return self.walk(&expanded, width, limit, reached);
        }
        let Column {
            kind,
            mut groups,
            wild,
        } = self.column(rows);
        let complete = match kind {
            Kind::Data { all } => groups.len() == all.len(),
            Kind::Tuple => true,
            Kind::Wild | Kind::Literal => false,
        };
        let mut found = Vec::new();
        if complete {
            groups.sort_by_key(|(ctor, _)| match ctor {
                Ctor::Data(id) => self.program[*id].tag,
                _ => 0,
            });
            for (ctor, members) in &groups {
                let arity = self.arity(ctor);
                let inner = self.walk(
                    &specialize(rows, arity, members, &wild, true),
                    arity + width - 1,
                    limit.saturating_sub(found.len()),
                    reached,
                );
                for mut values in inner {
                    let rest = values.split_off(arity);
                    let mut row = vec![Pat::Con(ctor.clone(), values)];
                    row.extend(rest);
                    found.push(row);
                }
            }
        } else {
            for (ctor, members) in &groups {
                let arity = self.arity(ctor);
                self.walk(
                    &specialize(rows, arity, members, &wild, false),
                    arity + width - 1,
                    0,
                    reached,
                );
            }
            let default: Vec<Line> = wild
                .iter()
                .map(|&at| Line {
                    pats: rows[at].pats[1..].to_vec(),
                    index: rows[at].index,
                    relevant: rows[at].relevant,
                    guarded: rows[at].guarded,
                    alt: rows[at].alt,
                })
                .collect();
            let rest = self.walk(&default, width - 1, limit, reached);
            if !rest.is_empty() {
                let heads: Vec<Pat> = match kind {
                    Kind::Data { all } => {
                        let seen: FxHashSet<&Ctor> = groups.iter().map(|(ctor, _)| ctor).collect();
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
                            heads.push(Pat::Con(ctor, vec![Pat::Wild; arity]));
                        }
                        heads
                    }
                    Kind::Wild | Kind::Tuple | Kind::Literal => vec![Pat::Wild],
                };
                'outer: for head in &heads {
                    for values in &rest {
                        if found.len() >= limit {
                            break 'outer;
                        }
                        let mut row = vec![head.clone()];
                        row.extend(values.iter().cloned());
                        found.push(row);
                    }
                }
            }
        }
        found.truncate(limit);
        found
    }

    fn show(&self, pat: &Pat) -> String {
        match pat {
            Pat::Wild => "_".to_string(),
            Pat::Con(Ctor::Data(ctor), _) if *ctor == self.program.lang.nil => "[]".to_string(),
            Pat::Con(Ctor::Data(ctor), args) if *ctor == self.program.lang.cons => {
                self.show_cons(args)
            }
            Pat::Con(Ctor::Data(ctor), args) if self.program[*ctor].field_names.is_some() => {
                self.show_record(*ctor, args)
            }
            Pat::Con(Ctor::Data(ctor), args) => {
                let name = self.names.constructor(*ctor);
                // 中置のコンストラクタは `:` で始まる演算子である (docs/spec/declarations.md の「`data` と `type`」)。
                // 表示名は修飾されうるので、宣言の名前で見分ける
                let infix = self.program[*ctor].name.starts_with(':');
                match args.as_slice() {
                    [] => name.to_string(),
                    [left, right] if infix => {
                        format!("{} {name} {}", self.atomic(left), self.atomic(right))
                    }
                    args => iter::once(name.to_string())
                        .chain(args.iter().map(|arg| self.atomic(arg)))
                        .collect::<Vec<_>>()
                        .join(" "),
                }
            }
            Pat::Con(Ctor::Tuple(_), elements) => {
                let elements: Vec<String> =
                    elements.iter().map(|element| self.show(element)).collect();
                format!("({})", elements.join(", "))
            }
            Pat::Con(Ctor::Literal(_), _) => {
                unreachable!("a literal column is never complete, so examples hold `_` there")
            }
            Pat::Or(_) => unreachable!("examples are built from wildcards and constructors"),
        }
    }

    /// 名前付きのフィールドを持つコンストラクタは、レコードのパターンの形 `Rect { high = False }` で書く。パターンは
    /// フィールドを省けるので、例が `_` のフィールドは書かない。すべて `_` なら `Circle {}` と書く
    /// (docs/spec/exhaustiveness.md の「検査パス」)。
    fn show_record(&self, ctor: ConstructorId, args: &[Pat]) -> String {
        let name = self.names.constructor(ctor);
        let fields: Vec<String> = self.program[ctor]
            .field_names
            .iter()
            .flatten()
            .zip(args)
            .filter(|(_, arg)| !matches!(arg, Pat::Wild))
            .map(|(field, arg)| format!("{} = {}", field.name, self.show(arg)))
            .collect();
        if fields.is_empty() {
            format!("{name} {{}}")
        } else {
            format!("{name} {{ {} }}", fields.join(", "))
        }
    }

    /// Prelude の `::` の鎖。`[]` で終わればリストの形、それ以外は右結合の `::` で書く。`::` は Prelude だけが
    /// 定義できるので、表示の表によらず修飾しない (docs/spec/exhaustiveness.md の「検査パス」)。
    fn show_cons(&self, args: &[Pat]) -> String {
        let (heads, tail) = self.cons_chain(args);
        if self.is_nil(tail) {
            let items: Vec<String> = heads.iter().map(|head| self.show(head)).collect();
            return format!("[{}]", items.join(", "));
        }
        let mut parts: Vec<String> = heads.iter().map(|head| self.atomic(head)).collect();
        parts.push(self.show(tail));
        parts.join(" :: ")
    }

    /// Prelude の `::` の鎖を、頭の並びと、`::` でない最後の残りに分ける。`args` は `::` の引数である。
    /// HIR がコンストラクタの引数の個数を確かめ (E1016)、例はどれも引数をすべて持つので、`::` の引数はいつも2つある。
    fn cons_chain<'p>(&self, args: &'p [Pat]) -> (Vec<&'p Pat>, &'p Pat) {
        let mut heads = vec![&args[0]];
        let mut tail = &args[1];
        while let Pat::Con(Ctor::Data(ctor), args) = tail {
            if *ctor != self.program.lang.cons {
                break;
            }
            heads.push(&args[0]);
            tail = &args[1];
        }
        (heads, tail)
    }

    fn is_nil(&self, pat: &Pat) -> bool {
        matches!(pat, Pat::Con(Ctor::Data(ctor), _) if *ctor == self.program.lang.nil)
    }

    /// 引数の位置に置く書き方。引数を持つコンストラクタは括弧で囲む。タプルは自分の括弧を持つ。
    /// リストの形は `[...]` で、レコードの形は `{...}` で閉じているので囲まない。
    fn atomic(&self, pat: &Pat) -> String {
        match pat {
            Pat::Con(Ctor::Data(ctor), args)
                if !args.is_empty()
                    && !self.is_list_literal(pat)
                    && self.program[*ctor].field_names.is_none() =>
            {
                format!("({})", self.show(pat))
            }
            _ => self.show(pat),
        }
    }

    /// `[]` で終わる Prelude の `::` の鎖か。リストの形で書くので括弧が要らない。
    fn is_list_literal(&self, pat: &Pat) -> bool {
        match pat {
            Pat::Con(Ctor::Data(ctor), args) if *ctor == self.program.lang.cons => {
                self.is_nil(self.cons_chain(args).1)
            }
            _ => self.is_nil(pat),
        }
    }
}

/// `members` (頭がそのコンストラクタの行) と`wild` (頭が`_`の行) を行の順に合わせて特殊化する。`keep`が偽なら
/// 列は完全でなく、`_`の行の到達は既定の行列で決まるので、その行の`relevant`を落とす。
fn specialize(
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
        let row = &rows[at];
        let (head, rest) = row.pats.split_first().expect("a column exists");
        let (mut pats, relevant) = match head {
            Pat::Con(_, args) => (args.clone(), row.relevant),
            Pat::Wild => (vec![Pat::Wild; arity], row.relevant && keep),
            Pat::Or(_) => unreachable!("or-patterns are expanded before specializing"),
        };
        pats.extend_from_slice(rest);
        out.push(Line {
            pats,
            index: row.index,
            relevant,
            guarded: row.guarded,
            alt: row.alt,
        });
    }
    out
}

/// 先頭の列がorパターンの行を、選択肢ごとの行にして`out`に足す。入れ子のorパターンも開き、選択肢ごとに表の項目を
/// 作る。親は開いた行の選択肢である。そうでない行はそのまま写す。
fn expand(row: &Line, reached: &mut Reached, out: &mut Vec<Line>) {
    let Pat::Or(alternatives) = &row.pats[0] else {
        out.push(Line {
            pats: row.pats.clone(),
            index: row.index,
            relevant: row.relevant,
            guarded: row.guarded,
            alt: row.alt,
        });
        return;
    };
    for (pat, alternative) in alternatives {
        let mut pats = row.pats.clone();
        pats[0] = alternative.clone();
        let line = Line {
            pats,
            index: row.index,
            relevant: row.relevant,
            guarded: row.guarded,
            alt: reached.push(*pat, row),
        };
        expand(&line, reached, out);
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
