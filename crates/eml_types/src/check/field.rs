//! 射影と更新の検査。フィールドは、射影や更新の時点で分かっている値の型から引く
//! (docs/spec/types.md の「フィールドの解決」)。

use std::rc::Rc;

use eml_diagnostics::{Diagnostic, Label, TextRange};
use eml_hir::{
    ConstructorId, ExprId, ExprKind, FieldKey, FieldName, FieldUse, LocalId, PatKind, Res,
    TypeDefKind, ValueItem,
};

use crate::codes;
use crate::kind::KindReason;
use crate::table::{Ty, TyShape};
use crate::{FieldTarget, Update};

use super::body::BodyCheck;
use super::report::Origin;

/// 型から引いたフィールド。
struct ResolvedField {
    target: FieldTarget,
    /// フィールドの型。型引数で具体化してある。
    ty: Ty,
}

/// フィールドを引く式の種類。診断の言い方を変える。
#[derive(Clone, Copy)]
enum Site {
    Projection,
    Update,
}

impl BodyCheck<'_, '_> {
    /// 射影`e.f`。結果はフィールドの型である。値の型の節点を`projected`に残し、捨てるほかのフィールドは使用回数の
    /// パスがその節点から列挙する。射影ごとに残りのフィールドの列を作ると、n個のフィールドへのn個の射影の手間が
    /// nの2乗になるからである。
    pub(super) fn projection(&mut self, id: ExprId, base: ExprId, field: &FieldUse) -> Ty {
        let base_ty = self.infer_expr(base);
        if let TyShape::Var(_) = self.table.shape(base_ty) {
            self.unknown_record(base, Site::Projection, &key_text(&field.field));
            return self.table.error;
        }
        if self.hidden_fields(
            base_ty,
            Site::Projection,
            &key_text(&field.field),
            field.range,
        ) {
            return self.table.error;
        }
        // 節点は一度だけ解く。`records`の鍵と`projected`の値が、作りから同じ節点になる
        let node = self.table.resolve(base_ty);
        let Some(resolved) = self.resolve_field(id, node, field, Site::Projection) else {
            return self.table.error;
        };
        self.typing.fields.insert(id, resolved.target);
        self.typing.projected.insert(id, node);
        resolved.ty
    }

    /// 更新`{ e | f = v }`。各`v`をフィールドの型に対して書いた順に検査する。結果の型は`e`の型のままで、上書き
    /// される古いフィールドは`overwritten`に残す。
    pub(super) fn update(
        &mut self,
        id: ExprId,
        base: ExprId,
        fields: &[(FieldName, ExprId)],
    ) -> Ty {
        let base_ty = self.infer_expr(base);
        let first = &fields[0].0;
        if self.hidden_fields(base_ty, Site::Update, &first.name, first.range) {
            for (_, value) in fields {
                self.infer_expr(*value);
            }
            return base_ty;
        }
        let node = self.table.resolve(base_ty);
        let target = self.update_target(id, base, node, &fields[0].0);
        let mut written = Vec::new();
        let mut overwritten = Vec::new();
        let mut resolved_all = target.is_some();
        for (name, value) in fields {
            let resolved = match &target {
                Some((ctor, types)) => {
                    let key = FieldKey::Name(name.name.clone());
                    let index = self.program[*ctor].field_index(&name.name);
                    if index.is_none() {
                        self.unknown_constructor_field(base_ty, *ctor, &key, name.range);
                    }
                    index.map(|index| (*ctor, index, types[index as usize]))
                }
                None => None,
            };
            match resolved {
                Some((ctor, field, ty)) => {
                    self.check_expr(*value, ty, Origin::Field { ctor, field });
                    written.push(field);
                    overwritten.push((field, ty));
                }
                None => {
                    resolved_all = false;
                    self.infer_expr(*value);
                }
            }
        }
        if let (true, Some((ctor, types))) = (resolved_all, target) {
            let update = Update {
                ctor,
                written,
                fields: types.to_vec(),
            };
            self.typing.updates.insert(id, update);
            self.typing.overwritten.insert(id, overwritten);
        }
        base_ty
    }

