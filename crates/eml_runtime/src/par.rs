//! `par`のforkとjoinのエントリと、昇格前のforkの輪 (docs/spec/native.mdの「`par`」)。生成したコードは、forkから
//! joinまでの間、フレームのスタックの領域を記録として持ち、3つのエントリにそのアドレスを渡す。記録を読み書きするのは
//! このファイルの関数だけである。
#![allow(unsafe_code)]

use std::mem::MaybeUninit;

use eml_heap::{BEAT, Ctx, IDLE, Mode, Stop, Word, layout};
use eml_sched::error::{CodeAt, RunFault, Trace};
use eml_sched::fork;
use eml_sched::job::End;

use crate::enter::{Fatal, Raise};
use crate::limits::{self, Limit};
use crate::trace;
use crate::worker::{self, Bottom, Worker};

/// forkからjoinまでの記録。親の`evv`の参照を1つ持つ。昇格前の間は右の子の閉包`g`の参照も1つ持ち、昇格か
/// `eml_rt_left`がそれを受け取る。左の子がpanicしたなら、そのメッセージの語の参照も1つ持つ。致命的な誤りの道では、
/// 記録はフレームとともに切られ、これらの参照は手放さない (docs/spec/native.mdの「`par`」)。
#[repr(C)]
#[derive(Clone, Copy)]
struct Record {
    /// forkの前の親の`evv`。
    evv: Word,
    /// 右の子の閉包。昇格前の間だけ記録がその参照を持つ。
    g: Word,
    /// 右の子の仕事の通し番号。昇格が書く。
    serial: u64,
    /// 左の子のpanicのメッセージの語。`()`なら、左の子は値を返した。`eml_rt_fork`が`()`を書き、左の子がpanicしたら
    /// `eml_rt_left`が書く。
    left: Word,
    /// 左の子のpanicを最初に上げた関数のコードのアドレス。0なら位置はない。コードのアドレスは0にならない。
    /// `left`がメッセージのときだけ読み書きする。
    left_function: usize,
    /// 右の子の論理的なID。昇格が書く。
    id: u32,
    /// 親の論理的なID。
    parent: u32,
    /// forkの状態。`LATENT`、`PROMOTED`、`CHILD`、`PARENT`のどれかである。速いモードではどのIDも0なので、joinは
    /// IDでなくこれで見分ける。
    state: u32,
    /// 左の子のpanicを最初に上げた地点。`u32::MAX`なら地点はない。`left_function`と同じく読み書きする。
    left_site: u32,
    /// 親の上限の類。
    class: Limit,
}

/// 昇格前のfork。記録は輪の中にある。
const LATENT: u32 = 0;
/// 昇格したfork。右の子は仕事としてdeckに載り、子のIDを持つ。
const PROMOTED: u32 = 1;
/// 昇格した後、`eml_rt_left`が取り戻したfork。右の子はその場で子のIDの下で動く。
const CHILD: u32 = 2;
/// 昇格前のまま左が戻ったfork。右の子はその場で親のIDの下で動く。
const PARENT: u32 = 3;

/// 記録`at`の、左の子のpanicを最初に上げた位置。
///
/// # Safety
/// `at`は生きている記録で、位置の2つの欄は初期化してある。
unsafe fn left_at(at: *const Record) -> Option<CodeAt> {
    // SAFETY: 呼ぶ側の約束
    let (function, site) = unsafe {
        (
            (&raw const (*at).left_function).read(),
            (&raw const (*at).left_site).read(),
        )
    };
    (function != 0).then(|| CodeAt {
        function,
        site: (site != u32::MAX).then_some(site),
    })
}

/// 生成したコードが`par`ごとにフレームに置く記録のバイト数。記録は8バイトにそろえる。
pub const PAR_RECORD_BYTES: usize = std::mem::size_of::<Record>();

const _: () = assert!(std::mem::align_of::<Record>() <= layout::WORD_BYTES);
const _: () = assert!(PAR_RECORD_BYTES == 64);

/// 輪が持てる昇格前のforkの数。輪が満ちたforkは、いちばん古いものを昇格してから入る
/// (docs/spec/native.mdの「`par`」)。
pub(crate) const LATENT_CAP: usize = 4096;

const _: () = assert!(LATENT_CAP.is_power_of_two());

/// 昇格前のforkの記録の輪。workerごとに1つあり、`Worker`を作るときに1回だけ確保して、その後は伸ばさない。forkが最後に
/// 入れ、昇格前のforkの左が最後から取り、昇格が先頭から取る。持つのは`LATENT`の記録のアドレスだけで、どれも
/// このworkerのjoinしていないforkの後ろの並びである。記録のフレームがなくなるのは、`eml_rt_left`が記録を輪から
/// 取った後か、致命的な戻りの後か、forkをjoinせずに戻った項の後だけである。後の2つでは、実行系がすぐに輪を中身に
/// 触れずに空にする。項の始めも空にする。だから輪の記録は、どれも生きているフレームのものである。ただし、これは`run`の項が`eml_enter`を入れ子に
/// しないことに頼る。入れ子の`eml_enter`の致命的な戻りは内側のフレームだけを切り、外側の記録を空にしないためである。
/// 輪を読むエントリの`# Safety`は、この約束を呼ぶ側に負わせる (docs/spec/native.mdの「`par`」)。
/// 添字はどれも`LATENT_CAP - 1`で覆うので、境界の確かめは要らず、forkの道に命令を足さない。
pub(crate) struct Latent {
    /// 窓`[head, head + len)` (添字は覆う) の枠だけが初期化されている。どの枠も、最後の`new`か`reset`の後に`push`が
    /// 書いたものである。枠を0で埋めないのは、runごとに32 KiBを埋める費用を払わないためである。
    slots: Box<[MaybeUninit<*mut Record>; LATENT_CAP]>,
    head: usize,
    len: usize,
}

impl Latent {
    pub(crate) fn new() -> Latent {
        Latent {
            // 32 KiBの配列をスタックに作らないよう、ヒープで作ってから長さの決まった型にする。0で埋めずに確保する
            slots: Box::<[*mut Record]>::new_uninit_slice(LATENT_CAP)
                .try_into()
                .expect("the ring has LATENT_CAP slots"),
            head: 0,
            len: 0,
        }
    }

    /// 輪が持つ昇格前のforkの数。
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// 中身に触れずに輪を空にする。項の始めと致命的な戻りの後だけが呼ぶ (docs/spec/native.mdの「`par`」)。
    pub(crate) fn reset(&mut self) {
        self.head = 0;
        self.len = 0;
    }

    /// 最後に入れる。呼ぶのは`eml_rt_fork`だけで、輪が満ちていれば先にいちばん古いforkを昇格するので、輪は満ちていない。
    /// 添字は覆うので、この前提が崩れても輪の外には書かない。
    fn push(&mut self, record: *mut Record) {
        debug_assert!(self.len < LATENT_CAP, "a par forks into a full latent ring");
        self.slots[(self.head + self.len) & (LATENT_CAP - 1)] = MaybeUninit::new(record);
        self.len += 1;
    }

    /// 最後のものを取る。
    fn pop_back(&mut self) -> Option<*mut Record> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        // SAFETY: 読む枠は窓の中にある。`new`と`reset`は`len`を0にし、`push`は窓を延ばす前にその枠を書くので、
        // 窓の中の枠はどれも最後の`new`か`reset`の後に書かれている。`push`の前提 (満ちていないこと) が破られて窓が
        // 全ての枠を覆っても、書いてから延ばすことは変わらないので、覆った枠はどれも書かれている
        Some(unsafe { self.slots[(self.head + self.len) & (LATENT_CAP - 1)].assume_init() })
    }

    /// 先頭のもの、つまりいちばん古いものを取る。
    fn pop_front(&mut self) -> Option<*mut Record> {
        if self.len == 0 {
            return None;
        }
        // SAFETY: `len > 0`なので、`head`の枠は窓の中にあり、`pop_back`と同じ理由で書かれている
        let record = unsafe { self.slots[self.head & (LATENT_CAP - 1)].assume_init() };
        self.head = (self.head + 1) & (LATENT_CAP - 1);
        self.len -= 1;
        Some(record)
    }
}

/// その場で動いた左の子のバックトレースのスタック。項目は記録のアドレスと、左の子が記録したバックトレースである。
/// 中身は、走っている項の、左がpanicしてまだjoinしていない記録で、入れ子の順に並ぶ。トレースを持たない左の子は
/// 積まない。生成したコードは致命的な道のほかでは同じ記録で`eml_rt_left`、`eml_rt_join`の順に呼び、項は入れ子に
/// ならない (`Latent`の約束) ので、joinするとき自分の項目はいちばん上にある。致命的な戻りと項の始めは、`Latent`と
/// 同じ所で検査モードのときに空にする。積むのは検査モードの記録だけなので、releaseモードではいつも空である
/// (docs/spec/native.mdの「バックトレース」)。
pub(crate) type Traces = Vec<(usize, Box<Trace>)>;

/// joinが受けた右の子の終わり。`End`と同じ形だが、バックトレースは`worker.aborted`に置き、ここには持たない。
/// `Drop`を持たない値にして、panicしないjoinの道に後始末の命令を足さないためである。
#[derive(Debug, PartialEq, Eq)]
enum Right {
    Value(Word),
    Panic { message: Word, at: Option<CodeAt> },
}

impl Right {
    /// 終わりの語。値か、メッセージの語である。
    fn word(&self) -> Word {
        match self {
            Right::Value(word) | Right::Panic { message: word, .. } => *word,
        }
    }
}

/// エントリが受け取った記録のアドレス。
fn record_of(record: *const Word) -> *mut Record {
    record.cast::<Record>().cast_mut()
}

/// 子か仕事が戻った後の境目 (docs/spec/native.mdの「`par`」)。子は空の`evv`で、yieldの途中でなく戻るか、捕まえる
/// ハンドラのない`Panic`の底までの中断で戻る。前者では`None`を返す。後者では中断を終えて`evv`を空にし、理由を取って、
/// メッセージの語と最初に上げた位置を返す。記録したバックトレースは`worker.aborted`に置く。メッセージを持たない失敗では、その文言の文字列を今のID、つまり子が
/// 動いたIDの下で作る。どちらの場合も、後の`switch_task`の前提が成り立つ。ほかの戻り (`exit`の中断、空でない
/// `evv`) は内部の誤りで、子がその場で動いたかによらず、runを終える。手書きのLIRだけがそこへ着く。前提がこれに
/// 頼るので、どのビルドでも確かめる。
///
/// # Safety
/// `ctx`と`worker`はこのworkerのもので、`ctx`は子か仕事の項を呼んだ所の状態で、`heap_mut`の前提を守っている。
/// `worker.bottom`が`Some`なら、それはこの子か仕事の中で置いたもので、メッセージの語は生きている文字列である。
#[inline(always)]
pub(crate) unsafe fn boundary<M: Mode>(
    ctx: &mut Ctx<M>,
    worker: &mut Worker<'_>,
) -> Result<Option<(Word, Option<CodeAt>)>, RunFault> {
    if ctx.yielding() == 0 {
        return if ctx.evv_word() == Word::UNIT {
            Ok(None)
        } else {
            Err(RunFault::Internal(
                "a par child returns with a non-empty evidence vector",
            ))
        };
    }
    // SAFETY: 呼ぶ側の約束
    unsafe { aborted(ctx, worker) }
}

