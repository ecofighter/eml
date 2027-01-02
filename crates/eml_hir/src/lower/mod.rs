mod class;
mod data;
mod effect;
mod expr;
mod handler;
mod instance;
mod numbering;
mod ops;
mod record;
mod regions;
mod section;
mod types;

pub use types::{visit_row_type_vars, visit_type_vars};

use eml_diagnostics::{Diagnostic, ErrorCode, FileId, Label, TextEdit, TextRange, TextSize};
use eml_extern::{CLibrary, CLink, CSymbolError, Extern, Os};
use eml_syntax::{AstPtr, SyntaxNode, SyntaxToken, ast};
use la_arena::{Arena, ArenaMap, Idx, RawIdx};
use rustc_hash::FxHashMap;

use crate::codes;
use crate::def_map::{
    DefMap, NameRef, Resolved, Resolver, abstract_member, item_id, module_id, not_in_module,
    private_name,
};
use crate::hir::*;
use crate::item_tree::{FunctionItem, InputItemKind, ItemTree, LinkDecl, SignatureItem};
use crate::load::LoadedModule;
use crate::program::{ItemId, Items, Module, ModuleId, ModuleOrigin, Program, TypeItem};
use class::ContextScope;
use expr::BodyLowering;
use types::{TypeLowering, Vars};

/// 名前の表にない本体 (既定のメソッドと instance のメソッド、置かなかった instance のメンバー) の、後で変換するもの。
struct PendingBody {
    owner: BodyOwner,
    equations: Vec<(AstPtr<ast::Equation>, TextRange)>,
}

enum BodyOwner {
    Function {
        id: FunctionId,
        /// 本体の注釈で引ける、シグネチャの先頭の型変数の数。`None` はすべてである。instance のメソッドの
        /// シグネチャのメソッド自身の型変数はクラスが決めるので、名前で書けない
        /// (docs/spec/declarations.md の「`instance`」)。
        annotation_vars: Option<usize>,
    },
    /// 置かなかった instance のメンバーと、クラスにないメソッド (E1037)。置かない instance は、クラスか頭の型を
    /// 解決できないもの、頭がないか誤ったもの (E1039、E1015、E1043)、orphan (E1034)、重複 (E1035) である。名前の誤りを
    /// 報告するためだけに変換し、本体は捨てる。関数を置かないので、型検査や translate からは見えない。`vars` は本体の注釈で
    /// 引ける型変数である。
    Discarded { vars: Vec<String> },
}

/// 全モジュールの item と本体を変換する。名前は `def_map` で引き、item はその局所の番号の順にアリーナへ置く
/// (docs/implementation/architecture.md の「`eml_hir` の内部」)。
pub fn lower(def_map: &DefMap, modules: &[LoadedModule]) -> (Program, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    let mut arena = Arena::new();
    for (index, loaded) in modules.iter().enumerate() {
        let module = module_id(index);
        let id = arena.alloc(Module::new(
            loaded.tree.file,
            def_map.module_name(module),
            def_map.origin(module),
            loaded.path.clone(),
        ));
        debug_assert_eq!(id, module);
    }
    // `ItemTree` のポインタは、モジュールごとに1回だけ作った根から解決する
    let roots: Vec<SyntaxNode> = modules.iter().map(|loaded| loaded.parse.syntax()).collect();
    let mut pending: Vec<Vec<PendingBody>> = modules.iter().map(|_| Vec::new()).collect();
    for (index, loaded) in modules.iter().enumerate() {
        let module = module_id(index);
        ItemLowering::new(
            def_map,
            module,
            &loaded.tree,
            &roots[index],
            &mut diagnostics,
        )
        .lower_items(&loaded.tree, &mut arena[module].items, &mut pending[index]);
    }
    class::check_superclass_cycles(def_map, &mut arena, &mut diagnostics);
    // クラスは別のモジュールにありうるので、すべてのモジュールの item を置いてから instance を変換する
    let mut instance_index = FxHashMap::default();
    for (index, loaded) in modules.iter().enumerate() {
        let module = module_id(index);
        let mut lowering = ItemLowering::new(
            def_map,
            module,
            &loaded.tree,
            &roots[index],
            &mut diagnostics,
        );
        lowering.lower_instances(
            &loaded.tree,
            &mut arena,
            &mut instance_index,
            &mut pending[index],
        );
        lowering.derive_instances(&loaded.tree, &mut arena, &mut instance_index);
    }
    let lang = def_map.lang();
    for (index, loaded) in modules.iter().enumerate() {
        let module = module_id(index);
        let bodies = lower_bodies(
            def_map,
            module,
            &loaded.tree,
            &roots[index],
            &pending[index],
            &mut arena,
            &mut diagnostics,
        );
        arena[module].bodies = bodies;
    }
    regions::check(def_map, &mut arena, &mut diagnostics);
    // `var` の合成のエフェクトは本体を下ろすときに置くので、DefMap の表示名の表にはない
    let mut names = def_map.display_names().clone();
    for (module, data) in arena.iter() {
        for (local, effect) in data.items.effects.iter() {
            if let EffectKind::Var { function, var } = effect.kind {
                let name = &data.bodies[function.local].vars[var].name;
                names.insert_effect(ItemId::new(module, local), format!("var {name}"));
            }
        }
    }
    (
        Program {
            modules: arena,
            prelude: def_map.prelude(),
            std_prelude: def_map.std_prelude(),
            entry: def_map.entry(),
            lang,
            externs: def_map.externs().clone(),
            names,
            instance_index,
        },
        diagnostics,
    )
}

