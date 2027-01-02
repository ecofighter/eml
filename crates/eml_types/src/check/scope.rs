//! 範囲を持つ定数 (docs/spec/types.mdの「範囲の外へ出る閉包」)。`var`の地点のエフェクト`L`、開いた領域の定数`h`、
//! handlerの節の操作の型変数とrow変数は、どれもその範囲の中の深さを持つ`Token`である。範囲の外へ出たかは束縛の走査が
//! 決め (`table/level.rs`)、ここは範囲の出入り、範囲の記録、脱出の診断、本体の終わりの確かめを持つ。

use std::rc::Rc;

use eml_diagnostics::{Diagnostic, FileId, Label as DiagnosticLabel, TextRange};
use eml_hir::{
    Body, ConstructorId, ExprId, ExprKind, IndexBase, LocalId, NamesView, OperationId, Program,
    Res, VarId,
};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::codes;
use crate::kind::KindReason;
use crate::store::TypeStore;
use crate::table::{Binding, Child, Escape, Exporter, Label, Row, Table, Tail, Token, Ty, TyShape};
use crate::walk::{PostOrder, Step};

use super::body::{BodyCheck, BodyTyping, CallRows};

/// 型検査の間の範囲。`head`は範囲の頭で、診断の2つ目のラベルが指す。`inside`は範囲の中で、本体の終わりの確かめが
/// その外に`tokens`がないことを確かめる。`value`は範囲の値の型で、外の深さの変数である。
#[derive(Debug, Clone)]
pub(crate) struct Scope {
    pub kind: ScopeKind,
    pub tokens: Vec<Token>,
    pub head: TextRange,
    pub inside: TextRange,
    pub value: Option<Ty>,
}

#[derive(Debug, Clone)]
pub(crate) enum ScopeKind {
    /// `var`の範囲。`node`は`ExprKind::Var`の式である。
    Var { var: VarId, node: ExprId },
    /// 領域を隠すコンストラクタのパターン。`Scope::head`はパターンの範囲で、`inside`は変数が見えるコードの範囲
    /// である。`hidden`は、隠した領域に置いた型である。
    Opening {
        ctor: ConstructorId,
        hidden: Vec<Ty>,
    },
    /// handlerの節。`effect`は扱うエフェクトのラベルで、型引数はhandleごとの変数である。
    Clause { op: OperationId, effect: Label },
}

/// 範囲に入る前の深さと、範囲の数。
#[derive(Clone, Copy)]
pub(super) struct Mark {
    level: u32,
    scopes: usize,
}

/// 範囲が外へ渡す値。
pub(super) enum Leaving {
    /// 範囲の外の型で検査した値。
    Checked(Ty),
    /// 範囲の中で推論した型の値と、その位置。
    Inferred(Ty, TextRange),
}

impl BodyCheck<'_, '_> {
    /// パターンを結ぶ前に印を付ける。パターンの変数が見える所を検査し終えたら、`leave`で出る。パターンが何も
    /// 開かなければ、出ても何も変わらない (docs/spec/types.mdの「隠した領域」)。
    pub(super) fn mark(&self) -> Mark {
        Mark {
            level: self.table.level,
            scopes: self.typing.scopes.len(),
        }
    }

    /// 印の深さに戻り、範囲の値の型を返す。範囲を出る道はここだけである。中で推論した型は外の深さの新しい変数を
    /// 通す。範囲の中で作った型が外へ出る道は外の変数の束縛と範囲の値だけになり、どちらも束縛の走査を通る
    /// (docs/spec/types.mdの「範囲の外へ出る閉包」)。
    pub(super) fn leave(&mut self, mark: Mark, value: Leaving) -> Ty {
        let inner = std::mem::replace(&mut self.table.level, mark.level);
        let out = match value {
            Leaving::Checked(ty) => ty,
            Leaving::Inferred(ty, _) if inner == mark.level => ty,
            Leaving::Inferred(ty, range) => {
                let out = self.table.fresh_var();
                let unified =
                    self.with_kind_origin(range, KindReason::Unified, |this| this.equate(out, ty));
                debug_assert!(
                    unified.is_ok(),
                    "a fresh variable takes the value of its scope"
                );
                out
            }
        };
        // 診断が、開いた範囲の値として名指す
        for scope in &mut self.typing.scopes[mark.scopes..] {
            if let ScopeKind::Opening { .. } = scope.kind {
                scope.value.get_or_insert(out);
            }
        }
        out
    }

    /// 1つ深い範囲で`check`を走らせる。
    pub(super) fn with_scope(&mut self, check: impl FnOnce(&mut Self) -> Leaving) -> Ty {
        let mark = self.mark();
        self.table.level += 1;
        let value = check(self);
        self.leave(mark, value)
    }

    /// 閉路のパスを走らせ、切った結び目をE2005として報告する(docs/spec/types.mdの「推論」)。
    pub(super) fn settle(&mut self) {
        let range = self.body.exprs[self.body.root].range;
        super::settle(self.table, self.file, range, self.diagnostics);
    }

    /// 本体の検査を終え、包含とクラスの制約を解き始める。解く間に作る変数は、束縛されるまで深さを持たない。どの深さの
    /// 型にも束縛でき、外の深さの変数の束縛に入ると、その走査が深さを下げるからである。脱出を決めるのは束縛される
    /// 変数の深さなので、解く間の今の深さは脱出の判定に使わない (docs/spec/types.mdの「範囲の外へ出る閉包」)。
    pub(super) fn start_solving(&mut self) {
        self.settle();
        assert_eq!(self.table.level, 0, "every scope is left before solving");
        debug_assert_eq!(
            self.uses.len(),
            self.table.asked,
            "the reading lists every use that it asks the table to solve"
        );
        self.table.level = u32::MAX;
    }
}

