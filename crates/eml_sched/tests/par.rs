//! `par`のforkとjoin。右の子は親の開いた一覧の仕事で、親のフレームで動くか、ほかのworkerが取る。その子が送り返す値も扱
//! う (docs/spec/scheduler.mdの「`par`のforkとjoin」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、`fork::fork`と`fork::join`、`support`の補助のもの、項が自分の`Ctx`で行う
// ヒープの操作である。親は右の子の閉包を自分の`Ctx`に割り当て、その1つの参照を`fork`に渡す。右の子は、その場で動くか取
// られるかによらず、子のIDの下でそれを1回放し、結果を自分の`Ctx`に割り当てる。取られた子は結果を`WorkerCore::set_end`に
// 渡す。親は、その結果か`wait_join`が返した語を子のIDとともに`join`に渡し、`join`が返すものを1回放す。IDの切り替えは、
// 空の`evv`をそれ自身と取り替える。

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use eml_heap::layout::data_first;
use eml_heap::{Checked, Control, Ctx, Limits, Stop, Word};
use eml_io::Clock;
use eml_io::Doorbell;
use eml_sched::cells::CellRef;
use eml_sched::config::{self, RunConfig};
use eml_sched::core::WorkerCore;
use eml_sched::error::{CodeAt, RunFault};
use eml_sched::exec::{Halt, Place};
use eml_sched::fork;
use eml_sched::job::{Done, End, Item, Root};
use eml_sched::policy::{InOrder, Point, Policy, ShellPoint};
use eml_sched::run::{Cause, JOB_TAG, Phase, Signs, Stopped};
use eml_sched::sequence::Outcome;
use eml_steps::Label;
use eml_steps::idle::Effect as Idle;

use crate::support::{
    Hook, Latch, control, finish, many, one, open_root, run, run_config, separate, spawn, spawn_on,
    spawn_placed, started,
};

/// 起こしの来ない待ちを落ちるテストにする上限。
const WATCH: Duration = Duration::from_secs(20);

/// 即値に収まらない箱の整数。そのため値は、それを作ったヒープのオブジェクトである。
const BIG: i64 = i64::MAX;

/// 右の子のための、閉包の形のオブジェクト。`ctx`の上に作る。
fn closure(ctx: &mut Ctx<Checked>) -> Word {
    // SAFETY: このファイルの頭の約束による。
    unsafe { ctx.heap_mut() }.alloc_data(0, 0, 1, false)
}

/// 右の子。子のIDの下で閉包を放し、`BIG - n`を返す。
fn right_child(ctx: &mut Ctx<Checked>, g: Word, n: i64) -> Word {
    // SAFETY: このファイルの頭の約束による。
    let heap = unsafe { ctx.heap_mut() };
    // SAFETY: このファイルの頭の約束による。
    unsafe { heap.decref(g) }.unwrap();
    heap.alloc_int(BIG - n)
}

/// 右の子の数を読み戻し、値を放す。
pub fn number(ctx: &mut Ctx<Checked>, value: Word) -> i64 {
    // SAFETY: このファイルの頭の約束による。
    let heap = unsafe { ctx.heap_mut() };
    // SAFETY: このファイルの頭の約束による。
    let n = BIG - unsafe { heap.unbox_int(value) }.unwrap();
    // SAFETY: このファイルの頭の約束による。
    unsafe { heap.decref(value) }.unwrap();
    n
}

/// joinが右の値をどう得たか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Got {
    InPlace,
    Taken,
}

/// fork `(id, serial)`のjoinを、エンジンと同じく行う。自分の仕事は子のIDの下で親のフレームで動かし、そうでなければ値を
/// 待つ。その後で`join`がそれを移し戻し、IDを退かせる。joinした値を返す。
pub fn join_of<P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<Checked>,
    (id, serial): (u32, u64),
    n: i64,
) -> (Word, Got) {
    let parent = ctx.heap().worker();
    let (right, got) = match fork::take_own(core, serial).unwrap() {
        Some(job) => {
            assert_eq!(job.id, id);
            assert_eq!(
                job.done,
                Done::Join {
                    worker: core.index()
                }
            );
            // SAFETY: このファイルの頭の約束による。
            let _unit = unsafe { ctx.switch_task(Word::UNIT, id) };
            assert_eq!(ctx.heap().worker(), id);
            let right = right_child(ctx, job.g.into_word(), n);
            // SAFETY: このファイルの頭の約束による。
            let _unit = unsafe { ctx.switch_task(Word::UNIT, parent) };
            (right, Got::InPlace)
        }
        None => (
            fork::wait_join(core, serial)
                .expect("the taken child sends its value")
                .into_end()
                .word(),
            Got::Taken,
        ),
    };
    // SAFETY: このファイルの頭の約束による。
    let joined = unsafe { fork::join(ctx, right, id) }.unwrap();
    (joined, got)
}

/// 新しい閉包で右の子をforkする。取ったworkerは`site`で、1つのテストの仕事を見分ける。
pub fn fork_at<P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<Checked>,
    site: u64,
) -> (u32, u64) {
    let g = closure(ctx);
    // SAFETY: このファイルの頭の約束による。
    unsafe { fork::fork(core, ctx, g, site) }.unwrap()
}

