//! 実行の駆動のテスト。thunkとエントリの代役はRustの`extern "C"`の関数である。`enter`を通るので、Miriでは流さない
//! (docs/implementation/testing.md の「`eml_runtime`の検証」)。
#![cfg(not(miri))]
use std::sync::Arc;

use eml_heap::{Buffering, Ctx, Fast, Kind, MaskItem, Mode, StdHost, Word, layout};
use eml_io::Clock;
use eml_runtime::image::{
    Census, DATUM_BIG_INT, DATUM_EFFECT, DATUM_FLOAT, DATUM_MASK, DATUM_STRING, DatumRow, Door,
    Entrances, FnRow, Image, MaskRow, NO_EFFECT, NO_FILE, Options, SiteRow, Slice, Str, mask_bytes,
};
use eml_runtime::mode::Checked;
use eml_runtime::run::{CALLER_HARD_MARGIN, LIMIT_HEADROOM_BYTES, STACK_HARD_MARGIN, run};
use eml_runtime::worker::{
    COUNT_BOXES, COUNT_REUSES, COUNT_UNBOXES, COUNT_UNWOUND_FRAMES, park_panic,
};
use eml_runtime::{Finished, HostRef, RunConfig, RunFault, RuntimeError, Seat, Thunk, entries};
use eml_sched::config::RunStats;

use crate::regs::{deepest_frame, stack_pointer};

fn host() -> HostRef {
    HostRef::new(Arc::new(StdHost::new(
        Box::new(std::io::sink()),
        Box::new(std::io::sink()),
        std::path::PathBuf::new(),
        Buffering::Block,
    )))
}

fn empty() -> Image {
    Image {
        functions: Slice::new(&[]),
        files: Slice::new(&[]),
        data: Slice::new(&[]),
        paps: Slice::new(&[]),
        entries: Slice::new(&[]),
        c: Slice::new(&[]),
        panic_effect: NO_EFFECT,
        io_effect: NO_EFFECT,
    }
}

fn options(census: Census) -> Options {
    Options {
        census,
        ..Options::default()
    }
}

/// 呼ぶスレッドのスタックのバイト数。合わせた席のrunは、呼ぶスレッドでworker 0を動かす。
pub(crate) const SIZED: usize = 64 << 20;

/// `SIZED`のスタックを持つスレッドで`f`を動かす。テストのスレッドのスタックの大きさはテストの道具が決めるので、runを
/// 呼ぶスレッドの大きさはここで決める。
pub(crate) fn sized<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(SIZED)
            .spawn_scoped(scope, f)
            .expect("the calling thread starts")
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    })
}

/// `thunk`を入口にして`image`を、合わせた席で`SIZED`のスレッドから走らせる。`argv`は代役との受け渡しに使う。
fn run_with(
    image: &Image,
    thunk: Thunk,
    argv: &mut [u64],
    result_rc: bool,
    options: Options,
) -> Result<Finished, RuntimeError> {
    sized(|| {
        run_seated(
            image,
            thunk,
            argv,
            result_rc,
            options,
            &RunConfig::new(Clock::virtual_time()),
        )
    })
}

/// `thunk`を入口にして`image`を`config`の席で、呼んだスレッドから走らせる。
fn run_seated(
    image: &Image,
    thunk: Thunk,
    argv: &mut [u64],
    result_rc: bool,
    options: Options,
    config: &RunConfig,
) -> Result<Finished, RuntimeError> {
    let entrances = Entrances {
        main: Door {
            thunk,
            code: std::ptr::null(),
            params: 0,
        },
        argv: argv.as_mut_ptr(),
        result_rc,
        shown: None,
        root_result: None,
        start: None,
        resume: None,
        resume_io: None,
        job: None,
    };
    // SAFETY: `image`の表はこの呼び出しの間生きていて、代役のthunkは`argv`の中だけを読み書きする
    unsafe {
        run::<eml_heap::Fast>(
            &eml_runtime::loads::Loads::one(image),
            &entrances,
            config,
            host(),
            options,
            None,
        )
    }
}

