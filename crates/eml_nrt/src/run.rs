//! 実行の駆動。workerのスレッド、実行の始めと終わり (docs/spec/native.md の「実行の始めと終わり」) と、スタックの形
//! (docs/spec/native.md の「安全点」) を持つ。
#![allow(unsafe_code)]

use std::panic::resume_unwind;
use std::sync::{Arc, mpsc};

use eml_rt::{Control, Ctx, HostRef, Mode, Word};
use eml_sched::config::{Finished, RunConfig};

use crate::mode::Engine;
use eml_sched::error::{RunFault, RuntimeError};

use crate::arch;
use crate::constants::{self, Datum};
use crate::enter::{FATAL_FAULT, FATAL_PANICKED, FATAL_RECORDED, Fatal, detached, enter};
use crate::image::{
    DATUM_BIG_INT, DATUM_EFFECT, DATUM_EMPTY_MUT_ARRAY, DATUM_FLOAT, DATUM_FN, DATUM_MASK,
    DATUM_SIG, DATUM_STRING, DatumRow, Entrances, Image, Options,
};
use crate::worker::{NATIVE_CODE, Worker};

/// workerのスタックに予約するバイト数。予約するだけで、ページはスタックが伸びるにつれて確定する。
pub const WORKER_STACK: usize = 1 << 30;
/// スタックの最も低いアドレス (`base`) から`hard`までのバイト数。
pub const STACK_HARD_MARGIN: usize = 1 << 20;
/// `hard`から、ふつうに動くときの上限`real`までのバイト数。VMの余白の2^18語をバイトにしたものである。
pub const LIMIT_HEADROOM_BYTES: usize = 2 << 20;
/// runの唯一のworkerの番号。止める語もこの番号のものを読む。検査モードでは、その`Ctx`のヒープは自分の所有者の表を
/// 持つので、同じ`Control`の前のrunが何を残しても、runは0から数える (docs/spec/native.mdの「実行の始めと終わり」)。
pub(crate) const WORKER: usize = 0;
// `on_worker`はrunの`Ctx`を`Ctx::new`で作り、`Ctx::new`はworker 0の止める語を読む
const _: () = assert!(WORKER == 0);

fn fault(fault: RunFault) -> RuntimeError {
    RuntimeError::Fault {
        fault,
        function: NATIVE_CODE.to_string(),
        at: None,
    }
}

/// `image`のプログラムを、新しいworkerのスレッドで`entrances.main`から走らせ、終わるのを待つ。
///
/// # Safety
/// `image`の表は呼び出しの間生きていて変わらず、どの`Str`もUTF-8を持つ。どの`DatumRow.slot`も、ほかの誰も使わない
/// 書ける領域で、8にそろい、`DATUM_MASK`の行では`mask_bytes(items.len)`バイト、ほかの行では1語である。`DATUM_MASK`の
/// 行の`items`は、生きている行を指す。呼び出しは、同じ`image`のほかのrunと重ならない。
/// `entrances.main.thunk`と、それが呼ぶエントリ (`entries::<M>()`) は、どれもモード`M`のものである。
/// `entrances.main.thunk`を`entrances.main.code`と`entrances.argv`で呼ぶことは、`image`のためにコンパイルしたemlの
/// コードへの正しい呼び出しであるか、そのコードの規則を守る代役を走らせる。代役は`ctx`をworkerのスレッドの上で
/// だけ使い、emlのコードかエントリの呼び出しをまたいでそれへの参照を持たない。panicで巻き戻らない。`eml_fatal`で
/// 終わりうる呼び出しをまたいで、デストラクタを持つ値を生かしておかない。emlのコードが残しうる状態の`ctx`で戻る。
/// `entrances.argv`は引数と結果の場所を持つ。
pub unsafe fn run<M: Engine>(
    image: &Image,
    entrances: &Entrances,
    config: &RunConfig,
    host: HostRef,
    options: Options,
) -> Result<Finished, RuntimeError> {
    let control = &config.control;
    // 終わりの欄はrunごとに開く (docs/spec/vm.md の「誤り、止めること、終わり」)
    control.begin_run();
    std::thread::scope(|scope| {
        // worker 0は、呼んだスレッドが`options.masked`の中で門を開けるまで何も動かさない (docs/spec/native.md の
        // 「実行の始めと終わり」)
        let (open, gate) = mpsc::channel::<()>();
        let worker = std::thread::Builder::new()
            .name("eml-worker-0".to_string())
            .stack_size(options.stack)
            .spawn_scoped(scope, move || {
                if gate.recv().is_err() {
                    return Err(fault(RunFault::Internal(
                        "the run's hook did not start the worker",
                    )));
                }
                // SAFETY: 呼ぶ側の約束
                unsafe { on_worker::<M>(image, entrances, control, host, options) }
            })
            .map_err(|_| fault(RunFault::Internal("the worker thread cannot be started")))?;
        let mut parts = Some((open, worker));
        let mut joined = None;
        (options.masked)(&mut || {
            if let Some((open, worker)) = parts.take() {
                let _ = open.send(());
                joined = Some(worker.join());
            }
        });
        // フックが`body`を呼ばなければ、ここで送り手を落とし、worker 0はコードを動かさずに終わる
        drop(parts);
        match joined {
            Some(joined) => joined.unwrap_or_else(|payload| resume_unwind(payload)),
            None => Err(fault(RunFault::Internal(
                "the run's hook did not start the worker",
            ))),
        }
    })
}

