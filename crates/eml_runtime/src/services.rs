//! 生成したコードが冷たい道で呼ぶサービス (docs/spec/native.mdの「安全点」、「巻き戻しの地点」、「externの失敗」)。
#![allow(unsafe_code)]

use eml_heap::{ArithFault, BEAT, Ctx, Fault, IDLE, Mode, Raised, Stop, Word};
use eml_sched::error::{CodeAt, RunFault, Slot, TRACE_SLOTS, Trace, Trail};
use eml_steps::limit::{self, Hit, Probe, Site};

use crate::arch;
use crate::enter::{Fatal, Raise};
use crate::image::{
    CAUSE_BITS, CAUSE_EFFECTFUL, CAUSE_OVERFLOW, CAUSE_PANICS, CAUSE_PURE, CAUSE_ZERO, ENTRY_AT,
    NO_EFFECT, RAISE_BOTTOM, RAISE_IO, RAISE_NONE, RAISE_PANIC,
};
use crate::limits::{self, DEPTH_MESSAGE, IO_RESOURCE_LIMIT, Limit};
use crate::par;
use crate::trace;
#[cfg(all(
    not(miri),
    any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
))]
use crate::trace::{Live, Words, walk};
use crate::worker::{self, Bottom, Running, Worker};
use eml_sched::error::RuntimeError;
use eml_sched::job::Root;

