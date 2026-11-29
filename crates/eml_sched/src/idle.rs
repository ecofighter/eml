//! 空きのworkerのインタプリタ。`eml_steps::idle`を行い、worker 0の眠りとして`eml_steps::verdict`を行う (docs/spec/runti
//! me.mdの「眠りと起こし」「判定」)。

use eml_rt::{Ctx, Mode};
use eml_steps::Label;
use eml_steps::idle::{self, At as IdleAt, Effect as IdleEffect, Pc as IdlePc, Seen as IdleSeen};
use eml_steps::verdict::{self, At, Effect, Pc, RootFact, Seen};

use crate::cells::CellRef;
use crate::core::WorkerCore;
use crate::error::RunFault;
use crate::job::{Done, Job};
use crate::policy::{Point, Policy};
use crate::rank;
use crate::run::{Cause, Phase, Run};

/// 空きの終わり。
pub(crate) enum Verdict {
    /// 根のスコープが閉じた。
    RootClosed,
    /// ループに戻る。止まりを記録したなら、ループはそれを次の手順で読む。
    Again,
    /// 走査がworker `from`の一覧から`job`を取った。ループは次にそれを動かす。
    /// `serial`は、その一覧での仕事の通し番号である。
    Took { job: Job, from: u32, serial: u64 },
}

/// worker 0の判定の終わり方。
enum Ended {
    /// 判定は空きの手順に戻り、空きの手順は眠りを終える。起こしを渡すのは、`PassOn`がworker 0を眠りの集合から取り出した
    /// ときだけである。
    Restart,
    RootClosed,
    /// workerは次の手順でループを出る。判定が止まりを記録したか、止まりを読んだ。
    Leave,
}

/// メインのworkerのparkがどこで止まったか。
pub(crate) enum Rested {
    /// `Park`の区間が静かでなかったか、誤りを記録した。メインのworkerはループに戻る。
    Awake,
    /// メインのworkerは眠った形にあり、カーネルは`Sleep`を求めた。これは`Park`の待ちである。待ちの後、`main_woke`がそこ
    /// からカーネルを続ける。
    Asleep(Sleeping),
}

/// 空きの手順が、メインのworkerの`Sleep`のどこで待つか。
#[derive(Clone, Copy)]
pub(crate) struct Sleeping(IdlePc);

fn nothing() -> IdleSeen {
    IdleSeen {
        probe: false,
        popped: false,
        took: false,
        quiet: false,
        zero: false,
        other: false,
        present: false,
    }
}

