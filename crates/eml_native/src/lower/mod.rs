//! LIRをCLIFに下ろす。どの関数を定義するよりも前にプログラムのすべての関数と`apply`の補助の関数を宣言するので、本体は
//! それらのどれも名指せる。エントリとクロージャのエントリは、データの物と同じく下ろしたコードが初めて名指すときに宣言し、
//! クロージャのエントリは本体の後で定義する。
//! PAPのアダプタはコードが名指さず、`Image.paps`だけが指すので、最後に宣言して定義する (docs/spec/native.mdの「関数の形」)。
mod apply;
mod audit;
mod c;
mod call;
pub mod consts;
mod data;
mod effects;
mod function;
pub mod names;
mod origin;
pub mod par;
mod rc;
pub mod rows;
mod safepoint;
mod unwind;

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use cranelift_codegen::Context;
use cranelift_codegen::ir::{
    ExternalName, Function, GlobalValueData, Signature, UserExternalNameRef, UserFuncName,
};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{DataId, FuncId, Module, ModuleError};
use eml_extern::CSymbolError;
use eml_lir::{FnIdx, LirFn, Program, Repr, Trusted};
use eml_runtime::Kind;
use eml_runtime::image::SiteRow;

use self::apply::{ClosureEntries, ClosureEntry};
use self::consts::{Data, Datum};
use self::names::Symbols;
use crate::abi::{self, EntrySig, Import, declare_import, tail_signature};
use crate::origins::Table;

pub struct Defined {
    pub id: FuncId,
    pub size: u32,
    /// コンパイルの前のCLIF。求められたときだけ残す。
    pub clif: Option<String>,
    /// 関数の位置の行 (`FnRow.sites`)。失敗を上げる文ごとに1つで、文の順である。
    pub sites: Vec<SiteRow>,
    /// 出どころの点と行。表を求めた読み込みのプログラムの関数だけが持つ。
    pub origins: Option<Table>,
}

/// moduleが新しく定義したもの。プログラムの関数は`Program.functions`の順で、マシンがすでに定義した関数は`None`である。
/// 読み込み時の値は最初に使った順である。
pub struct Lowered {
    pub functions: Vec<Option<Defined>>,
    pub raise: Option<Defined>,
    /// クロージャのエントリ`c<k>:<f>`と、その値の待つ引数の数と、エントリの署名 (`abi::EntrySig`。検査モードの下ろし方で
    /// だけ作る。語はホストが読み込みのときに決める)。最初に使った順である。
    pub closures: Vec<(ClosureEntry, u16, Option<EntrySig>, Defined)>,
    /// `eml$apply$<m>`と、その`m`。
    pub applies: Vec<(usize, Defined)>,
    /// PAPのアダプタ`eml$pap$<r>`と、その`r`。
    pub paps: Vec<(u32, Defined)>,
    /// 新しく定義したデータの物。ローダーが書く読み込み時の値と、`keep`のバイトの物である。
    pub data: Vec<(Datum, DataId)>,
    /// 新しく定義した記号の、名前で書いたCLIFのハッシュ。`Known.hashes`があるときだけ持つ。
    pub hashes: Vec<(String, u64)>,
    /// プログラムの`apply`の引数の数の最大と1の大きい方。
    pub largest_apply: usize,
    /// 下ろしで宣言したクロージャのエントリの待つ引数の数の最大。
    pub largest_arity: u16,
}

/// 下ろしたコードが名指す、プログラムの関数でない関数。コードは名前と形だけで決まる。
struct Imports {
    /// 検査モードの下ろし方か。監査を出す (docs/spec/native.mdの「検査モード」)。
    checked: bool,
    /// 宣言したエントリ。下ろしたコードが初めて名指したときに宣言する。
    entries: RefCell<HashMap<&'static str, FuncId>>,
    raise: FuncId,
    /// `eml$apply$<m>`。添字が`m - 1`である。
    applies: Vec<FuncId>,
    /// Cの関数の記号の宣言。`CFnId`の順である。同じ記号の関数は同じ宣言を持つ。
    c_functions: Vec<FuncId>,
}

