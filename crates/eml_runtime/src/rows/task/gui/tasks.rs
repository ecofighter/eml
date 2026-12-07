//! `Std.Gui`のゲートの行のエントリと`Gate`を、代役の`Door`のrunで呼ぶテスト (docs/spec/native.mdの「タスク」)。
//! toolkitのスロットはメインのスレッドのGUIの`Park`にだけあり、代役のrunはそれを持たないので、期待する値は
//! `eml_runtime`のfeature `gui`のあるなしに依らない。`eml_enter`を通るので、Miriでは流さない
//! (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(all(test, not(miri)))]
mod stands {
    use std::sync::Mutex;

    use crate::gui::GateHost;
    use eml_heap::externs::IO_NOT_AVAILABLE;
    use eml_heap::{Checked, Ctx, Fault, Word};
    use eml_sched::cells::WOKE;
    use eml_sched::config::Sched;
    use eml_sched::error::{RunFault, RuntimeError};

    use super::super::{GuiAbandonRaw, GuiIsGuiTaskRaw, GuiPokeRaw, GuiWantRaw};
    use crate::exec::tasks::{Stand, Stands, open_root, run_stands, spawn};
    use crate::gate::Gate;
    use crate::rows::task::async_::{AsyncDetach, AsyncFinishOk, AsyncPark, AsyncStartRaw};
    use crate::worker::{NATIVE_CODE, Worker};