/// worker `core`の空きの手順を、ループに戻るまで動かす。worker 0は眠りとして、根のスコープ`scope`の上で判定を動かす。ど
/// の効果も、行う前に方針に知らせる。driverで待つworkerは、待ちが戻った後、カーネルの次の効果の前に`ctx`の上で集める。
///
/// # Safety
/// `ctx`はこのworkerのスレッドの`Ctx`で、`Exec::with`が貸したものである (docs/spec/runtime.mdの「信頼の一覧」の
/// SM-5)。
pub(crate) unsafe fn idle<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    scope: Option<CellRef>,
) -> Verdict {
    let k = core.index();
    let run = core.run().clone();
    // workerは眠れるようになる前に、自分がbinを満たしたhostを起こす。空きの手順の`Scan`が取った仕事の後には`Look`も
    // `Inbox`も来ないからである (docs/spec/runtime.mdの「I/Oの受け持ち」)
    run.ring_hosts(k);
    core.signs().set_phase(k, Phase::Idle);
    let mut pc = IdlePc {
        at: IdleAt::Idle,
        worker_0: k == 0,
    };
    let mut seen = nothing();
    let mut target = None;
    let mut taken = None;
    let mut closed = false;
    let end = loop {
        let (next, effect) = idle::step(pc, seen);
        core.at(Point::Kernel(Label::Idle(effect)));
        seen = nothing();
        match effect {
            IdleEffect::IncSleepers => run.raise_sleepers(),
            IdleEffect::DecSleepers => run.lower_sleepers(),
            IdleEffect::IncSearching => run.raise_searching(),
            IdleEffect::DecSearching => run.lower_searching(),
            IdleEffect::Enlist => {
                run.sleepers_set().enlist(k);
            }
            IdleEffect::Delist => seen.present = run.sleepers_set().delist(k),
            IdleEffect::PassOn => {
                target = run.sleepers_set().pop();
                seen.popped = target.is_some();
            }
            IdleEffect::Wake => {
                if let Some(t) = target.take() {
                    run.wake(t);
                }
            }
            IdleEffect::Scan => {
                taken = scan(core, &run);
                seen.took = taken.is_some();
            }
            IdleEffect::Park => {
                let parked = run.park(k);
                seen.quiet = parked.quiet;
                seen.zero = parked.zero;
                seen.other = parked.other;
                if !parked.quiet {
                    // SAFETY: この関数の`# Safety`による。
                    seen.other |= unsafe { collect_woken(core, ctx) };
                }
            }
            IdleEffect::WakeZero => run.wake_zero(),
            IdleEffect::Sleep if k == 0 => {
                let Some(scope) = scope else {
                    run.record(
                        k,
                        Cause::Fault(RunFault::Internal("the loop is idle without a root scope")),
                    );
                    // カーネルの`Delist`と`DecSleepers`はわざと飛ばす。ここで止まりを記録したか読んだので、
                    // ループは次の手順で出て、`Run::leave`が眠った形を終える
                    break Verdict::Again;
                };
                // SAFETY: この関数の`# Safety`による。
                match unsafe { judge(core, ctx, &run, scope) } {
                    Ended::Restart => {
                        // SAFETY: この関数の`# Safety`による。
                        unsafe { collect_woken(core, ctx) };
                        seen.other = true;
                    }
                    Ended::RootClosed => {
                        closed = true;
                        seen.other = true;
                    }
                    // 根のスコープのない所と同じく、カーネルの`Delist`と`DecSleepers`はわざと飛ばす
                    Ended::Leave => break Verdict::Again,
                }
            }
            // SAFETY: この関数の`# Safety`による。
            IdleEffect::Sleep => seen.other = unsafe { sleep(core, ctx, &run) },
            IdleEffect::Work => {
                break match (taken.take(), closed) {
                    (Some((job, from, serial)), _) => Verdict::Took { job, from, serial },
                    (None, true) => Verdict::RootClosed,
                    (None, false) => Verdict::Again,
                };
            }
            // `Publish`から入るのは出す側だけである
            IdleEffect::Push | IdleEffect::Probe => {
                run.record(
                    k,
                    Cause::Fault(RunFault::Internal(
                        "the idle kernel asked for a publish outside one",
                    )),
                );
                // 根のスコープのない所と同じく、カーネルの`Delist`と`DecSleepers`はわざと飛ばす
                break Verdict::Again;
            }
        }
        pc = next;
    };
    core.signs().set_phase(k, Phase::Run);
    end
}

/// メインのworkerのpark。カーネルの入口`MainPark`から`Sleep`までで、`Park`の区間と、それが`running`を0にしたときの
/// worker 0の起こしである。どの効果も、行う前に方針に知らせる。待ちそのものは呼び出し側が行う。`Park`の中からメインの
/// workerのループをまた動かすからである (docs/spec/runtime.mdの「メインのworkerの待ち」)。
pub(crate) fn main_park<P: Policy>(core: &mut WorkerCore<P>) -> Rested {
    let k = core.index();
    let run = core.run().clone();
    core.signs().set_phase(k, Phase::Idle);
    let mut pc = IdlePc {
        at: IdleAt::MainPark,
        worker_0: false,
    };
    let mut seen = nothing();
    let rested = loop {
        let (next, effect) = idle::step(pc, seen);
        core.at(Point::Kernel(Label::Idle(effect)));
        seen = nothing();
        match effect {
            IdleEffect::Park => {
                let parked = run.park(k);
                seen.quiet = parked.quiet;
                seen.zero = parked.zero;
                seen.other = parked.other;
            }
            IdleEffect::WakeZero => run.wake_zero(),
            IdleEffect::Sleep => break Rested::Asleep(Sleeping(next)),
            IdleEffect::Work => break Rested::Awake,
            _ => {
                run.record(
                    k,
                    Cause::Fault(RunFault::Internal(
                        "the idle kernel asked the main worker for another effect",
                    )),
                );
                break Rested::Awake;
            }
        }
        pc = next;
    };
    core.signs().set_phase(k, Phase::Run);
    rested
}

/// 待ちの後の、メインのworkerのparkの残り。`sleeping`から続くカーネルの`Work`で、先に方針に知らせる。
pub(crate) fn main_woke<P: Policy>(core: &mut WorkerCore<P>, sleeping: Sleeping) {
    let (_, effect) = idle::step(sleeping.0, nothing());
    core.at(Point::Kernel(Label::Idle(effect)));
    if effect != IdleEffect::Work {
        core.run().record(
            core.index(),
            Cause::Fault(RunFault::Internal(
                "the idle kernel asked the main worker for another effect",
            )),
        );
    }
}

