//! テストで変換結果を確かめるための表示。

use std::fmt::Write;

use crate::hir::*;
use crate::names::NamesView;
use crate::program::{Module, ModuleId, Program};

/// ユーザーのモジュールを番号の順に表示する。標準ライブラリのモジュールはどのプログラムにもあるので、テストの表示に
/// 出さない。見出しはモジュールが2つ以上のときだけ付け、1ファイルのテストの表示を変えない。
pub fn pretty(program: &Program) -> String {
    let modules: Vec<&Module> = program
        .modules
        .iter()
        .filter(|&(_, module)| !module.origin.is_builtin())
        .map(|(_, module)| module)
        .collect();
    let mut out = String::new();
    for module in &modules {
        if modules.len() > 1 {
            writeln!(out, "-- {}", module.name).unwrap();
        }
        items(program, module, &mut out);
    }
    out
}

/// extern の宣言は、型、エフェクト、関数のどれも `extern` を付けて表示する。宣言があることと、本体を処理系が持つ
/// ことの両方がダンプから読めるようにするため。
fn items(program: &Program, module: &Module, out: &mut String) {
    let items = &module.items;
    for link in &items.links {
        let os = match link.os {
            eml_extern::Os::Linux => "linux",
            eml_extern::Os::Macos => "macos",
            eml_extern::Os::Windows => "windows",
        };
        match &link.library {
            eml_extern::CLibrary::Named(name) => writeln!(out, "link on {os} {name:?}"),
            eml_extern::CLibrary::Framework(name) => {
                writeln!(out, "link on {os} framework {name:?}")
            }
        }
        .unwrap();
    }
    for (_, def) in items.types.iter() {
        let type_vars: Vec<&str> = def
            .generics
            .type_vars()
            .iter()
            .map(|(_, var)| var.name.as_str())
            .collect();
        let row_vars: Vec<&str> = def
            .generics
            .row_vars()
            .iter()
            .map(|(_, var)| var.name.as_str())
            .collect();
        let params: Vec<String> = in_declaration_order(&def.params, &type_vars, &row_vars)
            .map(|param| match param {
                SortedArg::Type(name) => name.to_string(),
                SortedArg::Row(name) => format!("<{name}>"),
            })
            .collect();
        let (keyword, constructors) = match &def.kind {
            TypeDefKind::Data { constructors } => ("data", constructors.as_slice()),
            TypeDefKind::Extern(_) => ("extern data", [].as_slice()),
            TypeDefKind::CHandle { .. } => ("extern \"C\" data", [].as_slice()),
        };
        let annotation = match &def.kind {
            TypeDefKind::CHandle { dtor: Some(dtor) } => format!(" drop {dtor:?}"),
            _ if def.lin => " : Lin".to_string(),
            _ => String::new(),
        };
        if params.is_empty() {
            writeln!(out, "{keyword} {}{annotation}", def.name).unwrap();
        } else {
            writeln!(
                out,
                "{keyword} {} {}{annotation}",
                def.name,
                params.join(" ")
            )
            .unwrap();
        }
        let printer = Printer {
            program,
            generics: &def.generics,
            hidden: &def.hidden,
            widths: &[],
        };
        for &ctor in constructors {
            writeln!(out, "  | {}", printer.constructor(def, &program[ctor])).unwrap();
        }
    }
    for (_, effect) in items.effects.iter() {
        let params: Vec<&str> = effect
            .generics
            .type_vars()
            .iter()
            .map(|(_, var)| var.name.as_str())
            .collect();
        let keyword = match effect.kind {
            EffectKind::Defined => "effect",
            EffectKind::Extern(_) => "extern effect",
            EffectKind::Var { function, var } => {
                let name = &program.body(function).expect("a var site's body").vars[var].name;
                writeln!(
                    out,
                    "var effect {} = {name}#v{} in {}",
                    effect.name,
                    u32::from(var.into_raw()),
                    program[function].name
                )
                .unwrap();
                continue;
            }
        };
        if params.is_empty() {
            writeln!(out, "{keyword} {}", effect.name).unwrap();
        } else {
            writeln!(out, "{keyword} {} {}", effect.name, params.join(" ")).unwrap();
        }
        for &operation in &effect.operations {
            let operation = &program[operation];
            let printer = Printer {
                program,
                generics: &operation.signature.generics,
                hidden: &[],
                widths: &[],
            };
            let multiplicity = match operation.multiplicity {
                OpMultiplicity::Never => "never ",
                OpMultiplicity::Once => "",
                OpMultiplicity::Multi => "multi ",
            };
            let signature = &operation.signature;
            writeln!(
                out,
                "  {multiplicity}{} : {}",
                operation.name,
                printer.ty(&signature.types, signature.ty)
            )
            .unwrap();
        }
    }
    for (local, function) in items.functions.iter() {
        // 本体の注釈もシグネチャの型変数を指す。シグネチャがなければ型変数は現れない
        let no_generics = Generics::default();
        let generics = function
            .signature
            .as_ref()
            .map_or(&no_generics, |signature| &signature.generics);
        let widths = match function.kind {
            FunctionKind::C(id) => program.c_decl(id).widths.as_slice(),
            _ => &[],
        };
        Printer {
            program,
            generics,
            hidden: &[],
            widths,
        }
        .function(function, module.bodies.get(local), out);
    }
    for (_, binding) in items.bindings.iter() {
        let input = &program[binding.input].name;
        writeln!(
            out,
            "let {} = root {} <- {input}",
            binding.name, binding.root
        )
        .unwrap();
    }
}

