//! `Std.Exec`の11の行 (docs/spec/native.mdの「タスク」、
//! docs/spec/tasks.mdの「操作の記録」)。子を起動する行は、pipeを起動するworkerのdriverで作り、子の端は縛らずに子が
//! 持つ (docs/spec/io.mdの「時計とdriver」)。子の終わりは、持ち主のworkerのdriverが待つ。
#![allow(unsafe_code)]

use eml_heap::externs::IO_NOT_AVAILABLE;
use eml_heap::{Fault, PipeEnd, RawResource};
use eml_sched::cells::{self, ChildPipe, ExecChild, Raise};
use eml_sched::driver::DriverKind;
use eml_sched::error::RunFault;

use super::stream::{caller, finish};
use super::{Aside, io_kind};

/// 借りた子`child`から、まだ取り出していない`pipe`の端を移し、新しい読み手か書き手にする。端がなければ、種類
/// `NotAvailable`のIOの失敗を起こす (docs/spec/stdlib.mdの「`Std.Exec`」)。
///
/// # Safety
/// `ctx`はこのworkerのスレッドの`Ctx`で、`child`は生成したコードが貸す子である。
unsafe fn take_end<M: eml_heap::Mode>(
    ctx: &mut eml_heap::Ctx<M>,
    child: eml_heap::Word,
    pipe: ChildPipe,
) -> Result<eml_heap::Word, Aside> {
    // SAFETY: 呼ぶ側の約束がC1とC2である
    let taken = unsafe { cells::exec_take(ctx, child, pipe) }?;
    taken.map_err(|message| {
        Aside::Raise(Raise::Io {
            kind: IO_NOT_AVAILABLE,
            message,
        })
    })
}