crate::entries::table! {
    pub(crate) export const SERVICES;

    /// 失敗を起こさない安全点の冷たい側。ループの頭と、失敗を起こさない入口が呼ぶ。`function`は呼んだ関数の
    /// コードのアドレスである。止める語を見てから、スタックポインタが`stack_limit`より下なら、上限の表を地点`Defers`で
    /// 引いて、続けるか止めるかを決める。表はそこで失敗を起こさない (docs/spec/native.mdの「安全点」、「タスクの上限」)。
    ///
    /// # Safety
    /// `ctx.runtime()`は`worker::of`の前提を満たす`Worker`を指し、`ctx.jmp`は置いてある (`eml_enter`の中である)。
    /// このworkerのスレッドから呼ぶ。`ctx`は関数の入口かループの頭の状態で、`heap_mut`の前提を守っている
    /// (`evv`は有効なevidenceの一覧である)。置いた失敗はない。このworkerの輪の記録は、どれも生きているフレームの
    /// ものである。拍がそれを昇格するためである (`par::Latent`の約束)。`run`が`enter`で入ったコードの関数の入口とループの
    /// 頭は、どれも満たす
    /// (docs/spec/native.mdの「実行の始めと終わり」、「`par`」)。
    pub shim[Service] fn eml_rt_safepoint(ctx, function: i64) {
        let at = Some(CodeAt { function: function as usize, site: None });
        // SAFETY: 呼ぶ側の約束
        let raised = unsafe { decide(ctx, at, Site::Defers) }?;
        debug_assert!(!raised, "the limit table raised at a deferring entry");
        Ok::<(), Fatal>(())
    }

    /// 失敗を上げる。`function`は呼んだ関数のコードのアドレスで、`at`は`ENTRY_AT`か、地点の添字と原因を
    /// `image::at_word`で詰めた語である。`ENTRY_AT`では、先に地点`Entry`の安全点として判断する。何も起こさなければ
    /// `RAISE_NONE`を返し、上限の失敗を置いたら、それを入口で純粋さ`Effectful`で上げる。原因`CAUSE_ZERO`と
    /// `CAUSE_OVERFLOW`では、算術の失敗をここで置き、純粋さ`Panics`で上げる。失敗を捕まえるハンドラがあれば、その節の
    /// 引数を`out`に書いて類 (`RAISE_PANIC`か`RAISE_IO`) を返す。書いた語の参照はどれも`out`を通して節へ移り、サービスは
    /// 何も持たない。ハンドラがなく類が`Panic`なら、理由をworkerの構造体に置いて底までの中断を始め、`RAISE_BOTTOM`を
    /// 返す。底がそれを誤りにする。ほかの捕まえない失敗は、workerの構造体に記録してrunを終える
    /// (docs/spec/native.mdの「externの失敗」)。
    ///
    /// 検査モードでは、入ったときの`out[0]`を、呼んだ`eml$raise`のフレームポインタとして読む。どんな値でも安全で、
    /// フレームの記録を指さない値は空か短いバックトレースになる (docs/spec/native.mdの「バックトレース」)。
    ///
    /// # Safety
    /// 前提は`at`で2つに分かれる。どちらでも`ctx.runtime()`、`ctx.jmp`、スレッドは`eml_rt_safepoint`と同じで、
    /// `out`は書ける4語を指す。
    /// - `ENTRY_AT`: `eml_rt_safepoint`と同じく、`ctx`は関数の入口の状態で、`heap_mut`の前提を守っている (`evv`は
    ///   その入口のevidenceの一覧である)。置いた失敗はない。yieldや中断が進んでいてもよい。上限の表はそのとき失敗を起こさないので、サービスは`RAISE_NONE`を返すか、runを終える
    /// - ほかの語: `ctx`は失敗した地点の状態で、`heap_mut`の前提を守っている (`evv`はその地点のevidenceの一覧である)。
    ///   原因が算術の失敗でなければ、上げる失敗を置いてある。yieldも中断も進んでいない
    pub shim[Service] fn eml_rt_failed(ctx, function: i64, at: i64, out: ptr) -> i64 {
        let (site, cause) = if at == ENTRY_AT {
            let entry = Some(CodeAt { function: function as usize, site: None });
            // SAFETY: 呼ぶ側の約束 (`ENTRY_AT`の前提)
            if !unsafe { decide(ctx, entry, Site::Entry) }? {
                return Ok(RAISE_NONE);
            }
            (None, CAUSE_EFFECTFUL)
        } else {
            let site = at >> CAUSE_BITS;
            debug_assert!(u32::try_from(site).is_ok(), "a site word is not an index");
            (u32::try_from(site).ok(), at & ((1 << CAUSE_BITS) - 1))
        };
        // yieldや中断の中の入口では上限の表が失敗を起こさないので、yieldを確かめるのは判断の後である。中断の途中で
        // 失敗が上がると、節の`yield_abort`が前のyieldを上書きし、底までの中断なら前の理由を上書きする。そうならない
        // ことは生成したコードの形が守るが、どのビルドでも確かめ、どのビルドでも同じ誤りにする
        // (docs/spec/native.mdの「externの失敗」)
        if ctx.yielding() != 0 {
            let fault = RunFault::Internal("a failure is raised while a yield is in flight");
            let at = Some(CodeAt { function: function as usize, site });
            // SAFETY: 呼ぶ側の約束 (`eml_rt_safepoint`と同じ`ctx.runtime()`)
            return Err(unsafe { worker::record(ctx, fault, at) });
        }
        let purity = match cause {
            CAUSE_ZERO | CAUSE_OVERFLOW => {
                let fault = if cause == CAUSE_ZERO {
                    ArithFault::DivisionByZero
                } else {
                    ArithFault::IntegerOverflow
                };
                let previous = ctx.set_fault(Fault::Arith(fault));
                debug_assert!(previous.is_none(), "a fault was already parked");
                // 算術の失敗はどれも`Panics`の類である (docs/spec/native.mdの「行の下ろし方」)
                CAUSE_PANICS
            }
            cause => cause,
        };
        debug_assert!((CAUSE_PURE..=CAUSE_EFFECTFUL).contains(&purity), "a cause word is unknown");
        let at = Some(CodeAt { function: function as usize, site });
        let Some(fault) = ctx.take_fault() else {
            let fault = RunFault::Internal("a failure was raised with nothing parked");
            // SAFETY: 上と同じ
            return Err(unsafe { worker::record(ctx, fault, at) });
        };
        // SAFETY: 上と同じ
        let worker = unsafe { worker::of(ctx) };
        if fault == Fault::Engine && worker.panic.is_none() {
            let fault = RunFault::Internal("a parked panic has no message");
            // SAFETY: 上と同じ
            return Err(unsafe { worker::record(ctx, fault, at) });
        }
        // 上げ直したpanicは、最初に上げた位置を保つ (docs/spec/native.mdの「externの失敗」)
        let at = match (&fault, worker.panic.as_ref()) {
            (Fault::Engine, Some(parked)) => parked.at.or(at),
            _ => at,
        };
        let (panic_effect, io_effect) = worker.raise_effects();
        let class = class(&fault, purity);
        let effect = match class {
            Some(Class::Panic) => panic_effect,
            Some(Class::Io(_)) => io_effect,
            None => NO_EFFECT,
        };
        // `NO_EFFECT`は`u16`に収まらないので、ハンドラを探さない
        let found = match u16::try_from(effect) {
            // SAFETY: 呼ぶ側の約束。`ctx`は`heap_mut`の前提を守っている
            Ok(number) => unsafe { ctx.ev_find(number) }.map_err(|error| error.park(ctx))?,
            Err(_) => None,
        };
        let (Some(class), Some(ev)) = (class, found) else {
            // 上限で起こした中断がここで捕まらずに終わるなら、類を項のものに戻してから止める。上限の安全点で
            // handlerがないときと同じである (docs/spec/native.mdの「タスクの上限」)
            let jmp = ctx.jmp().addr();
            // SAFETY: 上と同じ。この借用は、下でバックトレースを作り終えるまでに終わる
            let (worker, inner) = unsafe { worker::split(ctx) };
            limits::settled(worker, inner);
            // `par`の子か仕事が運んできたpanicの上げ直しは、子の記録を使う (docs/spec/native.mdの「バックトレース」)
            let carried = match (&fault, worker.panic.as_mut()) {
                (Fault::Engine, Some(parked)) if M::CHECKED => parked.trace.take(),
                _ => None,
            };
            let loads = worker.loads();
            // 捕まえないと分かるのはここだけで、フレームはまだ残り、巻き戻しは始まっていない。検査モードでだけたどり、
            // releaseモードは何も払わない (docs/spec/native.mdの「バックトレース」)
            let trace = if M::CHECKED {
                // このフレームから`eml_enter`のstubまでを、`room`個の枠にたどる
                let stack = |room: usize| -> Vec<Slot> {
                    #[cfg(all(
                        not(miri),
                        any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
                    ))]
                    {
                        let sp = arch::stack_pointer();
                        let lo = out.addr();
                        if !(lo.is_multiple_of(8) && sp <= lo && lo.checked_add(32).is_some_and(|end| end <= jmp)) {
                            return Vec::new();
                        }
                        // SAFETY: `ctx.jmp`は、この呼び出しを囲む`eml_enter`の、このスレッドのバッファである (呼ぶ側の
                        // 約束で、`eml_rt_safepoint`と同じ)。だから、このスレッドのスタックの生きているフレームの中にある。
                        // `sp`は今のこのスレッドのスタックポインタである。項はスタックを切り替えないので、`[sp, jmp)`は、
                        // 今のフレームと生きている祖先の間にある、そのスタックの切れ目のない1つの部分である。`lo`がその
                        // 中にあることは確かめた
                        let live = unsafe { Live::new(lo, jmp) };
                        let stub = (jmp, jmp.saturating_add(size_of::<arch::JmpBuf>()));
                        let keep = |ra: usize| loads.function(ra - 1).is_some();
                        live.word(lo).map_or_else(Vec::new, |start| {
                            walk(&live, start, lo + 32, stub, room, keep)
                        })
                    }
                    #[cfg(not(all(
                        not(miri),
                        any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
                    )))]
                    {
                        let _ = (jmp, loads, room);
                        Vec::new()
                    }
                };
                match carried {
                    // その場で動いた子の記録は、親のフレームまで届いている
                    Some(trace) if !trace.is_open() => Some(*trace),
                    Some(trace) => trace::close(*trace, stack),
                    None => Trace::closed(stack(TRACE_SLOTS)),
                }
            } else {
                None
            };
            if class == Some(Class::Panic) {
                // SAFETY: 上と同じ
                return unsafe { to_bottom(ctx, fault, at, trace) };
            }
            // SAFETY: 上と同じ
            return Err(unsafe { uncaught(ctx, fault, at, trace) });
        };
        // 組み込みの`Panic`と`IO`の操作はどちらも1つだけである (`load`が確かめる)。evvはevidenceだけを持つ。
        // SAFETY: `ev`は`ev_find`が`dup`したevidenceで、この関数がその参照を持つ
        let clause = unsafe { ctx.ev_clause(ev, 0) }.map_err(|error| error.park(ctx))?;
        let message = match fault {
            // SAFETY: 上と同じ。語を置いたのは`park_panic`か`park_carried`で、その参照は`take`でここへ移る
            Fault::Engine => unsafe { worker::of(ctx) }.panic.take().expect("checked above").message,
            fault => ctx.fresh_string(&fault.to_string()),
        };
        let out = out.cast_mut();
        // SAFETY: 呼ぶ側の約束により、`out`は書ける4語を指す
        unsafe {
            out.write(clause);
            out.add(1).write(ev);
            match class {
                Class::Panic => {
                    out.add(2).write(message);
                    Ok::<i64, Fatal>(RAISE_PANIC)
                }
                Class::Io(kind) => {
                    out.add(2).write(Word::from_bits(kind as usize));
                    out.add(3).write(message);
                    Ok(RAISE_IO)
                }
            }
        }
    }

    /// 着地の印が中断の宛先のevidenceである地点の冷たい側。ヒープのダミーを返し、着地したフレームはそれを印を持つ
    /// `apply`の結果に束縛する (docs/spec/native.mdの「巻き戻しの地点」)。上限で起こした中断なら、着地したので類を
    /// `Task`に戻す (docs/spec/native.mdの「タスクの上限」)。
    ///
    /// # Safety
    /// `eml_rt_safepoint`と同じ。
    pub shim[Service] fn eml_rt_landed(ctx) -> obj {
        // SAFETY: 呼ぶ側の約束。どちらの借用もこの関数の中で終わる
        let (worker, ctx) = unsafe { worker::split(ctx) };
        limits::settled(worker, ctx);
        Ok::<Word, Fatal>(ctx.heap().dummy())
    }

    /// `switch`の値に合うcaseも`default`もない。LIRはそういう`switch`を許し、どのビルドでも内部の誤りでrunを終える
    /// (docs/spec/lir.mdの「実行の意味」)。生成したコードは呼び出しの後でtrapし、ここから戻らない。
    ///
    /// # Safety
    /// `ctx.runtime()`は`worker::of`の前提を満たす`Worker`を指し、`ctx.jmp`は置いてある(`eml_enter`の中である)。
    /// このworkerのスレッドから呼ぶ。
    pub shim[Service] fn eml_rt_no_case(ctx) {
        // SAFETY: 呼ぶ側の約束
        Err::<(), Fatal>(unsafe { worker::record(ctx, NO_CASE, None) })
    }

    /// yieldを受ける用意のない所へ、yieldが戻った。`yields`の印の誤りである。
    ///
    /// # Safety
    /// `eml_rt_no_case`と同じ。
    pub shim[Service] fn eml_rt_misplaced_yield(ctx) {
        // SAFETY: 呼ぶ側の約束
        Err::<(), Fatal>(unsafe { worker::record(ctx, MISPLACED_YIELD, None) })
    }
}

