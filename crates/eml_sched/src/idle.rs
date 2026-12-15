//! 空きのworkerのインタプリタ。`eml_steps::idle`を行い、worker 0の眠りとして`eml_steps::verdict`を行う (docs/spec/sched
//! uler.mdの「眠りと起こし」「判定」)。

use eml_heap::{Ctx, Mode};
use eml_steps::Label;
use eml_steps::hand::Offer;
use eml_steps::idle::{self, At as IdleAt, Effect as IdleEffect};
use eml_steps::verdict::{self, Effect, Registered, RootFact};

use crate::cells::CellRef;
use crate::core::WorkerCore;
use crate::error::RunFault;
use crate::job::Job;
use crate::policy::{Point, Policy, ShellPoint};
use crate::rank;
use crate::run::{Cause, Parked, Phase, Run, Visited, linger};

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
    /// ときだけである。カーネルが答えた空きの手順の次の効果を持つ。
    Restart(IdleEffect),
    RootClosed(IdleEffect),
    /// 判定は止まり (`Stop`か、記録した`Deadlock`) で終わった。眠った形は`Slot::end`が終え、空きの残りの手順が`Work`まで
    /// 進み、ループは次の手順で止まりを読んで出る。カーネルが答えた空きの手順の次の効果を持つ。
    Stop(IdleEffect),
    /// 判定は誤りを記録し、続けるための事実を持たない。workerはその位置で止まり、ループは次の手順で出る。その位置は
    /// `Work`でないので`leave`は`Left`と答えず、最初に記録した止まりが勝つ (docs/spec/scheduler.mdの「眠りと起こし」)。
    Leave,
}

/// メインのworkerのparkがどこで止まったか。
pub(crate) enum Rested {
    /// `Park`の区間が静かでなかったか、誤りを記録した。メインのworkerはループに戻る。
    Awake,
    /// メインのworkerは眠った形にあり、カーネルは`Sleep`を求めた。これは`Park`の待ちである。待ちの後、`main_woke`が
    /// カーネルの答えから続ける。
    Asleep,
}

