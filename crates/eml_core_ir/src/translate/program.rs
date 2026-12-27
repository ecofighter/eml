//! 変換の途中で関数を足していく表と、extern の関数、操作、コンストラクタ、継続を包む関数、エントリの関数、エフェクトの表。

use eml_extern::{
    CFnId, CFunction, CHandleId, CHandleType, CParam, CRet, Extern, ExternRef, ExternType,
    FunctionRow, RuntimeEntry,
};
use eml_hir::{
    ConstructorId, EffectDef, EffectId, EffectKind, FunctionId, FunctionKind, Items, LocalId,
    ModuleId, ModuleOrigin, OpMultiplicity, OperationId, Program as HirProgram, TypeDefId,
    TypeDefKind, TypeRefKind, ValueItem,
};
use eml_types::{
    CArg, CResult, CShape, TypeId, TypeKind, TypeStore, TypedProgram, VarClass, VarType,
};
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::{Call, CoreFn, Rhs, StmtKind, TermKind};
use eml_lir::origins::{At, SourceId};
use eml_lir::{
    Atom, Case, CasePattern, Ctor, ENTRY_PREFIX, EffectInfo, Fields, FnIdx, Layout, LayoutCtor,
    LayoutId, Loc, Mark, Masks, OpRet, OperationInfo, Prim, Repr, Source, StructShape, Structs,
    TUPLE, VarInfo,
};

use crate::builder::FnBuilder;
use crate::scc::components;

use super::Environment;
use super::display::BUDGET;
use super::expr::ExternTarget;
use super::types::{Composite, StructTypes, boxed_repr, split_arrows};

/// 文字列リテラルと表示用のパスの表。同じ文字列には同じ番号を返す。
#[derive(Default)]
pub(super) struct Interner {
    pub(super) values: Vec<String>,
    ids: FxHashMap<String, u32>,
}

impl Interner {
    pub(super) fn intern(&mut self, text: &str) -> u32 {
        if let Some(&id) = self.ids.get(text) {
            return id;
        }
        let id = self.values.len() as u32;
        self.values.push(text.to_string());
        self.ids.insert(text.to_string(), id);
        id
    }
}

/// 文字列を組む命令は translate だけが使うので、ブロックの組み立ての共有の部分には置かない。
impl FnBuilder {
    /// 文字列の定数を新しい変数に束縛する。導出した `Show` と補間が、同じ形で文字列を組むためにここに置く。
    pub(super) fn string(&mut self, strings: &mut Interner, text: &str) -> Atom {
        let id = strings.intern(text);
        self.bind_string(Rhs::ConstString(id))
    }

    /// extern の `++` (`StrConcat`) で2つの文字列をつなぐ。ユーザーが定義した `++` によらない
    /// (docs/spec/core-ir.md の「変換の規則」)。
    pub(super) fn concat(&mut self, left: Atom, right: Atom) -> Atom {
        self.bind_string(Rhs::Extern {
            ext: Extern::StrConcat.into(),
            args: vec![left, right],
        })
    }

    fn bind_string(&mut self, rhs: Rhs) -> Atom {
        Atom::Var(self.bind(
            VarInfo::new("s", ExternType::String.row().repr, Mark::Unr),
            rhs,
        ))
    }
}

/// 配置の表の鍵。タプルの配置は要素の数だけで、環境の配置は名前だけで決まる。
#[derive(Clone, PartialEq, Eq, Hash)]
enum LayoutKey {
    Data(TypeDefId),
    Tuple(usize),
    Environment(String),
}

/// 変換の途中で、ラムダと包む関数などを足していく関数の表。番号を先に取り、中身は変換が終わってから入れる。
pub(super) struct ProgramBuilder {
    pub(super) functions: Vec<Option<CoreFn>>,
    /// エフェクトの番号の表。
    pub(super) effects: EffectIndex,
    arities: Vec<usize>,
    pub(super) strings: Interner,
    /// `Loc.file` が引く表示用のパス (`Program.files`)。
    pub(super) files: Interner,
    /// 出どころのソースの表(`Program.sources`)。ソースは値で1つずつ持つので、同じ関数のinstanceは1つのソースを
    /// 指す(docs/spec/core-ir.mdの「位置」)。
    pub(super) sources: Vec<Source>,
    source_ids: FxHashMap<Source, SourceId>,
    /// IR が名指す data の型とタプルの配置 (`Program.layouts`)。最初に使った順に番号を振る。
    pub(super) layouts: Vec<Layout>,
    layout_ids: FxHashMap<LayoutKey, LayoutId>,
    /// コンストラクタのスキームの型。data の型の配置のフィールドの Repr を決める。
    constructor_types: FxHashMap<ConstructorId, TypeId>,
    /// 型ごとの包む関数 (`$op$`、`$con$`、`$cont$`、`$cont$state`、`$list$reverse`) を名前で引く表。名前は型引数を含むので、同じ名前なら
    /// 同じコードである。
    wrappers: FxHashMap<String, FnIdx>,
    pub(super) struct_types: StructTypes,
    /// IR が名指す構造体の形 (`Program.structs`)。
    pub(super) structs: Structs,
    pub(super) masks: Masks,
    /// 型ごとに決めた Repr。構造体の判定は型をたどるので、同じ型を何度も読む変換のために覚えておく。
    reprs: FxHashMap<TypeId, Repr>,
    /// 型ごとに決めた、instanceの代入をかけた読みの印(`ProgramBuilder::mark`)。
    marks: FxHashMap<TypeId, Mark>,
    /// プログラムが使う C の関数 (`Program.c_functions`) と、それが受けるか返すハンドルの型 (`Program.c_handles`)。
    /// どちらも最初に使った順に番号を振る (docs/spec/core-ir.md の「translate の配置」)。
    pub(super) c_functions: Vec<CFunction>,
    c_function_ids: FxHashMap<FunctionId, CFnId>,
    pub(super) c_handles: Vec<CHandleType>,
    c_handle_ids: FxHashMap<TypeDefId, CHandleId>,
    /// ランタイムか処理系が名前で呼ぶ関数の番号。読み込んだ std にある entry だけを持つ。
    pub(super) runtime: FxHashMap<RuntimeEntry, FnIdx>,
}