/// `eml_rt_misplaced_yield`の誤り。
const MISPLACED_YIELD: RunFault =
    RunFault::Internal("a yield returned to code that does not expect it");

/// `eml_rt_no_case`の誤り。
const NO_CASE: RunFault = RunFault::Internal("a switch has no case for its value");

/// 安全点の判断。止める語を見てから、スタックポインタが`stack_limit`より下なら、上限の表を地点`site`で引く。
/// 下でなければ、時計が尽きているときだけ拍を打つ。上限の失敗を置いたら`Ok(true)`を返し、置いた失敗は
/// `eml_rt_failed`が入口で上げる。止めるときは誤りを記録して`Err`を返す (docs/spec/native.mdの「安全点」、「時計」、
/// 「タスクの上限」)。2つのサービスにインラインで入れるのは、比べるスタックポインタを、呼んだサービス自身のフレームの
/// ものにするためである。
///
/// # Safety
/// `eml_rt_safepoint`と同じ。
#[inline(always)]
unsafe fn decide<M: Mode>(ctx: &mut Ctx<M>, at: Option<CodeAt>, site: Site) -> Result<bool, Fatal> {
    loop {
        match ctx.poll() {
            Ok(()) => break,
            // 知らせではrunを止めない。知らせが立っている間に立った止めるビットを見落とさないよう、もう1度確かめる。
            // 下ろすのは、このworkerの核の番号の語である。`Heap::worker()`は論理的なworker IDで、止める語の添字では
            // ない (docs/spec/object-model.mdの「論理的なworker ID」)。ここでは何も集めず、知らせはこのworkerが次に
            // 受け箱を取るとき (`Inbox`か集め) に受け取る (docs/spec/native.mdの「安全点」)
            Err(Stop::Notice) => {
                // SAFETY: 呼ぶ側の約束。この借用はこの文で終わる
                let k = unsafe { worker::of(ctx) }.core.index();
                ctx.heap().control().take_notice(k as usize);
            }
            Err(stop) => {
                // SAFETY: 呼ぶ側の約束。`ctx.runtime()`は`worker::of`の前提を満たす`Worker`を指す
                return Err(unsafe { worker::record(ctx, RunFault::Stopped(stop), at) });
            }
        }
    }
    let sp = arch::stack_pointer();
    if sp >= ctx.stack_limit() {
        // 拍は何も求めない戻りでだけ打つ。上限の失敗を置く道と止まる道は、拍に届かない
        // (docs/spec/native.mdの「時計」)
        if ctx.clock() < 0 {
            // SAFETY: 呼ぶ側の約束
            unsafe { beat(ctx) }?;
        }
        return Ok(false);
    }
    let hit = {
        // SAFETY: 呼ぶ側の約束。どちらの借用もこのブロックで終わる
        let (worker, ctx) = unsafe { worker::split(ctx) };
        limit_hit(worker, ctx, sp, site)
    };
    match hit {
        Hit::Stay => Ok(false),
        // SAFETY: 呼ぶ側の約束
        Hit::Raise => unsafe { raise_limit(ctx, at) }.map(|()| true),
        // SAFETY: 呼ぶ側の約束
        Hit::Stop => Err(unsafe { depth_limit(ctx, at) }),
    }
}

