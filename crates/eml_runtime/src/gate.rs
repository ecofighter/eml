//! `Std.Gui`の腕 (`crate::gui`) が求めるスケジューラの操作 (docs/spec/native.mdの「GUIのPark」)。どの操作も、登録表の
//! lockを持たない行から、そのworkerの核で呼ぶ。
#![allow(unsafe_code)]

use eml_sched::core::WorkerCore;
use eml_sched::error::RunFault;
use eml_sched::policy::Standard;

/// 行を動かすworkerの核。`Std.Gui`の行は、登録表のlockを取る前にこれを`crate::gui`の関数に渡す。それらの関数は
/// 登録表を取る核のメソッドを呼ぶので、lockを持つ間に渡すと行き詰まる (docs/spec/scheduler.mdの「lockの順位」)。
pub(crate) struct Gate<'a>(pub(crate) &'a mut WorkerCore<Standard>);

impl Gate<'_> {
    /// 本物の時計では、ネイティブのループがメインのworkerのdriverを待つので、`want`はゲートを開く前にここで作らせる。
    #[cfg_attr(
        not(feature = "gui"),
        allow(dead_code, reason = "only an opening GUI uses it")
    )]
    pub(crate) fn own_driver(&mut self) -> Result<(), RunFault> {
        // SAFETY: SM-7: driverの借用は作らせるためだけに取り、すぐに落とす。driverのどのメソッドにも届かない
        unsafe { self.0.own_driver() }.map(drop)
    }

    #[cfg_attr(
        not(feature = "gui"),
        allow(dead_code, reason = "only an opening GUI uses it")
    )]
    pub(crate) fn open_gate(&mut self) -> i64 {
        self.0.open_gate()
    }

    pub(crate) fn release_gate(&mut self, gate: i64) -> Result<(), RunFault> {
        self.0.release_gate(gate)
    }

    /// 前の値を返す。呼ぶ側は、立っていた印を下ろしたときだけworker 0を起こし、デッドロックを判定し直させる。
    pub(crate) fn swap_holds(&mut self, on: bool) -> bool {
        self.0.swap_holds(on)
    }

    #[cfg_attr(
        not(feature = "gui"),
        allow(dead_code, reason = "only an opening GUI uses it")
    )]
    pub(crate) fn holds(&self) -> bool {
        self.0.holds()
    }

    pub(crate) fn wake(&mut self, worker: u32) {
        self.0.wake(worker);
    }
}
