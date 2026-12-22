//! 実行系のサービスのテスト。生成したコードの代役はRustの`extern "C"`の関数で、`run`を通して呼ぶ。サービスは`run`が
//! 入ったコードからだけ呼べるためである (docs/spec/native.mdの「安全点」)。`eml_enter`を通るので、Miriでは流さない
//! (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
#![cfg(not(miri))]
use std::sync::Arc;

use eml_heap::{Buffering, CTX_FAULT, Checked, Control, Ctx, Fast, Mode, StdHost, Word};
use eml_io::Clock;
use eml_runtime::image::{CAUSE_PURE, NO_FILE, RAISE_BOTTOM, at_word};
use eml_runtime::image::{
    Door, ENTRY_AT, Entrances, FnRow, Image, NO_EFFECT, Options, RAISE_NONE, SiteRow, Slice, Str,
};
use eml_runtime::worker::park_panic;
use eml_runtime::{
    Finished, HostRef, RunConfig, RunFault, RuntimeError, Thunk, eml_rt_failed, eml_rt_safepoint,
};

fn host() -> HostRef {
    HostRef::new(Arc::new(StdHost::new(
        Box::new(std::io::sink()),
        Box::new(std::io::sink()),
        std::path::PathBuf::new(),
        Buffering::Block,
    )))
}

/// 関数`f`の行の代わりのコード。中身は読まず、アドレスの範囲だけを使う。
static CODE: [u8; 16] = [0; 16];

fn code() -> u64 {
    CODE.as_ptr().addr() as u64
}

/// `sites`を地点に持つ関数`f`だけのプログラムを、`thunk`を入口にして走らせる。
fn run_f(sites: &[SiteRow], thunk: Thunk, argv: &mut [u64]) -> Result<Finished, RuntimeError> {
    crate::run::sized(|| run_f_here(sites, thunk, argv))
}

fn run_f_here(sites: &[SiteRow], thunk: Thunk, argv: &mut [u64]) -> Result<Finished, RuntimeError> {
    run_f_seated::<Fast>(sites, thunk, argv, &RunConfig::new(Clock::virtual_time()))
}

/// `run_f_here`を`config`の席で、モード`M`で走らせる。
fn run_f_seated<M: eml_runtime::mode::Engine>(
    sites: &[SiteRow],
    thunk: Thunk,
    argv: &mut [u64],
    config: &RunConfig,
) -> Result<Finished, RuntimeError> {
    let files = [Str::new("dir/file.em")];
    let functions = [FnRow {
        name: Str::new("f"),
        code: CODE.as_ptr(),
        size: CODE.len() as u32,
        sites: Slice::new(sites),
        value: std::ptr::null_mut(),
    }];
    let image = Image {
        functions: Slice::new(&functions),
        files: Slice::new(&files),
        data: Slice::new(&[]),
        paps: Slice::new(&[]),
        entries: Slice::new(&[]),
        c: Slice::new(&[]),
        panic_effect: NO_EFFECT,
        io_effect: NO_EFFECT,
    };
    let entrances = Entrances {
        main: Door {
            thunk,
            code: std::ptr::null(),
            params: 0,
        },
        argv: argv.as_mut_ptr(),
        result_rc: false,
        shown: None,
        root_result: None,
        start: None,
        resume: None,
        resume_io: None,
        job: None,
    };
    let options = Options::default();
    // SAFETY: `image`の表はこの呼び出しの間生きていて、代役のthunkは`argv`の中だけを読み書きする
    unsafe {
        eml_runtime::run::run::<M>(
            &eml_runtime::loads::Loads::one(&image),
            &entrances,
            config,
            host(),
            options,
            None,
        )
    }
}

fn control(ctx: *mut Ctx<Fast>) -> Arc<Control> {
    // SAFETY: 代役は生きている`Ctx`を受ける
    Arc::clone(unsafe { (*ctx).heap() }.control())
}