/// `boundary`の、中断で戻った子の道。panicしないforkの道に命令を足さないよう、外に出す (docs/implementation/testing.mdの
/// 「`eml_steps`の検証」のforkの費用)。
///
/// # Safety
/// `boundary`と同じで、`ctx`は中断の途中である。
#[cold]
#[inline(never)]
unsafe fn aborted<M: Mode>(
    ctx: &mut Ctx<M>,
    worker: &mut Worker<'_>,
) -> Result<Option<(Word, Option<CodeAt>)>, RunFault> {
    // 子の中の`exit`は、その場で動いた子でも取られた子でも、runを終える`exit`にしない
    let Some(Bottom::Panic {
        fault,
        message,
        at,
        trace,
    }) = worker
        .bottom
        .take_if(|bottom| matches!(bottom, Bottom::Panic { .. }))
    else {
        return Err(RunFault::Internal(
            "an abort reached the boundary of a par child",
        ));
    };
    // 底までの中断の宛先は不死のダミーで、節と継続は`()`なので、終えた後の`Ctx`はyieldの途中でなく、語を持たない
    // (docs/spec/native.mdの「`par`」)。中断の途中の`evv`には意味がないので、空に戻す
    // SAFETY: 中断の途中で、`Ctx`がevidenceの列を持つ
    unsafe {
        ctx.yield_finish()
            .and_then(|_| ctx.evv_set(Word::UNIT))
            .map_err(RunFault::from)?;
    }
    // panicを捕まえる節に渡す文言と同じものを作る (`eml_rt_failed`)
    let message = message.unwrap_or_else(|| ctx.fresh_string(&fault.to_string()));
    // バックトレースは戻り値に入れず、workerに置く。戻り値に`Drop`を持つ値を入れると、panicしないforkの道の
    // 命令が増えるためである。置いたものは、この境目を受けた腕がすぐ取る (`Worker.aborted`)
    worker.aborted = trace;
    Ok(Some((message, at)))
}

/// 輪のいちばん古いforkを昇格する。どのビルドでも、その親が今のIDであることを確かめる。根に印を付けてから、変えない
/// `fork::fork`で右の子の閉包に印を付けてdeckに置き、子のIDと通し番号を記録に書く。昇格だけが`fork::fork`を呼ぶ
/// (docs/spec/native.mdの「`par`」)。誤りは記録して`Fatal`を返す。forkの道の確かめが記号を探すので、インラインに
/// しない (docs/implementation/testing.mdの「`eml_steps`の検証」)。
///
/// # Safety
/// `ctx`と`worker`はこのworkerのもので、`ctx`は文の境目か、関数の入口か、ループの頭の状態で、`heap_mut`の前提を
/// 守っている。yieldの途中でない。輪の記録はどれも生きている (`Latent`の約束)。
#[inline(never)]
pub(crate) unsafe fn promote<M: Mode>(
    worker: &mut Worker<'_>,
    ctx: &mut Ctx<M>,
) -> Result<(), Fatal> {
    let fail = |worker: &mut Worker<'_>, fault| Err(worker.keep(worker.error_at(fault, None)));
    let Some(at) = worker.latent.pop_front() else {
        return fail(
            worker,
            RunFault::Internal("a promotion finds no latent fork"),
        );
    };
    // SAFETY: 呼ぶ側の約束。輪の記録は生きている
    let record = unsafe { at.read() };
    if record.parent != ctx.heap().worker() {
        return fail(
            worker,
            RunFault::Internal("a promoted fork has another parent"),
        );
    }
    // SAFETY: 呼ぶ側の約束。根の語は`root_set`が置いた生きている語である
    if let Err(fault) = unsafe { worker::mark_roots(&mut worker.marked, ctx) } {
        return fail(worker, fault);
    }
    // SAFETY: `fork::fork`の`# Safety`による。`ctx`はこのworkerの`Ctx`で、上で確かめたとおり親のIDの下にある。`g`は
    // forkが記録に渡した参照で、記録から取り出してここが渡す。forkから今まで`g`から届くグラフは変わらず、`g`は値なので
    // 届くevidenceは退いたものだけである (docs/spec/object-model.mdの「evidence の3つの物体」)。だから`g`は、
    // `Ctx::heap_mut`の`# Safety`が`share`から外す物体に届かない
    let (id, serial) = match unsafe { fork::fork(&mut worker.core, ctx, record.g, 0) } {
        Ok(forked) => forked,
        Err(fault) => return fail(worker, fault),
    };
    // SAFETY: 呼ぶ側の約束。輪の記録は生きている書ける領域である
    unsafe {
        (&raw mut (*at).id).write(id);
        (&raw mut (*at).serial).write(serial);
        (&raw mut (*at).state).write(PROMOTED);
    }
    if M::CHECKED {
        worker.promotions += 1;
    }
    Ok(())
}

/// 輪のすべてを古い順に昇格し、時計を`IDLE`にする (docs/spec/native.mdの「時計」)。
///
/// # Safety
/// `promote`と同じ。
unsafe fn promote_all<M: Mode>(worker: &mut Worker<'_>, ctx: &mut Ctx<M>) -> Result<(), Fatal> {
    while worker.latent.len() > 0 {
        // SAFETY: 呼ぶ側の約束
        unsafe { promote(worker, ctx) }?;
    }
    ctx.set_clock(IDLE);
    Ok(())
}

