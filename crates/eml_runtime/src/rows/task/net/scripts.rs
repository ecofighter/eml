//! `Std.Net`の行の本体を`eml_sched`の`Scripts`のエンジンの上で呼ぶ筋書き (docs/implementation/testing.mdの
//! 「`eml_runtime`の検証」)。`eml_enter`もエントリも通らないので、Miriで流せる。ソケットはテストのdriverの仮想の
//! ネットワークのものである。Miriは、行が`cells`に渡して記録が貸す記憶 (`RawBuf`) を、driverが操作の間に読み書きし、
//! 取り出しの行と`NetFinish`がその後で手放すことと、受け付けの行がハンドルを記録に移して戻すことを確かめる。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(test)]
mod workers {
    use std::sync::Mutex;

    use eml_heap::{Checked, Ctx, Owners, Word};
    use eml_io::Clock;
    use eml_sched::cells::{OUTCOME_OK, WOKE};
    use eml_sched::config::{RunConfig, Sched};
    use eml_sched::core::WorkerCore;
    use eml_sched::exec::Halt;
    use eml_sched::job::{EntryKind, Item, Root};
    use eml_sched::policy::Standard;
    use eml_sched::script::{Enter, Scripts};
    use eml_sched::sequence::{self, Start};

    use crate::rows::task::async_::body as tasks;
    use crate::rows::task::net::body;
    use crate::rows::task::stream::scripts::workers::{close, consume, host, open, row};
    use crate::worker::{Current, Running};

