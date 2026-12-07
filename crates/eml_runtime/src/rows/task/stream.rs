//! `Std.Stream`の15の行 (docs/spec/native.mdの「タスク」、
//! docs/spec/tasks.mdの「操作の記録」)。受け付けの行は、driverの借用と`Here`を`cells`の受け付けの関数にだけ渡す。
//! 貸す記憶 (`RawBuf`) を作り、操作が終わるまで記録でその物体を生かすのは`cells`である。行は記録の語に触れない。
//! `Std.Exec`のpipeの端も同じ行で読み書きする。
#![allow(unsafe_code)]

use eml_heap::externs::IO_NOT_UTF8;
use eml_sched::cells::{self, Made, Raise};

use super::{Aside, TaskCx, io_kind};

/// 行を呼んだタスクの論理的なID。項はタスクのIDの下で動くので、ヒープの今のworkerである (`cells`のC1)。
pub(super) fn caller<M: eml_heap::Mode>(cx: &TaskCx<'_, M>) -> u32 {
    cx.ctx.heap().worker()
}

/// `token`の終わった記録を消費し、完了の中身から作った`made`の種類の`Foreign`を返す。
///
/// # Safety
/// `TaskCx`の約束。
pub(super) unsafe fn take_made<M: eml_heap::Mode>(
    cx: &mut TaskCx<'_, M>,
    token: i64,
    made: Made,
) -> Result<eml_heap::Word, Aside> {
    let worker = caller(cx);
    // SAFETY: C1は`TaskCx`の約束による。C3: 登録表はこのrunのもので、tokenの記録は呼んだタスクのものかを`op_of`が
    // 確かめる
    Ok(unsafe { cells::take_made(cx.core.shared(), cx.ctx, token, worker, made) }?)
}

/// `token`の終わった記録を消費し、記録が持っていたbufferと作ったハンドルを手放す。記録が誤りで終わっていれば、
/// その種類のIOの失敗を今のタスクで起こす。`Std.Exec`の`finish`も同じである。
///
/// # Safety
/// `TaskCx`の約束。
pub(super) unsafe fn finish<M: eml_heap::Mode>(
    cx: &mut TaskCx<'_, M>,
    token: i64,
) -> Result<(), Aside> {
    let worker = caller(cx);
    // SAFETY: C1は`TaskCx`の約束による。C3: 登録表はこのrunのものである
    let taken = unsafe { cells::take_op(cx.core.shared(), cx.ctx, token, worker) }?;
    // 記録が持っていた語は受け付けたタスクのIDの物体で、操作は終わっているので、driverはもう触れない。作ったハンドルは
    // 落とすとbinを通して閉じる (docs/spec/tasks.mdの「操作の記録」)
    for w in [taken.buf, taken.made].into_iter().flatten() {
        // SAFETY: `w`は記録が持っていた参照で、`take_op`がこの行へ移した。今のIDはそれを受け付けたタスクのIDである
        unsafe { cx.ctx.heap_mut().decref(w) }.map_err(eml_sched::error::RunFault::from)?;
    }
    // 種類を決めた誤りは包みが投げる。取り消しを頼んだ記録の誤りは、包みが投げる取り消しに含める
    // (docs/spec/stdlib.mdの「`Std.Net`」)
    match taken.failure() {
        Some((e, message)) => Err(Aside::Raise(Raise::Io {
            kind: io_kind(e),
            message,
        })),
        None => Ok(()),
    }
}

