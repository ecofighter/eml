use std::sync::{Arc, Mutex};

use eml_steps::slice::{Board, Gate, Own, Parked, Slot};

fn is_sync<T: Send + Sync>() {}

#[test]
fn the_kernel_objects_cross_threads() {
    is_sync::<Mutex<Slot<u32>>>();
    is_sync::<Arc<Board>>();
    assert!(Board::new::<u32>(0, 0, true).is_none());
}

/// A run on the virtual clock with no separate main worker.
fn run(n: usize) -> (Arc<Board>, Vec<Mutex<Slot<u32>>>) {
    run_with(n, 0, true)
}

fn run_with(n: usize, main: usize, virt: bool) -> (Arc<Board>, Vec<Mutex<Slot<u32>>>) {
    let (board, slots) = Board::new::<u32>(n, main, virt).unwrap();
    (board, slots.into_iter().map(Mutex::new).collect())
}

/// Two peers park; the one that brings `running` to zero owes `WakeZero`, and `Own` reads quiet only
/// when nothing is owed and nobody woke worker 0.
#[test]
fn the_last_peer_owes_the_wake() {
    let (board, slots) = run(3);
    let at = |k: usize| slots[k].lock().unwrap();
    assert_eq!(at(0).park_zero(), Some(true));
    assert_eq!(at(1).park(), Parked::Slept);
    assert_eq!(board.count(), Some(true));
    assert_eq!(at(2).park(), Parked::Zero);
    let own = at(0).own_counts();
    assert_eq!(
        own,
        Some(Own { inbox: false, woken: false, others_running: false, owed: true })
    );
    assert_eq!(at(0).wake_zero(2), Some(true));
    assert!(at(0).restart());
    // misuse is answered, not required away
    assert_eq!(at(1).park(), Parked::Misuse);
    assert_eq!(at(0).wake_zero(1), None);
    assert_eq!(at(0).wake_zero(9), None);
    assert_eq!(at(1).wake_zero(2), None);
    assert_eq!(board.count(), None);
    // a send ends a sleep and the sleeper sees the notice
    assert!(at(1).send(7));
    assert_eq!(at(1).sleep_exit(), Some(true));
    assert_eq!(at(1).park(), Parked::Misuse);
    assert_eq!(at(0).pass(1), Gate::Passed);
    assert!(!at(1).wake());
    assert_eq!(at(1).park(), Parked::Awake);
}

/// A slot of another run cannot be mixed in: every function works on its own slot's board, so
/// run B's slot 0 answers for run B's worker 2, which does not owe a wake.
#[test]
fn two_runs_do_not_mix() {
    let (_a, a) = run(3);
    let (_b, b) = run(3);
    assert_eq!(a[0].lock().unwrap().park_zero(), Some(true));
    assert_eq!(a[1].lock().unwrap().park(), Parked::Slept);
    assert_eq!(a[2].lock().unwrap().park(), Parked::Zero);
    assert_eq!(b[0].lock().unwrap().wake_zero(2), None);
    assert_eq!(a[0].lock().unwrap().wake_zero(2), Some(true));
}

/// A taker with a listed job does not sleep; once the job is taken it does.
#[test]
fn a_listed_job_keeps_its_owner_awake() {
    let (_board, slots) = run(2);
    let at = |k: usize| slots[k].lock().unwrap();
    assert!(at(1).push(5));
    assert_eq!(at(1).park(), Parked::Listed);
    assert_eq!(at(1).take(), Some(5));
    assert_eq!(at(1).take(), None);
    assert_eq!(at(1).park(), Parked::Slept);
    // a sleeping owner does not push
    assert!(!at(1).push(6));
}

