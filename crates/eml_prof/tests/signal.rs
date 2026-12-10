//! 本当のSIGPROFで採取する。テストはどれも、自分の記録を始め、出力に記録が現れるのを待つ。待つのは記録で、時間は
//! 見張りにだけ使う。ハンドラは一度入れると外さないので、どのテストも、テストごとのプロセスでも、テストのバイナリに
//! 1つのプロセスでも通る (docs/implementation/testing.mdの「`eml_prof`の検証」)。
use std::hint::black_box;
use std::io::{self, Write};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use eml_prof::record::{Beat, Reader, Record, Sample, Stop, Walk};
use eml_prof::{MAX_HZ, RUN, Recording, Refused};

/// 見張り。これより長く待てば、テストは落ちる。
const WATCHDOG: Duration = Duration::from_secs(10);

const STATES: [&str; 2] = ["run", "idle"];

/// 書いたバイトを分け合い、書くたびに待つ側を起こす出力。
#[derive(Clone, Default)]
struct Out(Arc<(Mutex<Vec<u8>>, Condvar)>);

impl Write for Out {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let (buffer, wrote) = &*self.0;
        // 待つ側が見張りで落ちても、samplerのスレッドは書き続ける
        buffer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        wrote.notify_all();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Out {
    /// 書いた記録を`find`に見せ、`Some`を返すまで書き込みを待つ。
    fn until<T>(&self, mut find: impl FnMut(&[Record<'_>]) -> Option<T>) -> T {
        let (buffer, wrote) = &*self.0;
        let deadline = Instant::now() + WATCHDOG;
        let mut bytes = buffer.lock().unwrap();
        loop {
            if let Some(found) = find(&records(&bytes)) {
                return found;
            }
            let now = Instant::now();
            assert!(
                now < deadline,
                "no such record within {WATCHDOG:?}: {:?}",
                records(&bytes)
            );
            bytes = wrote.wait_timeout(bytes, deadline - now).unwrap().0;
        }
    }

    fn bytes(&self) -> Vec<u8> {
        self.0.0.lock().unwrap().clone()
    }
}

/// 読めた記録のすべて。読み手は最後まで読み、切れた所で止まらない。
fn records(bytes: &[u8]) -> Vec<Record<'_>> {
    let mut reader = Reader::new(bytes).unwrap();
    let records: Vec<Record<'_>> = reader.by_ref().collect();
    assert_eq!(reader.stop(), Some(Stop::End));
    records
}

fn start(out: &Out) -> Recording {
    Recording::start(Box::new(out.clone()), MAX_HZ, &STATES).unwrap()
}

/// `Start`がworkerの番号`id`を持つ登録の番号。記録は登録の番号で名指し、`Start`はその登録のどの記録より前にある。
fn regs_of(records: &[Record<'_>], id: u32) -> Vec<u64> {
    records
        .iter()
        .filter_map(|record| match record {
            Record::Start(start) if start.id == id => Some(start.reg),
            _ => None,
        })
        .collect()
}

fn sample_of(records: &[Record<'_>], id: u32) -> Option<Sample> {
    let regs = regs_of(records, id);
    records.iter().find_map(|record| match record {
        Record::Sample(sample) if regs.contains(&sample.reg) => Some(sample.clone()),
        _ => None,
    })
}

fn last_beat(bytes: &[u8]) -> Beat {
    match records(bytes).last() {
        Some(Record::Beat(beat)) => *beat,
        last => panic!("the recording ends with {last:?}"),
    }
}

/// 落ちるときに`stop`を立てる。待つ側が落ちても、回るスレッドが止まり、scopeが終わる。
struct Release<'a>(&'a AtomicBool);

impl Drop for Release<'_> {
    fn drop(&mut self) {
        self.0.store(true, SeqCst);
    }
}

fn spin(stop: &AtomicBool) {
    while !stop.load(SeqCst) {
        std::hint::spin_loop();
    }
}

/// 呼び出しの後に値を使うので、末尾の呼び出しにならず、戻り番地が残る。
#[inline(never)]
fn spin_in_a_leaf(stop: &AtomicBool) {
    spin(stop);
}

#[inline(never)]
fn spin_in_the_middle(stop: &AtomicBool) {
    spin_in_a_leaf(black_box(stop));
    black_box(());
}

#[inline(never)]
fn spin_at_the_top(stop: &AtomicBool) {
    spin_in_the_middle(black_box(stop));
    black_box(());
}

/// `addr`を持つのは、`functions`のうち始まりが`addr`以下で最も近い関数で、その始まりから4 KiB以内にある。
fn within(addr: u64, functions: &[(usize, &str)], expected: &str) {
    let (start, name) = functions
        .iter()
        .filter(|(start, _)| *start as u64 <= addr)
        .max_by_key(|(start, _)| *start)
        .unwrap_or_else(|| panic!("{addr:#x} is below every function"));
    assert_eq!(*name, expected, "{addr:#x}");
    assert!(
        addr - (*start as u64) < 4096,
        "{addr:#x} is far from {name}"
    );
}

#[test]
fn a_spinning_thread_yields_its_stack() {
    let functions = [
        (spin_in_a_leaf as *const () as usize, "leaf"),
        (spin_in_the_middle as *const () as usize, "middle"),
        (spin_at_the_top as *const () as usize, "top"),
    ];
    let out = Out::default();
    let recording = start(&out);
    let sampler = recording.sampler();
    let stop = AtomicBool::new(false);
    let sample = thread::scope(|scope| {
        let _release = Release(&stop);
        scope.spawn(|| sampler.registered(1, Box::new(|| RUN), || spin_at_the_top(&stop)));
        // 本体が葉の関数に着く前の採取もありうるので、`pc`が葉にある採取を待つ
        let sample = out.until(|records| {
            let regs = regs_of(records, 1);
            records.iter().find_map(|record| match record {
                Record::Sample(sample)
                    if regs.contains(&sample.reg)
                        && functions
                            .iter()
                            .filter(|(start, _)| *start as u64 <= sample.pc)
                            .max_by_key(|(start, _)| *start)
                            .is_some_and(|(_, name)| *name == "leaf") =>
                {
                    Some(sample.clone())
                }
                _ => None,
            })
        });
        stop.store(true, SeqCst);
        sample
    });
    recording.finish().unwrap();
    within(sample.pc, &functions, "leaf");
    assert_eq!(sample.walk, Walk::Top, "{sample:?}");
    let slots: Vec<u64> = sample.slots.iter().map(|slot| slot.addr).collect();
    assert!(slots.len() >= 2, "{sample:?}");
    within(slots[0], &functions, "middle");
    within(slots[1], &functions, "top");
    assert!(sample.walked >= 2);
}

#[test]
fn the_installed_flags_are_read_back() {
    let recording = start(&Out::default());
    // SAFETY: 空のポインタを渡した`sigaction`は今の扱いを読むだけである
    let action = unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        assert_eq!(
            libc::sigaction(libc::SIGPROF, std::ptr::null(), &mut action),
            0
        );
        action
    };
    recording.finish().unwrap();
    assert_ne!(action.sa_sigaction, libc::SIG_DFL);
    assert_ne!(action.sa_sigaction, libc::SIG_IGN);
    let flags = libc::SA_SIGINFO
        | libc::SA_RESTART
        | libc::SA_ONSTACK
        | libc::SA_NODEFER
        | libc::SA_RESETHAND;
    assert_eq!(action.sa_flags & flags, libc::SA_SIGINFO | libc::SA_RESTART);
    for signal in 1..32 {
        // SAFETY: 集合は読んだ扱いの局所の写しである
        let member = unsafe { libc::sigismember(&action.sa_mask, signal) };
        assert_ne!(member, 1, "the handler's mask holds {signal}");
    }
}

/// 呼んだスレッドで`signal`が塞がれているか。
fn blocked(signal: libc::c_int) -> bool {
    // SAFETY: 集合はこの関数の局所変数で、空のポインタを渡した`pthread_sigmask`は今の集合を読むだけである
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::pthread_sigmask(libc::SIG_BLOCK, std::ptr::null(), &mut set);
        libc::sigismember(&set, signal) == 1
    }
}