impl Imports {
    /// エントリ`symbol`の宣言。下ろしたコードがエントリを名指すのは、どれもここを通る。2つのモードの行は記号と種類が
    /// 同じ (`eml_runtime`の単体テストが固定する) なので、速いモードの表の宣言は検査モードのコードにも使える
    fn entry<M: Module>(&self, module: &mut M, symbol: &str) -> FuncId {
        if let Some(&id) = self.entries.borrow().get(symbol) {
            return id;
        }
        let entry = eml_runtime::entries::<eml_runtime::mode::Fast>()
            .find(|entry| entry.symbol == symbol)
            .unwrap_or_else(|| panic!("no runtime entry `{symbol}`"));
        // 宣言は領域を使わず、エントリの記号はほかの種類の記号と重ならない接頭辞を持つので、宣言が失敗するのは下ろしの
        // 誤りだけである (docs/spec/native.mdの「関数の形」)
        let id = declare_import(module, Import::Entry(entry))
            .unwrap_or_else(|error| panic!("a runtime entry cannot be declared: {error}"));
        self.entries.borrow_mut().insert(entry.symbol, id);
        id
    }

    fn apply(&self, args: usize) -> FuncId {
        self.applies[args - 1]
    }
}

/// プログラムの関数とその宣言。直接の呼び出しは、呼ぶ先の引数のReprと記号をここで引く。コードは呼ぶ先を記号で名指すので、
/// 宣言の番号はコードに現れない (docs/spec/native.md の「関数の形」)。
struct Callees<'a> {
    program: &'a Program,
    /// `FnIdx`の順である。
    ids: Vec<FuncId>,
}

impl Callees<'_> {
    fn id(&self, function: FnIdx) -> FuncId {
        self.ids[function.0 as usize]
    }
}

pub fn kind(repr: Repr) -> Kind {
    match repr {
        Repr::Float => Kind::F64,
        Repr::Obj
        | Repr::TObj
        | Repr::Ev
        | Repr::Cev
        | Repr::Rev
        | Repr::Evv
        | Repr::Int
        | Repr::Enum
        | Repr::Unit
        | Repr::Token => Kind::I64,
        Repr::Struct(_) => unreachable!("flattening leaves no struct value"),
    }
}

pub fn params(function: &LirFn) -> Vec<Kind> {
    function
        .params()
        .iter()
        .map(|&var| kind(function.repr(var)))
        .collect()
}

pub fn rets(function: &LirFn) -> Vec<Kind> {
    function.rets.iter().map(|&(repr, _)| kind(repr)).collect()
}

/// 関数`function`の静的なクロージャが待つ引数の数で、その値のタグである。
pub fn value_arity(function: &LirFn) -> u16 {
    apply::arity(function, 0)
}

pub fn signature_of(function: &LirFn) -> Signature {
    tail_signature(&params(function), &rets(function))
}

/// プログラムの下ろし方。下ろし方の選択肢はここの欄にするので、足してもシグネチャは変わらない。
#[derive(Debug, Clone, Copy, Default)]
pub struct Lowering {
    /// 検査モードの下ろし方か。ヒープの物体へのインラインの読み書きの前に監査を置く
    /// (docs/spec/native.mdの「検査モード」)。
    pub checked: bool,
    /// 出どころの表を作るか (docs/spec/native.mdの「出どころの表」)。
    pub origins: bool,
}

/// 追記の前にマシンが持つもの。`lower::program`は、マシンがすでに定義した記号をもう一度定義しない
/// (docs/spec/native.mdの「関数の形」)。
pub struct Known<'a> {
    /// 記号をマシンがすでに定義したか。
    pub defined: &'a dyn Fn(&str) -> bool,
    /// 定義した記号ごとの、名前で書いたCLIFのハッシュ。debugビルドの追記するマシンだけが持つ。持つときは、すでにある
    /// 記号も下ろし直してハッシュを比べ、新しく定義する記号のハッシュを返す。
    pub hashes: Option<&'a HashMap<String, u64>>,
    /// 定義した`eml$apply$<m>`の`m`の最大。どの`m`も1からこれまで定義してある。
    pub applies: usize,
    /// 定義した`eml$pap$<r>`の`r`の最大。どの`r`も1からこれまで定義してある。
    pub adapters: u32,
}