rows! {
    pub(crate) const STREAM_ENTRIES, STREAM_MARKS;
    type Error = Aside;

    /// パス`path`のファイルを`mode`で開き、呼んだタスクのI/Oのhostのdriverに取り込む操作を受け付けて、tokenを返す。
    /// 開けなければ記録を作らずに、`FileIn.open`と同じ種類のIOの失敗を起こす (docs/spec/stdlib.mdの「`Std.Stream`」)。
    [spends] fn StreamSubmitOpen(cx, path: obj, mode: int) -> int {
        let worker = caller(cx);
        // SAFETY: driverの借用と`Here`は`cells`の関数にだけ渡す (SM-7)。予算はエントリが先に使った
        let mut driver = unsafe { cx.core.own_driver() }?;
        // SAFETY: 上と同じ
        let here = unsafe { cx.core.here() };
        // SAFETY: C1: `ctx`はこのworkerのスレッドの`Ctx`で、`here`はこのworkerの核のもので、`worker`はヒープの今の
        // workerである。C2: `path`は生成したコードが渡す文字列の参照である。C3: 登録表はこのrunのものである。C4: driver
        // はこのworkerの核がrunの時計から作ったものか、runに渡されて`NativeMachine::with_driver`の約束を受けたもので、ヒープ
        // とdriverの寿命はrunの手順が守る
        let submitted = unsafe {
            cells::submit_open(
                cx.core.shared(),
                &here,
                cx.ctx,
                driver.as_deref_mut(),
                worker,
                0,
                path,
                mode,
            )
        }?;
        submitted.map_err(|(e, message)| {
            Aside::Raise(Raise::Io {
                kind: io_kind(&e),
                message,
            })
        })
    }

    /// `stream`から`buf`の空きへ読む操作を受け付け、tokenを返す。2つの参照は記録に移る。
    [spends] fn StreamSubmitRead(cx, buf: obj, stream: obj) -> int {
        let worker = caller(cx);
        // SAFETY: `StreamSubmitOpen`と同じ
        let mut driver = unsafe { cx.core.own_driver() }?;
        // SAFETY: 上と同じ
        let here = unsafe { cx.core.here() };
        // SAFETY: `StreamSubmitOpen`と同じ。C2: `buf`は`Bytes`の、`stream`は読み手の参照である
        Ok(unsafe {
            cells::submit_read(
                cx.core.shared(),
                &here,
                cx.ctx,
                driver.as_deref_mut(),
                worker,
                0,
                buf,
                stream,
            )
        }?)
    }

    /// `stream`から1行を読む操作を受け付け、tokenを返す。読み手の参照は記録に移る。
    [spends] fn StreamSubmitReadLine(cx, stream: obj) -> int {
        let worker = caller(cx);
        // SAFETY: `StreamSubmitOpen`と同じ
        let mut driver = unsafe { cx.core.own_driver() }?;
        // SAFETY: 上と同じ
        let here = unsafe { cx.core.here() };
        // SAFETY: `StreamSubmitOpen`と同じ。C2: `stream`は読み手の参照である
        Ok(unsafe {
            cells::submit_read_line(
                cx.core.shared(),
                &here,
                cx.ctx,
                driver.as_deref_mut(),
                worker,
                0,
                stream,
            )
        }?)
    }

    /// `buf`をすべて`stream`へ書く操作を受け付け、tokenを返す。2つの参照は記録に移る。
    [spends] fn StreamSubmitWrite(cx, buf: obj, stream: obj) -> int {
        let worker = caller(cx);
        // SAFETY: `StreamSubmitOpen`と同じ
        let mut driver = unsafe { cx.core.own_driver() }?;
        // SAFETY: 上と同じ
        let here = unsafe { cx.core.here() };
        // SAFETY: `StreamSubmitOpen`と同じ。C2: `buf`は`Bytes`の、`stream`は書き手の参照である
        Ok(unsafe {
            cells::submit_write(
                cx.core.shared(),
                &here,
                cx.ctx,
                driver.as_deref_mut(),
                worker,
                0,
                buf,
                stream,
            )
        }?)
    }

    /// 借りた`token`の終わった記録から、受け付けに渡した読み手を移し出す。
    [spends] fn StreamOpReader(cx, token: int) -> obj {
        let worker = caller(cx);
        Ok(cx.core.shared().lock().op_stream(token, worker)?)
    }

    /// 借りた`token`の終わった記録から、受け付けに渡した書き手を移し出す。
    [spends] fn StreamOpWriter(cx, token: int) -> obj {
        let worker = caller(cx);
        Ok(cx.core.shared().lock().op_stream(token, worker)?)
    }

    /// 借りた`token`の終わった記録の結果の番号。
    [spends] fn StreamOpOutcome(cx, token: int) -> int {
        let worker = caller(cx);
        Ok(cx.core.shared().lock().op_outcome(token, worker)?)
    }

    /// 借りた`token`の終わった記録が、誤りの文言の前に付ける語の新しい文字列。
    [spends] fn StreamOpPrefix(cx, token: int) -> obj {
        let worker = caller(cx);
        let prefix = cx.core.shared().lock().op_prefix(token, worker)?;
        Ok(cx.ctx.fresh_string(&prefix))
    }

    /// `token`の開く記録を消費し、開いた読み手を返す。
    [spends] fn StreamTakeReader(cx, token: int) -> obj {
        // SAFETY: `TaskCx`の約束
        unsafe { take_made(cx, token, Made::Reader) }
    }

    /// `token`の開く記録を消費し、開いた書き手を返す。
    [spends] fn StreamTakeWriter(cx, token: int) -> obj {
        // SAFETY: `TaskCx`の約束
        unsafe { take_made(cx, token, Made::Writer) }
    }

    /// `token`の読みか書きの記録を消費し、その`Bytes`を返す。
    [spends] fn StreamTakeBytes(cx, token: int) -> obj {
        let worker = caller(cx);
        // SAFETY: C1は`TaskCx`の約束による。C3: 登録表はこのrunのものである
        Ok(unsafe { cells::take_bytes(cx.core.shared(), cx.ctx, token, worker) }?)
    }

    /// `token`の行の記録を消費し、行の文字列を返す。UTF-8でない行は、`Stdin.read_line`と同じく種類`NotUtf8`の
    /// IOの失敗にする (docs/spec/stdlib.mdの「`Std.Net`」)。
    [spends] fn StreamTakeLine(cx, token: int) -> obj {
        let worker = caller(cx);
        // SAFETY: `StreamTakeBytes`と同じ
        let line = unsafe { cells::take_line(cx.core.shared(), cx.ctx, token, worker) }?;
        line.map_err(|message| {
            Aside::Raise(Raise::Io {
                kind: IO_NOT_UTF8,
                message,
            })
        })
    }

    /// `token`の行の記録を消費し、行を`Bytes`で返す。
    [spends] fn StreamTakeLineBytes(cx, token: int) -> obj {
        let worker = caller(cx);
        // SAFETY: `StreamTakeBytes`と同じ
        Ok(unsafe { cells::take_line_bytes(cx.core.shared(), cx.ctx, token, worker) }?)
    }

    /// `token`の記録を消費して手放す。記録が誤りで終わっていれば、その種類のIOの失敗を起こす。
    [spends] fn StreamFinish(cx, token: int) -> unit {
        // SAFETY: `TaskCx`の約束
        unsafe { finish(cx, token) }
    }

    /// 借りた読み手`stream`を開いたパスを、引用符で囲んだ新しい文字列にする。登録表に触れない。
    [plain] fn StreamSource(cx, stream: obj) -> obj {
        // SAFETY: C1: `cx`はこのworkerのスレッドの`Ctx`である。C2: `stream`は生成したコードが貸す読み手である
        Ok(unsafe { cells::stream_source(cx, stream) }?)
    }
}

#[cfg(all(test, not(miri)))]
mod tasks;

#[cfg(test)]
pub(in crate::rows) mod scripts;