struct Printer<'a> {
    program: &'a Program,
    generics: &'a Generics,
    /// `data`の宣言の、隠した領域。
    hidden: &'a [HiddenVar],
    /// `extern "C"` のシグネチャの幅。型の後に `as int32_t` と書く。
    widths: &'a [CWidth],
}

impl Printer<'_> {
    /// エントリの外のモジュールの item への参照に、そのモジュールの名前を付ける。名前の解決のテストで、同じ名前の
    /// どの定義に解決したかを読み分けるため。
    fn qualified(&self, module: ModuleId, name: &str) -> String {
        if Some(module) == self.program.entry {
            name.to_string()
        } else {
            format!("{}.{name}", self.program.modules[module].name)
        }
    }

    fn constructor(&self, def: &TypeDef, ctor: &Constructor) -> String {
        let fields = self.constructor_fields(def, ctor);
        let hidden = &def.hidden[ctor.hidden.start as usize..ctor.hidden.end as usize];
        if hidden.is_empty() {
            return fields;
        }
        let names: Vec<&str> = hidden.iter().map(|var| var.name.as_str()).collect();
        format!("forall {}. {fields}", names.join(" "))
    }

    fn constructor_fields(&self, def: &TypeDef, ctor: &Constructor) -> String {
        // 中置のコンストラクタは、宣言と同じく2つのフィールドの間に書く
        if ctor.name.starts_with(':') && ctor.fields.len() == 2 {
            return format!(
                "{} {} {}",
                self.ty_operand(&def.types, ctor.fields[0]),
                ctor.name,
                self.ty_operand(&def.types, ctor.fields[1])
            );
        }
        if let Some(names) = &ctor.field_names {
            let fields: Vec<String> = names
                .iter()
                .zip(&ctor.fields)
                .map(|(name, &field)| format!("{} : {}", name.name, self.ty(&def.types, field)))
                .collect();
            return record(&ctor.name, fields);
        }
        let mut text = ctor.name.clone();
        for &field in &ctor.fields {
            write!(text, " {}", self.ty_atom(&def.types, field)).unwrap();
        }
        text
    }

    /// 型の適用の引数の位置に置く型。型の適用と関数型は括弧で囲む。
    fn ty_atom(&self, types: &la_arena::Arena<TypeRef>, id: TypeRefId) -> String {
        let text = self.ty(types, id);
        match &types[id].kind {
            TypeRefKind::Fn { .. } => format!("({text})"),
            TypeRefKind::Con(_, args, rows) if !args.is_empty() || !rows.is_empty() => {
                format!("({text})")
            }
            _ => text,
        }
    }

    /// 関数型の引数や中置のコンストラクタの両側に置く型。関数型だけを括弧で囲む。
    fn ty_operand(&self, types: &la_arena::Arena<TypeRef>, id: TypeRefId) -> String {
        let text = self.ty(types, id);
        match &types[id].kind {
            TypeRefKind::Fn { .. } => format!("({text})"),
            _ => text,
        }
    }

    /// 引数を持つコンストラクタのパターンを括弧で囲む。等式とラムダの引数、コンストラクタの引数の位置で使う。
    fn pat_atom(&self, body: &Body, id: PatId) -> String {
        let text = self.pat(body, id);
        match &body.pats[id].kind {
            PatKind::Con { ctor, .. } if *ctor == self.program.lang.nil => text,
            PatKind::Con { ctor, args }
                if *ctor == self.program.lang.cons && self.ends_in_nil(body, args) =>
            {
                text
            }
            PatKind::Con { ctor, args }
                if !args.is_empty() && self.program[*ctor].field_names.is_none() =>
            {
                format!("({text})")
            }
            PatKind::As { .. } | PatKind::Or(_) => format!("({text})"),
            _ => text,
        }
    }

    /// `::` の鎖の終わりが Prelude の `Nil` か。そうなら `[a, b]` の形で書ける。
    fn ends_in_nil(&self, body: &Body, args: &[PatId]) -> bool {
        let (_, tail) = self.cons_chain(body, args);
        self.is_nil(body, tail)
    }

    fn is_nil(&self, body: &Body, id: PatId) -> bool {
        matches!(&body.pats[id].kind, PatKind::Con { ctor, .. } if *ctor == self.program.lang.nil)
    }

    /// Prelude の `::` の鎖を、頭の並びと、`::` でない最後の残りに分ける。`args` は `::` の2つの引数である。
    fn cons_chain(&self, body: &Body, args: &[PatId]) -> (Vec<PatId>, PatId) {
        let mut heads = vec![args[0]];
        let mut tail = args[1];
        while let PatKind::Con { ctor, args } = &body.pats[tail].kind {
            if *ctor != self.program.lang.cons {
                break;
            }
            heads.push(args[0]);
            tail = args[1];
        }
        (heads, tail)
    }

    /// Prelude の `::` の鎖。`[]` で終わればリストの形、それ以外は右結合の `::` で書く。`::` は Prelude だけが
    /// 定義できるので修飾しない (docs/spec/exhaustiveness.md の「検査パス」)。
    fn cons_pat(&self, body: &Body, args: &[PatId]) -> String {
        let (heads, tail) = self.cons_chain(body, args);
        if self.is_nil(body, tail) {
            let items: Vec<String> = heads.iter().map(|&head| self.pat(body, head)).collect();
            return format!("[{}]", items.join(", "));
        }
        let mut parts: Vec<String> = heads
            .iter()
            .map(|&head| self.pat_atom(body, head))
            .collect();
        // `::`は右結合なので、鎖の残りには括弧を付けない。`as`と`|`は`::`より弱く結ぶので括弧が要る
        parts.push(match body.pats[tail].kind {
            PatKind::As { .. } | PatKind::Or(_) => self.pat_atom(body, tail),
            _ => self.pat(body, tail),
        });
        parts.join(" :: ")
    }

    fn function(&self, function: &Function, body: Option<&Body>, out: &mut String) {
        match function.kind {
            FunctionKind::Extern(_) => out.push_str("extern "),
            FunctionKind::C(id) => {
                let decl = self.program.c_decl(id);
                out.push_str("extern \"C\" ");
                if decl.pure {
                    out.push_str("pure ");
                }
                if decl.blocking.is_some() {
                    out.push_str("blocking ");
                }
                write!(out, "symbol {:?} ", decl.symbol).unwrap();
            }
            _ => {}
        }
        match &function.signature {
            Some(signature) => writeln!(
                out,
                "{} : {}",
                function.name,
                self.ty(&signature.types, signature.ty)
            ),
            None => writeln!(out, "{} : <no signature>", function.name),
        }
        .unwrap();
        let Some(body) = body else {
            if function.kind.has_equations() {
                writeln!(out, "{} = <no equation>", function.name).unwrap();
            }
            return;
        };
        out.push_str(&function.name);
        for &param in &body.params {
            write!(out, " {}", self.pat_atom(body, param)).unwrap();
        }
        writeln!(out, " = {}", self.expr(body, body.root, 0)).unwrap();
    }

    /// ソースと同じ形 `let go acc ys = 本体` で書く。
    fn local_function(&self, body: &Body, function: &LocalFunction, indent: usize) -> String {
        let ExprKind::Lambda(Closure {
            params,
            body: lambda_body,
        }) = &body.exprs[function.lambda].kind
        else {
            unreachable!("a local function holds a lambda");
        };
        let mut s = format!("let {}", self.pat_atom(body, function.pat));
        for &param in params {
            write!(s, " {}", self.pat_atom(body, param)).unwrap();
        }
        write!(s, " = {}", self.expr(body, *lambda_body, indent)).unwrap();
        s
    }

    fn expr(&self, body: &Body, id: ExprId, indent: usize) -> String {
        match &body.exprs[id].kind {
            ExprKind::Missing => "<missing>".to_string(),
            ExprKind::Literal(Literal::Int(n)) => n.to_string(),
            ExprKind::Literal(Literal::Float(x)) => x.to_string(),
            ExprKind::Literal(Literal::Byte(b)) => format!("{b}u8"),
            ExprKind::Literal(Literal::Char(c)) => char_literal(*c),
            ExprKind::Literal(Literal::String(s)) => format!("{s:?}"),
            ExprKind::Literal(Literal::Unit) => "()".to_string(),
            ExprKind::Path(res) => self.res(body, *res),
            ExprKind::Call { callee, args } => {
                let mut s = format!("({}", self.expr(body, *callee, indent));
                for &arg in args {
                    write!(s, " {}", self.expr(body, arg, indent)).unwrap();
                }
                s + ")"
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let condition = self.expr(body, *condition, indent);
                let then_branch = self.expr(body, *then_branch, indent);
                match else_branch {
                    Some(e) => format!(
                        "(if {condition} {then_branch} {})",
                        self.expr(body, *e, indent)
                    ),
                    None => format!("(if {condition} {then_branch})"),
                }
            }
            ExprKind::Block { stmts, tail, .. } => {
                let pad = "  ".repeat(indent + 1);
                let mut s = "{\n".to_string();
                for stmt in stmts {
                    let line = match stmt {
                        Stmt::Let { pat, ty, init } => {
                            let init = self.expr(body, *init, indent + 1);
                            match ty {
                                Some(ty) => format!(
                                    "let {} : {} = {init}",
                                    self.pat(body, *pat),
                                    self.ty(&body.types, *ty)
                                ),
                                None => format!("let {} = {init}", self.pat(body, *pat)),
                            }
                        }
                        Stmt::Functions(functions) => functions
                            .iter()
                            .map(|function| self.local_function(body, function, indent + 1))
                            .collect::<Vec<_>>()
                            .join(&format!("\n{pad}")),
                        Stmt::Expr(e) => self.expr(body, *e, indent + 1),
                    };
                    writeln!(s, "{pad}{line}").unwrap();
                }
                if let Some(tail) = tail {
                    writeln!(s, "{pad}{}", self.expr(body, *tail, indent + 1)).unwrap();
                }
                s + &"  ".repeat(indent) + "}"
            }
            ExprKind::Annot { expr, ty } => {
                format!(
                    "({} : {})",
                    self.expr(body, *expr, indent),
                    self.ty(&body.types, *ty)
                )
            }
            ExprKind::Lambda(Closure {
                params,
                body: lambda_body,
            }) => {
                let mut s = "(fn".to_string();
                for &param in params {
                    write!(s, " {}", self.pat_atom(body, param)).unwrap();
                }
                write!(s, " -> {})", self.expr(body, *lambda_body, indent)).unwrap();
                s
            }
            ExprKind::Handle {
                body: Closure { body: handled, .. },
                init,
                clauses,
                ret,
                ..
            } => {
                let mut s = format!("(handle {}", self.expr(body, *handled, indent));
                if let Some(init) = init {
                    write!(s, " from {}", self.expr(body, *init, indent)).unwrap();
                }
                s.push_str(" with");
                for clause in clauses {
                    let op = &self.program[clause.op].name;
                    write!(s, " | {}", self.qualified(clause.op.module, op)).unwrap();
                    for &pat in &clause.closure.params {
                        write!(s, " {}", self.pat(body, pat)).unwrap();
                    }
                    write!(s, " -> {}", self.expr(body, clause.closure.body, indent)).unwrap();
                }
                s.push_str(" | return");
                for &pat in &ret.closure.params {
                    write!(s, " {}", self.pat(body, pat)).unwrap();
                }
                write!(s, " -> {}", self.expr(body, ret.closure.body, indent)).unwrap();
                s + ")"
            }
            ExprKind::Match {
                scrutinee, arms, ..
            } => {
                let mut s = format!("(match {} with", self.expr(body, *scrutinee, indent));
                for arm in arms {
                    write!(s, " | {}", self.pat(body, arm.pat)).unwrap();
                    if let Some(guard) = arm.guard {
                        write!(s, " when {}", self.expr(body, guard, indent)).unwrap();
                    }
                    write!(s, " -> {}", self.expr(body, arm.body, indent)).unwrap();
                }
                s + ")"
            }
            ExprKind::Tuple(elements) => {
                let elements: Vec<String> = elements
                    .iter()
                    .map(|&element| self.expr(body, element, indent))
                    .collect();
                format!("({})", elements.join(", "))
            }
            ExprKind::List(elements) => {
                let elements: Vec<String> = elements
                    .iter()
                    .map(|&element| self.expr(body, element, indent))
                    .collect();
                format!("[{}]", elements.join(", "))
            }
            ExprKind::Interpolation(segments) => {
                let mut s = String::from("\"");
                for segment in segments {
                    match segment {
                        // 文字列のリテラルと同じ `{:?}` のエスケープで書き、引用符だけを外す
                        Segment::Text(text) => {
                            let quoted = format!("{text:?}");
                            s.push_str(&quoted[1..quoted.len() - 1]);
                        }
                        Segment::Hole(hole) => {
                            write!(s, "\\{{{}}}", self.expr(body, *hole, indent)).unwrap();
                        }
                    }
                }
                s + "\""
            }
            ExprKind::Record { ctor, fields } => {
                let constructor = &self.program[*ctor];
                let fields: Vec<String> = fields
                    .iter()
                    .map(|&(index, value)| {
                        let name = &constructor
                            .field_names
                            .as_ref()
                            .expect("a record constructor")[index as usize]
                            .name;
                        format!("{name} = {}", self.expr(body, value, indent))
                    })
                    .collect();
                record(&self.qualified(ctor.module, &constructor.name), fields)
            }
            ExprKind::Update { base, fields } => {
                let fields: Vec<String> = fields
                    .iter()
                    .map(|(name, value)| {
                        format!("{} = {}", name.name, self.expr(body, *value, indent))
                    })
                    .collect();
                format!(
                    "{{ {} | {} }}",
                    self.expr(body, *base, indent),
                    fields.join(", ")
                )
            }
            ExprKind::Field { base, field } => {
                let base = self.expr(body, *base, indent);
                match &field.field {
                    FieldKey::Name(name) => format!("{base}.{name}"),
                    FieldKey::Index(index) => format!("{base}.{index}"),
                }
            }
            ExprKind::Drop(value) => format!("(drop {})", self.expr(body, *value, indent)),
            ExprKind::Var {
                var,
                init,
                body: scoped,
                ..
            } => {
                let name = var_name(body, *var);
                let init = self.expr(body, *init, indent);
                let scoped = self.expr(body, *scoped, indent);
                match body.vars[*var].ty {
                    Some(ty) => format!(
                        "(var {name} : {} = {init} in {scoped})",
                        self.ty(&body.types, ty)
                    ),
                    None => format!("(var {name} = {init} in {scoped})"),
                }
            }
            ExprKind::VarGet(var) => var_name(body, *var),
            ExprKind::Assign { var, value } => format!(
                "({} <- {})",
                var_name(body, *var),
                self.expr(body, *value, indent)
            ),
            ExprKind::IndexAssign { var, index, value } => format!(
                "({}[{}] <- {})",
                var_name(body, *var),
                self.expr(body, *index, indent),
                self.expr(body, *value, indent)
            ),
            ExprKind::Index { base, index } => {
                let base = match base {
                    IndexBase::Var(var) => var_name(body, *var),
                    IndexBase::Expr(base) => self.expr(body, *base, indent),
                };
                format!("{base}[{}]", self.expr(body, *index, indent))
            }
        }
    }

    fn res(&self, body: &Body, res: Res) -> String {
        match res {
            Res::Local(local) => local_name(body, local),
            // extern の関数は `@` を付けずに名前だけを出す。テストの表示を標準ライブラリに左右させないため
            Res::Item(ValueItem::Function(id)) => {
                let function = &self.program[id];
                match function.kind {
                    FunctionKind::Extern(_) => function.name.clone(),
                    _ => format!("@{}", self.qualified(id.module, &function.name)),
                }
            }
            Res::Item(ValueItem::Method(id)) => {
                format!("@{}", self.qualified(id.module, &self.program[id].name))
            }
            Res::Item(ValueItem::Operation(id)) => {
                let operation = &self.program[id];
                let effect = &self.program[operation.effect].name;
                format!(
                    "@{}",
                    self.qualified(id.module, &format!("{effect}.{}", operation.name))
                )
            }
            Res::Item(ValueItem::Constructor(id)) => {
                self.qualified(id.module, &self.program[id].name)
            }
            Res::Item(ValueItem::Binding(id)) => {
                format!("@{}", self.qualified(id.module, &self.program[id].name))
            }
        }
    }

    fn pat(&self, body: &Body, id: PatId) -> String {
        match &body.pats[id].kind {
            PatKind::Missing => "<missing>".to_string(),
            PatKind::Bind(local) => local_name(body, *local),
            PatKind::Wildcard => "_".to_string(),
            PatKind::Unit => "()".to_string(),
            PatKind::Con { ctor, .. } if *ctor == self.program.lang.nil => "[]".to_string(),
            PatKind::Con { ctor, args } if *ctor == self.program.lang.cons => {
                self.cons_pat(body, args)
            }
            PatKind::Con { ctor, args } if self.program[*ctor].field_names.is_some() => {
                let constructor = &self.program[*ctor];
                let names = constructor
                    .field_names
                    .as_ref()
                    .expect("a record constructor");
                let fields: Vec<String> = names
                    .iter()
                    .zip(args)
                    .map(|(name, &arg)| format!("{} = {}", name.name, self.pat(body, arg)))
                    .collect();
                record(&self.qualified(ctor.module, &constructor.name), fields)
            }
            PatKind::Con { ctor, args } => {
                let bare = &self.program[*ctor].name;
                let name = self.qualified(ctor.module, bare);
                let args: Vec<String> = args.iter().map(|&arg| self.pat_atom(body, arg)).collect();
                if bare.starts_with(':') && args.len() == 2 {
                    format!("{} {name} {}", args[0], args[1])
                } else if args.is_empty() {
                    name
                } else {
                    format!("{name} {}", args.join(" "))
                }
            }
            PatKind::Tuple(elements) => {
                let elements: Vec<String> = elements
                    .iter()
                    .map(|&element| self.pat(body, element))
                    .collect();
                format!("({})", elements.join(", "))
            }
            PatKind::Literal(Literal::Int(n)) => n.to_string(),
            PatKind::Literal(Literal::Float(x)) => x.to_string(),
            PatKind::Literal(Literal::Byte(b)) => format!("{b}u8"),
            PatKind::Literal(Literal::Char(c)) => char_literal(*c),
            PatKind::Literal(Literal::String(s)) => format!("{s:?}"),
            PatKind::Literal(Literal::Unit) => "()".to_string(),
            PatKind::Annot { pat, ty } => {
                format!("({} : {})", self.pat(body, *pat), self.ty(&body.types, *ty))
            }
            // `|`は`as`より弱く結ぶので、名前を付けるorパターンと入れ子のorパターンには括弧が要る
            PatKind::As { pat, local } => {
                let inner = match body.pats[*pat].kind {
                    PatKind::Or(_) => self.pat_atom(body, *pat),
                    _ => self.pat(body, *pat),
                };
                format!("{inner} as {}", local_name(body, *local))
            }
            PatKind::Or(alternatives) => alternatives
                .iter()
                .map(|&alternative| match body.pats[alternative].kind {
                    PatKind::Or(_) => self.pat_atom(body, alternative),
                    _ => self.pat(body, alternative),
                })
                .collect::<Vec<_>>()
                .join(" | "),
        }
    }

    fn ty(&self, types: &la_arena::Arena<TypeRef>, id: TypeRefId) -> String {
        match &types[id].kind {
            TypeRefKind::Error => "<error>".to_string(),
            TypeRefKind::Con(def, args, rows) => {
                let mut text = NamesView::canonical(&self.program.names)
                    .ty(*def)
                    .to_string();
                for arg in in_declaration_order(&self.program[*def].params, args, rows) {
                    match arg {
                        SortedArg::Type(&arg) => write!(text, " {}", self.ty_atom(types, arg)),
                        // 型の引数の row は省略できない (docs/spec/types.md の「row の型引数」)
                        SortedArg::Row(row) => write!(
                            text,
                            " {}",
                            self.row(types, row)
                                .expect("a row argument is always written")
                        ),
                    }
                    .unwrap();
                }
                if let Some(width) = self.widths.iter().find(|width| width.ty == id) {
                    write!(text, " as {}", width.int.c_name()).unwrap();
                }
                text
            }
            TypeRefKind::Tuple(elements) => {
                let elements: Vec<String> = elements
                    .iter()
                    .map(|&element| self.ty(types, element))
                    .collect();
                format!("({})", elements.join(", "))
            }
            TypeRefKind::Var(id) => self.generics.type_vars()[*id].name.clone(),
            TypeRefKind::Hidden(index) => self.hidden[*index as usize].name.clone(),
            TypeRefKind::Fn {
                param,
                once,
                row,
                ret,
            } => {
                let param_text = self.ty_operand(types, *param);
                let row = match self.row(types, row) {
                    Some(row) => format!("{row} "),
                    None => String::new(),
                };
                let once = if *once { "once " } else { "" };
                format!("{once}{param_text} -> {row}{}", self.ty(types, *ret))
            }
        }
    }

    /// 書いた row。省略した row は `None` である。
    fn row(&self, types: &la_arena::Arena<TypeRef>, row: &RowRef) -> Option<String> {
        let effect_names = |labels: &WrittenLabels| -> Vec<String> {
            labels
                .iter(self.program)
                .map(|(effect, args)| {
                    let mut text = NamesView::canonical(&self.program.names)
                        .effect(effect)
                        .to_string();
                    for &arg in args {
                        write!(text, " {}", self.ty_atom(types, arg)).unwrap();
                    }
                    text
                })
                .collect()
        };
        Some(match row {
            RowRef::Omitted => return None,
            RowRef::Closed { labels, .. } => format!("<{}>", effect_names(labels).join(", ")),
            RowRef::Open { labels, tail, .. } => {
                let tail = &self.generics.row_vars()[*tail].name;
                if labels.effects.is_empty() {
                    format!("<{tail}>")
                } else {
                    format!("<{} | {tail}>", effect_names(labels).join(", "))
                }
            }
            RowRef::Error => "<error>".to_string(),
        })
    }
}

