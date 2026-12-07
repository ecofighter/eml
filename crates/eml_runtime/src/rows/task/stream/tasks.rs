//! `Std.Stream`の行のエントリを、代役の`Door`のrunでテストのdriverの上に呼ぶテスト (docs/spec/native.mdの「タスク」)。
//! 代役は生成したコードの代わりに行のエントリを呼び、操作を`AsyncParkIo`か`AsyncParkIoUntil`で待つ。ファイルは本物の
//! OSのファイルで、テストのdriverはその読み書きを決着の中で行う (docs/spec/io.mdの「時計と driver」)。`eml_enter`を
//! 通るので、Miriでは流さない (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(all(test, not(miri)))]
mod stands {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicI64, Ordering};

    use eml_heap::externs::IO_NOT_FOUND;
    use eml_heap::{Checked, Ctx, Fault, Word};
    use eml_sched::cells::{self, CANCELLED, Made, OUTCOME_OK, WOKE};
    use eml_sched::config::Sched;

    use super::super::{
        StreamFinish, StreamOpOutcome, StreamOpPrefix, StreamOpReader, StreamOpWriter,
        StreamSource, StreamSubmitOpen, StreamSubmitRead, StreamSubmitReadLine, StreamSubmitWrite,
        StreamTakeBytes, StreamTakeLine, StreamTakeLineBytes, StreamTakeReader, StreamTakeWriter,
    };
    use crate::exec::tasks::{Stand, Stands, open_root, run_stands, spawn};
    use crate::rows::task::async_::{
        AsyncCancelRaw, AsyncFinishOk, AsyncParkIo, AsyncParkIoUntil, AsyncReady, AsyncStartRaw,
    };
    use crate::worker::Worker;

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

    /// 再開の項の継続と起こしと操作の番号。
    ///
    /// # Safety
    /// `argv`は`resume_io`の項の語である。
    unsafe fn resumption(argv: *mut Word) -> (Word, i64, i64) {
        // SAFETY: 呼ぶ側の約束
        let [k, wake, op] = [0, 1, 2].map(|j| unsafe { argv.add(j).read() });
        (k, wake.bits() as i64, op.bits() as i64)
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

    /// 新しい文字列の語。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn text(ctx: *mut Ctx<Checked>, s: &str) -> Word {
        // SAFETY: 呼ぶ側の約束
        unsafe { on(ctx, |ctx, _| ctx.fresh_string(s)) }
    }

    /// 文字列か`Bytes`の語`w`の中身を読み、`w`の参照を手放す。
    ///
    /// # Safety
    /// `on`と同じ。`w`は今のIDの局所の値で、呼ぶ側はその参照を1つ渡す。
    unsafe fn consume(ctx: *mut Ctx<Checked>, w: Word, string: bool) -> Vec<u8> {
        // SAFETY: 呼ぶ側の約束。中身は手放す前に写す
        unsafe {
            on(ctx, |ctx, _| {
                let heap = ctx.heap_mut();
                let got = if string {
                    (*heap.string(w).unwrap()).as_bytes().to_vec()
                } else {
                    (*heap.bytes(w).unwrap()).to_vec()
                };
                heap.decref(w).unwrap();
                got
            })
        }
    }

    /// 参照`w`を手放す。読み手か書き手なら、binを通してファイルを閉じる。
    ///
    /// # Safety
    /// `consume`と同じ。
    unsafe fn release(ctx: *mut Ctx<Checked>, w: Word) {
        // SAFETY: 呼ぶ側の約束
        unsafe { on(ctx, |ctx, _| ctx.heap_mut().decref(w).unwrap()) }
    }

    /// 空きが`room`バイトの空の`Bytes`。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn room(ctx: *mut Ctx<Checked>, room: usize) -> Word {
        // SAFETY: 呼ぶ側の約束。確保するだけで、`Ctx`の語には触れない
        unsafe { on(ctx, |ctx, _| ctx.heap_mut().alloc_bytes_room(room)) }
    }

    /// `bytes`を持つ`Bytes`。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn bytes(ctx: *mut Ctx<Checked>, bytes: &[u8]) -> Word {
        // SAFETY: 呼ぶ側の約束。確保するだけで、`Ctx`の語には触れない
        unsafe { on(ctx, |ctx, _| ctx.heap_mut().alloc_bytes(bytes)) }
    }

    /// 項の`Ctx`が置いた失敗を取り出す。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn take_fault(ctx: *mut Ctx<Checked>) -> Option<Fault> {
        // SAFETY: 呼ぶ側の約束。この借用は文で終わる
        unsafe { (*ctx).take_fault() }
    }

    /// テストごとに新しい一時ファイルのパス。テストは並んで走るので、名前にプロセスとテストの名前を含める。落とすときに
    /// ファイルを消すので、テストがpanicしてもファイルは残らない。
    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("eml-nrt-stream-{}-{name}", std::process::id()));
            let _ = std::fs::remove_file(&path);
            Scratch(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// ファイルを`StreamSubmitOpen`で作って`StreamSubmitWrite`で書き、閉じてから読みの向きで開き直す。2行を
    /// `StreamSubmitReadLine`で1行ずつ読み、残りを`StreamSubmitRead`で読む。どの操作も`AsyncParkIo`で待ち、再開の項は
    /// 待った操作の番号を受け取る。書いた`Bytes`は`StreamFinish`が、読みの`Bytes`は`StreamTakeBytes`が記録から返す。
    /// どの記録もtokenの行で消費し、runの終わりのcensusが漏れのないことを確かめる。
    #[test]
    fn a_file_is_written_and_read_back() {
        let scratch = Scratch::new("written");
        let path_text = scratch.0.to_str().unwrap().to_owned();
        let tokens = Mutex::new(Vec::new());
        let seen = Mutex::new(Vec::new());
        let stream = AtomicI64::new(0);
        // 今の操作のtokenと、それを待つ継続。再開の項は継続で次の段を選ぶ
        let park = |ctx: *mut Ctx<Checked>, token: i64, step: i64| {
            tokens.lock().unwrap().push(token);
            // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
            unsafe { AsyncParkIo(ctx, token, Word::imm(step)) };
        };
        let stands = Stands {
            main: one(),
            start: Stand::raw(|ctx, _| {
                // SAFETY: エントリの外で文字列を作り、代役はタスクの項の中で行を呼ぶ
                let t = unsafe { StreamSubmitOpen(ctx, text(ctx, &path_text), 1) };
                park(ctx, t, 1);
            }),
            resume: Stand::idle(),
            resume_io: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                let (k, wake, op) = unsafe { resumption(argv) };
                assert_eq!(wake, WOKE);
                assert_eq!(Some(&op), tokens.lock().unwrap().last());
                // SAFETY: 代役はタスクの項の中で行を呼び、エントリの外で語を作って読む。どの語も行が返したものか、
                // 今作ったものである
                unsafe {
                    match k.imm_value() {
                        1 => {
                            let w = StreamTakeWriter(ctx, op);
                            let t = StreamSubmitWrite(ctx, bytes(ctx, b"one\ntwo\nrest"), w);
                            park(ctx, t, 2);
                        }
                        2 => {
                            assert_eq!(StreamOpOutcome(ctx, op), OUTCOME_OK);
                            let w = StreamOpWriter(ctx, op);
                            StreamFinish(ctx, op);
                            release(ctx, w);
                            let t = StreamSubmitOpen(ctx, text(ctx, &path_text), 0);
                            park(ctx, t, 3);
                        }
                        3 => {
                            let r = StreamTakeReader(ctx, op);
                            seen.lock()
                                .unwrap()
                                .push(consume(ctx, StreamSource(ctx, r), true));
                            let t = StreamSubmitReadLine(ctx, r);
                            park(ctx, t, 4);
                        }
                        4 => {
                            assert_eq!(StreamOpOutcome(ctx, op), OUTCOME_OK);
                            let r = StreamOpReader(ctx, op);
                            seen.lock()
                                .unwrap()
                                .push(consume(ctx, StreamTakeLine(ctx, op), true));
                            let t = StreamSubmitReadLine(ctx, r);
                            park(ctx, t, 5);
                        }
                        5 => {
                            let r = StreamOpReader(ctx, op);
                            let prefix = consume(ctx, StreamOpPrefix(ctx, op), true);
                            seen.lock().unwrap().push(prefix);
                            let line = StreamTakeLineBytes(ctx, op);
                            seen.lock().unwrap().push(consume(ctx, line, false));
                            stream.store(r.bits() as i64, Ordering::SeqCst);
                            let t = StreamSubmitRead(ctx, room(ctx, 64), r);
                            park(ctx, t, 6);
                        }
                        6 => {
                            assert_eq!(StreamOpOutcome(ctx, op), OUTCOME_OK);
                            let r = StreamOpReader(ctx, op);
                            assert_eq!(r.bits() as i64, stream.load(Ordering::SeqCst));
                            seen.lock().unwrap().push(consume(
                                ctx,
                                StreamTakeBytes(ctx, op),
                                false,
                            ));
                            release(ctx, r);
                            AsyncFinishOk(ctx, Word::UNIT);
                        }
                        other => panic!("no step {other}"),
                    }
                }
            }),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、項の`Ctx`の語を作って読むことだけをする
        let finished = unsafe { run_stands(&stands, 1, Sched::Sequential) };
        assert!(finished.is_ok(), "{finished:?}");
        let quoted = format!("`{path_text}`");
        let seen: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .map(|b| String::from_utf8(b.clone()).unwrap())
            .collect();
        assert_eq!(seen.len(), 5, "{seen:?}");
        assert_eq!(seen[0], quoted);
        assert_eq!(seen[1], "one\n");
        assert!(seen[2].contains(&path_text), "{seen:?}");
        assert_eq!(seen[3], "two\n");
        assert_eq!(seen[4], "rest");
        assert_eq!(tokens.lock().unwrap().len(), 6);
    }

    /// ないファイルを開く`StreamSubmitOpen`は、記録を作らずに種類`NotFound`のIOの失敗を起こす。
    #[test]
    fn opening_a_missing_file_raises_not_found() {
        let scratch = Scratch::new("missing");
        let path_text = scratch.0.to_str().unwrap().to_owned();
        let raised = Mutex::new(None);
        let stands = Stands {
            main: one(),
            start: Stand::raw(|ctx, _| {
                // SAFETY: エントリの外で文字列を作り、代役はタスクの項の中で行を呼ぶ
                unsafe {
                    StreamSubmitOpen(ctx, text(ctx, &path_text), 0);
                    *raised.lock().unwrap() = take_fault(ctx);
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、項の`Ctx`の語を作ることだけをする
        let finished = unsafe { run_stands(&stands, 1, Sched::Sequential) };
        assert!(finished.is_ok(), "{finished:?}");
        match raised.lock().unwrap().take() {
            Some(Fault::Raised(raised)) => {
                assert_eq!(raised.kind, IO_NOT_FOUND);
                assert!(
                    raised.message.starts_with("cannot open"),
                    "{}",
                    raised.message
                );
            }
            other => panic!("{other:?}"),
        }
    }

    /// テストのdriverの仮想のネットワークで、待ち受けと接続と受けをそれぞれ受け付けで終え、受けた側のストリームを返す。
    /// 接続した側のストリームも返す。どちらも`Std.Stream`の行が読み書きできる`IoStream`である。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn connected(ctx: *mut Ctx<Checked>) -> (Word, Word) {
        // SAFETY: 呼ぶ側の約束。`Here`とdriverの借用は`cells`の関数にだけ渡す。C1: 項の`Ctx`と核である。C2: 渡す語は
        // 今作った文字列か、`take_made`が返したものである。C3: 登録表はこのrunのものである。C4: driverは核がrunの時計
        // から作ったテストのdriverである
        unsafe {
            on(ctx, |ctx, worker| {
                let id = ctx.heap().worker();
                let core = &worker.core;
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
                        0,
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
                        0,
                        host,
                        port,
                    )
                    .unwrap()
                    .unwrap();
                    let accepted = cells::submit_accept(
                        core.shared(),
                        &here,
                        ctx,
                        driver.as_deref_mut(),
                        id,
                        0,
                        l,
                    )
                    .unwrap();
                    (dialed, accepted)
                };
                let client =
                    cells::take_made(core.shared(), ctx, dialed, id, Made::Stream).unwrap();
                let l = core.shared().lock().op_stream(accepted, id).unwrap();
                let server =
                    cells::take_made(core.shared(), ctx, accepted, id, Made::Stream).unwrap();
                ctx.heap_mut().decref(l).unwrap();
                (client, server)
            })
        }
    }

    /// データの来ないソケットの読みを`AsyncParkIoUntil`で期限つきで待つ。期限が来ると、登録表が操作の取り消しを
    /// 積み、核が`IoWork::cancel_on`でdriverに頼む。driverが取り消した完了でタスクは再開し、記録の結果の番号は期限の
    /// 1である。貸したbufferは、driverが取り消しを終えた後に`StreamFinish`が手放す。取り消しを頼まなければ、読みは
    /// 終わらず、runは止まったままになる (docs/spec/tasks.mdの「操作の記録」)。
    #[test]
    fn a_read_past_its_deadline_is_cancelled() {
        let token = AtomicI64::new(0);
        let resumed = Mutex::new(Vec::new());
        let client = Mutex::new(None::<Word>);
        let stands = Stands {
            main: one(),
            start: Stand::raw(|ctx, _| {
                // SAFETY: エントリの外で語を作り、代役はタスクの項の中で行を呼び、即値の継続を渡す
                unsafe {
                    let (c, s) = connected(ctx);
                    *client.lock().unwrap() = Some(c);
                    let t = StreamSubmitRead(ctx, room(ctx, 16), s);
                    token.store(t, Ordering::SeqCst);
                    AsyncParkIoUntil(ctx, t, 5, Word::imm(1));
                }
            }),
            resume: Stand::idle(),
            resume_io: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                let (k, wake, op) = unsafe { resumption(argv) };
                // SAFETY: 代役はタスクの項の中で行を呼び、エントリの外で行が返した語を手放す
                unsafe {
                    let outcome = StreamOpOutcome(ctx, op);
                    let s = StreamOpReader(ctx, op);
                    StreamFinish(ctx, op);
                    resumed.lock().unwrap().push((k, wake, op, outcome));
                    release(ctx, s);
                    release(ctx, client.lock().unwrap().take().unwrap());
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、仮想のネットワークの端を作る`cells`だけを使う
        let finished = unsafe { run_stands(&stands, 1, Sched::Sequential) };
        assert!(finished.is_ok(), "{finished:?}");
        let t = token.load(Ordering::SeqCst);
        assert_eq!(*resumed.lock().unwrap(), [(Word::imm(1), WOKE, t, 1)]);
    }

    /// データの来ないソケットの読みを`AsyncParkIo`で待つタスク2を、タスク1が`AsyncCancelRaw`で取り消す。取り消しの
    /// mailは読みが終わる前に取られるので、登録表は記録に取り消しの印を立ててdriverに取り消しを頼む。タスク2は取り消した
    /// 完了で`Cancelled`で再開し、`StreamFinish`は失敗を起こさずに、貸したbufferを手放す (docs/spec/stdlib.mdの
    /// 「取り消し」)。
    #[test]
    fn a_cancelled_reader_resumes_cancelled_and_finishes_quietly() {
        let handle = Mutex::new(None::<Word>);
        let client = Mutex::new(None::<Word>);
        let resumed = Mutex::new(Vec::new());
        let stands = Stands {
            main: one(),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                let g = unsafe { argv.read() }.imm_value();
                // SAFETY: エントリの外で語を作り、代役はタスクの項の中で行を呼び、即値の閉包と継続を渡す
                unsafe {
                    if g == 1 {
                        *handle.lock().unwrap() = Some(AsyncStartRaw(ctx, Word::imm(2)));
                        AsyncReady(ctx, Word::imm(50));
                    } else {
                        let (c, s) = connected(ctx);
                        *client.lock().unwrap() = Some(c);
                        let t = StreamSubmitRead(ctx, room(ctx, 16), s);
                        AsyncParkIo(ctx, t, Word::imm(1));
                    }
                }
            }),
            resume: Stand::raw(|ctx, _| {
                let h = handle.lock().unwrap().take().unwrap();
                // SAFETY: 代役はタスクの項の中で、ハンドルは`AsyncStartRaw`が返したものである
                unsafe {
                    AsyncCancelRaw(ctx, h);
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume_io: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                let (k, wake, _) = unsafe { resumption(argv) };
                // SAFETY: 代役はタスクの項の中で行を呼び、エントリの外で行が返した語を手放す
                unsafe {
                    let s = StreamOpReader(ctx, op_of(argv));
                    StreamFinish(ctx, op_of(argv));
                    let fault = take_fault(ctx);
                    resumed.lock().unwrap().push((k, wake, fault.is_none()));
                    release(ctx, s);
                    release(ctx, client.lock().unwrap().take().unwrap());
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、仮想のネットワークの端を作る`cells`だけを使う
        let finished = unsafe { run_stands(&stands, 1, Sched::Sequential) };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(*resumed.lock().unwrap(), [(Word::imm(1), CANCELLED, true)]);
    }

    /// タスク2が何も来ないソケットの読みを`AsyncParkIo`で待つ間に、タスク1が`exit`でrunを終える。待ちの継続は
    /// 接続した側のストリームで、記録は受けた側のストリームと貸したbufferを持つ。`exit`が捨てたrunは、driverを静止させて
    /// 落としてからヒープを落とし、登録表には触れない。runは終了コード3で終わり、待つタスクは再開しない。`exit`のrunは
    /// censusをしない (docs/spec/scheduler.mdの「runの終わり」)。
    #[test]
    fn a_read_in_flight_at_an_exit_is_released() {
        let handle = Mutex::new(None::<Word>);
        let parked = Mutex::new(false);
        let stands = Stands {
            main: one(),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                let g = unsafe { argv.read() }.imm_value();
                // SAFETY: エントリの外で語を作り、代役はタスクの項の中で行を呼び、即値の閉包と、タスク2が持つ
                // ストリームの継続を渡す
                unsafe {
                    if g == 1 {
                        *handle.lock().unwrap() = Some(AsyncStartRaw(ctx, Word::imm(2)));
                        AsyncReady(ctx, Word::imm(50));
                    } else {
                        let (c, s) = connected(ctx);
                        let t = StreamSubmitRead(ctx, room(ctx, 16), s);
                        AsyncParkIo(ctx, t, c);
                        *parked.lock().unwrap() = true;
                    }
                }
            }),
            resume: Stand::raw(|ctx, _| {
                // タスク2は読みを待っている
                assert!(*parked.lock().unwrap());
                let h = handle.lock().unwrap().take().unwrap();
                // SAFETY: 代役はタスクの項の中である。ハンドルは`AsyncStartRaw`が返した局所の値で、`exit`の巻き戻しが
                // 落とすのと同じに手放す。項の`Ctx`は中断の途中でない
                unsafe {
                    release(ctx, h);
                    on(ctx, |ctx, worker| {
                        worker.exit = Some(3);
                        ctx.exit_abort().unwrap();
                    });
                }
            }),
            resume_io: Stand::raw(|_, _| panic!("the read ended before the exit")),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、仮想のネットワークの端を作る`cells`だけを使う
        let finished = unsafe { run_stands(&stands, 1, Sched::Sequential) };
        assert_eq!(finished.map(|f| f.exit), Ok(Some(3)));
        assert_eq!(stands.panicked(), Vec::<String>::new());
    }

    /// 再開の項の操作の番号。
    ///
    /// # Safety
    /// `resumption`と同じ。
    unsafe fn op_of(argv: *mut Word) -> i64 {
        // SAFETY: 呼ぶ側の約束
        unsafe { resumption(argv) }.2
    }
}
