//! `Std.Net`の行のエントリを、代役の`Door`のrunでテストのdriverの上に呼ぶテスト (docs/spec/native.mdの「タスク」)。
//! 代役は生成したコードの代わりに行のエントリを呼び、操作を`AsyncParkIo`で待つ。ソケットはテストのdriverの仮想の
//! ネットワークのもので、driverは読み書きを決着の中で行う (docs/spec/io.mdの「時計と driver」)。`eml_enter`を通るので、
//! Miriでは流さない (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(all(test, not(miri)))]
mod stands {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicI64, Ordering};

    use eml_heap::externs::IO_OTHER;
    use eml_heap::{Checked, Ctx, Fault, Word};
    use eml_sched::cells::{OUTCOME_OK, WOKE};
    use eml_sched::config::Sched;

    use super::super::{
        NetFinish, NetLocalPort, NetOpDone, NetOpListener, NetOpOutcome, NetOpStream, NetPeerAddr,
        NetSubmitAccept, NetSubmitConnect, NetSubmitListen, NetSubmitRead, NetSubmitReadLine,
        NetSubmitSetNodelay, NetSubmitShutdownWrite, NetSubmitWrite, NetTakeBytes, NetTakeLine,
        NetTakeListener, NetTakeStream,
    };
    use crate::exec::tasks::{Stand, Stands, open_root, run_stands, spawn_on};
    use crate::rows::task::async_::{AsyncFinishOk, AsyncParkIo, AsyncReady};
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
    /// `argv`は`resume_io`か`resume`の項の語である。`resume`の項では3つ目の語を読まない。
    unsafe fn resumption(argv: *mut Word, io: bool) -> (Word, i64, i64) {
        // SAFETY: 呼ぶ側の約束
        let [k, wake] = [0, 1].map(|j| unsafe { argv.add(j).read() });
        // SAFETY: 呼ぶ側の約束。`resume_io`の項は3つ目の語に操作の番号を持つ
        let op = if io {
            unsafe { argv.add(2).read() }.bits() as i64
        } else {
            0
        };
        (k, wake.bits() as i64, op)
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
    unsafe fn consume(ctx: *mut Ctx<Checked>, w: Word, string: bool) -> String {
        // SAFETY: 呼ぶ側の約束。中身は手放す前に写す
        unsafe {
            on(ctx, |ctx, _| {
                let heap = ctx.heap_mut();
                let got = if string {
                    (*heap.string(w).unwrap()).to_owned()
                } else {
                    String::from_utf8((*heap.bytes(w).unwrap()).to_vec()).unwrap()
                };
                heap.decref(w).unwrap();
                got
            })
        }
    }

    /// 参照`w`を手放す。リスナーかストリームなら、binを通してソケットを閉じる。
    ///
    /// # Safety
    /// `consume`と同じ。
    unsafe fn release(ctx: *mut Ctx<Checked>, w: Word) {
        // SAFETY: 呼ぶ側の約束
        unsafe { on(ctx, |ctx, _| ctx.heap_mut().decref(w).unwrap()) }
    }

    /// 空きが`room`バイトの空の`Bytes`か、`bytes`を持つ`Bytes`。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn buffer(ctx: *mut Ctx<Checked>, room: usize, bytes: &[u8]) -> Word {
        // SAFETY: 呼ぶ側の約束。確保するだけで、`Ctx`の語には触れない
        unsafe {
            on(ctx, |ctx, _| {
                if bytes.is_empty() {
                    ctx.heap_mut().alloc_bytes_room(room)
                } else {
                    ctx.heap_mut().alloc_bytes(bytes)
                }
            })
        }
    }

    /// 項の`Ctx`が置いた失敗を取り出す。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn take_fault(ctx: *mut Ctx<Checked>) -> Option<Fault> {
        // SAFETY: 呼ぶ側の約束。この借用は文で終わる
        unsafe { (*ctx).take_fault() }
    }

    /// `main`は根のスコープを開き、受け手のタスク1をworker `owners[0]`に、送り手のタスク2をworker `owners[1]`に置く。
    /// タスク1は`NetSubmitListen`で待ち受け、そのポートを置いてから`NetSubmitAccept`で受ける。タスク2はポートが置かれる
    /// まで`AsyncReady`で譲り、`NetSubmitConnect`で接続して書き、書きの向きを閉じ、Nagleのアルゴリズムを切る。
    /// タスク1は1行と残りを読み、最後の読みでEOFを受ける。どの操作も`AsyncParkIo`で待ち、再開の項はその操作の番号を
    /// 受け取る。仮想の時計のrunでは、操作はどれもworker 0のdriverが受け持つ。worker 1の操作の完了は、ほかのスレッド
    /// から届く (docs/spec/scheduler.mdの「I/Oの受け持ち」)。runの終わりの検査のcensusは、どちらのヒープにも何も
    /// 残っていないことを確かめる。
    fn connect_and_carry(workers: usize, owners: [u32; 2]) -> (Vec<String>, Vec<i64>) {
        let port = AtomicI64::new(0);
        let listener = Mutex::new(None::<Word>);
        let seen = Mutex::new(Vec::new());
        let tokens = Mutex::new(Vec::new());
        let park = |ctx: *mut Ctx<Checked>, token: i64, step: i64| {
            tokens.lock().unwrap().push(token);
            // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
            unsafe { AsyncParkIo(ctx, token, Word::imm(step)) };
        };
        // タスク2の接続。ポートがまだなければ譲る
        let dial = |ctx: *mut Ctx<Checked>| {
            let p = port.load(Ordering::SeqCst);
            // SAFETY: 代役はタスクの項の中で行を呼び、エントリの外で文字列を作る
            unsafe {
                if p == 0 {
                    AsyncReady(ctx, Word::imm(10));
                } else {
                    let t = NetSubmitConnect(ctx, text(ctx, "127.0.0.1"), p);
                    park(ctx, t, 11);
                }
            }
        };
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                // SAFETY: `main`の代役の中で、`argv`はrunのもので、閉包は即値である
                unsafe {
                    let scope = open_root(worker, argv);
                    spawn_on(ctx, worker, scope, Word::imm(1), owners[0]);
                    spawn_on(ctx, worker, scope, Word::imm(2), owners[1]);
                }
            }),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                let task = unsafe { argv.read() }.imm_value();
                if task == 1 {
                    // SAFETY: 代役はタスクの項の中で行を呼び、エントリの外で文字列を作る
                    let t = unsafe { NetSubmitListen(ctx, text(ctx, "127.0.0.1"), 0) };
                    park(ctx, t, 1);
                } else {
                    dial(ctx);
                }
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                let (k, wake, _) = unsafe { resumption(argv, false) };
                assert_eq!((k, wake), (Word::imm(10), WOKE));
                dial(ctx);
            }),
            resume_io: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                let (k, wake, op) = unsafe { resumption(argv, true) };
                assert_eq!(wake, WOKE);
                // SAFETY: 代役はタスクの項の中で行を呼び、エントリの外で語を作って読む。どの語も行が返したものか、
                // 今作ったものである
                unsafe {
                    assert_eq!(NetOpDone(ctx, op), 1);
                    match k.imm_value() {
                        1 => {
                            let l = NetTakeListener(ctx, op);
                            *listener.lock().unwrap() = Some(l);
                            let p = NetLocalPort(ctx, l);
                            let t = NetSubmitAccept(ctx, l);
                            port.store(p, Ordering::SeqCst);
                            park(ctx, t, 2);
                        }
                        2 => {
                            let l = NetOpListener(ctx, op);
                            assert_eq!(Some(l), listener.lock().unwrap().take());
                            let s = NetTakeStream(ctx, op);
                            release(ctx, l);
                            let t = NetSubmitReadLine(ctx, s);
                            park(ctx, t, 3);
                        }
                        3 => {
                            assert_eq!(NetOpOutcome(ctx, op), OUTCOME_OK);
                            let s = NetOpStream(ctx, op);
                            seen.lock()
                                .unwrap()
                                .push(consume(ctx, NetTakeLine(ctx, op), true));
                            let t = NetSubmitRead(ctx, buffer(ctx, 16, b""), s);
                            park(ctx, t, 4);
                        }
                        4 | 5 => {
                            let s = NetOpStream(ctx, op);
                            let got = consume(ctx, NetTakeBytes(ctx, op), false);
                            let eof = got.is_empty();
                            seen.lock().unwrap().push(got);
                            if eof {
                                release(ctx, s);
                                AsyncFinishOk(ctx, Word::UNIT);
                            } else {
                                let t = NetSubmitRead(ctx, buffer(ctx, 16, b""), s);
                                park(ctx, t, 5);
                            }
                        }
                        11 => {
                            let c = NetTakeStream(ctx, op);
                            let peer = consume(ctx, NetPeerAddr(ctx, c), true);
                            assert!(peer.starts_with("127.0.0.1:"), "{peer}");
                            let t = NetSubmitWrite(ctx, buffer(ctx, 0, b"hello\nworld"), c);
                            park(ctx, t, 12);
                        }
                        12 => {
                            assert_eq!(NetOpOutcome(ctx, op), OUTCOME_OK);
                            let c = NetOpStream(ctx, op);
                            NetFinish(ctx, op);
                            let t = NetSubmitShutdownWrite(ctx, c);
                            park(ctx, t, 13);
                        }
                        13 => {
                            let c = NetOpStream(ctx, op);
                            NetFinish(ctx, op);
                            let t = NetSubmitSetNodelay(ctx, 1, c);
                            park(ctx, t, 14);
                        }
                        14 => {
                            let c = NetOpStream(ctx, op);
                            NetFinish(ctx, op);
                            release(ctx, c);
                            AsyncFinishOk(ctx, Word::UNIT);
                        }
                        other => panic!("no step {other}"),
                    }
                    assert!(take_fault(ctx).is_none());
                }
            }),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、根を開いてタスクを置く補助と、項の`Ctx`の語を作って読むことだけをする
        let finished = unsafe { run_stands(&stands, workers, Sched::Sequential) };
        let finished = finished.unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(finished.stats.shared_objects, 0);
        let seen = std::mem::take(&mut *seen.lock().unwrap());
        let tokens = std::mem::take(&mut *tokens.lock().unwrap());
        (seen, tokens)
    }

    /// 1つのworkerで、2つのタスクがソケットの対をつないで1行と残りを運ぶ。受け手は最後にEOFの空の`Bytes`を受ける。
    #[test]
    fn a_connection_carries_a_line_and_bytes() {
        let (seen, tokens) = connect_and_carry(1, [0, 0]);
        assert_eq!(seen, ["hello\n", "world", ""]);
        assert_eq!(tokens.len(), 9);
    }

    /// `a_connection_carries_a_line_and_bytes`と同じだが、受け手はworker 0に、送り手はworker 1にいる。
    #[test]
    fn a_connection_crosses_two_workers() {
        let (seen, tokens) = connect_and_carry(2, [0, 1]);
        assert_eq!(seen, ["hello\n", "world", ""]);
        assert_eq!(tokens.len(), 9);
    }

    /// 受け付けの前に断った引数は、記録を作らずに種類`Other`のIOの失敗にする。待ち受ける者のないポートへの接続は、
    /// 記録が断られた結果で終わる。その失敗は包みが起こすので、`NetFinish`は記録を手放すだけである
    /// (docs/spec/stdlib.mdの「`Std.Net`」)。
    #[test]
    fn refused_arguments_raise_and_a_refused_connection_ends_its_record() {
        let raised = Mutex::new(Vec::new());
        let note = |ctx: *mut Ctx<Checked>| {
            // SAFETY: 代役はタスクの項の中で、行の呼び出しの後である
            match unsafe { take_fault(ctx) } {
                Some(Fault::Raised(r)) => raised
                    .lock()
                    .unwrap()
                    .push((r.kind, r.message.into_string())),
                other => panic!("{other:?}"),
            }
        };
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                // SAFETY: `main`の代役の中で、`argv`はrunのもので、閉包は即値である
                unsafe {
                    let scope = open_root(worker, argv);
                    spawn_on(ctx, worker, scope, Word::imm(1), 0);
                }
            }),
            start: Stand::raw(|ctx, _| {
                // SAFETY: 代役はタスクの項の中で行を呼び、エントリの外で文字列を作る
                unsafe {
                    NetSubmitListen(ctx, text(ctx, "localhost"), 0);
                    note(ctx);
                    NetSubmitConnect(ctx, text(ctx, "127.0.0.1"), 70000);
                    note(ctx);
                    let t = NetSubmitConnect(ctx, text(ctx, "127.0.0.1"), 9);
                    AsyncParkIo(ctx, t, Word::imm(1));
                }
            }),
            resume: Stand::idle(),
            resume_io: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                let (_, wake, op) = unsafe { resumption(argv, true) };
                assert_eq!(wake, WOKE);
                // SAFETY: 代役はタスクの項の中で行を呼ぶ
                unsafe {
                    // 断られた接続の結果の番号は3で、文言は包みが作るので、`NetFinish`は投げない
                    assert_eq!(NetOpOutcome(ctx, op), 3);
                    NetFinish(ctx, op);
                    assert!(take_fault(ctx).is_none());
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、根を開いてタスクを置く補助と、項の`Ctx`の語を作ることだけをする
        let finished = unsafe { run_stands(&stands, 1, Sched::Sequential) };
        assert!(finished.is_ok(), "{finished:?}");
        let raised = std::mem::take(&mut *raised.lock().unwrap());
        assert_eq!(raised.len(), 2, "{raised:?}");
        assert_eq!(
            raised[0],
            (
                IO_OTHER,
                "cannot listen on localhost:0: the host is not an IP address".to_owned()
            )
        );
        assert_eq!(
            raised[1],
            (
                IO_OTHER,
                "cannot connect to 127.0.0.1:70000: the port is out of range".to_owned()
            )
        );
    }
}
