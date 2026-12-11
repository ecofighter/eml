//! `Std.Async`の行のうち、ランタイムのエントリを持つ行 (docs/spec/native.mdの「タスク」)。振る舞いは
//! docs/spec/tasks.mdの「`Async`のタスク」にある。`AsyncRootStart`は`main`を待たせず、
//! `AsyncOpReady`は`FAST_YIELD`の後に集めず、`AsyncSpendBudget`は項の予算が切れたときにも真を答える。
//! 待つ行は、`cells`が返した再開の仕事を`WorkerCore::schedule`で積んで戻る。タスクの項は、行が戻った後に生成した
//! コードが戻ることで終わる。
#![allow(unsafe_code)]

use eml_heap::Word;
use eml_sched::cells::{self, Depot, IoWork, Outcome, Raise, Runnable, Take};
use eml_sched::error::RunFault;
use eml_sched::fork;
use eml_sched::job::End;

use super::{Aside, TaskCx};
use crate::worker::{self, Running};

/// `cells`が返した仕事があれば、準備のできた列の後ろに積む。
fn schedule_some<M: eml_heap::Mode>(cx: &mut TaskCx<'_, M>, run: Option<Runnable>) {
    if let Some(run) = run {
        cx.core.schedule(run);
    }
}

/// 終わり方を預けてよいか。項がまだ何も預けていないタスクの項の中でだけ預けられる。
fn may_deposit<M: eml_heap::Mode>(cx: &TaskCx<'_, M>) -> Result<(), Aside> {
    if !matches!(cx.cur.kind, Running::Task(_)) || cx.cur.outcome.is_some() {
        return Err(Aside::internal("a task finishes twice or outside a task"));
    }
    Ok(())
}

/// 動いているタスクの終わり方を`Current`に預ける。核に渡すのは、項が戻った後の`NativeExec::enter`である。先に渡すと、
/// 起こした側がセルを放してタスクのIDを退かせたときに、まだ動いているタスクの物体が残る (docs/spec/tasks.mdの
/// 「`Async` のタスク」)。
///
/// # Safety
/// 同じ行の中で、先に`may_deposit`が`Ok`を返した。`Outcome::Value`の語は、`Depot::publish`がタスクのIDへ預けた参照で、
/// 呼ぶ側はそれを渡す。`enter`はこれを`cells::finish`に渡すので、その語はC2を守る。
unsafe fn deposit<M: eml_heap::Mode>(cx: &mut TaskCx<'_, M>, outcome: Outcome) {
    cx.cur.outcome = Some(outcome);
}

/// タスクを置くスコープ。`Coded`は生成したコードが渡す番号で、置くのと同じ登録表の区間でスコープのセルに読む。
enum Target {
    Cell(cells::CellRef),
    Coded(i64),
}

