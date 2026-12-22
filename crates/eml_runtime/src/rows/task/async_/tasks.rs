//! タスクの行のエントリを、代役の`Door`のrunで呼ぶテスト (docs/spec/native.mdの「タスク」)。代役は生成したコードの
//! 代わりに行のエントリを呼ぶ。待つ行のテストでは、タスクが待ち、それに合う`cells`の呼び出しが起こし、再開の項がその
//! 起こしを受け取る。`eml_enter`を通るので、Miriでは流さない (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
//!
//! 行のエントリを呼ぶ代役は生のポインタの形 (`Stand::raw`) で書く。エントリは`ctx.runtime`からworkerを借りるので、
//! 代役はworkerを`on`の中でだけ短く借り、エントリの呼び出しをまたいで持たない。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(all(test, not(miri)))]
mod stands {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

    use eml_heap::{Checked, Control, Ctx, Fault, Word};
    use eml_io::Clock;
    use eml_io::Doorbell;
    use eml_sched::cells::{self, CANCELLED, Depot, JobSource, WOKE};
    use eml_sched::config::Sched;
    use eml_sched::driver::{Signal, VirtualSignal};
    use eml_sched::error::{RunFault, RuntimeError};

    use super::super::{
        AsyncCancelMembers, AsyncCancelPoint, AsyncCancelRaw, AsyncCancelScopeRaw, AsyncClaimScope,
        AsyncCloseScope, AsyncDetach, AsyncDropJob, AsyncFailScopeIo, AsyncFailScopePanic,
        AsyncFinishIo, AsyncFinishOk, AsyncFinishPanic, AsyncForkJob, AsyncLeaveScope,
        AsyncOpReady, AsyncOpenScope, AsyncPark, AsyncParkDrain, AsyncParkIo, AsyncParkIoUntil,
        AsyncParkRecv, AsyncParkSend, AsyncParkSignal, AsyncParkTime, AsyncReady, AsyncRootResult,
        AsyncRootStart, AsyncShieldEnter, AsyncShieldLeave, AsyncSpendBudget, AsyncStartInRaw,
        AsyncStartMainRaw, AsyncStartOffMainRaw, AsyncStartRaw, AsyncTakeJob, AsyncTakeResult,
        AsyncTaskCell,
    };
    use crate::exec::tasks::{
        Room, Stand, Stands, config, current, one_task, run_configured, run_stands, unit_result,
    };
    use crate::image::Door;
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

    /// 再開の項の継続と起こしと3つ目の語。
    ///
    /// # Safety
    /// `argv`は再開の項の語である。
    unsafe fn resumption(argv: *mut Word) -> (Word, i64, Word) {
        // SAFETY: 呼ぶ側の約束
        let [k, wake, third] = [0, 1, 2].map(|j| unsafe { argv.add(j).read() });
        (k, wake.bits() as i64, third)
    }

    /// `main`が根のスコープを開き、即値の閉包`1..=n`のタスクを順に置く代役。
    fn tasks<'a>(n: i64) -> Stand<'a> {
        Stand::new(move |ctx, worker, argv| {
            // SAFETY: `main`の代役の中で、`argv`はrunのものである
            let scope = unsafe { crate::exec::tasks::open_root(worker, argv) };
            for g in 1..=n {
                // SAFETY: 代役の中で、閉包は即値である
                unsafe { crate::exec::tasks::spawn(ctx, worker, scope, Word::imm(g)) };
            }
        })
    }