impl ProgramBuilder {
    pub(super) fn new(
        hir: &HirProgram,
        typed: &TypedProgram,
        struct_types: StructTypes,
    ) -> ProgramBuilder {
        #[expect(
            clippy::disallowed_methods,
            reason = "IDを鍵にした表に集めるだけで、回る順は結果に届かない"
        )]
        let constructor_types = typed
            .decls
            .iter()
            .filter_map(|(decl, declared)| match decl {
                ValueItem::Constructor(id) => Some((*id, declared.ty)),
                _ => None,
            })
            .collect();
        ProgramBuilder {
            functions: Vec::new(),
            effects: EffectIndex::new(hir),
            arities: Vec::new(),
            strings: Interner::default(),
            files: Interner::default(),
            sources: Vec::new(),
            source_ids: FxHashMap::default(),
            layouts: Vec::new(),
            layout_ids: FxHashMap::default(),
            constructor_types,
            wrappers: FxHashMap::default(),
            struct_types,
            structs: Structs::default(),
            masks: Masks::default(),
            reprs: FxHashMap::default(),
            marks: FxHashMap::default(),
            c_functions: Vec::new(),
            c_function_ids: FxHashMap::default(),
            c_handles: Vec::new(),
            c_handle_ids: FxHashMap::default(),
            runtime: FxHashMap::default(),
        }
    }

    pub(super) fn runtime_target(&self, entry: RuntimeEntry) -> Option<FnIdx> {
        self.runtime.get(&entry).copied()
    }

    /// extern の命令が指す行。C の行は、このプログラムの C の表から引く。
    pub(super) fn row(&self, ext: ExternRef) -> FunctionRow<'_> {
        ext.row(&self.c_functions)
    }

    /// extern の行き先を IR の行にする。C の関数は、最初に使ったときに C の表に入れる。
    pub(super) fn extern_ref(
        &mut self,
        hir: &HirProgram,
        c_shapes: &FxHashMap<FunctionId, CShape>,
        target: ExternTarget,
    ) -> ExternRef {
        match target {
            ExternTarget::Std(ext) => ext.into(),
            ExternTarget::C(function) => ExternRef::C(self.c_function(hir, c_shapes, function)),
        }
    }

    /// C の関数 `function` の C の表の番号。行は型検査が確かめた形 (`c_shapes`) から作る。誤りのないプログラムが
    /// 使う C の関数は、どれも形を持つ。
    fn c_function(
        &mut self,
        hir: &HirProgram,
        c_shapes: &FxHashMap<FunctionId, CShape>,
        function: FunctionId,
    ) -> CFnId {
        if let Some(&id) = self.c_function_ids.get(&function) {
            return id;
        }
        let FunctionKind::C(decl) = hir[function].kind else {
            unreachable!("only a C function has a C row")
        };
        let decl = hir.c_decl(decl);
        let shape = c_shapes
            .get(&function)
            .expect("a C function in a program without errors has a checked shape");
        let mut params = Vec::with_capacity(shape.params.len());
        for &arg in &shape.params {
            params.push(match arg {
                CArg::Int(int) => CParam::Int(int),
                CArg::Float => CParam::Float,
                CArg::UnboxedArray => CParam::UnboxedArray,
                CArg::MutUnboxedArray => CParam::MutUnboxedArray,
                CArg::Text => CParam::Text,
                CArg::Handle(ty) => CParam::Handle(self.c_handle(hir, ty)),
                CArg::NoArg => CParam::NoArg,
            });
        }
        let ret = match shape.ret {
            CResult::Void => CRet::Void,
            CResult::Int(int) => CRet::Int(int),
            CResult::Float => CRet::Float,
            CResult::Handle(ty) => CRet::Handle(self.c_handle(hir, ty)),
        };
        let module = function.module;
        let row = CFunction::new(
            c_name(hir, module, &hir[function].name),
            decl.symbol.clone(),
            hir.links(module).to_vec(),
            decl.pure,
            decl.blocking.is_some(),
            params,
            ret,
        );
        let id = CFnId(self.c_functions.len() as u32);
        self.c_functions.push(row);
        self.c_function_ids.insert(function, id);
        id
    }

    /// `extern "C" data` の型 `ty` の C の表の番号。dtor の記号も、型を宣言したモジュールの `link` から解決する
    /// (docs/spec/native.md の「ライブラリと記号」)。
    fn c_handle(&mut self, hir: &HirProgram, ty: TypeDefId) -> CHandleId {
        if let Some(&id) = self.c_handle_ids.get(&ty) {
            return id;
        }
        let TypeDefKind::CHandle { dtor } = &hir[ty].kind else {
            unreachable!("a C handle is an `extern \"C\" data` type")
        };
        let handle = CHandleType {
            name: c_name(hir, ty.module, &hir[ty].name),
            dtor: dtor.clone(),
            links: hir.links(ty.module).to_vec(),
        };
        let id = CHandleId(self.c_handles.len() as u32);
        self.c_handles.push(handle);
        self.c_handle_ids.insert(ty, id);
        id
    }

    /// 変数のRepr。箱の位置のRepr(`boxed_repr`)に、構造体にする型の判定を加える。構造体の形のフィールドのReprと
    /// 印は、具体化したフィールドの型から決める
    /// (docs/spec/core-ir.mdの「構造体にする型」)。フィールドへの再帰は構造体にする型の中だけで、`StructTypes`は
    /// 深さが`MAX_STRUCT_DEPTH`以下の型だけを構造体にする。
    pub(super) fn repr(&mut self, hir: &HirProgram, types: &TypeStore, ty: TypeId) -> Repr {
        if let Some(&repr) = self.reprs.get(&ty) {
            return repr;
        }
        let repr = match self.struct_types.split(hir, types, ty) {
            Some((composite, fields)) => {
                let fields = fields.to_vec();
                let repr = self.struct_repr(hir, types, composite, &fields);
                // 型から決めた印と、後始末が見る形の述語は同じ葉を見る。食い違えば、資源を持つ値が`unr`になるか、
                // 資源を持たない値が`lin`になる(docs/spec/core-ir.mdの「translate が決める印」)
                debug_assert_eq!(
                    self.mark(hir, types, ty) != Mark::Unr,
                    self.structs.rc_target(repr),
                    "the mark of a struct type disagrees with `rc_target` of its shape",
                );
                repr
            }
            None => boxed_repr(types, ty, hir),
        };
        self.reprs.insert(ty, repr);
        repr
    }

    /// 形が `composite` でフィールドの型が `fields` の値の Repr。型の表に値の型そのものがない所 (導出の生成器) が使う。
    pub(super) fn composite_repr(
        &mut self,
        hir: &HirProgram,
        types: &TypeStore,
        composite: Composite,
        fields: &[TypeId],
    ) -> Repr {
        let candidate = match composite {
            Composite::Tuple(_) => true,
            Composite::Data(id) => self.struct_types.composite_data(hir, id),
        };
        if candidate && self.struct_types.words(hir, types, fields).is_some() {
            return self.struct_repr(hir, types, composite, fields);
        }
        match composite {
            Composite::Tuple(_) => Repr::Obj,
            Composite::Data(id) => super::types::type_def_repr(id, hir),
        }
    }

    /// フィールドのReprを`repr`で求める。その再帰の深さは、構造体にする型の深さの上限`MAX_STRUCT_DEPTH`が抑える。
    fn struct_repr(
        &mut self,
        hir: &HirProgram,
        types: &TypeStore,
        composite: Composite,
        fields: &[TypeId],
    ) -> Repr {
        let layout = match composite {
            Composite::Tuple(arity) => self.tuple_layout(arity),
            Composite::Data(id) => self.data_layout(hir, types, id),
        };
        let fields = fields
            .iter()
            .map(|&field| (self.repr(hir, types, field), self.mark(hir, types, field)))
            .collect();
        Repr::Struct(self.structs.intern(StructShape { layout, fields }))
    }

    /// instanceの代入をかけた型の印(`StructTypes::mark`)。宣言の読み(`StructTypes::declared_mark`)は同じ型でも
    /// 違う印を返しうるので、この覚え書きを読まず、埋めもしない。
    pub(super) fn mark(&mut self, hir: &HirProgram, types: &TypeStore, ty: TypeId) -> Mark {
        if let Some(&mark) = self.marks.get(&ty) {
            return mark;
        }
        let mark = self.struct_types.mark(hir, types, ty);
        self.marks.insert(ty, mark);
        mark
    }

    pub(super) fn tuple_struct(&mut self, layout: LayoutId, fields: Vec<(Repr, Mark)>) -> Repr {
        super::types::tuple_struct(&mut self.structs, layout, fields)
    }

    pub(super) fn var_info(
        &mut self,
        name: &str,
        hir: &HirProgram,
        types: &TypeStore,
        ty: TypeId,
    ) -> VarInfo {
        let mark = self.mark(hir, types, ty);
        VarInfo::new(name, self.repr(hir, types, ty), mark)
    }

    /// 「RC の対象」で後始末を決める所の述語。`unr` でない RC の葉を持つ構造体も含める
    /// (docs/spec/lir.md の「構造体の形」)。
    pub(super) fn rc_target(&self, repr: Repr) -> bool {
        self.structs.rc_target(repr)
    }

    /// 更新を分けるかを決めるときの、参照を数えるRepr。`obj`か`tobj`で、構造体ならそうした葉を持つものである。印は
    /// 見ない。上書きするフィールドは`Unr`なので、`unr`でない葉を問う`rc_target`は構造体のフィールドに当たらない
    /// ためである (docs/spec/core-ir.mdの「変換の規則」)。
    pub(super) fn counted(&self, repr: Repr) -> bool {
        match repr {
            Repr::Struct(id) => self
                .structs
                .leaves(id)
                .iter()
                .any(|&(leaf, _)| leaf.is_value_ref()),
            _ => repr.is_value_ref(),
        }
    }

    /// data の型の配置。フィールドの Repr は、コンストラクタのスキームの、宣言したフィールドの型から決める。
    pub(super) fn data_layout(
        &mut self,
        hir: &HirProgram,
        types: &TypeStore,
        ty: TypeDefId,
    ) -> LayoutId {
        if let Some(&id) = self.layout_ids.get(&LayoutKey::Data(ty)) {
            return id;
        }
        let TypeDefKind::Data { constructors } = &hir[ty].kind else {
            unreachable!("only data types have constructors")
        };
        let constructors = constructors
            .iter()
            .map(|&ctor| {
                let constructor = &hir[ctor];
                let (fields, _) =
                    split_arrows(types, self.constructor_type(ctor), constructor.fields.len());
                LayoutCtor {
                    name: constructor.name.clone(),
                    fields: fields
                        .iter()
                        .map(|&field| self.struct_types.layout_field_repr(hir, types, field))
                        .collect(),
                }
            })
            .collect();
        let name = core_name(hir, ty.module, &hir[ty].name);
        self.add_layout(LayoutKey::Data(ty), name, constructors)
    }

    /// タプルの配置。タプルには宣言がないので、フィールドはどれも `tobj` である。
    pub(super) fn tuple_layout(&mut self, arity: usize) -> LayoutId {
        if let Some(&id) = self.layout_ids.get(&LayoutKey::Tuple(arity)) {
            return id;
        }
        // 要素が1つのタプルはなく、要素のないタプルは `()` で、どちらも配置を持たない
        debug_assert!(arity >= 2, "a tuple has at least two elements");
        let name = format!("({})", ",".repeat(arity - 1));
        let constructor = LayoutCtor {
            name: name.clone(),
            fields: vec![Repr::TObj; arity],
        };
        self.add_layout(LayoutKey::Tuple(arity), name, vec![constructor])
    }

    /// 局所変数`fields`をフィールドに持つ環境。フィールドはReprの順に並べ、配置はReprごとの数だけで決める。名前を
    /// 数で書けるので、フィールドを1つ読む`unpack`のテキストの長さが、フィールドの数によらない
    /// (docs/spec/core-ir.mdの「translate の配置」)。
    pub(super) fn environment(&mut self, mut fields: Vec<(LocalId, Repr)>) -> Environment {
        for (_, repr) in &mut fields {
            if let Repr::Struct(_) = repr {
                *repr = Repr::TObj;
            }
        }
        fields.sort_by_key(|&(_, repr)| repr.name());
        let mut name = "$env".to_string();
        for run in fields.chunk_by(|a, b| a.1 == b.1) {
            name += &format!(".{}{}", run[0].1.name(), run.len());
        }
        let key = LayoutKey::Environment(name.clone());
        let layout = match self.layout_ids.get(&key) {
            Some(&id) => id,
            None => {
                let constructor = LayoutCtor {
                    name: name.clone(),
                    fields: fields.iter().map(|&(_, repr)| repr).collect(),
                };
                self.add_layout(key, name, vec![constructor])
            }
        };
        Environment {
            ctor: Ctor { layout, tag: 0 },
            slots: (0..)
                .zip(&fields)
                .map(|(slot, &(local, _))| (local, slot))
                .collect(),
            fields: fields.into_iter().map(|(local, _)| local).collect(),
        }
    }

    fn add_layout(
        &mut self,
        key: LayoutKey,
        name: String,
        constructors: Vec<LayoutCtor>,
    ) -> LayoutId {
        let id = LayoutId(self.layouts.len() as u32);
        self.layouts.push(Layout { name, constructors });
        self.layout_ids.insert(key, id);
        id
    }

    pub(super) fn ctor(
        &mut self,
        hir: &HirProgram,
        types: &TypeStore,
        ctor: ConstructorId,
    ) -> Ctor {
        Ctor {
            layout: self.data_layout(hir, types, hir[ctor].ty),
            tag: hir[ctor].tag,
        }
    }

    pub(super) fn reserve(&mut self, arity: usize) -> FnIdx {
        self.functions.push(None);
        self.arities.push(arity);
        FnIdx(self.functions.len() as u32 - 1)
    }

    pub(super) fn arity(&self, function: FnIdx) -> usize {
        self.arities[function.0 as usize]
    }

    pub(super) fn finish(&mut self, function: FnIdx, core: CoreFn) {
        self.functions[function.0 as usize] = Some(core);
    }

    /// ソースの表で`source`を引き、なければ足す。
    pub(super) fn source(&mut self, source: Source) -> SourceId {
        if let Some(&id) = self.source_ids.get(&source) {
            return id;
        }
        let id = SourceId(self.sources.len() as u32);
        self.sources.push(source.clone());
        self.source_ids.insert(source, id);
        id
    }

    /// translateが作る関数`name`の、範囲のない`generated`のソース。`std`は、関数を作るもとの宣言が標準ライブラリに
    /// あるかである (docs/spec/core-ir.mdの「位置」)。
    pub(super) fn generated(&mut self, name: &str, std: bool) -> SourceId {
        self.source(Source {
            std,
            ..Source::generated(name)
        })
    }

    /// 引数を受け、`rhs` の値を返すだけの内部の関数を作る。包む関数に使う。呼び出しの右辺は縮約が末尾呼び出しにする。
    /// `yields` は作る関数の印である (docs/spec/core-ir.md の
    /// 「`yields` の印」)。包む関数は捕獲を持たない値として生まれるので、引数と結果はすべて一様である
    /// (docs/spec/lir.md の「関数の ABI」)。`std`は、包むもとの宣言が標準ライブラリにあるかである。
    fn simple(
        &mut self,
        name: String,
        yields: bool,
        std: bool,
        params: Vec<VarInfo>,
        rhs: impl FnOnce(Vec<Atom>) -> Rhs,
        result: VarInfo,
    ) -> FnIdx {
        let function = self.reserve(params.len());
        let mut builder = FnBuilder::new();
        let args = params
            .into_iter()
            .map(|info| Atom::Var(builder.param(info)))
            .collect();
        let (ret, ret_mark) = (result.repr, result.mark);
        let var = builder.var(result);
        builder.emit(StmtKind::Let {
            var,
            rhs: rhs(args),
        });
        builder.terminate(TermKind::Return(Atom::Var(var)));
        let root = self.generated(&name, std);
        let mut core = builder.finish(name, true, yields, ret, ret_mark, root);
        core.split = Some(0);
        self.finish(function, core);
        function
    }

    /// 節の `k` を関数の値として使うときに、生の継続を捕まえて包む関数を作る。状態のない handler 用の `$cont$` は
    /// `(k, v)` を、状態のある handler 用の `$cont$state` は `(k, v, s)` を受け、`resume` を末尾呼び出しする
    /// (docs/spec/core-ir.md)。`k` の型ごとに1つ作る。`params` は `k` の型の、再開の値と状態の型で、`result` は結果の
    /// 型である。`name` はそれらの型を型引数に書いた名前である。
    pub(super) fn continuation_wrapper(
        &mut self,
        hir: &HirProgram,
        types: &TypeStore,
        name: String,
        params: &[TypeId],
        result: TypeId,
    ) -> FnIdx {
        if let Some(&function) = self.wrappers.get(&name) {
            return function;
        }
        // 生の継続は `once` の操作なら `Lin`、`multi` なら `Unr` で、`k` の値の型からは決まらないので `poly` にする
        let mut infos = vec![VarInfo::new("k", Repr::TObj, Mark::Poly)];
        infos.extend(
            params
                .iter()
                .zip(["v", "s"])
                .map(|(&ty, name)| self.var_info(name, hir, types, ty)),
        );
        let result = self.var_info("t", hir, types, result);
        // どの文脈からも呼ばれるので、yield しうるとみなす
        let function = self.simple(
            name.clone(),
            true,
            false,
            infos,
            |args| {
                let mut args = args.into_iter();
                let k = args.next().expect("k");
                let arg = args.next().expect("v");
                // 状態のない handler の状態は `()` である
                let state = args.next().unwrap_or(Atom::Unit);
                Rhs::call(Call::Resume { k, arg, state })
            },
            result,
        );
        self.wrappers.insert(name, function);
        function
    }

    /// 操作を値や部分適用で使うときの関数を作る。本体は `perform` の末尾呼び出しである。具体化した操作の型 `ty`
    /// ごとに1つ作り、`name` はその型引数を書いた名前である。
    pub(super) fn operation_wrapper(
        &mut self,
        hir: &HirProgram,
        types: &TypeStore,
        op: OperationId,
        name: String,
        ty: TypeId,
    ) -> FnIdx {
        if let Some(&function) = self.wrappers.get(&name) {
            return function;
        }
        let (param_types, result_type) = split_arrows(types, ty, hir[op].arity);
        let params = param_types
            .iter()
            .map(|&ty| self.var_info("p", hir, types, ty))
            .collect();
        let result = self.var_info("t", hir, types, result_type);
        let std = hir.modules[op.module].origin.is_builtin();
        let effects = self.effects.clone();
        let function = self.simple(
            name.clone(),
            true,
            std,
            params,
            |args| Rhs::call(perform_call(hir, &effects, op, args)),
            result,
        );
        self.wrappers.insert(name, function);
        function
    }

    /// コンストラクタを値や部分適用で使うときに、値を作って返すだけの関数を作る。具体化したコンストラクタの型 `ty`
    /// ごとに1つ作り、`name` はその型引数を書いた名前である。
    pub(super) fn constructor_wrapper(
        &mut self,
        hir: &HirProgram,
        types: &TypeStore,
        ctor: ConstructorId,
        name: String,
        ty: TypeId,
    ) -> FnIdx {
        if let Some(&function) = self.wrappers.get(&name) {
            return function;
        }
        let (param_types, result_type) = split_arrows(types, ty, hir[ctor].fields.len());
        let params = param_types
            .iter()
            .map(|&ty| self.var_info("p", hir, types, ty))
            .collect();
        let ctor_id = self.ctor(hir, types, ctor);
        let result = self.var_info("d", hir, types, result_type);
        let std = hir.modules[ctor.module].origin.is_builtin();
        let function = self.simple(
            name.clone(),
            false,
            std,
            params,
            |args| Rhs::Con {
                ctor: ctor_id,
                args,
            },
            result,
        );
        self.wrappers.insert(name, function);
        function
    }

    /// リストのリテラルが逆の順に蓄えたセルを裏返す関数`$list$reverse@[T]`を作る。`list`はリテラルの型`List T`、
    /// `elem`はその引数`T`で、`name`は`T`を型引数に書いた名前である。`(acc, xs)`を受け、`xs`のセルを1つずつ`acc`の
    /// 前に移す。自分への呼び出しは縮約が末尾呼び出しにし、`xs`が一意ならPerceusのreuseがセルをその場でつなぎ直す
    /// (docs/spec/core-ir.mdの「変換の規則」)。
    pub(super) fn list_reverse(
        &mut self,
        hir: &HirProgram,
        types: &TypeStore,
        name: String,
        list: TypeId,
        elem: TypeId,
    ) -> FnIdx {
        if let Some(&function) = self.wrappers.get(&name) {
            return function;
        }
        let function = self.reserve(2);
        let cons = self.ctor(hir, types, hir.lang.cons);
        let nil = hir[hir.lang.nil].tag;
        let mut builder = FnBuilder::new();
        let list_info = self.var_info("xs", hir, types, list);
        let acc = builder.param(self.var_info("acc", hir, types, list));
        let xs = builder.param(list_info.clone());
        // フィールドの変数はセルの配置のReprを持ち、印は要素とリストの型から決める
        let marks = [self.mark(hir, types, elem), list_info.mark];
        let fields = &self.layouts[cons.layout.0 as usize].constructors[cons.tag as usize].fields;
        let [head, rest] = [0, 1].map(|at| builder.var(VarInfo::new("f", fields[at], marks[at])));
        let (on_nil, on_cons) = (builder.new_block(), builder.new_block());
        builder.terminate(TermKind::Switch {
            scrutinee: Atom::Var(xs),
            layout: Some(cons.layout),
            cases: vec![
                Case {
                    patterns: vec![CasePattern::Tag(nil)],
                    fields: Vec::new(),
                    target: on_nil,
                },
                Case {
                    patterns: vec![CasePattern::Tag(cons.tag)],
                    fields: vec![head, rest],
                    target: on_cons,
                },
            ],
            default: None,
        });
        builder.reopen(on_nil);
        // `match`の枝と同じく、フィールドを受け取らない枝は`unr`でない値を手放す。`unr`でない値にPerceusは`release`を
        // 出せない(docs/spec/lir.mdの「Kind の印の検査」)
        if list_info.mark != Mark::Unr {
            builder.bind(
                VarInfo::new("u", Repr::Unit, Mark::Unr),
                Rhs::Drop(Atom::Var(xs)),
            );
        }
        builder.terminate(TermKind::Return(Atom::Var(acc)));
        builder.reopen(on_cons);
        let moved = builder.bind(
            self.var_info("d", hir, types, list),
            Rhs::Con {
                ctor: cons,
                args: vec![Atom::Var(head), Atom::Var(acc)],
            },
        );
        let result = self.var_info("t", hir, types, list);
        let (ret, ret_mark) = (result.repr, result.mark);
        let reversed = builder.bind(
            result,
            Rhs::call(Call::Direct(
                function,
                vec![Atom::Var(moved), Atom::Var(rest)],
            )),
        );
        builder.terminate(TermKind::Return(Atom::Var(reversed)));
        // `List`はPreludeの型なので、ソースは標準ライブラリのものである
        let root = self.generated(&name, true);
        let core = builder.finish(name.clone(), false, false, ret, ret_mark, root);
        self.finish(function, core);
        self.wrappers.insert(name, function);
        function
    }

    fn constructor_type(&self, ctor: ConstructorId) -> TypeId {
        *self
            .constructor_types
            .get(&ctor)
            .expect("every constructor has a scheme")
    }

    /// extern の関数か、extern で結んだメソッドを値や部分適用で使う場所ごとに、それを呼ぶだけの関数を作る。名前は
    /// `<外側>$externN` で、extern の呼び出しにその場所の位置を持たせる。実行時エラーが、包む関数ではなく参照した場所を
    /// 指すようにするためである (docs/spec/core-ir.md)。`ty` は参照の式の型で、包む関数の変数の Repr を決める。
    /// `std`は、参照を書いた関数の宣言が標準ライブラリにあるかである。
    #[expect(clippy::too_many_arguments, reason = "the parts of one wrapper")]
    pub(super) fn extern_wrapper(
        &mut self,
        hir: &HirProgram,
        types: &TypeStore,
        ty: TypeId,
        row: ExternRef,
        name: String,
        at: Loc,
        std: bool,
    ) -> FnIdx {
        let (param_types, result_type) = split_arrows(types, ty, self.row(row).params.len());
        let function = self.reserve(param_types.len());
        let mut builder = FnBuilder::new();
        let args = param_types
            .iter()
            .map(|&ty| {
                let info = self.var_info("p", hir, types, ty);
                Atom::Var(builder.param(info))
            })
            .collect();
        // 包む関数の本体は最後の矢印の呼び出しでないので `mask` を持たない。`mask` は包む関数を呼ぶ `apply` が持つ
        let result = self.extern_call(&mut builder, hir, types, row, args, Some(at), result_type);
        builder.terminate(TermKind::Return(result));
        let info = self.var_info("t", hir, types, result_type);
        // `IO` を起こす extern も、失敗すると継続を作らずに巻き戻すので yield の地点でない。包む関数は extern を呼ぶだけ
        // なので yield しない (docs/spec/core-ir.md の「IO の extern」)。`blocking` の C の行だけは、受け付けと取り出しの
        // 間に `io_wait` で止まるので yield する (docs/spec/core-ir.md の「組を返す extern」)。値として生まれるので、
        // 引数と結果は一様である
        let yields = matches!(row, ExternRef::C(id) if self.c_functions[id.0 as usize].blocking);
        let root = self.generated(&name, std);
        let mut core = builder.finish(name, true, yields, info.repr, info.mark, root);
        core.split = Some(0);
        self.finish(function, core);
        function
    }

    /// extern の行 `ext` を呼び、型 `ty` の値を返す文を足す。`with_args` の行は、行の結果と `with_args` の引数を
    /// `con` で組にする。extern は借りた引数を消費しないので、組がそれを受け取る (docs/spec/core-ir.md の
    /// 「組を返す extern」)。
    /// `std.Par.par`はexternの命令でなく`par`の呼び出しにする (docs/spec/core-ir.mdの「`par`の呼び出し」)。
    #[expect(clippy::too_many_arguments, reason = "the parts of one extern call")]
    pub(super) fn extern_call(
        &mut self,
        builder: &mut FnBuilder,
        hir: &HirProgram,
        types: &TypeStore,
        ext: ExternRef,
        args: Vec<Atom>,
        at: Option<Loc>,
        ty: TypeId,
    ) -> Atom {
        if ext.std() == Some(Extern::Par) {
            let [left, right] = args[..] else {
                unreachable!("par takes two children")
            };
            let pair = Ctor {
                layout: self.tuple_layout(2),
                tag: TUPLE,
            };
            let info = self.var_info("t", hir, types, ty);
            let call = Call::Par { left, right, pair };
            return Atom::Var(builder.bind_at(at, info, Rhs::call(call)));
        }
        let (ext, args) = match ext {
            ExternRef::C(id) if self.c_functions[id.0 as usize].blocking => {
                self.blocking_call(builder, id, args, at)
            }
            _ => (ext, args),
        };
        if self.row(ext).with_args.is_empty() {
            let info = self.var_info("t", hir, types, ty);
            return Atom::Var(builder.bind_at(at, info, Rhs::Extern { ext, args }));
        }
        let TypeKind::Tuple(elements) = types.kind(ty) else {
            unreachable!("an extern with `with_args` returns a tuple")
        };
        let value = self.var_info("t", hir, types, elements[0]);
        let pair = self.var_info("d", hir, types, ty);
        self.lending_call(builder, ext, args, at, value, pair)
    }

    /// `blocking` の C の関数 `id` の呼び出しを、受け付けと `std.Async.io_wait` まで下ろし、残りの取り出しの行と
    /// その引数を返す。取り出しは記録の番号と `Wake` に続けて、C の引数のうち物体のものを借りる。物体の最後の使い道を
    /// 取り出しの後に置き、プールが読む間に生かすためである (docs/spec/core-ir.md の「組を返す extern」)。
    fn blocking_call(
        &mut self,
        builder: &mut FnBuilder,
        id: CFnId,
        args: Vec<Atom>,
        at: Option<Loc>,
    ) -> (ExternRef, Vec<Atom>) {
        let objects: Vec<Atom> = args
            .iter()
            .zip(self.row(ExternRef::C(id)).borrowed)
            .filter(|&(_, &borrowed)| borrowed)
            .map(|(&arg, _)| arg)
            .collect();
        // 受け付け、`io_wait`、組の`unpack`、取り出しは、どれも呼び出しの位置を持つ (docs/spec/core-ir.mdの「位置」)
        let previous = at.map(|loc| builder.set_at(At::at(loc, builder.at().scope)));
        let submitted = builder.bind(
            VarInfo::new("op", Repr::Int, Mark::Unr),
            Rhs::Extern {
                ext: ExternRef::CSubmit(id),
                args,
            },
        );
        let io_wait = self
            .runtime_target(RuntimeEntry::IoWait)
            .expect("a blocking row names `Async`, so `std.Async` is loaded");
        // `io_wait`の結果`(Wake, OpId)`は構造体のReprなので、型を持たない組の形で同じ構造体を作る。フィールドは
        // どちらもRCを持たないので、組はRCの葉を持たない。型の規則と同じく、`OpId`を含んでも組の印は`unr`である
        // (docs/spec/core-ir.mdの「translateが決める印」)
        let layout = self.tuple_layout(2);
        let pair_repr = self.tuple_struct(
            layout,
            vec![(Repr::Enum, Mark::Unr), (Repr::Int, Mark::Unr)],
        );
        let pair = builder.var(VarInfo::new("r", pair_repr, Mark::Unr));
        builder.emit(StmtKind::Let {
            var: pair,
            rhs: Rhs::call(Call::Direct(io_wait, vec![Atom::Var(submitted)])),
        });
        let wake = builder.var(VarInfo::new("w", Repr::Enum, Mark::Unr));
        let op = builder.var(VarInfo::new("op", Repr::Int, Mark::Unr));
        builder.emit(StmtKind::Unpack {
            value: pair,
            ctor: Ctor { layout, tag: TUPLE },
            fields: Fields::every(vec![wake, op]),
        });
        if let Some(previous) = previous {
            builder.set_at(previous);
        }
        let mut take = vec![Atom::Var(op), Atom::Var(wake)];
        take.extend(objects);
        (ExternRef::CTake(id), take)
    }

    /// `with_args` の行 `ext` を呼び、行の結果 (変数 `value`) と、借りた引数を `with_args` の順に並べた組 (変数
    /// `pair`) を返す。std の行の `with_args` は1つの位置で、C の行は `lin` の引数の位置をすべて持つ。
    pub(super) fn lending_call(
        &mut self,
        builder: &mut FnBuilder,
        ext: ExternRef,
        args: Vec<Atom>,
        at: Option<Loc>,
        value: VarInfo,
        pair: VarInfo,
    ) -> Atom {
        let lent: Vec<Atom> = self.row(ext).with_args.iter().map(|&k| args[k]).collect();
        debug_assert!(!lent.is_empty(), "a lending row lends an argument");
        let value = Atom::Var(builder.bind_at(at, value, Rhs::Extern { ext, args }));
        let ctor = Ctor {
            layout: self.tuple_layout(1 + lent.len()),
            tag: TUPLE,
        };
        let mut fields = vec![value];
        fields.extend(lent);
        Atom::Var(builder.bind(pair, Rhs::Con { ctor, args: fields }))
    }

    /// エントリの関数を`()`で呼ぶ関数を作る。名前は`entry$`にエントリの関数の名前を続ける。等式に引数のない
    /// `main = fn () -> ...`は関数値を返すので、返った値に`()`を適用する (docs/spec/core-ir.md)。`yields`は、エントリの
    /// 関数の宣言の型の最初の矢印がyieldしうるかで、作る関数とその`apply`の印にする。`after`は、REPLの入力の
    /// 結果を根に置くか、値を書いた文字列を返すかである。入力の関数は普通の関数のまま`T`を返し、入力ごとの扱いはここに置く。
    /// `call`は、エントリの関数の値を`()`で呼ぶか、始めの関数が返した根の`Task`から結果を取るかである。
    #[expect(clippy::too_many_arguments, reason = "the parts of one entry function")]
    pub(super) fn entry(
        &mut self,
        hir: &HirProgram,
        types: &TypeStore,
        target: FnIdx,
        target_id: FunctionId,
        target_type: TypeId,
        yields: bool,
        after: EntryAfter,
        call: EntryCall,
    ) -> FnIdx {
        let function = self.reserve(usize::from(matches!(call, EntryCall::Task)));
        let name = format!(
            "{ENTRY_PREFIX}{}",
            core_name(hir, target_id.module, &hir[target_id].name)
        );
        // どちらの形でも、エントリの関数の型は `Unit -> ...` である
        let (_, result_type) = split_arrows(types, target_type, 1);
        let mut builder = FnBuilder::new();
        // 根のタスクとして動くエントリは、根の`Task`から結果を取る。その行はyieldするラベルを持たないので、エントリの関数は
        // yieldしない (docs/spec/core-ir.mdの「変換の規則」)
        let yields = yields && matches!(call, EntryCall::Unit);
        let rhs = match call {
            EntryCall::Task => {
                let (repr, mark) = self.task_repr();
                let task = builder.param(VarInfo::new("t", repr, mark));
                Rhs::Extern {
                    ext: Extern::AsyncRootResult.into(),
                    args: vec![Atom::Var(task)],
                }
            }
            EntryCall::Unit => {
                let call = match self.main_value(&mut builder, hir, types, target, target_type) {
                    (Atom::Fn(_), _) => Call::Direct(target, vec![Atom::Unit]),
                    (callee, _) => Call::Apply {
                        callee,
                        args: vec![Atom::Unit],
                        yields,
                        prompt: None,
                    },
                };
                Rhs::call(call)
            }
        };
        let info = self.var_info("t", hir, types, result_type);
        let result = builder.var(info);
        builder.emit(StmtKind::Let { var: result, rhs });
        let value = Atom::Var(result);
        let (returned, ret, ret_mark) = match after {
            // エントリの `ret` は値1つにする。構造体なら `obj` にし、box の挿入が箱に入れる
            // (docs/spec/core-ir.md の「構造体にする型」)
            EntryAfter::Return => (
                value,
                boxed_repr(types, result_type, hir),
                self.mark(hir, types, result_type),
            ),
            EntryAfter::Store(root) => {
                let stored = Atom::Var(builder.bind(
                    VarInfo::new("u", Repr::Unit, Mark::Unr),
                    Rhs::Prim(Prim::RootSet(root), vec![value]),
                ));
                (stored, Repr::Unit, Mark::Unr)
            }
            EntryAfter::Shown(shown) => {
                let text = match shown {
                    Shown::Display(display) => self.display(&mut builder, display, value),
                    Shown::Show(show) => self.show(&mut builder, show, value),
                    // 値は捨てる。入力の関数は呼んであるので、式の中の `println` は動いている
                    Shown::Function => builder.string(&mut self.strings, "<fn>"),
                    Shown::Extern => builder.string(&mut self.strings, "<extern>"),
                };
                (text, Repr::Obj, Mark::Unr)
            }
        };
        builder.terminate(TermKind::Return(returned));
        // エントリの関数は実行系が外から呼ぶので、内部の関数でない
        let root = self.generated(&name, false);
        let core = builder.finish(name, false, yields, ret, ret_mark, root);
        self.finish(function, core);
        function
    }

    /// 始めの関数`root$<名前>`を作る。エントリの関数の値を`std.Async.bottom@[T]`の閉包に包んで`root_start`に渡し、
    /// 返った根の`Task`を返す。`root_start`が根のスコープの閉じるのを待つ。エントリはその`Task`を受けて結果を取る
    /// (docs/spec/core-ir.mdの「変換の規則」)。
    pub(super) fn start(
        &mut self,
        hir: &HirProgram,
        types: &TypeStore,
        target: FnIdx,
        target_id: FunctionId,
        target_type: TypeId,
        bottom: FnIdx,
    ) -> FnIdx {
        let function = self.reserve(0);
        let name = format!(
            "root${}",
            core_name(hir, target_id.module, &hir[target_id].name)
        );
        let mut builder = FnBuilder::new();
        let (value, mark) = self.main_value(&mut builder, hir, types, target, target_type);
        let closure = builder.bind(
            VarInfo::new("c", Repr::TObj, mark),
            Rhs::MakeClosure(bottom, vec![value]),
        );
        let (repr, mark) = self.task_repr();
        let task = builder.bind(
            VarInfo::new("t", repr, mark),
            Rhs::Extern {
                ext: Extern::AsyncRootStart.into(),
                args: vec![Atom::Var(closure)],
            },
        );
        builder.terminate(TermKind::Return(Atom::Var(task)));
        // 始めの関数もエンジンが外から呼ぶので、内部の関数でない
        let root = self.generated(&name, false);
        let core = builder.finish(name, false, false, repr, mark, root);
        self.finish(function, core);
        function
    }

    /// エントリの関数の値と印。等式に引数のない`main`は、呼んで関数値を得る。
    fn main_value(
        &mut self,
        builder: &mut FnBuilder,
        hir: &HirProgram,
        types: &TypeStore,
        target: FnIdx,
        target_type: TypeId,
    ) -> (Atom, Mark) {
        if self.arity(target) != 0 {
            return (Atom::Fn(target), Mark::Unr);
        }
        let info = self.var_info("f", hir, types, target_type);
        let mark = info.mark;
        let value = builder.var(info);
        builder.emit(StmtKind::Let {
            var: value,
            rhs: Rhs::call(Call::Direct(target, Vec::new())),
        });
        (Atom::Var(value), mark)
    }

    /// 根の`Task`のReprと印。`root_start`の結果の型で、`root_result`の引数の型である。
    fn task_repr(&self) -> (Repr, Mark) {
        let row = self.row(Extern::AsyncRootStart.into());
        let OpRet::Repr(repr) = row.ret else {
            unreachable!("`root_start` returns a task");
        };
        (repr, row.ret_mark)
    }

    /// 表示関数 `display$N$0` で `value` を書き、書いた文字列を返す。予算は値全体の上限 (`BUDGET`) から、段と優先度は
    /// 0 から始める。
    fn display(&mut self, builder: &mut FnBuilder, display: FnIdx, value: Atom) -> Atom {
        let empty = builder.string(&mut self.strings, "");
        let pair = builder.var(VarInfo::new("r", Repr::Obj, Mark::Unr));
        let args = vec![empty, Atom::Int(BUDGET), Atom::Int(0), Atom::Int(0), value];
        builder.emit(StmtKind::Let {
            var: pair,
            rhs: Rhs::call(Call::Direct(display, args)),
        });
        let text = builder.var(VarInfo::new("s", Repr::Obj, Mark::Unr));
        let budget = builder.var(VarInfo::new("n", Repr::Int, Mark::Unr));
        builder.emit(StmtKind::Unpack {
            value: pair,
            ctor: Ctor {
                layout: self.tuple_layout(2),
                tag: TUPLE,
            },
            fields: Fields::every(vec![text, budget]),
        });
        Atom::Var(text)
    }

    /// `show` の行き先で `value` を文字列にする。instance のメソッドの等式が引数を持たなければ、返った関数値に適用する。
    fn show(&mut self, builder: &mut FnBuilder, show: ShowTarget, value: Atom) -> Atom {
        let rhs = match show {
            ShowTarget::Extern(row) => Rhs::Extern {
                ext: row.into(),
                args: vec![value],
            },
            ShowTarget::Function(target) if self.arity(target) == 1 => {
                Rhs::call(Call::Direct(target, vec![value]))
            }
            ShowTarget::Function(target) => {
                let function = builder.var(VarInfo::new("f", Repr::TObj, Mark::Unr));
                builder.emit(StmtKind::Let {
                    var: function,
                    rhs: Rhs::call(Call::Direct(target, Vec::new())),
                });
                Rhs::call(Call::Apply {
                    callee: Atom::Var(function),
                    args: vec![value],
                    yields: false,
                    prompt: None,
                })
            }
        };
        builder.bind_string(rhs)
    }
}

