//! 監視のスレッド (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)。保留のシグナルをrunのmailへ中継し、止めるビット
//! ですべてのworkerを起こす。持つのは`Control`、runの状態、呼び鈴だけで、ヒープの語も`Ctx`も持たず、登録表のlockを取ら
//! ない。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, Thread};
use std::time::Duration;

use eml_heap::Control;
use eml_io::Doorbell;

use crate::cells::MailItem;
use crate::run::Run;

/// 呼び鈴のない監視のスレッドの刻み。シグナルのハンドラは誰も起こせないので、監視のスレッドはこの刻みで止めるビットと
/// 保留のシグナルを見る。
pub(crate) const TICK: Duration = Duration::from_millis(10);

/// 監視のスレッドのスタックの大きさ。そのループは再帰も大きな局所変数も持たない。
pub(crate) const STACK: usize = 64 * 1024;

/// 監視のスレッドと、それを止める側が分け合うもの。
pub(crate) struct Watch {
    /// 立っていれば、監視のスレッドは次に起きたときに終わる。
    stop: AtomicBool,
    doorbell: Option<Arc<Doorbell>>,
}

impl Watch {
    pub(crate) fn new(doorbell: Option<Arc<Doorbell>>) -> Watch {
        Watch {
            stop: AtomicBool::new(false),
            doorbell,
        }
    }

    /// 監視のスレッドの本体。止められるまで待ち、起きるたびに中継する。
    pub(crate) fn watch(&self, control: &Control, run: &Run) {
        loop {
            self.wait();
            if self.stop.load(Ordering::SeqCst) {
                return;
            }
            relay(control, run);
        }
    }

    /// 1回の待ち。呼び鈴があれば、それが鳴るまで期限なしに待つ。なければ、スレッドがunparkされるか刻みが過ぎるまで待つ。
    /// 早く戻ってよく、呼ぶ側は戻るたびに確かめ直す。
    fn wait(&self) {
        match &self.doorbell {
            Some(doorbell) => {
                doorbell.wait(None);
            }
            None => thread::park_timeout(TICK),
        }
    }

    /// 監視のスレッド`thread`を止める。呼び鈴があれば鳴らし、スレッドをunparkするので、スレッドはどちらで待っていても
    /// 起きる。何度呼んでもよい。
    pub(crate) fn stop(&self, thread: &Thread) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(doorbell) = &self.doorbell {
            doorbell.ring();
        }
        thread.unpark();
    }
}

/// まだ中継していない保留のシグナルをmailに積み、すべてのworkerの止める語に`NOTICE`を立て、すべてのworkerを起こす。
/// 項を積んでからビットを立てるので、ビットを見たworkerは集める地点で項を見つける。シグナルを届けるのは、集める地点に最初
/// に着いたworkerである。worker 0はjoinを待っているか項の中にいて、mailを取らないことがあるので、起こすのはすべての
/// workerである。止めるビットが立っていれば、眠った形のworkerが止まりを読むように、すべてのworkerを起こす。ビットが
/// 立っている間は刻みか呼び鈴のたびにまた起こし、runが終わるまで`Park`とdriverのwakerを鳴らすが、害はない。
fn relay(control: &Control, run: &Run) {
    let new = control.claim_signals();
    if new != 0 {
        run.shared().mail.push(MailItem::Signal(new));
        for k in 0..run.workers() {
            control.notice(k as usize);
        }
        run.wake_all();
    }
    if control.stop_bits() != 0 {
        run.wake_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eml_heap::{Checked, Control, Heap, Limits};

    use eml_io::Clock;
    use eml_steps::idle::Effect as IdleEffect;
    use eml_steps::verdict::Effect;

    use super::relay;
    use crate::driver::RunClock;
    use crate::run::{Parked, Run};

    /// worker `k`の空きの手順を、入口から`Park`まで順に行う。走査はほかの欄を番号の巡る順に訪れる。
    fn park_in_turn(run: &Run, k: u32) -> Parked {
        let n = run.workers();
        run.roam(k).unwrap();
        let mut effect = run.raise_sleepers(k).unwrap();
        loop {
            effect = match effect {
                IdleEffect::Enlist => run.enlist(k).unwrap(),
                IdleEffect::Scan => {
                    for i in 1..n {
                        assert!(matches!(
                            run.scan_visit(k, (k + i) % n).unwrap(),
                            crate::run::Visited::Empty
                        ));
                    }
                    run.scan_end(k).unwrap()
                }
                IdleEffect::Park => return run.park(k).unwrap(),
                other => panic!("{other:?}"),
            };
        }
    }

    /// 本物の時計の2つのworkerのrunで、どちらのworkerも空きの手順を順に行って静かにparkし、眠った形になったもの。
    /// worker 0のparkが`running`を0にした。
    fn parked(control: &Arc<Control>) -> Run {
        let run = Run::new(control.clone(), 2, RunClock::start(Clock::real()));
        assert!(matches!(park_in_turn(&run, 1), Parked::Slept { .. }));
        assert!(matches!(park_in_turn(&run, 0), Parked::Zero { .. }));
        run
    }

    fn control(max_bytes: usize) -> Arc<Control> {
        Arc::new(Control::new(Limits {
            workers: 2,
            max_bytes,
            ..Limits::default()
        }))
    }

    /// 中継はworker 0だけでなく、眠ったすべてのworkerを起こす。worker 0はjoinを待つか項の中にいて、mailを取らないことが
    /// ある。両方のworkerが静かにparkし、シグナルを保留にする。中継の後、worker 1の語には`NOTICE`があり、worker 1の
    /// driverの待ちの出口は偽を答える。偽は、待ちが自分で戻ったのでなく、ほかの誰かが眠った形を終えたことを表す。
    #[test]
    fn a_relay_wakes_every_sleeping_worker() {
        let control = control(Limits::default().max_bytes);
        let run = parked(&control);
        control.defer(Control::INTERRUPT);
        relay(&control, &run);
        assert_ne!(control.worker_bits(1) & Control::NOTICE, 0);
        assert!(!run.woke(1).unwrap().0);
    }

    /// 止めるビットは眠ったすべてのworkerを起こすので、眠った形のworkerは止まりを読む。両方のworkerが静かにparkし、
    /// シグナルを保留にせずにビットを立てて中継すると、runはまたworkerを動いているものとして数える。判定の最初の
    /// `Count`がそれを読み、本物の時計の判定は次に`Registry`を行う。
    #[test]
    fn a_stop_bit_wakes_every_sleeping_worker() {
        let memory = |control: &Arc<Control>| {
            // 最初のページが上限を超えるヒープは、すべての語に`MEMORY`を立てる
            let mut heap = Heap::<Checked>::with_control(control.clone());
            heap.alloc_data(0, 0, 1 << 18, false);
        };
        for bit in [Control::INTERRUPT, Control::TERMINATE, Control::MEMORY] {
            let control = control(1);
            let run = parked(&control);
            match bit {
                Control::INTERRUPT => control.interrupt(),
                Control::TERMINATE => control.terminate(),
                _ => memory(&control),
            }
            assert_ne!(control.stop_bits() & bit, 0);
            relay(&control, &run);
            assert_eq!(run.running().unwrap(), Effect::Registry, "{bit}");
            assert!(run.woke(1).unwrap().0, "{bit}");
        }
    }
}