/// 時計が尽きた入口の拍。輪が空でなくyieldの途中でなければ、いちばん古いforkを昇格する。その後、輪が空でなければ
/// 時計を`BEAT`に、空なら`IDLE`にする (docs/spec/native.mdの「時計」)。
///
/// # Safety
/// `eml_rt_safepoint`と同じ。
#[cold]
#[inline(never)]
unsafe fn beat<M: Mode>(ctx: &mut Ctx<M>) -> Result<(), Fatal> {
    // SAFETY: 呼ぶ側の約束
    let (worker, ctx) = unsafe { worker::split(ctx) };
    if worker.latent.len() > 0 && ctx.yielding() == 0 {
        // SAFETY: 呼ぶ側の約束により`ctx`は関数の入口かループの頭の状態で、`heap_mut`の前提を守っている。yieldの途中で
        // ないことは上で確かめた。輪の記録は、このworkerのjoinしていないforkの生きている記録である
        unsafe { par::promote(worker, ctx) }?;
    }
    ctx.set_clock(if worker.latent.len() > 0 { BEAT } else { IDLE });
    Ok(())
}

/// スタックポインタ`sp`が`stack_limit`より下の安全点で、上限の表を引く。`Raise`なら類を`Aborting`にしてから返す。
/// 測っていないworkerは、どの類でも止まる (docs/spec/native.mdの「タスクの上限」)。
fn limit_hit<M: Mode>(worker: &mut Worker<'_>, ctx: &mut Ctx<M>, sp: usize, site: Site) -> Hit {
    let Some(bounds) = worker.limits.bounds else {
        return Hit::Stop;
    };
    let hit = limit::hit(Probe {
        class: worker.limits.class,
        yielding: ctx.yielding() != 0,
        site,
        beyond_grace: sp < bounds.hard,
        over_real: sp < bounds.real,
    });
    if hit == Hit::Raise {
        limits::set(worker, ctx, Limit::Aborting);
    }
    hit
}