/// 呼んだスレッドで`signal`の塞ぎを変える。
fn mask(how: libc::c_int, signal: libc::c_int) {
    // SAFETY: 集合はこの関数の局所変数で、`pthread_sigmask`はそれを読むだけである
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, signal);
        libc::pthread_sigmask(how, &set, std::ptr::null_mut());
    }
}

#[test]
fn a_thread_with_sigprof_blocked_is_sampled_and_blocked_again() {
    let out = Out::default();
    let recording = start(&out);
    let sampler = recording.sampler();
    let stop = AtomicBool::new(false);
    let after = thread::scope(|scope| {
        let _release = Release(&stop);
        let thread = scope.spawn(|| {
            mask(libc::SIG_BLOCK, libc::SIGPROF);
            let interrupt = blocked(libc::SIGINT);
            sampler.registered(2, Box::new(|| RUN), || {
                assert!(!blocked(libc::SIGPROF));
                // 本体が変えたほかのシグナルの塞ぎは、登録の後も残る
                mask(
                    if interrupt {
                        libc::SIG_UNBLOCK
                    } else {
                        libc::SIG_BLOCK
                    },
                    libc::SIGINT,
                );
                spin(&stop);
            });
            (blocked(libc::SIGPROF), blocked(libc::SIGINT) != interrupt)
        });
        out.until(|records| sample_of(records, 2));
        stop.store(true, SeqCst);
        thread.join().unwrap()
    });
    recording.finish().unwrap();
    assert_eq!(after, (true, true));
}

