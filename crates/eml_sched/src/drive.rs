//! workerのループ。`eml_steps::plan::next`のただ1つのインタプリタで、`Exec::enter`を呼ぶただ1つのものである
//! (docs/spec/runtime.mdの「workerのループ」)。

use std::sync::Arc;

use eml_rt::{Control, Ctx, Mode, Word};
use eml_steps::Label;
use eml_steps::plan::{self, Facts, RootState, Seat, Step};

use crate::cells::{self, CellRef};
use crate::core::WorkerCore;
use crate::error::RunFault;
use crate::exec::{Exec, Halt};
use crate::fork;
use crate::idle::{self, Verdict};
use crate::job::{Done, Item, Root};
use crate::policy::{Point, Policy};
use crate::rank;
use crate::run::{Cause, JOB_TAG, NO_CELL, Phase, STOP_BITS};

/// ループが自分で持つ事実。書くのはループが行った手順だけである。ただし、メインのworkerの待ちからの起き上がりと、静か
/// でなかったそのparkは、`drive`の2回の呼び出しの間に`looked`を下ろす (`Loop::look_again`)。次の番が戻る前に自分の
/// driverを見るためである。
struct Pass {
    root: RootState,
    /// 根のスコープ。`main`が戻ったときに1回だけ読む。
    scope: Option<CellRef>,
    /// 今の通りで、まだ動かしていない項の数。受け箱の手順が書き、`Ready`が減らす。
    left: u64,
    /// 最後の受け箱の手順かループの始めの後に、それぞれの源を見たか。
    detached: bool,
    foreign: bool,
    looked: bool,
}

/// 手順の後にループがすること。
enum Flow {
    Next,
    Leave(Result<Left, Halt>),
}

/// ループが`Halt`なしに戻った理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Left {
    /// workerは終わった。止まりか、worker 0の根が終わった。
    Done,
    /// メインのworkerには準備のできたものがなく、`Park`へ行く。ループはその後、同じ状態から続く。
    Parked,
}

/// workerのループ。始めに1回だけ読んだものと、ループが持つ事実である。メインのworkerのループは`Park`へ戻り、同じ状態か
/// らまた続くので、事実は`drive`の1回の呼び出しより長く残る。
pub(crate) struct Loop {
    k: u32,
    control: Arc<Control>,
    home: u32,
    seat: Seat,
    pass: Pass,
}

impl Loop {
    /// 始めのときの、worker `this`のループ。
    ///
    /// # Safety
    /// `drive`と同じ。
    pub(crate) unsafe fn start<E: Exec>(this: *mut E) -> Loop {
        // workerは項の間をこのIDで過ごす。新しいヒープでは0で、貸した`Ctx`ではセッションの今のIDである
        // SAFETY: この関数の`# Safety`による。閉包は借用を残さない (SM-5)。
        let (k, control, home, main) = unsafe {
            E::with(this, |core, ctx| {
                (
                    core.index(),
                    core.control().clone(),
                    ctx.heap().worker(),
                    core.run().main_worker(),
                )
            })
        };
        // 根を動かすのはworker 0である。ほかのworkerでは根は初めから開いている。worker 1..N-1のループは止まりでだけ出
        // て、メインのworkerのループは準備のできたものがないときにも`Park`へ戻る
        let (seat, root) = match k {
            0 => (Seat::Worker0, RootState::Main),
            _ if main == Some(k) => (Seat::Main, RootState::Open),
            _ => (Seat::Peer, RootState::Open),
        };
        Loop {
            k,
            control,
            home,
            seat,
            pass: Pass {
                root,
                scope: None,
                left: 0,
                detached: false,
                foreign: false,
                looked: false,
            },
        }
    }

    /// 次の呼び出しのループに、自分のdriverをもう一度見させる。眠りを終えたメインのworkerは、まだ集めていない完了を
    /// 番の`Look`で集めるからである (docs/spec/runtime.mdの「メインのworkerの待ち」)。
    pub(crate) fn look_again(&mut self) {
        self.pass.looked = false;
    }
}

