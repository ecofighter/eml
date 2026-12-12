//! JITのホスト。`NativeMachine`は、JITのmodule 1つと、そのコードとデータの領域と、ネイティブの実行系が読む`Image`の表を
//! 持つ (docs/spec/native.md の「関数の形」、docs/spec/native.md の「`Image`」)。
#![allow(unsafe_code)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use cranelift_jit::JITModule;
use cranelift_module::{FuncId, Module, ModuleError};
use eml_cabi::{Bridge, CCall, Dtor, Linked};
use eml_extern::{CFunction, CRet, CSignature, Extern, ExternEffect, ExternRef};
use eml_lir::{Program, Repr, Rhs, StmtKind, Trusted};
use eml_runtime::image::{
    CRow, CodeRow, DATUM_BIG_INT, DATUM_C, DATUM_EFFECT, DATUM_EMPTY_MUT_ARRAY, DATUM_FLOAT,
    DATUM_FN, DATUM_MASK, DATUM_SIG, DATUM_STRING, DatumRow, Door, DoorRow, Doors, Entrances,
    FnRow, Image, MaskRow, NO_EFFECT, Options, PapRow, SiteRow, Slice, Str, c_param_class,
    c_ret_class,
};
use eml_runtime::loads::Loads;
use eml_runtime::mode::{Checked, Engine, Fast};
use eml_runtime::session::Session;
use eml_runtime::{Finished, HostRef, Kind, RunConfig, RunFault, RuntimeError, Seat, Thunk};

use crate::abi::{EntrySig, SigWords, jit_builder};
use crate::bridges;
use crate::lower::consts::Datum;
use crate::lower::{self, names};
use crate::mem::IoDriver;
use crate::origins::{Builder, Origins};
use crate::thunk::{self, define_job_thunk, define_thunk};

/// マシンが定義した関数かthunkと、そのコードの範囲`[address, address + size)`。
#[derive(Debug, Clone)]
pub struct Symbol {
    pub name: String,
    pub address: *const u8,
    pub size: u32,
}

/// `load`の結果。実行の入口と始めの関数の`Program.functions`での添字と、返したマシンの印を隠して持つので、`run`は
/// ほかのマシンの`Loaded`を断る (docs/spec/native.mdの「関数の形」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Loaded {
    machine: u64,
    entry: u32,
    root: Option<u32>,
}

/// マシンの印を配る。印は`Loaded`を返したマシンを見分けるだけなので、順序づけは要らない。
static NEXT: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// 実行の入口が、`float`でない結果の葉をちょうど1つ持たない。
    Entry { function: String },
    /// 始めの関数が、`float`でない結果の葉をちょうど1つ持たない。
    Start { function: String },
    /// タスクの項が入る`Std.Async`の関数の引数か結果のReprが、`eml_extern::RuntimeEntry`の決まった形と違う。
    Door { function: String },
    /// マシンはすでに読み込みを求められた。
    Loaded,
    /// 領域が尽きた (`ModuleError::Allocation`)。文は決まった`REGION_FULL`である。
    RegionFull,
    /// ほかのCraneliftの誤りか、領域を作れなかった。
    Module(String),
    /// `Linked`がつないだCの関数とハンドルの型の宣言が、プログラムの表と違う。
    LinkMismatch,
    /// プログラムのエフェクトの表の`Prelude.Panic`か`Prelude.IO`が、`eml$raise`が呼ぶ決まった形の操作をちょうど1つ
    /// 持たない。
    Prelude { effect: String },
    /// セッションが、読み込み時の値を自分のヒープに作れなかった。文はその誤りである。セッションはヒープを失い、後の
    /// `extend`は`Unusable`を返す (docs/spec/native.mdの「セッション」)。
    Heap(String),
    /// 前の読み込みが書き始めた後に失敗したか、thunkを定義できなかったマシン (下ろしの`State`が使えない) か、ヒープを
    /// 失ったセッションには、もう読み込めない。
    Unusable,
    /// すでにある名前のCの関数かハンドルの型が、宣言、呼ぶ先、橋渡し、dtorのどれかで前と違う。何も書く前に断るので、
    /// マシンは元のままである。
    CMismatch(String),
    /// すでにある名前の関数か補助の関数が、別のシグネチャか、debugビルドでは別のコードを持つ。書き始めた後に断るので、
    /// マシンは使えなくなる。
    CodeMismatch(String),
    /// プログラムが同じ名前の関数を2つ持つ。lib APIで作った`Trusted`だけに起こる。何も書く前に断るので、マシンは
    /// 元のままである。
    Duplicate(String),
    /// debugビルドで、出どころの表を作る読み込みのコードが表を作らない読み込みのコードと違ったか、戻りアドレスが
    /// 呼び出しの点の行になかった。名前は関数の名前である。マシンは使えなくなる (docs/spec/native.mdの「出どころの表」)。
    OriginCheck(String),
    /// moduleが定義する2つの名前`first`と`second`が、ハッシュの形の記号`symbol`を共有する。マシンは使えなくなる
    /// (docs/spec/native.mdの「記号の名前」)。
    SymbolClash {
        symbol: String,
        first: String,
        second: String,
    },
    /// Cの関数かハンドルの型のdtorの記号が、`eml_extern::c_symbol`の規則に反する。ソースから作ったプログラムでは
    /// `eml_hir`が断るので、lib APIで作った`Trusted`だけに起こる。`name`は記号を持つCの関数かハンドルの型の名前で、
    /// 実行時の誤りはこれを名指す。何も書く前に断るので、マシンは元のままである (docs/spec/native.mdの
    /// 「Cの関数の呼び出し」)。
    CSymbol { name: String, symbol: String },
}

impl LoadError {
    /// `program`の読み込みか追記の誤りを、実行時の内部の誤りにする。1つの関数のせいの誤りはその関数を、ほかの誤りは
    /// 実行の入口を名指す。`execute`とREPLが使う。
    pub fn runtime_error(&self, program: &Trusted) -> RuntimeError {
        let entry = &program.function(program.entry).name;
        internal(self.function().unwrap_or(entry), self.what())
    }

    fn what(&self) -> &'static str {
        match self {
            LoadError::Entry { .. } => "the entry function does not return one word",
            LoadError::Start { .. } => "the start function does not return one word",
            LoadError::Door { .. } => "a function the runtime enters does not have its fixed shape",
            LoadError::Loaded => "a native machine loads one program",
            LoadError::RegionFull => REGION_FULL,
            LoadError::Module(_) => UNBUILT,
            LoadError::LinkMismatch => "the linked C functions are not the program's",
            LoadError::Prelude { .. } => {
                "the program's Prelude effects do not have their fixed shape"
            }
            LoadError::Heap(_) => "the session cannot build the load-time values",
            LoadError::Unusable => "the machine cannot load after a failed load or a lost heap",
            LoadError::CMismatch(_) => "a C function or handle type changed between loads",
            LoadError::CodeMismatch(_) => "the code changed between loads",
            LoadError::Duplicate(_) => "the program defines a function twice",
            LoadError::OriginCheck(_) => "the origin tables failed their check",
            LoadError::SymbolClash { .. } => "two names have one symbol",
            LoadError::CSymbol { .. } => "the C symbol of a declaration is reserved or malformed",
        }
    }

    /// 誤りが名指す関数。Cの記号の誤りでは、記号を持つCの関数かハンドルの型の名前である。プログラムの1つの関数の
    /// せいでない誤りでは`None`である。
    fn function(&self) -> Option<&str> {
        match self {
            LoadError::CSymbol { name, .. } => Some(name),
            LoadError::Entry { function }
            | LoadError::Start { function }
            | LoadError::Door { function }
            | LoadError::CMismatch(function)
            | LoadError::CodeMismatch(function)
            | LoadError::Duplicate(function)
            | LoadError::OriginCheck(function) => Some(function),
            LoadError::Loaded
            | LoadError::RegionFull
            | LoadError::Module(_)
            | LoadError::LinkMismatch
            | LoadError::Prelude { .. }
            | LoadError::Heap(_)
            | LoadError::Unusable
            | LoadError::SymbolClash { .. } => None,
        }
    }
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::CodeMismatch(name) => {
                write!(f, "the code of `{name}` changed between loads")
            }
            LoadError::CMismatch(name) => {
                write!(f, "the C declaration of `{name}` changed between loads")
            }
            LoadError::Duplicate(name) => {
                write!(f, "the program defines `{name}` twice")
            }
            LoadError::OriginCheck(name) => {
                write!(f, "the origin tables of `{name}` failed their check")
            }
            LoadError::SymbolClash {
                symbol,
                first,
                second,
            } => write!(f, "`{first}` and `{second}` have one symbol `{symbol}`"),
            LoadError::CSymbol { name, symbol } => {
                write!(
                    f,
                    "the C symbol `{symbol}` of `{name}` is reserved or malformed"
                )
            }
            error => match error.function() {
                Some(function) => write!(f, "{} in `{function}`", error.what()),
                None => f.write_str(error.what()),
            },
        }
    }
}

const REGION_FULL: &str = "the native code region is full";
const UNBUILT: &str = "the native code cannot be built";

/// `call`の引数と結果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Arg {
    I64(i64),
    F64(f64),
}

struct Function {
    name: String,
    params: Vec<Kind>,
    rets: Vec<Kind>,
    /// `call`がどの引数にも任意のビットを渡してよいか。`int`、`float`、`enum`は参照を持たない。
    scalar_params: bool,
    /// 関数は数える語を1つ返し、runがそれを手放す。
    counted: bool,
    code: *const u8,
}

/// 読み込み1つが新しく作った値のslot1つと、その行の中身。
struct Slot {
    datum: Datum,
    slot: *mut u64,
    kind: u32,
    bits: u64,
    /// 関数の値のエントリのコード。ほかの値ではnullである。
    code: *const u8,
    /// slotがこの読み込みの関数の行の静的なクロージャなら、その行の添字。
    row: Option<usize>,
    /// マスクの項目。マシンのエフェクトの番号の順である。
    items: Vec<MaskRow>,
}

/// 読み込み1つが新しく定義したものから作る`Image`の部品。
struct Parts {
    /// 新しく定義した関数の名前、コード、大きさ、位置の行。
    functions: Vec<(String, *const u8, u32, Vec<SiteRow>)>,
    /// このプログラムの位置のファイル。新しい関数の位置の行は、このプログラムが下ろしたので、この表を引く。
    files: Vec<String>,
    data: Vec<Slot>,
    paps: Vec<PapRow>,
    /// 新しく定義したクロージャのエントリのコードと署名。検査モードでだけ`Some`である。
    entries: Option<Vec<(*const u8, EntrySig)>>,
    /// この読み込みが`c:`のslotを定義する`blocking`のCの関数の宣言と、つないだ呼び出しと、結果がハンドルならその型の
    /// dtor。slotの順で、`DATUM_C`の行の`bits`がその添字である。
    c: Vec<(CFunction, CCall, Option<Dtor>)>,
    /// `Prelude.Panic`と`Prelude.IO`のマシンの番号か`NO_EFFECT`。
    raise_effects: (u32, u32),
}

