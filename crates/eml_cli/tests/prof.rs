//! `eml run --prof`の記録を、ライブラリを通して確かめる (docs/spec/profile.mdの「読み込みの記録」、「コマンド」)。
//! `Load`の記録の中身はどのビルドにもあるので、その形のテストは両方のビルドで流れる。記録するテストは
//! プロファイル用のビルドにだけある。
use eml_cli::prof::Load;
use eml_io::Clock;
use eml_jit::NativeMachine;
use eml_native::SourceKind;
use eml_runtime::RunConfig;
use eml_test_support::{capture, link, lir};

/// 小さいプログラム。中身を変えて読むテストは、中身のバイトの数の2倍ほど読み戻すので、小さく保つ。
const HELLO: &str = "\
main : Unit -> <IO> Unit
main () = println \"hello\"
";

/// `text`を出どころの表を求めて読み込んだマシン。
fn loaded(text: &str) -> NativeMachine {
    let program = lir(text);
    let config = RunConfig::new(Clock::virtual_time()).with_origins(true);
    let mut machine = NativeMachine::new(&config, capture().into_ref());
    machine
        .load(&program, &link(&program))
        .unwrap_or_else(|error| panic!("{error}"));
    machine
}

/// 読み戻した中身の表をすべて読む。どこを読んでもpanicしない。
fn read_everything(load: &Load) {
    for function in load.origins.functions() {
        let _ = function.root();
        for (range, point) in function.rows() {
            let _ = function.resolve(range.start);
            let _ = point.callee;
            for frame in point.frames() {
                let _ = (&frame.source.name, frame.at);
            }
        }
    }
    for symbol in &load.symbols {
        if let Some(function) = load.origins.function(&symbol.name) {
            let _ = function.resolve(symbol.size.saturating_sub(1));
        }
    }
}

/// 中身はマシンの記号、速いモードのエントリの行、最後の読み込みの表を持ち、読み戻すと同じになる。
#[test]
fn the_load_round_trips() {
    let machine = loaded(HELLO);
    let load = Load::of(&machine).expect("the machine has an origins table");
    assert_eq!(load.symbols.len(), machine.symbols().len());
    for (symbol, kept) in machine.symbols().iter().zip(&load.symbols) {
        assert_eq!(kept.name, symbol.name);
        assert_eq!(kept.address, symbol.address.addr() as u64);
        assert_eq!(kept.size, symbol.size);
    }
    let entries: Vec<_> = eml_runtime::entries::<eml_runtime::mode::Fast>()
        .map(|entry| (entry.symbol, entry.class))
        .collect();
    let kept: Vec<_> = load
        .entries
        .iter()
        .map(|entry| (entry.symbol.as_str(), entry.class))
        .collect();
    assert_eq!(kept, entries);
    let bytes = load.encode().expect("the payload fits");
    let back = Load::decode(&bytes).expect("the payload decodes");
    assert_eq!(back.symbols, load.symbols);
    assert_eq!(back.entries, load.entries);
    assert_eq!(back.origins.encode(), machine.origins()[0].encode());
    assert_eq!(back.encode(), Some(bytes));
    machine.close();
}

/// ガードの根のソースは、表に載り、バイト列に書いて読み戻しても同じ種類と名前で、再び書くと同じバイト列になる
/// (docs/spec/native.mdの「出どころの表」)。
#[test]
fn a_guard_source_round_trips() {
    let program = guard_program();
    let config = RunConfig::new(Clock::virtual_time()).with_origins(true);
    let mut machine = NativeMachine::new(&config, capture().into_ref());
    machine
        .load(&program, &link(&program))
        .unwrap_or_else(|error| panic!("{error}"));
    let load = Load::of(&machine).expect("the machine has an origins table");
    let kind_of = |load: &Load| {
        let function = load
            .origins
            .function("f:g")
            .expect("the guard function has a table");
        let root = function.root();
        (root.kind.clone(), root.name.to_string())
    };
    assert_eq!(kind_of(&load), (SourceKind::Guard, "main".to_string()));
    let bytes = load.encode().expect("the payload fits");
    let back = Load::decode(&bytes).expect("the payload decodes");
    assert_eq!(kind_of(&back), (SourceKind::Guard, "main".to_string()));
    assert_eq!(back.origins.encode(), load.origins.encode());
    assert_eq!(back.encode(), Some(bytes));
    machine.close();
}

