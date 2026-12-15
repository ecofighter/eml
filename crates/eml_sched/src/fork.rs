//! タスクが出す仕事と、仕事を取るworkerへ語が渡れるようにする印 (docs/spec/scheduler.mdの「仕事の一覧」)。

use eml_heap::{Ctx, Mode, Stop, Word};
use eml_steps::hand::Take;

use crate::cells::CellRef;
use crate::core::WorkerCore;
use crate::error::RunFault;
use crate::idle;
use crate::job::{Done, End, Job, Marked, Moved};
use crate::policy::{Point, Policy, ShellPoint};
use crate::rank;

/// 閉包が`g`で、エンジンが`site`で動かす`par`の右の子をforkする。子は新しい論理的なIDを受け、`g`にはそれへの印が付き、
/// 仕事は`Done::Join`の仕事としてこのworkerのdeckの次の段に載る。IDと仕事の通し番号を返し、joinはそれを`take_own`と
/// `wait_join`に渡す (docs/spec/scheduler.mdの「`par`のforkとjoin」)。`Err`はrunを止める誤りで、呼ぶ側がそれを記録する。
/// `fork_cell`と同じく、`g`の参照もIDも戻らない。
///
/// # Safety
/// `ctx`は`core`のworkerの`Ctx`で、forkする親のIDの下にある。`g`は`cells`のC2と`Heap::share`の`# Safety`を満たし、
/// `Ctx::heap_mut`の`# Safety`が`share`から外すどのオブジェクトにも届かず、呼ぶ側はその1つの参照を渡す (
/// docs/spec/lir.mdの「エンジンの約束」)。
pub unsafe fn fork<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    g: Word,
    site: u64,
) -> Result<(u32, u64), RunFault> {
    // SAFETY: この関数の`# Safety`により`ctx`はこのworkerのもので、`fork_worker`は`Ctx`の持つ語に触れない。
    let id = unsafe { ctx.heap_mut() }.fork_worker();
    // SAFETY: この関数の`# Safety`による。`g`はこのworkerの`Ctx`の生きた語で、呼ぶ側がその参照を渡した。
    let g = unsafe { mark(ctx, g, id) }?;
    let worker = core.index();
    let serial = idle::offer(
        core,
        Job {
            g,
            id,
            site,
            done: Done::Join { worker },
        },
    )?;
    Ok((id, serial))
}

/// joinが自分の仕事 (通し番号`serial`のもの) を、このworkerのdeckの最も上の段から、lockを取らずに取り戻す。`None`は、
/// ほかのworkerがそれを取ったことを表し、kitはその`Joined`を負う。workerのjoinは入れ子になるので、取り戻すforkは最も
/// 新しいforkである。そこにほかの通し番号のforkがあれば、どのビルドでも内部の誤りで、待ちではない
/// (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
pub fn take_own<P: Policy>(core: &mut WorkerCore<P>, serial: u64) -> Result<Option<Job>, RunFault> {
    let hand = core.hand();
    if !hand.lift() {
        return Err(RunFault::Internal("a worker forks out of its turn"));
    }
    match hand.take(serial) {
        Take::Here(job) => Ok(Some(job)),
        Take::Stolen => Ok(None),
        Take::Misuse => Err(RunFault::Internal("a join's own job is behind a newer one")),
    }
}

/// このworkerのdeckに、載せたか取られて片付いていないforkがあるか。deckの語を1回読む。項は戻る前に自分のしたforkを
/// どれもjoinするので、項の間ではdeckは空である (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
pub(crate) fn unjoined<P: Policy>(core: &WorkerCore<P>) -> bool {
    core.run_bare().pending(core.index())
}

/// 通し番号`serial`の取られた右の子が値を送るまで待ってそれを返すか、`NOTICE`のほかの止めるビットが立つまで待ってその止
/// まりを返す。条件変数で待つ前に、短い間だけ居残る。待ちは何も動かさず、driverを見ない。workerは`running`に数えられ
/// たままである (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
pub fn wait_join<P: Policy>(core: &mut WorkerCore<P>, serial: u64) -> Result<Moved, Stop> {
    let k = core.index();
    // 待ちは取られた子が計算する間続くので、眠る前と同じく、項が満たしたbinのhostをその前に起こす (
    // docs/spec/scheduler.mdの「I/Oの受け持ち」)
    core.run().ring_hosts(k);
    core.at(Point::Shell(ShellPoint::JoinWait));
    let run = core.run().clone();
    // 居残りの前に区間を1つ取る。子の`Joined`が先に届いていても、その`NOTICE`はこのworkerの安全点がもう下ろしている
    // ことがあり、語だけを読む居残りは、受け箱に値があるのに上限まで回ってしまう
    if let Some(found) = run.join_try(k, serial, core.signs()) {
        return found;
    }
    // 取られた子が短ければ、眠りと起こしの1組より早く終わるので、眠る前に短い間だけ待つ (
    // docs/spec/scheduler.mdの「`par`のforkとjoin」)
    core.at(Point::Shell(ShellPoint::Linger));
    run.linger_join(k);
    run.join_wait(k, serial, core.signs())
}