/// 読み込み1つの表。`image`は`files`、`rows`、`data`、`masks`、`paps`、`c_rows`と、各関数の位置の行と各値の文字列と各Cの
/// 関数の名前と類の番号の中を指す。どれも`new`の後で変わらず、`Vec`を動かしてもその要素は動かない。`data`のslotは
/// moduleのデータの物を指す。
struct Tables {
    _sites: Vec<Vec<SiteRow>>,
    _names: Vec<String>,
    _files: Vec<String>,
    _file_rows: Vec<Str>,
    _rows: Vec<FnRow>,
    _data: Vec<Datum>,
    _datum_rows: Vec<DatumRow>,
    _masks: Vec<Vec<MaskRow>>,
    _paps: Vec<PapRow>,
    _entries: Vec<CodeRow>,
    /// `c_rows`が指す、Cの関数の名前と引数の類の番号。
    _c_parts: Vec<(String, Vec<u8>)>,
    _c_rows: Vec<CRow>,
    image: Image,
}

impl Tables {
    /// `words`はマシンの署名の語の表で、`Image.entries`の行と、どの読み込みの`w:`のslotも同じ表から語を取る。
    fn new(parts: Parts, words: &mut SigWords) -> Tables {
        let Parts {
            functions,
            files,
            data,
            paps,
            entries,
            c,
            raise_effects,
        } = parts;
        let entries: Vec<CodeRow> = match &entries {
            // `rest`個の引数を待つPAPのアダプタは`rest`個の引数の一様な署名を持ち、`sig_word`はその語を`rest`と書くので、
            // 鍵は要らない
            Some(closures) => closures
                .iter()
                .map(|(code, sig)| CodeRow {
                    code: *code,
                    sig: words.word(sig),
                })
                .chain(paps.iter().map(|pap| CodeRow {
                    code: pap.code,
                    sig: u64::from(pap.rest),
                }))
                .collect(),
            None => Vec::new(),
        };

        let c_parts: Vec<(String, Vec<u8>)> = c
            .iter()
            .map(|(function, ..)| {
                let classes = function.params.iter().map(|&param| c_param_class(param));
                (function.name.clone(), classes.collect())
            })
            .collect();
        let c_rows: Vec<CRow> = c
            .iter()
            .zip(&c_parts)
            .map(|((function, call, dtor), (name, classes))| CRow {
                name: Str::new(name),
                params: Slice::new(classes),
                ret: c_ret_class(function.ret),
                call: *call,
                dtor: *dtor,
            })
            .collect();
        let file_rows: Vec<Str> = files.iter().map(|file| Str::new(file)).collect();
        let (names, sites): (Vec<String>, Vec<Vec<SiteRow>>) = functions
            .iter()
            .map(|(name, _, _, sites)| (name.clone(), sites.clone()))
            .unzip();
        let mut rows: Vec<FnRow> = functions
            .iter()
            .zip(&names)
            .zip(&sites)
            .map(|((&(_, code, size, _), name), sites)| FnRow {
                name: Str::new(name),
                code,
                size,
                sites: Slice::new(sites),
                value: std::ptr::null_mut(),
            })
            .collect();
        let mut masks = Vec::with_capacity(data.len());
        let mut kept = Vec::with_capacity(data.len());
        let mut datum_rows = Vec::with_capacity(data.len());
        for slot in data {
            if let Some(row) = slot.row {
                rows[row].value = slot.slot;
            }
            masks.push(slot.items);
            kept.push((slot.datum, slot.kind, slot.bits, slot.code, slot.slot));
        }
        for ((datum, kind, bits, code, slot), items) in kept.iter().zip(&masks) {
            let text = match datum {
                Datum::String(text) => text.as_str(),
                _ => "",
            };
            datum_rows.push(DatumRow {
                kind: *kind,
                bits: *bits,
                text: Str::new(text),
                code: *code,
                slot: *slot,
                items: Slice::new(items),
            });
        }
        let image = Image {
            functions: Slice::new(&rows),
            files: Slice::new(&file_rows),
            data: Slice::new(&datum_rows),
            paps: Slice::new(&paps),
            entries: Slice::new(&entries),
            c: Slice::new(&c_rows),
            panic_effect: raise_effects.0,
            io_effect: raise_effects.1,
        };
        Tables {
            _sites: sites,
            _names: names,
            _files: files,
            _file_rows: file_rows,
            _rows: rows,
            _data: kept.into_iter().map(|(datum, ..)| datum).collect(),
            _datum_rows: datum_rows,
            _masks: masks,
            _paps: paps,
            _entries: entries,
            _c_parts: c_parts,
            _c_rows: c_rows,
            image,
        }
    }
}

/// マシンが知っているCの関数1つ。つないだ呼ぶ先と、結果のハンドルの型のdtorの番地は、後の追記が比べる。宣言は
/// `lower::program`が`State`で比べる。橋渡しは比べない。署名ごとにプロセスに1つで、宣言が同じなら同じものである
/// (docs/spec/native.mdの「橋渡しの関数」)。
struct KnownC {
    callee: usize,
    dtor: Option<usize>,
}

/// マシンが知っているハンドルの型1つの、dtorの番地である。
struct KnownHandle {
    dtor: Option<usize>,
}

/// `program`のCの記号と、`linked`がそれを解決したアドレスと、宣言の名前。関数の呼ぶ先、次にハンドルの型のdtorである。
/// `linked`は`fits`を満たす。
fn c_items<'p>(
    program: &'p Program,
    linked: &'p Linked,
) -> impl Iterator<Item = (&'p String, usize, &'p String)> {
    let functions = program
        .c_functions
        .iter()
        .zip(linked.callees())
        .map(|(function, callee)| (&function.symbol, callee.expose_provenance(), &function.name));
    let dtors = program
        .c_handles
        .iter()
        .zip(linked.dtors())
        .filter_map(|(handle, &dtor)| {
            let address = (dtor? as *const u8).expose_provenance();
            Some((handle.dtor.as_ref()?, address, &handle.name))
        });
    functions.chain(dtors)
}

/// `program`のCの記号ごとのアドレス。同じ記号が2つのアドレスに解決していれば`None`である。`linked`は`fits`を満たす
/// (docs/spec/native.mdの「Cの関数の呼び出し」)。
fn c_addresses(program: &Program, linked: &Linked) -> Option<HashMap<String, usize>> {
    let mut addresses = HashMap::new();
    for (symbol, address, _) in c_items(program, linked) {
        if *addresses.entry(symbol.clone()).or_insert(address) != address {
            return None;
        }
    }
    Some(addresses)
}

/// `program`のCの関数ごとの橋渡し。`blocking`の関数だけが持つ。橋渡しはJITのホストの表のもので、どのマシンの
/// 領域にもない (docs/spec/native.mdの「橋渡しの関数」)。
fn c_bridges(program: &Program) -> Result<Vec<Option<Bridge>>, &'static str> {
    let blocking: Vec<CSignature> = program
        .c_functions
        .iter()
        .filter(|function| function.blocking)
        .map(CFunction::c_signature)
        .collect();
    let mut made = bridges::get(&blocking)?.into_iter();
    Ok(program
        .c_functions
        .iter()
        .map(|function| match function.blocking {
            true => made.next(),
            false => None,
        })
        .collect())
}

/// `program`のCの関数`index`の結果のハンドルの型のdtor。`linked`は`fits`を満たす。
fn c_dtor(program: &Program, linked: &Linked, index: usize) -> Option<Dtor> {
    match program.c_functions[index].ret {
        CRet::Handle(handle) => linked.dtors()[handle.0 as usize],
        _ => None,
    }
}

/// JITのホスト。マシン1つがmodule 1つと領域1つを持ち、最初の読み込みで作り、マシンが終わるときに`close`でも`Drop`でも
/// 返す。マシンのworkerはそれを共有し、プロセス全体のmoduleはない。追記するマシンは、読み込みごとに、まだない名前の
/// ものだけを同じmoduleに定義し、読み込みの表を足す (docs/spec/native.md の「関数の形」、docs/spec/lir.mdの「追記」)。
pub struct NativeMachine {
    /// このマシンの印。`Loaded`に入れ、`run`が自分の返した`Loaded`かを見分ける。
    id: u64,
    config: RunConfig,
    host: HostRef,
    keep_clif: bool,
    /// `load`を呼んだか。`load`は1回だけ読み込む。
    asked: bool,
    module: Option<JITModule>,
    /// 関数の記録。名前ごとに1つで、追記はすでにある名前の添字を変えない。`Loaded`はこの添字を持つ。
    functions: Vec<Function>,
    by_name: HashMap<String, u32>,
    /// マシンが定義した記号と、そのコードかデータの物の番地。
    addresses: HashMap<String, usize>,
    /// 知っているCの関数とハンドルの型。名前で引く。
    c_functions: HashMap<String, KnownC>,
    c_handles: HashMap<String, KnownHandle>,
    /// Cの関数の呼ぶ先とdtorの記号の番地。moduleの外の記号を引く関数がこれを読み、追記が新しい名前を足す。
    c_symbols: Arc<Mutex<HashMap<String, usize>>>,
    /// 読み込みごとの表。足すだけで、動かさず変えない。
    tables: Vec<Tables>,
    /// runが読む読み込みの列。`tables`の`Image`を持つ。
    loads: Loads,
    thunks: HashMap<(Vec<Kind>, Vec<Kind>), Thunk>,
    /// タスクの項が入る所。`DOORS`の順で、その関数を持つプログラムを初めて読み込んだときに作る。
    doors: [Option<Door>; 3],
    /// 取られた`par`の右の子が入る所。`par`か`compute`の仕事を持つプログラムを初めて読み込んだときに作る。
    job: Option<Door>,
    clif: HashMap<String, String>,
    symbols: Vec<Symbol>,
    /// 下ろしの呼び出しをまたいで残るもの。moduleとともに、追記をまたいで持つ。
    state: lower::State,
    /// 読み込みごとの出どころの表。設定が求めたときだけ、成功した読み込みの順に足す。
    origins: Vec<Origins>,
    /// `with_driver`が渡したworker 0のdriver。次のrunが持っていく。
    driver: Option<Box<dyn IoDriver>>,
}

impl NativeMachine {
    /// 分かれた席でrunするマシン。呼ぶスレッドはメインのworkerで、worker 0は`Options.stack`のスレッドで動く
    /// (docs/spec/native.mdの「実行の始めと終わり」)。
    pub fn new(config: &RunConfig, host: HostRef) -> NativeMachine {
        NativeMachine::make(config, host, None)
    }

    /// 次のrunでworker 0のdriverを`driver`にするマシン。そのrunは合わせた席でworkerを1つ持ち、呼ぶスレッドがworker 0で
    /// ある。呼ぶスレッドのスタックは、`base`と`top`の間に4 MiBより多く持たなければならず、そうでなければrunは何も
    /// 動かさずに誤りで終わる (docs/spec/native.mdの「実行の始めと終わり」)。driverを持っていったrunの後のrunは、そのrunが
    /// 断られたとき (呼ぶスレッドが小さすぎるか、workerが2つ以上のとき) も、設定の時計で、分かれた席で流れる。
    ///
    /// # Safety
    ///
    /// `driver`はR-3の全体を守る。自分がしたことだけを報告し、貸されたbufferにはその操作の間だけ触れる
    /// (docs/spec/lir.mdの「エンジンの約束」)。
    pub unsafe fn with_driver(
        config: &RunConfig,
        host: HostRef,
        driver: Box<dyn IoDriver>,
    ) -> NativeMachine {
        NativeMachine::make(config, host, Some(driver))
    }

