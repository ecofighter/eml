//! `Std.Gui`の腕が求めるスケジューラの操作 (`eml_rows::gui::GateHost`) の、ネイティブのコードでの実装
//! (docs/spec/native.mdの「メインのworker」)。どの操作も、登録表のlockを持たない行から、そのworkerの核で呼ぶ。
#![allow(unsafe_code)]

use eml_rows::gui::GateHost;
use eml_sched::core::WorkerCore;
use eml_sched::error::RunFault;
use eml_sched::policy::Standard;

/// 行を動かすworkerの核。`Std.Gui`の行は、登録表のlockを取る前にこれを`eml_rows::gui`の関数に渡す。それらの関数は
/// 登録表を取る核のメソッドを呼ぶので、lockを持つ間に渡すと行き詰まる (docs/spec/scheduler.mdの「lockの順位」)。
pub(crate) struct Gate<'a>(pub(crate) &'a mut WorkerCore<Standard>);

impl GateHost for Gate<'_> {
    fn own_driver(&mut self) -> Result<(), RunFault> {
        // SAFETY: SM-7: driverの借用は作らせるためだけに取り、すぐに落とす。driverのどのメソッドにも届かない
        unsafe { self.0.own_driver() }.map(drop)
    }

    fn open_gate(&mut self) -> i64 {
        self.0.open_gate()
    }

    fn release_gate(&mut self, gate: i64) -> Result<(), RunFault> {
        self.0.release_gate(gate)
    }

    fn swap_holds(&mut self, on: bool) -> bool {
        self.0.swap_holds(on)
    }

    fn holds(&self) -> bool {
        self.0.holds()
    }

    fn wake(&mut self, worker: u32) {
        self.0.wake(worker);
    }
}
