//! LIRをCLIFに下ろす。どの関数を定義するよりも前にプログラムのすべての関数と`apply`の補助の関数を宣言するので、本体は
//! それらのどれも名指せる。エントリとクロージャのエントリは、データの物と同じく下ろしたコードが初めて名指すときに宣言し、
//! クロージャのエントリは本体の後で定義する。
//! PAPのアダプタはコードが名指さず、`Image.paps`だけが指すので、関数の後に宣言して定義する (docs/spec/native.mdの「関数の形」)。
//! 最後に読み込みの入る所のthunkを定義し、`App`と`Image`の表をmoduleのデータとして書く (docs/spec/native.mdの「`Image`」)。
mod apply;
mod audit;
mod c;
mod call;
mod check;
pub mod consts;
mod data;
mod effects;
mod function;
mod guarded;
mod hoist;
pub mod names;
mod origin;
pub mod par;
mod rc;
mod root;
pub mod rows;
mod safepoint;
mod unwind;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use cranelift_codegen::Context;
use cranelift_codegen::ir::{
    ExternalName, Function, GlobalValueData, InstructionData, Signature, UserExternalName,
    UserExternalNameRef, UserFuncName,
};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{DataDescription, DataId, FuncId, Module, ModuleError};
use eml_extern::{CHandleType, CSignature, CSymbolError, ExternEffect};
use eml_lir::{Ctor, FnIdx, LayoutCtor, LirFn, Program, Repr, Shape, Trusted};
use eml_runtime::Kind;
use eml_runtime::image::NO_EFFECT;

use self::apply::{ClosureEntries, ClosureEntry};
use self::check::CDecl;
use self::consts::{Data, Datum};
use self::names::Symbols;
use crate::abi::{self, EntrySig, Import, SigWords, declare_import, tail_signature};
use crate::image::{self, DoorLoad, FnLoad, Load, Readback, Site};
use crate::origins::OriginTable;
use crate::{bridge, thunk};

pub struct Defined {
    pub id: FuncId,
    pub size: u32,
    /// コンパイルの前のCLIF。求められたときだけ残す。
    pub clif: Option<String>,
    /// 関数の位置の行 (`FnRow.sites`)。失敗を上げる文ごとに1つで、文の順である。
    pub sites: Vec<Site>,
    /// 出どころの点と行。表を求めた読み込みのプログラムの関数だけが持つ。
    pub origins: Option<OriginTable>,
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
    /// 新しく定義したthunkと、その名前。読み込みの入る所のthunkである。
    pub thunks: Vec<(String, Defined)>,
    /// 新しく定義した橋渡しの関数と、その名前。`Imports::Linked`の下ろしだけが定義する (docs/spec/native.mdの
    /// 「橋渡しの関数」)。
    pub bridges: Vec<(String, Defined)>,
    /// 読み込みの根の`App`。宣言していないので、ホストが読み取り専用の物として宣言して定義する。JITのホストは
    /// `Symbols::anonymous`で名前のない物に、組んだアプリのobjectは`Symbols::app`で`eml_app`にする。表と文字列の塊は
    /// `program`が定義した (docs/spec/native.mdの「`Image`」)。
    pub root: DataDescription,
    /// 根と表に書いた欄と、塊に置いた中身と、表の大きさ。debugビルドのJITのホストが、finalizeした根を読み戻して比べる。
    pub readback: Readback,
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
    /// 配置とコンストラクタごとの欄の位置。文ごとに作り直すと、フィールドを1つだけ読む`unpack`もフィールドの数だけ
    /// 手間がかかるので、下ろすプログラムごとに1回だけ作る。配置の番号はプログラムごとなので、REPLの入力をまたいで
    /// 持たない(docs/spec/native.mdの「データ」)。
    shapes: Vec<Vec<Shape>>,
}

