//! カーネルの状態の関数を、シェルなしに呼ぶ (docs/implementation/architecture.mdの「`eml_steps`の内部」)。どの関数も
//! 誤用を値で答え、2つのrunのものは混ざらない。テストは、カーネルが最後に答えた効果を順に行う
//! (docs/spec/scheduler.mdの「眠りと起こし」)。

use std::sync::{Arc, Mutex, MutexGuard};

use eml_steps::board::{At, Board};
use eml_steps::hand::{Hand, Offer, Take};
use eml_steps::idle::Effect as I;
use eml_steps::set::Set;
use eml_steps::slot::{
    Exit, Gate, Grown, Join, Leave, Own, Parked, Published, Rest, Ring, Rise, Slot, Visit,
};
use eml_steps::verdict::{Effect as V, Registered, RootFact};

type S = Slot<u32, u8>;

fn is_sync<T: Send + Sync>() {}

/// 1つのrunのカーネルの状態。
struct Run {
    board: Arc<Board<u8>>,
    slots: Vec<Mutex<S>>,
    set: Mutex<Set<u8>>,
    /// workerごとの手。手はふつうkitを席に置いておき、forkとjoinの間だけ持ち上げる。
    hands: Vec<Mutex<Hand<u8>>>,
}

/// runのカーネルの状態。`main`はメインのworkerで、なければ0、`virt`は仮想の時計である。
fn run(n: usize, main: usize, virt: bool) -> Run {
    let (board, slots, set) = Board::<u8>::new::<u32>(n, main, virt).unwrap();
    let hands = (0..n).map(|k| Mutex::new(Board::hand(&board, k))).collect();
    Run {
        board,
        slots: slots.into_iter().map(Mutex::new).collect(),
        set: Mutex::new(set),
        hands,
    }
}

/// 登録表の区間が読んだもの。`timer`のほかは何もない。
fn registered(timer: bool) -> Registered {
    Registered {
        timer,
        ops: false,
        signal_waiters: false,
        root: RootFact::None,
    }
}

impl Run {
    fn at(&self, k: usize) -> MutexGuard<'_, S> {
        self.slots[k].lock().unwrap()
    }

    fn set(&self) -> MutexGuard<'_, Set<u8>> {
        self.set.lock().unwrap()
    }

    /// worker `k`の手でforkを差し出す。kitに段がなければ、手を置いて自分の欄で段を足し、もう一度差し出す。答えは
    /// `offer`の答えで、手は置いてから返す。
    fn offer(&self, k: usize, job: u8) -> Offer<u8> {
        let mut hand = self.hands[k].lock().unwrap();
        let mut job = job;
        loop {
            hand.lift();
            let offered = hand.offer(job);
            hand.lay();
            match offered {
                Offer::Grow(j) => {
                    assert_eq!(self.at(k).grow(), Grown::Grown);
                    job = j;
                }
                other => return other,
            }
        }
    }

    /// worker `k`が仕事`job`をforkする。答えは通し番号と次の効果である。
    fn fork(&self, k: usize, job: u8) -> (u64, I) {
        let Offer::Done { serial, next } = self.offer(k, job) else {
            panic!("the fork is refused");
        };
        (serial, next)
    }

    /// worker `k`のjoinが、通し番号`serial`のforkを取り戻す。手は置いてから返す。
    fn take(&self, k: usize, serial: u64) -> Take<u8> {
        let mut hand = self.hands[k].lock().unwrap();
        hand.lift();
        let taken = hand.take(serial);
        hand.lay();
        taken
    }

    /// worker `k`の走査。ほかの欄を`k`の次から巡る順に訪れ、仕事を取ったらそこで終える。
    fn scan(&self, k: usize) -> I {
        let n = self.board.n();
        for i in 1..n {
            let visited = self.at((k + i) % n).scan_visit(k);
            match visited {
                Visit::Took { next, .. } => return next,
                Visit::Empty => {}
                Visit::Raced => panic!("raced"),
                Visit::Misuse => panic!("misuse"),
            }
        }
        self.board.scan_end(k).unwrap()
    }

    /// worker `k`が、カーネルの答える効果`e`から順に行う。`Park`、`Sleep`、`Work`か、門で止まった`Gate`で止まり、その
    /// 効果を返す。ループにすることはない。
    fn go(&self, k: usize, e: I) -> I {
        self.go_with(k, e, false)
    }

    /// `go`と同じで、`Delist`にはループにすることがあるか (`other`) を渡す。
    fn go_with(&self, k: usize, mut e: I, other: bool) -> I {
        let mut to = None;
        loop {
            e = match e {
                I::IncSleepers => self.board.raise_sleepers(k).unwrap(),
                I::DecSleepers => self.board.lower_sleepers(k).unwrap(),
                I::IncSearching => self.board.raise_searching(k).unwrap(),
                I::DecSearching => self.board.lower_searching(k).unwrap(),
                I::Enlist => self.set().enlist(k).unwrap(),
                I::Delist => self.set().delist(k, other).unwrap(),
                I::Scan => self.scan(k),
                I::PassOn => {
                    let (next, t) = self.set().pass_on(k).unwrap();
                    to = t;
                    next
                }
                I::Wake => {
                    let t = to.take().unwrap() as usize;
                    let woke = self.at(t).carry_wake(k);
                    woke.unwrap().1
                }
                I::WakeZero => {
                    let woke = self.at(0).wake_zero(k);
                    woke.unwrap().1
                }
                I::Gate => {
                    let gate = self.at(0).pass(k);
                    match gate {
                        Gate::Passed(next) => next,
                        Gate::Held => return I::Gate,
                        Gate::Misuse => panic!("misuse"),
                    }
                }
                I::Park | I::Sleep | I::Work => return e,
                I::Push => panic!("misuse"),
            };
        }
    }

    /// worker `k`が`Work`から`Roam`を経て空きの手順に入り、何も取らずに`Park`まで進んで、parkする。
    fn idle(&self, k: usize) -> Parked {
        assert!(self.at(k).roam());
        let first = self.board.raise_sleepers(k).unwrap();
        assert_eq!(self.go(k, first), I::Park);
        self.at(k).park(false)
    }

    /// worker `o`が`job`をforkし、worker `h`が`Roam`からそれを取って持つ。答えはそのforkの通し番号である。
    fn lend(&self, o: usize, h: usize, job: u8) -> u64 {
        let (serial, next) = self.fork(o, job);
        assert_eq!(next, I::Work);
        assert!(self.at(h).roam());
        let Visit::Took {
            serial: taken,
            next: I::Work,
            level: Some(_),
            ..
        } = self.at(o).scan_visit(h)
        else {
            panic!("the take is refused");
        };
        assert_eq!(taken, serial);
        serial
    }

    /// worker `o`のjoinが、`lend`で取られた通し番号`serial`のforkを取り戻そうとし、盗まれていたことを知る。
    fn owe(&self, o: usize, serial: u64) {
        assert!(matches!(self.take(o, serial), Take::Stolen));
    }

    /// ループを出るworkerと同じく、すべての欄を順に終える。答えは欄ごとの鳴らすものである。
    fn close_all(&self) -> Vec<Ring> {
        (0..self.board.n()).map(|t| self.at(t).close()).collect()
    }

    /// worker 0が判定の`Own`を行う。
    fn own(&self, mail: bool, notice: bool, stop: bool) -> Option<V> {
        let mut zero = self.at(0);
        zero.own_counts()?;
        zero.own_facts(mail, notice, stop)
    }

    /// worker 0の判定を`Count`から、登録表に`timer`だけがある形で`Own`の後まで進める。
    fn judge(&self, timer: bool) -> Option<V> {
        assert_eq!(self.board.count(), Some(V::Lists));
        assert_eq!(self.board.lists(), Some(V::Registry));
        assert_eq!(self.board.registry(registered(timer)), Some(V::Own));
        self.own(false, false, false)
    }
}

#[test]
fn the_kernel_objects_cross_threads() {
    is_sync::<Mutex<S>>();
    is_sync::<Mutex<Set<u8>>>();
    is_sync::<Arc<Board<u8>>>();
    is_sync::<Mutex<Hand<u8>>>();
}

#[test]
fn a_board_refuses_no_workers_and_too_many() {
    assert!(Board::<u8>::new::<u32>(0, 0, true).is_none());
    assert!(Board::<u8>::new::<u32>(usize::MAX / 2 + 1, 0, true).is_none());
    let (board, slots, _) = Board::<u8>::new::<u32>(3, 0, true).unwrap();
    assert_eq!((board.n(), slots.len()), (3, 3));
}

/// `waiting`の2つの数は、それぞれ32ビットに収まらなければならない。
#[cfg(target_pointer_width = "64")]
#[test]
fn a_board_refuses_more_workers_than_waiting_counts() {
    assert!(Board::<u8>::new::<u32>(u32::MAX as usize + 1, 0, true).is_none());
}

/// 位置は16バイトに収まる。
#[test]
fn a_position_fits_sixteen_bytes() {
    assert!(std::mem::size_of::<At>() <= 16);
}