/// 1つのモジュールの item を変換する文脈。宣言の変換は、どれもこのモジュールのスコープで名前を引き、このファイルの
/// 診断を足す。
struct ItemLowering<'a> {
    file: FileId,
    module: ModuleId,
    /// `ItemTree` のポインタを解決する、このモジュールの構文木の根。
    root: &'a SyntaxNode,
    def_map: &'a DefMap,
    resolver: Resolver<'a>,
    diagnostics: &'a mut Vec<Diagnostic>,
}

impl<'a> ItemLowering<'a> {
    fn new(
        def_map: &'a DefMap,
        module: ModuleId,
        tree: &ItemTree,
        root: &'a SyntaxNode,
        diagnostics: &'a mut Vec<Diagnostic>,
    ) -> ItemLowering<'a> {
        ItemLowering {
            file: tree.file,
            module,
            root,
            def_map,
            resolver: def_map.resolver(module),
            diagnostics,
        }
    }

    /// item を `DefMap` と同じ局所の番号の順に置く。`ItemTree` の順である。既定のメソッドの関数は、`ItemTree` の
    /// 関数の後ろに置く。
    fn lower_items(&mut self, tree: &ItemTree, items: &mut Items, pending: &mut Vec<PendingBody>) {
        // 項目の番号はソースの順である(docs/spec/modules.mdの「標準ライブラリ」)
        if cfg!(debug_assertions) {
            let in_source_order = |starts: Vec<TextSize>| starts.is_sorted_by(|a, b| a < b);
            assert!(in_source_order(
                tree.functions
                    .iter()
                    .map(|f| f.first_range.start())
                    .collect()
            ));
            assert!(in_source_order(
                tree.data.iter().map(|d| d.name_range.start()).collect()
            ));
            assert!(in_source_order(
                tree.effects.iter().map(|e| e.name_range.start()).collect()
            ));
        }
        self.declare_data(&tree.data, &mut items.types);
        self.declare_effects(&tree.effects, &mut items.effects);
        self.lower_operations(&tree.effects, items);
        self.lower_constructors(&tree.data, &mut items.types, &mut items.constructors);
        self.lower_functions(&tree.functions, &mut items.functions, &mut items.c_decls);
        items.links = tree
            .links
            .iter()
            .filter_map(|link| self.link(link))
            .collect();
        // `input$N` は `ItemTree` の関数の直後に置く。入力のモジュールはクラスを持たないので、既定のメソッドとは並ばない
        self.lower_input(tree, items);
        self.lower_classes(&tree.classes, items, pending);
    }

    /// REPL の `let` の束縛か式の入力を実行する関数 `input$N` と、`let` の束縛を置く。問い合わせも同じ形の関数にする。
    fn lower_input(&mut self, tree: &ItemTree, items: &mut Items) {
        let Some(input) = &tree.input else {
            return;
        };
        let number = self
            .def_map
            .origin(self.module)
            .session()
            .expect("an input is a session module");
        let binding = self.def_map.binding(self.module);
        let kind = match (binding, &input.kind) {
            (Some((binding, _)), _) => InputKind::Let(binding),
            (None, InputItemKind::Query(_)) => InputKind::Query,
            (None, _) => InputKind::Expr,
        };
        let function = ItemId::new(
            self.module,
            items.functions.alloc(Function {
                name: format!("input${number}"),
                name_range: input.range,
                signature_name_range: None,
                equation_ranges: Vec::new(),
                signature: None,
                kind: FunctionKind::Input(kind),
            }),
        );
        debug_assert_eq!(Some(function), self.def_map.input_function(self.module));
        if let (
            Some((binding, root)),
            InputItemKind::Let {
                name: Some((name, range)),
                ..
            },
        ) = (binding, &input.kind)
        {
            let id = ItemId::new(
                self.module,
                items.bindings.alloc(Binding {
                    name: name.clone(),
                    name_range: *range,
                    root,
                    input: function,
                }),
            );
            debug_assert_eq!(id, binding);
        }
    }

    fn lower_functions(
        &mut self,
        items: &[FunctionItem],
        functions: &mut Arena<Function>,
        c_decls: &mut Arena<CDecl>,
    ) {
        for (k, function) in items.iter().enumerate() {
            let FunctionItem {
                name,
                first_range,
                public,
                signature,
                equations,
            } = function;
            let kind = match signature {
                Some(signature) if signature.abi.is_some() => {
                    let decl = self.c_decl(name, signature);
                    FunctionKind::C(ItemId::new(self.module, c_decls.alloc(decl)))
                }
                Some(signature) => match signature.extern_keyword {
                    None => FunctionKind::Defined,
                    Some(keyword) => {
                        FunctionKind::Extern(self.extern_row(keyword, name, Extern::from_name))
                    }
                },
                None => FunctionKind::Defined,
            };
            // extern のシグネチャに続く等式は読み捨てる。ABI のない extern は E1033 のほかに診断を重ねないためで、
            // Cの関数は本体を持てないことを最初の等式にE1059で知らせる (docs/spec/unsafe.mdの「`extern "C"`」)
            if let (FunctionKind::C(_), Some((_, range))) = (kind, equations.first()) {
                self.diagnostics.push(Diagnostic::error(
                    codes::INVALID_EXTERN_C,
                    format!("`{name}` is an `extern \"C\"` function and cannot have equations"),
                    Label::new(self.file, *range, "an `extern \"C\"` function has no body"),
                ));
            }
            let equations = if kind.has_equations() {
                equations.as_slice()
            } else {
                &[]
            };
            if let (Some(signature), None, FunctionKind::Defined) =
                (signature, equations.first(), kind)
            {
                self.diagnostics.push(Diagnostic::error(
                    codes::MISSING_EQUATION,
                    format!("`{name}` has a signature but no equation"),
                    Label::new(
                        self.file,
                        signature.name_range,
                        format!("add an equation for `{name}` after this signature"),
                    ),
                ));
            }
            let signature_name_range = signature.as_ref().map(|signature| signature.name_range);
            let signature = signature.as_ref().map(|signature| {
                let node = signature.ptr.to_node(self.root);
                let range = node.ty().map_or(node.range(), |ty| ty.range());
                let mut types = Arena::new();
                let mut generics = Generics::default();
                let public_item = public.then_some(name.as_str());
                let ty = TypeLowering {
                    file: self.file,
                    types: &mut types,
                    generics: &mut generics,
                    items: self.resolver,
                    vars: Vars::Define,
                    public_item,
                    c_widths: match kind {
                        FunctionKind::C(id) => Some(&mut c_decls[id.local].widths),
                        _ => None,
                    },
                    diagnostics: &mut *self.diagnostics,
                }
                .lower(node.ty(), range);
                types::reject_once_declaration(
                    self.file,
                    &mut types,
                    ty,
                    name,
                    &mut *self.diagnostics,
                );
                // 型を先に変換する。`Vars::Define` は型に現れる型変数だけを表に入れるので、文脈の型変数が型に
                // 現れるかを表で判定できる
                let scope = match kind {
                    FunctionKind::Extern(_) | FunctionKind::C(_) => {
                        ContextScope::Forbidden("an extern declaration")
                    }
                    _ => ContextScope::Function {
                        type_error: types::has_error(&types),
                    },
                };
                let constraints = self.lower_context(node.context(), &generics, scope, public_item);
                Signature {
                    ty,
                    range,
                    types,
                    generics,
                    constraints,
                }
            });
            let id = ItemId::new(
                self.module,
                functions.alloc(Function {
                    name: name.clone(),
                    name_range: equations.first().map_or(*first_range, |(_, range)| *range),
                    signature_name_range,
                    equation_ranges: equations.iter().map(|(_, range)| *range).collect(),
                    signature,
                    kind,
                }),
            );
            debug_assert_eq!(id, item_id(self.module, k));
        }
    }

    /// `extern "C"` のシグネチャの記号と属性。幅はシグネチャの型を変換するときに足す。
    fn c_decl(&mut self, name: &str, signature: &SignatureItem) -> CDecl {
        if let Some(abi) = &signature.abi {
            self.check_abi(abi);
        }
        let attrs = &signature.c_attrs;
        // 書いた記号が誤りなら、書かなかったものとして読み、名前の記号は確かめない。誤りを1つの宣言に重ねないためである
        let symbol = match attrs.symbol.as_ref() {
            Some(written) => self.c_name(Some(written)),
            None => {
                self.check_c_symbol(name, signature.name_range);
                None
            }
        }
        .unwrap_or_else(|| name.to_string());
        CDecl {
            symbol,
            pure: attrs.pure,
            blocking: attrs.blocking,
            widths: Vec::new(),
        }
    }

    /// `C`でないABIはE1059にする。宣言はCとして読み、型の検査を続ける (docs/spec/unsafe.mdの
    /// 「`extern "C"`」)。
    fn check_abi(&mut self, (abi, range): &(String, TextRange)) {
        if abi != "C" {
            self.diagnostics.push(
                Diagnostic::error(
                    codes::INVALID_EXTERN_C,
                    format!("the ABI `{abi}` is not supported"),
                    Label::new(self.file, *range, "only `\"C\"` is supported"),
                )
                .with_help("write `extern \"C\"`"),
            );
        }
    }

    /// `symbol`と`drop`のCの名前。空の名前はE1059に、Cの記号の規則に反する名前はE1061にして、書かなかったものとして
    /// 扱う (docs/spec/unsafe.mdの「Cの名前の規則」)。
    fn c_name(&mut self, written: Option<&(String, TextRange)>) -> Option<String> {
        let (name, range) = written?;
        if name.is_empty() {
            self.diagnostics.push(Diagnostic::error(
                codes::INVALID_EXTERN_C,
                "a C name cannot be empty",
                Label::new(self.file, *range, "write the name of a C symbol"),
            ));
            return None;
        }
        self.check_c_symbol(name, *range).then(|| name.clone())
    }

    /// Cの記号`symbol`が`eml_extern::c_symbol`の規則を守るか。守らなければ、`range`にE1061を出して`false`を返す。
    fn check_c_symbol(&mut self, symbol: &str, range: TextRange) -> bool {
        let (message, label, help) = match eml_extern::c_symbol(symbol) {
            Ok(()) => return true,
            Err(CSymbolError::Reserved) if eml_extern::internal_c_symbol(symbol) => (
                format!("the C name `{symbol}` is reserved for the eml runtime"),
                "a reserved C name",
                "the internal names of the toolchain and of the code the runtime library bundles are reserved",
            ),
            Err(CSymbolError::Reserved) => (
                format!("the C name `{symbol}` is reserved for the eml runtime"),
                "a reserved C name",
                "`main` and the names starting with `eml_`, `eml$`, `rust_eh_` or `__rust_` are reserved",
            ),
            Err(CSymbolError::Malformed) => (
                format!("`{symbol}` is not a C symbol name"),
                "not a C symbol name",
                "a C name uses only `A-Za-z0-9_$.` and does not start with a digit",
            ),
        };
        self.diagnostics.push(
            Diagnostic::error(
                codes::INVALID_C_SYMBOL,
                message,
                Label::new(self.file, range, label),
            )
            .with_help(help),
        );
        false
    }

    /// 知らない OS、`macos` でない `framework`、空のライブラリの名前は E1060 にして、その item を捨てる。
    fn link(&mut self, link: &LinkDecl) -> Option<CLink> {
        let (os_name, os_range) = &link.os;
        let os = match os_name.as_str() {
            "linux" => Os::Linux,
            "macos" => Os::Macos,
            "windows" => Os::Windows,
            _ => {
                self.diagnostics.push(
                    Diagnostic::error(
                        codes::INVALID_LINK,
                        format!("`{os_name}` is not an operating system"),
                        Label::new(self.file, *os_range, "unknown operating system"),
                    )
                    .with_help("write `linux`, `macos` or `windows`"),
                );
                return None;
            }
        };
        let (name, name_range) = &link.library;
        let library = match link.framework {
            None => CLibrary::Named(name.clone()),
            Some(_) if os == Os::Macos => CLibrary::Framework(name.clone()),
            Some(range) => {
                self.diagnostics.push(Diagnostic::error(
                    codes::INVALID_LINK,
                    "`framework` is only for `macos`",
                    Label::new(self.file, range, "frameworks exist only on macOS"),
                ));
                return None;
            }
        };
        if name.is_empty() {
            self.diagnostics.push(Diagnostic::error(
                codes::INVALID_LINK,
                "a library name cannot be empty",
                Label::new(self.file, *name_range, "write a library or a framework"),
            ));
            return None;
        }
        Some(CLink { os, library })
    }

    /// externの宣言が指す表の行。標準ライブラリでは正式な名前 (`core.Prelude.++`) で表を引き、ない名前は標準ライブラリの誤りなので
    /// panicする。ユーザーのモジュールではE1033を出して`None`にする。宣言はexternとして読むので、E1005やE1025は
    /// 重ねない。
    fn extern_row<T>(
        &mut self,
        keyword: TextRange,
        name: &str,
        from_name: impl Fn(&str) -> Option<T>,
    ) -> Option<T> {
        match self.def_map.origin(self.module) {
            ModuleOrigin::Builtin(_) => {
                let canonical = format!("{}.{name}", self.def_map.module_name(self.module));
                let row = from_name(&canonical)
                    .unwrap_or_else(|| panic!("`{canonical}` is not in the extern table"));
                Some(row)
            }
            ModuleOrigin::Package(_) | ModuleOrigin::Session(_) => {
                self.diagnostics
                    .push(extern_outside_std(self.file, keyword));
                None
            }
        }
    }
}

