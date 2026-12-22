//! スケジューラのループが項を動かす`Exec`の実装と、`eml_enter`のただ1つの呼び手 (docs/spec/native.mdの「`eml_enter`」)。
//!
//! このファイルは、workerの持ち主`NativeExec`への参照を作らない。`Worker`、その核、`Ctx`へは、runのcallbackが受け
//! 取った1つの`*mut NativeExec`から導いた欄の場所を通してだけ届く。`ctx.runtime`を置くのは`Published::new`だけで、
//! 下ろすのはその`Drop`だけである。
#![allow(unsafe_code)]

use std::mem::ManuallyDrop;

use eml_heap::{Ctx, IDLE, Word};
use eml_sched::cells;
use eml_sched::core::WorkerCore;
use eml_sched::error::{CodeAt, RunFault, RuntimeError};
use eml_sched::exec::{Exec, Halt};
use eml_sched::job::{End, Entry, EntryKind, Item, Root};
use eml_sched::policy::Standard;

use crate::arch::eml_enter;
use crate::enter::{FATAL_FAULT, FATAL_PANICKED, FATAL_RECORDED, Fatal};
use crate::image::{Door, Entrances};
use crate::limits;
use crate::mode::Engine;
use crate::par;
use crate::run;
use crate::services;
use crate::worker::{Bottom, Current, NATIVE_CODE, Running, Worker};

/// タスクの項と仕事の項に入るときの`argv`の語の数。`Entry`の腕は3語まで書く。`argv[0]`に閉包か継続を書き、再開では
/// `argv[1]`に起こしを、`argv[2]`に操作の番号を書く。`Job`の腕は`argv[0]`に閉包を書く。どの`Door`も結果を`argv[0]`に
/// 残す。
const ARGV_WORDS: usize = 3;

// `Entrances`の文書とdocs/spec/native.mdの「`Image`」は3語と書くので、数を変えたらそれらも見直す
const _: () = assert!(ARGV_WORDS == 3);

/// 1つのworkerの`Exec`。factoryのフレームの中にあり、runの間は動かない。`Worker`は`Ctx`を持たず、`Ctx`も`Worker`を
/// 持たないので、エントリが`ctx.runtime`から作る`&mut Worker`と、エントリの`&mut Ctx`は重ならない。
pub(crate) struct NativeExec<'t, M: Engine> {
    // 持ち主のフレームの巻き戻しは`Ctx`を落とさずにリークする (SM-9)
    ctx: ManuallyDrop<Ctx<M>>,
    worker: Worker<'t>,
    entrances: Entrances,
}

impl<'t, M: Engine> NativeExec<'t, M> {
    pub(crate) fn new(
        ctx: ManuallyDrop<Ctx<M>>,
        worker: Worker<'t>,
        entrances: Entrances,
    ) -> NativeExec<'t, M> {
        NativeExec {
            ctx,
            worker,
            entrances,
        }
    }

    /// `run`に自分へのポインタを1つ渡して呼び、その間`ctx.runtime`にworkerを置く。返すときにはもう置いていない。
    /// `Ctx`は`ManuallyDrop`のまま返すので、受け取った側の巻き戻しもそれを落とさない。
    pub(crate) fn run(
        mut self,
        run: impl FnOnce(*mut NativeExec<'t, M>) -> Result<(), Halt>,
    ) -> (Result<(), Halt>, ManuallyDrop<Ctx<M>>, Worker<'t>) {
        let this: *mut NativeExec<'t, M> = &raw mut self;
        let ran = {
            // SAFETY: `this`は上の局所変数を指し、`run`が戻るまで、このフレームはそれに名前で触れない
            let _published = unsafe { Published::new(this) };
            run(this)
        };
        let NativeExec { ctx, worker, .. } = self;
        (ran, ctx, worker)
    }
}

/// `ctx.runtime`にworkerを置いている間。落とすと下ろす。
struct Published<M: Engine> {
    ctx: *mut Ctx<M>,
}

impl<M: Engine> Published<M> {
    /// # Safety
    /// `this`は生きている`NativeExec`を指し、これを落とすまで動かず落ちない。その間、持ち主はそれへの参照を作らない。
    unsafe fn new(this: *mut NativeExec<'_, M>) -> Published<M> {
        // SAFETY: 呼ぶ側の約束。`this`は生きていて動かない
        let ctx = unsafe { ctx_of(this) };
        // SAFETY: 呼ぶ側の約束。workerの場所は`this`から導き、参照を通らない
        unsafe { (*ctx).set_runtime(worker_of(this).cast()) };
        Published { ctx }
    }
}

impl<M: Engine> Drop for Published<M> {
    fn drop(&mut self) {
        // `Halt::Panicked`の後も、`Ctx`に許すただ1つの書き込みである (docs/spec/native.mdの「`eml_enter`」)
        // SAFETY: `new`の約束により`Ctx`はまだ生きていて、ほかに借りるものはない
        unsafe { (*self.ctx).set_runtime(std::ptr::null_mut()) };
    }
}

/// `this`の`Ctx`の場所。`ManuallyDrop`は`#[repr(transparent)]`なので、その場所は`Ctx`の場所でもある。場所を作るだけで、
/// 読み書きしない。
///
/// # Safety
/// `this`は、runのcallbackが受け取った`*mut NativeExec`か、それから導いたポインタで、生きている`NativeExec`をその場所の
/// まま指す。
unsafe fn ctx_of<M: Engine>(this: *mut NativeExec<'_, M>) -> *mut Ctx<M> {
    // SAFETY: 呼ぶ側の約束。欄の場所を作るだけである
    unsafe { (&raw mut (*this).ctx).cast() }
}

/// `this`のworkerの場所。場所を作るだけで、読み書きしない。
///
/// # Safety
/// `ctx_of`と同じ。
unsafe fn worker_of<'t, M: Engine>(this: *mut NativeExec<'t, M>) -> *mut Worker<'t> {
    // SAFETY: 呼ぶ側の約束。欄の場所を作るだけである
    unsafe { &raw mut (*this).worker }
}

impl<'t, M: Engine> Exec for NativeExec<'t, M> {
    type M = M;
    type P = Standard;

    unsafe fn with<R>(
        this: *mut Self,
        f: impl FnOnce(&mut WorkerCore<Standard>, &mut Ctx<M>) -> R,
    ) -> R {
        // SAFETY: `Exec::with`の約束 (SM-5)。核と`Ctx`は互いに重ならない欄の場所で、2つの借用は`f`が戻ると終わる
        let (core, ctx) = unsafe { (&mut (*worker_of(this)).core, &mut *ctx_of(this)) };
        f(core, ctx)
    }

    unsafe fn enter(this: *mut Self, item: Item) -> Result<(), Halt> {
        // SAFETY: SM-5により、`this`はrunのcallbackが受け取ったポインタで、`this`から導いた借用はどれも生きていない。
        // 欄の場所から写しを読むだけで、参照は作らない
        let entrances = unsafe { (*this).entrances };
        // タスクの項と仕事の項は、このフレームの語で入る。workerどうしは同時にそうした項に入りうるからである。runの
        // `argv`は根の項だけのもので、それを使うのは根の項を動かすworker 0のスレッドだけである
        // (docs/spec/native.mdの「`Image`」)。場所は`&raw mut`と同じ`addr_of_mut!`でここで1回だけ取り、この後は
        // 配列を名前で使わない。参照は作らない
        let mut words = [0u64; ARGV_WORDS];
        let argv = match item {
            Item::Root(_) => entrances.argv,
            Item::Entry(_) | Item::Job(_) => std::ptr::addr_of_mut!(words).cast::<u64>(),
        };
        // SAFETY: docs/spec/scheduler.mdの「workerのループ」により、ループは`item`をその項のIDの下で開き、`Entry`は
        // `schedule`が作ったもので、`Job`はループが取ったものである。`Entry`のもとの`Runnable`は、`run`のK-1が
        // 許すものか、エンジンかループが`cells`の関数から受け取ってそのまま積んだものである。`argv`は上で
        // 選んだものである。SM-5により、`this`から導いた借用はどれも生きていない。`opened`が作る借用は、それが
        // 戻るときに終わる
        let door = match unsafe { opened(this, entrances, item, argv.cast()) } {
            Ok(door) => door,
            // SAFETY: SM-5。`this`から導いた借用はどれも生きていない
            Err(error) => return unsafe { stop(this, error) },
        };
        let Door { thunk, code, .. } = door;
        // SAFETY: `run`の約束 (`Door`を`argv`で呼ぶことと、K-2)。`ctx`は`this`から導いた場所で、この呼び出しを
        // またいで参照を持たない。`argv`は、根の項では`entrances.argv`で、ほかの項ではこのフレームの`ARGV_WORDS`語で
        // あり、どちらもこのworkerのスレッドだけが使う
        let packed = unsafe { eml_enter(ctx_of(this).cast(), thunk, code, argv) };
        if let Err(Fatal { code, .. }) = Fatal::entered(packed) {
            // SAFETY: SM-5。エントリは戻り、`this`から導いた借用はどれも生きていない
            return unsafe { fatal(this, code) };
        }
        // SAFETY: SM-5により、エントリは戻り、`this`から導いた借用はどれも生きていない。この2つの借用は`returned`の
        // 間だけである。`opened`はこの項について`Ok`を返し、`worker.cur`を書いた。`argv`は項が入った場所で、`argv[0]`は
        // 初期化されている (根の項では`run`の`argv`の約束、ほかの項ではK-2)。根の項の結果は`run`の`result_rc`の約束、
        // 仕事の結果はK-4、預けた終わり方はK-3、`cells`と核はK-1による
        let ended = unsafe {
            let (ctx, worker) = (&mut *ctx_of(this), &mut *worker_of(this));
            returned(ctx, worker, &entrances, argv.cast())
        };
        match ended {
            Ok(()) => Ok(()),
            Err(Ended::Exit) => {
                // SAFETY: 上と同じ
                let _ = unsafe { (*ctx_of(this)).flush() };
                Err(Halt::Stopped)
            }
            // SAFETY: 上と同じ
            Err(Ended::Error(error)) => unsafe { stop(this, error) },
        }
    }
}

/// 項を開く。`Current`に項を書き、`argv`に引数を置き、エントリを返す。タスクの項は`cells`で開く。始めるタスクでは閉包を
/// 始めたタスクのIDから移し戻し、再開するタスクでは`Registry::resumed`が返す起こしを渡す (docs/spec/scheduler.mdの
/// 「workerのループ」)。入る所の`Door`がない項は、`cells`もヒープも使う前に内部の誤りで断る。
///
/// # Safety
/// `this`は`Exec::enter`が受け取ったポインタで、`this`から導いた借用はどれも生きていない。ループは`item`を、その項の
/// IDの下で開いた。`item`が`Entry`なら、ループが`WorkerCore::schedule`で (docs/spec/scheduler.mdの「workerのループ」)、
/// `run`のK-1が許す`Runnable`か、エンジンかループが`cells`の関数から受け取ってそのまま積んだ`Runnable`から
/// 作ったもので、その語の参照を1つ持つ。`Job`なら、ループが取った仕事で、その閉包の参照を1つ持つ。`entrances`は`run`に
/// 渡したものである。`argv`は、根の項では`entrances.argv`で、ほかの項では、ほかのスレッドが届かない`ARGV_WORDS`語の
/// 書ける場所を指す。
unsafe fn opened<M: Engine>(
    this: *mut NativeExec<'_, M>,
    entrances: Entrances,
    item: Item,
    argv: *mut Word,
) -> Result<Door, RuntimeError> {
    // SAFETY: 呼ぶ側の約束。この2つの借用は、この関数が戻ると終わる
    let (ctx, worker) = unsafe { (&mut *ctx_of(this), &mut *worker_of(this)) };
    // 底までの中断の理由は、項の底が取るか、取らずにrunが終わる。前の項の理由が残っていれば、この項の中断と取り違える
    // ので、どのビルドでも確かめる (docs/spec/native.mdの「実行の始めと終わり」)
    if worker.bottom.is_some() {
        return Err(internal(
            "an abort to the bottom is left from an earlier item",
        ));
    }
    // 分かれた席のメインのworkerの最初の項は固定したタスクである。呼ぶスレッドのスタックをここで1回だけ測り、
    // 小さすぎればタスクにもヒープにも触れる前にrunを止める (docs/spec/native.mdの「メインのworker」)
    if worker.limits.later {
        let (base, top) = run::caller_stack()?;
        worker.core.set_stack(base, top);
        worker.limits.bounds = Some(limits::Bounds::new(base, run::CALLER_HARD_MARGIN));
        worker.limits.later = false;
    }
    let (kind, door) = match item {
        Item::Root(Root::Main) => {
            // 根の項の最初は`main`なので、ここで断れば、プログラムのコードはまだ何も動いていない
            if let Some(error) = refused(worker, &entrances) {
                return Err(error);
            }
            (Running::Root(Root::Main), entrances.main)
        }
        Item::Root(Root::Result) => match (entrances.root_result, worker.root.take()) {
            (Some(door), Some(root)) => {
                // SAFETY: 呼ぶ側の約束により、根の項の`argv`は`entrances.argv`で、`run`の約束により少なくとも1語の
                // 書ける場所である。根の項はworker 0だけが動かし、ほかの項はそれぞれのフレームの語で入るので、この場所を
                // 使うのはworker 0のスレッドだけである
                unsafe { argv.write(root) };
                (Running::Root(Root::Result), door)
            }
            _ => return Err(internal("the root's result has no entry")),
        },
        Item::Entry(entry) => {
            let cell = entry.cell;
            // 入る所の`Door`がなければ、`cells`もヒープも使う前に断るので、どのタスクの状態も変わらない。項の語は
            // ヒープに残り、`Registry::started`と`Registry::resumed`が断ったときと同じく、失敗したrunがヒープとともに
            // 捨てる
            let door = match entry.kind {
                EntryKind::Start => entrances.start.ok_or("a task start has no entry"),
                EntryKind::Resume { .. } => {
                    entrances.resume.ok_or("a task resumption has no entry")
                }
                // 操作の待ちからの再開は、操作の番号も受け取る所にだけ入る (docs/spec/native.mdの「タスク」)
                EntryKind::ResumeIo { .. } => entrances
                    .resume_io
                    .ok_or("a task resumption from an operation has no entry"),
            }
            .map_err(internal)?;
            // SAFETY: 呼ぶ側の約束。`entry`はループが、K-1の許す`Runnable`か、エンジンかループが`cells`の関数から
            // 受け取ってそのまま積んだ`Runnable`から作り、その語の参照を1つ持つ。`argv`はこのworkerだけが届く
            // `ARGV_WORDS`語である
            unsafe { opened_entry(ctx, worker, argv, entry) }?;
            (Running::Task(cell), door)
        }
        Item::Job(job) => {
            // 入る所の`Door`がなければ、タスクの項と同じく、何もする前に断る
            let door = entrances
                .job
                .ok_or_else(|| internal("a job has no entry"))?;
            // 仕事の閉包は仕事のIDへの印を持ち、項はそのIDの下で動くので、移し戻さない。`Job.site`は読まない
            // SAFETY: 呼ぶ側の約束。`argv`はこのworkerだけが届く`ARGV_WORDS`語である。ループが取った仕事は閉包の参照を
            // 1つ持ち、それを`door`に渡す
            unsafe { argv.write(job.g.into_word()) };
            (Running::Job(job.done), door)
        }
    };
    worker.cur = Current {
        kind,
        outcome: None,
        hold: None,
        rooted: false,
    };
    // 項の類は項の種類が決める。前の項が残した類はここで消える (docs/spec/native.mdの「タスクの上限」)
    limits::set(
        worker,
        ctx,
        limits::of_item(matches!(kind, Running::Task(_))),
    );
    // 昇格前のforkの輪は、項の始めに中身に触れずに空にする。致命的に戻った項の輪は切られたフレームを指したままなので、
    // これが次に読まれる前の初期化を兼ねる (docs/spec/native.mdの「`par`」)。左の子のバックトレースのスタックも同じで、
    // 積むのは検査モードだけである (`par::Traces`の約束)
    worker.latent.reset();
    if M::CHECKED {
        worker.traces.clear();
        worker.aborted = None;
    }
    ctx.set_clock(IDLE);
    Ok(door)
}

