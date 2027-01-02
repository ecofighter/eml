//! instance の変換 (docs/spec/declarations.md の「`instance`」と「宣言の検査」)。
//! instance は名前を持たず、(クラス, 頭の型) の索引で引く。

use std::sync::Arc;

use eml_diagnostics::{Diagnostic, FileId, Label, TextRange};
use eml_extern::{Extern, ExternType};
use eml_syntax::ast;
use la_arena::{Arena, Idx, RawIdx};
use rustc_hash::{FxHashMap, FxHashSet};

use super::class::ContextScope;
use super::types::{arity_error, class_as_type, visit_type_vars};
use super::{BodyOwner, ItemLowering, NameKind, PendingBody, not_found, path_name, unresolved};
use crate::codes;
use crate::def_map::{Resolved, item_id};
use crate::hir::{
    ClassId, Constraint, Function, FunctionKind, Generics, InstanceDef, InstanceId, InstanceOrigin,
    ItemId, MethodId, MethodImpl, ParamSort, RowRef, Signature, TypeDefId, TypeDefKind, TypeRef,
    TypeRefId, TypeRefKind, TypeVarDecl, TypeVarId, WrittenLabels,
};
use crate::item_tree::{InstanceItem, ItemTree, MemberItem};
use crate::names::{NamesView, instance_method_name};
use crate::program::{Module, TypeItem};

/// 検査した instance の頭。
struct Head {
    ty: TypeDefId,
    /// 書いた型の名前。std の extern の行の名前に使う。
    written: String,
    /// 頭の型変数。`data` の宣言の型引数の順である。
    vars: Vec<String>,
}

/// instance がメソッドに与える定義のうち、置く前のもの。
enum Planned<'m> {
    Function {
        method: MethodId,
        name: String,
        signature: Box<Signature>,
        member: &'m MemberItem,
    },
    Extern(MethodId, Extern),
}