fn native_fault(fault: RunFault) -> RuntimeError {
    RuntimeError::Fault {
        fault,
        function: "<native code>".to_string(),
        at: None,
        trace: None,
    }
}

/// 数える物体を1つ作り、`argv[0]`に結果として置く。
unsafe extern "C" fn make_data(ctx: *mut std::ffi::c_void, _entry: *const u8, argv: *mut u64) {
    let ctx = ctx.cast::<Ctx<Fast>>();
    unsafe {
        let w = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
        argv.cast::<Word>().write(w);
    }
}

/// 結果を手放す実行は、censusで何も残さずに終わる。
#[test]
fn returns_and_finishes() {
    let mut argv = [0u64];
    let finished = run_with(&empty(), make_data, &mut argv, true, options(Census::Check)).unwrap();
    assert_eq!(finished.exit, None);
    assert_eq!(finished.workers, 0);
}

/// 検査モードで`thunk`を入口にして`image`を走らせる。
fn run_checked(thunk: Thunk, argv: &mut [u64], result_rc: bool) -> Result<Finished, RuntimeError> {
    sized(|| run_checked_here(thunk, argv, result_rc))
}

fn run_checked_here(
    thunk: Thunk,
    argv: &mut [u64],
    result_rc: bool,
) -> Result<Finished, RuntimeError> {
    let entrances = Entrances {
        main: Door {
            thunk,
            code: std::ptr::null(),
            params: 0,
        },
        argv: argv.as_mut_ptr(),
        result_rc,
        shown: None,
        root_result: None,
        start: None,
        resume: None,
        resume_io: None,
        job: None,
    };
    // SAFETY: `image`の表はこの呼び出しの間生きていて、代役のthunkは`argv`の中だけを読み書きする
    unsafe {
        run::<Checked>(
            &eml_runtime::loads::Loads::one(&empty()),
            &entrances,
            &RunConfig::new(Clock::virtual_time()),
            host(),
            Options::default(),
            None,
        )
    }
}

/// 数える物体を1つ作り、`argv[0]`に結果として置く。どちらのモードでも走る。
unsafe extern "C" fn make_data_in<M: Mode>(
    ctx: *mut std::ffi::c_void,
    _entry: *const u8,
    argv: *mut u64,
) {
    let ctx = ctx.cast::<Ctx<M>>();
    // SAFETY: `make_data`と同じ
    unsafe {
        let w = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
        argv.cast::<Word>().write(w);
    }
}

/// 結果を手放さない検査モードの実行は、漏れを数えて断る。
#[test]
fn a_checked_run_reports_a_leak() {
    let error = run_checked(make_data_in::<Checked>, &mut [0], false).unwrap_err();
    assert_eq!(error, RuntimeError::Leak(vec![("Data".to_string(), 1)]));
}

/// `eml_rt_audit_count`で、数えごとに別の回数 (`COUNT_BOXES`は2回、`COUNT_UNBOXES`は3回、`COUNT_UNWOUND_FRAMES`は4回、
/// `COUNT_REUSES`は5回) 数え、物体を1つ作って手放す。
unsafe extern "C" fn count_each_differently(
    ctx: *mut std::ffi::c_void,
    _entry: *const u8,
    _argv: *mut u64,
) {
    let ctx = ctx.cast::<Ctx<Checked>>();
    let entry = entries::<Checked>()
        .find(|entry| entry.symbol == "eml_rt_audit_count")
        .expect("the entry");
    // SAFETY: 記述子の行は、その関数のアドレスと、`ctx`と`which`を取る型を持つ
    let count = unsafe {
        std::mem::transmute::<*const u8, unsafe extern "C" fn(*mut Ctx<Checked>, i64)>((entry
            .address)(
        ))
    };
    // SAFETY: 代役は`run`の`enter`の中で呼ばれ、`ctx.runtime()`はそのrunの`Worker`を指す。物体の参照は1つで、ここで手放す
    unsafe {
        for (which, times) in [
            (COUNT_BOXES, 2),
            (COUNT_UNBOXES, 3),
            (COUNT_UNWOUND_FRAMES, 4),
            (COUNT_REUSES, 5),
        ] {
            for _ in 0..times {
                count(ctx, which);
            }
        }
        let w = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
        (*ctx).heap_mut().decref(w).unwrap();
    }
}