/// 上限の失敗を起こす。`IO`のhandlerがあれば、種類`ResourceLimit`の失敗を置いて戻る。置いた失敗は`eml_rt_failed`が
/// 上げる。なければ類を`Task`に戻し、深さの上限の誤りで止める (docs/spec/native.mdの「タスクの上限」)。ヒープの誤りで
/// 戻る2つの道は、類を`Aborting`のままにする。その誤りは致命的で、workerはもう項を動かさないので、類を読むものはない。
///
/// # Safety
/// `eml_rt_safepoint`と同じ。
unsafe fn raise_limit<M: Mode>(ctx: &mut Ctx<M>, at: Option<CodeAt>) -> Result<(), Fatal> {
    // SAFETY: 呼ぶ側の約束。この借用はこの文で終わる
    let io_effect = unsafe { worker::of(ctx) }.raise_effects().1;
    // `NO_EFFECT`は`u16`に収まらないので、ハンドラを探さない
    let found = match u16::try_from(io_effect) {
        // SAFETY: 呼ぶ側の約束。`ctx`は関数の入口の状態で、`heap_mut`の前提を守っている
        Ok(number) => unsafe { ctx.ev_find(number) }.map_err(|error| error.park(ctx))?,
        Err(_) => None,
    };
    let Some(ev) = found else {
        {
            // SAFETY: 呼ぶ側の約束。どちらの借用もこのブロックで終わる
            let (worker, ctx) = unsafe { worker::split(ctx) };
            limits::set(worker, ctx, Limit::Task);
        }
        // SAFETY: 呼ぶ側の約束
        return Err(unsafe { depth_limit(ctx, at) });
    };
    // 見つけたevidenceは、handlerがあることを知るためだけに使う。失敗を上げる`eml_rt_failed`がもう1度探す
    // SAFETY: `ev`は`ev_find`が`dup`したevidenceで、この関数がその参照を持つ
    unsafe { ctx.heap_mut().decref(ev) }.map_err(|error| error.park(ctx))?;
    let previous = ctx.set_fault(Fault::Raised(Box::new(Raised {
        kind: IO_RESOURCE_LIMIT,
        message: DEPTH_MESSAGE.into(),
    })));
    debug_assert!(previous.is_none(), "a fault was already parked");
    Ok(())
}