/// runがエントリに渡すものを、入るコードが取らなければ、その誤り。始めの関数がなければ`main`はエントリで、何も
/// 取らない。あれば`main`は始めの関数で何も取らず、`root_result`のエントリは根の`Task`を1つ取る。数の合わない
/// 関数を走らせると、引数でない語を物体として読みうるので、どのビルドでも、根の項がコードに入る前に断る
/// (docs/spec/lir.mdの「エンジンの約束」)。タスクの項と仕事の項の`Door`も、あれば同じときに確かめる。
/// `enter`はそれらに決まった数の語を渡すので (`start`と`job`は1つ、`resume`は2つ、`resume_io`は3つ)、数の違う
/// `Door`は最初のタスクを待たずに断る (docs/spec/native.mdの「`Image`」)。
fn refused(worker: &Worker<'_>, entrances: &Entrances) -> Option<RuntimeError> {
    let (door, what) = misfit(entrances)?;
    Some(worker.error_at(
        RunFault::Internal(what),
        Some(CodeAt {
            function: door.code.addr(),
            site: None,
        }),
    ))
}

/// `refused`の確かめで、数の合わない`Door`とその誤りの文。セッションのrunも、runを始める前に同じ確かめをする。
pub(crate) fn misfit(entrances: &Entrances) -> Option<(Door, &'static str)> {
    if entrances.shown.is_some() && !entrances.result_rc {
        // 数える語でない結果を写すと、速いモードは物体でない語を文字列として読む (docs/spec/lir.mdの「エンジンの約束」のP4)
        return Some((
            entrances.root_result.unwrap_or(entrances.main),
            "the shown entry does not return an object",
        ));
    }
    Some(match entrances.root_result {
        None if entrances.main.params != 0 => {
            (entrances.main, "the entry function takes parameters")
        }
        Some(_) if entrances.main.params != 0 => {
            (entrances.main, "the start function takes parameters")
        }
        Some(result) if result.params != 1 => {
            (result, "the entry function does not take one parameter")
        }
        _ => {
            let items = [
                (entrances.start, 1),
                (entrances.resume, 2),
                (entrances.resume_io, 3),
                (entrances.job, 1),
            ];
            let door = items
                .into_iter()
                .find_map(|(door, words)| door.filter(|door| door.params != words))?;
            (
                door,
                "a task or job door does not take the words of its items",
            )
        }
    })
}

/// タスクの項を`cells`で開き、項が入る`Door`の引数を`argv`に置く。
///
/// # Safety
/// `ctx`と`worker`は`Exec::enter`の`this`から導いたこのworkerのものである。ループは`entry`を、タスクのID
/// (`entry.worker`) の下で開いた。`entry`は、ループが`WorkerCore::schedule`で (docs/spec/scheduler.mdの「workerの
/// ループ」)、`run`のK-1が許す`Runnable`か、エンジンかループが`cells`の関数から受け取ってそのまま積んだ`Runnable`から
/// 作ったもので、その語の参照を1つ持つ。`argv`は`opened`の約束のとおりである。
unsafe fn opened_entry<M: Engine>(
    ctx: &mut Ctx<M>,
    worker: &mut Worker<'_>,
    argv: *mut Word,
    entry: Entry,
) -> Result<(), RuntimeError> {
    let Entry {
        cell, kind, word, ..
    } = entry;
    let registry = worker.core.shared();
    let (wake, op) = match kind {
        EntryKind::Start => {
            // 登録表のlockは、この文が終わると放す。lockを持つ間は核のメソッドを呼ばない
            let spawner = registry.lock().started(cell).map_err(cell_fault)?;
            // 閉包は、始めたタスクが`Registry::start`でこのタスクのIDへ`share`した参照で、この項だけが持つ。動かす前に
            // 今のID、つまりこのタスクのIDの局所の値に戻す (docs/spec/scheduler.mdの「workerのループ」)
            // SAFETY: `heap_mut`と`transfer_back`の約束は、呼ぶ側の約束と、閉包を渡した側が守ったC2 (`run`の約束のK-1)
            // による。`word`は、K-1か、`cells`の関数が返した`Runnable`をそのまま積んだことにより、
            // `Registry::start`がこのタスクのIDへ`share`した閉包か即値である。項がその参照を1つ持ち、そこから届く物体は
            // 生きていて、そこから届くrc -1の物体を指す参照は、この閉包の外にない
            unsafe { ctx.heap_mut().transfer_back(word, spawner) }.map_err(|e| fault(e.into()))?;
            // SAFETY: 呼ぶ側の約束
            unsafe { argv.write(word) };
            return Ok(());
        }
        EntryKind::Resume { wake } => (registry.lock().resumed(cell, wake, false), Word::UNIT),
        EntryKind::ResumeIo { wake, op } => (
            registry.lock().resumed(cell, wake, true),
            Word::from_bits(op as usize),
        ),
    };
    // 取り消したタスクの起こしは`CANCELLED`に替わるので、エントリの起こしでなく、`resumed`が返したものを渡す
    let wake = wake.map_err(cell_fault)?;
    // `argv[1]`と`argv[2]`は、生のタグと生の番号を型`Word`で運ぶ。ヒープの語ではない (`Entrances.resume`)
    // SAFETY: 呼ぶ側の約束。継続はその参照を1つ持ち、それを`Door`に渡す
    unsafe {
        argv.write(word);
        argv.add(1).write(Word::from_bits(wake as usize));
        argv.add(2).write(op);
    }
    Ok(())
}

/// エントリが戻った後の終わり方。
enum Ended {
    Exit,
    Error(RuntimeError),
}

/// エントリが戻った後。根とタスクの項が底までの中断で戻ったなら、その理由で終える。`exit`はその終了コードでrunを
/// 終え、捕まえるハンドラのない`Panic`は、フレームを巻き戻した後でrunの誤りにする。仕事の項の`Panic`は、仕事の
/// 終わりにする。ほかは項の種類ごとの始末である。根の項は結果を始末し、タスクの項は預けた終わり方を
/// `cells::finish`に渡してそれが起こすタスクを積み、仕事の項は結果かpanicを`WorkerCore::set_end`で置く
/// (docs/spec/native.mdの「実行の始めと終わり」)。
///
/// # Safety
/// `ctx`と`worker`は`Exec::enter`の`this`から導いたこのworkerのもので、ループが開いた項の中にある。`worker.cur`は、
/// `opened`がこの項について書いたもので、項の種類と、タスクの項ならタスクのセルを持つ。その後`cur.kind`を
/// 書いたものはなく、`cur.outcome`を書いたのは、項が入った`Door`とそれが呼ぶものだけである。`argv`はその項が入った場所
/// (`opened`の約束) で、`argv[0]`は読めて初期化された語で、エントリの結果を持つ (根の項では`run`の約束、ほかの項では
/// K-2)。`main`の結果を根の`Task`として持つときを除き、`entrances.result_rc`が真なら、根の項の結果は`decref`の
/// `# Safety`を満たす。つまり即値か、`ctx`のヒープか付けた塊の生きている物体を指す数える語で、runがその参照を1つ持つ。
/// `entrances.shown`があれば、速いモードではその語は文字列でもある (`run`の約束)。仕事の項の結果は、`run`の約束の
/// K-4の両方を満たす。仕事のIDの下で即値か生きている物体で、runがその参照を1つ受け取り、
/// `Heap::share`の`# Safety`を満たして、`Ctx::heap_mut`の`# Safety`が`share`から除く物体に届かない。
/// タスクの項の預けた終わり方は、K-3によりタスクのIDの下で`cells::finish`のC2を守る。`cells`と核はK-1のとおりにだけ
/// 動いてきた。`worker.bottom`が`Some`なら、それはこの項の中で置いたもので、メッセージの語は生きている文字列である。
unsafe fn returned<M: Engine>(
    ctx: &mut Ctx<M>,
    worker: &mut Worker<'_>,
    entrances: &Entrances,
    argv: *mut Word,
) -> Result<(), Ended> {
    // 仕事の項の底は`par`の子の底と同じで、捕まえるハンドラのない`Panic`を仕事の終わりに入れる。取られた`par`の子は、
    // その場で動いた子と同じ境目の確かめを通る。`compute`の仕事も、左の子のない`par`の右の子と同じ形で動くので、
    // 同じ確かめを通る (docs/spec/native.mdの「`par`」)。ほかの項の底は、底までの中断をrunの終わり方にする
    // 項は戻る前に自分のしたforkをどれもjoinするので、普通に戻った項の輪は空である。そうでなければ生成したコードの形が
    // 崩れているので、どのビルドでも確かめる。残った記録は戻ったフレームを指すので、`fatal`と同じく輪を中身に触れずに
    // 空にし、時計を`IDLE`に戻してから誤りで終える (docs/spec/native.mdの「`par`」)
    if worker.latent.len() != 0 {
        worker.latent.reset();
        if M::CHECKED {
            worker.traces.clear();
            worker.aborted = None;
        }
        ctx.set_clock(IDLE);
        return Err(Ended::Error(internal(
            "an item returns with a fork it did not join",
        )));
    }
    let carried = if let Running::Job(_) = worker.cur.kind {
        // SAFETY: 呼ぶ側の約束。`worker.bottom`は、あればこの項の中で置いたものである
        unsafe { par::boundary(ctx, worker) }.map_err(|f| Ended::Error(self::fault(f)))?
    } else if ctx.yielding() != 0 {
        match worker.bottom.take() {
            Some(Bottom::Panic {
                fault,
                message,
                at,
                trace,
            }) => {
                // 途中のフレームは巻き戻しで片付けてあるので、誤りを記録する前に、失敗した項の値はもう手放してある。
                // エントリの結果は仮の値なので手放さない (docs/spec/native.mdの「実行の始めと終わり」)
                // SAFETY: 中断の途中で、`Ctx`がevidenceの列を持つ
                unsafe {
                    ctx.yield_finish()
                        .and_then(|_| ctx.evv_set(Word::UNIT))
                        .map_err(|e| Ended::Error(self::fault(e.into())))?;
                }
                // SAFETY: 呼ぶ側の約束により、メッセージの語は生きている文字列で、`take`でその参照はここへ移る
                let error = unsafe {
                    services::panic_error(ctx, worker, fault, message, at, trace.map(|t| *t))
                };
                return Err(Ended::Error(error));
            }
            Some(Bottom::Exit(code)) => {
                // 途中のフレームは巻き戻しで片付けてある。エントリの結果は仮の値なので手放さない。中断の途中の`evv`には
                // 意味がないので、空に戻す (docs/spec/native.mdの「externの失敗」)
                // SAFETY: 中断の途中で、`Ctx`がevidenceの列を持つ
                unsafe {
                    ctx.yield_finish()
                        .and_then(|_| ctx.evv_set(Word::UNIT))
                        .map_err(|e| Ended::Error(self::fault(e.into())))?;
                }
                // 先に書いた者がいても、その終了コードが勝つだけなので、結果は見ない (docs/spec/tasks.mdの「`Async` のタスク」)
                ctx.heap().control().exit(code);
                return Err(Ended::Exit);
            }
            None => {
                return Err(Ended::Error(internal(
                    "an abort reached the bottom of the task",
                )));
            }
        }
    } else {
        None
    };
    let kind = worker.cur.kind;
    // SAFETY: 呼ぶ側の約束
    let result = unsafe { argv.read() };
    match kind {
        Running::Root(Root::Main) if entrances.root_result.is_some() => {
            // 始めの関数の結果は根の`Task`で、workerの構造体が結果の項まで持つ (docs/spec/native.mdの「実行の始めと終わり」)
            worker.root = Some(result);
        }
        Running::Root(_) if entrances.result_rc => match entrances.shown {
            // 写すのはここだけである。`exit`で切られた項は上で戻るので、写すかどうかは`Control`の終わりの欄でなく、
            // エントリが戻ったかで決まる (docs/spec/lir.mdの「エンジンの約束」のR-1)
            Some(max) => {
                // SAFETY: 呼ぶ側の約束。結果はrunが持つ参照で、速いモードでは文字列である (`run`の約束)。写した後は
                // 結果を持たない
                let text = unsafe { ctx.copy_string(result, max) }
                    .map_err(|f| Ended::Error(fault(f.into())))?;
                worker.shown = Some(text);
            }
            None => {
                // SAFETY: 呼ぶ側の約束。結果はrunが持つ参照である
                unsafe { ctx.heap_mut().decref(result) }
                    .map_err(|e| Ended::Error(fault(e.into())))?;
            }
        },
        // タスクの項の結果は`()`で、終わり方は、あれば項が`Current`に預けてある (K-3)
        Running::Root(_) | Running::Task(_) | Running::Job(_) => {}
    }
    // ループは`evv`が空でyieldの途中でない項だけを閉じるので、そうでない終わりはここで誤りにする
    if !ctx.check_finished() {
        return Err(Ended::Error(internal(
            "the evidence list or a yield is left at the end",
        )));
    }
    // 項は予約と確定の間で終わらないので (docs/spec/tasks.mdの「channel」)、予約を残した終わりも誤りにする。
    // `check_finished`と同じく、どのビルドでも確かめる。1回の比較で済み、
    // 残った予約は送りの予約の数を上げたままにするか品物を漏らすので、見逃すと、原因から遠い所で別の形で現れるためである
    if worker.cur.hold.is_some() {
        return Err(Ended::Error(internal(
            "a channel reservation is left at the end",
        )));
    }
    match kind {
        Running::Task(cell) => {
            // SAFETY: `worker.cur`についての呼ぶ側の約束により、`cell`は動いているタスクのセルである。ループは項を
            // 閉じるときにIDを戻すので、`ctx`はまだタスクのIDの下にある (docs/spec/scheduler.mdの「workerのループ」)。
            // ほかは呼ぶ側の約束
            unsafe { finished_task(ctx, worker, cell) }.map_err(Ended::Error)
        }
        Running::Job(_) => {
            // 呼ぶ側の約束 (`run`の約束のK-4) により、結果は仕事のIDの下で参照を1つ持ち、ループが仕事のIDへ`share`
            // できる。下ろしたコードがそれを守るのは、仕事の終わりが値で、退いたevidenceにしか届かないためである
            // (docs/spec/object-model.mdの「evidence の3つの物体」)。panicのメッセージは`boundary`が仕事のIDの下で
            // 取った文字列で、evidenceに届かない。項は参照を1つ核へ渡し、その後は持たない
            // panicした仕事の結果は後始末の仮の値なので、どこにも入れない。仕事の記録は項の`eml_enter`で止まり、仕事を
            // 出した親のフレームを持たないので、開いたまま運ぶ (docs/spec/native.mdの「バックトレース」)
            let end = match carried {
                Some((message, at)) => End::Panic {
                    message,
                    at,
                    trace: worker
                        .aborted
                        .take()
                        .map(|trace| Box::new(trace.into_open())),
                },
                None => End::Value(result),
            };
            worker.core.set_end(end);
            Ok(())
        }
        Running::Root(root) => {
            // runの終わりはworker 0を数えないので、それが残したタスク、出したままの操作、仕事のセルは、エンジンが最後の
            // 根の項で登録表を確かめて見つける (docs/spec/scheduler.mdの
            // 「runの終わり」)。最後の根の項は`Root::Result`か、根を置かなかった`main`である。lockはこの文の中で取って
            // 放し、その間に核のメソッドを呼ばない
            let last = root == Root::Result || !worker.cur.rooted;
            if last && worker.core.shared().lock().left_at_end() {
                return Err(Ended::Error(internal("a task is left at the end")));
            }
            Ok(())
        }
    }
}

