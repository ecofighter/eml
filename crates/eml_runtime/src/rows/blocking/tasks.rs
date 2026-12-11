//! `blocking`のCの関数の受け付けと取り出しのエントリを、代役の`Door`のrunで呼ぶテスト (docs/spec/native.mdの
//! 「Cの関数の呼び出し」)。代役は生成したコードの代わりに`eml_x_c_submit`を呼び、`AsyncParkIo`で待ち、再開の項で
//! `eml_x_c_take`を呼ぶ。Cの関数の表は`Room::c`でrunに渡す。仮想の時計のテストのdriverは、仕事を受け付けの中で
//! 走らせる (docs/spec/io.mdの「時計と driver」)。`eml_enter`を通るので、Miriでは流さない
//! (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(all(test, not(miri)))]
mod stands {
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    use eml_heap::{Checked, Ctx, Fault, PagePin, Word};
    use eml_io::Clock;
    use eml_sched::cells::{CANCELLED, IO_CANCELLED, WOKE};
    use eml_sched::config::Sched;

    use super::super::fixtures::{
        self, Table, add_one_def, fill_def, fill_gated_def, kept, made_def, noted,
    };
    use crate::c::{eml_x_c_submit, eml_x_c_take};
    use crate::exec::tasks::{
        Room, Stand, Stands, config, open_root, run_configured, spawn_on, unit_result,
    };
    use crate::image::Slice;
    use crate::rows::task::async_::{AsyncFinishOk, AsyncParkIo};
    use crate::worker::Worker;

    /// 大きい物体のページに置かれる配列の要素の数。
    const LARGE: usize = 10_000;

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

