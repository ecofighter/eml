//! 実行の駆動。runの始めと終わり (docs/spec/native.md の「実行の始めと終わり」)、workerのfactoryと、スタックの形
//! (docs/spec/native.md の「安全点」) を持つ。ループとworkerのスレッドは`eml_sched::sequence::run`のものである。
#![allow(unsafe_code)]

use std::mem::ManuallyDrop;
use std::sync::Arc;

use eml_rt::{Control, Ctx, Fault, Frozen, HostRef, IoDriver, Mode, Owners, Stop, Word};
use eml_sched::config::{Finished, RunConfig, RunStats, Sched, Seat};
use eml_sched::error::{RunFault, RuntimeError};
use eml_sched::exec::{Env, Halt, Place, Workers};
use eml_sched::policy::Standard;
use eml_sched::run::{Cause, Stopped};
use eml_sched::sequence::{self, Counts, Outcome, Start};

use crate::arch;
use crate::constants::{self, Datum};
use crate::enter::detached;
use crate::exec::NativeExec;
use crate::image::{
    Census, DATUM_BIG_INT, DATUM_EFFECT, DATUM_EMPTY_MUT_ARRAY, DATUM_FLOAT, DATUM_FN, DATUM_MASK,
    DATUM_SIG, DATUM_STRING, DatumRow, Entrances, Image, Options,
};
use crate::mode::Engine;
use crate::stack;
use crate::worker::{NATIVE_CODE, Tables, Worker};

/// workerのスタックに予約するバイト数。予約するだけで、ページはスタックが伸びるにつれて確定する。
pub const WORKER_STACK: usize = 1 << 30;
/// runが始めたスレッドで、スタックの最も低いアドレス (`base`) から`hard`までのバイト数。
pub const STACK_HARD_MARGIN: usize = 1 << 20;
/// 呼ぶスレッドで、`base`から`hard`までのバイト数。OSが報告する`base`の誤差を、始めたスレッドより広く取る
/// (docs/spec/native.mdの「安全点」)。
pub const CALLER_HARD_MARGIN: usize = 2 << 20;
/// `hard`から、ふつうに動くときの上限`real`までのバイト数。VMの余白の2^18語をバイトにしたものである。
pub const LIMIT_HEADROOM_BYTES: usize = 2 << 20;
/// 呼ぶスレッドのスタックが`base`と`top`の間にこれだけしか持たなければ、そのスレッドではコードを動かさない。
pub(crate) const CALLER_LEAST: usize = 4 << 20;
/// 呼ぶスレッドでコードを動かせないときの誤り (docs/spec/native.mdの「実行の始めと終わり」)。
pub(crate) const TOO_SMALL: &str = "the calling thread's stack is too small for main-thread tasks";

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