/// joinの終わり。親のIDの下で、ほかのスレッドから受けた解放を取り込み、右の終わりの語`right`を子のID`id`から移し戻し (
/// `Heap::transfer_back`)、`id`を退かせる。親の局所の値になった値を返す。ヒープの誤りは、`TransferLeak`も含めて返し、呼
/// ぶ側が記録する。
///
/// # Safety
/// `ctx`は呼ぶworkerの`Ctx`で、親のIDの下にある。`id`は`fork`がこのjoinに返したIDで、まだ退いていない。`right`は右の子
/// の値で、`id`の下でその場で動いた子の結果か`wait_join`の語であり、呼ぶ側はその1つの参照を持つ。それは`cells`のC2と
/// `Heap::transfer_back`の`# Safety`を満たす。`id`の数を変えたどのスレッドからも、この呼び出しへhappens-beforeの関係が
/// ある (`Heap::retire_worker`)。その場で動いた子はこのスレッドで動き、取られた子の`Joined`は、送り手の区間の後に親の
/// 欄のlockの下で取った (docs/spec/lir.mdの「エンジンの約束」)。
pub unsafe fn join<M: Mode>(ctx: &mut Ctx<M>, right: Word, id: u32) -> Result<Word, RunFault> {
    ctx.reclaim_if_due();
    // SAFETY: この関数の`# Safety`による。`ctx`は呼ぶworkerのもので、`transfer_back`と`retire_worker`は`Ctx`の持つ
    // 語に触れない。
    let heap = unsafe { ctx.heap_mut() };
    // SAFETY: この関数の`# Safety`による。
    unsafe { heap.transfer_back(right, id) }?;
    heap.retire_worker(id)?;
    Ok(right)
}

/// 取られた`Done::Join`の仕事の閉じ方。ループがworkerの自分のIDに戻り、解放を取り込んだ後に、終わり`end`を、仕事の
/// 通し番号とともに`Notice::Joined`として親のworker `worker`に送る。終わりには印を付けない。それは移り、仕事を取った
/// workerはその参照を持たない (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
///
/// # Safety
/// `end`は仕事の項が`WorkerCore::set_end`で置いた終わりで、呼ぶ側はその語の1つの参照を持つ
/// (docs/spec/scheduler.mdの「信頼の一覧」のSM-5)。
pub(crate) unsafe fn send_back<P: Policy>(
    core: &mut WorkerCore<P>,
    end: End,
    (worker, serial): (u32, u64),
) {
    // SAFETY: この関数の`# Safety`による。項は終わりの語の1つの参照を核に渡し、何も持たない (SM-5)。
    let value = unsafe { Moved::end(end) };
    let k = core.index();
    core.run().joined(k, worker, serial, value);
}

/// タスク`submitter`が、閉包が`g`で、エンジンが`site`で動かす`compute`の仕事を出す。仕事は新しい論理的なIDを受け、`g`に
/// はそれへの印が付き、仕事のセルがIDと出したタスクを記録し、仕事はこのworkerの開いた一覧に出る。仕事のセルを返す。仕事
/// の終わりは、仕事の項が閉じるときにそこへ届く (docs/spec/scheduler.mdの「仕事の一覧」)。
/// `Err`はrunを止める誤りで、呼ぶ側がそれを記録する。`g`の参照もID`c`も戻らず、runが終わるまでヒープが両方を持つ。
///
/// # Safety
/// `ctx`は`core`のworkerの`Ctx`で、出すタスクのIDの下にある。`g`は`cells`のC2と`Heap::share`の`# Safety`を満たし、
/// `Ctx::heap_mut`の`# Safety`が`share`から外すどのオブジェクトにも届かず、呼ぶ側はその1つの参照を渡す
/// (docs/spec/lir.mdの「エンジンの約束」)。
pub unsafe fn fork_cell<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    g: Word,
    site: u64,
    submitter: CellRef,
) -> Result<CellRef, RunFault> {
    // SAFETY: この関数の`# Safety`により`ctx`はこのworkerのもので、`fork_worker`は`Ctx`の持つ語に触れない。
    let id = unsafe { ctx.heap_mut() }.fork_worker();
    // SAFETY: この関数の`# Safety`による。`g`はこのworkerの`Ctx`の生きた語で、呼ぶ側がその参照を渡した。
    let g = unsafe { mark(ctx, g, id) }?;
    let cell = rank::registry(core.shared()).new_job(id, submitter);
    idle::publish(
        core,
        Job {
            g,
            id,
            site,
            done: Done::Cell(cell),
        },
    )?;
    Ok(cell)
}

/// 語を出す前に、送り手のスレッドで`w`に受け手`id`への印を付ける。先にほかのスレッドが送った解放を取り込み
/// (docs/spec/object-model.mdの「別のスレッドからの解放」)、次に`share`する。
///
/// # Safety
/// `w`は`ctx`のヒープの語で、`Heap::share`の`# Safety`を満たし、`Ctx::heap_mut`の`# Safety`が`share`から外すどのオブジ
/// ェクトにも届かず、呼ぶ側はその参照を1つ持つ。
unsafe fn mark<M: Mode>(ctx: &mut Ctx<M>, w: Word, id: u32) -> Result<Marked, RunFault> {
    ctx.reclaim_if_due();
    // SAFETY: この関数の`# Safety`による。これは`heap_mut`のものも与える。`w`は、`Ctx`の語が正の数を要するどのオブジェ
    // クトにも届かない。
    unsafe { ctx.heap_mut().share(w, id) }?;
    // SAFETY: `w`はすぐ上で`id`へ`share`され、呼ぶ側の参照は`Marked`に移る (SM-6)。
    Ok(unsafe { Marked::shared(w) })
}