#[test]
fn a_thread_with_sigprof_unblocked_stays_unblocked() {
    let recording = start(&Out::default());
    let sampler = recording.sampler();
    let after = thread::spawn(move || {
        mask(libc::SIG_UNBLOCK, libc::SIGPROF);
        sampler.registered(3, Box::new(|| RUN), || assert!(!blocked(libc::SIGPROF)));
        blocked(libc::SIGPROF)
    })
    .join()
    .unwrap();
    recording.finish().unwrap();
    assert!(!after);
}

#[test]
fn the_ticker_blocks_the_asynchronous_signals() {
    let recording = start(&Out::default());
    let sampler = recording.sampler();
    let (seen, masks) = mpsc::channel();
    let stop = AtomicBool::new(false);
    let found = thread::scope(|scope| {
        let _release = Release(&stop);
        scope.spawn(|| {
            let state = Box::new(move || {
                let found =
                    [libc::SIGINT, libc::SIGTERM, libc::SIGPROF, libc::SIGSEGV].map(blocked);
                let _ = seen.send(found);
                RUN
            });
            sampler.registered(4, state, || spin(&stop));
        });
        let found = masks.recv_timeout(WATCHDOG).unwrap();
        stop.store(true, SeqCst);
        found
    });
    recording.finish().unwrap();
    assert_eq!(found, [true, true, true, false]);
}

#[test]
fn a_registration_after_finish_runs_unregistered() {
    let first = Out::default();
    let recording = start(&first);
    let sampler = recording.sampler();
    recording.finish().unwrap();
    let before = last_beat(&first.bytes()).unregistered;
    assert_eq!(sampler.registered(5, Box::new(|| RUN), || 7), 7);
    let second = Out::default();
    start(&second).finish().unwrap();
    assert!(last_beat(&second.bytes()).unregistered > before);
}

/// `/proc/self/maps`の文`text`の読める行が、`[from, to)`を切れ目なく覆うか。
#[cfg(target_os = "linux")]
fn readable(text: &str, from: usize, to: usize) -> bool {
    let mut lines: Vec<(usize, usize)> = text
        .lines()
        .filter_map(|line| {
            let (range, rest) = line.split_once(' ')?;
            let (start, end) = range.split_once('-')?;
            rest.starts_with('r').then_some((
                usize::from_str_radix(start, 16).ok()?,
                usize::from_str_radix(end, 16).ok()?,
            ))
        })
        .collect();
    lines.sort_unstable();
    let mut at = from;
    for (start, end) in lines {
        if start <= at && at < end {
            at = end;
        }
        if at >= to {
            return true;
        }
    }
    false
}