/// 関数の入口`at`での深さの上限の誤りを記録する。
///
/// # Safety
/// `worker::record`と同じ。
unsafe fn depth_limit<M: Mode>(ctx: &mut Ctx<M>, at: Option<CodeAt>) -> Fatal {
    // SAFETY: 呼ぶ側の約束
    unsafe { worker::record(ctx, RunFault::Stopped(Stop::DepthLimit), at) }
}

/// 失敗を捕まえうるハンドラの類。`Io`は`IOErrorKind`のタグを持つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Panic,
    Io(i64),
}

/// `purity`の行の失敗`fault`を捕まえうるハンドラの類。`Pure`の行の失敗はどちらも捕まえず、
/// `try_io`は`Effectful`の行の失敗だけを捕まえる。エンジンのpanic (`panic`の行とCの関数の補助) は
/// 純粋さによらず`Panic`である (docs/spec/native.mdの「externの失敗」)。
fn class(fault: &Fault, purity: i64) -> Option<Class> {
    let engine = *fault == Fault::Engine;
    if engine || (fault.panics() && purity != CAUSE_PURE) {
        Some(Class::Panic)
    } else {
        fault
            .io_error_kind()
            .filter(|_| purity == CAUSE_EFFECTFUL)
            .map(Class::Io)
    }
}

