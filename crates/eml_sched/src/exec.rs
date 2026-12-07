//! エンジンがrunの手順に渡すもの。自分のworkerのfactoryと、項を動かすものである (docs/spec/scheduler.mdの「runの手順」
//! 「信頼の一覧」)。

use std::sync::Arc;

use eml_heap::{Control, Ctx, HostRef, Mode, Owners};

use crate::core::WorkerCore;
use crate::job::Item;
use crate::policy::Policy;

/// workerが止まる理由。`Stopped`は、ヒープが操作の間にあることを表す。`Panicked`は、ヒープが操作の途中にあるかもしれ
/// ないことを表すので、受け取る側はヒープを切り離し、その中の何もたどらず、確かめない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Halt {
    Stopped,
    Panicked,
}

/// workerが動く場所。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// worker `k`。止める語と欄が`k`番目である。
    Worker(u32),
    /// 分かれた席のrunのメインのworkerで、呼ぶスレッドで動く。その止める語と欄は、worker 0..N-1の後のN番目である。
    Main,
}

/// `sequence::run`が1つのworkerのfactoryに渡すもの。runの共有の部分と、1回だけ取り出せるworkerの核である。
pub struct Env<'e, P> {
    place: Place,
    control: &'e Arc<Control>,
    owners: &'e Owners,
    host: &'e HostRef,
    core: Option<WorkerCore<P>>,
}

impl<'e, P> Env<'e, P> {
    pub(crate) fn new(
        place: Place,
        control: &'e Arc<Control>,
        owners: &'e Owners,
        host: &'e HostRef,
        core: WorkerCore<P>,
    ) -> Env<'e, P> {
        Env {
            place,
            control,
            owners,
            host,
            core: Some(core),
        }
    }

    pub fn place(&self) -> Place {
        self.place
    }

    pub fn control(&self) -> &'e Arc<Control> {
        self.control
    }

    /// runのすべての`Ctx`が数える所有者の表。
    pub fn owners(&self) -> &'e Owners {
        self.owners
    }

    pub fn host(&self) -> &'e HostRef {
        self.host
    }

    /// workerの核。2回目からは`None`を返す。
    pub fn take_core(&mut self) -> Option<WorkerCore<P>> {
        self.core.take()
    }
}

/// 1つのworkerの項を動かすもの。値はfactoryのフレームの中にあり、ループはrunのcallbackが受け取ったポインタを通してだ
/// けそれに届く。
///
/// 実装する側の約束 (docs/spec/scheduler.mdの「信頼の一覧」のSM-5)。`with`は`f`に、このworkerのスレッドの核と`Ctx`を貸
/// し、`f`が戻った後はどちらの借用も持たない。`enter`はその`Ctx`の上で項を1つ、終わりか次の待ちまで動かし、ヒープが操
/// 作の途中にあるかもしれないところでpanicを捕まえたときは`Halt::Panicked`を返す。仕事の項は、`enter`が`Ok`を
/// 返す前に、仕事のIDの下で参照を1つ持つ語を渡して`WorkerCore::set_end`を1回呼び、その後はその参照を持たない。
/// `set_end`の後、項のworkerは終わりから届くどの局所の物体にも届かず、終わりは、それを受け取るworkerについて
/// `Heap::transfer_back`の`# Safety`を満たす (docs/spec/object-model.mdの「`transfer_back`」)。ほかの項は`set_end`を
/// 呼ばない。`with`は、panicが`with`か`enter`から巻き戻った後と、`enter`が
/// `Halt::Panicked`を返した後にもまた呼ばれうる。そのときスケジューラの閉包は核だけを読み書きする。ループの外で`Ctx`を
/// 借りる閉包は片付けのものだけで、それは`Ok`を返したループの後にだけ動く。
///
/// `enter`が`Halt`を返すとき、エンジンはその誤りをそのworkerの`Retired`のために持ち、runは`Cause::Halt`だけを記録する。
/// これは振る舞いの務めで、上の安全の約束の一部ではない。
pub trait Exec {
    type M: Mode;
    type P: Policy;

    /// 項の間に、核と`Ctx`を`f`に貸す。
    ///
    /// # Safety
    /// `this`は、workerの自分のスレッドでrunのcallbackが受け取ったポインタで、それから導いた参照は呼び出しをまたいで
    /// 生きていない。
    unsafe fn with<R>(
        this: *mut Self,
        f: impl FnOnce(&mut WorkerCore<Self::P>, &mut Ctx<Self::M>) -> R,
    ) -> R;