    fn make(config: &RunConfig, host: HostRef, driver: Option<Box<dyn IoDriver>>) -> NativeMachine {
        NativeMachine {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            config: config.clone(),
            driver,
            host,
            keep_clif: false,
            asked: false,
            module: None,
            functions: Vec::new(),
            by_name: HashMap::new(),
            addresses: HashMap::new(),
            c_functions: HashMap::new(),
            c_handles: HashMap::new(),
            c_symbols: Arc::default(),
            tables: Vec::new(),
            loads: Loads::new(),
            thunks: HashMap::new(),
            doors: [None; 3],
            job: None,
            clif: HashMap::new(),
            symbols: Vec::new(),
            state: lower::State::default(),
            origins: Vec::new(),
        }
    }

    /// セッションのマシン。debugビルドでは、定義した記号ごとにCLIFのハッシュを持ち、追記のたびにすでにある記号を
    /// 比べる。releaseビルドはすでにある記号を下ろさない (docs/spec/lir.mdの「追記」)。
    pub(crate) fn for_session(config: &RunConfig, host: HostRef) -> NativeMachine {
        let mut machine = NativeMachine::make(config, host, None);
        if cfg!(debug_assertions) {
            machine.state = lower::State::comparing();
        }
        machine
    }

    /// 読み込むどの関数のCLIFも`clif`のために残すマシン。
    #[doc(hidden)]
    pub fn new_with_clif(config: &RunConfig, host: HostRef) -> NativeMachine {
        let mut machine = NativeMachine::new(config, host);
        machine.keep_clif = true;
        machine
    }

    /// `program`のすべての関数をコンパイルする。マシンは1回だけ読み込むので、2回目の呼び出しは、1回目が失敗していても
    /// `LoadError::Loaded`を返す。追記するのは`NativeSession::extend`だけである。`load`は`program`を信頼する。その約束は
    /// `Trusted`を作った側が負う (docs/spec/lir.mdの「エンジンの約束」)。速いモードのネイティブのコードは実行時に何も
    /// 確かめず、検査モードのコードは監査で確かめる (docs/spec/native.mdの「関数の形」「検査モード」)。巻き戻しの表は
    /// `Trusted`のものを使う。`Trusted`は、すでにverifierを通ったものか、P6の下で作ったものである。`linked`は
    /// プログラムのCの関数をつないだ結果で、その宣言がプログラムの表と違えば、何も作らずに`LoadError::LinkMismatch`を返す。
    pub fn load(&mut self, program: &Trusted, linked: &Linked) -> Result<Loaded, LoadError> {
        if std::mem::replace(&mut self.asked, true) {
            return Err(LoadError::Loaded);
        }
        let (loaded, origins) = self.append(program, linked)?;
        self.keep_origins(origins);
        Ok(loaded)
    }

    /// `program`のうち、マシンがまだ定義していない名前のものを定義し、新しく定義したものの表を読み込みの列に足す。
    /// 表を求めた設定では、この読み込みの出どころの表も返す。何かを書く前に、下ろしの確かめ (`lower::check`)、
    /// `Linked`の形、知っている名前のCの関数とハンドルの型のアドレスの順に確かめ、それから橋渡しを取ってmoduleを作る。
    /// そこまでで断れば、マシンは元のままで、後の追記もできる。書き始めた後の誤りはマシンを使えなくする
    /// (docs/spec/lir.mdの「追記」)。
    pub(crate) fn append(
        &mut self,
        program: &Trusted,
        linked: &Linked,
    ) -> Result<(Loaded, Option<Origins>), LoadError> {
        if self.is_spent() {
            return Err(LoadError::Unusable);
        }
        // 下ろしの確かめを、moduleを作ることと、橋渡しをプロセスの表に足すことの前にする。断ったプログラムは何も残さず、
        // マシンは元のままである (docs/spec/lir.mdの「追記」)
        lower::check(program, &self.state).map_err(load_error)?;
        // Cの記号の名前空間はプログラムに1つなので、同じ記号はどの宣言でも1つのアドレスに解決している
        if !linked.fits(&program.c_functions, &program.c_handles)
            || c_addresses(program, linked).is_none()
        {
            return Err(LoadError::LinkMismatch);
        }
        self.compare_c(program, linked)?;
        // 橋渡しは、何かを書く前に、マシンの外の表から取る。作れなければマシンは元のままである
        // (docs/spec/native.mdの「橋渡しの関数」)
        let bridges = c_bridges(program).map_err(|reason| LoadError::Module(reason.to_string()))?;
        let checked = self.checked();
        if self.module.is_none() {
            self.module = Some(self.module_for(checked)?);
        }
        let module = self
            .module
            .as_mut()
            .expect("the module is made before writing");
        let lowering = lower::Lowering {
            checked,
            origins: self.config.origins,
            keep_clif: self.keep_clif,
        };
        // 下ろしは上と同じ確かめをもう一度する。確かめの後の失敗では、下ろしが`State`を使えなくする
        let lowered =
            lower::program(module, program, &mut self.state, lowering).map_err(load_error)?;
        let written = self.write(program, linked, &bridges, lowered);
        if written.is_err() {
            self.state.poison();
        }
        written
    }

    /// 知っている名前のCの関数とハンドルの型を、呼ぶ先とdtorの番地ごとに比べる。宣言は、この前に`lower::check`が
    /// 比べた。
    /// どのビルドでも、何かを書く前に比べる。生成したコードはCの関数を記号の名前だけで名指し、記号は最初の呼ぶ先に
    /// 解決したままなので、違えば後の読み込みのコードが別の関数を呼ぶことになる (docs/spec/native.mdの
    /// 「Cの関数の呼び出し」)。
    fn compare_c(&self, program: &Program, linked: &Linked) -> Result<(), LoadError> {
        for (handle, dtor) in program.c_handles.iter().zip(linked.dtors()) {
            let Some(known) = self.c_handles.get(&handle.name) else {
                continue;
            };
            if known.dtor != dtor.map(|dtor| dtor as usize) {
                return Err(LoadError::CMismatch(handle.name.clone()));
            }
        }
        for (index, (function, callee)) in
            program.c_functions.iter().zip(linked.callees()).enumerate()
        {
            let Some(known) = self.c_functions.get(&function.name) else {
                continue;
            };
            let dtor = c_dtor(program, linked, index).map(|dtor| dtor as usize);
            if known.callee != callee.addr() || known.dtor != dtor {
                return Err(LoadError::CMismatch(function.name.clone()));
            }
        }
        // 前の読み込みが表に足した記号は、そのアドレスのままである。生成したコードは記号だけを名指すので、別の
        // アドレスに解決した記号を受け付ければ、後の読み込みのコードが前のアドレスを呼ぶことになる
        let symbols = self
            .c_symbols
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for (symbol, address, name) in c_items(program, linked) {
            if symbols.get(symbol).is_some_and(|&known| known != address) {
                return Err(LoadError::CMismatch(name.clone()));
            }
        }
        Ok(())
    }

    /// マシンのmodule。moduleの外の記号は、Cの関数の表、モードのエントリの表、既定の`dlsym`の順に引く。ビルダーは後から
    /// 渡した引く関数を先に試す。Cの記号は`builder.symbol`で登録せず、追記が足していく表を1つの関数で引く。ビルダーの
    /// 表はmoduleを作った後に足せないためである (docs/spec/native.mdの「Cの関数の呼び出し」)。
    fn module_for(&self, checked: bool) -> Result<JITModule, LoadError> {
        let mut builder = jit_builder().map_err(|error| LoadError::Module(error.to_string()))?;
        builder.symbol_lookup_fn(if checked {
            Box::new(entry_address::<Checked>)
        } else {
            Box::new(entry_address::<Fast>)
        });
        let symbols = Arc::clone(&self.c_symbols);
        builder.symbol_lookup_fn(Box::new(move |name| {
            let symbols = symbols.lock().unwrap_or_else(PoisonError::into_inner);
            symbols
                .get(name)
                .map(|&address| std::ptr::with_exposed_provenance(address))
        }));
        Ok(JITModule::new(builder))
    }