/// `$guardN`の根を持つ、手書きのLIR。
pub(crate) fn guard_program() -> eml_lir::Trusted {
    let program = eml_lir::text::read(
        "\
entry entry$main
fn entry$main() -> unit {
  let r.0: int = call g()
  return ()
}
fn g() -> int {
  scope s0: guard \"main\" @\"a.em\":1:1..2:9
  return 1 @\"a.em\":1:5
}
",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    // SAFETY: 手書きのLIRで、約束はテストが負う
    unsafe { eml_lir::Trusted::new(program) }.unwrap_or_else(|error| panic!("{error}"))
}

/// 中身のどの切れ方も、どの1バイトの最も下のビットだけかすべてのビットを反転した書き換えも、誤りになるか、表が
/// どこでも読める値になる。panicはしない。下のビットの反転は、長さを1だけずらす。
#[test]
fn a_malformed_load_is_refused() {
    let machine = loaded(HELLO);
    let bytes = Load::of(&machine).unwrap().encode().unwrap();
    machine.close();
    for end in 0..bytes.len() {
        assert!(Load::decode(&bytes[..end]).is_err(), "cut at {end}");
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(Load::decode(&longer).is_err());
    let mut changed = bytes.clone();
    for at in 0..bytes.len() {
        for flip in [0x01, 0xff] {
            changed[at] ^= flip;
            if let Ok(load) = Load::decode(&changed) {
                read_everything(&load);
            }
            changed[at] = bytes[at];
        }
    }
}

/// 記録を始められない理由ごとのメッセージ。終了コードは、どれも2である (`eml run --prof`の失敗の終了コードは`tests/cli.rs`が確かめる)。
#[cfg(eml_prof)]
mod refusals {
    use eml_cli::prof::refusal;
    use eml_prof::Refused;

    #[test]
    fn each_refusal_has_its_message() {
        let cases = [
            (
                Refused::Unsupported,
                "`--prof` is not supported on this machine",
            ),
            (
                Refused::Owned,
                "cannot record a profile: SIGPROF already has a handler",
            ),
            (
                Refused::Stack,
                "cannot record a profile: the kernel's signal frame is too large",
            ),
            (
                Refused::Io(std::io::Error::other("no threads left")),
                "cannot record a profile: no threads left",
            ),
        ];
        for (reason, message) in cases {
            let refused = refusal(&reason);
            assert_eq!(refused.message, message);
        }
    }
}

/// 記録を登録ごとに選ぶ。
#[cfg(all(unix, eml_prof))]
mod regs {
    use eml_prof::record::Record;

    /// `Start`がworkerの番号`id`を持つ登録の番号。記録は登録の番号で名指し、`Start`はその登録のどの記録より前に
    /// ある。
    pub(crate) fn regs_of(records: &[Record<'_>], id: u32) -> Vec<u64> {
        records
            .iter()
            .filter_map(|record| match record {
                Record::Start(start) if start.id == id => Some(start.reg),
                _ => None,
            })
            .collect()
    }
}

/// エンジンを通した採取を、`Load`の記録で読む。利用者のCの関数が回る間の採取は、その呼び出し点から外へ、emlの
/// フレームを順に持つ。
#[cfg(all(unix, eml_prof))]
mod engine {
    use std::collections::HashMap;
    use std::io::{self, Write};
    use std::sync::{Arc, Condvar, Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use eml_cli::prof::{Load, record};
    use eml_cli::{Control, Limits};
    use eml_io::Clock;
    use eml_native::Callee;
    use eml_prof::record::{Reader, Record, Sample, Walk};
    use eml_prof::{MAX_HZ, Recording};
    use eml_runtime::RunConfig;
    use eml_sched::run::Phase;
    use eml_test_support::{
        capture, fixture_spin_stop, fixture_spin_wait, link, lir, on_run_thread, options,
    };

    use crate::prof::regs::regs_of;

    /// 見張り。これより長く待てば、テストは落ちる。
    const WATCHDOG: Duration = Duration::from_secs(10);

    /// `fixture_spin`の番号。
    const SPIN: i64 = 900_100;

    /// `main`は`outer`を呼び、`outer`は`middle`を末尾で呼び、`middle`はCの関数を呼ぶ。2つは自分を呼ぶので、
    /// インラインで展開されない。
    const PROGRAM: &str = "\
extern \"C\" symbol \"fixture_spin\" spin_in_c : Int -> <IO> Int

outer : Int -> <IO, Panic> Int
outer n = if n == 0 then middle 1 else outer (n - 1)

middle : Int -> <IO, Panic> Int
middle n = if n == 0 then middle n else spin_in_c 900100 + n

main : Unit -> <IO, Panic> Unit
main () = println (show (outer 3 + 1))
";

    /// 書いたバイトを分け合い、書くたびに待つ側を起こす出力。
    #[derive(Clone, Default)]
    struct Out(Arc<(Mutex<Vec<u8>>, Condvar)>);

    impl Write for Out {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let (buffer, wrote) = &*self.0;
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
                assert!(now < deadline, "no such record within {WATCHDOG:?}");
                bytes = wrote.wait_timeout(bytes, deadline - now).unwrap().0;
            }
        }
    }

    fn records(bytes: &[u8]) -> Vec<Record<'_>> {
        Reader::new(bytes).map_or_else(|_| Vec::new(), |reader| reader.collect())
    }

    /// 落ちるときにもCの関数を止め、runを終わらせる。
    struct Stop;

    impl Drop for Stop {
        fn drop(&mut self) {
            fixture_spin_stop(SPIN);
        }
    }

    #[test]
    fn a_sample_resolves_through_the_origins() {
        let program = lir(PROGRAM);
        let linked = link(&program);
        let out = Out::default();
        let recording = Recording::start(Box::new(out.clone()), MAX_HZ, &Phase::NAMES)
            .expect("the recording starts");
        let control = Arc::new(Control::new(Limits {
            workers: 1,
            ..Limits::default()
        }));
        let config = RunConfig::new(Clock::virtual_time())
            .with_control(control)
            .with_origins(true)
            .with_prof(recording.sampler());
        let host = capture();
        let sample = std::thread::scope(|scope| {
            let run = scope.spawn(|| {
                on_run_thread(|| {
                    record(
                        &program,
                        &linked,
                        &config,
                        host.into_ref(),
                        options(),
                        &recording,
                    )
                })
            });
            let stop = Stop;
            assert!(fixture_spin_wait(SPIN), "the C function did not start");
            // Cの関数が回り出した後の吸い出しの刻みより後の採取は、Cの関数の中で取ったものである
            let beats = |records: &[Record<'_>]| -> Vec<u64> {
                records
                    .iter()
                    .filter_map(|record| match record {
                        Record::Beat(beat) => Some(beat.tick),
                        _ => None,
                    })
                    .collect()
            };
            let seen = out.until(|records| Some(beats(records).len()));
            let after = out.until(|records| beats(records).get(seen).copied());
            // 回るCの関数のスタックは変わらないので、そこでの採取はたいてい`Same`になる。`Same`は同じ登録の直前の
            // `Sample`を繰り返すので、それで読む
            let sample = out.until(|records| {
                let regs = regs_of(records, 0);
                let mut last: HashMap<u64, &Sample> = HashMap::new();
                records.iter().find_map(|record| match record {
                    Record::Sample(sample) if regs.contains(&sample.reg) => {
                        last.insert(sample.reg, sample);
                        (sample.tick > after).then(|| sample.clone())
                    }
                    Record::Same(same) if regs.contains(&same.reg) && same.tick > after => {
                        last.get(&same.reg).map(|&sample| sample.clone())
                    }
                    _ => None,
                })
            });
            drop(stop);
            let (result, loaded) = run.join().unwrap();
            result.expect("the run finishes");
            loaded.expect("the Load record is written");
            sample
        });
        recording.finish().expect("the recording finishes");
        let bytes = out.0.0.lock().unwrap().clone();
        let payload = records(&bytes)
            .into_iter()
            .find_map(|record| match record {
                Record::Load(payload) => Some(payload.to_vec()),
                _ => None,
            })
            .expect("the profile has a Load record");
        let load = Load::decode(&payload).expect("the Load record decodes");
        assert_eq!(sample.walk, Walk::Top, "{sample:?}");
        let (callee, frames) = resolve(&load, &sample);
        assert_eq!(callee, Some(Callee::C("Main.spin_in_c")), "{frames:?}");
        // `outer`は`middle`を末尾で呼んだので、その枠はもうない。`entry$main`は`main`を呼ぶ生成した関数である
        assert_eq!(frames, ["middle", "main", "entry$main"]);
    }

    /// 採取の戻り番地のうち読み込みのコードにあるものを、出どころの表で引く。最も内側の点の入る先と、内側から並べた
    /// ソースの名前を返す。出どころのない記号 (thunkなど) と点のないオフセットは飛ばす。
    fn resolve<'a>(load: &'a Load, sample: &Sample) -> (Option<Callee<'a>>, Vec<String>) {
        let mut callee = None;
        let mut frames = Vec::new();
        for slot in &sample.slots {
            let Some(symbol) = load.symbols.iter().find(|symbol| {
                symbol.address < slot.addr && slot.addr <= symbol.address + u64::from(symbol.size)
            }) else {
                continue;
            };
            let Some(function) = load.origins.function(&symbol.name) else {
                continue;
            };
            let offset = u32::try_from(slot.addr - 1 - symbol.address).unwrap();
            let Some(point) = function.resolve(offset) else {
                continue;
            };
            if frames.is_empty() {
                callee = point.callee;
            }
            frames.extend(point.frames().map(|frame| frame.source.name.to_string()));
        }
        (callee, frames)
    }
}