/// 記録した脱出を、範囲ごとに1件の診断にする。範囲の最初の記録を使う。後の記録は、同じ脱出を別の束縛で見たものである。
/// 定数から範囲への表と、本体の参照の索引は1度だけ作る。範囲ごとに本体を歩き直すと、範囲の数と本体の大きさの積の
/// 時間になるからである。
pub(super) fn report(
    program: &Program,
    file: FileId,
    body: &Body,
    table: &mut Table<'_>,
    types: &mut TypeStore,
    typing: &BodyTyping,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let escapes = table.take_escapes();
    if escapes.is_empty() {
        return;
    }
    let mut scope_of: FxHashMap<Token, usize> = FxHashMap::default();
    for (index, scope) in typing.scopes.iter().enumerate() {
        for &token in &scope.tokens {
            scope_of.entry(token).or_insert(index);
        }
    }
    let refs = references(body);
    let mut reported = vec![false; typing.scopes.len()];
    for escape in escapes {
        let index = *scope_of
            .get(&escape.token)
            .expect("every scoped constant belongs to a scope of its body");
        if std::mem::replace(&mut reported[index], true) {
            continue;
        }
        let scope = &typing.scopes[index];
        let render = Render {
            program,
            names: program.names.view(program.module_of(file)),
            file,
            body,
            table,
            typing,
            scope,
            escape: &escape,
            refs: &refs,
        };
        diagnostics.push(render.diagnostic(types));
    }
}

/// 局所変数か`var`を参照する式。
#[derive(Clone, Copy)]
enum Ref {
    Local(LocalId),
    Var(VarId),
}

/// 本体の局所変数と`var`の参照を、始まりの位置の順に並べる。範囲の中の参照は、その続きの一部になる。
fn references(body: &Body) -> Vec<(TextRange, Ref)> {
    let mut refs: Vec<(TextRange, Ref)> = body
        .exprs
        .iter()
        .filter_map(|(_, expr)| {
            let reference = match expr.kind {
                ExprKind::Path(Res::Local(local)) => Ref::Local(local),
                ExprKind::VarGet(var)
                | ExprKind::Assign { var, .. }
                | ExprKind::IndexAssign { var, .. }
                | ExprKind::Index {
                    base: IndexBase::Var(var),
                    ..
                } => Ref::Var(var),
                _ => return None,
            };
            Some((expr.range, reference))
        })
        .collect();
    refs.sort_by_key(|(range, _)| range.start());
    refs
}

/// 1件の脱出の診断を作る。
struct Render<'r, 't> {
    program: &'r Program,
    /// 本体のモジュールから見た表示名。診断の主のラベルは本体にある。
    names: NamesView<'r>,
    file: FileId,
    body: &'r Body,
    table: &'r Table<'t>,
    typing: &'r BodyTyping,
    scope: &'r Scope,
    escape: &'r Escape,
    /// 本体の参照の索引(`references`)。
    refs: &'r [(TextRange, Ref)],
}