impl Callees<'_> {
    fn id(&self, function: FnIdx) -> FuncId {
        self.ids[function.0 as usize]
    }

    fn shape(&self, ctor: Ctor) -> &Shape {
        &self.shapes[ctor.layout.0 as usize][ctor.tag as usize]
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
        | Repr::Mask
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
#[derive(Debug, Clone, Copy)]
pub struct Lowering {
    /// 検査モードの下ろし方か。ヒープの物体へのインラインの読み書きの前に監査を置く
    /// (docs/spec/native.mdの「検査モード」)。
    pub checked: bool,
    /// 出どころの表を作るか (docs/spec/native.mdの「出どころの表」)。
    pub origins: bool,
    /// 表がコードを変えないことを、Rustのdebugビルドで2回目のコンパイルで確かめるか。表を明示して求めた読み込みだけが
    /// 立てる。`origins`が偽なら効かない (docs/spec/native.mdの「出どころの表」)。
    pub compare: bool,
    /// 定義した関数のコンパイルの前のCLIFを`Defined.clif`に残すか。
    pub keep_clif: bool,
    /// importを誰が結ぶか。importの呼び出しを`colocated`にするかと、橋渡しの関数をmoduleに定義するかを決める
    /// (docs/spec/native.mdの「`eml_enter`」)。
    pub imports: abi::Imports,
}

/// `program`の呼び出しをまたいで残るもの。どれも名前で引く。JITのホストはマシンごとに1つ持ち、追記のたびに同じものを
/// 渡す。組んだアプリのobjectは1回で書くので、`State::default()`を渡して捨てる。`program`は、すでに定義した名前を
/// 定義し直さない (docs/spec/lir.mdの「追記」)。
#[derive(Debug, Default)]
pub struct State {
    /// moduleの記号と名前の対応。
    symbols: Symbols,
    /// 定義した関数とデータの物の名前。
    defined: HashSet<String>,
    /// 定義した名前ごとの、名前で書いたCLIFのハッシュ。比べる`State`だけが持つ。持つときは、すでにある名前も下ろし
    /// 直してハッシュを比べる。
    hashes: Option<HashMap<String, u64>>,
    /// 定義した`eml$apply$<m>`の`m`の最大。どの`m`も1からこれまで定義してある。
    applies: usize,
    /// 定義した`eml$pap$<r>`の`r`の最大。どの`r`も1からこれまで定義してある。
    adapters: u32,
    /// エフェクトの番号を名前で引く表。まだない名前に`program.effects`の順で次の番号を振る。`Image`がそれを実行系に
    /// 運ぶので、生成したコードはプログラムのエフェクトの番号を持たない (docs/spec/native.mdの「エフェクト」)。
    effects: HashMap<String, u16>,
    /// `w:`の値とエントリの行が使う署名の語。どの読み込みの語も同じ表から取る。
    words: SigWords,
    /// 知っているCの関数の宣言とハンドルの型。名前で引く。
    c_functions: HashMap<String, CDecl>,
    c_handles: HashMap<String, CHandleType>,
    /// どれかの読み込みが要したタスクの項と仕事の項の入る所。`start`、`resume`、`resume_io`、`job`の順で、足すだけで
    /// ある。後の読み込みも、そのプログラムが要さなくてもこれを書く (docs/spec/native.mdの「`Image`」)。
    doors: [Option<root::Door>; 4],
    /// 宣言の後で下ろしが失敗した。moduleが何を定義したかと`State`が食い違いうるので、`program`はもう受け付けない。
    poisoned: bool,
}

impl State {
    /// 追記を比べる`State`。定義した名前ごとにCLIFのハッシュを持ち、すでにある名前も下ろし直して比べる
    /// (docs/spec/lir.mdの「追記」)。
    pub fn comparing() -> State {
        State {
            hashes: Some(HashMap::new()),
            ..State::default()
        }
    }

    /// moduleの記号と名前の対応。
    pub fn symbols(&self) -> &Symbols {
        &self.symbols
    }

    /// ホストが自分で定義する関数 (thunk) も、同じ対応を通して宣言する (docs/spec/native.mdの「記号の名前」)。
    pub fn symbols_mut(&mut self) -> &mut Symbols {
        &mut self.symbols
    }

    /// エフェクト`name`の番号。
    pub(crate) fn effect(&self, name: &str) -> Option<u16> {
        self.effects.get(name).copied()
    }

    pub(crate) fn words(&mut self) -> &mut SigWords {
        &mut self.words
    }

    /// `state`を使えなくする。ホストが、moduleのコードを使えなくする自分の失敗で呼ぶ (`program`の約束)。
    pub fn poison(&mut self) {
        self.poisoned = true;
    }

    /// `poison`で付けた印を外す。ホストは、自分の書く段の前に`poison`を呼び、書けたときだけこれを呼ぶ。下ろしの後の
    /// panicでも`state`が使えなくなるためである (`program`の約束)。
    pub fn unpoison(&mut self) {
        self.poisoned = false;
    }

    /// `state`が使えないか。
    pub fn is_poisoned(&self) -> bool {
        self.poisoned
    }

    /// 名前`name`の本体を下ろすか。新しい名前は下ろし、すでにある名前は比べる`State`でだけ下ろす。`defined`は
    /// 呼び出しの終わりまで増えないので、1つのプログラムの中で同じ名前を2度定義すれば、moduleが断る。
    fn lowers(&self, name: &str) -> bool {
        !self.defined.contains(name) || self.hashes.is_some()
    }

    /// 確かめの済んだ`program`のエフェクトとCの宣言を覚える。
    fn learn(&mut self, program: &Program) {
        for effect in &program.effects {
            let next = self.effects.len();
            self.effects
                .entry(effect.name.clone())
                .or_insert_with(|| effect_number(next));
        }
        for function in &program.c_functions {
            self.c_functions
                .entry(function.name.clone())
                .or_insert_with(|| CDecl::new(program, function));
        }
        for handle in &program.c_handles {
            self.c_handles
                .entry(handle.name.clone())
                .or_insert_with(|| handle.clone());
        }
    }
}

/// 1つのセッションのエフェクトの数の上限。番号は0から65534である。`lower::check`がこれを超えるプログラムを断るので、
/// `effect_number`の`expect`は届かない(docs/spec/object-model.mdの「evidenceの3つの物体」)。
pub(crate) const MAX_EFFECTS: usize = u16::MAX as usize;

/// `next`番目のエフェクトの番号。
fn effect_number(next: usize) -> u16 {
    u16::try_from(next)
        .ok()
        .filter(|&e| e < u16::MAX)
        .expect("effect numbers are below 65535 (docs/spec/object-model.md)")
}

/// 下ろしの失敗。始めの9つ (`Prelude`から`Effects`まで) は、何も宣言する前の確かめの失敗で、moduleと`State`は
/// 元のままである (`changed_nothing`)。
#[derive(Debug)]
pub enum Failure {
    /// プログラムのエフェクトの表の`core.Prelude.Panic`か`std.Prelude.IO`が、`eml$raise`が呼ぶ決まった形の操作をちょうど1つ
    /// 持たない。
    Prelude {
        effect: String,
    },
    /// 実行の入口が、`float`でない結果の葉をちょうど1つ持たない。
    Entry {
        function: String,
    },
    /// 始めの関数が、`float`でない結果の葉をちょうど1つ持たない。
    Start {
        function: String,
    },
    /// タスクの項が入る`std.Async`の関数の引数か結果のReprが、`eml_extern::RuntimeEntry`の決まった形と違う。
    Door {
        function: String,
    },
    /// Cの関数かハンドルの型`name`の記号`symbol` (関数の記号かdtorの記号) が、`eml_extern::c_symbol`の規則に反する
    /// (docs/spec/native.mdの「Cの関数の呼び出し」)。
    CSymbol {
        name: String,
        symbol: String,
        error: CSymbolError,
    },
    /// すでにある名前のCの関数かハンドルの型が、前と違う宣言を持つ。
    CMismatch(String),
    /// `State`は、前の呼び出しかホストが使えなくしたもので、もう使えない。
    Poisoned,
    /// プログラムが同じ名前の関数を2つ持つ。テキストのLIRは断るが、lib APIで作った`Trusted`と、名前の
    /// ハッシュが衝突したプログラムは通りうる。
    Duplicate(String),
    /// プログラムのエフェクトを足すと、セッションのエフェクトが65535個を超える。`total`は足した後の数である
    /// (docs/spec/object-model.mdの「evidenceの3つの物体」)。
    Effects {
        total: usize,
    },
    Module(Box<ModuleError>),
    /// すでにある名前の関数か補助の関数が、別のシグネチャか、比べる`State`では別のコードを持つ。名前はLIRの関数なら
    /// LIRの名前で、補助の関数ならその名前である。補助の関数のシグネチャは決まっているので、別のシグネチャはLIRの関数
    /// にだけ起こる。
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
}

impl Failure {
    /// `Failure::Effects`の文。JITのホストもobjectを書くホストも、この文で報告する。
    pub const TOO_MANY_EFFECTS: &str = "the program takes the session past 65535 effects";

    /// 何も宣言する前の確かめの失敗か。そうなら、moduleと`State`は元のままで、後の追記もできる
    /// (docs/spec/lir.mdの「追記」)。
    pub fn changed_nothing(&self) -> bool {
        match self {
            Failure::Prelude { .. }
            | Failure::Entry { .. }
            | Failure::Start { .. }
            | Failure::Door { .. }
            | Failure::CSymbol { .. }
            | Failure::CMismatch(_)
            | Failure::Poisoned
            | Failure::Duplicate(_)
            | Failure::Effects { .. } => true,
            Failure::Module(_)
            | Failure::Mismatch(_)
            | Failure::Origins(_)
            | Failure::SymbolClash { .. } => false,
        }
    }
}

impl From<Box<ModuleError>> for Failure {
    fn from(error: Box<ModuleError>) -> Failure {
        Failure::Module(error)
    }
}

/// 関数の地点の表と出どころのダイジェストと点。補助の関数はどれも持たない。
#[derive(Default)]
struct Placed {
    sites: Vec<Site>,
    /// 比べるマシンだけが求める (docs/spec/lir.mdの「追記」)。
    origins: Option<u64>,
    /// 表を求めた読み込みだけが持つ。
    points: Option<Vec<crate::origins::PointKey>>,
    /// 定義する前に純粋な命令を入りのブロックへ移すか。プログラムの関数だけが真である
    /// (docs/spec/native.mdの「入りのブロックへの移動」)。
    hoists: bool,
}

/// 下ろした本体を定義するか、すでにある名前なら比べるだけにする。
struct Definer<'s> {
    state: &'s mut State,
    keep_clif: bool,
    imports: abi::Imports,
    /// 出どころの表の2回目のコンパイルをするか。thunkは点を持たないので偽である。
    compare: bool,
    /// この呼び出しで定義した名前。呼び出しの終わりに`state.defined`に足す。
    fresh: Vec<String>,
}

