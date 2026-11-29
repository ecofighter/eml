//! シグナル。時刻で予定した仮想のシグナルは、worker 0の区画のタイマーである (docs/spec/runtime.mdの「時計」)。

// SAFETY: このファイルの`unsafe`の呼び出しは`support`のもので、項の`cells`の呼び出しと`WorkerCore::here`である。項は
// `Here`を、借りた核と`Ctx`の上の`cells`の関数にだけ渡し、渡す語はどれも即値である。

use std::sync::Mutex;
use std::sync::atomic::AtomicU32;

use eml_rt::{Checked, Ctx, Word};
use eml_sched::cells::WOKE;
use eml_sched::config::RunConfig;
use eml_sched::core::WorkerCore;
use eml_sched::driver::{Signal, VirtualSignal};
use eml_sched::job::{EntryKind, Item, Root};

use crate::clock::{bounded, resumed};
use crate::support::{Hook, control, finish, many, open_root, run_config, spawn, started};

/// タスクが、5 msに予定した`Interrupt`を待つ。worker 0は時計をシグナルの期限まで進め、シグナルを届けてタスクを起こす。
#[test]
fn a_virtual_signal_reaches_its_waiter() {
    let advances = AtomicU32::new(0);
    let hook = bounded(&advances);
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let run = core
                        .shared()
                        .lock()
                        .park_signal(0, entry.cell, Word::imm(1))
                        .unwrap();
                    assert!(run.is_none(), "the signal has not been delivered");
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    seen.lock().unwrap().push(core.now_floor().unwrap());
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(1, hook, &enter);
    let config = RunConfig::default()
        .with_control(control(1))
        .with_signals(vec![VirtualSignal {
            at_ms: 5,
            signal: Signal::Interrupt,
        }]);
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [5]);
}
