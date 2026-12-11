//! `Std.Chan`の行の本体を`eml_sched`の`Scripts`のエンジンの上で呼ぶ筋書き (docs/implementation/testing.mdの
//! 「`eml_runtime`の検証」)。`eml_enter`もエントリも通らず、項を開いて閉じる手順は`NativeExec::enter`と同じことを閉包が
//! 行うので、Miriで流せる。Miriは、行が`cells`とヒープに渡す語と借用と、workerのスレッドの間を移る品物を確かめる。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(test)]
mod workers {
    use std::sync::{Arc, Mutex};

    use eml_heap::{Buffering, Checked, Control, Ctx, HostRef, Limits, Owners, StdHost, Word};
    use eml_io::Clock;
    use eml_sched::cells::{self, WOKE};
    use eml_sched::config::{RunConfig, Sched};
    use eml_sched::core::WorkerCore;
    use eml_sched::exec::Halt;
    use eml_sched::job::{Entry, EntryKind, Item, Root};
    use eml_sched::policy::Standard;
    use eml_sched::script::{Enter, Scripts};
    use eml_sched::sequence::{self, Start};

    use crate::rows::task::async_::body as tasks;
    use crate::rows::task::chan::body;
    use crate::rows::task::{Aside, TaskCx};
    use crate::worker::{Current, Running};

    /// 行の本体を`cur`の項の中で呼ぶ。本体が`Err`を返したら、筋書きはpanicする。
    ///
    /// # Safety
    /// `core`と`ctx`はループが開いた項のworkerのもので、`cur`はその項である。`f`が行に渡す語は`TaskCx`の約束を守る。
    unsafe fn row<R>(
        core: &mut WorkerCore<Standard>,
        ctx: &mut Ctx<Checked>,
        cur: &mut Current,
        f: impl FnOnce(&mut TaskCx<'_, Checked>) -> Result<R, Aside>,
    ) -> R {
        let mut cx = TaskCx {
            core,
            ctx,
            cur,
            spent: false,
            drivers: eml_sched::driver::DriverKind::Virtual,
            marked: &mut 0,
        };
        match f(&mut cx) {
            Ok(r) => r,
            Err(Aside::Fault(fault)) => panic!("a row fails: {fault}"),
            Err(Aside::Raise(_)) => panic!("a row raises"),
            Err(Aside::Carried { .. }) => panic!("a row raises a carried panic"),
        }
    }

    /// 項を開く。タスクを始める項では閉包をタスクのIDへ移し戻して、その即値の値を返す。再開する項では
    /// `Registry::resumed`の起こしを返す。
    ///
    /// # Safety
    /// `entry`はループが開いた項で、`ctx`はそのworkerの`Ctx`である。
    unsafe fn open(core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, entry: &Entry) -> i64 {
        let mut cells = core.shared().lock();
        match entry.kind {
            EntryKind::Start => {
                let spawner = cells.started(entry.cell).unwrap();
                drop(cells);
                // SAFETY: 閉包は`Registry::start`がこのタスクのIDへ`share`したもので、項がその参照を持つ
                unsafe { ctx.heap_mut().transfer_back(entry.word, spawner) }.unwrap();
                entry.word.imm_value()
            }
            EntryKind::Resume { wake } => cells.resumed(entry.cell, wake, false).unwrap(),
            EntryKind::ResumeIo { .. } => panic!("no task waits for an operation"),
        }
    }

    /// 戻ったタスクの項の始末。預けた終わり方があれば`cells::finish`に渡し、起こしたタスクを積む。
    ///
    /// # Safety
    /// `open`と同じ。`cur`はその項のもので、預けた語はタスクのIDの下にある。
    unsafe fn close(core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, cur: &mut Current) {
        assert!(cur.hold.is_none(), "a channel reservation is left");
        let (Running::Task(cell), Some(outcome)) = (cur.kind, cur.outcome.take()) else {
            return;
        };
        let mut out = Vec::new();
        {
            // SAFETY: `Here`は`cells::finish`にだけ渡す
            let here = unsafe { core.here() };
            // SAFETY: C1: `ctx`はこのworkerの`Ctx`で、ヒープの今のworkerはタスクのIDである。C2: 預けた語はタスクの
            // IDの下の即値である。C3: 登録表はこのrunのものである
            unsafe { cells::finish(core.shared(), &here, ctx, cell, outcome, &mut out) }.unwrap();
        }
        for run in out {
            core.schedule(run);
        }
    }

    fn host() -> HostRef {
        HostRef::new(Arc::new(StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )))
    }