impl Definer<'_> {
    /// `ctx`に下ろした名前`name`の関数を、新しければ定義し、すでにあれば前のハッシュと比べて捨てる。食い違えば`reported`を
    /// 名指して断る。`reported`は、LIRの関数ならLIRの名前で、ほかの関数なら`name`である。
    fn settle<M: Module>(
        &mut self,
        module: &mut M,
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
            hoists,
        } = placed;
        // moduleが定義する関数への参照は、Craneliftがいつも`colocated`にする。`Linked`ではimportもリンカが同じimageに
        // 結ぶので、どの参照も`colocated`にし、PC相対の`call`で呼ぶ。これが正しいのは、importを`call`の呼ぶ先にだけ
        // 使い、importのデータの物をコードが名指さないときだけなので、debugビルドではそれを確かめる
        // (docs/spec/native.mdの「関数の形」)
        debug_assert_eq!(
            imports_named_only_as_callees(&ctx.func, |name| imported(module, name)),
            Ok(()),
            "`{name}` takes the address of an import or names imported data"
        );
        if self.imports.colocated() {
            for data in ctx.func.dfg.ext_funcs.values_mut() {
                data.colocated = true;
            }
        }
        let text = (self.keep_clif || self.state.hashes.is_some())
            .then(|| clif(module, &self.state.symbols, &ctx.func));
        // 出どころはコードを変えないが、名前が出どころも決めるので、比べるハッシュには入れる
        // (docs/spec/lir.mdの「追記」)。補助の関数は出どころを持たない
        let hash = text.as_deref().map(|text| hash(text, origins));
        if self.state.defined.contains(name) {
            module.clear_context(ctx);
            let before = self
                .state
                .hashes
                .as_ref()
                .and_then(|hashes| hashes.get(name));
            return match before == hash.as_ref() {
                true => Ok(None),
                false => Err(Failure::Mismatch(reported.to_string())),
            };
        }
        if let (Some(hash), Some(hashes)) = (hash, &mut self.state.hashes) {
            hashes.insert(name.to_string(), hash);
        }
        // 移すのはCLIFの文とハッシュを取った後で、位置を消した写しを取る前である。CLIFの文は下ろしが出したとおりの形を書き、
        // 写しは定義するものと同じ形を比べる(docs/spec/native.mdの「入りのブロックへの移動」)
        if hoists {
            hoist::hoist(&mut ctx.func);
        }
        // ソースの位置はコードを変えないはずだが、Rustのdebugビルドでは位置を消した写しもコンパイルして確かめる
        // (docs/spec/native.mdの「出どころの表」)。読む者がいるのは、表を明示して求めた読み込みだけである。
        // 写しは、コンパイルが関数を書き換える前に取る
        let bare = (cfg!(debug_assertions) && self.compare && points.is_some())
            .then(|| origin::without_origins(&ctx.func));
        module.define_function(id, ctx).map_err(Box::new)?;
        self.fresh.push(name.to_string());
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
                Some(OriginTable { points, rows })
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

