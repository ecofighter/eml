//! Rustからemlのコードに入る道と、致命的な誤りでエントリまで切る道 (docs/spec/native.md の「`eml_enter`」、
//! 「`eml_fatal`」)。
#![allow(unsafe_code)]

use eml_heap::{Ctx, Fault, HeapError, Mode};

use crate::arch;
pub use crate::arch::eml_enter;

/// `eml_enter`が呼ぶ、既定の規約の関数。`ctx`はモード`M`の`Ctx<M>`を指し、`thunk`とそれが呼ぶエントリのモードは`M`である。
pub type Thunk = unsafe extern "C" fn(ctx: *mut std::ffi::c_void, entry: *const u8, argv: *mut u64);

/// エントリまで切った誤り。`code`は0でない。中身のありかは符号ごとに決まる (docs/spec/native.md の「`eml_fatal`」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fatal {
    pub code: u32,
    pub site: u32,
}

/// エントリの中でRustのpanicを捕まえた。中身はない。
pub const FATAL_PANICKED: u32 = 1;
/// `Fault`が`Ctx`に置いてある (`Ctx::take_fault`)。
pub const FATAL_FAULT: u32 = 2;
/// 誤りはworkerの構造体に記録してある (`worker::record`)。
pub const FATAL_RECORDED: u32 = 3;

/// 包みの本体が返す誤り。`park`は中身を`Ctx`に置き、`eml_fatal`に渡す符号を返す。`Fault`と`HeapError`の実装は
/// ここにだけ置く。
pub trait Raise {
    fn park<M: Mode>(self, ctx: &mut Ctx<M>) -> Fatal;
}

impl Raise for Fault {
    fn park<M: Mode>(self, ctx: &mut Ctx<M>) -> Fatal {
        let previous = ctx.set_fault(self);
        debug_assert!(previous.is_none(), "a fault was already parked");
        Fatal {
            code: FATAL_FAULT,
            site: 0,
        }
    }
}

impl Raise for HeapError {
    fn park<M: Mode>(self, ctx: &mut Ctx<M>) -> Fatal {
        Fault::Heap(self).park(ctx)
    }
}

/// 誤りをもう記録したエントリが、符号をそのまま返す。
impl Raise for Fatal {
    fn park<M: Mode>(self, _ctx: &mut Ctx<M>) -> Fatal {
        self
    }
}

impl Fatal {
    /// `eml_enter`が返した語を読む。0はthunkが戻ったことで`Ok(())`、ほかは`eml_fatal`が渡した符号とsiteである
    /// (docs/spec/native.mdの「`eml_enter`」)。runと、runの外でエントリを試すテストが、同じこの関数で読む。
    pub fn entered(packed: u64) -> Result<(), Fatal> {
        if packed == 0 {
            Ok(())
        } else {
            Err(Fatal {
                code: (packed >> 32) as u32,
                site: packed as u32,
            })
        }
    }
}

/// `Ctx`がどのエントリの外にもあり、ほかのスレッドへ移せる状態か (docs/spec/object-model.md の「`unsafe` の核」のT18)。
pub fn detached<M: Mode>(ctx: &Ctx<M>) -> bool {
    ctx.jmp().is_null() && ctx.runtime().is_null()
}

// AddressSanitizerの実行時ライブラリの関数。`void __asan_handle_no_return(void)`である
#[cfg(eml_asan)]
unsafe extern "C" {
    fn __asan_handle_no_return();
}

crate::entries::table! {
    pub(crate) export const ENTRIES;

    /// いちばん内側の`eml_enter`まで切る。何も記録しない。利用者のRustを走らせず、落とすものを持たないので`plain`である。
    /// panicしうるのは内部の不変条件の確かめだけで、`extern "C"`の中なのでプロセスを止める (docs/spec/native.md の「包みの本体」)。
    pub plain[Service] fn eml_fatal(ctx, code: i64, site: i64) -> ! {
        let code = code as u32;
        // 0を通すと`enter`がふつうに戻ったと読むので、releaseでも確かめる。冷たい道なので速い道の費用はない
        assert!(code != 0, "a fatal code is not 0");
        debug_assert!(
            (0..=i64::from(u32::MAX)).contains(&site),
            "a fault site fits in 32 bits"
        );
        // SAFETY: 呼ぶ側は生きている`Ctx`を渡す
        debug_assert!(!unsafe { (*ctx).jmp() }.is_null(), "eml_fatal outside eml_enter");
        // longjmpが飛び越えるフレームのスタックの印を、AddressSanitizerに消させる。残すと、後でそのスタックを使う
        // フレームが誤って報告されうる。使っているスタックが64 MiBを超えると、compiler-rtはこの呼び出しを無視し、
        // 警告を1回だけ出す (docs/spec/native.mdの「`eml_fatal`」)
        #[cfg(eml_asan)]
        {
            // SAFETY: 引数を取らず、今のスレッドのスタックの印を消すだけである。`eml_asan`はAddressSanitizerの
            // ビルドにだけ立つので、その実行時ライブラリがこの記号を持つ。AddressSanitizerなしで立てれば、記号がなく
            // リンクが失敗するだけである (docs/implementation/testing.mdの「AddressSanitizer」)
            unsafe { __asan_handle_no_return() }
        }
        // SAFETY: 呼ぶ側は`eml_enter`の中にいて、この枠は落とすものを持たない
        unsafe { arch::longjmp(ctx.cast(), (u64::from(code) << 32) | u64::from(site as u32)) }
    }
}
