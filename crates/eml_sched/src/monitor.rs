//! 監視のスレッド (docs/spec/runtime.mdの「シグナルと監視のスレッド」)。保留のシグナルをrunのmailへ中継し、止めるビット
//! ですべてのworkerを起こす。持つのは`Control`、runの状態、呼び鈴だけで、ヒープの語も`Ctx`も持たず、登録表のlockを取ら
//! ない。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, Thread};
use std::time::Duration;

use eml_rt::Control;

use crate::cells::MailItem;
use crate::doorbell::Doorbell;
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
/// workerである。止めるビットが立っていれば、眠った形のworkerが止まりを読むように、すべてのworkerを起こす。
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
