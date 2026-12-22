//! 呼ぶスレッドのスタックの範囲 (docs/spec/native.mdの「安全点」)。
#![allow(unsafe_code)]

use crate::arch;

/// 呼ぶスレッドのスタックの最も低いアドレス`base`と、今のスタックポインタ`top`の組。OSが答えないときと、`base`が`top`より
/// 下にないときは`None`である。
pub(crate) fn caller() -> Option<(usize, usize)> {
    let top = arch::stack_pointer();
    let base = lowest(top)?;
    (base < top).then_some((base, top))
}

/// プロセスの最初のスレッドで、`base`を`top`からこれより下に置かない。glibcはこのスレッドの大きさにスタックのrlimitを
/// 報告し、その`base`はスタックが伸びられる所より下にありうるためである。8 MiBはrlimitの既定の値である。
#[cfg(target_os = "linux")]
const FIRST_THREAD_STACK: usize = 8 << 20;

#[cfg(target_os = "linux")]
fn lowest(top: usize) -> Option<usize> {
    let mut attr = std::mem::MaybeUninit::<libc::pthread_attr_t>::uninit();
    // SAFETY: `pthread_self`は呼ぶスレッドのもので、`attr`は書ける場所を指す。`pthread_getattr_np`は0を返したときだけ
    // `attr`を初期化する
    if unsafe { libc::pthread_getattr_np(libc::pthread_self(), attr.as_mut_ptr()) } != 0 {
        return None;
    }
    let mut addr = std::ptr::null_mut();
    let mut size = 0;
    // SAFETY: `attr`は上の呼び出しが初期化し、まだ落としていない。2つの出力のポインタは、この関数の局所変数を指す
    let got = unsafe { libc::pthread_attr_getstack(attr.as_ptr(), &mut addr, &mut size) };
    // SAFETY: `attr`は初期化してあり、落とすのはここの1回だけで、この後は読まない
    unsafe { libc::pthread_attr_destroy(attr.as_mut_ptr()) };
    if got != 0 {
        return None;
    }
    let base = addr.addr();
    // SAFETY: どちらも引数を取らず、呼ぶ側に何も求めない
    let first = unsafe { libc::gettid() == libc::getpid() };
    Some(if first {
        base.max(top.saturating_sub(FIRST_THREAD_STACK))
    } else {
        base
    })
}

#[cfg(target_os = "macos")]
fn lowest(_top: usize) -> Option<usize> {
    // SAFETY: どちらも呼ぶスレッドの`pthread_self`を取り、そのスレッドの記録を読むだけである。スタックの最も高い
    // アドレスと大きさを返す
    let (high, size) = unsafe {
        let me = libc::pthread_self();
        (
            libc::pthread_get_stackaddr_np(me),
            libc::pthread_get_stacksize_np(me),
        )
    };
    high.addr().checked_sub(size)
}

#[cfg(windows)]
fn lowest(_top: usize) -> Option<usize> {
    let (mut low, mut high) = (0usize, 0usize);
    // SAFETY: 2つの出力のポインタは、この関数の局所変数を指す。呼び出しは呼ぶスレッドのスタックの範囲を書くだけである
    unsafe {
        windows_sys::Win32::System::Threading::GetCurrentThreadStackLimits(&mut low, &mut high)
    };
    Some(low)
}