    /// `item`を終わりか次の待ちまで動かす。
    ///
    /// # Safety
    /// `with`と同じ。呼ぶ側は呼び出しをまたいで、`this`から導いたものを何も持たない。
    unsafe fn enter(this: *mut Self, item: Item) -> Result<(), Halt>;
}

/// runのworkerのfactory。`sequence::run`は、各workerの自分のスレッドで`on_worker`を1回呼ぶ。
///
/// 実装する側の約束 (docs/spec/scheduler.mdの「信頼の一覧」のSM-9)。`on_worker`は`run`を多くても1回呼ぶ。渡すポインタの
/// 先の`Exec`は、`env`から取った核と、このスレッドで`env.owners()`の上に止める語`k`で`Ctx::for_worker`が作った`Ctx`を
/// 持つ。ただし`session()`が真なら、worker 0の`Exec`は、runより長く生きる呼ぶスレッドの`Ctx`を持ってよい。最初の項の
/// 前に`Control`に対して確保するものは、どれも`run`を呼ぶ前に確保する。`run`の外でpanicせず (`policy`、`stack`、`session`も)、フレームの
/// 巻き戻しが`Ctx`を落とさずにリークするように、たとえば普通に戻るまで`ManuallyDrop`に入れて持つ。核をこのスレッドで
/// 落とし、`Ctx`を切り離して落とさずに持つ`Retired`を返す。`Retired`が持たない`Ctx`は、runより長く生きるworker 0の
/// `Ctx`だけである。止まったrunの後、貸す側は、もう一度貸す前にその`Ctx`を回復するか落とす。worker 0で
/// `Halt::Panicked`があった後の貸した`Ctx`は、貸す側が落とさず、たどらず、回復しないものである。`run`が
/// `Err(Halt::Panicked)`を返したときは、`Ctx`を切り離して包むだけにする。それでも
/// `on_worker`が巻き戻ったら、`sequence::run`はプロセスを中止する。
///
/// 成功したrunの片付けは、呼ぶスレッドで、どのヒープの物体も空ける。そのため呼ぶ側は、`sequence::run`が戻った後、
/// 終わりのどの検査よりも前に、`Outcome.retired`のすべてのヒープで別のスレッドからの解放を`Ctx::reclaim`で取り込み、
/// 呼ぶスレッドのヒープを最後にする (docs/spec/scheduler.mdの「runの終わり」)。
///
/// runのどれかの`Retiree`の`driver_kept`が真なら、呼ぶ側はそのrunのすべての`Retired`を漏らし、そのどのヒープも
/// 落とさず、回復せず、確かめない。hostのdriverは、ほかのworkerのヒープから貸した記憶を持ちうるからである
/// (docs/spec/scheduler.mdの「runの終わり」)。
pub trait Workers: Sync {
    type Exec: Exec;
    /// workerのスレッドが終わるときに残すもの。切り離した`Ctx`である。`Send`で、核を持たない。`Outcome`は、どのヒープが
    /// 操作の途中かもしれないかを言わない。factoryは、`run`が返したものを自分の`Retired`に持つ。
    type Retired: Send;

    /// `place`のworkerの方針。そのworkerのスレッドで作る。
    fn policy(&self, place: Place) -> <Self::Exec as Exec>::P;

    /// runが始める、`place`のworkerのスレッドのスタックに予約するバイト数。ページは使うにつれて確定し、Linuxでも予約は
    /// コミットに数えない (docs/spec/native.mdの「安全点」)。`None`はプラットフォームの既定である。どのスレッドも始まる前
    /// に、呼ぶスレッドで呼ぶ。
    fn stack(&self, _place: Place) -> Option<usize> {
        None
    }

    /// worker 0の`Ctx`がrunより長く生きるか。セッションの`Ctx`を貸すfactoryが真を返す。そのrunは、合わせた席でworker
    /// を1つだけ持つ (docs/spec/scheduler.mdの「runの手順」)。
    fn session(&self) -> bool {
        false
    }

    /// `env`のworkerを用意し、その`Exec`で`run`を呼び、退かせるものを返す。
    ///
    /// # Safety
    /// `sequence::run`だけが、workerごとに1回、そのworkerのスレッドで、自分が組んだ`Env`を渡して呼ぶ。
    unsafe fn on_worker(
        &self,
        env: Env<'_, <Self::Exec as Exec>::P>,
        run: impl FnOnce(*mut Self::Exec) -> Result<(), Halt>,
    ) -> Self::Retired;
}