    /// 文字列`text`を1つの欄に持つ、新しい`lin`のデータの物体。
    fn boxed(ctx: &mut Ctx<Checked>, text: &str) -> Word {
        let s = ctx.fresh_string(text);
        // SAFETY: ヒープを入れ替えず、`Ctx`の語にも触れない。`w`は今作った1つの欄を持つ物体で、欄は文字列の参照を
        // 受け取る
        unsafe {
            let w = ctx.heap_mut().alloc_data(0, 1, 0, true);
            ctx.heap_mut()
                .set_field(w, eml_heap::layout::data_first(1, false), s)
                .unwrap();
            w
        }
    }

    /// `boxed`が作った物体`w`の文字列を読み、`w`の参照を手放す。
    ///
    /// # Safety
    /// `w`は`boxed`が作った生きている物体で、今のIDの局所の値である。呼ぶ側はその参照を1つ渡す。
    unsafe fn unbox(ctx: &mut Ctx<Checked>, w: Word) -> String {
        // SAFETY: 呼ぶ側の約束。欄は文字列で、物体を手放す前に読む
        unsafe {
            let s = ctx
                .heap()
                .field(w, eml_heap::layout::data_first(1, false))
                .unwrap();
            let text = (*ctx.heap().string(s).unwrap()).to_owned();
            ctx.heap_mut().decref(w).unwrap();
            text
        }
    }

