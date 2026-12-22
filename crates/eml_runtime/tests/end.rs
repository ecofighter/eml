//! runの終わり方。止まりと、止めたworkerの誤りと、終了コードから結果を決める表の1行に1つのテスト
//! (docs/spec/native.mdの「実行の始めと終わり」)。止まりがなく、きれいに終わらなかったrun、誤りのない`Halt`、残した
//! driver、止めるビットの止まりの場所、hostの書き出しは`settle`の中でだけ起こるので、`src/run.rs`のテストの
//! module `end`が確かめる。
use std::sync::Arc;

use eml_heap::{Buffering, Fast, StdHost};
use eml_io::Clock;
use eml_runtime::image::{Census, Door, Entrances, Image, NO_EFFECT, Options, Slice};
use eml_runtime::run::run;
use eml_runtime::{Finished, HostRef, RunConfig, RunFault, RuntimeError, Seat, Thunk, entries};

use crate::run::sized;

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

/// `thunk`を入口にして、`config`の席で`host`へ書くrunを、`SIZED`の呼ぶスレッドから流す。runはcensusで終わる。
fn run_on(thunk: Thunk, config: &RunConfig, host: HostRef) -> Result<Finished, RuntimeError> {
    sized(|| {
        let mut argv = [0u64];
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
        let options = Options {
            census: Census::Check,
            ..Options::default()
        };
        // SAFETY: `image`の表は空でこの呼び出しの間生きていて、代役のthunkは`argv`の中と自分の`Ctx`だけを読み書きする
        unsafe {
            run::<Fast>(
                &eml_runtime::loads::Loads::one(&empty()),
                &entrances,
                config,
                host,
                options,
                None,
            )
        }
    })
}

fn native_fault(fault: RunFault) -> RuntimeError {
    RuntimeError::Fault {
        fault,
        function: "<native code>".to_string(),
        at: None,
        trace: None,
    }
}

/// 数える物体を1つ作り、手放さずに残す。
///
/// # Safety
/// `ctx`は、runが`eml_enter`に渡した`Ctx<Fast>`である。
unsafe fn leak_data(ctx: *mut std::ffi::c_void) {
    let ctx = ctx.cast::<eml_heap::Ctx<Fast>>();
    // SAFETY: 呼ぶ側の約束。作った物体の参照は捨てる
    let _ = unsafe { (*ctx).heap_mut().alloc_data(0, 0, 0, false) };
}

unsafe extern "C" fn leaking(ctx: *mut std::ffi::c_void, _entry: *const u8, _argv: *mut u64) {
    // SAFETY: runの`eml_enter`の中である
    unsafe { leak_data(ctx) };
}

unsafe extern "C" fn nothing(_ctx: *mut std::ffi::c_void, _entry: *const u8, _argv: *mut u64) {}

fn separate() -> RunConfig {
    let mut config = RunConfig::new(Clock::virtual_time());
    config.seat = Seat::Separate;
    config
}

/// 表の1行目: 止まりのないrunは成功で、終わりの検査はworkerのヒープを見る。分かれた席のworker 0のヒープに残した
/// 物体も漏れとして報告する。
#[test]
fn a_run_without_a_stop_checks_its_heaps() {
    let finished = run_on(nothing, &separate(), host()).unwrap();
    assert_eq!((finished.exit, finished.workers), (None, 0));
    assert_eq!(
        run_on(leaking, &separate(), host())
            .unwrap_err()
            .to_string(),
        "memory leak: objects were not freed: 1 Data"
    );
}

/// 物体を残してから、`exit 3`の行で中断を始めて戻る。
unsafe extern "C" fn leak_and_exit(ctx: *mut std::ffi::c_void, _entry: *const u8, _argv: *mut u64) {
    let exit = entries::<Fast>()
        .find(|entry| entry.symbol == "eml_x_Exit")
        .expect("the exit row");
    // SAFETY: 記述子の行は、その関数のアドレスと、`ctx`と終了コードを取る型を持つ。runの`eml_enter`の中である
    unsafe {
        leak_data(ctx);
        let exit = std::mem::transmute::<*const u8, unsafe extern "C" fn(*mut std::ffi::c_void, i64)>(
            (exit.address)(),
        );
        exit(ctx, 3);
    }
}