impl ItemLowering<'_> {
    /// このモジュールの instance を置く。クラスは別のモジュールにありうるので、すべてのモジュールの item を置いた後に
    /// 呼ぶ。instance のメソッドの関数は名前の表に入らないので、関数のアリーナの後ろに置き、本体は `pending` に
    /// 足して後で変換する。
    pub(super) fn lower_instances(
        &mut self,
        tree: &ItemTree,
        modules: &mut Arena<Module>,
        index: &mut FxHashMap<(ClassId, TypeDefId), InstanceId>,
        pending: &mut Vec<PendingBody>,
    ) {
        for item in &tree.instances {
            if !self.lower_instance(item, modules, index, pending) {
                // 置かなかった instance のメンバーも名前を解決する。最初の誤りを直すまで本体の誤りが見えないことを
                // 避けるためである。頭が誤っていることもあるので、注釈には頭に書いた型変数をすべて見せる
                let vars = written_vars(item.ptr.to_node(self.root).head());
                pending.extend(
                    item.members
                        .iter()
                        .map(|member| discarded(member, vars.clone())),
                );
            }
        }
    }

    /// instance を1つ置き、置けたかを返す。置けなければ、誤りを報告済みである。
    fn lower_instance(
        &mut self,
        item: &InstanceItem,
        modules: &mut Arena<Module>,
        index: &mut FxHashMap<(ClassId, TypeDefId), InstanceId>,
        pending: &mut Vec<PendingBody>,
    ) -> bool {
        let node = item.ptr.to_node(self.root);
        let class_path = node.class();
        let class_written = class_path.as_ref().map(|path| {
            path.segments()
                .map(|segment| segment.text())
                .collect::<Vec<_>>()
                .join(".")
        });
        let (Some(class), Some(class_written)) = (self.resolve_class(class_path), class_written)
        else {
            return false;
        };
        // 頭の型がなければパーサが報告済み
        let Some(head_ty) = node.head() else {
            return false;
        };
        let head_range = head_ty.range();
        let Some(head) = self.instance_head(head_ty) else {
            return false;
        };
        let mut generics = Generics::default();
        for var in &head.vars {
            generics.add_type_var(TypeVarDecl { name: var.clone() });
        }
        let context = self.lower_context(node.context(), &generics, ContextScope::Instance, None);
        let names = self.def_map.display_names().view(Some(self.module));
        let (class_name, ty_name) = (names.class(class), names.ty(head.ty));
        // HIRの関数の名前は、ダンプと同じく正式な名前で修飾する。診断は`Program::shown_function_name`で場所から綴り、
        // Core IRの名前は名前のための表で書くので、どちらもこの名前を使わない (docs/spec/core-ir.mdの「メソッドの解決」)
        let canonical = NamesView::canonical(self.def_map.display_names());
        // セッションのモジュールどうしは同じモジュールとみなす (`DefMap::same_scope`)
        if !self.def_map.same_scope(class.module, self.module)
            && !self.def_map.same_scope(head.ty.module, self.module)
        {
            self.diagnostics.push(Diagnostic::error(
                codes::ORPHAN_INSTANCE,
                format!(
                    "an instance of `{class_name}` for `{ty_name}` must be in the module of `{class_name}` or of `{ty_name}`"
                ),
                Label::new(self.file, head_range, "neither is defined in this module"),
            ));
            return false;
        }
        if self.duplicate(modules, index, class, head.ty, head_range) {
            return false;
        }
        let class_def = &modules[class.module].items.classes[class.local];
        // メソッドの名前からメソッド。メンバーごとにクラスのメソッドの列を端から探すと、メソッドの数の2乗になる。
        // 同じ名前のメソッドはクラスの宣言が報告済みで、最初のものを引く
        let mut by_name: FxHashMap<&str, MethodId> = FxHashMap::default();
        for &method in &class_def.methods {
            by_name
                .entry(
                    modules[method.module].items.methods[method.local]
                        .name
                        .as_str(),
                )
                .or_insert(method);
        }
        let mut planned = Vec::new();
        let mut defined: FxHashSet<MethodId> = FxHashSet::default();
        for member in &item.members {
            let Some(&method) = by_name.get(member.name.as_str()) else {
                self.diagnostics.push(Diagnostic::error(
                    codes::UNKNOWN_METHOD,
                    format!("`{}` is not a method of `{class_name}`", member.name),
                    Label::new(self.file, member.name_range, "not declared in the class"),
                ));
                pending.push(discarded(member, head.vars.clone()));
                continue;
            };
            // ユーザーのモジュールの `extern` は E1033 にして行を持たないが、定義したものに数えて E1036 を重ねない。
            // `extern "C"` の行はパーサの E0011 だけにする
            defined.insert(method);
            if let Some(keyword) = member.extern_range {
                let name = format!("{class_written} {}.{}", head.written, member.name);
                if !member.c_abi
                    && let Some(row) = self.extern_row(keyword, &name, Extern::from_name)
                {
                    planned.push(Planned::Extern(method, row));
                }
                continue;
            }
            let signature = &modules[method.module].items.methods[method.local].signature;
            planned.push(Planned::Function {
                method,
                name: instance_method_name(canonical, class, head.ty, &member.name),
                signature: Box::new(instance_signature(
                    signature,
                    head.ty,
                    &head.vars,
                    &context,
                    member.name_range,
                )),
                member,
            });
        }
        for &method in &class_def.methods {
            let method_def = &modules[method.module].items.methods[method.local];
            if method_def.default.is_none() && !defined.contains(&method) {
                let name = &method_def.name;
                self.diagnostics.push(
                    Diagnostic::error(
                        codes::MISSING_METHOD,
                        format!(
                            "the instance of `{class_name}` for `{ty_name}` does not define `{name}`"
                        ),
                        Label::new(self.file, head_range, format!("`{name}` has no default")),
                    )
                    .with_help(format!("add an equation for `{name}`")),
                );
            }
        }
        let items = &mut modules[self.module].items;
        let instance = ItemId::new(
            self.module,
            items.instances.alloc(InstanceDef {
                class,
                head: head.ty,
                head_range,
                generics,
                context: Vec::new(),
                methods: Vec::new(),
                method_slots: FxHashMap::default(),
                origin: InstanceOrigin::Written,
            }),
        );
        index.insert((class, head.ty), instance);
        let mut methods = Vec::new();
        for plan in planned {
            match plan {
                Planned::Function {
                    method,
                    name,
                    signature,
                    member,
                } => {
                    let function = ItemId::new(
                        self.module,
                        items.functions.alloc(Function {
                            name,
                            name_range: member
                                .equations
                                .first()
                                .map_or(member.name_range, |(_, range)| *range),
                            signature_name_range: Some(member.name_range),
                            equation_ranges: member
                                .equations
                                .iter()
                                .map(|(_, range)| *range)
                                .collect(),
                            signature: Some(*signature),
                            kind: FunctionKind::InstanceMethod(instance, method),
                        }),
                    );
                    pending.push(PendingBody {
                        owner: BodyOwner::Function {
                            id: function,
                            annotation_vars: Some(head.vars.len()),
                        },
                        equations: member.equations.clone(),
                    });
                    methods.push((method, MethodImpl::Function(function)));
                }
                Planned::Extern(method, row) => methods.push((method, MethodImpl::Extern(row))),
            }
        }
        let def = &mut items.instances[instance.local];
        def.context = context;
        def.set_methods(methods);
        true
    }

    /// このモジュールの `data` の `deriving` ごとに、導出した instance を置く
    /// (docs/spec/declarations.md の「`deriving`」)。重複 (E1035) を手で書いた
    /// instance と同じ索引で判定するので、このモジュールの `lower_instances` の後に呼ぶ。導出できるのは Prelude の
    /// `Eq`、`Ord`、`Show` だけで、名前でなく解決したクラスで判定する (E1038)。
    pub(super) fn derive_instances(
        &mut self,
        tree: &ItemTree,
        modules: &mut Arena<Module>,
        index: &mut FxHashMap<(ClassId, TypeDefId), InstanceId>,
    ) {
        let lang = self.def_map.lang();
        for (k, item) in tree.data.iter().enumerate() {
            let ty = item_id(self.module, k);
            for (ptr, range) in &item.deriving {
                let Some(class) = self.resolve_class(Some(ptr.to_node(self.root))) else {
                    continue;
                };
                if ![lang.eq, lang.ord, lang.show].contains(&class) {
                    self.diagnostics.push(Diagnostic::error(
                        codes::NOT_DERIVABLE,
                        format!(
                            "`{}` cannot be derived",
                            self.def_map
                                .display_names()
                                .view(Some(self.module))
                                .class(class)
                        ),
                        Label::new(
                            self.file,
                            *range,
                            "only `Eq`, `Ord` and `Show` can be derived",
                        ),
                    ));
                    continue;
                }
                if modules[self.module].items.types[ty.local]
                    .params
                    .contains(&ParamSort::Row)
                {
                    self.diagnostics
                        .push(row_parameter_instance(self.file, *range));
                    continue;
                }
                if !modules[self.module].items.types[ty.local].hidden.is_empty() {
                    self.diagnostics.push(Diagnostic::error(
                        codes::NOT_DERIVABLE,
                        format!(
                            "`{}` hides a region, so nothing can be derived for it",
                            item.name
                        ),
                        Label::new(self.file, *range, "write the instance by hand"),
                    ));
                    continue;
                }
                if self.duplicate(modules, index, class, ty, *range) {
                    continue;
                }
                let items = &modules[self.module].items;
                let def = &items.types[ty.local];
                let mut occurs = vec![false; def.generics.type_vars().len()];
                if let TypeDefKind::Data { constructors } = &def.kind {
                    for constructor in constructors {
                        for &field in &items.constructors[constructor.local].fields {
                            visit_type_vars(&def.types, field, &mut |var| {
                                occurs[u32::from(var.into_raw()) as usize] = true;
                            });
                        }
                    }
                }
                // Haskell と違い、フィールドの制約を簡約した最小の文脈は求めず、現れる型引数すべてに制約を置く
                let context = def
                    .generics
                    .type_vars()
                    .iter()
                    .zip(&occurs)
                    .filter(|(_, occurs)| **occurs)
                    .map(|((var, _), _)| Constraint {
                        class,
                        var,
                        range: *range,
                    })
                    .collect();
                let generics = def.generics.clone();
                let instance = ItemId::new(
                    self.module,
                    modules[self.module].items.instances.alloc(InstanceDef {
                        class,
                        head: ty,
                        head_range: *range,
                        generics,
                        context,
                        methods: Vec::new(),
                        method_slots: FxHashMap::default(),
                        origin: InstanceOrigin::Derived(*range),
                    }),
                );
                index.insert((class, ty), instance);
            }
        }
    }

    /// (クラス, 型) の instance がすでにあれば E1035 を出して真を返す。プログラムのモジュールの順に置くので、後に
    /// 置くものが重複になる。
    fn duplicate(
        &mut self,
        modules: &Arena<Module>,
        index: &FxHashMap<(ClassId, TypeDefId), InstanceId>,
        class: ClassId,
        ty: TypeDefId,
        range: TextRange,
    ) -> bool {
        let Some(first) = index.get(&(class, ty)) else {
            return false;
        };
        let names = self.def_map.display_names().view(Some(self.module));
        let first_module = &modules[first.module];
        let first_range = first_module.items.instances[first.local].head_range;
        self.diagnostics.push(
            Diagnostic::error(
                codes::DUPLICATE_INSTANCE,
                format!(
                    "`{}` already has an instance of `{}`",
                    names.ty(ty),
                    names.class(class)
                ),
                Label::new(self.file, range, "defined again here"),
            )
            .with_secondary(Label::new(
                first_module.file,
                first_range,
                "first defined here",
            )),
        );
        true
    }

    /// instance の頭を検査する。頭は、`data` の型か extern の型のコンストラクタに、互いに異なる型変数を宣言の数だけ
    /// 適用した形でなければならない (E1039、E1015)。誤りがあれば報告して `None` を返す。
    fn instance_head(&mut self, ty: ast::Type) -> Option<Head> {
        let mut ty = ty;
        while let ast::Type::ParenType(paren) = &ty {
            ty = paren.ty()?;
        }
        let range = ty.range();
        let (path, args): (Option<ast::Path>, Vec<ast::TypeArg>) = match &ty {
            ast::Type::PathType(path) => (path.path(), Vec::new()),
            ast::Type::AppType(app) => (app.path(), app.args().collect()),
            ast::Type::VarType(_) => {
                self.invalid_head(range, "a type variable");
                return None;
            }
            ast::Type::TupleType(_) => {
                self.invalid_head(range, "tuples have only built-in instances");
                return None;
            }
            ast::Type::FnType(_) => {
                self.invalid_head(range, "a function type");
                return None;
            }
            ast::Type::ParenType(_) => unreachable!("the parentheses are unwrapped above"),
        };
        let path_range = path.as_ref()?.range();
        let name = path_name(path);
        let at = name.at(path_range)?;
        let written = at.written();
        let mut valid = true;
        let id = match self.resolver.type_item(at.name) {
            Resolved::Found(TypeItem::Type(id)) => Some(id),
            Resolved::Found(TypeItem::Class(_)) => {
                self.diagnostics
                    .push(class_as_type(self.file, &written, path_range));
                None
            }
            Resolved::Found(TypeItem::Effect(_)) => {
                self.diagnostics
                    .push(not_found(&self.resolver, self.file, NameKind::Type, &at));
                None
            }
            other => {
                self.diagnostics.extend(unresolved(
                    &self.resolver,
                    self.file,
                    NameKind::Type,
                    &at,
                    other,
                ));
                None
            }
        };
        // `Unit` は型の表で要素のないタプルなので、処理系の構造的な instance だけを持つ
        if id.is_some() && id == self.def_map.externs().ty(ExternType::Unit) {
            self.invalid_head(range, "`Unit` has only built-in instances");
            valid = false;
        }
        if let Some(id) = id {
            let sorts = self.resolver.type_params(id);
            // 頭の型変数に row 変数を足す仕事は、必要な例が出るまで見送る (docs/spec/types.md の「row の型引数」)
            if sorts.contains(&ParamSort::Row) {
                self.diagnostics
                    .push(row_parameter_instance(self.file, range));
                return None;
            }
            if args.len() != sorts.len() {
                self.diagnostics.push(arity_error(
                    self.file,
                    &written,
                    sorts.len(),
                    args.len(),
                    range,
                ));
                valid = false;
            }
        }
        let mut vars: Vec<String> = Vec::new();
        for arg in &args {
            let (name, arg_range) = match arg {
                ast::TypeArg::Type(ast::Type::VarType(var)) => (var.name(), var.range()),
                ast::TypeArg::Type(ty) => (None, ty.range()),
                ast::TypeArg::Row(row) => (None, row.range()),
            };
            let Some(name) = name else {
                self.invalid_head(arg_range, "not a type variable");
                valid = false;
                continue;
            };
            let name = name.text().to_string();
            if vars.contains(&name) {
                self.invalid_head(arg_range, &format!("`{name}` appears more than once"));
                valid = false;
                continue;
            }
            vars.push(name);
        }
        valid.then_some(Head {
            ty: id?,
            written,
            vars,
        })
    }

    fn invalid_head(&mut self, range: TextRange, label: &str) {
        self.diagnostics.push(Diagnostic::error(
            codes::INVALID_INSTANCE_HEAD,
            "an instance head must be a type constructor applied to distinct type variables",
            Label::new(self.file, range, label),
        ));
    }
}

