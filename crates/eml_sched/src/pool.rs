//! プールの仕事。エンジンの行が、workerのhostのdriverのブロックする呼び出しのプールで走らせるRustの処理である。仕事は入力を
//! 持ち (留めたヒープの記憶のほか)、結果を値で返すので、記録はヒープの語を持たない (docs/spec/scheduler.mdの「プールの仕事」)。

use std::any::Any;
use std::io;
use std::mem;
use std::panic::{self, AssertUnwindSafe};

use eml_heap::{Ctx, Mode, Op};

use crate::cells::{self, CellRef, JobSource};
use crate::core::WorkerCore;
use crate::error::RunFault;
use crate::policy::Policy;
use crate::rank;

/// プールの仕事の取り出しが行に渡すもの。
#[derive(Debug)]
pub enum Answer<T> {
    /// 仕事が最後まで走り、値を返した。
    Woke(T),
    /// driverが仕事を走らせられなかったか、仕事がpanicした。
    Failed(io::Error),
    /// タスクが取り消された。仕事が返した値はもう落としてある。
    Cancelled,
}

/// タスク`task`の仕事`job`を、このworkerのhostの`Op::Job`の記録として受け付け、記録のtokenを返す。自分のhostである
/// workerは、まだdriverを持たなければ作る。`from`は仕事の出どころで、取り出しがそれを確かめる。受け付けは取り消しの
/// 地点で、タスクを取り消すなら、仕事を走らせずに落とす (docs/spec/scheduler.mdの「プールの仕事」)。
///
/// # Safety
/// `core`と`ctx`は呼ぶworkerのもので、`task`は`ctx`の上で動くタスクのセルである (`cells`のC1)。仕事とその値がrunの
/// ヒープの記憶を読み書きするのは、この呼び出しより前にこのworkerで取った`PagePin`を仕事か値が持つ大きい物体のページの
/// 中だけで、仕事か値が生きている間、ほかの誰もその記憶に書かず、仕事が書いたものを読まない。ランタイムは留めた物体
/// のペイロードを書かない。空けること、片付け、ヒープを落とすこと、回復が書くのは、ブロックのヘッダと前置きと、ページ
/// の頭だけである。回復は写す生きた物体のペイロードを読むので、仕事が留めを通して書くのは、どの根もほかのどのタスクも
/// 届かない物体だけである。ヒープの記憶をdriverに貸さない。ほかに使うものは、どれも自分で持つ。留めは、物体を空けた後もヒープを落とした後も、そのページを確保した
/// まま、どのヒープにも使わせないので (docs/spec/object-model.mdの「ページの留め」)、runが見捨てた仕事は、呼ぶ側が
/// どのヒープも落とした後にも走ってよい。それらの`Drop`は、runが終わった後も含めて、いつどのスレッドで走っても
/// 正しい。
pub unsafe fn submit<M: Mode, P: Policy, T: Send + 'static>(
    core: &WorkerCore<P>,
    ctx: &mut Ctx<M>,
    task: CellRef,
    from: JobSource,
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<i64, RunFault> {
    let job = Caught::new(job);
    let op = Op::Job(Box::new(move || answer(job)));
    let worker = ctx.heap().worker();
    // SAFETY: 借用は`cells`の関数にだけ渡す (SM-7)。
    let mut driver = unsafe { core.own_driver() }?;
    // SAFETY: `Here`は`cells`の関数にだけ渡す (SM-7)。
    let here = unsafe { core.here() };
    // SAFETY: C1はこの関数の`# Safety`により、C3とC4は`sequence::run`の`# Safety`による。仕事とその値がヒープの記憶を
    // 読み書きするのは自分が留めたページの中だけで、そのページは仕事が触れる間は確保されたまま動かず、仕事か値が生きて
    // いる間はほかの誰も書かない。これも、この関数の`# Safety`による。
    let token = rank::cells(|| unsafe {
        cells::submit_job(
            core.shared(),
            &here,
            ctx,
            driver.as_deref_mut(),
            worker,
            0,
            task,
            from,
            op,
        )
    })?;
    Ok(token)
}

