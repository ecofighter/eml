//! 開いた領域 (docs/spec/types.mdの「隠した領域」) の診断。

use eml_diagnostics::{Diagnostic, Label as DiagnosticLabel, TextRange};
use eml_extern::ExternType;
use eml_hir::{
    ConstructorId, ExprId, ExprKind, Function, ItemMap, ModuleId, OpMultiplicity, Program, Res,
    TypeDefId, TypeDefKind, TypeRefId, TypeRefKind,
};
use rustc_hash::FxHashSet;

use crate::BodyTypes;
use crate::kind::Span;
use crate::store::{TypeId, TypeKind, TypeStore};
use crate::table::{Label, Token, Ty, TyShape};

use super::body::BodyCheck;
use super::scope::{Scope, ScopeKind};
use super::undecided::declared;

/// 開いた領域の値をパターンの範囲の外へ出す直し方。E2024と、関数の結果のE2001が使う。
pub(super) const KEEP_WITH_ARENA: &str =
    "return it together with its `Arena`, in a `data` that hides the region";

/// 隠した領域の`Arena`をフィールドに持つ`data`の、ただ1つのコンストラクタ。モジュール`from`で書けるものだけを返す。その値は
/// `let`のパターンで開けて、持ち主を取り出せる。
fn arena_constructor(program: &Program, from: ModuleId, id: TypeDefId) -> Option<ConstructorId> {
    let def = &program[id];
    let TypeDefKind::Data { constructors } = &def.kind else {
        return None;
    };
    let &[ctor] = &constructors[..] else {
        return None;
    };
    let hides = |&arg: &TypeRefId| matches!(def.types[arg].kind, TypeRefKind::Hidden(_));
    let holds = |&field: &TypeRefId| matches!(&def.types[field].kind, TypeRefKind::Con(id, args, _) if is_arena(program, *id) && args.iter().any(hides));
    let visible = !def.abstract_ctors || program.same_scope(id.module, from);
    (visible && program[ctor].fields.iter().any(holds)).then_some(ctor)
}

fn is_arena(program: &Program, id: TypeDefId) -> bool {
    matches!(
        program[id].kind,
        TypeDefKind::Extern(Some(ExternType::HeapArena))
    )
}

/// `Arena`か、`Arena`を隠す`data`の値を持つ変数と、途中で終わりうるラムダの位置。そのラムダが変数を捕まえると、途中で
/// 終わったときに、持ち主は中で手放される (docs/spec/linearity.mdの「暗黙の後始末」)。E3002のhelpが、両方の位置を見る。
pub(super) fn losing(
    program: &Program,
    bodies: &ItemMap<Function, BodyTypes>,
    types: &TypeStore,
) -> FxHashSet<Span> {
    let owns = |ty: TypeId, from: ModuleId| match types.kind(ty) {
        &TypeKind::Con { id, .. } => {
            is_arena(program, id) || arena_constructor(program, from, id).is_some()
        }
        _ => false,
    };
    let stops = |ty: TypeId| match types.kind(ty) {
        TypeKind::Fn { row, .. } => row.effects().iter().any(|effect| {
            let mut operations = program[effect].operations.iter();
            effect == program.panic()
                || operations.any(|&op| program[op].multiplicity == OpMultiplicity::Never)
        }),
        _ => false,
    };
    let mut spans = FxHashSet::default();
    for (id, typing) in bodies.iter() {
        let Some(body) = program.body(id) else {
            continue;
        };
        let typed =
            |ty: Option<&TypeId>, test: &dyn Fn(TypeId) -> bool| ty.is_some_and(|&ty| test(ty));
        let locals = (body.locals.iter())
            .filter(|&(local, _)| typed(typing.locals.get(local), &|ty| owns(ty, id.module)))
            .map(|(_, local)| local.range);
        let lambdas = (body.exprs.iter())
            .filter(|(_, node)| matches!(node.kind, ExprKind::Lambda(_)))
            .filter(|&(expr, _)| typed(typing.exprs.get(expr), &stops))
            .map(|(_, node)| node.range);
        let file = program.file(id.module);
        spans.extend(locals.chain(lambdas).map(|range| Span { file, range }));
    }
    spans
}

impl BodyCheck<'_, '_> {
    /// 本体のパターンが開いた範囲と領域の定数を、開いた順に並べる。
    fn opened(&self) -> impl Iterator<Item = (&Scope, Token)> {
        (self.typing.scopes.iter())
            .filter(|scope| matches!(scope.kind, ScopeKind::Opening { .. }))
            .flat_map(|scope| scope.tokens.iter().map(move |&token| (scope, token)))
    }

