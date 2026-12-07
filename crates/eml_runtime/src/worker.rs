//! `ctx.runtime`の後ろのworkerの構造体と、そこに失敗を記録する関数 (docs/spec/native.md の「実行の始めと終わり」)。
#![allow(unsafe_code)]

use eml_heap::{Ctx, Fault, Mode, Word};
use eml_sched::cells::{CellRef, Hold, Outcome};
use eml_sched::core::WorkerCore;
use eml_sched::driver::DriverKind;
use eml_sched::error::{RunFault, RuntimeError, SourceLocation};
use eml_sched::job::{Done, Root};
use eml_sched::policy::Standard;

use crate::enter::{FATAL_RECORDED, Fatal};
use crate::image::{CRow, FnRow, Image, NO_FILE};
use crate::limits::Limits;

/// コードの中の場所が分からない誤りの、関数の名前。
pub(crate) const NATIVE_CODE: &str = "<native code>";

/// runの間変わらない、関数とPAPとエントリを引く表。runは`sequence::run`の前に1回作り、どのworkerもそれを読む
/// (docs/spec/native.mdの「実行の始めと終わり」)。
pub(crate) struct Tables<'i> {
    image: &'i Image,
    /// `image.functions`の添字をコードのアドレスの順に並べたもの。アドレスから関数を探す冷たい道が使う。
    by_code: Vec<usize>,
    /// `image.paps`の添字を`rest`の順に並べたもの。部分適用がアダプタを探す。
    by_pap: Vec<usize>,
    /// `image.entries`を (アドレス, 署名の語) の組にして、アドレスの順に並べたもの。`code`の監査が、呼び出しの先をここで探す。
    by_entry: Vec<(usize, u64)>,
}

impl<'i> Tables<'i> {
    /// # Safety
    /// `image`の表は`'i`の間生きていて変わらない。
    pub(crate) unsafe fn new(image: &'i Image) -> Tables<'i> {
        // SAFETY: 呼ぶ側の約束
        let functions = unsafe { image.functions.as_slice() };
        let mut by_code: Vec<usize> = (0..functions.len()).collect();
        by_code.sort_by_key(|&i| functions[i].code.addr());
        // SAFETY: 呼ぶ側の約束
        let paps = unsafe { image.paps.as_slice() };
        let mut by_pap: Vec<usize> = (0..paps.len()).collect();
        by_pap.sort_by_key(|&i| paps[i].rest);
        // SAFETY: 呼ぶ側の約束
        let rows = unsafe { image.entries.as_slice() };
        let mut by_entry: Vec<(usize, u64)> =
            rows.iter().map(|row| (row.code.addr(), row.sig)).collect();
        by_entry.sort_unstable();
        Tables {
            image,
            by_code,
            by_pap,
            by_entry,
        }
    }
}

/// 1つのworkerが、`Ctx`の外に持つもの。workerの核と、動いている項の冷たい状態である。`Ctx`はこれを持たず、これも
/// `Ctx`を持たない。項の間は`ctx.runtime`の後ろにあり、エントリはそこから届く (docs/spec/native.mdの「`eml_enter`」)。
pub struct Worker<'t> {
    pub(crate) core: WorkerCore<Standard>,
    tables: &'t Tables<'t>,
    /// 根の`Task`。`Item::Root(Root::Main)`の始めの関数が返し、`Item::Root(Root::Result)`がエントリに渡す。workerの
    /// 構造体がその参照を1つ持つ。
    pub(crate) root: Option<Word>,
    /// 動いている項の冷たい状態。`NativeExec::enter`が項を開くときに書く。
    pub(crate) cur: Current,
    /// 今の上限の類とスタックの限度。類を変えるのは`limits::set`だけである。
    pub(crate) limits: Limits,
    pub(crate) exit: Option<i64>,
    /// 置いたpanicのメッセージの語。`Some(w)`なら、`w`は生きている文字列で、workerの構造体がその参照を1つ持つ。
    /// 書くのは`park_panic`だけで、取り出した者がその参照を持つ。
    pub(crate) panic: Option<Word>,
    pub(crate) error: Option<RuntimeError>,
    /// 検査モードで生成したコードが数える`RunStats`の数。添字は`COUNT_*`である。
    pub(crate) counts: [u64; COUNTS],
    /// runのdriverの出どころ。どのworkerもrunのものを持ち、タスクの行が`TaskCx`で読む (docs/spec/native.mdの「タスク」)。
    pub(crate) drivers: DriverKind,
    /// 根の表のうち、共有の印を付け終えた先頭の根の数。`mark_roots`が上げ、`root_set`が下げる
    /// (docs/spec/object-model.mdの「セッションの根」)。
    pub(crate) marked: usize,
}