#[test]
fn a_registered_range_holds_the_stack_pointer() {
    let out = Out::default();
    let recording = start(&out);
    let sampler = recording.sampler();
    let stop = AtomicBool::new(false);
    let range = thread::scope(|scope| {
        let _release = Release(&stop);
        let thread = scope.spawn(|| {
            // 登録する関数を呼ぶ枠の局所変数は`hi`より上に、本体の局所変数は割り込まれる`sp`より上にある
            let here = 0u8;
            let outer = std::ptr::from_ref(black_box(&here)).addr();
            sampler.registered(6, Box::new(|| RUN), || {
                let there = 0u8;
                let inner = std::ptr::from_ref(black_box(&there)).addr();
                spin(&stop);
                (inner, outer)
            })
        });
        // 採取が取れたことは、ハンドラの引いた登録の範囲が割り込まれた`sp`を持っていたことである
        out.until(|records| sample_of(records, 6));
        #[cfg(target_os = "linux")]
        let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
        stop.store(true, SeqCst);
        let (inner, outer) = thread.join().unwrap();
        #[cfg(target_os = "linux")]
        assert!(
            readable(&maps, inner, outer),
            "{inner:#x}..{outer:#x}\n{maps}"
        );
        (inner, outer)
    });
    recording.finish().unwrap();
    assert!(range.0 < range.1);
}

#[test]
fn a_finished_recording_ends_with_a_beat() {
    let out = Out::default();
    Recording::start(Box::new(out.clone()), 5000, &STATES)
        .unwrap()
        .finish()
        .unwrap();
    let bytes = out.bytes();
    let records = records(&bytes);
    match records.first() {
        Some(Record::Header(header)) => {
            assert_eq!(header.hz, MAX_HZ);
            assert_eq!(header.states, STATES);
            assert_eq!(header.images.is_some(), cfg!(target_os = "linux"));
        }
        first => panic!("the recording begins with {first:?}"),
    }
    assert!(matches!(records.last(), Some(Record::Beat(_))));
}

/// 落とされたときに印を立てる出力。
struct Flagged(Out, Arc<AtomicBool>);