/// worker `core`の空きの手順を、ループに戻るまで動かす。worker 0は眠りとして、根のスコープ`scope`の上で判定を動かす。ど
/// の効果も、行う前に方針に知らせる。効果はカーネルが前の呼び出しで答えたもので、最初の効果は、`took`なら入口`Search`
/// の、そうでなければ入口`Idle`のものである。driverで待つworkerは、待ちが戻った後、カーネルの次の効果の前に`ctx`の上で
/// 集める。
///
/// # Safety
/// `ctx`はこのworkerのスレッドの`Ctx`で、`Exec::with`が貸したものである (docs/spec/scheduler.mdの「信頼の一覧」の
/// SM-5)。
pub(crate) unsafe fn idle<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    scope: Option<CellRef>,
    took: bool,
) -> Verdict {
    let k = core.index();
    let run = core.run().clone();
    // workerは眠れるようになる前に、自分がbinを満たしたhostを起こす。空きの手順の`Scan`が取った仕事の後には`Look`も
    // `Inbox`も来ないからである (docs/spec/scheduler.mdの「I/Oの受け持ち」)
    run.ring_hosts(k);
    if let Err(fault) = core.ready_for_deadline() {
        run.record(k, Cause::Fault(fault));
        return Verdict::Again;
    }
    // 空きの手順には`Roam`から入る (docs/spec/scheduler.mdの「`par`のforkとjoin」)。断られたworkerは`Run`のphaseの
    // ままループに戻る
    if let Err(fault) = run.roam(k) {
        run.record(k, Cause::Fault(fault));
        return Verdict::Again;
    }
    core.signs().set_phase(k, Phase::Idle);
    // ほかのworkerから取った仕事を終えたworkerは、眠る側でなく探す側として入り、その最初の走査の前に1回だけ居残る (
    // docs/spec/scheduler.mdの「眠りと起こし」)
    let entry = if took { IdleAt::Search } else { IdleAt::Idle };
    let mut effect = idle::first(entry, k == 0, run.virtual_clock());
    let mut lingers = took;
    // `Delist`が読む`other`: `Park`か眠りの出口の答えと、その後の集めが見つけたものの論理和
    // (docs/spec/scheduler.mdの「眠りと起こし」)
    let mut other = false;
    let mut target = None;
    let mut taken = None;
    let mut closed = false;
    // カーネルが誤用として断った効果は内部の誤りで、workerはその位置で止まってループに戻る。ループは記録した止まりを
    // 次の手順で読む
    macro_rules! kernel {
        ($done:expr) => {
            match $done {
                Ok(read) => read,
                Err(fault) => {
                    run.record(k, Cause::Fault(fault));
                    break Verdict::Again;
                }
            }
        };
    }
    let end = loop {
        core.at(Point::Kernel(Label::Idle(effect)));
        effect = match effect {
            IdleEffect::IncSleepers => kernel!(run.raise_sleepers(k)),
            IdleEffect::DecSleepers => kernel!(run.lower_sleepers(k)),
            IdleEffect::IncSearching => {
                let next = kernel!(run.raise_searching(k));
                if std::mem::take(&mut lingers) {
                    core.at(Point::Shell(ShellPoint::Linger));
                    linger(|| run.work_shown(k));
                }
                next
            }
            IdleEffect::DecSearching => kernel!(run.lower_searching(k)),
            IdleEffect::Enlist => kernel!(run.enlist(k)),
            IdleEffect::Delist => kernel!(run.delist(k, std::mem::take(&mut other))),
            IdleEffect::PassOn => {
                let (next, popped) = kernel!(run.pass_on(k));
                target = popped;
                next
            }
            IdleEffect::Wake => {
                let woke = match target.take() {
                    Some(t) => run.carry_wake(k, t),
                    None => Err(RunFault::Internal("a worker wakes nobody it took out")),
                };
                kernel!(woke)
            }
            IdleEffect::Scan => {
                let (took, next) = kernel!(scan(core, &run));
                taken = took;
                next
            }
            IdleEffect::Park => match kernel!(run.park(k)) {
                Parked::Awake { other: read, next } => {
                    // SAFETY: この関数の`# Safety`による。
                    other = read | unsafe { collect_woken(core, ctx) };
                    next
                }
                Parked::Slept { next } | Parked::Zero { next } => {
                    other = false;
                    next
                }
            },
            IdleEffect::WakeZero => kernel!(run.wake_zero(k)),
            IdleEffect::Sleep if k == 0 => {
                let Some(scope) = scope else {
                    run.record(
                        k,
                        Cause::Fault(RunFault::Internal("the loop is idle without a root scope")),
                    );
                    // 続けるための事実がないので、workerはこの位置で止まり、カーネルの残りの効果は行わない。ループは
                    // 次の手順で出て、その`leave`は`Left`と答えず、最初に記録した止まりが勝つ。出す側は止まったworker 0を
                    // まだ眠りの集合から取り出し、その起こしを使うことがある。ループを出るworkerはどれもすべての欄を
                    // 終えるので、害はない (docs/spec/scheduler.mdの「眠りと起こし」)
                    break Verdict::Again;
                };
                // SAFETY: この関数の`# Safety`による。
                match unsafe { judge(core, ctx, &run, scope) } {
                    Ended::Restart(next) => {
                        // SAFETY: この関数の`# Safety`による。
                        unsafe { collect_woken(core, ctx) };
                        other = true;
                        next
                    }
                    Ended::RootClosed(next) => {
                        closed = true;
                        other = true;
                        next
                    }
                    // 止まりの後もworker 0は空きの手順を終え、ループは`Work`から出る (docs/spec/scheduler.mdの「判定」)
                    Ended::Stop(next) => {
                        other = true;
                        next
                    }
                    // 根のスコープのない所と同じく、workerはその位置で止まる
                    Ended::Leave => break Verdict::Again,
                }
            }
            IdleEffect::Sleep => {
                // SAFETY: この関数の`# Safety`による。
                let (woke, next) = kernel!(unsafe { sleep(core, ctx, &run) });
                other = woke;
                next
            }
            IdleEffect::Gate => {
                let next = kernel!(run.pass(k));
                // 仮想の時計では、眠りの後の集めは門を通った後である (docs/spec/scheduler.mdの「時計」)
                // SAFETY: この関数の`# Safety`による。
                other |= unsafe { collect_woken(core, ctx) };
                next
            }
            IdleEffect::Work => {
                break match (taken.take(), closed) {
                    (Some((job, from, serial)), _) => Verdict::Took { job, from, serial },
                    (None, true) => Verdict::RootClosed,
                    (None, false) => Verdict::Again,
                };
            }
            // `Publish`から入るのは出す側だけである
            IdleEffect::Push => {
                run.record(
                    k,
                    Cause::Fault(RunFault::Internal(
                        "the idle kernel asked for a publish outside one",
                    )),
                );
                // 根のスコープのない所と同じく、workerはこの位置で止まる
                break Verdict::Again;
            }
        };
    };
    core.signs().set_phase(k, Phase::Run);
    end
}