/// 取った子の項。仕事のIDの下で動くことを確かめ、閉包を放し、終わりを置く。
pub fn take<P: Policy>(core: &mut WorkerCore<P>, ctx: &mut Ctx<Checked>, g: Word, id: u32, n: i64) {
    assert_eq!(ctx.heap().worker(), id);
    let end = right_child(ctx, g, n);
    core.set_end(End::Value(end));
}

/// worker `k`が`Phase::Join`を示すまでyieldする。`wait_join`は`k`の欄のlockを持つ区間の中でphaseを書き、そのlockを放す
/// のは条件変数の待ちだけなので、その欄の後の区間は、`k`が待ち始めた後にだけ動く。worker `k`のそれより前のどの
/// `wait_join`も戻った後にだけ呼ぶ。runでのworkerの最初の待ちではいつもそうで、今の呼ぶ側はどれもその最初の待ちを待つ。
/// `wait_join`は`Join`と、それを終える`Run`を自分の欄の区間の中で書くので、そのとき読んだ`Join`は待つ待ちのものである。
pub fn until_joining(signs: &Signs, k: u32) {
    while signs.phase(k) != Phase::Join {
        thread::yield_now();
    }
}

/// workerが1つのrunでは誰も右の子を取らない。joinは、子のIDの下で親のフレームで、空の`evv`からそれを動かし、joinは待た
/// ない。
#[test]
fn both_children_run_in_the_parents_frames_when_nobody_takes() {
    let left = AtomicBool::new(false);
    let seen = Mutex::new(None);
    let scripts = one(|core, ctx, item| {
        if let Item::Root(Root::Main) = item {
            let forked = fork_at(core, ctx, 0);
            assert_ne!(forked.0, ctx.heap().worker());
            assert_eq!(ctx.evv_word(), Word::UNIT);
            left.store(true, Ordering::Relaxed);
            let (value, got) = join_of(core, ctx, forked, 7);
            *seen.lock().unwrap() = Some((number(ctx, value), got, ctx.heap().worker()));
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    assert!(left.load(Ordering::Relaxed));
    assert_eq!(*seen.lock().unwrap(), Some((7, Got::InPlace, 0)));
    assert_eq!(outcome.counts.join_waits, 0);
    assert_eq!(outcome.counts.claims, 0);
}

/// 親がjoinで待つ間に、worker 1が右の子を取り、子のIDの下で動かす。値は`Notice::Joined`を通して戻り、親はそれを自分のID
/// の下に移し戻す。
#[test]
fn a_taken_child_sends_its_value_back() {
    let taken = Latch::default();
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let forked = fork_at(core, ctx, 0);
                taken.wait();
                let (value, got) = join_of(core, ctx, forked, 5);
                seen.lock()
                    .unwrap()
                    .push(("joined", number(ctx, value), got == Got::Taken));
            }
            Item::Job(job) => {
                assert_eq!(core.signs().current(1), JOB_TAG);
                taken.open();
                until_joining(core.signs(), 0);
                take(core, ctx, job.g.into_word(), job.id, 5);
                seen.lock()
                    .unwrap()
                    .push(("taken", core.index() as i64, true));
            }
            Item::Entry(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, InOrder, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(
        *seen.lock().unwrap(),
        [("taken", 1, true), ("joined", 5, true)]
    );
    assert_eq!(outcome.counts.join_waits, 1);
    assert_eq!(outcome.counts.claims, 1);
}

/// 取られた子がpanicで終わると、メッセージの語と位置が`Notice::Joined`を通してそのまま戻る。親は、メッセージの語を自分の
/// IDの下に移し戻す。
#[test]
fn a_taken_childs_panic_end_is_sent_back() {
    let taken = Latch::default();
    let seen = Mutex::new(None);
    let at = CodeAt {
        function: 0x2000,
        site: None,
    };
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let (id, serial) = fork_at(core, ctx, 0);
                taken.wait();
                assert!(fork::take_own(core, serial).unwrap().is_none());
                let End::Panic { message, at, .. } = fork::wait_join(core, serial)
                    .expect("the taken child sends its end")
                    .into_end()
                else {
                    panic!("the child ends with a panic");
                };
                // SAFETY: このファイルの頭の約束による。
                let message = unsafe { fork::join(ctx, message, id) }.unwrap();
                *seen.lock().unwrap() = Some((number(ctx, message), at, ctx.heap().owned_by(id)));
            }
            Item::Job(job) => {
                taken.open();
                until_joining(core.signs(), 0);
                let message = right_child(ctx, job.g.into_word(), 5);
                core.set_end(End::Panic {
                    message,
                    at: Some(at),
                    trace: None,
                });
            }
            Item::Entry(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, InOrder, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), Some((5, Some(at), 0)));
}

/// 取られた子を閉じると、取ったworkerは自分のIDに戻る。worker 1が`Done::Join`の仕事を取って終え、runは成功する。runが
/// 返したworker 1の`Ctx`は、子のIDではなく自分のIDの下にある。どのworkerのヒープもID 0の下で始まる
/// (`Heap::with_owners`) ので、それは0である。
#[test]
fn a_taker_returns_to_its_home_id_after_a_taken_child() {
    let taken = Latch::default();
    let child = AtomicU32::new(0);
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let forked = fork_at(core, ctx, 0);
                taken.wait();
                let (value, got) = join_of(core, ctx, forked, 3);
                assert_eq!((number(ctx, value), got), (3, Got::Taken));
            }
            Item::Job(job) => {
                child.store(job.id, Ordering::Relaxed);
                taken.open();
                until_joining(core.signs(), 0);
                take(core, ctx, job.g.into_word(), job.id, 3);
            }
            Item::Entry(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, InOrder, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    let child = child.load(Ordering::Relaxed);
    assert_ne!(child, 0);
    let taker = outcome
        .retired
        .into_iter()
        .find(|retiree| retiree.place == Place::Worker(1))
        .and_then(|retiree| retiree.retired)
        .expect("worker 1 retires its ctx");
    assert_eq!(taker.heap().worker(), 0, "the child's ID is {child}");
}

/// joinで待つworkerの席。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seat {
    Worker0,
    Peer,
    Main,
}