/// 動いている項の冷たい状態。項の種類と、タスクの項ではそのセルと、項が預けた終わり方である
/// (docs/spec/native.mdの「`eml_enter`」)。
pub(crate) struct Current {
    pub(crate) kind: Running,
    /// 項が預けた終わり方。`enter`はエントリが戻った後にそれを取り、`cells::finish`に渡す。`None`のまま戻ったタスクの
    /// 項は、待ちに入ったタスクである。
    pub(crate) outcome: Option<Outcome>,
    /// channelの予約。予約の行が置き、続く確定の行が取り出す。予約から確定までのコードには、安全点も切り替えも捕まえる
    /// 失敗もない (docs/spec/tasks.mdの「channel」)。だから予約は、置いた項の中で確定され、項は予約を持ったまま終わらない。
    /// `returned`は、予約を残して終わった項を内部の誤りにする。`opened`は項を開くたびに新しい`Current`を書くので、
    /// 前の項の予約が後の項に届くことはない。
    pub(crate) hold: Option<Hold>,
    /// 項が根のスコープを核に置いたか。置くのは`main`の項だけである。核はそれを`eml_runtime`に見せないので、ここで持つ。
    /// 置かなかった`main`の項はrunの最後の根の項になり、`returned`はそこで登録表を確かめる
    /// (docs/spec/native.mdの「実行の始めと終わり」)。
    pub(crate) rooted: bool,
}

/// 動いている項の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Running {
    Root(Root),
    /// タスクの項と、そのタスクのセルである。
    Task(CellRef),
    /// 仕事の項と、仕事の終わりをどうするかである。
    Job(Done),
}

/// `eml_rt_audit_count`の`which`の語。
pub const COUNT_BOXES: i64 = 0;
pub const COUNT_UNBOXES: i64 = 1;
pub const COUNT_UNWOUND_FRAMES: i64 = 2;
pub const COUNT_REUSES: i64 = 3;
pub(crate) const COUNTS: usize = 4;

/// `eml_rt_audit_data`の`what`の語。誤りに付ける4つの文言を選ぶ。
pub const DATA_UNPACK: i64 = 0;
pub const DATA_SWITCH: i64 = 1;
pub const DATA_RELEASE: i64 = 2;
pub const DATA_STRUCT_UNBOX: i64 = 3;

/// ネイティブのコードの中の場所。関数のコードのアドレスと、その関数の地点の1つである。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct At {
    pub function: usize,
    pub site: Option<u32>,
}