/// 本体は、すべてのモジュールの item を置いてから変換する。後ろで定義した関数も、ほかのモジュールの item も引けるように
/// するため。`ItemTree` の関数の後に、クラスと instance の段が足した本体を変換する。
fn lower_bodies(
    def_map: &DefMap,
    module: ModuleId,
    tree: &ItemTree,
    root: &SyntaxNode,
    pending: &[PendingBody],
    modules: &mut Arena<Module>,
    diagnostics: &mut Vec<Diagnostic>,
) -> ArenaMap<Idx<Function>, Body> {
    let mut bodies = ArenaMap::default();
    let mut var_sites = 0;
    let lower = |modules: &mut Arena<Module>,
                 diagnostics: &mut Vec<Diagnostic>,
                 generics: &mut Generics,
                 equations: &[(AstPtr<ast::Equation>, TextRange)]| {
        let equations: Vec<(ast::Equation, TextRange)> = equations
            .iter()
            .map(|(ptr, range)| (ptr.to_node(root), *range))
            .collect();
        let first_var_effect = next_effect(modules, module);
        BodyLowering::new(
            tree.file,
            def_map.resolver(module),
            modules,
            def_map.lang(),
            generics,
            diagnostics,
            first_var_effect,
        )
        .lower_equations(&equations)
    };
    let functions = tree
        .functions
        .iter()
        .enumerate()
        .map(|(k, function)| (item_id(module, k), function.equations.as_slice(), None));
    let pending_functions = pending.iter().filter_map(|body| match body.owner {
        BodyOwner::Function {
            id,
            annotation_vars,
        } => Some((id, body.equations.as_slice(), annotation_vars)),
        BodyOwner::Discarded { .. } => None,
    });
    for (id, equations, annotation_vars) in functions.chain(pending_functions) {
        if equations.is_empty()
            || !modules[module].items.functions[id.local]
                .kind
                .has_equations()
        {
            continue;
        }
        // シグネチャの型変数の表は関数のアリーナの中にあり、本体の変換はほかの item を同じアリーナから読む。
        // そのため、変換の間だけ表を取り出す。シグネチャがなければ、本体の注釈は型変数を引けない
        // (docs/spec/types.md の「推論」)
        let mut generics = modules[module].items.functions[id.local]
            .signature
            .as_mut()
            .map(|signature| std::mem::take(&mut signature.generics))
            .unwrap_or_default();
        // 先頭の n 個だけを見せる。番号は元の表と同じになる
        let hidden = annotation_vars.map(|n| {
            let mut visible = Generics::default();
            for (_, var) in generics.type_vars().iter().take(n) {
                visible.add_type_var(var.clone());
            }
            std::mem::replace(&mut generics, visible)
        });
        let body = lower(modules, diagnostics, &mut generics, equations);
        if let Some(signature) = &mut modules[module].items.functions[id.local].signature {
            signature.generics = hidden.unwrap_or(generics);
        }
        declare_var_effects(modules, id, &body, &mut var_sites);
        bodies.insert(id.local, body);
    }
    if let (Some(input), Some(id)) = (&tree.input, def_map.input_function(module)) {
        let (expr, ty) = match &input.kind {
            InputItemKind::Expr(ptr) | InputItemKind::Query(ptr) => (Some(ptr.to_node(root)), None),
            InputItemKind::Let { ptr, .. } => {
                let stmt = ptr.to_node(root);
                (stmt.body(), stmt.ty())
            }
        };
        let mut generics = Generics::default();
        let first_var_effect = next_effect(modules, module);
        let body = BodyLowering::new(
            tree.file,
            def_map.resolver(module),
            modules,
            def_map.lang(),
            &mut generics,
            diagnostics,
            first_var_effect,
        )
        .lower_input(expr, ty, input.range);
        declare_var_effects(modules, id, &body, &mut var_sites);
        bodies.insert(id.local, body);
    }
    for body in pending {
        if let BodyOwner::Discarded { vars } = &body.owner
            && !body.equations.is_empty()
        {
            let mut generics = Generics::default();
            for name in vars {
                generics.add_type_var(TypeVarDecl { name: name.clone() });
            }
            lower(modules, diagnostics, &mut generics, &body.equations);
        }
    }
    bodies
}

