//! 解いた結果で、書いた型を検査する (docs/spec/types.mdの「領域の型引数」)。領域の型引数 (E1066)、隠した変数 (E1067)、
//! 両方に使った型変数 (E1069)、`Heap h`のラベルしか名指さない領域 (E1070) を見る。

use eml_diagnostics::{Diagnostic, FileId, Label, TextRange};
use la_arena::Arena;

use super::{
    Kind, Kinds, Owner, REGION, UNKNOWN, Use, class_uses, constraint_uses, data_uses, each_child,
    each_label, each_use, effect_uses, signature_uses, type_var, var_index, var_of,
};
use crate::codes;
use crate::def_map::DefMap;
use crate::hir::{
    Constraint, FunctionKind, Generics, InstanceDef, InstanceOrigin, Operation, Signature, TypeDef,
    TypeRef, TypeRefId, TypeRefKind,
};
use crate::lower::types::{has_error, not_a_region};
use crate::names::NamesView;
use crate::program::{EffectId, Module, ModuleId, TypeDefId};

/// 宣言の型変数を解き、`TypeDef`と`EffectDef`の`region_params`に置いて、書いた型を検査する。断った領域は`Error`に替え、
/// 宣言を使う所に後の誤りを重ねない。
pub(in crate::lower) fn check(
    def_map: &DefMap,
    modules: &mut Arena<Module>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let kinds = Kinds::solve(def_map, modules);
    for (id, module) in modules.iter() {
        Check::new(&kinds, id, module.file, diagnostics).mixed(modules, module);
    }
    for (id, module) in modules.iter_mut() {
        let mut check = Check::new(&kinds, id, module.file, diagnostics);
        for (_, instance) in module.items.instances.iter_mut() {
            check.instance(instance);
        }
        for (local, def) in module.items.effects.iter_mut() {
            let id = EffectId::new(id, local);
            def.region_params = (0..def.generics.type_vars().len())
                .map(|index| kinds.of(Owner::Effect(id, index)) == Some(Kind::Region))
                .collect();
        }
        for (local, def) in module.items.types.iter_mut() {
            let id = TypeDefId::new(id, local);
            def.region_params = (0..def.generics.type_vars().len())
                .map(|index| kinds.of(Owner::Type(id, index)) == Some(Kind::Region))
                .collect();
            if let Some(&base) = kinds.types.get(id) {
                check.hidden(def, base + def.region_params.len());
            }
            check.data_entries(def);
            check.erase(&mut def.types);
        }
        for (_, function) in module.items.functions.iter_mut() {
            if let Some(signature) = &mut function.signature {
                check.signature_entries(signature, is_written(function.kind));
                check.erase(&mut signature.types);
            }
        }
        for (_, operation) in module.items.operations.iter_mut() {
            check.operation_entries(operation);
            check.erase(&mut operation.signature.types);
        }
        for (_, method) in module.items.methods.iter_mut() {
            check.signature_entries(&method.signature, true);
            check.erase(&mut method.signature.types);
        }
        for (_, body) in module.bodies.iter_mut() {
            check.arguments(&body.types, true);
            body.has_errors |= check.erase(&mut body.types);
        }
    }
}

/// シグネチャを書いた関数か。クラスのメソッドの関数のシグネチャは、メソッドのシグネチャの写しである。
fn is_written(kind: FunctionKind) -> bool {
    !matches!(
        kind,
        FunctionKind::InstanceMethod(..) | FunctionKind::DefaultMethod(_)
    )
}

/// `Heap h`のラベルしか名指さない型変数の番号と、そのラベルの型引数。型引数は1つ以上ある。
type Unnamed = (usize, Vec<TypeRefId>);

/// どの型の子でもない節点。本体の型の注釈は、それぞれが値の型である。
fn roots(def_map: &DefMap, types: &Arena<TypeRef>) -> Vec<TypeRefId> {
    let mut child = vec![false; types.len()];
    for (_, ty) in types.iter() {
        each_child(def_map, ty, |_, id| {
            child[u32::from(id.into_raw()) as usize] = true
        });
    }
    types
        .iter()
        .zip(child)
        .filter(|(_, child)| !child)
        .map(|((id, _), _)| id)
        .collect()
}

/// シグネチャの型の一番外側の矢印のrowにある`Heap h`の型引数。
fn own_rows(def_map: &DefMap, signature: &Signature) -> Vec<TypeRefId> {
    let mut own = Vec::new();
    let mut ty = signature.ty;
    while let TypeRefKind::Fn { row, ret, .. } = &signature.types[ty].kind {
        each_label(def_map, row, &mut |_, arg| own.push(arg));
        ty = *ret;
    }
    own
}