/// workerに知らせを求めてから失敗を起こしうる入口の安全点 (`ENTRY_AT`) を通り、その結果と、後のworkerの語を
/// `argv[0..2]`に書く。サービスは致命的な
/// 誤りで戻らないことがあるので、デストラクタを持つ値をまたいで呼ばない (docs/spec/native.md の「`eml_fatal`」)。
unsafe extern "C" fn notice_then_safepoint(
    ctx: *mut std::ffi::c_void,
    _entry: *const u8,
    argv: *mut u64,
) {
    let ctx = ctx.cast::<Ctx<Fast>>();
    control(ctx).notice(0);
    let mut out = [Word::from_bits(0); 4];
    unsafe {
        *argv = eml_rt_failed(ctx, *argv as i64, ENTRY_AT, out.as_mut_ptr()) as u64;
        *argv.add(1) = u64::from(control(ctx).worker_bits(0));
    }
}

#[test]
fn a_notice_is_taken_and_the_run_continues() {
    let mut argv = [code(), u64::MAX];
    run_f(&[], notice_then_safepoint, &mut argv).unwrap();
    assert_eq!(argv, [RAISE_NONE as u64, 0]);
}

fn fault_in_f(fault: RunFault) -> RuntimeError {
    RuntimeError::Fault {
        fault,
        function: "f".to_string(),
        at: None,
        trace: None,
    }
}

/// 内部の誤り、driverの誤り、ヒープの誤りは壊れた誤りで、算術の失敗と漏れは壊れた誤りではない
/// (docs/spec/lir.mdの「追記」)。
#[test]
fn a_broken_error_is_a_heap_or_internal_fault() {
    use eml_heap::{ArithFault, Fault, HeapError};
    assert!(fault_in_f(RunFault::Internal("x")).is_broken());
    assert!(fault_in_f(RunFault::Driver("x".to_string())).is_broken());
    assert!(fault_in_f(RunFault::Extern(Fault::Heap(HeapError::UseAfterFree))).is_broken());
    assert!(!fault_in_f(RunFault::Extern(Fault::Arith(ArithFault::DivisionByZero))).is_broken());
    assert!(!RuntimeError::Leak(Vec::new()).is_broken());
}

/// 中身をエンジンが持つ失敗の後は、ヒープを信用できない。
#[test]
fn an_engine_held_failure_is_broken() {
    assert!(fault_in_f(RunFault::Extern(eml_heap::Fault::Engine)).is_broken());
}

/// 位置のある地点0と、位置のない地点1。
const SITES: [SiteRow; 2] = [
    SiteRow {
        file: 0,
        line: 3,
        column: 16,
    },
    SiteRow {
        file: NO_FILE,
        line: 0,
        column: 0,
    },
];

fn fault_word<M: Mode>(ctx: *mut Ctx<M>) -> u64 {
    // SAFETY: `CTX_FAULT`は`Ctx`の中の語の位置である
    unsafe { ctx.cast::<u8>().add(CTX_FAULT).cast::<u64>().read() }
}

/// 不死でない生きている物体の数。
fn mortal_objects<M: Mode>(ctx: *mut Ctx<M>) -> u64 {
    // SAFETY: 代役は生きている`Ctx`を受け、数える間、ほかに借用はない
    unsafe {
        (*ctx).reclaim();
        let heap = (*ctx).heap_mut();
        let live = heap.live_objects();
        live.into_iter().filter(|&w| !heap.is_immortal(w)).count() as u64
    }
}