/// 閉包`g`のタスクをスコープ`target`に置き、そのハンドルと、持ち主が自分なら始める仕事を返す。`spawner`は今の項の
/// IDである。`pinned`なら登録表はタスクをメインのworkerに固定したものとして数える。スコープが閉じているか、もう
/// 離れたものなら、何もせずに`None`を返し、`g`の参照は呼ぶ側に残る。
///
/// # Safety
/// `TaskCx`の約束。`g`は閉包で、呼ぶ側はその参照を1つ渡す。
unsafe fn start<M: eml_heap::Mode>(
    cx: &mut TaskCx<'_, M>,
    target: Target,
    owner: u32,
    pinned: bool,
    g: Word,
) -> Result<Option<(Word, Option<Runnable>)>, Aside> {
    // `Registry::start`は登録表のlockの下で閉包に印を付けるので、ほかのスレッドから受けた解放はlockの前に取り込む
    // (docs/spec/object-model.mdの「別のスレッドからの解放」)
    cx.ctx.reclaim_if_due();
    // 根の印は`Registry::start`の前に付けるので、スコープが閉じていても付く
    // SAFETY: `TaskCx`の約束により、`ctx`はこのworkerの`Ctx`である。行はヒープを入れ替えず、`Ctx`の持つ語に触れない
    // ので、`heap_mut`の前提を守っている。根の語は`root_set`が置いた生きている語である
    unsafe { worker::mark_roots(cx.marked, cx.ctx) }?;
    let spawner = cx.ctx.heap().worker();
    let started = {
        // SAFETY: `Here`は`Registry::start`にだけ渡す (docs/spec/scheduler.mdの「信頼の一覧」のSM-7)
        let here = unsafe { cx.core.here() };
        let mut registry = cx.core.shared().lock();
        // 番号はスコープを置くのと同じ区間で読む。区間を分けると、その間にほかのworkerがスコープを離れ、古いセルで
        // `Registry::start`が内部の誤りになる
        let scope = match target {
            Target::Cell(scope) => Some(scope),
            Target::Coded(s) => registry.scope_cell(s),
        };
        match scope {
            // SAFETY: C1: `ctx`はこのworkerのスレッドの`Ctx`で、`here`はこのworkerの核のもので、`spawner`はヒープの今の
            // workerである。C2: `g`は呼ぶ側の約束により閉包の参照である。C3: 登録表はこのrunのもので、lockを持つ間は
            // 核のメソッドを呼ばない
            Some(scope) => {
                unsafe { registry.start(cx.ctx, &here, scope, spawner, owner, g, pinned) }?
            }
            None => None,
        }
    };
    let Some((cell, run)) = started else {
        return Ok(None);
    };
    // SAFETY: C1は上と同じで、`cell`は直前の`start`がこのrunの登録表に作ったタスクのセルである
    let handle = unsafe { cells::task_handle(cx.ctx, cx.core.shared(), cell) };
    Ok(Some((handle, run)))
}

/// 今のタスクのスコープに置くタスクの固定。
#[derive(Clone, Copy, PartialEq)]
enum Pin {
    /// 今のタスクの固定を引き継ぐ。
    Inherit,
    /// メインのworkerに固定する。
    Main,
    /// 固定しない。
    OffMain,
}

/// 今のタスクのスコープに閉包`g`のタスクを置き、ハンドルを返す。固定したタスクが始めるタスクも固定するが、
/// `OffMain`は引き継がない。固定したタスクの仕事をメインのworkerの外へ出せるようにするためである
/// (docs/spec/tasks.mdの「`Async` のタスク」)。
///
/// # Safety
/// `start`と同じ。
unsafe fn start_here<M: eml_heap::Mode>(
    cx: &mut TaskCx<'_, M>,
    pin: Pin,
    g: Word,
) -> Result<Word, Aside> {
    let cell = cx.cell()?;
    let (scope, inherited) = {
        let mut registry = cx.core.shared().lock();
        let pinned = registry.pinned(cell)?;
        (registry.current_of(cell)?, pinned)
    };
    let pinned = (inherited || pin == Pin::Main) && pin != Pin::OffMain;
    // 持ち主は登録表のlockの外で選ぶ。lockを持つ間は核のメソッドを呼ばない
    let owner = cx.core.next_owner(pinned);
    // SAFETY: 呼ぶ側の約束
    let (handle, run) = opened(unsafe { start(cx, Target::Cell(scope), owner, pinned, g) }?)?;
    // ほかのworkerに置いたタスクは、`Place`を受けた持ち主が始める
    schedule_some(cx, run);
    Ok(handle)
}

/// 今のタスクの今のスコープは閉じていないので、そこに置く`start`は`None`を返さない。返せば内部の誤りである。
fn opened<T>(started: Option<T>) -> Result<T, Aside> {
    started.ok_or(Aside::internal("a task starts in a closed scope"))
}