/// 診断が示す、領域の名前と、初めに書いた位置。
fn shown<'a>(
    types: &Arena<TypeRef>,
    unnamed: &[Unnamed],
    name: impl Fn(usize) -> &'a String,
) -> Vec<(&'a str, TextRange)> {
    let shown = unnamed.iter();
    shown
        .map(|(var, args)| (&name(*var)[..], types[args[0]].range))
        .collect()
}

struct Check<'a> {
    kinds: &'a Kinds<'a>,
    names: NamesView<'a>,
    file: FileId,
    diagnostics: &'a mut Vec<Diagnostic>,
    /// 検査中の型のアリーナの、断った型引数。`erase`が`Error`に替える。
    refused: Vec<TypeRefId>,
}

/// 型変数を領域として使う最初の所と、型として使う最初の所とその置き場所。
type FirstUses = (Option<TextRange>, Option<(TextRange, Owner)>);

/// 型変数ごとの使い方。
#[derive(Default)]
struct Found(Vec<FirstUses>);

impl Found {
    /// 両方に使った型変数。使い方の決まらない所は、その宣言で報告済みである。
    fn add(&mut self, kinds: &Kinds<'_>, used: Use) {
        let Some(kind) = kinds.of(used.owner) else {
            return;
        };
        if self.0.len() <= used.var {
            self.0.resize(used.var + 1, (None, None));
        }
        let (region, ty) = &mut self.0[used.var];
        match kind {
            Kind::Region => {
                region.get_or_insert(used.range);
            }
            Kind::Type => {
                ty.get_or_insert((used.range, used.owner));
            }
        }
    }

    /// 宣言の型変数の使い方。互いに参照する宣言は、両方に使った型変数を通してだけ誤ることがある。決まった使い方と、両方に
    /// 使った型変数を通した使い方がそろえば、後のほうを足りない側とみなす。両方に使った型変数はどれも、決まった使い方を
    /// 持つ宣言へたどれるので、誤りを1つも報告しないことはない。
    fn declared(kinds: &Kinds<'_>, each: impl FnOnce(&mut dyn FnMut(Use))) -> Found {
        let mut found = Found::default();
        let mut through = Vec::new();
        each(&mut |used| {
            if kinds.is_mixed(used.owner) {
                through.push(used);
            } else {
                found.add(kinds, used);
            }
        });
        for used in through {
            match found.0.get_mut(used.var) {
                Some((Some(_), ty @ None)) => *ty = Some((used.range, used.owner)),
                Some((region @ None, Some(_))) => *region = Some(used.range),
                _ => {}
            }
        }
        found
    }

    fn mixed(&self) -> impl Iterator<Item = (usize, TextRange, (TextRange, Owner))> {
        self.0
            .iter()
            .enumerate()
            .filter_map(|(var, &(region, ty))| Some((var, region?, ty?)))
    }
}

