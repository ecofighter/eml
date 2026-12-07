//! Rustの閉包でできたエンジン。テストはこれを通してスケジューラを動かす (docs/spec/scheduler.mdの「範囲」)。

use std::mem::ManuallyDrop;
use std::sync::Arc;

use eml_heap::{Ctx, Mode};

use crate::core::WorkerCore;
use crate::exec::{Env, Exec, Halt, Place, Workers};
use crate::job::Item;
use crate::policy::Policy;
use crate::rank::Ranked;

/// workerの項を動かす閉包。workerの核、`Ctx`、項を受け取る。
pub type Enter<'a, M, P> =
    dyn Fn(&mut WorkerCore<P>, &mut Ctx<M>, Item) -> Result<(), Halt> + Send + Sync + 'a;

/// `enter`が閉包を呼ぶ`Exec`。
pub struct Script<'a, M: Mode + 'a, P: Policy + 'a> {
    core: WorkerCore<P>,
    // scriptを持つフレームの巻き戻しは`Ctx`をリークする (SM-9)
    ctx: ManuallyDrop<Ctx<M>>,
    enter: Arc<Enter<'a, M, P>>,
}

impl<'a, M: Mode + 'a, P: Policy + 'a> Script<'a, M, P> {
    pub fn new(core: WorkerCore<P>, ctx: Ctx<M>, enter: Arc<Enter<'a, M, P>>) -> Script<'a, M, P> {
        Script {
            core,
            ctx: ManuallyDrop::new(ctx),
            enter,
        }
    }
}

impl<'a, M: Mode + 'a, P: Policy + 'a> Exec for Script<'a, M, P> {
    type M = M;
    type P = P;

    unsafe fn with<R>(this: *mut Self, f: impl FnOnce(&mut WorkerCore<P>, &mut Ctx<M>) -> R) -> R {
        // SAFETY: `Exec::with`の`# Safety`により、`this`は有効で、呼び出しの間ほかに借りるものはない。
        let this = unsafe { &mut *this };
        f(&mut this.core, &mut this.ctx)
    }

    unsafe fn enter(this: *mut Self, item: Item) -> Result<(), Halt> {
        // SAFETY: `Exec::enter`の`# Safety`による。`with`と同じである。
        let this = unsafe { &mut *this };
        (this.enter)(&mut this.core, &mut this.ctx, item)
    }
}

/// workerごとに閉包を1つ持つ`Workers`。各workerの`Ctx`はそのスレッドで`Ctx::for_worker`で作り、`Retired`として戻る。
/// `resuming`で作ったものは、worker 0が前のrunから返った`Ctx`で動き、それも`Retired`として戻る。何も捕まえない。
/// panicした閉包はrunのcallbackまで巻き戻り、callbackがそれを記録する。
pub struct Scripts<'a, M: Mode + 'a, P: Policy + 'a> {
    policy: Box<dyn Fn(Place) -> P + Sync + 'a>,
    scripts: Vec<Arc<Enter<'a, M, P>>>,
    /// worker 0が続けて使う`Ctx`。最初のrunのworker 0が取る。
    resumed: Option<Ranked<Option<Ctx<M>>>>,
}

impl<'a, M: Mode + 'a, P: Policy + 'a> Scripts<'a, M, P> {
    /// worker `k`は、`policy`がそのworkerのために作る方針の下で、`scripts[k]`で項を動かす。
    pub fn new(
        policy: impl Fn(Place) -> P + Sync + 'a,
        scripts: Vec<Box<Enter<'a, M, P>>>,
    ) -> Scripts<'a, M, P> {
        Scripts {
            policy: Box::new(policy),
            scripts: scripts.into_iter().map(Arc::from).collect(),
            resumed: None,
        }
    }

    /// `new`と同じだが、worker 0は`ctx`の上で項を動かし、そのrunの`Retired`は`Some(ctx)`である。`ctx`を使うのは、これを
    /// 渡す最初のrunだけである。止まったrunの後、呼ぶ側は、次のrunに渡す前に`ctx`を回復するか落とす。worker 0で
    /// `Halt::Panicked`があった後と、どれかの`driver_kept`が真のrunの後は、呼ぶ側は`ctx`を落とさず、たどらず、回復
    /// せずに漏らす (docs/spec/scheduler.mdの「信頼の一覧」のSM-9)。
    ///
    /// # Safety
    /// `ctx`は、呼ぶスレッドがセッションのために作った`Ctx`か、セッションの前のrunが返した`Ctx`である。これを渡すrunは
    /// `Start.session`を持ち、呼ぶスレッドで動き、`Start.owners`は`ctx`のヒープの表で、`ctx`はそのrunの
    /// `config.control`の上に作ったものである。
    pub unsafe fn resuming(
        ctx: Ctx<M>,
        policy: impl Fn(Place) -> P + Sync + 'a,
        scripts: Vec<Box<Enter<'a, M, P>>>,
    ) -> Scripts<'a, M, P> {
        Scripts {
            resumed: Some(Ranked::new(Some(ctx))),
            ..Scripts::new(policy, scripts)
        }
    }
}

impl<'a, M: Mode + 'a, P: Policy + 'a> Workers for Scripts<'a, M, P> {
    type Exec = Script<'a, M, P>;
    type Retired = Option<Ctx<M>>;

    fn policy(&self, place: Place) -> P {
        (self.policy)(place)
    }

    unsafe fn on_worker(
        &self,
        mut env: Env<'_, P>,
        run: impl FnOnce(*mut Script<'a, M, P>) -> Result<(), Halt>,
    ) -> Option<Ctx<M>> {
        // メインのworkerの止める語と筋書きは、worker 0..N-1の後にある
        let k = match env.place() {
            Place::Worker(k) => k as usize,
            Place::Main => env.control().limits().workers,
        };
        let enter = self.scripts[k].clone();
        let core = env.take_core().expect("the core is taken once");
        let ctx = match &self.resumed {
            // 続ける`Ctx`は1回のrunでだけ使う。2回目のrunのfactoryは`run`を呼ばずに戻る
            Some(resumed) => resumed.hold().take()?,
            None => Ctx::for_worker(env.control().clone(), env.owners(), env.host().clone(), k),
        };
        // `Ctx`はそのままscriptの`ManuallyDrop`に入るので、後のpanicがそれを落とすことはない
        let mut script = Script::new(core, ctx, enter);
        let _ = run(&mut script);
        let Script { core, ctx, enter } = script;
        // フレームのほかのものを先に落とすので、`Ctx`が`ManuallyDrop`の外にある間はどの落とし方も動かない
        drop(core);
        drop(enter);
        drop(env);
        Some(ManuallyDrop::into_inner(ctx))
    }
}