/// 2つのpeerが眠る。`running`を0にしたほうが`WakeZero`を負い、`Own`はそれを`owed`として読む。どの誤用も値で答える。
#[test]
fn the_last_peer_owes_the_wake() {
    let r = run(3, 0, true);
    assert_eq!(r.idle(0), Parked::Slept { next: I::Sleep });
    assert_eq!(r.idle(1), Parked::Slept { next: I::Sleep });
    assert_eq!(r.idle(2), Parked::Zero { next: I::WakeZero });
    assert_eq!(r.board.count(), Some(V::Lists));
    assert_eq!(r.board.lists(), Some(V::Registry));
    assert_eq!(r.board.registry(registered(false)), Some(V::Own));
    let own = r.at(0).own_counts();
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
    assert_eq!(r.at(0).own_facts(false, false, false), Some(V::Restart));
    assert_eq!(r.at(0).wake_zero(2), Some((Ring::Sleeper, I::Sleep)));
    assert_eq!(r.at(0).end(), Some(I::Delist));
    // 誤用は前提で除かず、値で答える
    assert_eq!(r.at(1).park(false), Parked::Misuse);
    assert_eq!(r.at(0).wake_zero(1), None);
    assert_eq!(r.at(0).wake_zero(9), None);
    assert_eq!(r.at(1).wake_zero(2), None);
    assert_eq!(r.board.count(), None);
    assert_eq!(r.board.raise_sleepers(1), None);
    assert_eq!(r.board.raise_sleepers(9), None);
    // 知らせは眠りを終え、眠っていたworkerはそれを読む
    assert_eq!(r.at(1).send(7), Ring::Sleeper);
    assert_eq!(
        r.at(1).sleep_exit(false),
        Exit::Woke {
            other: true,
            next: I::Gate
        }
    );
    assert_eq!(r.at(1).park(false), Parked::Misuse);
    assert_eq!(r.at(0).pass(1), Gate::Passed(I::Delist));
    assert_eq!(r.at(1).wake(), Ring::Quiet);
    assert_eq!(r.set().delist(1, true), Some(I::DecSleepers));
    assert_eq!(r.go(1, I::DecSleepers), I::Work);
    assert_eq!(
        r.idle(1),
        Parked::Awake {
            other: true,
            next: I::Delist
        }
    );
    assert_eq!(r.at(1).take_notices(), Some(vec![7]));
}

/// 別のrunの欄は混ざらない。どの関数も自分の欄の`Board`で答えるので、run Bの欄0は、`WakeZero`を負わないrun Bの
/// worker 2について答える。
#[test]
fn two_runs_do_not_mix() {
    let a = run(3, 0, true);
    let b = run(3, 0, true);
    assert_eq!(a.idle(0), Parked::Slept { next: I::Sleep });
    assert_eq!(a.idle(1), Parked::Slept { next: I::Sleep });
    assert_eq!(a.idle(2), Parked::Zero { next: I::WakeZero });
    assert_eq!(b.at(0).wake_zero(2), None);
    assert_eq!(a.at(0).wake_zero(2), Some((Ring::Sleeper, I::Sleep)));
}

/// 取る側は仕事を載せたまま眠らない。仕事が取られた後は眠る。
#[test]
fn a_listed_job_keeps_its_owner_awake() {
    let r = run(2, 0, true);
    assert_eq!(
        r.at(1).publish(5),
        Published::Pushed {
            serial: 0,
            next: I::Work
        }
    );
    assert_eq!(r.at(1).open_len(), 1);
    assert!(r.at(1).roam());
    assert_eq!(r.board.raise_sleepers(1), Some(I::Enlist));
    assert_eq!(r.set().enlist(1), Some(I::Scan));
    assert!(matches!(r.at(0).scan_visit(1), Visit::Empty));
    assert_eq!(r.board.scan_end(1), Some(I::Park));
    assert_eq!(r.at(1).park(false), Parked::Listed);
    // `Roam`のworker 0の訪問 (ループの`Foreign`) は、取ればworker 0を`Work`に戻す
    assert!(r.at(0).roam());
    assert!(matches!(
        r.at(1).scan_visit(0),
        Visit::Took {
            serial: 0,
            job: 5,
            next: I::Work,
            level: None,
        }
    ));
    assert_eq!(r.at(1).open_len(), 0);
    assert_eq!(r.at(1).park(false), Parked::Slept { next: I::Sleep });
    // 眠ったworkerは出さない
    assert_eq!(r.at(1).publish(6), Published::Misuse);
    assert!(r.at(0).roam());
    assert_eq!(r.board.raise_sleepers(0), Some(I::Enlist));
}

/// 眠りの集合が空でなく、探すworkerがいなければ、出すことは起こしを渡させる。渡す側は取り出したworkerを起こすまで
/// その起こしを負う。
#[test]
fn a_publish_passes_a_wake_on_to_a_sleeper() {
    let r = run(3, 0, false);
    assert_eq!(r.idle(2), Parked::Slept { next: I::Sleep });
    assert_eq!(r.fork(1, 4), (0, I::PassOn));
    assert_eq!(r.set().pass_on(1), Some((I::Wake, Some(2))));
    // 起こしを負う間、渡す側はforkしない
    assert!(matches!(r.offer(1, 5), Offer::Misuse(5)));
    assert_eq!(r.at(1).carry_wake(1), None);
    assert_eq!(r.at(2).carry_wake(1), Some((Ring::Sleeper, I::Work)));
    assert_eq!(
        r.at(2).sleep_exit(false),
        Exit::Woke {
            other: false,
            next: I::Delist
        }
    );
    assert_eq!(r.set().delist(2, false), Some(I::DecSleepers));
    assert_eq!(r.board.lower_sleepers(2), Some(I::IncSearching));
    assert_eq!(r.board.raise_searching(2), Some(I::Scan));
    assert_eq!(r.fork(1, 5), (1, I::Work));
    assert!(matches!(r.take(1, 1), Take::Here(5)));
    assert!(r.board.pending(1));
    assert_eq!(r.scan(2), I::DecSearching);
    assert_eq!(r.board.lower_searching(2), Some(I::PassOn));
    assert_eq!(r.set().pass_on(2), Some((I::Work, None)));
}

/// ほかのworkerから取った仕事を終えたworkerは、`Roam`から入口`Search`で入り、最初の効果`IncSearching`で探す側に数えられ
/// る。探す側がいる間のforkは、眠ったworkerがいても起こしを渡さず、探す側の走査がそれを取る (docs/spec/scheduler.mdの「眠
/// りと起こし」)。
#[test]
fn a_roaming_taker_enters_as_a_searcher() {
    let r = run(3, 0, false);
    assert_eq!(r.idle(2), Parked::Slept { next: I::Sleep });
    assert!(r.at(1).roam());
    assert_eq!(r.board.raise_searching(1), Some(I::Scan));
    assert_eq!(r.fork(0, 4), (0, I::Work));
    assert_eq!(r.scan(1), I::DecSearching);
    assert_eq!(r.board.lower_searching(1), Some(I::PassOn));
}

/// 入口`Search`は`Roam`からだけ入る。`Work`のworkerと、入口`Idle`から入って`Enlist`を待つworkerの`IncSearching`は誤用
/// で、何も変えない。
#[test]
fn a_search_entry_is_refused_out_of_turn() {
    let r = run(2, 0, false);
    assert_eq!(r.board.raise_searching(1), None);
    assert!(r.at(1).roam());
    assert_eq!(r.board.raise_sleepers(1), Some(I::Enlist));
    assert_eq!(r.board.raise_searching(1), None);
    assert_eq!(r.set().enlist(1), Some(I::Scan));
}

/// `shows_work`は、欄のdeckに誰も取っていない段があるか、開いた一覧が空でないかを、lockなしの読みで答える。遷移を行わ
/// ないので、読んだ後もカーネルは同じ効果を受ける (docs/spec/scheduler.mdの「証明すること」)。
#[test]
fn shows_work_reads_the_deck_and_the_list() {
    let r = run(3, 0, false);
    assert!(!r.board.shows_work(0));
    assert!(!r.board.shows_work(3));
    let (serial, _) = r.fork(0, 4);
    assert!(r.board.shows_work(0));
    assert!(!r.board.shows_work(1));
    assert!(matches!(r.take(0, serial), Take::Here(4)));
    assert!(!r.board.shows_work(0));
    assert!(matches!(r.at(1).publish(5), Published::Pushed { .. }));
    assert!(r.board.shows_work(1));
    assert!(r.at(2).roam());
    assert_eq!(r.board.raise_searching(2), Some(I::Scan));
    assert_eq!(r.scan(2), I::DecSearching);
    assert!(!r.board.shows_work(1));
    // 盗まれてまだ片付いていない段 (`top == bottom != 0`) は`pending`には見えるが、取れる仕事ではない。
    let r = run(3, 0, false);
    r.lend(0, 1, 6);
    assert!(r.board.pending(0));
    assert!(!r.board.shows_work(0));
}

/// worker 0が時計を持つ間、起こされたpeerは眠りを終えるが、門を通らない。`free`は`Advance`の位置に戻る。
#[test]
fn the_gate_holds_a_woken_peer() {
    let r = run(2, 0, true);
    assert_eq!(r.idle(1), Parked::Slept { next: I::Sleep });
    assert_eq!(r.idle(0), Parked::Zero { next: I::Sleep });
    assert_eq!(r.judge(true), Some(V::Advance));
    assert_eq!(r.at(0).hold(), Some(true));
    assert_eq!(r.at(1).wake(), Ring::Sleeper);
    assert_eq!(
        r.at(1).sleep_exit(false),
        Exit::Woke {
            other: false,
            next: I::Gate
        }
    );
    assert_eq!(r.at(0).pass(1), Gate::Held);
    assert_eq!(r.at(1).park(false), Parked::Misuse);
    assert!(r.at(0).free());
    assert!(!r.at(0).free());
    assert_eq!(r.at(0).pass(1), Gate::Passed(I::Delist));
    // 数えられたpeerは止めを拒む
    assert_eq!(r.at(0).hold(), Some(false));
    assert_eq!(r.board.after_wait(false), Some(V::Restart));
}

/// 本物の時計では何も止めない。眠りの出口はすぐに起きた位置で、門は使わない。
#[test]
fn the_real_clock_has_no_gate() {
    let r = run(2, 0, false);
    assert_eq!(r.idle(1), Parked::Slept { next: I::Sleep });
    assert_eq!(r.idle(0), Parked::Zero { next: I::Sleep });
    assert_eq!(r.judge(true), Some(V::WaitUntil));
    assert_eq!(r.at(0).hold(), None);
    assert_eq!(r.at(1).wake(), Ring::Sleeper);
    assert_eq!(
        r.at(1).sleep_exit(false),
        Exit::Woke {
            other: false,
            next: I::Delist
        }
    );
    assert_eq!(r.at(0).pass(1), Gate::Misuse);
    assert_eq!(r.go(1, I::Delist), I::Park);
    assert_eq!(r.at(1).park(false), Parked::Zero { next: I::WakeZero });
    assert_eq!(r.at(1).woke(false), Exit::Misuse);
    assert_eq!(r.at(0).wake_zero(1), Some((Ring::Sleeper, I::Sleep)));
    // driverの待ちが自分で戻った: 眠った形を終えて数え直す
    assert_eq!(
        r.at(1).woke(false),
        Exit::Woke {
            other: true,
            next: I::Delist
        }
    );
    // worker 0のdriverの待ちの出口は位置を変えない
    assert_eq!(
        r.at(0).woke(false),
        Exit::Woke {
            other: false,
            next: I::Sleep
        }
    );
    assert_eq!(r.board.after_wait(false), Some(V::Restart));
}