/// メインのworkerのpark。カーネルの入口`MainPark`から`Sleep`までで、`Park`の区間と、それが`running`を0にしたときの
/// worker 0の起こしである。どの効果も、行う前に方針に知らせる。待ちそのものは呼び出し側が行う。`Park`の中からメインの
/// workerのループをまた動かすからである (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
pub(crate) fn main_park<P: Policy>(core: &mut WorkerCore<P>) -> Rested {
    let k = core.index();
    let run = core.run().clone();
    if let Err(fault) = core.ready_for_deadline() {
        run.record(k, Cause::Fault(fault));
        return Rested::Awake;
    }
    core.signs().set_phase(k, Phase::Idle);
    let mut effect = idle::first(IdleAt::MainPark, false, run.virtual_clock());
    macro_rules! kernel {
        ($done:expr) => {
            match $done {
                Ok(read) => read,
                Err(fault) => {
                    run.record(k, Cause::Fault(fault));
                    break Rested::Awake;
                }
            }
        };
    }
    let rested = loop {
        core.at(Point::Kernel(Label::Idle(effect)));
        effect = match effect {
            IdleEffect::Park => match kernel!(run.park(k)) {
                Parked::Awake { next, .. } | Parked::Slept { next } | Parked::Zero { next } => next,
            },
            IdleEffect::WakeZero => kernel!(run.wake_zero(k)),
            IdleEffect::Sleep => break Rested::Asleep,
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
        };
    };
    core.signs().set_phase(k, Phase::Run);
    rested
}

/// 眠りを終えた後の、メインのworkerのparkの残り。`effect`は眠りを終えた区間でカーネルが答えた次の効果で、仮想の時計では
/// 時計の門、次に`Work`である。どれも先に方針に知らせる (docs/spec/scheduler.mdの「メインのworkerの待ち」「時計」)。
pub(crate) fn main_woke<P: Policy>(core: &mut WorkerCore<P>, effect: IdleEffect) {
    let k = core.index();
    let run = core.run().clone();
    let mut effect = effect;
    loop {
        core.at(Point::Kernel(Label::Idle(effect)));
        let done = match effect {
            IdleEffect::Gate => run.pass(k),
            IdleEffect::Work => return,
            _ => Err(RunFault::Internal(
                "the idle kernel asked the main worker for another effect",
            )),
        };
        match done {
            Ok(next) => effect = next,
            Err(fault) => {
                run.record(k, Cause::Fault(fault));
                return;
            }
        }
    }
}

/// worker `core`が、項の中からセルの仕事`job`を出す。`Push`が自分の欄の1つの区間で仕事を積んで`listed`を上げ、同じ
/// 呼び出しで、眠ったworkerがいて探すworkerがいないかを読む。そうならカーネルは次に起こしを渡させる。仕事の通し番号を
/// 返す (docs/spec/scheduler.mdの「仕事の一覧」)。
pub(crate) fn publish<P: Policy>(core: &mut WorkerCore<P>, job: Job) -> Result<u64, RunFault> {
    let k = core.index();
    announce_push(core)?;
    core.set_own(true);
    let (serial, effect) = core.run().push(k, job)?;
    pass_on(core, effect)?;
    Ok(serial)
}

/// worker `core`が、項の中から`par`の右の子の仕事`job`を、手で自分のdeckの次の段に載せる。lockを取らない。kitに次の段の
/// セルがなければ、手を置いて自分の欄で段を1つ足し、また載せる。眠ったworkerがいて探すworkerがいなければ、`publish`と
/// 同じく起こしを渡す。仕事の通し番号を返す (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
pub(crate) fn offer<P: Policy>(core: &mut WorkerCore<P>, job: Job) -> Result<u64, RunFault> {
    let k = core.index();
    announce_push(core)?;
    let misuse = || RunFault::Internal("a worker forks out of its turn");
    let mut job = job;
    let (serial, effect) = loop {
        let hand = core.hand();
        if !hand.lift() {
            return Err(misuse());
        }
        match hand.offer(job) {
            Offer::Done { serial, next } => break (serial, next),
            Offer::Grow(back) => {
                job = back;
                // 段を足すのは自分の欄の区間で、そこではkitは席にある
                core.run().grow(k)?;
            }
            Offer::Misuse(_) => return Err(misuse()),
        }
    };
    pass_on(core, effect)?;
    Ok(serial)
}