crate::entries::table! {
    pub(crate) export const PAR;

    /// `par`のfork。親の`evv`を記録に移して`Ctx`の`evv`を`()`にし、上限の類を`Stops`にして、右の子の閉包`g`を持つ
    /// 昇格前の記録を輪の最後に入れる。輪が満ちていれば、先にいちばん古いforkを昇格する。輪が空だったなら時計を`BEAT`に
    /// する。印付けも公開もしない。子は空の`evv`と`Stops`で動く (docs/spec/native.mdの「`par`」、「時計」)。
    ///
    /// # Safety
    /// 生成したコードが、runが入ったコードの中で呼ぶ。`ctx.runtime`は`worker::of`の前提を満たす。`ctx`は文の境目の
    /// 状態で、`heap_mut`の前提を守っている。`g`は右の子の閉包で、呼ぶ側はその参照を1つ渡す。`record`は呼ぶ側の
    /// フレームの、`PAR_RECORD_BYTES`バイトの8にそろった書ける領域で、joinまで生きていて、ほかの誰も読み書きしない。
    /// 呼ぶ側は、致命的な道のほかでは、同じ`record`で`eml_rt_left`と`eml_rt_join`をこの順に呼ぶ。このworkerの輪の
    /// 記録は、どれも生きているフレームのものである (`Latent`の約束。`run`の項は満たす)。
    pub(crate) shim[Task] fn eml_rt_fork(ctx, g: tobj, record: ptr) {
        if ctx.yielding() != 0 {
            let fault = RunFault::Internal("a par forks with an abort or a yield in flight");
            // SAFETY: 呼ぶ側の約束
            return Err(unsafe { worker::record(ctx, fault, None) });
        }
        let parent = ctx.heap().worker();
        // SAFETY: `ctx`はこのworkerの生きている`Ctx`で、呼ぶ側の約束により`heap_mut`の前提を守っている。IDは変えず、
        // 入れる語は即値の`()`である。yieldの途中でないことは上で確かめたので、切り替えた後の文脈で`Ctx`が持つ語は
        // 即値だけで、`held_ok`が成り立つ。戻る語は親の`evv`で、その参照は記録へ移る
        let evv = unsafe { ctx.switch_task(Word::UNIT, parent) };
        // SAFETY: 呼ぶ側の約束
        let (worker, ctx) = unsafe { worker::split(&mut *ctx) };
        let class = worker.limits.class;
        limits::set(worker, ctx, Limit::Stops);
        if worker.latent.len() == LATENT_CAP {
            // SAFETY: 呼ぶ側の約束。輪の記録は、このworkerのjoinしていないforkの生きている記録である (`Latent`)
            unsafe { promote(worker, ctx) }?;
        }
        let at = record_of(record);
        // SAFETY: 呼ぶ側の約束。`record`は書ける領域である。`g`の参照は記録へ移る
        unsafe {
            at.write(Record {
                evv,
                g,
                serial: 0,
                left: Word::UNIT,
                left_function: 0,
                id: 0,
                parent,
                state: LATENT,
                left_site: u32::MAX,
                class,
            })
        };
        // 時計は輪が空から空でなくなったforkで`BEAT`になり、そこからこのworkerの入口だけを数える。だから昇格の集合は
        // プログラムだけで決まる (docs/spec/native.mdの「時計」)
        if worker.latent.len() == 0 {
            ctx.set_clock(BEAT);
        }
        worker.latent.push(at);
        Ok::<(), Fatal>(())
    }

    /// 生成したコードが、`blocking`でない利用者のCの関数を呼ぶ前に、時計が`BEAT`以下なら呼ぶ。輪が空なら時計を`IDLE`に
    /// する。yieldの途中なら何もしない。そうでなければ輪のすべてを古い順に昇格し、時計を`IDLE`にする
    /// (docs/spec/native.mdの「Cの関数の呼び出し」、「時計」)。
    ///
    /// # Safety
    /// `eml_rt_fork`と同じく、生成したコードが文の境目で呼ぶ。`ctx.runtime`は`worker::of`の前提を満たし、`ctx`は
    /// `heap_mut`の前提を守っている。このworkerの輪の記録は、どれも生きているフレームのものである (`Latent`の約束。
    /// `run`の項は満たす)。
    pub(crate) shim[Task] fn eml_rt_flush(ctx) {
        // SAFETY: 呼ぶ側の約束
        let (worker, ctx) = unsafe { worker::split(&mut *ctx) };
        if worker.latent.len() > 0 && ctx.yielding() != 0 {
            return Ok::<(), Fatal>(());
        }
        // SAFETY: 呼ぶ側の約束。輪の記録は、このworkerのjoinしていないforkの生きている記録である (`Latent`)
        unsafe { promote_all(worker, ctx) }
    }

    /// 左の子が戻った後。左の子がpanicしたなら、`boundary`が終えた中断のメッセージと位置を記録に書く。右の子は
    /// どちらでも動く。昇格前のforkなら、輪の最後からそれを取って`PARENT`にし、右の子の閉包を返す。右の子は親のIDの
    /// 下で動く。昇格したforkなら、右の子の仕事がまだ自分のdeckにあれば取り戻して`CHILD`にし、右の子のIDに切り替えて
    /// その閉包を返す。ほかのworkerが取っていれば`()`を返す (docs/spec/native.mdの「`par`」)。
    ///
    /// # Safety
    /// 生成したコードが、`eml_rt_fork`の後で呼ぶ。`ctx.runtime`は`worker::of`の前提を満たす。`record`はその
    /// `eml_rt_fork`が書いた記録で、呼ぶ側はほかに読み書きしていない。底までの中断の理由は、左の子の中で置いたものだけである。
    pub(crate) shim[Task] fn eml_rt_left(ctx, record: ptr) -> tobj {
        let at = record_of(record);
        // workerは最初に1回だけ借り、この関数の終わりまで持つ。誤りの記録も`worker::record`でなくこの借用で行う。
        // `ctx.runtime`を何度も読み直さないので、forkの道の命令が減る
        // SAFETY: 呼ぶ側の約束。workerの借用を使う間は、`ctx`から`of`か`record`で2つ目の借用を作らない
        let (worker, ctx) = unsafe { worker::split(&mut *ctx) };
        // SAFETY: 呼ぶ側の約束。`ctx`は左の子を呼んだ所の状態である
        match unsafe { boundary(ctx, worker) } {
            Ok(None) => {}
            Ok(Some((message, from))) => {
                let (function, site) = from.map_or((0, u32::MAX), |from| {
                    (from.function, from.site.unwrap_or(u32::MAX))
                });
                // SAFETY: 呼ぶ側の約束。`record`は書ける領域である。メッセージの語の参照は記録へ移る
                unsafe {
                    (&raw mut (*at).left).write(message);
                    (&raw mut (*at).left_function).write(function);
                    (&raw mut (*at).left_site).write(site);
                }
                // 記録に空きはないので、バックトレースはjoinまでworkerのスタックで持つ (`Traces`の約束)
                if let Some(trace) = worker.aborted.take() {
                    worker.traces.push((at.addr(), trace));
                }
            }
            Err(fault) => return Err(worker.keep(worker.error_at(fault, None))),
        }
        // 記録は全体を写さず、道ごとに要る欄だけを読む
        // SAFETY: 呼ぶ側の約束。`record`は`eml_rt_fork`が書いた記録である
        let state = unsafe { (&raw const (*at).state).read() };
        if state == LATENT {
            // 左の子の中のforkはどれもjoinしたので、このforkは輪の最後にある。そうでなければ生成したコードの形が崩れて
            // いるので、どのビルドでも確かめる (docs/spec/native.mdの「`par`」)
            if worker.latent.pop_back().is_none_or(|newest| !std::ptr::eq(newest, at)) {
                let fault = RunFault::Internal("a par left is not the newest latent fork");
                return Err(worker.keep(worker.error_at(fault, None)));
            }
            // SAFETY: 呼ぶ側の約束。`record`は書ける領域である。`g`の参照は記録から呼ぶ側へ移る
            let g = unsafe {
                (&raw mut (*at).state).write(PARENT);
                (&raw const (*at).g).read()
            };
            if worker.latent.len() == 0 {
                ctx.set_clock(IDLE);
            }
            return Ok(g);
        }
        if state != PROMOTED {
            let fault = RunFault::Internal("a par left meets a fork in an unknown state");
            return Err(worker.keep(worker.error_at(fault, None)));
        }
        // SAFETY: 呼ぶ側の約束。昇格が書いた欄である
        let (serial, id) = unsafe { ((&raw const (*at).serial).read(), (&raw const (*at).id).read()) };
        let left = match fork::take_own(&mut worker.core, serial) {
            Ok(None) => Ok(Word::UNIT),
            Ok(Some(job)) if job.id == id => {
                // SAFETY: `ctx`はこのworkerの生きている`Ctx`である。左の子の後の`Ctx`は空の`evv`で、yieldの途中でない
                // (`boundary`)。入れる語も即値の`()`なので、子のIDの下の文脈で`held_ok`が成り立つ。戻る語は`()`である
                let _unit = unsafe { ctx.switch_task(Word::UNIT, id) };
                // SAFETY: 呼ぶ側の約束。`record`は書ける領域である
                unsafe { (&raw mut (*at).state).write(CHILD) };
                Ok(job.g.into_word())
            }
            Ok(Some(_)) => Err(RunFault::Internal("a par takes the job of another fork")),
            Err(fault) => Err(fault),
        };
        left.map_err(|fault| worker.keep(worker.error_at(fault, None)))
    }

    /// 右の子が戻った後か、ほかのworkerが取った右の子の終わりを待った後のjoin (docs/spec/native.mdの「`par`」)。
    /// 右の子の終わりを作り、親のID、`evv`、上限の類を戻す。昇格したforkなら、終わりの語を親の局所に移し戻す。どちらの子もpanicして
    /// いなければ、構築子のタグ`tag`の組を作る。panicした子があれば、左の子のものを、なければ右の子のものを、
    /// 最初に上げた位置とともに置き、仮の値`()`を返す。生成したコードはその後でfaultの語を確かめ、親で上げる。
    /// もう一方の子の語は、置く前に手放す。置いた後は、失敗しうることを何もしない。
    ///
    /// # Safety
    /// 生成したコードが、`eml_rt_left`の後で呼ぶ。`ctx.runtime`は`worker::of`の前提を満たす。`record`はその
    /// `eml_rt_fork`が書いた記録である。`l`は左の子の結果で、右の子がその場で動いたなら`r`はその結果、ほかの
    /// workerが取ったなら`()`である。呼ぶ側は両方の参照を1つずつ渡す。子がpanicしたなら、その結果は後始末の仮の値
    /// `()`である。`tag`は、走査する語を2つ持つ構築子のタグである。底までの中断の理由は、その場で動いた右の子の中で
    /// 置いたものだけである。
    pub(crate) shim[Task] fn eml_rt_join(ctx, l: tobj, r: tobj, tag: int, record: ptr) -> obj {
        let at = record_of(record);
        // `eml_rt_left`と同じく、workerは最初に1回だけ借り、誤りもこの借用で記録する
        // SAFETY: 呼ぶ側の約束。workerの借用を使う間は、`ctx`から`of`か`record`で2つ目の借用を作らない
        let (worker, ctx) = unsafe { worker::split(&mut *ctx) };
        // SAFETY: 呼ぶ側の約束。`ctx`は右の子を呼んだ所か、`eml_rt_left`の後の状態である
        let carried = match unsafe { boundary(ctx, worker) } {
            Ok(carried) => carried,
            Err(fault) => return Err(worker.keep(worker.error_at(fault, None))),
        };
        let fail = |worker: &mut Worker<'_>, fault| worker.keep(worker.error_at(fault, None));
        // 記録は全体を写さず、要る欄だけを読む
        // SAFETY: 呼ぶ側の約束。`record`は`eml_rt_fork`が書き、`eml_rt_left`と昇格が更新した記録である
        let state = unsafe { (&raw const (*at).state).read() };
        // 右の子の終わりは、その場で動いた子でも取られた子でも同じ形にする。だから下の移し戻しと手放しは、子が
        // どこで動いたかによらず同じ物体に触れる (docs/spec/native.mdの「`par`」)
        let right = match (state, carried) {
            (CHILD | PARENT, None) => Right::Value(r),
            // バックトレースは`boundary`が置いた`worker.aborted`に残し、`carry`の所で取る
            (CHILD | PARENT, Some((message, at))) => Right::Panic { message, at },
            (PROMOTED, None) if r == Word::UNIT => {
                // 右の子はほかのworkerが取った。`eml_rt_left`はIDを切り替えていない。待つ間、輪の昇格前のforkは
                // ほかのworkerから見えないまま止まる。生成したコードの形では、そういうforkは残っていないので、
                // どのビルドでも確かめる (docs/spec/native.mdの「`par`」)
                if worker.latent.len() != 0 {
                    return Err(fail(worker, RunFault::Internal("a join waits with a latent fork")));
                }
                // SAFETY: 呼ぶ側の約束。昇格が書いた欄である
                let serial = unsafe { (&raw const (*at).serial).read() };
                match wait_right(worker, serial) {
                    Ok(right) => right,
                    // 記録の`evv`と左の子のメッセージは、フレームとともに切られ、手放さない
                    Err(stop) => return Err(fail(worker, RunFault::Stopped(stop))),
                }
            }
            (PROMOTED, None) => {
                return Err(fail(
                    worker,
                    RunFault::Internal("a par joins a taken child with a value"),
                ));
            }
            (PROMOTED, Some(_)) => {
                // 取られた子はこのworkerで動かないので、この中断はどの子の底にも着いていない。手書きのLIRだけがここへ
                // 着く。メッセージは致命的な誤りの道でフレームとともに捨てる (docs/spec/native.mdの「`par`」)
                return Err(fail(
                    worker,
                    RunFault::Internal("an abort reached the boundary of a par child"),
                ));
            }
            _ => {
                return Err(fail(
                    worker,
                    RunFault::Internal("a par joins a fork in an unknown state"),
                ));
            }
        };
        // SAFETY: 呼ぶ側の約束。`eml_rt_fork`が書いた欄である
        let (evv, parent, class) = unsafe {
            (
                (&raw const (*at).evv).read(),
                (&raw const (*at).parent).read(),
                (&raw const (*at).class).read(),
            )
        };
        // SAFETY: `ctx`はこのworkerの生きている`Ctx`で、子の`evv`は`()`、yieldの途中でない (`boundary`)。入れるのは
        // forkの前に親のIDの下で`Ctx`が持っていた`evv`で、記録がその参照を1つ持つ。値から届くのは退いたevidenceだけ
        // なので、昇格の`share`も子もそれに触れていない (docs/spec/object-model.mdの「evidence の3つの物体」)。だから
        // 親のIDの下の文脈で`held_ok`は前と同じく成り立つ。参照は`Ctx`へ移り、戻る子の`evv`は`()`である
        let _unit = unsafe { ctx.switch_task(evv, parent) };
        limits::set(worker, ctx, class);
        // 昇格前のまま左が戻ったforkの右の子は親のIDの下で動いたので、その結果もメッセージもすでに親の局所の値で
        // ある。昇格したforkの終わりは、子のIDから移し戻す (docs/spec/native.mdの「`par`」)
        let word = if state == PARENT {
            right.word()
        } else {
            // SAFETY: 呼ぶ側の約束。昇格が書いた欄である
            let id = unsafe { (&raw const (*at).id).read() };
            // SAFETY: `fork::join`の`# Safety`による。`ctx`は親のIDの下にある。`id`は昇格がこのjoinに受けた
            // IDで、まだ退いていない。終わりの語は、その場で動いた子が`id`の下で返した結果かメッセージか、
            // `wait_join`の語で、呼ぶ側の約束と`boundary`によりここがその参照を1つ持つ。その場で動いた子はこのスレッドで
            // 動き、取られた子の終わりは`wait_join`が親の欄のlockの下で受けた
            match unsafe { fork::join(ctx, right.word(), id) } {
                Ok(word) => word,
                Err(fault) => return Err(fail(worker, fault)),
            }
        };
        // SAFETY: 呼ぶ側の約束。`eml_rt_fork`か`eml_rt_left`が書いた欄である
        let left = unsafe { (&raw const (*at).left).read() };
        // 左の子のpanicが勝つ (docs/spec/native.mdの「`par`」)
        if left != Word::UNIT {
            // panicした子の結果は後始末の仮の値である。子はどちらも`eml$apply$1`を通り、その結果は`tobj`の語1つなので、
            // 仮の値はいつも`()`である (docs/spec/native.mdの「巻き戻しの地点」)
            debug_assert_eq!(l, Word::UNIT, "a panicked left child returns a placeholder");
            // SAFETY: 呼ぶ側の約束。左の子がpanicしたので、位置の2つの欄は`eml_rt_left`が書いた
            let from = unsafe { left_at(at) };
            // SAFETY: 呼ぶ側の約束。終わりの語は親の局所の値で、メッセージは記録が持つ左の子の文字列である
            return unsafe { carry(ctx, word, left, from, at.addr()) };
        }
        if let Right::Panic { at, .. } = right {
            // SAFETY: 呼ぶ側の約束。`l`は親のIDの下で動いた左の子の結果で、`word`は親の局所に移し戻したメッセージである
            return unsafe { carry(ctx, l, word, at, 0) };
        }
        let first = layout::data_first(2, false);
        let built = {
            // SAFETY: `Ctx`の持つ語には触れず、新しい物体を作って書くだけである
            let heap = unsafe { ctx.heap_mut() };
            let pair = heap.alloc_data(tag as u16, 2, 0, false);
            // SAFETY: 組は今作った局所の物体で、走査する語を2つ持つ。`l`は親のIDの下で動いた左の子の結果で、`word`は
            // 親の局所に移し戻した値である。どちらの参照も組へ移る
            unsafe {
                heap.set_field(pair, first, l)
                    .and_then(|()| heap.set_field(pair, first + 1, word))
            }
            .map(|()| pair)
        };
        built.map_err(|error| error.park(ctx))
    }
}