/// エントリの関数が、エントリの関数の値をどう使うか (docs/spec/core-ir.mdの「変換の規則」)。
#[derive(Clone, Copy)]
pub(super) enum EntryCall {
    /// `()`で呼ぶ。
    Unit,
    /// 始めの関数が返した根の`Task`を引数に受け、`root_result`で結果を取る。
    Task,
}

/// エントリの関数が、エントリの関数の結果をどう扱うか
/// (docs/spec/core-ir.md の「REPL の入力」)。
pub(super) enum EntryAfter {
    /// `main` と、型が `Unit` の式の入力。結果をそのまま返す。
    Return,
    /// `let` の入力。結果をこの番号の根に置く。
    Store(u32),
    /// 値を書く式の入力。値を書いた文字列 (型の ` : T` を含まない) を返す。`Repl` がそれを整形して書く。
    Shown(Shown),
}

/// 式の入力の値の書き方。
#[derive(Clone, Copy)]
pub(super) enum Shown {
    /// 構造で書く。表示関数 `display$N$0` を呼ぶ。
    Display(FnIdx),
    /// `show` で書く。
    Show(ShowTarget),
    /// 関数の値。`<fn>` を返す。
    Function,
    /// `Show` を持たない extern の型の値。`<extern>` を返す。
    Extern,
}