/// worker `core`が、項の中から`job`を出す。自分の欄の1つの区間が仕事を積んで`listed`を上げ、次に出す側の`Probe`が、眠っ
/// たworkerがいて探すworkerがいなければ起こしを渡す。仕事の通し番号を返す (docs/spec/runtime.mdの「仕事の一覧」)。
pub(crate) fn publish<P: Policy>(core: &mut WorkerCore<P>, job: Job) -> Result<u64, RunFault> {
    let k = core.index();
    let run = core.run().clone();
    let mut pc = IdlePc {
        at: IdleAt::Publish,
        worker_0: k == 0,
    };
    let mut job = Some(job);
    let mut seen = nothing();
    let mut serial = None;
    let mut target = None;
    loop {
        let (next, effect) = idle::step(pc, seen);
        core.at(Point::Kernel(Label::Idle(effect)));
        seen = nothing();
        match effect {
            IdleEffect::Push => {
                let job = job.take().expect("a publish pushes once");
                serial = match job.done {
                    Done::Join { .. } => run.list(k, |open| open.push_join(job)),
                    Done::Cell(_) => {
                        core.set_own(true);
                        run.list(k, |open| open.push_cell(job))
                    }
                };
            }
            IdleEffect::Probe => seen.probe = run.probe(),
            IdleEffect::PassOn => {
                target = run.sleepers_set().pop();
                seen.popped = target.is_some();
            }
            IdleEffect::Wake => {
                if let Some(t) = target.take() {
                    run.wake(t);
                }
            }
            IdleEffect::Work => break,
            _ => {
                return Err(RunFault::Internal(
                    "the idle kernel asked a publisher for another effect",
                ));
            }
        }
        pc = next;
    }
    serial.ok_or(RunFault::Internal("an open list ran out of serials"))
}

/// ループの`Detached`。workerの自分の一覧の最も古いセルの仕事を、その欄の1つの区間で取る。
pub(crate) fn detached<P: Policy>(core: &mut WorkerCore<P>) -> Option<Job> {
    let k = core.index();
    core.run().list(k, |open| open.take_detached())
}

/// ループの`Foreign`。空きの手順の`Scan`と同じく、仕事のある最初のほかのworkerの一覧の最も古い仕事を取る。
pub(crate) fn foreign<P: Policy>(core: &mut WorkerCore<P>) -> Option<(Job, u32, u64)> {
    let run = core.run().clone();
    scan(core, &run)
}

/// 次の始めの欄から、ほかのすべてのworkerの一覧をそれぞれその欄の1つの区間で1回ずつ訪れ、仕事のある最初の一覧の最も古い
/// 仕事を取る。取ったものは`claims`に数える。
/// 仕事は、それを持っていた一覧のworkerと、そこでの通し番号とともに返る。
fn scan<P: Policy>(core: &mut WorkerCore<P>, run: &Run) -> Option<(Job, u32, u64)> {
    for from in core.victims() {
        if let Some((serial, job)) = run.list(from, |open| open.take_oldest()) {
            run.claimed();
            return Some((job, from, serial));
        }
    }
    None
}

/// `woken`を下ろした区間の後の集め。ただの起こしが運ぶのは`woken`だけである。driverは次の`wait`、`completions`、
/// `quiesce`とdropのときにもbinのハンドルを閉じるので、driverの中で待ち続けるhostはそこで閉じる。この集めは、
/// driverの外で眠るhost (判定の条件変数の`Wait`にいるworker 0) のためにそれを閉じる。
/// `woken`を下ろした者は、また眠れるようになる前に集める。workerはそこで`running`に数えられている。集めた後で
/// 準備のできた列が空でないか、ループの受け箱の事実が立つか、集めることが失敗して記録したかを返す
/// (docs/spec/runtime.mdの「I/Oの受け持ち」)。
///
/// # Safety
/// `idle`と同じ。
unsafe fn collect_woken<M: Mode, P: Policy>(core: &mut WorkerCore<P>, ctx: &mut Ctx<M>) -> bool {
    let k = core.index();
    // SAFETY: この関数の`# Safety`による。
    if let Err(fault) = unsafe { core.collect(ctx, false) } {
        core.run().record(k, Cause::Fault(fault));
        return true;
    }
    let bits = core.control().worker_bits(k as usize);
    core.ready_len() != 0 || core.inbox(bits)
}