    /// 追記の書く段。下ろしが済んだ後で、ここからの誤りはマシンを使えなくする。
    fn write(
        &mut self,
        program: &Trusted,
        linked: &Linked,
        bridges: &[Option<Bridge>],
        lowered: lower::Lowered,
    ) -> Result<(Loaded, Option<Origins>), LoadError> {
        let checked = self.checked();
        // `fits`が成り立ったので、`Linked`の約束により、どの呼ぶ先もそのCの関数の宣言の記号を解決した関数で、どのdtorも
        // そのハンドルの型の宣言のdtorである。知っている名前は`compare_c`と下ろしが同じ値と確かめた。生成したコードは、
        // それらを記号の名前でだけ名指す (docs/spec/native.md の「Cの関数の呼び出し」)
        let fresh_c: Vec<bool> = program
            .c_functions
            .iter()
            .map(|function| !self.c_functions.contains_key(&function.name))
            .collect();
        // 下ろしが`Door`の形を確かめた
        let doors = lower::DOORS.map(|entry| lower::door_function(program, entry));
        // `Door`のthunkはプログラムの関数と同じ1回のfinalizeで作る。種類の並びが同じ`Door`は1つのthunkを使う
        let mut door_kinds: Vec<(Vec<Kind>, Vec<Kind>)> = Vec::new();
        for (slot, door) in self.doors.iter().zip(&doors) {
            if let (None, Some((index, _))) = (slot, door) {
                let function = &program.functions[*index];
                let kinds = (lower::params(function), lower::rets(function));
                if !self.thunks.contains_key(&kinds) && !door_kinds.contains(&kinds) {
                    door_kinds.push(kinds);
                }
            }
        }
        // 仕事の項は、`par`の右の子と`compute`の仕事の閉包に入る (docs/spec/native.mdの「`Image`」)
        let jobs = self.job.is_none() && (program.forks() || submits_jobs(program));
        let module = self
            .module
            .as_mut()
            .expect("the module is made before writing");
        let declared = self.state.symbols_mut();
        // Cの記号は、下ろしが`eml_extern::c_symbol`の規則で確かめた後で表に足す。表はエントリの表より先に引くので、
        // 規則が`eml_`で始まる記号を断ることで、Cの記号がエントリを隠すことはない。記号はプログラムに1つの名前空間で、
        // `c_addresses`が、どの記号も1つのアドレスに解決したことを確かめてある
        {
            let mut symbols = self
                .c_symbols
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            for (symbol, address) in c_addresses(program, linked).unwrap_or_default() {
                symbols.entry(symbol).or_insert(address);
            }
        }
        let defined = (|| {
            let thunks = door_kinds
                .iter()
                .map(|(params, rets)| {
                    let name = names::thunk(params, rets);
                    let id = declare_thunk(module, declared, &name)?;
                    let size = define_thunk(module, id, params, rets)?;
                    Ok((name, (id, size)))
                })
                .collect::<Result<Vec<_>, lower::Failure>>()?;
            let job = match jobs {
                true => {
                    let id = declare_thunk(module, declared, names::JOB_THUNK)?;
                    Some((id, define_job_thunk(module, id)?))
                }
                false => None,
            };
            module.finalize_definitions().map_err(Box::new)?;
            Ok((thunks, job))
        })();
        let (thunks, job) = defined.map_err(load_error)?;
        let module = self
            .module
            .as_ref()
            .expect("the module is made before writing");
        for ((params, rets), (name, (id, size))) in door_kinds.into_iter().zip(thunks) {
            let address = module.get_finalized_function(id);
            self.symbols.push(Symbol {
                name,
                address,
                size,
            });
            // SAFETY: `define_thunk`が定義し、moduleはfinalizeしてある
            self.thunks
                .insert((params, rets), unsafe { thunk_at(address) });
        }
        let job = job.map(|(id, size)| {
            let address = module.get_finalized_function(id);
            self.symbols.push(Symbol {
                name: names::JOB_THUNK.to_string(),
                address,
                size,
            });
            // SAFETY: `define_job_thunk`が定義し、moduleはfinalizeしてある
            unsafe { thunk_at(address) }
        });
        // 新しく定義した記号。名前、`clif`の鍵、CLIF、番地、大きさである
        let mut new: Vec<(String, String, Option<String>, *const u8, u32)> = Vec::new();
        if let Some(raise) = lowered.raise {
            let name = names::RAISE.to_string();
            let address = module.get_finalized_function(raise.id);
            new.push((name.clone(), name, raise.clif, address, raise.size));
        }
        // プログラムの関数の`FnIdx`ごとの、この読み込みの関数の行の添字。すでにある関数は行を持たない
        let mut fn_rows: Vec<Option<usize>> = vec![None; program.functions.len()];
        let mut functions = Vec::new();
        let mut origins = self.config.origins.then(|| Builder::new(program));
        for (index, (function, lowered)) in
            program.functions.iter().zip(lowered.functions).enumerate()
        {
            let Some(defined) = lowered else {
                continue;
            };
            let code = module.get_finalized_function(defined.id);
            if let (Some(origins), Some(table)) = (&mut origins, defined.origins) {
                origins.add(names::function(&function.name), function, table);
            }
            new.push((
                names::function(&function.name),
                function.name.clone(),
                defined.clif,
                code,
                defined.size,
            ));
            let scalar = |&var: &eml_lir::VarId| {
                matches!(function.repr(var), Repr::Int | Repr::Float | Repr::Enum)
            };
            self.by_name
                .insert(function.name.clone(), self.functions.len() as u32);
            self.functions.push(Function {
                name: function.name.clone(),
                params: lower::params(function),
                rets: lower::rets(function),
                scalar_params: function.params().iter().all(scalar),
                counted: matches!(&function.rets[..], [(repr, _)] if repr.is_rc()),
                code,
            });
            fn_rows[index] = Some(functions.len());
            functions.push((function.name.clone(), code, defined.size, defined.sites));
        }
        let mut entries = Vec::new();
        for (closure, _, sig, defined) in lowered.closures {
            let code = module.get_finalized_function(defined.id);
            if let Some(sig) = sig {
                entries.push((code, sig));
            }
            let name =
                names::closure_entry(closure.captures, &program.function(closure.function).name);
            new.push((name.clone(), name, defined.clif, code, defined.size));
        }
        for (args, defined) in lowered.applies {
            let name = names::apply(args);
            let address = module.get_finalized_function(defined.id);
            new.push((name.clone(), name, defined.clif, address, defined.size));
        }
        let mut paps = Vec::with_capacity(lowered.paps.len());
        for (rest, defined) in lowered.paps {
            let code = module.get_finalized_function(defined.id);
            let name = names::pap(rest);
            new.push((name.clone(), name, defined.clif, code, defined.size));
            paps.push(PapRow { rest, code });
        }
        // どの値のslotも、moduleが定義した8バイトの書けるデータの物で、領域とともにマシンが終わるまで生きる。`keep`の
        // バイトの物はslotを持たないが、その記号も定義した名前に入れ、後の追記が定義し直さないようにする
        let mut data: Vec<(Datum, *mut u64)> = Vec::new();
        for (datum, id) in lowered.data {
            let (slot, _) = module.get_finalized_data(id);
            if datum.loaded() {
                data.push((datum, slot.cast_mut().cast::<u64>()));
            } else {
                self.addresses.insert(datum.name(program), slot.addr());
            }
        }
        for (name, key, clif, address, size) in new {
            self.addresses.insert(name.clone(), address.addr());
            if let Some(clif) = clif {
                self.clif.insert(key, clif);
            }
            self.symbols.push(Symbol {
                name,
                address,
                size,
            });
        }
        // この読み込みが`c:`のslotを定義するCの関数は、この読み込みの`Image.c`の行を持ち、slotの`bits`はその添字である
        let mut c = Vec::new();
        let slots: Vec<Slot> = data
            .into_iter()
            .map(|(datum, slot)| {
                self.addresses.insert(datum.name(program), slot.addr());
                if let Datum::C(id) = datum {
                    let index = id.0 as usize;
                    let call = CCall {
                        bridge: bridges[index].expect("a `c:` slot is a blocking function's"),
                        callee: linked.callees()[index],
                    };
                    let dtor = c_dtor(program, linked, index);
                    c.push((program.c_functions[index].clone(), call, dtor));
                }
                self.slot(program, datum, slot, &fn_rows, c.len())
            })
            .collect();
        let machine_number = |effect: ExternEffect| {
            self.state
                .effect(effect.row().name)
                .map_or(NO_EFFECT, u32::from)
        };
        let raise_effects = (
            machine_number(ExternEffect::Panic),
            machine_number(ExternEffect::Io),
        );
        let parts = Parts {
            functions,
            files: program.files.clone(),
            data: slots,
            paps,
            entries: checked.then_some(entries),
            c,
            raise_effects,
        };
        let tables = Tables::new(parts, self.state.words());
        for (index, function) in program.c_functions.iter().enumerate() {
            if !fresh_c[index] {
                continue;
            }
            self.c_functions.insert(
                function.name.clone(),
                KnownC {
                    callee: linked.callees()[index].addr(),
                    dtor: c_dtor(program, linked, index).map(|dtor| dtor as usize),
                },
            );
        }
        for (handle, dtor) in program.c_handles.iter().zip(linked.dtors()) {
            self.c_handles
                .entry(handle.name.clone())
                .or_insert_with(|| KnownHandle {
                    dtor: dtor.map(|dtor| dtor as usize),
                });
        }
        self.tables.push(tables);
        let image = &self.tables.last().expect("the tables are pushed").image;
        // SAFETY: `image`の表は`self.tables`のもので、マシンが終わるまで動かず変わらない。`loads`もマシンとともに終わる。
        // どの`Str`も`String`から作る
        unsafe { self.loads.push(image) };
        // `job`の`Door`の`code`は`eml$apply$1`で、最初の追記が定義し、マシンが終わるまである。`par`の右の子も`compute`の
        // 仕事も、`()`を1つ待つ閉包である
        if let Some(thunk) = job {
            self.job = Some(Door {
                thunk,
                code: std::ptr::with_exposed_provenance(self.addresses[&names::apply(1)]),
                params: 1,
            });
        }
        // `Door`の`code`は、`DOORS`の関数をコンパイルしたもので、そのthunkは上で作った、関数の種類の並びのものである
        for (slot, door) in self.doors.iter_mut().zip(doors) {
            if let (None, Some((index, _))) = (&slot, door) {
                let function =
                    &self.functions[self.by_name[&program.functions[index].name] as usize];
                *slot = Some(Door {
                    thunk: self.thunks[&(function.params.clone(), function.rets.clone())],
                    code: function.code,
                    params: function.params.len() as u32,
                });
            }
        }
        let index = |function: eml_lir::FnIdx| self.by_name[&program.function(function).name];
        let loaded = Loaded {
            machine: self.id,
            entry: index(program.entry),
            root: program.root.map(index),
        };
        Ok((loaded, origins.map(Builder::finish)))
    }

    /// この読み込みが新しく作った値`datum`のslotの行。`fn_rows`は、プログラムの関数ごとの、この読み込みの行の添字である。
    /// `c_rows`は、ここまでにこの読み込みの`Image.c`に足した行の数で、`DATUM_C`の値の行はその最後の行を指す。
    fn slot(
        &mut self,
        program: &Program,
        datum: Datum,
        slot: *mut u64,
        fn_rows: &[Option<usize>],
        c_rows: usize,
    ) -> Slot {
        let number = |effect: u32| {
            self.state
                .effect(&program.effects[effect as usize].name)
                .expect("the lowering numbers every effect of the program")
        };
        let mut row = Slot {
            datum: Datum::EmptyMutArray,
            slot,
            kind: DATUM_EMPTY_MUT_ARRAY,
            bits: 0,
            code: std::ptr::null(),
            row: None,
            items: Vec::new(),
        };
        match &datum {
            Datum::String(_) => row.kind = DATUM_STRING,
            Datum::BigInt(n) => (row.kind, row.bits) = (DATUM_BIG_INT, *n as u64),
            Datum::Float(bits) => (row.kind, row.bits) = (DATUM_FLOAT, *bits),
            Datum::EmptyMutArray => {}
            Datum::Fn(function) => {
                // 静的なクロージャのエントリ`c0:<f>`は、値と同じ下ろしか、前の追記が定義した
                row.row = fn_rows[function.0 as usize];
                let function = program.function(*function);
                let entry = names::closure_entry(0, &function.name);
                row.kind = DATUM_FN;
                row.bits = u64::from(lower::value_arity(function));
                row.code = std::ptr::with_exposed_provenance(self.addresses[&entry]);
            }
            Datum::Effect(effect) => {
                (row.kind, row.bits) = (DATUM_EFFECT, u64::from(number(*effect)));
            }
            Datum::Mask(items) => {
                row.kind = DATUM_MASK;
                // 行はマシンのエフェクトの番号の昇順で、項目を1つの単位として動かす。並べ替えは安定である
                row.items = items
                    .iter()
                    .map(|item| MaskRow {
                        effect: number(item.effect),
                        keep: item.keep,
                        skip: item.skip,
                    })
                    .collect();
                row.items.sort_by_key(|item| item.effect);
            }
            Datum::Sig(entry) => (row.kind, row.bits) = (DATUM_SIG, self.state.words().word(entry)),
            Datum::C(_) => {
                (row.kind, row.bits) = (DATUM_C, (c_rows - 1) as u64);
            }
            Datum::Keep(_) | Datum::Dtor(_) => {
                unreachable!("the loader never writes a keep datum or a dtor word")
            }
        }
        row.datum = datum;
        row
    }

    /// 読み込んだプログラムを実行する。始めの関数があればそれを引数なしで呼び、その結果を入口に渡す。
    /// なければ入口を引数なしで呼ぶ。ほかのマシンが返した`loaded`は、何も実行せずに内部の誤りで断る。
    /// 検査モードでは、前のrunがどう終わっても、次のrunは0から数える。runはどれも自分の所有者の表で数えるためである
    /// (docs/spec/native.mdの「実行の始めと終わり」)。runが立てたままにした止めるビットは、呼ぶ側が下ろす
    /// (`Control::clear`)。
    pub fn run(&mut self, loaded: Loaded, options: Options) -> Result<Finished, RuntimeError> {
        let prepared = self.prepare(loaded)?;
        self.enter_prepared(prepared, options)
    }

    /// `prepare`が済んだ根の項に入る。`run`と`execute_with`が共有する。runの手順を持つ所を1つにして、呼ぶ側が
    /// `prepare`と`enter`の間に挟まっても、入り方が分かれないようにするためである。
    fn enter_prepared(
        &mut self,
        prepared: Prepared,
        options: Options,
    ) -> Result<Finished, RuntimeError> {
        let mut argv = vec![0u64; prepared.slots];
        self.enter(
            prepared.main,
            prepared.root_result,
            &mut argv,
            prepared.counted,
            options,
        )
    }

