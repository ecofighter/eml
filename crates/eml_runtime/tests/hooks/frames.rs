//! プロファイル用のビルドが、Rustの関数をまたいでフレームポインタの鎖を保つことと、実行時の閉包だけで記録できること
//! の確認 (docs/spec/native.mdの「`eml_enter`」のフレームの記録、docs/spec/native.mdの「プロファイルの登録」)。
use std::io::{self, Write};
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eml_heap::{Buffering, Ctx, Fast, StdHost};
use eml_io::Clock;
use eml_prof::record::{Reader, Record};
use eml_prof::{MAX_HZ, Recording};
use eml_runtime::image::{Door, Entrances, Image, NO_EFFECT, Options, Slice};
use eml_runtime::run::run;
use eml_runtime::{HostRef, JmpBuf, RunConfig, Seat, Thunk};
use eml_sched::run::Phase;

use crate::regs::stack_pointer;
use crate::run::sized;

/// `argv`の語の数。`fp0`、`fp1`、`fp2`、`ctx.jmp`、読めた段の数の順に並ぶ。
const WORDS: usize = 5;

/// 今のフレームポインタのレジスタ。
#[inline(always)]
fn frame_pointer() -> u64 {
    let fp: u64;
    // SAFETY: レジスタを1つ読むだけで、記憶にもフラグにも触れない
    #[cfg(target_arch = "aarch64")]
    unsafe {
        core::arch::asm!("mov {}, x29", out(reg) fp, options(nomem, nostack, preserves_flags))
    };
    // SAFETY: 上と同じ
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::asm!("mov {}, rbp", out(reg) fp, options(nomem, nostack, preserves_flags))
    };
    fp
}

/// runの入口。Rustの関数で、`eml_enter`が呼ぶ。
unsafe extern "C" fn door(ctx: *mut std::ffi::c_void, _entry: *const u8, argv: *mut u64) {
    // 末尾呼び出しにされると、この関数のフレームの記録が鎖から消える。呼んだ後に仕事を残す
    let reached = std::hint::black_box(first_rust_frame(ctx, argv));
    // SAFETY: `argv`は`WORDS`語を持ち、runの間生きている
    unsafe { *argv.add(WORDS - 1) = reached as u64 };
}

/// 自分のフレームポインタを読み、鎖を2段たどって`argv`に書く。たどった段の数を返す。
#[inline(never)]
fn first_rust_frame(ctx: *mut std::ffi::c_void, argv: *mut u64) -> usize {
    let fp0 = frame_pointer();
    // SAFETY: `ctx`はこのrunの`Ctx<Fast>`である (`Thunk`の約束)
    let jmp = unsafe { (*(ctx as *mut Ctx<Fast>)).jmp() } as u64;
    let top = jmp + std::mem::size_of::<JmpBuf>() as u64;
    let sp = stack_pointer() as u64;
    // 鎖が壊れていてもスタックの外は読まない。フレームの記録の語は、自分のスタックポインタからバッファの上端までにある
    let readable = |record: u64| record.is_multiple_of(8) && sp <= record && record + 8 <= top;
    let mut chain = [fp0, 0, 0];
    let mut reached = 0;
    while reached < 2 && readable(chain[reached]) {
        // SAFETY: `readable`が、8バイトに揃った、このスタックの中の語であることを確かめた
        chain[reached + 1] = unsafe { *(chain[reached] as *const u64) };
        reached += 1;
    }
    // 呼び出し先を持たない葉にしない
    std::hint::black_box(leaf)();
    // SAFETY: `argv`は`WORDS`語を持ち、runの間生きている
    unsafe {
        for (i, word) in [chain[0], chain[1], chain[2], jmp].into_iter().enumerate() {
            *argv.add(i) = word;
        }
    }
    reached
}

#[inline(never)]
fn leaf() {}

/// `seat`のrunの入口を`door`にし、それが書いた語を返す。
fn chain_of_a_run(seat: Seat) -> [u64; WORDS] {
    let mut config = RunConfig::new(Clock::virtual_time());
    config.seat = seat;
    sized(|| {
        let mut argv = [0u64; WORDS];
        run_stub(&config, door, &mut argv);
        argv
    })
}

/// 空の像のrunを、`thunk`を入口にして`config`で走らせる。`argv`は入口との受け渡しに使う。
fn run_stub(config: &RunConfig, thunk: Thunk, argv: &mut [u64]) {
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
    let host = HostRef::new(Arc::new(StdHost::new(
        Box::new(std::io::sink()),
        Box::new(std::io::sink()),
        std::path::PathBuf::new(),
        Buffering::Block,
    )));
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
    // SAFETY: `image`の表は空でこの呼び出しの間生きていて、入口は`argv`の語だけを読み書きする
    unsafe {
        run::<Fast>(
            &eml_runtime::loads::Loads::one(&image),
            &entrances,
            config,
            host,
            Options::default(),
            None,
        )
    }
    .expect("the run finishes");
}

