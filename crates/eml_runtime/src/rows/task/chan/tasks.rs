//! `std.Chan`の行のエントリを、代役の`Door`のrunで呼ぶテスト (docs/spec/native.mdの「タスク」)。代役は生成したコードの
//! 代わりに行のエントリを呼び、待つときは`AsyncParkSend`か`AsyncParkRecv`で待つ。`eml_enter`を通るので、Miriでは
//! 流さない (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
//!
//! 行のエントリを呼ぶ代役は生のポインタの形 (`Stand::raw`) で書き、workerは`on`の中でだけ短く借りる。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(all(test, not(miri)))]
mod stands {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    use eml_heap::{Checked, Ctx, Word};
    use eml_sched::cells::WOKE;
    use eml_sched::config::Sched;
    use eml_sched::error::{RunFault, RuntimeError};

    use super::super::{
        ChanCloseRaw, ChanNewRaw, ChanPopRaw, ChanPushRaw, ChanReserveRecv, ChanReserveSend,
    };
    use crate::exec::tasks::{Stand, Stands, open_root, run_stands, spawn_on};
    use crate::rows::task::async_::{AsyncFinishOk, AsyncParkRecv, AsyncParkSend};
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

    /// 閉包の即値の値。代役は即値の閉包で、どのタスクかを見分ける。
    ///
    /// # Safety
    /// `argv`は`start`の項の語である。
    unsafe fn closure(argv: *mut Word) -> i64 {
        // SAFETY: 呼ぶ側の約束
        unsafe { argv.read() }.imm_value()
    }