impl<'t> Worker<'t> {
    pub(crate) fn new(
        core: WorkerCore<Standard>,
        tables: &'t Tables<'t>,
        drivers: DriverKind,
    ) -> Worker<'t> {
        Worker {
            core,
            tables,
            root: None,
            cur: Current {
                kind: Running::Root(Root::Main),
                outcome: None,
                hold: None,
                rooted: false,
            },
            limits: Limits::new(None),
            exit: None,
            panic: None,
            error: None,
            counts: [0; COUNTS],
            drivers,
            marked: 0,
        }
    }

    fn function(&self, address: usize) -> Option<&FnRow> {
        let tables = self.tables;
        // SAFETY: `Tables::new`の約束
        let functions = unsafe { tables.image.functions.as_slice() };
        let after = tables
            .by_code
            .partition_point(|&i| functions[i].code.addr() <= address);
        let row = &functions[*tables.by_code.get(after.checked_sub(1)?)?];
        (address - row.code.addr() < row.size as usize).then_some(row)
    }

    /// 組み込みの`Panic`と`IO`のマシンの番号 (`Image.panic_effect`、`Image.io_effect`)。
    pub(crate) fn raise_effects(&self) -> (u32, u32) {
        let image = self.tables.image;
        (image.panic_effect, image.io_effect)
    }

    /// `address`にあるエントリのコードの署名の語。imageにそのエントリがなければ`None`。
    pub(crate) fn entry_sig(&self, address: usize) -> Option<u64> {
        let by_entry = &self.tables.by_entry;
        let i = by_entry
            .binary_search_by_key(&address, |&(code, _)| code)
            .ok()?;
        Some(by_entry[i].1)
    }

    /// 番地`address`にある`Image.c`の行と、その添字。生成したコードが渡す語は`DATUM_C`の値なので、どの行の番地でも
    /// ないものは`None`である。行は番地の比較だけで選び、語をポインタとしては使わない。
    pub(crate) fn c_row(&self, address: usize) -> Option<(u32, &'t CRow)> {
        // SAFETY: `Tables::new`の約束
        let rows = unsafe { self.tables.image.c.as_slice() };
        let offset = address.checked_sub(rows.as_ptr().addr())?;
        if offset % size_of::<CRow>() != 0 {
            return None;
        }
        let index = offset / size_of::<CRow>();
        Some((u32::try_from(index).ok()?, rows.get(index)?))
    }

    /// `rest`個の引数を待つPAPのアダプタのコード。
    pub(crate) fn pap(&self, rest: u32) -> Option<*const u8> {
        let tables = self.tables;
        // SAFETY: `Tables::new`の約束
        let paps = unsafe { tables.image.paps.as_slice() };
        let i = tables
            .by_pap
            .binary_search_by_key(&rest, |&i| paps[i].rest)
            .ok()?;
        Some(paps[tables.by_pap[i]].code)
    }

    /// `at`での`fault`の誤り。関数の名前は、そのアドレスをコードに含む関数のものである。
    pub(crate) fn error_at(&self, fault: RunFault, at: Option<At>) -> RuntimeError {
        let Some(row) = at.and_then(|at| self.function(at.function)) else {
            return RuntimeError::Fault {
                fault,
                function: NATIVE_CODE.to_string(),
                at: None,
            };
        };
        let image = self.tables.image;
        // SAFETY: `Tables::new`の約束
        let (name, sites) = unsafe { (row.name.as_str(), row.sites.as_slice()) };
        let site = at
            .and_then(|at| at.site)
            .and_then(|i| sites.get(i as usize));
        let at = site.filter(|s| s.file != NO_FILE).map(|s| {
            // SAFETY: `Tables::new`の約束
            let files = unsafe { image.files.as_slice() };
            SourceLocation {
                // SAFETY: `Tables::new`の約束
                path: unsafe { files[s.file as usize].as_str() }.to_string(),
                line: s.line,
                column: s.column,
            }
        });
        RuntimeError::Fault {
            fault,
            function: name.to_string(),
            at,
        }
    }
}

/// `ctx.runtime`の後ろのworker。
///
/// # Safety
/// `ctx.runtime()`は生きている`Worker`を指す。それは`Worker::new`で作り、その`Tables`がまだ生きているもので、
/// 書き込めるポインタを通して置いてある。返した借用が生きている間、ほかの誰もその`Worker`を読み書きしない。ほかの
/// 参照はなく、持ち主もそれに触れない。呼ぶ側は、返した借用を通して`tables`を置き換えない。借用の寿命は呼ぶ側が
/// 選ぶので、置き換えると、より短く生きる`Tables`を残しうる。`NativeExec`は、`run`の間だけworkerを置き、置いている間は持ち主への参照を
/// 作らないことでこれを満たす (docs/spec/native.mdの「`eml_enter`」)。`Ctx::set_runtime`は安全な関数で、ほかの
/// コードも任意のポインタを置けるので、この前提は型では守れない。
pub(crate) unsafe fn of<'a, M: Mode>(ctx: &'a mut Ctx<M>) -> &'a mut Worker<'a> {
    let worker = ctx.runtime().cast::<Worker<'a>>();
    assert!(!worker.is_null(), "no native run holds this context");
    // SAFETY: 呼ぶ側の約束。この借用は`ctx`の借用と一緒に終わるので、2つが同時にあることはない
    unsafe { &mut *worker }
}

/// `ctx.runtime`の後ろのworkerと`ctx`の両方を貸す。上限の類を書くサービスは、workerの上限と`Ctx`の`stack_limit`を
/// 一緒に書くのでこれを使う。
///
/// # Safety
/// `of`と同じ。返した2つの借用は重ならない。`Worker`は`Ctx`を持たず、`Ctx`も`Worker`を持たないためである
/// (docs/spec/native.mdの「`eml_enter`」)。返したworkerの借用が生きている間、呼ぶ側は`ctx`から`of`か`record`で
/// 2つ目の借用を作らない。
pub(crate) unsafe fn split<'a, M: Mode>(
    ctx: &'a mut Ctx<M>,
) -> (&'a mut Worker<'a>, &'a mut Ctx<M>) {
    let worker = ctx.runtime().cast::<Worker<'a>>();
    assert!(!worker.is_null(), "no native run holds this context");
    // SAFETY: 呼ぶ側の約束。workerは`ctx`の外にある別の場所で、ほかに借りるものはない
    (unsafe { &mut *worker }, ctx)
}

