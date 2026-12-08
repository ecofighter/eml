//! カーネルの状態の関数を、シェルなしに呼ぶ (docs/implementation/architecture.mdの「`eml_steps`の内部」)。どの関数も
//! 誤用を値で答え、2つのrunのものは混ざらない。

use std::sync::{Arc, Mutex, MutexGuard};

use eml_steps::board::Board;
use eml_steps::set::Set;
use eml_steps::slot::{Exit, Gate, Own, Parked, Published, Ring, Slot};

type S = Slot<u32, u8>;

fn is_sync<T: Send + Sync>() {}

/// runのカーネルの状態。`main`はメインのworkerで、なければ0、`virt`は仮想の時計である。
fn run(n: usize, main: usize, virt: bool) -> (Arc<Board>, Vec<Mutex<S>>, Mutex<Set>) {
    let (board, slots, set) = Board::new::<u32, u8>(n, main, virt).unwrap();
    (
        board,
        slots.into_iter().map(Mutex::new).collect(),
        Mutex::new(set),
    )
}

fn lock(slots: &[Mutex<S>], k: usize) -> MutexGuard<'_, S> {
    slots[k].lock().unwrap()
}

#[test]
fn the_kernel_objects_cross_threads() {
    is_sync::<Mutex<S>>();
    is_sync::<Mutex<Set>>();
    is_sync::<Arc<Board>>();
}

#[test]
fn a_board_refuses_no_workers_and_too_many() {
    assert!(Board::new::<u32, u8>(0, 0, true).is_none());
    assert!(Board::new::<u32, u8>(usize::MAX / 2 + 1, 0, true).is_none());
    let (board, slots, _) = Board::new::<u32, u8>(3, 0, true).unwrap();
    assert_eq!((board.n(), slots.len()), (3, 3));
}

/// 2つのpeerが眠る。`running`を0にしたほうが`WakeZero`を負い、`Own`はそれを`owed`として読む。どの誤用も値で答える。
#[test]
fn the_last_peer_owes_the_wake() {
    let (board, slots, _) = run(3, 0, true);
    let at = |k| lock(&slots, k);
    assert_eq!(at(0).park(false), Parked::Slept);
    assert_eq!(at(1).park(false), Parked::Slept);
    assert_eq!(board.count(), Some(true));
    assert_eq!(at(2).park(false), Parked::Zero);
    let own = at(0).own_counts();
    assert_eq!(
        own,
        Some(Own {
            inbox: false,
            woken: false,
            others_running: false,
            owed: true,
            holds: false,
        })
    );
    assert_eq!(at(0).own_facts(false, false, false), Some(false));
    assert_eq!(at(0).wake_zero(2), Some(Ring::Sleeper));
    assert!(at(0).restart());
    // 誤用は前提で除かず、値で答える
    assert_eq!(at(1).park(false), Parked::Misuse);
    assert_eq!(at(0).wake_zero(1), None);
    assert_eq!(at(0).wake_zero(9), None);
    assert_eq!(at(1).wake_zero(2), None);
    assert_eq!(board.count(), None);
    assert!(!board.raise_sleepers(1));
    assert!(!board.raise_sleepers(9));
    // 知らせは眠りを終え、眠っていたworkerはそれを読む
    assert_eq!(at(1).send(7), Ring::Sleeper);
    assert_eq!(at(1).sleep_exit(false), Exit::Woke { other: true });
    assert_eq!(at(1).park(false), Parked::Misuse);
    assert_eq!(at(0).pass(1), Gate::Passed);
    assert_eq!(at(1).wake(), Ring::Quiet);
    assert_eq!(at(1).park(false), Parked::Awake { other: true });
    assert_eq!(at(1).take_notices(), [7]);
}

/// 別のrunの欄は混ざらない。どの関数も自分の欄の`Board`で答えるので、run Bの欄0は、`WakeZero`を負わないrun Bの
/// worker 2について答える。
#[test]
fn two_runs_do_not_mix() {
    let (_a, a, _) = run(3, 0, true);
    let (_b, b, _) = run(3, 0, true);
    assert_eq!(lock(&a, 0).park(false), Parked::Slept);
    assert_eq!(lock(&a, 1).park(false), Parked::Slept);
    assert_eq!(lock(&a, 2).park(false), Parked::Zero);
    assert_eq!(lock(&b, 0).wake_zero(2), None);
    assert_eq!(lock(&a, 0).wake_zero(2), Some(Ring::Sleeper));
}