    /// 項の`Ctx`が置いた失敗を取り出す。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn take_fault(ctx: *mut Ctx<Checked>) -> Option<Fault> {
        // SAFETY: 呼ぶ側の約束。この借用は文で終わる
        unsafe { (*ctx).take_fault() }
    }

    /// 1つのworkerと`sched`で代役を流し、成功を確かめる。
    ///
    /// # Safety
    /// 代役は`run_stands`の約束を守る。
    unsafe fn ran(stands: &Stands<'_>, sched: Sched) {
        // SAFETY: 呼ぶ側の約束
        let finished = unsafe { run_stands(stands, 1, sched) };
        assert!(finished.is_ok(), "{finished:?}");
    }

    /// `AsyncPark`でゲートを待つタスク1は、タスク2がゲートに知らせると起こされ、継続と`Woke`で再開してゲートを放す。
    #[test]
    fn a_parked_task_wakes_when_its_gate_is_released() {
        let gate = Mutex::new(None);
        let resumed = Mutex::new(Vec::new());
        let stands = Stands {
            main: tasks(2),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                match unsafe { closure(argv) } {
                    1 => {
                        // SAFETY: エントリの外である
                        let c = unsafe { on(ctx, |_, worker| worker.core.open_gate()) };
                        *gate.lock().unwrap() = Some(c);
                        // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
                        unsafe { AsyncPark(ctx, c, Word::imm(10)) };
                    }
                    _ => {
                        let c = gate.lock().unwrap().expect("task 1 opens the gate");
                        // SAFETY: エントリの外である。`Here`は`Registry::route`にだけ渡す
                        unsafe {
                            on(ctx, |_, worker| {
                                let core = &mut worker.core;
                                let mut runs = Vec::new();
                                {
                                    let here = core.here();
                                    let mut cells = core.shared().lock();
                                    let mut woken = Vec::new();
                                    cells.poke_gate(c, &mut woken).unwrap();
                                    cells.route(&mut woken, &here, &mut runs).unwrap();
                                }
                                for run in runs {
                                    core.schedule(run);
                                }
                            });
                            AsyncFinishOk(ctx, Word::UNIT);
                        }
                    }
                }
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                resumed.lock().unwrap().push(unsafe { resumption(argv) });
                let c = gate.lock().unwrap().take().expect("task 1 opens the gate");
                // SAFETY: エントリの外である。代役はタスクの項の中で、即値を預ける
                unsafe {
                    on(ctx, |_, worker| worker.core.release_gate(c).unwrap());
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、ゲートを開いて知らせて放す`cells`と核だけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        assert_eq!(
            *resumed.lock().unwrap(),
            [(Word::imm(10), WOKE, Word::UNIT)]
        );
    }

    /// `AsyncReady`で列の後ろへ回ったタスクは、継続と`Woke`で再開する。
    #[test]
    fn a_ready_task_resumes_with_its_continuation() {
        let resumed = Mutex::new(Vec::new());
        let stands = Stands {
            main: tasks(1),
            // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
            start: Stand::raw(|ctx, _| unsafe {
                AsyncReady(ctx, Word::imm(11));
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                resumed.lock().unwrap().push(unsafe { resumption(argv) });
                // SAFETY: 上と同じ
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        assert_eq!(
            *resumed.lock().unwrap(),
            [(Word::imm(11), WOKE, Word::UNIT)]
        );
    }

    /// `AsyncParkTime`で眠るタスクは、仮想の時計がその時刻に進むと起こされる。0ミリ秒の眠りは譲りで、すぐ再開する。
    #[test]
    fn a_sleeping_task_wakes_at_its_time() {
        let resumed = Mutex::new(Vec::new());
        let stands = Stands {
            main: tasks(2),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                let ms = if unsafe { closure(argv) } == 1 { 5 } else { 0 };
                // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
                unsafe { AsyncParkTime(ctx, ms, Word::imm(ms)) };
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                resumed.lock().unwrap().push(unsafe { resumption(argv) });
                // SAFETY: 上と同じ
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        assert_eq!(
            *resumed.lock().unwrap(),
            [
                (Word::imm(0), WOKE, Word::UNIT),
                (Word::imm(5), WOKE, Word::UNIT)
            ]
        );
    }

    /// `AsyncParkDrain`でスコープを待つタスク1は、そのスコープに置いたタスク2が終わると起こされる。タスク1はその後で
    /// スコープを閉じて離れる。
    #[test]
    fn a_draining_task_wakes_when_its_scope_empties() {
        let scope = AtomicU64::new(0);
        let resumed = Mutex::new(Vec::new());
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                match unsafe { closure(argv) } {
                    1 => {
                        // SAFETY: エントリの外である
                        let s = unsafe {
                            on(ctx, |_, worker| {
                                let me = current(worker);
                                worker.core.shared().lock().open_scope(me).unwrap()
                            })
                        };
                        scope.store(s as u64, Ordering::SeqCst);
                        // SAFETY: 代役はタスクの項の中で、即値の閉包と継続を渡し、ハンドルは`AsyncStartRaw`が返したもの
                        // である
                        unsafe {
                            let h = AsyncStartRaw(ctx, Word::imm(2));
                            AsyncDetach(ctx, h);
                            AsyncParkDrain(ctx, s, Word::imm(12));
                        }
                    }
                    // SAFETY: 上と同じ
                    _ => unsafe {
                        AsyncFinishOk(ctx, Word::UNIT);
                    },
                }
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                resumed.lock().unwrap().push(unsafe { resumption(argv) });
                let s = scope.load(Ordering::SeqCst) as i64;
                // SAFETY: エントリの外である
                unsafe {
                    on(ctx, |_, worker| {
                        let me = current(worker);
                        let mut cells = worker.core.shared().lock();
                        cells.close_scope(s).unwrap();
                        assert!(cells.leave_scope(s, me).unwrap().is_none());
                    });
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、自分のスコープを開いて閉じる`cells`だけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        assert_eq!(
            *resumed.lock().unwrap(),
            [(Word::imm(12), WOKE, Word::UNIT)]
        );
    }

    /// 枠のないchannelで、`AsyncParkSend`で待つタスク1は、タスク2が`AsyncParkRecv`で受け手として待つと起こされる。
    /// タスク1は再開してchannelを閉じ、それがタスク2を起こす。
    #[test]
    fn a_sender_and_a_receiver_wake_each_other() {
        let chan = AtomicU64::new(0);
        let resumed = Mutex::new(Vec::new());
        let stands = Stands {
            main: tasks(2),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                match unsafe { closure(argv) } {
                    1 => {
                        // SAFETY: エントリの外である。C1: 項の`Ctx`である
                        let c = unsafe {
                            on(ctx, |ctx, worker| {
                                let depot = Depot::open(ctx);
                                worker.core.shared().lock().new_chan(0, depot)
                            })
                        };
                        chan.store(c as u64, Ordering::SeqCst);
                        // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
                        unsafe { AsyncParkSend(ctx, c, Word::imm(20)) };
                    }
                    _ => {
                        let c = chan.load(Ordering::SeqCst) as i64;
                        // SAFETY: 上と同じ
                        unsafe { AsyncParkRecv(ctx, c, Word::imm(21)) };
                    }
                }
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                let (k, wake, third) = unsafe { resumption(argv) };
                resumed.lock().unwrap().push((k, wake, third));
                if k == Word::imm(20) {
                    let c = chan.load(Ordering::SeqCst) as i64;
                    // SAFETY: エントリの外である。`Here`は`cells`の関数にだけ渡す。C1: 項の`Ctx`である
                    unsafe {
                        on(ctx, |ctx, worker| {
                            let core = &mut worker.core;
                            let mut runs = Vec::new();
                            let gone = {
                                let here = core.here();
                                let mut cells = core.shared().lock();
                                let mut woken = Vec::new();
                                let gone = cells.close_raw(c, &mut woken).unwrap();
                                cells.route(&mut woken, &here, &mut runs).unwrap();
                                gone
                            };
                            if let Some(gone) = gone {
                                gone.close(ctx).unwrap();
                            }
                            for run in runs {
                                core.schedule(run);
                            }
                        })
                    };
                }
                // SAFETY: 代役はタスクの項の中で、即値を預ける
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、channelを作って閉じる`cells`だけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        assert_eq!(
            *resumed.lock().unwrap(),
            [
                (Word::imm(20), WOKE, Word::UNIT),
                (Word::imm(21), WOKE, Word::UNIT)
            ]
        );
    }

    /// 答え`n`を返すプールの仕事を、今のタスクのものとしてこのworkerのdriverに出し、tokenを返す。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn submit(ctx: *mut Ctx<Checked>, n: u64) -> i64 {
        // SAFETY: 呼ぶ側の約束
        unsafe {
            on(ctx, |ctx, worker| {
                let me = current(worker);
                let id = ctx.heap().worker();
                let core = &worker.core;
                // SAFETY: `Here`とdriverの借用は`cells`の関数にだけ渡す。C1: 項の`Ctx`と核である。C4: driverは核が
                // runの時計から作ったもので、仕事はヒープの記憶に触れない
                let here = core.here();
                let mut driver = core.own_driver().unwrap();
                let job = eml_heap::Op::Job(Box::new(move || {
                    Box::new(n) as Box<dyn std::any::Any + Send>
                }));
                cells::submit_job(
                    core.shared(),
                    &here,
                    ctx,
                    driver.as_deref_mut(),
                    id,
                    me,
                    JobSource::Std(0),
                    job,
                )
                .unwrap()
            })
        }
    }

    /// 終わったプールの仕事`token`の答えを取り出す。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn answer(ctx: *mut Ctx<Checked>, token: i64) -> u64 {
        // SAFETY: 呼ぶ側の約束。C1: 項の`Ctx`である
        unsafe {
            on(ctx, |ctx, worker| {
                let id = ctx.heap().worker();
                let taken = cells::take_job(worker.core.shared(), ctx, token, id).unwrap();
                taken.answer::<u64>().unwrap().unwrap()
            })
        }
    }

    /// 操作を待つタスクの代役。`wait`で待ち始め、`resume_io`で起こしと操作の番号を受け取り、仕事の答えを取り出す。
    fn operation<'a>(
        wait: impl Fn(*mut Ctx<Checked>, i64) + Sync + 'a,
        resumed: &'a Mutex<Vec<(Word, i64, Word, u64)>>,
    ) -> Stands<'a> {
        Stands {
            main: tasks(1),
            start: Stand::raw(move |ctx, _| {
                // SAFETY: エントリの外である
                let token = unsafe { submit(ctx, 77) };
                wait(ctx, token);
            }),
            resume: Stand::idle(),
            resume_io: Stand::raw(move |ctx, argv| {
                // SAFETY: 再開の項の中である
                let (k, wake, op) = unsafe { resumption(argv) };
                // SAFETY: エントリの外である
                let n = unsafe { answer(ctx, op.bits() as i64) };
                resumed.lock().unwrap().push((k, wake, op, n));
                // SAFETY: 代役はタスクの項の中で、即値を預ける
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            job: Stand::idle(),
        }
    }

    /// `AsyncParkIo`で操作を待つタスクは、driverが仕事を終えると起こされ、`resume_io`で継続と`Woke`と操作の番号を受け
    /// 取る。待つ前の`AsyncOpReady`は、まだ終わっていない操作に`FAST_WAIT`を答える。
    #[test]
    fn a_task_waiting_for_an_operation_resumes_with_its_number() {
        let (resumed, tokens) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
        let stands = operation(
            |ctx, token| {
                tokens.lock().unwrap().push(token);
                // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
                unsafe {
                    assert_eq!(AsyncOpReady(ctx, token, 0), 1);
                    AsyncParkIo(ctx, token, Word::imm(30));
                }
            },
            &resumed,
        );
        // SAFETY: 代役は行のエントリと、仕事を出して取り出す`cells`だけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        let token = tokens.lock().unwrap()[0];
        assert_eq!(
            *resumed.lock().unwrap(),
            [(Word::imm(30), WOKE, Word::from_bits(token as usize), 77)]
        );
    }

    /// `AsyncParkIoUntil`で期限つきで操作を待つタスクも、期限の前に仕事が終われば、`Woke`と操作の番号で再開する。
    #[test]
    fn a_task_waiting_with_a_deadline_resumes_with_its_number() {
        let (resumed, tokens) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
        let stands = operation(
            |ctx, token| {
                tokens.lock().unwrap().push(token);
                // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
                unsafe { AsyncParkIoUntil(ctx, token, 1000, Word::imm(31)) };
            },
            &resumed,
        );
        // SAFETY: 上と同じ
        unsafe { ran(&stands, Sched::InOrder) };
        let token = tokens.lock().unwrap()[0];
        assert_eq!(
            *resumed.lock().unwrap(),
            [(Word::imm(31), WOKE, Word::from_bits(token as usize), 77)]
        );
    }

    /// 終わった操作への`AsyncOpReady`は、届いた結果を当て、予算が残る間は`FAST_GO`、予算が切れると`FAST_YIELD`を答える。
    /// タスクは仕事を出して眠り、その間のdriverの待ちで仕事が終わる。再開したタスクは、答えが`FAST_GO`でなくなるまで
    /// `AsyncOpReady`を呼び、`FAST_YIELD`を受けて`AsyncReady`で譲り、次の再開で仕事の答えを取り出す。行は`FAST_YIELD`の
    /// 後に集めも`go_on`もしないので、タスクは必ず譲る (docs/spec/native.mdの「タスク」)。
    #[test]
    fn a_finished_operation_goes_on_until_the_budget_is_spent() {
        let token = AtomicU64::new(0);
        let (answers, taken) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, _| {
                // SAFETY: エントリの外である
                let t = unsafe { submit(ctx, 78) };
                token.store(t as u64, Ordering::SeqCst);
                // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
                unsafe { AsyncParkTime(ctx, 5, Word::imm(1)) };
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                let (k, _, _) = unsafe { resumption(argv) };
                let t = token.load(Ordering::SeqCst) as i64;
                if k == Word::imm(1) {
                    let mut seen = Vec::new();
                    // 予算は128なので、それより多く続けることはない
                    for _ in 0..=128 {
                        // SAFETY: 代役はタスクの項の中である
                        let answer = unsafe { AsyncOpReady(ctx, t, 0) };
                        seen.push(answer);
                        if answer != 0 {
                            break;
                        }
                    }
                    answers.lock().unwrap().extend(seen);
                    // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
                    unsafe { AsyncReady(ctx, Word::imm(2)) };
                } else {
                    // SAFETY: エントリの外である
                    taken.lock().unwrap().push(unsafe { answer(ctx, t) });
                    // SAFETY: 代役はタスクの項の中で、即値を預ける
                    unsafe { AsyncFinishOk(ctx, Word::UNIT) };
                }
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリと、仕事を出して取り出す`cells`だけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        let answers = answers.lock().unwrap();
        let (last, goes) = answers.split_last().unwrap();
        assert_eq!(*last, 2, "the spent budget answers FAST_YIELD");
        assert!(
            !goes.is_empty() && goes.iter().all(|&a| a == 0),
            "{answers:?}"
        );
        assert!(answers.len() <= 128, "{}", answers.len());
        assert_eq!(*taken.lock().unwrap(), [78]);
    }

    /// シグナルを待つタスク1つの代役と、その再開を書く場所。
    fn signal_waiter<'a>(
        parked: impl Fn(*mut Ctx<Checked>) + Sync + 'a,
        resumed: &'a Mutex<Vec<(Word, i64, Word)>>,
    ) -> Stands<'a> {
        Stands {
            main: tasks(1),
            start: Stand::raw(move |ctx, _| {
                // SAFETY: 代役はタスクの項の中で、即値の継続を渡す。`Interrupt`の番号は0である
                unsafe { AsyncParkSignal(ctx, 0, Word::imm(40)) };
                parked(ctx);
            }),
            resume: Stand::raw(move |ctx, argv| {
                // SAFETY: 再開の項の中である
                resumed.lock().unwrap().push(unsafe { resumption(argv) });
                // SAFETY: 代役はタスクの項の中で、即値を預ける
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        }
    }

    /// `AsyncParkSignal`で`Interrupt`を待つタスクは、仮想の時計でそのシグナルが届くと起こされる。
    #[test]
    fn a_signal_waiter_wakes_at_its_signal() {
        let resumed = Mutex::new(Vec::new());
        let stands = signal_waiter(|_| {}, &resumed);
        let config = config(1).with_signals(vec![VirtualSignal {
            at_ms: 5,
            signal: Signal::Interrupt,
        }]);
        let doors = [
            &stands.start,
            &stands.resume,
            &stands.resume_io,
            &stands.job,
        ]
        .map(|stand| Some(stand.door()));
        // SAFETY: 代役は行のエントリだけを使う
        let finished = unsafe {
            run_configured(
                stands.main.door(),
                doors,
                Some(unit_result()),
                config,
                Room::default(),
            )
        };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(stands.panicked(), Vec::<String>::new());
        assert_eq!(
            *resumed.lock().unwrap(),
            [(Word::imm(40), WOKE, Word::UNIT)]
        );
    }

    /// 本物の時計で、`AsyncParkSignal`が戻ったときには、見張りの語はもう待つシグナルの種類を持つ。行は待ち手を登録する
    /// 登録表の区間で語を書くので、どの集めの地点より前である (docs/spec/scheduler.mdの「上限と割り込み」)。代役はその後、
    /// シグナルのハンドラと同じくシグナルを保留にして呼び鈴を鳴らし、中継したシグナルがタスクを起こす。
    #[test]
    fn the_watched_word_has_the_kind_after_a_signal_park() {
        let bell = Doorbell::new().unwrap();
        let watched = AtomicU32::new(u32::MAX);
        let resumed = Mutex::new(Vec::new());
        let stands = signal_waiter(
            |ctx| {
                // SAFETY: エントリの外である
                let control = unsafe { on(ctx, |_, worker| worker.core.control().clone()) };
                watched.store(control.watched(), Ordering::SeqCst);
                control.defer(Control::INTERRUPT);
                bell.ring();
            },
            &resumed,
        );
        let config = config(1)
            .with_clock(Clock::real())
            .with_doorbell(bell.clone());
        let doors = [
            &stands.start,
            &stands.resume,
            &stands.resume_io,
            &stands.job,
        ]
        .map(|stand| Some(stand.door()));
        // SAFETY: 代役は行のエントリだけを使う
        let finished = unsafe {
            run_configured(
                stands.main.door(),
                doors,
                Some(unit_result()),
                config,
                Room::default(),
            )
        };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(stands.panicked(), Vec::<String>::new());
        assert_eq!(watched.load(Ordering::SeqCst), Control::INTERRUPT);
        assert_eq!(
            *resumed.lock().unwrap(),
            [(Word::imm(40), WOKE, Word::UNIT)]
        );
    }

    /// 文字列`text`を1つの欄に持つ、新しいデータの物体。
    fn boxed(ctx: &mut Ctx<Checked>, text: &str) -> Word {
        let s = ctx.fresh_string(text);
        // SAFETY: ヒープを入れ替えず、`Ctx`の語にも触れない。`w`は今作った1つの欄を持つ物体で、欄は文字列の参照を
        // 受け取る
        unsafe {
            let w = ctx.heap_mut().alloc_data(0, 1, 0, false);
            ctx.heap_mut()
                .set_field(w, eml_heap::layout::data_first(1, false), s)
                .unwrap();
            w
        }
    }

    /// `boxed`が作った物体`w`の文字列を読み、`w`の参照を手放す。
    ///
    /// # Safety
    /// `w`は`boxed`が作った生きている物体で、呼ぶ側はその参照を1つ渡す。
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

    /// タスク1が`AsyncStartRaw`で始めたタスク2は、固定しないworker 0で動く。タスク1はそのセルを`AsyncTaskCell`で引いて
    /// `AsyncPark`で終わりを待ち、`AsyncTakeResult`でタスク2が`AsyncFinishOk`で預けた値を受け取る。閉包の代わりの物体と
    /// 値は、どれも文字列を1つ持つデータの物体である。`Registry::start`は閉包の代わりの物体をタスク2のIDへ、
    /// `AsyncFinishOk`は値をタスク2のIDへ預ける。預けると、物体とその文字列に共有の印が付くので、印を付けた物体は
    /// 2つの物体ごとに2つで、合わせて4つである (docs/spec/object-model.mdの「`share`」)。`AsyncTakeResult`はそれを
    /// タスク1のIDで受け取る。runの終わりの検査のcensusは、どちらも残っていないことを確かめる。
    #[test]
    fn a_started_task_runs_unpinned_and_its_value_is_taken() {
        let handle = Mutex::new(None::<Word>);
        let (placed, taken) = (AtomicU32::new(u32::MAX), Mutex::new(Vec::new()));
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                let g = unsafe { argv.read() };
                if g.is_imm() {
                    // SAFETY: エントリの外である。閉包の代わりのデータの物体を項のヒープに作り、その参照を行に渡す
                    let child = unsafe { on(ctx, |ctx, _| boxed(ctx, "child")) };
                    // SAFETY: 代役はタスクの項の中で、閉包の代わりのデータの物体と即値の継続を渡し、ハンドルは
                    // 借りるだけである。`Registry::start`はその物体を共有にするだけで、代役の`Door`はそれを適用しない
                    unsafe {
                        let h = AsyncStartRaw(ctx, child);
                        *handle.lock().unwrap() = Some(h);
                        let c = AsyncTaskCell(ctx, h);
                        AsyncPark(ctx, c, Word::imm(50));
                    }
                } else {
                    // SAFETY: エントリの外である。`start`の項は閉包の代わりの物体の参照を取るので、読んでから手放す。
                    // 値は項のヒープに作り、その参照を行に渡す
                    let (k, closure, value) = unsafe {
                        on(ctx, |ctx, worker| {
                            let closure = unbox(ctx, g);
                            (worker.core.index(), closure, boxed(ctx, "seven"))
                        })
                    };
                    assert_eq!(closure, "child");
                    placed.store(k, Ordering::SeqCst);
                    // SAFETY: 代役はタスクの項の中で、作った値の参照を預ける
                    unsafe { AsyncFinishOk(ctx, value) };
                }
            }),
            resume: Stand::raw(|ctx, _| {
                let h = handle.lock().unwrap().take().expect("task 1 starts task 2");
                // SAFETY: 代役はタスクの項の中で、`AsyncStartRaw`が返したハンドルの参照を渡す
                let value = unsafe { AsyncTakeResult(ctx, h) };
                // SAFETY: エントリの外である
                assert!(unsafe { take_fault(ctx) }.is_none());
                // SAFETY: エントリの外である。受け取った値の参照を、読んでから手放す
                let text = unsafe { on(ctx, |ctx, _| unbox(ctx, value)) };
                taken.lock().unwrap().push(text);
                // SAFETY: 代役はタスクの項の中で、即値を預ける
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) }.unwrap();
        assert_eq!(finished.stats.shared_objects, 4);
        // 分かれた席でworkerが1つなら、メインのworkerは1で、固定しないタスクの持ち主は0である
        assert_eq!(placed.load(Ordering::SeqCst), 0);
        assert_eq!(*taken.lock().unwrap(), ["seven"]);
    }

    /// `compute`の仕事の代役で見たこと。仕事の閉包の文字列、仕事を動かしたworkerと論理的なID、出したタスクのID、
    /// 出したタスクが受け取った値の文字列である。
    #[derive(Debug, Default)]
    struct Computed {
        closure: String,
        job: Option<(u32, u32)>,
        submitter: u32,
        taken: Option<String>,
    }

    /// タスク1が`AsyncForkJob`で、文字列`"job"`を持つ閉包の代わりの物体から仕事を出し、`AsyncPark`でそのセルを待つ。
    /// `AsyncJobCell`は番号をそのまま写す行なので、代役は仕事の番号をそのまま待つ。仕事の項は閉包を読んで手放し、
    /// 文字列`"forty-one"`を持つ物体を終わりにする。再開したタスク1は、`take`が真なら`AsyncTakeJob`で終わりを受け取って
    /// 読み、偽なら`AsyncDropJob`で落とす。runの終わりのcensusは、閉包も終わりも残っていないことを確かめる。
    ///
    /// # Safety
    /// 代役は行のエントリと、`boxed`と`unbox`の作る物体だけを使う。
    unsafe fn computing(workers: usize, take: bool) -> (Computed, eml_sched::config::Finished) {
        let seen = Mutex::new(Computed::default());
        let token = Mutex::new(None::<i64>);
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, _| {
                // SAFETY: エントリの外である。閉包の代わりの物体を項のヒープに作り、その参照を行に渡す
                let (g, me) = unsafe { on(ctx, |ctx, _| (boxed(ctx, "job"), ctx.heap().worker())) };
                seen.lock().unwrap().submitter = me;
                // SAFETY: 代役はタスクの項の中で、閉包の代わりの物体の参照と即値の継続を渡す。仕事の番号は
                // `AsyncForkJob`が返したものである
                unsafe {
                    let j = AsyncForkJob(ctx, g);
                    *token.lock().unwrap() = Some(j);
                    AsyncPark(ctx, j, Word::imm(80));
                }
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                assert_eq!(
                    unsafe { resumption(argv) },
                    (Word::imm(80), WOKE, Word::UNIT)
                );
                let j = token.lock().unwrap().take().expect("task 1 forks a job");
                if take {
                    // SAFETY: 代役はタスクの項の中で、`AsyncForkJob`が返した番号を渡す
                    let end = unsafe { AsyncTakeJob(ctx, j) };
                    // SAFETY: エントリの外である。受け取った終わりの参照を、読んでから手放す
                    let text = unsafe { on(ctx, |ctx, _| unbox(ctx, end)) };
                    seen.lock().unwrap().taken = Some(text);
                } else {
                    // SAFETY: 上と同じ
                    unsafe { AsyncDropJob(ctx, j) };
                }
                // SAFETY: エントリの外である
                assert!(unsafe { take_fault(ctx) }.is_none());
                // SAFETY: 代役はタスクの項の中で、即値を預ける
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            resume_io: Stand::idle(),
            job: Stand::new(|ctx, worker, argv| {
                // SAFETY: `job`の`Door`の`argv[0]`は仕事の閉包で、項はその参照を1つ受け取り、結果をそこに書く
                let g = unsafe { argv.read() };
                // SAFETY: 閉包の代わりの物体は`boxed`が作り、`fork_cell`が仕事のIDへ印を付けた物体である
                let closure = unsafe { unbox(ctx, g) };
                let mut seen = seen.lock().unwrap();
                seen.closure = closure;
                seen.job = Some((worker.core.index(), ctx.heap().worker()));
                let end = boxed(ctx, "forty-one");
                // SAFETY: 上と同じ
                unsafe { argv.write(end) };
            }),
        };
        // SAFETY: 呼ぶ側の約束
        let finished = unsafe { run_stands(&stands, workers, Sched::InOrder) };
        let finished = finished.unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(stands.panicked(), Vec::<String>::new());
        drop(stands);
        (seen.into_inner().unwrap(), finished)
    }

    /// `AsyncForkJob`は閉包とその文字列に仕事のIDへの印を付けて仕事を出し、仕事は出したタスクと違うIDの下で動く。
    /// 終わりには印を付けないので、印を付けた物体は閉包の2つだけである (docs/spec/scheduler.mdの「仕事の一覧」)。
    /// `AsyncTakeJob`は終わりを今のIDへ移し戻して仕事のIDを退かせるので、受け取った値を読んで手放せ、censusは何も
    /// 残っていないことを確かめる。2つのworkerでは、タスク1はworker 1で動き、仕事はどちらのworkerでも動きうる。
    #[test]
    fn compute_a_job_value_is_taken_by_its_submitter() {
        for workers in [1, 2] {
            // SAFETY: 代役は行のエントリと、自分の作る物体だけを使う
            let (seen, finished) = unsafe { computing(workers, true) };
            assert_eq!(seen.closure, "job", "{workers}");
            assert_eq!(seen.taken.as_deref(), Some("forty-one"), "{workers}");
            let (_, id) = seen.job.expect("the job runs");
            assert_ne!(id, seen.submitter, "{workers}");
            assert_eq!(finished.stats.shared_objects, 2, "{workers}");
        }
    }

    /// `AsyncDropJob`は終わりを今のIDへ移し戻してから落とす。落とさなければ終わりの物体が残り、移し戻さなければ
    /// 仕事のIDを退かせるときに`TransferLeak`になる。どちらもrunの終わりの検査が見つける。
    #[test]
    fn compute_a_dropped_job_leaves_nothing() {
        for workers in [1, 2] {
            // SAFETY: 代役は行のエントリと、自分の作る物体だけを使う
            let (seen, finished) = unsafe { computing(workers, false) };
            assert_eq!(seen.closure, "job", "{workers}");
            assert_eq!(seen.taken, None, "{workers}");
            assert_eq!(finished.stats.shared_objects, 2, "{workers}");
        }
    }

    /// 仕事の項がpanicで終わると、その底が中断を終えて、メッセージと位置を仕事の終わりにする。`AsyncTakeJob`は終わりを
    /// 今のIDへ移し戻し、仮の値を返して、メッセージを位置とともに置く。生成したコードはその後で上げる
    /// (docs/spec/native.mdの「タスク」)。代役は置いたものを取り出して手放し、censusは何も残っていないことを確かめる。
    /// 2つのworkerでは、仕事はどちらのworkerでも動きうる。
    #[test]
    fn compute_a_panic_end_parks_its_message_and_position() {
        use crate::image::{CAUSE_PANICS, RAISE_BOTTOM, at_word};
        use crate::services::eml_rt_failed;
        use eml_sched::error::CodeAt;

        for workers in [1, 2] {
            let seen = Mutex::new(None);
            let token = Mutex::new(None::<i64>);
            let stands = Stands {
                main: tasks(1),
                start: Stand::raw(|ctx, _| {
                    // SAFETY: エントリの外である。閉包の代わりの物体を項のヒープに作り、その参照を行に渡す
                    let g = unsafe { on(ctx, |ctx, _| boxed(ctx, "job")) };
                    // SAFETY: 代役はタスクの項の中で、閉包の代わりの物体の参照と即値の継続を渡す
                    unsafe {
                        let j = AsyncForkJob(ctx, g);
                        *token.lock().unwrap() = Some(j);
                        AsyncPark(ctx, j, Word::imm(80));
                    }
                }),
                resume: Stand::raw(|ctx, _| {
                    let j = token.lock().unwrap().take().expect("task 1 forks a job");
                    // SAFETY: 代役はタスクの項の中で、`AsyncForkJob`が返した番号を渡す。置いたメッセージは読んでから
                    // 手放す。借用はエントリの呼び出しの外で終わる
                    unsafe {
                        let end = AsyncTakeJob(ctx, j);
                        let fault = take_fault(ctx);
                        let parked = on(ctx, |ctx, worker| {
                            worker.panic.take().map(|parked| {
                                let text = (*ctx.heap().string(parked.message).unwrap()).to_owned();
                                ctx.heap_mut().decref(parked.message).unwrap();
                                (text, parked.at)
                            })
                        });
                        *seen.lock().unwrap() = Some((end, fault, parked));
                        AsyncFinishOk(ctx, Word::UNIT);
                    }
                }),
                resume_io: Stand::idle(),
                job: Stand::raw(|ctx, argv| {
                    // SAFETY: `job`の`Door`の`argv[0]`は仕事の閉包で、項がその参照を1つ持つ。閉包を手放してから、
                    // 捕まえるハンドラのないpanicを上げ、後始末の仮の値`()`を書く。サービスはエントリの外で`Ok`で戻る
                    unsafe {
                        on(ctx, |ctx, _| ctx.heap_mut().decref(argv.read()).unwrap());
                        let message = on(ctx, |ctx, _| ctx.fresh_string("boom"));
                        crate::worker::park_panic(&mut *ctx, message);
                        let mut out = [Word::UNIT; 4];
                        let class = eml_rt_failed::<Checked>(
                            ctx,
                            0x40,
                            at_word(4, CAUSE_PANICS),
                            out.as_mut_ptr(),
                        );
                        assert_eq!(class, RAISE_BOTTOM);
                        argv.write(Word::UNIT);
                    }
                }),
            };
            // SAFETY: 代役は行のエントリと、自分の作る物体だけを使う
            let finished = unsafe { run_stands(&stands, workers, Sched::InOrder) };
            assert!(finished.is_ok(), "{workers}: {finished:?}");
            assert_eq!(stands.panicked(), Vec::<String>::new());
            let at = Some(CodeAt {
                function: 0x40,
                site: Some(4),
            });
            assert_eq!(
                *seen.lock().unwrap(),
                Some((
                    Word::UNIT,
                    Some(Fault::Engine),
                    Some(("boom".to_string(), at))
                )),
                "{workers}"
            );
        }
    }

    /// `AsyncDetach`で手放したタスクは、終わると放される。runの終わりのcensusは何も残っていないことを確かめる。
    #[test]
    fn a_detached_task_is_released_when_it_ends() {
        let ended = AtomicBool::new(false);
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                match unsafe { closure(argv) } {
                    // SAFETY: 代役はタスクの項の中で、即値の閉包を渡し、ハンドルは`AsyncStartRaw`が返したものである
                    1 => unsafe {
                        let h = AsyncStartRaw(ctx, Word::imm(2));
                        AsyncDetach(ctx, h);
                        AsyncFinishOk(ctx, Word::UNIT);
                    },
                    _ => {
                        ended.store(true, Ordering::SeqCst);
                        // SAFETY: 代役はタスクの項の中で、即値を預ける
                        unsafe { AsyncFinishOk(ctx, Word::UNIT) };
                    }
                }
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        assert!(ended.load(Ordering::SeqCst));
    }

    /// 失敗で終わるタスク2を待つタスク1の代役。タスク2は`fail`で文言の文字列を作って失敗を預ける。タスク1は再開して
    /// `AsyncTakeResult`を呼び、`taken`に`Ctx`が置いた失敗とworkerの構造体のpanicの文言を渡す。
    fn failing<'a>(
        fail: impl Fn(*mut Ctx<Checked>, Word) + Sync + 'a,
        taken: impl Fn(Option<Fault>, Option<String>) + Sync + 'a,
    ) -> Stands<'a> {
        let handle = std::sync::Arc::new(Mutex::new(None::<Word>));
        let kept = handle.clone();
        Stands {
            main: tasks(1),
            start: Stand::raw(move |ctx, argv| {
                // SAFETY: `start`の項の中である
                match unsafe { closure(argv) } {
                    // SAFETY: 代役はタスクの項の中で、即値の閉包と継続を渡し、ハンドルは借りるだけである
                    1 => unsafe {
                        let h = AsyncStartRaw(ctx, Word::imm(2));
                        *handle.lock().unwrap() = Some(h);
                        let c = AsyncTaskCell(ctx, h);
                        AsyncPark(ctx, c, Word::imm(60));
                    },
                    _ => {
                        // SAFETY: エントリの外である。文字列は項のヒープに作り、その参照を行に渡す
                        let message = unsafe { on(ctx, |ctx, _| ctx.fresh_string("boom")) };
                        fail(ctx, message);
                    }
                }
            }),
            resume: Stand::raw(move |ctx, _| {
                let h = kept.lock().unwrap().take().expect("task 1 starts task 2");
                // SAFETY: 代役はタスクの項の中で、`AsyncStartRaw`が返したハンドルの参照を渡す
                let value = unsafe { AsyncTakeResult(ctx, h) };
                assert_eq!(value, Word::UNIT, "a failed take leaves the placeholder");
                // SAFETY: エントリの外である。panicの文言はworkerの構造体が持つ参照で、読んでから手放す
                let (fault, message) = unsafe {
                    on(ctx, |ctx, worker| {
                        let fault = ctx.take_fault();
                        let message = worker.panic.take().map(|parked| parked.message).map(|w| {
                            let text = (*ctx.heap().string(w).unwrap()).to_owned();
                            ctx.heap_mut().decref(w).unwrap();
                            text
                        });
                        (fault, message)
                    })
                };
                taken(fault, message);
                // SAFETY: 代役はタスクの項の中で、即値を預ける
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        }
    }

    /// `AsyncFinishIo`で預けたIOの失敗は、`AsyncTakeResult`が`Fault::Raised`として置き、生成したコードが上げる。
    #[test]
    fn an_io_failure_is_raised_again_by_its_taker() {
        let seen = Mutex::new(Vec::new());
        let stands = failing(
            // SAFETY: 代役はタスクの項の中で、作った文字列の参照を渡す
            |ctx, message| unsafe {
                AsyncFinishIo(ctx, 3, message);
            },
            |fault, message| seen.lock().unwrap().push((fault, message)),
        );
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        let seen = seen.lock().unwrap();
        let [(Some(Fault::Raised(raised)), None)] = &seen[..] else {
            panic!("the take raises an IO failure: {seen:?}");
        };
        assert_eq!((raised.kind, &*raised.message), (3, "boom"));
    }

    /// `AsyncFinishPanic`で預けたpanicは、`AsyncTakeResult`が今のworkerに新しい文言の文字列を作って置く。
    #[test]
    fn a_panic_is_raised_again_by_its_taker() {
        let seen = Mutex::new(Vec::new());
        let stands = failing(
            // SAFETY: 代役はタスクの項の中で、作った文字列の参照を渡す
            |ctx, message| unsafe {
                AsyncFinishPanic(ctx, message);
            },
            |fault, message| seen.lock().unwrap().push((fault, message)),
        );
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        let seen = seen.lock().unwrap();
        assert!(
            matches!(&seen[..], [(Some(Fault::Engine), Some(message))] if message == "boom"),
            "{seen:?}"
        );
    }

    /// `main`が`AsyncRootStart`で根のタスクを始めて、そのハンドルを結果にする。根のタスクは値を預け、結果の項は
    /// `AsyncRootResult`でそれを受け取る。行が根を核に置くので、ループは`main`が戻ると結果の項を開く。
    #[test]
    fn a_root_task_is_the_value_of_the_result_item() {
        let (results, kinds) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
        let main = Stand::raw(|ctx, argv| {
            // SAFETY: 代役は`main`の項の中で、即値の閉包を渡す。根の`Task`は`main`の結果として`argv[0]`に置く
            unsafe { argv.write(AsyncRootStart(ctx, Word::imm(1))) };
        });
        let stands = Stands {
            main,
            start: Stand::raw(|ctx, _| {
                // SAFETY: エントリの外である
                let kind = unsafe { on(ctx, |_, worker| worker.cur.kind) };
                kinds.lock().unwrap().push(format!("{kind:?}"));
                // SAFETY: 代役はタスクの項の中で、即値を預ける
                unsafe { AsyncFinishOk(ctx, Word::imm(9)) };
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        let result = Stand::raw(|ctx, argv| {
            // SAFETY: 結果の項の`argv[0]`は根の`Task`のハンドルで、runの参照を行に渡す。値は即値の結果として書く
            unsafe {
                let value = AsyncRootResult(ctx, argv.read());
                results.lock().unwrap().push(value);
                argv.write(Word::UNIT);
            }
        });
        let doors = [
            &stands.start,
            &stands.resume,
            &stands.resume_io,
            &stands.job,
        ]
        .map(|stand| Some(stand.door()));
        // SAFETY: 代役は行のエントリだけを使う
        let finished = unsafe {
            run_configured(
                stands.main.door(),
                doors,
                Some(Door {
                    params: 1,
                    ..result.door()
                }),
                config(1),
                Room::default(),
            )
        };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(stands.panicked(), Vec::<String>::new());
        assert_eq!(*results.lock().unwrap(), [Word::imm(9)]);
        assert_eq!(kinds.lock().unwrap().len(), 1);
    }

    /// 行に渡すUnitの語。
    fn unit() -> i64 {
        Word::UNIT.bits() as i64
    }

    /// 動いているタスクの今のスコープの番号。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn scope_of(ctx: *mut Ctx<Checked>) -> i64 {
        // SAFETY: 呼ぶ側の約束
        unsafe {
            on(ctx, |_, worker| {
                let me = current(worker);
                worker.core.shared().lock().current_of(me).unwrap().encode()
            })
        }
    }

    /// 項の`Ctx`が置いた失敗と、workerの構造体に置いたpanicの文言を取り出す。文言の文字列は読んでから手放す。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn raised(ctx: *mut Ctx<Checked>) -> (Option<Fault>, Option<String>) {
        // SAFETY: 呼ぶ側の約束。panicの文言はworkerの構造体が持つ参照である
        unsafe {
            on(ctx, |ctx, worker| {
                let fault = ctx.take_fault();
                let message = worker.panic.take().map(|parked| parked.message).map(|w| {
                    let text = (*ctx.heap().string(w).unwrap()).to_owned();
                    ctx.heap_mut().decref(w).unwrap();
                    text
                });
                (fault, message)
            })
        }
    }

    /// `AsyncOpenScope`で開いたスコープに`AsyncStartInRaw`で置いたタスク2を、タスク1が`AsyncCloseScope`の返すセルで
    /// 待つ。待ちは`shield`の中なので、`AsyncShieldEnter`と`AsyncShieldLeave`が囲む。タスク2が終わるとスコープが
    /// 閉じ、タスク1は再開して`AsyncLeaveScope`で離れる (docs/spec/stdlib.mdの「スコープ」)。
    #[test]
    fn a_scope_is_closed_after_its_member_and_left() {
        let scope = AtomicU64::new(0);
        let (closed, resumed) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                match unsafe { closure(argv) } {
                    // SAFETY: 代役はタスクの項の中で、即値の閉包と継続を渡し、ハンドルは`AsyncStartInRaw`が返した
                    // ものである
                    1 => unsafe {
                        let s = AsyncOpenScope(ctx, unit());
                        scope.store(s as u64, Ordering::SeqCst);
                        let h = AsyncStartInRaw(ctx, s, Word::imm(2));
                        AsyncDetach(ctx, h);
                        let c = AsyncCloseScope(ctx, s);
                        closed.lock().unwrap().push(c == s);
                        AsyncShieldEnter(ctx, unit());
                        AsyncPark(ctx, c, Word::imm(13));
                    },
                    // SAFETY: 代役はタスクの項の中で、即値を預ける
                    _ => unsafe {
                        AsyncFinishOk(ctx, Word::UNIT);
                    },
                }
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                resumed.lock().unwrap().push(unsafe { resumption(argv) });
                let s = scope.load(Ordering::SeqCst) as i64;
                // SAFETY: 代役はタスクの項の中で、即値を渡す
                unsafe {
                    AsyncShieldLeave(ctx, unit());
                    AsyncLeaveScope(ctx, s);
                    assert_eq!(raised(ctx), (None, None));
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        assert_eq!(*closed.lock().unwrap(), [true]);
        assert_eq!(
            *resumed.lock().unwrap(),
            [(Word::imm(13), WOKE, Word::UNIT)]
        );
    }

    /// 閉じたスコープと離れたスコープへの`AsyncStartInRaw`は、閉包を呼ばずに手放し、panic
    /// `the scope is closed`を起こす。行は仮のハンドルを返し、生成したコードがpanicを上げる。閉包は項のヒープの物体
    /// なので、runの終わりのcensusが、どちらも手放したことを確かめる (docs/spec/tasks.mdの「`Async`のタスク」)。
    #[test]
    fn a_start_in_a_closed_scope_releases_the_closure_and_panics() {
        let seen = Mutex::new(Vec::new());
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, _| {
                // SAFETY: 代役はタスクの項の中で、即値を渡す。子のいないスコープは閉じる印ですぐ閉じる
                let s = unsafe {
                    let s = AsyncOpenScope(ctx, unit());
                    AsyncCloseScope(ctx, s);
                    s
                };
                for left in [false, true] {
                    if left {
                        // SAFETY: 上と同じ
                        unsafe { AsyncLeaveScope(ctx, s) };
                    }
                    // SAFETY: エントリの外である。閉包の代わりの物体を項のヒープに作り、その参照を行に渡す
                    let g = unsafe { on(ctx, |ctx, _| boxed(ctx, "never")) };
                    // SAFETY: 代役はタスクの項の中で、作った物体の参照を渡す
                    let h = unsafe { AsyncStartInRaw(ctx, s, g) };
                    // SAFETY: エントリの外である
                    let (fault, message) = unsafe { raised(ctx) };
                    seen.lock()
                        .unwrap()
                        .push((h, matches!(fault, Some(Fault::Engine)), message));
                }
                // SAFETY: 代役はタスクの項の中で、即値を預ける
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        let finished = unsafe { run_stands(&stands, 1, Sched::InOrder) }.unwrap();
        // 断った閉包は共有にしない
        assert_eq!(finished.stats.shared_objects, 0);
        let closed = (Word::UNIT, true, Some("the scope is closed".to_string()));
        assert_eq!(*seen.lock().unwrap(), [closed.clone(), closed]);
    }

    /// `AsyncFailScopeIo`と`AsyncFailScopePanic`は、スコープに失敗を記録し、最初のものだけを残す。`AsyncLeaveScope`は
    /// 閉じたスコープを離れるときにそれを起こし直し、IOの失敗は`Fault::Raised`として置かれる。どちらの文言の文字列も
    /// 行が写して手放す。
    #[test]
    fn a_left_scope_raises_its_first_failure() {
        let seen = Mutex::new(Vec::new());
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, _| {
                // SAFETY: エントリの外である。文言は項のヒープに作り、その参照を行に渡す
                let [first, second] = unsafe {
                    on(ctx, |ctx, _| {
                        [ctx.fresh_string("first"), ctx.fresh_string("second")]
                    })
                };
                // SAFETY: 代役はタスクの項の中で、即値と作った文字列の参照を渡す
                unsafe {
                    let s = AsyncOpenScope(ctx, unit());
                    AsyncFailScopeIo(ctx, s, 3, first);
                    AsyncFailScopePanic(ctx, s, second);
                    AsyncCloseScope(ctx, s);
                    AsyncLeaveScope(ctx, s);
                    seen.lock().unwrap().push(raised(ctx));
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        let seen = seen.lock().unwrap();
        let [(Some(Fault::Raised(raised)), None)] = &seen[..] else {
            panic!("leaving raises the first failure: {seen:?}");
        };
        assert_eq!((raised.kind, &*raised.message), (3, "first"));
    }

    /// スコープ`s`に置いたタスク2を、タスク1が`cancel`で取り消すrun。タスク2は根のスコープのセルを待つ。根はどの
    /// タスクも終わるまで閉じないので、タスク2を起こせるのは取り消しだけである。タスク1は`cancel`の前と後に
    /// `AsyncCancelPoint`を呼び、`shield`の中で`s`が空になるのを待ってから、`s`を閉じて離れる。取り消しの地点の答えと、
    /// 再開の継続と起こしを、継続の順に返す。
    fn cancelling(
        cancel: impl Fn(*mut Ctx<Checked>, i64) + Sync,
        workers: usize,
    ) -> (Vec<i64>, Vec<(Word, i64)>) {
        let (root, scope) = (AtomicU64::new(0), AtomicU64::new(0));
        let (points, resumed) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                match unsafe { closure(argv) } {
                    1 => {
                        // SAFETY: エントリの外である
                        root.store(unsafe { scope_of(ctx) } as u64, Ordering::SeqCst);
                        // SAFETY: 代役はタスクの項の中で、即値の閉包と継続を渡し、ハンドルは`AsyncStartInRaw`が
                        // 返したものである
                        unsafe {
                            let s = AsyncOpenScope(ctx, unit());
                            scope.store(s as u64, Ordering::SeqCst);
                            let h = AsyncStartInRaw(ctx, s, Word::imm(2));
                            AsyncDetach(ctx, h);
                            points.lock().unwrap().push(AsyncCancelPoint(ctx, unit()));
                            cancel(ctx, s);
                            points.lock().unwrap().push(AsyncCancelPoint(ctx, unit()));
                            AsyncShieldEnter(ctx, unit());
                            AsyncParkDrain(ctx, s, Word::imm(21));
                        }
                    }
                    _ => {
                        let root = root.load(Ordering::SeqCst) as i64;
                        // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
                        unsafe { AsyncPark(ctx, root, Word::imm(22)) };
                    }
                }
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                let (k, wake, _) = unsafe { resumption(argv) };
                resumed.lock().unwrap().push((k, wake));
                if k == Word::imm(21) {
                    let s = scope.load(Ordering::SeqCst) as i64;
                    // SAFETY: 代役はタスクの項の中で、即値を渡す
                    unsafe {
                        AsyncShieldLeave(ctx, unit());
                        AsyncCloseScope(ctx, s);
                        AsyncLeaveScope(ctx, s);
                        assert_eq!(raised(ctx), (None, None));
                    }
                }
                // SAFETY: 代役はタスクの項の中で、即値を預ける
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran_on(&stands, workers) };
        let mut resumed = std::mem::take(&mut *resumed.lock().unwrap());
        resumed.sort_by_key(|&(k, _)| k.imm_value());
        (std::mem::take(&mut *points.lock().unwrap()), resumed)
    }

    /// `workers`個のworkerと`Sched::InOrder`で代役を流し、成功を確かめる。
    ///
    /// # Safety
    /// `ran`と同じ。
    unsafe fn ran_on(stands: &Stands<'_>, workers: usize) {
        // SAFETY: 呼ぶ側の約束
        let finished = unsafe { run_stands(stands, workers, Sched::InOrder) };
        assert!(finished.is_ok(), "{finished:?}");
    }

    /// `AsyncCancelScopeRaw`はスコープに旗を立て、そこに置いたタスクを取り消す。旗は本体のタスクにも届くので、
    /// その後の`AsyncCancelPoint`は真を答える。
    #[test]
    fn a_cancelled_scope_cancels_its_member_and_its_body() {
        // SAFETY: 代役はタスクの項の中で、スコープの番号を渡す
        let (points, resumed) = cancelling(
            |ctx, s| unsafe {
                AsyncCancelScopeRaw(ctx, s);
            },
            1,
        );
        assert_eq!(points, [0, 1]);
        assert_eq!(resumed, [(Word::imm(21), WOKE), (Word::imm(22), CANCELLED)]);
    }

    /// `AsyncCancelMembers`はスコープに置いたタスクを取り消すが、旗を立てないので本体のタスクは取り消さない。
    #[test]
    fn cancel_members_cancels_the_member_but_not_the_body() {
        // SAFETY: 代役はタスクの項の中で、スコープの番号を渡す
        let (points, resumed) = cancelling(
            |ctx, s| unsafe {
                AsyncCancelMembers(ctx, s);
            },
            1,
        );
        assert_eq!(points, [0, 0]);
        assert_eq!(resumed, [(Word::imm(21), WOKE), (Word::imm(22), CANCELLED)]);
    }

    /// 2つのworkerで、タスク2はworker 1に置かれる (docs/spec/scheduler.mdの「メインのworker」)。`AsyncCancelScopeRaw`の
    /// 取り消しは、`Here`を通してworker 1の受け箱へ届き、待っていたタスク2は`Cancelled`で再開する。届くのがタスク2の
    /// 待ちの前でも後でも、答えは同じである。
    #[test]
    fn a_scope_cancel_reaches_a_member_on_another_worker() {
        // SAFETY: 代役はタスクの項の中で、スコープの番号を渡す
        let (points, resumed) = cancelling(
            |ctx, s| unsafe {
                AsyncCancelScopeRaw(ctx, s);
            },
            2,
        );
        assert_eq!(points, [0, 1]);
        assert_eq!(resumed, [(Word::imm(21), WOKE), (Word::imm(22), CANCELLED)]);
    }

    /// `AsyncCancelRaw`はハンドルを手放してタスクを取り消す。根のスコープのセルを待つタスク2は、`Cancelled`で再開する。
    #[test]
    fn a_cancelled_handle_cancels_its_task() {
        let root = AtomicU64::new(0);
        let resumed = Mutex::new(Vec::new());
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                match unsafe { closure(argv) } {
                    1 => {
                        // SAFETY: エントリの外である
                        root.store(unsafe { scope_of(ctx) } as u64, Ordering::SeqCst);
                        // SAFETY: 代役はタスクの項の中で、即値の閉包を渡し、ハンドルは`AsyncStartRaw`が返したもので
                        // ある
                        unsafe {
                            let h = AsyncStartRaw(ctx, Word::imm(2));
                            AsyncCancelRaw(ctx, h);
                            AsyncFinishOk(ctx, Word::UNIT);
                        }
                    }
                    _ => {
                        let root = root.load(Ordering::SeqCst) as i64;
                        // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
                        unsafe { AsyncPark(ctx, root, Word::imm(24)) };
                    }
                }
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                let (k, wake, _) = unsafe { resumption(argv) };
                resumed.lock().unwrap().push((k, wake));
                // SAFETY: 代役はタスクの項の中で、即値を預ける
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        assert_eq!(*resumed.lock().unwrap(), [(Word::imm(24), CANCELLED)]);
    }

    /// `AsyncClaimScope`は、最初に呼んだタスクに真を答えてスコープに旗を立てる。旗はスコープのほかのタスクを取り消す
    /// ので、2番目に呼んだタスクには偽を答える (docs/spec/stdlib.mdの「時間」の`race`)。
    #[test]
    fn a_scope_is_claimed_once() {
        let scope = AtomicU64::new(0);
        let (claims, resumed) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                match unsafe { closure(argv) } {
                    // SAFETY: 代役はタスクの項の中で、即値の閉包と継続を渡し、ハンドルは`AsyncStartInRaw`が返した
                    // ものである
                    1 => unsafe {
                        let s = AsyncOpenScope(ctx, unit());
                        scope.store(s as u64, Ordering::SeqCst);
                        for g in [2, 3] {
                            let h = AsyncStartInRaw(ctx, s, Word::imm(g));
                            AsyncDetach(ctx, h);
                        }
                        AsyncShieldEnter(ctx, unit());
                        AsyncParkDrain(ctx, s, Word::imm(23));
                    },
                    g => {
                        let s = scope.load(Ordering::SeqCst) as i64;
                        // SAFETY: 代役はタスクの項の中で、即値を渡す
                        unsafe {
                            claims.lock().unwrap().push((g, AsyncClaimScope(ctx, s)));
                            AsyncFinishOk(ctx, Word::UNIT);
                        }
                    }
                }
            }),
            resume: Stand::raw(|ctx, argv| {
                // SAFETY: 再開の項の中である
                resumed.lock().unwrap().push(unsafe { resumption(argv) });
                let s = scope.load(Ordering::SeqCst) as i64;
                // SAFETY: 代役はタスクの項の中で、即値を渡す
                unsafe {
                    AsyncShieldLeave(ctx, unit());
                    AsyncCloseScope(ctx, s);
                    AsyncLeaveScope(ctx, s);
                    assert_eq!(raised(ctx), (None, None));
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        assert_eq!(*claims.lock().unwrap(), [(2, 1), (3, 0)]);
        assert_eq!(
            *resumed.lock().unwrap(),
            [(Word::imm(23), WOKE, Word::UNIT)]
        );
    }

    /// `shield`は入れ子になる。`shield`の中の取り消しの地点は、今のスコープを今の深さの`shield`の中で自分が開いた
    /// ときだけ、その旗を見る。2段の`shield`の中で開いて旗を立てたスコープは、2段の中でだけ見え、1段に戻ると見えず、
    /// `shield`を出ると旗とビットのどちらでも見える (docs/spec/stdlib.mdの「取り消し」)。
    #[test]
    fn a_shield_nests() {
        let points = Mutex::new(Vec::new());
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, _| {
                let point = |ctx| {
                    // SAFETY: 代役はタスクの項の中で、即値を渡す
                    points
                        .lock()
                        .unwrap()
                        .push(unsafe { AsyncCancelPoint(ctx, unit()) });
                };
                // SAFETY: 代役はタスクの項の中で、即値を渡す
                unsafe {
                    AsyncShieldEnter(ctx, unit());
                    AsyncShieldEnter(ctx, unit());
                    let s = AsyncOpenScope(ctx, unit());
                    AsyncCancelScopeRaw(ctx, s);
                    point(ctx);
                    AsyncShieldLeave(ctx, unit());
                    point(ctx);
                    AsyncShieldEnter(ctx, unit());
                    point(ctx);
                    AsyncShieldLeave(ctx, unit());
                    AsyncShieldLeave(ctx, unit());
                    point(ctx);
                    AsyncCloseScope(ctx, s);
                    AsyncLeaveScope(ctx, s);
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran(&stands, Sched::InOrder) };
        assert_eq!(*points.lock().unwrap(), [1, 0, 1, 1]);
    }

    /// タスクの外の`AsyncCancelPoint`は、`cancel_point(None)`と同じく偽を答える。`main`の項と結果の項で呼ぶ。
    #[test]
    fn a_cancel_point_outside_a_task_answers_false() {
        let points = Mutex::new(Vec::new());
        let main = Stand::raw(|ctx, argv| {
            // SAFETY: 代役は`main`の項の中で、即値を渡す
            points
                .lock()
                .unwrap()
                .push(unsafe { AsyncCancelPoint(ctx, unit()) });
            // SAFETY: エントリの外である。`argv`はrunのもので、閉包は即値である
            unsafe {
                on(ctx, |ctx, worker| {
                    let scope = crate::exec::tasks::open_root(worker, argv);
                    crate::exec::tasks::spawn(ctx, worker, scope, Word::imm(1));
                })
            };
        });
        // SAFETY: 代役はタスクの項の中で、即値を預ける
        let start = Stand::raw(|ctx, _| unsafe {
            AsyncFinishOk(ctx, Word::UNIT);
        });
        let result = Stand::raw(|ctx, argv| {
            // SAFETY: 代役は結果の項の中で、即値を渡す。根の`Task`は即値なので、結果を書き換えてよい
            unsafe {
                points.lock().unwrap().push(AsyncCancelPoint(ctx, unit()));
                argv.write(Word::UNIT);
            }
        });
        let idle = Stand::idle();
        let doors = [&start, &idle, &idle, &idle].map(|stand| Some(stand.door()));
        // SAFETY: 代役は行のエントリだけを使う
        let finished = unsafe {
            run_configured(
                main.door(),
                doors,
                Some(Door {
                    params: 1,
                    ..result.door()
                }),
                config(1),
                Room::default(),
            )
        };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(*points.lock().unwrap(), [0, 0]);
    }

    /// `AsyncSpendBudget`を1つの項で、真を答えるまで呼ぶ。何回目に真を答えたかと、譲った後の次の項で1回呼んだ答えを
    /// 返す。
    fn spending(sched: Sched) -> (usize, i64) {
        let (first, after) = (AtomicU64::new(0), Mutex::new(Vec::new()));
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, _| {
                // タスクの予算は128なので、それより多く呼ぶことはない
                for n in 1..=128 {
                    // SAFETY: 代役はタスクの項の中で、即値を渡す
                    if unsafe { AsyncSpendBudget(ctx, unit()) } == 1 {
                        first.store(n, Ordering::SeqCst);
                        break;
                    }
                }
                // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
                unsafe { AsyncReady(ctx, Word::imm(1)) };
            }),
            resume: Stand::raw(|ctx, _| {
                // SAFETY: 代役はタスクの項の中で、即値を渡し、即値を預ける
                unsafe {
                    after.lock().unwrap().push(AsyncSpendBudget(ctx, unit()));
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran(&stands, sched) };
        let after = std::mem::take(&mut *after.lock().unwrap());
        (first.load(Ordering::SeqCst) as usize, after[0])
    }

    /// `AsyncSpendBudget`は、タスクの予算が切れたときと、エントリが使った項の予算が切れたときに真を答える。方針の
    /// 予算が切れない`InOrder`では、タスクの予算の128回目で真を答え、操作の待ちでない再開がタスクの予算を戻す。
    /// seedの方針は1つ目の項に128より短い予算を引くので、それより前に真を答える (docs/spec/native.mdの「タスク」、
    /// docs/spec/stdlib.mdの「操作の予算」)。
    #[test]
    fn the_spend_budget_row_answers_the_item_budget() {
        assert_eq!(spending(Sched::InOrder), (128, 0));
        let (first, _) = spending(Sched::Seeded(1));
        assert!(first < 128, "{first}");
    }

    /// 根のスコープのセルを待つタスクは、ほかに誰も起こさないので、判定がrunをデッドロックで止める。
    /// デッドロックはどの関数も名指さない (docs/spec/scheduler.mdの「判定」と「誤り、止めること、終わり」)。
    #[test]
    fn a_deadlock_names_no_function() {
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, _| {
                // SAFETY: エントリの外である
                let root = unsafe { scope_of(ctx) };
                // SAFETY: 代役はタスクの項の中で、即値の継続を渡す
                unsafe { AsyncPark(ctx, root, Word::imm(25)) };
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        let error = unsafe { run_stands(&stands, 1, Sched::InOrder) }.unwrap_err();
        assert_eq!(error, RuntimeError::Deadlock);
        assert_eq!(
            error.to_string(),
            "deadlock: every task is waiting and no timer is pending"
        );
    }

    /// 固定したタスクの項の中で読んだ、メインのworkerの`Signs::stack`と、そのときのスタックポインタ。
    type Published = (Option<(usize, usize)>, usize);

    /// 固定したタスクの代役のrunで、タスクごとにそれを動かしたworkerを返す。worker 0のタスク1は`AsyncStartMainRaw`で
    /// タスク2を固定して始める。メインのworkerのタスク2は、`AsyncStartRaw`でタスク3を、開いたスコープに
    /// `AsyncStartInRaw`でタスク4を、`AsyncStartOffMainRaw`でタスク5を始め、スコープを閉じて待つ。3と4は固定を
    /// 引き継ぎ、5は引き継がない (docs/spec/tasks.mdの「`Async` のタスク」)。タスク2の項の中で読んだ、メインのworkerが
    /// フックに書いたスタックの組と、そのときのスタックポインタも返す。
    ///
    /// # Safety
    /// 16 MiBのスタックのスレッドで呼ぶ。
    unsafe fn pinned_starts(
        workers: usize,
    ) -> (
        Vec<(i64, u32)>,
        Option<Published>,
        eml_sched::config::Finished,
    ) {
        let ran = Mutex::new(Vec::new());
        let published = Mutex::new(None);
        let scope = AtomicU64::new(0);
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                let g = unsafe { closure(argv) };
                // SAFETY: エントリの外である
                let (me, pair) = unsafe {
                    on(ctx, |_, worker| {
                        let me = worker.core.index();
                        (me, worker.core.signs().stack(me))
                    })
                };
                ran.lock().unwrap().push((g, me));
                if g == 2 {
                    *published.lock().unwrap() = Some((pair, crate::arch::stack_pointer()));
                }
                // SAFETY: 代役はタスクの項の中で、即値の閉包と継続を渡し、ハンドルは行が返したものである
                unsafe {
                    match g {
                        1 => {
                            let h = AsyncStartMainRaw(ctx, Word::imm(2));
                            AsyncDetach(ctx, h);
                        }
                        2 => {
                            let h = AsyncStartRaw(ctx, Word::imm(3));
                            AsyncDetach(ctx, h);
                            let h = AsyncStartOffMainRaw(ctx, Word::imm(5));
                            AsyncDetach(ctx, h);
                            let s = AsyncOpenScope(ctx, unit());
                            scope.store(s as u64, Ordering::SeqCst);
                            let h = AsyncStartInRaw(ctx, s, Word::imm(4));
                            AsyncDetach(ctx, h);
                            let c = AsyncCloseScope(ctx, s);
                            AsyncPark(ctx, c, Word::imm(20));
                            return;
                        }
                        _ => {}
                    }
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume: Stand::raw(|ctx, _| {
                let s = scope.load(Ordering::SeqCst) as i64;
                // SAFETY: 代役はタスクの項の中で、即値を渡す
                unsafe {
                    AsyncLeaveScope(ctx, s);
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        let finished = unsafe { run_stands(&stands, workers, Sched::InOrder) }.unwrap();
        drop(stands);
        let mut ran = ran.into_inner().unwrap();
        ran.sort();
        (ran, published.into_inner().unwrap(), finished)
    }

    /// 固定して始めたタスクと、それが始めて固定を引き継ぐタスクはメインのworkerで動き、`start_off_main`の行で始めた
    /// タスクはworker 1..N-1の輪 (workerが1つならworker 0) で動く。メインのworkerはN番目である。
    /// `Finished.pinned_tasks`は固定した3つを数える (docs/spec/scheduler.mdの「メインのworker」)。メインのworkerは
    /// 最初の項を開くときに呼ぶスレッドを測り、その組をフックに書く。そのため、固定したタスクの項の中の`Signs::stack`は
    /// その16 MiBのスレッドの組を返す。`base`は項のスタックポインタより下にあり、`top`は測ったときのスタックポインタ
    /// なので、項のスタックポインタの近くにある (docs/spec/native.mdの「タスクの上限」)。
    #[test]
    fn a_pinned_start_and_its_children_run_on_the_main_worker() {
        for (workers, off) in [(1, 0), (2, 1)] {
            let main = workers as u32;
            // SAFETY: 16 MiBのスレッドで呼ぶ
            let (ran, published, finished) =
                crate::stack::tests::on_a_large_thread(|| unsafe { pinned_starts(workers) });
            let (pair, sp) = published.expect("the pinned task ran");
            let (base, top) = pair
                .unwrap_or_else(|| panic!("workers {workers}: the main worker published no stack"));
            assert!(
                base < sp && sp - base < 16 << 20 && sp.abs_diff(top) < 1 << 20,
                "workers {workers}: {base:#x} {sp:#x} {top:#x}"
            );
            assert_eq!(
                ran,
                [(1, 0), (2, main), (3, main), (4, main), (5, off)],
                "workers {workers}"
            );
            assert_eq!(finished.pinned_tasks, 3, "workers {workers}");
        }
    }

    /// `eml_fatal`へ進むテスト。AddressSanitizerのジョブは、`fatal::`をleakの検出を切ったstepで流す
    /// (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
    mod fatal {
        use super::*;

        /// 根の項の中で`AsyncReady`を呼ぶ`Door`の本体。行は誤りを記録して`eml_fatal`へ進むので、この関数は代役と違い、
        /// 落とすものを持つフレームを経ずに行を呼ぶ。
        ///
        /// # Safety
        /// `eml_enter`が`Thunk`として呼ぶだけである (型の文書)。`ctx`はworkerの`Ctx`で、`argv`は根の項の語である。
        unsafe extern "C" fn ready_outside(
            ctx: *mut std::ffi::c_void,
            _entry: *const u8,
            argv: *mut u64,
        ) {
            // SAFETY: 呼ぶ側の約束。根の項の`argv`は少なくとも1語である
            unsafe {
                argv.write(Word::UNIT.bits() as u64);
                AsyncReady::<Checked>(ctx.cast(), Word::UNIT);
            }
        }

        /// タスクの項で、終わり方を2回預ける`Door`の本体。2回目は誤りを記録して`eml_fatal`へ進む。
        ///
        /// # Safety
        /// `ready_outside`と同じ。`argv`はタスクの項の語で、閉包は即値である。
        unsafe extern "C" fn finish_twice(
            ctx: *mut std::ffi::c_void,
            _entry: *const u8,
            _argv: *mut u64,
        ) {
            // SAFETY: 呼ぶ側の約束。預ける値は即値である
            unsafe {
                AsyncFinishOk::<Checked>(ctx.cast(), Word::UNIT);
                AsyncFinishOk::<Checked>(ctx.cast(), Word::UNIT);
            }
        }

        /// `body`を`code`のない`Door`にする。
        fn door_of(body: crate::Thunk) -> Door {
            Door {
                thunk: body,
                code: std::ptr::null(),
                params: 0,
            }
        }

        /// タスクの外で呼んだ`Async`の待ちと、2回目の終わり方は、内部の誤りでrunを止める。
        #[test]
        fn a_row_out_of_place_stops_the_run() {
            let internal = |what| {
                Err(RuntimeError::Fault {
                    fault: RunFault::Internal(what),
                    function: NATIVE_CODE.to_string(),
                    at: None,
                    trace: None,
                })
            };
            let idle = Stand::idle();
            let doors = [idle.door(); 4].map(Some);
            // SAFETY: `ready_outside`は`eml_enter`の中で行を呼ぶだけで、ほかの入口は何もしない
            let ran = unsafe {
                run_configured(
                    door_of(ready_outside),
                    doors,
                    Some(unit_result()),
                    config(1),
                    Room::default(),
                )
            };
            assert_eq!(ran, internal("an Async operation runs outside a task"));
            let main = one_task(|_| Word::UNIT);
            let [_, resume, resume_io, job] = doors;
            // SAFETY: `finish_twice`は`eml_enter`の中で行を呼ぶだけである
            let ran = unsafe {
                run_configured(
                    main.door(),
                    [Some(door_of(finish_twice)), resume, resume_io, job],
                    Some(unit_result()),
                    config(1),
                    Room::default(),
                )
            };
            assert_eq!(ran, internal("a task finishes twice or outside a task"));
        }
    }

    /// 予算を使う行は、呼ぶたびに項の予算から1つ使う。seedの方針の予算は128を超えないので、1つの項で128回呼べば、その後の
    /// `WorkerCore::spend`は切れた予算を答える。タスク1は1つ目の項でタスクを128個始め、譲った後の2つ目の項でそのハンドルを
    /// 128個手放す (docs/spec/scheduler.mdの「操作の予算」)。
    #[test]
    fn a_spending_row_spends_the_item_budget() {
        const N: usize = 128;
        let handles = Mutex::new(Vec::new());
        let spent = Mutex::new(Vec::new());
        let exhausted = |ctx| {
            // SAFETY: エントリの外である
            unsafe { on(ctx, |_, worker| worker.core.spend()) }
        };
        let stands = Stands {
            main: tasks(1),
            start: Stand::raw(|ctx, argv| {
                // SAFETY: `start`の項の中である
                match unsafe { closure(argv) } {
                    1 => {
                        for _ in 0..N {
                            // SAFETY: 代役はタスクの項の中で、即値の閉包を渡す
                            let h = unsafe { AsyncStartRaw(ctx, Word::imm(2)) };
                            handles.lock().unwrap().push(h);
                        }
                        spent.lock().unwrap().push(("start", exhausted(ctx)));
                        // SAFETY: 上と同じ
                        unsafe { AsyncReady(ctx, Word::UNIT) };
                    }
                    // SAFETY: 代役はタスクの項の中で、即値を預ける
                    _ => unsafe {
                        AsyncFinishOk(ctx, Word::UNIT);
                    },
                }
            }),
            resume: Stand::raw(|ctx, _| {
                for h in std::mem::take(&mut *handles.lock().unwrap()) {
                    // SAFETY: 代役はタスクの項の中で、`AsyncStartRaw`が返したハンドルを渡す
                    unsafe { AsyncDetach(ctx, h) };
                }
                spent.lock().unwrap().push(("detach", exhausted(ctx)));
                // SAFETY: 代役はタスクの項の中で、即値を預ける
                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
            }),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は行のエントリだけを使う
        unsafe { ran(&stands, Sched::Seeded(1)) };
        assert_eq!(*spent.lock().unwrap(), [("start", true), ("detach", true)]);
    }
}