impl<'a> Check<'a> {
    fn new(
        kinds: &'a Kinds<'a>,
        module: ModuleId,
        file: FileId,
        diagnostics: &'a mut Vec<Diagnostic>,
    ) -> Check<'a> {
        Check {
            kinds,
            names: kinds.def_map.display_names().view(Some(module)),
            file,
            diagnostics,
            refused: Vec::new(),
        }
    }

    /// 断った型引数を`Error`に替える。あれば真を返す。
    fn erase(&mut self, types: &mut Arena<TypeRef>) -> bool {
        for &arg in &self.refused {
            types[arg].kind = TypeRefKind::Error;
        }
        !std::mem::take(&mut self.refused).is_empty()
    }

    /// 領域と型の両方に使った型変数を、宣言、シグネチャ、本体の注釈ごとに探す (E1069)。隠した変数はE1067にする。
    fn mixed(&mut self, modules: &Arena<Module>, module: &Module) {
        let kinds = self.kinds;
        let def_map = kinds.def_map;
        let items = &module.items;
        for (_, def) in items.types.iter() {
            let found = Found::declared(kinds, |add| data_uses(def_map, modules, def, add));
            self.report(&found, &def.generics, 0);
        }
        for (_, def) in items.effects.iter() {
            let found = Found::declared(kinds, |add| effect_uses(def_map, modules, def, add));
            self.report(&found, &def.generics, 0);
        }
        for (_, operation) in items.operations.iter() {
            let found = self.signature(&operation.signature);
            self.report(
                &found,
                &operation.signature.generics,
                operation.effect_params,
            );
        }
        for (_, def) in items.classes.iter() {
            let found = Found::declared(kinds, |add| class_uses(def_map, modules, def, add));
            for (_, region, ty) in found.mixed() {
                self.mixed_var(&def.var, region, ty);
            }
        }
        for (_, method) in items.methods.iter() {
            let found = self.signature(&method.signature);
            self.report(&found, &method.signature.generics, 1);
        }
        for (_, instance) in items.instances.iter() {
            if instance.origin != InstanceOrigin::Written {
                continue;
            }
            let mut found = Found::default();
            for var in 0..instance.generics.type_vars().len() {
                found.add(
                    kinds,
                    Use {
                        var,
                        owner: Owner::Type(instance.head, var),
                        range: instance.head_range,
                    },
                );
            }
            constraint_uses(&instance.context, |used| found.add(kinds, used));
            self.report(&found, &instance.generics, 0);
        }
        for (local, function) in items.functions.iter() {
            let Some(signature) = &function.signature else {
                continue;
            };
            let mut found = self.signature(signature);
            if is_written(function.kind) {
                self.report(&found, &signature.generics, 0);
            }
            let Some(body) = module.bodies.get(local) else {
                continue;
            };
            if body.types.is_empty() {
                continue;
            }
            // シグネチャの型変数は本体の注釈でも同じ変数である。シグネチャで報告したものは繰り返さない
            for (var, ..) in found.mixed().collect::<Vec<_>>() {
                found.0[var] = (None, None);
            }
            let roots = roots(def_map, &body.types);
            each_use(def_map, &body.types, roots, 0, |used| {
                found.add(kinds, used)
            });
            self.report(&found, &signature.generics, 0);
        }
    }

    fn signature(&self, signature: &Signature) -> Found {
        let mut found = Found::default();
        signature_uses(self.kinds.def_map, signature, |used| {
            found.add(self.kinds, used)
        });
        found
    }

    /// `first`番目からの型変数を報告する。前の型変数は、エフェクトかクラスの宣言で報告する。
    fn report(&mut self, found: &Found, generics: &Generics, first: usize) {
        for (var, region, ty) in found.mixed() {
            let id = type_var(var);
            if var >= first && var < generics.type_vars().len() {
                self.mixed_var(&generics.type_vars()[id].name, region, ty);
            }
        }
    }

    fn mixed_var(&mut self, name: &str, region: TextRange, (ty, owner): (TextRange, Owner)) {
        let unused = match owner {
            _ if !self.kinds.is_unused(owner) => None,
            Owner::Type(id, _) => Some((self.names.ty(id), "field")),
            Owner::Effect(id, _) => Some((self.names.effect(id), "operation")),
            Owner::Class(_) | Owner::Value => None,
        };
        let (label, help) = match unused {
            Some((owner, part)) => (
                format!("a type here, because no {part} of `{owner}` uses this parameter"),
                format!(
                    "a parameter is a region only if a {part} uses it as one, as in `Ref {name} Int`"
                ),
            ),
            None => (
                "used as a type here".to_string(),
                "use one type variable for the region and another for the type".to_string(),
            ),
        };
        self.diagnostics.push(
            Diagnostic::error(
                codes::MIXED_REGION,
                format!("`{name}` is used both as a region and as a type"),
                Label::new(self.file, ty, label),
            )
            .with_secondary(Label::new(self.file, region, "used as a region here"))
            .with_help(help),
        );
    }

    /// クラスの型変数が領域なら、頭の型を書くinstanceは持てない (E1066)。導出したinstanceの文脈は型の型引数だけを縛る。
    fn instance(&mut self, instance: &mut InstanceDef) {
        let kinds = self.kinds;
        if kinds.of(Owner::Class(instance.class)) == Some(Kind::Region) {
            let class = self.names.class(instance.class);
            self.diagnostics.push(Diagnostic::error(
                codes::REGION_ARGUMENT,
                format!("`{class}` takes a region, so it cannot have an instance"),
                Label::new(self.file, instance.head_range, "a type, not a region"),
            ));
        }
        if let InstanceOrigin::Derived(_) = instance.origin {
            let head = instance.head;
            instance.context.retain(|constraint| {
                kinds.of(Owner::Type(head, var_index(constraint.var))) != Some(Kind::Region)
            });
        }
    }

    /// 領域の位置に書いた型引数が型変数であることを確かめる (E1066)。
    fn arguments(&mut self, types: &Arena<TypeRef>, report: bool) {
        let mut wrong = Vec::new();
        for (_, ty) in types.iter() {
            each_child(self.kinds.def_map, ty, |owner, arg| {
                let variable = matches!(
                    types[arg].kind,
                    TypeRefKind::Var(_) | TypeRefKind::Hidden(_) | TypeRefKind::Error
                );
                if !variable && self.kinds.of(owner) == Some(Kind::Region) {
                    wrong.push((owner, arg));
                }
            });
        }
        for &(owner, arg) in &wrong {
            self.refused.push(arg);
            if !report {
                continue;
            }
            let name = match owner {
                Owner::Type(id, _) => self.names.ty(id),
                Owner::Effect(id, _) => self.names.effect(id),
                Owner::Class(_) | Owner::Value => {
                    unreachable!("only a parameter of a type or an effect holds a written type")
                }
            };
            self.diagnostics.push(
                Diagnostic::error(
                    codes::REGION_ARGUMENT,
                    format!("the region of `{name}` must be a type variable"),
                    Label::new(self.file, types[arg].range, "not a type variable"),
                )
                .with_help("name the region with a type variable, such as `h`"),
            );
        }
    }

    /// シグネチャの`Heap h`の領域`h`を、ほかの所が名指すことを確かめる (E1070)。`Heap h`は領域を決めないので、名指さない
    /// 領域は、どの使い方も決められない (docs/spec/types.mdの「領域の型引数」)。メソッドは、書いたとおりの関数である。
    fn signature_entries(&mut self, signature: &Signature, report: bool) {
        self.arguments(&signature.types, report);
        let vars = signature.generics.type_vars();
        let count = vars.len();
        let unnamed = self.unnamed(&signature.types, 0, (count, count), &signature.constraints);
        if !report || unnamed.is_empty() {
            return;
        }
        let own = own_rows(self.kinds.def_map, signature);
        let name = |&(var, _): &Unnamed| &vars[type_var(var)].name;
        let (own, passed): (Vec<_>, Vec<_>) = unnamed
            .iter()
            .partition(|(_, args)| args.iter().all(|arg| own.contains(arg)));
        let mut helps = Vec::new();
        if !passed.is_empty() {
            helps.push("write a row variable for these effects, such as `<e>`".to_string());
        }
        if let Some(region) = own.first() {
            helps.push(format!(
                "drop the entry if the function touches no cell of `{}`",
                name(region)
            ));
        }
        helps.push(format!(
            "or take a value whose type names the region, such as a `Ref {0} a` or a `Region {0}`",
            name(&unnamed[0])
        ));
        let shown = shown(&signature.types, &unnamed, |var| &vars[type_var(var)].name);
        self.report_unnamed(&shown, helps);
    }

    /// 操作のE1070。操作は、エフェクトの型引数を持つラベルを起こす関数なので、その型引数を名指す。操作のrow変数はhandlerが
    /// 起こせないので、ほかの領域はエフェクトの型引数にする。
    fn operation_entries(&mut self, operation: &Operation) {
        let signature = &operation.signature;
        self.arguments(&signature.types, true);
        let (vars, declared) = (signature.generics.type_vars(), operation.effect_params);
        let count = vars.len();
        let unnamed = self.unnamed(
            &signature.types,
            declared,
            (count, count),
            &signature.constraints,
        );
        if unnamed.is_empty() {
            return;
        }
        let shown = shown(&signature.types, &unnamed, |var| &vars[type_var(var)].name);
        let mut effect = self.names.effect(operation.effect).to_string();
        let params = vars.iter().take(declared).map(|(_, var)| &var.name[..]);
        for name in params.chain(shown.iter().map(|&(name, _)| name)) {
            effect.push(' ');
            effect.push_str(name);
        }
        self.report_unnamed(
            &shown,
            vec![format!(
                "make the region a parameter of the effect, as in `effect {effect}`: the entry `{effect}` then names it"
            )],
        );
    }

    /// `data`のE1070。コンストラクタはフィールドから宣言した型への関数で、その型は型引数をすべて名指す。残るのは、隠した
    /// 領域である。
    fn data_entries(&mut self, def: &TypeDef) {
        self.arguments(&def.types, true);
        let params = def.generics.type_vars().len();
        let count = params + def.hidden.len();
        let unnamed = self.unnamed(&def.types, params, (params, count), &[]);
        if unnamed.is_empty() {
            return;
        }
        let shown = shown(&def.types, &unnamed, |var| &def.hidden[var - params].name);
        let row = match def.generics.row_vars().iter().next() {
            Some((_, own)) => format!(
                "hide no region and let the row parameter `<{}>` of `{}` stand for these effects",
                own.name, def.name
            ),
            None => format!(
                "hide no region and give `{0}` a row parameter for these effects, as in `data {0} <e>`",
                def.name
            ),
        };
        // 開いた領域のセルに触れるのは、一緒に隠した持ち主だけである。`Ref`か`Region`のフィールドも名指すが、開いた後に使えない
        let arena = format!(
            "or add a field of type `Arena {}`, which alone lets an opened `{}` touch the cells of the region",
            shown[0].0, def.name
        );
        self.report_unnamed(&shown, vec![row, arena]);
    }

    /// `Heap h`のラベルしか名指さない型変数と、そのラベルの型引数。型引数は断る。先頭の`declared`個は宣言が名指す。
    /// 型変数は`count`個で、隠した変数の番号は`hidden`から始める。使い方の誤りを報告した型変数は返さない。
    fn unnamed(
        &mut self,
        types: &Arena<TypeRef>,
        declared: usize,
        (hidden, count): (usize, usize),
        constraints: &[Constraint],
    ) -> Vec<Unnamed> {
        let kinds = self.kinds;
        let mut entries: Vec<Unnamed> = Vec::new();
        for (_, ty) in types.iter() {
            each_child(kinds.def_map, ty, |owner, arg| {
                if kinds.is_entry(owner)
                    && let Some(var) = var_of(&types[arg], hidden)
                    && var >= declared
                {
                    match entries.iter_mut().find(|(own, _)| *own == var) {
                        Some((_, args)) => args.push(arg),
                        None => entries.push((var, vec![arg])),
                    }
                }
            });
        }
        // ほとんどの宣言には`Heap h`がないので、名指す所を数える前に終える
        if entries.is_empty() {
            return entries;
        }
        // 誤りの跡は、名指す所を落としているかもしれない
        let silent = !self.refused.is_empty() || has_error(types);
        let mut named = vec![false; count];
        let mut mixed = vec![false; count];
        let mut visit = |used: Use| match kinds.of(used.owner) {
            Some(Kind::Region) if kinds.is_entry(used.owner) => {}
            Some(Kind::Region) if matches!(used.owner, Owner::Class(_)) => {}
            Some(Kind::Region) => named[used.var] = true,
            _ => mixed[used.var] = true,
        };
        each_use(
            kinds.def_map,
            types,
            roots(kinds.def_map, types),
            hidden,
            &mut visit,
        );
        constraint_uses(constraints, visit);
        entries.retain(|(var, args)| {
            if named[*var] {
                return false;
            }
            self.refused.extend(args);
            !silent && !mixed[*var]
        });
        entries
    }

    /// 1つの宣言の、`Heap h`のラベルしか名指さない領域をまとめたE1070。
    fn report_unnamed(&mut self, unnamed: &[(&str, TextRange)], helps: Vec<String>) {
        let label = |&(_, range): &(_, _)| {
            Label::new(self.file, range, "a `Heap` entry does not name a region")
        };
        let quoted: Vec<String> = (unnamed.iter())
            .map(|(name, _)| format!("`{name}`"))
            .collect();
        let regions = if unnamed.len() == 1 {
            "region"
        } else {
            "regions"
        };
        let mut diagnostic = Diagnostic::error(
            codes::UNNAMED_REGION,
            format!(
                "only `Heap` entries name the {regions} {}",
                quoted.join(" and ")
            ),
            label(&unnamed[0]),
        );
        diagnostic.secondary.extend(unnamed[1..].iter().map(label));
        for help in helps {
            diagnostic = diagnostic.with_help(help);
        }
        self.diagnostics.push(diagnostic);
    }

    /// 隠した変数が領域であることを確かめる (E1067)。`first`は宣言の最初の隠した変数の番号である。
    fn hidden(&mut self, def: &TypeDef, first: usize) {
        for (var, slot) in def.hidden.iter().zip(first..) {
            let label = match self.kinds.found[slot] {
                // 誤りの跡は、使っていた所を落としているかもしれない
                REGION | UNKNOWN => continue,
                _ if self.kinds.unused[slot] => "no field uses it as a region",
                _ => "a field uses it as a type",
            };
            self.diagnostics
                .push(not_a_region(self.file, &var.name, var.range, label));
        }
    }
}
