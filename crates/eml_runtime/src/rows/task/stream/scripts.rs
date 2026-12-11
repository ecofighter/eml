//! `Std.Stream`の行の本体を`eml_sched`の`Scripts`のエンジンの上で呼ぶ筋書き (docs/implementation/testing.mdの
//! 「`eml_runtime`の検証」)。`eml_enter`もエントリも通らず、項を開いて閉じる手順は`NativeExec::enter`と同じことを閉包が
//! 行うので、Miriで流せる。ファイルはOSに触れるので、テストのdriverの仮想のネットワークのストリームを読み書きする。
//! Miriは、行が`cells`に渡して記録が貸す記憶 (`RawBuf`) を、driverが操作の間に読み書きし、取り出しの行と
//! `StreamFinish`がその後で手放すことを確かめる。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(test)]
pub(in crate::rows) mod workers {
    use std::sync::{Arc, Mutex};

    use eml_heap::{Buffering, Checked, Ctx, HostRef, Owners, StdHost, Word};
    use eml_io::Clock;
    use eml_sched::cells::{self, CANCELLED, Made, OUTCOME_OK, WOKE};
    use eml_sched::config::{RunConfig, Sched};
    use eml_sched::core::WorkerCore;
    use eml_sched::exec::Halt;
    use eml_sched::job::{Entry, EntryKind, Item, Root};
    use eml_sched::policy::Standard;
    use eml_sched::script::{Enter, Scripts};
    use eml_sched::sequence::{self, Start};

    use crate::rows::task::async_::body as tasks;
    use crate::rows::task::stream::body;
    use crate::rows::task::{Aside, TaskCx};
    use crate::worker::{Current, Running};

    /// 行の本体を`cur`の項の中で呼ぶ。本体が`Err`を返したら、筋書きはpanicする。
    ///
    /// # Safety
    /// `core`と`ctx`はループが開いた項のworkerのもので、`cur`はその項である。`f`が行に渡す語は`TaskCx`の約束を守る。
    pub(in crate::rows) unsafe fn row<R>(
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

    /// 項を開く。タスクを始める項では閉包をタスクのIDへ移し戻し、閉包の即値と起こしの代わりの`WOKE`を返す。譲った後と操作から
    /// 再開する項では、操作の番号 (譲った後は0) と`Registry::resumed`の起こしを返す。
    ///
    /// # Safety
    /// `entry`はループが開いた項で、`ctx`はそのworkerの`Ctx`である。
    pub(in crate::rows) unsafe fn open(
        core: &mut WorkerCore<Standard>,
        ctx: &mut Ctx<Checked>,
        entry: &Entry,
    ) -> (i64, i64) {
        let mut cells = core.shared().lock();
        match entry.kind {
            EntryKind::Start => {
                let spawner = cells.started(entry.cell).unwrap();
                drop(cells);
                // SAFETY: 閉包は`Registry::start`がこのタスクのIDへ`share`したもので、項がその参照を持つ
                unsafe { ctx.heap_mut().transfer_back(entry.word, spawner) }.unwrap();
                (entry.word.imm_value(), WOKE)
            }
            EntryKind::ResumeIo { wake, op } => {
                (op, cells.resumed(entry.cell, wake, true).unwrap())
            }
            EntryKind::Resume { wake } => (0, cells.resumed(entry.cell, wake, false).unwrap()),
        }
    }

    /// 戻ったタスクの項の始末。預けた終わり方があれば`cells::finish`に渡し、起こしたタスクを積む。
    ///
    /// # Safety
    /// `open`と同じ。`cur`はその項のもので、預けた語はタスクのIDの下にある。
    pub(in crate::rows) unsafe fn close(
        core: &mut WorkerCore<Standard>,
        ctx: &mut Ctx<Checked>,
        cur: &mut Current,
    ) {
        let (Running::Task(cell), Some(outcome)) = (cur.kind, cur.outcome.take()) else {
            return;
        };
        let mut out = Vec::new();
        {
            // SAFETY: `Here`は`cells::finish`にだけ渡す
            let here = unsafe { core.here() };
            // SAFETY: C1: `ctx`はこのworkerの`Ctx`で、ヒープの今のworkerはタスクのIDである。C2: 預けた語は即値で
            // ある。C3: 登録表はこのrunのものである
            unsafe { cells::finish(core.shared(), &here, ctx, cell, outcome, &mut out) }.unwrap();
        }
        for run in out {
            core.schedule(run);
        }
    }

    pub(in crate::rows) fn host() -> HostRef {
        HostRef::new(Arc::new(StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )))
    }