impl Render<'_, '_> {
    fn diagnostic(&self, types: &mut TypeStore) -> Diagnostic {
        let (text, bound) = self.primary_text(types);
        // 由来の位置がなければ、範囲の頭を指す
        let (file, range) = self
            .escape
            .span
            .map_or((self.file, self.scope.head), |span| (span.file, span.range));
        let mut diagnostic = self.error(DiagnosticLabel::new(file, range, text));
        if let Some((name, at)) = bound {
            diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
                self.file,
                at,
                format!("`{name}` is bound outside {}", self.outside()),
            ));
        }
        if (file, range) != (self.file, self.scope.head) {
            diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
                self.file,
                self.scope.head,
                self.head_text(),
            ));
        }
        match self.help() {
            Some(help) => diagnostic.with_help(help),
            None => diagnostic,
        }
    }

    /// 番号、見出し、noteは範囲の種類で決まる。
    fn error(&self, label: DiagnosticLabel) -> Diagnostic {
        let program = self.program;
        match &self.scope.kind {
            ScopeKind::Var { var, .. } => {
                let name = &self.body.vars[*var].name;
                Diagnostic::error(
                    codes::VAR_ESCAPES,
                    format!("a function that uses the variable `{name}` can escape its scope"),
                    label,
                )
                .with_note(
                    "each run of a `var` statement makes a new variable, so a function that uses one must not outlive its scope",
                )
            }
            ScopeKind::Opening { ctor, .. } => {
                let h = self.token_text();
                let ctor = self.names.constructor(*ctor);
                Diagnostic::error(
                    codes::REGION_ESCAPES,
                    format!("a value of the region `{h}` can escape the pattern that opened it"),
                    label,
                )
                .with_note(format!(
                    "`{ctor}` hides its region, and each pattern that opens it gives the region a new name; a type that mentions `{h}` must not outlive the variables of the pattern"
                ))
            }
            ScopeKind::Clause { op, .. } => {
                let op = &program[*op].name;
                let (what, name) = self.token_name();
                Diagnostic::error(
                    codes::OPERATION_VAR_ESCAPES,
                    format!("the {what} `{name}` of the operation `{op}` can escape its clause"),
                    label,
                )
                .with_note(format!(
                    "each `perform` of `{op}` chooses its own `{name}`, so a value whose type mentions `{name}` must stay in the clause that receives it"
                ))
            }
        }
    }

    /// 節の変数の種類と名前。
    fn token_name(&self) -> (&'static str, &str) {
        let what = match self.escape.token {
            Token::Rigid(_) => "type variable",
            Token::Row(_) => "row variable",
            Token::Effect(_) => unreachable!("a clause binds type and row variables only"),
        };
        (what, self.token_text())
    }

    /// 範囲の外を言う句。
    fn outside(&self) -> &'static str {
        match self.scope.kind {
            ScopeKind::Var { .. } => "the scope",
            ScopeKind::Opening { .. } => "the scope of this pattern",
            ScopeKind::Clause { .. } => "the clause",
        }
    }

    /// 範囲の値を言う句。
    fn value(&self) -> &'static str {
        match self.scope.kind {
            ScopeKind::Var { .. } | ScopeKind::Opening { .. } => "the value of the scope",
            ScopeKind::Clause { .. } => "the value of the `handle`",
        }
    }

    /// 定数を持つことを言う句。`var`の`L`は型に書けないので、型を示さずに言う。
    fn mentions(&self) -> String {
        match &self.scope.kind {
            ScopeKind::Var { var, .. } => format!(
                "can hold a function that uses `{}`",
                self.body.vars[*var].name
            ),
            _ => format!("mentions `{}`", self.token_text()),
        }
    }

    fn show(&self, types: &mut TypeStore, ty: Ty) -> String {
        let id = Exporter::for_text(self.table, types, &self.names).export(ty);
        types.display(id, &self.names).to_string()
    }

    fn show_label(&self, types: &mut TypeStore, label: &Label) -> String {
        let shown = Exporter::for_text(self.table, types, &self.names).label(label);
        shown.display(types, &self.names).to_string()
    }

    /// 主なラベルの文と、名指した範囲の外の束縛の名前と位置。束縛した変数が範囲の値か範囲の外の束縛の型にあれば、
    /// それを名指す。
    fn primary_text(&self, types: &mut TypeStore) -> (String, Option<(String, TextRange)>) {
        let outside = self.outside();
        let mentions = self.mentions();
        let binding = &self.escape.binding;
        let (named, whole, bound) = match self.named() {
            Some((None, whole)) => (Some(self.value().to_string()), whole, None),
            Some((Some((name, range)), whole)) => (
                Some(format!("the type of `{name}`")),
                whole,
                Some((name, range)),
            ),
            None => (None, true, None),
        };
        let subject = match (binding, named) {
            (Binding::Ty(..), Some(named)) => named,
            (Binding::Ty(..), None) => format!("a type from outside {outside}"),
            (Binding::Row(..), Some(named)) => format!("an effect row in {named}"),
            (Binding::Row(..), None) => format!("an effect row from outside {outside}"),
        };
        // `var`の`L`は型に書けないので、型を示さずに言う
        if let ScopeKind::Var { .. } = self.scope.kind {
            return (format!("here {subject} {mentions}"), bound);
        }
        let text = match binding {
            Binding::Ty(..) if !whole => {
                format!("here {subject} comes to mention `{}`", self.token_text())
            }
            Binding::Ty(_, ty) => {
                let shown = self.show(types, *ty);
                if shown == self.token_text() {
                    format!("here {subject} becomes `{shown}`")
                } else {
                    format!("here {subject} becomes `{shown}`, which {mentions}")
                }
            }
            Binding::Row(_, row) => {
                let token = self.escape.token;
                let row = self.table.resolve_row(row);
                // ここに来る定数は型かrowの変数なので、ラベルでは型引数だけが持つ
                let found = row
                    .parametric()
                    .map(|(effect, args)| Label {
                        effect,
                        args: args.to_vec(),
                    })
                    .find(|label| self.table.label_carries(token, label));
                match &found {
                    Some(label) => {
                        let shown = self.show_label(types, label);
                        format!("here {subject} gets the effect `{shown}`, which {mentions}")
                    }
                    None => format!("here {subject} ends in `{}`", self.token_text()),
                }
            }
        };
        (text, bound)
    }

    /// 定数の名前。領域の定数と節の変数だけが型やrowに書ける。
    fn token_text(&self) -> &str {
        match self.escape.token {
            Token::Rigid(rigid) => self.table.rigid_name(rigid),
            Token::Row(var) => self.table.row_name(var),
            Token::Effect(_) => unreachable!("an effect token is not shown"),
        }
    }

    /// 名指すものと、その型全体が束縛で決まるか。名指すのは、束縛した変数を型に持つ範囲の値(`None`)か、範囲の外で
    /// 結んだ局所変数か`var`の名前と位置である。1つの歩きで候補を順に探し、予算を使い切ったら名指さない
    /// (docs/implementation/diagnostics.mdの「表示」)。
    fn named(&self) -> Option<(Option<(String, TextRange)>, bool)> {
        let binding = &self.escape.binding;
        let mut reach = self.table.reaches_any(binding);
        if let Some(value) = self.scope.value
            && reach.reaches(value)?
        {
            return Some((None, self.table.is_bound_by(value, binding)));
        }
        for (name, range, ty) in self.outer_bindings() {
            if reach.reaches(ty)? {
                let whole = self.table.is_bound_by(ty, binding);
                return Some((Some((name.clone(), range)), whole));
            }
        }
        None
    }

    /// 範囲の中で参照する、範囲の外で結んだ`var`と局所変数を、探す順に並べる。範囲の外で結んで範囲の中から見える
    /// 束縛は、字句の入れ子により範囲の全体で見えるので、範囲の頭でも見える。参照のない束縛は、範囲から見えるかが
    /// 分からないので名指さない。代入で値が入る`var`を、それを写した局所変数より先に探す。どちらも後に結んだもの
    /// (内側のもの)から探す。
    fn outer_bindings(&self) -> impl Iterator<Item = (&String, TextRange, Ty)> {
        let inside = self.scope.inside;
        let from = self
            .refs
            .partition_point(|(range, _)| range.start() < inside.start());
        let mut locals = Vec::new();
        let mut vars = Vec::new();
        for &(range, reference) in self.refs[from..]
            .iter()
            .take_while(|(range, _)| range.start() <= inside.end())
        {
            if !inside.contains_range(range) {
                continue;
            }
            match reference {
                Ref::Local(local) => locals.push(local),
                Ref::Var(var) => vars.push(var),
            }
        }
        locals.sort_unstable_by(|a, b| b.cmp(a));
        locals.dedup();
        vars.sort_unstable_by(|a, b| b.cmp(a));
        vars.dedup();
        let opened = match self.scope.kind {
            ScopeKind::Opening { .. } => Some(self.scope.head),
            _ => None,
        };
        let outside = move |range: TextRange| {
            !inside.contains_range(range) && !opened.is_some_and(|head| head.contains_range(range))
        };
        let vars = vars.into_iter().filter_map(|var| {
            let &ty = self.typing.vars.get(var)?;
            let var = &self.body.vars[var];
            Some((&var.name, var.range, ty))
        });
        let locals = locals.into_iter().filter_map(|local| {
            let &ty = self.typing.locals.get(local)?;
            let local = &self.body.locals[local];
            Some((&local.name, local.range, ty))
        });
        vars.chain(locals)
            .filter(move |&(_, range, _)| outside(range))
    }

    fn head_text(&self) -> String {
        match &self.scope.kind {
            ScopeKind::Var { var, .. } => {
                format!("the scope of `{}` starts here", self.body.vars[*var].name)
            }
            ScopeKind::Opening { .. } => {
                format!("the region `{}` is opened here", self.token_text())
            }
            ScopeKind::Clause { op, .. } => format!(
                "`{}` belongs to this clause of `{}`",
                self.token_text(),
                self.program[*op].name
            ),
        }
    }

    /// 節の型変数なら、エフェクトの型引数にするのがふつうの直し方である。脱出がエフェクトの型引数を通るときはすでに
    /// そうなっているので、付けない。
    fn help(&self) -> Option<String> {
        match &self.scope.kind {
            ScopeKind::Var { .. } => None,
            ScopeKind::Opening { .. } => Some(super::heap::KEEP_WITH_ARENA.to_string()),
            ScopeKind::Clause { op, effect } => {
                let Token::Rigid(_) = self.escape.token else {
                    return None;
                };
                let binding = &self.escape.binding;
                let through_effect = effect
                    .args
                    .iter()
                    .any(|&arg| self.table.reaches(arg, binding));
                (!through_effect).then(|| {
                    format!(
                        "if every `perform` of `{}` uses one type, make `{}` a parameter of the effect `{}`",
                        self.program[*op].name,
                        self.token_text(),
                        self.names.effect(effect.effect),
                    )
                })
            }
        }
    }
}