/// 何もしない。
unsafe extern "C" fn nothing(_ctx: *mut std::ffi::c_void, _entry: *const u8, _argv: *mut u64) {}

#[test]
fn a_checked_run_returns_the_counters() {
    // 走らせるだけで作る物体 (ダミーなど) があるので、何もしない実行との差を見る
    let base = run_checked(nothing, &mut [0], false).unwrap().stats;
    let stats = run_checked(count_each_differently, &mut [0], false)
        .unwrap()
        .stats;
    assert_eq!(
        (
            stats.boxes,
            stats.unboxes,
            stats.unwound_frames,
            stats.reuses
        ),
        (2, 3, 4, 5)
    );
    assert_eq!(stats.allocations, base.allocations + 1);
    assert_eq!(stats.rc_decrements, base.rc_decrements + 1);
}

/// 速いモードの実行は何も数えない。
#[test]
fn a_fast_run_counts_nothing() {
    let mut argv = [0u64];
    let finished = run_with(&empty(), make_data, &mut argv, true, options(Census::Check)).unwrap();
    assert_eq!(finished.stats, RunStats::default());
}

/// 自分のスタックポインタと`stack_limit`を`argv`に書く。
unsafe extern "C" fn note_stack(ctx: *mut std::ffi::c_void, _entry: *const u8, argv: *mut u64) {
    let ctx = ctx.cast::<Ctx<Fast>>();
    let frame = stack_pointer();
    unsafe {
        *argv = frame as u64;
        *argv.add(1) = (*ctx).stack_limit() as u64;
    }
}

/// 分かれた席の設定。worker 0はrunが始めるスレッドで動く。
fn separate() -> RunConfig {
    let mut config = RunConfig::new(Clock::virtual_time());
    config.seat = Seat::Separate;
    config
}

/// runが始めたスレッドのworkerの上限は、`base`の4 MiB上にある。
#[test]
fn the_stack_limit_is_four_mebibytes_above_the_base() {
    let mut argv = [0u64; 2];
    let options = Options::default();
    run_seated(&empty(), note_stack, &mut argv, false, options, &separate()).unwrap();
    let (frame, limit) = (argv[0] as usize, argv[1] as usize);
    assert!(
        limit < frame,
        "the limit {limit:#x} is not below the frame {frame:#x}"
    );
    let margins = STACK_HARD_MARGIN + LIMIT_HEADROOM_BYTES;
    assert!(
        frame - limit <= options.stack - margins,
        "the limit {limit:#x} is too far below the frame {frame:#x}"
    );
    // 予約の底より上にあるフレーム (スレッドの始めの局所変数より上と、代役までのフレーム) の分だけ近くてよい
    const SLACK: usize = 256 << 10;
    assert!(
        frame - limit >= options.stack - margins - SLACK,
        "the limit {limit:#x} is too close to the frame {frame:#x}"
    );
    assert_eq!(STACK_HARD_MARGIN + LIMIT_HEADROOM_BYTES, 4 << 20);
}

/// 呼ぶスレッドで動くworkerの上限は、測った`base`の4 MiB上にある。
#[test]
fn a_merged_run_takes_its_limit_from_the_calling_thread() {
    let mut argv = [0u64; 2];
    run_with(&empty(), note_stack, &mut argv, false, Options::default()).unwrap();
    let (frame, limit) = (argv[0] as usize, argv[1] as usize);
    assert_eq!(CALLER_HARD_MARGIN + LIMIT_HEADROOM_BYTES, 4 << 20);
    assert!(
        limit < frame,
        "the limit {limit:#x} is not below the frame {frame:#x}"
    );
    // 上限は始めたスレッドのような1 GiBの予約からでなく、呼ぶスレッドの`SIZED`から決まる。glibcは終わったスレッドの
    // スタックを使い回し、求めた大きさの4倍までのものを渡すので、上の限りは`4 * SIZED`である
    let below = frame - limit + (4 << 20);
    const SLACK: usize = 256 << 10;
    assert!(
        (SIZED - SLACK..=4 * SIZED).contains(&below),
        "the limit {limit:#x} is {below:#x} below the frame with its margins"
    );
}