/// # Safety
/// `run`と同じ。
unsafe fn on_worker<M: Engine>(
    image: &Image,
    entrances: &Entrances,
    control: &Arc<Control>,
    host: HostRef,
    options: Options,
) -> Result<Finished, RuntimeError> {
    let top = arch::stack_pointer();
    let mut ctx = Ctx::<M>::new(Arc::clone(control), host);
    // スタックポインタから予約の大きさを引いた値は、本当の`base`より、この関数の上にあるフレームの分だけ低いことが
    // ある。その差は余白に収まる。上限を置くのはここの1回だけである (docs/spec/native.md の「安全点」)
    let base = top.saturating_sub(options.stack);
    ctx.set_stack_limit(base + STACK_HARD_MARGIN + LIMIT_HEADROOM_BYTES);
    // SAFETY: 呼ぶ側の約束
    unsafe { fill_data(&mut ctx, control, image.data.as_slice()) }?;
    // SAFETY: 呼ぶ側の約束
    let mut worker = unsafe { Worker::new(image) };
    ctx.set_runtime((&raw mut worker).cast());
    let raw = &raw mut ctx;
    // SAFETY: 呼ぶ側の約束。`ctx`と`worker`への参照をエントリをまたいで持たない
    let entered = unsafe {
        enter(
            raw,
            entrances.main.thunk,
            entrances.main.code,
            entrances.argv,
        )
    };
    ctx.set_runtime(std::ptr::null_mut());
    debug_assert!(detached(&ctx), "the context is still entered");
    match entered {
        // SAFETY: 呼ぶ側の約束
        Ok(()) => unsafe { finish(&mut ctx, &mut worker, entrances, options) },
        Err(fatal) => {
            let error = fatal_error(&mut ctx, &mut worker, fatal);
            // 失敗したrunも出力を書き出す。出力と誤りの順を保つためである
            let _ = ctx.flush();
            Err(error)
        }
    }
}

/// 読み込み時の値を作り、最初のエントリの前にどのslotも書く (docs/spec/native.mdの「`Image`」)。ヒープの種類の値は
/// `constants::build`で物体にしてその語を書き、エフェクトは番号そのものを、マスクは項目を`MaskItem`として書く。
///
/// # Safety
/// `data`の文字列は正しく、どのslotも`run`の求めるとおりの、ほかの誰も使わない書ける領域である。これはrunごとに、その
/// runの最初のエントリの前に走る。1つの`Image`のrunは重ならない (`run`の約束) ので、書く間にslotを読むコードはない。
/// コードはslotと定数を同期なしに読むので、ネイティブのどのworkerのヒープも、コードを動かす前にそのrunでここが作る塊を
/// 付ける。
unsafe fn fill_data<M: Mode>(
    ctx: &mut Ctx<M>,
    control: &Arc<Control>,
    data: &[DatumRow],
) -> Result<(), RuntimeError> {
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
    let built = constants::build(control, &datums)
        .map_err(|_| fault(RunFault::Internal("the constants cannot be frozen")))?;
    if let Some(region) = built.region {
        // SAFETY: 塊を付けても、`Ctx`の持つ語は変わらない
        unsafe { ctx.heap_mut() }.attach(region);
    }
    for (row, w) in objects.into_iter().zip(built.words) {
        // SAFETY: 呼ぶ側の約束
        unsafe { row.slot.cast::<Word>().write(w) };
    }
    for row in data.iter().filter(raw) {
        // SAFETY: 呼ぶ側の約束。行の種類は`DATUM_EFFECT`、`DATUM_SIG`、`DATUM_MASK`のどれかである
        unsafe { constants::write_raw(row) };
    }
    Ok(())
}