/// 開くパターンが、隠した領域のどれにも、自分だけの定数を置いて見張っているか (docs/spec/types.mdの「隠した領域」)。
/// 2つの領域が1つの名前を持てば、閉じた領域のセルをほかの領域の`finish`の中で読める。数は宣言から、型は具体化から読む。
pub(super) fn openings_hold(program: &Program, table: &Table<'_>, scopes: &[Scope]) -> bool {
    let mut seen = FxHashSet::default();
    scopes.iter().all(|scope| match &scope.kind {
        ScopeKind::Opening { ctor, hidden } => {
            hidden.len() == program[*ctor].hidden.len()
                && hidden.len() == scope.tokens.len()
                && hidden.iter().zip(&scope.tokens).all(|(&ty, &token)| {
                    table.opened_region(ty) == Some(token) && seen.insert(token)
                })
        }
        ScopeKind::Var { .. } | ScopeKind::Clause { .. } => true,
    })
}

/// どの範囲の定数も範囲の外の式、束縛、rowに現れないことを確かめる。本体に誤りの診断がないときだけ
/// 呼ぶ。誤りのある本体は、確かめが判断できない`Error`の型を持つためである。深さの置き方を、束縛の走査と別の道で
/// 確かめる (docs/spec/types.mdの「範囲の外へ出る閉包」)。
///
/// 見張る定数をまとめて、型付けの項目を1回だけ歩く。定数ごとに歩くと、費用が範囲の数と項目の数と型の大きさの積になり、
/// `var`を上限まで並べた本体で数秒かかるためである。
pub(super) fn escaping(
    body: &Body,
    table: &Table<'_>,
    typing: &BodyTyping,
) -> Option<(Token, TextRange)> {
    let mut watched = Vec::new();
    for scope in &typing.scopes {
        let (node, pattern) = match scope.kind {
            ScopeKind::Var { node, .. } => (Some(node), None),
            ScopeKind::Opening { .. } => (None, Some(scope.head)),
            ScopeKind::Clause { .. } => (None, None),
        };
        watched.extend(scope.tokens.iter().map(|&token| Watched {
            token,
            inside: scope.inside,
            pattern,
            node,
        }));
    }
    if watched.is_empty() {
        return None;
    }
    let mut below = Below::new(table, &watched);
    let found = first_outside(
        &mut below,
        &watched,
        typed_ranges(body, typing),
        row_ranges(body, typing),
    );
    // 範囲の順、定数の順に見るので、複数が漏れていても、最初に報告するものは項目の歩きの順に依らない
    for (index, (entry, found)) in watched.iter().zip(found).enumerate() {
        if let Some(range) = found {
            return Some((entry.token, range));
        }
        // `var`のノードは範囲と同じ所にあるので、ノードの型と外のrowは項目の歩きの外で確かめる
        if let Some(node) = entry.node {
            let held_by_type = typing
                .exprs
                .get(node)
                .is_some_and(|&ty| holds(&below.ty(ty), index));
            let held_by_row = match typing.calls.get(node) {
                Some(CallRows::Handle { outer, .. }) => holds(&below.row(outer), index),
                _ => false,
            };
            if held_by_type || held_by_row {
                return Some((entry.token, body.exprs[node].range));
            }
        }
    }
    None
}

