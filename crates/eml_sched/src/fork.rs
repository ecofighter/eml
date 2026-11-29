//! タスクが出す仕事と、仕事を取るworkerへ語が渡れるようにする印 (docs/spec/runtime.mdの「仕事の一覧」)。

use eml_rt::{Ctx, Mode, Word};

use crate::cells::CellRef;
use crate::core::WorkerCore;
use crate::error::RunFault;
use crate::idle;
use crate::job::{Done, Job, Marked};
use crate::policy::Policy;
use crate::rank;

/// タスク`submitter`が、閉包が`g`で、エンジンが`site`で動かす`compute`の仕事を出す。仕事は新しい論理的なIDを受け、`g`に
/// はそれへの印が付き、仕事のセルがIDと出したタスクを記録し、仕事はこのworkerの開いた一覧に出る。仕事のセルを返す。仕事
/// の終わりは、仕事の項が閉じるときにそこへ届く (docs/spec/runtime.mdの「仕事の一覧」)。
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