unsafe extern "C" fn panic_and_return(
    ctx: *mut std::ffi::c_void,
    _entry: *const u8,
    _argv: *mut u64,
) {
    let ctx = ctx.cast::<Ctx<Fast>>();
    // SAFETY: 代役は`run`の`enter`の中で呼ばれ、`ctx.runtime()`はそのrunの`Worker`を指す
    unsafe { park_panic(&mut *ctx, Word::UNIT) }
}

#[test]
fn a_parked_panic_left_at_the_end_is_reported() {
    let error = run_with(
        &empty(),
        panic_and_return,
        &mut [0],
        false,
        Options::default(),
    )
    .unwrap_err();
    assert_eq!(
        error,
        native_fault(RunFault::Internal("a fault is left parked at the end"))
    );
}

/// `exit`の終了コードを置かずに中断を始めて戻る。
unsafe extern "C" fn abort_without_exit(
    ctx: *mut std::ffi::c_void,
    _entry: *const u8,
    _argv: *mut u64,
) {
    let ctx = ctx.cast::<Ctx<Fast>>();
    unsafe { (*ctx).exit_abort() }.unwrap();
}

#[test]
fn an_abort_without_exit_is_an_internal_error() {
    let error = run_with(
        &empty(),
        abort_without_exit,
        &mut [0],
        false,
        Options::default(),
    )
    .unwrap_err();
    assert_eq!(
        error,
        native_fault(RunFault::Internal(
            "an abort reached the bottom of the task"
        ))
    );
}

#[test]
fn the_census_reports_a_counted_object() {
    let error = run_with(&empty(), make_data, &mut [0], false, options(Census::Check)).unwrap_err();
    assert_eq!(
        error.to_string(),
        "memory leak: objects were not freed: 1 Data"
    );
}

/// 3つのslotの物体を確かめる。文字列、大きい`int`、`float`の中身と、どれも不死であることの4つを、合っていれば1として
/// `argv[0..4]`に書く。
unsafe extern "C" fn read_slots(ctx: *mut std::ffi::c_void, _entry: *const u8, argv: *mut u64) {
    let ctx = ctx.cast::<Ctx<Fast>>();
    unsafe {
        let slots = argv.cast::<*const Word>().read();
        let word = |i: usize| *slots.add(i);
        let ctx = &mut *ctx;
        let (text, big, float) = (word(0), word(1), word(2));
        let boxed = |w: Word, kind: Kind, value: u64| {
            let heap = ctx.heap();
            heap.meta(w).map(|m| m.kind()) == Ok(kind)
                && heap.raw(w, layout::BOX_VALUE_WORD) == Ok(value)
        };
        let big_ok = boxed(big, Kind::BigInt, i64::MIN as u64);
        let float_ok = boxed(float, Kind::Float, (-0.0f64).to_bits());
        let text_ok = ctx.copy_string(text, usize::MAX).as_deref() == Ok("hello");
        *argv = u64::from(text_ok);
        *argv.add(1) = u64::from(big_ok);
        *argv.add(2) = u64::from(float_ok);
        *argv.add(3) = u64::from(
            [text, big, float]
                .iter()
                .all(|&w| ctx.heap().is_immortal(w)),
        );
    }
}