/// ほかのOSでは範囲を求めない。
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn lowest(_top: usize) -> Option<usize> {
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::caller;
    use crate::arch;
    use eml_io::Clock;

    /// `f`を16 MiBのスタックのスレッドで呼ぶ。分かれた席のメインのworkerは呼ぶスレッドで動き、最初の項でそのスタックを
    /// 測って、4 MiB以下ならrunを止める。だから固定したタスクを始めるテストは、ここでrunを呼ぶ
    /// (docs/spec/native.mdの「メインのworker」)。代役のrunだけが使うので、Miriでは組まない。
    #[cfg(not(miri))]
    pub(crate) fn on_a_large_thread<R: Send>(f: impl FnOnce() -> R + Send) -> R {
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn_scoped(scope, f)
                .unwrap()
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        })
    }

    /// `caller`の組が、呼んだ所のスタックポインタを挟むことを確かめ、組の幅を返す。
    fn check_here() -> usize {
        let here = arch::stack_pointer();
        let (base, top) = caller().expect("the calling thread's stack is known");
        assert!(base < top, "base {base:#x} is not below top {top:#x}");
        assert!(top <= here, "top {top:#x} is above the caller's {here:#x}");
        top - base
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri does not run inline assembly")]
    fn the_caller_pair_brackets_the_stack_pointer() {
        check_here();
        // 上の限りが`SIZE`でなく`4 * SIZE`なのは、glibcが終わったスレッドのスタックを取っておき、求めた大きさの4倍までの
        // ものを渡して、その大きさを報告するためである。`4 * SIZE`は16 MiBより小さくし、16 MiB低すぎる`base`を見逃さない
        const SIZE: usize = 2 << 20;
        let width = std::thread::Builder::new()
            .stack_size(SIZE)
            .spawn(check_here)
            .unwrap()
            .join()
            .unwrap();
        assert!(
            SIZE / 2 < width && width <= 4 * SIZE,
            "the pair is {width:#x} wide on a thread of {SIZE:#x}"
        );
    }

    /// 代役の入口。呼ばれたら`argv[0]`に1を書く。
    unsafe extern "C" fn mark(_ctx: *mut std::ffi::c_void, _entry: *const u8, argv: *mut u64) {
        // SAFETY: `argv`はテストの語を指す
        unsafe { *argv = 1 };
    }

    /// 合わせた席のrunを、4 MiBより小さいスタックの呼ぶスレッドから始める。runはどのコードも動かさずに断る。
    #[test]
    #[cfg_attr(miri, ignore = "Miri does not run inline assembly")]
    fn a_small_calling_thread_refuses_a_merged_run() {
        use std::sync::Arc;

        use eml_heap::{Buffering, Fast, HostRef, StdHost};
        use eml_sched::config::RunConfig;
        use eml_sched::error::{RunFault, RuntimeError};

        use crate::image::{Door, Entrances, Image, NO_EFFECT, Options, Slice};
        use crate::run::{TOO_SMALL, run};
        use crate::worker::NATIVE_CODE;

        // glibcは求めた大きさの4倍までのスタックを渡すので、1 MiBを求めれば4 MiBを超えない
        const SIZE: usize = 1 << 20;
        let (ran, result) = std::thread::Builder::new()
            .stack_size(SIZE)
            .spawn(|| {
                let image = Image {
                    functions: Slice::new(&[]),
                    files: Slice::new(&[]),
                    data: Slice::new(&[]),
                    paps: Slice::new(&[]),
                    entries: Slice::new(&[]),
                    c: Slice::new(&[]),
                    panic_effect: NO_EFFECT,
                    io_effect: NO_EFFECT,
                };
                let mut argv = [0u64];
                let entrances = Entrances {
                    main: Door {
                        thunk: mark,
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
                let host = HostRef::new(Arc::new(StdHost::new(
                    Box::new(std::io::sink()),
                    Box::new(std::io::sink()),
                    std::path::PathBuf::new(),
                    Buffering::Block,
                )));
                // SAFETY: `image`の表は空で、代役は`argv`だけを書く
                let result = unsafe {
                    run::<Fast>(
                        &crate::loads::Loads::one(&image),
                        &entrances,
                        &RunConfig::new(Clock::virtual_time()),
                        host,
                        Options::default(),
                        None,
                    )
                };
                (argv[0], result)
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(ran, 0, "the entry ran on a small calling thread");
        assert_eq!(
            result,
            Err(RuntimeError::Fault {
                fault: RunFault::Internal(TOO_SMALL),
                function: NATIVE_CODE.to_string(),
                at: None,
                trace: None,
            })
        );
    }

    /// 分かれた席のrunを、4 MiBより小さいスタックの呼ぶスレッドから始める。worker 0のタスク1が固定したタスク2を
    /// `AsyncStartMainRaw`で始めると、メインのworkerは最初の項で呼ぶスレッドを測り、タスク2に入らずにrunを止める
    /// (docs/spec/native.mdの「メインのworker」)。
    /// 代役のrunは`eml_enter`を通るので、Miriでは組まない。
    #[cfg(not(miri))]
    #[test]
    fn a_small_calling_thread_refuses_a_pinned_start() {
        use std::sync::atomic::{AtomicBool, Ordering};

        use eml_heap::Word;
        use eml_sched::config::Sched;
        use eml_sched::error::{RunFault, RuntimeError};

        use crate::exec::tasks::{Stand, Stands, one_task, run_stands};
        use crate::rows::task::async_::{AsyncDetach, AsyncFinishOk, AsyncStartMainRaw};
        use crate::run::TOO_SMALL;
        use crate::worker::NATIVE_CODE;

        // glibcは求めた大きさの4倍までのスタックを渡すので、1 MiBを求めれば4 MiBを超えない
        const SIZE: usize = 1 << 20;
        let pinned = AtomicBool::new(false);
        let result = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(SIZE)
                .spawn_scoped(scope, || {
                    let stands = Stands {
                        main: one_task(|_| Word::imm(1)),
                        start: Stand::raw(|ctx, argv| {
                            // SAFETY: `start`の項の語である
                            if unsafe { argv.read() } == Word::imm(1) {
                                // SAFETY: 代役はタスクの項の中で、即値の閉包を渡し、ハンドルは行が返したものである
                                unsafe {
                                    let h = AsyncStartMainRaw(ctx, Word::imm(2));
                                    AsyncDetach(ctx, h);
                                    AsyncFinishOk(ctx, Word::UNIT);
                                }
                            } else {
                                pinned.store(true, Ordering::SeqCst);
                                // SAFETY: 代役はタスクの項の中で、即値を預ける
                                unsafe { AsyncFinishOk(ctx, Word::UNIT) };
                            }
                        }),
                        resume: Stand::idle(),
                        resume_io: Stand::idle(),
                        job: Stand::idle(),
                    };
                    // SAFETY: 代役は行のエントリだけを使う
                    unsafe { run_stands(&stands, 1, Sched::InOrder) }
                })
                .unwrap()
                .join()
                .unwrap()
        });
        assert!(!pinned.load(Ordering::SeqCst), "the pinned task ran");
        assert_eq!(
            result,
            Err(RuntimeError::Fault {
                fault: RunFault::Internal(TOO_SMALL),
                function: NATIVE_CODE.to_string(),
                at: None,
                trace: None,
            })
        );
    }
}