    /// 項の`Ctx`が置いた失敗を取り出す。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn take_fault(ctx: *mut Ctx<Checked>) -> Option<Fault> {
        // SAFETY: 呼ぶ側の約束。この借用は文で終わる
        unsafe { (*ctx).take_fault() }
    }

    /// 再開の項の`argv`の、継続と起こしと操作の番号。
    ///
    /// # Safety
    /// `argv`は`resume_io`の項の3語である。
    unsafe fn resumed(argv: *mut Word) -> (Word, i64, i64) {
        // SAFETY: 呼ぶ側の約束
        let [k, wake, op] = [0, 1, 2].map(|j| unsafe { argv.add(j).read() });
        (k, wake.bits() as i64, op.bits() as i64)
    }

    /// 要素が`n`個で、どれも0の`MutUnboxedArray`の語。
    ///
    /// # Safety
    /// `on`と同じ。
    unsafe fn array(ctx: *mut Ctx<Checked>, n: usize) -> Word {
        // SAFETY: 呼ぶ側の約束。この借用は文で終わる
        unsafe { (*ctx).heap_mut().alloc_unboxed(n, 0, false) }
    }

    /// 配列`w`の要素と、要素0の位置。
    ///
    /// # Safety
    /// `on`と同じ。`w`は項のヒープの生きている配列である。
    unsafe fn elements(ctx: *mut Ctx<Checked>, w: Word) -> (Vec<u64>, usize) {
        // SAFETY: 呼ぶ側の約束。この借用は文で終わる
        unsafe {
            let heap = (*ctx).heap();
            let at = heap.unboxed_ptr(w).unwrap();
            let n = heap.unboxed_len(w).unwrap();
            (std::slice::from_raw_parts(at, n).to_vec(), at.addr())
        }
    }

    /// 1つのタスクの代役のrunを`workers`個のworkerで流す。タスクはworker `owner`に置く。runの終わりの検査は、何も
    /// 残っていないことを確かめる。
    ///
    /// # Safety
    /// 代役は行のエントリと、根を開いてタスクを置く補助と、項の`Ctx`の語を作り手放すことだけをする。
    unsafe fn ran(
        table: &Table,
        start: Stand<'_>,
        resume_io: Stand<'_>,
        workers: usize,
        owner: u32,
        sched: Sched,
        clock: Clock,
    ) {
        let stands = Stands {
            main: Stand::new(move |ctx, worker, argv| {
                // SAFETY: `main`の代役の中で、`argv`はrunのもので、閉包は即値である
                unsafe {
                    let scope = open_root(worker, argv);
                    spawn_on(ctx, worker, scope, Word::imm(1), owner);
                }
            }),
            start,
            resume: Stand::idle(),
            resume_io,
            job: Stand::idle(),
        };
        let mut config = config(workers);
        config.sched = sched;
        config.clock = clock;
        let room = Room {
            c: Slice::new(&table.rows),
            ..Room::default()
        };
        // SAFETY: 呼ぶ側の約束。`table`はrunの間生きている
        let finished = unsafe {
            run_configured(
                stands.main.door(),
                stands.doors(),
                Some(unit_result()),
                config,
                room,
            )
        };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(stands.panicked(), Vec::<String>::new());
    }

    /// 受け付けは引数の語を仕事に渡してtokenを返し、取り出しは結果の語を`out`に書く。Cの関数はプールの仕事として
    /// 走る。
    #[test]
    fn a_blocking_call_answers_through_submit_and_take() {
        let table = Table::new(vec![add_one_def()]);
        let cfn = table.cfn(0);
        let out = Mutex::new(None);
        let start = Stand::raw(|ctx, _| {
            let argv = [Word::from_bits(41)];
            // SAFETY: 代役はタスクの項の中で、行の仮引数の数の語と即値の継続を渡す
            unsafe {
                let t = eml_x_c_submit(ctx, cfn, argv.as_ptr());
                assert!(take_fault(ctx).is_none());
                AsyncParkIo(ctx, t, Word::imm(1));
            }
        });
        let resume_io = Stand::raw(|ctx, argv| {
            // SAFETY: 再開の項の中である。物体の引数はない
            unsafe {
                let (_, wake, op) = resumed(argv);
                assert_eq!(wake, WOKE);
                let mut w = Word::UNIT;
                eml_x_c_take(ctx, cfn, op, wake, std::ptr::null(), &raw mut w);
                assert!(take_fault(ctx).is_none());
                *out.lock().unwrap() = Some(w);
                AsyncFinishOk(ctx, Word::UNIT);
            }
        });
        // SAFETY: 代役は行のエントリだけを使う
        unsafe {
            ran(
                &table,
                start,
                resume_io,
                1,
                0,
                Sched::InOrder,
                Clock::virtual_time(),
            )
        };
        assert_eq!(*out.lock().unwrap(), Some(Word::from_bits(42)));
        assert_eq!(noted(41).len(), 1);
    }

    /// 小さい`MutUnboxedArray`は写して渡し、取り出しが写しを配列に書き戻す。大きい物体のページにある配列は、留めて
    /// その場の位置を貸すので、Cはヒープの配列に書く (docs/spec/native.mdの「`blocking` の呼び出し」)。
    #[test]
    fn a_take_writes_a_small_copy_back_and_a_large_array_is_written_in_place() {
        for n in [3, LARGE] {
            let table = Table::new(vec![fill_def()]);
            let cfn = table.cfn(0);
            let lent = Mutex::new(None);
            let seen = Mutex::new(None);
            let start = Stand::raw(|ctx, _| {
                // SAFETY: 代役はタスクの項の中で、項のヒープに作った配列と即値を渡す。配列は再開まで代役が持つ
                unsafe {
                    let a = array(ctx, n);
                    *lent.lock().unwrap() = Some(a);
                    let argv = [a, Word::from_bits(n)];
                    let t = eml_x_c_submit(ctx, cfn, argv.as_ptr());
                    assert!(take_fault(ctx).is_none());
                    AsyncParkIo(ctx, t, Word::imm(1));
                }
            });
            let resume_io = Stand::raw(|ctx, argv| {
                let a = lent.lock().unwrap().take().unwrap();
                // SAFETY: 再開の項の中で、受け付けに渡した配列を物体の引数として渡し、読んでから手放す
                unsafe {
                    let (_, wake, op) = resumed(argv);
                    let mut w = Word::imm(7);
                    eml_x_c_take(ctx, cfn, op, wake, &a, &raw mut w);
                    assert!(take_fault(ctx).is_none());
                    assert_eq!(w, Word::UNIT);
                    *seen.lock().unwrap() = Some(elements(ctx, a));
                    on(ctx, |ctx, _| ctx.heap_mut().decref(a).unwrap());
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            });
            // SAFETY: 代役は行のエントリと、項のヒープの配列だけを使う
            unsafe {
                ran(
                    &table,
                    start,
                    resume_io,
                    1,
                    0,
                    Sched::InOrder,
                    Clock::virtual_time(),
                )
            };
            let (values, at) = seen.lock().unwrap().take().unwrap();
            let expected: Vec<u64> = (1..=n as u64).collect();
            assert_eq!(values, expected, "{n} elements");
            let place = kept(n as i64).unwrap() as usize;
            assert_eq!(place == at, n == LARGE, "{n} elements");
        }
    }

    /// 取り消しで取る取り出しは、仕事の答えをタスクのworkerの上で落とし、Cが返したハンドルはそのとき型のdtorで1回だけ
    /// 壊れる。タスクは取り消しの失敗を受ける (docs/spec/declarations.mdの「`extern "C"`」)。
    #[test]
    fn a_cancelled_take_destroys_the_returned_handle_on_the_workers_thread() {
        let table = Table::new(vec![made_def()]);
        let cfn = table.cfn(0);
        let seen = Mutex::new(None);
        let start = Stand::raw(|ctx, _| {
            let argv = [Word::from_bits(9001)];
            // SAFETY: 代役はタスクの項の中で、行の仮引数の数の語と即値の継続を渡す
            unsafe {
                let t = eml_x_c_submit(ctx, cfn, argv.as_ptr());
                assert!(take_fault(ctx).is_none());
                AsyncParkIo(ctx, t, Word::imm(1));
            }
        });
        let resume_io = Stand::raw(|ctx, argv| {
            // SAFETY: 再開の項の中である。取り消しで再開したタスクと同じに取り、置かれた失敗を取り出す
            unsafe {
                let (_, _, op) = resumed(argv);
                let mut w = Word::imm(7);
                eml_x_c_take(ctx, cfn, op, CANCELLED, std::ptr::null(), &raw mut w);
                let raised = match take_fault(ctx) {
                    Some(Fault::Raised(r)) => (r.kind, r.message.into_string()),
                    other => panic!("{other:?}"),
                };
                *seen.lock().unwrap() = Some((raised, w, thread::current().id(), noted(-9001)));
                AsyncFinishOk(ctx, Word::UNIT);
            }
        });
        // SAFETY: 代役は行のエントリだけを使う
        unsafe {
            ran(
                &table,
                start,
                resume_io,
                1,
                0,
                Sched::InOrder,
                Clock::virtual_time(),
            )
        };
        let (raised, w, worker, destroyed) = seen.lock().unwrap().take().unwrap();
        assert_eq!(raised, (IO_CANCELLED, "task was cancelled".to_owned()));
        assert_eq!(w, Word::UNIT);
        assert_eq!(destroyed, [worker]);
        assert_eq!(noted(-9001), []);
    }

    /// 受け付けも取り出しも項の予算を1つずつ使う。seedの方針の予算は128を超えないので、1つの項で128回受け付ければ、
    /// その後の`WorkerCore::spend`は切れた予算を答える。仕事は1つずつ待って取り出す (docs/spec/scheduler.mdの
    /// 「操作の予算」)。
    #[test]
    fn a_blocking_call_spends_the_item_budget() {
        const N: usize = 128;
        let table = Table::new(vec![add_one_def()]);
        let cfn = table.cfn(0);
        let tokens = Mutex::new(Vec::new());
        let spent = Mutex::new(None);
        let taken = Mutex::new(0);
        let start = Stand::raw(|ctx, _| {
            // SAFETY: 代役はタスクの項の中で、行の仮引数の数の語と即値の継続を渡す
            unsafe {
                for i in 0..N {
                    let argv = [Word::from_bits(100_000 + i)];
                    let t = eml_x_c_submit(ctx, cfn, argv.as_ptr());
                    assert!(take_fault(ctx).is_none());
                    tokens.lock().unwrap().push(t);
                }
                *spent.lock().unwrap() = Some(on(ctx, |_, worker| worker.core.spend()));
                let t = tokens.lock().unwrap().remove(0);
                AsyncParkIo(ctx, t, Word::imm(1));
            }
        });
        let resume_io = Stand::raw(|ctx, argv| {
            // SAFETY: 再開の項の中である。物体の引数はない
            unsafe {
                let (_, wake, op) = resumed(argv);
                let mut w = Word::UNIT;
                eml_x_c_take(ctx, cfn, op, wake, std::ptr::null(), &raw mut w);
                assert!(take_fault(ctx).is_none());
                *taken.lock().unwrap() += 1;
                let next = {
                    let mut tokens = tokens.lock().unwrap();
                    (!tokens.is_empty()).then(|| tokens.remove(0))
                };
                match next {
                    Some(t) => AsyncParkIo(ctx, t, Word::imm(1)),
                    None => AsyncFinishOk(ctx, Word::UNIT),
                };
            }
        });
        // SAFETY: 代役は行のエントリだけを使う
        unsafe {
            ran(
                &table,
                start,
                resume_io,
                1,
                0,
                Sched::Seeded(1),
                Clock::virtual_time(),
            )
        };
        assert_eq!(*spent.lock().unwrap(), Some(true));
        assert_eq!(*taken.lock().unwrap(), N);
        for i in 0..N {
            assert_eq!(noted(100_000 + i as i64).len(), 1);
        }
    }

    /// worker 1のタスクの`blocking`の呼び出しは、worker 1のdriverのプールのスレッドで走り、小さい配列の写しは取り出しで
    /// worker 1のヒープの配列に書き戻る。本物の時計の2つのworkerのrunである。
    #[test]
    fn a_blocking_call_on_another_worker_runs_on_its_pool() {
        let table = Table::new(vec![add_one_def(), fill_def()]);
        let (add, fill) = (table.cfn(0), table.cfn(1));
        let lent = Mutex::new(None);
        let seen = Mutex::new(Vec::new());
        let start = Stand::raw(|ctx, _| {
            // SAFETY: 代役はタスクの項の中で、行の仮引数の数の語と即値の継続を渡す
            unsafe {
                let argv = [Word::from_bits(200_041)];
                let t = eml_x_c_submit(ctx, add, argv.as_ptr());
                assert!(take_fault(ctx).is_none());
                AsyncParkIo(ctx, t, Word::imm(1));
            }
        });
        let resume_io = Stand::raw(|ctx, argv| {
            // SAFETY: 再開の項の中で、受け付けに渡した配列を物体の引数として渡し、読んでから手放す
            unsafe {
                let (k, wake, op) = resumed(argv);
                assert_eq!(wake, WOKE);
                let mut w = Word::UNIT;
                if k == Word::imm(1) {
                    eml_x_c_take(ctx, add, op, wake, std::ptr::null(), &raw mut w);
                    assert!(take_fault(ctx).is_none());
                    let me = on(ctx, |_, worker| worker.core.index());
                    seen.lock().unwrap().push(format!("{} {me}", w.bits()));
                    let a = array(ctx, 4);
                    *lent.lock().unwrap() = Some(a);
                    let argv = [a, Word::from_bits(4)];
                    let t = eml_x_c_submit(ctx, fill, argv.as_ptr());
                    assert!(take_fault(ctx).is_none());
                    AsyncParkIo(ctx, t, Word::imm(2));
                } else {
                    let a = lent.lock().unwrap().take().unwrap();
                    eml_x_c_take(ctx, fill, op, wake, &a, &raw mut w);
                    assert!(take_fault(ctx).is_none());
                    seen.lock()
                        .unwrap()
                        .push(format!("{:?}", elements(ctx, a).0));
                    on(ctx, |ctx, _| ctx.heap_mut().decref(a).unwrap());
                    AsyncFinishOk(ctx, Word::UNIT);
                }
            }
        });
        // SAFETY: 代役は行のエントリと、項のヒープの配列だけを使う
        unsafe {
            ran(
                &table,
                start,
                resume_io,
                2,
                1,
                Sched::InOrder,
                Clock::real(),
            )
        };
        assert_eq!(*seen.lock().unwrap(), ["200042 1", "[1, 2, 3, 4]"]);
        let ran_on = noted(200_041);
        assert_eq!(ran_on.len(), 1);
        assert_ne!(ran_on[0], thread::current().id());
        assert!(kept(4).is_some());
    }

    /// 割り込みで止めたrunは、戻らない呼び出しを静止で見捨てる。貸した大きい配列のページは、runがヒープを落とした後も
    /// 留めが残し、Cは戻る前にそこへ書く。仕事は書いた後で留めを落とす (docs/spec/object-model.mdの「`unsafe` の核」の
    /// T16とT17)。
    #[test]
    fn an_abandoned_call_keeps_its_lent_page_until_it_returns() {
        const GATE: i64 = 300_000;
        let table = Table::new(vec![fill_gated_def()]);
        let cfn = table.cfn(0);
        let start = Stand::raw(|ctx, _| {
            // SAFETY: 代役はタスクの項の中で、項のヒープに作った配列と即値を渡す。配列はrunの終わりまで手放さない
            unsafe {
                let a = array(ctx, LARGE);
                let argv = [a, Word::from_bits(LARGE), Word::from_bits(GATE as usize)];
                let t = eml_x_c_submit(ctx, cfn, argv.as_ptr());
                assert!(take_fault(ctx).is_none());
                AsyncParkIo(ctx, t, a);
            }
        });
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                // SAFETY: `main`の代役の中で、`argv`はrunのもので、閉包は即値である
                unsafe {
                    let scope = open_root(worker, argv);
                    spawn_on(ctx, worker, scope, Word::imm(1), 0);
                }
            }),
            start,
            resume: Stand::idle(),
            resume_io: Stand::raw(|_, _| panic!("the abandoned call resumed its task")),
            job: Stand::idle(),
        };
        let config = config(1)
            .with_clock(Clock::real())
            .with_job_budget(Duration::from_millis(20));
        let control = Arc::clone(&config.control);
        let interrupter = thread::spawn(move || {
            assert!(fixtures::wait(GATE), "the call never started");
            control.interrupt();
        });
        let room = Room {
            c: Slice::new(&table.rows),
            ..Room::default()
        };
        // SAFETY: 代役は行のエントリと、項のヒープの配列だけを使う。`table`はrunの間生きている
        let finished = unsafe {
            run_configured(
                stands.main.door(),
                stands.doors(),
                Some(unit_result()),
                config,
                room,
            )
        };
        interrupter.join().unwrap();
        // 鍵を開けるとCが書いて留めを落とすので、取り置きはその前に見る
        let at = kept(GATE).unwrap() as usize;
        let parked = PagePin::parked(at);
        fixtures::open(GATE + 1);
        let written = fixtures::wait(GATE + 2);
        let error = finished.unwrap_err();
        assert!(error.interrupted(), "{error:?}");
        assert_eq!(stands.panicked(), Vec::<String>::new());
        assert!(parked, "the lent page was not parked");
        assert!(written, "C did not write the array");
    }
}