/// `show` の行き先。
#[derive(Clone, Copy)]
pub(super) enum ShowTarget {
    Function(FnIdx),
    Extern(Extern),
}

/// `rhs`の結果を新しい変数`info`に束縛する。
/// 再帰の組に入る型の宣言。宣言のフィールドの型の注釈が、型引数や関数型の中を含めてどこかで名指す型の宣言へ辺を引き、
/// 自分へ戻れる宣言を集める。自分を直接か、ほかの宣言のフィールドを通して含む型は、構造体にしない。`Iter`は
/// `Option (a, Iter e a)`を通して自分を含む
/// (docs/spec/core-ir.mdの「構造体にする型」)。自分へ戻れるのは、強連結成分のメンバーが2つ以上あるか自分への辺を持つ
/// ときである。構造体にしうるのはコンストラクタが1つの宣言だけなので、それだけを集める。宣言の鎖の長さに依らずに
/// スタックを使わないよう、1回の強連結成分の分解で求める。プログラムに1回だけ求める。
pub(super) fn recursive_types(hir: &HirProgram) -> FxHashSet<TypeDefId> {
    let ids: Vec<TypeDefId> = hir.types().map(|(id, _)| id).collect();
    let index: FxHashMap<TypeDefId, usize> = ids
        .iter()
        .enumerate()
        .map(|(position, &id)| (id, position))
        .collect();
    let edges: Vec<Vec<usize>> = ids
        .iter()
        .map(|&id| {
            hir[id]
                .types
                .iter()
                .filter_map(|(_, reference)| match reference.kind {
                    TypeRefKind::Con(target, _, _) => Some(index[&target]),
                    _ => None,
                })
                .collect()
        })
        .collect();
    let single = |id: TypeDefId| matches!(&hir[id].kind, TypeDefKind::Data { constructors } if constructors.len() == 1);
    let mut recursive = FxHashSet::default();
    for members in components(&edges) {
        if members.len() > 1 || edges[members[0]].contains(&members[0]) {
            recursive.extend(
                members
                    .iter()
                    .map(|&member| ids[member])
                    .filter(|&id| single(id)),
            );
        }
    }
    recursive
}