    /// `ctx`の`Ctx`と、その`runtime`の後ろのworkerを、`f`の間だけ借りる。
    ///
    /// # Safety
    /// 生のポインタの代役の中で、エントリを呼んでいない間に呼ぶ。`ctx`はその項の`Ctx`である。
    unsafe fn on<R>(
        ctx: *mut Ctx<Checked>,
        f: impl FnOnce(&mut Ctx<Checked>, &mut Worker<'_>) -> R,
    ) -> R {
        // SAFETY: 呼ぶ側の約束。runは項の間`ctx.runtime`にworkerを置き、2つの借用は重ならず、`f`が戻ると終わる
        let (worker, ctx) = unsafe { crate::worker::split(&mut *ctx) };
        f(ctx, worker)
    }

    /// `main`が根のスコープを開き、即値の閉包1のタスクを置く代役。
    fn one<'a>() -> Stand<'a> {
        Stand::new(|ctx, worker, argv| {
            // SAFETY: `main`の代役の中で、`argv`はrunのものである
            let scope = unsafe { open_root(worker, argv) };
            // SAFETY: 代役の中で、閉包は即値である
            unsafe { spawn(ctx, worker, scope, Word::imm(1)) };
        })
    }

    /// `Gate`は核の印とゲートの操作をそのまま渡す。印を立てたら前の値の偽を、下ろしたら真を返す。`own_driver`は
    /// 仮想の時計ではdriverを作らずに成功する。開いたゲートは、知らせた後に放せる。
    #[test]
    fn the_gate_passes_holds_and_gates_to_the_core() {
        let seen = Mutex::new(Vec::new());
        let stands = Stands {
            main: one(),
            start: Stand::raw(|ctx, _| {
                // SAFETY: エントリの外である
                unsafe {
                    on(ctx, |_, worker| {
                        let mut gate = Gate(&mut worker.core);
                        gate.own_driver().unwrap();
                        let before = gate.holds();
                        let raised = gate.swap_holds(true);
                        let during = gate.holds();
                        let lowered = gate.swap_holds(false);
                        gate.wake(0);
                        let c = gate.open_gate();
                        gate.release_gate(c).unwrap();
                        seen.lock()
                            .unwrap()
                            .push((before, raised, during, lowered, gate.holds()));
                    })
                };
                // SAFETY: 代役はタスクの項の中で、即値を預ける
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと`Gate`だけを使う
        let finished = unsafe { run_stands(&stands, 1, Sched::Sequential) }.unwrap();
        assert_eq!(*seen.lock().unwrap(), [(false, false, true, true, false)]);
        assert_eq!((finished.holds_raised, finished.holds_lowered), (1, 1));
    }

    /// `Gate`で開いたゲートを`AsyncPark`で待つタスク1は、タスク2が`GuiPokeRaw`で知らせると継続と`Woke`で再開する。
    /// `GuiIsGuiTaskRaw`は、開いた`Ui`がないので偽を答える。タスク1は`GuiAbandonRaw`でゲートを放し、
    /// `GuiWantRaw`はGUIの`Park`のないworkerでIOの失敗`not available`を起こす (docs/spec/native.mdの「GUIのPark」)。
    #[test]
    fn a_poked_gate_wakes_its_waiter_and_is_abandoned() {
        let gate = Mutex::new(None);
        let seen = Mutex::new(Vec::new());
        let stands = Stands {
            main: one(),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の語である
                match unsafe { argv.read() }.imm_value() {
                    1 => {
                        // SAFETY: エントリの外である
                        let c = unsafe { on(ctx, |_, worker| Gate(&mut worker.core).open_gate()) };
                        *gate.lock().unwrap() = Some(c);
                        // SAFETY: 代役はタスクの項の中で、即値の閉包と継続を渡し、ハンドルは行が返したものである
                        unsafe {
                            let h = AsyncStartRaw(ctx, Word::imm(2));
                            AsyncDetach(ctx, h);
                            AsyncPark(ctx, c, Word::imm(10));
                        }
                    }
                    _ => {
                        let c = gate.lock().unwrap().expect("task 1 opens the gate");
                        // SAFETY: 代役はタスクの項の中で、ゲートの番号と即値を渡す
                        unsafe {
                            seen.lock().unwrap().push(("own", GuiIsGuiTaskRaw(ctx, c)));
                            GuiPokeRaw(ctx, c);
                            AsyncFinishOk(ctx, Word::UNIT);
                        }
                    }
                }
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の語である
                let wake = unsafe { argv.add(1).read() }.bits() as i64;
                seen.lock().unwrap().push(("wake", wake));
                let c = gate.lock().unwrap().take().expect("task 1 opens the gate");
                // SAFETY: 代役はタスクの項の中で、ゲートの番号と即値を渡す。置かれた失敗は生成したコードの代わりに
                // 取り出す
                unsafe {
                    GuiAbandonRaw(ctx, c);
                    GuiWantRaw(ctx, Word::UNIT.bits() as i64);
                    let fault = on(ctx, |ctx, _| ctx.take_fault());
                    let kind = match fault {
                        Some(Fault::Raised(raised)) => raised.kind,
                        other => panic!("want_gui_raw parks {other:?}"),
                    };
                    seen.lock().unwrap().push(("want", kind));
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと`Gate`だけを使う
        let finished = unsafe { run_stands(&stands, 1, Sched::Sequential) };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(
            *seen.lock().unwrap(),
            [("own", 0), ("wake", WOKE), ("want", IO_NOT_AVAILABLE)]
        );
    }

    /// タスクが待つゲートを`GuiAbandonRaw`で放すと、内部の誤りでrunが止まる。放さない行では、待つタスクが
    /// 残ってデッドロックになる。
    #[test]
    fn abandoning_a_gate_with_a_waiter_stops_the_run() {
        let gate = Mutex::new(None);
        let stands = Stands {
            main: one(),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の語である
                match unsafe { argv.read() }.imm_value() {
                    1 => {
                        // SAFETY: エントリの外である
                        let c = unsafe { on(ctx, |_, worker| Gate(&mut worker.core).open_gate()) };
                        *gate.lock().unwrap() = Some(c);
                        // SAFETY: 代役はタスクの項の中で、即値の閉包と継続を渡し、ハンドルは行が返したものである
                        unsafe {
                            let h = AsyncStartRaw(ctx, Word::imm(2));
                            AsyncDetach(ctx, h);
                            AsyncPark(ctx, c, Word::imm(10));
                        }
                    }
                    _ => {
                        let c = gate.lock().unwrap().expect("task 1 opens the gate");
                        // SAFETY: 代役はタスクの項の中で、ゲートの番号を渡す
                        unsafe { GuiAbandonRaw(ctx, c) };
                    }
                }
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと`Gate`だけを使う
        let finished = unsafe { run_stands(&stands, 1, Sched::Sequential) };
        assert_eq!(
            finished,
            Err(RuntimeError::Fault {
                fault: RunFault::Internal("a gate is released while a task waits on it"),
                function: NATIVE_CODE.to_string(),
                at: None,
            })
        );
    }
}
