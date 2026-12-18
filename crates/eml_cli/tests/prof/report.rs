use std::ops::Range;
use std::sync::OnceLock;

use eml_cli::prof::{
    Accounting, Attribution, Attributor, By, Load, Options, Place, Recorded, account, read, report,
};
use eml_io::Clock;
use eml_jit::NativeMachine;
use eml_native::{Callee, Point, Role};
use eml_prof::record::{
    Beat, End, Header, Image, MAGIC, Record, Same, Sample, Slot, Start, State, Stop, VERSION, Walk,
};
use eml_runtime::RunConfig;
use eml_test_support::{capture, link};

use super::loaded;

pub(super) const RUN: u8 = 0;
pub(super) const IDLE: u8 = 1;

/// 記号の番地を読むためのプログラム。`fib`と`halve`は自分を呼ぶのでインラインで展開されず、`main`は`entry$main`の
/// 中に展開される。`List.length`と`List.map`は標準ライブラリの関数で、Cの関数とランタイムのエントリの呼び出しもある。
const PROGRAM: &str = "\
import std.List

extern \"C\" symbol \"fixture_spin\" spin_in_c : Int -> <IO> Int

fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

halve : Int -> <Panic> Int
halve n = if n == 0 then 0 else halve (n - 1) + 100 / n

main : Unit -> <IO, Panic> Unit
main () = println (show (List.length (List.map (fn x -> fib x) [20, 21]) + fib 20 + halve 3 + spin_in_c 0) ++ \"x\")
";

/// 2つ目の読み込みのプログラム。
const OTHER: &str = "\
fact : Int -> <Panic> Int
fact n = if n == 0 then 1 else n * fact (n - 1)

main : Unit -> <IO, Panic> Unit
main () = println (show (fact 10))
";

/// 写像の一覧にある、ランタイムのコードの番地。
pub(super) const RUNTIME: u64 = 0x1500;
/// ランタイムの、登録した関数の側の戻り番地。
pub(super) const ROOT: u64 = 0x1900;
/// どの記号にも写像にもない番地。
pub(super) const NOWHERE: u64 = 0x9000;

/// 2つのプログラムの読み込み。マシンは2つとも生かしたまま表を取るので、番地は重ならない。
fn loads() -> &'static (Load, Load) {
    static LOADS: OnceLock<(Load, Load)> = OnceLock::new();
    LOADS.get_or_init(|| {
        let first = loaded(PROGRAM);
        let second = loaded(OTHER);
        let loads = (
            Load::of(&first).expect("the machine has an origins table"),
            Load::of(&second).expect("the machine has an origins table"),
        );
        first.close();
        second.close();
        loads
    })
}

pub(super) fn program() -> &'static Load {
    &loads().0
}