const SEATS: [Seat; 3] = [Seat::Worker0, Seat::Peer, Seat::Main];

impl Seat {
    /// 待つworkerと取ったworkerの番号。
    fn workers(self) -> (u32, u32) {
        match self {
            Seat::Worker0 => (0, 1),
            Seat::Peer => (1, 0),
            Seat::Main => (1, 0),
        }
    }
}

/// 席`seat`のworkerがforkし、ほかのworkerが右の子を持つ間にjoinで待つrun。取ったworkerは、待つworkerが待つまで待ち、
/// `stop`を呼んで止まる。runの結果と、`wait_join`が返したものを返す。
fn a_waiter_on(
    seat: Seat,
    max_bytes: usize,
    stop: &(dyn Fn(&mut Ctx<Checked>) + Sync),
) -> (Outcome<Option<Ctx<Checked>>>, Option<Stop>, Phase) {
    let (waiter, taker) = seat.workers();
    let taken = Latch::default();
    let taker_left = Latch::default();
    let got = Mutex::new(None);
    let signs = Mutex::new(None);
    // 止めるビットに対する監視のスレッドの`wake_all`は、取ったworkerより先に待つworkerに記録させうる。そのため待つworkerの
    // 項は、`wait_join`が戻った後で、取ったworkerがループを出るまで待つ
    let hook = Hook::new(|k, point| {
        if (k, point) == (taker, Point::Shell(ShellPoint::Leave)) {
            taker_left.open();
        }
    });
    let wait_here = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>| {
        *signs.lock().unwrap() = Some((core.signs().clone(), core.index()));
        let (_, serial) = fork_at(core, ctx, 0);
        taken.wait();
        assert!(fork::take_own(core, serial).unwrap().is_none());
        let left = fork::wait_join(core, serial).map(|_| ());
        *got.lock().unwrap() = Some(left);
        taker_left.wait();
        Err(Halt::Stopped)
    };
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => match seat {
                Seat::Worker0 => return wait_here(core, ctx),
                Seat::Peer => {
                    let scope = open_root(core);
                    spawn_on(core, ctx, scope, 1);
                }
                Seat::Main => {
                    let scope = open_root(core);
                    spawn_placed(core, ctx, scope, true);
                }
            },
            Item::Entry(entry) => {
                started(core, entry.cell);
                return wait_here(core, ctx);
            }
            Item::Job(_) => {
                taken.open();
                until_joining(core.signs(), waiter);
                stop(ctx);
                return Err(Halt::Stopped);
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let n = match seat {
        Seat::Main => 1,
        Seat::Worker0 | Seat::Peer => 2,
    };
    let control = std::sync::Arc::new(Control::new(Limits {
        workers: n,
        max_bytes,
        ..Limits::default()
    }));
    let scripts = many(n + usize::from(seat == Seat::Main), hook, &enter);
    let outcome = match seat {
        Seat::Main => separate(&scripts, &control, None),
        Seat::Worker0 | Seat::Peer => run(&scripts, &control),
    };
    let got = got.lock().unwrap().take().expect("the waiter waited");
    let (signs, k) = signs.lock().unwrap().take().expect("the waiter forked");
    (outcome, got.err(), signs.phase(k))
}

/// runの終わりは、joinで待つworkerに、worker 0でも、worker 1..N-1のworkerでも、メインのworkerでも届く。待つworkerが待つ
/// 間に取ったworkerが止まり、そのループがENDを立て、すべての欄を終えてすべてのworkerを起こし、待ちは`Stop::Ended`で出る。
#[test]
fn a_join_wait_sees_end() {
    for seat in SEATS {
        let (outcome, got, phase) = a_waiter_on(seat, usize::MAX, &|_| {});
        assert_eq!(got, Some(Stop::Ended), "the waiter on {seat:?}");
        assert_eq!(
            phase,
            Phase::Run,
            "the waiter's phase after the run on {seat:?}"
        );
        assert_eq!(
            outcome.stop,
            Some(Stopped {
                worker: seat.workers().1,
                cause: Cause::Halt,
            }),
            "the stop with the waiter on {seat:?}"
        );
    }
}

/// 席`seat`のworkerがforkし、ほかのworkerが右の子を持つ間にjoinで待つrun。取ったworkerは、待つworkerが待つまで待ち、
/// その後で、runの外の書き手と同じく、`raise`で止めるビットを立てて呼び鈴を鳴らすが、誰も起こさない。待つworkerを起こせる
/// のは監視のスレッドだけである。取ったworkerは、待つworkerのループが出るまで待ってから止まる。runの結果と、`wait_join`が
/// 返したものを返す。
fn a_waiter_woken_by_the_monitor(
    seat: Seat,
    raise: fn(&Control),
) -> (Outcome<Option<Ctx<Checked>>>, Option<Stop>) {
    let (waiter, _) = seat.workers();
    let bell = Doorbell::new().unwrap();
    let taken = Latch::default();
    let left = Latch::default();
    let got = Mutex::new(None);
    let hook = Hook::new(|k, point| {
        if (k, point) == (waiter, Point::Shell(ShellPoint::Leave)) {
            left.open();
        }
    });
    let wait_here = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>| {
        let (_, serial) = fork_at(core, ctx, 0);
        taken.wait();
        assert!(fork::take_own(core, serial).unwrap().is_none());
        *got.lock().unwrap() = Some(fork::wait_join(core, serial).map(|_| ()));
        Err(Halt::Stopped)
    };
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => match seat {
                Seat::Worker0 => return wait_here(core, ctx),
                Seat::Peer => {
                    let scope = open_root(core);
                    spawn_on(core, ctx, scope, 1);
                }
                Seat::Main => {
                    let scope = open_root(core);
                    spawn_placed(core, ctx, scope, true);
                }
            },
            Item::Entry(entry) => {
                started(core, entry.cell);
                return wait_here(core, ctx);
            }
            Item::Job(_) => {
                taken.open();
                until_joining(core.signs(), waiter);
                raise(core.control());
                bell.ring();
                left.wait();
                return Err(Halt::Stopped);
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let n = match seat {
        Seat::Main => 1,
        Seat::Worker0 | Seat::Peer => 2,
    };
    let control = control(n);
    let scripts = many(n + usize::from(seat == Seat::Main), hook, &enter);
    let config = RunConfig::new(Clock::virtual_time())
        .with_control(control.clone())
        .with_doorbell(bell.clone());
    let config = match seat {
        Seat::Main => config.with_seat(config::Seat::Separate),
        Seat::Worker0 | Seat::Peer => config,
    };
    let outcome = run_config(&scripts, &config, None);
    control.clear();
    let got = got.lock().unwrap().take().expect("the waiter waited");
    (outcome, got.err())
}

/// runの外で立てた`INTERRUPT`は、joinで待つworkerに、worker 0でも、worker 1..N-1のworkerでも、メインのworkerでも届く。
/// 立てた者は誰も起こさないので、待ちを起こすのは監視のスレッドの`wake_all`である。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not support the doorbell's `fcntl` and `poll`"
)]
fn a_join_wait_sees_interrupt() {
    for seat in SEATS {
        let (outcome, got) = a_waiter_woken_by_the_monitor(seat, Control::interrupt);
        assert_eq!(got, Some(Stop::Interrupted), "the waiter on {seat:?}");
        assert_eq!(
            outcome.stop,
            Some(Stopped {
                worker: seat.workers().0,
                cause: Cause::Halt,
            }),
            "the stop with the waiter on {seat:?}"
        );
    }
}