/// 取る側は仕事を載せたまま眠らない。仕事が取られた後は眠る。
#[test]
fn a_listed_job_keeps_its_owner_awake() {
    let (board, slots, _) = run(2, 0, true);
    let at = |k| lock(&slots, k);
    assert_eq!(at(1).publish(5, false), Published::Done(0));
    assert!(board.lists());
    assert_eq!(at(1).park(false), Parked::Listed);
    assert_eq!(at(0).scan_visit(1), Some(None));
    assert_eq!(at(1).scan_visit(0), Some(Some((0, 5))));
    assert!(!board.lists());
    assert_eq!(at(1).park(false), Parked::Slept);
    // 眠ったworkerは出さない
    assert_eq!(at(1).publish(6, false), Published::Misuse);
}

/// 眠りの集合が空でなく、探すworkerがいなければ、出すことは起こしを渡させる。渡す側は取り出したworkerを起こすまで
/// その起こしを負う。
#[test]
fn a_publish_passes_a_wake_on_to_a_sleeper() {
    let (board, slots, set) = run(3, 0, false);
    let at = |k| lock(&slots, k);
    assert!(board.raise_sleepers(2));
    assert!(set.lock().unwrap().enlist(2));
    assert_eq!(at(2).park(false), Parked::Slept);
    assert_eq!(at(1).publish(4, true), Published::PassOn(0));
    assert_eq!(set.lock().unwrap().pass_on(1), Some(Some(2)));
    // 起こしを負う間、渡す側は出さない
    assert_eq!(at(1).publish(5, true), Published::Misuse);
    assert_eq!(at(1).carry_wake(1), None);
    assert_eq!(at(2).carry_wake(1), Some(Ring::Sleeper));
    assert_eq!(at(2).sleep_exit(false), Exit::Woke { other: false });
    assert_eq!(set.lock().unwrap().delist(2), Some(false));
    assert!(board.lower_sleepers(2));
    assert!(board.raise_searching(2));
    assert_eq!(at(1).publish(5, true), Published::Done(1));
    assert!(board.lower_searching(2));
    assert_eq!(at(1).take_own(1), Some(5));
    assert_eq!(at(1).newest_join(), Some(0));
    assert_eq!(set.lock().unwrap().pass_on(1), Some(None));
}

/// worker 0が時計を持つ間、起こされたpeerは眠りを終えるが、門を通らない。
#[test]
fn the_gate_holds_a_woken_peer() {
    let (board, slots, _) = run(2, 0, true);
    let at = |k| lock(&slots, k);
    assert_eq!(at(1).park(false), Parked::Slept);
    assert_eq!(at(0).park(false), Parked::Zero);
    assert_eq!(board.count(), Some(false));
    assert!(at(0).own_counts().is_some());
    assert_eq!(at(0).own_facts(false, false, false), Some(true));
    assert_eq!(at(0).hold(), Some(true));
    assert_eq!(at(1).wake(), Ring::Sleeper);
    assert_eq!(at(1).sleep_exit(false), Exit::Woke { other: false });
    assert_eq!(at(0).pass(1), Gate::Held);
    assert_eq!(at(1).park(false), Parked::Misuse);
    assert!(at(0).free());
    assert!(!at(0).free());
    assert_eq!(at(0).pass(1), Gate::Passed);
    // 数えられたpeerは止めを拒む
    assert_eq!(board.count(), Some(true));
    assert!(at(0).own_counts().is_some());
    assert_eq!(at(0).hold(), Some(false));
}

/// 本物の時計では何も止めない。眠りの出口はすぐに起きた位置で、門は使わない。
#[test]
fn the_real_clock_has_no_gate() {
    let (board, slots, _) = run(2, 0, false);
    let at = |k| lock(&slots, k);
    assert_eq!(at(1).park(false), Parked::Slept);
    assert_eq!(at(0).park(false), Parked::Zero);
    assert_eq!(board.count(), Some(false));
    assert!(at(0).own_counts().is_some());
    assert_eq!(at(0).hold(), None);
    assert_eq!(at(1).wake(), Ring::Sleeper);
    assert_eq!(at(1).sleep_exit(false), Exit::Woke { other: false });
    assert_eq!(at(0).pass(1), Gate::Misuse);
    assert_eq!(at(1).park(false), Parked::Zero);
    assert_eq!(at(1).woke(false), None);
    assert_eq!(at(0).wake_zero(1), Some(Ring::Sleeper));
    // driverの待ちが自分で戻った: 眠った形を終えて数え直す
    assert_eq!(at(1).woke(false), Some(true));
    assert_eq!(board.count(), Some(true));
}

