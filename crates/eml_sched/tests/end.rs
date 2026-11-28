//! runの終わり。どの道でもENDを下ろす (docs/spec/runtime.mdの「runの手順」)。

use eml_rt::Control;
use eml_sched::error::RunFault;
use eml_sched::exec::Place;
use eml_sched::run::Cause;

use crate::support::{Hook, control, many, run};
use crate::workers::{UNSATISFIABLE, Wrapped};

/// スレッドを始められなかったrunも、ENDを残さない。runの前に立っていたENDも、runの始めに下りたままである。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not fail a spawn with an unsatisfiable stack size"
)]
fn a_start_failure_clears_end() {
    let enter = |_: &mut eml_sched::core::WorkerCore<Hook>, _: &mut _, _| Ok(());
    let mut scripts = Wrapped::new(many(2, Hook::record(), &enter));
    scripts.stack = |place| (place == Place::Worker(1)).then_some(UNSATISFIABLE);
    let control = control(2);
    control.end_run();
    let outcome = run(&scripts, &control);
    assert!(matches!(
        outcome.stop.map(|stop| stop.cause),
        Some(Cause::Fault(RunFault::Driver(_)))
    ));
    for k in 0..3 {
        assert_eq!(control.worker_bits(k) & Control::END, 0, "worker {k}");
    }
}