/// worker `this`のループを、戻るまで動かす。`enter`の`Halt`は記録して、変えずに返す。止める事実で出るループは、止まり
/// がまだ記録されていなければ、止めるビットのそれを記録する。メインのworkerのループは、準備のできたものがないときにも
/// `Left::Parked`で戻る。`state`は次の呼び出しのために事実を持つ。
///
/// # Safety
/// `this`はrunのcallbackが受け取ったポインタで、呼ぶのは`sequence::run`である。`Exec`の約束が成り立つ
/// (docs/spec/runtime.mdの「信頼の一覧」のSM-5)。`state`は、同じ`this`で`Loop::start`が作った。
pub(crate) unsafe fn drive<E: Exec>(this: *mut E, state: &mut Loop) -> Result<Left, Halt> {
    let Loop {
        k,
        ref control,
        home,
        seat,
        ref mut pass,
    } = *state;
    loop {
        // 手順と、それが記録する止まりは、止める語のこの1回の読みから決める
        let bits = control.worker_bits(k as usize);
        // SAFETY: この関数の`# Safety`による (SM-5)。
        let facts = unsafe {
            E::with(this, |core, _| Facts {
                seat,
                stop: bits & STOP_BITS != 0 || core.run().stopped(k),
                root: pass.root,
                inbox: core.inbox(bits),
                pass: pass.left,
                ready_empty: core.ready_len() == 0,
                own: core.own(),
                detached: pass.detached,
                foreign: pass.foreign,
                looked: pass.looked,
            })
        };
        // SAFETY: この関数の`# Safety`による。
        match unsafe { perform(this, (k, home, seat), bits, plan::next(facts), pass) } {
            Flow::Next => {}
            Flow::Leave(result) => return result,
        }
    }
}

