//! 上限の類のテスト (docs/spec/native.mdの「タスクの上限」)。`limits.rs`は`unsafe`を持たず、テストの`unsafe`はこの
//! ファイルだけが持つ。module `stands`、`fatal`、`hooks`は`eml_enter`を通るので、Miriでは流さない。Miriで流すのは、
//! 生のポインタを通してworkerと`Ctx`を一緒に借りる着地のテスト`landing`だけである (docs/implementation/testing.mdの
//! 「`eml_runtime`の検証」)。ファイル全体がテストだが、どのmoduleにも`cfg(test)`を付ける。`eml_native`の
//! `tests/placement.rs`の走査は、ファイルでなくこの属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

/// 着地のサービスがworkerの類を戻すテスト。
#[cfg(test)]
mod landing {
    use std::sync::Arc;

    use eml_heap::{Buffering, Checked, Control, Ctx, HostRef, Limits as RunLimits, StdHost};

    use super::super::{Bounds, Limit, Limits, set};
    use crate::image::{Image, NO_EFFECT, Slice};
    use crate::loads::Loads;
    use crate::run::STACK_HARD_MARGIN;
    use crate::services::eml_rt_landed;
    use crate::worker::Worker;
    use crate::worker::tests::with_core;

    /// 類ごとに書く上限と、着地のサービス。着地のサービスは`ctx.runtime`の後ろのworkerと`Ctx`を一緒に借りる。
    /// `Aborting`なら類を`Task`に、上限を`real`に戻し、`Stops`と`Task`はそのままにする。テストは着地のたびに、
    /// `ctx.runtime`を下ろしてからworkerを名前で読む。
    #[test]
    fn returns_the_class_through_the_runtime_pointer() {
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
        // SAFETY: `image`の表は空で、テストの間生きている
        let loads = unsafe { Loads::one(&image) };
        let host = HostRef::new(Arc::new(StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )));
        with_core(|core| {
            let mut ctx = Ctx::<Checked>::new(Arc::new(Control::new(RunLimits::default())), host);
            let mut worker = Worker::new(core, &loads, eml_sched::driver::DriverKind::Virtual);
            set(&mut worker, &mut ctx, Limit::Task);
            assert_eq!(ctx.stack_limit(), usize::MAX, "an unmeasured worker");
            let bounds = Bounds::new(1 << 30, STACK_HARD_MARGIN);
            worker.limits = Limits::new(Some(bounds));
            set(&mut worker, &mut ctx, Limit::Stops);
            assert_eq!(ctx.stack_limit(), bounds.real);
            let mut landed = Vec::new();
            for class in [Limit::Aborting, Limit::Stops, Limit::Task] {
                set(&mut worker, &mut ctx, class);
                let before = ctx.stack_limit();
                ctx.set_runtime((&raw mut worker).cast());
                // SAFETY: `ctx.runtime`は生きている`Worker`を指し、`ctx.runtime`を下ろすまでworkerを名前で使わない
                let dummy = unsafe { eml_rt_landed::<Checked>(&mut ctx) };
                ctx.set_runtime(std::ptr::null_mut());
                assert_eq!(dummy, ctx.heap().dummy());
                landed.push((class, before, worker.limits.class, ctx.stack_limit()));
            }
            assert_eq!(
                landed,
                [
                    (Limit::Aborting, bounds.hard, Limit::Task, bounds.real),
                    (Limit::Stops, bounds.real, Limit::Stops, bounds.real),
                    (Limit::Task, bounds.real, Limit::Task, bounds.real),
                ]
            );
            drop(worker);
        });
    }
}

/// 代役の項の中で安全点のサービスを呼ぶテスト。サービスを呼ぶ代役は`Stand::raw`で書く。本体が呼ぶ間、トランポリンは
/// workerの構造体への参照も`Ctx`への参照も持たず、本体はworkerと`Ctx`をそのつど短く借りるので、サービスがworkerを
/// 借りる間、ほかに生きている借用はない (docs/spec/native.mdの「`eml_enter`」)。
#[cfg(all(test, not(miri)))]
mod stands {
    use std::hint::black_box;
    use std::sync::Mutex;

    use eml_heap::{Checked, Ctx, Word};
    use eml_sched::config::Finished;
    use eml_sched::error::{RunFault, RuntimeError};

