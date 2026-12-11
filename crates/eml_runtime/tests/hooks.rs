//! 後の段のプロファイラが頼るフック (docs/spec/native.mdの「`eml_enter`」のフレームの記録)。
use std::sync::Arc;

use eml_heap::{Buffering, Ctx, Fast, StdHost};
use eml_io::Clock;
use eml_runtime::image::{Door, Entrances, Image, NO_EFFECT, Options, Slice};
use eml_runtime::run::run;
use eml_runtime::{HostRef, JmpBuf, RunConfig, Seat};

use crate::run::sized;

#[cfg(all(unix, eml_prof))]
mod frames;

/// `fp`はthunkが入ったときのフレームポインタで、thunkを呼んだ`eml_enter`のフレームの記録を指す。それと、その記録の
/// 戻り番地と、`ctx.jmp`を`argv[0..3]`に書く。
unsafe extern "C" fn note_frame(
    ctx: *mut Ctx<Fast>,
    _entry: *const u8,
    argv: *mut u64,
    fp: *const u64,
) {
    // SAFETY: `fp`は`eml_enter`のフレームの記録で、呼び出し元のフレームポインタと戻り番地の組を指す。`argv`は3語を持つ
    unsafe {
        *argv = fp as u64;
        *argv.add(1) = *fp.add(1);
        *argv.add(2) = (*ctx).jmp() as u64;
    }
}

#[cfg(all(target_arch = "aarch64", not(windows)))]
mod imp {
    /// 自分のフレームポインタのレジスタを4つ目の引数にして`note_frame`へ飛ぶthunk。
    #[unsafe(naked)]
    pub unsafe extern "C" fn fp_thunk(
        ctx: *mut std::ffi::c_void,
        entry: *const u8,
        argv: *mut u64,
    ) {
        core::arch::naked_asm!("mov x3, x29", "b {note}", note = sym super::note_frame)
    }
}

#[cfg(all(target_arch = "x86_64", not(windows)))]
mod imp {
    /// 自分のフレームポインタのレジスタを4つ目の引数にして`note_frame`へ飛ぶthunk。
    #[unsafe(naked)]
    pub unsafe extern "C" fn fp_thunk(
        ctx: *mut std::ffi::c_void,
        entry: *const u8,
        argv: *mut u64,
    ) {
        core::arch::naked_asm!("mov rcx, rbp", "jmp {note}", note = sym super::note_frame)
    }
}

#[cfg(all(target_arch = "x86_64", windows))]
mod imp {
    /// 自分のフレームポインタのレジスタを4つ目の引数にして`note_frame`へ飛ぶthunk。
    #[unsafe(naked)]
    pub unsafe extern "C" fn fp_thunk(
        ctx: *mut std::ffi::c_void,
        entry: *const u8,
        argv: *mut u64,
    ) {
        core::arch::naked_asm!("mov r9, rbp", "jmp {note}", note = sym super::note_frame)
    }
}

/// `seat`のrunの入口を`fp_thunk`にし、それが書いた3語を返す。
fn frame_of_a_run(seat: Seat) -> [u64; 3] {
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
    let mut config = RunConfig::new(Clock::virtual_time());
    config.seat = seat;
    sized(|| {
        let mut argv = [0u64; 3];
        let entrances = Entrances {
            main: Door {
                thunk: imp::fp_thunk,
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
        // SAFETY: `image`の表は空でこの呼び出しの間生きていて、代役のthunkは`argv`の3語だけを書く
        unsafe {
            run::<Fast>(
                &eml_runtime::loads::Loads::one(&image),
                &entrances,
                &config,
                host,
                Options::default(),
                None,
            )
        }
        .expect("the run finishes");
        argv
    })
}

/// 生成したコードの場所から、フレームポインタの鎖は`eml_enter`のフレームの記録に着く。その記録はstubのバッファの
/// すぐ上かその中にあり (`ctx.jmp`が指す`JmpBuf`)、戻り番地を持つ。どちらの席のworkerでも同じである。
#[test]
fn the_frame_chain_reaches_eml_enter() {
    for seat in [Seat::Merged, Seat::Separate] {
        let [fp, ret, jmp] = frame_of_a_run(seat);
        assert_ne!(jmp, 0, "{seat:?}: the thunk runs inside eml_enter");
        assert!(
            jmp < fp && fp <= jmp + std::mem::size_of::<JmpBuf>() as u64,
            "{seat:?}: the frame record {fp:#x} is not eml_enter's (its buffer is at {jmp:#x})"
        );
        assert_ne!(ret, 0, "{seat:?}: eml_enter's record has a return address");
    }
}