/// 出す側の入口`Publish`の最初の効果`Push`を、方針に知らせる。`Run`の`Arc`は複製せずに読む。複製はforkごとにlockの
/// 付いた操作を2回足す (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
fn announce_push<P: Policy>(core: &mut WorkerCore<P>) -> Result<(), RunFault> {
    let first = idle::first(
        IdleAt::Publish,
        core.index() == 0,
        core.run_bare().virtual_clock(),
    );
    core.at(Point::Kernel(Label::Idle(first)));
    if first != IdleEffect::Push {
        return Err(RunFault::Internal(
            "the idle kernel asked a publisher for another effect",
        ));
    }
    Ok(())
}

/// 出す側の`Push`の後の効果。カーネルが求めれば、眠りの集合から1つ取り出して起こす。どの効果も先に方針に知らせる。
fn pass_on<P: Policy>(core: &mut WorkerCore<P>, effect: IdleEffect) -> Result<(), RunFault> {
    let k = core.index();
    let mut effect = effect;
    let mut target = None;
    loop {
        core.at(Point::Kernel(Label::Idle(effect)));
        effect = match effect {
            IdleEffect::PassOn => {
                let (next, popped) = core.run().pass_on(k)?;
                target = popped;
                next
            }
            IdleEffect::Wake => match target.take() {
                Some(t) => core.run().carry_wake(k, t)?,
                None => return Err(RunFault::Internal("a worker wakes nobody it took out")),
            },
            IdleEffect::Work => return Ok(()),
            _ => {
                return Err(RunFault::Internal(
                    "the idle kernel asked a publisher for another effect",
                ));
            }
        };
    }
}

/// ループの`Detached`。workerの自分の一覧の最も古いセルの仕事を、その欄の1つの区間で取る。
pub(crate) fn detached<P: Policy>(core: &mut WorkerCore<P>) -> Option<Job> {
    let k = core.index();
    core.run().take_detached(k)
}

/// ループの`Foreign`。空きの手順の`Scan`と同じく、仕事のある最初のほかのworkerの一覧の最も古い仕事を取る。最初の
/// 訪問の前に`Roam`に移り、取ればカーネルが`Work`に戻し、何も取らなければ`unroam`で戻る。ほかのworkerのないworkerは
/// 移らない (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
pub(crate) fn foreign<P: Policy>(
    core: &mut WorkerCore<P>,
) -> Result<Option<(Job, u32, u64)>, RunFault> {
    let k = core.index();
    let run = core.run().clone();
    let mut roamed = false;
    for from in core.victims() {
        if !roamed {
            run.roam(k)?;
            roamed = true;
        }
        if let Some((serial, job, _)) = visit(&run, k, from)? {
            run.claimed();
            return Ok(Some((job, from, serial)));
        }
    }
    if roamed {
        run.unroam(k)?;
    }
    Ok(None)
}

/// 空きの手順の`Scan`。次の始めの欄から、ほかのすべてのworkerの一覧をそれぞれその欄の1つの区間で1回ずつ、番号の巡る順
/// に訪れ、仕事のある最初の一覧の最も古い仕事を取る。取ったものは`claims`に数える。仕事は、それを持っていた一覧の
/// workerと、そこでの通し番号とともに返る。何も取らなかった走査は、カーネルの`scan_end`で終える。どちらでも次の効果を
/// 返す。
#[allow(clippy::type_complexity)]
fn scan<P: Policy>(
    core: &mut WorkerCore<P>,
    run: &Run,
) -> Result<(Option<(Job, u32, u64)>, IdleEffect), RunFault> {
    let k = core.index();
    for from in core.victims() {
        if let Some((serial, job, next)) = visit(run, k, from)? {
            run.claimed();
            return Ok((Some((job, from, serial)), next));
        }
    }
    Ok((None, run.scan_end(k)?))
}

/// worker `k`が欄`from`を訪れる。`Raced`は、その欄のdeckの持ち主が読みと交換の間に動いたことを表し、何も変わっていない。
/// 走査の位置は進んでいないので、同じ欄を新しい区間でまた訪れる。持ち主が動くたびに語が変わるので、この繰り返しに上限は
/// 要らない (docs/spec/scheduler.mdの「仕事の一覧」)。
fn visit(run: &Run, k: u32, from: u32) -> Result<Option<(u64, Job, IdleEffect)>, RunFault> {
    loop {
        match run.scan_visit(k, from)? {
            Visited::Took { serial, job, next } => return Ok(Some((serial, job, next))),
            Visited::Empty => return Ok(None),
            Visited::Raced => {}
        }
    }
}