/// `func`がimportを`call`の呼ぶ先にだけ使い、importのデータの物を名指さないか。`func_addr`がimportの関数を取るか、
/// 大域の値がimportのデータの物を指せば、その名前を返す。`Linked`のPC相対の参照は、共有ライブラリの記号に届かない
/// ことがあるためである (docs/spec/native.mdの「関数の形」)。`import`は、名前がimportの宣言かを答える。
fn imports_named_only_as_callees(
    func: &Function,
    import: impl Fn(&UserExternalName) -> bool,
) -> Result<(), UserExternalName> {
    let named = |name: &ExternalName| match name {
        ExternalName::User(name) => {
            let user = &func.params.user_named_funcs()[*name];
            import(user).then(|| user.clone())
        }
        _ => None,
    };
    let addresses = func
        .layout
        .blocks()
        .flat_map(|block| func.layout.block_insts(block))
        .filter_map(|inst| match func.dfg.insts[inst] {
            InstructionData::FuncAddr { func_ref, .. } => Some(&func.dfg.ext_funcs[func_ref].name),
            _ => None,
        });
    let symbols = func.global_values.values().filter_map(|value| match value {
        GlobalValueData::Symbol { name, .. } => Some(name),
        _ => None,
    });
    match addresses.chain(symbols).find_map(named) {
        Some(name) => Err(name),
        None => Ok(()),
    }
}