/// ほかのworkerが取った右の子の終わりを待ち、joinの`Right`にする。バックトレースは、その場で動いた子と同じく
/// `worker.aborted`に移す。`Drop`を持つ`End`をjoinのフレームに置かないよう、外に出す。
#[cold]
#[inline(never)]
fn wait_right(worker: &mut Worker<'_>, serial: u64) -> Result<Right, Stop> {
    let right = match fork::wait_join(&mut worker.core, serial)?.into_end() {
        End::Value(word) => Right::Value(word),
        End::Panic { message, at, trace } => {
            worker.aborted = trace;
            Right::Panic { message, at }
        }
    };
    Ok(right)
}

/// 子がpanicした`par`のjoinの終わり。もう一方の子の語`other`を、何かを置く前に手放す。手放しがヒープの誤りなら、
/// 何も置いていないので、その誤りを致命的な道へ渡せる。そのうえでメッセージを最初に上げた位置とバックトレースとともに
/// 置く。`left`が記録のアドレスなら、panicしたのは左の子で、そのバックトレースはworkerのスタックから取る。右の子も
/// panicしていれば、そのバックトレースは捨てる。0なら右の子のもので、`worker.aborted`から取る。記録のアドレスは0に
/// ならない (docs/spec/native.mdの「`par`」、「バックトレース」)。panicしないforkの道に命令を足さないよう、外に出す。
///
/// # Safety
/// `eml_rt_join`の呼ぶ側の約束が成り立ち、`ctx`は親のIDの下にある。`other`と`message`は親の局所の値で、ここがその
/// 参照を1つずつ持つ。`message`は生きている文字列である。joinに入ってから何も置いていない。呼ぶ側は、`ctx.runtime`
/// から作ったworkerの借用をこの呼び出しの後に使わない。
#[cold]
#[inline(never)]
unsafe fn carry<M: Mode>(
    ctx: &mut Ctx<M>,
    other: Word,
    message: Word,
    at: Option<CodeAt>,
    left: usize,
) -> Result<Word, Fatal> {
    // SAFETY: 呼ぶ側の約束
    unsafe { ctx.heap_mut().decref(other) }.map_err(|error| error.park(ctx))?;
    let trace = {
        // SAFETY: 呼ぶ側の約束。この借用はこのブロックで終わる
        let worker = unsafe { worker::of(ctx) };
        if left == 0 {
            worker.aborted.take()
        } else {
            worker.aborted = None;
            trace::take_own(&mut worker.traces, left)
        }
    };
    // SAFETY: 呼ぶ側の約束。メッセージの参照はworkerの構造体へ移る
    unsafe { worker::park_carried(ctx, message, at, trace) };
    Ok(Word::UNIT)
}

/// 右の子がその場で動く`par`の手順を、生成したコードの代わりにテストがエントリを直接呼んで、本物の`NativeExec`の上で
/// 行う。forkの後と左の子の後と2つのjoinの間に、ループの`with`が核と`Ctx`に触れ、右の子の中ではもう1つの`par`を
/// 入れ子にする。記録はテストのフレームの語である。エントリは`eml_enter`が渡すのと同じ`Ctx`の場所と、`ctx.runtime`
/// から届くworkerだけを通るので、Miriがどちらの借用のモデルでも、記録とworkerと`Ctx`の読み書きを見る
/// (docs/spec/native.mdの「`par`」)。
#[cfg(test)]
mod tests {
    use eml_heap::Word;
    use eml_sched::cells::CellRef;
    use eml_sched::exec::Exec;

    use super::{
        LATENT_CAP, Latent, PAR_RECORD_BYTES, Record, eml_rt_flush, eml_rt_fork, eml_rt_join,
        eml_rt_left, left_at, record_of,
    };
    use crate::exec::NativeExec;
    use crate::exec::tests::{mortal_objects, on_native_exec};

    /// 輪は0で埋めずに確保するので、読むのは`push`が書いた窓の中の枠だけでなければならない。Miriがこれを見る。
    /// 窓が配列の端を越えて覆うときも、`reset`の後も、入れた順と逆順で同じ記録が戻る。
    #[test]
    fn the_latent_ring_reads_only_what_it_wrote() {
        let at = |i: usize| std::ptr::without_provenance_mut::<Record>(8 * (i + 1));
        let mut ring = Latent::new();
        assert_eq!(
            (ring.len(), ring.pop_back(), ring.pop_front()),
            (0, None, None)
        );
        ring.push(at(0));
        ring.push(at(1));
        assert_eq!(ring.pop_back(), Some(at(1)));
        assert_eq!(ring.pop_front(), Some(at(0)));
        assert_eq!(ring.pop_front(), None);
        // headは2なので、満ちるまで入れると窓は配列の端を越えて覆う
        for i in 0..LATENT_CAP {
            ring.push(at(i));
        }
        assert_eq!(ring.len(), LATENT_CAP);
        for i in 0..3 {
            assert_eq!(ring.pop_front(), Some(at(i)));
        }
        ring.push(at(LATENT_CAP));
        assert_eq!(ring.pop_back(), Some(at(LATENT_CAP)));
        assert_eq!(ring.pop_back(), Some(at(LATENT_CAP - 1)));
        ring.reset();
        assert_eq!(
            (ring.len(), ring.pop_back(), ring.pop_front()),
            (0, None, None)
        );
        ring.push(at(7));
        assert_eq!(ring.pop_front(), Some(at(7)));
        assert_eq!(ring.len(), 0);
    }

    /// 入れ子の`par`は、どちらも昇格前のまま左が戻るので、どちらの右の子も親のIDの下で動く
    /// (docs/spec/native.mdの「`par`」)。
    #[test]
    fn a_nested_par_runs_in_place() {
        on_native_exec(
            |this, c| {
                let mut outer = [0u64; PAR_RECORD_BYTES / 8];
                let mut inner = [0u64; PAR_RECORD_BYTES / 8];
                let (outer, inner): (*const Word, *const Word) =
                    ((&raw mut outer).cast(), (&raw mut inner).cast());
                // SAFETY: `this`と`c`はrunのcallbackが受け取ったポインタとその`Ctx`の場所で、呼び出しをまたいでそれらから
                // 導いた参照を持たない。テストは生成したコードの代わりをして、エントリの`# Safety`を満たす。閉包は欄を
                // 持たない物体で、記録はjoinまでほかの誰も触れない8にそろった語である
                unsafe {
                    let parent = (*c).heap().worker();
                    let g = (*c).heap_mut().alloc_data(0, 0, 0, false);
                    eml_rt_fork(c, g, outer);
                    NativeExec::with(this, |core, ctx| {
                        ctx.reclaim_if_due();
                        core.set_root(CellRef::decode(1));
                    });
                    let taken = eml_rt_left(c, outer);
                    assert_eq!(taken, g);
                    let child = NativeExec::with(this, |_, ctx| ctx.heap().worker());
                    assert_eq!(child, parent);
                    (*c).heap_mut().decref(taken).unwrap();
                    let h = (*c).heap_mut().alloc_data(0, 0, 0, false);
                    eml_rt_fork(c, h, inner);
                    let taken = eml_rt_left(c, inner);
                    assert_eq!(taken, h);
                    (*c).heap_mut().decref(taken).unwrap();
                    let right = (*c).heap_mut().alloc_data(6, 0, 0, false);
                    let nested = eml_rt_join(c, Word::imm(7), right, 3, inner);
                    NativeExec::with(this, |_, ctx| assert_eq!(ctx.heap().worker(), child));
                    let pair = eml_rt_join(c, Word::imm(1), nested, 3, outer);
                    NativeExec::with(this, |_, ctx| {
                        assert_eq!(ctx.heap().worker(), parent);
                        ctx.heap_mut().decref(pair).unwrap();
                    });
                }
            },
            |_| {},
        );
    }

    /// 上と同じ入れ子の`par`で、forkのたびに`eml_rt_flush`が昇格させると、どちらの右の子も新しい子のIDの下で
    /// その場で動き、joinが`fork::join`で親のIDに戻す。記録のポインタは1回だけ取り、どのエントリにも同じものを渡す。
    /// 昇格は輪が持つそのポインタを通して記録を読み書きするので、Miriがそのポインタが生きていることを見る
    /// (docs/spec/native.mdの「`par`」)。
    #[test]
    fn a_nested_promoted_par_runs_its_children_under_new_ids() {
        on_native_exec(
            |this, c| {
                let mut outer = [0u64; PAR_RECORD_BYTES / 8];
                let mut inner = [0u64; PAR_RECORD_BYTES / 8];
                let (outer, inner): (*const Word, *const Word) =
                    ((&raw mut outer).cast(), (&raw mut inner).cast());
                // SAFETY: `this`と`c`はrunのcallbackが受け取ったポインタとその`Ctx`の場所で、呼び出しをまたいでそれらから
                // 導いた参照を持たない。テストは生成したコードの代わりをして、エントリの`# Safety`を満たす。閉包は欄を
                // 持たない物体で、記録はjoinまでほかの誰も触れない8にそろった語である
                unsafe {
                    let parent = (*c).heap().worker();
                    let g = (*c).heap_mut().alloc_data(0, 0, 0, false);
                    eml_rt_fork(c, g, outer);
                    eml_rt_flush(c);
                    NativeExec::with(this, |core, ctx| {
                        ctx.reclaim_if_due();
                        core.set_root(CellRef::decode(1));
                    });
                    let taken = eml_rt_left(c, outer);
                    assert_eq!(taken, g);
                    let child = NativeExec::with(this, |_, ctx| ctx.heap().worker());
                    assert_ne!(child, parent);
                    (*c).heap_mut().decref(taken).unwrap();
                    let h = (*c).heap_mut().alloc_data(0, 0, 0, false);
                    eml_rt_fork(c, h, inner);
                    eml_rt_flush(c);
                    let taken = eml_rt_left(c, inner);
                    assert_eq!(taken, h);
                    (*c).heap_mut().decref(taken).unwrap();
                    let right = (*c).heap_mut().alloc_data(6, 0, 0, false);
                    let nested = eml_rt_join(c, Word::imm(7), right, 3, inner);
                    NativeExec::with(this, |_, ctx| assert_eq!(ctx.heap().worker(), child));
                    let pair = eml_rt_join(c, Word::imm(1), nested, 3, outer);
                    NativeExec::with(this, |_, ctx| {
                        assert_eq!(ctx.heap().worker(), parent);
                        ctx.heap_mut().decref(pair).unwrap();
                    });
                }
            },
            |_| {},
        );
    }

