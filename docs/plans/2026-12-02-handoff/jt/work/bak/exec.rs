//! スケジューラのループが項を動かす`Exec`の実装と、`eml_enter`のただ1つの呼び手 (docs/spec/native.mdの「`eml_enter`」)。
//!
//! このファイルは、workerの持ち主`NativeExec`への参照を作らない。`Worker`、その核、`Ctx`へは、runのcallbackが受け
//! 取った1つの`*mut NativeExec`から導いた欄の場所を通してだけ届く。`ctx.runtime`を置くのは`Published::new`だけで、
//! 下ろすのはその`Drop`だけである。
#![allow(unsafe_code)]

use std::mem::ManuallyDrop;

use eml_rt::{Ctx, Word};
use eml_sched::core::WorkerCore;
use eml_sched::error::{RunFault, RuntimeError};
use eml_sched::exec::{Exec, Halt};
use eml_sched::job::{Item, Root};
use eml_sched::policy::Standard;

use crate::arch::eml_enter;
use crate::enter::{FATAL_FAULT, FATAL_PANICKED, FATAL_RECORDED, Fatal};
use crate::image::{Door, Entrances};
use crate::mode::Engine;
use crate::worker::{NATIVE_CODE, Worker};

/// 1つのworkerの`Exec`。factoryのフレームの中にあり、runの間は動かない。`Worker`は`Ctx`を持たず、`Ctx`も`Worker`を
/// 持たないので、エントリが`ctx.runtime`から作る`&mut Worker`と、エントリの`&mut Ctx`は重ならない。
pub(crate) struct NativeExec<'t, M: Engine> {
    // 持ち主のフレームの巻き戻しは`Ctx`を落とさずにリークする (SM-9)
    ctx: ManuallyDrop<Ctx<M>>,
    worker: Worker<'t>,
    entrances: *const Entrances,
}

impl<'t, M: Engine> NativeExec<'t, M> {
    pub(crate) fn new(
        ctx: ManuallyDrop<Ctx<M>>,
        worker: Worker<'t>,
        entrances: &Entrances,
    ) -> NativeExec<'t, M> {
        NativeExec {
            ctx,
            worker,
            entrances,
        }
    }

    /// `run`に自分へのポインタを1つ渡して呼び、その間`ctx.runtime`にworkerを置く。返すときにはもう置いていない。
    /// `Ctx`は`ManuallyDrop`のまま返すので、受け取った側の巻き戻しもそれを落とさない。
    pub(crate) fn run(
        mut self,
        run: impl FnOnce(*mut NativeExec<'t, M>) -> Result<(), Halt>,
    ) -> (Result<(), Halt>, ManuallyDrop<Ctx<M>>, Worker<'t>) {
        let this: *mut NativeExec<'t, M> = &raw mut self;
        let ran = {
            // SAFETY: `this`は上の局所変数を指し、`run`が戻るまで、このフレームはそれに名前で触れない
            let _published = unsafe { Published::new(this) };
            run(this)
        };
        let NativeExec { ctx, worker, .. } = self;
        (ran, ctx, worker)
    }
}

/// `ctx.runtime`にworkerを置いている間。落とすと下ろす。
struct Published<M: Engine> {
    ctx: *mut Ctx<M>,
}

impl<M: Engine> Published<M> {
    /// # Safety
    /// `this`は生きている`NativeExec`を指し、これを落とすまで動かず落ちない。その間、持ち主はそれへの参照を作らない。
    unsafe fn new(this: *mut NativeExec<'_, M>) -> Published<M> {
        let ctx = ctx_of(this);
        // SAFETY: 呼ぶ側の約束。workerの場所は`this`から導き、参照を通らない
        unsafe { (*ctx).set_runtime((&raw mut (*this).worker).cast()) };
        Published { ctx }
    }
}

impl<M: Engine> Drop for Published<M> {
    fn drop(&mut self) {
        // `Halt::Panicked`の後も、`Ctx`に許すただ1つの書き込みである (docs/spec/native.mdの「`eml_enter`」)
        // SAFETY: `new`の約束により`Ctx`はまだ生きていて、ほかに借りるものはない
        unsafe { (*self.ctx).set_runtime(std::ptr::null_mut()) };
    }
}