/// Core IR のエフェクトの表に入るエフェクト。`eml_hir::Program::effects` の順 (モジュールの番号の順、モジュールの中の
/// 宣言の順) にすべて並べる。`IO` は Prelude の最初のエフェクトなので、いつも 0 番で、`Panic` は 1 番である。`try_io` が `IO` の
/// `handle` になるため、extern のエフェクトも表から外さない (docs/spec/core-ir.md の「IO の extern」)。
fn core_effects(hir: &HirProgram) -> impl Iterator<Item = (EffectId, &EffectDef)> {
    hir.effects()
}

/// エフェクトの番号の表。番号は`core_effects`の中の位置で、モジュールの最初のエフェクトの番号にモジュールの中の位置を
/// 足して引く。参照のたびに`core_effects`を数えると、エフェクトの数と参照の数の積の手間になるためである。
#[derive(Clone)]
pub(super) struct EffectIndex {
    /// モジュールごとの、最初のエフェクトの番号。包む関数を作るたびに写すので、共有する。
    base: Rc<[u32]>,
}

impl EffectIndex {
    pub(super) fn new(hir: &HirProgram) -> EffectIndex {
        let mut next = 0;
        let base = hir
            .modules
            .iter()
            .map(|(_, module)| {
                let first = next;
                next += module.items.effects.len() as u32;
                first
            })
            .collect();
        let index = EffectIndex { base };
        debug_assert!(
            core_effects(hir)
                .enumerate()
                .all(|(position, (effect, _))| index.of(effect) == position as u32),
            "the effect numbers follow `core_effects`"
        );
        index
    }