rows! {
    pub(crate) const ASYNC_ENTRIES, ASYNC_MARKS;
    type Error = Aside;

    /// 今のタスクのスコープに閉包`g`のタスクを置き、ハンドルを返す。固定しないタスクの持ち主はworker 1..N-1を順に
    /// 回り、固定したタスクの持ち主はメインのworkerである。今のタスクの固定を引き継ぐ
    /// (docs/spec/scheduler.mdの「メインのworker」)。
    [spends] fn AsyncStartRaw(cx, g: tobj) -> obj {
        // SAFETY: `TaskCx`の約束。`g`は生成したコードが渡す閉包の参照である
        unsafe { start_here(cx, Pin::Inherit, g) }
    }

    /// `AsyncStartRaw`と同じだが、タスクをメインのworkerに固定する。
    [spends] fn AsyncStartMainRaw(cx, g: tobj) -> obj {
        // SAFETY: `AsyncStartRaw`と同じ
        unsafe { start_here(cx, Pin::Main, g) }
    }

    /// `AsyncStartRaw`と同じだが、今のタスクが固定したものでもタスクを固定しない。
    [spends] fn AsyncStartOffMainRaw(cx, g: tobj) -> obj {
        // SAFETY: `AsyncStartRaw`と同じ
        unsafe { start_here(cx, Pin::OffMain, g) }
    }

    /// 根のスコープを開き、そこに閉包`g`のタスクをこのworkerで置き、そのハンドルを返す。根は`main`の項からだけ始まる。
    /// ループは`main`が戻ったときに根を1回だけ読むので、ここで核に置く (docs/spec/scheduler.mdの「根」)。
    [spends] fn AsyncRootStart(cx, g: tobj) -> obj {
        if !matches!(cx.cur.kind, Running::Root(eml_sched::job::Root::Main)) {
            return Err(Aside::internal("a root starts outside the main item"));
        }
        let root = cx.core.shared().lock().open_root()?;
        let me = cx.core.index();
        // SAFETY: `TaskCx`の約束。`g`は生成したコードが渡す閉包の参照である
        let (handle, run) = opened(unsafe { start(cx, Target::Cell(root), me, false, g) }?)?;
        let run = run.ok_or(Aside::internal("a root task is placed elsewhere"))?;
        cx.core.schedule(run);
        cx.core.set_root(root);
        cx.cur.rooted = true;
        Ok(handle)
    }

    /// 成功の終わり方`value`を預ける。値には、タスクのIDに預けた印を付ける。`take`が同じIDから受け取る。
    fn AsyncFinishOk(cx, value: tobj) -> unit {
        // 確かめてから値に印を付けるので、断った預けは何も共有にしない
        may_deposit(cx)?;
        // 項はタスクのIDの下で動くので、ヒープの今のworkerがタスクのIDである
        let worker = cx.ctx.heap().worker();
        // SAFETY: C1: `ctx`はこのworkerのスレッドの`Ctx`である。C2: `value`は生成したコードが渡す語で、その参照を
        // 1つ持つ。C3: 預かるIDはこのタスクのセルのIDである
        let value = unsafe { Depot::of(worker).publish(cx.ctx, value) }?;
        // SAFETY: 上で確かめ、値は今タスクのIDへ預けた
        unsafe { deposit(cx, Outcome::Value(value)) };
        Ok(())
    }

    /// IOの失敗の終わり方を預ける。文言はRustの文字列に写すので、失敗の語は持ち主をまたがない。写すと文字列の参照も
    /// 手放す。
    fn AsyncFinishIo(cx, kind: enum, message: obj) -> unit {
        may_deposit(cx)?;
        // SAFETY: `TaskCx`の約束。`message`は生きている文字列の参照で、写すとそれを手放す
        let message = unsafe { cx.ctx.copy_string(message, usize::MAX) }?;
        // SAFETY: 上で確かめ、終わり方は語を持たない
        unsafe { deposit(cx, Outcome::Io { kind, message }) };
        Ok(())
    }

    /// panicの終わり方を預ける。文言の扱いは`AsyncFinishIo`と同じである。
    fn AsyncFinishPanic(cx, message: obj) -> unit {
        may_deposit(cx)?;
        // SAFETY: `AsyncFinishIo`と同じ
        let message = unsafe { cx.ctx.copy_string(message, usize::MAX) }?;
        // SAFETY: `AsyncFinishIo`と同じ
        unsafe { deposit(cx, Outcome::Panic(message)) };
        Ok(())
    }

    /// 借りたハンドル`h`のセルの番号。
    fn AsyncTaskCell(cx, h: obj) -> int {
        // SAFETY: C1は`TaskCx`の約束による。C2: `h`は生成したコードが貸すハンドルである。C3: 登録表はこのrunのもの
        // である
        Ok(unsafe { cells::cell_of(cx.ctx, cx.core.shared(), h) }?)
    }

    /// ハンドル`h`を消費して、終わったタスクの値を返す。タスクの失敗は今のタスクで起こし直す。
    [spends] fn AsyncTakeResult(cx, h: obj) -> tobj {
        // SAFETY: C1は`TaskCx`の約束による。C2: `h`は生成したコードが渡すハンドルの参照である。C3: 登録表はこのrunの
        // ものである
        unsafe { cells::take(cx.core.shared(), cx.ctx, h, Take::Task) }?.map_err(Aside::Raise)
    }

    /// 根の`Task`のハンドル`h`を消費して、その値を返す。ループは根のスコープが閉じてから結果の項を開くので、この行は
    /// 待たない (docs/spec/native.mdの「タスク」)。
    [spends] fn AsyncRootResult(cx, h: obj) -> tobj {
        // SAFETY: `AsyncTakeResult`と同じ
        unsafe { cells::take(cx.core.shared(), cx.ctx, h, Take::Run) }?.map_err(Aside::Raise)
    }

    /// ハンドル`h`を手放し、終わったタスクのセルを放すか、持ち手のないタスクにする。
    [spends] fn AsyncDetach(cx, h: obj) -> unit {
        // SAFETY: `Here`は`cells::detach`にだけ渡す (SM-7)
        let here = unsafe { cx.core.here() };
        // SAFETY: C1: `here`はこのworkerの核のもので、ほかは`TaskCx`の約束による。C2: `h`は生成したコードが渡す
        // ハンドルの参照である。C3: 登録表はこのrunのものである
        Ok(unsafe { cells::detach(cx.core.shared(), &here, cx.ctx, h, false) }?)
    }

    /// 継続`k`で、セル`c`が終わるか閉じるのを待つ。
    [spends] fn AsyncPark(cx, c: int, k: tobj) -> unit {
        let me = cx.cell()?;
        let run = cx.core.shared().lock().park(c, me, k)?;
        schedule_some(cx, run);
        Ok(())
    }

    /// 継続`k`で実行待ちの列の後ろへ回る。
    [spends] fn AsyncReady(cx, k: tobj) -> unit {
        let me = cx.cell()?;
        let run = cx.core.shared().lock().ready(me, k)?;
        cx.core.schedule(run);
        Ok(())
    }

    /// 継続`k`で`ms`ミリ秒眠る。0以下は譲りなので時計を読まない (docs/spec/tasks.mdの「時間の待ち」)。
    [spends] fn AsyncParkTime(cx, ms: int, k: tobj) -> unit {
        let me = cx.cell()?;
        // 時計は核のメソッドなので、登録表のlockの前に読む (docs/spec/native.mdの「タスク」)
        let now = if ms > 0 { cx.core.now_ceil()? } else { 0 };
        let run = cx.core.shared().lock().park_time(now, ms, me, k)?;
        schedule_some(cx, run);
        Ok(())
    }

    /// 継続`k`で、スコープ`s`に属するタスクがなくなるまで待つ。
    [spends] fn AsyncParkDrain(cx, s: int, k: tobj) -> unit {
        let me = cx.cell()?;
        let run = cx.core.shared().lock().park_drain(s, me, k)?;
        schedule_some(cx, run);
        Ok(())
    }

    /// 継続`k`で、channel `c`に送れるようになるまで待つ。
    [spends] fn AsyncParkSend(cx, c: int, k: tobj) -> unit {
        // SAFETY: `TaskCx`の約束。`k`は生成したコードが渡す継続の参照である
        unsafe { park_chan(cx, c, k, true) }
    }

    /// 継続`k`で、channel `c`から受け取れるようになるまで待つ。
    [spends] fn AsyncParkRecv(cx, c: int, k: tobj) -> unit {
        // SAFETY: `AsyncParkSend`と同じ
        unsafe { park_chan(cx, c, k, false) }
    }

    /// 継続`k`で、token `token`の操作が終わるまで待つ。
    [spends] fn AsyncParkIo(cx, token: int, k: tobj) -> unit {
        let me = cx.cell()?;
        // SAFETY: `TaskCx`の約束
        let run = unsafe { park_io(cx, me, token, None, k) }?;
        schedule_some(cx, run);
        Ok(())
    }

    /// `AsyncParkIo`に期限`ms`を付けた待ち。0以下は過ぎた期限なので時計を読まない。
    [spends] fn AsyncParkIoUntil(cx, token: int, ms: int, k: tobj) -> unit {
        let me = cx.cell()?;
        // 時計はdriverを借りる前に読む (docs/spec/scheduler.mdの「時計」)
        let now = if ms > 0 { cx.core.now_ceil()? } else { 0 };
        // SAFETY: `TaskCx`の約束
        let run = unsafe { park_io(cx, me, token, Some((now, ms)), k) }?;
        schedule_some(cx, run);
        Ok(())
    }

    /// 速い道。token `token`の操作を待たずに続けてよいかを答える。`FAST_YIELD`は、OSを見ずにそのまま返す。
    /// stdの包みはそれを受けて譲る (docs/spec/native.mdの「タスク」)。
    [spends] fn AsyncOpReady(cx, token: int, ms: int) -> int {
        let me = cx.cell()?;
        let mut work = IoWork::default();
        let step = {
            // SAFETY: `Here`は`cells`の関数にだけ渡す (SM-7)
            let here = unsafe { cx.core.here() };
            let mut cells = cx.core.shared().lock();
            // SAFETY: C1: `here`はこのworkerの核のもので、ほかは`TaskCx`の約束による。C3: 登録表と`work`はこのrunの
            // もので、lockを持つ間は核のメソッドを呼ばない
            unsafe { cells.settle_token(cx.ctx, token, me, &here, &mut work) }?;
            cells.op_ready(token, ms, me)?
        };
        // SAFETY: driverの借用は`IoWork::cancel_on`にだけ渡す (SM-7)。予算はエントリが先に使った
        let mut driver = unsafe { cx.core.own_driver() }?;
        work.cancel_on(driver.as_deref_mut())?;
        Ok(step)
    }

    /// 継続`k`でシグナル`signal`を待つ。見張りの語は、待ち手の列と同じ登録表の区間で書く。ほかのworkerの集める地点が
    /// 書く値と順序を保つためである (docs/spec/scheduler.mdの「上限と割り込み」)。
    [spends] fn AsyncParkSignal(cx, signal: int, k: tobj) -> unit {
        let me = cx.cell()?;
        // 見張りの語は核のものなので、登録表のlockを取る前に借りる
        let control = cx.core.control();
        let run = {
            let mut cells = cx.core.shared().lock();
            let run = cells.park_signal(signal, me, k)?;
            cells.watch(control);
            run
        };
        schedule_some(cx, run);
        Ok(())
    }

    /// ハンドル`h`を手放し、そのタスクを取り消す。`AsyncDetach`と同じく`cells::detach`を呼び、取り消しの印だけが違う。
    [spends] fn AsyncCancelRaw(cx, h: obj) -> unit {
        // SAFETY: `Here`は`cells::detach`にだけ渡す (SM-7)
        let here = unsafe { cx.core.here() };
        // SAFETY: `AsyncDetach`と同じ
        Ok(unsafe { cells::detach(cx.core.shared(), &here, cx.ctx, h, true) }?)
    }

    /// スコープ`s`に閉包`g`のタスクを置き、ハンドルを返す。持ち主の決め方は`AsyncStartRaw`と同じである。スコープが
    /// 閉じているか離れたものなら、閉包を呼ばずに手放してからpanic `the scope is closed`を起こす
    /// (docs/spec/tasks.mdの「`Async`のタスク」)。
    [spends] fn AsyncStartInRaw(cx, s: int, g: tobj) -> obj {
        // タスクの外では内部の誤りである。今のタスクの固定を引き継ぐ
        let cell = cx.cell()?;
        let pinned = cx.core.shared().lock().pinned(cell)?;
        let owner = cx.core.next_owner(pinned);
        // SAFETY: `TaskCx`の約束。`g`は生成したコードが渡す閉包の参照である
        let started = unsafe { start(cx, Target::Coded(s), owner, pinned, g) }?;
        let Some((handle, run)) = started else {
            // SAFETY: `start`は閉じたスコープで`g`に触れないので、行が渡された参照をまだ持つ。`g`は今の項のIDの下にある
            unsafe { cx.ctx.heap_mut().decref(g) }.map_err(RunFault::from)?;
            return Err(Aside::Raise(Raise::Panic("the scope is closed".to_string())));
        };
        schedule_some(cx, run);
        Ok(handle)
    }

    /// 今のタスクの本体のスコープを開き、その番号を返す。
    [spends] fn AsyncOpenScope(cx, _u: unit) -> int {
        let me = cx.cell()?;
        Ok(cx.core.shared().lock().open_scope(me)?)
    }

    /// スコープ`s`に閉じる印を付け、待つセルの番号を返す。
    [spends] fn AsyncCloseScope(cx, s: int) -> int {
        Ok(cx.core.shared().lock().close_scope(s)?)
    }

    /// 閉じたスコープ`s`を離れる。スコープが記録した最初の失敗は、今のタスクで起こし直す。
    [spends] fn AsyncLeaveScope(cx, s: int) -> unit {
        let me = cx.cell()?;
        let left = cx.core.shared().lock().leave_scope(s, me)?;
        left.map_or(Ok(()), |raise| Err(Aside::Raise(raise)))
    }

    /// スコープ`s`に取り消しの旗を立てる。閉じたスコープでは何もしない。
    [spends] fn AsyncCancelScopeRaw(cx, s: int) -> unit {
        // SAFETY: `Here`は`Registry::cancel_scope`にだけ渡す (SM-7)
        let here = unsafe { cx.core.here() };
        Ok(cx.core.shared().lock().cancel_scope(&here, s)?)
    }

    /// スコープ`s`にIOの失敗を記録し、子を取り消す。文言はRustの文字列に写すので、写すと文字列の参照も手放す。
    [spends] fn AsyncFailScopeIo(cx, s: int, kind: enum, message: obj) -> unit {
        // SAFETY: `TaskCx`の約束。`message`は生きている文字列の参照で、写すとそれを手放す
        let message = unsafe { cx.ctx.copy_string(message, usize::MAX) }?;
        // SAFETY: `Here`は`Registry::fail_scope`にだけ渡す (SM-7)
        let here = unsafe { cx.core.here() };
        Ok(cx
            .core
            .shared()
            .lock()
            .fail_scope(&here, s, Outcome::Io { kind, message })?)
    }

    /// スコープ`s`にpanicを記録し、子を取り消す。文言の扱いは`AsyncFailScopeIo`と同じである。
    [spends] fn AsyncFailScopePanic(cx, s: int, message: obj) -> unit {
        // SAFETY: `AsyncFailScopeIo`と同じ
        let message = unsafe { cx.ctx.copy_string(message, usize::MAX) }?;
        // SAFETY: `AsyncFailScopeIo`と同じ
        let here = unsafe { cx.core.here() };
        Ok(cx
            .core
            .shared()
            .lock()
            .fail_scope(&here, s, Outcome::Panic(message))?)
    }

    /// 取り消しの地点が投げるかを答える。タスクの外では偽である (`Registry::cancel_point`)。
    [spends] fn AsyncCancelPoint(cx, _u: unit) -> enum {
        let me = match cx.cur.kind {
            Running::Task(cell) => Some(cell),
            Running::Root(_) | Running::Job(_) => None,
        };
        Ok(i64::from(cx.core.shared().lock().cancel_point(me)?))
    }

    /// タスクの予算を1つ使い、譲るべきかを答える。タスクの予算が切れたときと、エントリが使った項の予算が切れていた
    /// ときに真である。stdの`check_cancelled`は、真の答えで譲る (docs/spec/native.mdの「タスク」)。
    [spends] fn AsyncSpendBudget(cx, _u: unit) -> enum {
        let me = cx.cell()?;
        // タスクの予算は項の予算によらず使うので、それが切れる位置はプログラムで決まる
        let spent = cx.core.shared().lock().spend_budget(me, 1)?;
        Ok(i64::from(spent || cx.spent))
    }

    /// 今のタスクの`shield`を1段深くする。
    [spends] fn AsyncShieldEnter(cx, _u: unit) -> unit {
        let me = cx.cell()?;
        Ok(cx.core.shared().lock().shield_enter(me)?)
    }

    /// 今のタスクの`shield`を1段浅くする。
    [spends] fn AsyncShieldLeave(cx, _u: unit) -> unit {
        let me = cx.cell()?;
        Ok(cx.core.shared().lock().shield_leave(me)?)
    }

    /// `race`の勝ちを決める。まだ取り消されていなければ、スコープ`s`に旗を立てて真を答える。
    [spends] fn AsyncClaimScope(cx, s: int) -> enum {
        let me = cx.cell()?;
        // SAFETY: `Here`は`Registry::claim_scope`にだけ渡す (SM-7)
        let here = unsafe { cx.core.here() };
        Ok(i64::from(cx.core.shared().lock().claim_scope(&here, s, me)?))
    }

    /// スコープ`s`に属するタスクを、空になるまで取り消す。`s`の本体は取り消さない。
    [spends] fn AsyncCancelMembers(cx, s: int) -> unit {
        // SAFETY: `Here`は`Registry::cancel_members`にだけ渡す (SM-7)
        let here = unsafe { cx.core.here() };
        Ok(cx.core.shared().lock().cancel_members(&here, s)?)
    }

    /// 閉包`g`を消費して`compute`の仕事を出し、仕事のセルの番号を返す。仕事はいつもこのworkerの開いた一覧に置き、ほかの
    /// workerに送らない。このworkerのループは通りの終わりにそこから取り、ほかのworkerも取りうる
    /// (docs/spec/scheduler.mdの「仕事の一覧」、「workerのループ」)。
    [spends] fn AsyncForkJob(cx, g: tobj) -> int {
        let me = cx.cell()?;
        // SAFETY: `start`の`mark_roots`と同じ
        unsafe { worker::mark_roots(cx.marked, cx.ctx) }?;
        // SAFETY: `fork::fork_cell`の`# Safety`による。`ctx`はこのworkerの`Ctx`で、項は出すタスクのIDの下で動く。`g`は
        // 生成したコードが参照を1つ渡した、このIDの生きている閉包で、`cells`のC2を守る。`g`は値なので、届くevidenceは
        // 退いたものだけである (docs/spec/object-model.mdの「evidence の3つの物体」)。だから`g`は、`Ctx::heap_mut`の
        // `# Safety`が`share`から外す物体に届かない。`fork_cell`は登録表のlockを自分で取るので、ここでは持たない
        let cell = unsafe { fork::fork_cell(cx.core, cx.ctx, g, 0, me) }?;
        Ok(cell.encode())
    }

    /// token `j`を消費して終わった仕事のセルを放し、仕事の結果を返す。
    [spends] fn AsyncTakeJob(cx, j: int) -> tobj {
        // SAFETY: `TaskCx`の約束による
        match unsafe { take_job(cx, j) }? {
            End::Value(word) => Ok(word),
            End::Panic { message, .. } => {
                // panicの終わりを作るのは実行系が底の規則を持つときだけで、それまで届かない
                // SAFETY: `message`は`take_job`が今のIDの局所の値に戻した語で、行がその1つの参照を持つ
                unsafe { cx.ctx.heap_mut().decref(message) }.map_err(RunFault::from)?;
                Err(RunFault::Internal("a job ends with a panic").into())
            }
        }
    }

    /// token `j`を消費して終わった仕事のセルを放し、結果を落とす。取り消されたタスクは結果を受け取らない。
    [spends] fn AsyncDropJob(cx, j: int) -> unit {
        // SAFETY: `TaskCx`の約束による
        let end = unsafe { take_job(cx, j) }?.word();
        // SAFETY: `end`は`take_job`が今のIDの局所の値に戻した語で、行がその1つの参照を持つ
        unsafe { cx.ctx.heap_mut().decref(end) }.map_err(RunFault::from)?;
        Ok(())
    }
}