/// ループの手順を1つ行う。
///
/// # Safety
/// `drive`と同じ。
unsafe fn perform<E: Exec>(
    this: *mut E,
    (k, home, seat): (u32, u32, Seat),
    bits: u32,
    step: Step,
    pass: &mut Pass,
) -> Flow {
    // SAFETY: `drive`の`# Safety`による。`at`は借用を残さない (SM-5)。
    unsafe { E::with(this, |core, _| core.at(Point::Kernel(Label::Loop(step)))) };
    // 取った仕事の、それがあった一覧での通し番号。`take_detached`が返すのはセルの仕事だけで、それには要らない
    let mut serial = None;
    let (item, current) = match step {
        Step::Stop => {
            // SAFETY: `drive`の`# Safety`による (SM-5)。
            unsafe { E::with(this, |core, _| core.run().record_bits(k, bits)) };
            return Flow::Leave(Ok(Left::Done));
        }
        Step::Return => {
            return Flow::Leave(Ok(match seat {
                Seat::Main => Left::Parked,
                Seat::Worker0 | Seat::Peer => Left::Done,
            }));
        }
        Step::Root(plan::Root::Main) => {
            // SAFETY: `drive`の`# Safety`による。
            let result = unsafe { run_item(this, k, home, Item::Root(Root::Main), NO_CELL, None) };
            // `main`が根のスコープを置かなかったrunは、`main`で終わる
            // SAFETY: `drive`の`# Safety`による (SM-5)。
            pass.scope = unsafe { E::with(this, |core, _| core.root()) };
            pass.root = match pass.scope {
                Some(_) => RootState::Open,
                None => RootState::None,
            };
            return leave_on_halt(result);
        }
        Step::Root(plan::Root::Result) => {
            pass.root = RootState::Done;
            (Item::Root(Root::Result), NO_CELL)
        }
        Step::Inbox => {
            // SAFETY: `drive`の`# Safety`による。`ctx`は`with`が貸したこのworkerの`Ctx`である (SM-5)。
            unsafe {
                E::with(this, |core, ctx| {
                    if let Err(fault) = core.take_inbox(ctx) {
                        core.run().record(k, Cause::Fault(fault));
                    }
                    pass.left = core.ready_len() as u64;
                })
            };
            pass.detached = false;
            pass.foreign = false;
            pass.looked = false;
            return Flow::Next;
        }
        Step::Ready => {
            pass.left -= 1;
            // SAFETY: `drive`の`# Safety`による (SM-5)。
            match unsafe { E::with(this, |core, _| core.take_ready()) } {
                Some(entry) => {
                    let current = entry.cell.encode() as u64;
                    (Item::Entry(entry), current)
                }
                None => {
                    // SAFETY: `drive`の`# Safety`による (SM-5)。
                    unsafe {
                        E::with(this, |core, _| {
                            core.run().record(
                                k,
                                Cause::Fault(RunFault::Internal("a ready pass outlives its queue")),
                            )
                        })
                    };
                    return Flow::Next;
                }
            }
        }
        Step::Detached => {
            pass.detached = true;
            // SAFETY: `drive`の`# Safety`による (SM-5)。
            let taken = unsafe {
                E::with(this, |core, _| {
                    let taken = idle::detached(core);
                    if taken.is_none() {
                        core.set_own(false);
                    }
                    taken
                })
            };
            match taken {
                Some(job) => (Item::Job(job), JOB_TAG | u64::from(k)),
                None => return Flow::Next,
            }
        }
        Step::Foreign => {
            pass.foreign = true;
            // SAFETY: `drive`の`# Safety`による (SM-5)。
            match unsafe { E::with(this, |core, _| idle::foreign(core)) } {
                Some((job, from, taken)) => {
                    serial = Some(taken);
                    (Item::Job(job), JOB_TAG | u64::from(from))
                }
                None => return Flow::Next,
            }
        }
        Step::Look => {
            pass.looked = true;
            // SAFETY: `drive`の`# Safety`による。`ctx`は`with`が貸したこのworkerの`Ctx`である (SM-5)。
            unsafe { E::with(this, |core, ctx| looked(core, ctx)) };
            return Flow::Next;
        }
        Step::Idle => {
            let scope = pass.scope;
            // SAFETY: `drive`の`# Safety`による (SM-5)。
            // `ctx`は`with`が貸したこのworkerの`Ctx`である。
            let verdict = unsafe { E::with(this, |core, ctx| idle::idle(core, ctx, scope)) };
            match verdict {
                Verdict::RootClosed => {
                    pass.root = RootState::Closed;
                    return Flow::Next;
                }
                Verdict::Again => return Flow::Next,
                Verdict::Took {
                    job,
                    from,
                    serial: taken,
                } => {
                    serial = Some(taken);
                    (Item::Job(job), JOB_TAG | u64::from(from))
                }
            }
        }
    };
    // SAFETY: `drive`の`# Safety`による。
    leave_on_halt(unsafe { run_item(this, k, home, item, current, serial) })
}

/// `Look`。自分のdriverをOSで1回見て、完了を集める。誤りは記録し、ループは次の手順でそれを読む。
///
/// # Safety
/// `ctx`は`with`が貸したこのworkerの`Ctx`である (SM-5)。
unsafe fn looked<M: Mode, P: Policy>(core: &mut WorkerCore<P>, ctx: &mut Ctx<M>) {
    // SAFETY: この関数の`# Safety`による。
    if let Err(fault) = unsafe { core.collect(ctx, true) } {
        let k = core.index();
        core.run().record(k, Cause::Fault(fault));
    }
}

fn leave_on_halt(result: Result<(), Halt>) -> Flow {
    match result {
        Ok(()) => Flow::Next,
        Err(halt) => Flow::Leave(Err(halt)),
    }
}