/// row の型引数を持つ型の instance と `deriving` (E0004)。instance の頭とクラスの解決に row 変数を
/// 持たせる仕事 (メソッドの参照の row の具体化、解決、導出、名前) は、必要な例が出るまで見送る
/// (docs/spec/types.md の「row の型引数」)。
fn row_parameter_instance(file: FileId, range: TextRange) -> Diagnostic {
    Diagnostic::not_yet_supported(
        file,
        range,
        "instances of a type with row parameters are not supported yet",
    )
}

/// 置かない instance のメンバーの本体。
fn discarded(member: &MemberItem, vars: Vec<String>) -> PendingBody {
    PendingBody {
        owner: BodyOwner::Discarded { vars },
        equations: member.equations.clone(),
    }
}

/// 頭に書いた型変数の名前。重なりは1つにまとめる。
fn written_vars(head: Option<ast::Type>) -> Vec<String> {
    let mut vars = Vec::new();
    let mut work: Vec<ast::Type> = head.into_iter().collect();
    while let Some(ty) = work.pop() {
        match ty {
            ast::Type::VarType(var) => {
                if let Some(name) = var.name().map(|name| name.text().to_string())
                    && !vars.contains(&name)
                {
                    vars.push(name);
                }
            }
            ast::Type::AppType(app) => work.extend(app.args().filter_map(|arg| match arg {
                ast::TypeArg::Type(ty) => Some(ty),
                ast::TypeArg::Row(_) => None,
            })),
            ast::Type::ParenType(paren) => work.extend(paren.ty()),
            ast::Type::TupleType(tuple) => work.extend(tuple.elements()),
            ast::Type::FnType(function) => {
                work.extend(function.param().into_iter().chain(function.ret()))
            }
            ast::Type::PathType(_) => {}
        }
    }
    vars
}