/// `this`の`Ctx`の場所。`ManuallyDrop`は`#[repr(transparent)]`なので、その場所は`Ctx`の場所でもある。
fn ctx_of<M: Engine>(this: *mut NativeExec<'_, M>) -> *mut Ctx<M> {
    // SAFETY: 場所を作るだけで、読み書きしない
    unsafe { (&raw mut (*this).ctx).cast() }
}

/// `this`のworkerの場所。
fn worker_of<'t, M: Engine>(this: *mut NativeExec<'t, M>) -> *mut Worker<'t> {
    // SAFETY: 場所を作るだけで、読み書きしない
    unsafe { &raw mut (*this).worker }
}

impl<'t, M: Engine> Exec for NativeExec<'t, M> {
    type M = M;
    type P = Standard;

    unsafe fn with<R>(
        this: *mut Self,
        f: impl FnOnce(&mut WorkerCore<Standard>, &mut Ctx<M>) -> R,
    ) -> R {
        // SAFETY: `Exec::with`の約束 (SM-5)。核と`Ctx`は互いに重ならない欄の場所で、2つの借用は`f`が戻ると終わる
        let (core, ctx) = unsafe { (&mut (*worker_of(this)).core, &mut *ctx_of(this)) };
        f(core, ctx)
    }

    unsafe fn enter(this: *mut Self, item: Item) -> Result<(), Halt> {
        // SAFETY: `Exec::enter`の約束。`entrances`はrunの間生きている
        let entrances = unsafe { *(*this).entrances };
        let door = match item {
            Item::Root(Root::Main) => entrances.main,
            Item::Root(Root::Result) => {
                // SAFETY: 上と同じ。この借用はこの文で終わる
                let root = unsafe { (*worker_of(this)).root.take() };
                match (entrances.root_result, root) {
                    (Some(door), Some(root)) => {
                        // SAFETY: `argv`は根の項の引数と結果の場所で、根の項はworker 0だけが動かす
                        unsafe { entrances.argv.cast::<Word>().write(root) };
                        door
                    }
                    _ => return stop(this, internal("the root's result has no entry")),
                }
            }
            // 語の参照は、失敗したrunのヒープとともに捨てる
            Item::Entry(_) | Item::Job(_) => {
                return stop(this, internal("native code runs no task or job item"));
            }
        };
        let Door { thunk, code } = door;
        // SAFETY: `run`の約束。`ctx`は`this`から導いた場所で、この呼び出しをまたいで参照を持たない
        let packed = unsafe { eml_enter(ctx_of(this).cast(), thunk, code, entrances.argv) };
        if let Err(Fatal { code, .. }) = Fatal::entered(packed) {
            return fatal(this, code);
        }
        // SAFETY: エントリは戻り、`this`から導いた借用はどれも生きていない。この借用は`ended`の間だけである
        let ended = unsafe {
            let (ctx, worker) = (&mut *ctx_of(this), &mut *worker_of(this));
            returned(ctx, worker, &entrances, item_is_main(&item))
        };
        match ended {
            Ok(()) => Ok(()),
            Err(Ended::Exit) => {
                // SAFETY: 上と同じ
                let _ = unsafe { (*ctx_of(this)).flush() };
                Err(Halt::Stopped)
            }
            Err(Ended::Error(error)) => stop(this, error),
        }
    }
}

fn item_is_main(item: &Item) -> bool {
    matches!(item, Item::Root(Root::Main))
}

/// エントリが戻った後の終わり方。
enum Ended {
    Exit,
    Error(RuntimeError),
}