#[cfg(test)]
fn check_contained(body: &Body, table: &Table<'_>, typing: &BodyTyping) {
    if let Some((token, range)) = escaping(body, table, typing) {
        escaped(token, range);
    }
}

#[cfg(test)]
fn escaped(token: Token, range: TextRange) -> ! {
    panic!("the scoped constant {token:?} escaped past its check at {range:?}");
}

/// 見張る定数。`pattern`は領域を開いたパターンの範囲で、中の型は定数を持ってよい。`node`は`var`の範囲のノードである。
struct Watched {
    token: Token,
    inside: TextRange,
    pattern: Option<TextRange>,
    node: Option<ExprId>,
}

/// 型やrowの下にある、見張る定数の番号の昇順の列。なければ`None`で、子が1つだけ持つときは列を共有する。
type Held = Option<Rc<[u32]>>;

fn holds(held: &Held, index: usize) -> bool {
    held.as_ref()
        .is_some_and(|held| held.binary_search(&(index as u32)).is_ok())
}

fn union(mut parts: Vec<Rc<[u32]>>) -> Held {
    if parts.len() <= 1 {
        return parts.pop();
    }
    let mut all: Vec<u32> = parts.iter().flat_map(|part| part.iter().copied()).collect();
    all.sort_unstable();
    all.dedup();
    Some(all.into())
}

/// 型の節点ごとの`Held`を1度だけ求める覚え書き。
struct Below<'a, 't> {
    table: &'a Table<'t>,
    tokens: FxHashMap<Token, Rc<[u32]>>,
    types: FxHashMap<Ty, Held>,
}

impl<'a, 't> Below<'a, 't> {
    fn new(table: &'a Table<'t>, watched: &[Watched]) -> Below<'a, 't> {
        let mut indexes: FxHashMap<Token, Vec<u32>> = FxHashMap::default();
        for (index, entry) in watched.iter().enumerate() {
            indexes.entry(entry.token).or_default().push(index as u32);
        }
        let tokens = indexes
            .into_iter()
            .map(|(token, indexes)| (token, indexes.into()))
            .collect();
        Below {
            table,
            tokens,
            types: FxHashMap::default(),
        }
    }

    fn ty(&mut self, root: Ty) -> Held {
        let table = self.table;
        let root = table.resolve(root);
        let mut walk = PostOrder::new(root);
        let mut children = Vec::new();
        while let Some(step) = walk.next() {
            match step {
                Step::Enter(ty) => {
                    if self.types.contains_key(&ty) {
                        continue;
                    }
                    // 閉路の後ろの辺は、何も持たないとして読む
                    self.types.insert(ty, None);
                    table.shape(ty).for_each_child(|child| match child {
                        Child::Ty(child) => children.push(table.resolve(child)),
                        Child::Row(row) => {
                            let row = table.resolve_row(row);
                            children.extend(row.args().iter().map(|&arg| table.resolve(arg)));
                        }
                    });
                    walk.expand(ty, children.drain(..));
                }
                Step::Leave(ty) => {
                    let mut parts = Vec::new();
                    let shape = table.shape(ty);
                    if let TyShape::Rigid(rigid) = *shape {
                        self.own(Token::Rigid(rigid), &mut parts);
                    }
                    shape.for_each_child(|child| match child {
                        Child::Ty(child) => self.memo(child, &mut parts),
                        Child::Row(row) => self.row_parts(row, &mut parts),
                    });
                    self.types.insert(ty, union(parts));
                }
            }
        }
        self.types[&root].clone()
    }

    fn row(&mut self, row: &Row) -> Held {
        let table = self.table;
        for &arg in table.resolve_row(row).args() {
            self.ty(arg);
        }
        let mut parts = Vec::new();
        self.row_parts(row, &mut parts);
        union(parts)
    }

    /// ラベルの型引数は、覚え書きに入った後に呼ぶ。
    fn row_parts(&self, row: &Row, parts: &mut Vec<Rc<[u32]>>) {
        let row = self.table.resolve_row(row);
        if let Tail::Var(tail) = row.tail {
            self.own(Token::Row(tail), parts);
        }
        for leaf in row.effects().scoped() {
            self.own(Token::Effect(leaf.effect), parts);
        }
        for &arg in row.args() {
            self.memo(arg, parts);
        }
    }

    fn own(&self, token: Token, parts: &mut Vec<Rc<[u32]>>) {
        parts.extend(self.tokens.get(&token).cloned());
    }

    fn memo(&self, ty: Ty, parts: &mut Vec<Rc<[u32]>>) {
        parts.extend(self.types.get(&self.table.resolve(ty)).cloned().flatten());
    }
}

/// 見張る定数ごとに、範囲の外でそれを持つ最初の型かrowの範囲を返す。型の項目が先で、rowの項目が後である。
fn first_outside<'r>(
    below: &mut Below<'_, '_>,
    watched: &[Watched],
    types: impl IntoIterator<Item = (TextRange, Ty)>,
    rows: impl IntoIterator<Item = (TextRange, &'r Row)>,
) -> Vec<Option<TextRange>> {
    let mut found = vec![None; watched.len()];
    let mut mark = |held: Held, range: TextRange| {
        for &index in held.iter().flat_map(|held| held.iter()) {
            let entry = &watched[index as usize];
            let within = entry.inside.contains_range(range)
                || entry
                    .pattern
                    .is_some_and(|pattern| pattern.contains_range(range));
            if !within {
                found[index as usize].get_or_insert(range);
            }
        }
    };
    for (range, ty) in types {
        mark(below.ty(ty), range);
    }
    for (range, row) in rows {
        mark(below.row(row), range);
    }
    found
}

