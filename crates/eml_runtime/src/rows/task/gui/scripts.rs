//! `Std.Gui`のゲートの行の本体と、固定したタスクを始める行の本体を、`eml_sched`の`Scripts`のエンジンの上で呼ぶ筋書き
//! (docs/implementation/testing.mdの「`eml_runtime`の検証」)。`eml_enter`もエントリも通らないので、Miriで流せる。Miriは、
//! 行が`Gate`を通して核と登録表に渡す借用と、分かれた席のメインのworkerへ置いた閉包の持ち主の移り方を確かめる。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(test)]
mod workers {
    use std::sync::Mutex;

    use eml_heap::{Checked, Ctx, Owners, Word};
    use eml_io::Clock;
    use eml_sched::cells::WOKE;
    use eml_sched::config::{RunConfig, Sched, Seat};
    use eml_sched::core::WorkerCore;
    use eml_sched::exec::Halt;
    use eml_sched::job::{EntryKind, Item, Root};
    use eml_sched::policy::Standard;
    use eml_sched::script::{Enter, Scripts};
    use eml_sched::sequence::{self, Start};

    use crate::gate::Gate;
    use crate::rows::task::async_::body as tasks;
    use crate::rows::task::gui::body;
    use crate::rows::task::stream::scripts::workers::{close, host, open, row};
    use crate::worker::{Current, Running};

    /// 項を開いた`Current`。
    fn current(item: &Item) -> Current {
        let kind = match item {
            Item::Root(root) => Running::Root(*root),
            Item::Entry(entry) => Running::Task(entry.cell),
            Item::Job(job) => Running::Job(job.done),
        };
        Current {
            kind,
            outcome: None,
            hold: None,
            rooted: false,
        }
    }

    /// `scripts`を`seat`の席の1つのworkerのrunで流し、止まらなかったことと、どの`Ctx`にも何も残らないことを確かめる。
    ///
    /// # Safety
    /// 筋書きは`cells`と核を、ループが開いた項の中で、その項の`Ctx`と核と、即値か行が返した語だけで使う。
    unsafe fn ran(scripts: Vec<Box<Enter<'_, Checked, Standard>>>, seat: Seat) {
        let scripts = Scripts::new(|_| Standard::of(Sched::InOrder, 0), scripts);
        let mut config = RunConfig::new(Clock::virtual_time());
        config.seat = seat;
        let host = host();
        // SAFETY: 呼ぶ側の約束。driverは渡さない
        let outcome = unsafe {
            sequence::run(
                &scripts,
                Start {
                    owners: &Owners::new(),
                    host: &host,
                    config: &config,
                    driver: None,
                    session: None,
                },
            )
        };
        assert!(outcome.stop.is_none(), "{:?}", outcome.stop);
        for retiree in outcome.retired {
            let mut ctx = retiree.retired.expect("the worker keeps its context");
            assert_eq!(ctx.check_invariants(), Ok(()));
            assert!(ctx.leaks().is_empty(), "{:?}", ctx.leaks());
        }
    }