rows! {
    pub(crate) const EXEC_ENTRIES, EXEC_MARKS;
    type Error = Aside;

    /// 段の列`stages`の子を起動し、`Child`を返す。引数は`Std.Proc.spawn_raw`と同じで、3つの文字列は読んでから手放す。
    /// テストのdriverは子を扱わないので、どのworkerでもdriverに触れる前に断る。pipeの向きは、このworkerのdriverが
    /// pipeを作る。登録表には触れない (docs/spec/stdlib.mdの「`Std.Exec`」)。
    fn ExecSpawnRaw(cx, stages: obj, stdin: int, payload: obj, stdout: int, path: obj) -> obj {
        // SAFETY: C1は`TaskCx`の約束による。C2: 3つの語は、生成したコードが渡す文字列の参照である
        let (stages, payload, path) = unsafe {
            (
                cells::take_string(cx.ctx, stages)?,
                cells::take_string(cx.ctx, payload)?,
                cells::take_string(cx.ctx, path)?,
            )
        };
        if cx.drivers == DriverKind::Virtual {
            return Err(Aside::Raise(Raise::Io {
                kind: IO_NOT_AVAILABLE,
                message: format!(
                    "cannot run `{}`: the test driver has no processes",
                    eml_heap::last_program(&stages)
                ),
            }));
        }
        // SAFETY: driverは`pipe`を呼ぶためだけに借り、`cells`の関数には渡さない。`pipe`は`cells`を通さずに呼んでよい
        // driverのメソッドである (SM-7)
        let mut driver = unsafe { cx.core.own_driver() }?;
        let driver = driver
            .as_deref_mut()
            .ok_or(Aside::internal("a worker without a driver"))?;
        let mut parents = Vec::new();
        let launched = {
            let mut pipes = |end: PipeEnd| {
                driver.pipe(end != PipeEnd::Stdin).map(|pair| {
                    parents.push((end, pair.parent));
                    pair.child
                })
            };
            eml_heap::launch(
                cx.ctx.host(),
                cx.core.control(),
                &stages,
                stdin,
                &payload,
                stdout,
                &path,
                Some(&mut pipes),
            )
        };
        // 起動できなければ、作ったpipeの親の端は`parents`を落とすときに閉じる
        let launched = launched.map_err(|fault| Aside::Fault(RunFault::Extern(fault)))?;
        let (mut stdin, mut stdout, mut stderr) = (None, None, None);
        for (end, parent) in parents {
            match end {
                PipeEnd::Stdin => stdin = Some(RawResource::PipeWrite(parent)),
                PipeEnd::Stdout => stdout = Some(RawResource::PipeRead(parent)),
                PipeEnd::Stderr => stderr = Some(RawResource::PipeRead(parent)),
            }
        }
        let programs = launched.programs;
        let processes = launched.spawned.processes;
        let fits = !processes.is_empty() && processes.len() == programs.len();
        let last = programs.last().cloned().unwrap_or_default();
        let child = ExecChild::new(programs, processes, stdin, stdout, stderr);
        // 段と子の数が合わないHostの結果は、`Proc.spawn_raw`と同じく子を片づけてから起動の誤りにする
        if !fits {
            drop(child);
            return Err(Aside::Fault(RunFault::Extern(Fault::Io {
                op: eml_heap::IoOp::Run,
                name: last,
                reason: eml_heap::IoReason::Other,
            })));
        }
        // SAFETY: 確保するだけで、`Ctx`の持つ語には触れない。`Child`は`Lin`である
        Ok(unsafe { cx.ctx.heap_mut() }.alloc_foreign(child, true))
    }

    /// 借りた子の標準入力のpipeを、書き手として移し出す。
    [plain] fn ExecStdin(cx, child: obj) -> obj {
        // SAFETY: `cx`はこのworkerのスレッドの`Ctx`で、`child`は生成したコードが貸す子である
        unsafe { take_end(cx, child, ChildPipe::Stdin) }
    }

    /// 借りた子の標準出力のpipeを、読み手として移し出す。
    [plain] fn ExecStdout(cx, child: obj) -> obj {
        // SAFETY: `ExecStdin`と同じ
        unsafe { take_end(cx, child, ChildPipe::Stdout) }
    }

    /// 借りた子の標準エラーのpipeを、読み手として移し出す。
    [plain] fn ExecStderr(cx, child: obj) -> obj {
        // SAFETY: `ExecStdin`と同じ
        unsafe { take_end(cx, child, ChildPipe::Stderr) }
    }

    /// 借りた子の段の数。
    [plain] fn ExecStageCount(cx, child: obj) -> int {
        // SAFETY: `ExecStdin`と同じ
        Ok(unsafe { cells::exec_stage_count(cx, child) }?)
    }

    /// 子`child`の段`k`の終わりを、このworkerのdriverに待たせる操作を受け付け、tokenを返す。子の参照は記録に移る。
    [spends] fn ExecSubmitWait(cx, k: int, child: obj) -> int {
        let worker = caller(cx);
        // SAFETY: driverの借用と`Here`は`cells`の関数にだけ渡す (SM-7)。予算はエントリが先に使った
        let mut driver = unsafe { cx.core.own_driver() }?;
        // SAFETY: 上と同じ
        let here = unsafe { cx.core.here() };
        // SAFETY: C1: `ctx`はこのworkerのスレッドの`Ctx`で、`here`はこのworkerの核のもので、`worker`はヒープの今の
        // workerである。C2: `child`は生成したコードが渡す子の参照である。C3: 登録表はこのrunのものである。C4: driverは
        // このworkerの核がrunの時計から作ったものか、runに渡されて`NativeMachine::with_driver`の約束を受けたもので、ヒープと
        // driverの寿命はrunの手順が守る
        Ok(unsafe {
            cells::submit_wait(
                cx.core.shared(),
                &here,
                cx.ctx,
                driver.as_deref_mut(),
                worker,
                0,
                k,
                child,
            )
        }?)
    }

    /// 借りた`token`の終わった待ちの記録から、受け付けに渡した子を移し出す。
    [spends] fn ExecOpChild(cx, token: int) -> obj {
        let worker = caller(cx);
        Ok(cx.core.shared().lock().op_stream(token, worker)?)
    }

    /// 借りた`token`の終わった記録の結果の番号。
    [spends] fn ExecOpOutcome(cx, token: int) -> int {
        let worker = caller(cx);
        Ok(cx.core.shared().lock().op_outcome(token, worker)?)
    }

    /// 借りた`token`の終わった記録が、誤りの文言の前に付ける語の新しい文字列。
    [spends] fn ExecOpPrefix(cx, token: int) -> obj {
        let worker = caller(cx);
        let prefix = cx.core.shared().lock().op_prefix(token, worker)?;
        Ok(cx.ctx.fresh_string(&prefix))
    }

    /// `token`の記録を消費して手放す。記録が誤りで終わっていれば、その種類のIOの失敗を起こす。
    [spends] fn ExecFinish(cx, token: int) -> unit {
        // SAFETY: `TaskCx`の約束
        unsafe { finish(cx, token) }
    }

    /// 借りた子の段`k`を回収し、終了コードを返す。待ちの知らせの後なので待たずに済む。回収できなければ、その種類の
    /// IOの失敗を起こす。
    [plain] fn ExecReap(cx, k: int, child: obj) -> int {
        // SAFETY: `ExecStdin`と同じ
        let reaped = unsafe { cells::exec_reap(cx, k, child) }?;
        reaped.map_err(|(e, message)| {
            Aside::Raise(Raise::Io {
                kind: io_kind(&e),
                message,
            })
        })
    }
}

#[cfg(all(test, not(miri)))]
mod tasks;