    pub(super) fn of(&self, effect: EffectId) -> u32 {
        self.base[u32::from(effect.module.into_raw()) as usize] + u32::from(effect.local.into_raw())
    }
}

/// Core IR の関数とエフェクトの名前。テキストの形は関数とエフェクトを名前で引くので、エントリ以外のモジュールの名前には
/// `モジュール名.` を付け、モジュールをまたいで重ならないようにする。Prelude もこの規則に従う (docs/spec/core-ir.md)。
/// REPL のセッションのモジュールは修飾せず、バージョンを付ける (`versioned`)。
pub(super) fn core_name(hir: &HirProgram, module: ModuleId, name: &str) -> String {
    match hir.modules[module].origin {
        ModuleOrigin::Session(_) => versioned(hir, module, name),
        _ if module == hir.entry.expect("Core IR takes a program with an entry") => {
            name.to_string()
        }
        _ => format!("{}.{name}", hir.modules[module].name),
    }
}

/// セッションの item の中段の名前 (docs/spec/core-ir.md の「REPL の入力」)。前の入力が
/// 同じ名前を定義していれば、定義した入力の番号を付けて `名前#N` にする。最初のバージョンには付けない。前の入力は後の入力で
/// 変わらないので、同じ定義はどの入力を処理し直しても同じ名前になる。セッションでないモジュールの名前は変えない。
///
/// 中段では名前空間を分けずに数える。名前空間の違う同じ名前の item (型とそのコンストラクタ) は、中段では配置と関数の
/// ように別の表に入るので、バージョンがそろわなくても重ならない。前の入力の item を毎回たどるので、入力の数が増えて遅くなれば
/// 名前ごとの索引を持つ。
pub(super) fn versioned(hir: &HirProgram, module: ModuleId, name: &str) -> String {
    let ModuleOrigin::Session(input) = hir.modules[module].origin else {
        return name.to_string();
    };
    let defined_before = hir
        .modules
        .iter()
        .take_while(|&(id, _)| id != module)
        .filter(|(_, earlier)| matches!(earlier.origin, ModuleOrigin::Session(_)))
        .any(|(_, earlier)| defines(&earlier.items, name));
    if defined_before {
        format!("{name}#{input}")
    } else {
        name.to_string()
    }
}