#[test]
fn data_slots_hold_immortal_objects() {
    let mut slots = [0u64; 4];
    let base = slots.as_mut_ptr();
    // 物体にしない値も同じrunで書く。マスクのslotは項目の大きさだけのRustのバッファなので、AddressSanitizerが書く
    // 範囲を確かめる
    let items = [
        MaskRow {
            effect: 2,
            keep: 0,
            skip: 1,
        },
        MaskRow {
            effect: 4,
            keep: 1,
            skip: 3,
        },
    ];
    let mut mask = vec![0u64; mask_bytes(items.len()).div_ceil(8)];
    let data = [
        DatumRow {
            kind: DATUM_STRING,
            bits: 0,
            text: Str::new("hello"),
            code: std::ptr::null(),
            slot: base,
            items: Slice::new(&[]),
        },
        DatumRow {
            kind: DATUM_BIG_INT,
            bits: i64::MIN as u64,
            text: Str::new(""),
            code: std::ptr::null(),
            slot: base.wrapping_add(1),
            items: Slice::new(&[]),
        },
        DatumRow {
            kind: DATUM_FLOAT,
            bits: (-0.0f64).to_bits(),
            text: Str::new(""),
            code: std::ptr::null(),
            slot: base.wrapping_add(2),
            items: Slice::new(&[]),
        },
        DatumRow {
            kind: DATUM_EFFECT,
            bits: 6,
            text: Str::new(""),
            code: std::ptr::null(),
            slot: base.wrapping_add(3),
            items: Slice::new(&[]),
        },
        DatumRow {
            kind: DATUM_MASK,
            bits: 0,
            text: Str::new(""),
            code: std::ptr::null(),
            slot: mask.as_mut_ptr(),
            items: Slice::new(&items),
        },
    ];
    let image = Image {
        data: Slice::new(&data),
        ..empty()
    };
    let mut argv = [0u64; 4];
    // SAFETY: `argv`は語1つ分の大きさがあり、`base`はこのテストの`slots`を指す
    unsafe { argv.as_mut_ptr().cast::<*const Word>().write(base.cast()) };
    run_with(&image, read_slots, &mut argv, false, options(Census::Check)).unwrap();
    assert_eq!(argv, [1, 1, 1, 1]);
    assert_eq!(slots[3], 6);
    // SAFETY: runが`mask`に`MaskItem`を2つ書いた
    let written = unsafe { std::slice::from_raw_parts(mask.as_ptr().cast::<MaskItem>(), 2) };
    assert_eq!(
        written,
        [
            MaskItem {
                effect: 2,
                keep: 0,
                skip: 1
            },
            MaskItem {
                effect: 4,
                keep: 1,
                skip: 3
            },
        ]
    );
}

/// 32 MiBのフレームを再帰し、降りた深さを`argv[0]`に書く。
unsafe extern "C" fn recurse(_ctx: *mut std::ffi::c_void, _entry: *const u8, argv: *mut u64) {
    let top = stack_pointer();
    let deepest = deepest_frame((32 << 20) / 4096);
    unsafe { *argv = (top - deepest) as u64 };
}

/// 深く再帰するテストは、64 MiBのworkerのスタックを明示して流す。既定の1 GiBは、ほかのすべてのテストが予約する。
/// worker 0は分かれた席のrunが始めるスレッドである。
#[test]
fn the_worker_stack_is_reserved() {
    let mut argv = [0u64];
    let options = Options {
        stack: 64 << 20,
        ..Options::default()
    };
    run_seated(&empty(), recurse, &mut argv, false, options, &separate()).unwrap();
    assert!(argv[0] >= 32 << 20, "recursed only {} bytes deep", argv[0]);
}