/// 捕まえるハンドラのない`Panic`の失敗で、底までの中断を始める。理由をworkerの構造体に置き、`exit`と同じ中断で
/// 動いているものの底まで巻き戻す。何が底かは見ない。底が理由を取り、誤りにするかを決める
/// (docs/spec/native.mdの「externの失敗」)。
///
/// # Safety
/// `eml_rt_failed`のほかの語の前提と同じで、yieldも中断も進んでいない。`fault`は`ctx`から取った失敗で、
/// `Fault::Engine`なら、workerの構造体はメッセージを持つ。
unsafe fn to_bottom<M: Mode>(
    ctx: &mut Ctx<M>,
    fault: Fault,
    at: Option<CodeAt>,
    trace: Option<Trace>,
) -> Result<i64, Fatal> {
    // SAFETY: 呼ぶ側の約束
    let worker = unsafe { worker::of(ctx) };
    let message = match fault {
        Fault::Engine => worker.panic.take().map(|parked| parked.message),
        _ => None,
    };
    // 理由を持つのは底までの中断の途中だけで、`eml_rt_failed`は中断の途中で上げた失敗を先に断っている
    worker.bottom = Some(Bottom::Panic {
        fault,
        message,
        at,
        trace: trace.map(Box::new),
    });
    // SAFETY: 呼ぶ側の約束により`ctx`は`heap_mut`の前提を守り、yieldしていないことは上で確かめた
    unsafe { ctx.exit_abort() }.map_err(|error| error.park(ctx))?;
    Ok(RAISE_BOTTOM)
}

/// 捕まえるハンドラのない失敗を`at`の誤りとして記録する。エンジンのpanicは、置いた文言を写して手放す。
///
/// # Safety
/// `worker::of`と同じ。`fault`が`Fault::Engine`なら、workerの構造体は文言を持つ。
unsafe fn uncaught<M: Mode>(
    ctx: &mut Ctx<M>,
    fault: Fault,
    at: Option<CodeAt>,
    trace: Option<Trace>,
) -> Fatal {
    // SAFETY: 呼ぶ側の約束。どちらの借用もこの関数で終わる
    let (worker, ctx) = unsafe { worker::split(ctx) };
    let message = match fault {
        Fault::Engine => worker.panic.take().map(|parked| parked.message),
        _ => None,
    };
    // SAFETY: 置いた語は`park_panic`か`park_carried`の約束により生きている文字列で、`take`でその参照はここへ移る
    let error = unsafe { panic_error(ctx, worker, fault, message, at, trace) };
    worker.keep(error)
}

/// 捕まえるハンドラのない失敗`fault`の、`at`での誤り。エンジンのpanicは、メッセージの語`message`を写して手放す。
/// ほかの失敗は`message`を持たない。根の結果の項の失敗は根のタスクの失敗として名付ける。上げた所で記録するときも、
/// 底で記録するときも、同じ誤りになる (docs/spec/native.mdの「externの失敗」)。
///
/// # Safety
/// `ctx`は`heap_mut`の前提を守っている。`message`は`Some`なら、この`ctx`のヒープか付けた塊の生きている文字列で、
/// 呼ぶ側がその参照を1つ渡す。
pub(crate) unsafe fn panic_error<M: Mode>(
    ctx: &mut Ctx<M>,
    worker: &Worker<'_>,
    fault: Fault,
    message: Option<Word>,
    at: Option<CodeAt>,
    trace: Option<Trace>,
) -> RuntimeError {
    let fault = match (fault, message) {
        // SAFETY: 呼ぶ側の約束。`copy_string`が参照を手放す
        (Fault::Engine, Some(message)) => match unsafe { ctx.copy_string(message, usize::MAX) } {
            Ok(text) => RunFault::Panicked(text),
            Err(fault) => RunFault::Extern(fault),
        },
        (Fault::Engine, None) => RunFault::Internal("a parked panic has no message"),
        (fault, message) => {
            debug_assert!(message.is_none(), "only an engine panic has a message");
            RunFault::Extern(fault)
        }
    };
    // 根の結果の項で失敗しうるのは、エントリの関数の`root_result`の呼び出しだけである。そこで捕まえられなかった
    // 失敗は、根のタスクの失敗である。これはverifierの規則ではなく、変換の作るエントリの形による。変換は根を待つ
    // エントリの関数を、`root_result`の呼び出しと`return`だけにする。手書きのLIRのエントリがほかの失敗を起こせば、
    // その名付けは誤るが、違うのは文言だけである (docs/spec/core-ir.mdの「変換の規則」)
    // 根のタスクの失敗は位置を持たないので、バックトレースも持たない
    if matches!(worker.cur.kind, Running::Root(Root::Result)) {
        worker.root_error(fault, at)
    } else {
        let mut error = worker.error_at(fault, at);
        if let RuntimeError::Fault { trace: kept, .. } = &mut error {
            *kept = trace.map(|trace| Box::new(Trail::Raw(trace)));
        }
        error
    }
}