/// Rustの関数を2つ挟んでも、フレームポインタの鎖は`eml_enter`のフレームの記録に着く。この性質は、ワークスペースのコードが
/// フレームの記録を持つビルドでだけ成り立つ。x86_64のLinuxの既定のビルドは持たないので、このテストはそこでは赤になる。
#[test]
fn the_frame_chain_crosses_a_rust_frame() {
    for seat in [Seat::Merged, Seat::Separate] {
        let [fp0, fp1, fp2, jmp, reached] = chain_of_a_run(seat);
        assert_ne!(jmp, 0, "{seat:?}: the door runs inside eml_enter");
        let is_enter = |fp: u64| jmp < fp && fp <= jmp + std::mem::size_of::<JmpBuf>() as u64;
        assert_eq!(
            reached, 2,
            "{seat:?}: the chain leaves the stack (fp0 {fp0:#x}, fp1 {fp1:#x}, eml_enter's buffer at {jmp:#x})"
        );
        assert!(
            !is_enter(fp0),
            "{seat:?}: fp0 {fp0:#x} is already eml_enter's"
        );
        assert!(
            !is_enter(fp1),
            "{seat:?}: fp1 {fp1:#x} is already eml_enter's"
        );
        assert!(
            is_enter(fp2),
            "{seat:?}: fp2 {fp2:#x} is not eml_enter's (its buffer is at {jmp:#x})"
        );
        assert!(
            fp0 < fp1 && fp1 < fp2,
            "{seat:?}: {fp0:#x} < {fp1:#x} < {fp2:#x}"
        );
    }
}

/// 見張り。入口がこれより長く回れば、テストは落ちる。
const WATCHDOG: Duration = Duration::from_secs(10);

/// 書いたバイトを分け合う出力。書くたびに印を立てる。回る入口は印だけをlockなしで見て、書き手のlockを奪い続けない。
#[derive(Clone, Default)]
struct Out(Arc<(Mutex<Vec<u8>>, AtomicBool)>);

impl Write for Out {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let (buffer, wrote) = &*self.0;
        buffer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        wrote.store(true, SeqCst);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Out {
    /// 前に見た後に書き込みがあり、出力に`Sample`の記録がある。
    fn sampled(&self) -> bool {
        let (buffer, wrote) = &*self.0;
        if !wrote.swap(false, SeqCst) {
            return false;
        }
        let bytes = buffer.lock().unwrap_or_else(PoisonError::into_inner);
        Reader::new(&bytes)
            .is_ok_and(|mut reader| reader.any(|record| matches!(record, Record::Sample(_))))
    }
}

/// runの入口。`argv[0]`が指す`Out`に`Sample`が現れるまで回り、現れれば`argv[1]`に1を書く。見張りを過ぎれば何も
/// 書かずに戻る。Cの関数として呼ばれるので、panicしない。
unsafe extern "C" fn spin_until_sampled(
    _ctx: *mut std::ffi::c_void,
    _entry: *const u8,
    argv: *mut u64,
) {
    // SAFETY: `argv`は2語を持ち、`argv[0]`はrunの間生きている`Out`を指す
    let out = unsafe { &*(*argv as usize as *const Out) };
    let deadline = Instant::now() + WATCHDOG;
    while Instant::now() < deadline {
        if out.sampled() {
            // SAFETY: 上と同じ
            unsafe { *argv.add(1) = 1 };
            return;
        }
        std::hint::spin_loop();
    }
}

/// 設定に記録があれば、実行時の閉包の`run`だけでworkerが登録され、採取される。`eml_native`も`eml_cli`も呼ばない。
#[test]
fn the_runtime_closure_records_alone() {
    let out = Out::default();
    let recording = Recording::start(Box::new(out.clone()), MAX_HZ, &Phase::NAMES)
        .expect("the recording starts");
    let config = RunConfig::new(Clock::virtual_time()).with_prof(recording.sampler());
    let argv = sized(|| {
        let mut argv = [&raw const out as usize as u64, 0];
        run_stub(&config, spin_until_sampled, &mut argv);
        argv
    });
    assert_eq!(argv[1], 1, "no sample within {WATCHDOG:?}");
    recording.finish().expect("the recording finishes");
}