/// `TERMINATE`も同じく、監視のスレッドがjoinで待つworkerに届ける。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not support the doorbell's `fcntl` and `poll`"
)]
fn a_join_wait_sees_terminate() {
    for seat in SEATS {
        let (outcome, got) = a_waiter_woken_by_the_monitor(seat, Control::terminate);
        assert_eq!(got, Some(Stop::Terminated), "the waiter on {seat:?}");
        assert_eq!(
            outcome.stop,
            Some(Stopped {
                worker: seat.workers().0,
                cause: Cause::Halt,
            }),
            "the stop with the waiter on {seat:?}"
        );
    }
}

/// 確保量の上限は、joinで待つworkerに届く。取ったworkerは`max_bytes`を超えて確保し、それはすべての止める語にMEMORYを立
/// てるが、誰も起こさない。取ったworkerの次のpollが止まり、そのループがすべてのworkerを起こし、待ちはMEMORYを読む。
#[test]
fn a_join_wait_sees_memory() {
    for seat in SEATS {
        let charge = |ctx: &mut Ctx<Checked>| {
            let control = ctx.heap().control().clone();
            while control.stop_bits() & Control::MEMORY == 0 {
                // SAFETY: このファイルの頭の約束による。止まったrunの語は放さない。
                let _kept = unsafe { ctx.heap_mut() }.alloc_data(0, 0, 1 << 16, false);
            }
        };
        let (outcome, got, _) = a_waiter_on(seat, 1 << 19, &charge);
        assert_eq!(got, Some(Stop::MemoryLimit), "the waiter on {seat:?}");
        assert_eq!(
            outcome.stop,
            Some(Stopped {
                worker: seat.workers().1,
                cause: Cause::Halt,
            }),
            "the stop with the waiter on {seat:?}"
        );
    }
}