/// 根の表のうち、先頭の`marked`個より後ろの根に共有の印を付け、`marked`を表の長さにする。forkの3か所
/// (`eml_rt_fork`、`AsyncForkJob`の行、`Async`のタスクを始める行) が、ほかのIDへ値を渡す前に呼ぶ。こうすれば、子の
/// IDも根を読める (docs/spec/object-model.mdの「セッションの根」)。受け手はヒープの今のworkerである。根の値は`Unr`
/// なので`lin`の物体に届かず、`share`は印を付けるだけである。新しい根がなければ、確保も`share`もしない。
///
/// # Safety
/// `ctx`はこのworkerの生きている`Ctx`で、呼ぶ側は`Ctx::heap_mut`の前提を守っている。根の語は、`Ctx::root_set`の前提の
/// とおり、即値か、このヒープか付けた塊の生きている物体を指す。根から届くevidenceは退いたものだけなので、根は
/// `heap_mut`の前提が`share`から外す物体に届かない (docs/spec/object-model.mdの「evidenceの3つの物体」)。
pub(crate) unsafe fn mark_roots<M: Mode>(
    marked: &mut usize,
    ctx: &mut Ctx<M>,
) -> Result<(), RunFault> {
    let len = ctx.roots().len();
    if *marked >= len {
        return Ok(());
    }
    let id = ctx.heap().worker();
    for i in *marked..len {
        let Some(&Some(root)) = ctx.roots().nth(i) else {
            continue;
        };
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.heap_mut().share(root, id) }?;
    }
    *marked = len;
    Ok(())
}

/// `at`での`fault`の誤りをworkerの構造体へ移し、駆動にそれを伝える符号を返す。誤りは`Err`が`shim`に届く前に移す。
/// 致命的な誤りの道は、デストラクタを持たないフレームしかまたがないためである (docs/spec/native.md の「`eml_fatal`」)。
///
/// # Safety
/// `of`と同じ。
pub unsafe fn record<M: Mode>(ctx: &mut Ctx<M>, fault: RunFault, at: Option<At>) -> Fatal {
    // SAFETY: 呼ぶ側の約束
    let worker = unsafe { of(ctx) };
    let error = worker.error_at(fault, at);
    worker.keep(error)
}

/// `record`と同じだが、誤りは根のタスクの失敗である。根の結果の項で捕まえられなかった失敗は、エントリの関数が
/// `root_result`で起こし直したもので、位置を持たず、`entry$`を除いたエントリの関数の名前を付ける
/// (docs/spec/scheduler.mdの「誤り、止めること、終わり」)。
///
/// # Safety
/// `of`と同じ。
pub(crate) unsafe fn record_root<M: Mode>(
    ctx: &mut Ctx<M>,
    fault: RunFault,
    at: Option<At>,
) -> Fatal {
    // SAFETY: 呼ぶ側の約束
    let worker = unsafe { of(ctx) };
    let error = match worker.error_at(fault, at) {
        RuntimeError::Fault {
            fault, function, ..
        } => RuntimeError::Fault {
            fault,
            function: function
                .strip_prefix("entry$")
                .map_or(function.clone(), str::to_string),
            at: None,
        },
        error => error,
    };
    worker.keep(error)
}

impl Worker<'_> {
    /// 誤り`error`をworkerの構造体へ移し、駆動にそれを伝える符号を返す。
    fn keep(&mut self, error: RuntimeError) -> Fatal {
        let previous = self.error.replace(error);
        debug_assert!(previous.is_none(), "an error was already recorded");
        Fatal {
            code: FATAL_RECORDED,
            site: 0,
        }
    }
}

/// メッセージの語をworkerが持つpanicを置く。語はworkerの構造体に、`Fault::Engine`は`ctx`に置く。だから
/// `ctx.native.fault`が0でないのは、ちょうど失敗を置いている間である。
///
/// # Safety
/// - `of`と同じ
/// - `message`は、この`ctx`のヒープか、それに付けた塊の生きている文字列である
/// - 呼ぶ側は`message`の参照を1つ持ち、その参照はworkerの構造体へ移る。呼ぶ側はその後、この語を使わず手放さない
/// - 失敗を置いていない。faultの語は0で、workerの構造体はメッセージを持たない。これを破ると前の語が漏れるが、
///   未定義の動作にはならない
pub unsafe fn park_panic<M: Mode>(ctx: &mut Ctx<M>, message: Word) {
    // SAFETY: 呼ぶ側の約束
    let previous = unsafe { of(ctx) }.panic.replace(message);
    debug_assert!(previous.is_none(), "a panic was already parked");
    let previous = ctx.set_fault(Fault::Engine);
    debug_assert!(previous.is_none(), "a fault was already parked");
}