/// 自分のスタックポインタを含む`/proc/self/smaps`の写しを読み、その大きさ、すぐ下の写しが`---p`か、`VmFlags`が
/// `nr`を持ち`ac`を持たないかを`argv`に書く。runが終わるとスタックは外れるので、項の中で読む。
#[cfg(target_os = "linux")]
unsafe extern "C" fn note_stack_mapping(
    _ctx: *mut std::ffi::c_void,
    _entry: *const u8,
    argv: *mut u64,
) {
    let sp = stack_pointer();
    let text = std::fs::read_to_string("/proc/self/smaps").unwrap_or_default();
    // (先頭, 終わり, 権限, VmFlags)
    let mut maps: Vec<(usize, usize, String, Vec<String>)> = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let first = words.next().unwrap_or("");
        if let Some((start, end)) = first.split_once('-')
            && let (Ok(start), Ok(end)) = (
                usize::from_str_radix(start, 16),
                usize::from_str_radix(end, 16),
            )
        {
            let perms = words.next().unwrap_or("").to_string();
            maps.push((start, end, perms, Vec::new()));
        } else if first == "VmFlags:"
            && let Some(map) = maps.last_mut()
        {
            map.3 = words.map(str::to_string).collect();
        }
    }
    let Some(at) = maps.iter().position(|m| m.0 <= sp && sp < m.1) else {
        return;
    };
    let (start, end, _, flags) = &maps[at];
    let guarded = maps.iter().any(|m| m.1 == *start && m.2 == "---p");
    let uncharged = flags.iter().any(|f| f == "nr") && !flags.iter().any(|f| f == "ac");
    unsafe {
        *argv = (end - start) as u64;
        *argv.add(1) = u64::from(guarded);
        *argv.add(2) = u64::from(uncharged);
    }
}

/// runが始めるworkerのスレッドのスタックは、それぞれ自分の写しで、下にガードを持ち、コミットに数えない。数えると、
/// workerの多いプロセスのforkが`ENOMEM`で失敗しうる (docs/spec/native.mdの「安全点」)。2つのworkerを始める分かれた
/// 席のrunで、worker 0の項が自分のスタックを読む。印とガードは大きさによらないので、厳しいovercommitや小さい
/// `ulimit -v`でも始められる64 MiBのスタックで流す。
#[cfg(target_os = "linux")]
#[test]
fn a_started_worker_stack_is_reserved_without_a_charge() {
    let mut argv = [0u64; 3];
    let options = Options {
        stack: 64 << 20,
        ..Options::default()
    };
    let config = separate().with_control(Arc::new(eml_heap::Control::new(eml_heap::Limits {
        workers: 2,
        ..eml_heap::Limits::default()
    })));
    run_seated(
        &empty(),
        note_stack_mapping,
        &mut argv,
        false,
        options,
        &config,
    )
    .unwrap();
    let strict = std::fs::read_to_string("/proc/sys/vm/overcommit_memory")
        .is_ok_and(|mode| mode.trim() == "2");
    let (size, guarded, uncharged) = (argv[0] as usize, argv[1], argv[2]);
    assert!(
        size > 0 && size <= options.stack,
        "a stack mapping of {size} bytes"
    );
    assert_eq!(guarded, 1, "no PROT_NONE mapping right below the stack");
    if !strict {
        assert_eq!(uncharged, 1, "the stack is charged to the commit limit");
    }
}

mod fatal {
    use eml_heap::{Fault, HeapError};
    use eml_runtime::worker::record;
    use eml_runtime::{FATAL_RECORDED, Fatal};
    use eml_sched::error::CodeAt;

    use super::*;

    eml_runtime::entries! {
        #[allow(dead_code)]
        const SAMPLE;

        /// コードのアドレス`function` (0ならなし) と地点`site` (負ならなし) で、誤りを記録する。
        shim[Service] fn eml_t_record(ctx, function: i64, site: i64) -> i64 {
            let site = (site >= 0).then_some(site as u32);
            let at = (function != 0).then_some(CodeAt { function: function as usize, site });
            // SAFETY: このエントリは`run`の`enter`の中でだけ呼ぶ
            let fatal = unsafe { record(ctx, RunFault::Panicked("boom".to_string()), at) };
            Err::<i64, Fatal>(fatal)
        }

        shim[Service] fn eml_t_heap_error(ctx) -> i64 {
            let _ = ctx;
            Err::<i64, HeapError>(HeapError::StaleToken)
        }

        shim[Service] fn eml_t_panic(ctx) -> i64 {
            let _ = ctx;
            if std::hint::black_box(true) {
                panic!("an entry panicked on purpose");
            }
            Ok::<i64, Fatal>(0)
        }
    }