/// While worker 0 holds the clock, a woken peer ends its sleep but does not pass the gate.
#[test]
fn the_gate_holds_a_woken_peer() {
    let (board, slots) = run(2);
    let at = |k: usize| slots[k].lock().unwrap();
    assert_eq!(at(1).park(), Parked::Slept);
    assert_eq!(at(0).park_zero(), Some(true));
    assert_eq!(board.count(), Some(false));
    assert!(at(0).own_counts().is_some());
    assert_eq!(at(0).hold(), Some(true));
    assert!(at(1).wake());
    assert_eq!(at(1).sleep_exit(), Some(false));
    assert_eq!(at(0).pass(1), Gate::Held);
    assert_eq!(at(1).park(), Parked::Misuse);
    assert!(at(0).free());
    assert_eq!(at(0).pass(1), Gate::Passed);
    // a counted peer refuses the hold
    assert_eq!(board.count(), Some(true));
    assert!(at(0).own_counts().is_some());
    assert_eq!(at(0).hold(), Some(false));
}

#[test]
fn wakes_from_many_threads() {
    let n = 4;
    let (_board, slots) = run(n);
    let slots = Arc::new(slots);
    let mut threads = Vec::new();
    for k in 1..n {
        let slots = slots.clone();
        threads.push(std::thread::spawn(move || {
            for _ in 0..2000 {
                let parked = slots[k].lock().unwrap().park();
                match parked {
                    Parked::Zero => {
                        let _ = slots[0].lock().unwrap().wake_zero(k).unwrap();
                    }
                    Parked::Slept => {}
                    Parked::Awake => continue,
                    Parked::Misuse | Parked::Listed => panic!("misuse"),
                }
                let _ = slots[(k % (n - 1)) + 1].lock().unwrap().wake();
                while slots[k].lock().unwrap().sleep_exit().is_none() {
                    let _ = slots[k].lock().unwrap().wake();
                }
                assert_eq!(slots[0].lock().unwrap().pass(k), Gate::Passed);
            }
        }));
    }
    for t in threads {
        t.join().unwrap();
    }
}

/// The main worker (worker 2 here) is no taker: it sleeps with a job in its list, ends its own
/// sleep with `rise`, and passes the gate like a peer. While worker 0 holds, its own rise is held.
#[test]
fn the_main_worker_sleeps_with_a_listed_job_and_rises_through_the_gate() {
    let (board, slots) = run_with(3, 2, true);
    let at = |k: usize| slots[k].lock().unwrap();
    assert!(at(2).push(5));
    assert_eq!(at(2).park(), Parked::Slept);
    assert_eq!(at(1).park(), Parked::Slept);
    // nothing ready: it stays asleep, and a taker cannot use `rise`
    assert_eq!(at(2).rise(false), Some(false));
    assert_eq!(at(1).rise(true), None);
    assert_eq!(at(0).park_zero(), Some(true));
    assert_eq!(board.count(), Some(false));
    assert!(at(0).own_counts().is_some());
    assert_eq!(at(0).hold(), Some(true));
    // its own rise during the hold: counted, but held at the gate
    assert_eq!(at(2).rise(true), Some(true));
    assert_eq!(at(2).push(6), false);
    assert_eq!(at(0).pass(2), Gate::Held);
    assert!(at(0).free());
    assert_eq!(at(0).pass(2), Gate::Passed);
    assert!(at(2).push(6));
    // a woken main worker rises without `ready`
    assert_eq!(at(2).park(), Parked::Zero);
    assert_eq!(at(0).wake_zero(2), Some(true));
    assert!(at(2).wake());
    assert_eq!(at(2).rise(false), Some(true));
    assert_eq!(at(0).pass(2), Gate::Passed);
}

/// On the real clock nothing holds: a sleep's exit is awake at once and the gate is not used.
#[test]
fn the_real_clock_has_no_gate() {
    let (board, slots) = run_with(2, 0, false);
    let at = |k: usize| slots[k].lock().unwrap();
    assert_eq!(at(1).park(), Parked::Slept);
    assert_eq!(at(0).park_zero(), Some(true));
    assert_eq!(board.count(), Some(false));
    assert!(at(0).own_counts().is_some());
    assert_eq!(at(0).hold(), None);
    assert!(at(1).wake());
    assert_eq!(at(1).sleep_exit(), Some(false));
    assert_eq!(at(0).pass(1), Gate::Misuse);
    // awake at once: its next `Park` is accepted
    assert_eq!(at(1).park(), Parked::Zero);
}