/// メインのworker (ここではworker 2) は取る側でない。仕事を載せたまま眠り、`rise`で自分の眠りを終え、peerと同じく
/// 門を通る。worker 0が時計を持つ間、その`rise`は門で止まる。
#[test]
fn the_main_worker_sleeps_with_a_listed_job_and_rises_through_the_gate() {
    let r = run(3, 2, true);
    assert_eq!(
        r.at(2).publish(5),
        Published::Pushed {
            serial: 0,
            next: I::Work
        }
    );
    assert_eq!(r.at(2).park(false), Parked::Slept { next: I::Sleep });
    // 何も準備がなければ眠ったままで、取る側は`rise`を使えない
    assert_eq!(r.at(2).rise(false), Rise::Asleep);
    assert_eq!(r.at(1).rise(true), Rise::Misuse);
    // 取る側の走査はメインのworkerの仕事を取る
    assert!(r.at(1).roam());
    assert_eq!(r.board.raise_sleepers(1), Some(I::Enlist));
    assert_eq!(r.set().enlist(1), Some(I::Scan));
    assert_eq!(r.scan(1), I::Delist);
    assert_eq!(r.go(1, I::Delist), I::Work);
    assert_eq!(r.idle(1), Parked::Slept { next: I::Sleep });
    assert_eq!(r.idle(0), Parked::Zero { next: I::Sleep });
    assert_eq!(r.judge(true), Some(V::Advance));
    assert_eq!(r.at(0).hold(), Some(true));
    // 止めの間の自分の`rise`は数えられるが、門で止まる
    assert_eq!(r.at(2).rise(true), Rise::Rose(I::Gate));
    assert_eq!(r.at(2).publish(6), Published::Misuse);
    assert_eq!(r.at(0).pass(2), Gate::Held);
    assert!(r.at(0).free());
    assert_eq!(r.at(0).pass(2), Gate::Passed(I::Work));
    // 起こされたメインのworkerは`ready`なしに起きる
    assert_eq!(r.at(2).park(false), Parked::Zero { next: I::WakeZero });
    assert_eq!(r.at(0).wake_zero(2), Some((Ring::Sleeper, I::Sleep)));
    assert_eq!(r.at(2).wake(), Ring::Sleeper);
    assert_eq!(r.at(2).rise(false), Rise::Rose(I::Gate));
    assert_eq!(r.at(0).pass(2), Gate::Passed(I::Work));
    // 門を通ったメインのworkerは出し、眠ったworkerに起こしを渡す
    assert_eq!(
        r.at(2).publish(6),
        Published::Pushed {
            serial: 1,
            next: I::PassOn
        }
    );
    assert_eq!(r.set().pass_on(2), Some((I::Wake, Some(0))));
    // worker 0は`WakeZero`でもう眠った形にない
    assert_eq!(r.at(0).carry_wake(2), Some((Ring::Quiet, I::Work)));
}

/// `claims::no_listed_job_is_stranded`の前提が、取る側がみな眠った場合に成り立つ状態 (docs/spec/scheduler.mdの
/// 「証明すること」)。メインのworker (worker 2) は自分の一覧を見ずに眠るので、それに仕事があってほかのworkerがみな
/// 眠った形にあるとき、主張は`Carry`を持つworkerを答えなければならない。出すことの`waiting`の読みがその起こしを決める。
#[test]
fn a_job_listed_while_every_taker_sleeps_has_a_wake_in_flight() {
    let r = run(3, 2, false);
    assert_eq!(r.idle(1), Parked::Slept { next: I::Sleep });
    assert_eq!(r.idle(0), Parked::Slept { next: I::Sleep });
    assert_eq!(
        r.at(2).publish(5),
        Published::Pushed {
            serial: 0,
            next: I::PassOn
        }
    );
    // メインのworkerは`Wake`を待ち、その相手を持つ。取る側はまだどれも眠った形にある
    assert_eq!(r.set().pass_on(2), Some((I::Wake, Some(0))));
    assert_eq!(r.at(2).open_len(), 1);
    assert!(r.at(0).sleeps());
    assert!(r.at(1).sleeps());
    assert_eq!(r.at(0).carry_wake(2), Some((Ring::Sleeper, I::Work)));
    assert!(!r.at(0).sleeps());
}

/// 欄を終えることは、眠った形のworkerを起こし、joinで待つworkerの待ちを終える。鳴らすものは、終える前のその欄の
/// 形が決める。起こされたworkerは手順を続けて`Work`に戻り、そこから抜ける。
#[test]
fn a_close_wakes_a_sleeper_and_a_joiner() {
    let r = run(4, 0, true);
    let a = r.lend(1, 2, 1);
    r.owe(1, a);
    assert_eq!(r.at(1).join_begin(a), Join::Waiting);
    assert_eq!(r.idle(3), Parked::Slept { next: I::Sleep });
    assert_eq!(r.idle(0), Parked::Slept { next: I::Sleep });
    assert_eq!(
        r.close_all(),
        [Ring::Sleeper, Ring::Joiner, Ring::Quiet, Ring::Sleeper]
    );
    assert!(!r.at(0).sleeps());
    assert!(!r.at(3).sleeps());
    // worker 1の欄はもうjoinで待たないので、値を届けても鳴らすものはない。値を取れば、受け箱を取れる
    assert_eq!(r.at(1).send_joined(2, 9), Some(Ring::Quiet));
    assert_eq!(r.at(1).join_take(0, a), Some(9));
    assert_eq!(r.at(1).take_notices(), Some(vec![]));
    // 終えた欄をもう一度終えても、鳴らすものはない
    assert_eq!(r.close_all(), [Ring::Quiet; 4]);
    // worker 0は判定の中で起こされた。判定は`Wait`と答えるが、起こされたことを読んで`Restart`で終わり、worker 0は
    // `Work`に戻る
    assert_eq!(r.board.count(), Some(V::Wait));
    assert_eq!(r.at(0).rest(), Rest::Woke(V::Restart));
    assert_eq!(r.at(0).end(), Some(I::Delist));
    assert_eq!(r.go_with(0, I::Delist, true), I::Work);
    assert_eq!(r.at(0).leave(), Leave::Left);
    // 起こされたpeerは門を通って`Park`に戻るが、終わった欄なので眠らずに`Work`に戻る
    assert_eq!(
        r.at(3).sleep_exit(true),
        Exit::Woke {
            other: true,
            next: I::Gate
        }
    );
    assert_eq!(r.go(3, I::Gate), I::Park);
    assert_eq!(
        r.at(3).park(false),
        Parked::Awake {
            other: true,
            next: I::Delist
        }
    );
    assert_eq!(r.go_with(3, I::Delist, true), I::Work);
    assert_eq!(r.at(3).leave(), Leave::Left);
    assert_eq!(r.at(1).leave(), Leave::Left);
    assert_eq!(r.at(2).leave(), Leave::Left);
}

/// 欄を終えることは、誰が頼んでも、その欄のworkerの位置がどこでも同じである。空きの手順の中のworkerの欄も、
/// 眠った形のworkerの欄も終わり、終えた欄の`Park`は眠った形にならない。
#[test]
fn a_close_ends_the_slot_whoever_asks() {
    let r = run(3, 0, true);
    assert!(r.at(1).roam());
    assert_eq!(r.board.raise_sleepers(1), Some(I::Enlist));
    assert_eq!(r.idle(2), Parked::Slept { next: I::Sleep });
    assert!(r.at(2).sleeps());
    r.close_all();
    assert!(!r.at(2).sleeps());
    assert_eq!(r.go(1, I::Enlist), I::Park);
    assert!(matches!(r.at(1).park(false), Parked::Awake { .. }));
    assert!(!r.at(1).sleeps());
}

/// 手順の中からループを出るworkerは、すべての欄が終わっていても`Stranded`で、その位置に留まり、何度聞いても
/// 同じ答えである。worker 0も、ほかのworkerも同じで、`Work`にいるworkerはそのまま抜ける。worker 0は9つの位置
/// (手順の中の8つと`Work`) で、worker 1は6つの位置 (手順の中の5つと`Work`。`Sleep`は眠った形のままと起こされた後の
/// 2回) で聞く。
#[test]
fn a_leave_from_inside_a_step_is_stranded() {
    for p in 0..=8 {
        let r = run(2, 0, true);
        let walked = zero_to(&r, p);
        r.close_all();
        if walked {
            assert_eq!(r.at(0).leave(), Leave::Left, "{p}");
        } else {
            assert_eq!(r.at(0).leave(), Leave::Stranded, "{p}");
            assert_eq!(r.at(0).leave(), Leave::Stranded, "{p}");
        }
    }
    for p in 0..=6 {
        let r = run(2, 0, true);
        let walked = peer_to(&r, p);
        r.close_all();
        if walked {
            assert_eq!(r.at(1).leave(), Leave::Left, "{p}");
        } else {
            assert_eq!(r.at(1).leave(), Leave::Stranded, "{p}");
            assert_eq!(r.at(1).leave(), Leave::Stranded, "{p}");
        }
        assert_eq!(r.at(0).leave(), Leave::Left, "{p}");
    }
}