/// panicのメッセージを置き、地点0で失敗を上げる。置く前と上げた後のfaultの語を`argv[1]`と`argv[2]`に、サービスの類を
/// `argv[3]`に、置いた後と上げた後の生きている物体の数を`argv[4]`と`argv[5]`に書き、中断が進んでいれば`argv[6]`を1にする。
unsafe extern "C" fn panic_and_raise<M: Mode>(
    ctx: *mut std::ffi::c_void,
    _entry: *const u8,
    argv: *mut u64,
) {
    let ctx = ctx.cast::<Ctx<M>>();
    unsafe {
        let message = (*ctx).heap_mut().alloc_string("oh no");
        park_panic(&mut *ctx, message);
        *argv.add(1) = fault_word(ctx);
        *argv.add(4) = mortal_objects(ctx);
        let mut out = [Word::from_bits(0); 4];
        let class = eml_rt_failed(ctx, *argv as i64, at_word(0, CAUSE_PURE), out.as_mut_ptr());
        *argv.add(2) = fault_word(ctx);
        *argv.add(3) = class as u64;
        *argv.add(5) = mortal_objects(ctx);
        *argv.add(6) = u64::from((*ctx).yielding() != 0);
    }
}

/// 捕まえるハンドラのない`Panic`は、上げた所で記録せず、底までの中断を始める。サービスは`RAISE_BOTTOM`を返し、
/// メッセージの語は底まで残る。根の項の底がそれを上げた位置の誤りにし、語を手放す (docs/spec/native.mdの
/// 「externの失敗」)。致命的な誤りの道を通らないので`fatal`の外に置き、AddressSanitizerの漏れの検出の下で流す
/// (docs/implementation/testing.mdの「AddressSanitizer」)。どちらのモードでも流し、検査モードでは、語を2回手放せば
/// ヒープの誤りになって文が変わる。底がちょうど1回手放すことは、`eml_runtime`の単体テスト
/// `exec::tests::the_bottom_releases_the_panic_message_once`が生きている物体の数で確かめる。
#[test]
fn a_parked_panic_reports_its_text() {
    fn check<M: eml_runtime::mode::Engine>() {
        let mut argv = [code(), 0, u64::MAX, 0, 0, 0, 0];
        let error = crate::run::sized(|| {
            run_f_seated::<M>(
                &SITES,
                panic_and_raise::<M>,
                &mut argv,
                &RunConfig::new(Clock::virtual_time()),
            )
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "panicked: oh no\n  at dir/file.em:3:16");
        assert_ne!(argv[1], 0, "the fault word before the service");
        assert_eq!(argv[2], 0, "the fault word after the service");
        assert_eq!(argv[3], RAISE_BOTTOM as u64);
        assert_eq!(
            (argv[4], argv[5]),
            (1, 1),
            "the live objects before and after the service"
        );
        assert_eq!(argv[6], 1, "the abort is in flight");
    }
    check::<Fast>();
    check::<Checked>();
}

/// panicのメッセージを置き、`out[0]`に`argv[1]`の選ぶ偽のフレームの語を置いてから、地点0で捕まえない失敗を上げる。
/// 0は0、1は1、2は`usize::MAX`、3は`out`そのもののアドレス、4は0で埋めた局所の配列のアドレスである。
unsafe extern "C" fn raise_with_forged_frame(
    ctx: *mut std::ffi::c_void,
    _entry: *const u8,
    argv: *mut u64,
) {
    let ctx = ctx.cast::<Ctx<Checked>>();
    let decoy = std::hint::black_box([0usize; 4]);
    let mut out = [Word::from_bits(0); 4];
    unsafe {
        let message = (*ctx).heap_mut().alloc_string("oh no");
        park_panic(&mut *ctx, message);
        let frame = match *argv.add(1) {
            0 => 0,
            1 => 1,
            2 => usize::MAX,
            3 => out.as_ptr().addr(),
            _ => decoy.as_ptr().addr(),
        };
        out[0] = Word::from_bits(frame);
        eml_rt_failed(ctx, *argv as i64, at_word(0, CAUSE_PURE), out.as_mut_ptr());
    }
    std::hint::black_box(&decoy);
}

/// 検査モードのサービスは、入ったときの`out[0]`をフレームポインタとして読む。どんな値でも未定義の動作にならず、
/// フレームの記録を指さない値は何も記録しない (docs/spec/native.mdの「バックトレース」)。
#[test]
fn a_forged_frame_word_records_no_trace() {
    for choice in 0..5u64 {
        let mut argv = [code(), choice];
        let error = crate::run::sized(|| {
            run_f_seated::<Checked>(
                &SITES,
                raise_with_forged_frame,
                &mut argv,
                &RunConfig::new(Clock::virtual_time()),
            )
        })
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "panicked: oh no\n  at dir/file.em:3:16",
            "choice {choice}"
        );
        assert!(
            matches!(error, RuntimeError::Fault { trace: None, .. }),
            "choice {choice}: {error:?}"
        );
        assert_eq!(error.backtrace(), None);
    }
}