    /// `base_ty` が別のモジュールの抽象型なら E2021 を1つ出して `true` を返す。フィールドを引く前に止めるので、E2014 の
    /// help が隠したフィールドの名前を並べることはない (docs/spec/modules.md の「公開の範囲」)。
    fn hidden_fields(&mut self, base_ty: Ty, site: Site, field: &str, range: TextRange) -> bool {
        let &TyShape::Con(def, _, _) = self.table.shape(base_ty) else {
            return false;
        };
        let module = self.function_id.module;
        if !self.program[def].abstract_ctors || self.program.same_scope(def.module, module) {
            return false;
        }
        let ty = &self.program[def].name;
        let outside = self.names().module(def.module);
        let message = match site {
            Site::Projection => {
                format!(
                    "field `{field}` of the abstract type `{ty}` is not visible outside `{outside}`"
                )
            }
            Site::Update => {
                format!(
                    "the fields of the abstract type `{ty}` cannot be updated outside `{outside}`"
                )
            }
        };
        self.diagnostics.push(Diagnostic::error(
            codes::PRIVATE_FIELD,
            message,
            Label::new(self.file(), range, "hidden by `abstract`"),
        ));
        true
    }

    /// 更新が作り直すコンストラクタと、型引数で具体化したフィールドの型。元の値の型がコンストラクタが1つの `data` で
    /// なければ、最初のフィールドについて1件だけ報告する。誤りは型のもので、フィールドごとに変わらないためである
    /// (docs/implementation/diagnostics.md の E2014)。
    fn update_target(
        &mut self,
        id: ExprId,
        base: ExprId,
        base_ty: Ty,
        first: &FieldName,
    ) -> Option<(ConstructorId, Rc<[Ty]>)> {
        match *self.table.shape(base_ty) {
            TyShape::Var(_) => {
                self.unknown_record(base, Site::Update, &first.name);
                return None;
            }
            TyShape::Con(def, _, _) => {
                if let TypeDefKind::Data { constructors } = &self.program[def].kind
                    && let [ctor] = constructors[..]
                {
                    let types = self.constructor_fields(id, base_ty, ctor)?;
                    return Some((ctor, types));
                }
            }
            _ => {}
        }
        // フィールドを名前で持たない型の E2014 は、射影と同じく `resolve_field` が型ごとの help を付けて出す
        let field = FieldUse {
            field: FieldKey::Name(first.name.clone()),
            range: first.range,
        };
        let resolved = self.resolve_field(id, base_ty, &field, Site::Update);
        debug_assert!(
            resolved.is_none(),
            "only a single-constructor data type has named fields"
        );
        None
    }