/// 今のタスクが、token `j`の終わった仕事のセルを放し、終わりの語を今のIDの局所の値にして、終わりを返す。
/// 登録表のlockを放してから移し戻し、仕事のIDを退かせる (docs/spec/scheduler.mdの「`compute`の仕事」、
/// docs/spec/object-model.mdの「論理的なworker ID」)。
///
/// # Safety
/// `TaskCx`の約束。
unsafe fn take_job<M: eml_heap::Mode>(cx: &mut TaskCx<'_, M>, j: i64) -> Result<End, Aside> {
    let me = cx.cell()?;
    let (id, end) = cx.core.shared().lock().take_job(j, me)?;
    // SAFETY: `ctx`はこのworkerの`Ctx`で、`transfer_back`と`retire_worker`は`Ctx`の持つ語に触れない。`end`は仕事の項が
    // `WorkerCore::set_end`で置き、ループが仕事のセルに置いた、仕事のID`id`の値である。印を付けずに渡り、その参照は
    // セルから行へ移ったので、`end`から届く物体を指す参照は行の持つ値の中にしかない (`Heap::transfer_back`の
    // `# Safety`)。仕事の側は登録表のlockの下で終わりを置き、行は同じlockの下で取り出したので、`id`の数を変えたどの
    // 書き込みもここより前に起きる (`Heap::retire_worker`、docs/spec/object-model.mdの「論理的な worker ID」)
    let heap = unsafe { cx.ctx.heap_mut() };
    // SAFETY: 上と同じ
    unsafe { heap.transfer_back(end.word(), id) }.map_err(RunFault::from)?;
    heap.retire_worker(id).map_err(RunFault::from)?;
    cx.ctx.reclaim_if_due();
    Ok(end)
}