/// 本体の型付けが持つ型を、それを持つ式か束縛の範囲と並べる。
fn typed_ranges<'t>(
    body: &'t Body,
    typing: &'t BodyTyping,
) -> impl Iterator<Item = (TextRange, Ty)> + 't {
    typing
        .exprs
        .iter()
        .map(|(expr, &ty)| (body.exprs[expr].range, ty))
        .chain(
            typing
                .locals
                .iter()
                .map(|(local, &ty)| (body.locals[local].range, ty)),
        )
        .chain(
            typing
                .pats
                .iter()
                .map(|(pat, &ty)| (body.pats[pat].range, ty)),
        )
        .chain(
            typing
                .vars
                .iter()
                .map(|(var, &ty)| (body.vars[var].range, ty)),
        )
}

/// 本体の型付けが持つrowを、それを持つ式の範囲と並べる。呼び出し、handle、呼び出しの矢印、ラムダのrowである。
fn row_ranges<'t>(
    body: &'t Body,
    typing: &'t BodyTyping,
) -> impl Iterator<Item = (TextRange, &'t Row)> + 't {
    let calls = typing.calls.iter().flat_map(|(expr, rows)| {
        let range = body.exprs[expr].range;
        let rows: Vec<&Row> = match rows {
            CallRows::Call { arrows, .. } => arrows.iter().collect(),
            CallRows::Handle { body, outer } => vec![body, outer],
        };
        rows.into_iter().map(move |row| (range, row))
    });
    // `first_outside`は先に見つけた範囲を返すので、呼び出しの矢印は鍵の順に並べて、診断の場所をハッシュの順に任せない
    #[expect(clippy::disallowed_methods, reason = "直後に鍵で整列する")]
    let mut arrows: Vec<_> = typing.arrows.iter().collect();
    arrows.sort_unstable_by_key(|&(&key, _)| key);
    calls
        .chain(
            arrows
                .into_iter()
                .map(|(&(expr, _), row)| (body.exprs[expr].range, row)),
        )
        .chain(
            typing
                .lambdas
                .iter()
                .map(|(expr, row)| (body.exprs[expr].range, row)),
        )
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use eml_diagnostics::TextRange;
    use eml_hir::{ExprId, ExprKind, FunctionId, Program, VarId};
    use la_arena::RawIdx;

    use super::{
        Below, BodyTyping, CallRows, Scope, ScopeKind, Watched, check_contained, escaped,
        first_outside,
    };
    use crate::context::test_context;
    use crate::table::{Label, Row, Table, Tail, Token, Ty};

    fn range(start: u32, end: u32) -> TextRange {
        TextRange::new(start.into(), end.into())
    }

    fn watch(token: Token, inside: TextRange) -> Watched {
        Watched {
            token,
            inside,
            pattern: None,
            node: None,
        }
    }

    /// 定数を1つだけ見張る`first_outside`。
    fn sweep<'r>(
        table: &Table<'_>,
        token: Token,
        inside: TextRange,
        types: impl IntoIterator<Item = (TextRange, Ty)>,
        rows: impl IntoIterator<Item = (TextRange, &'r Row)>,
    ) -> Option<TextRange> {
        let watched = [watch(token, inside)];
        first_outside(&mut Below::new(table, &watched), &watched, types, rows)[0]
    }

    fn assert_contained<'r>(
        table: &Table<'_>,
        token: Token,
        inside: TextRange,
        types: impl IntoIterator<Item = (TextRange, Ty)>,
        rows: impl IntoIterator<Item = (TextRange, &'r Row)>,
    ) {
        if let Some(range) = sweep(table, token, inside, types, rows) {
            escaped(token, range);
        }
    }

    /// 型の上では、診断を受けずに範囲の定数が外へ出るプログラムは作れない。そのため、掃き出しの判定を手で作った
    /// 型付けで確かめる。領域の定数は型の中に、節のrow変数はrowの末尾と関数の型のrowの末尾に見つかり、範囲の中と
    /// 定数を持たない型では見つからない。
    #[test]
    fn sweep_finds_a_scoped_constant_outside_its_scope_only() {
        let context = test_context();
        let mut table = Table::new(&context);
        let linearity = table.fresh_lin_var();
        let (h, rigid) = table.fresh_region_rigid("h1", linearity);
        let pair = table.tuple(vec![h, table.int]);
        let inside = range(10, 20);
        let none: [(TextRange, &Row); 0] = [];
        let region = Token::Rigid(rigid);
        assert_eq!(
            sweep(&table, region, inside, [(range(30, 31), pair)], none),
            Some(range(30, 31))
        );
        assert_eq!(
            sweep(&table, region, inside, [(range(12, 13), pair)], none),
            None
        );
        assert_eq!(
            sweep(&table, region, inside, [(range(30, 31), table.int)], none),
            None
        );
        let e = table.fresh_rigid_row("e");
        let open = table.row(Vec::<Label>::new(), Tail::Var(e));
        let lin = table.fresh_arrow_lin();
        let (unit, int) = (table.unit, table.int);
        let function = table.function_with(unit, lin, open.clone(), int);
        let row = Token::Row(e);
        assert_eq!(
            sweep(&table, row, inside, [(range(30, 31), function)], none),
            Some(range(30, 31))
        );
        assert_eq!(
            sweep(&table, row, inside, [], [(range(40, 41), &open)]),
            Some(range(40, 41))
        );
        assert_eq!(
            sweep(&table, row, inside, [], [(range(12, 13), &open)]),
            None
        );
    }

    #[test]
    #[should_panic(expected = "escaped past its check")]
    fn assert_contained_fires() {
        let context = test_context();
        let mut table = Table::new(&context);
        let linearity = table.fresh_lin_var();
        let (a, rigid) = table.fresh_operation_rigid("a", linearity, false);
        let rows: [(TextRange, &Row); 0] = [];
        assert_contained(
            &table,
            Token::Rigid(rigid),
            range(10, 20),
            [(range(30, 31), a)],
            rows,
        );
    }

    /// 本体を持つ`Program`と、その中の互いに違う範囲の式。`check_contained`は本体の型付けと範囲を読むので、
    /// 型付けを手で作って漏れのある状態にする。
    fn body_with_exprs() -> (Program, FunctionId, Vec<ExprId>) {
        let program = crate::test_program("f x = (x, x, x, x)");
        let function = program
            .functions()
            .find(|(_, function)| function.name == "f")
            .map(|(id, _)| id)
            .expect("the program declares f");
        let body = program.body(function).expect("f has a body");
        let exprs: Vec<ExprId> = body
            .exprs
            .iter()
            .filter(|(_, expr)| matches!(expr.kind, ExprKind::Path(_)))
            .map(|(id, _)| id)
            .collect();
        assert_eq!(exprs.len(), 4);
        (program, function, exprs)
    }

    /// どの式も外になる範囲。
    fn nowhere() -> TextRange {
        range(1000, 1001)
    }

    /// `head`の範囲のパターンが領域`tokens`を開く範囲。
    fn opening(program: &Program, head: TextRange, tokens: Vec<Token>) -> Scope {
        Scope {
            kind: ScopeKind::Opening {
                ctor: program.lang.nil,
                hidden: Vec::new(),
            },
            tokens,
            head,
            inside: nowhere(),
            value: None,
        }
    }

    fn region(table: &mut Table<'_>, name: &str) -> (Ty, Token) {
        let linearity = table.fresh_lin_var();
        let (ty, rigid) = table.fresh_region_rigid(name, linearity);
        (ty, Token::Rigid(rigid))
    }

    fn panic_message(check: impl FnOnce()) -> String {
        let payload = catch_unwind(AssertUnwindSafe(check)).expect_err("the check must panic");
        payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(ToString::to_string))
            .expect("a panic message is a string")
    }

    /// 1つの型が定数を2つ持てば、どちらも見つかる。子ごとの列を合わせ損ねると片方が落ちる。
    #[test]
    fn every_watched_constant_of_one_type_is_found() {
        let context = test_context();
        let mut table = Table::new(&context);
        let (a, first) = region(&mut table, "h1");
        let (b, second) = region(&mut table, "h2");
        let pair = table.tuple(vec![a, b]);
        let watched = [watch(first, nowhere()), watch(second, nowhere())];
        let found = first_outside(
            &mut Below::new(&table, &watched),
            &watched,
            [(range(1, 2), pair)],
            [],
        );
        assert_eq!(found, vec![Some(range(1, 2)), Some(range(1, 2))]);
    }

    /// 同じ定数を複数の範囲が見張れば、範囲ごとに自分の中と外で決まる。
    #[test]
    fn a_constant_watched_twice_is_judged_by_each_scope() {
        let context = test_context();
        let mut table = Table::new(&context);
        let (a, token) = region(&mut table, "h1");
        for watched in [
            [watch(token, range(10, 20)), watch(token, nowhere())],
            [watch(token, nowhere()), watch(token, range(10, 20))],
        ] {
            let found = first_outside(
                &mut Below::new(&table, &watched),
                &watched,
                [(range(12, 13), a)],
                [],
            );
            let expected: Vec<_> = watched
                .iter()
                .map(|entry| (entry.inside == nowhere()).then(|| range(12, 13)))
                .collect();
            assert_eq!(found, expected);
        }
    }

    /// 領域を開いたパターンの中の型は定数を持ってよいが、範囲の外のほかの型は持てない。
    #[test]
    fn only_the_opening_pattern_may_hold_its_constant() {
        let (program, function, exprs) = body_with_exprs();
        let body = program.body(function).expect("f has a body");
        let context = test_context();
        let mut table = Table::new(&context);
        let (a, token) = region(&mut table, "h1");
        let mut typing = BodyTyping::default();
        typing
            .scopes
            .push(opening(&program, body.exprs[exprs[0]].range, vec![token]));
        typing.exprs.insert(exprs[0], a);
        check_contained(body, &table, &typing);
        typing.exprs.insert(exprs[2], a);
        let message = panic_message(|| check_contained(body, &table, &typing));
        let at = format!("at {:?}", body.exprs[exprs[2]].range);
        assert!(message.ends_with(&at), "{message}");
    }

    /// 複数が漏れていれば、最初の範囲の最初の定数を、その最初の項目で報告する。
    #[test]
    fn the_first_scope_and_its_first_constant_are_reported_first() {
        let (program, function, exprs) = body_with_exprs();
        let body = program.body(function).expect("f has a body");
        let context = test_context();
        let mut table = Table::new(&context);
        let (a, first) = region(&mut table, "h1");
        let (b, second) = region(&mut table, "h2");
        let at = format!(
            "the scoped constant {first:?} escaped past its check at {:?}",
            body.exprs[exprs[2]].range
        );
        for split in [false, true] {
            let mut typing = BodyTyping::default();
            if split {
                typing
                    .scopes
                    .push(opening(&program, nowhere(), vec![first]));
                typing
                    .scopes
                    .push(opening(&program, nowhere(), vec![second]));
            } else {
                typing
                    .scopes
                    .push(opening(&program, nowhere(), vec![first, second]));
            }
            // 後の定数が先の項目で漏れる
            typing.exprs.insert(exprs[1], b);
            typing.exprs.insert(exprs[2], a);
            typing.exprs.insert(exprs[3], a);
            assert_eq!(panic_message(|| check_contained(body, &table, &typing)), at);
        }
    }

    /// 領域の定数が範囲の外へ出る本体の、E2024の主なラベルと2つ目のラベルの文。`lets`は`main`の本体の`let`の行
    /// で、`regions`はそれぞれ`finish`の本体の行である。
    fn region_escapes(lets: &[String], regions: &[Vec<String>]) -> Vec<Vec<String>> {
        let mut text = "import std.Arena (NewArena (..), finish, ref)\n\ndata Box a = | Box a\n\nsame : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () =\n".to_string();
        for line in lets {
            text.push_str(&format!("  {line}\n"));
        }
        for (k, lines) in regions.iter().enumerate() {
            text.push_str("  let New own = Arena.new ()\n");
            text.push_str(&format!("  let r{k} = finish own (fn rg ->\n"));
            for line in lines {
                text.push_str(&format!("    {line}\n"));
            }
            text.push_str("    0)\n");
        }
        text.push_str("  println \"ok\"\n");
        let (program, files) = crate::test_program_with_files(&text);
        let (_, diagnostics) = crate::check(&program, &files);
        diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == crate::codes::REGION_ESCAPES)
            .map(|diagnostic| {
                std::iter::once(&diagnostic.primary)
                    .chain(&diagnostic.secondary)
                    .map(|label| label.message.clone())
                    .collect()
            })
            .collect()
    }

    /// 外の`u`の型の要素を領域の値に束ね、その前に、`n`段の`Box`の鎖の型を持つ外の`w{n}`を範囲の中で読む。名前を
    /// 探す歩きは後に束ねた`w{n}`の型から始まり、1段に2辺(型構成子の引数と、変数の束縛)を通る。
    fn escape_behind_a_chain(n: usize) -> Vec<Vec<String>> {
        let mut lets = vec!["let u = Nil".to_string(), "let w0 = 1".to_string()];
        lets.extend((1..=n).map(|k| format!("let w{k} = Box w{}", k - 1)));
        let region = vec![
            format!("let t = w{n}"),
            "let s = same u (ref rg 1 :: Nil)".to_string(),
        ];
        region_escapes(&lets, &[region])
    }

    #[test]
    fn the_outer_binding_is_named_within_the_budget() {
        let escapes = escape_behind_a_chain(1_000);
        assert_eq!(escapes.len(), 1);
        assert!(
            escapes[0].contains(&"`u` is bound outside the scope of this pattern".to_string()),
            "{escapes:?}"
        );
    }

    #[test]
    fn the_outer_binding_is_not_named_beyond_it() {
        let escapes = escape_behind_a_chain(5_000);
        assert_eq!(escapes.len(), 1);
        assert!(
            escapes[0][0].starts_with("here a type from outside the scope of this pattern "),
            "{escapes:?}"
        );
        assert!(
            !escapes[0]
                .iter()
                .any(|text| text.contains("is bound outside")),
            "{escapes:?}"
        );
    }

    #[test]
    fn escapes_of_two_sibling_scopes_each_name_their_binding() {
        let lets = ["let u0 = Nil".to_string(), "let u1 = Nil".to_string()];
        let regions: Vec<Vec<String>> = (0..2)
            .map(|k| vec![format!("let s = same u{k} (ref rg 1 :: Nil)")])
            .collect();
        let escapes = region_escapes(&lets, &regions);
        assert_eq!(escapes.len(), 2);
        for (k, texts) in escapes.iter().enumerate() {
            assert!(
                texts.contains(&format!(
                    "`u{k}` is bound outside the scope of this pattern"
                )),
                "{escapes:?}"
            );
        }
    }

    /// `var`のノードは範囲の中にあるので、項目の歩きは見逃す。ノードの型と外のrowは別に確かめる。
    #[test]
    fn a_var_node_may_not_hold_its_effect() {
        let (program, function, exprs) = body_with_exprs();
        let body = program.body(function).expect("f has a body");
        let context = test_context();
        let mut table = Table::new(&context);
        let effect = context.var();
        let node = exprs[0];
        let row = table.row(vec![Label::plain(effect)], Tail::Closed);
        let lin = table.fresh_arrow_lin();
        let (unit, int) = (table.unit, table.int);
        let holding = table.function_with(unit, lin, row.clone(), int);
        let scope = Scope {
            kind: ScopeKind::Var {
                var: VarId::from_raw(RawIdx::from(0)),
                node,
            },
            tokens: vec![Token::Effect(effect)],
            head: body.exprs[node].range,
            inside: body.exprs[node].range,
            value: None,
        };
        let message = format!(
            "the scoped constant {:?} escaped past its check at {:?}",
            Token::Effect(effect),
            body.exprs[node].range
        );

        let mut typing = BodyTyping::default();
        typing.scopes.push(scope.clone());
        typing.exprs.insert(node, int);
        check_contained(body, &table, &typing);
        typing.exprs.insert(node, holding);
        assert_eq!(
            panic_message(|| check_contained(body, &table, &typing)),
            message
        );

        let mut typing = BodyTyping::default();
        typing.scopes.push(scope);
        typing.calls.insert(
            node,
            CallRows::Handle {
                body: Row::pure(),
                outer: row,
            },
        );
        assert_eq!(
            panic_message(|| check_contained(body, &table, &typing)),
            message
        );
    }
}