/// 下ろしの失敗。
#[derive(Debug)]
pub enum Failure {
    Module(Box<ModuleError>),
    /// すでにある名前の関数か補助の関数が、別のシグネチャか、debugビルドでは別のコードを持つ。名前はLIRの関数ならLIRの
    /// 名前で、補助の関数ならその名前である。補助の関数のシグネチャは決まっているので、別のシグネチャはLIRの関数にだけ
    /// 起こる。
    Mismatch(String),
    /// debugビルドで、出どころの表を作るためのソースの位置がコードを変えたか、戻りアドレスが呼び出しの点の行に
    /// なかった。名前は関数の名前である (docs/spec/native.mdの「出どころの表」)。
    Origins(String),
    /// 2つの名前`first`と`second`が、ハッシュの形の記号`symbol`を共有する (docs/spec/native.mdの「記号の名前」)。
    SymbolClash {
        symbol: String,
        first: String,
        second: String,
    },
    /// Cの関数かハンドルの型`name`の記号`symbol` (関数の記号かdtorの記号) が、`eml_extern::c_symbol`の規則に反する
    /// (docs/spec/native.mdの「Cの関数の呼び出し」)。
    CSymbol {
        name: String,
        symbol: String,
        #[expect(
            dead_code,
            reason = "the JIT host reports only the name and the symbol; the AOT host reports the reason"
        )]
        error: CSymbolError,
    },
}

/// プログラムのCの関数の記号とハンドルの型のdtorの記号が、どれも`eml_extern::c_symbol`の規則を守るか。`eml_hir`は
/// ソースの宣言を同じ規則で確かめるが、lib APIで作った`Trusted`も下ろすので、どのプログラムにもここで確かめる。
pub(crate) fn c_symbols(program: &Program) -> Result<(), Failure> {
    let functions = program
        .c_functions
        .iter()
        .map(|function| (&function.name, &function.symbol));
    let dtors = program
        .c_handles
        .iter()
        .filter_map(|handle| Some((&handle.name, handle.dtor.as_ref()?)));
    for (name, symbol) in functions.chain(dtors) {
        eml_extern::c_symbol(symbol).map_err(|error| Failure::CSymbol {
            name: name.clone(),
            symbol: symbol.clone(),
            error,
        })?;
    }
    Ok(())
}

impl From<Box<ModuleError>> for Failure {
    fn from(error: Box<ModuleError>) -> Failure {
        Failure::Module(error)
    }
}

/// 関数の地点の表と出どころのダイジェストと点。補助の関数はどれも持たない。
#[derive(Default)]
struct Placed {
    sites: Vec<SiteRow>,
    /// 比べるマシンだけが求める (docs/spec/lir.mdの「追記」)。
    origins: Option<u64>,
    /// 表を求めた読み込みだけが持つ。
    points: Option<Vec<crate::origins::PointKey>>,
}

/// 下ろした本体を定義するか、すでにある記号なら比べるだけにする。
struct Definer<'k, 'a> {
    known: &'k Known<'a>,
    keep_clif: bool,
    /// 新しく定義した名前のハッシュ。`known.hashes`があるときだけ集める。
    hashes: Vec<(String, u64)>,
}

impl Definer<'_, '_> {
    /// 名前`name`の本体を下ろすか。新しい名前は下ろし、すでにある名前はdebugビルドの比べるマシンでだけ下ろす。
    fn lowers(&self, name: &str) -> bool {
        !(self.known.defined)(name) || self.known.hashes.is_some()
    }