impl Write for Flagged {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl Drop for Flagged {
    fn drop(&mut self) {
        self.1.store(true, SeqCst);
    }
}

#[test]
fn a_dropped_recording_joins_its_ticker() {
    let out = Out::default();
    let dropped = Arc::new(AtomicBool::new(false));
    let recording = Recording::start(
        Box::new(Flagged(out.clone(), Arc::clone(&dropped))),
        MAX_HZ,
        &STATES,
    )
    .unwrap();
    drop(recording);
    // samplerのスレッドも出力を持つので、落ちたのはスレッドが終わって待たれた後である
    assert!(dropped.load(SeqCst));
    assert!(matches!(
        records(&out.bytes()).last(),
        Some(Record::Beat(_))
    ));
}

#[test]
fn an_unregistered_thread_counts_foreign() {
    let first = Out::default();
    start(&first).finish().unwrap();
    let before = last_beat(&first.bytes()).foreign;
    // ハンドラはもう入っている。登録していないスレッドに届いたシグナルは、記録なしに数えて戻る
    thread::spawn(|| {
        // SAFETY: SIGPROFのハンドラは入っていて、外されない
        assert_eq!(unsafe { libc::raise(libc::SIGPROF) }, 0);
    })
    .join()
    .unwrap();
    let second = Out::default();
    start(&second).finish().unwrap();
    assert!(last_beat(&second.bytes()).foreign > before);
}

/// samplerのスレッドが一度も送らない登録に届いたSIGPROFは、採取にならず`foreign`に数える。ハンドラは、samplerの
/// スレッドが送ったシグナルにだけ、1回ずつ答える (docs/spec/profile.mdの「ハンドラ」)。
#[test]
fn a_signal_nobody_sent_takes_no_sample() {
    let out = Out::default();
    let recording = start(&out);
    let sampler = recording.sampler();
    let (go, wait) = mpsc::channel::<()>();
    let (done, raised) = mpsc::channel::<()>();
    let (before, reg) = thread::scope(|scope| {
        scope.spawn(move || {
            // 状態はいつも1なので、samplerのスレッドはこの登録に送らない
            sampler.registered(8, Box::new(|| 1), || {
                wait.recv_timeout(WATCHDOG).unwrap();
                for _ in 0..3 {
                    // SAFETY: SIGPROFのハンドラは入っていて、外されない。自分のスレッドへのシグナルは、塞がれて
                    // いなければ`raise`が戻る前に届く
                    assert_eq!(unsafe { libc::raise(libc::SIGPROF) }, 0);
                }
                done.send(()).unwrap();
                wait.recv_timeout(WATCHDOG).unwrap();
            });
        });
        // 登録の`Start`を書いた吸い出しの`Beat`で、それまでの`foreign`を読む
        let (before, reg) = out.until(|records| {
            let reg = records.iter().find_map(|record| match record {
                Record::Start(start) if start.id == 8 => Some(start.reg),
                _ => None,
            })?;
            let at = records
                .iter()
                .position(|record| matches!(record, Record::Start(start) if start.reg == reg))?;
            records[at..].iter().find_map(|record| match record {
                Record::Beat(beat) => Some((beat.foreign, reg)),
                _ => None,
            })
        });
        go.send(()).unwrap();
        raised.recv_timeout(WATCHDOG).unwrap();
        go.send(()).unwrap();
        (before, reg)
    });
    recording.finish().unwrap();
    let bytes = out.bytes();
    let records = records(&bytes);
    // 閉じるときの`Beat`は、3回の`raise`より後に`foreign`を読む
    let after = last_beat(&bytes).foreign;
    assert!(records.iter().any(
        |record| matches!(record, Record::Start(start) if start.reg == reg && start.state == 1)
    ));
    let taken: Vec<_> = records
        .iter()
        .filter(|record| match record {
            Record::Sample(sample) => sample.reg == reg,
            Record::Same(same) => same.reg == reg,
            _ => false,
        })
        .collect();
    assert!(taken.is_empty(), "{taken:?}");
    // `cargo test`では同じプロセスのほかのテストが送ったSIGPROFも足されるので、等しいとは限らない
    assert!(after >= before + 3, "foreign went from {before} to {after}");
}

/// 別のプロセスで動く補助が見る変数。
const HELPER: &str = "EML_PROF_FOREIGN_HANDLER";

#[test]
fn a_sigprof_handler_of_another_owner_is_refused() {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["signal::a_foreign_handler_is_kept", "--exact", "--ignored"])
        .env(HELPER, "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // 補助が本当に動いた
    assert!(stdout.contains("1 passed"), "{stdout}");
}

extern "C" fn foreign_handler(_: libc::c_int) {}

/// 共有のプロセスにほかのハンドラを入れないので、親のテストが自分のプロセスで動かす。
#[test]
#[ignore = "a_sigprof_handler_of_another_owner_is_refused runs it in a process of its own"]
fn a_foreign_handler_is_kept() {
    if std::env::var_os(HELPER).is_none() {
        return;
    }
    let foreign = foreign_handler as *const () as libc::sighandler_t;
    // SAFETY: `action`は局所変数で、ハンドラは何もしない関数である
    let read = || unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        libc::sigaction(libc::SIGPROF, std::ptr::null(), &mut action);
        action.sa_sigaction
    };
    // SAFETY: 同上
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = foreign;
        libc::sigemptyset(&mut action.sa_mask);
        assert_eq!(
            libc::sigaction(libc::SIGPROF, &action, std::ptr::null_mut()),
            0
        );
    }
    let refused = Recording::start(Box::new(Out::default()), MAX_HZ, &STATES);
    assert!(matches!(refused, Err(Refused::Owned)));
    assert_eq!(read(), foreign);
}