/// `name`がmoduleのimportの宣言か。`cranelift_module`は関数を名前空間0に、データを1に置く。
fn imported<M: Module>(module: &M, name: &UserExternalName) -> bool {
    let declarations = module.declarations();
    let linkage = match name.namespace {
        0 => {
            declarations
                .get_function_decl(FuncId::from_u32(name.index))
                .linkage
        }
        1 => {
            declarations
                .get_data_decl(DataId::from_u32(name.index))
                .linkage
        }
        namespace => unreachable!("cranelift_module has no namespace {namespace}"),
    };
    !linkage.is_definable()
}

/// 名前で書いたCLIFの文と、あれば出どころのダイジェストのハッシュ。`DefaultHasher::new`は鍵が決まっているので、同じ入力は
/// いつも同じハッシュになる。
fn hash(text: &str, origins: Option<u64>) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    origins.hash(&mut hasher);
    hasher.finish()
}

/// 何も宣言する前の、プログラムと`state`だけで決まる確かめ。`program`も最初にこれを呼ぶ。ホストは、moduleを作る
/// ことやプロセスの表に足すことの前にこれを呼ぶ。返す失敗はどれも`Failure::changed_nothing`で、`state`は元のままである。
/// 順は、使えない`state`(`Poisoned`)、関数の名前の重なり(`Duplicate`)、エフェクトの数(`Effects`)、`Prelude`の形、
/// 入口と始めの関数の結果、タスクの項が入る関数の形、Cの記号の規則、知っているCの宣言である(docs/spec/lir.mdの「追記」)。
pub fn check(program: &Program, state: &State) -> Result<(), Failure> {
    if state.poisoned {
        return Err(Failure::Poisoned);
    }
    check::program(program, state)
}

/// プログラムを`module`に下ろす。JITのホストと組んだアプリのobjectが共有する、ただ1つの入口である。`state`が
/// すでに定義した名前は定義し直さない。関数の記号とデータの物は`state`の記号の対応を通して宣言する
/// (docs/spec/native.mdの「記号の名前」)。巻き戻しの表は`Trusted`のものを使う (docs/spec/native.mdの「巻き戻しの地点」)。
///
/// 約束は次のとおりである。`check`で断れば (`Failure::changed_nothing`)、moduleと`state`は元のままで、同じ2つで続けて
/// 下ろせる。確かめの後の失敗とpanicでは、moduleは宣言か定義を途中まで持ちうる。そのとき`state`は使えなくなり、後の
/// 呼び出しは`Failure::Poisoned`で断る。ホストも、moduleのコードを使えなくする自分の失敗 (finalize、thunkの定義など) で
/// `State::poison`を呼ぶ。だから`state`が使えるかどうかは`state`だけが決め、使えない`state`のmoduleのコードを、ホストは
/// どれも使ってはならない (docs/spec/lir.mdの「追記」)。
pub fn program<M: Module>(
    module: &mut M,
    trusted: &Trusted,
    state: &mut State,
    lowering: Lowering,
) -> Result<Lowered, Failure> {
    debug_assert_eq!(
        module.isa().flags().use_colocated_libcalls(),
        lowering.imports.colocated(),
        "the module's ISA is built for the same `Imports` as the lowering"
    );
    check(trusted, state)?;
    // 下ろしの途中でpanicしても`state`が使えなくなるように、先に印を付け、下ろせたときだけ外す
    state.poisoned = true;
    let lowered = lower_program(module, trusted, state, lowering)?;
    state.poisoned = false;
    Ok(lowered)
}