/// worker 1を眠らせてから、worker 0を`Roam`から判定を経て`Work`まで、`p`手順だけ進める。位置は順に、`Enlist`の前、
/// `Park`の前、判定の`Count`、`Lists`、`Registry`、`Own`の前、判定を終える前、`Delist`の前、`Work`である。答えは
/// `Work`に戻ったかである。
fn zero_to(r: &Run, p: usize) -> bool {
    assert_eq!(r.idle(1), Parked::Slept { next: I::Sleep });
    assert!(r.at(0).roam());
    assert_eq!(r.board.raise_sleepers(0), Some(I::Enlist));
    let steps: [&dyn Fn(); 8] = [
        &|| assert_eq!(r.go(0, I::Enlist), I::Park),
        &|| assert_eq!(r.at(0).park(false), Parked::Zero { next: I::Sleep }),
        &|| assert_eq!(r.board.count(), Some(V::Lists)),
        &|| assert_eq!(r.board.lists(), Some(V::Registry)),
        &|| assert_eq!(r.board.registry(registered(false)), Some(V::Own)),
        &|| assert_eq!(r.own(false, false, true), Some(V::Stop)),
        &|| assert_eq!(r.at(0).end(), Some(I::Delist)),
        &|| assert_eq!(r.go_with(0, I::Delist, true), I::Work),
    ];
    for step in steps.iter().take(p) {
        step();
    }
    p == steps.len()
}

/// worker 1を`Roam`から眠った形を経て`Work`まで、`p`手順だけ進める。位置は順に、`Enlist`の前、`Sleep` (眠った形)、
/// `Sleep` (起こされた後)、`Gate`の前、`Park`の前、`Delist`の前、`Work`である。答えは`Work`に戻ったかである。
fn peer_to(r: &Run, p: usize) -> bool {
    assert!(r.at(1).roam());
    assert_eq!(r.board.raise_sleepers(1), Some(I::Enlist));
    let steps: [&dyn Fn(); 6] = [
        &|| {
            assert_eq!(r.set().enlist(1), Some(I::Scan));
            assert_eq!(r.scan(1), I::Park);
            assert_eq!(r.at(1).park(false), Parked::Slept { next: I::Sleep });
        },
        &|| assert_eq!(r.at(1).wake(), Ring::Sleeper),
        &|| {
            assert_eq!(
                r.at(1).sleep_exit(false),
                Exit::Woke {
                    other: false,
                    next: I::Gate
                }
            )
        },
        &|| assert_eq!(r.go(1, I::Gate), I::Park),
        &|| {
            assert_eq!(
                r.at(1).park(true),
                Parked::Awake {
                    other: true,
                    next: I::Delist
                }
            )
        },
        &|| assert_eq!(r.go_with(1, I::Delist, true), I::Work),
    ];
    for step in steps.iter().take(p) {
        step();
    }
    p == steps.len()
}

/// `end`は判定を終える4つの効果のどれでも行い、worker 0の眠った形を終えて`Delist`を答える。
#[test]
fn end_performs_every_ending_effect() {
    for want in [V::Restart, V::RootClosed, V::Stop, V::Deadlock] {
        let r = run(2, 0, true);
        assert_eq!(r.idle(1), Parked::Slept { next: I::Sleep });
        assert_eq!(r.idle(0), Parked::Zero { next: I::Sleep });
        assert_eq!(r.board.count(), Some(V::Lists));
        assert_eq!(r.board.lists(), Some(V::Registry));
        let read = Registered {
            root: if want == V::RootClosed {
                RootFact::Closed
            } else {
                RootFact::None
            },
            ..registered(false)
        };
        assert_eq!(r.board.registry(read), Some(V::Own));
        // `Restart`は判定の間の起こしが眠った形を終えた形で、ほかの3つではworker 0はまだ眠った形にある
        if want == V::Restart {
            assert_eq!(r.at(0).wake(), Ring::Sleeper);
        }
        assert_eq!(r.own(false, false, want == V::Stop), Some(want));
        assert_eq!(r.at(0).sleeps(), want != V::Restart, "{want:?}");
        assert_eq!(r.at(0).end(), Some(I::Delist), "{want:?}");
        assert!(!r.at(0).sleeps(), "{want:?}");
        assert_eq!(r.at(0).end(), None, "{want:?}");
        // worker 0は`running`に1度だけ数え直されたので、次の`Park`が`running`を0にする
        assert_eq!(r.go_with(0, I::Delist, true), I::Work, "{want:?}");
        assert_eq!(r.idle(0), Parked::Zero { next: I::Sleep }, "{want:?}");
    }
}

/// workerが`running`から抜けるのは、すべての欄が終わった後だけである。終えた欄が先頭からつながっていなければ、
/// 欄の数はそこで止まる。抜けた後の`leave`は誤用である。
#[test]
fn a_leave_needs_every_slot_ended() {
    let r = run(3, 0, true);
    assert_eq!(r.at(1).leave(), Leave::Unswept);
    for t in 0..2 {
        let _ = r.at(t).close();
        assert_eq!(r.at(1).leave(), Leave::Unswept, "{t}");
    }
    let _ = r.at(2).close();
    assert_eq!(r.at(1).leave(), Leave::Left);
    assert_eq!(r.at(1).leave(), Leave::Misuse);
    assert_eq!(r.at(0).leave(), Leave::Left);
    assert_eq!(r.at(2).leave(), Leave::Left);

    // 欄1を欄0より先に終えると、欄1は数に入らない。数は、欄1をもう一度終えたときに進む
    let r = run(3, 0, true);
    let _ = r.at(1).close();
    let _ = r.at(0).close();
    let _ = r.at(2).close();
    assert_eq!(r.at(1).leave(), Leave::Unswept);
    r.close_all();
    assert_eq!(r.at(1).leave(), Leave::Left);
}

/// joinの待ちは、受け箱の指した知らせだけを取る。
#[test]
fn a_join_takes_its_own_notice() {
    let r = run(3, 0, true);
    let a = r.lend(1, 0, 1);
    let b = r.lend(1, 2, 2);
    let at = |k| r.at(k);
    r.owe(1, b);
    assert_eq!(at(1).join_begin(b), Join::Waiting);
    assert_eq!(at(1).send(3), Ring::Joiner);
    assert_eq!(at(1).send_joined(2, 4), Some(Ring::Joiner));
    assert_eq!(at(1).notices(), [3, 4]);
    assert_eq!(at(1).join_take(2, b), None);
    assert_eq!(at(1).join_take(1, b), Some(4));
    assert_eq!(at(1).send(5), Ring::Quiet);
    r.owe(1, a);
    assert_eq!(at(1).join_begin(a), Join::Waiting);
    at(1).join_stop();
    assert_eq!(at(1).send(6), Ring::Quiet);
    assert_eq!(at(1).send_joined(0, 7), Some(Ring::Quiet));
    assert_eq!(at(1).join_take(3, a), Some(7));
    assert_eq!(at(1).take_notices(), Some(vec![3, 5, 6]));
}

/// 効果の呼び出しは、カーネルが最後に答えた効果でなければ誤用を答え、位置を変えない。
#[test]
fn an_effect_other_than_the_pending_one_is_misuse() {
    let r = run(2, 0, true);
    assert_eq!(r.board.lower_sleepers(1), None);
    assert_eq!(r.set().enlist(1), None);
    assert_eq!(r.board.scan_end(1), None);
    assert!(r.at(1).roam());
    assert_eq!(r.board.raise_sleepers(1), Some(I::Enlist));
    assert_eq!(r.board.raise_sleepers(1), None);
    assert_eq!(r.set().delist(1, false), None);
    assert_eq!(r.set().pass_on(1), None);
    assert_eq!(r.at(1).park(false), Parked::Misuse);
    assert_eq!(r.at(1).publish(5), Published::Misuse);
    assert_eq!(r.set().enlist(1), Some(I::Scan));
    // 走査はほかの欄をすべて訪れるまで終わらない
    assert_eq!(r.board.scan_end(1), None);
    assert!(matches!(r.at(0).scan_visit(1), Visit::Empty));
    assert!(matches!(r.at(0).scan_visit(1), Visit::Misuse));
    assert_eq!(r.board.scan_end(1), Some(I::Park));
    // 判定の効果も同じである
    assert_eq!(r.board.count(), None);
    assert_eq!(r.board.registry(registered(false)), None);
    assert_eq!(r.board.after_wait(false), None);
    assert_eq!(r.at(0).end(), None);
    assert_eq!(r.at(0).rest(), Rest::Misuse);
    assert_eq!(r.at(1).park(false), Parked::Slept { next: I::Sleep });
    assert_eq!(r.idle(0), Parked::Zero { next: I::Sleep });
    assert_eq!(r.board.lists(), None);
    assert_eq!(r.at(0).end(), None);
    assert_eq!(r.board.count(), Some(V::Lists));
    assert_eq!(r.board.count(), None);
    assert_eq!(r.board.lists(), Some(V::Registry));
}

/// `hold`は判定の次の効果が`Advance`のときだけ止め、`free`は止めた`Advance`の位置に戻る。
#[test]
fn hold_needs_a_pending_advance_and_free_returns_to_it() {
    let r = run(2, 0, true);
    assert_eq!(r.at(0).hold(), None);
    assert!(!r.at(0).free());
    assert_eq!(r.idle(1), Parked::Slept { next: I::Sleep });
    assert_eq!(r.idle(0), Parked::Zero { next: I::Sleep });
    assert_eq!(r.at(0).hold(), None);
    assert_eq!(r.board.count(), Some(V::Lists));
    assert_eq!(r.at(0).hold(), None);
    assert_eq!(r.board.lists(), Some(V::Registry));
    assert_eq!(r.board.registry(registered(true)), Some(V::Own));
    assert_eq!(r.at(0).hold(), None);
    assert_eq!(r.own(false, false, false), Some(V::Advance));
    assert!(!r.at(0).free());
    assert_eq!(r.at(0).hold(), Some(true));
    // 止めの間は`hold`も`after_wait`も誤用である
    assert_eq!(r.at(0).hold(), None);
    assert_eq!(r.board.after_wait(false), None);
    assert!(r.at(0).free());
    assert_eq!(r.at(0).hold(), Some(true));
    assert!(r.at(0).free());
    assert_eq!(r.board.after_wait(true), Some(V::Count));
}