/// worker 0のほかのworkerの`Sleep`。自分のdriverを持つworker (本物の時計) はそのdriverで、ほかは欄の条件変数で、眠った
/// 形が終わるまで待つ。driverの待ちが戻ったら、欄の区間で形を終え、カーネルの次の効果の前に集める。受け箱に知らせが
/// あるか、止まりがあるか、待ちが自分で戻ったか、集めた後で準備のできた列が空でないかループの受け箱の事実が立つかを
/// 返す (docs/spec/runtime.mdの「眠りと起こし」)。
///
/// # Safety
/// `idle`と同じ。
unsafe fn sleep<M: Mode, P: Policy>(core: &mut WorkerCore<P>, ctx: &mut Ctx<M>, run: &Run) -> bool {
    let k = core.index();
    // 期限なしで待ち、保留がなくても戻らない。起こしはdriverのwakerを鳴らす
    let Some(waited) = core.wait_in_driver(Some(u64::MAX)) else {
        return run.sleep(k);
    };
    let other = run.woke(k);
    if let Err(fault) = waited {
        run.record(k, Cause::Fault(fault));
        return true;
    }
    // ほかのworkerのただの起こしで戻った待ちでも、集めた完了がタスクを積んだか、項を開いたmailの借りができていれば、
    // ループにすることがある。`Park`はどちらも読まないので、ここで答えないとworkerはまた眠る
    // SAFETY: この関数の`# Safety`による。
    let collected = unsafe { collect_woken(core, ctx) };
    other || collected
}

/// 根のスコープ`scope`の上で、worker 0の判定を終わりまで動かす。
///
/// # Safety
/// `idle`と同じ。
unsafe fn judge<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    run: &Run,
    scope: CellRef,
) -> Ended {
    let mut pc = Pc {
        at: At::Start,
        virtual_clock: run.virtual_clock(),
        stalled: false,
    };
    let mut seen = quiet();
    // 最後の`Registry`が期限を読んだか。期限まで待つのはまだ書いていない
    let mut timer = false;
    loop {
        let (next, effect) = verdict::step(pc, seen);
        core.at(Point::Kernel(Label::Verdict(effect)));
        let read = match effect {
            // SAFETY: この関数の`# Safety`による。
            Effect::WaitUntil | Effect::Advance if !timer => unsafe {
                wait_driver(core, ctx, run, effect)
            },
            _ => perform(core, run, scope, effect),
        };
        if let (Effect::Registry, Ok(read)) = (effect, &read) {
            timer = read.timer;
        }
        match read {
            Ok(read) => {
                pc = next;
                seen = read;
            }
            Err(ended) => return ended,
        }
    }
}

/// 期限のない判定の、driverの待ち。`WaitUntil`は、worker 0がdriverを持てばそれで、持たなければ欄の条件変数で待つ。
/// `Advance`はdriverで期限なしに待つ。driverが`Ok(false)`で答えたら、眠った形はそのままで`stalled`を返す。ただし
/// それを返すのは、worker 0のdriverがrunのすべての操作を持つとき (本物の時計ではworker 0がrunのただ1つの欄のとき)
/// だけで、そうでないrunのworker 0は、保留がなくても戻らない期限なしの待ち (`u64::MAX`) で待つ。driverの待ちが
/// 戻ったら、欄の区間で眠った形を終え、次の効果の前に集める (docs/spec/runtime.mdの「判定」)。
///
/// # Safety
/// `idle`と同じ。
unsafe fn wait_driver<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    run: &Run,
    effect: Effect,
) -> Result<Seen, Ended> {
    let k = core.index();
    let alone = !run.hosts_apart();
    let deadline = match (effect, alone) {
        (Effect::Advance, _) | (_, true) => None,
        _ => Some(u64::MAX),
    };
    let waited = core.wait_in_driver(deadline);
    let fail = |fault: RunFault| {
        run.record(k, Cause::Fault(fault));
        Err(Ended::Leave)
    };
    match waited {
        None if effect == Effect::WaitUntil => {
            run.wait(k);
            Ok(quiet())
        }
        None => fail(RunFault::Internal(
            "the verdict advances a clock without a driver",
        )),
        Some(Err(fault)) => fail(fault),
        Some(Ok(false)) => Ok(Seen {
            stalled: alone,
            ..quiet()
        }),
        Some(Ok(true)) => {
            run.woke(k);
            // SAFETY: この関数の`# Safety`による。
            match unsafe { core.collect(ctx, false) } {
                Ok(()) => Ok(quiet()),
                Err(fault) => fail(fault),
            }
        }
    }
}