/// `woken`を下ろした区間の後の集め。ただの起こしが運ぶのは`woken`だけである。driverは次の`wait`、`completions`、
/// `quiesce`とdropのときにもbinのハンドルを閉じるので、driverの中で待ち続けるhostはそこで閉じる。この集めは、
/// driverの外で眠るhost (判定の条件変数の`Wait`にいるworker 0) のためにそれを閉じる。
/// `woken`を下ろした者は、また眠れるようになる前に集める。workerはそこで`running`に数えられている。集めた後で
/// 準備のできた列が空でないか、ループの受け箱の事実が立つか、集めることが失敗して記録したかを返す
/// (docs/spec/scheduler.mdの「I/Oの受け持ち」)。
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

/// worker 0のほかのworkerの`Sleep`。自分のdriverを持つworker (本物の時計) は、眠った形が終わるか自分の区画のいちばん
/// 早い期限が来るまでそのdriverで、ほかは眠った形が終わるまで欄の条件変数で待つ。driverの待ちが戻ったら、欄の区間で形
/// を終える。本物の時計では、カーネルの次の効果の前にここで集める。仮想の時計では次の効果が時計の門で、集めるのはその
/// 後である (docs/spec/scheduler.mdの「時計」)。受け箱に知らせがあるか、止まりがあるか、待ちが自分で戻ったか、集めた後
/// で準備のできた列が空でないかループの受け箱の事実が立つかと、次の効果を返す (docs/spec/scheduler.mdの「眠りと起こし」)。
///
/// # Safety
/// `idle`と同じ。
unsafe fn sleep<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    run: &Run,
) -> Result<(bool, IdleEffect), RunFault> {
    let k = core.index();
    // 自分の区画の期限まで待つ。期限がなければ、保留がなくても戻らない。起こしはdriverのwakerを鳴らす
    let deadline = core.own_deadline().unwrap_or(u64::MAX);
    let (other, next) = match core.wait_in_driver(Some(deadline)) {
        // 仮想の時計のworkerの期限は、時計を進めたworker 0のただの起こしが運ぶ
        None => run.sleep(k)?,
        Some(waited) => {
            let woke = run.woke(k)?;
            if let Err(fault) = waited {
                run.record(k, Cause::Fault(fault));
                return Ok((true, woke.1));
            }
            woke
        }
    };
    if run.virtual_clock() {
        return Ok((other, next));
    }
    // ほかのworkerのただの起こしで戻った待ちでも、集めた完了がタスクを積んだか、項を開いたmailの借りができていれば、
    // ループにすることがある。`Park`はどちらも読まないので、ここで答えないとworkerはまた眠る
    // SAFETY: この関数の`# Safety`による。
    let collected = unsafe { collect_woken(core, ctx) };
    Ok((other || collected, next))
}

/// 根のスコープ`scope`の上で、worker 0の判定を終わりまで動かす。効果はカーネルが前の呼び出しで答えたもので、最初の効果
/// は入口`Start`のものである。行き詰まらなかったdriverの待ちの後は、次の効果の前に集める (docs/spec/scheduler.mdの
/// 「判定」)。
///
/// # Safety
/// `idle`と同じ。
unsafe fn judge<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    run: &Run,
    scope: CellRef,
) -> Ended {
    let k = core.index();
    let mut effect = verdict::first(run.virtual_clock());
    loop {
        core.at(Point::Kernel(Label::Verdict(effect)));
        let next = match effect {
            Effect::WaitUntil | Effect::Advance => {
                // 集めと期限の来た持ち主の起こしの後で落ちる。早く戻るときも巻き戻しでも落ちるので、時計の門をこの
                // `Advance`より後まで閉じたままにすることはない (docs/spec/scheduler.mdの「時計」)
                let advancing = (effect == Effect::Advance).then(|| Advancing(run));
                let waited = match wait(core, run, effect) {
                    Ok(waited) => waited,
                    Err(fault) => {
                        run.record(k, Cause::Fault(fault));
                        return Ended::Leave;
                    }
                };
                if !matches!(waited, Waited::Stalled) {
                    // SAFETY: この関数の`# Safety`による。
                    if let Err(fault) = unsafe { core.collect(ctx, false) } {
                        run.record(k, Cause::Fault(fault));
                        return Ended::Leave;
                    }
                    // 期限の来たほかの区画の持ち主は、集めの後で起こす。worker 0自身のタイマーと予定のシグナルが先に
                    // 満ちるので、予定のシグナルは、同じミリ秒のほかのworkerのタイマーがタスクを再開するより前に満ちる
                    // (docs/spec/scheduler.mdの「時計」)
                    if effect == Effect::Advance
                        && let Err(fault) = wake_due(core, run)
                    {
                        run.record(k, Cause::Fault(fault));
                        return Ended::Leave;
                    }
                }
                // 待ちの後の手順は`free`の後である。カーネルは時計を持つ間の位置を`Advance`のままにする
                drop(advancing);
                match waited {
                    Waited::Next(next) => Ok(next),
                    Waited::Stalled => kernel(run, k, run.after_wait(true)),
                    Waited::Woke => kernel(run, k, run.after_wait(false)),
                }
            }
            _ => perform(core, run, scope, effect),
        };
        match next {
            Ok(next) => effect = next,
            Err(ended) => return ended,
        }
    }
}