    /// 子の底までの中断は、その子を呼んだ所のエントリが終え、`switch_task`の前提を戻す。1つ目の`par`では左の子が
    /// panicし、`eml_rt_left`が中断を終えてメッセージと位置を記録に書き、右の子はその場で動く。joinは右の子の値を手放し、
    /// 親のIDと`evv`を戻して、左の子のpanicを最初に上げた位置で置く。2つ目の`par`では、昇格前のまま左が戻ったので、
    /// 右の子が親のIDの下でpanicする。joinが中断を終え、メッセージをそのまま親の局所の値として使い、左の子の値を
    /// 手放して置く。どちらの後にも、テストが取り出す
    /// メッセージのほかに物体は残らない (docs/spec/native.mdの「`par`」)。
    #[test]
    fn the_boundary_finishes_the_abort_and_restores_the_parent() {
        use eml_heap::{Checked, Ctx, Fault};
        use eml_sched::error::CodeAt;

        use crate::image::{CAUSE_PANICS, RAISE_BOTTOM, at_word};
        use crate::services::eml_rt_failed;
        use crate::worker::{Parked, Worker, park_panic};

        /// 文言`text`のpanicを、関数`0x40`の地点`site`で、捕まえるハンドラなしに上げる。
        ///
        /// # Safety
        /// `c`は`on_native_exec`の`Ctx`で、借用はこの関数の中で終わる。yieldも中断も進んでいない。
        unsafe fn raise(c: *mut Ctx<Checked>, text: &str, site: u32) -> Word {
            // SAFETY: 呼ぶ側の約束。サービスは`Ok`で戻るので`eml_enter`の外でよい
            unsafe {
                let message = (*c).fresh_string(text);
                park_panic(&mut *c, message);
                let mut out = [Word::UNIT; 4];
                let class = eml_rt_failed::<Checked>(
                    c,
                    0x40,
                    at_word(site, CAUSE_PANICS),
                    out.as_mut_ptr(),
                );
                assert_eq!(class, RAISE_BOTTOM);
                assert_ne!((*c).yielding(), 0);
                message
            }
        }

        /// joinが置いたpanicを取り出して、その文字列の参照を手放す。
        ///
        /// # Safety
        /// `raise`と同じ。
        unsafe fn take_parked(c: *mut Ctx<Checked>) -> (Option<Fault>, Option<Parked>) {
            // SAFETY: 呼ぶ側の約束。workerの構造体の借用はこの文で終わる
            unsafe {
                let fault = (*c).take_fault();
                let parked = (*(*c).runtime().cast::<Worker<'_>>()).panic.take();
                if let Some(parked) = &parked {
                    (*c).heap_mut().decref(parked.message).unwrap();
                }
                (fault, parked)
            }
        }

        on_native_exec(
            |this, c| {
                let mut slot = [0u64; PAR_RECORD_BYTES / 8];
                let record: *const Word = (&raw mut slot).cast();
                let at = |site| {
                    Some(CodeAt {
                        function: 0x40,
                        site: Some(site),
                    })
                };
                // SAFETY: `a_nested_par_runs_in_place`と同じ。上げるのはエントリの外で、`raise`の約束を守る
                unsafe {
                    let parent = (*c).heap().worker();
                    let evv = (*c).evv_word();
                    let g = (*c).heap_mut().alloc_data(0, 0, 0, false);
                    eml_rt_fork(c, g, record);
                    let left = raise(c, "left", 2);
                    NativeExec::with(this, |_, ctx| ctx.reclaim_if_due());
                    let taken = eml_rt_left(c, record);
                    assert_eq!(taken, g);
                    assert_eq!((*c).yielding(), 0);
                    let written = record_of(record).read();
                    assert_eq!((written.left, left_at(record_of(record))), (left, at(2)));
                    (*c).heap_mut().decref(taken).unwrap();
                    let right = (*c).heap_mut().alloc_data(6, 0, 0, false);
                    assert_eq!(eml_rt_join(c, Word::UNIT, right, 3, record), Word::UNIT);
                    NativeExec::with(this, |_, ctx| {
                        assert_eq!((ctx.heap().worker(), ctx.evv_word()), (parent, evv));
                    });
                    let parked = take_parked(c);
                    assert_eq!(
                        parked,
                        (
                            Some(Fault::Engine),
                            Some(Parked {
                                message: left,
                                at: at(2),
                                trace: None
                            })
                        )
                    );
                    assert_eq!(mortal_objects(&mut *c), 0);

                    let g = (*c).heap_mut().alloc_data(0, 0, 0, false);
                    eml_rt_fork(c, g, record);
                    let l = (*c).heap_mut().alloc_data(6, 0, 0, false);
                    let taken = eml_rt_left(c, record);
                    assert_eq!(taken, g);
                    (*c).heap_mut().decref(taken).unwrap();
                    let child = (*c).heap().worker();
                    assert_eq!(child, parent);
                    raise(c, "right", 5);
                    assert_eq!(eml_rt_join(c, l, Word::UNIT, 3, record), Word::UNIT);
                    assert_eq!(((*c).heap().worker(), (*c).yielding()), (parent, 0));
                    let (fault, parked) = take_parked(c);
                    assert_eq!(fault, Some(Fault::Engine));
                    assert_eq!(parked.map(|parked| parked.at), Some(at(5)));
                    assert_eq!(mortal_objects(&mut *c), 0);
                }
            },
            |worker| assert_eq!(worker.bottom, None),
        );
    }
}

/// 3つのエントリを、代役の`Door`のrunで呼ぶテスト。代役は生成したコードの代わりにエントリを呼び、閉包を呼ぶ代わりに
/// 閉包を手放して値を作る。記録は代役のフレームの語である。右の子をほかのworkerに取らせるテストは、Cの関数を呼ぶ前の
/// 生成したコードと同じく、forkの後に`eml_rt_flush`を呼んでforkを昇格させる (docs/spec/native.mdの「時計」)。
/// `eml_enter`を通るので、Miriでは流さない (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
#[cfg(all(test, not(miri)))]
mod stands {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use eml_heap::{Checked, Control, Ctx, Fault, Stop, Word};
    use eml_sched::config::{Finished, Sched};
    use eml_sched::error::{CodeAt, RunFault, RuntimeError};
    use eml_sched::run::Phase;

    use super::{
        LATENT_CAP, PAR_RECORD_BYTES, PROMOTED, eml_rt_flush, eml_rt_fork, eml_rt_join,
        eml_rt_left, record_of,
    };
    use crate::exec::tasks::{
        Opens, Room, Stand, Stands, config, deposit, one_task, run_configured, run_stands,
    };
    use crate::image::{CAUSE_PANICS, Door, RAISE_BOTTOM, at_word};
    use crate::limits::Limit;
    use crate::rows::task::async_::{AsyncForkJob, AsyncPark, AsyncTakeJob};
    use crate::services::eml_rt_failed;
    use crate::worker::{NATIVE_CODE, Worker};
    use eml_sched::cells::WOKE;

    /// 記録の語の数。
    const WORDS: usize = PAR_RECORD_BYTES / 8;

    /// 組の構築子のタグ。
    const TAG: i64 = 3;

    /// 右の子が作る物体のタグ。
    const RIGHT: u16 = 5;

    /// 組`pair`のタグと、左の語と、右の物体のタグを読んで、組を手放す。
    ///
    /// # Safety
    /// 代役の中で、エントリを呼んでいない間に呼ぶ。`pair`は`eml_rt_join`が返した組で、呼ぶ側がその参照を持つ。
    unsafe fn read_pair(ctx: *mut Ctx<Checked>, pair: Word) -> (u16, Word, u16) {
        // SAFETY: 呼ぶ側の約束。借用はこの関数で終わる
        unsafe {
            let heap = (*ctx).heap_mut();
            let tag = heap.meta(pair).unwrap().tag();
            let [left, right] = [0, 1].map(|i| heap.scanned(pair, i).unwrap());
            let right_tag = heap.meta(right).unwrap().tag();
            heap.decref(pair).unwrap();
            (tag, left, right_tag)
        }
    }

    /// 動いている項の上限の類。
    ///
    /// # Safety
    /// 代役の中で、エントリを呼んでいない間に呼ぶ。`ctx`はその項の`Ctx`で、ほかに生きているworkerの借用はない。
    unsafe fn class(ctx: *mut Ctx<Checked>) -> Limit {
        // SAFETY: 呼ぶ側の約束
        unsafe { (*(*ctx).runtime().cast::<Worker<'_>>()).limits.class }
    }

    /// `main`の代役`main`と、仕事の代役`job`で、`workers`個のworkerのrunを流す。`main`がエントリである。
    ///
    /// # Safety
    /// 代役は`run`の約束のK-1からK-4を守る。
    unsafe fn run(main: Door, job: Option<Door>, workers: usize) -> Result<Finished, RuntimeError> {
        // SAFETY: 呼ぶ側の約束
        unsafe {
            run_configured(
                main,
                [None, None, None, job],
                None,
                config(workers),
                Room::default(),
            )
        }
    }

    /// 動くと失敗する代役。
    fn never<'a>(what: &'static str) -> Stand<'a> {
        Stand::new(move |_, _, _| panic!("{what}"))
    }

    /// 昇格前のまま左が戻ったforkの右の子は、`eml_rt_left`が輪から取り、その場で親のIDの下で動く。joinは親のIDの
    /// ままで、子の結果を移し戻さずに組を作る。censusが残りを確かめる。
    #[test]
    fn a_child_run_in_place() {
        let seen = Mutex::new(None);
        let main = Stand::raw(|ctx, _| {
            let mut slot = [0u64; WORDS];
            let record: *const Word = (&raw mut slot).cast();
            // SAFETY: 代役は生成したコードの順にエントリを呼ぶ。`g`と`r`は今作った物体で、参照をエントリへ渡す。記録は
            // このフレームの語である。ヒープの借用はエントリの呼び出しの外で終わる
            let found = unsafe {
                let parent = (*ctx).heap().worker();
                let g = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
                eml_rt_fork(ctx, g, record);
                let g2 = eml_rt_left(ctx, record);
                let child = (*ctx).heap().worker();
                (*ctx).heap_mut().decref(g2).unwrap();
                let r = (*ctx).heap_mut().alloc_data(RIGHT, 0, 0, false);
                let pair = eml_rt_join(ctx, Word::imm(1), r, TAG, record);
                let back = (*ctx).heap().worker();
                (
                    g2 == g,
                    child == parent,
                    back == parent,
                    read_pair(ctx, pair),
                )
            };
            *seen.lock().unwrap() = Some(found);
        });
        let job = never("a job runs at one worker");
        // SAFETY: 代役は今作った物体だけをエントリに渡す
        let ran = unsafe { run(main.door(), Some(job.door()), 1) };
        assert!(ran.is_ok(), "{ran:?}");
        assert_eq!(
            *seen.lock().unwrap(),
            Some((true, true, true, (TAG as u16, Word::imm(1), RIGHT)))
        );
    }