/// メソッドのシグネチャのクラスの型変数を、instance の頭の型に置き換えたシグネチャ。型変数の並びは、頭の型変数、
/// メソッド自身の型変数の順である。メソッド自身の型変数の名前が頭の型変数と重なれば、後ろに番号を付けて重ならない
/// 名前にする。型の表と単相化の代入が型変数を名前で引くためである。型の注釈の位置はクラスのファイルの中にあるので、
/// どの位置も instance のメンバーの名前の位置に置き換える。
fn instance_signature(
    method: &Signature,
    head: TypeDefId,
    head_vars: &[String],
    context: &[Constraint],
    at: TextRange,
) -> Signature {
    let mut generics = Generics::default();
    for var in head_vars {
        generics.add_type_var(TypeVarDecl { name: var.clone() });
    }
    let own: Vec<&str> = method
        .generics
        .type_vars()
        .iter()
        .skip(1)
        .map(|(_, var)| var.name.as_str())
        .collect();
    for (i, &name) in own.iter().enumerate() {
        let taken = |candidate: &str| {
            generics.type_var(candidate).is_some()
                || own
                    .iter()
                    .enumerate()
                    .any(|(j, &other)| j != i && other == candidate)
        };
        let mut fresh = name.to_string();
        let mut suffix = 1;
        while taken(&fresh) {
            fresh = format!("{name}{suffix}");
            suffix += 1;
        }
        generics.add_type_var(TypeVarDecl { name: fresh });
    }
    for (_, var) in method.generics.row_vars().iter() {
        generics.add_row_var(var.clone());
    }
    let mut copy = SignatureCopy {
        method,
        head,
        head_vars: head_vars.len(),
        at,
        types: Arena::new(),
    };
    let ty = copy.ty(method.ty);
    let mut constraints = context.to_vec();
    constraints.extend(method.constraints.iter().map(|constraint| Constraint {
        class: constraint.class,
        var: copy.var(constraint.var),
        range: at,
    }));
    Signature {
        ty,
        range: at,
        types: copy.types,
        generics,
        constraints,
    }
}