/// `image`のプログラムを、スケジューラのrunの手順 (`eml_sched::sequence::run`) で走らせる。`config.seat`の席で動き、
/// 合わせた席では呼ぶスレッドがworker 0である。`driver`は、渡せばworker 0のdriverになる。
///
/// `config.control`は、その間にほかのrunかスレッドが使うことがある (docs/spec/lir.mdの「エンジンの約束」のR-1)。
/// このrunは、`Control`から読んだ値でどの`unsafe`の操作も守らず、ヒープを読むか落とすかは、`settle`が`Retired.ran`と
/// `driver_kept`だけで決める。
///
/// # Safety
/// `image`の表は呼び出しの間生きていて変わらず、どの`Str`もUTF-8を持つ。どの`DatumRow.slot`も、ほかの誰も使わない
/// 書ける領域で、8にそろい、`DATUM_MASK`の行では`mask_bytes(items.len)`バイト、ほかの行では1語である。`DATUM_MASK`の
/// 行の`items`は、生きている行を指す。呼び出しは、同じ`image`のほかのrunと重ならない。
/// `entrances`のthunkと、それが呼ぶエントリ (`entries::<M>()`) は、どれもモード`M`のものである。
/// `entrances.main.thunk`を`entrances.main.code`と`entrances.argv`で呼ぶことは、`image`のためにコンパイルしたemlの
/// コードへの正しい呼び出しであるか、そのコードの規則を守る代役を走らせる。`entrances.root_result`があれば、それを
/// 根の`Task`を`argv[0]`に入れて呼ぶことも同じである。代役は`ctx`を呼ばれたスレッドの上でだけ使い、emlのコードか
/// エントリの呼び出しをまたいでそれへの参照を持たない。panicで巻き戻らない。`eml_fatal`で終わりうる呼び出しをまたいで、
/// デストラクタを持つ値を生かしておかない。emlのコードが残しうる状態の`ctx`で戻る。`entrances.argv`は引数と結果の
/// 場所を持ち、エントリの結果の数によらず、少なくとも1語の、読めて初期化された場所を指す。`entrances.result_rc`が真なら、エントリ (`root_result`があればそれ、なければ`main`) が`argv[0]`に
/// 置く結果は、runが持って手放す数える語である。`root_result`があれば、`main`が`argv[0]`に置く結果は、runが持つ
/// 根の`Task`の参照である。
/// `driver`は、渡すなら、R-3の全体を守る (docs/spec/lir.mdの「エンジンの約束」)。
pub unsafe fn run<M: Engine>(
    image: &Image,
    entrances: &Entrances,
    config: &RunConfig,
    host: HostRef,
    options: Options,
    driver: Option<Box<dyn IoDriver>>,
) -> Result<Finished, RuntimeError> {
    // 呼ぶスレッドのスタックを、どのスレッドも始まる前に1回だけ測る。合わせた席ではそこでworker 0が動き、分かれた
    // 席ではメインのworkerが動く (docs/spec/native.mdの「実行の始めと終わり」)
    let caller = stack::caller().filter(|&(base, top)| top - base > CALLER_LEAST);
    let merged = config.seat == Seat::Merged;
    if merged && caller.is_none() {
        return Err(internal(TOO_SMALL));
    }
    // 表と読み込み時の値は、どのfactoryより前に作る。factoryはrunの外で失敗しない
    // SAFETY: 呼ぶ側の約束
    let tables = unsafe { Tables::new(image) };
    // SAFETY: 呼ぶ側の約束
    let region = unsafe { fill_data::<M>(&config.control, image.data.as_slice()) }?;
    let owners = Owners::new();
    let workers = NativeWorkers {
        entrances,
        tables: &tables,
        region,
        options,
        caller,
        merged,
        sched: config.sched,
        n: config.control.limits().workers as u32,
    };
    let start = Start {
        owners: &owners,
        host: &host,
        config,
        driver,
    };
    // SAFETY: `NativeWorkers`と`NativeExec`はSM-5とSM-9を守り、エンジンは`WorkerCore`を通して`cells`に何も渡さない。
    // `owners`はrunのすべての`Ctx`の表で、`driver`は呼ぶ側の約束によりR-3を守る。`config.control`は、その間にほかの
    // runかスレッドが使うことがある (R-1)。このrunは、`Control`から読んだ値でどの`unsafe`の操作も守らず、ヒープを
    // 読むか落とすかは、`settle`が`Retired.ran`と`driver_kept`だけで決める
    let outcome = unsafe { sequence::run(&workers, start) };
    settle(outcome, options.census, workers.calling(), workers.n)
}

/// runのworkerのfactory。
pub(crate) struct NativeWorkers<'r, M: Mode> {
    entrances: &'r Entrances,
    tables: &'r Tables<'r>,
    /// 読み込み時の値の凍結した塊。どのworkerのヒープもコードを動かす前にこれを付ける。
    region: Option<Arc<Frozen<M>>>,
    options: Options,
    /// 呼ぶスレッドのスタックの`base`と`top`。測れないか小さすぎれば`None`である。
    caller: Option<(usize, usize)>,
    merged: bool,
    sched: Sched,
    /// workerの数N。メインのworkerの止める語と方針の番号である。
    n: u32,
}

impl<M: Mode> NativeWorkers<'_, M> {
    /// `place`の止める語の番号。
    fn index(&self, place: Place) -> u32 {
        slot(place, self.n)
    }

    /// 呼ぶスレッドで動くworkerの場所。
    fn calling(&self) -> Place {
        if self.merged {
            Place::Worker(0)
        } else {
            Place::Main
        }
    }

    /// `place`のworkerのスタックの上限`real`。始めたスレッドは`top`から予約の大きさを引いて`base`とし、呼ぶスレッドは
    /// 測った`base`を使う。始めたスレッドの`top`は、本当のスタックの上端よりこのフレームまでの分だけ低いことがある。
    /// その差は余白に収まる (docs/spec/native.md の「安全点」)。
    fn limit(&self, place: Place) -> usize {
        if place == self.calling() {
            // 呼ぶスレッドを測れなかった分かれた席では、メインのworkerはどのコードも上限の上で動かせない
            self.caller.map_or(usize::MAX, |(base, _)| {
                base + CALLER_HARD_MARGIN + LIMIT_HEADROOM_BYTES
            })
        } else {
            let base = arch::stack_pointer().saturating_sub(self.options.stack);
            base + STACK_HARD_MARGIN + LIMIT_HEADROOM_BYTES
        }
    }
}

impl<'r, M: Engine> Workers for NativeWorkers<'r, M> {
    type Exec = NativeExec<'r, M>;
    type Retired = Retired<M>;

    fn policy(&self, place: Place) -> Standard {
        Standard::of(self.sched, self.index(place))
    }

