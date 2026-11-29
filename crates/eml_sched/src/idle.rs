//! 空きのworkerのインタプリタ。`eml_steps::idle`を行い、worker 0の眠りとして`eml_steps::verdict`を行う (docs/spec/runti
//! me.mdの「眠りと起こし」「判定」)。

use eml_steps::Label;
use eml_steps::idle::{self, At as IdleAt, Effect as IdleEffect, Pc as IdlePc, Seen as IdleSeen};
use eml_steps::verdict::{self, At, Effect, Pc, RootFact, Seen};

use crate::cells::CellRef;
use crate::core::WorkerCore;
use crate::error::RunFault;
use crate::policy::{Point, Policy};
use crate::rank;
use crate::run::{Cause, Phase};

/// 空きの終わり。
pub(crate) enum Verdict {
    /// 根のスコープが閉じた。
    RootClosed,
    /// ループに戻る。止まりを記録したなら、ループはそれを次の手順で読む。
    Again,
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
/// の効果も、行う前に方針に知らせる。
pub(crate) fn idle<P: Policy>(core: &WorkerCore<P>, scope: Option<CellRef>) -> Verdict {
    let k = core.index();
    let run = core.run();
    core.signs().set_phase(k, Phase::Idle);
    let mut pc = IdlePc {
        at: IdleAt::Idle,
        worker_0: k == 0,
    };
    let mut seen = nothing();
    let mut target = None;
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
            // まだ仕事を一覧に載せるworkerはないので、走査は何も見つけない
            IdleEffect::Scan => {}
            IdleEffect::Park => {
                let parked = run.park(k);
                seen.quiet = parked.quiet;
                seen.zero = parked.zero;
                seen.other = parked.other;
            }
            IdleEffect::WakeZero => run.wake_zero(),
            IdleEffect::Sleep if k == 0 => {
                let Some(scope) = scope else {
                    run.record(
                        k,
                        Cause::Fault(RunFault::Internal("the loop is idle without a root scope")),
                    );
                    break Verdict::Again;
                };
                match judge(core, scope) {
                    Ended::Restart => seen.other = true,
                    Ended::RootClosed => {
                        closed = true;
                        seen.other = true;
                    }
                    Ended::Leave => break Verdict::Again,
                }
            }
            IdleEffect::Sleep => seen.other = run.sleep(k),
            IdleEffect::Work => {
                break if closed {
                    Verdict::RootClosed
                } else {
                    Verdict::Again
                };
            }
            // `Publish`から入るのは出す側だけで、まだ出すworkerはない
            IdleEffect::Push | IdleEffect::Probe => {
                run.record(
                    k,
                    Cause::Fault(RunFault::Internal(
                        "the idle kernel asked for a publish outside one",
                    )),
                );
                break Verdict::Again;
            }
        }
        pc = next;
    };
    core.signs().set_phase(k, Phase::Run);
    end
}

/// 根のスコープ`scope`の上で、worker 0の判定を終わりまで動かす。
fn judge<P: Policy>(core: &WorkerCore<P>, scope: CellRef) -> Ended {
    let mut pc = Pc {
        at: At::Start,
        virtual_clock: core.run().virtual_clock(),
        stalled: false,
    };
    let mut seen = quiet();
    loop {
        let (next, effect) = verdict::step(pc, seen);
        core.at(Point::Kernel(Label::Verdict(effect)));
        match perform(core, scope, effect) {
            Ok(read) => {
                pc = next;
                seen = read;
            }
            Err(ended) => return ended,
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

/// 判定の効果を1つ行い、そこで読んだものか、判定の終わり方を返す。runにメインのworkerがないので、`holds`は定数である。
fn perform<P: Policy>(core: &WorkerCore<P>, scope: CellRef, effect: Effect) -> Result<Seen, Ended> {
    let k = core.index();
    let run = core.run();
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
        // 事実は読むが、それが求めるdriverの待ちはまだ書いていない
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