/// 仮想の時計では、worker 0のほかのworkerはdriverの中で眠らないので、driverの待ちの出口は誤用である。眠りの出口は
/// `sleep_exit`である。
#[test]
fn a_peer_has_no_driver_wait_exit_on_the_virtual_clock() {
    let r = run(2, 0, true);
    assert_eq!(r.idle(1), Parked::Slept { next: I::Sleep });
    assert_eq!(r.at(1).woke(false), Exit::Misuse);
    assert_eq!(r.at(1).wake(), Ring::Sleeper);
    assert_eq!(r.at(1).woke(false), Exit::Misuse);
    assert_eq!(
        r.at(1).sleep_exit(false),
        Exit::Woke {
            other: false,
            next: I::Gate
        }
    );
}

/// `sleeps`は位置を変えない読みである。眠ったメインのworkerでは真で、起こしか知らせの後は偽になり、次の`rise`がまだ
/// 眠りの出口を行う。
#[test]
fn sleeps_reads_the_sleeping_form_without_moving() {
    let r = run(3, 2, true);
    assert!(!r.at(2).sleeps());
    assert_eq!(r.at(2).park(false), Parked::Slept { next: I::Sleep });
    assert!(r.at(2).sleeps());
    assert!(r.at(2).sleeps());
    assert_eq!(r.at(2).wake(), Ring::Sleeper);
    assert!(!r.at(2).sleeps());
    assert_eq!(r.at(2).rise(false), Rise::Rose(I::Gate));
    assert_eq!(r.at(0).pass(2), Gate::Passed(I::Work));
    assert_eq!(r.at(2).park(false), Parked::Slept { next: I::Sleep });
    assert!(r.at(2).sleeps());
    assert_eq!(r.at(2).send(7), Ring::Sleeper);
    assert!(!r.at(2).sleeps());
    assert_eq!(r.at(2).rise(false), Rise::Rose(I::Gate));
}

/// もう眠りを終えたメインのworker (位置`Work`) への`rise`は、何も変えずに`Awake`と答える。シェルは眠りの写しを
/// 持たず、`Park`の中からいつでも`rise`を呼ぶからである。時計の門の前や`Roam`など、ほかの位置からは誤用である。
#[test]
fn a_rise_of_a_risen_main_worker_answers_awake() {
    let r = run(3, 2, true);
    // runの始めのメインのworkerは起きていて、位置は`Work`である
    assert_eq!(r.at(2).rise(true), Rise::Awake);
    assert_eq!(r.at(2).park(false), Parked::Slept { next: I::Sleep });
    assert_eq!(r.at(2).rise(true), Rise::Rose(I::Gate));
    // 時計の門の前は`Work`でない
    assert_eq!(r.at(2).rise(true), Rise::Misuse);
    assert_eq!(r.at(0).pass(2), Gate::Passed(I::Work));
    assert_eq!(r.at(2).rise(false), Rise::Awake);
    assert_eq!(r.at(2).rise(true), Rise::Awake);
    // `Awake`は位置を変えないので、メインのworkerはそのまま出せる
    assert_eq!(
        r.at(2).publish(5),
        Published::Pushed {
            serial: 0,
            next: I::Work
        }
    );
    assert!(r.at(2).roam());
    assert_eq!(r.at(2).rise(true), Rise::Misuse);
}

/// 走査は自分の欄を訪れない。
#[test]
fn a_scan_does_not_visit_its_own_slot() {
    let r = run(2, 0, true);
    assert!(matches!(r.at(1).scan_visit(1), Visit::Misuse));
    assert!(r.at(1).roam());
    assert_eq!(r.board.raise_sleepers(1), Some(I::Enlist));
    assert_eq!(r.set().enlist(1), Some(I::Scan));
    assert!(matches!(r.at(1).scan_visit(1), Visit::Misuse));
    assert!(matches!(r.at(0).scan_visit(1), Visit::Empty));
    assert_eq!(r.board.scan_end(1), Some(I::Park));
}

/// 眠った形のworkerはjoinを待たず、joinを待つworkerはparkしない。
#[test]
fn a_sleeper_does_not_join_and_a_joiner_does_not_park() {
    let r = run(2, 1, true);
    let a = r.lend(1, 0, 1);
    r.owe(1, a);
    assert_eq!(r.at(1).join_begin(a), Join::Waiting);
    // 値は届いたが、worker 1はまだ取っていない。まだ負っているので、`Roam`に移れない
    assert_eq!(r.at(1).send_joined(0, 9), Some(Ring::Joiner));
    assert!(!r.at(1).roam());
    // メインのworkerは`Work`からparkに入るが、joinを待つ間は誤用である
    assert_eq!(r.at(1).park(false), Parked::Misuse);
    r.at(1).join_stop();
    assert_eq!(r.at(1).join_take(0, a), Some(9));
    assert_eq!(r.at(1).take_notices(), Some(vec![]));
    assert_eq!(r.at(1).park(false), Parked::Slept { next: I::Sleep });
    assert_eq!(r.at(1).join_begin(a), Join::Misuse);
}

/// 終えた欄はjoinで待たず、parkしても眠った形にならない。自分の欄がjoinで待っていたworkerも、すべての欄を終えた
/// 後は`Work`から抜け、抜けたworkerの`join_begin`は誤用である。
#[test]
fn an_ended_slot_neither_parks_nor_joins() {
    let r = run(4, 0, true);
    let a = r.lend(0, 1, 1);
    let b = r.lend(1, 2, 2);
    r.owe(1, b);
    assert_eq!(r.at(1).join_begin(b), Join::Waiting);
    r.close_all();
    r.owe(0, a);
    assert_eq!(r.at(0).join_begin(a), Join::Ended);
    assert_eq!(r.at(1).leave(), Leave::Left);
    assert_eq!(r.at(1).join_begin(b), Join::Misuse);
    assert!(r.at(3).roam());
    assert_eq!(r.board.raise_sleepers(3), Some(I::Enlist));
    assert_eq!(r.go(3, I::Enlist), I::Park);
    assert!(matches!(r.at(3).park(false), Parked::Awake { .. }));
    assert!(!r.at(3).sleeps());
}

/// ループを出る2つのworkerがすべての欄を欄ごとに交互に終えても、欄の数はすべての欄まで進み、どちらも抜ける。
#[test]
fn two_leavers_both_leave() {
    let r = run(3, 0, true);
    for t in 0..3 {
        for _ in [1, 2] {
            let _ = r.at(t).close();
        }
    }
    assert_eq!(r.at(1).leave(), Leave::Left);
    assert_eq!(r.at(2).leave(), Leave::Left);
    assert_eq!(r.at(0).leave(), Leave::Left);
}

/// forkがdeckに載っているか、取られてまだjoinしていないworkerと、ほかのworkerの仕事を持つworkerは、`Roam`に
/// 移らない。
#[test]
fn a_worker_with_a_fork_out_does_not_roam() {
    let r = run(3, 0, true);
    let (a, _) = r.fork(1, 1);
    assert!(!r.at(1).roam());
    assert!(r.at(0).roam());
    assert!(matches!(r.at(1).scan_visit(0), Visit::Took { job: 1, .. }));
    // 取られた仕事はまだjoinされていない
    assert!(!r.at(1).roam());
    // 持つworkerも移らない
    assert!(!r.at(0).roam());
    assert_eq!(r.at(1).send_joined(0, 5), Some(Ring::Quiet));
    assert!(r.at(0).roam());
    // 値は届いたが、joinがそれを取るまで、forkしたworkerは移らない
    assert!(!r.at(1).roam());
    r.owe(1, a);
    assert!(!r.at(1).roam());
    assert_eq!(r.at(1).join_take(0, a), Some(5));
    assert!(r.at(1).roam());
    // `Roam`のworkerは`Work`に戻るまで移らず、forkしない
    assert!(!r.at(1).roam());
    assert!(matches!(r.offer(1, 2), Offer::Misuse(2)));
    assert!(r.board.unroam(1));
    assert!(!r.board.unroam(1));
}

/// ループの`Foreign`の訪問は`Roam`からだけである。
#[test]
fn a_foreign_visit_needs_roam() {
    let r = run(3, 0, true);
    r.fork(1, 1);
    // `Work`からの訪問は誤用である
    assert!(matches!(r.at(1).scan_visit(2), Visit::Misuse));
    assert!(r.board.pending(1));
    assert!(r.at(2).roam());
    assert!(matches!(r.at(1).scan_visit(2), Visit::Took { job: 1, .. }));
}

/// joinは、取られていない自分のforkをその通し番号で取り戻す。取り戻した後は、もう取り戻すforkはない。
#[test]
fn a_fork_comes_back_at_its_join() {
    let r = run(2, 0, true);
    let (s, next) = r.fork(1, 7);
    assert_eq!(next, I::Work);
    assert!(r.board.pending(1));
    assert!(matches!(r.take(1, s), Take::Here(7)));
    assert!(!r.board.pending(1));
    assert!(matches!(r.take(1, s), Take::Misuse));
}

/// joinは最も新しいforkを取り戻す。ほかのforkの通し番号を渡したjoinは誤用で、仕事は返らないが、kitは整ったまま
/// である。その下のforkは、その通し番号で取り戻せる。
#[test]
fn a_join_with_another_forks_serial_is_refused() {
    let r = run(2, 0, true);
    let (older, _) = r.fork(1, 1);
    let (newer, _) = r.fork(1, 2);
    assert!(older < newer);
    assert!(matches!(r.take(1, older), Take::Misuse));
    assert!(r.board.pending(1));
    assert!(matches!(r.take(1, older), Take::Here(1)));
    assert!(!r.board.pending(1));
}

/// 訪問は、欄のセルの仕事を先に取り、それがなくなってからdeckの最も古いforkを取る。
#[test]
fn a_visit_takes_a_cell_job_before_a_fork() {
    let r = run(2, 0, true);
    let (s, _) = r.fork(1, 1);
    assert!(matches!(
        r.at(1).publish(2),
        Published::Pushed { next: I::Work, .. }
    ));
    assert!(r.at(0).roam());
    assert!(matches!(
        r.at(1).scan_visit(0),
        Visit::Took {
            job: 2,
            level: None,
            ..
        }
    ));
    assert!(r.at(0).roam());
    let Visit::Took {
        serial,
        job: 1,
        level: Some(0),
        ..
    } = r.at(1).scan_visit(0)
    else {
        panic!("the fork is not taken");
    };
    assert_eq!(serial, s);
    assert!(!r.at(0).roam());
}