/// メソッドのシグネチャの型の注釈を、instance のメソッドの関数のアリーナへ写す。木の深さは E0013 で抑えられているので
/// 再帰でたどる。
struct SignatureCopy<'a> {
    method: &'a Signature,
    head: TypeDefId,
    head_vars: usize,
    at: TextRange,
    types: Arena<TypeRef>,
}

impl SignatureCopy<'_> {
    /// メソッド自身の型変数 (番号 1 以降) の、新しい番号。
    fn var(&self, var: TypeVarId) -> TypeVarId {
        let index = u32::from(var.into_raw()) as usize;
        debug_assert!(index > 0, "the class variable is replaced by the head");
        Idx::from_raw(RawIdx::from((self.head_vars + index - 1) as u32))
    }

    fn ty(&mut self, id: TypeRefId) -> TypeRefId {
        let kind = match &self.method.types[id].kind {
            TypeRefKind::Error => TypeRefKind::Error,
            TypeRefKind::Var(var) if u32::from(var.into_raw()) == 0 => {
                let args = (0..self.head_vars)
                    .map(|i| self.alloc(TypeRefKind::Var(Idx::from_raw(RawIdx::from(i as u32)))))
                    .collect();
                TypeRefKind::Con(self.head, args, Vec::new())
            }
            TypeRefKind::Var(var) => TypeRefKind::Var(self.var(*var)),
            TypeRefKind::Hidden(_) => unreachable!("only a field names a hidden region"),
            TypeRefKind::Con(id, args, rows) => {
                let args = args.iter().map(|&arg| self.ty(arg)).collect();
                let rows = rows.iter().map(|row| self.row(row)).collect();
                TypeRefKind::Con(*id, args, rows)
            }
            TypeRefKind::Tuple(elements) => {
                TypeRefKind::Tuple(elements.iter().map(|&element| self.ty(element)).collect())
            }
            TypeRefKind::Fn {
                param,
                once,
                row,
                ret,
            } => {
                let param = self.ty(*param);
                let row = self.row(row);
                let ret = self.ty(*ret);
                TypeRefKind::Fn {
                    param,
                    once: *once,
                    row,
                    ret,
                }
            }
        };
        self.alloc(kind)
    }

    fn row(&mut self, row: &RowRef) -> RowRef {
        match row {
            RowRef::Omitted => RowRef::Omitted,
            RowRef::Error => RowRef::Error,
            RowRef::Closed { labels, .. } => RowRef::Closed {
                labels: self.labels(labels),
                range: self.at,
            },
            RowRef::Open { labels, tail, .. } => RowRef::Open {
                labels: self.labels(labels),
                tail: *tail,
                range: self.at,
            },
        }
    }

    fn labels(&mut self, labels: &WrittenLabels) -> WrittenLabels {
        WrittenLabels {
            effects: Arc::clone(&labels.effects),
            with_args: Arc::clone(&labels.with_args),
            args: labels.args.iter().map(|&arg| self.ty(arg)).collect(),
        }
    }

    fn alloc(&mut self, kind: TypeRefKind) -> TypeRefId {
        self.types.alloc(TypeRef {
            kind,
            range: self.at,
        })
    }
}