    /// テストのdriverの仮想のネットワークで、待ち受けと接続と受けをそれぞれ受け付けで終え、接続した側と受けた側の
    /// ストリームを返す。リスナーは受けの記録から移し戻して手放す。
    ///
    /// # Safety
    /// `row`と同じく、ループが開いたタスクの項の中で、その項のworkerの核と`Ctx`で呼ぶ。
    pub(in crate::rows) unsafe fn connected(
        core: &mut WorkerCore<Standard>,
        ctx: &mut Ctx<Checked>,
    ) -> (Word, Word) {
        let id = ctx.heap().worker();
        // SAFETY: 呼ぶ側の約束。`Here`とdriverの借用は`cells`の関数にだけ渡す。C1: 項の`Ctx`と核である。C2: 渡す語は
        // 今作った文字列か、`take_made`が返したものである。C3: 登録表はこのrunのものである。C4: driverは核がrunの時計
        // から作ったテストのdriverである
        unsafe {
            let host = ctx.fresh_string("127.0.0.1");
            let listened = {
                let here = core.here();
                let mut driver = core.own_driver().unwrap();
                cells::submit_listen(
                    core.shared(),
                    &here,
                    ctx,
                    driver.as_deref_mut(),
                    id,
                    host,
                    0,
                )
                .unwrap()
                .unwrap()
            };
            let l = cells::take_made(core.shared(), ctx, listened, id, Made::Listener).unwrap();
            let port = cells::local_port(ctx, l).unwrap();
            let host = ctx.fresh_string("127.0.0.1");
            let (dialed, accepted) = {
                let here = core.here();
                let mut driver = core.own_driver().unwrap();
                let dialed = cells::submit_connect(
                    core.shared(),
                    &here,
                    ctx,
                    driver.as_deref_mut(),
                    id,
                    host,
                    port,
                )
                .unwrap()
                .unwrap();
                let accepted =
                    cells::submit_accept(core.shared(), &here, ctx, driver.as_deref_mut(), id, l)
                        .unwrap();
                (dialed, accepted)
            };
            let client = cells::take_made(core.shared(), ctx, dialed, id, Made::Stream).unwrap();
            let l = core.shared().lock().op_stream(accepted, id).unwrap();
            let server = cells::take_made(core.shared(), ctx, accepted, id, Made::Stream).unwrap();
            ctx.heap_mut().decref(l).unwrap();
            (client, server)
        }
    }

    /// 文字列か`Bytes`の語`w`の中身を読み、`w`の参照を手放す。
    ///
    /// # Safety
    /// `w`は今のIDの局所の値で、呼ぶ側はその参照を1つ渡す。
    pub(in crate::rows) unsafe fn consume(
        ctx: &mut Ctx<Checked>,
        w: Word,
        string: bool,
    ) -> Vec<u8> {
        // SAFETY: 呼ぶ側の約束。中身は手放す前に写す
        unsafe {
            let heap = ctx.heap_mut();
            let got = if string {
                (*heap.string(w).unwrap()).as_bytes().to_vec()
            } else {
                (*heap.bytes(w).unwrap()).to_vec()
            };
            heap.decref(w).unwrap();
            got
        }
    }