    unsafe extern "C" fn call_record(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        argv: *mut u64,
    ) {
        let ctx = ctx.cast::<Ctx<Fast>>();
        unsafe { eml_t_record(ctx, *argv as i64, *argv.add(1) as i64) };
    }

    unsafe extern "C" fn call_heap_error(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        _argv: *mut u64,
    ) {
        let ctx = ctx.cast::<Ctx<Fast>>();
        unsafe { eml_t_heap_error(ctx) };
    }

    unsafe extern "C" fn call_panic(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        _argv: *mut u64,
    ) {
        let ctx = ctx.cast::<Ctx<Fast>>();
        unsafe { eml_t_panic(ctx) };
    }

    /// 2つの関数の行の代わりのコード。中身は読まず、アドレスの範囲だけを使う。
    static CODE: [u8; 64] = [0; 64];

    fn two_functions(sites: &[SiteRow]) -> [FnRow; 2] {
        let code = CODE.as_ptr();
        [
            FnRow {
                name: Str::new("g"),
                code: code.wrapping_add(32),
                size: 32,
                sites: Slice::new(&[]),
                value: std::ptr::null_mut(),
            },
            FnRow {
                name: Str::new("f"),
                code,
                size: 16,
                sites: Slice::new(sites),
                value: std::ptr::null_mut(),
            },
        ]
    }

    fn recorded(image: &Image, function: usize, site: Option<u32>) -> RuntimeError {
        let site = site.map_or(-1i64 as u64, u64::from);
        run_with(
            image,
            call_record,
            &mut [function as u64, site],
            false,
            Options::default(),
        )
        .unwrap_err()
    }

    #[test]
    fn a_recorded_error_comes_back() {
        let files = [Str::new("dir/file.em")];
        let sites = [
            SiteRow {
                file: NO_FILE,
                line: 0,
                column: 0,
            },
            SiteRow {
                file: 0,
                line: 3,
                column: 16,
            },
        ];
        let functions = two_functions(&sites);
        let image = Image {
            functions: Slice::new(&functions),
            files: Slice::new(&files),
            ..empty()
        };
        let f = CODE.as_ptr().addr();
        assert_eq!(
            recorded(&image, f, Some(1)).to_string(),
            "panicked: boom\n  at dir/file.em:3:16"
        );
        assert_eq!(
            recorded(&image, f, Some(0)).to_string(),
            "panicked: boom in `f`"
        );
        assert_eq!(
            recorded(&image, f, None).to_string(),
            "panicked: boom in `f`"
        );
        assert_eq!(
            recorded(&image, 0, None),
            native_fault(RunFault::Panicked("boom".to_string()))
        );
        assert_eq!(FATAL_RECORDED, 3);
    }

    #[test]
    fn a_heap_error_comes_back_as_its_fault() {
        let error = run_with(
            &empty(),
            call_heap_error,
            &mut [0],
            false,
            Options::default(),
        )
        .unwrap_err();
        assert_eq!(
            error,
            native_fault(RunFault::Extern(Fault::Heap(HeapError::StaleToken)))
        );
    }

    #[test]
    fn an_entry_panic_is_an_internal_error() {
        let error =
            run_with(&empty(), call_panic, &mut [0], false, Options::default()).unwrap_err();
        assert_eq!(
            error,
            native_fault(RunFault::Internal("a runtime entry panicked"))
        );
    }

    #[test]
    fn a_code_address_finds_its_function() {
        let functions = two_functions(&[]);
        let image = Image {
            functions: Slice::new(&functions),
            ..empty()
        };
        let base = CODE.as_ptr().addr();
        let name = |address: usize| match recorded(&image, address, None) {
            RuntimeError::Fault { function, .. } => function,
            other => panic!("{other:?}"),
        };
        assert_eq!(name(base), "f");
        assert_eq!(name(base + 7), "f");
        assert_eq!(name(base + 15), "f");
        assert_eq!(name(base + 16), "<native code>");
        assert_eq!(name(base + 32), "g");
        assert_eq!(name(base + 63), "g");
        assert_eq!(name(base + 64), "<native code>");
        assert_eq!(name(base - 1), "<native code>");
    }
}