    fn stack(&self, _place: Place) -> Option<usize> {
        Some(self.options.stack)
    }

    unsafe fn on_worker(
        &self,
        mut env: Env<'_, Standard>,
        run: impl FnOnce(*mut NativeExec<'r, M>) -> Result<(), Halt>,
    ) -> Retired<M> {
        let place = env.place();
        // 作ったときから`ManuallyDrop`に入れる。`NativeExec`を組むまでの巻き戻しも、ほかのworkerが動く間にヒープを
        // 落とさない (docs/spec/runtime.mdの「panic」)
        let mut ctx = ManuallyDrop::new(Ctx::<M>::for_worker(
            Arc::clone(env.control()),
            env.owners(),
            env.host().clone(),
            self.index(place) as usize,
        ));
        // 上限を置くのはここの1回だけである (docs/spec/native.md の「安全点」)
        ctx.set_stack_limit(self.limit(place));
        if let Some(region) = &self.region {
            // SAFETY: 塊を付けても、`Ctx`の持つ語は変わらない
            unsafe { ctx.heap_mut() }.attach(Arc::clone(region));
        }
        let Some(core) = env.take_core() else {
            return Retired {
                place,
                ran: Err(Halt::Stopped),
                error: Some(internal("the worker's core is taken twice")),
                ctx,
                stats: RunStats::default(),
            };
        };
        drop(env);
        let worker = Worker::new(core, self.tables);
        // worker 0のほかのヒープは、作ったときの仕事を数えない。VMがほかのworkerのヒープを数えるのと同じである
        // (docs/spec/native.mdの「実行の始めと終わり」)
        let base = match place {
            Place::Worker(0) => RunStats::default(),
            _ => M::stats(&ctx, &worker),
        };
        let exec = NativeExec::new(ctx, worker, self.entrances);
        let (ran, ctx, mut worker) = exec.run(run);
        // `Ctx`は`Retired`に入って呼ぶスレッドへ移るので、どのエントリの外にもない (docs/spec/object-model.mdの
        // 「`unsafe` の核」のT18)。panicしたworkerの`Ctx`は読まない
        debug_assert!(
            ran == Err(Halt::Panicked) || detached(&ctx),
            "the context is still entered"
        );
        // panicしたworkerの`Ctx`は読まない (docs/spec/native.mdの「実行の始めと終わり」)
        let stats = match ran {
            Err(Halt::Panicked) => RunStats::default(),
            _ => since(M::stats(&ctx, &worker), &base),
        };
        let error = worker.error.take();
        // 核はこのスレッドで落とす
        drop(worker);
        Retired {
            place,
            ran,
            error,
            ctx,
            stats,
        }
    }
}

/// 終わったworkerが残すもの。`Ctx`は切り離してあり、`ManuallyDrop`の中にあるので、誰かが落とすまで生きる。
pub(crate) struct Retired<M: Mode> {
    place: Place,
    ran: Result<(), Halt>,
    error: Option<RuntimeError>,
    ctx: ManuallyDrop<Ctx<M>>,
    stats: RunStats,
}

/// `outcome`からrunの結果を決める (docs/spec/native.mdの「実行の始めと終わり」の表)。最初に記録した止まりが決め、
/// 止めるビットの止まりでは、コードの中で同じ止まりに当たったworkerのうち番号のいちばん小さいものが場所を名指す。
/// ヒープを読むか落とすかは、`Retired.ran`と`driver_kept`だけで決める。driverが保留を残せばどの`Ctx`も漏らし、
/// そうでなければpanicしたworkerの`Ctx`を漏らして、ほかを落とす。止まりのある行では、落とす前に書き出す。
fn settle<M: Engine>(
    outcome: Outcome<Retired<M>>,
    census: Census,
    calling: Place,
    n: u32,
) -> Result<Finished, RuntimeError> {
    let Outcome {
        stop,
        exit,
        counts,
        retired,
    } = outcome;
    let kept = retired.iter().any(|r| r.driver_kept);
    let mut retired: Vec<Retired<M>> = retired.into_iter().map(|r| r.retired).collect();
    // `Outcome`は、止まりがなければどのworkerもきれいに終わったとは約束しない。成功の行は自分でそれを確かめる
    let clean = !kept && retired.iter().all(|r| r.ran == Ok(()));
    let flush = stop.is_some() && !kept;
    let result = match stop {
        None if clean => finish(&mut retired, census, calling, exit, counts),
        None => Err(internal(
            "a run ended with no stop but not every worker ended cleanly",
        )),
        Some(Stopped {
            worker,
            cause: Cause::Halt,
        }) => {
            let halted = retired.iter().position(|r| slot(r.place, n) == worker);
            let stop = halted.and_then(|k| retired[k].error.as_ref().and_then(stop_bit));
            let error = match stop {
                Some(stop) => lowest(stop, &mut retired, n),
                None => halted.and_then(|k| retired[k].error.take()),
            };
            match (error, exit) {
                (Some(error), _) => Err(error),
                (None, Some(code)) => Ok(finished(&retired, Some(code), counts)),
                (None, None) => Err(internal("a worker halted without an error")),
            }
        }
        Some(Stopped {
            cause: Cause::Fault(f),
            ..
        }) => {
            let error = fault(f);
            Err(match stop_bit(&error) {
                Some(stop) => lowest(stop, &mut retired, n).unwrap_or(error),
                None => error,
            })
        }
    };
    for r in retired {
        if kept || r.ran == Err(Halt::Panicked) {
            continue;
        }
        let mut ctx = ManuallyDrop::into_inner(r.ctx);
        if flush {
            // runの誤りが残るので、書き出しの誤りは捨てる
            let _ = ctx.flush();
        }
        drop(ctx);
    }
    result
}

/// 止めるビットの止まり`stop`で、コードの中で止まったworkerのうち番号のいちばん小さいもの (メインのworkerは最後) の
/// 誤り。止めるビットはどのworkerの語にも同時に立つので、どのループかworkerが先に記録するかはスケジュールで決まる。
/// 番号で選べば、それによらない (docs/spec/native.mdの「実行の始めと終わり」)。読むのは`Retired.error`だけで、
/// ヒープは読まない。
fn lowest<M: Mode>(stop: Stop, retired: &mut [Retired<M>], n: u32) -> Option<RuntimeError> {
    retired
        .iter_mut()
        .filter(|r| r.error.as_ref().and_then(stop_bit) == Some(stop))
        .min_by_key(|r| slot(r.place, n))
        .and_then(|r| r.error.take())
}

/// `error`が止めるビットの止まり (割り込み、終了の求め、確保量の上限) なら、その止まり。`extern`の中で当たったものも
/// 同じ止まりである。
fn stop_bit(error: &RuntimeError) -> Option<Stop> {
    match error {
        RuntimeError::Fault {
            fault: RunFault::Stopped(stop) | RunFault::Extern(Fault::Stopped(stop)),
            ..
        } if matches!(stop, Stop::Interrupted | Stop::Terminated | Stop::MemoryLimit) => Some(*stop),
        _ => None,
    }
}

/// 読み込み時の値を作り、`sequence::run`の前にどのslotも書く (docs/spec/native.mdの「`Image`」)。ヒープの種類の値は
/// `constants::build`で物体にしてその語を書き、エフェクトは番号そのものを、マスクは項目を`MaskItem`として書く。
/// 物体を持つ凍結した塊を返し、どのworkerのヒープもコードを動かす前にそれを付ける。
///
/// # Safety
/// `data`の文字列は正しく、どのslotも`run`の求めるとおりの、ほかの誰も使わない書ける領域である。これはrunごとに、その
/// runのどのworkerのスレッドも始まる前に走る。1つの`Image`のrunは重ならない (`run`の約束) ので、書く間にslotを読む
/// コードはない。workerのスレッドを始めることが、書いたslotをそのスレッドに見せる。
unsafe fn fill_data<M: Mode>(
    control: &Arc<Control>,
    data: &[DatumRow],
) -> Result<Option<Arc<Frozen<M>>>, RuntimeError> {
    let raw = |row: &&DatumRow| matches!(row.kind, DATUM_EFFECT | DATUM_SIG | DATUM_MASK);
    let data_of = |row: &&DatumRow| match row.kind {
        // SAFETY: 呼ぶ側の約束
        DATUM_STRING => Ok(Datum::String(unsafe { row.text.as_str() })),
        DATUM_BIG_INT => Ok(Datum::BigInt(row.bits as i64)),
        DATUM_FLOAT => Ok(Datum::Float(row.bits)),
        DATUM_EMPTY_MUT_ARRAY => Ok(Datum::EmptyMutArray),
        DATUM_FN => match u16::try_from(row.bits) {
            Ok(arity) => Ok(Datum::Fn {
                arity,
                code: row.code,
            }),
            _ => Err(fault(RunFault::Internal(
                "a function value has an arity out of range",
            ))),
        },
        _ => Err(fault(RunFault::Internal("a datum has an unknown kind"))),
    };
    let objects: Vec<&DatumRow> = data.iter().filter(|row| !raw(row)).collect();
    let datums = objects.iter().map(data_of).collect::<Result<Vec<_>, _>>()?;
    let built = constants::build::<M>(control, &datums)
        .map_err(|_| fault(RunFault::Internal("the constants cannot be frozen")))?;
    for (row, w) in objects.into_iter().zip(built.words) {
        // SAFETY: 呼ぶ側の約束
        unsafe { row.slot.cast::<Word>().write(w) };
    }
    for row in data.iter().filter(raw) {
        // SAFETY: 呼ぶ側の約束。行の種類は`DATUM_EFFECT`、`DATUM_SIG`、`DATUM_MASK`のどれかである
        unsafe { constants::write_raw(row) };
    }
    Ok(built.region)
}

/// `place`の止める語の番号。メインのworkerはworker 0..N-1の後のN番目である。
fn slot(place: Place, n: u32) -> u32 {
    match place {
        Place::Worker(k) => k,
        Place::Main => n,
    }
}

/// 止まりのない (成功か`exit`で終わった) runの終わり。どのヒープでもほかのスレッドからの解放を取り込み、呼ぶスレッドの
/// ヒープを最後にする。出力を書き出し、終わりの確かめとcensusをすべてのヒープの上で1回行う
/// (docs/spec/runtime.mdの「runの終わり」)。
fn finish<M: Engine>(
    retired: &mut [Retired<M>],
    census: Census,
    calling: Place,
    exit: Option<i64>,
    counts: Counts,
) -> Result<Finished, RuntimeError> {
    for r in retired.iter_mut().filter(|r| r.place != calling) {
        r.ctx.reclaim();
    }
    for r in retired.iter_mut().filter(|r| r.place == calling) {
        r.ctx.reclaim();
    }
    for r in retired.iter_mut() {
        r.ctx.flush().map_err(|f| fault(f.into()))?;
    }
    for r in retired.iter_mut() {
        if !r.ctx.check_finished() {
            return Err(internal("the evidence list or a yield is left at the end"));
        }
        if r.ctx.take_fault().is_some() {
            return Err(internal("a fault is left parked at the end"));
        }
    }
    let mut ctxs: Vec<&mut Ctx<M>> = retired.iter_mut().map(|r| &mut *r.ctx).collect();
    M::end(&mut ctxs, census)?;
    Ok(finished(retired, exit, counts))
}

/// workerの数を足した`Finished`。VMだけが数える欄は0である。
fn finished<M: Mode>(retired: &[Retired<M>], exit: Option<i64>, counts: Counts) -> Finished {
    let mut stats = RunStats::default();
    for r in retired {
        add(&mut stats, &r.stats);
    }
    Finished {
        stats,
        exit,
        preemptions: 0,
        workers: counts.workers as usize,
        placed: 0,
        placed_tasks: counts.placed_tasks,
        pinned_tasks: counts.pinned_tasks,
        placed_jobs: 0,
        holds_raised: counts.holds_raised,
        holds_lowered: counts.holds_lowered,
        claims: counts.claims,
        join_waits: counts.join_waits,
        reorders: counts.reorders,
    }
}

/// `other`の数を`stats`に足す。回数は足し、最大は大きい方を取る。
fn add(stats: &mut RunStats, other: &RunStats) {
    fold(stats, other, |a, b| a + b, u64::max);
}

/// `base`からの`now`の仕事。回数は引き、最大はそのまま残す。
fn since(mut now: RunStats, base: &RunStats) -> RunStats {
    fold(&mut now, base, |a, b| a - b, |a, _| a);
    now
}

/// `stats`の各欄を、回数は`count`で、最大は`peak`で`other`と合わせる。
fn fold(
    stats: &mut RunStats,
    other: &RunStats,
    count: impl Fn(u64, u64) -> u64,
    peak: impl Fn(u64, u64) -> u64,
) {
    let RunStats {
        evidence_steps,
        yields,
        yield_frames,
        unwound_frames,
        string_bytes_copied,
        rc_increments,
        rc_decrements,
        boxes,
        unboxes,
        allocations,
        reuses,
        peak_objects,
        peak_stack,
        tasks,
        parks,
        dropped_failures,
        cancels,
        timers,
        shared_objects,
        channel_ops,
        channel_waits,
        channels_swept,
        completions,
    } = *other;
    let c = |field: &mut u64, value: u64| *field = count(*field, value);
    c(&mut stats.evidence_steps, evidence_steps);
    c(&mut stats.yields, yields);
    c(&mut stats.yield_frames, yield_frames);
    c(&mut stats.unwound_frames, unwound_frames);
    c(&mut stats.string_bytes_copied, string_bytes_copied);
    c(&mut stats.rc_increments, rc_increments);
    c(&mut stats.rc_decrements, rc_decrements);
    c(&mut stats.boxes, boxes);
    c(&mut stats.unboxes, unboxes);
    c(&mut stats.allocations, allocations);
    c(&mut stats.reuses, reuses);
    c(&mut stats.tasks, tasks);
    c(&mut stats.parks, parks);
    c(&mut stats.dropped_failures, dropped_failures);
    c(&mut stats.cancels, cancels);
    c(&mut stats.timers, timers);
    c(&mut stats.shared_objects, shared_objects);
    c(&mut stats.channel_ops, channel_ops);
    c(&mut stats.channel_waits, channel_waits);
    c(&mut stats.channels_swept, channels_swept);
    c(&mut stats.completions, completions);
    stats.peak_objects = peak(stats.peak_objects, peak_objects);
    stats.peak_stack = peak(stats.peak_stack, peak_stack);
}

/// `settle`の中でだけ起こる、表の行と、ほかのworkerのヒープの漏れ (docs/spec/native.mdの「実行の始めと終わり」)。
/// `Outcome`をテストが組むので、どのスレッドも始めない。
#[cfg(test)]
mod end {
    use std::io;
    use std::mem::ManuallyDrop;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use eml_rt::{
        Buffering, Checked, Control, Ctx, Fast, Fault, Host, HostRef, Limits, Opened, Owners, Stop,
        StdHost, Stream,
    };
    use eml_sched::config::{Finished, RunStats};
    use eml_sched::error::{RunFault, RuntimeError};
    use eml_sched::exec::{Halt, Place};
    use eml_sched::run::{Cause, Stopped};
    use eml_sched::sequence::{Counts, Outcome, Retiree};