/// 判定の`Advance`の終わりに`Run::free`を呼ぶguard。
struct Advancing<'a>(&'a Run);

impl Drop for Advancing<'_> {
    fn drop(&mut self) {
        self.0.free();
    }
}

/// 判定の2つのdriverの待ちの終わり方。
enum Waited {
    /// driverが何も進められないと答えた。眠った形はそのままである。
    Stalled,
    /// 待ちが戻り、欄の区間で眠った形を終えた。
    Woke,
    /// driverのない`WaitUntil`の、欄の条件変数の待ちが終わった。カーネルは判定の次の効果を答えた。
    Next(Effect),
}

/// 判定の2つのdriverの待ち。`WaitUntil`はworker 0自身の区画のいちばん早い期限まで、`Advance`はどの区画かのいちばん早い
/// 期限まで待ち、仮想の時計を`Advance`はそこまで進める。期限がなければ、`Advance`と、worker 0のdriverがrunのすべての
/// 操作を持つとき (`!Run::hosts_apart`) の`WaitUntil`は期限なしで待ち、driverが`Ok(false)`で答えたら眠った形はそのまま
/// で`Stalled`を返す。ほかのrunの`WaitUntil`は、保留がなくても戻らない期限なしの待ち (`u64::MAX`) で待つ。期限があれば
/// driverを作ってから待つ。期限のある`Advance`は、まず期限なしに1回待ち、それが何も返さなければworker 0の欄で
/// `running`を読み直して時計の門を閉じてから (`Run::hold`) 期限まで待つ。driverのない`WaitUntil`は欄の条件変数で
/// 待つ。driverの待ちが戻ったら、欄の区間で眠った形を終える。期限の来たほかの区画の持ち主はここでは起こさず、判定が集め
/// の後で起こす (`wake_due`、docs/spec/scheduler.mdの「判定」「時計」)。
fn wait<P: Policy>(core: &WorkerCore<P>, run: &Run, effect: Effect) -> Result<Waited, RunFault> {
    let k = core.index();
    let advance = effect == Effect::Advance;
    let alone = !run.hosts_apart();
    let deadline = if advance {
        core.first_deadline()
    } else {
        core.own_deadline()
    };
    if deadline.is_some() || advance {
        // 予備である。空きの手順に入るときの用意 (`WorkerCore::ready_for_deadline`) と判定の`Registry`の効果が先に
        // driverを作るので、この呼び出しは、driverを持たずにここに届いた呼ぶ側でも待ちが失敗しないようにするだけである
        core.make_driver()?;
    }
    let deadline = match deadline {
        None if !advance && !alone => Some(u64::MAX),
        deadline => deadline,
    };
    if advance && deadline.is_some() {
        // テストのdriverは、待ちの中でプールの仕事を動かし、操作を決着させる。仕事はメインのworkerのタスクを待つことが
        // あるので、仕事と決着は時計の門を閉じる前に、期限なしの待ちで済ませる。完了か鳴ったwakerは、時計を進めずに
        // 待ちを終える。そうでなければ、期限までの待ちは時計を進めることだけをする
        // driverのない`Advance`は、下の期限までの待ちが内部の誤りにする
        match core.wait_in_driver(None) {
            Some(Ok(false)) | None => {}
            Some(Ok(true)) => {
                run.woke(k)?;
                return Ok(Waited::Woke);
            }
            Some(Err(fault)) => return Err(fault),
        }
        if !run.hold()? {
            run.woke(k)?;
            return Ok(Waited::Woke);
        }
    }
    match core.wait_in_driver(deadline) {
        None if !advance => Ok(Waited::Next(run.rest()?)),
        None => Err(RunFault::Internal(
            "the verdict advances a clock without a driver",
        )),
        Some(Err(fault)) => Err(fault),
        // `Stalled`として返さない`Ok(false)`は眠った形を終えるので、workerは集める前に数えられる
        Some(Ok(false)) if alone => Ok(Waited::Stalled),
        Some(Ok(false)) | Some(Ok(true)) => {
            run.woke(k)?;
            Ok(Waited::Woke)
        }
    }
}