/// 根の項のエントリが戻った後。`exit`の中断か、結果の始末である (docs/spec/native.mdの「実行の始めと終わり」)。
///
/// # Safety
/// `entrances.argv[0]`は読めて初期化された語で、エントリの結果を持つ。`main`の結果を根の`Task`として持つときを除き、
/// `entrances.result_rc`が真なら、その語は`decref`の`# Safety`を満たす。つまり即値か、`ctx`のヒープか付けた塊の
/// 生きている物体を指す数える語で、runがその参照を1つ持つ (`run`の約束)。
unsafe fn returned<M: Engine>(
    ctx: &mut Ctx<M>,
    worker: &mut Worker<'_>,
    entrances: &Entrances,
    main: bool,
) -> Result<(), Ended> {
    if ctx.yielding() != 0 {
        let Some(code) = worker.exit else {
            return Err(Ended::Error(internal(
                "an abort reached the bottom of the task",
            )));
        };
        // 途中のフレームは巻き戻しで片付けてある。エントリの結果は仮の値なので手放さない。中断の途中の`evv`には意味が
        // ないので、空に戻す (docs/spec/vm.md の「extern の中断」)
        // SAFETY: 中断の途中で、`Ctx`がevidenceの列を持つ
        unsafe {
            ctx.yield_finish()
                .and_then(|_| ctx.evv_set(Word::UNIT))
                .map_err(|e| Ended::Error(fault(e.into())))?;
        }
        // 先に書いた者がいても、その終了コードが勝つだけなので、結果は見ない (docs/spec/vm.md の「`Async` のタスク」)
        ctx.heap().control().exit(code);
        return Err(Ended::Exit);
    }
    // SAFETY: 呼ぶ側の約束
    let result = unsafe { entrances.argv.cast::<Word>().read() };
    if main && entrances.root_result.is_some() {
        // 始めの関数の結果は根の`Task`で、workerの構造体が結果の項まで持つ (docs/spec/native.mdの「実行の始めと終わり」)
        worker.root = Some(result);
    } else if entrances.result_rc {
        // SAFETY: 呼ぶ側の約束。結果はrunが持つ参照である
        unsafe { ctx.heap_mut().decref(result) }.map_err(|e| Ended::Error(fault(e.into())))?;
    }
    // ループは`evv`が空でyieldの途中でない項だけを閉じるので、そうでない終わりはここで誤りにする
    if !ctx.check_finished() {
        return Err(Ended::Error(internal(
            "the evidence list or a yield is left at the end",
        )));
    }
    Ok(())
}

/// `eml_fatal`で切った項。`FATAL_PANICKED`では`Ctx`から何も読まない。
fn fatal<M: Engine>(this: *mut NativeExec<'_, M>, code: u32) -> Result<(), Halt> {
    // SAFETY: エントリは戻り、`this`から導いた借用はどれも生きていない。この借用はこの文で終わる
    let worker = unsafe { &mut *worker_of(this) };
    let error = match code {
        FATAL_PANICKED => {
            worker.error = Some(internal("a runtime entry panicked"));
            return Err(Halt::Panicked);
        }
        FATAL_RECORDED => worker
            .error
            .take()
            .unwrap_or_else(|| internal("a recorded error is missing")),
        FATAL_FAULT => {
            // SAFETY: 上と同じ
            match unsafe { (*ctx_of(this)).take_fault() } {
                Some(f) => fault(RunFault::Extern(f)),
                None => internal("a fatal fault is not parked"),
            }
        }
        _ => internal("a fatal code is unknown"),
    };
    stop(this, error)
}

/// 項を`error`で止める。誤りはworkerの構造体に持ち、出力を書き出す。失敗したrunも出力と誤りの順を保つためである。
fn stop<M: Engine>(this: *mut NativeExec<'_, M>, error: RuntimeError) -> Result<(), Halt> {
    // SAFETY: `enter`の中で、`this`から導いた借用はどれも生きていない。どちらの借用もこの文で終わる
    unsafe {
        (*worker_of(this)).error = Some(error);
        let _ = (*ctx_of(this)).flush();
    }
    Err(Halt::Stopped)
}

fn fault(fault: RunFault) -> RuntimeError {
    RuntimeError::Fault {
        fault,
        function: NATIVE_CODE.to_string(),
        at: None,
    }
}

fn internal(what: &'static str) -> RuntimeError {
    fault(RunFault::Internal(what))
}

#[cfg(test)]
mod tests {
    use std::mem::ManuallyDrop;
    use std::sync::Arc;

    use eml_rt::{Buffering, Checked, Control, Ctx, HostRef, Limits, StdHost, Word};
    use eml_sched::cells::CellRef;
    use eml_sched::exec::Exec;