    /// 再開の項の継続と起こし。
    ///
    /// # Safety
    /// `argv`は再開の項の語である。
    unsafe fn resumption(argv: *mut Word) -> (Word, i64) {
        // SAFETY: 呼ぶ側の約束
        let [k, wake] = [0, 1].map(|j| unsafe { argv.add(j).read() });
        (k, wake.bits() as i64)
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

    /// 1つのタスクが、容量1000のchannelに`ChanReserveSend`と`ChanPushRaw`で即値を積み続け、3を答えられるまで続ける。
    /// 予算は切れたままなので、続く`yields`が真の`ChanReserveRecv`も、品物があるのに3を答える。それから閉じ、
    /// `yields`を偽にした`ChanReserveRecv`と`ChanPopRaw`で取り切る。3を答えた送りの回数と、取り出した品物の数と、
    /// 取り切った後の答えを返す。
    fn sending(sched: Sched) -> (i64, i64, i64) {
        let seen = Mutex::new(Vec::new());
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                // SAFETY: `main`の代役の中で、`argv`はrunのものである
                let scope = unsafe { open_root(worker, argv) };
                let me = worker.core.index();
                // SAFETY: 代役の中で、閉包は即値である
                unsafe { spawn_on(ctx, worker, scope, Word::imm(1), me) };
            }),
            start: Stand::raw(|ctx, _| {
                // SAFETY: 代役はタスクの項の中で、即値だけを渡し、即値を預ける。予約が0を答えたときだけ確定する
                unsafe {
                    let c = ChanNewRaw(ctx, 1000);
                    let mut n = 0;
                    let refused = loop {
                        n += 1;
                        let r = ChanReserveSend(ctx, c, 1);
                        if r != 0 || n > 200 {
                            break r;
                        }
                        ChanPushRaw(ctx, Word::imm(n), c);
                    };
                    assert_eq!(refused, 3, "the {n}th send");
                    assert_eq!(
                        ChanReserveRecv(ctx, c, 1),
                        3,
                        "a receive after the {n}th send"
                    );
                    ChanCloseRaw(ctx, c);
                    let mut got = 0;
                    let last = loop {
                        let r = ChanReserveRecv(ctx, c, 0);
                        if r != 0 {
                            break r;
                        }
                        got += 1;
                        assert_eq!(ChanPopRaw(ctx, c), Word::imm(got));
                    };
                    seen.lock().unwrap().push((n, got, last));
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと核の番号だけを使う
        let finished = unsafe { run_stands(&stands, 1, sched) };
        assert!(finished.is_ok(), "{finished:?}");
        let seen = std::mem::take(&mut *seen.lock().unwrap());
        assert_eq!(seen.len(), 1);
        seen[0]
    }

    /// 予約の行は、エントリが使った項の予算が切れていて`yields`が真なら、予約する前に3を答える。方針の予算が切れない
    /// `InOrder`では、タスクの予算が切れる128回目の送りで3を答える。seedの方針は1つ目の項に1から128までの予算を
    /// 引き、送りは予約と確定で項の予算を2つ使うので、128回目より前に3を答える。どちらでも送りと受け取りの予約は
    /// 残らないので、閉じた後の受け取りは、積んだ品物を取り切ってから、閉じて空の2を答える
    /// (docs/spec/native.mdの「タスク」、docs/spec/stdlib.mdの「操作の予算」)。
    #[test]
    fn a_spent_budget_answers_three_before_it_reserves() {
        assert_eq!(sending(Sched::InOrder), (128, 127, 2));
        let (n, got, last) = sending(Sched::Seeded(1));
        assert!(n < 128, "{n}");
        assert_eq!((got, last), (n - 1, 2));
    }

    /// 送り手のタスク1と受け手のタスク2を、容量0のchannelでつなぐ。持ち主はworker 0と1で、どちらが先に待っても、
    /// `AsyncParkSend`か`AsyncParkRecv`で待った方は、もう一方の行に起こされて、`yields`を偽にしてやり直す。送り手は
    /// worker 0のヒープに作った物体を積み、受け手はworker 1でそれを受け取って読み、手放してからchannelを閉じる。
    /// 品物は`lin`の物体で、その下の文字列はrc 1である。そのため預けると、どちらにも印は付かず、所有者がchannelの
    /// 預かるIDに移る。受け取りが今のIDへ移し戻さなければ、検査モードの`decref`が`WrongOwner`で落ちる
    /// (docs/spec/object-model.mdの「`share`」)。印は0である。runの終わりの検査のcensusは、どちらのヒープにも何も
    /// 残っていないことを確かめる。
    #[test]
    fn a_value_crosses_two_workers_heaps() {
        let chan = AtomicU64::new(0);
        let (got, placed) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
        // 送り手のやり直し。0なら物体を作って積み、1なら待つ
        let send = |ctx: *mut Ctx<Checked>, yields: i64| {
            let c = chan.load(Ordering::SeqCst) as i64;
            // SAFETY: 代役はタスクの項の中で、即値の継続を渡す。予約が0を答えたときだけ、項のヒープに作った物体の参照を
            // 確定に渡し、即値を預ける
            unsafe {
                match ChanReserveSend(ctx, c, yields) {
                    0 => {
                        let x = on(ctx, |ctx, _| boxed(ctx, "crossed"));
                        ChanPushRaw(ctx, x, c);
                        AsyncFinishOk(ctx, Word::UNIT);
                    }
                    1 => {
                        AsyncParkSend(ctx, c, Word::imm(30));
                    }
                    r => panic!("a send answers {r}"),
                }
            }
        };
        // 受け手のやり直し。0なら受け取って読み、手放してから閉じ、1なら待つ
        let recv = |ctx: *mut Ctx<Checked>, yields: i64| {
            let c = chan.load(Ordering::SeqCst) as i64;
            // SAFETY: 代役はタスクの項の中で、即値の継続を渡す。受け取った値は今のIDの局所の値で、読んでから手放す
            unsafe {
                match ChanReserveRecv(ctx, c, yields) {
                    0 => {
                        let x = ChanPopRaw(ctx, c);
                        let (k, text) = on(ctx, |ctx, worker| (worker.core.index(), unbox(ctx, x)));
                        got.lock().unwrap().push((k, text));
                        ChanCloseRaw(ctx, c);
                        AsyncFinishOk(ctx, Word::UNIT);
                    }
                    1 => {
                        AsyncParkRecv(ctx, c, Word::imm(31));
                    }
                    r => panic!("a receive answers {r}"),
                }
            }
        };
        let stands = Stands {
            main: Stand::raw(|ctx, argv| {
                // SAFETY: `main`の代役の中で、即値だけを渡す
                let c = unsafe { ChanNewRaw(ctx, 0) };
                chan.store(c as u64, Ordering::SeqCst);
                // SAFETY: エントリの外である。`argv`はrunのもので、閉包は即値である
                unsafe {
                    on(ctx, |ctx, worker| {
                        let scope = open_root(worker, argv);
                        spawn_on(ctx, worker, scope, Word::imm(1), 0);
                        spawn_on(ctx, worker, scope, Word::imm(2), 1);
                    })
                };
            }),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: エントリの外である
                let k = unsafe { on(ctx, |_, worker| worker.core.index()) };
                // SAFETY: `start`の項の中である
                let task = unsafe { closure(argv) };
                placed.lock().unwrap().push((task, k));
                match task {
                    1 => send(ctx, 1),
                    _ => recv(ctx, 1),
                }
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                let (k, wake) = unsafe { resumption(argv) };
                assert_eq!(wake, WOKE);
                if k == Word::imm(30) {
                    send(ctx, 0);
                } else {
                    recv(ctx, 0);
                }
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、根を開いてタスクを置く補助だけを使う
        let finished = unsafe { run_stands(&stands, 2, Sched::InOrder) };
        let finished = finished.unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(finished.stats.shared_objects, 0);
        let mut placed = std::mem::take(&mut *placed.lock().unwrap());
        placed.sort();
        assert_eq!(placed, [(1, 0), (2, 1)]);
        assert_eq!(*got.lock().unwrap(), [(1, "crossed".to_owned())]);
    }

    /// 容量0のchannelで受け手のタスク1と2が`AsyncParkRecv`で待ち、タスク3が`ChanCloseRaw`で閉じる。閉じると待ち手は
    /// どれも起こされ、`yields`を偽にしたやり直しで、閉じて空の2を受け取る (docs/spec/tasks.mdの「channel」)。
    #[test]
    fn a_close_wakes_every_waiter() {
        let chan = AtomicU64::new(0);
        let answers = Mutex::new(Vec::new());
        let stands = Stands {
            main: Stand::raw(|ctx, argv| {
                // SAFETY: `main`の代役の中で、即値だけを渡す
                let c = unsafe { ChanNewRaw(ctx, 0) };
                chan.store(c as u64, Ordering::SeqCst);
                // SAFETY: エントリの外である。`argv`はrunのもので、閉包は即値である
                unsafe {
                    on(ctx, |ctx, worker| {
                        let scope = open_root(worker, argv);
                        for g in 1..=3 {
                            spawn_on(ctx, worker, scope, Word::imm(g), 0);
                        }
                    })
                };
            }),
            start: Stand::raw(|ctx, argv| {
                let c = chan.load(Ordering::SeqCst) as i64;
                // SAFETY: `start`の項の中で、即値の継続を渡し、即値を預ける
                unsafe {
                    if closure(argv) < 3 {
                        assert_eq!(ChanReserveRecv(ctx, c, 1), 1);
                        AsyncParkRecv(ctx, c, argv.read());
                    } else {
                        ChanCloseRaw(ctx, c);
                        AsyncFinishOk(ctx, Word::UNIT);
                    }
                }
            }),
            resume: Stand::raw(|ctx, argv| {
                let c = chan.load(Ordering::SeqCst) as i64;
                // SAFETY: 再開の項の中で、即値を渡し、即値を預ける
                unsafe {
                    let (k, wake) = resumption(argv);
                    answers
                        .lock()
                        .unwrap()
                        .push((k.imm_value(), wake, ChanReserveRecv(ctx, c, 0)));
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、根を開いてタスクを置く補助だけを使う
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(*answers.lock().unwrap(), [(1, WOKE, 2), (2, WOKE, 2)]);
    }

    /// 送りを予約したまま終わり方を預けて戻るタスクの項は、内部の誤りでrunを止める。stdは予約と確定の間で項を
    /// 終えないので、予約を残した終わりは壊れたコードである (docs/spec/tasks.mdの「channel」)。
    #[test]
    fn an_item_that_leaves_a_reservation_stops_the_run() {
        let stands = Stands {
            main: Stand::raw(|ctx, argv| {
                // SAFETY: `main`の代役の中で、即値だけを渡す
                let c = unsafe { ChanNewRaw(ctx, 1) };
                // SAFETY: エントリの外である。`argv`はrunのもので、閉包は即値である
                unsafe {
                    on(ctx, |ctx, worker| {
                        let scope = open_root(worker, argv);
                        spawn_on(ctx, worker, scope, Word::imm(c), 0);
                    })
                };
            }),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中で、即値の閉包が持つchannelの番号を渡し、即値を預ける
                unsafe {
                    assert_eq!(ChanReserveSend(ctx, closure(argv), 1), 0);
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、根を開いてタスクを置く補助だけを使う
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) };
        assert_eq!(
            finished.unwrap_err(),
            RuntimeError::Fault {
                fault: RunFault::Internal("a channel reservation is left at the end"),
                function: NATIVE_CODE.to_string(),
                at: None,
                trace: None,
            }
        );
    }
}
