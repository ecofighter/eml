//! 利用者のCの関数の呼び出しの前後で生成したコードが呼ぶエントリ (docs/spec/native.mdの「externの失敗」)。externの行の
//! 一覧の行ではない。関数の名前を受けるエントリは、それを不死の文字列として借りるだけで、何も手放さない。行のエントリと
//! 同じく、`run`が入ったコードからだけ呼ぶ (docs/spec/native.mdの「実行の始めと終わり」)。
#![allow(unsafe_code)]

use crate::rows::handle::{CHandle, Raise, handle_new};
use eml_extern::{CInt, CParam};
use eml_heap::{Ctx, Mode, Word};
use eml_sched::error::RunFault;

use crate::enter::Fatal;
use crate::rows::blocking;
use crate::rows::task::{Aside, TaskCx, aside};
use crate::worker;

/// 生成したコードが渡す`n`語の列。
///
/// # Safety
/// `n`が0でなければ、`argv`は`n`語の読める列で、呼び出しの間変わらない。
unsafe fn words<'a>(argv: *const Word, n: usize) -> &'a [Word] {
    if n == 0 {
        &[]
    } else {
        // SAFETY: 呼ぶ側の約束
        unsafe { std::slice::from_raw_parts(argv, n) }
    }
}

/// Cの関数の行`cfn`をworkerの表で引き、その行と添字と`Ctx`で`body`を呼ぶ。`body`の前に予算を1つ使う。受け付けも
/// 取り出しも登録表に触れるので、ほかのタスクの行と同じく、driverを借りる前に使う (docs/spec/scheduler.mdの「操作の予算」)。
/// 予算が切れても譲らない。どちらの行もstdが譲りに変える答えを持たないためである。
///
/// # Safety
/// `ctx.runtime()`は`worker::of`の約束を満たし、呼び出しの間ほかの誰もそれに触れない。呼ぶのは`NativeExec::enter`が
/// 入ったコードだけである。
unsafe fn with_row<M: Mode, T>(
    ctx: &mut Ctx<M>,
    cfn: i64,
    body: impl FnOnce(&mut TaskCx<'_, M>, &crate::image::CRow, u32) -> Result<T, Aside>,
) -> Result<T, Aside> {
    // SAFETY: 呼ぶ側の約束
    let (worker, ctx) = unsafe { worker::split(ctx) };
    let Some((index, row)) = worker.c_row(cfn as usize) else {
        return Err(Aside::internal("a blocking call names no C function"));
    };
    let spent = worker.core.spend();
    let mut cx = TaskCx {
        core: &mut worker.core,
        ctx,
        cur: &mut worker.cur,
        spent,
        drivers: worker.drivers,
        marked: &mut worker.marked,
    };
    body(&mut cx, row, index)
}

/// 内部の類の誤りをworkerの構造体へ移し、駆動にそれを伝える符号を返す。
///
/// # Safety
/// `worker::record`と同じ。
unsafe fn internal<M: Mode>(ctx: &mut Ctx<M>, fault: impl Into<RunFault>) -> Fatal {
    // SAFETY: 呼ぶ側の約束
    unsafe { worker::record(ctx, fault.into(), None) }
}

/// 関数`name`の呼び出しが`why`で上げる`Panic`を置く。文言は`Raise::text`が作る。
///
/// # Safety
/// - `worker::park_panic`と同じ。ただしメッセージの語はここで作る
/// - `name`は、この`ctx`のヒープか、それに付けた塊の生きている文字列で、呼ぶ側が借りている
unsafe fn park<M: Mode>(ctx: &mut Ctx<M>, name: Word, why: Raise) -> Result<(), Fatal> {
    // SAFETY: 呼ぶ側の約束
    let name = match unsafe { ctx.heap().string(name) } {
        Ok(name) => name,
        // SAFETY: 呼ぶ側の約束
        Err(error) => return Err(unsafe { internal(ctx, error) }),
    };
    // SAFETY: `name`は生きている文字列の中身を指し、この借用は文言を作り終えたところで終わる
    let text = why.text(unsafe { &*name });
    let message = ctx.fresh_string(&text);
    // SAFETY: 呼ぶ側の約束。`message`は今作った文字列で、その参照はworkerの構造体へ移る
    unsafe { worker::park_panic(ctx, message) };
    Ok(())
}

crate::entries! {
    pub(crate) const C;

    /// 関数`name`の引数`arg` (1から数える) の値`value`が、番号が`int` (`CInt::code`) のCの幅に収まらないときの
    /// panicを置いて戻る。生成したコードは、その後で行の純粋さで上げる。
    ///
    /// # Safety
    /// `ctx.runtime()`は`worker::of`の約束を満たし、失敗を置いていない。`name`はこの`ctx`のヒープか、それに付けた塊の
    /// 生きている文字列である。
    pub(crate) shim[Row] fn eml_x_c_narrow(ctx, name: obj, arg: int, int: int, value: int) -> never {
        let (Some(arg), Some(int)) = (
            usize::try_from(arg).ok().filter(|&arg| arg > 0),
            CInt::from_code(int),
        ) else {
            // SAFETY: このエントリの約束
            return Err(unsafe { internal(ctx, RunFault::Internal("a narrowing argument is malformed")) });
        };
        // SAFETY: このエントリの約束
        unsafe { park(ctx, name, Raise::Narrowing { arg, int, value }) }
    }

    /// ハンドルの物体が持つCのポインタ。生成したコードは、これをCの関数に渡す。読むだけで、確保も解放もせず、参照の
    /// 数も変えない。
    ///
    /// # Safety
    /// `ctx.runtime()`は`worker::of`の約束を満たす。`handle`は、この`ctx`のヒープの生きている物体で、呼ぶ側が借りている。
    /// 返したポインタをCに渡す者は、Cがそのポインタを使う間`handle`を生かしておく。だからその間、セルは落ちず、dtorは
    /// 走らない (`crate::rows::handle::CHandle::new`の約束が、後で`ptr`をCに渡す者に課す務めである)。
    pub(crate) shim[Row] fn eml_x_c_handle_ptr(ctx, handle: obj) -> i64 {
        // SAFETY: このエントリの約束。`foreign`は速いモードでも中身の型を確かめる
        match unsafe { ctx.heap().foreign::<CHandle>(handle) } {
            // SAFETY: `cell`は、生きている物体の中身の`CHandle`を指す
            Ok(cell) => Ok::<i64, Fatal>(unsafe { &*cell }.ptr().addr() as i64),
            // SAFETY: このエントリの約束
            Err(error) => Err(unsafe { internal(ctx, error) }),
        }
    }

    /// `blocking`のCの関数の受け付け。`cfn`はその関数の`DATUM_C`の値で、`argv`は関数の仮引数の数の語の列である。
    /// 仕事を出してtokenを返す。生成したコードは範囲の確かめをすべて済ませてから呼び、次に`Std.Async.io_wait`で待つ
    /// (docs/spec/native.mdの「Cの関数の呼び出し」)。
    ///
    /// # Safety
    /// `ctx.runtime()`は`worker::of`の約束を満たし、失敗を置いていない。項はタスクの項である。`argv`はその関数の
    /// 仮引数の数の語の列で、物体の語は呼ぶ側が借りている。
    pub(crate) shim[Row] fn eml_x_c_submit(ctx, cfn: i64, argv: ptr) -> int {
        // SAFETY: このエントリの約束
        let answer = unsafe {
            with_row(ctx, cfn, |cx, row, index| {
                let n = (*row.function).params.len();
                blocking::submit(cx, row, index, words(argv, n))
            })
        };
        match answer {
            Ok(token) => Ok::<i64, Fatal>(token),
            // SAFETY: このエントリの約束。受け付けは失敗を上げない
            Err(why) => unsafe { aside(ctx, why, false) }.map(|()| 0),
        }
    }

    /// `blocking`のCの関数の取り出し。`token`の記録を起こし`wake`で取り、結果の語を`out`に書く。`argv`は関数の物体の
    /// 引数の語の列である。失敗はfaultの語に置き、`out`に`()`を書く。生成したコードは、呼び出しのすぐ後でfaultの語を
    /// 確かめる (docs/spec/native.mdの「Cの関数の呼び出し」)。
    ///
    /// # Safety
    /// `eml_x_c_submit`と同じ。`argv`はその関数の物体の引数の数の語の列で、`out`は書ける1語である。
    pub(crate) shim[Row] fn eml_x_c_take(ctx, cfn: i64, token: int, wake: enum, argv: ptr, out: ptr) -> unit {
        // SAFETY: このエントリの約束
        let answer = unsafe {
            with_row(ctx, cfn, |cx, row, index| {
                let n = (*row.function)
                    .params
                    .iter()
                    .filter(|param| {
                        matches!(
                            param,
                            CParam::UnboxedArray
                                | CParam::MutUnboxedArray
                                | CParam::Text
                                | CParam::Handle(_)
                        )
                    })
                    .count();
                blocking::take(cx, row, index, token, wake, words(argv, n))
            })
        };
        let w = match answer {
            Ok(w) => w,
            // SAFETY: このエントリの約束。取り出しはいつも失敗を上げうる
            Err(why) => unsafe { aside(ctx, why, true) }.map(|()| Word::UNIT)?,
        };
        // SAFETY: このエントリの約束
        unsafe { out.cast_mut().write(w) };
        Ok::<i64, Fatal>(Word::UNIT.bits() as i64)
    }

    /// Cの関数が返したポインタ`ptr`のハンドルの物体を作る。nullのポインタでは何も作らず、nullのハンドルのpanicを
    /// 置いて仮の値を返す。生成したコードは、呼び出しのすぐ後でfaultの語を確かめる。
    ///
    /// # Safety
    /// `ptr`と`dtor`は`crate::rows::handle::handle_new`の約束を満たす。生成したコードは、`ptr`に、宣言した結果がそのハンドルの
    /// 型であるCの関数の呼び出しの結果を、`dtor`に、0か、データの物`d:<dtorの記号>`から読んだ、そのハンドルの型のdtorの
    /// 記号のアドレスを渡して、これを満たす。`load`はその記号を、`Linked::fits`が成り立った後でだけ`Linked::dtors()`の
    /// 要素に結ぶ。
    /// `ptr`が0なら、`ctx.runtime()`は`worker::of`の約束を満たし、失敗を置いておらず、`name`はこの`ctx`のヒープか、
    /// それに付けた塊の生きている文字列である。
    pub(crate) shim[Row] fn eml_x_c_handle_new(ctx, name: obj, dtor: dtor, ptr: i64) -> obj {
        // SAFETY: `ptr`と`dtor`はこのエントリの約束による。`Ctx::heap_mut`の約束は、`shim`が渡すこのworkerの生きている
        // `Ctx`で満たす。`handle_new`は物体を1つ作るだけで、`Ctx`の持つ語に触れない
        match unsafe { handle_new(ctx, ptr, dtor) } {
            Some(handle) => Ok::<Word, Fatal>(handle),
            None => {
                // SAFETY: このエントリの約束
                unsafe { park(ctx, name, Raise::NullHandle) }?;
                Ok(Word::UNIT)
            }
        }
    }
}