    use super::{NativeExec, ctx_of};
    use crate::Fatal;
    use crate::image::{Door, Entrances, Image, NO_EFFECT, Slice};
    use crate::worker::tests::with_core;
    use crate::worker::{Tables, Worker};

    crate::entries! {
        #[allow(dead_code)]
        const TOUCH;

        /// workerの数え0に1を足す。
        plain[Service] fn eml_t_touch_plain(ctx) -> i64 {
            // SAFETY: テストは、runのworkerを`ctx.runtime`に置いた`Ctx`を渡す
            unsafe { crate::worker::of(&mut *ctx) }.counts[0] += 1;
            0
        }

        /// workerの数え1に1を足し、ヒープに物体を作って手放す。
        shim[Service] fn eml_t_touch_shim(ctx) -> i64 {
            // SAFETY: 上と同じ
            unsafe { crate::worker::of(ctx) }.counts[1] += 1;
            // SAFETY: 作った物体の参照は1つで、ここで手放す
            unsafe {
                let w = ctx.heap_mut().alloc_data(0, 0, 0, false);
                ctx.heap_mut().decref(w).map_err(|_| Fatal { code: crate::FATAL_FAULT, site: 0 })?;
            }
            Ok::<i64, Fatal>(0)
        }
    }

    unsafe extern "C" fn nothing(_ctx: *mut std::ffi::c_void, _entry: *const u8, _argv: *mut u64) {}

    fn host() -> HostRef {
        HostRef::new(Arc::new(StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )))
    }

    /// 本物の`NativeExec`の上で、ループの`with`、`eml_enter`が渡す`Ctx`のポインタでの2つのエントリ、また`with`、もう
    /// 1つのエントリを順に行う。`with`の閉包は核に書き、エントリは`ctx.runtime`から届いたworkerに書く。互いが書いた所を
    /// 相手が次に読むので、どちらかが持ち主か`Worker`への参照を通ると、Miriがどちらの借用のモデルでもそれを見つける
    /// (docs/spec/native.mdの「`eml_enter`」)。
    #[test]
    fn with_then_an_entry_then_with() {
        let image = Image {
            functions: Slice::new(&[]),
            files: Slice::new(&[]),
            data: Slice::new(&[]),
            paps: Slice::new(&[]),
            entries: Slice::new(&[]),
            panic_effect: NO_EFFECT,
            io_effect: NO_EFFECT,
        };
        // SAFETY: `image`の表は空で、テストの間生きている
        let tables = unsafe { Tables::new(&image) };
        with_core(|core| {
            let ctx = Ctx::<Checked>::new(Arc::new(Control::new(Limits::default())), host());
            let mut argv = [0u64];
            let entrances = Entrances {
                main: Door {
                    thunk: nothing,
                    code: std::ptr::null(),
                },
                argv: argv.as_mut_ptr(),
                result_rc: false,
                root_result: None,
            };
            let exec = NativeExec::new(
                ManuallyDrop::new(ctx),
                Worker::new(core, &tables),
                &entrances,
            );
            let (ran, ctx, worker) = exec.run(|this| {
                // SAFETY: `this`はrunのcallbackが受け取ったポインタで、呼び出しをまたいでそれから導いた参照を持たない
                unsafe {
                    let k = NativeExec::with(this, |core, ctx| {
                        assert!(ctx.check_finished());
                        core.set_end(Word::UNIT);
                        core.index()
                    });
                    let c = ctx_of(this);
                    eml_t_touch_plain(c);
                    eml_t_touch_shim(c);
                    NativeExec::with(this, |core, ctx| {
                        ctx.reclaim_if_due();
                        core.set_root(CellRef::decode(1));
                        assert_eq!(core.index(), k);
                    });
                    eml_t_touch_plain(c);
                }
                Ok(())
            });
            assert_eq!(ran, Ok(()));
            assert_eq!(worker.counts[..2], [2, 1]);
            assert!(ctx.runtime().is_null());
            drop(worker);
            drop(ManuallyDrop::into_inner(ctx));
        });
    }
}