mod fatal {
    use eml_heap::{ArithFault, Fault};
    use eml_runtime::RunFault;
    use eml_runtime::image::{CAUSE_OVERFLOW, CAUSE_ZERO};

    use std::sync::atomic::{AtomicBool, Ordering};

    use eml_runtime::Seat;

    use super::*;

    /// 割り込みを立ててから安全点を通る。
    unsafe extern "C" fn interrupt_then_safepoint(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        argv: *mut u64,
    ) {
        let ctx = ctx.cast::<Ctx<Fast>>();
        control(ctx).interrupt();
        unsafe { eml_rt_safepoint(ctx, *argv as i64) };
    }

    #[test]
    fn a_stop_bit_is_fatal_with_the_function() {
        let error = run_f(&[], interrupt_then_safepoint, &mut [code()]).unwrap_err();
        assert_eq!(error.to_string(), "interrupted in `f`");
        assert!(error.interrupted());
    }

    /// `argv[1]`の`AtomicBool`を立ててから、止めるビットが立つまで安全点を回る。安全点は止めるビットを読むと、
    /// 致命的な誤りで戻らない。
    unsafe extern "C" fn spin_on_the_safepoint(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        argv: *mut u64,
    ) {
        let ctx = ctx.cast::<Ctx<Fast>>();
        unsafe {
            let started = &*std::ptr::with_exposed_provenance::<AtomicBool>(*argv.add(1) as usize);
            started.store(true, Ordering::Relaxed);
            loop {
                eml_rt_safepoint(ctx, *argv as i64);
                std::hint::spin_loop();
            }
        }
    }