/// 項を開き、`enter`で動かし、閉じる。`enter`の`Halt`は、どちらの変種でも`Cause::Halt`として記録して返す。
/// `Halt::Stopped`の後はworkerのIDに戻るだけで、`Halt::Panicked`の後は`Ctx`に触れない。`current`は項のフックの値
/// である。`serial`は取った仕事の通し番号で、閉じるために`enter`をまたいで持つ。
///
/// # Safety
/// `drive`と同じ。
unsafe fn run_item<E: Exec>(
    this: *mut E,
    k: u32,
    home: u32,
    item: Item,
    current: u64,
    serial: Option<u64>,
) -> Result<(), Halt> {
    let (id, done) = match &item {
        Item::Root(_) => (home, None),
        Item::Entry(entry) => (entry.worker, None),
        Item::Job(job) => (job.id, Some(job.done)),
    };
    // SAFETY: `drive`の`# Safety`による。`ctx`は`with`が貸したこのworkerの`Ctx`である (SM-5)。
    unsafe {
        E::with(this, |core, ctx| {
            core.opened_item();
            open(core, ctx, id, current)
        })
    };
    // SAFETY: `drive`の`# Safety`による。呼び出しをまたいで、`this`から導いたものは持たない (SM-5)。
    let result = unsafe { E::enter(this, item) };
    match result {
        Ok(()) => {
            let close_item = |core: &mut WorkerCore<E::P>, ctx: &mut Ctx<E::M>| {
                close(core, ctx, home);
                // 項を閉じるときまだ自分の一覧にあるjoinの仕事は、項がjoinしなかったforkである。それでも終わりは渡す
                // (docs/spec/runtime.mdの「`par`のforkとjoin」)。
                if fork::unjoined(core) {
                    core.run().record(
                        k,
                        Cause::Fault(RunFault::Internal(
                            "an item returns with a fork it did not join",
                        )),
                    );
                }
                // SAFETY: SM-5による。`ctx`は`with`が貸したもので、`Done::Join`の項の終わりはその上で`Heap::share`の
                // `# Safety`を満たす。
                let delivered = unsafe { deliver(core, ctx, done.map(|done| (done, id, serial))) };
                if let Err(fault) = delivered {
                    core.run().record(k, Cause::Fault(fault));
                }
            };
            // SAFETY: `drive`の`# Safety`による。`ctx`は`with`が貸したこのworkerの`Ctx`である (SM-5)。
            unsafe { E::with(this, close_item) }
        }
        Err(halt) => {
            // SAFETY: `drive`の`# Safety`による (SM-5)。`Halt::Panicked`の後は核にだけ触れる。`Halt::Stopped`の後は
            // ヒープが操作の間にあるので (SM-5)、`Ctx`の不変条件が成り立つ。入れる語は即値である。`evv`が`()`なら、
            // 切り替えた文脈が求めるのはyieldの語だけで、それは不変条件がもう満たしており、どれもworkerを読まない。
            // 戻る語は止まった項の`evv`で、放さない。タスクのIDの節をworkerのIDの下で放すと検査モードでは
            // `WrongOwner`になり、止まったrunのヒープは回復が取り替えるか落とすからである
            // (docs/spec/vm.mdの「`par` の fork と join」と同じ)。
            unsafe {
                E::with(this, |core, ctx| {
                    core.signs().set_current(k, NO_CELL);
                    core.run().record(k, Cause::Halt);
                    if halt == Halt::Stopped {
                        let _abandoned = ctx.switch_task(Word::UNIT, home, 0);
                    }
                })
            };
        }
    }
    result
}