/// 取られたforkの段は、持ち主がその`Joined`を取る区間で片付く。それまでdeckは0でなく、片付いた後は0である。
#[test]
fn a_stolen_fork_is_settled_at_its_join() {
    let r = run(2, 0, true);
    let a = r.lend(1, 0, 1);
    assert!(r.board.pending(1));
    r.owe(1, a);
    assert!(r.board.pending(1));
    assert_eq!(r.at(1).join_begin(a), Join::Waiting);
    assert_eq!(r.at(1).send_joined(0, 4), Some(Ring::Joiner));
    assert!(r.board.pending(1));
    assert_eq!(r.at(1).join_take(0, a), Some(4));
    assert!(!r.board.pending(1));
    assert!(r.at(1).roam());
}

/// 段は、workerが初めてそこに着いたときに1度だけ作る。取り戻した段も、盗まれて片付いた段も、そのまま使い直す。
#[test]
fn a_level_is_made_once_and_reused() {
    let r = run(2, 0, true);
    let offer = |job| {
        let mut hand = r.hands[1].lock().unwrap();
        assert!(hand.lift());
        let offered = hand.offer(job);
        hand.lay();
        offered
    };
    assert!(matches!(offer(1), Offer::Grow(1)));
    assert_eq!(r.at(1).grow(), Grown::Grown);
    let Offer::Done { serial: a, .. } = offer(1) else {
        panic!("the fork is refused");
    };
    assert!(matches!(r.take(1, a), Take::Here(1)));
    let Offer::Done { serial: b, .. } = offer(2) else {
        panic!("the level is not reused");
    };
    assert!(matches!(offer(3), Offer::Grow(3)));
    assert_eq!(r.at(1).grow(), Grown::Grown);
    let Offer::Done { serial: c, .. } = offer(3) else {
        panic!("the fork is refused");
    };
    // 盗まれた段も、片付けば使い直す
    assert!(r.at(0).roam());
    assert!(matches!(
        r.at(1).scan_visit(0),
        Visit::Took {
            job: 2,
            level: Some(0),
            ..
        }
    ));
    assert_eq!(r.at(1).send_joined(0, 9), Some(Ring::Quiet));
    assert!(matches!(r.take(1, c), Take::Here(3)));
    r.owe(1, b);
    assert_eq!(r.at(1).join_take(0, b), Some(9));
    assert!(!r.board.pending(1));
    assert!(matches!(offer(4), Offer::Done { .. }));
    assert!(matches!(offer(5), Offer::Done { .. }));
    assert!(matches!(offer(6), Offer::Grow(6)));
}

/// `Board::retire`は休むkitをすべて席から取り出す。その後、新しい手は何も持ち上げず、workerを名指す呼び出しは誤用で、
/// 2回目の`retire`は何も変えない。`retire`の間kitを持ち上げていた手は、それを置いてまた持ち上げられる。
#[test]
fn a_retired_board_lifts_no_kit() {
    let r = run(2, 0, true);
    let mut held = r.hands[0].lock().unwrap();
    assert!(held.lift());
    r.board.retire();
    assert!(!Board::hand(&r.board, 1).lift());
    assert_eq!(r.at(1).grow(), Grown::Misuse);
    r.board.retire();
    assert!(!Board::hand(&r.board, 1).lift());
    held.lay();
    assert!(held.lift());
    held.lay();
}

/// kitを手に持ち上げている間、そのworkerを番号で名指す呼び出しは、欄から見ればkitが席にないので、誤用である。手が
/// kitを置けば、同じ呼び出しは通る (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
#[test]
fn an_index_call_with_the_kit_lifted_is_misuse() {
    for k in 0..3 {
        let r = run(3, 1, true);
        let other = (k + 1) % 3;
        let mut hand = r.hands[k].lock().unwrap();
        assert!(hand.lift());
        assert!(!r.at(k).roam());
        assert_eq!(r.at(k).park(false), Parked::Misuse);
        assert_eq!(r.at(k).take_notices(), None);
        assert_eq!(r.at(k).join_begin(0), Join::Misuse);
        assert_eq!(r.at(k).grow(), Grown::Misuse);
        assert!(matches!(r.at(other).scan_visit(k), Visit::Misuse));
        // 断られた呼び出しは何も変えない
        hand.lay();
        drop(hand);
        assert_eq!(r.at(k).grow(), Grown::Grown);
        assert_eq!(r.at(k).take_notices(), Some(vec![]));
        assert!(r.at(k).roam());
        assert!(matches!(r.at(other).scan_visit(k), Visit::Empty));
    }
}

/// 1つのworkerの2つめの手は、1つめがkitを持つ間は何も持ち上げない。1つめが置けば、2つめが持ち上げる。
#[test]
fn a_second_hand_for_one_worker_lifts_nothing() {
    let r = run(2, 0, true);
    let mut first = Board::hand(&r.board, 1);
    let mut second = Board::hand(&r.board, 1);
    assert!(first.lift());
    assert!(!second.lift());
    assert!(!second.lifted());
    // 持ち上げていない手は、forkもjoinも断る
    assert!(matches!(second.offer(3), Offer::Misuse(3)));
    assert!(matches!(second.take(0), Take::Misuse));
    first.lay();
    assert!(second.lift());
    assert!(!first.lift());
    second.lay();
    assert!(first.lift());
    first.lay();
}

/// 別のboardの手は、そのboardのkitだけを持ち上げて置く。boardの欄を番号で名指す呼び出しは、その欄のboardのkitを
/// 動かし、別のboardの語もセルも変えない。
#[test]
fn a_hand_of_another_board_does_not_reach_this_board() {
    let a = run(2, 0, true);
    let b = run(2, 0, true);
    b.fork(1, 5);
    b.fork(1, 6);
    assert!(b.board.pending(1));
    assert!(!a.board.pending(1));
    let mut held = b.hands[1].lock().unwrap();
    assert!(held.lift());
    // Bのkitは手にあり、Bの欄は同じ番号を断る。Aの欄は自分のkitで答える
    assert_eq!(b.at(1).grow(), Grown::Misuse);
    assert_eq!(a.at(1).grow(), Grown::Grown);
    let (s, next) = a.fork(1, 7);
    assert_eq!(next, I::Work);
    assert!(a.board.pending(1));
    assert!(matches!(a.take(1, s), Take::Here(7)));
    assert!(!a.board.pending(1));
    assert_eq!(a.at(1).open_len(), 0);
    // Aの手の仕事はBの語を変えなかった
    assert!(b.board.pending(1));
    held.lay();
    drop(held);
    assert!(matches!(b.take(1, 0), Take::Misuse));
    assert!(matches!(b.take(1, 0), Take::Here(5)));
    assert!(!b.board.pending(1));
}

/// 持ち上げた手は、自分の番でない呼び出しを断り、kitを整ったままにする。負っていればforkもjoinもせず、deckが空なら
/// joinもしない。ほかのforkの通し番号を渡したjoinは仕事を返さず、その下のforkはなお取り戻せる。
#[test]
fn a_lifted_hand_refuses_out_of_turn() {
    // deckが空のjoinは誤用である
    let r = run(2, 0, true);
    let mut hand = r.hands[1].lock().unwrap();
    assert!(hand.lift());
    assert!(matches!(hand.take(0), Take::Misuse));
    hand.lay();
    drop(hand);
    // 負っているworkerは、forkもjoinもしない
    let a = r.lend(1, 0, 1);
    r.owe(1, a);
    let mut hand = r.hands[1].lock().unwrap();
    assert!(hand.lift());
    assert!(matches!(hand.offer(2), Offer::Misuse(2)));
    assert!(matches!(hand.take(a), Take::Misuse));
    hand.lay();
    drop(hand);
    // 断られた後も、kitは負ったままjoinを終える
    assert_eq!(r.at(1).join_begin(a), Join::Waiting);
    assert_eq!(r.at(1).send_joined(0, 4), Some(Ring::Joiner));
    assert_eq!(r.at(1).join_take(0, a), Some(4));
    assert!(!r.board.pending(1));
    // ほかのforkの通し番号を渡したjoinは、kitを整ったまま残す
    let (older, _) = r.fork(1, 5);
    let _ = r.fork(1, 6);
    let mut hand = r.hands[1].lock().unwrap();
    assert!(hand.lift());
    assert!(matches!(hand.take(older), Take::Misuse));
    assert!(matches!(hand.take(older), Take::Here(5)));
    assert!(matches!(hand.take(older), Take::Misuse));
    hand.lay();
    drop(hand);
    assert!(!r.board.pending(1));
    assert!(r.at(1).roam());
}

/// 走査は、答えのない欄を残したまま終わらず、parkもしない。訪問が`Raced`と答えるとき、欄の答えはまだない状態である。
/// カーネルの走査の位置は、欄の答えが出るまで進まない (docs/spec/scheduler.mdの「`par`のforkとjoin」)。1つのスレッド
/// では`Raced`は起きないので、答えのない状態を、まだ訪れていない欄で作る。
#[test]
fn a_scan_does_not_end_or_park_past_a_slot_without_an_answer() {
    for forked in [false, true] {
        let r = run(3, 0, true);
        if forked {
            r.fork(0, 1);
        }
        assert!(r.at(1).roam());
        assert_eq!(r.board.raise_sleepers(1), Some(I::Enlist));
        assert_eq!(r.set().enlist(1), Some(I::Scan));
        // 欄2は空で、欄0はまだ答えていない
        assert!(matches!(r.at(2).scan_visit(1), Visit::Empty));
        assert_eq!(r.board.scan_end(1), None);
        assert_eq!(r.at(1).park(false), Parked::Misuse);
        assert!(matches!(r.at(2).scan_visit(1), Visit::Misuse));
        assert_eq!(r.board.scan_end(1), None);
        let visited = r.at(0).scan_visit(1);
        if forked {
            let Visit::Took { job: 1, next, .. } = visited else {
                panic!("the fork is not taken");
            };
            // 探していたworkerは、取ったら探す手順を抜ける
            assert_eq!(next, I::Delist);
            // 取った後の走査は終わっていて、scan_endは断る
            assert_eq!(r.board.scan_end(1), None);
        } else {
            assert!(matches!(visited, Visit::Empty));
            assert_eq!(r.board.scan_end(1), Some(I::Park));
        }
    }
}