    /// 分かれた席で、worker 0の根のタスク1は`AsyncStartMainRaw`でタスク2をメインのworkerに置く。タスク2は
    /// `AsyncStartRaw`で固定を引き継ぐタスク3を、`AsyncStartOffMainRaw`で固定しないタスク4を置く。3はメインの
    /// workerで、4はworker 0で動く (docs/spec/native.mdの「メインのworker」)。
    #[test]
    fn a_pinned_start_places_its_task_on_the_main_worker() {
        let handle = Mutex::new(None::<Word>);
        let ran_on = Mutex::new(Vec::new());
        let enter = |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item: Item| {
            let mut cur = current(&item);
            // SAFETY: 筋書きは、ループが開いた項の中で、その項のworkerの核と`Ctx`で行を呼び、即値か行が返した語だけを
            // 渡す
            unsafe {
                match item {
                    Item::Root(Root::Main) => {
                        let h = row(core, ctx, &mut cur, |cx| {
                            tasks::AsyncRootStart(cx, Word::imm(1))
                        });
                        *handle.lock().unwrap() = Some(h);
                    }
                    Item::Root(Root::Result) => {
                        let h = handle.lock().unwrap().take().unwrap();
                        let value = row(core, ctx, &mut cur, |cx| tasks::AsyncRootResult(cx, h));
                        assert_eq!(value, Word::UNIT);
                    }
                    Item::Entry(entry) => {
                        let (g, _) = open(core, ctx, &entry);
                        assert_eq!(entry.kind, EntryKind::Start);
                        ran_on.lock().unwrap().push((g, core.index()));
                        let mut handles = Vec::new();
                        if g == 1 {
                            handles.push(row(core, ctx, &mut cur, |cx| {
                                tasks::AsyncStartMainRaw(cx, Word::imm(2))
                            }));
                        }
                        if g == 2 {
                            handles.push(row(core, ctx, &mut cur, |cx| {
                                tasks::AsyncStartRaw(cx, Word::imm(3))
                            }));
                            handles.push(row(core, ctx, &mut cur, |cx| {
                                tasks::AsyncStartOffMainRaw(cx, Word::imm(4))
                            }));
                        }
                        for h in handles {
                            row(core, ctx, &mut cur, |cx| tasks::AsyncDetach(cx, h));
                        }
                        row(core, ctx, &mut cur, |cx| {
                            tasks::AsyncFinishOk(cx, Word::UNIT)
                        });
                        close(core, ctx, &mut cur);
                    }
                    Item::Job(_) => panic!("no job is forked"),
                }
            }
            Ok::<(), Halt>(())
        };
        // SAFETY: 筋書きは上の約束を守る
        unsafe { ran(vec![Box::new(enter), Box::new(enter)], Seat::Separate) };
        let mut ran_on = ran_on.into_inner().unwrap();
        ran_on.sort();
        assert_eq!(ran_on, [(1, 0), (2, 1), (3, 1), (4, 0)]);
    }

    /// 根のタスク1は`Gate`で開いたゲートを`AsyncPark`で待つ。タスク2は`GuiIsGuiTaskRaw`で偽を受け取り、`GuiPokeRaw`で
    /// 知らせる。再開したタスク1は`GuiAbandonRaw`でゲートを放す。
    #[test]
    fn a_poked_gate_resumes_its_waiter() {
        let (handle, gate) = (Mutex::new(None::<Word>), Mutex::new(None));
        let seen = Mutex::new(Vec::new());
        let enter = |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item: Item| {
            let mut cur = current(&item);
            // SAFETY: 上の筋書きと同じ
            unsafe {
                match item {
                    Item::Root(Root::Main) => {
                        let h = row(core, ctx, &mut cur, |cx| {
                            tasks::AsyncRootStart(cx, Word::imm(1))
                        });
                        *handle.lock().unwrap() = Some(h);
                    }
                    Item::Root(Root::Result) => {
                        let h = handle.lock().unwrap().take().unwrap();
                        row(core, ctx, &mut cur, |cx| tasks::AsyncRootResult(cx, h));
                    }
                    Item::Entry(entry) => {
                        let (g, wake) = open(core, ctx, &entry);
                        match (entry.kind, g) {
                            (EntryKind::Start, 1) => {
                                let c = Gate(core).open_gate();
                                *gate.lock().unwrap() = Some(c);
                                let h = row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncStartRaw(cx, Word::imm(2))
                                });
                                row(core, ctx, &mut cur, |cx| tasks::AsyncDetach(cx, h));
                                row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncPark(cx, c, Word::imm(30))
                                });
                            }
                            (EntryKind::Start, _) => {
                                let c = gate.lock().unwrap().unwrap();
                                let own =
                                    row(core, ctx, &mut cur, |cx| body::GuiIsGuiTaskRaw(cx, c));
                                seen.lock().unwrap().push(("own", own));
                                row(core, ctx, &mut cur, |cx| body::GuiPokeRaw(cx, c));
                                row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncFinishOk(cx, Word::UNIT)
                                });
                            }
                            (EntryKind::Resume { .. }, _) => {
                                seen.lock().unwrap().push(("wake", wake));
                                let c = gate.lock().unwrap().take().unwrap();
                                row(core, ctx, &mut cur, |cx| body::GuiAbandonRaw(cx, c));
                                row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncFinishOk(cx, Word::UNIT)
                                });
                            }
                            (EntryKind::ResumeIo { .. }, _) => panic!("no operation is waited"),
                        }
                        close(core, ctx, &mut cur);
                    }
                    Item::Job(_) => panic!("no job is forked"),
                }
            }
            Ok::<(), Halt>(())
        };
        // SAFETY: 筋書きは上の約束を守る
        unsafe { ran(vec![Box::new(enter)], Seat::Merged) };
        assert_eq!(*seen.lock().unwrap(), [("own", 0), ("wake", WOKE)]);
    }
}