    /// 型の中にある、パターンが開いた領域のうち、初めに開いたものの番号。
    pub(super) fn opening(&self, ty: Ty) -> Option<usize> {
        self.opened()
            .position(|(_, token)| self.table.token_occurs(token, ty))
    }

    /// 型の中に、パターンが開いた領域があるか。
    pub(super) fn is_opened(&self, ty: Ty) -> bool {
        self.opening(ty).is_some()
    }

    /// `at`を、領域を開いたパターンの変数が見えるか。
    pub(super) fn below_opening(&self, at: TextRange) -> bool {
        self.opened()
            .any(|(scope, _)| scope.inside.contains_range(at))
    }

    /// 本体の値の型が、開いた領域の代わりにシグネチャの領域を求められたか。領域のほかも違えば、包んでも直らない。
    pub(super) fn leaves_opening(&self, [expected, found]: [Ty; 2]) -> bool {
        let mut leaves = false;
        let mut seen = FxHashSet::default();
        let mut pairs = vec![(expected, found)];
        while let Some((expected, found)) = pairs.pop() {
            let (expected, found) = (self.table.resolve(expected), self.table.resolve(found));
            if expected == found || !seen.insert((expected, found)) {
                continue;
            }
            match (self.table.shape(expected), self.table.shape(found)) {
                (TyShape::Con(own, wants, _), TyShape::Con(other, has, _)) if own == other => {
                    let regions = &self.program[*own].region_params;
                    for ((&want, &has), &region) in wants.iter().zip(has).zip(regions) {
                        if region {
                            leaves |= self.is_opened(has);
                        } else {
                            pairs.push((want, has));
                        }
                    }
                }
                (TyShape::Tuple(wants), TyShape::Tuple(has)) if wants.len() == has.len() => {
                    pairs.extend(wants.iter().copied().zip(has.iter().copied()));
                }
                (
                    TyShape::Fn { param, ret, .. },
                    TyShape::Fn {
                        param: own_param,
                        ret: own_ret,
                        ..
                    },
                ) => pairs.extend([(*param, *own_param), (*ret, *own_ret)]),
                (TyShape::Var(_) | TyShape::Error, _) | (_, TyShape::Var(_) | TyShape::Error) => {}
                (TyShape::Rigid(want), TyShape::Rigid(has)) if want == has => {}
                _ => return false,
            }
        }
        leaves
    }

    /// `callee`の引数`index`の、`Arena`を求める所にある`data`の値を開くコンストラクタ。`Arena`のモジュールの、持ち主を返さない
    /// 関数 (`finish`と`close`) だけを見る。ほかの引数にも結果にも領域を決める所がないので、開いた値を渡せば必ず型が合う。
    pub(super) fn opening_of(
        &self,
        [expected, found]: [Ty; 2],
        callee: ExprId,
        index: usize,
    ) -> Option<String> {
        let program = self.program;
        let head = |ty| match *self.table.shape(self.table.resolve(ty)) {
            TyShape::Con(id, ..) => Some(id),
            _ => None,
        };
        let arena = head(expected).filter(|&id| is_arena(program, id))?;
        let ExprKind::Path(Res::Item(item)) = self.body.exprs[callee].kind else {
            return None;
        };
        if item.module() != arena.module || !declared(program, item).frees(index) {
            return None;
        }
        let ctor = arena_constructor(program, self.function_id.module, head(found)?)?;
        Some(self.names().constructor(ctor).to_string())
    }

    /// 型とラベルに領域の定数が現れたら、それぞれの地点の頭を指す注記を診断に足す。`h1`がどのパターンの定数かを
    /// 示し、同じ名前のシグネチャの型変数と見分けるためである。
    pub(super) fn region_labels(
        &self,
        mut diagnostic: Diagnostic,
        tys: &[Ty],
        labels: &[&Label],
    ) -> Diagnostic {
        for (scope, token) in self.opened() {
            let shown = tys.iter().any(|&ty| self.table.token_occurs(token, ty))
                || (labels.iter()).any(|label| self.table.label_carries(token, label));
            let Token::Rigid(rigid) = token else {
                unreachable!("a region is a rigid type variable")
            };
            if shown {
                diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
                    self.file(),
                    scope.head,
                    format!(
                        "`{}` is the region opened here",
                        self.table.rigid_name(rigid)
                    ),
                ));
            }
        }
        diagnostic
    }
}