/// メインのworker (ここではworker 2) は取る側でない。仕事を載せたまま眠り、`rise`で自分の眠りを終え、peerと同じく
/// 門を通る。worker 0が時計を持つ間、その`rise`は門で止まる。
#[test]
fn the_main_worker_sleeps_with_a_listed_job_and_rises_through_the_gate() {
    let (board, slots, _) = run(3, 2, true);
    let at = |k| lock(&slots, k);
    assert_eq!(at(2).publish(5, false), Published::Done(0));
    assert_eq!(at(2).park(false), Parked::Slept);
    assert_eq!(at(1).park(false), Parked::Slept);
    // 何も準備がなければ眠ったままで、取る側は`rise`を使えない
    assert_eq!(at(2).rise(false), Some(false));
    assert_eq!(at(1).rise(true), None);
    assert_eq!(at(0).park(false), Parked::Zero);
    assert_eq!(board.count(), Some(false));
    assert!(at(0).own_counts().is_some());
    assert_eq!(at(0).own_facts(false, false, false), Some(true));
    assert_eq!(at(0).hold(), Some(true));
    // 止めの間の自分の`rise`は数えられるが、門で止まる
    assert_eq!(at(2).rise(true), Some(true));
    assert_eq!(at(2).publish(6, false), Published::Misuse);
    assert_eq!(at(0).pass(2), Gate::Held);
    assert!(at(0).free());
    assert_eq!(at(0).pass(2), Gate::Passed);
    assert_eq!(at(2).publish(6, false), Published::Done(1));
    // 起こされたメインのworkerは`ready`なしに起きる
    assert_eq!(at(2).park(false), Parked::Zero);
    assert_eq!(at(0).wake_zero(2), Some(Ring::Sleeper));
    assert_eq!(at(2).wake(), Ring::Sleeper);
    assert_eq!(at(2).rise(false), Some(true));
    assert_eq!(at(0).pass(2), Gate::Passed);
}

/// peerは、worker 0を起こしてからだけ`running`から抜ける。worker 0は位置によらず抜ける。
#[test]
fn a_peer_leaves_after_it_woke_worker_zero() {
    let (board, slots, _) = run(2, 0, true);
    let at = |k| lock(&slots, k);
    assert_eq!(at(0).park(false), Parked::Slept);
    assert!(!at(1).leave());
    assert_eq!(at(1).bye(0), None);
    assert_eq!(at(0).bye(1), Some(Ring::Sleeper));
    assert_eq!(at(0).bye(1), None);
    assert!(at(1).leave());
    assert!(!at(1).leave());
    assert_eq!(board.count(), Some(true));
    assert!(at(0).leave());
    assert!(!at(0).leave());
}

/// joinの待ちは、受け箱の指した知らせだけを取る。
#[test]
fn a_join_takes_its_own_notice() {
    let (_board, slots, _) = run(2, 0, true);
    let at = |k| lock(&slots, k);
    at(1).join_begin();
    assert_eq!(at(1).send(3), Ring::Joiner);
    assert_eq!(at(1).send(4), Ring::Joiner);
    assert_eq!(at(1).notices(), [3, 4]);
    assert_eq!(at(1).join_take(2), None);
    assert_eq!(at(1).join_take(1), Some(4));
    assert_eq!(at(1).send(5), Ring::Quiet);
    at(1).join_begin();
    at(1).join_stop();
    assert_eq!(at(1).send(6), Ring::Quiet);
    assert_eq!(at(1).take_notices(), [3, 5, 6]);
}

/// 多くのスレッドからの眠りと起こし。
#[test]
fn wakes_from_many_threads() {
    let n = 4;
    let (_board, slots, _) = run(n, 0, true);
    let slots = Arc::new(slots);
    let mut threads = Vec::new();
    for k in 1..n {
        let slots = slots.clone();
        threads.push(std::thread::spawn(move || {
            for _ in 0..2000 {
                let parked = lock(&slots, k).park(false);
                match parked {
                    Parked::Zero => {
                        let _ = lock(&slots, 0).wake_zero(k).unwrap();
                    }
                    Parked::Slept => {}
                    Parked::Awake { .. } => continue,
                    Parked::Misuse | Parked::Listed => panic!("misuse"),
                }
                let _ = lock(&slots, (k % (n - 1)) + 1).wake();
                loop {
                    // 欄のlockは答えを受けた文で放す。`match`の中で持ったまま自分を起こすと、同じlockを2回取る
                    let exit = lock(&slots, k).sleep_exit(false);
                    match exit {
                        Exit::Asleep => {
                            let _ = lock(&slots, k).wake();
                        }
                        Exit::Woke { .. } => break,
                        Exit::Misuse => panic!("misuse"),
                    }
                }
                assert_eq!(lock(&slots, 0).pass(k), Gate::Passed);
            }
        }));
    }
    for t in threads {
        t.join().unwrap();
    }
}