    /// 落とすときに、持っている`AtomicBool`を立てる。
    struct Done<'a>(&'a AtomicBool);

    impl Drop for Done<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    /// 分かれた席では、ほかのスレッドが立てた割り込みを、メインのworkerのループが先に記録しうる。それでも誤りは、
    /// 安全点で止まったworker 0の関数を名指す (docs/spec/native.mdの「実行の始めと終わり」)。
    #[test]
    fn an_interrupt_in_a_separate_run_names_the_function() {
        let mut config = RunConfig::new(Clock::virtual_time());
        config.seat = Seat::Separate;
        let (started, done) = (AtomicBool::new(false), AtomicBool::new(false));
        let error = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !started.load(Ordering::Relaxed) {
                    if done.load(Ordering::Relaxed) {
                        return;
                    }
                    std::hint::spin_loop();
                }
                config.control.interrupt();
            });
            // runがpanicで抜けたときも、割り込みを待つスレッドを終わらせる。そうしなければ、失敗は終わらない`thread::scope`として現れる
            let _done = Done(&done);
            let mut argv = [code(), (&raw const started).expose_provenance() as u64];
            run_f_seated::<Fast>(&[], spin_on_the_safepoint, &mut argv, &config)
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "interrupted in `f`");
    }

    /// 0で割ったfaultを置き、`argv[0]`の関数の地点`argv[1]`で失敗を上げる。
    unsafe extern "C" fn divide_by_zero(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        argv: *mut u64,
    ) {
        let ctx = ctx.cast::<Ctx<Fast>>();
        unsafe {
            let _ = (*ctx).set_fault(Fault::Arith(ArithFault::DivisionByZero));
            let mut out = [Word::from_bits(0); 4];
            let at = at_word(*argv.add(1) as u32, CAUSE_PURE);
            eml_rt_failed(ctx, *argv as i64, at, out.as_mut_ptr());
        }
    }

    fn divided_at(site: u32) -> String {
        run_f(&SITES, divide_by_zero, &mut [code(), site as u64])
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn a_parked_fault_is_reported_at_its_site() {
        assert_eq!(divided_at(0), "division by zero\n  at dir/file.em:3:16");
    }

    /// 位置のない地点は、関数を名指す。
    #[test]
    fn a_site_without_a_position_names_the_function() {
        assert_eq!(divided_at(1), "division by zero in `f`");
    }

    /// 何も置かずに、地点0で`argv[1]`の原因の失敗を上げる。
    unsafe extern "C" fn arith_cause(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        argv: *mut u64,
    ) {
        let ctx = ctx.cast::<Ctx<Fast>>();
        unsafe {
            let mut out = [Word::from_bits(0); 4];
            let at = at_word(0, *argv.add(1) as i64);
            eml_rt_failed(ctx, *argv as i64, at, out.as_mut_ptr());
        }
    }

    /// 算術の原因では、サービスが算術の失敗を自分で置いて上げる。
    #[test]
    fn an_arithmetic_cause_parks_its_fault() {
        let fail = |cause: i64| {
            run_f(&SITES, arith_cause, &mut [code(), cause as u64])
                .unwrap_err()
                .to_string()
        };
        assert_eq!(fail(CAUSE_ZERO), "division by zero\n  at dir/file.em:3:16");
        assert_eq!(
            fail(CAUSE_OVERFLOW),
            "integer overflow\n  at dir/file.em:3:16"
        );
    }

    /// 底までの中断を始めてから、0で割った失敗を地点0で上げる。
    unsafe extern "C" fn raise_while_aborting(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        argv: *mut u64,
    ) {
        let ctx = ctx.cast::<Ctx<Fast>>();
        let mut out = [Word::from_bits(0); 4];
        unsafe {
            (*ctx).exit_abort().unwrap();
            eml_rt_failed(ctx, *argv as i64, at_word(0, CAUSE_ZERO), out.as_mut_ptr());
        }
    }

    /// 中断の途中で上げた失敗は、どのビルドでも同じ内部の誤りで、上げた地点の位置を持つ。底までの中断の理由も、節の
    /// yieldも上書きしない (docs/spec/native.mdの「externの失敗」)。
    #[test]
    fn a_raise_during_an_abort_is_an_internal_error() {
        let error = run_f(&SITES, raise_while_aborting, &mut [code()]).unwrap_err();
        assert_eq!(
            error.to_string(),
            "internal error: a failure is raised while a yield is in flight\n  at dir/file.em:3:16"
        );
    }

    /// 何も置かずに失敗を上げる。
    unsafe extern "C" fn raise_nothing(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        argv: *mut u64,
    ) {
        let ctx = ctx.cast::<Ctx<Fast>>();
        let mut out = [Word::from_bits(0); 4];
        unsafe { eml_rt_failed(ctx, *argv as i64, at_word(0, CAUSE_PURE), out.as_mut_ptr()) };
    }

    #[test]
    fn a_raise_with_nothing_parked_is_an_internal_error() {
        let error = run_f(&SITES, raise_nothing, &mut [code()]).unwrap_err();
        assert!(matches!(
            &error,
            RuntimeError::Fault {
                fault: RunFault::Internal("a failure was raised with nothing parked"),
                function,
                at: Some(_),
                ..
            } if function == "f"
        ));
        assert!(error.is_broken());
    }
}