/// モジュールに次に置くエフェクトの番号。
fn next_effect(modules: &Arena<Module>, module: ModuleId) -> EffectId {
    let next = u32::try_from(modules[module].items.effects.len()).expect("fewer than 2^32 effects");
    ItemId::new(module, Idx::from_raw(RawIdx::from_u32(next)))
}

/// 本体の `var` の地点ごとに、合成のエフェクトを置く。`k` はモジュールの中の地点の番号で、本体を下ろした順に数える。
/// 捨てる本体の地点は置かない。どこからも参照されないためである (docs/spec/expressions.md の「`var`」)。
fn declare_var_effects(
    modules: &mut Arena<Module>,
    function: FunctionId,
    body: &Body,
    sites: &mut usize,
) {
    for (var, data) in body.vars.iter() {
        let local = modules[function.module].items.effects.alloc(EffectDef {
            name: format!("var${sites}${}", data.name),
            generics: Generics::default(),
            region_params: Vec::new(),
            operations: Vec::new(),
            kind: EffectKind::Var { function, var },
            abstract_ops: false,
        });
        debug_assert_eq!(ItemId::new(function.module, local), data.effect);
        *sites += 1;
    }
}

/// E1033。`extern` を外すと E1005 や E1025 になるので、自動の修正にはせず help で示すだけにする。
fn extern_outside_std(file: FileId, keyword: TextRange) -> Diagnostic {
    Diagnostic::error(
        codes::EXTERN_OUTSIDE_STD,
        "`extern` is only allowed in the standard library",
        Label::new(file, keyword, "user modules cannot declare externs"),
    )
    .with_help("remove `extern` and define the declaration in eml")
}