    /// 根の項を呼ぶ準備をする。入る関数のthunkを定義し、根の項の`Door`と`argv`の語の数と、結果を数えるかどうかを返す。
    /// 始めの関数があれば`main`はそれで、`root_result`は入口である。どの`Door`の`params`も関数の仮引数の数で、数が
    /// runの渡すものと合わなければ、runがどのコードにも入る前に断る (docs/spec/lir.mdの「エンジンの約束」のR-17)。
    /// 書く段で失敗したマシンは、どの`Loaded`も断る。
    pub(crate) fn prepare(&mut self, loaded: Loaded) -> Result<Prepared, RuntimeError> {
        if self.is_spent() {
            // 書きかけのmoduleと表のコードには入らない (docs/spec/lir.mdの「追記」)
            return Err(internal(
                "<native code>",
                "the machine failed in an earlier load",
            ));
        }
        if loaded.machine != self.id {
            // ほかのマシンの添字は、このマシンのどの関数も指しうる。その関数は、入口でないので`evv`に要る証拠がない
            // まま動く (docs/spec/native.mdの「関数の形」)
            return Err(internal("", "a loaded entry of another machine"));
        }
        let entry = self.door_of(loaded.entry)?;
        match loaded.root {
            None => Ok(Prepared {
                main: entry.door,
                root_result: None,
                slots: entry.words,
                counted: entry.counted,
            }),
            Some(root) => {
                let root = self.door_of(root)?;
                Ok(Prepared {
                    main: root.door,
                    root_result: Some(entry.door),
                    slots: root.words.max(entry.words),
                    counted: entry.counted,
                })
            }
        }
    }

    /// 根の項で入る関数`index`の`Door`。thunkは関数の種類の並びのものである。
    fn door_of(&mut self, index: u32) -> Result<RootDoor, RuntimeError> {
        let function = &self.functions[index as usize];
        let (name, params, rets, code, counted) = (
            function.name.clone(),
            function.params.clone(),
            function.rets.clone(),
            function.code,
            function.counted,
        );
        supported(&name)?;
        let thunk = self
            .thunk(&params, &rets)
            .map_err(|what| internal(&name, what))?;
        Ok(RootDoor {
            door: Door {
                thunk,
                code,
                params: params.len() as u32,
            },
            // `eml_runtime::run::run`は、結果のない入口でも`argv`に1語を求める
            words: params.len().max(rets.len()).max(1),
            counted,
        })
    }

    /// コード生成器のテストのために、読み込んだ関数`name`を`args`で呼び、結果を返す。どの引数も`int`、`float`、`enum`に
    /// 限るので、引数が偽の参照になることはないが、スカラーの値も関数の前提を崩しうる。型の範囲の外の`enum`の引数は、
    /// コンパイルした`switch`のコードに届き、番地を読む行に届く`int`の引数は、確かめずに番地として読み書きされる。
    /// 数える結果が1つなら、runが入口の結果を手放すのと同じく手放す。読み込んで
    /// いない名前と、合わない引数ではpanicする。
    ///
    /// # Safety
    ///
    /// R-5: 関数は、空の`evv`とこれらの引数で入っても、docs/spec/lir.mdの「実行の前提」を満たす。`call`は関数を
    /// プログラムのエントリからでなく新しいrunの先頭で動かすので、関数の中の`clause`が要るevidenceは、関数が自分で
    /// 入れない限りない (docs/spec/lir.mdの「エンジンの約束」)。
    #[doc(hidden)]
    pub unsafe fn call(
        &mut self,
        name: &str,
        args: &[Arg],
        options: Options,
    ) -> Result<Vec<Arg>, RuntimeError> {
        let function = self.function(name);
        assert!(
            function.scalar_params,
            "`{name}` takes a parameter that `call` cannot pass"
        );
        let kinds: Vec<Kind> = args
            .iter()
            .map(|arg| match arg {
                Arg::I64(_) => Kind::I64,
                Arg::F64(_) => Kind::F64,
            })
            .collect();
        assert_eq!(kinds, function.params, "the arguments of `{name}`");
        let (params, rets, counted) = (
            function.params.clone(),
            function.rets.clone(),
            function.counted,
        );
        let mut argv = vec![0u64; params.len().max(rets.len()).max(1)];
        for (slot, arg) in argv.iter_mut().zip(args) {
            *slot = match *arg {
                Arg::I64(n) => n as u64,
                Arg::F64(x) => x.to_bits(),
            };
        }
        let (thunk, code) = self.entry_of(name)?;
        // `params`は0である。runは`root_result`のない`main`の`params`を根の確かめにだけ読み、`call`は引数を自分で
        // `argv`に置くので、確かめを通すために0を渡す (`eml_runtime::run::run`の約束)
        let main = Door {
            thunk,
            code,
            params: 0,
        };
        self.enter(main, None, &mut argv, counted, options)?;
        Ok(rets
            .iter()
            .zip(argv)
            .map(|(kind, bits)| match kind {
                Kind::I64 => Arg::I64(bits as i64),
                Kind::F64 => Arg::F64(f64::from_bits(bits)),
            })
            .collect())
    }

    /// コード生成器のテストのために、読み込んだ関数`name`のthunkとコードのアドレスを返す。`call`と違い、関数は物体の引数を
    /// 取ってよい。読み込んでいない名前ではpanicする。
    ///
    /// `thunk(ctx, code, argv)`を呼ぶことはemlのコードへの呼び出しで、呼ぶ側は、`call`の約束 (R-5) と、
    /// `call`ならそれ自身が保証することを約束する。
    /// 呼び出しは、マシンが生きている間に、このマシンの`Image`のrun (`eml_runtime::run::run`) の中で、そのrunのworkerの上で
    /// その`Ctx`を使って行う。`argv`は引数と結果ごとにslotを持ち、各引数の種類の語を入れてある。物体の語はどれも、即値か、
    /// その`Ctx`の (ヒープか付けた塊の) 生きている物体で、所有の引数なら、呼び出しが消費する参照を1つ持つ。数える結果は
    /// 呼ぶ側が持つ。
    #[doc(hidden)]
    pub fn entry_of(&mut self, name: &str) -> Result<(Thunk, *const u8), RuntimeError> {
        let function = self.function(name);
        let (params, rets, code) = (
            function.params.clone(),
            function.rets.clone(),
            function.code,
        );
        supported(name)?;
        let thunk = self
            .thunk(&params, &rets)
            .map_err(|what| internal(name, what))?;
        Ok((thunk, code))
    }

    /// 読み込んだ関数`name`、または補助の関数`eml$apply$<m>`、`eml$raise`、関数の値のエントリ`c<k>:<f>`、PAPのアダプタ
    /// `eml$pap$<r>`の、コンパイルの前のCLIF。`new_with_clif`で作ったマシンだけが持つ。
    #[doc(hidden)]
    pub fn clif(&self, name: &str) -> Option<&str> {
        self.clif.get(name).map(String::as_str)
    }

    /// マシンが定義した関数とthunkの記号。プロファイラとスタックをたどる道具のためにある。
    pub fn symbols(&self) -> &[Symbol] {
        &self.symbols
    }

    /// 読み込みごとの出どころの表。読み込みの順で、設定が表を求めたときだけ、成功した読み込みごとに1つある。後の
    /// 読み込みは前の表を変えない (docs/spec/native.mdの「出どころの表」)。
    pub fn origins(&self) -> &[Origins] {
        &self.origins
    }

    /// 読み込みの表を列に足す。`append`は表を返すだけで足さない。セッションの読み込みはヒープに値を付けて初めて成功する
    /// ので、表は呼ぶ側が成功を決めてから足す (docs/spec/native.mdの「出どころの表」)。
    pub(crate) fn keep_origins(&mut self, origins: Option<Origins>) {
        self.origins.extend(origins);
    }

    /// 最後に読み込んだプログラムの`Image`。
    #[doc(hidden)]
    pub fn image(&self) -> Option<&Image> {
        self.tables.last().map(|tables| &tables.image)
    }

    /// 読み込んだmoduleのどのデータの物についても、名前、番地、moduleがそれを書ける物として宣言したか。宣言の順である。
    /// 物は記号を持たないので、名前はマシンの対応から引く (docs/spec/native.mdの「記号の名前」)。テストが、`keep`の
    /// バイトの物の置き場所と共有を確かめるためにある。
    #[doc(hidden)]
    pub fn data_symbols(&self) -> Vec<(String, *const u8, bool)> {
        let Some(module) = self.module.as_ref().filter(|_| !self.tables.is_empty()) else {
            return Vec::new();
        };
        self.state
            .symbols()
            .data_objects()
            .into_iter()
            .map(|(name, id)| {
                (
                    name.to_string(),
                    module.get_finalized_data(id).0,
                    module.declarations().get_data_decl(id).writable,
                )
            })
            .collect()
    }

    /// マシンを終え、領域を返す。`Drop`も同じことをする。
    pub fn close(self) {}

    /// 読み込んだ関数`name`。読み込んでいない名前ではpanicする。
    fn function(&self, name: &str) -> &Function {
        let index = self
            .by_name
            .get(name)
            .unwrap_or_else(|| panic!("no function `{name}` is loaded"));
        &self.functions[*index as usize]
    }