/// forkが載っているか負っているworkerは、休まない。`Roam`にも、parkにも、受け箱を取ることにも移らず、断られた呼び出し
/// は何も変えない。断りは、worker 0にもメインのworkerにもそのほかのworkerにも同じである。
#[test]
fn a_worker_does_not_rest_with_a_fork_pending() {
    // 1がメインのworkerで、0、1、2はそれぞれ違う道でparkに入る
    for k in 0..3 {
        // 載っているfork
        let r = run(3, 1, true);
        let (a, _) = r.fork(k, 1);
        assert!(!r.at(k).roam());
        assert_eq!(r.at(k).park(false), Parked::Misuse);
        assert_eq!(r.at(k).take_notices(), None);
        assert!(r.board.pending(k));
        assert!(matches!(r.take(k, a), Take::Here(1)));
        assert!(!r.board.pending(k));
        assert_eq!(r.at(k).take_notices(), Some(vec![]));
        assert!(r.at(k).roam());
        // 取られて負っているfork
        let r = run(3, 1, true);
        let h = (k + 1) % 3;
        let a = r.lend(k, h, 1);
        r.owe(k, a);
        assert!(!r.at(k).roam());
        assert_eq!(r.at(k).park(false), Parked::Misuse);
        assert_eq!(r.at(k).take_notices(), None);
        assert!(r.board.pending(k));
        assert_eq!(r.at(k).join_begin(a), Join::Waiting);
        assert_eq!(r.at(k).send_joined(h, 4), Some(Ring::Joiner));
        // 値が届いても、joinが取るまでは負っている
        assert!(!r.at(k).roam());
        assert_eq!(r.at(k).take_notices(), None);
        assert_eq!(r.at(k).join_take(0, a), Some(4));
        assert_eq!(r.at(k).take_notices(), Some(vec![]));
        assert!(r.at(k).roam());
    }
}

/// 本物の`Raced`: 持ち主のスレッドがforkとjoinを2,000回繰り返す間、盗む側のスレッドが`Roam`から持ち主の欄を訪れ続ける。
/// 訪問は欄のlockの中で語を読んで比較交換するが、持ち主のforkとjoinはlockを取らないので、その間に語が動けば訪問は
/// `Raced`と答える。何回`Raced`になるかは数えず、確かめるのは回数によらないことだけである: どの答えも誤用でなく (`Raced`の
/// 後の訪問は、盗む側の位置と持つ仕事をそのまま見つける)、どのforkの仕事もちょうど1回、持ち主のjoinか1つの`Joined`で
/// 戻り、最後に語は0である (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
#[test]
fn a_raced_visit_changes_nothing() {
    use std::collections::BTreeSet;
    use std::sync::Condvar;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    const ROUNDS: u64 = 2_000;
    let r = run(2, 0, true);
    let done = AtomicBool::new(false);
    // 盗む側が`Joined`を送った回数と、それを待つ持ち主の条件変数
    let sent = (Mutex::new(0u64), Condvar::new());
    let (stolen, taken) = thread::scope(|scope| {
        let owner = scope.spawn(|| {
            // 持ち主の表明が落ちても、盗む側は止まる
            struct Finish<'a>(&'a AtomicBool);
            impl Drop for Finish<'_> {
                fn drop(&mut self) {
                    self.0.store(true, Ordering::SeqCst);
                }
            }
            let _finish = Finish(&done);
            let mut stolen = BTreeSet::new();
            for round in 0..ROUNDS {
                let (serial, next) = r.fork(1, round as u8);
                assert_eq!((serial, next), (round, I::Work));
                match r.take(1, serial) {
                    Take::Here(job) => assert_eq!(job, round as u8),
                    Take::Stolen => {
                        assert!(stolen.insert(serial));
                        let nth = stolen.len() as u64;
                        let first = r.at(1).join_take(0, serial);
                        let n = match first {
                            Some(n) => n,
                            None => {
                                let begun = r.at(1).join_begin(serial);
                                match begun {
                                    Join::Waiting => {
                                        let mut count = sent.0.lock().unwrap();
                                        while *count < nth {
                                            count = sent.1.wait(count).unwrap();
                                        }
                                    }
                                    // 値は、待ち始める前に届いた
                                    Join::Misuse => {}
                                    Join::Ended => panic!("the slot ended"),
                                }
                                r.at(1).join_take(0, serial).expect("the notice is there")
                            }
                        };
                        assert_eq!(u64::from(n), serial);
                    }
                    Take::Misuse => panic!("the join is refused"),
                }
            }
            stolen
        });
        let thief = scope.spawn(|| {
            // 盗む側の表明が落ちても、`Joined`を待つ持ち主は起きる
            struct Release<'a>(&'a (Mutex<u64>, Condvar));
            impl Drop for Release<'_> {
                fn drop(&mut self) {
                    if thread::panicking() {
                        *self.0.0.lock().unwrap_or_else(|e| e.into_inner()) = u64::MAX;
                        self.0.1.notify_all();
                    }
                }
            }
            let _release = Release(&sent);
            let mut taken = BTreeSet::new();
            let mut sends = 0u64;
            while !done.load(Ordering::SeqCst) {
                assert!(r.at(0).roam());
                loop {
                    // 欄のlockは、訪れの1回の呼び出しの間だけ持つ
                    let visited = r.at(1).scan_visit(0);
                    match visited {
                        Visit::Took {
                            serial, job, level, ..
                        } => {
                            assert_eq!(job, serial as u8);
                            assert!(level.is_some());
                            assert!(taken.insert(serial));
                            let ring = r.at(1).send_joined(0, serial as u32);
                            assert!(ring.is_some());
                            sends += 1;
                            let mut count = sent.0.lock().unwrap();
                            *count = sends;
                            sent.1.notify_all();
                            break;
                        }
                        Visit::Empty | Visit::Raced => {
                            if done.load(Ordering::SeqCst) {
                                return taken;
                            }
                            thread::yield_now();
                        }
                        Visit::Misuse => panic!("the visit is refused"),
                    }
                }
            }
            taken
        });
        (owner.join().unwrap(), thief.join().unwrap())
    });
    // 盗まれたforkは、盗む側が取ったものと同じで、どれも1回だけ戻った
    assert_eq!(stolen, taken);
    assert!(!r.board.pending(1));
}

/// deckの操作の列の1つ。
#[derive(Clone, Copy, Debug)]
enum Op {
    Offer,
    Take,
    Visit,
    Settle,
    Grow,
}

const OPS: [Op; 5] = [Op::Offer, Op::Take, Op::Visit, Op::Settle, Op::Grow];

/// 出荷するdeckとexplorerのモデルのdeck (docs/implementation/testing.mdの「`eml_steps`の検証」) に、同じ操作の列を
/// 1つのスレッドで行い、答えを比べる。worker 1が持ち主、worker 0が`Roam`から訪れる盗む側で、盗んだ仕事の値はすぐに
/// 送り返す。出荷するdeckの答えから見えるものを比べる: forkの答えの形、joinの答えの形と仕事、訪問で取った段と仕事、
/// 片付けたか、語が0でないか。段の数はモデルの上限で止める。1つのスレッドでは、どの訪問も`Raced`と答えない。
#[test]
fn the_deck_agrees_with_the_explorers_model() {
    use crate::explore::{Deck as Model, Offer as MOffer, Read, Swap, Take as MTake};
    const LENGTH: u32 = 8;
    let count = OPS.len().pow(LENGTH);
    for code in 0..count {
        let r = run(2, 0, true);
        let mut model = Model::<u8>::new();
        // 差し出したforkの通し番号。新しいものが末尾である
        let mut serials: Vec<u64> = Vec::new();
        let mut owed: Option<u64> = None;
        let mut rest = code;
        for step in 0..LENGTH {
            let op = OPS[rest % OPS.len()];
            rest /= OPS.len();
            let job = step as u8;
            let at = |what: &str| format!("{code} at {step} ({op:?}): {what}");
            match op {
                Op::Grow => {
                    let mut probe = model;
                    if !probe.grow() {
                        // 出荷するdeckの段の上限は大きいので、モデルの上限より先は比べない
                        break;
                    }
                    model = probe;
                    assert_eq!(r.at(1).grow(), Grown::Grown, "{}", at("grow"));
                }
                Op::Offer => {
                    let mut hand = r.hands[1].lock().unwrap();
                    assert!(hand.lift());
                    let shipped = hand.offer(job);
                    hand.lay();
                    match (model.offer(job), shipped) {
                        (MOffer::Done(_), Offer::Done { serial, next }) => {
                            assert_eq!(next, I::Work, "{}", at("next"));
                            serials.push(serial);
                        }
                        (MOffer::Grow(_), Offer::Grow(_))
                        | (MOffer::Misuse(_), Offer::Misuse(_)) => {}
                        (m, _) => panic!("{}", at(&format!("{m:?}"))),
                    }
                }
                Op::Take => {
                    let serial = serials.last().copied().unwrap_or(u64::MAX);
                    let shipped = r.take(1, serial);
                    match (model.take(), shipped) {
                        (MTake::Here(m), Take::Here(s)) => {
                            assert_eq!(m, s, "{}", at("job"));
                            serials.pop();
                        }
                        (MTake::Stolen, Take::Stolen) => {
                            owed = serials.pop();
                        }
                        (MTake::Misuse, Take::Misuse) => {}
                        (m, _) => panic!("{}", at(&format!("{m:?}"))),
                    }
                }
                Op::Visit => {
                    assert!(r.at(0).roam(), "{}", at("roam"));
                    let shipped = r.at(1).scan_visit(0);
                    let want = match model.read() {
                        Read::Empty => None,
                        Read::Offered(seen) => match model.swap(seen) {
                            Swap::Took(level, job) => Some((level, job)),
                            Swap::Raced => panic!("{}", at("the model raced")),
                        },
                    };
                    match (want, shipped) {
                        (None, Visit::Empty) => assert!(r.board.unroam(0)),
                        (
                            Some((level, job)),
                            Visit::Took {
                                job: j,
                                level: Some(l),
                                ..
                            },
                        ) => {
                            assert_eq!((u32::from(level), job), (l, j), "{}", at("took"));
                            // 盗む側はすぐに値を送り返す
                            assert_eq!(r.at(1).send_joined(0, 0), Some(Ring::Quiet));
                        }
                        (m, Visit::Raced) => panic!("{}", at(&format!("raced, {m:?}"))),
                        (m, _) => panic!("{}", at(&format!("{m:?}"))),
                    }
                }
                Op::Settle => {
                    let serial = owed.unwrap_or(u64::MAX);
                    let notices = r.at(1).notices().len();
                    // 送り返した値は、取られた順に受け箱に並ぶ。負っている段の値を探す
                    let settled = (0..notices).any(|i| r.at(1).join_take(i, serial).is_some());
                    assert_eq!(model.settle(), settled, "{}", at("settle"));
                    if settled {
                        owed = None;
                    }
                }
            }
            let word = model.word();
            assert_eq!(
                r.board.pending(1),
                word.top != 0 || word.bottom != 0,
                "{}",
                at("pending")
            );
        }
    }
}