    /// 型の決まった `base_ty` から、フィールドを引く。タプルは番号で、コンストラクタが1つの `data` は名前で引く。
    /// 更新は名前だけを使うので、タプルの更新はここで E2014 になる。型変数は呼び出し側が先に E2013 にする。
    fn resolve_field(
        &mut self,
        id: ExprId,
        base_ty: Ty,
        field: &FieldUse,
        site: Site,
    ) -> Option<ResolvedField> {
        let key = &field.field;
        match self.table.shape(base_ty) {
            TyShape::Error => None,
            TyShape::Tuple(elements) => match key {
                FieldKey::Index(index) if (*index as usize) < elements.len() => {
                    Some(ResolvedField {
                        target: FieldTarget::Tuple {
                            arity: elements.len() as u32,
                            index: *index,
                        },
                        ty: elements[*index as usize],
                    })
                }
                _ => {
                    let arity = elements.len();
                    let help = match site {
                        // `Unit` は要素のないタプルなので、示せる番号の範囲がなく、作り直すタプルもない
                        _ if arity == 0 => {
                            format!("`{}` has no fields", self.show(base_ty))
                        }
                        Site::Projection => format!(
                            "the elements of this tuple are numbered from `0` to `{}`",
                            arity - 1
                        ),
                        Site::Update => {
                            "a tuple cannot be updated; build a new tuple instead".to_string()
                        }
                    };
                    self.no_such_field(base_ty, key, field, |diagnostic| {
                        diagnostic.with_help(help)
                    });
                    None
                }
            },
            &TyShape::Con(def, _, _) => {
                let TypeDefKind::Data { constructors } = &self.program[def].kind else {
                    self.no_such_field(base_ty, key, field, |diagnostic| diagnostic);
                    return None;
                };
                match constructors[..] {
                    [ctor] => return self.constructor_field(id, base_ty, ctor, key, field),
                    // `=` のない `data` は E1025 を報告済みなので、重ねない
                    [] => return None,
                    _ => {}
                }
                let note = format!("`{}` has more than one constructor", self.names().ty(def));
                self.no_such_field(base_ty, key, field, |diagnostic| {
                    diagnostic
                        .with_note(note)
                        .with_help("take the value apart with `match`")
                });
                None
            }
            TyShape::Var(_) | TyShape::Rigid(_) | TyShape::Fn { .. } => {
                self.no_such_field(base_ty, key, field, |diagnostic| diagnostic);
                None
            }
        }
    }

    /// コンストラクタが1つの `data` の、名前で指したフィールド。
    fn constructor_field(
        &mut self,
        id: ExprId,
        base_ty: Ty,
        ctor: ConstructorId,
        key: &FieldKey,
        field: &FieldUse,
    ) -> Option<ResolvedField> {
        let index = match key {
            FieldKey::Name(name) => self.program[ctor].field_index(name),
            FieldKey::Index(_) => None,
        };
        let Some(index) = index else {
            self.unknown_constructor_field(base_ty, ctor, key, field.range);
            return None;
        };
        let fields = self.constructor_fields(id, base_ty, ctor)?;
        Some(ResolvedField {
            target: FieldTarget::Constructor { ctor, field: index },
            ty: fields[index as usize],
        })
    }

    /// E2014。コンストラクタが1つの `data` に、そのフィールドがない。help で宣言したフィールドを並べる。
    fn unknown_constructor_field(
        &mut self,
        base_ty: Ty,
        ctor: ConstructorId,
        key: &FieldKey,
        range: TextRange,
    ) {
        let declared: Vec<&str> = self.program[ctor]
            .field_names
            .iter()
            .flatten()
            .map(|field| field.name.as_str())
            .collect();
        let help = (!declared.is_empty()).then(|| {
            let noun = if declared.len() == 1 {
                "field is"
            } else {
                "fields are"
            };
            format!("the {noun} {}", listing(&declared))
        });
        let field = FieldUse {
            field: key.clone(),
            range,
        };
        self.no_such_field(base_ty, key, &field, |diagnostic| match help {
            Some(help) => diagnostic.with_help(help),
            None => diagnostic,
        });
    }

    /// コンストラクタが1つの`data`の、すべてのフィールドの型。`node`は値の型を解いた節点である。本体の中で、
    /// 節点ごとに一度だけコンストラクタをパターンと同じく具体化し、結果の型を`node`と単一化して、フィールドの型を
    /// `records`に覚える。同じ節点の後の射影と更新は、それを読む(docs/spec/types.mdの「フィールドの解決」)。
    fn constructor_fields(
        &mut self,
        id: ExprId,
        node: Ty,
        ctor: ConstructorId,
    ) -> Option<Rc<[Ty]>> {
        if let Some(fields) = self.typing.records.get(&node) {
            return Some(fields.clone());
        }
        let range = self.body.exprs[id].range;
        let fields: Rc<[Ty]> = self
            .with_kind_origin(range, KindReason::Unified, |this| {
                let instantiated = this.instantiate_constructor(ctor)?;
                let mut ty = instantiated;
                let mut fields = Vec::new();
                for _ in &this.program[ctor].fields {
                    let &TyShape::Fn { param, ret, .. } = this.table.shape(ty) else {
                        return None;
                    };
                    fields.push(param);
                    ty = ret;
                }
                // `node`は同じ`data`の型なので、新しい変数の型引数との単一化は失敗しない
                this.table.unify(ty, node).ok()?;
                Some(fields)
            })?
            .into();
        // 単一化が成り立った後にだけ覚える。そのとき具体化の型変数とrow変数はどれも`node`の引数に束縛されているので、
        // 覚えた型から届く変数は`node`から届く変数だけで、範囲の外へ出る道を増やさない
        // (docs/spec/types.mdの「範囲の外へ出る閉包」)
        self.typing.records.insert(node, fields.clone());
        Some(fields)
    }

