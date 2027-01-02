//! 領域の足りないrowが、決まっていない領域のラベルを持つときの診断 (E2027、docs/spec/types.mdの「許しのラベルを決め
//! る」)。helpは値の型を書いて領域を決めることだけを勧める。別の値を渡すと、計算の結果が変わるためである。

use eml_diagnostics::{Diagnostic, Label, TextRange, TextSize};
use eml_hir::{
    EffectId, EffectKind, ExprId, FunctionKind, Generics, HiddenVar, ModuleOrigin, Program, RowRef,
    TypeRef, TypeRefId, TypeRefKind, TypeVarId, ValueItem,
};
use la_arena::Arena;
use rustc_hash::FxHashMap;

use crate::codes;
use crate::kind::Span;
use crate::table::{Refusal, Ty, TyShape, VarNames};

use super::body::BodyCheck;

/// 決まっていない領域ごとの、診断の材料。報告の数と本体の大きさの積の手間にならないように、報告の前に1度だけ集める。
struct Undecided {
    /// 領域を型引数に持つ参照と、その宣言。
    uses: FxHashMap<Ty, Vec<(ExprId, ValueItem)>>,
    /// 領域の足りないrowのどれかが、その領域に求める領域。
    wanted: FxHashMap<Ty, Vec<Ty>>,
}

impl BodyCheck<'_, '_> {
    /// 値の型が領域を決めない所をE2027にする。先に、領域の足りないrowを報告する。
    /// ほかの所を返す。
    pub(super) fn report_undecided(&mut self, refusals: Vec<Refusal>) -> Vec<Refusal> {
        let waits = |refusal: &Refusal| !self.table.undecided_regions(&refusal.to).is_empty();
        let (undecided, decided): (Vec<_>, Vec<_>) = refusals.into_iter().partition(waits);
        if undecided.is_empty() {
            return decided;
        }
        let facts = self.undecided_facts(&undecided);
        for undecided in self.merge_undecided(undecided) {
            self.report_undecided_regions(&undecided, &facts);
        }
        decided
    }

    fn undecided_facts(&self, undecided: &[Refusal]) -> Undecided {
        let mut wanted: FxHashMap<Ty, Vec<Ty>> = FxHashMap::default();
        for refusal in undecided {
            for region in self.table.undecided_regions(&refusal.to) {
                let wanted = wanted.entry(region).or_default();
                for label in &refusal.missing {
                    let missing = self.table.resolve(label.args[0]);
                    if !wanted.contains(&missing) {
                        wanted.push(missing);
                    }
                }
            }
        }
        let mut uses: FxHashMap<Ty, Vec<(ExprId, ValueItem)>> = FxHashMap::default();
        for (expr, (item, args, _)) in self.typing.instantiations.iter() {
            let hidden = self.typing.hidden.get(expr);
            for &arg in args.iter().chain(hidden.into_iter().flatten()) {
                let region = self.table.resolve(arg);
                if wanted.contains_key(&region) {
                    uses.entry(region).or_default().push((expr, *item));
                }
            }
        }
        Undecided { uses, wanted }
    }

    /// 同じ領域が決まっていないrowをまとめ、足りない領域を初めのものに集める。直し方は、足りない領域のすべてを名指す。
    fn merge_undecided(&self, undecided: Vec<Refusal>) -> Vec<Refusal> {
        let mut merged: Vec<Refusal> = Vec::new();
        let mut first: FxHashMap<Ty, usize> = FxHashMap::default();
        for undecided in undecided {
            let regions = self.table.undecided_regions(&undecided.to);
            match regions.first().and_then(|region| first.get(region)) {
                Some(&at) => {
                    for label in undecided.missing {
                        if !merged[at].missing.contains(&label) {
                            merged[at].missing.push(label);
                        }
                    }
                }
                None => {
                    if let Some(&region) = regions.first() {
                        first.insert(region, merged.len());
                    }
                    merged.push(undecided);
                }
            }
        }
        merged
    }

    /// 領域の足りないrowが、決まっていない領域のラベルを持つときのE2027。報告した領域は誤りの跡にして、同じ誤りを重ねな
    /// い。
    fn report_undecided_regions(&mut self, undecided: &Refusal, facts: &Undecided) {
        let regions = self.table.undecided_regions(&undecided.to);
        let Some(&first) = regions.first() else {
            return;
        };
        let label = format!(
            "the function here performs `{}`",
            self.show_label(&undecided.missing[0])
        );
        let at = undecided.origin.origin().map(|origin| origin.span);
        let lacks = at.map(|span| Label::new(span.file, span.range, label));
        let diagnostic = match self.region_owner(first, at, facts) {
            Some((expr, item)) => {
                let mut diagnostic = self.undecided_use(expr, item, &regions, facts);
                diagnostic.secondary.splice(0..0, lacks);
                diagnostic
            }
            None => {
                let root = self.body.exprs[self.body.root].range;
                Diagnostic::error(
                    codes::UNDECIDED_REGION,
                    "the region of a `Heap` entry is not decided here",
                    lacks.unwrap_or_else(|| Label::new(self.file(), root, "in this body")),
                )
                .with_help("write the type of the value that names the region where it is bound")
            }
        };
        let diagnostic = diagnostic.with_note(
            "a `Heap` entry of an effect row never decides a region; a value whose type names the region does",
        );
        let missing: Vec<_> = undecided.missing.iter().collect();
        let diagnostic = self.region_labels(diagnostic, &[], &missing);
        self.refuse_regions(diagnostic, &regions);
    }