/// 表の4行目: 誤りなく止まったworkerと終了コードのrunは、その終了コードで成功し、終わりの検査をしない。
#[test]
fn an_exit_ends_the_run_without_a_check() {
    let finished = run_on(
        leak_and_exit,
        &RunConfig::new(Clock::virtual_time()),
        host(),
    )
    .unwrap();
    assert_eq!(finished.exit, Some(3));
}

/// 表の6行目: スケジューラ自身の理由の止まりは、`<native code>`を名指す誤りである。runの前に立てた止めるビットは、
/// ループが根の項を開く前に読む。
#[test]
fn a_stop_of_the_scheduler_names_native_code() {
    let config = RunConfig::new(Clock::virtual_time());
    config.control.interrupt();
    assert_eq!(
        run_on(leaking, &config, host()),
        Err(native_fault(RunFault::Stopped(eml_heap::Stop::Interrupted)))
    );
}

/// 項を誤りで止めるrun。`fatal::`の下に置く (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
mod fatal {
    use std::io;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use eml_heap::{Host, Opened, Stream};
    use eml_runtime::Fatal;

    use super::*;

    eml_runtime::entries! {
        #[allow(dead_code)]
        const PANICS;

        shim[Service] fn eml_t_end_panic(ctx) -> i64 {
            let _ = ctx;
            if std::hint::black_box(true) {
                panic!("a test entry panics");
            }
            Ok::<i64, Fatal>(0)
        }
    }

    /// `exit`の終了コードを置かずに中断を始めて戻る。物体も1つ残す。
    unsafe extern "C" fn leak_and_abort(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        _argv: *mut u64,
    ) {
        // SAFETY: runの`eml_enter`の中である
        unsafe {
            leak_data(ctx);
            (*ctx.cast::<eml_heap::Ctx<Fast>>()).exit_abort().unwrap();
        }
    }

    /// 表の3行目: 止めたworkerの誤りがrunの誤りで、終わりの検査はしない。残した物体は漏れとして報告しない。
    #[test]
    fn the_halting_workers_error_is_the_runs() {
        assert_eq!(
            run_on(
                leak_and_abort,
                &RunConfig::new(Clock::virtual_time()),
                host()
            ),
            Err(native_fault(RunFault::Internal(
                "an abort reached the bottom of the task"
            )))
        );
    }

    /// 破棄処理で`DROPS`に1を足す`Foreign`の値。
    struct Counted;

    static DROPS: AtomicUsize = AtomicUsize::new(0);