    /// 種類の並び`params -> rets`のthunk。初めて要るときに定義するので、runのコードは使うthunkだけを持つ。
    fn thunk(&mut self, params: &[Kind], rets: &[Kind]) -> Result<Thunk, &'static str> {
        let key = (params.to_vec(), rets.to_vec());
        if let Some(&thunk) = self.thunks.get(&key) {
            return Ok(thunk);
        }
        if self.is_spent() {
            return Err(UNBUILT);
        }
        let module = self.module.as_mut().expect("a program is loaded");
        let name = names::thunk(params, rets);
        // 定義が失敗したらfinalizeしない。moduleが途中まで定義したthunkを持ちうるためである
        let defined = (|| {
            let id = declare_thunk(module, self.state.symbols_mut(), &name)?;
            let size = define_thunk(module, id, params, rets)?;
            module.finalize_definitions().map_err(Box::new)?;
            Ok((id, size))
        })();
        let (id, size) = defined.map_err(|failure| {
            self.state.poison();
            load_error(failure).what()
        })?;
        let module = self.module.as_ref().expect("a program is loaded");
        let address = module.get_finalized_function(id);
        // SAFETY: `define_thunk`が`address`を定義し、moduleはfinalizeしてある
        let thunk = unsafe { thunk_at(address) };
        self.symbols.push(Symbol {
            name,
            address,
            size,
        });
        self.thunks.insert(key, thunk);
        Ok(thunk)
    }

    fn enter(
        &mut self,
        main: Door,
        root_result: Option<Door>,
        argv: &mut [u64],
        result_rc: bool,
        options: Options,
    ) -> Result<Finished, RuntimeError> {
        let driver = self.driver.take();
        // 席を決めるただ1つの所。runごとに、そのrunが持っていくdriverで決め、渡された設定の席は使わない。`RunConfig`の
        // 既定は合わせた席なので、driverのないrunも毎回分かれた席に置く (docs/spec/native.mdの「実行の始めと終わり」)
        self.config.seat = match driver {
            Some(_) => Seat::Merged,
            None => Seat::Separate,
        };
        let entrances = self.entrances(main, root_result, argv, result_rc, None);
        // SAFETY: `loads`の`Image`の表は`self`のもので、呼び出しの間生きていて変わらない。どの`Str`も`String`から作る。どの
        // データのslotも、moduleが値ごとに1つ定義した8バイトにそろえた書ける語で、領域はマシンが終わるまで返さない。
        // ここを呼ぶ`run`と`call`は`&mut self`を取るので、同じslotを使うrunは重ならない。どの`Door`の`thunk`も、その
        // `code`の関数の種類の並びのthunkである。その関数は`load`に渡した`Trusted`のプログラムからコンパイルしたもので、
        // その前提は`Trusted`を作った側が約束する (`Trusted::new`はverifierを通したうえでP1、`Trusted::unverified`は
        // P6。docs/spec/lir.mdの「エンジンの約束」)。`run`は根の項を空の`evv`で動かし、`call`は呼び手がR-5で、空の
        // `evv`と渡した引数で関数が前提を満たすことを約束する。`argv`は`main`と`root_result`の関数の引数と結果ごとに
        // slotを持ち、少なくとも1語で、引数を入れてある。`params`は関数の仮引数の数で、`call`の`main`だけは0である
        // (runはそれを根の確かめにだけ読む)。`start`、`resume`、`resume_io`は、`load`が引数と結果のReprを確かめた
        // `Std.Async`の`start_task`、`resume_task`、`resume_io`の`Door`である。runは`Entrances`の文書の語をそれらの
        // 仮引数のReprで渡すので、どの語も同じReprの仮引数に届く。`job`は`par`か`Std.Async.fork_job`を持つプログラムの
        // `eml$apply$1`の`Door`で、そのthunkは`argv[0]`の語を1つ読み、`()`を足して渡す。runがそこに置くのは、
        // `eml_rt_fork`に渡った右の子の閉包か、`AsyncForkJob`の行に渡った`compute`の仕事の閉包である。どちらも
        // 1つの`()`を待つ関数の値である (docs/spec/native.mdの「`par`」、「タスク」)。それらの関数とそれが呼ぶものは
        // emlのコードと行のエントリなので、K-1からK-3は行のエントリと`enter`が守る。仕事の項を作るのはこの2つだけで、
        // そのどちらかを持つプログラムでだけ`load`が`job`を作る。`image.c`のどの行も、`Tables`が持つ、宣言の名前と
        // `c_param_class`と`c_ret_class`で書いた類の番号を指す。`call`の呼ぶ先と`dtor`は`load`が`Linked::fits`で
        // 宣言と比べた`Linked`のもので、`Linked::new`の約束により、宣言の記号の関数とdtorである。`call`の橋渡しは、
        // `load`がその宣言の`c_signature()`でホストの表から取ったもので、どのスレッドから呼んでもよい。どれもプロセスが
        // 終わるまで有効なコードを指す (`run`のK-5、docs/spec/native.mdの「橋渡しの関数」)
        unsafe {
            if self.checked() {
                run_in::<Checked>(
                    &self.loads,
                    &entrances,
                    &self.config,
                    self.host.clone(),
                    options,
                    driver,
                )
            } else {
                run_in::<Fast>(
                    &self.loads,
                    &entrances,
                    &self.config,
                    self.host.clone(),
                    options,
                    driver,
                )
            }
        }
    }

    /// 根の項の`main`と`root_result`、`argv`、結果を数えるかと写す文字の数と、マシンのタスクの項と仕事の項の`Door`を
    /// 合わせた`Entrances`。
    pub(crate) fn entrances(
        &self,
        main: Door,
        root_result: Option<Door>,
        argv: &mut [u64],
        result_rc: bool,
        shown: Option<usize>,
    ) -> Entrances {
        let row = |door: Option<Door>| {
            door.map_or(DoorRow::ABSENT, |door| DoorRow {
                thunk: Some(door.thunk),
                code: door.code,
                params: door.params,
            })
        };
        let [start, resume, resume_io] = self.doors;
        let doors = Doors {
            main: row(Some(main)),
            root_result: row(root_result),
            start: row(start),
            resume: row(resume),
            resume_io: row(resume_io),
            job: row(self.job),
            result_rc: u32::from(result_rc),
            argv: u32::try_from(argv.len()).expect("a root term takes fewer than 2^32 words"),
        };
        doors.entrances(argv.as_mut_ptr(), shown)
    }

    /// runが読む読み込みの列。
    pub(crate) fn loads(&self) -> &Loads {
        &self.loads
    }

    /// マシンの設定。セッションのrunもこれで動く。
    pub(crate) fn config(&self) -> &RunConfig {
        &self.config
    }

    /// マシンのhost。
    pub(crate) fn host(&self) -> &HostRef {
        &self.host
    }

    /// 書き始めた後の読み込みか、thunkの定義かfinalizeが失敗したか。moduleと表が書きかけで残りうるので、マシンはもう
    /// 何も定義せず、読み込みもrunもしない。印は下ろしの`State`だけが持つ (`lower::program`の約束)。
    pub(crate) fn is_spent(&self) -> bool {
        self.state.is_poisoned()
    }

    /// 検査モードか。マシンの`RunConfig`から読むこの1つの印が、下ろし方、エントリの表、runを選ぶ。
    pub(crate) fn checked(&self) -> bool {
        self.config.debug_heap
    }
}

impl Drop for NativeMachine {
    fn drop(&mut self) {
        if let Some(module) = self.module.take() {
            // SAFETY: moduleのコードを実行しているものはない。どのrunもworkerのスレッドが終わってから戻り、runの途中で
            // マシンが落ちることはない。runがjoinしないスレッド (見捨てた`blocking`の呼び出しのpoolのスレッド) が動かす
            // のは橋渡しとCだけで、橋渡しはこのmoduleでなくホストの表にある (docs/spec/native.mdの「橋渡しの関数」)。
            // マシンが外に渡す領域へのポインタは`Symbol.address`と`Image`のものと、`entry_of`のthunkとコードのアドレス
            // だけで、それを通して呼ぶことも読むことも`unsafe`を要する
            unsafe { module.free_memory() };
        }
    }
}

/// `prepare`の結果。根の項の`Door`と、`argv`の語の数と、入口の結果を数えるかである。
pub(crate) struct Prepared {
    pub(crate) main: Door,
    pub(crate) root_result: Option<Door>,
    pub(crate) slots: usize,
    pub(crate) counted: bool,
}

/// 根の項で入る関数1つの`Door`と、その引数と結果に要る`argv`の語の数と、結果を数えるかである。
struct RootDoor {
    door: Door,
    words: usize,
    counted: bool,
}

/// プログラムが`compute`の仕事を出す`Std.Async.fork_job`の文を持つか。externの呼び出しは`let`の文にだけある
/// (docs/spec/lir.mdの「LIR の命令」)。
fn submits_jobs(program: &Program) -> bool {
    program.functions.iter().any(|function| {
        function.blocks.iter().any(|block| {
            block.stmts.iter().any(|stmt| {
                matches!(
                    &stmt.kind,
                    StmtKind::Let {
                        rhs: Rhs::Extern {
                            ext: ExternRef::Std(Extern::AsyncForkJob),
                            ..
                        },
                        ..
                    }
                )
            })
        })
    })
}

/// `address`のthunk。
///
/// # Safety
/// `address`は、`define_thunk`か`define_job_thunk`が定義し、finalizeしたmoduleの関数である。
unsafe fn thunk_at(address: *const u8) -> Thunk {
    // SAFETY: 呼ぶ側の約束により、2つの関数は`address`を、既定の呼び出し規約で引数`(ctx, entry, argv)`を取り
    // 結果を持たない関数、つまり型`Thunk`の関数として定義した
    unsafe { std::mem::transmute::<*const u8, Thunk>(address) }
}

/// モード`M`での`eml_runtime::run::run`。`M`はマシンの下ろし方のモードである。
///
/// # Safety
/// `eml_runtime::run::run`と同じ。
unsafe fn run_in<M: Engine>(
    loads: &Loads,
    entrances: &Entrances,
    config: &RunConfig,
    host: HostRef,
    options: Options,
    driver: Option<Box<dyn IoDriver>>,
) -> Result<Finished, RuntimeError> {
    // SAFETY: 呼ぶ側の約束
    unsafe { eml_runtime::run::run::<M>(loads, entrances, config, host, options, driver) }
}

/// セッションのヒープ。モードは、マシンと同じく設定の`debug_heap`が選ぶ。モードを名指すのはこのファイルだけなので、
/// ここに置く (docs/implementation/architecture.mdの「`eml_native`の内部」)。
pub(crate) enum SessionHeap {
    Fast(Session<Fast>),
    Checked(Session<Checked>),
}

impl SessionHeap {
    pub(crate) fn new(config: &RunConfig, host: HostRef) -> SessionHeap {
        if config.debug_heap {
            SessionHeap::Checked(Session::new(config, host))
        } else {
            SessionHeap::Fast(Session::new(config, host))
        }
    }

    pub(crate) fn has_heap(&self) -> bool {
        match self {
            SessionHeap::Fast(session) => session.has_heap(),
            SessionHeap::Checked(session) => session.has_heap(),
        }
    }

    /// # Safety
    /// `Session::attach`と同じ。
    pub(crate) unsafe fn attach(&mut self, image: &Image) -> Result<(), RuntimeError> {
        // SAFETY: 呼ぶ側の約束
        unsafe {
            match self {
                SessionHeap::Fast(session) => session.attach(image),
                SessionHeap::Checked(session) => session.attach(image),
            }
        }
    }

    /// # Safety
    /// `Session::run`と同じ。
    pub(crate) unsafe fn run(
        &mut self,
        loads: &Loads,
        entrances: &Entrances,
        config: &RunConfig,
        host: HostRef,
    ) -> Result<(Finished, Option<String>), RuntimeError> {
        // SAFETY: 呼ぶ側の約束
        unsafe {
            match self {
                SessionHeap::Fast(session) => session.run(loads, entrances, config, host),
                SessionHeap::Checked(session) => session.run(loads, entrances, config, host),
            }
        }
    }

    pub(crate) fn close(self, census: eml_runtime::image::Census) -> Result<(), RuntimeError> {
        match self {
            SessionHeap::Fast(session) => session.close(census),
            SessionHeap::Checked(session) => session.close(census),
        }
    }
}

/// モード`M`のエントリ`name`のアドレス。`M`は、マシンの下ろし方とrunのモードである。ビルダーは、finalizeで
/// moduleの外の記号を解決するときにだけこれを呼び、解決したアドレスを名前ごとに残す。エントリの表を頭からたどるので、
/// 1回の呼び出しは多くてエントリの数だけ記号を比べる。呼ぶのは、コードが名指したエントリと、libcallのようなエントリで
/// ない外の名前ごとに1回である。エントリでない名前は断り、ビルダーはそれを既定の`dlsym`で引く。ABIの印の記号
/// `eml_abi_<ID>`には、どちらのモードでもこのプロセスの`abi::MARK`を答える (docs/spec/native.mdの「ABIの識別子」)
fn entry_address<M: Engine>(name: &str) -> Option<*const u8> {
    if name == eml_runtime::abi::SYMBOL {
        return Some(&raw const eml_runtime::abi::MARK);
    }
    eml_runtime::entries::<M>()
        .find(|entry| entry.symbol == name)
        .map(|entry| (entry.address)())
}

fn module_error(error: ModuleError) -> LoadError {
    match error {
        ModuleError::Allocation { .. } => LoadError::RegionFull,
        error => LoadError::Module(error.to_string()),
    }
}