    /// E2013。help は、値がラムダの引数なら引数の型の明示を、そのほかは値の型の明示を示す。
    fn unknown_record(&mut self, base: ExprId, site: Site, field: &str) {
        let range = self.body.exprs[base].range;
        let message = match site {
            Site::Projection => {
                format!("the type of this value must be known to access its field `{field}`")
            }
            Site::Update => "the type of this value must be known to update its fields".to_string(),
        };
        let help = match &self.body.exprs[base].kind {
            ExprKind::Path(Res::Local(local)) if self.body.locals[*local].is_hidden() => format!(
                "write the section as a lambda with an annotated parameter, as in `fn (p : T) -> p.{field}`"
            ),
            ExprKind::Path(Res::Local(local)) if self.is_lambda_parameter(*local) => {
                let name = &self.body.locals[*local].name;
                format!("annotate the type of the parameter, as in `fn ({name} : T) -> …`")
            }
            ExprKind::Path(Res::Local(local)) => {
                let name = &self.body.locals[*local].name;
                format!("annotate the type of the value, as in `({name} : T)`")
            }
            _ => "annotate the type of the value, as in `(… : T)`".to_string(),
        };
        self.diagnostics.push(
            Diagnostic::error(
                codes::FIELD_NEEDS_KNOWN_TYPE,
                message,
                Label::new(
                    self.file(),
                    range,
                    "the type of this value is not known here",
                ),
            )
            .with_help(help),
        );
    }

    /// `local` が、ラムダの引数のパターンがそのまま束縛した変数か。
    fn is_lambda_parameter(&self, local: LocalId) -> bool {
        self.body.exprs.iter().any(|(_, expr)| match &expr.kind {
            ExprKind::Lambda(closure) => closure
                .params
                .iter()
                .any(|&pat| self.body.pats[pat].kind == PatKind::Bind(local)),
            _ => false,
        })
    }

    /// E2014。`extra` が型ごとの note と help を足す。
    fn no_such_field(
        &mut self,
        base_ty: Ty,
        key: &FieldKey,
        field: &FieldUse,
        extra: impl FnOnce(Diagnostic) -> Diagnostic,
    ) {
        let shown = self.show(base_ty);
        let diagnostic = Diagnostic::error(
            codes::NO_SUCH_FIELD,
            format!("no field `{}` on type `{shown}`", key_text(key)),
            Label::new(self.file(), field.range, "unknown field"),
        );
        self.diagnostics.push(extra(diagnostic));
    }

    /// コンストラクタの型をパターンと同じく具体化する。シグネチャがなければ `None` である。
    fn instantiate_constructor(&mut self, ctor: ConstructorId) -> Option<Ty> {
        self.instantiate(ValueItem::Constructor(ctor))
            .map(|(ty, _, _)| ty)
    }
}

fn key_text(key: &FieldKey) -> String {
    match key {
        FieldKey::Name(name) => name.clone(),
        FieldKey::Index(index) => index.to_string(),
    }
}

/// `` `a` ``、`` `a` and `b` ``、`` `a`, `b` and `c` `` の形の並び。
fn listing(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}