    use super::super::{Bounds, Limit, Limits};
    use crate::arch;
    use crate::exec::tasks::{
        Room, Stand, Stands, deposit, one_task, run_entrances, run_stands_in,
    };
    use crate::image::Door;
    use crate::image::{ENTRY_AT, RAISE_IO, RAISE_NONE};
    use crate::services::{eml_rt_failed, eml_rt_landed, eml_rt_safepoint};
    use crate::worker::{NATIVE_CODE, Worker};
    use eml_sched::config::Sched;

    /// workerのスタックの大きさ。`real`は`top`の5 MiB下に、`hard`は7 MiB下にある。
    pub(super) const STACK: usize = 8 << 20;
    /// `IO`のエフェクトの番号。
    pub(super) const IO: u32 = 1;

    pub(super) fn room() -> Room {
        Room {
            stack: STACK,
            io_effect: IO,
            ..Room::default()
        }
    }

    /// スタックポインタが`below`より下になるまでフレームを積み、そこで`f`を呼ぶ。`f`はこのフレームの中で呼ぶので、`f`が
    /// 見るスタックポインタは比べたものと同じか、それより下である。比べたあとでフレームを外し、`f`へ末尾呼び出しで跳ぶと、
    /// `f`は比べた所より上で走る (Windowsの`rustc`はそう下ろした)。フレームはデストラクタを持たないので、`f`が
    /// `eml_fatal`で切られてもよい。
    #[inline(never)]
    pub(super) fn descend(below: usize, f: &mut dyn FnMut()) {
        let pad = black_box([0u8; 16 << 10]);
        if arch::stack_pointer() < below {
            f();
        } else {
            descend(below, f);
        }
        black_box(&pad);
    }

