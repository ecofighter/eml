//! エンジンを通した採取。どのテストも自分の記録を始め、止まらないrunを走らせ、出力に記録が現れるのを待ってから割り込む。
//! 待つのは記録で、時間は見張りにだけ使う (docs/spec/native.mdの「プロファイルの登録」)。
use std::io::{self, Write};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eml_cabi::Linked;
use eml_io::Clock;
use eml_prof::record::{Reader, Record, Walk};
use eml_prof::{MAX_HZ, Recording};
use eml_runtime::RunConfig;
use eml_sched::run::Phase;
use eml_sched::{Control, Limits};
use eml_test_support::{capture, on_run_thread, options};

/// 見張り。これより長く待てば、テストは落ちる。
const WATCHDOG: Duration = Duration::from_secs(10);

/// 止まらない関数。
const SPIN: &str = "\
spin : Int -> <Panic> Int
spin n = spin (n + 1)
";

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

/// 読めた記録のすべて。`Header`がまだなければ空である。
fn records(bytes: &[u8]) -> Vec<Record<'_>> {
    Reader::new(bytes).map_or_else(|_| Vec::new(), |reader| reader.collect())
}

/// 落ちるときにrunに割り込む。待つ側が見張りで落ちても、回るrunが止まる。
struct Interrupt(Arc<Control>);

impl Drop for Interrupt {
    fn drop(&mut self) {
        self.0.interrupt();
    }
}

/// `SPIN`を後ろに足した`main`を、`workers`個のworkerで走らせる。`registered`が真なら、runの設定にこのテストの記録を入れる。
/// runが標準エラーに`announced`行を書くまで待ってから、出力の記録に`until`が`Some`を返すまで待つ。返せばrunに割り込み、
/// その値と、記録を閉じた後の出力を返す。
fn spinning<T>(
    main: &str,
    workers: usize,
    registered: bool,
    announced: usize,
    until: impl FnMut(&[Record<'_>]) -> Option<T>,
) -> (T, Vec<u8>) {
    let program = eml_test_support::lir(format!("{main}{SPIN}").as_str());
    let out = Out::default();
    let recording = Recording::start(Box::new(out.clone()), MAX_HZ, &Phase::NAMES)
        .expect("the recording starts");
    let control = Arc::new(Control::new(Limits {
        workers,
        ..Limits::default()
    }));
    let mut config = RunConfig::new(Clock::virtual_time()).with_control(Arc::clone(&control));
    if registered {
        config = config.with_prof(recording.sampler());
    }
    let host = capture();
    let errors = host.errors();
    let found = std::thread::scope(|scope| {
        let run = scope.spawn(|| {
            on_run_thread(|| {
                eml_jit::execute(
                    &program,
                    &Linked::default(),
                    &config,
                    host.into_ref(),
                    options(),
                )
            })
        });
        let stop = Interrupt(control);
        let deadline = Instant::now() + WATCHDOG;
        while errors.contents().lines().count() < announced {
            assert!(
                Instant::now() < deadline,
                "the run did not start within {WATCHDOG:?}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        let found = out.until(until);
        drop(stop);
        let error = run.join().unwrap().unwrap_err();
        assert!(error.interrupted(), "{error:?}");
        found
    });
    recording.finish().expect("the recording finishes");
    (found, out.bytes())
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

/// workerの`id`の採取 (`Sample`か`Same`) の刻み。
fn ticks_of(records: &[Record<'_>], id: u32) -> Vec<u64> {
    let regs = regs_of(records, id);
    records
        .iter()
        .filter_map(|record| match record {
            Record::Sample(sample) if regs.contains(&sample.reg) => Some(sample.tick),
            Record::Same(same) if regs.contains(&same.reg) => Some(same.tick),
            _ => None,
        })
        .collect()
}

/// workerの`id`が状態`state`にあると書かれた最初の刻み。最初に見たときにその状態だったworkerでは、`Start`が状態を
/// 持つ。
fn state_of(records: &[Record<'_>], id: u32, state: Phase) -> Option<u64> {
    let regs = regs_of(records, id);
    records.iter().find_map(|record| match record {
        Record::Start(start) if start.id == id && start.state == state as u8 => Some(start.tick),
        Record::State(noted) if regs.contains(&noted.reg) && noted.state == state as u8 => {
            Some(noted.tick)
        }
        _ => None,
    })
}

/// 2つのworkerが同じ関数で回る。どちらも採取され、鎖は登録した関数の枠に着く。
#[test]
fn two_workers_each_yield_a_sample() {
    let main = "\
import std.Par
main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> spin 0) (fn () -> spin 0)
  println (show (a + b))
";
    spinning(main, 2, true, 0, |records| {
        let topped = |id| {
            let regs = regs_of(records, id);
            records.iter().any(|record| {
                matches!(record, Record::Sample(sample) if regs.contains(&sample.reg) && sample.walk == Walk::Top)
            })
        };
        (topped(0) && topped(1)).then_some(())
    });
}

/// 仕事のないworkerには`Idle`の`State`が書かれ、その後はほかのworkerが回る間も採取されない。workerのphaseは`Run`で
/// 始まるので、それより前の採取はあってよい。
#[test]
fn an_idle_worker_gets_a_state_and_no_later_sample() {
    let main = "\
main : Unit -> <IO, Panic> Unit
main () = println (show (spin 0))
";
    let ((idle, later), _) = spinning(main, 2, true, 0, |records| {
        let idle = state_of(records, 1, Phase::Idle)?;
        // 回るworkerがその後に20回採取されるまで、空きのworkerを見る
        let spun = ticks_of(records, 0).into_iter().filter(|&tick| tick > idle);
        (spun.count() >= 20).then(|| {
            let later: Vec<u64> = ticks_of(records, 1)
                .into_iter()
                .filter(|&tick| tick > idle)
                .collect();
            (idle, later)
        })
    });
    assert!(
        later.is_empty(),
        "worker 1 went idle at tick {idle} and was sampled at {later:?}"
    );
}

/// 分かれた席のメインのworkerも登録され、`Park`で待つ間は`Park`の`State`が書かれる。
#[test]
fn the_main_worker_is_registered() {
    let main = "\
main : Unit -> <IO, Panic> Unit
main () = println (show (spin 0))
";
    // workerが1つのrunでは、メインのworkerの番号は1である
    spinning(main, 1, true, 0, |records| {
        state_of(records, 1, Phase::Park)
    });
}

/// 記録はあっても、runの設定になければ、どのworkerも登録しない。出力には採取も状態もない。
#[test]
fn a_run_without_a_sampler_writes_nothing() {
    let main = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.spawn (fn () -> println (show (announce ())))
  println (show (announce ()))
announce : Unit -> <IO, Panic> Int
announce () =
  eprintln \"spinning\"
  spin 0
";
    // `Async`のタスクはworker 1に置くので、2行が書かれたなら、どちらのworkerもコードを動かしていて、登録する所を
    // 過ぎている。その後にsamplerのスレッドが2回吸い出す間、runは回り続ける
    let mut first = None;
    let ((), bytes) = spinning(main, 2, false, 2, |records| {
        let beats = records
            .iter()
            .filter(|record| matches!(record, Record::Beat(_)))
            .count();
        let first = *first.get_or_insert(beats);
        (beats >= first + 2).then_some(())
    });
    let written: Vec<_> = records(&bytes)
        .into_iter()
        .filter(|record| {
            matches!(
                record,
                Record::Start(_)
                    | Record::State(_)
                    | Record::Sample(_)
                    | Record::Same(_)
                    | Record::End(_)
            )
        })
        .collect();
    assert!(written.is_empty(), "{written:?}");
}