    /// `ctx`に下ろした名前`name`の関数を、新しければ定義し、すでにあれば前のハッシュと比べて捨てる。食い違えば`reported`を
    /// 名指して断る。`reported`は、LIRの関数ならLIRの名前で、ほかの関数なら`name`である。
    #[allow(clippy::too_many_arguments)]
    fn settle<M: Module>(
        &mut self,
        module: &mut M,
        symbols: &Symbols,
        ctx: &mut Context,
        name: &str,
        reported: &str,
        id: FuncId,
        placed: Placed,
    ) -> Result<Option<Defined>, Failure> {
        let Placed {
            sites,
            origins,
            points,
        } = placed;
        let text = (self.keep_clif || self.known.hashes.is_some())
            .then(|| clif(module, symbols, &ctx.func));
        // 出どころはコードを変えないが、名前が出どころも決めるので、比べるハッシュには入れる
        // (docs/spec/lir.mdの「追記」)。補助の関数は出どころを持たない
        let hash = text.as_deref().map(|text| hash(text, origins));
        if (self.known.defined)(name) {
            module.clear_context(ctx);
            let before = self.known.hashes.and_then(|hashes| hashes.get(name));
            return match before == hash.as_ref() {
                true => Ok(None),
                false => Err(Failure::Mismatch(reported.to_string())),
            };
        }
        if let (Some(hash), Some(_)) = (hash, self.known.hashes) {
            self.hashes.push((name.to_string(), hash));
        }
        // ソースの位置はコードを変えないはずだが、debugビルドでは位置を消した写しもコンパイルして確かめる
        // (docs/spec/native.mdの「出どころの表」)。写しは、コンパイルが関数を書き換える前に取る
        let bare = (cfg!(debug_assertions) && points.is_some())
            .then(|| origin::without_origins(&ctx.func));
        module.define_function(id, ctx).map_err(Box::new)?;
        let compiled = ctx
            .compiled_code()
            .expect("a defined function has its code");
        let size = compiled.code_buffer().len();
        if let Some(bare) = bare
            && !origin::same_code_without_origins(module.isa(), bare, compiled)
        {
            return Err(Failure::Origins(name.to_string()));
        }
        let origins = match points {
            Some(points) => {
                let rows = origin::rows(compiled.buffer.get_srclocs_sorted());
                // 戻りアドレスをたどる道具が呼び出しをほかの命令と見分けられるように、debugビルドでは、どの戻りアドレスも
                // 呼び出しの点の行にあることと、記録した地点が呼び出しの命令の数だけあることを確かめる
                // (docs/spec/native.mdの「出どころの表」)
                if cfg!(debug_assertions) {
                    let sites = compiled.buffer.call_sites();
                    let returns: Vec<u32> = sites.map(|site| site.ret_addr).collect();
                    if !origin::every_call_is_recorded(&ctx.func, returns.len())
                        || !origin::calls_resolve(returns, &rows, &points)
                    {
                        return Err(Failure::Origins(name.to_string()));
                    }
                }
                Some(Table { points, rows })
            }
            None => None,
        };
        module.clear_context(ctx);
        Ok(Some(Defined {
            id,
            size: u32::try_from(size).expect("a function's code fits in 4 GiB"),
            clif: text.filter(|_| self.keep_clif),
            sites,
            origins,
        }))
    }
}

/// 名前で書いたCLIFの文と、あれば出どころのダイジェストのハッシュ。`DefaultHasher::new`は鍵が決まっているので、同じ入力は
/// いつも同じハッシュになる。
fn hash(text: &str, origins: Option<u64>) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    origins.hash(&mut hasher);
    hasher.finish()
}