    /// `ctx.runtime`の後ろのworkerの上限。サービスが作った借用の後でも読めるように、そのつど生のポインタから写す。
    ///
    /// # Safety
    /// `Stand::raw`の代役の中で、サービスの呼び出しの外で呼ぶ。`ctx`はその項の`Ctx`で、ほかに生きているworkerの借用は
    /// ない。
    pub(super) unsafe fn limits_of(ctx: *mut Ctx<Checked>) -> Limits {
        // SAFETY: 呼ぶ側の約束
        unsafe { (*(*ctx).runtime().cast::<Worker<'_>>()).limits }
    }

    /// `ctx.runtime`の後ろのworkerに、タスクの終わり方を預ける。
    ///
    /// # Safety
    /// `limits_of`と同じ。
    pub(super) unsafe fn deposit_raw(ctx: *mut Ctx<Checked>) {
        // SAFETY: 呼ぶ側の約束。借用はこの文で終わる
        deposit(unsafe { &mut *(*ctx).runtime().cast::<Worker<'_>>() });
    }

    /// `IO`のhandlerのevidenceを`evv`に積み、そのevidenceの参照を1つ返す。
    ///
    /// # Safety
    /// 代役の中で、サービスの呼び出しの外で呼ぶ。`evv`は`()`である。
    pub(super) unsafe fn install_io(ctx: *mut Ctx<Checked>) -> Word {
        // SAFETY: 呼ぶ側の約束。借用はこの関数で終わり、どの語も渡す先に参照を1つずつ渡す
        unsafe {
            let ctx = &mut *ctx;
            let outer = ctx.evv_get().unwrap();
            let ev = ctx.ev_new(IO as u16, 1, Word::UNIT, outer).unwrap();
            let evv = ctx.evv_get().unwrap();
            let installed = ctx.evv_enter(evv, ev).unwrap();
            ctx.evv_set(installed).unwrap();
            ev
        }
    }

    /// `install_io`の逆。`evv`を`()`に戻し、evidenceの参照を手放す。
    ///
    /// # Safety
    /// `install_io`と同じ。`ev`は`install_io`が返したものである。
    pub(super) unsafe fn remove_io(ctx: *mut Ctx<Checked>, ev: Word) {
        // SAFETY: 呼ぶ側の約束。借用はこの関数で終わる
        unsafe {
            let ctx = &mut *ctx;
            ctx.evv_set(Word::UNIT).unwrap();
            ctx.heap_mut().decref(ev).unwrap();
        }
    }

    /// `main`が根のタスクを1つ置き、そのタスクの項が`start`を動かすrun。
    ///
    /// # Safety
    /// `run_stands_in`と同じ。`start`は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す。
    pub(super) unsafe fn run_task(start: Stand<'_>) -> Result<Finished, RuntimeError> {
        let stands = Stands {
            main: one_task(|_| Word::UNIT),
            start,
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: `main`は即値の閉包のタスクを置くだけで、`start`は呼ぶ側の約束による
        unsafe { run_stands_in(&stands, 1, room()) }
    }

    pub(super) fn depth_limit() -> RuntimeError {
        RuntimeError::Fault {
            fault: RunFault::Stopped(eml_heap::Stop::DepthLimit),
            function: NATIVE_CODE.to_string(),
            at: None,
            trace: None,
        }
    }

    /// タスクの項の中で、`real`より下、`hard`より上の関数の入口に来た。handlerがあるので、`ENTRY_AT`の
    /// `eml_rt_failed`は類を`Aborting`にして上限を`hard`に下げ、`ResourceLimit`の失敗を置いて、それを上げる。
    /// サービスは`IO`の節を返す。種類のタグは9で、`eml_lir::IO_RESOURCE_LIMIT`と同じ値である
    /// (`eml_native`の`tests/placement.rs`の`the_limit_raise_kind_is_io_resource_limit`が結ぶ)。着地すると、類は`Task`に、
    /// 上限は`real`に戻る。
    #[test]
    fn a_task_over_real_raises() {
        let seen = Mutex::new(None);
        let start = Stand::raw(|c, _| {
            // SAFETY: 代役の中で、サービスの呼び出しの外である
            let opened = unsafe { limits_of(c) };
            let bounds = opened.bounds.expect("a started worker is measured");
            // SAFETY: 上と同じ。`evv`は`()`である
            let (opened, ev) = unsafe { ((opened.class, (*c).stack_limit()), install_io(c)) };
            let mut hit = None;
            let mut out = [Word::UNIT; 4];
            descend(bounds.real, &mut || {
                // SAFETY: 代役は`run`の`eml_enter`の中にあり、生きている借用はない。`out`は4語である
                let class = unsafe { eml_rt_failed::<Checked>(c, 0, ENTRY_AT, out.as_mut_ptr()) };
                // SAFETY: サービスの借用は戻った
                hit = Some((class, unsafe { limits_of(c) }.class, unsafe {
                    (*c).stack_limit()
                }));
            });
            // SAFETY: `out`の語の参照はこのテストが受けた。節は新しいevidenceの`()`である
            let message = unsafe {
                (*c).heap_mut().decref(out[1]).unwrap();
                (*c).copy_string(out[3], usize::MAX).unwrap()
            };
            // SAFETY: 上と同じ
            unsafe { eml_rt_landed::<Checked>(c) };
            // SAFETY: サービスの借用は戻った
            let landed = (unsafe { limits_of(c) }.class, unsafe { (*c).stack_limit() });
            *seen.lock().unwrap() = Some((
                bounds,
                opened,
                hit,
                (out[0], out[2].bits(), message),
                landed,
            ));
            // SAFETY: `ev`は`install_io`が返した。サービスの呼び出しの外である
            unsafe {
                remove_io(c, ev);
                deposit_raw(c);
            }
        });
        // SAFETY: 代役は`cells`と核に何も渡さない
        let finished = unsafe { run_task(start) };
        assert!(finished.is_ok(), "{finished:?}");
        let (bounds, opened, hit, raised, landed) = seen.lock().unwrap().take().unwrap();
        let Bounds { hard, real } = bounds;
        assert_eq!(opened, (Limit::Task, real));
        assert_eq!(hit, Some((RAISE_IO, Limit::Aborting, hard)));
        assert_eq!(
            raised,
            (
                Word::UNIT,
                9,
                "the call depth limit is exceeded".to_string()
            )
        );
        assert_eq!(landed, (Limit::Task, real));
    }

    /// 起こさない入口 (`eml_rt_safepoint`。EPの補助の関数の入口など) は、`real`より下でも続ける。類も上限も
    /// 変わらない。
    #[test]
    fn a_deferring_entry_continues_below_real() {
        let seen = Mutex::new(None);
        let start = Stand::raw(|c, _| {
            // SAFETY: 代役の中で、サービスの呼び出しの外である。`evv`は`()`である
            let (bounds, ev) = unsafe { (limits_of(c).bounds.unwrap(), install_io(c)) };
            descend(bounds.real, &mut || {
                // SAFETY: 代役は`run`の`eml_enter`の中にあり、生きている借用はない
                unsafe { eml_rt_safepoint::<Checked>(c, 0) };
                // SAFETY: サービスの借用は戻った
                let after = (unsafe { limits_of(c) }.class, unsafe { (*c).stack_limit() });
                *seen.lock().unwrap() = Some((after, bounds.real));
            });
            // SAFETY: `ev`は`install_io`が返した。サービスの呼び出しの外である
            unsafe {
                remove_io(c, ev);
                deposit_raw(c);
            }
        });
        // SAFETY: 代役は`cells`と核に何も渡さない
        let finished = unsafe { run_task(start) };
        assert!(finished.is_ok(), "{finished:?}");
        let (after, real) = seen.lock().unwrap().take().unwrap();
        assert_eq!(after, (Limit::Task, real));
    }

    /// yieldの中のタスクの項の入口は、上限の表のとおり`hard`より下でも続ける (docs/spec/native.mdの「タスクの上限」)。
    /// `ENTRY_AT`の`eml_rt_failed`は、yieldが進んでいないことを判断の後で確かめるので、`RAISE_NONE`を返す。類も
    /// 上限も変わらない。
    #[test]
    fn an_entry_during_a_yield_continues_below_hard() {
        let seen = Mutex::new(None);
        let start = Stand::raw(|c, _| {
            // SAFETY: 代役の中で、サービスの呼び出しの外である。`evv`は`()`である。`ev_find`が返す宛先の参照は
            // `yield_abort`へ移り、`yield_finish`が手放す
            let (bounds, ev) = unsafe {
                let bounds = limits_of(c).bounds.unwrap();
                let ev = install_io(c);
                let target = (*c).ev_find(IO as u16).unwrap().unwrap();
                (*c).yield_abort(target, Word::UNIT).unwrap();
                (bounds, ev)
            };
            descend(bounds.hard, &mut || {
                let mut out = [Word::UNIT; 4];
                // SAFETY: 代役は`run`の`eml_enter`の中にあり、生きている借用はない。`out`は4語である
                let class = unsafe { eml_rt_failed::<Checked>(c, 0, ENTRY_AT, out.as_mut_ptr()) };
                // SAFETY: サービスの借用は戻った
                let after = (unsafe { limits_of(c) }.class, unsafe { (*c).stack_limit() });
                *seen.lock().unwrap() = Some((class, after, bounds.real));
            });
            // SAFETY: yieldの中で、κの欄は空である。節は`()`である。`ev`は`install_io`が返した
            unsafe {
                assert_eq!((*c).yield_finish().unwrap(), Word::UNIT);
                remove_io(c, ev);
                deposit_raw(c);
            }
        });
        // SAFETY: 代役は`cells`と核に何も渡さない
        let finished = unsafe { run_task(start) };
        assert!(finished.is_ok(), "{finished:?}");
        let (class, after, real) = seen.lock().unwrap().take().unwrap();
        assert_eq!((class, after), (RAISE_NONE, (Limit::Task, real)));
    }

    /// 根の項は`Stops`で開く。この代役はサービスを呼ばないので、借りた形で受け取る。
    #[test]
    fn a_root_item_opens_with_stops() {
        let seen = Mutex::new(None);
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                let real = worker.limits.bounds.unwrap().real;
                *seen.lock().unwrap() = Some((worker.limits.class, ctx.stack_limit() == real));
                // SAFETY: 根の項の`argv`は少なくとも1語である
                unsafe { argv.write(Word::UNIT) };
            }),
            start: Stand::idle(),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に何も渡さない
        let finished = unsafe { run_stands_in(&stands, 1, room()) };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(*seen.lock().unwrap(), Some((Limit::Stops, true)));
    }

    /// 根の結果の項も`Stops`で開く。下ろしたコードの入口の関数は失敗を起こさない安全点を持つが、`Stops`の項では、
    /// どの安全点も`real`を越えれば止まり、失敗を上げる道を通らない (docs/spec/native.mdの「安全点」)。
    #[test]
    fn a_root_result_item_opens_with_stops() {
        let seen = Mutex::new(None);
        let stands = Stands {
            main: one_task(|_| Word::UNIT),
            start: Stand::new(|_, worker, _| deposit(worker)),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        let result = Stand::new(|ctx, worker, argv| {
            let real = worker.limits.bounds.unwrap().real;
            *seen.lock().unwrap() = Some((worker.limits.class, ctx.stack_limit() == real));
            // SAFETY: 根の項の`argv`は少なくとも1語である。根の`Task`は即値なので、上書きして構わない
            unsafe { argv.write(Word::UNIT) };
        });
        let result_door = Door {
            params: 1,
            ..result.door()
        };
        // SAFETY: 代役は根のスコープを開き、即値の閉包のタスクを1つ置いて、その終わり方を預ける
        let finished = unsafe {
            run_entrances(
                stands.main.door(),
                stands.doors(),
                result_door,
                1,
                Sched::InOrder,
                room(),
            )
        };
        assert!(finished.is_ok(), "{finished:?}");
        assert_eq!(*seen.lock().unwrap(), Some((Limit::Stops, true)));
    }
}

/// 項を誤りで終わらせるテスト。サービスを呼ぶ代役は`Stand::raw`で書く (上の`stands`)。
#[cfg(all(test, not(miri)))]
mod fatal {
    use std::sync::Mutex;

    use eml_heap::{Checked, Ctx, Word};
    use eml_sched::error::{RunFault, RuntimeError};
    use eml_sched::fork;

    use eml_heap::{Fault, Raised};

    use super::super::{DEPTH_MESSAGE, IO_RESOURCE_LIMIT, Limit, set};
    use super::stands::{depth_limit, descend, install_io, limits_of, room, run_task};
    use crate::arch::eml_enter;
    use crate::enter::{FATAL_RECORDED, Fatal};
    use crate::exec::tasks::{Stand, Stands, current, one_task, run_stands_in};
    use crate::image::{CAUSE_EFFECTFUL, ENTRY_AT, at_word};
    use crate::services::eml_rt_failed;
    use crate::worker;

    crate::entries! {
        #[allow(dead_code)]
        const RETHROW;

        /// 入れ子の`eml_enter`が受けた符号で、項をもう1度切る。
        shim[Service] fn eml_t_rethrow(ctx, code: i64) -> i64 {
            let _ = ctx;
            Err::<i64, Fatal>(Fatal { code: code as u32, site: 0 })
        }
    }

    /// 仕事の項は`Stops`で動く。`real`より下の入口は、handlerがあっても深さの上限の誤りでrunを止める。`start`の
    /// 代役はサービスを呼ばないので借りた形で、`job`の代役は生のポインタの形である。
    #[test]
    fn a_job_over_real_stops() {
        let returned = Mutex::new(None);
        let stands = Stands {
            main: one_task(|_| Word::UNIT),
            start: Stand::new(|ctx, worker, _| {
                let me = current(worker);
                // SAFETY: `ctx`はこのworkerの項の`Ctx`で、出すタスクのIDの下にある。閉包は即値である
                let cell =
                    unsafe { fork::fork_cell(&mut worker.core, ctx, Word::UNIT, 0, me) }.unwrap();
                let run = worker
                    .core
                    .shared()
                    .lock()
                    .park(cell.encode(), me, Word::UNIT);
                assert!(run.unwrap().is_none(), "the job has not run");
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::raw(|c, _| {
                // SAFETY: 代役の中で、サービスの呼び出しの外である。`evv`は`()`である
                let (limits, _ev) = unsafe { (limits_of(c), install_io(c)) };
                assert_eq!(limits.class, Limit::Stops);
                descend(limits.bounds.unwrap().real, &mut || {
                    let mut out = [Word::UNIT; 4];
                    // SAFETY: 代役は`run`の`eml_enter`の中にあり、生きている借用はない。`out`は4語である
                    let class =
                        unsafe { eml_rt_failed::<Checked>(c, 0, ENTRY_AT, out.as_mut_ptr()) };
                    *returned.lock().unwrap() = Some(class);
                });
            }),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
        let ran = unsafe { run_stands_in(&stands, 1, room()) };
        assert_eq!(*returned.lock().unwrap(), None, "the safepoint returned");
        assert_eq!(ran, Err(depth_limit()));
    }

    /// タスクの項でも、`hard`より下の入口はhandlerがあってもrunを止める。
    #[test]
    fn a_task_beyond_hard_stops() {
        let returned = Mutex::new(None);
        let start = Stand::raw(|c, _| {
            // SAFETY: 代役の中で、サービスの呼び出しの外である。`evv`は`()`である
            let (hard, _ev) = unsafe { (limits_of(c).bounds.unwrap().hard, install_io(c)) };
            descend(hard, &mut || {
                let mut out = [Word::UNIT; 4];
                // SAFETY: 代役は`run`の`eml_enter`の中にあり、生きている借用はない。`out`は4語である
                let class = unsafe { eml_rt_failed::<Checked>(c, 0, ENTRY_AT, out.as_mut_ptr()) };
                *returned.lock().unwrap() = Some(class);
            });
        });
        // SAFETY: 代役は`cells`と核に何も渡さない
        let ran = unsafe { run_task(start) };
        assert_eq!(*returned.lock().unwrap(), None, "the safepoint returned");
        assert_eq!(ran, Err(depth_limit()));
    }

    /// 入れ子の`eml_enter`のthunk。`argv[1]`が0なら、スタックポインタが`argv[0]`より下になってから入口の安全点を
    /// 通り、1なら置いた失敗を地点0で純粋さ`Effectful`で上げる。
    ///
    /// # Safety
    /// `eml_enter`が`Thunk`として呼ぶだけである。`ctx`は代役の項の`Ctx`で、`argv`は2語である。
    unsafe extern "C" fn deep(ctx: *mut std::ffi::c_void, _entry: *const u8, argv: *mut u64) {
        let c = ctx.cast::<Ctx<Checked>>();
        // SAFETY: 呼ぶ側の約束
        let (below, what) = unsafe { (*argv as usize, *argv.add(1)) };
        let mut out = [Word::UNIT; 4];
        if what == 0 {
            descend(below, &mut || {
                // SAFETY: `eml_enter`の中にあり、生きている借用はない。`out`は4語である
                unsafe { eml_rt_failed::<Checked>(c, 0, ENTRY_AT, out.as_mut_ptr()) };
            });
        } else {
            let at = at_word(0, CAUSE_EFFECTFUL);
            // SAFETY: `eml_enter`の中にあり、生きている借用はない。`out`は4語である
            unsafe { eml_rt_failed::<Checked>(c, 0, at, out.as_mut_ptr()) };
        }
    }

    /// 入れ子の`eml_enter`で`deep`を呼び、切られたら上限を写してから、受けた符号で項を切る。
    ///
    /// # Safety
    /// `Stand::raw`の代役の中で呼ぶ。ほかに生きているworkerと`Ctx`の借用はない。
    unsafe fn enter_deep(
        c: *mut Ctx<Checked>,
        argv: [u64; 2],
        seen: &Mutex<Option<(Limit, usize)>>,
    ) {
        let mut argv = argv;
        // SAFETY: 呼ぶ側の約束。`deep`は`argv`の2語だけを読む
        let packed = unsafe { eml_enter(c.cast(), deep, std::ptr::null(), argv.as_mut_ptr()) };
        let Fatal { code, .. } = Fatal::entered(packed).unwrap_err();
        assert_eq!(code, FATAL_RECORDED);
        // SAFETY: 切られたサービスの借用は終わった
        *seen.lock().unwrap() =
            Some((unsafe { limits_of(c) }.class, unsafe { (*c).stack_limit() }));
        // SAFETY: 代役は`run`の`eml_enter`の中にあり、誤りはworkerの構造体に記録してある
        unsafe { eml_t_rethrow::<Checked>(c, i64::from(code)) };
    }

    /// handlerがなければ、上限の失敗は起こせない。類を`Task`に、上限を`real`に戻して、深さの上限の誤りで止める。
    #[test]
    fn a_raise_without_a_handler_stops_with_the_class_back() {
        let seen = Mutex::new(None);
        let real = Mutex::new(0);
        let start = Stand::raw(|c, _| {
            // SAFETY: 代役の中で、生きている借用はない
            unsafe {
                let bounds = limits_of(c).bounds.unwrap();
                *real.lock().unwrap() = bounds.real;
                enter_deep(c, [bounds.real as u64, 0], &seen);
            }
        });
        // SAFETY: 代役は`cells`と核に何も渡さない
        let ran = unsafe { run_task(start) };
        assert_eq!(ran, Err(depth_limit()));
        let real = *real.lock().unwrap();
        assert_eq!(*seen.lock().unwrap(), Some((Limit::Task, real)));
    }

    /// 上限で起こした失敗が捕まらずに`eml_rt_failed`で終わるときも、類を`Task`に、上限を`real`に戻す。入口の安全点は
    /// handlerがあるときだけ失敗を起こし、同じ`evv`で上げるので、この代役は起こした後の状態 (類`Aborting`と置いた
    /// `ResourceLimit`の失敗) を直接作り、handlerのない地点で上げる。
    #[test]
    fn an_uncaught_limit_failure_returns_the_class() {
        let seen = Mutex::new(None);
        let real = Mutex::new(0);
        let start = Stand::raw(|c, _| {
            // SAFETY: 代役の中で、サービスの呼び出しの外である。どちらの借用もこのブロックで終わる
            unsafe {
                *real.lock().unwrap() = limits_of(c).bounds.unwrap().real;
                let (worker, ctx) = worker::split(&mut *c);
                set(worker, ctx, Limit::Aborting);
                let previous = ctx.set_fault(Fault::Raised(Box::new(Raised {
                    kind: IO_RESOURCE_LIMIT,
                    message: DEPTH_MESSAGE.into(),
                })));
                assert!(previous.is_none());
            }
            // SAFETY: 生きている借用はない
            unsafe { enter_deep(c, [0, 1], &seen) };
        });
        // SAFETY: 代役は`cells`と核に何も渡さない
        let ran = unsafe { run_task(start) };
        let real = *real.lock().unwrap();
        assert!(
            matches!(
                &ran,
                Err(RuntimeError::Fault {
                    fault: RunFault::Extern(_),
                    ..
                })
            ),
            "{ran:?}"
        );
        assert_eq!(*seen.lock().unwrap(), Some((Limit::Task, real)));
    }
}

/// ほかのスレッドがworkerのスタックの範囲を読む (docs/spec/scheduler.mdの「フック」)。代役はサービスを呼ばないので、
/// 借りた形で受け取る。
#[cfg(all(test, not(miri)))]
mod hooks {
    use std::sync::Mutex;

    use eml_heap::Word;

    use super::stands::{STACK, room};
    use crate::arch;
    use crate::exec::tasks::{
        Latch, Opens, Stand, Stands, deposit, open_root, run_stands_in, spawn_on,
    };

    /// worker 1のタスクが、項の中にいるworker 0の`Signs::stack`を読む。どちらの始めたworkerも、自分の組を
    /// 書いてある。分かれた席のメインのworkerは最初の項を開くときに測るが、このrunは固定したタスクを始めないので
    /// 測っておらず、`None`を読む (docs/spec/native.mdの「タスクの上限」)。worker 0が門を待つ間に
    /// worker 1が代役に着かなければ、このテストは落ちずに止まったままになる。
    #[test]
    fn the_stack_bounds_are_read_from_another_thread() {
        let read = Latch::default();
        let own = Mutex::new(Vec::new());
        let seen = Mutex::new(None);
        let stands = Stands {
            main: Stand::new(|ctx, worker, argv| {
                let _opens = Opens(vec![&read]);
                own.lock()
                    .unwrap()
                    .push((worker.core.index(), arch::stack_pointer()));
                // SAFETY: `main`の代役の中で、`argv`はrunのものである
                let scope = unsafe { open_root(worker, argv) };
                // SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値である
                unsafe { spawn_on(ctx, worker, scope, Word::UNIT, 1) };
                // 項の中にとどまり、worker 1に読ませる
                read.wait();
            }),
            start: Stand::new(|_, worker, _| {
                let _opens = Opens(vec![&read]);
                let k = worker.core.index();
                own.lock().unwrap().push((k, arch::stack_pointer()));
                let signs = worker.core.signs();
                *seen.lock().unwrap() = Some([0, 1, 2].map(|k| signs.stack(k)));
                read.open();
                deposit(worker);
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
        let finished = unsafe { run_stands_in(&stands, 2, room()) };
        assert!(finished.is_ok(), "{finished:?}");
        let own = own.lock().unwrap().clone();
        assert_eq!(own.iter().map(|&(k, _)| k).collect::<Vec<_>>(), [0, 1]);
        let [zero, one, main] = seen.lock().unwrap().take().unwrap();
        for ((k, sp), pair) in own.into_iter().zip([zero, one]) {
            let (base, top) = pair.unwrap_or_else(|| panic!("worker {k} reads no stack"));
            assert_eq!(top - base, STACK, "worker {k}");
            assert!(
                base < sp && sp < top,
                "worker {k}: {sp:#x} is outside {base:#x}..{top:#x}"
            );
        }
        assert_eq!(
            main, None,
            "the main worker has opened no item, so it has published no stack"
        );
    }
}