/// `Advance`でworker 0が集めた後、期限が今までに来たほかの区画の持ち主を起こす。時計が進まなかったときに呼んでも、
/// 期限の来た持ち主を起こすだけで害はない。ほかのworkerは自分の区画のタイマーを、起きた後の集めで外す (docs/spec/scheduler.mdの
/// 「時計」)。
fn wake_due<P: Policy>(core: &WorkerCore<P>, run: &Run) -> Result<(), RunFault> {
    let (k, now) = (core.index() as usize, core.now_floor()?);
    let due: Vec<u32> = rank::registry(core.shared())
        .deadlines()
        .filter(|&(owner, deadline)| owner != k && deadline <= now)
        .map(|(owner, _)| owner as u32)
        .collect();
    for owner in due {
        run.wake(owner);
    }
    Ok(())
}

/// 判定の効果のうちdriverの待ちでないものを1つ行い、そこで読んだものをカーネルに渡す。カーネルが答えた次の効果か、判定
/// の終わり方を返す。
fn perform<P: Policy>(
    core: &WorkerCore<P>,
    run: &Run,
    scope: CellRef,
    effect: Effect,
) -> Result<Effect, Ended> {
    let k = core.index();
    match effect {
        Effect::Count => kernel(run, k, run.running()),
        Effect::Lists => kernel(run, k, run.any_listed()),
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
            let read = Registered {
                timer: registry.deadlines().next().is_some(),
                ops: registry.in_flight_all() > 0,
                signal_waiters: registry.relay && registry.signal_bits() != 0,
                root,
            };
            drop(registry);
            // 仮想の時計のworker 0は、どの区画の期限のためのdriverも、期限を読んだここで作る。`Own`より前なので、`Own`の
            // 後の起こしはそのdriverのwakerを鳴らし、`Advance`に時計を進めさせない (docs/spec/scheduler.mdの「時計」)
            if read.timer
                && run.virtual_clock()
                && let Err(fault) = core.make_driver()
            {
                run.record(k, Cause::Fault(fault));
                return Err(Ended::Leave);
            }
            kernel(run, k, run.registry(read))
        }
        Effect::Own => kernel(run, k, run.own()),
        Effect::Wait => kernel(run, k, run.rest()),
        Effect::Restart => Err(Ended::Restart(kernel(run, k, run.end())?)),
        Effect::RootClosed => Err(Ended::RootClosed(kernel(run, k, run.end())?)),
        // 誤りを先に記録するので、ループは空きの手順の後でそれを読んで出る
        Effect::Deadlock => {
            run.record(k, Cause::Fault(RunFault::Deadlock));
            Err(Ended::Stop(kernel(run, k, run.end())?))
        }
        Effect::Stop => Err(Ended::Stop(kernel(run, k, run.end())?)),
        // `judge`がdriverの待ちとして行う
        Effect::WaitUntil | Effect::Advance => {
            run.record(
                k,
                Cause::Fault(RunFault::Internal(
                    "the verdict waits outside its driver wait",
                )),
            );
            Err(Ended::Leave)
        }
    }
}