/// 名前の経路の読み方 (docs/spec/modules.md の「名前の解決」)。
pub(super) enum PathName {
    Plain(SyntaxToken),
    /// `Csv.parse`。修飾子は最後より前のセグメントを `.` でつないだもので、2つ以上のセグメントなら E1031 になる。
    Qualified {
        qualifier: String,
        qualifier_range: TextRange,
        name: SyntaxToken,
    },
    /// パーサが報告済み。
    Missing,
}

pub(super) fn path_name(path: Option<ast::Path>) -> PathName {
    let Some(path) = path else {
        return PathName::Missing;
    };
    let segments: Vec<SyntaxToken> = path.segments().map(|segment| segment.token()).collect();
    match segments.as_slice() {
        [] => PathName::Missing,
        [name] => PathName::Plain(name.clone()),
        [qualifier @ .., name] => PathName::Qualified {
            qualifier: qualifier
                .iter()
                .map(|segment| segment.text())
                .collect::<Vec<_>>()
                .join("."),
            qualifier_range: qualifier[0]
                .text_range()
                .cover(qualifier[qualifier.len() - 1].text_range()),
            name: name.clone(),
        },
    }
}

impl PathName {
    /// 最後のセグメント。
    pub(super) fn token(&self) -> Option<&SyntaxToken> {
        match self {
            PathName::Plain(name) | PathName::Qualified { name, .. } => Some(name),
            PathName::Missing => None,
        }
    }