/// parkするworkerは何も持たない。
#[test]
fn a_holder_does_not_park() {
    let r = run(2, 1, true);
    r.lend(0, 1, 1);
    assert_eq!(r.at(1).park(false), Parked::Holding);
    assert_eq!(r.at(0).send_joined(1, 5), Some(Ring::Quiet));
    assert_eq!(r.at(1).park(false), Parked::Slept { next: I::Sleep });
}

/// `Joined`を送るのは、受け手のjoinの仕事を持つworkerだけである。送ったworkerはもう持たない。
#[test]
fn only_the_holder_sends_joined() {
    let r = run(3, 0, true);
    assert_eq!(r.at(1).send_joined(0, 4), None);
    r.lend(1, 0, 1);
    assert_eq!(r.at(1).send_joined(2, 4), None);
    assert_eq!(r.at(2).send_joined(0, 4), None);
    assert_eq!(r.at(1).send_joined(1, 4), None);
    assert_eq!(r.at(1).notices(), [] as [u32; 0]);
    assert_eq!(r.at(1).send_joined(0, 4), Some(Ring::Quiet));
    assert_eq!(r.at(1).send_joined(0, 4), None);
    assert_eq!(r.at(1).notices(), [4]);
}

/// joinで待つのは、ほかのworkerが持つ仕事だけである。joinの待ちは`Joined`の知らせだけを取る。
#[test]
fn a_join_waits_only_for_a_lent_job() {
    let r = run(2, 0, true);
    assert_eq!(r.at(1).join_begin(0), Join::Misuse);
    let (serial, next) = r.fork(1, 1);
    assert_eq!(next, I::Work);
    assert_eq!(r.at(1).join_begin(serial), Join::Misuse);
    assert!(r.at(0).roam());
    assert!(matches!(r.at(1).scan_visit(0), Visit::Took { job: 1, .. }));
    r.owe(1, serial);
    assert_eq!(r.at(1).join_begin(serial), Join::Waiting);
    assert_eq!(r.at(1).send(3), Ring::Joiner);
    assert_eq!(r.at(1).join_take(0, serial), None);
    assert_eq!(r.at(1).send_joined(0, 4), Some(Ring::Joiner));
    assert_eq!(r.at(1).join_take(1, serial), Some(4));
    assert_eq!(r.at(1).join_begin(serial), Join::Misuse);
}

/// joinで待つworkerの受け箱は取れない。断られた取り出しは何も変えない。
#[test]
fn a_joiner_does_not_take_its_notices() {
    let r = run(2, 0, true);
    let a = r.lend(1, 0, 1);
    r.owe(1, a);
    assert_eq!(r.at(1).send(3), Ring::Quiet);
    assert_eq!(r.at(1).join_begin(a), Join::Waiting);
    assert_eq!(r.at(1).take_notices(), None);
    assert_eq!(r.at(1).notices(), [3]);
    assert_eq!(r.at(1).send_joined(0, 4), Some(Ring::Joiner));
    assert_eq!(r.at(1).take_notices(), None);
    assert_eq!(r.at(1).join_take(1, a), Some(4));
    assert_eq!(r.at(1).take_notices(), Some(vec![3]));
}

/// joinの待ちは、ほかのworkerが持つ仕事だけを待ち、渡した通し番号の仕事の`Joined`だけを取る。
#[test]
fn a_join_waits_for_its_own_job() {
    let r = run(3, 0, true);
    let a = r.lend(1, 0, 1);
    let b = r.lend(1, 2, 2);
    r.owe(1, b);
    // まだ誰も持たない通し番号は待てない
    assert_eq!(r.at(1).join_begin(b + 1), Join::Misuse);
    assert_eq!(r.at(1).join_begin(b), Join::Waiting);
    assert_eq!(r.at(1).send_joined(0, 4), Some(Ring::Joiner));
    // 受け箱にあるのは`a`の`Joined`で、`b`のものではない
    assert_eq!(r.at(1).join_take(0, b), None);
    assert_eq!(r.at(1).send_joined(2, 5), Some(Ring::Joiner));
    assert_eq!(r.at(1).join_take(1, b), Some(5));
    // `a`の値はもう受け箱にあるので、待つものはない
    r.owe(1, a);
    assert_eq!(r.at(1).join_begin(a), Join::Misuse);
    assert_eq!(r.at(1).join_take(0, a), Some(4));
}

/// メインのworkerのparkの入口は、メインのworkerだけのものである。worker 0は空きの手順の`Park`からだけparkする。
#[test]
fn only_the_main_worker_parks_from_work() {
    let r = run(3, 2, true);
    assert_eq!(r.at(0).park(false), Parked::Misuse);
    assert_eq!(r.at(1).park(false), Parked::Misuse);
    assert_eq!(r.at(2).park(false), Parked::Slept { next: I::Sleep });
    let merged = run(2, 0, true);
    assert_eq!(merged.at(0).park(false), Parked::Misuse);
    assert_eq!(merged.at(1).park(false), Parked::Misuse);
}

/// 多くのスレッドからの眠りと起こし。
#[test]
fn wakes_from_many_threads() {
    let n = 4;
    let r = Arc::new(run(n, 0, true));
    let mut threads = Vec::new();
    for k in 1..n {
        let r = r.clone();
        threads.push(std::thread::spawn(move || {
            for _ in 0..2000 {
                assert!(r.at(k).roam());
                let mut e = r.board.raise_sleepers(k).unwrap();
                // 眠りから起きたworkerはループにすることがある。そうでなければ、また眠る
                let mut other = false;
                loop {
                    e = match r.go_with(k, e, other) {
                        I::Work => break,
                        I::Park => {
                            let parked = r.at(k).park(false);
                            match parked {
                                Parked::Awake { next, .. }
                                | Parked::Slept { next }
                                | Parked::Zero { next } => next,
                                Parked::Misuse | Parked::Listed | Parked::Holding => {
                                    panic!("misuse")
                                }
                            }
                        }
                        I::Sleep => {
                            other = true;
                            let _ = r.at((k % (n - 1)) + 1).wake();
                            loop {
                                // 欄のlockは答えを受けた文で放す。`match`の中で持ったまま自分を起こすと、同じlockを
                                // 2回取る
                                let exit = r.at(k).sleep_exit(false);
                                match exit {
                                    Exit::Asleep => {
                                        let _ = r.at(k).wake();
                                    }
                                    Exit::Woke { next, .. } => break next,
                                    Exit::Misuse => panic!("misuse"),
                                }
                            }
                        }
                        other => panic!("{other:?}"),
                    };
                }
            }
        }));
    }
    for t in threads {
        t.join().unwrap();
    }
}

/// 起こしを渡されたworker (ほかのworkerの`PassOn`が眠りの集合から取り出していた: `present`が偽) は、探さずに空きの
/// 手順を出るなら、その起こしを次のworkerに渡す。
#[test]
fn a_handed_wake_is_passed_on_by_a_worker_that_does_not_search() {
    use eml_steps::idle::{At as I, Effect as E, Pc, Seen, step};
    let none = || Seen {
        probe: false,
        popped: false,
        took: false,
        quiet: false,
        zero: false,
        other: false,
        present: false,
    };
    for virtual_clock in [false, true] {
        let pc = |worker_0| Pc {
            at: I::Delisted {
                took: false,
                slept: true,
            },
            worker_0,
            virtual_clock,
        };
        let seen = |other, present| Seen {
            other,
            present,
            ..none()
        };
        // 知らせか止まりがあって探さないworker: 渡された起こしを渡す
        let (next, e) = step(pc(false), seen(true, false));
        assert_eq!(
            (next.at, e),
            (
                I::LoweredSleepers {
                    search: false,
                    pass: true
                },
                E::DecSleepers
            )
        );
        assert_eq!(step(next, none()).1, E::PassOn);
        // 眠りの後のworker 0も探さない
        let (next, _) = step(pc(true), seen(false, false));
        assert_eq!(
            next.at,
            I::LoweredSleepers {
                search: false,
                pass: true
            }
        );
        assert_eq!(step(next, none()).1, E::PassOn);
        // まだ集合にいたworkerは何も渡されておらず、何も渡さない
        let (next, _) = step(pc(false), seen(true, true));
        assert_eq!(
            next.at,
            I::LoweredSleepers {
                search: false,
                pass: false
            }
        );
        assert_eq!(step(next, none()).1, E::Work);
        // 探すworkerは、見つけるまで渡さない
        let (next, _) = step(pc(false), seen(false, false));
        assert_eq!(step(next, none()).1, E::IncSearching);
    }
}