/// 判定の中でカーネルが誤用として断った効果。内部の誤りを記録し、判定を終える。
fn kernel<T>(run: &Run, k: u32, done: Result<T, RunFault>) -> Result<T, Ended> {
    done.map_err(|fault| {
        run.record(k, Cause::Fault(fault));
        Ended::Leave
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eml_heap::{Control, Limits, Word};
    use eml_io::Clock;
    use eml_steps::idle::Effect as IdleEffect;
    use eml_steps::verdict::{Effect, Registered, RootFact};

    use super::perform;
    use crate::cells::CellRef;
    use crate::core::WorkerCore;
    use crate::driver::RunClock;
    use crate::job::{Done, Job, Marked};
    use crate::policy::InOrder;
    use crate::run::{Parked, Risen, Run, Signs, Visited};

    /// worker `k`が効果`effect`から空きの手順を順に行い、仕事に戻る。
    fn to_work(run: &Run, k: u32, mut effect: IdleEffect) {
        let mut target = None;
        loop {
            effect = match effect {
                IdleEffect::Delist => run.delist(k, false).unwrap(),
                IdleEffect::DecSleepers => run.lower_sleepers(k).unwrap(),
                IdleEffect::PassOn => {
                    let (next, t) = run.pass_on(k).unwrap();
                    target = t;
                    next
                }
                IdleEffect::Wake => run.carry_wake(k, target.take().unwrap()).unwrap(),
                IdleEffect::Work => return,
                other => panic!("{other:?}"),
            };
        }
    }

    /// worker 0が空きの手順を順に行い、何も見つけずにparkしてrunの最後の眠り手になり、判定の`Count`を行う。
    fn count_in_turn(run: &Run) -> Effect {
        run.roam(0).unwrap();
        let mut effect = run.raise_sleepers(0).unwrap();
        loop {
            effect = match effect {
                IdleEffect::Enlist => run.enlist(0).unwrap(),
                IdleEffect::Scan => {
                    assert!(matches!(run.scan_visit(0, 1).unwrap(), Visited::Empty));
                    run.scan_end(0).unwrap()
                }
                IdleEffect::Park => {
                    assert!(matches!(run.park(0).unwrap(), Parked::Zero { .. }));
                    return run.running().unwrap();
                }
                other => panic!("{other:?}"),
            };
        }
    }

    /// 判定の`Lists`は、ほかのworkerの一覧に載った仕事を読み、仕事が取られた後は何も読まない。このスケジューラのrunで
    /// は、ほかのworkerが動いていないのに仕事が載っている形はまだ起きないので、この単体テストがその読みを固定する
    /// (docs/spec/scheduler.mdの「判定」)。どのworkerも手順の順に効果を行う。仕事を載せるのは、仕事を載せたまま眠れる
    /// メインのworkerである。
    #[test]
    fn the_verdict_reads_a_listed_job() {
        let control = Arc::new(Control::new(Limits::default()));
        let run = Arc::new(Run::separate(
            control.clone(),
            1,
            RunClock::start(Clock::real()),
            None,
        ));
        let core = WorkerCore::new(0, InOrder, control, run.clone(), Arc::new(Signs::new(2)));
        let scope = CellRef::decode(0);
        let lists = || match perform(&core, &run, scope, Effect::Lists) {
            Ok(Effect::Restart) => true,
            Ok(Effect::Registry) => false,
            _ => panic!("`Lists` ends the verdict"),
        };
        let job = Job {
            // SAFETY: 即値は`share`なしにworkerの間を渡り、参照を持たないので、この`Marked`はSM-6が守るものを何も持たな
            // い。これはテストのコードで、保証の外である (docs/spec/lir.mdの「エンジンの約束」)。
            g: unsafe { Marked::shared(Word::UNIT) },
            id: 1,
            site: 0,
            done: Done::Cell(scope),
        };
        assert!(matches!(run.park(1).unwrap(), Parked::Slept { .. }));
        assert_eq!(count_in_turn(&run), Effect::Lists);
        assert!(!lists());
        let read = Registered {
            timer: false,
            ops: false,
            signal_waiters: false,
            root: RootFact::None,
        };
        assert_eq!(run.registry(read).unwrap(), Effect::Own);
        run.wake(0);
        assert_eq!(run.own().unwrap(), Effect::Restart);
        to_work(&run, 0, run.end().unwrap());
        assert_eq!(count_in_turn(&run), Effect::Lists);
        assert_eq!(run.rise(1, true).unwrap(), Risen::Rose(IdleEffect::Work));
        let (_, effect) = run.push(1, job).unwrap();
        to_work(&run, 1, effect);
        assert!(!matches!(run.park(1).unwrap(), Parked::Awake { .. }));
        assert!(lists());
        to_work(&run, 0, run.end().unwrap());
        run.roam(0).unwrap();
        assert!(matches!(run.scan_visit(0, 1), Ok(Visited::Took { .. })));
        assert_eq!(count_in_turn(&run), Effect::Lists);
        assert!(!lists());
    }
}