    use super::{Retired, fault, settle};
    use crate::image::Census;
    use crate::mode::Engine;

    fn host() -> HostRef {
        HostRef::new(Arc::new(StdHost::new(
            Box::new(io::sink()),
            Box::new(io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )))
    }

    /// `n`個のworkerのrunの、worker 0..N-1とメインのworkerの`Ctx`を、1つの所有者の表の上に作る。
    fn ctxs<M: Engine>(n: usize, host: &HostRef) -> Vec<Ctx<M>> {
        let control = Arc::new(Control::new(Limits {
            workers: n,
            ..Limits::default()
        }));
        let owners = Owners::new();
        (0..=n)
            .map(|k| Ctx::<M>::for_worker(Arc::clone(&control), &owners, host.clone(), k))
            .collect()
    }

    /// worker 0とメインのworkerの2つの`Ctx`。
    fn two<M: Engine>() -> [Ctx<M>; 2] {
        two_on(&host())
    }

    fn two_on<M: Engine>(host: &HostRef) -> [Ctx<M>; 2] {
        let [zero, main] = <[Ctx<M>; 2]>::try_from(ctxs(1, host)).ok().unwrap();
        [zero, main]
    }

    fn retired<M: Engine>(place: Place, ran: Result<(), Halt>, ctx: Ctx<M>) -> Retiree<Retired<M>> {
        Retiree {
            place,
            retired: Retired {
                place,
                ran,
                error: None,
                ctx: ManuallyDrop::new(ctx),
                stats: RunStats::default(),
            },
            driver_kept: false,
        }
    }

    /// worker 0と、分かれた席のメインのworkerのrun。
    fn outcome<M: Engine>(stop: Option<Stopped>, ctxs: [Ctx<M>; 2]) -> Outcome<Retired<M>> {
        let [zero, main] = ctxs;
        Outcome {
            stop,
            exit: None,
            counts: Counts::default(),
            retired: vec![
                retired(Place::Worker(0), Ok(()), zero),
                retired(Place::Main, Ok(()), main),
            ],
        }
    }

    /// メインのworkerのヒープに、数える物体を1つ残す。
    fn leak_in_the_peer<M: Engine>(mut ctxs: [Ctx<M>; 2]) -> [Ctx<M>; 2] {
        // SAFETY: 作った物体の参照は捨て、ヒープとともに落とす
        let _ = unsafe { ctxs[1].heap_mut().alloc_data(0, 0, 0, false) };
        ctxs
    }

    fn settled<M: Engine>(outcome: Outcome<Retired<M>>) -> Result<Finished, RuntimeError> {
        settle(outcome, Census::Check, Place::Main, 1)
    }

    /// 関数`function`で`stop`により止まったworkerの誤り。
    fn stopped_in(function: &str, fault: RunFault) -> RuntimeError {
        RuntimeError::Fault {
            fault,
            function: function.to_string(),
            at: None,
        }
    }

    /// 終わりの検査はrunのすべてのヒープを見るので、呼ぶスレッドでないworkerのヒープの漏れも報告する。
    #[test]
    fn a_leak_in_a_peers_heap_is_reported() {
        let leak = || Err(RuntimeError::Leak(vec![("Data".to_string(), 1)]));
        let fast = settled(outcome(None, leak_in_the_peer(two::<Fast>())));
        assert_eq!(fast, leak());
        let checked = settled(outcome(None, leak_in_the_peer(two::<Checked>())));
        assert_eq!(checked, leak());
        assert!(settled(outcome(None, two::<Fast>())).is_ok());
    }

    /// 誤りを持たずに止まったworkerと、終了コードのないrunは内部の誤りである。
    #[test]
    fn a_halt_without_an_error_is_internal() {
        let stop = Stopped {
            worker: 0,
            cause: Cause::Halt,
        };
        assert_eq!(
            settled(outcome(Some(stop), two::<Fast>())),
            Err(fault(RunFault::Internal(
                "a worker halted without an error"
            )))
        );
    }

    /// 2つのworkerとメインのworkerのrun。Outcomeには、workerの番号の順でない並びで入れる。
    fn three(stop: Stopped, errors: [Option<RuntimeError>; 2]) -> Outcome<Retired<Fast>> {
        let [zero, one, main] = <[Ctx<Fast>; 3]>::try_from(ctxs(2, &host())).ok().unwrap();
        let [e0, e1] = errors;
        let halted = |place, ctx, error: Option<RuntimeError>| {
            let mut r = retired(place, Err(Halt::Stopped), ctx);
            r.retired.error = error;
            r
        };
        Outcome {
            stop: Some(stop),
            exit: None,
            counts: Counts::default(),
            retired: vec![
                halted(Place::Worker(1), one, e1),
                halted(Place::Worker(0), zero, e0),
                retired(Place::Main, Ok(()), main),
            ],
        }
    }

    /// メインのworkerのループが割り込みを先に記録しても、コードの中で同じ止まりに当たったworkerのうち、番号のいちばん
    /// 小さいものの誤りが場所を名指す (docs/spec/native.mdの「実行の始めと終わり」)。
    #[test]
    fn a_stop_bit_stop_names_the_lowest_worker_in_code() {
        let interrupted = || RunFault::Stopped(Stop::Interrupted);
        let stop = || Stopped {
            worker: 2,
            cause: Cause::Fault(interrupted()),
        };
        let errors = [
            Some(stopped_in("f", interrupted())),
            Some(stopped_in("g", interrupted())),
        ];
        assert_eq!(
            settle(three(stop(), errors), Census::Check, Place::Main, 2),
            Err(stopped_in("f", interrupted()))
        );
        // どのworkerもコードの中で同じ止まりに当たっていなければ、`<native code>`を名指す
        let errors = [Some(stopped_in("f", RunFault::Stopped(Stop::Ended))), None];
        assert_eq!(
            settle(three(stop(), errors), Census::Check, Place::Main, 2),
            Err(fault(interrupted()))
        );
    }

    /// 最初の記録が、止めるビットで止まったworkerの`Halt`でも同じである。`extern`の中で当たった止まりも同じ止まりと
    /// 数える。
    #[test]
    fn a_halt_on_a_stop_bit_names_the_lowest_worker_in_code() {
        let stop = || Stopped {
            worker: 1,
            cause: Cause::Halt,
        };
        let in_extern = || RunFault::Extern(Fault::Stopped(Stop::Terminated));
        let errors = [
            Some(stopped_in("f", in_extern())),
            Some(stopped_in("g", RunFault::Stopped(Stop::Terminated))),
        ];
        assert_eq!(
            settle(three(stop(), errors), Census::Check, Place::Main, 2),
            Err(stopped_in("f", in_extern()))
        );
        // 止めたworkerがいちばん小さい番号なら、その誤りのままである
        let zero = Stopped {
            worker: 0,
            cause: Cause::Halt,
        };
        let errors = [
            Some(stopped_in("f", in_extern())),
            Some(stopped_in("g", RunFault::Stopped(Stop::Terminated))),
        ];
        assert_eq!(
            settle(three(zero, errors), Census::Check, Place::Main, 2),
            Err(stopped_in("f", in_extern()))
        );
        // 止めるビットの止まりでなければ、止めたworkerの誤りのままである
        let depth = || RunFault::Stopped(Stop::DepthLimit);
        let errors = [
            Some(stopped_in("f", depth())),
            Some(stopped_in("g", depth())),
        ];
        assert_eq!(
            settle(three(stop(), errors), Census::Check, Place::Main, 2),
            Err(stopped_in("g", depth()))
        );
    }

    /// 書いたバイトを共有の列に足す`Write`。
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Shared {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            // 失敗したテストの巻き戻しがhostを落として書き出すときも、もう1度panicしない
            let mut out = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            out.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// ループが記録した止まりで終わるrunでも、落とす`Ctx`の出力は、誤りを返す前に書き出す。
    #[test]
    fn a_fault_row_writes_the_output_before_its_error() {
        let out = Arc::new(Mutex::new(Vec::new()));
        let std_host = Arc::new(StdHost::new(
            Box::new(Shared(Arc::clone(&out))),
            Box::new(io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        ));
        let ctxs = two_on::<Fast>(&HostRef::new(Arc::clone(&std_host) as Arc<dyn Host>));
        std_host.write(Stream::Out, b"out\n").unwrap();
        assert!(out.lock().unwrap().is_empty());
        let interrupted = || RunFault::Stopped(Stop::Interrupted);
        let stop = Stopped {
            worker: 1,
            cause: Cause::Fault(interrupted()),
        };
        assert_eq!(
            settled(outcome(Some(stop), ctxs)),
            Err(fault(interrupted()))
        );
        assert_eq!(out.lock().unwrap().as_slice(), b"out\n");
    }

    /// 漏らすヒープを持つテスト。LeakSanitizerを持つジョブは`fatal::`を飛ばす。
    mod fatal {
        use super::*;

        /// 破棄処理で数を1つ増やす`Foreign`の値。
        struct Counted(Arc<AtomicUsize>);

        impl Drop for Counted {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }

        /// `flush`の回数を数え、ほかには何もしないhost。
        struct Flushes(Arc<AtomicUsize>);

        impl Host for Flushes {
            fn write_line(&self, _stream: Stream, _line: &str) -> io::Result<()> {
                Ok(())
            }

            fn write(&self, _stream: Stream, _bytes: &[u8]) -> io::Result<()> {
                Ok(())
            }

            fn flush(&self) -> io::Result<()> {
                self.0.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }

            fn open(&self, _path: &str) -> io::Result<Opened> {
                Err(io::ErrorKind::Unsupported.into())
            }
        }

        /// `Foreign`の物体を1つ持たせる。
        fn leave_a_foreign(ctx: &mut Ctx<Fast>, drops: &Arc<AtomicUsize>) {
            // SAFETY: 物体の参照は捨て、ヒープとともに残す
            let _ = unsafe { ctx.heap_mut().alloc_foreign(Counted(Arc::clone(drops)), false) };
        }

        /// どれかのworkerがdriverを残したrunは、止まりのとおりに終わり、どのヒープも落とさない。
        #[test]
        fn a_kept_driver_leaks_every_heap() {
            let drops = Arc::new(AtomicUsize::new(0));
            let mut ctxs = two::<Fast>();
            for ctx in &mut ctxs {
                leave_a_foreign(ctx, &drops);
            }
            let kept = || RunFault::Driver("the driver kept pending ops after quiesce".to_string());
            let stop = Stopped {
                worker: 0,
                cause: Cause::Fault(kept()),
            };
            let mut outcome = outcome(Some(stop), ctxs);
            outcome.retired[0].driver_kept = true;
            assert_eq!(settled(outcome), Err(fault(kept())));
            assert_eq!(drops.load(Ordering::Relaxed), 0);
        }

        const UNCLEAN: &str = "a run ended with no stop but not every worker ended cleanly";

        /// 止まりのないrunを、`flush`を数えるhostの上で組む。
        fn unstopped(flushes: &Arc<AtomicUsize>) -> [Ctx<Fast>; 2] {
            two_on(&HostRef::new(Arc::new(Flushes(Arc::clone(flushes)))))
        }

        /// 止まりがなくても、driverを残したworkerがあれば、runは内部の誤りで終わり、どのヒープも書き出さず、確かめず、
        /// 落とさない。
        #[test]
        fn no_stop_with_a_kept_driver_reads_no_heap() {
            let (drops, flushes) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
            let mut ctxs = unstopped(&flushes);
            for ctx in &mut ctxs {
                leave_a_foreign(ctx, &drops);
            }
            let mut outcome = outcome(None, ctxs);
            outcome.retired[1].driver_kept = true;
            assert_eq!(settled(outcome), Err(fault(RunFault::Internal(UNCLEAN))));
            assert_eq!(flushes.load(Ordering::Relaxed), 0);
            assert_eq!(drops.load(Ordering::Relaxed), 0);
        }

        /// 止まりがなくても、エントリがpanicしたworkerがあれば、runは内部の誤りで終わり、どのヒープも書き出さず、
        /// 確かめない。panicしたworkerのヒープは落とさない。
        #[test]
        fn no_stop_with_a_panicked_worker_reads_no_heap() {
            let (drops, flushes) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
            let mut ctxs = unstopped(&flushes);
            leave_a_foreign(&mut ctxs[0], &drops);
            let mut outcome = outcome(None, ctxs);
            outcome.retired[0].retired.ran = Err(Halt::Panicked);
            assert_eq!(settled(outcome), Err(fault(RunFault::Internal(UNCLEAN))));
            assert_eq!(flushes.load(Ordering::Relaxed), 0);
            assert_eq!(drops.load(Ordering::Relaxed), 0);
        }
    }
}