    /// 診断を足し、`regions`を誤りの跡にして、同じ誤りを重ねない。
    fn refuse_regions(&mut self, diagnostic: Diagnostic, regions: &[Ty]) {
        self.diagnostics.push(diagnostic);
        for &region in regions {
            let error = self.table.error;
            let decided = self.table.unify(region, error);
            debug_assert!(decided.is_ok(), "an undecided region takes the error type");
        }
    }

    /// 宣言`item`の参照`expr`が、領域`regions`を決めないときのE2027。
    fn undecided_use(
        &mut self,
        expr: ExprId,
        item: ValueItem,
        regions: &[Ty],
        facts: &Undecided,
    ) -> Diagnostic {
        let vars = self.region_vars(expr, regions);
        let callee = self.program.value_name(item);
        let named = declared(self.program, item);
        let names: Vec<String> = (vars.iter())
            .map(|&(var, _)| format!("`{}`", named.name(var)))
            .collect();
        let (region, is) = match names.len() {
            1 => ("region", "is"),
            _ => ("regions", "are"),
        };
        let mut diagnostic = Diagnostic::error(
            codes::UNDECIDED_REGION,
            format!(
                "the {region} {} of `{callee}` {is} not decided here",
                names.join(" and ")
            ),
            Label::new(
                self.file(),
                self.body.exprs[expr].range,
                format!("no value here names the {region}"),
            ),
        );
        let file = self.program.modules[item.module()].file;
        // 標準モジュールの宣言は利用者が直せないので、指さない
        if !self.is_builtin(item) {
            for (range, text) in vars.iter().filter_map(|&(var, _)| named.shown(var)) {
                diagnostic = diagnostic.with_secondary(Label::new(file, range, text));
            }
        }
        for help in self.region_helps(expr, item, &vars, facts) {
            diagnostic = diagnostic.with_help(help);
        }
        diagnostic
    }

    /// 領域を決める直し方。どれも、値の型を書いて領域を決めるだけで、計算を変えない。領域`vars`のどれかに、ちょうど1つの領域が
    /// 求められていなければ、どの型を書けばよいかが決まらないので、何も勧めない。
    fn region_helps(
        &mut self,
        expr: ExprId,
        item: ValueItem,
        vars: &[(Var, Ty)],
        facts: &Undecided,
    ) -> Vec<String> {
        let callee = self.program.value_name(item);
        let named = declared(self.program, item);
        let mut names = VarNames::default();
        // instanceのメソッドの領域の名前はクラスのシグネチャにあり、本体の型には書けない
        let function = &self.program[self.function_id];
        let mut nameless = matches!(function.kind, FunctionKind::InstanceMethod(..))
            || self.is_opened(self.typing.exprs[expr]);
        for &(_, region) in vars {
            let Some(&[wanted]) = facts.wanted.get(&region).map(Vec::as_slice) else {
                return Vec::new();
            };
            let &TyShape::Rigid(rigid) = self.table.shape(wanted) else {
                return Vec::new();
            };
            nameless |= self.is_opened(wanted);
            let name = self.table.rigid_name(rigid).to_string();
            names.types.insert(region, name);
        }
        let (params, result) = self.spine(expr);
        let built = matches!(item, ValueItem::Constructor(_));
        let mut helps: Vec<String> = Vec::new();
        for &(var, _) in vars {
            let name = named.name(var);
            let Some(place) = named.place(var) else {
                continue;
            };
            let (what, example) = match place {
                // 隠した領域は、コンストラクタの結果の型に現れないので、引数の型だけが決める
                Place::Param(at) if !built || matches!(var, Var::Hidden(_)) => (
                    format!("the type of argument {} of `{callee}`", at + 1),
                    params.get(at).map(|&param| (param, "..".to_string())),
                ),
                Place::Param(_) | Place::Result => (
                    "the type where the value is bound".to_string(),
                    Some((result, format!("{callee} .."))),
                ),
                Place::Effect(effect) => (
                    format!(
                        "the type of the local function around this call, with the region in its entry `{}`",
                        self.names().effect(effect)
                    ),
                    None,
                ),
            };
            let example = example
                .map(|(ty, value)| (self.show_named(ty, &names), value))
                // 決まっていない型を持つ型は、書けない
                .filter(|(ty, _)| {
                    let mut words = ty.split(|c: char| !c.is_alphanumeric() && c != '_');
                    words.all(|word| word != "_")
                })
                .map(|(ty, value)| format!(", as in `let x : {ty} = {value}`"))
                .unwrap_or_default();
            let built = matches!(place, Place::Result) || built && matches!(var, Var::Declared(_));
            let help = if nameless {
                format!(
                    "the region has no name here; move this into a top-level function whose signature names the region, and write {what} there"
                )
            } else if built {
                format!(
                    "write {what}{example}, or build it in a function whose signature names the region"
                )
            } else {
                format!("write {what}{example}")
            };
            let help = match place {
                Place::Result if !nameless => format!("only the result names `{name}`: {help}"),
                _ => help,
            };
            if !helps.contains(&help) {
                helps.push(help);
            }
        }
        helps
    }