/// プールの仕事`token`の記録を放し、答えを`wake`で分ける。ほかの出どころの記録、`Woke`と`Cancelled`のほかの起こし、
/// 違う型の答えは内部の誤りである。取り消されたタスクには値を受ける束縛がないので、値はここで、タスクのworkerの上で
/// 落とす (docs/spec/scheduler.mdの「プールの仕事」)。
///
/// # Safety
/// `core`と`ctx`は呼ぶworkerのものである (`cells`のC1)。
pub unsafe fn take<M: Mode, P: Policy, T: Send + 'static>(
    core: &WorkerCore<P>,
    ctx: &mut Ctx<M>,
    token: i64,
    wake: i64,
    from: JobSource,
) -> Result<Answer<T>, RunFault> {
    let worker = ctx.heap().worker();
    // SAFETY: C1はこの関数の`# Safety`により、C3は`sequence::run`の`# Safety`による。
    let taken = rank::cells(|| unsafe { cells::take_job(core.shared(), ctx, token, worker) })?;
    if taken.from != from {
        return Err(RunFault::Internal("an op is taken by another function"));
    }
    let cancelled = match wake {
        cells::WOKE => false,
        cells::CANCELLED => true,
        _ => return Err(RunFault::Internal("an op is taken with another wake")),
    };
    let answer = taken.answer::<Caught<Result<T, String>>>()?;
    if cancelled {
        drop(answer);
        return Ok(Answer::Cancelled);
    }
    Ok(match answer {
        Ok(caught) => match caught.into_inner() {
            Ok(value) => Answer::Woke(value),
            Err(panicked) => Answer::Failed(io::Error::other(panicked)),
        },
        Err(e) => Answer::Failed(e),
    })
}

/// 仕事を、それを走らせるスレッドで走らせ、結果を箱に入れる。箱はいつも`Result<T, String>`を持ち、中身は値か、捕まえ
/// たpanicの文言である。ほかのcrateのコードはpanicしうるが、panicはプロセスを終わらせず、この操作だけを失敗させる。
fn answer<T: Send + 'static>(job: Caught<impl FnOnce() -> T>) -> Box<dyn Any + Send> {
    let result = match panic::catch_unwind(AssertUnwindSafe(job.into_inner())) {
        Ok(value) => Ok(value),
        Err(payload) => Err(panic_text(payload)),
    };
    Box::new(Caught::new(result))
}

/// 捕まえたpanicの文言。文を持つのは`&str`と`String`のpayloadだけである。payloadを落とすこともpanicしうるので、
/// catchの下で落とす。
fn panic_text(payload: Box<dyn Any + Send>) -> String {
    let text = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    let text = match text {
        Some(text) => format!("a job panicked: {text}"),
        None => "a job panicked".into(),
    };
    drop_quietly(payload);
    text
}

/// 落とすことがcatchの下で動く値。runは、panicが出てはならない所で、走らなかった仕事と答えを落とす。登録表のlockの
/// 下、driverの静止か落とすこと、片付け、`sequence::run`の終わりの登録表、プールのスレッドである。仕事の閉包が持つもの
/// か値の`Drop`のpanicはそこで捕まえ、そのpayloadは忘れる (docs/spec/scheduler.mdの「プールの仕事」)。
struct Caught<T>(Option<T>);

impl<T> Caught<T> {
    fn new(value: T) -> Caught<T> {
        Caught(Some(value))
    }

    fn into_inner(mut self) -> T {
        self.0.take().expect("a caught value is taken once")
    }
}

impl<T> Drop for Caught<T> {
    fn drop(&mut self) {
        if let Some(value) = self.0.take() {
            drop_quietly(value);
        }
    }
}

/// `value`をcatchの下で落とす。panicのpayloadは自分のcatchの下で落とし、2度目のpanicのpayloadは忘れる。
fn drop_quietly<T>(value: T) {
    if let Err(payload) = panic::catch_unwind(AssertUnwindSafe(|| drop(value)))
        && let Err(again) = panic::catch_unwind(AssertUnwindSafe(|| drop(payload)))
    {
        mem::forget(again);
    }
}