    /// 根のタスク1は、仮想のネットワークのストリームの対を作り、接続した側へ`StreamSubmitWrite`で書く。受けた側から
    /// `StreamSubmitReadLine`で1行を、`StreamSubmitRead`で残りを読み、何も来ない読みを`AsyncParkIoUntil`で期限つきで
    /// 待つ。最後にタスク2を始めて譲る。タスク2は自分のストリームの対の何も来ない読みを`AsyncParkIo`で待ち、タスク1が
    /// それを`AsyncCancelRaw`で取り消す。読みはまだ終わっていないので、記録に取り消しの印が立ち、タスク2は`Cancelled`で
    /// 再開する。どの操作も待ち、再開の
    /// 項はその操作の番号を受け取る。書いた`Bytes`は`StreamFinish`が、読んだ`Bytes`は`StreamTakeBytes`が、取り消した
    /// 2つの読みに貸した`Bytes`は`StreamFinish`が手放す。driverは書きと読みで貸した記憶をその場で読み書きするので、記録が
    /// その物体を生かしていなければ、Miriが解放の後の使用を見つける。
    #[test]
    fn lent_buffers_live_until_their_operations_end() {
        let handle = Mutex::new(None::<Word>);
        // 接続した側と受けた側のストリーム。語のまま持つ。ビットから作り直すとprovenanceが失われる
        let ends = Mutex::new((None::<Word>, None::<Word>));
        let child = Mutex::new(None::<Word>);
        let tokens = Mutex::new(Vec::new());
        let seen = Mutex::new(Vec::new());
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
            let park = |core: &mut WorkerCore<Standard>,
                        ctx: &mut Ctx<Checked>,
                        cur: &mut Current,
                        t: i64,
                        k: i64,
                        until: Option<i64>| {
                tokens.lock().unwrap().push(t);
                // SAFETY: 筋書きは、ループが開いた項の中で即値の継続を渡す
                unsafe {
                    row(core, ctx, cur, |cx| match until {
                        None => tasks::AsyncParkIo(cx, t, Word::imm(k)),
                        Some(ms) => tasks::AsyncParkIoUntil(cx, t, ms, Word::imm(k)),
                    })
                }
            };
            // SAFETY: 筋書きは、ループが開いた項の中で、その項のworkerの核と`Ctx`で行を呼び、即値か、項のヒープに作った
            // 物体か、行が返した語だけを渡す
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
                        let (op, wake) = open(core, ctx, &entry);
                        if let EntryKind::ResumeIo { .. } = entry.kind {
                            assert_eq!(Some(&op), tokens.lock().unwrap().last());
                        }
                        // 取り消されて再開するのは、最後の読みだけである
                        let cancelled = entry.word == Word::imm(5);
                        assert_eq!(wake, if cancelled { CANCELLED } else { WOKE });
                        // タスク2は閉包の即値2で始まり、取り消される読みを待つ
                        let step = match entry.kind {
                            EntryKind::Start if op == 2 => 20,
                            EntryKind::Start => 0,
                            _ => entry.word.imm_value(),
                        };
                        match step {
                            0 => {
                                let (client, server) = connected(core, ctx);
                                *ends.lock().unwrap() = (None, Some(server));
                                let buf = ctx.heap_mut().alloc_bytes(b"ab\ncd");
                                let t = row(core, ctx, &mut cur, |cx| {
                                    body::StreamSubmitWrite(cx, buf, client)
                                });
                                park(core, ctx, &mut cur, t, 1, None);
                            }
                            1 => {
                                let outcome =
                                    row(core, ctx, &mut cur, |cx| body::StreamOpOutcome(cx, op));
                                assert_eq!(outcome, OUTCOME_OK);
                                let client =
                                    row(core, ctx, &mut cur, |cx| body::StreamOpWriter(cx, op));
                                row(core, ctx, &mut cur, |cx| body::StreamFinish(cx, op));
                                let server = {
                                    let mut ends = ends.lock().unwrap();
                                    ends.0 = Some(client);
                                    ends.1.take().unwrap()
                                };
                                let t = row(core, ctx, &mut cur, |cx| {
                                    body::StreamSubmitReadLine(cx, server)
                                });
                                park(core, ctx, &mut cur, t, 2, None);
                            }
                            2 => {
                                let server =
                                    row(core, ctx, &mut cur, |cx| body::StreamOpReader(cx, op));
                                let line =
                                    row(core, ctx, &mut cur, |cx| body::StreamTakeLine(cx, op));
                                seen.lock().unwrap().push(consume(ctx, line, true));
                                let buf = ctx.heap_mut().alloc_bytes_room(16);
                                let t = row(core, ctx, &mut cur, |cx| {
                                    body::StreamSubmitRead(cx, buf, server)
                                });
                                park(core, ctx, &mut cur, t, 3, None);
                            }
                            3 => {
                                let server =
                                    row(core, ctx, &mut cur, |cx| body::StreamOpReader(cx, op));
                                let bytes =
                                    row(core, ctx, &mut cur, |cx| body::StreamTakeBytes(cx, op));
                                seen.lock().unwrap().push(consume(ctx, bytes, false));
                                let buf = ctx.heap_mut().alloc_bytes_room(16);
                                let t = row(core, ctx, &mut cur, |cx| {
                                    body::StreamSubmitRead(cx, buf, server)
                                });
                                park(core, ctx, &mut cur, t, 4, Some(5));
                            }
                            4 => {
                                let outcome =
                                    row(core, ctx, &mut cur, |cx| body::StreamOpOutcome(cx, op));
                                // 期限の取り消しで終わった読みの番号は1である
                                assert_eq!(outcome, 1);
                                let server =
                                    row(core, ctx, &mut cur, |cx| body::StreamOpReader(cx, op));
                                row(core, ctx, &mut cur, |cx| body::StreamFinish(cx, op));
                                let client = ends.lock().unwrap().0.take().unwrap();
                                ctx.heap_mut().decref(server).unwrap();
                                ctx.heap_mut().decref(client).unwrap();
                                // タスク2を始めて譲る。タスク2が読みを待ってから、タスク1がそれを取り消す
                                let h = row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncStartRaw(cx, Word::imm(2))
                                });
                                *child.lock().unwrap() = Some(h);
                                row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncReady(cx, Word::imm(6))
                                });
                            }
                            20 => {
                                // タスク2のストリームは自分のIDの物体である。待つ読みにはデータが来ないので、取り消しの
                                // mailは読みが終わる前に取られ、記録に取り消しの印が立つ
                                let (client, server) = connected(core, ctx);
                                ends.lock().unwrap().0 = Some(client);
                                let buf = ctx.heap_mut().alloc_bytes_room(16);
                                let t = row(core, ctx, &mut cur, |cx| {
                                    body::StreamSubmitRead(cx, buf, server)
                                });
                                park(core, ctx, &mut cur, t, 5, None);
                            }
                            6 => {
                                let h = child.lock().unwrap().take().unwrap();
                                row(core, ctx, &mut cur, |cx| tasks::AsyncCancelRaw(cx, h));
                                row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncFinishOk(cx, Word::UNIT)
                                });
                            }
                            5 => {
                                let server =
                                    row(core, ctx, &mut cur, |cx| body::StreamOpReader(cx, op));
                                // 取り消しを頼んだ記録の誤りは投げない。`row`は投げる行でpanicする
                                row(core, ctx, &mut cur, |cx| body::StreamFinish(cx, op));
                                let client = ends.lock().unwrap().0.take().unwrap();
                                ctx.heap_mut().decref(server).unwrap();
                                ctx.heap_mut().decref(client).unwrap();
                                row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncFinishOk(cx, Word::UNIT)
                                });
                            }
                            other => panic!("no step {other}"),
                        }
                        close(core, ctx, &mut cur);
                    }
                    Item::Job(_) => panic!("no job is forked"),
                }
            }
            Ok::<(), Halt>(())
        };
        let scripts: Vec<Box<Enter<'_, Checked, Standard>>> = vec![Box::new(
            |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item| enter(core, ctx, item),
        )];
        let scripts = Scripts::new(|_| Standard::of(Sched::InOrder, 0), scripts);
        let config = RunConfig::new(Clock::virtual_time());
        let host = host();
        // SAFETY: 筋書きは`cells`と核を、ループが開いた項の中で、その項の`Ctx`と核と、即値か行が返した語だけで使う。
        // driverは渡さないので、runの仮想の時計が作るテストのdriverである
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
        assert_eq!(*seen.lock().unwrap(), [b"ab\n".to_vec(), b"cd".to_vec()]);
        assert_eq!(tokens.lock().unwrap().len(), 5);
    }

    /// 根のタスク1がタスク2を始めて譲る。タスク2は仮想のネットワークのストリームの対を作り、受けた側の何も来ない読みを
    /// `AsyncParkIo`で待つ。継続は接続した側のストリームである。タスク1は再開すると、ハンドルを手放し、`exit`のように
    /// `Control`に終了コードを書いて止まる。`exit`が捨てたrunは、workerが`Ctx`を返す前にdriverを静止させて落とし、
    /// 登録表には触れない。貸したbufferはヒープとともに落ちる (docs/spec/scheduler.mdの「runの終わり」)。driverが
    /// 記憶をまだ借りている間にヒープを落とせば、Miriが解放の後の使用を見つける。`exit`のrunはcensusをしない。
    #[test]
    fn a_lent_buffer_in_flight_at_an_exit_is_released() {
        let handle = Mutex::new(None::<Word>);
        let child = Mutex::new(None::<Word>);
        let parked = Mutex::new(false);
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
                        let h = row(core, ctx, &mut cur, |cx| {
                            tasks::AsyncRootStart(cx, Word::imm(1))
                        });
                        *handle.lock().unwrap() = Some(h);
                    }
                    Item::Root(Root::Result) => panic!("the run ends by its exit"),
                    Item::Entry(entry) => {
                        let (op, wake) = open(core, ctx, &entry);
                        assert_eq!(wake, WOKE);
                        match (entry.kind, op) {
                            (EntryKind::Start, 1) => {
                                let h = row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncStartRaw(cx, Word::imm(2))
                                });
                                *child.lock().unwrap() = Some(h);
                                row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncReady(cx, Word::imm(6))
                                });
                            }
                            (EntryKind::Start, 2) => {
                                let (client, server) = connected(core, ctx);
                                let buf = ctx.heap_mut().alloc_bytes_room(16);
                                let t = row(core, ctx, &mut cur, |cx| {
                                    body::StreamSubmitRead(cx, buf, server)
                                });
                                row(core, ctx, &mut cur, |cx| tasks::AsyncParkIo(cx, t, client));
                                *parked.lock().unwrap() = true;
                            }
                            (EntryKind::Resume { .. }, _) => {
                                assert!(*parked.lock().unwrap());
                                let h = child.lock().unwrap().take().unwrap();
                                ctx.heap_mut().decref(h).unwrap();
                                // `exit`の行と同じく終了コードを書いて止まる。根のハンドルは`Control`が終わりを
                                // 持つので、runの終わりが落とす
                                ctx.heap().control().exit(3);
                                return Err(Halt::Stopped);
                            }
                            other => panic!("no step {other:?}"),
                        }
                        close(core, ctx, &mut cur);
                    }
                    Item::Job(_) => panic!("no job is forked"),
                }
            }
            Ok::<(), Halt>(())
        };
        let scripts: Vec<Box<Enter<'_, Checked, Standard>>> = vec![Box::new(
            |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item| enter(core, ctx, item),
        )];
        let scripts = Scripts::new(|_| Standard::of(Sched::InOrder, 0), scripts);
        let control = Arc::new(eml_heap::Control::new(eml_heap::Limits::default()));
        let config = RunConfig::new(Clock::virtual_time()).with_control(Arc::clone(&control));
        let host = host();
        // SAFETY: 筋書きは`cells`と核を、ループが開いた項の中で、その項の`Ctx`と核と、即値か行が返した語だけで使う。
        // driverは渡さないので、runの仮想の時計が作るテストのdriverである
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
        // 止まりは筋書きの`Halt`で、終了コードは`Control`にある
        assert_eq!(
            outcome.stop.map(|stop| stop.cause),
            Some(eml_sched::run::Cause::Halt)
        );
        assert_eq!(control.exit_code(), Some(3));
        // ヒープは、driverを落とした後のここで落ちる
        for retiree in outcome.retired {
            drop(retiree.retired.expect("the worker keeps its context"));
        }
    }
}