/// エントリが戻ったrunの終わり。`exit`の中断か結果の始末、出力、終わりの確かめ、censusを、VMの`Finish`の順で行う
/// (docs/spec/native.md の「実行の始めと終わり」)。
///
/// # Safety
/// `entrances.argv[0]`はエントリの結果を持つ。
unsafe fn finish<M: Engine>(
    ctx: &mut Ctx<M>,
    worker: &mut Worker,
    entrances: &Entrances,
    options: Options,
) -> Result<Finished, RuntimeError> {
    if ctx.yielding() != 0 {
        let Some(code) = worker.exit else {
            return Err(fault(RunFault::Internal(
                "an abort reached the bottom of the task",
            )));
        };
        // 途中のフレームは巻き戻しで片付けてある。エントリの結果は仮の値なので手放さない。中断の途中の`evv`には意味が
        // ないので、空に戻す (docs/spec/vm.md の「extern の中断」)
        // SAFETY: 中断の途中で、`Ctx`がevidenceの列を持つ
        unsafe {
            ctx.yield_finish()
                .and_then(|_| ctx.evv_set(Word::UNIT))
                .map_err(|e| fault(e.into()))?;
        }
        // 先に書いた者がいても、その終了コードが勝つだけなので、結果は見ない (docs/spec/vm.md の「`Async` のタスク」)
        ctx.heap().control().exit(code);
    } else if entrances.result_rc {
        // SAFETY: 呼ぶ側の約束。結果はrunが持つ参照である
        unsafe {
            let result = entrances.argv.cast::<Word>().read();
            ctx.heap_mut().decref(result).map_err(|e| fault(e.into()))?;
        }
    }
    ctx.flush().map_err(|f| fault(f.into()))?;
    if !ctx.check_finished() {
        return Err(fault(RunFault::Internal(
            "the evidence list or a yield is left at the end",
        )));
    }
    let parked = ctx.take_fault();
    debug_assert_eq!(
        worker.panic.is_some(),
        parked == Some(eml_rt::Fault::Engine),
        "a parked panic and its marker go together"
    );
    if parked.is_some() {
        return Err(fault(RunFault::Internal(
            "a fault is left parked at the end",
        )));
    }
    M::end(ctx, options.census)?;
    Ok(Finished {
        stats: M::stats(ctx, worker),
        exit: ctx.heap().control().exit_code(),
        preemptions: 0,
        workers: 0,
        placed: 0,
        placed_tasks: 0,
        pinned_tasks: 0,
        placed_jobs: 0,
        holds_raised: 0,
        holds_lowered: 0,
        claims: 0,
        join_waits: 0,
        reorders: 0,
    })
}

/// `eml_fatal`で切ったrunの誤り。符号が決める場所から読む (docs/spec/native.md の「`eml_fatal`」)。
fn fatal_error<M: Mode>(ctx: &mut Ctx<M>, worker: &mut Worker, fatal: Fatal) -> RuntimeError {
    match fatal.code {
        FATAL_RECORDED => worker
            .error
            .take()
            .unwrap_or_else(|| fault(RunFault::Internal("a recorded error is missing"))),
        FATAL_FAULT => match ctx.take_fault() {
            Some(f) => fault(RunFault::Extern(f)),
            None => fault(RunFault::Internal("a fatal fault is not parked")),
        },
        FATAL_PANICKED => fault(RunFault::Internal("a runtime entry panicked")),
        _ => fault(RunFault::Internal("a fatal code is unknown")),
    }
}