/// 戻ったタスクの項の始末。項が`Current`に預けた終わり方があれば、それで`cells::finish`を呼び、起こしたタスクを
/// 準備のできた列に積む。なければ、タスクは待ちに入って戻った。
///
/// # Safety
/// `returned`と同じ。`cell`は動いている項のタスクのセルで、`ctx`はまだそのタスクのIDの下にある。
unsafe fn finished_task<M: Engine>(
    ctx: &mut Ctx<M>,
    worker: &mut Worker<'_>,
    cell: cells::CellRef,
) -> Result<(), RuntimeError> {
    let Some(outcome) = worker.cur.outcome.take() else {
        return Ok(());
    };
    let core = &mut worker.core;
    let mut out = Vec::new();
    {
        // SAFETY: `Here`は`cells::finish`にだけ渡す (SM-7)
        let here = unsafe { core.here() };
        // SAFETY: C1: `ctx`はこのworkerのスレッドの`Ctx`で、`here`はこのworkerの核のもので、ヒープの今のworkerは
        // タスクのIDである。C2: 終わり方の語は、呼ぶ側の約束 (`run`の約束のK-3) により、項が入った`Door`かそれが
        // 呼ぶものがタスクのIDの下で預け、参照を1つ渡したものである。預けるのは終わり方の行のエントリ
        // (`eml_x_AsyncFinishOk`など) か、このcrateの代役である。C3: 登録表はこのrunのもので、`cells`の関数と、
        // K-1を守る呼び手だけが動かしてきた。登録表のlockは`finish`の中で取って放し、その間に核のメソッドを呼ばない
        unsafe { cells::finish(core.shared(), &here, ctx, cell, outcome, &mut out) }
            .map_err(cell_fault)?;
    }
    for run in out {
        core.schedule(run);
    }
    Ok(())
}

/// `eml_fatal`で切った項。`FATAL_PANICKED`では`Ctx`から何も読まない。
///
/// # Safety
/// `this`は`Exec::enter`が受け取ったポインタで、エントリは戻り、`this`から導いた借用はどれも生きていない。この
/// workerのスレッドで呼ぶ。`FATAL_FAULT`のときだけ`Ctx`の置いた失敗を取り、ほかの符号では`Ctx`を読まない。
unsafe fn fatal<M: Engine>(this: *mut NativeExec<'_, M>, code: u32) -> Result<(), Halt> {
    // SAFETY: 呼ぶ側の約束。この借用はこの文で終わる
    let worker = unsafe { &mut *worker_of(this) };
    // 致命的な戻りはフレームを切るので、輪の記録はもう生きていない。輪を中身に触れずにここで空にし、時計を`IDLE`に
    // 戻す。切られたフレームを指すポインタが、致命的な戻りより長く残らないようにするためである
    // (docs/spec/native.mdの「`par`」)。左の子のバックトレースのスタックも、切られた記録の鍵を持つので空にする
    // (`par::Traces`の約束)
    worker.latent.reset();
    if M::CHECKED {
        worker.traces.clear();
        worker.aborted = None;
    }
    // SAFETY: 呼ぶ側の約束。この借用はこの文で終わる
    unsafe { (*ctx_of(this)).set_clock(IDLE) };
    let error = match code {
        FATAL_PANICKED => {
            worker.error = Some(internal("a runtime entry panicked"));
            return Err(Halt::Panicked);
        }
        FATAL_RECORDED => worker
            .error
            .take()
            .unwrap_or_else(|| internal("a recorded error is missing")),
        FATAL_FAULT => {
            // SAFETY: 呼ぶ側の約束
            match unsafe { (*ctx_of(this)).take_fault() } {
                Some(f) => fault(RunFault::Extern(f)),
                None => internal("a fatal fault is not parked"),
            }
        }
        _ => internal("a fatal code is unknown"),
    };
    // SAFETY: 呼ぶ側の約束
    unsafe { stop(this, error) }
}

/// 項を`error`で止める。誤りはworkerの構造体に持ち、出力を書き出す。失敗したrunも出力と誤りの順を保つためである。
///
/// # Safety
/// `this`は`Exec::enter`が受け取ったポインタで、`this`から導いた借用はどれも生きていない。このworkerのスレッドで
/// 呼び、項は`Halt::Panicked`で終わっていない。`Worker.error`に書き、`Ctx`を書き出す。
unsafe fn stop<M: Engine>(this: *mut NativeExec<'_, M>, error: RuntimeError) -> Result<(), Halt> {
    // SAFETY: 呼ぶ側の約束。どちらの借用もこの文で終わる
    unsafe {
        (*worker_of(this)).error = Some(error);
        let _ = (*ctx_of(this)).flush();
    }
    Err(Halt::Stopped)
}

fn cell_fault(f: cells::CellFault) -> RuntimeError {
    fault(f.into())
}

fn fault(fault: RunFault) -> RuntimeError {
    RuntimeError::Fault {
        fault,
        function: NATIVE_CODE.to_string(),
        at: None,
        trace: None,
    }
}