    /// 2つのworkerで、左の子は右の子が開く門を待つ。右の子はworker 1が仕事として取り、`job`の`Door`で動いて終わりを
    /// 置く。`eml_rt_left`は`()`を返し、joinはその終わりを待って組を作る。
    #[test]
    fn a_taken_child() {
        let taken = crate::exec::tasks::Latch::default();
        let seen = Mutex::new(None);
        let main = Stand::raw(|ctx, _| {
            let mut slot = [0u64; WORDS];
            let record: *const Word = (&raw mut slot).cast();
            // SAFETY: `a_child_run_in_place`と同じ
            let found = unsafe {
                let parent = (*ctx).heap().worker();
                let g = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
                eml_rt_fork(ctx, g, record);
                eml_rt_flush(ctx);
                taken.wait();
                let g2 = eml_rt_left(ctx, record);
                let pair = eml_rt_join(ctx, Word::imm(1), g2, TAG, record);
                let back = (*ctx).heap().worker();
                (g2 == Word::UNIT, back == parent, read_pair(ctx, pair))
            };
            *seen.lock().unwrap() = Some(found);
        });
        let job = Stand::new(|ctx, _, argv| {
            let _opens = Opens(vec![&taken]);
            // SAFETY: `job`の`Door`の`argv[0]`は仕事の閉包で、項がその参照を1つ持つ。結果をそこに書き、その参照を渡す
            unsafe {
                let g = argv.read();
                ctx.heap_mut().decref(g).unwrap();
                argv.write(ctx.heap_mut().alloc_data(RIGHT, 0, 0, false));
            }
        });
        // SAFETY: 代役は今作った物体だけをエントリとrunに渡す
        let ran = unsafe { run(main.door(), Some(job.door()), 2) };
        assert!(ran.is_ok(), "{ran:?}");
        assert_eq!(
            *seen.lock().unwrap(),
            Some((true, true, (TAG as u16, Word::imm(1), RIGHT)))
        );
    }

    /// 関数`0x40`の地点`site`で、捕まえるハンドラのない文言`text`のpanicを上げ、底までの中断を始める。
    ///
    /// # Safety
    /// 代役の中で、エントリを呼んでいない間に呼ぶ。yieldも中断も進んでいない。
    unsafe fn raise(ctx: *mut Ctx<Checked>, text: &str, site: u32) {
        // SAFETY: 呼ぶ側の約束。`Ctx`の借用は文ごとに終わる
        unsafe {
            let message = (*ctx).fresh_string(text);
            crate::worker::park_panic(&mut *ctx, message);
            let mut out = [Word::UNIT; 4];
            let class =
                eml_rt_failed::<Checked>(ctx, 0x40, at_word(site, CAUSE_PANICS), out.as_mut_ptr());
            assert_eq!(class, RAISE_BOTTOM);
        }
    }