/// channel `c`の送り (`send`) か受け (`!send`) を待つ。登録が起こす送り手は、同じ区間で行き先を決める。
///
/// # Safety
/// `TaskCx`の約束。`k`は継続で、呼ぶ側はその参照を1つ渡す。登録表は、後でそれを再開の項に渡す。
unsafe fn park_chan<M: eml_heap::Mode>(
    cx: &mut TaskCx<'_, M>,
    c: i64,
    k: Word,
    send: bool,
) -> Result<(), Aside> {
    let me = cx.cell()?;
    let mut runs = Vec::new();
    {
        // SAFETY: `Here`は`Registry::route`にだけ渡す (SM-7)
        let here = unsafe { cx.core.here() };
        let mut cells = cx.core.shared().lock();
        let mut woken = Vec::new();
        let run = if send {
            cells.park_send(c, me, k, &mut woken)?
        } else {
            cells.park_recv(c, me, k, &mut woken)?
        };
        runs.extend(run);
        cells.route(&mut woken, &here, &mut runs)?;
    }
    for run in runs {
        cx.core.schedule(run);
    }
    Ok(())
}

/// タスク`me`が継続`k`で、token `token`の操作が終わるまで待つ。`until`があれば、切り上げて読んだ今と期限の長さである。
/// driverは登録表の区間の外で借りる。最初の借用は登録表を取るためである (docs/spec/scheduler.mdの「lockの順位」)。
///
/// # Safety
/// `TaskCx`の約束。`k`は継続で、呼ぶ側はその参照を1つ渡す。
unsafe fn park_io<M: eml_heap::Mode>(
    cx: &mut TaskCx<'_, M>,
    me: cells::CellRef,
    token: i64,
    until: Option<(u64, i64)>,
    k: Word,
) -> Result<Option<Runnable>, Aside> {
    // SAFETY: driverの借用と`Here`は`cells`の関数にだけ渡す (SM-7)。予算はエントリが先に使った
    let mut driver = unsafe { cx.core.own_driver() }?;
    // SAFETY: 上と同じ
    let here = unsafe { cx.core.here() };
    let shared = cx.core.shared();
    // SAFETY: C1: `ctx`はこのworkerのスレッドの`Ctx`で、`here`はこのworkerの核のもので、`me`は今のタスクのセルである。
    // C2: `k`は呼ぶ側の約束により継続の参照である。C3: 登録表はこのrunのものである。C4: driverはこのworkerの
    // 核がrunの時計から作ったものか、runに渡されて`NativeMachine::with_driver`の約束を受けたもので、ヒープとdriverの寿命は
    // runの手順が守る
    let run = unsafe {
        match until {
            None => cells::park_io(shared, &here, cx.ctx, driver.as_deref_mut(), token, me, k),
            Some((now, ms)) => cells::park_io_until(
                shared,
                &here,
                cx.ctx,
                driver.as_deref_mut(),
                now,
                ms,
                token,
                me,
                k,
            ),
        }
    }?;
    Ok(run)
}

#[cfg(all(test, not(miri)))]
mod tasks;

#[cfg(test)]
mod scripts;