/// 下ろしかthunkの定義の失敗を、読み込みの誤りにする。
fn load_error(failure: lower::Failure) -> LoadError {
    match failure {
        lower::Failure::Prelude { effect } => LoadError::Prelude { effect },
        lower::Failure::Entry { function } => LoadError::Entry { function },
        lower::Failure::Start { function } => LoadError::Start { function },
        lower::Failure::Door { function } => LoadError::Door { function },
        lower::Failure::CMismatch(name) => LoadError::CMismatch(name),
        lower::Failure::Duplicate(name) => LoadError::Duplicate(name),
        // ホストは使えない`State`のマシンを`is_spent`で先に断るので、ここに来ない
        lower::Failure::Poisoned => LoadError::Unusable,
        lower::Failure::Module(error) => module_error(*error),
        lower::Failure::Mismatch(name) => LoadError::CodeMismatch(name),
        lower::Failure::Origins(name) => LoadError::OriginCheck(name),
        lower::Failure::SymbolClash {
            symbol,
            first,
            second,
        } => LoadError::SymbolClash {
            symbol,
            first,
            second,
        },
        lower::Failure::CSymbol { name, symbol, .. } => LoadError::CSymbol { name, symbol },
    }
}

/// thunk`name`の宣言。thunkもmoduleが定義する関数なので、記号は名前から`declared`を通して作る
/// (docs/spec/native.mdの「記号の名前」)。
fn declare_thunk(
    module: &mut JITModule,
    declared: &mut names::Symbols,
    name: &str,
) -> Result<FuncId, lower::Failure> {
    let signature = thunk::signature(module);
    declared.declare(module, name, &signature)
}

/// `eml_enter`の対象でなければ、コードを作る前に断る。そこで`eml_enter`を呼ぶとプロセスが止まり、作ったコードも使わない
/// ためである (docs/spec/native.md の「対象」)。
fn supported(function: &str) -> Result<(), RuntimeError> {
    if eml_runtime::SUPPORTED {
        Ok(())
    } else {
        Err(internal(
            function,
            "native code is not supported on this machine",
        ))
    }
}

pub(crate) fn internal(function: &str, what: &'static str) -> RuntimeError {
    RuntimeError::Fault {
        fault: RunFault::Internal(what),
        function: function.to_string(),
        at: None,
    }
}

/// `program`を新しいマシンで1回実行する。
pub fn execute(
    program: &Trusted,
    linked: &Linked,
    config: &RunConfig,
    host: HostRef,
    options: Options,
) -> Result<Finished, RuntimeError> {
    execute_with(program, linked, config, host, options, |_| ())
}

/// `execute`と同じだが、ロードと入口のthunkの定義が済み、コードに入る前 (`load_only`では実行を飛ばす前) に、
/// 1回だけ`seen`にマシンを見せる。呼ぶ側が記号と出どころを実行の前に読めるようにするためである
/// (docs/spec/native.mdの「実行の始めと終わり」)。`supported`、ロード、`prepare`のどれかが失敗したときは呼ばない。
pub fn execute_with(
    program: &Trusted,
    linked: &Linked,
    config: &RunConfig,
    host: HostRef,
    options: Options,
    seen: impl FnOnce(&NativeMachine),
) -> Result<Finished, RuntimeError> {
    supported(&program.function(program.entry).name)?;
    let mut machine = NativeMachine::new(config, host);
    let loaded = machine
        .load(program, linked)
        .map_err(|error| error.runtime_error(program))?;
    // ロードには入口のthunkのコンパイルを含める。`run --load-only`の計測で、実行の分にコンパイルが残らないためである
    let finished = machine.prepare(loaded).and_then(|prepared| {
        seen(&machine);
        if config.load_only {
            Ok(Finished::not_run())
        } else {
            machine.enter_prepared(prepared, options)
        }
    });
    machine.close();
    finished
}

/// 読み込みが宣言するエントリと、そのアドレスの解決 (docs/spec/native.mdの「関数の形」)。JITのコードを読み込むので、
/// Miriでは流さない。
#[cfg(all(test, not(miri)))]
mod tests {
    use cranelift_module::Module;
    use eml_cabi::Linked;
    use eml_io::Clock;
    use eml_lir::Trusted;
    use eml_runtime::RunConfig;
    use eml_runtime::mode::{Checked, Engine, Fast};

    use super::{LoadError, NativeMachine, entry_address};
    use crate::lower::Failure;
    use crate::lower::names::{Symbols, symbol};

    /// `text`を読み込み、どの関数のCLIFも残したマシン。
    fn loaded(text: &str, config: &RunConfig) -> NativeMachine {
        let program = eml_lir::parse(text).unwrap_or_else(|error| panic!("{error}"));
        // SAFETY: 手書きのLIRの約束はテストが負う。ここのプログラムは読み込むだけで、動かさない
        let program = unsafe { Trusted::new(program) }.unwrap_or_else(|error| panic!("{error}"));
        let host = eml_io::stdio_host(std::path::PathBuf::new());
        let mut machine = NativeMachine::new_with_clif(config, host);
        machine
            .load(&program, &Linked::default())
            .unwrap_or_else(|error| panic!("{error:?}"));
        machine
    }

    fn is_entry(symbol: &str) -> bool {
        eml_runtime::entries::<Fast>().any(|entry| entry.symbol == symbol)
    }

    /// マシンのmoduleが宣言したエントリ。名前の順である。
    fn declared(machine: &NativeMachine) -> Vec<String> {
        let module = machine.module.as_ref().expect("a program is loaded");
        let mut names: Vec<String> = module
            .declarations()
            .get_functions()
            .filter_map(|(_, declaration)| declaration.name.clone())
            .filter(|symbol| is_entry(symbol))
            .collect();
        names.sort();
        names
    }

    /// どれかの関数のCLIFが名指すエントリ。名前の順である。
    fn named(machine: &NativeMachine) -> Vec<String> {
        let mut names: Vec<String> = machine
            .clif
            .values()
            .flat_map(|clif| clif.split_whitespace())
            .filter_map(|word| word.strip_prefix('%'))
            .map(|word| word.split('(').next().unwrap_or(word))
            .filter(|&symbol| is_entry(symbol))
            .map(str::to_string)
            .collect();
        names.sort();
        names.dedup();
        names
    }