    /// `range` は、修飾子を含む名前の全体の位置である。
    pub(super) fn at(&self, range: TextRange) -> Option<NameUse<'_>> {
        match self {
            PathName::Plain(name) => Some(NameUse::plain(name.text(), range)),
            PathName::Qualified {
                qualifier,
                qualifier_range,
                name,
            } => Some(NameUse {
                name: NameRef::Qualified {
                    qualifier,
                    name: name.text(),
                },
                range,
                qualifier_range: Some(*qualifier_range),
            }),
            PathName::Missing => None,
        }
    }
}

/// 名前の種類。引けなかったときの診断の番号と文言を決める。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NameKind {
    Value,
    Constructor,
    Operator,
    Operation,
    Type,
    Effect,
    Class,
}

impl NameKind {
    fn code(self) -> ErrorCode {
        match self {
            NameKind::Type | NameKind::Effect | NameKind::Class => codes::UNDEFINED_TYPE,
            NameKind::Value | NameKind::Constructor | NameKind::Operator | NameKind::Operation => {
                codes::UNDEFINED_NAME
            }
        }
    }

    fn noun(self) -> &'static str {
        match self {
            NameKind::Value => "value",
            NameKind::Constructor => "constructor",
            NameKind::Operator => "operator",
            NameKind::Operation => "effect operation",
            NameKind::Type => "type",
            NameKind::Effect => "effect",
            NameKind::Class => "class",
        }
    }

    fn label(self) -> &'static str {
        match self {
            NameKind::Operation => "not an operation of any effect",
            _ => "not found in this scope",
        }
    }
}