    /// 根のタスク1は、`NetSubmitListen`で待ち受け、`NetSubmitConnect`で接続し、`NetSubmitAccept`で受ける。接続した側
    /// から`NetSubmitWrite`で書き、書きの向きを`NetSubmitShutdownWrite`で閉じ、受けた側のNagleのアルゴリズムを
    /// `NetSubmitSetNodelay`で切る。受けた側から`NetSubmitReadLine`で1行を、`NetSubmitRead`で残りとEOFを読む。どの
    /// 操作も`AsyncParkIo`で待ち、再開の項はその操作の番号を受け取る。受けに渡したリスナーと、書きと読みと制御に
    /// 渡したストリームは、記録から移し戻す。driverは書きと読みで貸した記憶をその場で読み書きするので、記録がその物体を
    /// 生かしていなければ、Miriが解放の後の使用を見つける。
    #[test]
    fn handles_and_lent_buffers_return_from_their_records() {
        let handle = Mutex::new(None::<Word>);
        // リスナー、接続した側、受けた側。語のまま持つ。ビットから作り直すとprovenanceが失われる
        let ends = Mutex::new([None::<Word>; 3]);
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
                        k: i64| {
                tokens.lock().unwrap().push(t);
                // SAFETY: 筋書きは、ループが開いた項の中で即値の継続を渡す
                unsafe { row(core, ctx, cur, |cx| tasks::AsyncParkIo(cx, t, Word::imm(k))) }
            };
            let end = |i: usize| ends.lock().unwrap()[i].take().unwrap();
            let keep = |i: usize, w: Word| ends.lock().unwrap()[i] = Some(w);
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
                        assert_eq!(wake, WOKE);
                        let step = match entry.kind {
                            EntryKind::Start => 0,
                            _ => {
                                assert_eq!(Some(&op), tokens.lock().unwrap().last());
                                entry.word.imm_value()
                            }
                        };
                        match step {
                            0 => {
                                let h = ctx.fresh_string("127.0.0.1");
                                let t =
                                    row(core, ctx, &mut cur, |cx| body::NetSubmitListen(cx, h, 0));
                                park(core, ctx, &mut cur, t, 1);
                            }
                            1 => {
                                let l =
                                    row(core, ctx, &mut cur, |cx| body::NetTakeListener(cx, op));
                                let port =
                                    row(core, ctx, &mut cur, |cx| body::NetLocalPort(cx.ctx, l));
                                keep(0, l);
                                let h = ctx.fresh_string("127.0.0.1");
                                let t = row(core, ctx, &mut cur, |cx| {
                                    body::NetSubmitConnect(cx, h, port)
                                });
                                park(core, ctx, &mut cur, t, 2);
                            }
                            2 => {
                                let c = row(core, ctx, &mut cur, |cx| body::NetTakeStream(cx, op));
                                keep(1, c);
                                let l = end(0);
                                let t = row(core, ctx, &mut cur, |cx| body::NetSubmitAccept(cx, l));
                                park(core, ctx, &mut cur, t, 3);
                            }
                            3 => {
                                let l = row(core, ctx, &mut cur, |cx| body::NetOpListener(cx, op));
                                let s = row(core, ctx, &mut cur, |cx| body::NetTakeStream(cx, op));
                                ctx.heap_mut().decref(l).unwrap();
                                let peer =
                                    row(core, ctx, &mut cur, |cx| body::NetPeerAddr(cx.ctx, s));
                                seen.lock()
                                    .unwrap()
                                    .push(consume(ctx, peer, true).starts_with(b"127.0.0.1:"));
                                keep(2, s);
                                let buf = ctx.heap_mut().alloc_bytes(b"ab\ncd");
                                let c = end(1);
                                let t =
                                    row(core, ctx, &mut cur, |cx| body::NetSubmitWrite(cx, buf, c));
                                park(core, ctx, &mut cur, t, 4);
                            }
                            4 => {
                                let outcome =
                                    row(core, ctx, &mut cur, |cx| body::NetOpOutcome(cx, op));
                                assert_eq!(outcome, OUTCOME_OK);
                                let c = row(core, ctx, &mut cur, |cx| body::NetOpStream(cx, op));
                                row(core, ctx, &mut cur, |cx| body::NetFinish(cx, op));
                                let t = row(core, ctx, &mut cur, |cx| {
                                    body::NetSubmitShutdownWrite(cx, c)
                                });
                                park(core, ctx, &mut cur, t, 5);
                            }
                            5 => {
                                let c = row(core, ctx, &mut cur, |cx| body::NetOpStream(cx, op));
                                row(core, ctx, &mut cur, |cx| body::NetFinish(cx, op));
                                keep(1, c);
                                let s = end(2);
                                let t = row(core, ctx, &mut cur, |cx| {
                                    body::NetSubmitSetNodelay(cx, 1, s)
                                });
                                park(core, ctx, &mut cur, t, 6);
                            }
                            6 => {
                                let done = row(core, ctx, &mut cur, |cx| body::NetOpDone(cx, op));
                                assert_eq!(done, 1);
                                let s = row(core, ctx, &mut cur, |cx| body::NetOpStream(cx, op));
                                row(core, ctx, &mut cur, |cx| body::NetFinish(cx, op));
                                let t =
                                    row(core, ctx, &mut cur, |cx| body::NetSubmitReadLine(cx, s));
                                park(core, ctx, &mut cur, t, 7);
                            }
                            7 => {
                                let s = row(core, ctx, &mut cur, |cx| body::NetOpStream(cx, op));
                                let line = row(core, ctx, &mut cur, |cx| body::NetTakeLine(cx, op));
                                seen.lock()
                                    .unwrap()
                                    .push(consume(ctx, line, true) == b"ab\n");
                                let buf = ctx.heap_mut().alloc_bytes_room(16);
                                let t =
                                    row(core, ctx, &mut cur, |cx| body::NetSubmitRead(cx, buf, s));
                                park(core, ctx, &mut cur, t, 8);
                            }
                            8 | 9 => {
                                let s = row(core, ctx, &mut cur, |cx| body::NetOpStream(cx, op));
                                let bytes =
                                    row(core, ctx, &mut cur, |cx| body::NetTakeBytes(cx, op));
                                let got = consume(ctx, bytes, false);
                                if step == 8 {
                                    seen.lock().unwrap().push(got == b"cd");
                                    let buf = ctx.heap_mut().alloc_bytes_room(16);
                                    let t = row(core, ctx, &mut cur, |cx| {
                                        body::NetSubmitRead(cx, buf, s)
                                    });
                                    park(core, ctx, &mut cur, t, 9);
                                } else {
                                    // 接続した側が書きの向きを閉じたので、最後の読みはEOFで何も足さない
                                    seen.lock().unwrap().push(got.is_empty());
                                    ctx.heap_mut().decref(s).unwrap();
                                    ctx.heap_mut().decref(end(1)).unwrap();
                                    row(core, ctx, &mut cur, |cx| {
                                        tasks::AsyncFinishOk(cx, Word::UNIT)
                                    });
                                }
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
        assert_eq!(*seen.lock().unwrap(), [true; 4]);
        assert_eq!(tokens.lock().unwrap().len(), 9);
    }
}