/// 取った子の実行時エラーはrunを終わらせる。取ったworkerの項が止まり、runはそれを止まりとして記録し、親の待ちはrunの終
/// わりで出る。
#[test]
fn a_taken_childs_error_ends_the_run() {
    let taken = Latch::default();
    let got = Mutex::new(None);
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let (_, serial) = fork_at(core, ctx, 0);
                taken.wait();
                assert!(fork::take_own(core, serial).unwrap().is_none());
                *got.lock().unwrap() = fork::wait_join(core, serial).err();
                return Err(Halt::Stopped);
            }
            Item::Job(_) => {
                taken.open();
                return Err(Halt::Stopped);
            }
            Item::Entry(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, InOrder, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 1,
            cause: Cause::Halt,
        })
    );
    assert_eq!(*got.lock().unwrap(), Some(Stop::Ended));
}

/// 自分の仕事がより新しいjoinの仕事の後ろに載っているjoinは、待ちではない。workerのjoinは入れ子になるので、`take_own`は
/// それを内部の誤りとして返す。
#[test]
fn a_none_behind_a_newer_join_is_an_internal_error() {
    let seen = Mutex::new(None);
    let scripts = one(|core, ctx, item| {
        if let Item::Root(Root::Main) = item {
            let (_, older) = fork_at(core, ctx, 0);
            let (_, newer) = fork_at(core, ctx, 1);
            assert!(older < newer);
            *seen.lock().unwrap() = Some(fork::take_own(core, older).map(|job| job.is_some()));
            return Err(Halt::Stopped);
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(
        *seen.lock().unwrap(),
        Some(Err(RunFault::Internal(
            "a join's own job is behind a newer one"
        )))
    );
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Halt,
        })
    );
}