/// 文字のリテラルの書き方。`show` の escape と同じ規則で、リテラルとして読み戻せる形にする。
fn char_literal(c: char) -> String {
    match c {
        '\'' => r"'\''".to_string(),
        '\\' => r"'\\'".to_string(),
        '\n' => r"'\n'".to_string(),
        '\t' => r"'\t'".to_string(),
        '\r' => r"'\r'".to_string(),
        '\0' => r"'\0'".to_string(),
        '\u{1}'..='\u{1f}' | '\u{7f}' => format!("'\\u{{{:x}}}'", u32::from(c)),
        _ => format!("'{c}'"),
    }
}

/// 宣言、作る式、パターンに共通のレコードの形。フィールドがなければ `A {}` と書く。
fn record(name: &str, fields: Vec<String>) -> String {
    if fields.is_empty() {
        format!("{name} {{}}")
    } else {
        format!("{name} {{ {} }}", fields.join(", "))
    }
}

fn local_name(body: &Body, local: LocalId) -> String {
    format!(
        "{}#{}",
        body.locals[local].name,
        u32::from(local.into_raw())
    )
}

/// `var` の変数は局所変数と見分けられるよう番号の前に `v` を付ける。
fn var_name(body: &Body, var: VarId) -> String {
    format!("{}#v{}", body.vars[var].name, u32::from(var.into_raw()))
}