/// 根のソースの名前が`root`の関数のうち、`pick`が選ぶ最初の行と、その関数の記号の番地。
fn row(load: &Load, root: &str, pick: impl Fn(&Point<'_>) -> bool) -> (u64, Range<u32>) {
    for symbol in &load.symbols {
        let Some(function) = load.origins.function(&symbol.name) else {
            continue;
        };
        if &*function.root().name != root {
            continue;
        }
        if let Some((range, _)) = function.rows().find(|(_, point)| pick(point)) {
            return (symbol.address, range);
        }
    }
    panic!("no such row in {root}");
}

/// 行の中の命令の番地。
pub(super) fn at(root: &str, pick: impl Fn(&Point<'_>) -> bool) -> u64 {
    let (address, range) = row(program(), root, pick);
    address + u64::from(range.start)
}

/// 行の呼び出し命令の戻り番地。1つ前のバイトが行の中にある。
pub(super) fn ret(root: &str, pick: impl Fn(&Point<'_>) -> bool) -> u64 {
    let (address, range) = row(program(), root, pick);
    address + u64::from(range.end)
}

pub(super) fn innermost_is(point: &Point<'_>, name: &str) -> bool {
    point
        .frames()
        .next()
        .is_some_and(|frame| &*frame.source.name == name)
}

/// `fib`の中の計算の命令。
pub(super) fn in_fib() -> u64 {
    at("fib", |point| point.role == Role::Code)
}

/// `fib`が自分を呼んだ戻り番地。
pub(super) fn fib_calls_fib() -> u64 {
    ret("fib", |point| {
        point.role == Role::Call && point.callee.is_none()
    })
}

/// `entry$main`に展開された`main`が`fib`か`halve`を呼んだ戻り番地。
pub(super) fn main_calls() -> u64 {
    ret("entry$main", |point| {
        point.role == Role::Call && point.callee.is_none() && innermost_is(point, "main")
    })
}

/// `entry$main`に展開された`main`がランタイムのエントリ`symbol`を呼んだ戻り番地。
pub(super) fn main_enters(symbol: &str) -> u64 {
    ret("entry$main", |point| {
        point.callee == Some(Callee::Entry(symbol))
    })
}

/// 出どころのない補助の関数の中の番地。
pub(super) fn glue(prefix: &str) -> u64 {
    let symbol = program()
        .symbols
        .iter()
        .find(|symbol| symbol.name.starts_with(prefix))
        .unwrap_or_else(|| panic!("no symbol {prefix}"));
    assert!(program().origins.function(&symbol.name).is_none());
    symbol.address + 1
}

/// `fib`の最初の命令。前置きなので点がない。
fn fib_prologue() -> u64 {
    let symbol = program()
        .symbols
        .iter()
        .find(|symbol| {
            program()
                .origins
                .function(&symbol.name)
                .is_some_and(|function| &*function.root().name == "fib")
        })
        .unwrap();
    let function = program().origins.function(&symbol.name).unwrap();
    assert!(function.resolve(0).is_none(), "the prologue has a point");
    symbol.address
}

/// 根に着いた採取。
pub(super) fn sample(tick: u64, reg: u64, pc: u64, returns: &[u64]) -> Sample {
    Sample {
        tick,
        reg,
        lost: 0,
        walk: Walk::Top,
        pc,
        walked: returns.len() as u32,
        aux: [None, None],
        leaf: returns.len() as u32,
        slots: returns
            .iter()
            .map(|&addr| Slot { addr, count: 1 })
            .collect(),
    }
}

/// `fib`の中の、根に着いた採取。
pub(super) fn fib_sample(tick: u64, reg: u64) -> Sample {
    sample(tick, reg, in_fib(), &[fib_calls_fib(), main_calls(), ROOT])
}

/// 組み立てるプロファイル。
pub(super) struct Stream(pub(super) Vec<u8>);

impl Stream {
    /// Linuxのように写像の一覧を持つファイル。ランタイムの番地`RUNTIME`と`ROOT`は一覧にある。
    pub(super) fn new() -> Stream {
        Stream::with_images(Some(vec![Image {
            start: 0x1000,
            end: 0x2000,
            offset: 0,
            path: "/bin/eml",
        }]))
    }

    pub(super) fn with_images(images: Option<Vec<Image<'static>>>) -> Stream {
        let mut stream = Stream(MAGIC.to_vec());
        stream.push(Record::Header(Header {
            version: VERSION,
            arch: "x86_64",
            os: "linux",
            hz: 1000,
            origin: 0,
            width: 8,
            states: vec!["run", "idle", "join", "park"],
            images,
        }));
        stream
    }

    pub(super) fn push(&mut self, record: Record<'_>) -> &mut Stream {
        record.encode(&mut self.0).unwrap();
        self
    }

    pub(super) fn load(&mut self, load: &Load) -> &mut Stream {
        let payload = load.encode().unwrap();
        self.push(Record::Load(&payload))
    }

    pub(super) fn start(&mut self, tick: u64, reg: u64, id: u32, state: u8) -> &mut Stream {
        self.push(Record::Start(Start {
            tick,
            reg,
            id,
            state,
        }))
    }

    pub(super) fn sample(&mut self, sample: Sample) -> &mut Stream {
        self.push(Record::Sample(sample))
    }

    pub(super) fn same(&mut self, tick: u64, reg: u64) -> &mut Stream {
        self.push(Record::Same(Same { tick, reg }))
    }

    pub(super) fn state(&mut self, tick: u64, reg: u64, state: u8) -> &mut Stream {
        self.push(Record::State(State { tick, reg, state }))
    }

    pub(super) fn end(&mut self, tick: u64, reg: u64) -> &mut Stream {
        self.push(Record::End(End { tick, reg }))
    }

    pub(super) fn beat(&mut self, tick: u64) -> &mut Stream {
        self.push(Record::Beat(Beat {
            tick,
            time: tick * 1_000_000,
            foreign: 0,
            unregistered: 0,
        }))
    }

    pub(super) fn read(&self) -> Recorded {
        read(&self.0).unwrap_or_else(|error| panic!("{error}"))
    }

    pub(super) fn account(&self) -> Accounting {
        account(&self.read())
    }

    /// 採取ごとの、スタックに付けた刻み。
    pub(super) fn weights(&self) -> Vec<u64> {
        self.account()
            .samples
            .iter()
            .map(|weighed| weighed.ticks)
            .collect()
    }

    pub(super) fn report(&self, options: Options) -> String {
        report(&self.read(), &options)
    }
}

/// 読み込みだけを持つプロファイル。
pub(super) fn stream() -> Stream {
    let mut stream = Stream::new();
    stream.load(program());
    stream
}

/// 1つの採取の戻した先を読める形にする。葉、フレームの関数の名前、自分の時間の種類である。
fn attributed(sample: &Sample) -> String {
    attributed_in(&stream(), sample)
}

fn attributed_in(stream: &Stream, sample: &Sample) -> String {
    let recorded = stream.read();
    let mut attributor = Attributor::new(&recorded);
    let attribution = attributor.attribute(sample);
    describe(&attributor, &attribution)
}

fn describe(attributor: &Attributor<'_>, attribution: &Attribution) -> String {
    let restored = if attribution.restored {
        " (restored)"
    } else {
        ""
    };
    match &attribution.place {
        Place::Broken => "[broken]".to_string(),
        Place::Untrusted => "[untrusted]".to_string(),
        Place::Worker => format!("[worker]{restored}"),
        Place::Stack {
            frames,
            leaf,
            category,
        } => {
            let mut names: Vec<String> = leaf.iter().map(|leaf| leaf.label()).collect();
            let mut last = None;
            for frame in frames {
                // 自己再帰の繰り返しは1つに数える
                if last != Some(frame.function) {
                    names.push(attributor.rows.function(frame.function).name.clone());
                }
                last = Some(frame.function);
            }
            format!("{} <{}>{restored}", names.join(" < "), category.name())
        }
    }
}

#[test]
fn a_sample_weighs_the_ticks_since_the_previous_record() {
    let mut stream = stream();
    stream.start(7, 0, 0, RUN).sample(fib_sample(8, 0));
    assert_eq!(stream.weights(), [1]);
}

/// 調速器がworkerを休ませた刻みは、次の採取までの間に入る。
#[test]
fn rested_ticks_are_in_the_gap() {
    let mut stream = stream();
    stream
        .start(0, 0, 0, RUN)
        .sample(fib_sample(1, 0))
        .sample(sample(6, 0, in_fib(), &[main_calls(), ROOT]));
    assert_eq!(stream.weights(), [1, 5]);
}

/// samplerのスレッドが遅れて飛ばした刻みも、次の採取までの間に入る。`Same`も同じ重みを持つ。
#[test]
fn a_skipped_tick_is_in_the_gap() {
    let mut stream = stream();
    stream
        .start(0, 0, 0, RUN)
        .sample(fib_sample(1, 0))
        .same(4, 0);
    assert_eq!(stream.weights(), [1, 3]);
}

#[test]
fn a_risen_lost_count_goes_to_lost() {
    let mut stream = stream();
    let mut later = fib_sample(5, 0);
    later.lost = 2;
    stream
        .start(0, 0, 0, RUN)
        .sample(fib_sample(1, 0))
        .sample(later.clone())
        .same(6, 0);
    assert_eq!(stream.weights(), [1, 0, 1]);
    let worker = &stream.account().workers[&0];
    assert_eq!((worker.sampled, worker.lost), (2, 4));
}

#[test]
fn a_state_lasts_to_the_next_record() {
    let mut stream = stream();
    stream
        .start(11, 0, 0, RUN)
        .sample(fib_sample(12, 0))
        .state(12, 0, IDLE)
        .state(19, 0, RUN)
        .sample(fib_sample(20, 0));
    assert_eq!(stream.weights(), [1, 1]);
    let worker = &stream.account().workers[&0];
    assert_eq!(worker.states.get(&IDLE), Some(&7));
    assert_eq!(worker.unsampled, 0);
}

#[test]
fn run_time_without_a_sample_is_unsampled() {
    let mut stream = stream();
    stream
        .start(9, 0, 0, RUN)
        .sample(fib_sample(10, 0))
        .state(12, 0, IDLE)
        .end(12, 0);
    assert_eq!(stream.weights(), [1]);
    let worker = &stream.account().workers[&0];
    assert_eq!(worker.unsampled, 2);
}

/// 登録は`Start`から`End`まで続く。同じworkerの次の登録までの間は、どちらの登録のものでもない。
#[test]
fn a_registration_lasts_from_its_start_to_its_end() {
    let mut stream = stream();
    stream
        .start(9, 0, 0, RUN)
        .sample(fib_sample(13, 0))
        .end(15, 0)
        .start(40, 1, 0, RUN)
        .sample(fib_sample(41, 1))
        .end(41, 1)
        .beat(60);
    assert_eq!(stream.weights(), [4, 1]);
    let worker = &stream.account().workers[&0];
    assert_eq!((worker.sampled, worker.unsampled), (5, 2));
    assert_eq!(worker.run(), 7);
}

#[test]
fn a_registration_without_an_end_lasts_to_the_last_beat() {
    let mut stream = stream();
    stream
        .start(0, 0, 0, RUN)
        .sample(fib_sample(1, 0))
        .beat(4)
        .start(2, 1, 1, IDLE)
        .beat(9);
    let accounting = stream.account();
    assert_eq!(accounting.workers[&0].unsampled, 8);
    assert_eq!(accounting.workers[&1].states.get(&IDLE), Some(&7));
}

/// 同じ番号の2つの登録が重なっても、`Same`はその登録の前の採取を繰り返す。
#[test]
fn overlapping_registrations_of_one_id_are_counted_apart() {
    let mut stream = stream();
    let halve = at("halve", |point| point.role == Role::Code);
    stream
        .start(0, 0, 0, RUN)
        .start(0, 1, 0, RUN)
        .sample(fib_sample(1, 0))
        .sample(sample(2, 1, halve, &[main_calls(), ROOT]))
        .same(3, 0)
        .same(4, 1);
    let recorded = stream.read();
    let accounting = account(&recorded);
    let pcs: Vec<(u64, u64)> = accounting
        .samples
        .iter()
        .map(|weighed| (recorded.samples[weighed.sample].pc, weighed.ticks))
        .collect();
    assert_eq!(pcs, [(in_fib(), 1), (in_fib(), 2), (halve, 2), (halve, 2)]);
    assert_eq!(accounting.workers[&0].sampled, 7);
    // `Same`は自分の登録と刻みを持つ
    let events: Vec<(u64, u64)> = accounting
        .samples
        .iter()
        .map(|weighed| (weighed.reg, weighed.tick))
        .collect();
    assert_eq!(events, [(0, 1), (0, 3), (1, 2), (1, 4)]);
}

/// 鎖のたどりで続いた同じ戻り番地の数は、フレームに残る。
#[test]
fn a_frame_keeps_the_repeat_count_of_its_return_address() {
    let mut deep = fib_sample(1, 0);
    deep.slots[0].count = 5;
    let recorded = stream().read();
    let mut attributor = Attributor::new(&recorded);
    let Place::Stack { frames, .. } = attributor.attribute(&deep).place else {
        panic!("not a stack");
    };
    let counts: Vec<u32> = frames.iter().map(|frame| frame.count).collect();
    assert_eq!(counts, [1, 5, 1, 1]);
}

/// 遅れたハンドラの採取は、刻みの大きい書き留めた記録の後に書かれうる。読み手は刻みの順に並べる。
#[test]
fn a_late_sample_is_ordered_by_its_tick() {
    let mut stream = stream();
    stream
        .start(0, 0, 0, RUN)
        .sample(fib_sample(4, 0))
        .state(6, 0, IDLE)
        .sample(fib_sample(5, 0))
        .end(10, 0);
    assert_eq!(stream.weights(), [4, 1]);
    let worker = &stream.account().workers[&0];
    assert_eq!(worker.unsampled, 1);
    assert_eq!(worker.states.get(&IDLE), Some(&4));
}

/// 同じ刻みでは、採取が書き留めた記録より先である。
#[test]
fn a_sample_precedes_a_note_of_its_tick() {
    let mut stream = stream();
    stream
        .start(10, 0, 0, RUN)
        .state(12, 0, IDLE)
        .sample(fib_sample(12, 0))
        .end(14, 0);
    assert_eq!(stream.weights(), [2]);
    let worker = &stream.account().workers[&0];
    assert_eq!(worker.unsampled, 0);
    assert_eq!(worker.states.get(&IDLE), Some(&2));
}

/// 書き手の作らない記録でも、算術は飽和して、道具はpanicしない。
#[test]
fn a_sample_below_its_start_weighs_nothing() {
    let mut stream = stream();
    stream.start(5, 0, 0, RUN).sample(fib_sample(3, 0)).beat(6);
    assert_eq!(stream.weights(), [0]);
    assert_eq!(stream.account().workers[&0].unsampled, 1);
    // 登録ごとには収まる刻みも、登録をまたいで足すと溢れる
    for reg in 1..5 {
        let mut huge = fib_sample(1 << 63, reg);
        huge.lost = if reg < 3 { 1 << 63 } else { 0 };
        stream.start(0, reg, reg as u32, RUN).sample(huge);
    }
    let accounting = stream.account();
    assert_eq!(accounting.workers[&1].lost, 1 << 63);
    assert_eq!(accounting.workers[&3].sampled, 1 << 63);
    assert_eq!(accounting.run(), u64::MAX);
    for by in [By::Function, By::Line, By::Role, By::Worker] {
        stream.report(Options {
            by,
            ..Options::default()
        });
    }
}

/// 表の自分の時間の行は、`RUN`の時間を合わせたものになる。
#[test]
fn every_view_sums_to_the_run_time() {
    let stream = mixed();
    let run = stream.account().run();
    assert!(run > 0);
    for by in [By::Function, By::Line, By::Role, By::Worker] {
        for (user, split, top) in [
            (false, false, None),
            (true, false, None),
            (false, true, None),
            (false, false, Some(1)),
            (true, true, Some(2)),
        ] {
            let options = Options {
                by,
                user,
                split,
                top,
            };
            let text = stream.report(options);
            assert_eq!(table_sum(&text, by), run, "{options:?}\n{text}");
        }
    }
}

/// 表の最初の表の、字下げのない行の時間の和 (刻みの数。1刻みは1 msである)。
fn table_sum(text: &str, by: By) -> u64 {
    let mut lines = text.lines().skip_while(|line| !line.is_empty()).skip(1);
    let title = lines.next().unwrap();
    let name_at = title.rfind("  ").unwrap() + 2;
    let mut sum = 0.0;
    for line in lines {
        if line.is_empty() || line.starts_with('(') {
            break;
        }
        let column = if by == By::Worker {
            // 2つ目の列が`run`の時間である
            line.split_whitespace().nth(1).unwrap()
        } else {
            if line.as_bytes().get(name_at) == Some(&b' ') {
                continue;
            }
            line.split_whitespace().next().unwrap()
        };
        sum += column.parse::<f64>().unwrap();
    }
    sum.round() as u64
}

/// どの行き先の採取も、`lost`の間も、採取のない間も持つプロファイル。
pub(super) fn mixed() -> Stream {
    let mut stream = stream();
    let mut broken = fib_sample(4, 0);
    broken.walk = Walk::End;
    let mut lost = fib_sample(9, 1);
    lost.lost = 1;
    let std = at("std.List.length", |point| point.role == Role::Code);
    let calls_length = ret("entry$main", |point| {
        point.role == Role::Call && innermost_is(point, "std.List.length")
    });
    stream
        .start(0, 0, 0, RUN)
        .start(0, 1, 1, RUN)
        .sample(fib_sample(1, 0))
        .sample(sample(2, 1, std, &[calls_length, ROOT]))
        .sample(sample(3, 0, RUNTIME, &[main_enters("eml_x_Println"), ROOT]))
        .sample(broken)
        .sample(sample(5, 1, in_fib(), &[NOWHERE, ROOT]))
        .sample(sample(6, 1, RUNTIME, &[ROOT]))
        .same(7, 1)
        .sample(lost)
        .sample(sample(10, 0, glue("eml$apply"), &[main_calls(), ROOT]))
        .state(11, 0, IDLE)
        .end(12, 0)
        .beat(15);
    stream
}

#[test]
fn a_record_without_a_start_is_refused() {
    let mut stream = stream();
    stream.sample(fib_sample(1, 3));
    let error = read(&stream.0).unwrap_err();
    assert_eq!(
        error.message,
        "record 3 (Sample): registration 3 has no Start before it"
    );
}

#[test]
fn a_second_start_is_refused() {
    let mut stream = stream();
    stream.start(0, 0, 0, RUN).start(1, 0, 1, RUN);
    let error = read(&stream.0).unwrap_err();
    assert_eq!(
        error.message,
        "record 4 (Start): registration 0 has a second Start"
    );
}

/// `Same`は同じ登録の直前の`Sample`を繰り返すので、それのない`Same`は書き手の約束を破っている。
#[test]
fn a_same_without_a_sample_is_refused() {
    let mut stream = stream();
    stream
        .start(0, 0, 0, RUN)
        .start(0, 1, 1, RUN)
        .sample(fib_sample(1, 1))
        .same(2, 0);
    let error = read(&stream.0).unwrap_err();
    assert_eq!(
        error.message,
        "record 6 (Same): registration 0 has no Sample before it"
    );
}

#[test]
fn a_record_after_the_end_is_refused() {
    let mut stream = stream();
    stream.start(0, 0, 0, RUN).end(1, 0).same(2, 0);
    let error = read(&stream.0).unwrap_err();
    assert_eq!(
        error.message,
        "record 5 (Same): registration 0 has already ended"
    );
}

/// ファイルの読み込みはファイル全体に効くので、記号の重なる2つの読み込みでは番地の持ち主が決まらない。
#[test]
fn overlapping_loads_are_refused() {
    let mut stream = stream();
    stream.load(program());
    let error = read(&stream.0).unwrap_err();
    assert_eq!(
        error.message,
        "record 3 (Load): its symbols overlap those of an earlier Load"
    );
}

/// 壊れた`Load`は、記録を名指す誤りである。
#[test]
fn a_malformed_load_record_is_named() {
    let mut stream = Stream::new();
    stream.push(Record::Load(&[9, 9]));
    let error = read(&stream.0).unwrap_err();
    assert_eq!(error.message, "record 2 (Load): a malformed Load record");
}

/// 殺されたプロセスのファイルのように切れた末尾は、それより前の記録を読み、表にそう書く。
#[test]
fn a_truncated_tail_is_read() {
    let mut stream = stream();
    stream
        .start(0, 0, 0, RUN)
        .sample(fib_sample(1, 0))
        .sample(fib_sample(2, 0));
    stream.0.truncate(stream.0.len() - 3);
    let recorded = stream.read();
    assert_eq!(recorded.stop, Some(Stop::Truncated));
    assert_eq!(recorded.samples.len(), 1);
    assert!(
        stream
            .report(Options::default())
            .contains("note: the file ends in a truncated record")
    );
}

/// 2つの読み込みの番地は、それぞれの読み込みの表で引く。
#[test]
fn two_loads_resolve_their_own_symbols() {
    let other = &loads().1;
    let (address, range) = row(other, "fact", |point| point.role == Role::Code);
    let (call, call_range) = row(other, "entry$main", |point| {
        point.role == Role::Call && point.callee.is_none()
    });
    let mut stream = stream();
    stream.load(other);
    let in_fact = sample(
        1,
        0,
        address + u64::from(range.start),
        &[call + u64::from(call_range.end), ROOT],
    );
    assert_eq!(
        attributed_in(&stream, &fib_sample(1, 0)),
        "fib < main < entry$main <code>"
    );
    assert_eq!(
        attributed_in(&stream, &in_fact),
        "fact < main < entry$main <code>"
    );
}

/// 2つの読み込みの同じ名前の行は、時間が同じなら読み込みの順に並ぶので、出力はいつも同じである。
#[test]
fn rows_of_one_name_are_ordered_by_their_load() {
    let other = &loads().1;
    let (address, range) = row(other, "entry$main", |point| {
        point.role == Role::Call && innermost_is(point, "main")
    });
    let in_main = at("entry$main", |point| {
        point.role == Role::Code && innermost_is(point, "main")
    });
    let mut stream = stream();
    stream.load(other);
    // 2つ目の読み込みの`main`が先に行を作る
    stream
        .start(0, 0, 0, RUN)
        .sample(sample(
            1,
            0,
            address + u64::from(range.start),
            &[glue("eml$apply"), ROOT],
        ))
        .sample(sample(2, 0, in_main, &[glue("eml$apply"), ROOT]))
        .end(2, 0);
    let options = Options {
        by: By::Role,
        ..Options::default()
    };
    let text = stream.report(options);
    let table = text.split("function / role\n").nth(1).unwrap();
    assert!(
        table.starts_with(
            "       1.0  50.0%  main\n       1.0  50.0%    code\n       1.0  50.0%  main\n       1.0  50.0%    call\n"
        ),
        "{text}"
    );
    for _ in 0..16 {
        assert_eq!(stream.report(options), text);
    }
}

/// ガードの根のソースの関数は、名前が`<関数>.<guard>`の1つの行になる (docs/spec/profile.mdの「道具の表示」)。
#[test]
fn a_guard_function_is_named_after_its_function() {
    let program = super::guard_program();
    let config = RunConfig::new(Clock::virtual_time()).with_origins(true);
    let mut machine = NativeMachine::new(&config, capture().into_ref());
    machine
        .load(&program, &link(&program))
        .unwrap_or_else(|error| panic!("{error}"));
    let load = Load::of(&machine).expect("the machine has an origins table");
    machine.close();
    let (address, range) = row(&load, "main", |point| point.role == Role::Code);
    let (call, call_range) = row(&load, "entry$main", |point| {
        point.role == Role::Call && point.callee.is_none()
    });
    let mut stream = Stream::new();
    stream.load(&load);
    let in_guard = sample(
        1,
        0,
        address + u64::from(range.start),
        &[call + u64::from(call_range.end), ROOT],
    );
    assert_eq!(
        attributed_in(&stream, &in_guard),
        "main.<guard> < entry$main <code>"
    );
}

/// `pc`が補助の関数にある採取は、その下のemlのフレームの呼び出し点に付き、`glue`に数える。補助の関数は出さない。
#[test]
fn a_glue_frame_is_hidden_and_counted() {
    let glued = sample(1, 0, glue("eml$apply"), &[main_calls(), ROOT]);
    assert_eq!(attributed(&glued), "main < entry$main <glue>");
}

/// ランタイムのエントリの中の採取は、呼び出し点の名指すエントリの1つのフレームになり、より深いランタイムの
/// フレームはそこに畳む。時間は呼び出し点の役割のものである。
#[test]
fn an_entry_is_folded_into_its_call_point() {
    let entered = sample(
        1,
        0,
        RUNTIME,
        &[RUNTIME + 8, main_enters("eml_x_Println"), ROOT],
    );
    assert_eq!(
        attributed(&entered),
        "eml_x_Println [Row] < main < entry$main <call>"
    );
}

#[test]
fn a_c_function_is_named_by_its_call_point() {
    let calls_c = ret("entry$main", |point| {
        matches!(point.callee, Some(Callee::C(_)))
    });
    let in_c = sample(1, 0, NOWHERE, &[calls_c, ROOT]);
    assert_eq!(
        attributed(&in_c),
        "Main.spin_in_c [C] < main < entry$main <call>"
    );
}

/// `eml$raise`は補助の関数だが、その中の時間は、呼び出し点の役割 (`Check`) の時間である。
#[test]
fn a_helper_call_stays_with_its_role() {
    let raises = ret("fib", |point| {
        matches!(point.callee, Some(Callee::Helper(_)))
    });
    let raising = sample(1, 0, glue("eml$raise"), &[raises, main_calls(), ROOT]);
    assert_eq!(attributed(&raising), "fib < main < entry$main <check>");
}

/// `--user`は、採取を最も内側の利用者のフレームに付ける。標準ライブラリの関数の時間は、それを呼んだ利用者の関数の
/// 時間になる。
#[test]
fn the_user_view_charges_std_to_its_caller() {
    let std = at("std.List.length", |point| point.role == Role::Code);
    let calls_length = ret("entry$main", |point| {
        point.role == Role::Call && innermost_is(point, "std.List.length")
    });
    let mut stream = stream();
    stream
        .start(0, 0, 0, RUN)
        .sample(sample(1, 0, std, &[calls_length, ROOT]));
    assert_eq!(
        attributed_in(&stream, &sample(1, 0, std, &[calls_length, ROOT])),
        "std.List.length.go < std.List.length < main < entry$main <code>"
    );
    let text = stream.report(Options {
        user: true,
        ..Options::default()
    });
    assert!(!text.contains("std.List"), "{text}");
    assert!(text.contains("100.0%  main\n"), "{text}");
}

/// 保存したフレームポインタが0で終わった採取は、根に着いていない。
#[test]
fn a_walk_that_ended_at_zero_is_not_rooted() {
    let mut ended = fib_sample(1, 0);
    ended.walk = Walk::End;
    assert_eq!(attributed(&ended), "[broken]");
}

#[test]
fn a_return_address_outside_every_symbol_and_image_is_untrusted() {
    let stray = sample(1, 0, in_fib(), &[NOWHERE, main_calls(), ROOT]);
    assert_eq!(attributed(&stray), "[untrusted]");
    // 出どころのある記号の、呼び出し点でない所に戻る語も戻り番地でない
    let not_a_call = sample(1, 0, in_fib(), &[in_fib() + 1, main_calls(), ROOT]);
    assert_eq!(attributed(&not_a_call), "[untrusted]");
}

/// 写像の一覧のないファイル (macOS) では、読み込みのコードの外の戻り番地を確かめない。
#[test]
fn a_file_without_images_checks_only_load_code() {
    let mut stream = Stream::with_images(None);
    stream.load(program());
    let stray = sample(1, 0, in_fib(), &[NOWHERE, main_calls(), ROOT]);
    assert_eq!(
        attributed_in(&stream, &stray),
        "fib < main < entry$main <code>"
    );
    let not_a_call = sample(1, 0, in_fib(), &[in_fib() + 1, main_calls(), ROOT]);
    assert_eq!(attributed_in(&stream, &not_a_call), "[untrusted]");
}

/// `pc`がどこにあっても、信じるかどうかは決まらない。
#[test]
fn a_pc_in_a_foreign_image_does_not_decide_trust() {
    let calls_c = ret("entry$main", |point| {
        matches!(point.callee, Some(Callee::C(_)))
    });
    let foreign = sample(1, 0, NOWHERE, &[calls_c, ROOT]);
    let recorded = stream().read();
    let attribution = Attributor::new(&recorded).attribute(&foreign);
    assert!(attribution.rooted && attribution.trusted);
}

#[test]
fn a_rooted_sample_without_eml_code_goes_to_the_worker_row() {
    let looping = sample(1, 0, RUNTIME, &[RUNTIME + 8, ROOT]);
    assert_eq!(attributed(&looping), "[worker]");
}

/// x86_64のエントリの最初の命令では、エントリはまだフレームの記録を作っていない。スタックポインタの所の語が、
/// 呼んだemlの関数の戻り番地である。
#[test]
fn an_aux_word_restores_the_caller_of_an_entry() {
    let mut entering = sample(1, 0, RUNTIME, &[glue("eml$apply"), ROOT]);
    entering.aux = [Some(main_enters("eml_x_IntShow")), None];
    assert_eq!(
        attributed(&entering),
        "eml_x_IntShow [Row] < main < entry$main <call> (restored)"
    );
}

/// 関数の前置きでは、呼ばれた関数はまだフレームの記録を作っていない。最初にたどった戻り番地は、呼んだ関数を呼んだ
/// 所である。
#[test]
fn an_aux_word_restores_the_caller_at_a_prologue() {
    let mut entering = sample(1, 0, fib_prologue(), &[glue("eml$apply"), ROOT]);
    entering.aux = [Some(main_calls()), None];
    assert_eq!(attributed(&entering), "main < entry$main <glue> (restored)");
}

#[test]
fn an_aux_word_equal_to_the_first_return_address_is_ignored() {
    let mut entering = sample(1, 0, fib_prologue(), &[main_calls(), ROOT]);
    entering.aux = [Some(main_calls()), None];
    assert_eq!(attributed(&entering), "main < entry$main <glue>");
}

/// 呼び出し点がエントリを名指すなら`pc`は読み込みのコードの外に、ほかの呼び出し点なら補助の関数か点のない所に
/// なければならない。
#[test]
fn an_aux_word_that_does_not_fit_the_pc_is_ignored() {
    let mut in_code = sample(1, 0, in_fib(), &[fib_calls_fib(), main_calls(), ROOT]);
    in_code.aux = [Some(main_enters("eml_x_IntShow")), None];
    assert_eq!(attributed(&in_code), "fib < main < entry$main <code>");
    let mut outside = sample(1, 0, RUNTIME, &[glue("eml$apply"), ROOT]);
    outside.aux = [Some(main_calls()), None];
    assert_eq!(attributed(&outside), "[worker]");
}

/// `pc`の関数自身の古い戻り番地は使わない。
#[test]
fn an_aux_word_in_the_pcs_own_symbol_is_ignored() {
    let mut own = sample(1, 0, fib_prologue(), &[main_calls(), ROOT]);
    own.aux = [Some(fib_calls_fib()), None];
    assert_eq!(attributed(&own), "main < entry$main <glue>");
}

/// 呼び出し点でない点の次の番地は、戻り番地でない。
#[test]
fn an_aux_word_after_a_point_that_is_not_a_call_is_ignored() {
    let not_a_call = at("entry$main", |point| {
        point.role != Role::Call && point.callee.is_none()
    });
    let mut entering = sample(1, 0, fib_prologue(), &[glue("eml$apply"), ROOT]);
    entering.aux = [Some(not_a_call + 1), None];
    assert_eq!(attributed(&entering), "[worker]");
}

#[test]
fn the_second_aux_word_is_used_when_the_first_fails() {
    let mut entering = sample(1, 0, fib_prologue(), &[glue("eml$apply"), ROOT]);
    entering.aux = [Some(NOWHERE), Some(main_calls())];
    assert_eq!(attributed(&entering), "main < entry$main <glue> (restored)");
}

/// 表の形を1つの組み立てたプロファイルで固定する。
mod tables {
    use eml_cli::prof::{By, Options};

    use super::mixed;

    fn table(options: Options) -> String {
        mixed().report(options)
    }

    #[test]
    fn the_function_table() {
        insta::assert_snapshot!(table(Options::default()), @"
        profile: x86_64 linux at 1000 Hz, run time 26.0 ms over 2 workers (2 registrations, 1 load)
        samples: 9, rooted 88.9%, trusted 77.8%, broken 11.1%, untrusted 11.1%, restored 0.0%
        counts: lost 1 (2.0 ms), unsampled 7.0 ms, foreign 0, unregistered 0

           self ms      %   total ms      %  function
               8.0  30.8%       11.0  42.3%  main
               7.0  26.9%        7.0  26.9%  [unsampled]
               3.0  11.5%        3.0  11.5%  [untrusted]
               2.0   7.7%        2.0   7.7%  [lost]
               2.0   7.7%        2.0   7.7%  [worker]
               2.0   7.7%        2.0   7.7%  std.List.length.go
               1.0   3.8%        1.0   3.8%  [broken]
               1.0   3.8%        1.0   3.8%  fib
               0.0   0.0%       11.0  42.3%  entry$main
               0.0   0.0%        2.0   7.7%  std.List.length
        ");
    }

    #[test]
    fn the_line_table() {
        insta::assert_snapshot!(table(Options { by: By::Line, ..Options::default() }), @"
        profile: x86_64 linux at 1000 Hz, run time 26.0 ms over 2 workers (2 registrations, 1 load)
        samples: 9, rooted 88.9%, trusted 77.8%, broken 11.1%, untrusted 11.1%, restored 0.0%
        counts: lost 1 (2.0 ms), unsampled 7.0 ms, foreign 0, unregistered 0

           self ms      %  line
               8.0  30.8%  test.em:12  main
               7.0  26.9%  [unsampled]
               3.0  11.5%  [untrusted]
               2.0   7.7%  [lost]
               2.0   7.7%  [worker]
               2.0   7.7%  <std>/List.em:18  std.List.length.go
               1.0   3.8%  [broken]
               1.0   3.8%  test.em:6  fib
        ");
    }

    #[test]
    fn the_role_table() {
        insta::assert_snapshot!(table(Options { by: By::Role, ..Options::default() }), @"
        profile: x86_64 linux at 1000 Hz, run time 26.0 ms over 2 workers (2 registrations, 1 load)
        samples: 9, rooted 88.9%, trusted 77.8%, broken 11.1%, untrusted 11.1%, restored 0.0%
        counts: lost 1 (2.0 ms), unsampled 7.0 ms, foreign 0, unregistered 0

           self ms      %  role
               3.0  11.5%  code
               2.0   7.7%  call
               6.0  23.1%  glue
               7.0  26.9%  [unsampled]
               3.0  11.5%  [untrusted]
               2.0   7.7%  [lost]
               2.0   7.7%  [worker]
               1.0   3.8%  [broken]

           self ms      %  function / role
               8.0  30.8%  main
               2.0   7.7%    call
               6.0  23.1%    glue
               2.0   7.7%  std.List.length.go
               2.0   7.7%    code
               1.0   3.8%  fib
               1.0   3.8%    code
        ");
    }

    #[test]
    fn the_worker_table() {
        insta::assert_snapshot!(table(Options { by: By::Worker, ..Options::default() }), @"
        profile: x86_64 linux at 1000 Hz, run time 26.0 ms over 2 workers (2 registrations, 1 load)
        samples: 9, rooted 88.9%, trusted 77.8%, broken 11.1%, untrusted 11.1%, restored 0.0%
        counts: lost 1 (2.0 ms), unsampled 7.0 ms, foreign 0, unregistered 0

        worker     run ms    idle ms    lost ms   unsampled ms
             0       11.0        1.0        0.0            1.0
             1       15.0        0.0        2.0            6.0
        ");
    }

    #[test]
    fn the_user_view() {
        insta::assert_snapshot!(table(Options { user: true, ..Options::default() }), @"
        profile: x86_64 linux at 1000 Hz, run time 26.0 ms over 2 workers (2 registrations, 1 load)
        samples: 9, rooted 88.9%, trusted 77.8%, broken 11.1%, untrusted 11.1%, restored 0.0%
        counts: lost 1 (2.0 ms), unsampled 7.0 ms, foreign 0, unregistered 0

           self ms      %   total ms      %  function
              10.0  38.5%       11.0  42.3%  main
               7.0  26.9%        7.0  26.9%  [unsampled]
               3.0  11.5%        3.0  11.5%  [untrusted]
               2.0   7.7%        2.0   7.7%  [lost]
               2.0   7.7%        2.0   7.7%  [worker]
               1.0   3.8%        1.0   3.8%  [broken]
               1.0   3.8%        1.0   3.8%  fib
        ");
    }

    #[test]
    fn the_split_view() {
        insta::assert_snapshot!(table(Options { split: true, ..Options::default() }), @"
        profile: x86_64 linux at 1000 Hz, run time 26.0 ms over 2 workers (2 registrations, 1 load)
        samples: 9, rooted 88.9%, trusted 77.8%, broken 11.1%, untrusted 11.1%, restored 0.0%
        counts: lost 1 (2.0 ms), unsampled 7.0 ms, foreign 0, unregistered 0

           self ms      %   total ms      %  function
               8.0  30.8%       11.0  42.3%  main
               2.0   7.7%                      eml_x_Println [Row]
               8.0  30.8%                      symbol f:entry$main
               7.0  26.9%        7.0  26.9%  [unsampled]
               3.0  11.5%        3.0  11.5%  [untrusted]
               2.0   7.7%        2.0   7.7%  [lost]
               2.0   7.7%        2.0   7.7%  [worker]
               2.0   7.7%        2.0   7.7%  std.List.length.go
               2.0   7.7%                      symbol f:std.List.length@[Int]$let$go
               1.0   3.8%        1.0   3.8%  [broken]
               1.0   3.8%        1.0   3.8%  fib
               1.0   3.8%                      symbol f:fib
               0.0   0.0%       11.0  42.3%  entry$main
               0.0   0.0%        2.0   7.7%  std.List.length
        ");
    }

    #[test]
    fn the_top_rows() {
        insta::assert_snapshot!(table(Options { top: Some(2), ..Options::default() }), @"
        profile: x86_64 linux at 1000 Hz, run time 26.0 ms over 2 workers (2 registrations, 1 load)
        samples: 9, rooted 88.9%, trusted 77.8%, broken 11.1%, untrusted 11.1%, restored 0.0%
        counts: lost 1 (2.0 ms), unsampled 7.0 ms, foreign 0, unregistered 0

           self ms      %   total ms      %  function
               8.0  30.8%       11.0  42.3%  main
               7.0  26.9%        7.0  26.9%  [unsampled]
               3.0  11.5%        3.0  11.5%  [untrusted]
               2.0   7.7%        2.0   7.7%  [lost]
               2.0   7.7%        2.0   7.7%  [worker]
               2.0   7.7%        2.0   7.7%  std.List.length.go
               1.0   3.8%        1.0   3.8%  [broken]
               1.0   3.8%        1.0   3.8%  [3 other rows]
        ");
    }

    /// `--top`でも、役割の表は足すと`RUN`の時間になる。
    #[test]
    fn the_top_rows_by_role() {
        insta::assert_snapshot!(table(Options { by: By::Role, top: Some(2), ..Options::default() }), @"
        profile: x86_64 linux at 1000 Hz, run time 26.0 ms over 2 workers (2 registrations, 1 load)
        samples: 9, rooted 88.9%, trusted 77.8%, broken 11.1%, untrusted 11.1%, restored 0.0%
        counts: lost 1 (2.0 ms), unsampled 7.0 ms, foreign 0, unregistered 0

           self ms      %  role
               3.0  11.5%  code
               2.0   7.7%  call
               6.0  23.1%  glue
               7.0  26.9%  [unsampled]
               3.0  11.5%  [untrusted]
               2.0   7.7%  [lost]
               2.0   7.7%  [worker]
               1.0   3.8%  [broken]

           self ms      %  function / role
               8.0  30.8%  main
               2.0   7.7%    call
               6.0  23.1%    glue
               2.0   7.7%  std.List.length.go
               2.0   7.7%    code
               1.0   3.8%  [1 other row]
               1.0   3.8%    code
        ");
    }
}