/// 左の子の中のforkは入れ子になる。内側のjoinは内側の仕事を、外側のjoinは外側の仕事を取り、それぞれ自分の子のIDの下で動
/// かす。
#[test]
fn nested_forks_join_in_order() {
    let seen = Mutex::new(Vec::new());
    let scripts = one(|core, ctx, item| {
        if let Item::Root(Root::Main) = item {
            let outer = fork_at(core, ctx, 0);
            let inner = fork_at(core, ctx, 1);
            assert_ne!(outer.0, inner.0);
            let (value, got) = join_of(core, ctx, inner, 2);
            seen.lock().unwrap().push((number(ctx, value), got));
            let (value, got) = join_of(core, ctx, outer, 1);
            seen.lock().unwrap().push((number(ctx, value), got));
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    assert_eq!(
        *seen.lock().unwrap(),
        [(2, Got::InPlace), (1, Got::InPlace)]
    );
}

/// joinは、何も数えていない子のIDを退かせるので、検査モードのヒープの次のforkはそれを使い回す。
#[test]
fn a_join_retires_the_childs_id() {
    let ids = Mutex::new(Vec::new());
    let scripts = one(|core, ctx, item| {
        if let Item::Root(Root::Main) = item {
            for n in 0..2 {
                let forked = fork_at(core, ctx, 0);
                let (value, _) = join_of(core, ctx, forked, n);
                number(ctx, value);
                ids.lock()
                    .unwrap()
                    .push((forked.0, ctx.heap().owned_by(forked.0)));
            }
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    let ids = ids.lock().unwrap().clone();
    assert_ne!(ids[0].0, 0);
    assert_eq!(ids[0], ids[1]);
    assert_eq!(ids[0].1, 0);
}

/// joinの待ちは自分の`Joined`の知らせだけを取る。待つ間にそのworkerに置いたタスクは受け箱に残り、ループはjoinの後でそれ
/// を始める。
#[test]
fn a_join_wait_leaves_other_notices_in_the_inbox() {
    let scope = Mutex::new(None::<CellRef>);
    let taken = Latch::default();
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                *scope.lock().unwrap() = Some(open_root(core));
                let forked = fork_at(core, ctx, 0);
                taken.wait();
                let (value, got) = join_of(core, ctx, forked, 3);
                seen.lock().unwrap().push(("joined", number(ctx, value)));
                assert_eq!(got, Got::Taken);
            }
            Item::Job(job) => {
                // タスクの持ち主はworker 0なので、`cells`は値より先にそれに`Place`の知らせを送る
                let scope = scope.lock().unwrap().unwrap();
                spawn_on(core, ctx, scope, 0);
                taken.open();
                take(core, ctx, job.g.into_word(), job.id, 3);
            }
            Item::Entry(entry) => {
                seen.lock().unwrap().push(("task", core.index() as i64));
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, InOrder, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [("joined", 3), ("task", 0)]);
}

/// 右の子の値。`lin`のオブジェクトと、rcが1のオブジェクトを持つ。
fn pair(ctx: &mut Ctx<Checked>, n: i64) -> Word {
    // SAFETY: このファイルの頭の約束による。
    let heap = unsafe { ctx.heap_mut() };
    let pair = heap.alloc_data(0, 2, 0, false);
    let lin = heap.alloc_data(0, 0, 1, true);
    let int = heap.alloc_int(BIG - n);
    let first = data_first(2, false);
    // SAFETY: このファイルの頭の約束による。組は今作った局所の物体で、2つの語の参照は組に移る。
    unsafe {
        heap.set_field(pair, first, lin).unwrap();
        heap.set_field(pair, first + 1, int).unwrap();
    }
    pair
}

/// `pair`の値の数を読み、値を放す。
fn unpair(ctx: &mut Ctx<Checked>, value: Word) -> i64 {
    // SAFETY: このファイルの頭の約束による。
    let heap = unsafe { ctx.heap_mut() };
    // SAFETY: このファイルの頭の約束による。
    let int = unsafe { heap.field(value, data_first(2, false) + 1) }.unwrap();
    // SAFETY: このファイルの頭の約束による。
    let n = BIG - unsafe { heap.unbox_int(int) }.unwrap();
    // SAFETY: このファイルの頭の約束による。
    unsafe { heap.decref(value) }.unwrap();
    n
}

/// 呼ぶ側の今のIDを親とし、worker 1が取る右の子が`pair`の値を返すforkとjoin。親は仕事が取られるまで待つ。その数と、join
/// の後に子のIDが数えるものの数を返す。
fn a_taken_pair<P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<Checked>,
    taken: &Latch,
) -> (i64, u64) {
    let parent = ctx.heap().worker();
    let (id, serial) = fork_at(core, ctx, 9);
    taken.wait();
    assert!(fork::take_own(core, serial).unwrap().is_none());
    let right = fork::wait_join(core, serial).unwrap().into_end().word();
    assert_eq!(ctx.heap().worker(), parent);
    // SAFETY: このファイルの頭の約束による。
    let value = unsafe { fork::join(ctx, right, id) }.unwrap();
    (unpair(ctx, value), ctx.heap().owned_by(id))
}

/// 取られた`pair`の仕事 (`site`は9) の項。仕事のIDの下で`pair`の値を返す。
fn take_pair<P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<Checked>,
    g: Word,
    id: u32,
    taken: &Latch,
) {
    assert_eq!(ctx.heap().worker(), id);
    // SAFETY: このファイルの頭の約束による。
    unsafe { ctx.heap_mut().decref(g) }.unwrap();
    let end = pair(ctx, 4);
    core.set_end(End::Value(end));
    taken.open();
}

/// タスクは、そのworkerの番号ではない自分のIDの下でforkする。worker 1が右の子を取り、その値は`lin`のオブジェクトとrcが1
/// のオブジェクトを持つ。取ったworkerはそれに子のIDへの印を付け、タスクはそれをタスクのIDの下に移し戻し、子のIDには数が
/// 残らない。
#[test]
fn a_fork_inside_a_task_joins_a_taken_child() {
    let taken = Latch::default();
    let seen = Mutex::new(None);
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                assert_ne!(ctx.heap().worker(), core.index());
                *seen.lock().unwrap() = Some(a_taken_pair(core, ctx, &taken));
                finish(core, ctx, entry.cell);
            }
            Item::Job(job) => take_pair(core, ctx, job.g.into_word(), job.id, &taken),
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, InOrder, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), Some((4, 0)));
}

/// worker 1の最初の眠りの後のどの走査も`then`が開くまで止め、その眠りで`slept`を開く。
#[derive(Clone)]
pub struct HoldScan<'a> {
    pub asleep: &'a AtomicBool,
    pub slept: &'a Latch,
    pub then: &'a Latch,
}

impl Policy for HoldScan<'_> {
    fn at(&self, worker: u32, point: Point) {
        if worker != 1 {
            return;
        }
        match point {
            Point::Kernel(Label::Idle(Idle::Sleep)) => {
                self.asleep.store(true, Ordering::SeqCst);
                self.slept.open();
            }
            Point::Kernel(Label::Idle(Idle::Scan)) if self.asleep.load(Ordering::SeqCst) => {
                self.then.wait()
            }
            _ => {}
        }
    }
}

/// 同じことを1段下で行う。worker 0は右の子を自分のフレームでその子のIDの下で動かし、その子がforkする。worker 1が内側の
/// 右の子を取り、内側のjoinはその値を外側の子のIDの下に移し戻す。
#[test]
fn a_nested_fork_joins_a_taken_child() {
    let asleep = AtomicBool::new(false);
    let (slept, in_place, taken) = (Latch::default(), Latch::default(), Latch::default());
    let seen = Mutex::new(None);
    let enter = |core: &mut WorkerCore<HoldScan>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                slept.wait();
                let parent = ctx.heap().worker();
                let (outer, serial) = fork_at(core, ctx, 0);
                // worker 1が走査するのは、ここで外側の仕事を取った後だけである
                let job = fork::take_own(core, serial)
                    .unwrap()
                    .expect("the outer job is own");
                in_place.open();
                // SAFETY: このファイルの頭の約束による。
                let _unit = unsafe { ctx.switch_task(Word::UNIT, outer) };
                let inner = a_taken_pair(core, ctx, &taken);
                let right = right_child(ctx, job.g.into_word(), 1);
                // SAFETY: このファイルの頭の約束による。
                let _unit = unsafe { ctx.switch_task(Word::UNIT, parent) };
                // SAFETY: このファイルの頭の約束による。
                let value = unsafe { fork::join(ctx, right, outer) }.unwrap();
                *seen.lock().unwrap() =
                    Some((inner, number(ctx, value), ctx.heap().owned_by(outer)));
            }
            Item::Job(job) => take_pair(core, ctx, job.g.into_word(), job.id, &taken),
            Item::Entry(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let hook = HoldScan {
        asleep: &asleep,
        slept: &slept,
        then: &in_place,
    };
    let scripts = many(2, hook, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), Some(((4, 0), 1, 0)));
    assert_eq!(outcome.counts.claims, 1);
}