/// プログラムを`module`に下ろす。マシンがすでに定義した名前は定義し直さない。関数の記号とデータの物は`symbols`を
/// 通して宣言する (docs/spec/native.mdの「記号の名前」)。巻き戻しの表は`Trusted`のものを使う
/// (docs/spec/native.mdの「巻き戻しの地点」)。
pub fn program<M: Module>(
    module: &mut M,
    symbols: &mut Symbols,
    trusted: &Trusted,
    known: &Known,
    keep_clif: bool,
    lowering: Lowering,
) -> Result<Lowered, Failure> {
    let program: &Program = trusted;
    // Cの記号を何かを宣言する前に確かめる。moduleが定義する関数 (`eml$`) とエントリ (`eml_`) の記号とCの記号が
    // 重ならないのは、この規則によるためである (docs/spec/native.mdの「Cの関数の呼び出し」)
    c_symbols(program)?;
    let mut definer = Definer {
        known,
        keep_clif,
        hashes: Vec::new(),
    };
    // `eml$raise`は、プログラムの関数より前に宣言するので、どの本体も名指せる。エントリは、コードが初めて名指したときに
    // 宣言する (`Imports::entry`)。すでにある名前を同じシグネチャで宣言し直すと、moduleは前の宣言を返す
    let raise = symbols.declare(module, names::RAISE, &unwind::raise_signature())?;
    let largest_apply = apply::largest_apply(program);
    let mut applies = Vec::new();
    for args in 1..=largest_apply {
        applies.push(symbols.declare(module, &names::apply(args), &apply::uniform(args))?);
    }
    // Cの記号はmoduleに1度だけ宣言する。dtorの記号は、そのアドレスを置くデータの物`d:<記号>`が名指す
    let mut c_functions = Vec::with_capacity(program.c_functions.len());
    for function in &program.c_functions {
        let signature = abi::c_signature_of(module, function);
        c_functions.push(declare_import(
            module,
            Import::C(&function.symbol, signature),
        )?);
    }
    for dtor in program
        .c_handles
        .iter()
        .filter_map(|handle| handle.dtor.as_ref())
    {
        let signature = abi::dtor_signature(module);
        declare_import(module, Import::C(dtor, signature))?;
    }
    let imports = Imports {
        checked: lowering.checked,
        entries: RefCell::default(),
        raise,
        applies,
        c_functions,
    };
    let mut ids = Vec::with_capacity(program.functions.len());
    for function in &program.functions {
        // すでにある名前の関数が別のシグネチャを持てば、どのビルドでも断る。`Symbols::declare`は`f:`の名前に`Hidden`を
        // 選ぶので、LIRの関数の記号はimageの中のリンクで結び付くが、imageの外からは見えない (docs/spec/native.mdの
        // 「記号の名前」)
        let id = symbols
            .declare(
                module,
                &names::function(&function.name),
                &signature_of(function),
            )
            .map_err(|failure| match failure {
                Failure::Module(error)
                    if matches!(*error, ModuleError::IncompatibleSignature(..)) =>
                {
                    Failure::Mismatch(function.name.clone())
                }
                failure => failure,
            })?;
        ids.push(id);
    }
    let mut ctx = module.make_context();
    let mut fctx = FunctionBuilderContext::new();
    let mut functions = Vec::with_capacity(ids.len());
    let mut data = Data::default();
    let mut closure_entries = ClosureEntries::default();
    let callees = Callees { program, ids };
    for ((function, &id), unwinds) in program
        .functions
        .iter()
        .zip(&callees.ids)
        .zip(trusted.unwinds())
    {
        let symbol = names::function(&function.name);
        if !definer.lowers(&symbol) {
            functions.push(None);
            continue;
        }
        ctx.func.signature = signature_of(function);
        ctx.func.name = UserFuncName::testcase(&symbol);
        let b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
        let (sites, points) = function::lower(
            b,
            module,
            symbols,
            &mut data,
            &mut closure_entries,
            &imports,
            &callees,
            id,
            function,
            unwinds,
            lowering.origins,
        );
        let origins = definer
            .known
            .hashes
            .map(|_| eml_lir::origins::digest(program, function));
        functions.push(definer.settle(
            module,
            symbols,
            &mut ctx,
            &symbol,
            &function.name,
            id,
            Placed {
                sites,
                origins,
                points,
            },
        )?);
    }
    // 関数の値のエントリは本体の下ろしの中で宣言するので、記号の重なりは、エントリを定義する前のここで返す
    symbols.clash()?;
    let mut raise = None;
    if definer.lowers(names::RAISE) {
        ctx.func.signature = unwind::raise_signature();
        ctx.func.name = UserFuncName::testcase(names::RAISE);
        let b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
        unwind::define_raise(b, module, &imports);
        raise = definer.settle(
            module,
            symbols,
            &mut ctx,
            names::RAISE,
            names::RAISE,
            imports.raise,
            Placed::default(),
        )?;
    }
    let mut closures = Vec::new();
    // どの関数の値もクロージャのエントリを持つので、エントリの待つ引数の数の最大が、関数の値の待ちうる数の最大である。
    // 下ろさなかったすでにある関数だけが名指すエントリは、前の追記が定義し、アダプタもそのとき足した
    let mut largest = 0;
    for (closure, id) in closure_entries.declared() {
        let function = program.function(closure.function);
        let args = apply::arity(function, closure.captures as usize);
        largest = largest.max(args);
        let symbol = names::closure_entry(closure.captures, &function.name);
        if !definer.lowers(&symbol) {
            continue;
        }
        let signature = abi::closure_entry_signature(function, closure.captures as usize);
        // 節の呼び出しはシグネチャを操作の表から、エントリは関数から取るので、2つは等しくなければならない。どのビルド
        // でも、エントリを定義する前に確かめる (docs/spec/native.mdの「関数の値」)
        if let Some((effect, op)) = function.clause {
            assert_eq!(
                signature,
                abi::clause_signature(program, effect, op),
                "the closure entry of `{}` does not have the signature of its operation",
                function.name
            );
        }
        ctx.func.signature = signature;
        ctx.func.name = UserFuncName::testcase(&symbol);
        let b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
        apply::define_closure_entry(b, module, &imports, &callees, closure);
        if let Some(defined) = definer.settle(
            module,
            symbols,
            &mut ctx,
            &symbol,
            &symbol,
            id,
            Placed::default(),
        )? {
            closures.push((
                closure,
                args,
                lowering
                    .checked
                    .then(|| EntrySig::closure_entry(function, closure.captures as usize)),
                defined,
            ));
        }
    }
    let mut applies = Vec::new();
    for (index, &id) in imports.applies.iter().enumerate() {
        let args = index + 1;
        let symbol = names::apply(args);
        // 補助の関数の組はいつも1から数までなので、数以下のものはすでにある (docs/spec/native.mdの「関数の値」)
        if args <= known.applies && known.hashes.is_none() {
            continue;
        }
        ctx.func.signature = apply::uniform(args);
        ctx.func.name = UserFuncName::testcase(&symbol);
        let b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
        apply::define_apply(b, module, &imports, args);
        if let Some(defined) = definer.settle(
            module,
            symbols,
            &mut ctx,
            &symbol,
            &symbol,
            id,
            Placed::default(),
        )? {
            applies.push((args, defined));
        }
    }
    let mut paps = Vec::new();
    for rest in apply::pap_rests(largest) {
        if rest <= known.adapters && known.hashes.is_none() {
            continue;
        }
        let symbol = names::pap(rest);
        let signature = apply::uniform(rest as usize);
        let id = symbols.declare(module, &symbol, &signature)?;
        ctx.func.signature = signature;
        ctx.func.name = UserFuncName::testcase(&symbol);
        let b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
        apply::define_pap_adapter(b, module, &imports, rest);
        if let Some(defined) = definer.settle(
            module,
            symbols,
            &mut ctx,
            &symbol,
            &symbol,
            id,
            Placed::default(),
        )? {
            paps.push((rest, defined));
        }
    }
    let data = data.define(module, program, known.defined)?;
    Ok(Lowered {
        functions,
        raise,
        closures,
        applies,
        paps,
        data,
        hashes: definer.hashes,
        largest_apply,
        largest_arity: largest,
    })
}