    /// 2つのworkerの筋書き。`main`は容量1のchannelを作り、`AsyncRootStart`で根のタスク1をworker 0に始める。タスク1は
    /// `AsyncStartRaw`でタスク2を始め、持ち主はworker 1になる。タスク1は品物の物体をworker 0のヒープに作って
    /// `ChanReserveSend`と`ChanPushRaw`で積み、タスク2の終わりを待つ。タスク2はworker 1で`ChanReserveRecv`を呼び、
    /// まだ積まれていなければ`AsyncParkRecv`で待ってやり直す。`ChanPopRaw`で受け取った物体を読んで手放し、
    /// `ChanCloseRaw`で閉じる。品物は`lin`の物体で、その下の文字列はrc 1である。そのため預けると、どちらにも印は
    /// 付かず、所有者がchannelの預かるIDに移る。受け取りが今のIDへ移し戻さなければ、検査モードの`decref`が
    /// `WrongOwner`で落ちる (docs/spec/object-model.mdの「`share`」)。印は0である。Miriは、`Depot::publish`の所有者の
    /// 移し替えと`Depot::receive`の移し戻しと、ほかのworkerのヒープの物体の解放を見る。
    #[test]
    fn an_item_crosses_two_workers() {
        let chan = Mutex::new(None::<i64>);
        // ハンドルは語のまま持つ。ビットから作り直すとprovenanceが失われる
        let (root, child) = (Mutex::new(None::<Word>), Mutex::new(None::<Word>));
        let seen = Mutex::new(Vec::new());
        // タスク2の受け取り。0なら受け取って閉じ、1なら待つ
        let receive = |core: &mut WorkerCore<Standard>,
                       ctx: &mut Ctx<Checked>,
                       cur: &mut Current,
                       yields: i64| {
            let c = chan.lock().unwrap().unwrap();
            // SAFETY: 筋書きは、ループが開いた項の中で、即値の継続を渡す。受け取った物体は今のIDの局所の値である
            unsafe {
                match row(core, ctx, cur, |cx| body::ChanReserveRecv(cx, c, yields)) {
                    0 => {
                        let x = row(core, ctx, cur, |cx| body::ChanPopRaw(cx, c));
                        seen.lock().unwrap().push((core.index(), unbox(ctx, x)));
                        row(core, ctx, cur, |cx| body::ChanCloseRaw(cx, c));
                        row(core, ctx, cur, |cx| tasks::AsyncFinishOk(cx, Word::UNIT));
                    }
                    1 => row(core, ctx, cur, |cx| {
                        tasks::AsyncParkRecv(cx, c, Word::imm(61))
                    }),
                    r => panic!("a receive answers {r}"),
                }
            }
        };
        let enter = |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item: Item| {
            let kind = match &item {
                Item::Root(root) => Running::Root(*root),
                Item::Entry(entry) => Running::Task(entry.cell),
                Item::Job(job) => Running::Job(job.done),
            };
            let mut cur = Current {
                kind,
                outcome: None,
                hold: None,
                rooted: false,
            };
            // SAFETY: 筋書きは、ループが開いた項の中で、その項のworkerの核と`Ctx`で行を呼び、即値か、項のヒープに作った
            // 物体か、行が返した語だけを渡す
            unsafe {
                match item {
                    Item::Root(Root::Main) => {
                        let c = row(core, ctx, &mut cur, |cx| body::ChanNewRaw(cx, 1));
                        *chan.lock().unwrap() = Some(c);
                        let h = row(core, ctx, &mut cur, |cx| {
                            tasks::AsyncRootStart(cx, Word::imm(1))
                        });
                        *root.lock().unwrap() = Some(h);
                    }
                    Item::Root(Root::Result) => {
                        let h = root.lock().unwrap().take().unwrap();
                        let value = row(core, ctx, &mut cur, |cx| tasks::AsyncRootResult(cx, h));
                        assert_eq!(value, Word::UNIT);
                    }
                    Item::Entry(entry) => {
                        let got = open(core, ctx, &entry);
                        match (entry.kind, got) {
                            (EntryKind::Start, 1) => {
                                let c = chan.lock().unwrap().unwrap();
                                let h = row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncStartRaw(cx, Word::imm(2))
                                });
                                *child.lock().unwrap() = Some(h);
                                let r =
                                    row(core, ctx, &mut cur, |cx| body::ChanReserveSend(cx, c, 1));
                                assert_eq!(r, 0);
                                let x = boxed(ctx, "crossed");
                                row(core, ctx, &mut cur, |cx| body::ChanPushRaw(cx, x, c));
                                let t = row(core, ctx, &mut cur, |cx| tasks::AsyncTaskCell(cx, h));
                                row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncPark(cx, t, Word::imm(60))
                                });
                            }
                            (EntryKind::Start, _) => receive(core, ctx, &mut cur, 1),
                            (EntryKind::Resume { .. }, wake) => {
                                assert_eq!(wake, WOKE);
                                if entry.word == Word::imm(61) {
                                    receive(core, ctx, &mut cur, 0);
                                } else {
                                    let h = child.lock().unwrap().take().unwrap();
                                    let value = row(core, ctx, &mut cur, |cx| {
                                        tasks::AsyncTakeResult(cx, h)
                                    });
                                    assert_eq!(value, Word::UNIT);
                                    row(core, ctx, &mut cur, |cx| {
                                        tasks::AsyncFinishOk(cx, Word::UNIT)
                                    });
                                }
                            }
                            (EntryKind::ResumeIo { .. }, _) => {
                                panic!("no task waits for an operation")
                            }
                        }
                        close(core, ctx, &mut cur);
                    }
                    Item::Job(_) => panic!("no job is forked"),
                }
            }
            Ok::<(), Halt>(())
        };
        let scripts: Vec<Box<Enter<'_, Checked, Standard>>> = vec![
            Box::new(
                |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item| {
                    enter(core, ctx, item)
                },
            ),
            Box::new(
                |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item| {
                    enter(core, ctx, item)
                },
            ),
        ];
        let scripts = Scripts::new(|_| Standard::of(Sched::InOrder, 0), scripts);
        let config =
            RunConfig::new(Clock::virtual_time()).with_control(Arc::new(Control::new(Limits {
                workers: 2,
                ..Limits::default()
            })));
        let host = host();
        // SAFETY: 筋書きは`cells`と核を、ループが開いた項の中で、その項の`Ctx`と核と、即値か行が返した語だけで使う。
        // driverは渡さない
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
        let mut shared = 0;
        for retiree in outcome.retired {
            let mut ctx = retiree.retired.expect("the worker keeps its context");
            assert_eq!(ctx.check_invariants(), Ok(()));
            assert!(ctx.leaks().is_empty(), "{:?}", ctx.leaks());
            shared += ctx.heap().stats().shared;
        }
        assert_eq!(shared, 0);
        assert_eq!(*seen.lock().unwrap(), [(1, "crossed".to_owned())]);
    }
}