    /// 参照`expr`の型の引数と結果。
    fn spine(&self, expr: ExprId) -> (Vec<Ty>, Ty) {
        let mut params = Vec::new();
        let mut ty = self.typing.exprs[expr];
        while let TyShape::Fn { param, ret, .. } = self.table.shape(ty) {
            params.push(*param);
            ty = *ret;
        }
        (params, ty)
    }

    /// 標準モジュールの宣言か。
    fn is_builtin(&self, item: ValueItem) -> bool {
        let origin = self.program.modules[item.module()].origin;
        matches!(origin, ModuleOrigin::Builtin(_))
    }

    /// 領域の変数`region`を具体化した式のうち、領域の足りない所`at`の直前にあるものと、その宣言。標準モジュールの外の宣言を
    /// 先に選ぶ。関数を受け取る呼び出しが領域を決めないときも、渡したラムダの中の`get`は同じ領域を持つためである。
    fn region_owner(
        &self,
        region: Ty,
        at: Option<Span>,
        facts: &Undecided,
    ) -> Option<(ExprId, ValueItem)> {
        let end = at.map_or(TextSize::from(u32::MAX), |span| span.range.start());
        let uses = facts.uses.get(&region)?;
        uses.iter().copied().max_by_key(|&(expr, item)| {
            let start = self.body.exprs[expr].range.start();
            (!self.is_builtin(item), (start <= end).then_some(start))
        })
    }

    /// `expr`の宣言の型変数のうち、`regions`に具体化したものと、その領域。
    fn region_vars(&self, expr: ExprId, regions: &[Ty]) -> Vec<(Var, Ty)> {
        let (item, args, _) = &self.typing.instantiations[expr];
        let vars = declared(self.program, *item).generics.type_vars().iter();
        let vars = vars.map(|(var, _)| Var::Declared(var)).zip(args);
        let hidden = self.typing.hidden.get(expr).into_iter().flatten();
        let first = match item {
            ValueItem::Constructor(ctor) => self.program[*ctor].hidden.start,
            _ => 0,
        };
        let hidden = (first..).map(Var::Hidden).zip(hidden);
        (vars.chain(hidden))
            .map(|(var, &arg)| (var, self.table.resolve(arg)))
            .filter(|(_, arg)| regions.contains(arg))
            .collect()
    }
}

/// 宣言の領域の変数。
#[derive(Clone, Copy, PartialEq)]
enum Var {
    Declared(TypeVarId),
    /// コンストラクタが隠した領域。`TypeDef::hidden`の番号である。
    Hidden(u32),
}

/// 宣言の中で、`Heap h`のラベルのほかに領域を名指す所。
#[derive(Clone, Copy)]
enum Place {
    /// 引数の番号。
    Param(usize),
    Result,
    /// 関数自身が起こすエフェクトのラベル。
    Effect(EffectId),
}

/// 参照した宣言の、書いた型。
pub(super) struct Declared<'a> {
    program: &'a Program,
    generics: &'a Generics,
    hidden: &'a [HiddenVar],
    types: &'a Arena<TypeRef>,
    params: Vec<TypeRefId>,
    /// 関数の結果の型。コンストラクタの結果は書かない。
    result: Option<TypeRefId>,
    /// 矢印のrowのラベルのうち、型引数を持ち、集合のラベルでないもの。操作では、そのエフェクトだけで、型引数は書かな
    /// い。
    effects: Vec<(EffectId, Vec<TypeRefId>)>,
}