fn internal(what: &'static str) -> RuntimeError {
    fault(RunFault::Internal(what))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::mem::ManuallyDrop;
    use std::sync::Arc;

    use eml_heap::{Buffering, Checked, Control, Ctx, HostRef, Limits, StdHost, Word};
    use eml_sched::cells::{CellRef, Outcome, Runnable};
    use eml_sched::exec::Exec;
    use eml_sched::job::{End, Entry, EntryKind, Item};

    use super::{ARGV_WORDS, NativeExec, Running, ctx_of, opened, returned, worker_of};
    use crate::Fatal;
    use crate::image::{Door, Entrances, Image, NO_EFFECT, Slice};
    use crate::loads::Loads;
    use crate::worker::Worker;
    use crate::worker::tests::with_core;

    crate::entries! {
        #[allow(dead_code)]
        const TOUCH;

        /// workerの数え0に1を足す。
        plain[Service] fn eml_t_touch_plain(ctx) -> i64 {
            // SAFETY: テストは、runのworkerを`ctx.runtime`に置いた`Ctx`を渡す
            unsafe { crate::worker::of(&mut *ctx) }.counts[0] += 1;
            0
        }

        /// workerの数え1に1を足し、ヒープに物体を作って手放す。
        shim[Service] fn eml_t_touch_shim(ctx) -> i64 {
            // SAFETY: 上と同じ
            unsafe { crate::worker::of(ctx) }.counts[1] += 1;
            // SAFETY: 作った物体の参照は1つで、ここで手放す
            unsafe {
                let w = ctx.heap_mut().alloc_data(0, 0, 0, false);
                ctx.heap_mut().decref(w).map_err(|_| Fatal { code: crate::FATAL_FAULT, site: 0 })?;
            }
            Ok::<i64, Fatal>(0)
        }
    }

    /// # Safety
    /// `eml_enter`が`Thunk`として呼ぶだけである (型の文書)。`ctx`はworkerの`Ctx`で、`argv`は項の語である。
    unsafe extern "C" fn nothing(_ctx: *mut std::ffi::c_void, _entry: *const u8, _argv: *mut u64) {}

    fn host() -> HostRef {
        HostRef::new(Arc::new(StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )))
    }

    /// 表の空の本物の`NativeExec`を作り、そのrunのcallbackの中で`body`を呼ぶ。`body`は、callbackが受け取ったポインタと、
    /// `eml_enter`がエントリに渡すものと同じ`Ctx`の場所を受け取る。runが戻った後、workerの構造体を`after`に渡す。
    /// エントリのテストが、`eml_enter`の代わりにこれを使う。Miriで流せる (docs/implementation/testing.mdの
    /// 「`eml_runtime`の検証」)。
    pub(crate) fn on_native_exec(
        body: impl for<'t> FnOnce(*mut NativeExec<'t, Checked>, *mut Ctx<Checked>),
        after: impl FnOnce(&Worker<'_>),
    ) {
        let image = Image {
            functions: Slice::new(&[]),
            files: Slice::new(&[]),
            data: Slice::new(&[]),
            paps: Slice::new(&[]),
            entries: Slice::new(&[]),
            c: Slice::new(&[]),
            panic_effect: NO_EFFECT,
            io_effect: NO_EFFECT,
        };
        // SAFETY: `image`の表は空で、テストの間生きている
        let loads = unsafe { Loads::one(&image) };
        with_core(|core| {
            let ctx = Ctx::<Checked>::new(Arc::new(Control::new(Limits::default())), host());
            let mut argv = [0u64; 1];
            let door = Door {
                thunk: nothing,
                code: std::ptr::null(),
                params: 0,
            };
            let entrances = Entrances {
                main: door,
                argv: argv.as_mut_ptr(),
                result_rc: false,
                shown: None,
                root_result: None,
                start: Some(door),
                resume: Some(door),
                resume_io: Some(door),
                job: Some(door),
            };
            let exec = NativeExec::new(
                ManuallyDrop::new(ctx),
                Worker::new(core, &loads, eml_sched::driver::DriverKind::Virtual),
                entrances,
            );
            let (ran, ctx, worker) = exec.run(|this| {
                // SAFETY: `this`はrunのcallbackが受け取ったポインタで、`ctx_of`は場所を作るだけである
                body(this, unsafe { ctx_of(this) });
                Ok(())
            });
            assert_eq!(ran, Ok(()));
            after(&worker);
            assert!(ctx.runtime().is_null());
            drop(worker);
            drop(ManuallyDrop::into_inner(ctx));
        });
    }

    /// 不死でない生きている物体の数。
    pub(crate) fn mortal_objects(ctx: &mut Ctx<Checked>) -> usize {
        ctx.reclaim();
        // SAFETY: 数える間、ヒープへのほかの借用はなく、`live_objects`が返すのは生きている物体だけである
        unsafe {
            let heap = ctx.heap_mut();
            let live = heap.live_objects();
            live.into_iter().filter(|&w| !heap.is_immortal(w)).count()
        }
    }

    /// 捕まえるハンドラのない`Panic`のメッセージの語は、サービスから底まで理由が持ち、底がちょうど1回手放す。検査
    /// モードのヒープなので、2回手放せばヒープの誤りになり、手放さなければ物体が残る (docs/spec/native.mdの
    /// 「externの失敗」)。
    #[test]
    fn the_bottom_releases_the_panic_message_once() {
        use super::Ended;
        use crate::image::{CAUSE_PANICS, RAISE_BOTTOM, at_word};
        use crate::services::eml_rt_failed;
        use eml_sched::error::{RunFault, RuntimeError};

        on_native_exec(
            |this, c| {
                // SAFETY: `this`はrunのcallbackが受け取ったポインタで、`c`はその`Ctx`の場所である。サービスは
                // `Ok`で戻るので`eml_enter`の外でよい。`returned`の2つの借用はその呼び出しの間だけで、この項
                // (`Root::Main`) の中で置いた理由を受ける
                unsafe {
                    let message = (*c).fresh_string("boom");
                    crate::worker::park_panic(&mut *c, message);
                    let mut out = [Word::UNIT; 4];
                    let class =
                        eml_rt_failed::<Checked>(c, 0, at_word(0, CAUSE_PANICS), out.as_mut_ptr());
                    assert_eq!(class, RAISE_BOTTOM);
                    assert_eq!(mortal_objects(&mut *c), 1, "the reason holds the message");
                    let entrances = (*this).entrances;
                    let mut argv = [Word::UNIT];
                    let ended = returned(
                        &mut *c,
                        &mut *worker_of(this),
                        &entrances,
                        argv.as_mut_ptr(),
                    );
                    let Err(Ended::Error(RuntimeError::Fault { fault, at, .. })) = ended else {
                        panic!("the bottom does not end the item with an error");
                    };
                    assert_eq!(fault, RunFault::Panicked("boom".to_string()));
                    assert_eq!(at, None);
                    assert_eq!(
                        mortal_objects(&mut *c),
                        0,
                        "the bottom releases the message"
                    );
                    assert_eq!((*c).yielding(), 0);
                    assert!((*c).check_finished());
                }
            },
            |worker| assert_eq!(worker.bottom, None),
        );
    }

    /// 致命的な戻りは、その場で動いた左の子のバックトレースのスタックを空にする。積んだ鍵は切られたフレームの記録を
    /// 指すためである。項の始めも、前の項が残したものを空にする (`par::Traces`の約束)。
    #[test]
    fn a_fatal_return_forgets_the_left_traces() {
        use eml_sched::error::{Slot, Trace};
        use eml_sched::job::Root;

        use super::fatal;
        use crate::enter::FATAL_PANICKED;

        let trace = || Box::new(Trace::closed(vec![Slot { ra: 0x40, times: 1 }]).unwrap());
        on_native_exec(
            |this, _| {
                // SAFETY: `this`はrunのcallbackが受け取ったポインタで、エントリの代わりにテストが`fatal`と`opened`を
                // 呼ぶ。どの借用も文の中で終わる。`FATAL_PANICKED`の`fatal`は`Ctx`を読まない。`argv`はこのフレームの語で、
                // 根の項の`opened`はそこに書かない
                unsafe {
                    (*worker_of(this)).traces.push((0x100, trace()));
                    (*worker_of(this)).aborted = Some(trace());
                    assert!(fatal(this, FATAL_PANICKED).is_err());
                    assert!((*worker_of(this)).traces.is_empty());
                    assert!((*worker_of(this)).aborted.is_none());
                    (*worker_of(this)).error = None;
                    (*worker_of(this)).traces.push((0x100, trace()));
                    (*worker_of(this)).aborted = Some(trace());
                    let mut argv = [Word::UNIT; ARGV_WORDS];
                    // 代役の`Door`は語を取らないので、根の項だけを開ける入口にする
                    let entrances = Entrances {
                        start: None,
                        resume: None,
                        resume_io: None,
                        job: None,
                        ..(*this).entrances
                    };
                    let opened = opened(this, entrances, Item::Root(Root::Main), argv.as_mut_ptr());
                    assert!(opened.is_ok());
                    assert!((*worker_of(this)).traces.is_empty());
                    assert!((*worker_of(this)).aborted.is_none());
                }
            },
            |worker| assert!(worker.traces.is_empty()),
        );
    }

    /// 本物の`NativeExec`の上で、ループの`with`、`eml_enter`が渡す`Ctx`のポインタでの2つのエントリ、また`with`、もう
    /// 1つのエントリを順に行う。`with`の閉包は核に書き、エントリは`ctx.runtime`から届いたworkerに書く。互いが書いた所を
    /// 相手が次に読むので、どちらかが持ち主か`Worker`への参照を通ると、Miriがどちらの借用のモデルでもそれを見つける
    /// (docs/spec/native.mdの「`eml_enter`」)。
    #[test]
    fn with_then_an_entry_then_with() {
        on_native_exec(
            |this, c| {
                // SAFETY: `this`はrunのcallbackが受け取ったポインタで、`c`はその`Ctx`の場所である。呼び出しをまたいで
                // それらから導いた参照を持たない
                unsafe {
                    let k = NativeExec::with(this, |core, ctx| {
                        assert!(ctx.check_finished());
                        core.set_end(End::Value(Word::UNIT));
                        core.index()
                    });
                    eml_t_touch_plain(c);
                    eml_t_touch_shim(c);
                    NativeExec::with(this, |core, ctx| {
                        ctx.reclaim_if_due();
                        core.set_root(CellRef::decode(1));
                        assert_eq!(core.index(), k);
                    });
                    eml_t_touch_plain(c);
                }
            },
            |worker| assert_eq!(worker.counts[..2], [2, 1]),
        );
    }

    /// タスクの項の`cells`の務めを、`Door`なしで本物の`NativeExec`の上で行う。ループの代わりに`with`でタスクを
    /// 置いてそのIDに切り替え、`opened`が`Registry::started`と閉包の`transfer_back`を行い、`Door`の代わりに閉包を
    /// 手放して終わり方を預け、`returned`が`cells::finish`を呼ぶ。どれも`run`のcallbackが受け取ったポインタから導いた
    /// 場所を通るので、Miriがどちらの借用のモデルでも見る (docs/spec/native.mdの「`eml_enter`」)。項は`enter`と同じく、
    /// runの`argv`でなく自分の語で入る。
    #[test]
    fn an_entry_is_opened_and_finished_through_cells() {
        let image = Image {
            functions: Slice::new(&[]),
            files: Slice::new(&[]),
            data: Slice::new(&[]),
            paps: Slice::new(&[]),
            entries: Slice::new(&[]),
            c: Slice::new(&[]),
            panic_effect: NO_EFFECT,
            io_effect: NO_EFFECT,
        };
        // SAFETY: `image`の表は空で、テストの間生きている
        let loads = unsafe { Loads::one(&image) };
        with_core(|core| {
            let ctx = Ctx::<Checked>::new(Arc::new(Control::new(Limits::default())), host());
            let mut argv = [0u64; 1];
            let mut words = [0u64; ARGV_WORDS];
            let door = Door {
                thunk: nothing,
                code: std::ptr::null(),
                params: 0,
            };
            let entrances = Entrances {
                main: door,
                argv: argv.as_mut_ptr(),
                result_rc: false,
                shown: None,
                root_result: None,
                start: Some(door),
                resume: Some(door),
                resume_io: Some(door),
                job: Some(door),
            };
            let exec = NativeExec::new(
                ManuallyDrop::new(ctx),
                Worker::new(core, &loads, eml_sched::driver::DriverKind::Virtual),
                entrances,
            );
            let (ran, ctx, worker) = exec.run(|this| {
                let words = (&raw mut words).cast::<Word>();
                // SAFETY: `this`はrunのcallbackが受け取ったポインタで、呼び出しをまたいでそれから導いた参照を持たない。
                // `cells`には`with`が貸した核と`Ctx`だけを渡し、閉包はその`Ctx`に作った物体である。テストはループと
                // `Door`の代わりをして、`opened`と`returned`の`# Safety`を満たす。`Entry`の欄は、`Registry::start`が
                // 返した`Runnable`から`schedule`が作るものと同じで (`run`の約束のK-1の1つ目の場合)、`opened`の前に
                // `Ctx`をそのIDに切り替える。`cur.outcome`には、`Door`が書く所でテストが書く
                unsafe {
                    let (home, scope, entry) = NativeExec::with(this, |core, ctx| {
                        let scope = core.shared().lock().open_root().unwrap();
                        core.set_root(scope);
                        let home = ctx.heap().worker();
                        let g = ctx.heap_mut().alloc_data(0, 0, 0, false);
                        ctx.reclaim_if_due();
                        let here = core.here();
                        let (cell, run) = core
                            .shared()
                            .lock()
                            .start(ctx, &here, scope, home, core.index(), g, false)
                            .unwrap()
                            .unwrap();
                        let Some(Runnable::Start {
                            worker, closure, ..
                        }) = run
                        else {
                            panic!("the task is this worker's");
                        };
                        let _ = ctx.switch_task(Word::UNIT, worker);
                        let entry = Entry {
                            cell,
                            worker,
                            kind: EntryKind::Start,
                            word: closure,
                        };
                        (home, scope, entry)
                    });
                    let cell = entry.cell;
                    let opened = opened(this, entrances, Item::Entry(entry), words);
                    assert!(matches!(opened, Ok(Door { .. })));
                    let (c, w) = (ctx_of(this), worker_of(this));
                    assert_eq!((*w).cur.kind, Running::Task(cell));
                    let g = words.read();
                    assert_eq!((*c).heap().is_unique(g), Ok(true));
                    (*c).heap_mut().decref(g).unwrap();
                    (*w).cur.outcome = Some(Outcome::Value(Word::UNIT));
                    assert!(returned(&mut *c, &mut *w, &entrances, words).is_ok());
                    NativeExec::with(this, |core, ctx| {
                        let _ = ctx.switch_task(Word::UNIT, home);
                        assert!(core.shared().lock().closed(scope).unwrap());
                    });
                }
                Ok(())
            });
            assert_eq!(ran, Ok(()));
            assert!(worker.cur.outcome.is_none());
            drop(worker);
            drop(ManuallyDrop::into_inner(ctx));
        });
    }
}

/// タスクの項と仕事の項を、代役の`Door`で`run`に通すテスト。代役はRustの関数で、`Door.code`が指す閉包を、項の`Ctx`と、
/// `ctx.runtime`の後ろのworkerの構造体で呼ぶ。タスクを始め、待ち、終わり方を預けることは、タスクの行の代わりに代役が
/// `cells`を呼んで行う。`eml_enter`を通るので、Miriでは流さない (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
#[cfg(all(test, not(miri)))]
pub(crate) mod tasks {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::{Arc, Condvar, Mutex};

    use eml_heap::{Buffering, Checked, Control, Ctx, Fault, HostRef, Limits, StdHost, Stop, Word};
    use eml_io::Clock;
    use eml_sched::cells::{CANCELLED, CellRef, Outcome, Runnable, WOKE};
    use eml_sched::config::{Finished, RunConfig, Sched, Seat};
    use eml_sched::error::{RunFault, RuntimeError};
    use eml_sched::fork;

    use crate::Thunk;
    use crate::image::{CRow, Census, Door, Entrances, Image, NO_EFFECT, Options, Slice};
    use crate::worker::{Bottom, Worker};

