//! stdのexternの行のエントリ`eml_x_*` (docs/spec/native.md の「externの失敗」、docs/spec/native.md の「タスク」)。行は、
//! 行のmoduleごとに1回呼ぶ展開`rows!`の一覧に書く。`Exit`と`Panic`はここで手で書く。
#![allow(unsafe_code)]

use eml_extern::{FunctionRow, OpRet, Repr};
use eml_heap::HeapError;

use crate::enter::Fatal;
use crate::worker;

const fn repr_eq(a: Repr, b: Repr) -> bool {
    matches!(
        (a, b),
        (Repr::Obj, Repr::Obj)
            | (Repr::TObj, Repr::TObj)
            | (Repr::Int, Repr::Int)
            | (Repr::Float, Repr::Float)
            | (Repr::Enum, Repr::Enum)
            | (Repr::Unit, Repr::Unit)
    )
}

/// 一覧に書いた行の種類が、`eml_extern`の表の行`row`の種類と等しいか。`rows!`が変種ごとにconstで確かめる。
const fn kinds_match(row: &FunctionRow<'_>, params: &[Repr], ret: OpRet) -> bool {
    if row.params.len() != params.len() {
        return false;
    }
    let mut i = 0;
    while i < params.len() {
        if !repr_eq(row.params[i], params[i]) {
            return false;
        }
        i += 1;
    }
    match (row.ret, ret) {
        (OpRet::Never, OpRet::Never) => true,
        (OpRet::Repr(a), OpRet::Repr(b)) => repr_eq(a, b),
        _ => false,
    }
}