    /// joinが置いたpanicを取り出し、faultと、メッセージの文言と位置を返す。メッセージの参照は手放す。
    ///
    /// # Safety
    /// `raise`と同じ。
    unsafe fn parked(ctx: *mut Ctx<Checked>) -> (Option<Fault>, Option<(String, Option<CodeAt>)>) {
        // SAFETY: 呼ぶ側の約束。workerの構造体と`Ctx`の借用は文ごとに終わる
        unsafe {
            let fault = (*ctx).take_fault();
            let parked = (*(*ctx).runtime().cast::<Worker<'_>>()).panic.take();
            let parked = parked.map(|parked| {
                let text = (*(*ctx).heap().string(parked.message).unwrap()).to_owned();
                (*ctx).heap_mut().decref(parked.message).unwrap();
                (text, parked.at)
            });
            (fault, parked)
        }
    }

    /// 1つのworkerで左の子がpanicすると、`eml_rt_left`が中断を終え、右の子はその場で親のIDの下で動く。joinは右の子の値を手放し、
    /// 左の子のpanicを、最初に上げた位置で置いて`()`を返す。censusが残りを確かめる。
    #[test]
    fn a_left_panic_in_place() {
        let seen = Mutex::new(None);
        let main = Stand::raw(|ctx, _| {
            let mut slot = [0u64; WORDS];
            let record: *const Word = (&raw mut slot).cast();
            // SAFETY: 代役は生成したコードの順にエントリを呼び、左の子の代わりにpanicを上げる。`g`と`r`は今作った物体で、
            // 参照をエントリへ渡す。記録はこのフレームの語である。ヒープの借用はエントリの呼び出しの外で終わる
            let found = unsafe {
                let parent = (*ctx).heap().worker();
                let g = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
                eml_rt_fork(ctx, g, record);
                raise(ctx, "left", 2);
                let g2 = eml_rt_left(ctx, record);
                let child = (*ctx).heap().worker();
                (*ctx).heap_mut().decref(g2).unwrap();
                let r = (*ctx).heap_mut().alloc_data(RIGHT, 0, 0, false);
                let joined = eml_rt_join(ctx, Word::UNIT, r, TAG, record);
                (
                    g2 == g && child == parent,
                    joined,
                    (*ctx).heap().worker() == parent,
                    parked(ctx),
                )
            };
            *seen.lock().unwrap() = Some(found);
        });
        let job = never("a job runs at one worker");
        // SAFETY: 代役は今作った物体だけをエントリに渡す
        let ran = unsafe { run(main.door(), Some(job.door()), 1) };
        assert!(ran.is_ok(), "{ran:?}");
        let at = Some(CodeAt {
            function: 0x40,
            site: Some(2),
        });
        assert_eq!(
            *seen.lock().unwrap(),
            Some((
                true,
                Word::UNIT,
                true,
                (Some(Fault::Engine), Some(("left".to_string(), at)))
            ))
        );
    }

    /// 2つのworkerで、worker 1が取った右の子がpanicすると、仕事の項の底が中断を終えて、panicを終わりにする。joinは
    /// それを待って親の局所に移し戻し、左の子の値を手放して、右の子のpanicを最初に上げた位置で置く。censusが残りを
    /// 確かめる。
    #[test]
    fn a_taken_childs_panic() {
        let taken = crate::exec::tasks::Latch::default();
        let seen = Mutex::new(None);
        let main = Stand::raw(|ctx, _| {
            let mut slot = [0u64; WORDS];
            let record: *const Word = (&raw mut slot).cast();
            // SAFETY: `a_left_panic_in_place`と同じ
            let found = unsafe {
                let g = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
                eml_rt_fork(ctx, g, record);
                eml_rt_flush(ctx);
                taken.wait();
                let l = (*ctx).heap_mut().alloc_data(RIGHT, 0, 0, false);
                let g2 = eml_rt_left(ctx, record);
                let joined = eml_rt_join(ctx, l, g2, TAG, record);
                (g2 == Word::UNIT, joined, parked(ctx))
            };
            *seen.lock().unwrap() = Some(found);
        });
        let job = Stand::raw(|ctx, argv| {
            let _opens = Opens(vec![&taken]);
            // SAFETY: `job`の`Door`の`argv[0]`は仕事の閉包で、項がその参照を1つ持つ。閉包を手放してからpanicを上げ、
            // 後始末の仮の値`()`を書く
            unsafe {
                (*ctx).heap_mut().decref(argv.read()).unwrap();
                raise(ctx, "right", 3);
                argv.write(Word::UNIT);
            }
        });
        // SAFETY: 代役は今作った物体だけをエントリとrunに渡す
        let ran = unsafe { run(main.door(), Some(job.door()), 2) };
        assert!(ran.is_ok(), "{ran:?}");
        let at = Some(CodeAt {
            function: 0x40,
            site: Some(3),
        });
        assert_eq!(
            *seen.lock().unwrap(),
            Some((
                true,
                Word::UNIT,
                (Some(Fault::Engine), Some(("right".to_string(), at)))
            ))
        );
    }

    /// 2つのworkerで、worker 1が取った右の子のバックトレースは、仕事の項の底で開き、終わりに入ってjoinへ届く。joinは
    /// それをpanicとともに置く。上げ直しが親のフレームを足す (docs/spec/native.mdの「バックトレース」)。
    #[test]
    fn a_stolen_child_trace_arrives_open() {
        use eml_sched::error::{Slot, Trace};

        use crate::worker::Bottom;

        let slots = vec![Slot { ra: 0x40, times: 1 }];
        let taken = crate::exec::tasks::Latch::default();
        let seen = Mutex::new(None);
        let main = Stand::raw(|ctx, _| {
            let mut slot = [0u64; WORDS];
            let record: *const Word = (&raw mut slot).cast();
            // SAFETY: `a_left_panic_in_place`と同じ。workerの構造体の借用は文の中で終わる
            let found = unsafe {
                let g = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
                eml_rt_fork(ctx, g, record);
                eml_rt_flush(ctx);
                taken.wait();
                let l = (*ctx).heap_mut().alloc_data(RIGHT, 0, 0, false);
                let g2 = eml_rt_left(ctx, record);
                let joined = eml_rt_join(ctx, l, g2, TAG, record);
                let trace = (*(*ctx).runtime().cast::<Worker<'_>>())
                    .panic
                    .as_mut()
                    .and_then(|parked| parked.trace.take());
                let _ = parked(ctx);
                (
                    joined,
                    trace.map(|trace| (trace.is_open(), trace.slots().to_vec())),
                )
            };
            *seen.lock().unwrap() = Some(found);
        });
        let job = Stand::new(|ctx, worker, argv| {
            let _opens = Opens(vec![&taken]);
            // SAFETY: `job`の`Door`の`argv[0]`は仕事の閉包で、項がその参照を1つ持つ。閉包を手放し、`eml_rt_failed`の
            // 底までの中断を始める腕の代わりに理由を置いて中断を始め、後始末の仮の値`()`を書く
            unsafe {
                ctx.heap_mut().decref(argv.read()).unwrap();
                let message = ctx.fresh_string("right");
                worker.bottom = Some(Bottom::Panic {
                    fault: Fault::Engine,
                    message: Some(message),
                    at: None,
                    trace: Trace::closed(slots.clone()).map(Box::new),
                });
                ctx.exit_abort().unwrap();
                argv.write(Word::UNIT);
            }
        });
        // SAFETY: 代役は今作った物体だけをエントリとrunに渡す
        let ran = unsafe { run(main.door(), Some(job.door()), 2) };
        assert!(ran.is_ok(), "{ran:?}");
        assert_eq!(
            *seen.lock().unwrap(),
            Some((Word::UNIT, Some((true, slots.clone()))))
        );
    }

    /// joinの待ちは自分の`Joined`だけを取り、受け箱のほかの知らせは残す。2つのworkerで、worker 0のタスク1は
    /// `AsyncForkJob`で`compute`の仕事を出して待ち、タスク2は仕事が動いてから`par`をforkしてjoinで待つ。worker 0は
    /// タスク2の中にいるので、仕事と右の子はどちらもworker 1が動かす。worker 1は仕事を閉じてタスク1の`Wake`を
    /// worker 0の受け箱に送ってから右の子を取るので、joinの待ちが始まるとき、受け箱には`Wake`がある。右の子は、
    /// worker 0が待ちに入るのを見てから戻る。タスク2が組を受け取った後、タスク1は`Woke`で再開し、`AsyncTakeJob`で
    /// 仕事の終わりを受け取る。censusが残りを確かめる。
    #[test]
    fn a_join_wait_with_a_compute_and_a_task() {
        /// 仕事の終わりのタグ。
        const END: u16 = 7;
        let (computed, taken) = (AtomicBool::new(false), AtomicBool::new(false));
        let token = Mutex::new(None::<i64>);
        let seen = Mutex::new(Vec::new());
        // runが終われば待ちを出る。そのとき待っていたことは起きておらず、テストは`seen`の比べで落ちる
        let until = |ctx: *mut Ctx<Checked>, flag: &AtomicBool| {
            // SAFETY: 代役の中で、エントリを呼んでいない間である。借用はこの文で終わる
            let control = std::sync::Arc::clone(unsafe { (*ctx).heap() }.control());
            while !flag.load(Ordering::SeqCst) && control.worker_bits(0) & Control::END == 0 {
                std::thread::yield_now();
            }
        };
        let main = Stand::new(|ctx, worker, argv| {
            // SAFETY: `main`の代役の中で、`argv`はrunのものである。閉包は即値である
            unsafe {
                let scope = crate::exec::tasks::open_root(worker, argv);
                for g in [1, 2] {
                    crate::exec::tasks::spawn(ctx, worker, scope, Word::imm(g));
                }
            }
        });
        let start = Stand::raw(|ctx, argv| {
            // SAFETY: `start`の項の`argv[0]`はタスクの閉包である
            match unsafe { argv.read() }.imm_value() {
                1 => {
                    // SAFETY: 代役はタスクの項の中で、即値の閉包と継続を行に渡す
                    unsafe {
                        let j = AsyncForkJob(ctx, Word::imm(5));
                        *token.lock().unwrap() = Some(j);
                        AsyncPark(ctx, j, Word::imm(90));
                    }
                }
                _ => {
                    until(ctx, &computed);
                    let mut slot = [0u64; WORDS];
                    let record: *const Word = (&raw mut slot).cast();
                    // SAFETY: 代役は生成したコードの順にエントリを呼ぶ。`g`は今作った物体で、参照をエントリへ渡す。
                    // 記録はこのフレームの語である。ヒープとworkerの借用はエントリの呼び出しの外で終わる
                    unsafe {
                        let g = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
                        eml_rt_fork(ctx, g, record);
                        eml_rt_flush(ctx);
                        until(ctx, &taken);
                        let g2 = eml_rt_left(ctx, record);
                        let pair = eml_rt_join(ctx, Word::imm(1), g2, TAG, record);
                        let read = read_pair(ctx, pair);
                        seen.lock().unwrap().push((
                            "joined",
                            g2 == Word::UNIT && read == (TAG as u16, Word::imm(1), RIGHT),
                        ));
                        deposit(&mut *(*ctx).runtime().cast::<Worker<'_>>());
                    }
                }
            }
        });
        let resume = Stand::raw(|ctx, argv| {
            // SAFETY: 再開の項の`argv`は継続と起こしを持つ
            let (k, wake) = unsafe { (argv.read(), argv.add(1).read().bits() as i64) };
            let j = token.lock().unwrap().take().expect("task 1 forks a job");
            // SAFETY: 代役はタスクの項の中で、`AsyncForkJob`が返した番号を渡す。受け取った終わりは今のIDの物体で、
            // 読んでから手放す。ヒープとworkerの借用はエントリの呼び出しの外で終わる
            unsafe {
                let end = AsyncTakeJob(ctx, j);
                let tag = (*ctx).heap().meta(end).unwrap().tag();
                (*ctx).heap_mut().decref(end).unwrap();
                seen.lock()
                    .unwrap()
                    .push(("resumed", k == Word::imm(90) && wake == WOKE && tag == END));
                deposit(&mut *(*ctx).runtime().cast::<Worker<'_>>());
            }
        });
        let job = Stand::new(|ctx, worker, argv| {
            let k = worker.core.index();
            // SAFETY: `job`の`Door`の`argv[0]`は仕事の閉包で、項がその参照を1つ持つ。結果をそこに書き、その参照を渡す
            let g = unsafe { argv.read() };
            if g == Word::imm(5) {
                seen.lock().unwrap().push(("computed", k == 1));
                // SAFETY: 上と同じ
                unsafe { argv.write(ctx.heap_mut().alloc_data(END, 0, 0, false)) };
                computed.store(true, Ordering::SeqCst);
                return;
            }
            seen.lock().unwrap().push(("taken", k == 1));
            taken.store(true, Ordering::SeqCst);
            let signs = std::sync::Arc::clone(worker.core.signs());
            let control = std::sync::Arc::clone(ctx.heap().control());
            while signs.phase(0) != Phase::Join && control.worker_bits(1) & Control::END == 0 {
                std::thread::yield_now();
            }
            // SAFETY: 上と同じ
            unsafe {
                ctx.heap_mut().decref(g).unwrap();
                argv.write(ctx.heap_mut().alloc_data(RIGHT, 0, 0, false));
            }
        });
        let stands = Stands {
            main,
            start,
            resume,
            resume_io: Stand::idle(),
            job,
        };
        // SAFETY: 代役は根のスコープを開いて即値の閉包のタスクを2つ置き、タスクの項は即値か今作った物体だけをエントリと
        // 行に渡して、終わり方を預ける
        let ran = unsafe { run_stands(&stands, 2, Sched::InOrder) };
        assert!(ran.is_ok(), "{ran:?}");
        assert_eq!(stands.panicked(), Vec::<String>::new());
        assert_eq!(
            *seen.lock().unwrap(),
            [
                ("computed", true),
                ("taken", true),
                ("joined", true),
                ("resumed", true)
            ]
        );
    }

    /// forkは親の`evv`を記録に移して`Ctx`の`evv`を`()`にし、上限の類を`Stops`にする。昇格前のまま左が戻ったので、
    /// 右の子は親のIDの下で動く。joinは`evv`と類を戻す。親はタスクの項で、類は`Task`、`evv`はevidenceを1つ持つ。
    #[test]
    fn the_record_restores_the_parent() {
        let seen = Mutex::new(Vec::new());
        let start = Stand::raw(|ctx, _| {
            let mut slot = [0u64; WORDS];
            let record: *const Word = (&raw mut slot).cast();
            let mut seen = seen.lock().unwrap();
            // SAFETY: 代役は生成したコードの順にエントリを呼ぶ。evidenceと`evv`は`Ctx`の操作で作り、終わりに`evv`を
            // `()`に戻してevidenceを手放す。ヒープとworkerの借用はエントリの呼び出しの外で終わる
            unsafe {
                let outer = (*ctx).evv_get().unwrap();
                let ev = (*ctx).ev_new(1, 1, Word::UNIT, outer).unwrap();
                let evv = (*ctx).evv_get().unwrap();
                let installed = (*ctx).evv_enter(evv, ev).unwrap();
                (*ctx).evv_set(installed).unwrap();
                let parent = (*ctx).heap().worker();
                let before = ((*ctx).evv_word(), class(ctx));
                seen.push(("before", before.0 != Word::UNIT, before.1));
                let g = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
                eml_rt_fork(ctx, g, record);
                seen.push(("fork", (*ctx).evv_word() == Word::UNIT, class(ctx)));
                let g2 = eml_rt_left(ctx, record);
                seen.push(("left", (*ctx).heap().worker() == parent, class(ctx)));
                (*ctx).heap_mut().decref(g2).unwrap();
                let pair = eml_rt_join(ctx, Word::imm(1), Word::imm(2), TAG, record);
                let restored = (*ctx).heap().worker() == parent && (*ctx).evv_word() == before.0;
                seen.push(("join", restored, class(ctx)));
                (*ctx).heap_mut().decref(pair).unwrap();
                (*ctx).evv_set(Word::UNIT).unwrap();
                (*ctx).heap_mut().decref(ev).unwrap();
                deposit(&mut *(*ctx).runtime().cast::<Worker<'_>>());
            }
        });
        let stands = Stands {
            main: one_task(|_| Word::UNIT),
            start,
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: never("a job runs at one worker"),
        };
        // SAFETY: 代役は根のスコープを開いて即値の閉包のタスクを1つ置き、タスクの項は今作った物体だけをエントリに渡して、
        // 終わり方を預ける
        let ran = unsafe { run_stands(&stands, 1, Sched::InOrder) };
        assert!(ran.is_ok(), "{ran:?}");
        assert_eq!(
            *seen.lock().unwrap(),
            [
                ("before", true, Limit::Task),
                ("fork", true, Limit::Stops),
                ("left", true, Limit::Stops),
                ("join", true, Limit::Task),
            ]
        );
    }

    /// 輪が満ちたforkは、先にいちばん古いforkを昇格する。`LATENT_CAP + 1`回入れ子にforkすると、最初の記録だけが
    /// `PROMOTED`になり、昇格は1回である。左とjoinは新しい順に呼び、どの左も右の子の閉包を返す
    /// (docs/spec/native.mdの「`par`」)。
    #[test]
    fn a_full_ring_promotes_the_oldest_fork() {
        let seen = Mutex::new(None);
        let main = Stand::raw(|ctx, _| {
            let mut slots = vec![0u64; WORDS * (LATENT_CAP + 1)];
            // 記録の場所は1回だけ取り、どのエントリにもそこから導いたポインタを渡す。輪は前のforkのポインタを持つので、
            // 取り直すとそれが無効になる
            let base = slots.as_mut_ptr();
            let record = |i: usize| base.wrapping_add(i * WORDS).cast::<Word>().cast_const();
            // SAFETY: 代役は生成したコードの順にエントリを呼ぶ。`g`と`r`は今作った物体で、参照をエントリへ渡す。記録は
            // `slots`の語で、joinまでほかの誰も触れない。ヒープとworkerの借用はエントリの呼び出しの外で終わる
            let found = unsafe {
                let mut gs = Vec::with_capacity(LATENT_CAP + 1);
                for i in 0..=LATENT_CAP {
                    let g = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
                    gs.push(g);
                    eml_rt_fork(ctx, g, record(i));
                }
                let first = (&raw const (*record_of(record(0))).state).read();
                let promotions = (*(*ctx).runtime().cast::<Worker<'_>>()).promotions;
                let mut returned = 0;
                for i in (0..=LATENT_CAP).rev() {
                    let g2 = eml_rt_left(ctx, record(i));
                    returned += usize::from(g2 == gs[i]);
                    (*ctx).heap_mut().decref(g2).unwrap();
                    let r = (*ctx).heap_mut().alloc_data(RIGHT, 0, 0, false);
                    let pair = eml_rt_join(ctx, Word::imm(1), r, TAG, record(i));
                    (*ctx).heap_mut().decref(pair).unwrap();
                }
                (first == PROMOTED, promotions, returned)
            };
            *seen.lock().unwrap() = Some(found);
        });
        let job = never("a job runs at one worker");
        // SAFETY: 代役は今作った物体だけをエントリに渡す
        let ran = unsafe { run(main.door(), Some(job.door()), 1) };
        assert!(ran.is_ok(), "{ran:?}");
        assert_eq!(*seen.lock().unwrap(), Some((true, 1, LATENT_CAP + 1)));
    }

    /// 昇格前のforkを輪に残したまま普通に戻った項は、どのビルドでも内部の誤りでrunを終える
    /// (docs/spec/native.mdの「`par`」)。
    #[test]
    fn an_item_returning_with_a_latent_fork_is_an_internal_error() {
        let main = Stand::raw(|ctx, _| {
            let mut slot = [0u64; WORDS];
            let record: *const Word = (&raw mut slot).cast();
            // SAFETY: `a_child_run_in_place`と同じ。項は左とjoinを呼ばずに戻るが、誤りで終わるrunは輪を読まない
            unsafe {
                let g = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
                eml_rt_fork(ctx, g, record);
            }
        });
        let job = never("a job runs at one worker");
        // SAFETY: 代役は今作った物体だけをエントリに渡す
        let ran = unsafe { run(main.door(), Some(job.door()), 1) };
        assert!(
            matches!(
                ran,
                Err(RuntimeError::Fault {
                    fault: RunFault::Internal("an item returns with a fork it did not join"),
                    ..
                })
            ),
            "{ran:?}"
        );
    }

    /// 誤りで終わるrun。forkしてから右の子が取られるのを待つ`main`は、致命的な誤りの道で切られうるので、デストラクタを
    /// 持つ値を生かしておかないthunkで書く。
    mod fatal {
        use super::*;

        crate::entries! {
            #[allow(dead_code)]
            const RECORD;

            /// 内部の誤りを記録して`eml_fatal`へ進む。
            shim[Service] fn eml_t_par_record(ctx) -> i64 {
                // SAFETY: runの`eml_enter`の中で、`ctx.runtime`はworkerの構造体を指す
                Err::<i64, crate::Fatal>(unsafe {
                    crate::worker::record(ctx, RunFault::Internal("a recorded stand-in error"), None)
                })
            }

            /// 割り込みの止まりを記録して`eml_fatal`へ進む。続けられる誤りなので、セッションはヒープを回復する。
            shim[Service] fn eml_t_par_stop(ctx) -> i64 {
                // SAFETY: runの`eml_enter`の中で、`ctx.runtime`はworkerの構造体を指す
                Err::<i64, crate::Fatal>(unsafe {
                    crate::worker::record(ctx, RunFault::Stopped(Stop::Interrupted), None)
                })
            }
        }

        /// forkし、`taken`が立つまで待ってから、`eml_rt_left`と`eml_rt_join`を呼ぶ。joinは取られた右の子を待つ。
        ///
        /// # Safety
        /// `main`の`Door`のthunkとして`eml_enter`が呼ぶ。`ctx`はworkerの`Ctx`である。
        unsafe fn forks_and_waits(ctx: *mut std::ffi::c_void, taken: &AtomicBool) {
            let ctx = ctx.cast::<Ctx<Checked>>();
            let mut slot = [0u64; WORDS];
            let record: *const Word = (&raw mut slot).cast();
            // SAFETY: 生成したコードの順にエントリを呼ぶ。`g`は今作った物体で、参照をエントリへ渡す
            unsafe {
                let g = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
                eml_rt_fork(ctx, g, record);
                eml_rt_flush(ctx);
            }
            // runが終われば待ちを出る。仕事が取られなければ、テストは`eml_rt_left`の後の確かめで落ちる
            // SAFETY: `ctx`はこのworkerの`Ctx`で、借用はこの式で終わる
            let control = std::sync::Arc::clone(unsafe { (*ctx).heap() }.control());
            while !taken.load(Ordering::SeqCst) && control.worker_bits(0) & Control::END == 0 {
                std::thread::yield_now();
            }
            // SAFETY: 上と同じ
            unsafe {
                let g2 = eml_rt_left(ctx, record);
                let pair = eml_rt_join(ctx, Word::imm(1), g2, TAG, record);
                (*ctx).heap_mut().decref(pair).unwrap();
            }
        }

        /// 取られた右の子を待つ間に割り込みが来ると、待ちは止まりを返し、joinはそれを致命的な`Stopped`にする。右の子は
        /// worker 0が`Phase::Join`で待つのを見てから割り込み、待ちを出るのを見てから戻る。
        #[test]
        fn a_stop_during_the_wait() {
            static TAKEN: AtomicBool = AtomicBool::new(false);
            TAKEN.store(false, Ordering::SeqCst);
            /// # Safety
            /// `eml_enter`が`Thunk`として呼ぶだけである。
            unsafe extern "C" fn main(ctx: *mut std::ffi::c_void, _: *const u8, _: *mut u64) {
                // SAFETY: 呼ぶ側の約束
                unsafe { forks_and_waits(ctx, &TAKEN) }
            }
            let job = Stand::new(|ctx, worker, argv| {
                TAKEN.store(true, Ordering::SeqCst);
                let signs = std::sync::Arc::clone(worker.core.signs());
                // runが終われば待ちを出る。そのときworker 0は待ちに入っておらず、テストは誤りの比べで落ちる
                let control = std::sync::Arc::clone(ctx.heap().control());
                while signs.phase(0) != Phase::Join && control.worker_bits(1) & Control::END == 0 {
                    std::thread::yield_now();
                }
                ctx.heap().control().interrupt();
                while signs.phase(0) == Phase::Join {
                    std::thread::yield_now();
                }
                // SAFETY: `job`の`Door`の`argv[0]`は仕事の閉包で、項がその参照を1つ持つ。結果に`()`を書く
                unsafe {
                    ctx.heap_mut().decref(argv.read()).unwrap();
                    argv.write(Word::UNIT);
                }
            });
            let main = Door {
                thunk: main,
                code: std::ptr::null(),
                params: 0,
            };
            // SAFETY: 代役は今作った物体だけをエントリとrunに渡す
            let ran = unsafe { run(main, Some(job.door()), 2) };
            assert_eq!(
                ran,
                Err(RuntimeError::Fault {
                    fault: RunFault::Stopped(Stop::Interrupted),
                    function: NATIVE_CODE.to_string(),
                    at: None,
                    trace: None,
                })
            );
        }

        /// 昇格前のforkを輪に残したまま致命的な誤りで終わったrunの後も、同じセッションのヒープで次のrunの項が走る。
        /// 致命的な戻りと次の項の始めが、どちらも輪を中身に触れずに空にし、時計を`IDLE`に戻すからである
        /// (docs/spec/native.mdの「`par`」)。2つ目の項は`IDLE`の時計で始まり、forkを昇格前のまま終える。合わせた席の
        /// 呼ぶスレッドは4 MiBより大きいスタックを要るので、16 MiBのスレッドで流す。
        #[test]
        fn a_session_runs_again_after_a_fatal_error_with_a_latent_fork() {
            use std::sync::Arc;

            use eml_heap::{Buffering, HostRef, IDLE, StdHost};
            use eml_io::Clock;
            use eml_sched::config::RunConfig;

            use crate::image::{Census, Entrances};
            use crate::loads::Loads;
            use crate::session::Session;

            static SEEN: Mutex<Option<(bool, bool)>> = Mutex::new(None);

            /// forkしてから、左とjoinを呼ばずに止まりを記録して項を切る。
            ///
            /// # Safety
            /// `eml_enter`が`Thunk`として呼ぶだけである。このフレームは落とすものを持たない。
            unsafe extern "C" fn stops(ctx: *mut std::ffi::c_void, _: *const u8, _: *mut u64) {
                let ctx = ctx.cast::<Ctx<Checked>>();
                let mut slot = [0u64; WORDS];
                let record: *const Word = (&raw mut slot).cast();
                // SAFETY: 生成したコードの順にエントリを呼び、致命的な道で項を切る。`g`は今作った物体である
                unsafe {
                    let g = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
                    eml_rt_fork(ctx, g, record);
                    let _ = eml_t_par_stop::<Checked>(ctx);
                }
            }

            /// 時計を読んでから、forkして左とjoinを呼ぶ。
            ///
            /// # Safety
            /// `eml_enter`が`Thunk`として呼ぶだけである。
            unsafe extern "C" fn joins(ctx: *mut std::ffi::c_void, _: *const u8, _: *mut u64) {
                let ctx = ctx.cast::<Ctx<Checked>>();
                let mut slot = [0u64; WORDS];
                let record: *const Word = (&raw mut slot).cast();
                // SAFETY: 生成したコードの順にエントリを呼ぶ。`g`と`r`は今作った物体で、参照をエントリへ渡す
                unsafe {
                    let idle = (*ctx).clock() == IDLE;
                    let g = (*ctx).heap_mut().alloc_data(0, 0, 0, false);
                    eml_rt_fork(ctx, g, record);
                    let g2 = eml_rt_left(ctx, record);
                    (*ctx).heap_mut().decref(g2).unwrap();
                    let r = (*ctx).heap_mut().alloc_data(RIGHT, 0, 0, false);
                    let pair = eml_rt_join(ctx, Word::imm(1), r, TAG, record);
                    (*ctx).heap_mut().decref(pair).unwrap();
                    *SEEN.lock().unwrap() = Some((idle, g2 == g));
                }
            }

            std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(16 << 20)
                    .spawn_scoped(scope, || {
                        let host = HostRef::new(Arc::new(StdHost::new(
                            Box::new(std::io::sink()),
                            Box::new(std::io::sink()),
                            std::path::PathBuf::new(),
                            Buffering::Block,
                        )));
                        let config = RunConfig::new(Clock::virtual_time())
                            .with_mode(crate::CompileMode::Debug);
                        let mut session = Session::<Checked>::new(&config, host.clone());
                        let loads = Loads::new();
                        let mut argv = [Word::UNIT.bits() as u64];
                        let argv = argv.as_mut_ptr();
                        let entrances = |thunk| Entrances {
                            main: Door {
                                thunk,
                                code: std::ptr::null(),
                                params: 0,
                            },
                            argv,
                            result_rc: false,
                            shown: None,
                            root_result: None,
                            start: None,
                            resume: None,
                            resume_io: None,
                            job: None,
                        };
                        // SAFETY: 読み込みはなく、`main`のthunkは今作った物体だけをエントリに渡す
                        let first = unsafe {
                            session.run(&loads, &entrances(stops), &config, host.clone())
                        };
                        assert_eq!(
                            first.map(|_| ()),
                            Err(RuntimeError::Fault {
                                fault: RunFault::Stopped(Stop::Interrupted),
                                function: NATIVE_CODE.to_string(),
                                at: None,
                                trace: None,
                            })
                        );
                        assert!(session.has_heap());
                        // SAFETY: 上と同じ
                        let second = unsafe {
                            session.run(&loads, &entrances(joins), &config, host.clone())
                        };
                        assert!(second.is_ok(), "{second:?}");
                        assert_eq!(*SEEN.lock().unwrap(), Some((true, true)));
                        assert_eq!(session.close(Census::Check), Ok(()));
                    })
                    .expect("the calling thread starts")
                    .join()
                    .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
            });
        }

        /// 取られた右の子が誤りで止まると、runはその誤りで終わる。待っている親は止まりで待ちを出る。
        #[test]
        fn a_failing_taken_child_ends_the_run() {
            static TAKEN: AtomicBool = AtomicBool::new(false);
            TAKEN.store(false, Ordering::SeqCst);
            /// # Safety
            /// `eml_enter`が`Thunk`として呼ぶだけである。
            unsafe extern "C" fn main(ctx: *mut std::ffi::c_void, _: *const u8, _: *mut u64) {
                // SAFETY: 呼ぶ側の約束
                unsafe { forks_and_waits(ctx, &TAKEN) }
            }
            /// # Safety
            /// `eml_enter`が`Thunk`として呼ぶだけである。
            unsafe extern "C" fn job(ctx: *mut std::ffi::c_void, _: *const u8, _: *mut u64) {
                TAKEN.store(true, Ordering::SeqCst);
                // SAFETY: runの`eml_enter`の中である
                unsafe { eml_t_par_record::<Checked>(ctx.cast()) };
            }
            let door = |thunk| Door {
                thunk,
                code: std::ptr::null(),
                params: 0,
            };
            // SAFETY: `main`は今作った物体だけをエントリに渡し、`job`は記録の行を呼ぶだけである
            let ran = unsafe {
                run(
                    door(main as crate::Thunk),
                    Some(door(job as crate::Thunk)),
                    2,
                )
            };
            assert_eq!(
                ran,
                Err(RuntimeError::Fault {
                    fault: RunFault::Internal("a recorded stand-in error"),
                    function: NATIVE_CODE.to_string(),
                    at: None,
                    trace: None,
                })
            );
        }
    }
}