/// 1つの親の、取られた2つのjoin。一方は他方の左の子の中にある。親が内側のものを待つ間に外側の値が届き、どの待ちも自分の
/// 通し番号の知らせだけを取る。
#[test]
fn a_join_wait_takes_only_its_own_serial() {
    let (outer_taken, inner_taken, outer_sent) =
        (Latch::default(), Latch::default(), Latch::default());
    let closing = AtomicU32::new(u32::MAX);
    let seen = Mutex::new(Vec::new());
    let hook = Hook::new(|k, _| {
        // 外側の仕事を取ったworkerは、項を閉じた後の最初の地点より前にその`Joined`を送る
        if closing.load(Ordering::SeqCst) == k {
            closing.store(u32::MAX, Ordering::SeqCst);
            outer_sent.open();
        }
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let outer = fork_at(core, ctx, 1);
                outer_taken.wait();
                let inner = fork_at(core, ctx, 2);
                inner_taken.wait();
                let (value, got) = join_of(core, ctx, inner, 2);
                seen.lock().unwrap().push((number(ctx, value), got));
                let (value, got) = join_of(core, ctx, outer, 1);
                seen.lock().unwrap().push((number(ctx, value), got));
            }
            Item::Job(job) if job.site == 1 => {
                outer_taken.open();
                until_joining(core.signs(), 0);
                take(core, ctx, job.g.into_word(), job.id, 1);
                closing.store(core.index(), Ordering::SeqCst);
            }
            Item::Job(job) => {
                inner_taken.open();
                outer_sent.wait();
                take(core, ctx, job.g.into_word(), job.id, 2);
            }
            Item::Entry(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(3, hook.clone(), &enter);
    let outcome = run(&scripts, &control(3));
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [(2, Got::Taken), (1, Got::Taken)]);
    assert_eq!(outcome.counts.join_waits, 1);
    assert_eq!(
        hook.shell(0),
        [
            ShellPoint::JoinWait,
            ShellPoint::Linger,
            ShellPoint::JoinWait,
            ShellPoint::Leave
        ]
    );
}

/// 取った仕事を終えたworkerは探す側として入り、居残る間は`searching`に数えられるので、その間のforkは起こしを渡さない。
/// worker 1だけが眠り、worker 2が空きの手順の最初の地点で止まる間に、worker 0が1つ目の子をforkする。その起こしで
/// worker 1が起きて子を取る。起こしで起きたworker 1は居残らない。worker 2はその後で眠る。子を終えたworker 1は入口
/// `Search`から入り、居残りの地点で止まる。その間にworker 0が2つ目の子をforkすると、眠ったworker 2がいても起こしを
/// 渡さない。居残りを終えたworker 1の走査がその子を取る (docs/spec/scheduler.mdの「眠りと起こし」)。
#[test]
fn a_lingering_searcher_keeps_a_fork_off_the_wake_path() {
    let (one_asleep, took_a, two_asleep) = (Latch::default(), Latch::default(), Latch::default());
    let (lingering, pushed, took_b) = (Latch::default(), Latch::default(), Latch::default());
    let two_held = Latch::default();
    let (slept, two_slept, lingered) = (
        AtomicBool::new(false),
        AtomicBool::new(false),
        AtomicBool::new(false),
    );
    let (held_two, works) = (AtomicBool::new(false), AtomicU32::new(0));
    let hook = Hook::opening(
        vec![
            (1, vec![&one_asleep, &took_a, &lingering, &took_b]),
            (2, vec![&two_held, &two_asleep]),
            (0, vec![&pushed]),
        ],
        |k, point| match (k, point) {
            (1, Point::Kernel(Label::Idle(Idle::Sleep))) if !slept.swap(true, Ordering::SeqCst) => {
                one_asleep.open()
            }
            (2, Point::Kernel(Label::Idle(Idle::IncSleepers)))
                if !held_two.swap(true, Ordering::SeqCst) =>
            {
                two_held.open();
                took_a.wait()
            }
            (2, Point::Kernel(Label::Idle(Idle::Sleep)))
                if !two_slept.swap(true, Ordering::SeqCst) =>
            {
                two_asleep.open()
            }
            (1, Point::Kernel(Label::Idle(Idle::Work))) => {
                match works.fetch_add(1, Ordering::SeqCst) {
                    0 => took_a.open(),
                    1 => took_b.open(),
                    _ => {}
                }
            }
            (1, Point::Shell(ShellPoint::Linger)) if !lingered.swap(true, Ordering::SeqCst) => {
                lingering.open();
                pushed.wait();
            }
            _ => {}
        },
    );
    let ran = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                one_asleep.wait();
                // worker 2のループの`Foreign`は空きの手順より前に来る。worker 2が空きの手順の最初の地点で止まるまで
                // 待たないと、worker 2が1つ目の子を取りうる
                two_held.wait();
                let a = fork_at(core, ctx, 1);
                took_a.wait();
                let (value, got) = join_of(core, ctx, a, 1);
                assert_eq!((number(ctx, value), got), (1, Got::Taken));
                assert!(
                    lingering.wait_for(WATCH),
                    "worker 1 did not linger within {WATCH:?}"
                );
                let b = fork_at(core, ctx, 2);
                pushed.open();
                took_b.wait();
                let (value, got) = join_of(core, ctx, b, 2);
                assert_eq!((number(ctx, value), got), (2, Got::Taken));
            }
            Item::Job(job) => {
                ran.lock().unwrap().push((job.site, core.index()));
                if job.site == 1 {
                    two_asleep.wait();
                }
                take(core, ctx, job.g.into_word(), job.id, job.site as i64);
            }
            Item::Entry(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(3, hook.clone(), &enter);
    let outcome = run(&scripts, &control(3));
    assert_eq!(outcome.stop, None);
    assert_eq!(*ran.lock().unwrap(), [(1, 1), (2, 1)]);
    // 1つ目の`Push`は眠ったworker 1に起こしを渡し、居残る探す側のいる2つ目の`Push`は渡さない
    let owner = hook.labels(0);
    let pushes: Vec<usize> = (0..owner.len())
        .filter(|&at| owner[at] == Label::Idle(Idle::Push))
        .collect();
    assert_eq!(pushes.len(), 2);
    assert_eq!(owner[pushes[0] + 1], Label::Idle(Idle::PassOn));
    assert_eq!(owner[pushes[1] + 1], Label::Idle(Idle::Work));
    // worker 1は、起こしで起きた後には居残らず、取った仕事の後の入口では`IncSearching`の直後に居残る
    let taker = hook.points(1);
    let at = |from: usize, point: Point| {
        from + taker[from..]
            .iter()
            .position(|&p| p == point)
            .unwrap_or_else(|| panic!("no {point:?} after {from}"))
    };
    let delist = at(0, Point::Kernel(Label::Idle(Idle::Delist)));
    let first_work = at(delist, Point::Kernel(Label::Idle(Idle::Work)));
    assert!(!taker[delist..first_work].contains(&Point::Shell(ShellPoint::Linger)));
    let linger = at(first_work, Point::Shell(ShellPoint::Linger));
    let idle_after: Vec<Point> = taker[first_work + 1..=linger]
        .iter()
        .copied()
        .filter(|p| matches!(p, Point::Kernel(Label::Idle(_)) | Point::Shell(_)))
        .collect();
    assert_eq!(
        idle_after,
        [
            Point::Kernel(Label::Idle(Idle::IncSearching)),
            Point::Shell(ShellPoint::Linger)
        ]
    );
    assert_eq!(taker[linger + 1], Point::Kernel(Label::Idle(Idle::Scan)));
    assert_eq!(outcome.counts.claims, 2);
}

/// 取られた子の`Joined`が受け箱に届いた後に、それを取らずに戻る項は、内部の誤りである。`Joined`を待つ間、forkは片付い
/// ておらずdeckの語は0でないので、項を閉じる確かめがそれを見つける。受け箱はforkを残したまま取られず、`Joined`はループに
/// 会わない。
#[test]
fn an_item_that_returns_without_taking_its_joined_notice_is_an_internal_error() {
    let (taken, sent) = (Latch::default(), Latch::default());
    let closing = AtomicBool::new(false);
    let hook = Hook::new(|k, _| {
        if k == 1 && closing.swap(false, Ordering::SeqCst) {
            sent.open();
        }
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                open_root(core);
                fork_at(core, ctx, 0);
                taken.wait();
                sent.wait();
            }
            Item::Job(job) => {
                taken.open();
                take(core, ctx, job.g.into_word(), job.id, 0);
                closing.store(true, Ordering::SeqCst);
            }
            Item::Entry(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Fault(RunFault::Internal(
                "an item returns with a fork it did not join"
            )),
        })
    );
}

/// joinしなかったforkを残して戻る項は、ループの内部の誤りで、項を閉じるときに見つかる。`main`は、どのworkerも取らない
/// 右の子をforkし、joinせずに戻る。
#[test]
fn an_item_that_returns_with_an_unjoined_fork_is_an_internal_error() {
    let scripts = one(|core, ctx, item| {
        if item == Item::Root(Root::Main) {
            // SAFETY: このファイルの頭の約束による。閉包は即値である。
            unsafe { fork::fork(core, ctx, Word::UNIT, 0) }.unwrap();
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Fault(RunFault::Internal(
                "an item returns with a fork it did not join"
            )),
        })
    );
}