/// プロセスの最初のスレッドがメインのworkerを持つrun。`eml run`ではどのビルドでもどのbackendでもそうである。Linuxでは、
/// 最初のスレッドのスタックの下端は`/proc/self/maps`の`[stack]`の行で決まる (docs/spec/profile.mdの「登録の表」)。
#[cfg(unix)]
#[cfg(eml_prof)]
mod first_thread {
    use std::path::Path;
    use std::process::{Child, Command, Stdio};

    use eml_prof::record::Record;

    use crate::cli::HangGuard;
    use crate::cli::recording::wait_for;
    use crate::common::temp_project;
    use crate::prof::regs::regs_of;

    /// workerが1つのrunでは、メインのworkerの番号は1である。
    const MAIN_WORKER: u32 = 1;

    /// 標準入力が閉じるまで読む。
    const READ_STDIN: &str = "\
import std.Stdin

main : Unit -> <IO, Panic> Unit
main () =
  let (_, h) = Stdin.read_all (Stdin.open ())
  Stdin.close h
";

    /// `dir`の`main.em`のrunを記録する。メインのworkerは最初のスレッドで動く。
    fn start(dir: &Path) -> Child {
        Command::new(env!("CARGO_BIN_EXE_eml"))
            .args(["run", "--workers", "1", "--prof", "p.prof", "main.em"])
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    /// 記録を待ってから標準入力を閉じ、プログラムが0で終わることを確かめる。
    fn run_until(text: &str, name: &str, found: impl Fn(&[Record<'_>]) -> bool) {
        let dir = temp_project(name, &[("main.em", text)]);
        let mut child = start(&dir);
        let guard = HangGuard::new(&child);
        wait_for(&dir.join("p.prof"), &guard, found);
        drop(child.stdin.take());
        let status = guard.wait(&mut child);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(status.code(), Some(0), "{status}");
    }

    /// 最初のスレッドのメインのworkerも登録され、`Park`で待つ間の状態が書かれる。
    #[test]
    fn the_first_thread_is_registered() {
        run_until(READ_STDIN, "prof-first-thread", |records| {
            // 最初に見たときに待っていたworkerでは、`Start`が状態を持つ
            let regs = regs_of(records, MAIN_WORKER);
            records.iter().any(|record| {
                matches!(record, Record::Start(start) if start.id == MAIN_WORKER && start.state != eml_prof::RUN)
                    || matches!(record, Record::State(state) if regs.contains(&state.reg))
            })
        });
    }

    /// メインのworkerの固定したタスクが、1回ごとに約10万のフレームの深さまで下りて戻ることを、標準入力が閉じるまで
    /// 繰り返す。
    #[cfg(target_os = "linux")]
    const DEEP: &str = "\
import std.Async (Async)
import std.Async
import std.Atomic
import std.Stdin

deep : Int -> <Panic> Int
deep n = if n == 0 then 0 else 1 + deep (n - 1)

descend : Atomic.Counter -> <IO, Panic, Async> Int
descend stop =
  let d = deep 100000
  if Atomic.load stop == 0 then descend stop else d

main : Unit -> <IO, Panic, Async> Unit
main () =
  let stop = Atomic.new 0
  let t = Async.start_on_main (fn () -> descend stop)
  let (_, h) = Stdin.read_all (Stdin.open ())
  Stdin.close h
  Atomic.store 1 stop
  println (show (Async.await t))
";

    /// 登録のときの最初のスレッドのスタックは浅い。下りた先の採取は、登録のときに読んだ下端より下で取られる。
    /// 採取の外れがあると、samplerのスレッドが次の刻みで`[stack]`の行を読み直して下端を下げるので、その後の採取は
    /// 深いところまでたどる。
    #[cfg(target_os = "linux")]
    #[test]
    fn the_first_thread_is_sampled_below_its_first_lower_end() {
        run_until(DEEP, "prof-first-thread-deep", |records| {
            let regs = regs_of(records, MAIN_WORKER);
            records.iter().any(|record| {
                matches!(record, Record::Sample(sample) if regs.contains(&sample.reg) && sample.walked > 50_000)
            })
        });
    }
}

/// 呼び出しが止まっている間もsamplerに1000回/秒でシグナルを送られるrunが、記録なしのrunと同じ出力と終了コードで
/// 終わる。ブロックする呼び出しは`SA_RESTART`のおかげでカーネルが再開するので、runは違いを見ない
/// (docs/spec/profile.mdの「割り込まれる呼び出し」)。
#[cfg(all(unix, eml_prof))]
mod blocked {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::path::Path;
    use std::process::{ChildStdout, Command, Stdio};

    use eml_prof::record::Record;

    use crate::cli::HangGuard;
    use crate::cli::recording::wait_for;
    use crate::common::temp_project;
    use crate::prof::regs::regs_of;

    /// 待つ記録の数。
    const WANTED: usize = 20;

    /// 待つ記録の刻みが、待ち始めの時点の最後の記録の刻みより少なくとも進んでいる幅。1刻みは1 msなので、
    /// 呼び出しに入るまでの採取 (子の起動など、数msで終わる) は数えない。
    const MARGIN: u64 = 20;

    /// 先に1行を出してから、標準入力の1行を読み、続けて残りを閉じるまで読む。2つの読みはそれぞれ別の行で止まる
    /// (1行の読みは`Reader::fill_buf`、残りの読みは`StopOnInterrupt`の下の`read_to_end`)。
    const READ_STDIN: &str = "\
import std.Stdin
import std.String

main : Unit -> <IO, Panic> Unit
main () =
  println \"ready\"
  let (line, h) = Stdin.read_line (Stdin.open ())
  match line with
    | Some text -> println (\"got \" ++ text)
    | None -> println \"eof\"
  let (rest, h) = Stdin.read_all h
  Stdin.close h
  println (\"rest \" ++ show (String.byte_length rest))
";

    /// 先に1行を出してから、標準入力が閉じるまで待つ子を回収する。子は標準入力を受け継ぐ。同期の`Proc`の待ちで
    /// ある。`std.Exec`の待ちはdriverを通り、workerの中では止まらない。
    const WAIT_CHILD: &str = "\
import std.Proc

main : Unit -> <IO, Panic> Unit
main () =
  println \"ready\"
  println (show (Proc.run `cat`))
";

    /// 標準出力、標準エラーと終了コード。
    type Outcome = (String, String, Option<i32>);

    /// 手順の1段。`line`を標準出力から読んだ後、プログラムは止まっている。`hold`にその間を渡し、返った後で
    /// `send`を標準入力へ書く。
    struct Step {
        line: &'static str,
        send: &'static [u8],
    }

    /// `steps`に沿って動かし、最後に標準入力を閉じて終わらせたrunの結果。`prof`が`Some`なら、そのファイルへ
    /// 1000 Hzで記録する。`hold`は各段で、プログラムが止まっているときに呼ぶ。
    fn run(
        dir: &Path,
        prof: Option<&str>,
        steps: &[Step],
        mut hold: impl FnMut(&HangGuard),
    ) -> Outcome {
        let mut command = Command::new(env!("CARGO_BIN_EXE_eml"));
        command.args(["run", "--workers", "1"]);
        if let Some(file) = prof {
            command.args(["--prof", file, "--prof-hz", "1000"]);
        }
        let mut child = command
            .arg("main.em")
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout: BufReader<ChildStdout> = BufReader::new(child.stdout.take().unwrap());
        let guard = HangGuard::new(&child);
        let mut stdin = child.stdin.take().unwrap();
        let mut seen = String::new();
        for step in steps {
            let mut line = String::new();
            stdout.read_line(&mut line).unwrap();
            assert_eq!(line, step.line);
            seen.push_str(&line);
            hold(&guard);
            stdin.write_all(step.send).unwrap();
        }
        drop(stdin);
        stdout.read_to_string(&mut seen).unwrap();
        let mut errors = String::new();
        child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut errors)
            .unwrap();
        let status = guard.wait(&mut child);
        (seen, errors, status.code())
    }

    /// ファイルの最後の記録の刻み。
    fn last_tick(file: &Path) -> u64 {
        let Ok(bytes) = std::fs::read(file) else {
            return 0;
        };
        let Ok(reader) = eml_prof::record::Reader::new(&bytes) else {
            return 0;
        };
        reader.filter_map(|record| tick(&record)).max().unwrap_or(0)
    }

    /// 待ち始めの最後の記録の刻みより`MARGIN`以上後の刻みで、worker 0の`Sample`か`Same`が`WANTED`個になるまで
    /// 待つ。止まった呼び出しの採取は互いに等しいはずで、そのときは`Same`になるが、どちらでも数える。示せるのは
    /// 「呼び出しの中で、記録が`MARGIN`刻み以上進んだ」ことまでで、それらの採取が1つ残らず呼び出しの中で取られた
    /// ことは示さない。呼び出しの前の処理 (子の起動) は数msで終わるので、`MARGIN`の先は止まった間のものである。
    /// 吸い出しは100刻みごとなので、1度の待ちは、最初の吸い出し (約0.1秒) までかかる。
    fn wait_while_blocked(file: &Path, guard: &HangGuard) {
        let from = last_tick(file) + MARGIN;
        wait_for(file, guard, |records| {
            let regs = regs_of(records, 0);
            records
                .iter()
                .filter(|record| {
                    matches!(record, Record::Sample(s) if regs.contains(&s.reg) && s.tick >= from)
                        || matches!(record, Record::Same(s) if regs.contains(&s.reg) && s.tick >= from)
                })
                .count()
                >= WANTED
        });
    }

    fn tick(record: &Record<'_>) -> Option<u64> {
        match record {
            Record::Start(start) => Some(start.tick),
            Record::Sample(sample) => Some(sample.tick),
            Record::Same(same) => Some(same.tick),
            Record::State(state) => Some(state.tick),
            Record::End(end) => Some(end.tick),
            Record::Beat(beat) => Some(beat.tick),
            Record::Header(_) | Record::Load(_) => None,
        }
    }

    /// 記録するrunと記録しないrunを同じ手順で動かし、結果が同じで0で終わることを確かめる。
    fn same_as_unprofiled(text: &str, name: &str, steps: &[Step]) {
        let dir = temp_project(name, &[("main.em", text)]);
        let file = dir.join("p.prof");
        let plain = run(&dir, None, steps, |_| {});
        let profiled = run(&dir, Some("p.prof"), steps, |guard| {
            wait_while_blocked(&file, guard)
        });
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(plain.2, Some(0), "{plain:?}");
        assert_eq!(profiled, plain);
    }

    /// 標準入力のパイプの`read`で止まっている間の採取。1行の読み (`Reader::fill_buf`) と、残りを閉じるまで読む読み
    /// (`StopOnInterrupt`の下の`read_to_end`) の2回止める。
    #[test]
    fn a_read_blocked_on_a_pipe_survives_the_sampler() {
        let steps = [
            Step {
                line: "ready\n",
                send: b"hello\n",
            },
            Step {
                line: "got hello\n",
                send: b"",
            },
        ];
        same_as_unprofiled(READ_STDIN, "prof-blocked-read", &steps);
    }

    /// 子の`wait`で止まっている間の採取 (`Child::reap`)。子は標準入力が閉じるまで読む。
    #[test]
    fn a_wait_for_a_child_survives_the_sampler() {
        let steps = [Step {
            line: "ready\n",
            send: b"",
        }];
        same_as_unprofiled(WAIT_CHILD, "prof-blocked-wait", &steps);
    }
}

/// `eml prof report`を、組み立てた記録の列で確かめる (docs/spec/profile.mdの「数え方」、「道具の表示」)。番地は、
/// 出どころの表を求めて読み込んだプログラムの記号の番地に、`rows()`の行のオフセットを足して作る。道具はどのビルドにも
/// あるので、ここのテストも両方のビルドで流れる。
mod report;

/// `eml prof folded`を、組み立てた記録の列で確かめる (docs/spec/profile.mdの「道具の表示」)。
mod folded;

/// `eml prof export`を、組み立てた記録の列で確かめる (docs/spec/profile.mdの「道具の表示」)。
mod export;