/// 名前を使った位置。
pub(super) struct NameUse<'a> {
    pub name: NameRef<'a>,
    /// 修飾子を含む名前の全体。E1001、E1002、E1028、E1029 が指す。
    pub range: TextRange,
    /// 修飾子の位置。修飾した名前だけが持ち、E1031 が指す。
    pub qualifier_range: Option<TextRange>,
}

impl<'a> NameUse<'a> {
    pub(super) fn plain(name: &'a str, range: TextRange) -> NameUse<'a> {
        NameUse {
            name: NameRef::Plain(name),
            range,
            qualifier_range: None,
        }
    }

    /// 修飾子を除いた名前。
    pub(super) fn last(&self) -> &'a str {
        match self.name {
            NameRef::Plain(name) | NameRef::Qualified { name, .. } => name,
        }
    }

    /// 書いたままの名前 (`Csv.parse`)。
    pub(super) fn written(&self) -> String {
        match self.name {
            NameRef::Plain(name) => name.to_string(),
            NameRef::Qualified { qualifier, name } => format!("{qualifier}.{name}"),
        }
    }
}

/// 名前が見つからない (E1001、E1002)。修飾した名前には、修飾子のモジュールを書く (docs/spec/modules.md の「名前の解決」)。
pub(super) fn not_found(
    items: &Resolver<'_>,
    file: FileId,
    kind: NameKind,
    at: &NameUse<'_>,
) -> Diagnostic {
    match at.name {
        NameRef::Plain(name) => {
            let diagnostic = Diagnostic::error(
                kind.code(),
                format!("cannot find {} `{name}`", kind.noun()),
                Label::new(file, at.range, kind.label()),
            );
            let qualified = items.qualified_spelling(name, |name| match kind {
                NameKind::Value => matches!(items.value(name), Resolved::Found(_)),
                NameKind::Constructor => matches!(items.constructor(name), Resolved::Found(_)),
                NameKind::Operation => matches!(items.operation(name), Resolved::Found(_)),
                NameKind::Class => matches!(items.class(name), Resolved::Found(_)),
                NameKind::Type => {
                    matches!(items.type_item(name), Resolved::Found(TypeItem::Type(_)))
                }
                NameKind::Effect => {
                    matches!(items.type_item(name), Resolved::Found(TypeItem::Effect(_)))
                }
                // 修飾した演算子は、中置の位置にそのまま書けない
                NameKind::Operator => false,
            });
            match qualified {
                Some(written) => diagnostic.with_help(format!(
                    "the import only gives it a qualified name; write `{written}`"
                )),
                None => diagnostic,
            }
        }
        NameRef::Qualified { qualifier, name } => not_in_module(
            kind.code(),
            file,
            at.range,
            kind.noun(),
            name,
            &items.qualifier_modules(qualifier),
        ),
    }
}