    impl Drop for Counted {
        fn drop(&mut self) {
            DROPS.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// `flush`の回数を数え、ほかには何もしないhost。
    struct Flushes(Arc<AtomicUsize>);

    impl Host for Flushes {
        fn write_line(&self, _stream: Stream, _line: &str) -> io::Result<()> {
            Ok(())
        }

        fn write(&self, _stream: Stream, _bytes: &[u8]) -> io::Result<()> {
            Ok(())
        }

        fn flush(&self) -> io::Result<()> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }

        fn open(&self, _path: &str) -> io::Result<Opened> {
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    /// `Foreign`の物体を1つヒープに残してから、panicするエントリを呼ぶ。
    unsafe extern "C" fn leave_a_foreign_and_panic(
        ctx: *mut std::ffi::c_void,
        _entry: *const u8,
        _argv: *mut u64,
    ) {
        let ctx = ctx.cast::<eml_heap::Ctx<Fast>>();
        // SAFETY: runの`eml_enter`の中で、物体の語はデストラクタを持たない。エントリは`eml_fatal`で切る
        unsafe {
            let _ = (*ctx).heap_mut().alloc_foreign(Counted, false);
            eml_t_end_panic(ctx);
        }
    }

    /// エントリがpanicしたworkerの`Ctx`は、runの終わりが漏らす。その`Ctx`は使わず、ヒープを落とさないので、その中の
    /// `Foreign`の物体の破棄処理は走らない。runはhostを1回だけ書き出す (docs/spec/native.mdの「実行の始めと終わり」)。
    #[test]
    fn an_entry_panic_reads_nothing() {
        let flushes = Arc::new(AtomicUsize::new(0));
        let host = HostRef::new(Arc::new(Flushes(Arc::clone(&flushes))));
        assert_eq!(
            run_on(
                leave_a_foreign_and_panic,
                &RunConfig::new(Clock::virtual_time()),
                host
            ),
            Err(native_fault(RunFault::Internal("a runtime entry panicked")))
        );
        assert_eq!(flushes.load(Ordering::Relaxed), 1);
        assert_eq!(DROPS.load(Ordering::Relaxed), 0);
    }

    /// 書いたものを`flush`まで持ち、`flush`で書いたものの列に移して、`flush`の回数を数えるhost。
    #[derive(Default)]
    struct Buffered {
        held: Mutex<Vec<u8>>,
        written: Mutex<Vec<u8>>,
        flushes: AtomicUsize,
    }

    impl Host for Buffered {
        fn write_line(&self, stream: Stream, line: &str) -> io::Result<()> {
            self.write(stream, format!("{line}\n").as_bytes())
        }

        fn write(&self, _stream: Stream, bytes: &[u8]) -> io::Result<()> {
            self.held.lock().unwrap().extend_from_slice(bytes);
            Ok(())
        }

        fn flush(&self) -> io::Result<()> {
            self.flushes.fetch_add(1, Ordering::Relaxed);
            let held = std::mem::take(&mut *self.held.lock().unwrap());
            self.written.lock().unwrap().extend_from_slice(&held);
            Ok(())
        }

        fn open(&self, _path: &str) -> io::Result<Opened> {
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    /// 1行を書き、書き出さずに、`Foreign`の物体を残してpanicするエントリを呼ぶ。
    unsafe extern "C" fn print_and_panic(
        ctx: *mut std::ffi::c_void,
        entry: *const u8,
        argv: *mut u64,
    ) {
        let typed = ctx.cast::<eml_heap::Ctx<Fast>>();
        // SAFETY: runの`eml_enter`の中で、作った文字列の参照は`println`に渡す
        unsafe {
            let line = (*typed).heap_mut().alloc_string("buffered");
            (*typed).println(Stream::Out, line).unwrap();
            leave_a_foreign_and_panic(ctx, entry, argv);
        }
    }

    /// 分かれた席でも、panicしたworkerの`Ctx`は使わず、そのヒープの`Foreign`の破棄処理は走らない。そのworkerが書いて
    /// hostがまとめて持つ出力は、runがhostを1回書き出すときに書かれる (docs/spec/native.mdの「実行の始めと終わり」)。
    #[test]
    fn a_panicked_workers_output_is_written_by_the_runs_flush() {
        let buffered = Arc::new(Buffered::default());
        let host = HostRef::new(Arc::clone(&buffered) as Arc<dyn Host>);
        assert_eq!(
            run_on(print_and_panic, &separate(), host),
            Err(native_fault(RunFault::Internal("a runtime entry panicked")))
        );
        assert_eq!(*buffered.written.lock().unwrap(), b"buffered\n");
        assert_eq!(buffered.flushes.load(Ordering::Relaxed), 1);
        assert_eq!(DROPS.load(Ordering::Relaxed), 0);
    }

    /// 合わせた席でただ1つのworkerのエントリがpanicしても、そのworkerが書いてhostがまとめて持つ出力は、runがhostを
    /// 1回書き出すときに書かれる。そのヒープの`Foreign`の破棄処理は走らない。
    #[test]
    fn a_run_whose_every_worker_panicked_writes_its_output() {
        let buffered = Arc::new(Buffered::default());
        let host = HostRef::new(Arc::clone(&buffered) as Arc<dyn Host>);
        assert_eq!(
            run_on(
                print_and_panic,
                &RunConfig::new(Clock::virtual_time()),
                host
            ),
            Err(native_fault(RunFault::Internal("a runtime entry panicked")))
        );
        assert_eq!(*buffered.written.lock().unwrap(), b"buffered\n");
        assert_eq!(buffered.flushes.load(Ordering::Relaxed), 1);
        assert_eq!(DROPS.load(Ordering::Relaxed), 0);
    }
}