/// モジュールの item のどれかが `name` という名前を持つか。
fn defines(items: &Items, name: &str) -> bool {
    items.functions.values().any(|item| item.name == name)
        || items.types.values().any(|item| item.name == name)
        || items.constructors.values().any(|item| item.name == name)
        || items.effects.values().any(|item| item.name == name)
        || items.operations.values().any(|item| item.name == name)
        || items.classes.values().any(|item| item.name == name)
        || items.methods.values().any(|item| item.name == name)
        || items.bindings.values().any(|item| item.name == name)
}

/// C の表の名前。正式な名前 `モジュール名.名前` で、エントリのモジュールでも修飾する。テキストの形では C の関数を
/// `extern` の文の名前で引くので、エントリのモジュールの関数の名前と書き分けるためである。REPL のセッションの
/// モジュールだけは、ほかの item と同じく中段の名前にする (docs/spec/core-ir.md の「REPL の入力」)。中段の名前は
/// `.` を含まず、std の行の名前はどれもモジュールで修飾してあるので、名前で引いても std の行と取り違えない。
fn c_name(hir: &HirProgram, module: ModuleId, name: &str) -> String {
    match hir.modules[module].origin {
        ModuleOrigin::Session(_) => versioned(hir, module, name),
        _ => format!("{}.{name}", hir.modules[module].name),
    }
}