#[cfg(test)]
pub(crate) mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicPtr, Ordering};

    use eml_heap::{Buffering, Fast, HostRef, Owners, StdHost};
    use eml_sched::config::{RunConfig, Seat};
    use eml_sched::core::WorkerCore;
    use eml_sched::exec::{Env, Halt, Place, Workers};
    use eml_sched::policy::Standard;
    use eml_sched::sequence::{self, Start};

    use crate::exec::NativeExec;

    /// 核を1つだけ貸すfactory。`body`は`Option<F>`を指し、`call`はその`F`の型の呼び方である。`run`を呼ばないので、
    /// どの項も動かない。
    struct Lend {
        body: AtomicPtr<()>,
        call: unsafe fn(*mut (), WorkerCore<Standard>),
    }

    /// `body`の`Option<F>`から`F`を取り出して`core`で呼ぶ。
    ///
    /// # Safety
    /// `body`は、生きている`Option<F>`を指し、ほかに借りるものはない。
    unsafe fn call<F: FnOnce(WorkerCore<Standard>)>(body: *mut (), core: WorkerCore<Standard>) {
        // SAFETY: 呼ぶ側の約束
        let f = unsafe { &mut *body.cast::<Option<F>>() }.take();
        if let Some(f) = f {
            f(core);
        }
    }

    impl Workers for Lend {
        type Exec = NativeExec<'static, Fast>;
        type Retired = ();

        fn policy(&self, place: Place) -> Standard {
            Standard::of(Default::default(), matches!(place, Place::Main) as u32)
        }

        unsafe fn on_worker(
            &self,
            mut env: Env<'_, Standard>,
            _run: impl FnOnce(*mut NativeExec<'static, Fast>) -> Result<(), Halt>,
        ) {
            let body = self.body.swap(std::ptr::null_mut(), Ordering::Relaxed);
            if let Some(core) = env.take_core()
                && !body.is_null()
            {
                // SAFETY: `with_core`は、`sequence::run`が戻るまで生きている`Option<F>`を置き、取り出すのはここの1回だけである
                unsafe { (self.call)(body, core) };
            }
        }
    }

    /// runの手順から借りた核で`f`を呼ぶ。核は`sequence::run`の中でしか作れないので、エントリのテストはworkerの構造体を
    /// これで作る。runは合わせた席でworkerを1つ持ち、どの項も動かさないので、`f`は呼ぶスレッドのfactoryの中で動く。
    /// 核は`Send`でないので、`R: Send`は核を結果として返すことを断る。`f`が捕らえた場所に核を書き出すことは断らず、
    /// 核とそれを持つworkerの構造体を`f`の中で落とすのは、使うテストの決まりである。
    pub(crate) fn with_core<R: Send>(f: impl FnOnce(WorkerCore<Standard>) -> R) -> R {
        let mut out = None;
        let mut body = Some(|core: WorkerCore<Standard>| {
            out = Some(catch_unwind(AssertUnwindSafe(|| f(core))));
        });
        let call = call_of(&body);
        let lend = Lend {
            body: AtomicPtr::new((&raw mut body).cast()),
            call,
        };
        let mut config = RunConfig::default();
        config.seat = Seat::Merged;
        let host = HostRef::new(Arc::new(StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )));
        let owners = Owners::new();
        let start = Start {
            owners: &owners,
            host: &host,
            config: &config,
            driver: None,
            session: None,
        };
        // SAFETY: factoryは`run`を呼ばず、`Exec`は動かない。`cells`に何も渡さない
        let _ = unsafe { sequence::run(&lend, start) };
        drop(body);
        match out.expect("the run lends its core") {
            Ok(r) => r,
            Err(payload) => resume_unwind(payload),
        }
    }

    fn call_of<F: FnOnce(WorkerCore<Standard>)>(
        _: &Option<F>,
    ) -> unsafe fn(*mut (), WorkerCore<Standard>) {
        call::<F>
    }
}