/// 項を閉じた後、workerのIDの下で`reclaim_if_due`の後に、仕事の終わりを`Done`の言う所へ渡す (`Done::Cell`では
/// `cells::finish_job`が仕事のセルに置き、起きるタスクは準備のできた列に入る)。終わりを置くのは仕事の項だけである
/// (docs/spec/runtime.mdの「仕事の一覧」)。
/// `Done::Join`の終わりには仕事のIDへの印を付け、仕事の通し番号とともに親のworkerに送る (docs/spec/runtime.mdの「`par`
/// のforkとjoin」)。
///
/// # Safety
/// `ctx`は`with`が貸したこのworkerの`Ctx`である (SM-5)。`job`は閉じた項の`Done`と、その仕事のIDと通し番号である。
/// `Done::Join`の仕事の終わりは、SM-5により`fork::send_back`の`# Safety`が求めることを満たす。
unsafe fn deliver<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    job: Option<(Done, u32, Option<u64>)>,
) -> Result<(), RunFault> {
    let end = core.take_end();
    let (cell, end) = match (job, end) {
        (None, None) => return Ok(()),
        (None, Some(_)) => {
            return Err(RunFault::Internal(
                "an item that is not a job leaves an end",
            ));
        }
        (Some(_), None) => return Err(RunFault::Internal("a job item returns without its end")),
        (Some((Done::Join { worker }, id, serial)), Some(end)) => {
            let Some(serial) = serial else {
                return Err(RunFault::Internal(
                    "a join job reaches the loop without its serial",
                ));
            };
            // SAFETY: この関数の`# Safety`による。`end`は項が`WorkerCore::set_end`で置いた語で、`sequence::run`の
            // `# Safety`により、SM-5が述べるとおり`ctx`の上で`Heap::share`の`# Safety`を満たし、呼ぶ側はその1つの参照
            // を持つ (SM-5、SM-7)。
            return unsafe { fork::send_back(core, ctx, (end, id), (worker, serial)) };
        }
        (Some((Done::Cell(cell), _, _)), Some(end)) => (cell, end),
    };
    let mut out = Vec::new();
    rank::cells(|| {
        // SAFETY: `Here`は`cells`の関数にだけ渡る (SM-7)。`finish_job`は、エンジンが`WorkerCore::set_end`で置いた語
        // `end`を、`sequence::run`の`# Safety`によるC2とC3の下で置く。
        let here = unsafe { core.here() };
        cells::finish_job(core.shared(), &here, cell, end, &mut out)
    })?;
    for run in out {
        core.schedule(run);
    }
    Ok(())
}

/// 項の始め。項は空の`evv`で、yieldの途中でなく、置いた失敗なしに始まる。これはどのビルドでも確かめる。速いモードの
/// `switch_task`は、切り替えた後の文脈で`Ctx`の持つ語を新しいIDが持つことを求め、空の`evv`とyieldの途中でないことが
/// それを満たすからである。
fn open<M: Mode, P: Policy>(core: &WorkerCore<P>, ctx: &mut Ctx<M>, id: u32, current: u64) {
    assert!(
        ctx.evv_word() == Word::UNIT,
        "an item opens with a non-empty evidence vector"
    );
    assert_eq!(ctx.yielding(), 0, "an item opens with a yield in flight");
    assert!(
        ctx.take_fault().is_none(),
        "an item opens with a parked fault"
    );
    let k = core.index();
    core.signs().set_current(k, current);
    core.signs().set_phase(k, Phase::Run);
    // SAFETY: `ctx`はこのworkerのスレッドの`Ctx`で、`with`が貸したものである (SM-5)。入れるのは即値で、確かめたとおり
    // 戻る`evv`は即値の`()`、yieldの状態の語は`()`なので、`switch_task`の`# Safety`が成り立つ。
    let _unit = unsafe { ctx.switch_task(Word::UNIT, id, 0) };
}

/// 項の終わり。workerのIDに戻り、ほかのスレッドから受けた解放を取り込む。戻る前の確かめは`open`と同じ理由による。
fn close<M: Mode, P: Policy>(core: &WorkerCore<P>, ctx: &mut Ctx<M>, home: u32) {
    assert!(
        ctx.evv_word() == Word::UNIT,
        "an item closes with a non-empty evidence vector"
    );
    assert_eq!(ctx.yielding(), 0, "an item closes with a yield in flight");
    core.signs().set_current(core.index(), NO_CELL);
    // SAFETY: `open`と同じ。`with`が貸した`Ctx`で (SM-5)、即値の`evv`を即値に替え、yieldの途中ではない。
    let _unit = unsafe { ctx.switch_task(Word::UNIT, home, 0) };
    ctx.reclaim_if_due();
}