/// `func`のCLIFの文。moduleが定義する関数とデータの物を名前で書き、importを記号で書く。moduleの中の番号は宣言の順で
/// 決まり、プログラムのほかの関数と値の数で変わるが、名前はLIRの名前と値の中身だけで決まるためである
/// (docs/spec/native.mdの「関数の形」)。
/// ソースの位置は書かないので、文は出どころの表を作るかによらない (docs/spec/native.mdの「出どころの表」)。
fn clif<M: Module>(module: &M, symbols: &Symbols, func: &Function) -> String {
    let mut shown = func.clone();
    shown.srclocs.clear();
    for data in shown.dfg.ext_funcs.values_mut() {
        if let ExternalName::User(name) = data.name {
            data.name = symbol_name(module, symbols, func, name);
        }
    }
    for value in shown.global_values.values_mut() {
        if let GlobalValueData::Symbol { name, .. } = value
            && let ExternalName::User(user) = *name
        {
            *name = symbol_name(module, symbols, func, user);
        }
    }
    shown.display().to_string()
}

/// `func`が名指すmoduleの関数かデータの物`name`の、名前で書いた形。`cranelift_module`は関数を名前空間0に、データを1に
/// 置く。
fn symbol_name<M: Module>(
    module: &M,
    symbols: &Symbols,
    func: &Function,
    name: UserExternalNameRef,
) -> ExternalName {
    let user = &func.params.user_named_funcs()[name];
    let shown = match user.namespace {
        0 => {
            let id = FuncId::from_u32(user.index);
            let declaration = module.declarations().get_function_decl(id);
            let symbol = declaration.linkage_name(id);
            symbols
                .function_name(&symbol)
                .map_or_else(|| symbol.to_string(), str::to_string)
        }
        1 => symbols.data_name(DataId::from_u32(user.index)).to_string(),
        namespace => unreachable!("cranelift_module has no namespace {namespace}"),
    };
    ExternalName::testcase(shown.as_bytes())
}