/// 包む関数の名前の根。`$op$` と `$con$` に操作とコンストラクタの名前を続ける。
pub(super) fn wrapper_base(hir: &HirProgram, item: ValueItem) -> String {
    match item {
        ValueItem::Operation(op) => format!("$op${}", core_name(hir, op.module, &hir[op].name)),
        ValueItem::Constructor(ctor) => {
            format!("$con${}", core_name(hir, ctor.module, &hir[ctor].name))
        }
        _ => unreachable!("only operations and constructors have wrappers named after them"),
    }
}

/// 操作の呼び出し。操作の番号は、エフェクトの宣言の中の順番である。`effects`はエフェクトの番号の表である。
pub(super) fn perform_call(
    hir: &HirProgram,
    effects: &EffectIndex,
    op: OperationId,
    args: Vec<Atom>,
) -> Call {
    let effect = hir[op].effect;
    // エフェクトの操作は番号の昇順に並ぶ。端から探すと、操作の数と`perform`の数の積の手間になる
    let index = hir[effect]
        .operations
        .binary_search_by_key(&op.local, |other| other.local)
        .expect("an operation belongs to its effect");
    Call::Perform {
        effect: effects.of(effect),
        op: index as u32,
        resumable: hir[op].multiplicity != OpMultiplicity::Never,
        args,
    }
}

/// `var` の変数の操作。`Unr` の変数は `Get` と `Set`、配列の変数は `Take`、`Length`、`Read`、`Write` を、この順に
/// 持つ。表の中の位置が操作の番号である (docs/spec/core-ir.md の「`var` の変換」)。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum VarOp {
    Get,
    Set,
    Take,
    Length,
    Read,
    Write,
}

impl VarOp {
    pub(super) fn of(class: VarClass) -> &'static [VarOp] {
        match class {
            VarClass::Unr => &[VarOp::Get, VarOp::Set],
            VarClass::Array => &[VarOp::Take, VarOp::Length, VarOp::Read, VarOp::Write],
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            VarOp::Get => "get",
            VarOp::Set => "set",
            VarOp::Take => "take",
            VarOp::Length => "length",
            VarOp::Read => "read",
            VarOp::Write => "write",
        }
    }

    fn index(self) -> u32 {
        match self {
            VarOp::Get | VarOp::Take => 0,
            VarOp::Set | VarOp::Length => 1,
            VarOp::Read => 2,
            VarOp::Write => 3,
        }
    }
}

/// `var` のエフェクト `effect` の操作 `op` の呼び出し。どの操作も再開する。
pub(super) fn var_perform_call(
    effects: &EffectIndex,
    effect: EffectId,
    op: VarOp,
    args: Vec<Atom>,
) -> Call {
    Call::Perform {
        effect: effects.of(effect),
        op: op.index(),
        resumable: true,
        args,
    }
}

/// エフェクトの表。`EffectIndex`と同じ順に並べる。操作のReprは操作のスキームの型から決め、型変数は`repr`が
/// `tobj` にする (docs/spec/lir.md の「エフェクトの位置」)。`var` のエフェクトの操作は、変数の宣言の中の型から決める。
pub(super) fn effect_table(
    hir: &HirProgram,
    types: &TypeStore,
    typed: &TypedProgram,
    structs: &StructTypes,
) -> Vec<EffectInfo> {
    core_effects(hir)
        .map(|(id, effect)| EffectInfo {
            name: core_name(hir, id.module, &effect.name),
            operations: match effect.kind {
                EffectKind::Var { function, var } => {
                    let var = typed
                        .bodies
                        .get(function)
                        .expect("every body is type-checked")
                        .vars[var];
                    var_operations(hir, types, var, structs)
                }
                EffectKind::Defined | EffectKind::Extern(_) => effect
                    .operations
                    .iter()
                    .map(|&op| {
                        let operation = &hir[op];
                        let ty = typed.decls[&ValueItem::Operation(op)].ty;
                        let (params, result) = split_arrows(types, ty, operation.arity);
                        let resumable = operation.multiplicity != OpMultiplicity::Never;
                        let mark = |ty| structs.declared_mark(hir, types, ty);
                        OperationInfo {
                            name: operation.name.clone(),
                            params: params
                                .iter()
                                .map(|&ty| boxed_repr(types, ty, hir))
                                .collect(),
                            param_marks: params.iter().map(|&ty| mark(ty)).collect(),
                            ret_mark: if resumable { mark(result) } else { Mark::Poly },
                            ret: if resumable {
                                OpRet::Repr(boxed_repr(types, result, hir))
                            } else {
                                OpRet::Never
                            },
                            resumable,
                        }
                    })
                    .collect(),
            },
        })
        .collect()
}

/// `var` の変数の操作の表。変数の型 `s` は宣言の中の型で、instance で写さずに読む。地点の表は1つなので、instance
/// ごとの Repr との変換は box の挿入に任せる (docs/spec/core-ir.md の「`var` の変換」)。配列の変数の要素 `e` は
/// `MutArray e` の型引数である。
fn var_operations(
    hir: &HirProgram,
    types: &TypeStore,
    var: VarType,
    structs: &StructTypes,
) -> Vec<OperationInfo> {
    let slot = |ty| {
        (
            boxed_repr(types, ty, hir),
            structs.declared_mark(hir, types, ty),
        )
    };
    let state = slot(var.ty);
    let element = || match types.kind(var.ty) {
        TypeKind::Con { args, .. } => slot(args[0]),
        _ => unreachable!("an array variable holds a `MutArray`"),
    };
    let unit = (Repr::Unit, Mark::Unr);
    let int = (Repr::Int, Mark::Unr);
    VarOp::of(var.class)
        .iter()
        .map(|&op| {
            let (params, ret) = match op {
                VarOp::Get | VarOp::Take => (vec![unit], state),
                VarOp::Set => (vec![state], unit),
                VarOp::Length => (vec![unit], int),
                VarOp::Read => (vec![int], element()),
                VarOp::Write => (vec![int, element()], unit),
            };
            OperationInfo {
                name: op.name().to_string(),
                params: params.iter().map(|&(repr, _)| repr).collect(),
                param_marks: params.iter().map(|&(_, mark)| mark).collect(),
                ret: OpRet::Repr(ret.0),
                ret_mark: ret.1,
                resumable: true,
            }
        })
        .collect()
}