#[cfg(test)]
mod tests {
    use eml_heap::{ArithFault, Checked, IoOp, IoReason, Stop};

    use super::*;
    use crate::exec::tests::on_native_exec;
    use crate::image::at_word;

    /// 捕まえるハンドラのない`Panic`は、上げた所では何も記録しない。サービスは理由をworkerに置き、底までの中断を
    /// 始めて`RAISE_BOTTOM`を返す。置いたpanicが位置を持てば、それが上げた地点より勝つ。算術の失敗はメッセージを
    /// 持たず、上げた地点を持つ (docs/spec/native.mdの「externの失敗」)。
    #[test]
    fn an_uncaught_panic_starts_the_abort_to_the_bottom() {
        let carried = CodeAt {
            function: 0x40,
            site: Some(7),
        };
        let raised = CodeAt {
            function: 0x80,
            site: Some(0),
        };
        on_native_exec(
            |_, c| {
                // SAFETY: `c`はrunのcallbackが受け取った`Ctx`の場所で、workerは`ctx.runtime`の後ろにある。サービスは
                // どちらの失敗でも`Ok`で戻るので、`eml_enter`の外でよい。どの借用も文の中で終わる
                unsafe {
                    let message = (*c).fresh_string("boom");
                    worker::park_carried(&mut *c, message, Some(carried), None);
                    let mut out = [Word::UNIT; 4];
                    let at = at_word(0, CAUSE_PANICS);
                    let class = eml_rt_failed::<Checked>(c, 0x80, at, out.as_mut_ptr());
                    assert_eq!(class, RAISE_BOTTOM);
                    assert_ne!((*c).yielding(), 0);
                    assert_eq!((*c).take_fault(), None);
                    let worker = worker::of(&mut *c);
                    assert_eq!(worker.panic, None);
                    let bottom = worker.bottom.take();
                    assert_eq!(
                        bottom,
                        Some(Bottom::Panic {
                            fault: Fault::Engine,
                            message: Some(message),
                            at: Some(carried),
                            trace: None,
                        })
                    );
                    (*c).yield_finish().unwrap();
                    (*c).evv_set(Word::UNIT).unwrap();
                    (*c).heap_mut().decref(message).unwrap();

                    let at = at_word(0, CAUSE_ZERO);
                    let class = eml_rt_failed::<Checked>(c, 0x80, at, out.as_mut_ptr());
                    assert_eq!(class, RAISE_BOTTOM);
                    let bottom = worker::of(&mut *c).bottom.take();
                    assert_eq!(
                        bottom,
                        Some(Bottom::Panic {
                            fault: Fault::Arith(ArithFault::DivisionByZero),
                            message: None,
                            at: Some(raised),
                            trace: None,
                        })
                    );
                    (*c).yield_finish().unwrap();
                    (*c).evv_set(Word::UNIT).unwrap();
                }
            },
            |worker| assert_eq!(worker.bottom, None),
        );
    }

    /// `Pure`の行の失敗は、`panic`の類でも`IO`の類でも捕まえない。
    #[test]
    fn a_pure_rows_fault_is_not_caught() {
        let overflow = Fault::Arith(ArithFault::IntegerOverflow);
        let missing = Fault::Io {
            op: IoOp::Open,
            name: "missing".into(),
            reason: IoReason::NotFound,
        };
        assert_eq!(class(&overflow, CAUSE_PURE), None);
        assert_eq!(class(&missing, CAUSE_PURE), None);
        assert_eq!(class(&overflow, CAUSE_PANICS), Some(Class::Panic));
        assert_eq!(class(&missing, CAUSE_PANICS), None);
        assert_eq!(
            class(&missing, CAUSE_EFFECTFUL),
            Some(Class::Io(eml_heap::externs::IO_NOT_FOUND))
        );
        assert_eq!(
            class(&Fault::Stopped(Stop::MemoryLimit), CAUSE_EFFECTFUL),
            None
        );
        assert_eq!(class(&Fault::Engine, CAUSE_PURE), Some(Class::Panic));
    }
}