/// 名前を引けなかった結果の診断。`Silent` は、重複した宣言の部品 (E1003 で報告済み) か、壊れた import や並びで報告した
/// 名前なので、診断を出さない (docs/implementation/architecture.md の「名前解決の回復」)。
pub(super) fn unresolved<T>(
    items: &Resolver<'_>,
    file: FileId,
    kind: NameKind,
    at: &NameUse<'_>,
    result: Resolved<T>,
) -> Option<Diagnostic> {
    match result {
        Resolved::Found(_) | Resolved::Silent(_) => None,
        Resolved::NotFound => Some(not_found(items, file, kind, at)),
        Resolved::Ambiguous(imports) => Some(ambiguous(file, at, &imports)),
        Resolved::Private(definition_file, definition) => Some(private_name(
            file,
            at.range,
            at.last(),
            (definition_file, definition),
        )),
        Resolved::Abstract(hidden) => Some(abstract_member(file, at.range, at.last(), &hidden)),
        Resolved::UnknownQualifier => match at.name {
            NameRef::Qualified { qualifier, name } => Some(unknown_qualifier(
                items,
                file,
                qualifier,
                name,
                at.qualifier_range.unwrap_or(at.range),
            )),
            // 修飾しない名前は修飾子の誤りにならない
            NameRef::Plain(_) => None,
        },
    }
}

/// E1031。修飾子は1つのセグメントなので、パス全体を書いた`Report.Csv.parse`もここに来る。そのモジュールを別名で
/// importしていれば、使える修飾子をhelpで示す。importのない標準ライブラリのモジュールなら、足すimportをhelpとfixで
/// 示す。モジュールはこのモジュールでの綴りで書く (docs/spec/modules.mdの「名前の解決」)。
fn unknown_qualifier(
    items: &Resolver<'_>,
    file: FileId,
    qualifier: &str,
    name: &str,
    range: TextRange,
) -> Diagnostic {
    let diagnostic = Diagnostic::error(
        codes::UNKNOWN_QUALIFIER,
        format!("unknown module qualifier `{qualifier}`"),
        Label::new(file, range, "no import gives this qualifier"),
    );
    if let Some((module, usable)) = items.alias_of(qualifier) {
        return diagnostic.with_help(format!(
            "the import of `{module}` gives the qualifier `{usable}`; write `{usable}.{name}`"
        ));
    }
    let Some(builtin) = items.builtin_module_of(qualifier) else {
        return diagnostic;
    };
    let module = format!("{}.{qualifier}", builtin.name());
    let module = items
        .place()
        .spell(&module, Some(qualifier), ModuleOrigin::Builtin(builtin));
    let Some(at) = items.import_at() else {
        // 式、`let`、`:type` の入力は import を書けないので、先に import を入力してもらう
        return diagnostic.with_help(format!("enter `import {module}` as an input first"));
    };
    let edit = TextEdit {
        file,
        range: TextRange::empty(at),
        replacement: format!("import {module}\n"),
    };
    diagnostic
        .with_help(format!(
            "add `import {module}` to use the standard module `{module}`"
        ))
        .with_fix(format!("add `import {module}`"), vec![edit])
}

/// E1028。secondary は、別々の定義をそれぞれ持ち込んだ import である (docs/spec/modules.md の「名前の解決」)。
/// セッションでは前の入力の import を指しうるので、import はファイルと組で受け取る。
pub(super) fn ambiguous(
    file: FileId,
    at: &NameUse<'_>,
    imports: &[(FileId, TextRange)],
) -> Diagnostic {
    let diagnostic = Diagnostic::error(
        codes::AMBIGUOUS_NAME,
        format!("`{}` is ambiguous", at.written()),
        Label::new(
            file,
            at.range,
            "this name refers to more than one definition",
        ),
    );
    imports
        .iter()
        .fold(diagnostic, |diagnostic, &(import_file, import)| {
            diagnostic.with_secondary(Label::new(
                import_file,
                import,
                "one of the definitions is imported here",
            ))
        })
}