/// 何も読んでいない事実。判定の最初の効果は何も読まない。
fn quiet() -> Seen {
    Seen {
        others_running: false,
        listed: false,
        timer: false,
        ops: false,
        signal_waiters: false,
        root: RootFact::Open,
        inbox: false,
        woken: false,
        mail: false,
        notice: false,
        stop: false,
        holds: false,
        owed: false,
        stalled: false,
    }
}

/// 判定の効果を1つ行い、そこで読んだものか、判定の終わり方を返す。
fn perform<P: Policy>(
    core: &WorkerCore<P>,
    run: &Run,
    scope: CellRef,
    effect: Effect,
) -> Result<Seen, Ended> {
    let k = core.index();
    let read = quiet();
    match effect {
        Effect::Count => Ok(Seen {
            others_running: run.running(),
            ..read
        }),
        Effect::Lists => Ok(Seen {
            listed: run.any_listed(),
            ..read
        }),
        Effect::Registry => {
            let mut registry = rank::registry(core.shared());
            let root = match registry.closed(scope) {
                Ok(true) => RootFact::Closed,
                Ok(false) => RootFact::Open,
                Err(fault) => {
                    drop(registry);
                    run.record(k, Cause::Fault(fault.into()));
                    return Err(Ended::Leave);
                }
            };
            Ok(Seen {
                timer: registry.deadlines().next().is_some(),
                ops: registry.in_flight_all() > 0,
                signal_waiters: registry.relay && registry.signal_bits() != 0,
                root,
                ..read
            })
        }
        Effect::Own => {
            let own = run.own();
            Ok(Seen {
                inbox: own.inbox,
                woken: own.woken,
                others_running: own.others_running,
                mail: own.mail,
                notice: own.notice,
                stop: own.stop,
                owed: own.owed,
                holds: own.holds,
                ..read
            })
        }
        Effect::Wait => {
            run.wait(k);
            Ok(read)
        }
        Effect::Restart => {
            run.wake_self(k);
            Err(Ended::Restart)
        }
        Effect::RootClosed => {
            run.wake_self(k);
            Err(Ended::RootClosed)
        }
        Effect::Deadlock => {
            run.record(k, Cause::Fault(RunFault::Deadlock));
            Err(Ended::Leave)
        }
        Effect::Stop => Err(Ended::Leave),
        // 期限まで待つdriverの待ちはまだ書いていない
        Effect::WaitUntil | Effect::Advance => {
            run.record(
                k,
                Cause::Fault(RunFault::Internal(
                    "the verdict asked for a wait this scheduler does not have yet",
                )),
            );
            Err(Ended::Leave)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eml_rt::{Control, Limits, Word};
    use eml_steps::verdict::{Effect, Seen};

    use super::perform;
    use crate::cells::CellRef;
    use crate::core::WorkerCore;
    use crate::driver::Clock;
    use crate::job::{Done, Job, Marked};
    use crate::policy::InOrder;
    use crate::run::{Run, Signs};

    /// 判定の`Lists`は、ほかのworkerの一覧に載った仕事を読み、仕事が取られた後は何も読まない。このスケジューラのrunで
    /// は、ほかのworkerが動いていないのに仕事が載っている形はまだ起きないので、この単体テストがその読みを固定する
    /// (docs/spec/runtime.mdの「判定」)。
    #[test]
    fn the_verdict_reads_a_listed_job() {
        let control = Arc::new(Control::new(Limits::default()));
        let run = Arc::new(Run::new(control.clone(), 2, Clock::Real.start()));
        let core = WorkerCore::new(0, InOrder, control, run.clone(), Arc::new(Signs::new(2)));
        let scope = CellRef::decode(0);
        let lists = || match perform(&core, &run, scope, Effect::Lists) {
            Ok(Seen { listed, .. }) => listed,
            Err(_) => panic!("`Lists` ends the verdict"),
        };
        let job = Job {
            // SAFETY: 即値は`share`なしにworkerの間を渡り、参照を持たないので、この`Marked`はSM-6が守るものを何も持たな
            // い。これはテストのコードで、保証の外である (docs/spec/lir.mdの「エンジンの約束」)。
            g: unsafe { Marked::shared(Word::UNIT) },
            id: 1,
            site: 0,
            done: Done::Cell(scope),
        };
        assert!(!lists());
        assert!(run.list(1, |open| open.push_cell(job)).is_some());
        assert!(lists());
        assert!(run.list(1, |open| open.take_oldest()).is_some());
        assert!(!lists());
    }
}