    const EMPTY: &str = "\
fn entry$main() -> unit {
  return ()
}
";

    /// 記号の重なりの`symbol`、`first`、`second`。重なりでなければpanicする。
    fn clash(failure: Failure) -> (String, String, String) {
        match failure {
            Failure::SymbolClash {
                symbol,
                first,
                second,
            } => (symbol, first, second),
            _ => panic!("not a symbol clash"),
        }
    }

    /// ハッシュの重なりは作れないので、どのテストも記号`symbol(name)`をほかの名前`a`のものにしてから宣言する。
    #[test]
    fn declaring_a_claimed_symbol_is_a_clash() {
        let mut module =
            cranelift_jit::JITModule::new(crate::abi::jit_builder().expect("a JIT builder"));
        let one = crate::thunk::signature(&module);
        let mut two = one.clone();
        two.params.pop();
        let expected = |name: &str| (symbol(name), "a".to_string(), name.to_string());
        let mut symbols = Symbols::default();
        // moduleが新しい宣言を返す場合
        symbols.claim(symbol("b"), "a").unwrap();
        let failure = symbols
            .declare(&mut module, "b", &one)
            .expect_err("a clash");
        assert_eq!(clash(failure), expected("b"));
        // moduleが前の宣言と食い違うシグネチャを断る場合。誤りの記号から名前を引く
        symbols.claim(symbol("c"), "c").unwrap();
        symbols.declare(&mut module, "c", &one).unwrap();
        let mut other = Symbols::default();
        other.claim(symbol("c"), "a").unwrap();
        let failure = other.declare(&mut module, "c", &two).expect_err("a clash");
        assert_eq!(clash(failure), expected("c"));
        // 下ろしたコードが初めて名指す関数は、重なりを覚えて前の名前の関数を返し、`clash`がそれを1回だけ返す
        let first = symbols.declare(&mut module, "d", &one).unwrap();
        let mut lazy = Symbols::default();
        lazy.claim(symbol("d"), "a").unwrap();
        assert_eq!(lazy.declare_lazily(&mut module, "d", &two), first);
        assert_eq!(clash(lazy.clash().expect_err("a clash")), expected("d"));
        assert!(lazy.clash().is_ok());
    }

    #[test]
    fn a_clash_fails_the_load_and_spends_the_machine() {
        let program = eml_lir::parse(EMPTY).unwrap_or_else(|error| panic!("{error}"));
        // SAFETY: 手書きのLIRの約束はテストが負う。ここのプログラムは読み込むだけで、動かさない
        let program = unsafe { Trusted::new(program) }.unwrap_or_else(|error| panic!("{error}"));
        let host = eml_io::stdio_host(std::path::PathBuf::new());
        let mut machine = NativeMachine::new(&RunConfig::new(Clock::virtual_time()), host);
        machine
            .state
            .symbols_mut()
            .claim(symbol("f:entry$main"), "f:other")
            .unwrap();
        assert_eq!(
            machine.load(&program, &Linked::default()),
            Err(LoadError::SymbolClash {
                symbol: symbol("f:entry$main"),
                first: "f:other".to_string(),
                second: "f:entry$main".to_string(),
            })
        );
        assert!(machine.is_spent());
        assert_eq!(
            machine.append(&program, &Linked::default()).err(),
            Some(LoadError::Unusable)
        );
    }

    #[test]
    fn a_load_declares_only_the_entries_its_code_names() {
        let machine = loaded(EMPTY, &RunConfig::new(Clock::virtual_time()));
        assert_eq!(declared(&machine), named(&machine));
        assert_eq!(
            declared(&machine),
            ["eml_rt_failed", "eml_rt_pap", "eml_rt_safepoint"]
        );
        let checked = loaded(
            EMPTY,
            &RunConfig::new(Clock::virtual_time()).with_debug_heap(true),
        );
        assert_eq!(declared(&checked), named(&checked));
    }

    #[test]
    fn an_entry_named_only_by_function_value_code_is_declared() {
        // `apply &add(a.0)`は2つを待つ値に1つを渡すので、`eml$apply$1`が`eml_rt_pap`でPAPを作る。そのエントリを
        // 名指すのは、プログラムのすべての関数の後で下ろす`apply`の補助の関数だけである
        let text = "\
fn add(a.0: tobj, b.1: tobj) -> tobj {
  let x.2: int = unbox a.0
  decref a.0
  let y.3: int = unbox b.1
  decref b.1
  let z.4: int = extern \"Prelude.Num Int.+\"(x.2, y.3)
  let r.5: tobj = box z.4
  return r.5
}
fn entry$main() -> unit {
  let a.0: tobj = box 2
  let p.1: tobj = apply &add(a.0)
  decref p.1
  return ()
}
";
        let machine = loaded(text, &RunConfig::new(Clock::virtual_time()));
        for function in ["add", "entry$main"] {
            let clif = &machine.clif[function];
            assert!(!clif.contains("%eml_rt_pap"), "{function}: {clif}");
        }
        assert!(machine.clif["eml$apply$1"].contains("%eml_rt_pap"));
        let declared = declared(&machine);
        assert!(
            declared.iter().any(|symbol| symbol == "eml_rt_pap"),
            "{declared:?}"
        );
        assert_eq!(declared, named(&machine));
    }

    fn resolves_each_entry_to_its_own_address<M: Engine>() {
        for entry in eml_runtime::entries::<M>() {
            assert_eq!(
                entry_address::<M>(entry.symbol),
                Some((entry.address)()),
                "{}",
                entry.symbol
            );
        }
    }

    #[test]
    fn the_lookup_resolves_entries_and_refuses_other_names() {
        resolves_each_entry_to_its_own_address::<Fast>();
        resolves_each_entry_to_its_own_address::<Checked>();
        // エントリでない名前は断る。ビルダーはそれを既定の`dlsym`で引く
        for name in [
            "",
            "malloc",
            "eml_rt_decre",
            "eml_rt_decrefs",
            "fixture_add_i32",
            "f:main",
        ] {
            assert_eq!(entry_address::<Fast>(name), None, "{name}");
            assert_eq!(entry_address::<Checked>(name), None, "{name}");
        }
    }

    #[test]
    fn the_lookup_gives_the_abi_mark() {
        let mark: *const u8 = &raw const eml_runtime::abi::MARK;
        let symbol = format!("eml_abi_{}", eml_runtime::abi::ID);
        assert_eq!(entry_address::<Fast>(&symbol), Some(mark));
        assert_eq!(entry_address::<Checked>(&symbol), Some(mark));
        // ほかの識別子の印は、このプロセスの実行系のものではない
        for name in ["eml_abi_", "eml_abi_0000000000000000", "eml_abi"] {
            assert_eq!(entry_address::<Fast>(name), None, "{name}");
        }
    }

    /// `lower::program`の失敗。どれもJITのmoduleに下ろし、finalizeしないので、moduleを落とすと領域も返る。何も
    /// 宣言する前の確かめの失敗は、moduleと`State`を元のままにする (docs/spec/lir.mdの「追記」)。
    mod failure {
        use cranelift_jit::JITModule;
        use cranelift_module::Module;
        use eml_lir::Trusted;

        use crate::abi::jit_builder;
        use crate::lower::names::symbol;
        use crate::lower::{self, Failure, Lowered, Lowering, State};

        fn trusted(program: eml_lir::Program) -> Trusted {
            match eml_lir::verify(&program) {
                // SAFETY: 手書きのLIRの約束はテストが負う。ここのプログラムは下ろすだけで、動かさない
                Ok(()) => {
                    unsafe { Trusted::new(program) }.unwrap_or_else(|error| panic!("{error}"))
                }
                // SAFETY: 上と同じ。verifierの拒む形を下ろしが断ることを確かめる
                Err(_) => unsafe { Trusted::unverified(program) },
            }
        }

        fn parsed(text: &str) -> eml_lir::Program {
            eml_lir::parse(text).unwrap_or_else(|error| panic!("{error}"))
        }

        fn module() -> JITModule {
            JITModule::new(jit_builder().expect("the machine has a JIT"))
        }

        fn lower(
            module: &mut JITModule,
            text: &str,
            state: &mut State,
        ) -> Result<Lowered, Failure> {
            lower::program(module, &trusted(parsed(text)), state, Lowering::default())
        }

        /// 断られる前に下ろすプログラム。エフェクトとCの関数を`State`に覚えさせる。
        const BASE: &str = "\
effect Main.Base { never fail(obj) -> never }
cfn \"Main.base\" symbol \"rs_base\" pure link [] (i64) -> i64
fn base() -> unit {
  let a.0: int = extern Main.base(1)
  return ()
}
";

        /// 断られるプログラムに足すエフェクトとCの関数の宣言。`State`がこれを覚えれば、確かめの前に覚えたことになる。
        /// テキストのLIRはエフェクト、Cの宣言、`root`と関数の順に置く。
        const EXTRA_EFFECT: &str = "effect Main.Extra { never fail(obj) -> never }\n";
        const EXTRA_C: &str = "cfn \"Main.extra\" symbol \"rs_extra\" pure link [] (i64) -> i64\n";

        /// `BASE`を下ろしたmoduleと`State`。
        fn based() -> (JITModule, State) {
            let mut module = module();
            let mut state = State::default();
            lower(&mut module, BASE, &mut state).unwrap_or_else(|error| panic!("{error:?}"));
            (module, state)
        }

        /// `BASE`の後で`text`を下ろした失敗。確かめの失敗なら、moduleの宣言も`State`のどの欄 (記号の対応、定義した名前、
        /// エフェクトの番号、署名の語、知っているCの宣言) も元のままで、同じ`State`で続けて下ろせることも確かめる。
        fn refused(text: &str) -> Failure {
            let (mut module, mut state) = based();
            let declared = module.declarations().get_functions().count();
            let before = format!("{state:?}");
            // Cの宣言は`root`と関数の最初の行の前に足す
            let first = text
                .split_inclusive('\n')
                .scan(0, |at, line| {
                    let start = *at;
                    *at += line.len();
                    Some((start, line))
                })
                .find(|(_, line)| line.starts_with("fn ") || line.starts_with("root "))
                .map(|(start, _)| start)
                .expect("the program has a function");
            let text = format!(
                "{EXTRA_EFFECT}{}{EXTRA_C}{}",
                &text[..first],
                &text[first..]
            );
            let failure = lower(&mut module, &text, &mut state)
                .err()
                .expect("the lowering fails");
            assert!(failure.changed_nothing(), "{failure:?}");
            assert_eq!(module.declarations().get_functions().count(), declared);
            assert_eq!(format!("{state:?}"), before);
            assert_eq!(state.effect("Main.Extra"), None);
            lower(&mut module, BASE, &mut state).unwrap_or_else(|error| panic!("{error:?}"));
            failure
        }

        #[test]
        fn prelude() {
            let text = "\
effect Prelude.Panic { never panicked(obj) -> never, never again(obj) -> never }
fn main() -> unit {
  return ()
}
";
            assert!(
                matches!(refused(text), Failure::Prelude { effect } if effect == "Prelude.Panic")
            );
        }

        #[test]
        fn entry() {
            let text = "fn entry$main() -> float {\n  return 1.5\n}\n";
            assert!(
                matches!(refused(text), Failure::Entry { function } if function == "entry$main")
            );
        }

        #[test]
        fn start() {
            let text = "\
root start
fn start() -> (int, int) {
  return (1, 2)
}
fn entry$main(t.0: int) -> unit {
  return ()
}
";
            assert!(matches!(refused(text), Failure::Start { function } if function == "start"));
        }

        #[test]
        fn door() {
            let text = "\
fn \"Std.Async.resume_task\"(k.0: tobj, w.1: int) -> unit {
  decref k.0
  return ()
}
fn entry$main() -> unit {
  return ()
}
";
            assert!(matches!(
                refused(text),
                Failure::Door { function } if function == "Std.Async.resume_task"
            ));
        }

        #[test]
        fn c_symbol() {
            let text = "\
cfn \"Main.f\" symbol \"eml_fatal\" pure link [] (i64) -> i64
fn entry$main() -> unit {
  let a.0: int = extern Main.f(5)
  return ()
}
";
            assert!(matches!(
                refused(text),
                Failure::CSymbol { name, symbol, .. } if name == "Main.f" && symbol == "eml_fatal"
            ));
        }

        /// 知っている名前のCの関数を別の宣言で下ろせば、何も宣言する前に断る。`State::default()`には知っている名前が
        /// ないので、組んだアプリのobjectでは起こらない。
        #[test]
        fn c_mismatch() {
            let other = "\
cfn \"Main.base\" symbol \"rs_base\" pure link [] (i32) -> i32
fn other() -> unit {
  let a.0: int = extern Main.base(1)
  return ()
}
";
            assert!(matches!(refused(other), Failure::CMismatch(name) if name == "Main.base"));
        }

        /// すでにある名前の関数を別のシグネチャで下ろせば、どのビルドでも断る。宣言の後の失敗である。
        #[test]
        fn mismatch() {
            let first = "\
fn entry$main() -> unit {
  let n.0: int = call one()
  return ()
}
fn one() -> int {
  return 1
}
";
            let second = "\
fn second() -> unit {
  let n.0: int = call one(2)
  return ()
}
fn one(n.0: int) -> int {
  return n.0
}
";
            let mut module = module();
            let mut state = State::default();
            assert!(lower(&mut module, first, &mut state).is_ok());
            let failure = lower(&mut module, second, &mut state)
                .err()
                .expect("refused");
            assert!(matches!(&failure, Failure::Mismatch(name) if name == "one"));
            assert!(!failure.changed_nothing());
            // 宣言の後の失敗は`State`を使えなくする。後の呼び出しは何も変えずに断る
            let poisoned = lower(&mut module, first, &mut state)
                .err()
                .expect("refused");
            assert!(matches!(poisoned, Failure::Poisoned));
            assert!(poisoned.changed_nothing());
        }

        /// 使えなくした`State`は、何も変えずに断る。ホストは、下ろしの後の自分の失敗で`State::poison`を呼ぶ。
        #[test]
        fn poisoned() {
            let (mut module, mut state) = based();
            state.poison();
            let declared = module.declarations().get_functions().count();
            let before = format!("{state:?}");
            let failure = lower(
                &mut module,
                "fn f() -> unit {\n  return ()\n}\n",
                &mut state,
            )
            .err()
            .expect("refused");
            assert!(matches!(failure, Failure::Poisoned));
            assert!(failure.changed_nothing());
            assert_eq!(module.declarations().get_functions().count(), declared);
            assert_eq!(format!("{state:?}"), before);
        }

        /// 同じ名前と同じシグネチャの関数を2つ持つプログラムは、何も宣言する前に`Duplicate`で断り、moduleも`State`も
        /// 元のままにする。テキストのLIRは同じ名前を断るので、読んだプログラムの関数を写して作る。断らなければ、2つ目の
        /// 関数への呼び出しは1つ目の本体に結び付く。
        #[test]
        fn duplicate() {
            let mut program = parsed(
                "\
fn entry$main() -> unit {
  let n.0: int = call one(1)
  return ()
}
fn one(n.0: int) -> int {
  return n.0
}
",
            );
            program.functions.push(program.functions[1].clone());
            let program = trusted(program);
            let (mut module, mut state) = based();
            let declared = module.declarations().get_functions().count();
            let before = format!("{state:?}");
            let failure = lower::program(&mut module, &program, &mut state, Lowering::default())
                .err()
                .expect("refused");
            assert!(matches!(&failure, Failure::Duplicate(name) if name == "one"));
            assert!(failure.changed_nothing());
            assert_eq!(module.declarations().get_functions().count(), declared);
            assert_eq!(format!("{state:?}"), before);
            lower(&mut module, BASE, &mut state).unwrap_or_else(|error| panic!("{error:?}"));
        }

        #[test]
        fn symbol_clash() {
            let mut module = module();
            let mut state = State::default();
            state
                .symbols_mut()
                .claim(symbol("f:entry$main"), "f:other")
                .unwrap();
            let text = "fn entry$main() -> unit {\n  return ()\n}\n";
            let failure = lower(&mut module, text, &mut state).err().expect("refused");
            assert!(matches!(
                &failure,
                Failure::SymbolClash { first, second, .. } if first == "f:other" && second == "f:entry$main"
            ));
            assert!(!failure.changed_nothing());
        }

        /// `Origins`は、debugビルドで出どころの表がコードを変えたか、戻りアドレスが呼び出しの点の行になかったときの
        /// 失敗である。正しい下ろしはこれを起こさず、起こす入力はないので、下ろしから作らずに分け方だけを確かめる。
        /// 宣言の後の失敗なので、確かめの失敗と分ける。`Module`も同じである。
        #[test]
        fn origins_and_module_come_after_declaring() {
            assert!(!Failure::Origins("f".to_string()).changed_nothing());
            let error = cranelift_module::ModuleError::Undeclared("f".to_string());
            assert!(!Failure::Module(Box::new(error)).changed_nothing());
        }
    }
}