/// 行の一覧の展開 (docs/spec/native.mdの「externの失敗」、docs/spec/native.mdの「タスク」)。行のmoduleごとに1回呼ぶ。
///
/// 頭は`可視性 const 表 (, 印の表)?;`と`type Error = 誤り;`で、誤りは`RunFault`か`Aside`である。行は
/// `[印]? fn 変種 (| 変種)* (cx, 引数: 種類, ..) -> 種類 { 本体 }`と書き、変種を`|`でつなぐと1つの本体を共有する。
/// 印`[plain]`の本体は`&mut Ctx<M>`を受け取り、印のない行と印`[spends]`の行の本体は`TaskCx`を受け取る。誤りが`RunFault`の
/// 行 (同期の行) の本体は、全体が1つの`unsafe`の区間で、関数の`# Safety`の約束の下で動く。誤りが`Aside`の行 (タスクの行)
/// の本体は、`unsafe`の操作をそれぞれ`TaskCx`の約束で確かめる。
/// `[spends]`の行のエントリは、本体の前に`WorkerCore::spend`を1回呼び、その答えを`TaskCx::spent`に置く。印は行にあるので、
/// 速いコードも検査のコードも同じ行で予算を使う (docs/spec/scheduler.mdの「操作の予算」)。
///
/// 展開は、module `body`に行ごとの本体`unsafe fn 最初の変種`と、ほかの変種の名前の別名を作る。変種ごとに、一覧の種類が
/// `Extern::<変種>.row()`と等しいことをconstで確かめ、`shim`のエントリ`eml_x_<変種>`を作って、それらを表`表::<M>()`に
/// まとめる。エントリは`body::<変種>`を呼び、`Err`を`task::aside`で始末する。印の表を名指すと、テストのビルドでだけ、
/// 変種ごとに予算を使うかを並べた表を作る。読むのはテストだけなので、`#[cfg(test)]`の項目である
/// (docs/implementation/architecture.mdの「`eml_runtime`の内部」)。
///
/// 展開は再帰せず段で進む。行の引数の組は1つのトークン木で渡し、変種の繰り返しの中で初めて引数に分ける。変種の繰り返しの
/// 中に引数の繰り返しを置くと、2つが歩調を合わせて進まなければならないためである。
macro_rules! rows {
    ($vis:vis export const $($rest:tt)*) => {
        rows!(@list [export] $vis const $($rest)*);
    };
    ($vis:vis const $($rest:tt)*) => {
        rows!(@list [] $vis const $($rest)*);
    };
    (
        @list [$($export:ident)?] $vis:vis const $table:ident $(, $marks:ident)?;
        type Error = $err:ident;
        $(
            $(#[$m:meta])*
            $([$mark:ident])? fn $first:ident $(| $rest:ident)* ( $($sig:tt)* ) -> $ret:tt $body:block
        )*
    ) => {
        /// 行の本体。エントリと、Miriで流す行の筋書きと、テストが呼ぶ。
        #[allow(non_snake_case)]
        pub(crate) mod body {
            #[allow(unused_imports)]
            use super::*;

            $(
                rows!(@body [$($mark)?] [$(#[$m])*] $first ($($sig)*) $ret $err $body);
                $(pub(crate) use self::$first as $rest;)*
            )*
        }

        rows!(@marks $vis [$($marks)?] $([$($mark)?] [$first $($rest)*])*);
        rows!(@entries [$($export)?] $vis $table $err $([$($mark)?] [$first $($rest)*] ($($sig)*) $ret)*);
    };

    (@body [plain] [$($attr:tt)*] $name:ident ($cx:tt $(, $p:ident : $t:tt)* $(,)?) $ret:tt RunFault $body:block) => {
        $($attr)*
        ///
        /// # Safety
        /// 引数の語は生きている物体で、`Ctx`の対応する操作が求める条件を満たす。借りない引数は行が消費する
        /// (docs/spec/lir.mdの「extern の借用」)。
        #[inline]
        #[allow(unused_unsafe, unused_variables)]
        pub(crate) unsafe fn $name<M: $crate::__rt::Mode>(
            $cx: &mut $crate::__rt::Ctx<M>
            $(, $p: $crate::__ty!($t))*
        ) -> ::std::result::Result<rows!(@body_ty $ret), rows!(@err RunFault)> {
            unsafe { $body }
        }
    };
    (@body [$($mark:ident)?] [$($attr:tt)*] $name:ident ($cx:tt $(, $p:ident : $t:tt)* $(,)?) $ret:tt Aside $body:block) => {
        $($attr)*
        ///
        /// # Safety
        /// `TaskCx`の文書の約束を守る。`[plain]`の行では、そのうち`ctx`についての約束を守る。
        #[allow(unused_variables)]
        pub(crate) unsafe fn $name<M: $crate::__rt::Mode>(
            $cx: rows!(@cx [$($mark)?] M)
            $(, $p: $crate::__ty!($t))*
        ) -> ::std::result::Result<rows!(@body_ty $ret), rows!(@err Aside)> $body
    };

    (@cx [plain] $M:ident) => {
        &mut $crate::__rt::Ctx<$M>
    };
    (@cx [$($mark:ident)?] $M:ident) => {
        &mut $crate::rows::task::TaskCx<'_, $M>
    };

    (@marks $vis:vis [] $($lines:tt)*) => {};
    (@marks $vis:vis [$marks:ident] $($mark:tt [$($variant:ident)*])*) => {
        /// 行と、その行が予算を使うか。一覧の印から作る。読むのはテストだけである。
        #[cfg(test)]
        $vis const $marks: &[(::eml_extern::Extern, bool)] = &[
            $($((::eml_extern::Extern::$variant, rows!(@spends $mark)),)*)*
        ];
    };

    (@entries $export:tt $vis:vis $table:ident $err:ident $($mark:tt [$($variant:ident)*] $sig:tt $ret:tt)*) => {
        rows!(@shims $export $vis $table $err $($($variant $mark $sig $ret)*)*);
    };
    (@shims [$($export:ident)?] $vis:vis $table:ident $err:ident
        $($variant:ident $mark:tt ($cx:tt $(, $p:ident : $t:tt)* $(,)?) $ret:tt)*
    ) => {
        $(
            const _: () = assert!($crate::rows::kinds_match(
                ::eml_extern::Extern::$variant.row(),
                &[$(rows!(@repr $t)),*],
                rows!(@ret $ret),
            ));
        )*

        $crate::entries::table! {
            $vis $($export)? const $table = "eml_x_";

            $(
                #[allow(non_snake_case)]
                $vis shim[Row] fn $variant(ctx $(, $p: $t)*) -> $ret {
                    let answer = rows!(@answer $mark ctx $variant ($($p),*));
                    match answer {
                        Ok(value) => rows!(@ok $ret value),
                        // SAFETY: 行のエントリは、`ctx.runtime()`が生きている`Worker`を指し、呼び出しの間ほかの誰もそれに
                        // 触れないときだけ呼ぶ (docs/spec/native.mdの「実行の始めと終わり」)。生成したコードは、失敗を
                        // 置いたまま行を呼ばない
                        Err(error) => unsafe {
                            $crate::rows::task::aside(
                                ctx,
                                rows!(@aside $err error),
                                const { ::eml_extern::Extern::$variant.row().faults },
                            )
                        }
                        .map(|()| rows!(@placeholder $ret)),
                    }
                }
            )*
        }
    };

    (@answer [plain] $ctx:ident $name:ident ($($p:ident),*)) => {
        // SAFETY: 本体は`ctx`だけを読み、workerの構造体を読まない。生成したコードは、行の仮引数のReprで語を渡す
        // (docs/spec/lir.mdの「extern の借用」)
        unsafe { body::$name($ctx $(, $p)*) }
    };
    (@answer [$($mark:ident)?] $ctx:ident $name:ident ($($p:ident),*)) => {{
        // SAFETY: 行のエントリは、`ctx.runtime()`が生きている`Worker`を指し、呼び出しの間ほかの誰もそれに触れない
        // ときだけ呼ぶ (docs/spec/native.mdの「実行の始めと終わり」)
        let (worker, ctx) = unsafe { $crate::worker::split($ctx) };
        // 印`[spends]`の行は、driverを借りる前に予算を使う。`ExecSpawnRaw`は登録表に触れないので印を持たず、予算を
        // 使わずにpipeのためにdriverを借りる (docs/spec/native.mdの「タスク」)
        let spent = rows!(@spend [$($mark)?] worker);
        let mut cx = $crate::rows::task::TaskCx {
            core: &mut worker.core,
            ctx,
            cur: &mut worker.cur,
            spent,
            drivers: worker.drivers,
            marked: &mut worker.marked,
        };
        // SAFETY: 行のエントリを呼ぶのは`NativeExec::enter`が入ったコードだけなので、`cx`はこのworkerの核と`Ctx`と、
        // ループが開いた項の`Current`である。生成したコードは、行の仮引数のReprで語を渡す
        // (docs/spec/lir.mdの「extern の借用」)
        unsafe { body::$name(&mut cx $(, $p)*) }
    }};

    (@spend [spends] $worker:ident) => {
        $worker.core.spend()
    };
    (@spend [] $worker:ident) => {
        false
    };
    (@spends [spends]) => {
        true
    };
    (@spends [plain]) => {
        false
    };
    (@spends []) => {
        false
    };

    // 本体の誤りの型と、それを`task::aside`に渡す形。`RunFault`は`Aside::Fault`に包む
    (@err RunFault) => {
        ::eml_sched::error::RunFault
    };
    (@err Aside) => {
        $crate::rows::task::Aside
    };
    (@aside RunFault $error:ident) => {
        $crate::rows::task::Aside::Fault($error)
    };
    (@aside Aside $error:ident) => {
        $error
    };

    // 本体の結果のRustの型。`unit`の行の本体は`()`を、`never`の行の本体は`Infallible`を返し、ほかの行はエントリと同じ型を
    // 返す
    (@body_ty unit) => {
        ()
    };
    (@body_ty never) => {
        ::core::convert::Infallible
    };
    (@body_ty $t:tt) => {
        $crate::__ty!($t)
    };

    // 本体が`Ok`で返したときのエントリの値。`unit`の行の`()`はUnitの語になる。`never`の行の`Ok`は`Infallible`を持つので、
    // `Ok`で包まずに`match`で終える。こうすれば到達しないコードができない
    (@ok never $v:ident) => {
        match $v {}
    };
    (@ok unit $v:ident) => {{
        let () = $v;
        Ok($crate::__rt::Word::UNIT.bits() as i64)
    }};
    (@ok $t:tt $v:ident) => {
        Ok($v)
    };

    // 失敗を置いたエントリが返す仮の値。生成したコードはすぐ後でfaultの語を確かめるので、この値を使わない。物体の語の
    // 位置には即値を返す
    (@placeholder obj) => {
        $crate::__rt::Word::UNIT
    };
    (@placeholder tobj) => {
        $crate::__rt::Word::UNIT
    };
    (@placeholder region) => {
        $crate::__rt::Word::UNIT
    };
    (@placeholder unit) => {
        $crate::__rt::Word::UNIT.bits() as i64
    };
    (@placeholder int) => {
        0i64
    };
    (@placeholder enum) => {
        0i64
    };
    (@placeholder float) => {
        0.0f64
    };
    (@placeholder never) => {
        ()
    };

    (@repr obj) => {
        ::eml_extern::Repr::Obj
    };
    (@repr tobj) => {
        ::eml_extern::Repr::TObj
    };
    (@repr unit) => {
        ::eml_extern::Repr::Unit
    };
    (@repr int) => {
        ::eml_extern::Repr::Int
    };
    // 数えない番地だが、エントリはポインタのまま受け渡す
    (@repr region) => {
        ::eml_extern::Repr::Int
    };
    (@repr enum) => {
        ::eml_extern::Repr::Enum
    };
    (@repr float) => {
        ::eml_extern::Repr::Float
    };
    (@ret never) => {
        ::eml_extern::OpRet::Never
    };
    (@ret $t:tt) => {
        ::eml_extern::OpRet::Repr(rows!(@repr $t))
    };
}

// 行のmoduleは`rows!`を使うので、展開の後で宣言する
pub(crate) mod blocking;
mod concat;
pub mod handle;
pub(crate) mod region;
pub(crate) mod sync;
pub(crate) mod task;

crate::entries::table! {
    pub(crate) export const ROWS = "eml_x_";

    /// 終了コードをworkerの構造体に置き、`exit`の中断を始めて戻る。生成したコードは、戻った後で巻き戻しへ分岐する。
    #[allow(non_snake_case)]
    pub(crate) shim[Row] fn Exit(ctx, code: int) -> never {
        // SAFETY: 行のエントリは、`ctx.runtime()`が生きている`Worker`を指し、呼び出しの間ほかの誰もそれに触れない
        // ときだけ呼ぶ (docs/spec/native.md の「実行の始めと終わり」)
        let worker = unsafe { worker::of(ctx) };
        debug_assert!(worker.bottom.is_none(), "an abort to the bottom is in flight");
        worker.bottom = Some(worker::Bottom::Exit(code));
        // SAFETY: 生成したコードは、中断の途中でexternを呼ばない
        unsafe { ctx.exit_abort() }?;
        Ok::<(), HeapError>(())
    }

    /// メッセージをworkerの構造体に置いて戻る。`message`の参照はworkerの構造体へ移るので、生成したコードは
    /// 呼び出しの後でこれを手放さない。
    #[allow(non_snake_case)]
    pub(crate) shim[Row] fn Panic(ctx, message: obj) -> never {
        // SAFETY: 行のエントリは、`ctx.runtime()`が生きている`Worker`を指し、呼び出しの間ほかの誰もそれに触れない
        // ときだけ呼ぶ (docs/spec/native.md の「実行の始めと終わり」)。
        // 生成したコードは、生きている文字列の参照を1つ渡し、その後この語を使わない。失敗を置いたままでは呼ばない
        unsafe { worker::park_panic(ctx, message) };
        Ok::<(), Fatal>(())
    }
}

/// 致命的な誤りの道を通るので、Miriでは流さない (docs/implementation/testing.md の「`eml_runtime`の検証」)。
#[cfg(all(test, not(miri)))]
mod fatal {
    use std::sync::Arc;

    use eml_heap::{Buffering, Control, Ctx, Fast, HostRef, Limits, StdHost};
    use eml_sched::error::{RunFault, RuntimeError};

    use crate::enter::{FATAL_RECORDED, Fatal, eml_enter};
    use crate::image::{Image, NO_EFFECT, Slice};
    use crate::worker::NATIVE_CODE;

    // テストだけの行。内部の類の誤りを返す
    rows! {
        const TEST_ROWS;
        type Error = RunFault;

        [plain] fn IntShow(ctx, n: int) -> obj {
            Err(RunFault::Internal("a test row failed"))
        }
    }

    unsafe extern "C" fn call_row(ctx: *mut std::ffi::c_void, _entry: *const u8, argv: *mut u64) {
        let ctx = ctx.cast::<Ctx<Fast>>();
        // SAFETY: `eml_enter`は生きている`Ctx`を渡し、`argv`はテストの語を指す。エントリは戻らない
        unsafe { *argv = IntShow(ctx, 5).bits() as u64 };
    }

    #[test]
    fn a_row_error_of_the_internal_class_is_recorded() {
        assert_eq!(TEST_ROWS::<Fast>().len(), 1);
        let host = StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        );
        let control = Arc::new(Control::new(Limits::default()));
        let mut ctx = Box::new(Ctx::<Fast>::new(control, HostRef::new(Arc::new(host))));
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
        // SAFETY: `image`の表は空で、workerより長く生きる
        let loads = unsafe { crate::loads::Loads::one(&image) };
        crate::worker::tests::with_core(|core| {
            let mut worker =
                crate::worker::Worker::new(core, &loads, eml_sched::driver::DriverKind::Virtual);
            ctx.set_runtime((&raw mut worker).cast());
            let mut argv = [0u64];
            let raw: *mut Ctx<Fast> = &mut *ctx;
            // SAFETY: `runtime`は`run`と同じく、`eml_enter`の間だけ生きているworkerの構造体を指す。`ctx`と`worker`への参照を
            // エントリをまたいで持たないので、エントリの間ほかの誰もworkerに触れない。エントリは致命的な誤りの道を通るので、
            // `eml_enter`の中で呼ぶ
            let entered = Fatal::entered(unsafe {
                eml_enter(raw.cast(), call_row, std::ptr::null(), argv.as_mut_ptr())
            });
            ctx.set_runtime(std::ptr::null_mut());
            assert_eq!(
                entered,
                Err(Fatal {
                    code: FATAL_RECORDED,
                    site: 0
                })
            );
            assert_eq!(argv, [0]);
            assert_eq!(
                worker.error,
                Some(RuntimeError::Fault {
                    fault: RunFault::Internal("a test row failed"),
                    function: NATIVE_CODE.to_string(),
                    at: None,
                    trace: None,
                })
            );
        })
    }
}