    /// 代役の本体。項の`Ctx`、workerの構造体、`argv`を受け取る。
    pub(crate) type Body<'a> = dyn Fn(&mut Ctx<Checked>, &mut Worker<'_>, *mut Word) + Sync + 'a;

    /// 生のポインタだけを受け取る代役の本体。項の`Ctx`と`argv`を受け取る。
    pub(crate) type RawBody<'a> = dyn Fn(*mut Ctx<Checked>, *mut Word) + Sync + 'a;

    /// 代役の本体の2つの形。
    enum Shape<'a> {
        /// `Ctx`とworkerの構造体を借りて受け取る。借用は本体の呼び出しの間ずっと生きているので、本体は
        /// `ctx.runtime`からworkerを借りるサービスを呼ばない。
        Lent(Box<Body<'a>>),
        /// 生のポインタだけを受け取る。サービスを呼ぶ本体はこの形で書き、workerと`Ctx`はそのつど短く借りる。
        Raw(Box<RawBody<'a>>),
    }

    /// 代役1つと、それがpanicしたときのメッセージ。panicは`extern "C"`の境を越えないので、ここで捕まえて残す。
    pub(crate) struct Stand<'a> {
        body: Shape<'a>,
        panicked: Mutex<Option<String>>,
    }

    impl<'a> Stand<'a> {
        pub(crate) fn new(
            body: impl Fn(&mut Ctx<Checked>, &mut Worker<'_>, *mut Word) + Sync + 'a,
        ) -> Stand<'a> {
            Stand {
                body: Shape::Lent(Box::new(body)),
                panicked: Mutex::new(None),
            }
        }

        /// 生のポインタだけを受け取る代役。本体が呼ぶ間、トランポリンはworkerの構造体への参照も`Ctx`への参照も
        /// 持たないので、本体は`ctx.runtime`からworkerを借りるサービスを呼んでよい (docs/spec/native.mdの「`eml_enter`」)。
        pub(crate) fn raw(body: impl Fn(*mut Ctx<Checked>, *mut Word) + Sync + 'a) -> Stand<'a> {
            Stand {
                body: Shape::Raw(Box::new(body)),
                panicked: Mutex::new(None),
            }
        }

        /// 借りた形の代役の本体を、ほかの代役の本体の中から呼ぶ。
        pub(crate) fn call(
            &self,
            ctx: &mut Ctx<Checked>,
            worker: &mut Worker<'_>,
            argv: *mut Word,
        ) {
            match &self.body {
                Shape::Lent(body) => body(ctx, worker, argv),
                Shape::Raw(_) => panic!("a raw stand is called with borrows"),
            }
        }

        /// 何もしない代役。
        pub(crate) fn idle() -> Stand<'a> {
            Stand::new(|_, _, _| {})
        }

        pub(crate) fn door(&self) -> Door {
            Door {
                thunk: trampoline,
                code: (&raw const *self).cast(),
                params: 0,
            }
        }
    }

    /// `entry`の`Stand`を、runの`Ctx`とworkerの構造体で呼ぶ。生のポインタの代役には、どちらも借りずにポインタを渡す。
    ///
    /// # Safety
    /// `eml_enter`が`Thunk`として呼ぶだけである (型の文書)。`ctx`はworkerの`Ctx`で、`argv`は項の語である。
    unsafe extern "C" fn trampoline(ctx: *mut std::ffi::c_void, entry: *const u8, argv: *mut u64) {
        let ctx = ctx.cast::<Ctx<Checked>>();
        // SAFETY: `Stand::door`が`entry`に`Stand`を置き、runの間それは生きている。サービスは`Stand`に触れない
        let stand = unsafe { &*entry.cast::<Stand<'_>>() };
        let ran = catch_unwind(AssertUnwindSafe(|| match &stand.body {
            Shape::Lent(body) => {
                // SAFETY: `ctx`はrunが`eml_enter`に渡した`Ctx`で、その`runtime`はこのworkerの構造体を指す。2つは
                // 重ならない (docs/spec/native.mdの「`eml_enter`」)。この形の本体はworkerを借りるサービスを呼ばない
                let (ctx, worker) =
                    unsafe { (&mut *ctx, &mut *(*ctx).runtime().cast::<Worker<'_>>()) };
                body(ctx, worker, argv.cast());
            }
            Shape::Raw(body) => body(ctx, argv.cast()),
        }));
        if let Err(payload) = ran {
            let message = payload
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            *stand.panicked.lock().unwrap() = Some(message);
        }
    }

    /// runの5つの入口の代役。
    pub(crate) struct Stands<'a> {
        pub(crate) main: Stand<'a>,
        pub(crate) start: Stand<'a>,
        pub(crate) resume: Stand<'a>,
        pub(crate) resume_io: Stand<'a>,
        pub(crate) job: Stand<'a>,
    }

    impl Stands<'_> {
        pub(crate) fn panicked(&self) -> Vec<String> {
            [
                &self.main,
                &self.start,
                &self.resume,
                &self.resume_io,
                &self.job,
            ]
            .into_iter()
            .filter_map(|stand| stand.panicked.lock().unwrap().clone())
            .collect()
        }

        /// `start`、`resume`、`resume_io`、`job`の`Door`。
        pub(crate) fn doors(&self) -> [Option<Door>; 4] {
            [&self.start, &self.resume, &self.resume_io, &self.job].map(|stand| Some(stand.door()))
        }
    }

    /// 開くまで待たせる門。ほかのworkerの代役との順を決める。
    #[derive(Default)]
    pub(crate) struct Latch {
        open: Mutex<bool>,
        ring: Condvar,
    }

    impl Latch {
        pub(crate) fn open(&self) {
            *self.open.lock().unwrap() = true;
            self.ring.notify_all();
        }

        pub(crate) fn wait(&self) {
            let mut open = self.open.lock().unwrap();
            while !*open {
                open = self.ring.wait(open).unwrap();
            }
        }
    }

    /// 落とすときに`latches`を開くguard。代役がどの出口から出ても、それを待つほかのworkerの代役を放すためにある。
    pub(crate) struct Opens<'a>(pub(crate) Vec<&'a Latch>);

    impl Drop for Opens<'_> {
        fn drop(&mut self) {
            for latch in &self.0 {
                latch.open();
            }
        }
    }

    fn host() -> HostRef {
        HostRef::new(Arc::new(StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )))
    }

    /// # Safety
    /// `eml_enter`が`Thunk`として呼ぶだけである (型の文書)。`ctx`はworkerの`Ctx`で、`argv`は項の語である。
    unsafe extern "C" fn result_unit(
        _ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        argv: *mut u64,
    ) {
        // SAFETY: 根の項の`argv`は少なくとも1語である
        unsafe { argv.write(Word::UNIT.bits() as u64) };
    }

    /// 根の`Task`を受け取り、`()`を結果に書くエントリ。
    pub(crate) fn unit_result() -> Door {
        Door {
            thunk: result_unit,
            code: std::ptr::null(),
            params: 1,
        }
    }

    /// 分かれた席で`workers`個のworkerのrunを、`sched`の方針で流す。`result`の代役は何もしない。runはcensusで終わる。
    /// 代役がpanicしたら、そのメッセージで失敗する。
    ///
    /// # Safety
    /// 代役は`run`の約束のK-1からK-4を守る。`cells`と`WorkerCore`には、自分の項の`Ctx`と核と、C2を満たす語だけを渡し、
    /// `argv`は`Entrances`の文書のとおりに読み書きし、戻った後にそれへのポインタを持たない。
    pub(crate) unsafe fn run_stands(
        stands: &Stands<'_>,
        workers: usize,
        sched: Sched,
    ) -> Result<Finished, RuntimeError> {
        // SAFETY: 呼ぶ側の約束。`trampoline`は代役を呼ぶだけである
        unsafe {
            run_entrances(
                stands.main.door(),
                stands.doors(),
                unit_result(),
                workers,
                sched,
                Room::default(),
            )
        }
        .inspect(|_| assert_eq!(stands.panicked(), Vec::<String>::new()))
    }

    /// `run_stands`と同じだが、根の`Task`を受け取るエントリは`result`の代役である。
    ///
    /// # Safety
    /// `run_stands`と同じ。
    unsafe fn run_stands_and_result(
        stands: &Stands<'_>,
        result: &Stand<'_>,
        workers: usize,
        sched: Sched,
    ) -> Result<Finished, RuntimeError> {
        // SAFETY: 呼ぶ側の約束。`trampoline`は代役を呼ぶだけである
        unsafe {
            run_entrances(
                stands.main.door(),
                stands.doors(),
                Door {
                    params: 1,
                    ..result.door()
                },
                workers,
                sched,
                Room::default(),
            )
        }
        .inspect(|_| {
            let mut panicked = stands.panicked();
            panicked.extend(result.panicked.lock().unwrap().clone());
            assert_eq!(panicked, Vec::<String>::new());
        })
    }

    /// `run_stands`と同じだが、入口は`doors`の`[main, start, resume, job]`で、根の`Task`を受け取るエントリは`result`
    /// である。`resume_io`の`Door`はrunに渡さない。
    ///
    /// # Safety
    /// どの`Door`も、`run_stands`の代役の約束を守るthunkとそのコードである。
    pub(crate) unsafe fn run_doors(
        doors: [Door; 4],
        result: Door,
        workers: usize,
        sched: Sched,
    ) -> Result<Finished, RuntimeError> {
        let [main, start, resume, job] = doors;
        // SAFETY: 呼ぶ側の約束
        unsafe {
            run_entrances(
                main,
                [Some(start), Some(resume), None, Some(job)],
                result,
                workers,
                sched,
                Room::default(),
            )
        }
    }

    /// 代役のrunの、workerのスタックの大きさと、`IO`のエフェクトの番号と、Cの関数の表。`c`を渡す者は、それを渡した
    /// runの間、表の行と、行の`function`が指す宣言を生かしておく。
    #[derive(Clone, Copy)]
    pub(crate) struct Room {
        pub(crate) stack: usize,
        pub(crate) io_effect: u32,
        pub(crate) c: Slice<CRow>,
    }

    impl Default for Room {
        fn default() -> Room {
            Room {
                stack: Options::default().stack,
                io_effect: NO_EFFECT,
                c: Slice::new(&[]),
            }
        }
    }

    /// `run_stands`と同じだが、方針は`Sched::InOrder`で、スタックの大きさと`IO`の番号は`room`のものである。
    ///
    /// # Safety
    /// `run_stands`と同じ。
    pub(crate) unsafe fn run_stands_in(
        stands: &Stands<'_>,
        workers: usize,
        room: Room,
    ) -> Result<Finished, RuntimeError> {
        // SAFETY: 呼ぶ側の約束。`trampoline`は代役を呼ぶだけである
        unsafe {
            run_entrances(
                stands.main.door(),
                stands.doors(),
                unit_result(),
                workers,
                Sched::InOrder,
                room,
            )
        }
        .inspect(|_| assert_eq!(stands.panicked(), Vec::<String>::new()))
    }

    /// `run_doors`と同じだが、`start`、`resume`、`resume_io`、`job`の`Door`は`doors`の順で、`None`のものはrunに渡さない。
    ///
    /// # Safety
    /// `run_doors`と同じ。
    pub(crate) unsafe fn run_entrances(
        main: Door,
        doors: [Option<Door>; 4],
        result: Door,
        workers: usize,
        sched: Sched,
        room: Room,
    ) -> Result<Finished, RuntimeError> {
        let mut config = config(workers);
        config.sched = sched;
        // SAFETY: 呼ぶ側の約束
        unsafe { run_configured(main, doors, Some(result), config, room) }
    }

    /// 分かれた席で`workers`個のworkerのrunの設定。
    pub(crate) fn config(workers: usize) -> RunConfig {
        let mut config =
            RunConfig::new(Clock::virtual_time()).with_control(Arc::new(Control::new(Limits {
                workers,
                ..Limits::default()
            })));
        config.seat = Seat::Separate;
        config
    }

    /// `run_entrances`と同じだが、runの設定は`config`で、`result`がなければ`main`がエントリである。代役は`argv`の語を
    /// 数で読まないので、タスクの項と仕事の項の`Door`の`params`は、`enter`が渡す数にそろえる。
    ///
    /// # Safety
    /// `run_doors`と同じ。
    pub(crate) unsafe fn run_configured(
        main: Door,
        doors: [Option<Door>; 4],
        result: Option<Door>,
        config: RunConfig,
        room: Room,
    ) -> Result<Finished, RuntimeError> {
        let mut doors = doors;
        for (door, params) in doors.iter_mut().zip([1, 2, 3, 1]) {
            if let Some(door) = door {
                door.params = params;
            }
        }
        // SAFETY: 呼ぶ側の約束
        unsafe { run_exact(main, doors, result, config, room) }
    }

    /// `run_configured`と同じだが、どの`Door`の`params`も渡したままである。
    ///
    /// # Safety
    /// `run_doors`と同じ。
    pub(crate) unsafe fn run_exact(
        main: Door,
        doors: [Option<Door>; 4],
        result: Option<Door>,
        config: RunConfig,
        room: Room,
    ) -> Result<Finished, RuntimeError> {
        let [start, resume, resume_io, job] = doors;
        let image = Image {
            functions: Slice::new(&[]),
            files: Slice::new(&[]),
            data: Slice::new(&[]),
            paps: Slice::new(&[]),
            entries: Slice::new(&[]),
            c: room.c,
            panic_effect: NO_EFFECT,
            io_effect: room.io_effect,
        };
        let mut argv = [0u64; 1];
        let entrances = Entrances {
            main,
            argv: argv.as_mut_ptr(),
            result_rc: false,
            shown: None,
            root_result: result,
            start,
            resume,
            resume_io,
            job,
        };
        let options = Options {
            census: Census::Check,
            stack: room.stack,
        };
        // SAFETY: `image`のCの関数の表は`room`のもので、`Room`の約束によりこの呼び出しの間生きている。ほかの表は空で
        // ある。代役は呼ぶ側の約束により`run`の約束のK-1からK-4を守る。`argv`は根の項の1語である
        unsafe {
            let loads = crate::loads::Loads::one(&image);
            crate::run::run::<Checked>(&loads, &entrances, &config, host(), options, None)
        }
    }

    /// 根のスコープを開いて核に置き、`main`の結果の根の`Task`として即値を置く。スコープを返す。
    ///
    /// # Safety
    /// `main`の代役の中で呼び、`argv`はrunの`argv`である。
    pub(crate) unsafe fn open_root(worker: &mut Worker<'_>, argv: *mut Word) -> CellRef {
        let scope = worker.core.shared().lock().open_root().unwrap();
        worker.core.set_root(scope);
        worker.cur.rooted = true;
        // SAFETY: runの`argv`は少なくとも1語である
        unsafe { argv.write(Word::UNIT) };
        scope
    }

    /// `scope`に、このworkerが持つタスクを閉包`closure`で置き、その始まりを準備のできた列に積む。タスクの行と同じく、
    /// `Registry::start`の前に解放を取り込む。
    ///
    /// # Safety
    /// 代役の中で呼び、`ctx`と`worker`はその項のものである。`closure`は即値か`ctx`のヒープの生きている物体で、呼ぶ側は
    /// その参照を1つ渡す。
    pub(crate) unsafe fn spawn(
        ctx: &mut Ctx<Checked>,
        worker: &mut Worker<'_>,
        scope: CellRef,
        closure: Word,
    ) -> CellRef {
        let owner = worker.core.index();
        // SAFETY: 呼ぶ側の約束
        unsafe { spawn_on(ctx, worker, scope, closure, owner) }
    }

    /// `spawn`と同じだが、タスクの持ち主はworker `owner`である。ほかのworkerなら、`cells`がその受け箱に`Place`を送る。
    ///
    /// # Safety
    /// `spawn`と同じ。
    pub(crate) unsafe fn spawn_on(
        ctx: &mut Ctx<Checked>,
        worker: &mut Worker<'_>,
        scope: CellRef,
        closure: Word,
        owner: u32,
    ) -> CellRef {
        ctx.reclaim_if_due();
        let spawner = ctx.heap().worker();
        let core = &mut worker.core;
        let (cell, start) = {
            // SAFETY: `here`は`Registry::start`にだけ渡す
            let here = unsafe { core.here() };
            // SAFETY: 呼ぶ側の約束によりC1からC3が成り立つ。`ctx`はこのworkerの項の`Ctx`で、`closure`はC2の下で渡す
            unsafe {
                core.shared()
                    .lock()
                    .start(ctx, &here, scope, spawner, owner, closure, false)
            }
            .unwrap()
            .expect("the scope is open")
        };
        if let Some(start) = start {
            core.schedule(start);
        }
        cell
    }

    /// 動いているタスクの終わり方を`()`の値として預ける。タスクの行の`finish_ok`の代わりである。タスクの行のエントリが
    /// 終わり方を残す場所である`worker.cur.outcome`に、じかに書く。代役はこうしてK-3を守る。
    pub(crate) fn deposit(worker: &mut Worker<'_>) {
        assert!(worker.cur.outcome.is_none(), "a task finishes twice");
        worker.cur.outcome = Some(Outcome::Value(Word::UNIT));
    }

    /// 動いているタスクのセル。
    pub(crate) fn current(worker: &Worker<'_>) -> CellRef {
        match worker.cur.kind {
            super::Running::Task(cell) => cell,
            kind => panic!("not a task item: {kind:?}"),
        }
    }

    /// `main`が根のスコープを開き、閉包`closure`のタスクを1つ置く代役。
    pub(crate) fn one_task<'a>(
        closure: impl Fn(&mut Ctx<Checked>) -> Word + Sync + 'a,
    ) -> Stand<'a> {
        Stand::new(move |ctx, worker, argv| {
            // SAFETY: `main`の代役の中で、`argv`はrunのものである
            let scope = unsafe { open_root(worker, argv) };
            let g = closure(ctx);
            // SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
            unsafe { spawn(ctx, worker, scope, g) };
        })
    }

    /// 始めたタスクの閉包は、エンジンが`Registry::started`の返すIDから移し戻すので、rcが1のタスクの局所の値として
    /// 届く。代役はそれを手放し、censusは何も残っていないことを確かめる (docs/spec/scheduler.mdの「workerのループ」)。
    #[test]
    fn a_started_closure_is_not_left_shared() {
        let released = Mutex::new(Vec::new());
        let stands = Stands {
            main: one_task(|ctx| {
                // SAFETY: 作った物体の参照はタスクの閉包として渡す
                unsafe { ctx.heap_mut() }.alloc_data(0, 0, 0, false)
            }),
            start: Stand::new(|ctx, worker, argv| {
                // SAFETY: `start`の`Door`の`argv[0]`はタスクの閉包で、項がその参照を1つ持つ
                let g = unsafe { argv.read() };
                // SAFETY: 閉包はこのタスクのIDの局所の物体で、その参照を手放す。共有のままなら`is_unique`は偽を返す
                let (unique, dropped) = unsafe {
                    let heap = ctx.heap_mut();
                    (heap.is_unique(g), heap.decref(g))
                };
                released.lock().unwrap().push((unique, dropped.is_ok()));
                deposit(worker);
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
        assert_eq!(*released.lock().unwrap(), [(Ok(true), true)]);
        assert!(finished.is_ok(), "{finished:?}");
    }

    /// ほかのworkerに置いたタスクの閉包も、そのworkerのエンジンが始めたタスクのIDから移し戻すので、rcが1の局所の値と
    /// して届く。閉包は、置いたworker 0のヒープの物体である。
    #[test]
    fn a_closure_placed_on_another_worker_is_moved_back() {
        let released = Mutex::new(Vec::new());
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                // SAFETY: `main`の代役の中で、`argv`はrunのものである
                let scope = unsafe { open_root(worker, argv) };
                // SAFETY: 作った物体の参照はタスクの閉包として渡す
                let g = unsafe { ctx.heap_mut() }.alloc_data(0, 0, 0, false);
                // SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
                unsafe { spawn_on(ctx, worker, scope, g, 1) };
            }),
            start: Stand::new(|ctx, worker, argv| {
                // SAFETY: `start`の`Door`の`argv[0]`はタスクの閉包で、項がその参照を1つ持つ。共有のままなら`is_unique`は
                // 偽を返す
                let (unique, dropped) = unsafe {
                    let g = argv.read();
                    let heap = ctx.heap_mut();
                    (heap.is_unique(g), heap.decref(g))
                };
                released
                    .lock()
                    .unwrap()
                    .push((worker.core.index(), unique, dropped.is_ok()));
                deposit(worker);
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
        let finished = unsafe { run_stands(&stands, 2, Sched::InOrder) };
        assert_eq!(*released.lock().unwrap(), [(1, Ok(true), true)]);
        assert!(finished.is_ok(), "{finished:?}");
    }

    /// 取り消したタスクが実行待ちの列から再開するとき、エンジンはエントリの起こしでなく、`Registry::resumed`が返した
    /// `CANCELLED`を継続に渡す (docs/spec/scheduler.mdの「workerのループ」)。
    #[test]
    fn a_cancelled_task_resumed_from_the_queue_receives_cancelled() {
        let scope = Mutex::new(None);
        let wakes = Mutex::new(Vec::new());
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                // SAFETY: `main`の代役の中で、`argv`はrunのものである
                let root = unsafe { open_root(worker, argv) };
                *scope.lock().unwrap() = Some(root);
                // SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
                unsafe { spawn(ctx, worker, root, Word::UNIT) };
            }),
            start: Stand::new(|_, worker, _| {
                let me = current(worker);
                let core = &mut worker.core;
                let run = core.shared().lock().ready(me, Word::imm(7)).unwrap();
                core.schedule(run);
                // SAFETY: `here`は`cancel_scope`にだけ渡す
                let here = unsafe { core.here() };
                let root = scope.lock().unwrap().unwrap();
                core.shared()
                    .lock()
                    .cancel_scope(&here, root.encode())
                    .unwrap();
            }),
            resume: Stand::new(|_, worker, argv| {
                // SAFETY: `resume`の`Door`の`argv`は、継続と起こしを持つ
                let (k, wake) = unsafe { (argv.read(), argv.add(1).read()) };
                wakes.lock().unwrap().push((k, wake.bits() as i64));
                deposit(worker);
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(*wakes.lock().unwrap(), [(Word::imm(7), CANCELLED)]);
    }

    /// 待っていたタスクを再開する項は、継続と`cells`が積んだ起こしを`Door`に渡す。
    #[test]
    fn a_resumed_task_receives_its_wake() {
        let wakes = Mutex::new(Vec::new());
        let stands = Stands {
            main: one_task(|_| Word::UNIT),
            start: Stand::new(|_, worker, _| {
                let me = current(worker);
                let run = worker.core.shared().lock().ready(me, Word::imm(7)).unwrap();
                worker.core.schedule(run);
            }),
            resume: Stand::new(|_, worker, argv| {
                // SAFETY: `resume`の`Door`の`argv`は、継続と起こしを持つ
                let (k, wake) = unsafe { (argv.read(), argv.add(1).read()) };
                wakes.lock().unwrap().push((k, wake.bits() as i64));
                deposit(worker);
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(*wakes.lock().unwrap(), [(Word::imm(7), WOKE)]);
    }

    /// 預けた終わり方は`cells::finish`に届き、それが起こしたタスクは準備のできた列に入る。`a`は`b`が終わるのを待ち、
    /// `b`が終わると再開する。
    #[test]
    fn a_finished_task_wakes_its_waiter() {
        let tasks = Mutex::new(Vec::new());
        let order = Mutex::new(Vec::new());
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                // SAFETY: `main`の代役の中で、`argv`はrunのものである
                let scope = unsafe { open_root(worker, argv) };
                // SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
                let a = unsafe { spawn(ctx, worker, scope, Word::imm(1)) };
                // SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
                let b = unsafe { spawn(ctx, worker, scope, Word::imm(2)) };
                tasks.lock().unwrap().extend([a, b]);
            }),
            start: Stand::new(|_, worker, argv| {
                // SAFETY: `start`の`Door`の`argv[0]`はタスクの閉包で、即値である
                let g = unsafe { argv.read() };
                order.lock().unwrap().push(("start", g.imm_value()));
                if g == Word::imm(1) {
                    let [a, b] = <[CellRef; 2]>::try_from(tasks.lock().unwrap().clone()).unwrap();
                    let run = worker
                        .core
                        .shared()
                        .lock()
                        .park(b.encode(), a, Word::imm(3));
                    assert!(run.unwrap().is_none(), "b has not finished");
                } else {
                    deposit(worker);
                }
            }),
            resume: Stand::new(|_, worker, argv| {
                // SAFETY: `resume`の`Door`の`argv[0]`は継続で、即値である
                let k = unsafe { argv.read() };
                order.lock().unwrap().push(("resume", k.imm_value()));
                deposit(worker);
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(
            *order.lock().unwrap(),
            [("start", 1), ("start", 2), ("resume", 3)]
        );
    }

    /// 仕事の項は`Door`に仕事の閉包を渡し、`Door`の結果を`WorkerCore::set_end`で置く。出したタスクは、終わりを待って再開し、
    /// その終わりを取り戻す。仕事の項の`argv`は、runの`argv`でない。
    #[test]
    fn a_job_item_leaves_its_result_as_the_end() {
        let job = Mutex::new(None);
        let ends = Mutex::new(Vec::new());
        let argvs = Mutex::new(Vec::new());
        let task = one_task(|_| Word::UNIT);
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                argvs.lock().unwrap().push(("main", argv as usize));
                task.call(ctx, worker, argv);
            }),
            start: Stand::new(|ctx, worker, _| {
                let me = current(worker);
                // SAFETY: `ctx`はこのworkerの項の`Ctx`で、出すタスクのIDの下にある。閉包は即値である
                let cell =
                    unsafe { fork::fork_cell(&mut worker.core, ctx, Word::imm(5), 0, me) }.unwrap();
                *job.lock().unwrap() = Some(cell);
                let run = worker
                    .core
                    .shared()
                    .lock()
                    .park(cell.encode(), me, Word::UNIT);
                assert!(run.unwrap().is_none(), "the job has not run");
            }),
            resume: Stand::new(|ctx, worker, _| {
                let me = current(worker);
                let cell = job.lock().unwrap().unwrap();
                let (id, end) = worker
                    .core
                    .shared()
                    .lock()
                    .take_job(cell.encode(), me)
                    .unwrap();
                // SAFETY: 終わりは仕事のIDの物体で、この行がその参照を受けた
                unsafe {
                    let heap = ctx.heap_mut();
                    let end = end.word();
                    heap.transfer_back(end, id).unwrap();
                    heap.retire_worker(id).unwrap();
                    ends.lock().unwrap().push(heap.decref(end).is_ok());
                }
                deposit(worker);
            }),
            resume_io: Stand::idle(),
            job: Stand::new(|ctx, _, argv| {
                argvs.lock().unwrap().push(("job", argv as usize));
                // SAFETY: `job`の`Door`の`argv[0]`は仕事の閉包で、結果をそこに書く
                unsafe {
                    assert_eq!(argv.read(), Word::imm(5));
                    argv.write(ctx.heap_mut().alloc_data(0, 0, 0, false));
                }
            }),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
        let argvs = argvs.lock().unwrap().clone();
        let [("main", run), ("job", job)] = argvs[..] else {
            panic!("{argvs:?}");
        };
        assert_ne!(job, run, "the job item is entered with the run's argv");
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(*ends.lock().unwrap(), [true]);
    }

    /// 2つのworkerが、門で止められて同時にタスクの項の中にいる。どちらの項も自分の閉包を`argv`から読み、自分の語を
    /// 書いて読み戻す。2つの`argv`は互いに違い、根の項のものであるrunの`argv`とも違う
    /// (docs/spec/native.mdの「`Image`」)。ほかのworkerが代役に着く前に止まると、このテストは落ちずに止まったままに
    /// なる。
    #[test]
    fn two_workers_enter_task_items_at_once() {
        let run_argv = Mutex::new(0usize);
        let entered = Mutex::new(Vec::new());
        let read_back = Mutex::new(Vec::new());
        let inside = [Latch::default(), Latch::default()];
        let written = [Latch::default(), Latch::default()];
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                *run_argv.lock().unwrap() = argv as usize;
                // SAFETY: `main`の代役の中で、`argv`はrunのものである
                let scope = unsafe { open_root(worker, argv) };
                for (owner, g) in [(0, 1), (1, 2)] {
                    // SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値である
                    unsafe { spawn_on(ctx, worker, scope, Word::imm(g), owner) };
                }
            }),
            start: Stand::new(|_, worker, argv| {
                let me = worker.core.index() as usize;
                let other = 1 - me;
                let _opens = Opens(vec![&inside[me], &written[me]]);
                // SAFETY: `start`の`Door`の`argv[0]`はタスクの閉包で、即値である
                let g = unsafe { argv.read() };
                entered.lock().unwrap().push((me, argv as usize, g));
                inside[me].open();
                inside[other].wait();
                let marks = [0, 1, 2].map(|j| Word::imm(100 + 10 * me as i64 + j));
                // SAFETY: タスクの項の`argv`は3語である
                unsafe {
                    for (j, mark) in marks.into_iter().enumerate() {
                        argv.add(j).write(mark);
                    }
                }
                written[me].open();
                written[other].wait();
                // SAFETY: 上と同じ
                let back = [0, 1, 2].map(|j| unsafe { argv.add(j).read() });
                read_back.lock().unwrap().push((me, back == marks));
                deposit(worker);
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
        let finished = unsafe { run_stands(&stands, 2, Sched::InOrder) };
        let run_argv = *run_argv.lock().unwrap();
        let mut entered = entered.lock().unwrap().clone();
        entered.sort_by_key(|&(me, ..)| me);
        let [(0, a, ga), (1, b, gb)] = entered[..] else {
            panic!("{entered:?}");
        };
        assert!(
            a != b && a != run_argv && b != run_argv,
            "the argvs are {a:#x} and {b:#x}, the run's is {run_argv:#x}"
        );
        assert_eq!((ga, gb), (Word::imm(1), Word::imm(2)));
        let mut read_back = read_back.lock().unwrap().clone();
        read_back.sort();
        assert_eq!(read_back, [(0, true), (1, true)]);
        assert!(finished.is_ok(), "{finished:?}");
    }

    /// worker 0で`main`の項が動いている間に、worker 1のタスクの項が自分の`argv`に書く。`main`が残した根の`Task`は、
    /// 変わらずに`root_result`に届く。worker 1が代役に着く前に止まると、このテストは落ちずに止まったままになる。
    #[test]
    fn a_task_on_another_worker_leaves_the_roots_word() {
        let root_written = Latch::default();
        let task_written = Latch::default();
        let received = Mutex::new(Vec::new());
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                let _opens = Opens(vec![&root_written]);
                // SAFETY: `main`の代役の中で、`argv`はrunのものである
                let scope = unsafe { open_root(worker, argv) };
                // SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値である
                unsafe { spawn_on(ctx, worker, scope, Word::UNIT, 1) };
                // SAFETY: runの`argv`は少なくとも1語である
                unsafe { argv.write(Word::imm(77)) };
                root_written.open();
                task_written.wait();
            }),
            start: Stand::new(|_, worker, argv| {
                let _opens = Opens(vec![&task_written]);
                root_written.wait();
                // SAFETY: タスクの項の`argv`は3語である
                unsafe { argv.write(Word::imm(5)) };
                task_written.open();
                deposit(worker);
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        let result = Stand::new(|_, _, argv| {
            // SAFETY: 結果の項の`argv[0]`は根の`Task`で、結果をそこに書く
            unsafe {
                received.lock().unwrap().push(argv.read());
                argv.write(Word::UNIT);
            }
        });
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
        let finished = unsafe { run_stands_and_result(&stands, &result, 2, Sched::InOrder) };
        assert_eq!(*received.lock().unwrap(), [Word::imm(77)]);
        assert!(finished.is_ok(), "{finished:?}");
    }

    /// 操作の待ちからタスクを再開する項は、`argv[0]`に継続を、`argv[1]`に`Registry::resumed`が返した起こしを、
    /// `argv[2]`に操作の番号を置いて`Door`に渡す。driverの操作なしに`ResumeIo`の仕事を作る`cells`の道はないので、
    /// タスクは`ready`が返す`Resume`を手で`ResumeIo`に替えて積む。
    #[test]
    fn a_task_resumed_from_an_operation_receives_its_number() {
        let resumed = Mutex::new(Vec::new());
        let stands = Stands {
            main: one_task(|_| Word::UNIT),
            start: Stand::new(|_, worker, _| {
                let me = current(worker);
                let run = worker.core.shared().lock().ready(me, Word::imm(7)).unwrap();
                let Runnable::Resume {
                    cell,
                    worker: id,
                    k,
                    wake,
                } = run
                else {
                    panic!("`ready` resumes the task");
                };
                worker.core.schedule(Runnable::ResumeIo {
                    cell,
                    worker: id,
                    k,
                    wake,
                    op: 42,
                });
            }),
            resume: Stand::idle(),
            resume_io: Stand::new(|_, worker, argv| {
                // SAFETY: `ResumeIo`の項の`argv`は、継続と起こしと操作の番号を持つ
                let [k, wake, op] = [0, 1, 2].map(|j| unsafe { argv.add(j).read() });
                resumed
                    .lock()
                    .unwrap()
                    .push((k, wake.bits() as i64, op.bits() as i64));
                deposit(worker);
            }),
            job: Stand::idle(),
        };
        // SAFETY: `Runnable`は、`ready`がタスク自身のセルについて返したものに操作の番号を足したもので、セル、ID、即値の
        // 継続は同じである。K-1の2つ目の場合である
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(*resumed.lock().unwrap(), [(Word::imm(7), WOKE, 42)]);
    }

    /// タスクの項の中の`exit`は、その終了コードでrunを終える。
    #[test]
    fn an_exit_in_a_task_item_ends_the_run_with_its_code() {
        let stands = Stands {
            main: one_task(|_| Word::UNIT),
            start: Stand::new(|ctx, worker, _| {
                worker.bottom = Some(crate::worker::Bottom::Exit(3));
                // SAFETY: 項の`Ctx`は中断の途中でない
                unsafe { ctx.exit_abort() }.unwrap();
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に何も渡さない
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
        assert_eq!(finished.map(|f| f.exit), Ok(Some(3)));
    }

    /// `compute`の仕事の項の中の`exit`は、取られた`par`の子の中と同じく、その終了コードでrunを終えず、内部の誤りで
    /// runを止める。仕事を待つタスクは再開しない (docs/spec/native.mdの「`par`」と「タスク」)。
    #[test]
    fn an_exit_in_a_job_item_does_not_finish_the_job() {
        let resumed = Mutex::new(0);
        let stands = Stands {
            main: one_task(|_| Word::UNIT),
            start: Stand::new(|ctx, worker, _| {
                let me = current(worker);
                // SAFETY: `ctx`はこのworkerの項の`Ctx`で、出すタスクのIDの下にある。閉包は即値である
                let cell =
                    unsafe { fork::fork_cell(&mut worker.core, ctx, Word::imm(5), 0, me) }.unwrap();
                let run = worker
                    .core
                    .shared()
                    .lock()
                    .park(cell.encode(), me, Word::UNIT);
                assert!(run.unwrap().is_none(), "the job has not run");
            }),
            resume: Stand::new(|_, worker, _| {
                *resumed.lock().unwrap() += 1;
                deposit(worker);
            }),
            resume_io: Stand::idle(),
            job: Stand::new(|ctx, worker, _| {
                worker.bottom = Some(crate::worker::Bottom::Exit(4));
                // SAFETY: 項の`Ctx`は中断の途中でない
                unsafe { ctx.exit_abort() }.unwrap();
            }),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
        assert_eq!(
            finished.map(|f| f.exit),
            Err(super::internal(
                "an abort reached the boundary of a par child"
            ))
        );
        assert_eq!(*resumed.lock().unwrap(), 0);
    }

    /// 捕まえるハンドラのない`Panic`の理由を置き、底までの中断を始める。`eml_rt_failed`が底までの中断を始める腕の代わりである。
    fn raise_to_bottom(ctx: &mut Ctx<Checked>, worker: &mut Worker<'_>) {
        let message = ctx.fresh_string("boom");
        worker.bottom = Some(Bottom::Panic {
            fault: Fault::Engine,
            message: Some(message),
            at: None,
            trace: None,
        });
        // SAFETY: 項の`Ctx`は中断の途中でない
        unsafe { ctx.exit_abort() }.unwrap();
    }

    fn boom() -> RuntimeError {
        super::fault(RunFault::Panicked("boom".to_string()))
    }

    /// 根の項とタスクの項の底に着いた`Panic`の中断は、そのメッセージの誤りでrunを止める。どの代役もRustのpanicを起こさない。
    #[test]
    fn a_panic_at_the_bottom_of_a_root_or_task_item_is_its_error() {
        let root = Stands {
            main: Stand::new(raise_to_bottom_at),
            start: Stand::idle(),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        let task = Stands {
            main: one_task(|_| Word::UNIT),
            start: Stand::new(raise_to_bottom_at),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        for stands in [root, task] {
            // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
            let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
            assert_eq!(finished.map(|f| f.exit), Err(boom()));
            assert_eq!(stands.panicked(), Vec::<String>::new());
        }
    }

    fn raise_to_bottom_at(ctx: &mut Ctx<Checked>, worker: &mut Worker<'_>, _: *mut Word) {
        raise_to_bottom(ctx, worker);
    }

    /// worker 1のタスクの項が誤りで止まり、runがその原因を記録した後で、根の項が底に着いた`Panic`を報告する。runは
    /// 最初に記録した誤りで終わる。根の項は、止まりつつあるrunの`END`を見てからpanicするので、順は時間によらない
    /// (docs/spec/scheduler.mdの「誤り、止めること、終わり」)。
    #[test]
    fn a_root_panic_after_another_workers_error_does_not_replace_it() {
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                // SAFETY: `main`の代役の中で、`argv`はrunのものである
                let scope = unsafe { open_root(worker, argv) };
                // SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値である
                unsafe { spawn_on(ctx, worker, scope, Word::UNIT, 1) };
                let start = std::time::Instant::now();
                while ctx.poll() != Err(Stop::Ended) {
                    assert!(
                        start.elapsed() < std::time::Duration::from_secs(10),
                        "the run does not end"
                    );
                    std::thread::yield_now();
                }
                raise_to_bottom(ctx, worker);
            }),
            start: Stand::new(|ctx, _, _| {
                // 理由を置かない中断は、タスクの底で内部の誤りになる
                // SAFETY: 項の`Ctx`は中断の途中でない
                unsafe { ctx.exit_abort() }.unwrap();
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
        let finished = unsafe { run_stands(&stands, 2, Sched::InOrder) };
        assert_eq!(
            finished.map(|f| f.exit),
            Err(super::internal("an abort reached the bottom of the task"))
        );
        assert_eq!(stands.panicked(), Vec::<String>::new());
    }

    /// 終わりを置かずに預けた終わり方のないタスクの項は待ちに入ったので、`cells::finish`を呼ばない。根のスコープは
    /// 閉じず、判定がrunを止める。runを止めるのはエントリの誤りでなく判定なので、`fatal::`の下に置かない。
    #[test]
    fn a_task_without_an_outcome_is_not_finished() {
        let stands = Stands {
            main: one_task(|_| Word::UNIT),
            start: Stand::new(|_, worker, _| {
                let me = current(worker);
                let gate = worker.core.open_gate();
                let run = worker.core.shared().lock().park(gate, me, Word::UNIT);
                assert!(run.unwrap().is_none(), "the gate is closed");
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
        let error = unsafe { run_stands(&stands, 1, Sched::InOrder).unwrap_err() };
        assert!(error.to_string().contains("deadlock"), "{error}");
    }

    /// `run_stands`と同じだが、workerは1つで、`absent`が真の入口 (`[start, resume, job]`の順) の`Door`はrunに渡さない。
    /// runの結果によらず、代役がpanicしたらそのメッセージで失敗する。
    ///
    /// # Safety
    /// `run_stands`と同じ。
    unsafe fn run_stands_without(
        stands: &Stands<'_>,
        absent: [bool; 3],
    ) -> Result<Finished, RuntimeError> {
        let [start, resume, resume_io, job] = stands.doors();
        let [start, resume, job] =
            [(0, start), (1, resume), (2, job)].map(|(j, door)| door.filter(|_| !absent[j]));
        let doors = [start, resume, resume_io, job];
        // SAFETY: 呼ぶ側の約束。`trampoline`は代役を呼ぶだけである
        let ran = unsafe {
            run_entrances(
                stands.main.door(),
                doors,
                unit_result(),
                1,
                Sched::InOrder,
                Room::default(),
            )
        };
        assert_eq!(stands.panicked(), Vec::<String>::new());
        ran
    }

    /// 入る所の`Door`がない項。runは内部の誤りで止まり、項の語は失敗したrunのヒープとともに捨てる。
    mod absent {
        use super::*;

        fn no_entry(what: &'static str) -> Result<Finished, RuntimeError> {
            Err(super::super::internal(what))
        }

        /// `start`の`Door`がなければ、タスクを始める項は内部の誤りでrunを止める。閉包はヒープの物体である。
        #[test]
        fn a_task_start_without_its_door_stops_the_run() {
            let stands = Stands {
                main: one_task(|ctx| {
                    // SAFETY: 作った物体の参照はタスクの閉包として渡す
                    unsafe { ctx.heap_mut() }.alloc_data(0, 0, 0, false)
                }),
                start: Stand::new(|_, _, _| panic!("the task starts without a door")),
                resume: Stand::idle(),
                resume_io: Stand::idle(),
                job: Stand::idle(),
            };
            // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と自分が作った物体だけを渡す
            let ran = unsafe { run_stands_without(&stands, [true, false, false]) };
            assert_eq!(ran, no_entry("a task start has no entry"));
        }

        /// `resume`の`Door`がなければ、タスクを再開する項は内部の誤りでrunを止める。`start`の代役は1回だけ動くので、
        /// 再開の項がほかの`Door`に入れば、止まらずに落ちる。
        #[test]
        fn a_task_resumption_without_its_door_stops_the_run() {
            let entered = Mutex::new(false);
            let stands = Stands {
                main: one_task(|_| Word::UNIT),
                start: Stand::new(|_, worker, _| {
                    assert!(!std::mem::replace(&mut *entered.lock().unwrap(), true));
                    let me = current(worker);
                    let run = worker.core.shared().lock().ready(me, Word::imm(7)).unwrap();
                    worker.core.schedule(run);
                }),
                resume: Stand::new(|_, _, _| panic!("the task resumes without a door")),
                resume_io: Stand::idle(),
                job: Stand::idle(),
            };
            // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
            let ran = unsafe { run_stands_without(&stands, [false, true, false]) };
            assert_eq!(ran, no_entry("a task resumption has no entry"));
        }

        /// `job`の`Door`がなければ、仕事の項は内部の誤りでrunを止める。`start`の代役は1回だけ動くので、仕事の項が
        /// `start`の`Door`に入れば、止まらずに落ちる。
        #[test]
        fn a_job_without_its_door_stops_the_run() {
            let entered = Mutex::new(false);
            let stands = Stands {
                main: one_task(|_| Word::UNIT),
                start: Stand::new(|ctx, worker, _| {
                    assert!(!std::mem::replace(&mut *entered.lock().unwrap(), true));
                    let me = current(worker);
                    // SAFETY: `ctx`はこのworkerの項の`Ctx`で、出すタスクのIDの下にある。閉包は即値である
                    let cell =
                        unsafe { fork::fork_cell(&mut worker.core, ctx, Word::imm(5), 0, me) }
                            .unwrap();
                    let run = worker
                        .core
                        .shared()
                        .lock()
                        .park(cell.encode(), me, Word::UNIT);
                    assert!(run.unwrap().is_none(), "the job has not run");
                }),
                resume: Stand::idle(),
                resume_io: Stand::idle(),
                job: Stand::new(|_, _, _| panic!("the job runs without a door")),
            };
            // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
            let ran = unsafe { run_stands_without(&stands, [false, false, true]) };
            assert_eq!(ran, no_entry("a job has no entry"));
        }
    }

    /// エントリが戻った後に誤りで終わるrun。
    mod fatal {
        use super::*;

        crate::entries! {
            #[allow(dead_code)]
            const RECORD;

            /// 内部の誤りを記録して`eml_fatal`へ進む。
            shim[Service] fn eml_t_record(ctx) -> i64 {
                // SAFETY: runの`eml_enter`の中で、`ctx.runtime`はworkerの構造体を指す
                Err::<i64, crate::Fatal>(unsafe {
                    crate::worker::record(ctx, RunFault::Internal("a recorded stand-in error"), None)
                })
            }
        }

        /// `eml_t_record`を呼ぶ代役。
        ///
        /// # Safety
        /// `eml_enter`が`Thunk`として呼ぶだけである (型の文書)。`ctx`はworkerの`Ctx`で、`argv`は項の語である。
        unsafe extern "C" fn records(
            ctx: *mut std::ffi::c_void,
            _entry: *const u8,
            _argv: *mut u64,
        ) {
            // SAFETY: runの`eml_enter`の中である
            unsafe { eml_t_record::<Checked>(ctx.cast()) };
        }

        fn recorded() -> RuntimeError {
            super::super::internal("a recorded stand-in error")
        }

        /// 始めたタスクの`Door`が`eml_fatal`で切られたら、runはその誤りで止まる。
        #[test]
        fn a_recorded_error_in_a_task_stops_the_run() {
            let main = one_task(|_| Word::UNIT);
            let idle = Stand::idle();
            let start = Door {
                thunk: records as Thunk,
                code: std::ptr::null(),
                params: 0,
            };
            let doors = [main.door(), start, idle.door(), idle.door()];
            // SAFETY: `records`は`eml_enter`の中で記録の行を呼ぶだけである
            let ran = unsafe { run_doors(doors, unit_result(), 1, Sched::InOrder) };
            assert_eq!(ran, Err(recorded()));
        }

        /// 仕事の`Door`が`eml_fatal`で切られたら、runはその誤りで止まる。
        #[test]
        fn a_recorded_error_in_a_job_stops_the_run() {
            let main = one_task(|_| Word::UNIT);
            let start = Stand::new(|ctx, worker, _| {
                let me = current(worker);
                // SAFETY: `ctx`はこのworkerの項の`Ctx`で、出すタスクのIDの下にある。閉包は即値である
                let cell =
                    unsafe { fork::fork_cell(&mut worker.core, ctx, Word::UNIT, 0, me) }.unwrap();
                let run = worker
                    .core
                    .shared()
                    .lock()
                    .park(cell.encode(), me, Word::UNIT);
                assert!(run.unwrap().is_none(), "the job has not run");
            });
            let idle = Stand::idle();
            let job = Door {
                thunk: records as Thunk,
                code: std::ptr::null(),
                params: 0,
            };
            let doors = [main.door(), start.door(), idle.door(), job];
            // SAFETY: `records`は`eml_enter`の中で記録の行を呼ぶだけである
            let ran = unsafe { run_doors(doors, unit_result(), 1, Sched::InOrder) };
            assert_eq!(ran, Err(recorded()));
        }

        /// 始まっていないタスクの始まりは`Registry::started`が断り、runは内部の誤りで止まる。始めたタスクが自分の始まりを
        /// もう1度積む。
        #[test]
        fn a_task_that_starts_twice_stops_the_run() {
            let stands = Stands {
                main: one_task(|_| Word::UNIT),
                start: Stand::new(|ctx, worker, _| {
                    let me = current(worker);
                    let worker_id = ctx.heap().worker();
                    worker.core.schedule(Runnable::Start {
                        cell: me,
                        worker: worker_id,
                        closure: Word::UNIT,
                    });
                }),
                resume: Stand::idle(),
                resume_io: Stand::idle(),
                job: Stand::idle(),
            };
            // SAFETY: 代役は自分のセルとIDについて、語が即値の`Runnable`を手で作って積む。K-1の2つ目の場合で、
            // 登録表はヒープの操作の前にそれを断る
            let ran = unsafe { run_stands(&stands, 1, Sched::InOrder) };
            assert_eq!(
                ran,
                Err(super::super::fault(RunFault::Internal(
                    "a task starts twice"
                )))
            );
        }

        /// 待っていないタスクの再開は`Registry::resumed`が断り、runは内部の誤りで止まる。
        #[test]
        fn a_task_that_resumes_without_waiting_stops_the_run() {
            let stands = Stands {
                main: one_task(|_| Word::UNIT),
                start: Stand::new(|ctx, worker, _| {
                    let me = current(worker);
                    let id = ctx.heap().worker();
                    worker.core.schedule(Runnable::Resume {
                        cell: me,
                        worker: id,
                        k: Word::UNIT,
                        wake: WOKE,
                    });
                }),
                resume: Stand::idle(),
                resume_io: Stand::idle(),
                job: Stand::idle(),
            };
            // SAFETY: 代役は自分のセルとIDについて、語が即値の`Runnable`を手で作って積む。K-1の2つ目の場合で、
            // 登録表はヒープの操作の前にそれを断る
            let ran = unsafe { run_stands(&stands, 1, Sched::InOrder) };
            assert_eq!(
                ran,
                Err(super::super::fault(RunFault::Internal(
                    "a task resumes without waiting"
                )))
            );
        }
    }

    /// 項の種類ごとの入る所と、根の項の前の確かめ (docs/spec/native.mdの「実行の始めと終わり」)。
    mod doors {
        use super::*;

        /// 根の項がコードに入る前に断るrunの誤り。どの代役も動かない。
        fn refused(what: &'static str) -> Result<Finished, RuntimeError> {
            Err(super::super::internal(what))
        }

        /// 動くと失敗する代役。
        fn never<'a>(what: &'static str) -> Stand<'a> {
            Stand::new(move |_, _, _| panic!("{what}"))
        }

        /// `Resume`の項は`resume`に、`ResumeIo`の項は`resume_io`に入り、どちらも別の種類の項を受けない。タスクは
        /// `ready`が返す`Resume`を手で`ResumeIo`に替えて積み、`resume_io`の中でもう一度`ready`して、今度はそのまま積む。
        #[test]
        fn each_resumption_enters_the_door_of_its_kind() {
            let entered = Mutex::new(Vec::new());
            let ready = |worker: &mut Worker<'_>, k: i64| {
                let me = current(worker);
                worker.core.shared().lock().ready(me, Word::imm(k)).unwrap()
            };
            let stands = Stands {
                main: one_task(|_| Word::UNIT),
                start: Stand::new(|_, worker, _| {
                    let Runnable::Resume {
                        cell,
                        worker: id,
                        k,
                        wake,
                    } = ready(worker, 7)
                    else {
                        panic!("`ready` resumes the task");
                    };
                    worker.core.schedule(Runnable::ResumeIo {
                        cell,
                        worker: id,
                        k,
                        wake,
                        op: 42,
                    });
                }),
                resume: Stand::new(|_, worker, argv| {
                    // SAFETY: `Resume`の項の`argv`は、継続と起こしと`()`を持つ
                    let [k, _, op] = [0, 1, 2].map(|j| unsafe { argv.add(j).read() });
                    entered.lock().unwrap().push(("resume", k, op));
                    deposit(worker);
                }),
                resume_io: Stand::new(|_, worker, argv| {
                    // SAFETY: `ResumeIo`の項の`argv`は、継続と起こしと操作の番号を持つ
                    let [k, _, op] = [0, 1, 2].map(|j| unsafe { argv.add(j).read() });
                    entered.lock().unwrap().push(("resume_io", k, op));
                    let run = ready(worker, 8);
                    worker.core.schedule(run);
                }),
                job: Stand::idle(),
            };
            // SAFETY: `Runnable`は、`ready`がタスク自身のセルについて返したものか、それに操作の番号を足したもので、
            // セル、ID、即値の継続は同じである。K-1の2つ目の場合である
            let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
            assert!(finished.is_ok(), "{finished:?}");
            assert_eq!(
                *entered.lock().unwrap(),
                [
                    ("resume_io", Word::imm(7), Word::from_bits(42)),
                    ("resume", Word::imm(8), Word::UNIT),
                ]
            );
        }

        /// `resume_io`の`Door`がなければ、操作の待ちから再開する項は内部の誤りでrunを止め、`resume`には入らない。
        #[test]
        fn a_resumption_from_an_operation_without_its_door_stops_the_run() {
            let stands = Stands {
                main: one_task(|_| Word::UNIT),
                start: Stand::new(|_, worker, _| {
                    let me = current(worker);
                    let run = worker.core.shared().lock().ready(me, Word::UNIT).unwrap();
                    let Runnable::Resume {
                        cell,
                        worker: id,
                        k,
                        wake,
                    } = run
                    else {
                        panic!("`ready` resumes the task");
                    };
                    worker.core.schedule(Runnable::ResumeIo {
                        cell,
                        worker: id,
                        k,
                        wake,
                        op: 1,
                    });
                }),
                resume: never("an operation's resumption enters `resume`"),
                resume_io: Stand::idle(),
                job: Stand::idle(),
            };
            let [start, resume, _, job] = stands.doors();
            // SAFETY: `each_resumption_enters_the_door_of_its_kind`と同じ
            let ran = unsafe {
                run_configured(
                    stands.main.door(),
                    [start, resume, None, job],
                    Some(unit_result()),
                    config(1),
                    Room::default(),
                )
            };
            assert_eq!(stands.panicked(), Vec::<String>::new());
            assert_eq!(
                ran,
                refused("a task resumption from an operation has no entry")
            );
        }

        /// 根の項の`Door`のうち`main`と`result`のものでrunを流す。`main`の代役は動いてはならない。
        ///
        /// # Safety
        /// 代役は動かず、どの`Door`も`trampoline`か`unit_result`のものである。
        unsafe fn run_root(main: Door, result: Option<Door>) -> Result<Finished, RuntimeError> {
            // SAFETY: 呼ぶ側の約束
            unsafe { run_configured(main, [None; 4], result, config(1), Room::default()) }
        }

        /// 始めの関数のない`main`が仮引数を取れば、runはそれに入る前に断る。
        #[test]
        fn an_entry_that_takes_a_parameter_is_refused() {
            let main = never("the entry runs");
            let door = Door {
                params: 1,
                ..main.door()
            };
            // SAFETY: 代役は動かない
            let ran = unsafe { run_root(door, None) };
            assert_eq!(main.panicked.lock().unwrap().clone(), None);
            assert_eq!(ran, refused("the entry function takes parameters"));
        }

        /// 始めの関数のあるrunでは、始めの関数は仮引数を取らず、エントリはちょうど1つ取る。どちらかが違えば、runは
        /// 始めの関数に入る前に断る。
        #[test]
        fn a_root_whose_functions_do_not_take_what_the_run_passes_is_refused() {
            let main = never("the start function runs");
            for (main_params, result_params, what) in [
                (1, 1, "the start function takes parameters"),
                (0, 0, "the entry function does not take one parameter"),
                (0, 2, "the entry function does not take one parameter"),
            ] {
                let door = Door {
                    params: main_params,
                    ..main.door()
                };
                let result = Door {
                    params: result_params,
                    ..unit_result()
                };
                // SAFETY: 代役は動かない
                let ran = unsafe { run_root(door, Some(result)) };
                assert_eq!(ran, refused(what));
            }
            assert_eq!(main.panicked.lock().unwrap().clone(), None);
        }

        /// 数の合う根の関数はそのまま動く。
        #[test]
        fn a_root_whose_functions_take_what_the_run_passes_runs() {
            let ran_main = std::sync::atomic::AtomicBool::new(false);
            let stands = Stands {
                main: one_task(|_| {
                    ran_main.store(true, std::sync::atomic::Ordering::SeqCst);
                    Word::UNIT
                }),
                start: Stand::new(|_, worker, _| deposit(worker)),
                resume: Stand::idle(),
                resume_io: Stand::idle(),
                job: Stand::idle(),
            };
            // SAFETY: 代役は根のスコープを開き、即値の閉包のタスクを1つ置いて、その終わり方を預ける
            let ran = unsafe { run_stands(&stands, 1, Sched::InOrder) };
            assert!(ran.is_ok(), "{ran:?}");
            assert!(ran_main.load(std::sync::atomic::Ordering::SeqCst));
        }

        /// タスクの項と仕事の項の`Door`が、`enter`の渡す語の数 (`start`と`job`は1つ、`resume`は2つ、`resume_io`は3つ)
        /// と違う数の仮引数を持てば、runは根の項に入る前に断る。
        #[test]
        fn a_task_door_that_does_not_take_its_words_is_refused() {
            let main = never("the start function runs");
            let idle = Stand::idle();
            for (wrong, params) in [(0, 0), (1, 1), (2, 2), (3, 2)] {
                let mut doors = [1, 2, 3, 1].map(|params| {
                    Some(Door {
                        params,
                        ..idle.door()
                    })
                });
                if let Some(door) = &mut doors[wrong] {
                    door.params = params;
                }
                // SAFETY: 代役は動かない
                let ran = unsafe {
                    run_exact(
                        main.door(),
                        doors,
                        Some(unit_result()),
                        config(1),
                        Room::default(),
                    )
                };
                assert_eq!(
                    ran,
                    refused("a task or job door does not take the words of its items"),
                    "door {wrong}"
                );
            }
            assert_eq!(main.panicked.lock().unwrap().clone(), None);
        }
    }
}