/// `program`の、確かめの後の本体。
fn lower_program<M: Module>(
    module: &mut M,
    trusted: &Trusted,
    state: &mut State,
    lowering: Lowering,
) -> Result<Lowered, Failure> {
    let program: &Program = trusted;
    state.learn(program);
    let known_applies = state.applies;
    let known_adapters = state.adapters;
    let mut definer = Definer {
        state,
        keep_clif: lowering.keep_clif,
        imports: lowering.imports,
        compare: lowering.compare,
        fresh: Vec::new(),
    };
    let symbols = &mut definer.state.symbols;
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
    let shapes = program
        .layouts
        .iter()
        .map(|layout| layout.constructors.iter().map(LayoutCtor::shape).collect())
        .collect();
    let callees = Callees {
        program,
        ids,
        shapes,
    };
    for ((function, &id), unwinds) in program
        .functions
        .iter()
        .zip(&callees.ids)
        .zip(trusted.unwinds())
    {
        let symbol = names::function(&function.name);
        if !definer.state.lowers(&symbol) {
            functions.push(None);
            continue;
        }
        ctx.func.signature = signature_of(function);
        ctx.func.name = UserFuncName::testcase(&symbol);
        let b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
        let (sites, points) = function::lower(
            b,
            module,
            &mut definer.state.symbols,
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
            .state
            .hashes
            .as_ref()
            .map(|_| eml_lir::origins::digest(program, function));
        functions.push(definer.settle(
            module,
            &mut ctx,
            &symbol,
            &function.name,
            id,
            Placed {
                sites,
                origins,
                points,
                hoists: true,
            },
        )?);
    }
    // 関数の値のエントリは本体の下ろしの中で宣言するので、記号の重なりは、エントリを定義する前のここで返す
    definer.state.symbols.clash()?;
    let mut raise = None;
    if definer.state.lowers(names::RAISE) {
        ctx.func.signature = unwind::raise_signature();
        ctx.func.name = UserFuncName::testcase(names::RAISE);
        let b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
        unwind::define_raise(b, module, &imports);
        raise = definer.settle(
            module,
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
    let declared = closure_entries.declared();
    for &(closure, id) in &declared {
        let function = program.function(closure.function);
        let args = apply::arity(function, closure.captures as usize);
        largest = largest.max(args);
        let symbol = names::closure_entry(closure.captures, &function.name);
        if !definer.state.lowers(&symbol) {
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
        if let Some(defined) =
            definer.settle(module, &mut ctx, &symbol, &symbol, id, Placed::default())?
        {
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
        if args <= known_applies && definer.state.hashes.is_none() {
            continue;
        }
        ctx.func.signature = apply::uniform(args);
        ctx.func.name = UserFuncName::testcase(&symbol);
        let b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
        apply::define_apply(b, module, &imports, args);
        if let Some(defined) =
            definer.settle(module, &mut ctx, &symbol, &symbol, id, Placed::default())?
        {
            applies.push((args, defined));
        }
    }
    let mut paps = Vec::new();
    for rest in apply::pap_rests(largest) {
        if rest <= known_adapters && definer.state.hashes.is_none() {
            continue;
        }
        let symbol = names::pap(rest);
        let signature = apply::uniform(rest as usize);
        let id = definer.state.symbols.declare(module, &symbol, &signature)?;
        ctx.func.signature = signature;
        ctx.func.name = UserFuncName::testcase(&symbol);
        let b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
        apply::define_pap_adapter(b, module, &imports, rest);
        if let Some(defined) =
            definer.settle(module, &mut ctx, &symbol, &symbol, id, Placed::default())?
        {
            paps.push((rest, defined));
        }
    }
    // 入る所のthunkは、プログラムの関数と同じ定義の手順で、同じ1回のfinalizeで作る。種類の並びが同じ入る所は1つの
    // thunkを使う (docs/spec/native.mdの「`Image`」)
    let mut thunks = Vec::new();
    let mut doors = [None; 6];
    let mut settled = HashSet::new();
    for (door, plan) in doors.iter_mut().zip(root::doors(program, definer.state)) {
        let Some(plan) = plan else {
            continue;
        };
        let symbols = &mut definer.state.symbols;
        // 入る先は名前で宣言する。プログラムの関数ならすでに宣言してあり、前の読み込みだけが持つ関数なら、moduleがすでに
        // 定義した宣言を返す
        let code = symbols.declare(module, &plan.code, &plan.signature)?;
        let id = symbols.declare(module, &plan.thunk, &thunk::signature(module))?;
        if settled.insert(plan.thunk.clone()) && definer.state.lowers(&plan.thunk) {
            ctx.func.name = UserFuncName::testcase(&plan.thunk);
            thunk::build(
                module,
                &mut ctx.func,
                &mut fctx,
                &plan.params,
                &plan.rets,
                plan.unit,
            );
            if let Some(defined) = definer.settle(
                module,
                &mut ctx,
                &plan.thunk,
                &plan.thunk,
                id,
                Placed::default(),
            )? {
                thunks.push((plan.thunk.clone(), defined));
            }
        }
        *door = Some(DoorLoad {
            thunk: id,
            code,
            params: plan.words,
        });
    }
    let data = data.define(module, program, &|name| {
        definer.state.defined.contains(name)
    })?;
    let bridges = bridges(module, &mut definer, &mut ctx, &mut fctx, program, &data)?;
    let Definer { state, fresh, .. } = definer;
    let entries = code_rows(&closures, &paps, lowering.checked, state);
    let (rows, c) = root::datum_rows(
        module,
        program,
        &data,
        state,
        &imports,
        &bridges.ids,
        &declared.iter().copied().collect(),
    )?;
    // 静的なクロージャの値の物を関数ごとに1回で引けるように、先に表にする
    let values: HashMap<FnIdx, DataId> = data
        .iter()
        .filter_map(|(datum, id)| match datum {
            Datum::Fn(function) => Some((*function, *id)),
            _ => None,
        })
        .collect();
    let entry = program.function(program.entry);
    let main = program.root.map_or(entry, |root| program.function(root));
    let number =
        |effect: ExternEffect| state.effect(effect.row().name).map_or(NO_EFFECT, u32::from);
    let load = Load {
        mark: abi::declare_mark(module)?,
        functions: program
            .functions
            .iter()
            .zip(&functions)
            .enumerate()
            .filter_map(|(index, (function, defined))| {
                let defined = defined.as_ref()?;
                Some(FnLoad {
                    name: &function.name,
                    code: defined.id,
                    size: defined.size,
                    sites: &defined.sites,
                    value: values.get(&FnIdx(index as u32)).copied(),
                })
            })
            .collect(),
        files: &program.files,
        data: rows,
        paps: paps
            .iter()
            .map(|(rest, defined)| (*rest, defined.id))
            .collect(),
        entries,
        c,
        panic_effect: number(ExternEffect::Panic),
        io_effect: number(ExternEffect::Io),
        doors,
        result_rc: u32::from(root::counted(entry)),
        argv: root::words(main).max(root::words(entry)),
    };
    let emitted = image::emit(module, &mut state.symbols, &load)?;
    state.defined.extend(fresh);
    state
        .defined
        .extend(data.iter().map(|(datum, _)| datum.name(program)));
    state.applies = state.applies.max(largest_apply);
    state.adapters = state.adapters.max(u32::from(largest.saturating_sub(1)));
    Ok(Lowered {
        functions,
        raise,
        closures,
        applies,
        paps,
        thunks,
        bridges: bridges.defined,
        root: emitted.root,
        readback: emitted.readback,
    })
}

/// `blocking`のCの関数の行が呼ぶ橋渡しの関数。`CSignature`ごとに1つである。`Absolute`ではimportとして宣言し、
/// ホストがプロセスの表の橋渡しに結ぶ。`Linked`ではmoduleに`Local`の関数として定義する。runがjoinしないスレッドが
/// 戻りうるコードは、解放するJITのマシンの領域に置かず、組んだアプリのimageには置けるためである
/// (docs/spec/native.mdの「橋渡しの関数」)。
fn bridges<M: Module>(
    module: &mut M,
    definer: &mut Definer<'_>,
    ctx: &mut Context,
    fctx: &mut FunctionBuilderContext,
    program: &Program,
    data: &[(Datum, DataId)],
) -> Result<Bridges, Failure> {
    let mut bridges = HashMap::new();
    let mut defined = Vec::new();
    for (datum, _) in data {
        let Datum::C(function) = datum else {
            continue;
        };
        let signature = program.c_functions[function.0 as usize].c_signature();
        if bridges.contains_key(&signature) {
            continue;
        }
        let id = match definer.imports {
            abi::Imports::Absolute => declare_import(module, Import::Bridge(&signature))?,
            abi::Imports::Linked => {
                let name = names::bridge(&signature);
                let id =
                    definer
                        .state
                        .symbols
                        .declare(module, &name, &bridge::signature(module))?;
                if definer.state.lowers(&name) {
                    ctx.func.signature = bridge::signature(module);
                    ctx.func.name = UserFuncName::testcase(&name);
                    bridge::build(module, &mut ctx.func, fctx, &signature);
                    if let Some(bridge) =
                        definer.settle(module, ctx, &name, &name, id, Placed::default())?
                    {
                        defined.push((name, bridge));
                    }
                }
                id
            }
        };
        bridges.insert(signature, id);
    }
    Ok(Bridges {
        ids: bridges,
        defined,
    })
}

/// `bridges`が宣言した橋渡しの関数。
struct Bridges {
    /// 署名ごとの宣言。
    ids: HashMap<CSignature, FuncId>,
    /// 新しく定義したものと、その名前。
    defined: Vec<(String, Defined)>,
}

/// 検査モードの`Image.entries`の行。新しく定義した関数の値のエントリと、PAPのアダプタである。`rest`個の引数を待つ
/// アダプタは`rest`個の引数の一様な署名を持ち、`sig_word`はその語を`rest`と書くので、鍵は要らない。どの読み込みの
/// 行も、`state`の同じ表から語を取る。
fn code_rows(
    closures: &[(ClosureEntry, u16, Option<EntrySig>, Defined)],
    paps: &[(u32, Defined)],
    checked: bool,
    state: &mut State,
) -> Vec<(FuncId, u64)> {
    if !checked {
        return Vec::new();
    }
    let closures = closures.iter().map(|(_, _, sig, defined)| {
        let sig = sig
            .as_ref()
            .expect("the checked lowering signs every entry");
        (defined.id, state.words.word(sig))
    });
    let mut entries: Vec<(FuncId, u64)> = closures.collect();
    entries.extend(
        paps.iter()
            .map(|(rest, defined)| (defined.id, u64::from(*rest))),
    );
    entries
}

/// 種類の並び`params -> rets`のthunk。まだなければ定義し、定義したものを返す。ホストが、読み込みの入る所のほかに
/// 要るthunkをここで作る。`program`と同じ`state`の定義した名前を通すので、同じ名前を2度定義しない。約束は`program`と
/// 同じで、失敗とpanicは`state`を使えなくする。ホストは、成功の後でmoduleをfinalizeする (docs/spec/lir.mdの「追記」)。
pub fn lower_thunk<M: Module>(
    module: &mut M,
    state: &mut State,
    imports: abi::Imports,
    params: &[Kind],
    rets: &[Kind],
) -> Result<(FuncId, Option<Defined>), Failure> {
    debug_assert_eq!(
        module.isa().flags().use_colocated_libcalls(),
        imports.colocated(),
        "the module's ISA is built for the same `Imports` as the lowering"
    );
    if state.poisoned {
        return Err(Failure::Poisoned);
    }
    state.poisoned = true;
    let name = names::thunk(params, rets);
    let id = state
        .symbols
        .declare(module, &name, &thunk::signature(module))?;
    let mut defined = None;
    if !state.defined.contains(&name) {
        let mut ctx = module.make_context();
        let mut fctx = FunctionBuilderContext::new();
        ctx.func.name = UserFuncName::testcase(&name);
        thunk::build(module, &mut ctx.func, &mut fctx, params, rets, false);
        let mut definer = Definer {
            state,
            keep_clif: false,
            imports,
            compare: false,
            fresh: Vec::new(),
        };
        defined = definer.settle(module, &mut ctx, &name, &name, id, Placed::default())?;
        let fresh = definer.fresh;
        state.defined.extend(fresh);
    }
    state.poisoned = false;
    Ok((id, defined))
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

/// `func`が名指すmoduleの関数かデータの物`name`の、名前で書いた形。長いデータの物の名前は短い形で書く。
/// `cranelift_module`は関数を名前空間0に、データを1に置く。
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
        1 => symbols
            .shown_data_name(DataId::from_u32(user.index))
            .to_string(),
        namespace => unreachable!("cranelift_module has no namespace {namespace}"),
    };
    ExternalName::testcase(shown.as_bytes())
}

#[cfg(test)]
mod tests {
    use cranelift_codegen::cursor::{Cursor, FuncCursor};
    use cranelift_codegen::ir::{
        ExtFuncData, ExternalName, Function, GlobalValueData, InstBuilder, Signature,
        UserExternalName, UserFuncName, types,
    };
    use cranelift_codegen::isa::CallConv;

    use super::imports_named_only_as_callees;

    /// 名前空間0の添字1の関数と、名前空間1の添字1のデータの物がimportである。
    fn import(name: &UserExternalName) -> bool {
        name.index == 1
    }

    /// 添字`function`の関数のアドレスを取り、添字`data`のデータの物の大域の値を持つ関数。
    fn taking(function: u32, data: u32) -> Function {
        let mut func = Function::with_name_signature(
            UserFuncName::default(),
            Signature::new(CallConv::SystemV),
        );
        let signature = func.import_signature(Signature::new(CallConv::SystemV));
        let callee = func.declare_imported_user_function(UserExternalName::new(0, function));
        let callee = func.import_function(ExtFuncData {
            name: ExternalName::user(callee),
            signature,
            colocated: false,
            patchable: false,
        });
        let slot = func.declare_imported_user_function(UserExternalName::new(1, data));
        func.create_global_value(GlobalValueData::Symbol {
            name: ExternalName::user(slot),
            offset: 0.into(),
            colocated: false,
            tls: false,
        });
        let block = func.dfg.make_block();
        let mut cursor = FuncCursor::new(&mut func);
        cursor.insert_block(block);
        cursor.ins().func_addr(types::I64, callee);
        cursor.ins().return_(&[]);
        func
    }

    #[test]
    fn the_address_of_an_import_or_imported_data_is_refused() {
        assert_eq!(imports_named_only_as_callees(&taking(0, 0), import), Ok(()));
        assert_eq!(
            imports_named_only_as_callees(&taking(1, 0), import),
            Err(UserExternalName::new(0, 1))
        );
        assert_eq!(
            imports_named_only_as_callees(&taking(0, 1), import),
            Err(UserExternalName::new(1, 1))
        );
    }
}