impl Declared<'_> {
    fn name(&self, var: Var) -> &str {
        match var {
            Var::Declared(var) => &self.generics.type_vars()[var].name,
            Var::Hidden(index) => &self.hidden[index as usize].name,
        }
    }

    fn names(&self, root: TypeRefId, var: Var) -> bool {
        names_region(self.program, self.types, root, var)
    }

    /// 集合のラベルのほかに、領域`var`を名指す所。なければ、どの使い方も領域を決めない。
    fn place(&self, var: Var) -> Option<Place> {
        if let Some(at) = self.params.iter().position(|&param| self.names(param, var)) {
            return Some(Place::Param(at));
        }
        if self.result.is_none_or(|result| self.names(result, var)) {
            return Some(Place::Result);
        }
        let named = |&(_, args): &&(EffectId, Vec<TypeRefId>)| {
            args.is_empty() || args.iter().any(|&arg| self.names(arg, var))
        };
        let effect = self.effects.iter().find(named);
        effect.map(|&(effect, _)| Place::Effect(effect))
    }

    /// 引数`at`が`T h`の形で、結果が`h`を名指さないか。
    pub(super) fn frees(&self, at: usize) -> bool {
        let Some(TypeRefKind::Con(_, args, _)) = self.params.get(at).map(|&p| &self.types[p].kind)
        else {
            return false;
        };
        let [arg] = args[..] else {
            return false;
        };
        let TypeRefKind::Var(var) = self.types[arg].kind else {
            return false;
        };
        let var = Var::Declared(var);
        self.result.is_some_and(|result| !self.names(result, var))
    }

    /// 診断が指す、領域`var`を名指す引数か結果。
    fn shown(&self, var: Var) -> Option<(TextRange, String)> {
        let name = self.name(var);
        let (ty, text) = match self.place(var)? {
            Place::Param(at) => (self.params[at], format!("this argument names `{name}`")),
            Place::Result => (self.result?, format!("only the result names `{name}`")),
            Place::Effect(_) => return None,
        };
        Some((self.types[ty].range, text))
    }
}

pub(super) fn declared(program: &Program, item: ValueItem) -> Declared<'_> {
    let mut effects = Vec::new();
    let signature = match item {
        ValueItem::Constructor(id) => {
            let def = &program[program[id].ty];
            return Declared {
                program,
                generics: &def.generics,
                hidden: &def.hidden,
                types: &def.types,
                params: program[id].fields.clone(),
                result: None,
                effects,
            };
        }
        ValueItem::Function(id) => program[id].signature.as_ref(),
        ValueItem::Operation(id) => {
            effects.push((program[id].effect, Vec::new()));
            Some(&program[id].signature)
        }
        ValueItem::Method(id) => Some(&program[id].signature),
        ValueItem::Binding(_) => None,
    };
    let signature =
        signature.expect("only a declaration with a type is instantiated with a region");
    let types = &signature.types;
    let mut params = Vec::new();
    let mut result = signature.ty;
    while let TypeRefKind::Fn {
        param, row, ret, ..
    } = &types[result].kind
    {
        params.push(*param);
        if let RowRef::Closed { labels, .. } | RowRef::Open { labels, .. } = row {
            effects.extend(
                labels
                    .iter(program)
                    .filter(|&(effect, args)| !args.is_empty() && !is_set(program, effect))
                    .map(|(effect, args)| (effect, args.to_vec())),
            );
        }
        result = *ret;
    }
    Declared {
        program,
        generics: &signature.generics,
        hidden: &[],
        types,
        params,
        result: Some(result),
        effects,
    }
}

/// 型引数を持つ`effect`のラベルが、集合のラベルか (`EffectFacts::is_set`)。
fn is_set(program: &Program, effect: EffectId) -> bool {
    matches!(program[effect].kind, EffectKind::Extern(Some(_)))
}

/// 型`root`の中の、集合のラベルのほかの所が、領域`var`を名指すか。
fn names_region(program: &Program, types: &Arena<TypeRef>, root: TypeRefId, var: Var) -> bool {
    let mut work = vec![root];
    while let Some(id) = work.pop() {
        let rows = match &types[id].kind {
            &TypeRefKind::Var(own) if Var::Declared(own) == var => return true,
            &TypeRefKind::Hidden(own) if Var::Hidden(own) == var => return true,
            TypeRefKind::Var(_) | TypeRefKind::Hidden(_) | TypeRefKind::Error => continue,
            TypeRefKind::Tuple(elements) => {
                work.extend(elements);
                continue;
            }
            TypeRefKind::Con(_, args, rows) => {
                work.extend(args);
                &rows[..]
            }
            TypeRefKind::Fn {
                param, row, ret, ..
            } => {
                work.extend([*param, *ret]);
                std::slice::from_ref(row)
            }
        };
        for row in rows {
            if let RowRef::Closed { labels, .. } | RowRef::Open { labels, .. } = row {
                let args = labels
                    .iter(program)
                    .filter(|&(effect, _)| !is_set(program, effect));
                work.extend(args.flat_map(|(_, args)| args));
            }
        }
    }
    false
}
