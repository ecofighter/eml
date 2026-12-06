//! `Std.Net`の19の行 (docs/spec/native.mdの「タスク」)。どの行の振る舞いも、VMの`Async`の命令の腕と同じである
//! (docs/spec/tasks.mdの「操作の記録」)。読み、1行の読み、書き、記録を読む行と消費する行は、VMが`Std.Stream`の行と
//! 1つの腕で動かすのと同じく、`Std.Stream`の行の本体を呼ぶ。新しいハンドルを作る受け付けは、`Std.Stream`の行と
//! 同じく、driverの借用と`Here`を`cells`の受け付けの関数にだけ渡す。
#![allow(unsafe_code)]

use eml_rt::externs::IO_OTHER;
use eml_sched::cells::{self, Made, Raise};

use super::stream::{self, caller, take_made};
use super::{Aside, TaskCx};

/// 待ち受けか接続を受け付ける。受け付けの前に断った引数は、driverの誤りと分けて種類`Other`のIOの失敗にする
/// (docs/spec/stdlib.mdの「`Std.Net`」)。
///
/// # Safety
/// `TaskCx`の約束。`host`は生成したコードが渡す文字列の参照で、呼び出しがその参照を取る。
unsafe fn submit_new<M: eml_rt::Mode>(
    cx: &mut TaskCx<'_, M>,
    host: eml_rt::Word,
    port: i64,
    listen: bool,
) -> Result<i64, Aside> {
    let worker = caller(cx);
    // SAFETY: driverの借用と`Here`は`cells`の関数にだけ渡す (SM-7)。予算はエントリが先に使った
    let mut driver = unsafe { cx.core.own_driver() }?;
    // SAFETY: 上と同じ
    let here = unsafe { cx.core.here() };
    // SAFETY: C1: `ctx`はこのworkerのスレッドの`Ctx`で、`here`はこのworkerの核のもので、`worker`はヒープの今のworker
    // である。C2: `host`は生成したコードが渡す文字列の参照である。C3: 登録表はこのrunのものである。C4: driverはこの
    // workerの核がrunの時計から作ったものか、runに渡されて`Machine::with_driver`の約束を受けたもので、ヒープとdriverの
    // 寿命はrunの手順が守る
    let submitted = unsafe {
        let (shared, ctx, driver) = (cx.core.shared(), &mut *cx.ctx, driver.as_deref_mut());
        if listen {
            cells::submit_listen(shared, &here, ctx, driver, worker, 0, host, port)
        } else {
            cells::submit_connect(shared, &here, ctx, driver, worker, 0, host, port)
        }
    }?;
    submitted.map_err(|message| {
        Aside::Raise(Raise::Io {
            kind: IO_OTHER,
            message,
        })
    })
}

/// `stream`の書きの向きを閉じる操作か、`on`のとおりにNagleのアルゴリズムを切り替える操作を受け付け、tokenを返す。
/// ストリームの参照は記録に移る。
///
/// # Safety
/// `TaskCx`の約束。`stream`は生成したコードが渡すストリームの参照である。
unsafe fn submit_control<M: eml_rt::Mode>(
    cx: &mut TaskCx<'_, M>,
    on: Option<bool>,
    stream: eml_rt::Word,
) -> Result<i64, Aside> {
    let worker = caller(cx);
    // SAFETY: `submit_new`と同じ
    let mut driver = unsafe { cx.core.own_driver() }?;
    // SAFETY: 上と同じ
    let here = unsafe { cx.core.here() };
    // SAFETY: `submit_new`と同じ。C2: `stream`は生成したコードが渡すストリームの参照である
    Ok(unsafe {
        cells::submit_control(
            cx.core.shared(),
            &here,
            cx.ctx,
            driver.as_deref_mut(),
            worker,
            0,
            on,
            stream,
        )
    }?)
}

task_rows! {
    pub(crate) const NET_ENTRIES, NET_MARKS;

    /// `host`の`port`で待ち受ける操作を、呼んだタスクのI/Oのhostのdriverに受け付けて、tokenを返す。
    [spends] fn NetSubmitListen(cx, host: obj, port: int) -> int {
        // SAFETY: `TaskCx`の約束。`host`は生成したコードが渡す文字列の参照である
        unsafe { submit_new(cx, host, port, true) }
    }

    /// リスナー`listener`で1つ受ける操作を受け付け、tokenを返す。リスナーの参照は記録に移る。
    [spends] fn NetSubmitAccept(cx, listener: obj) -> int {
        let worker = caller(cx);
        // SAFETY: `submit_new`と同じ
        let mut driver = unsafe { cx.core.own_driver() }?;
        // SAFETY: 上と同じ
        let here = unsafe { cx.core.here() };
        // SAFETY: `submit_new`と同じ。C2: `listener`は生成したコードが渡すリスナーの参照である
        Ok(unsafe {
            cells::submit_accept(
                cx.core.shared(),
                &here,
                cx.ctx,
                driver.as_deref_mut(),
                worker,
                0,
                listener,
            )
        }?)
    }

    /// `host`の`port`へ接続する操作を受け付け、tokenを返す。
    [spends] fn NetSubmitConnect(cx, host: obj, port: int) -> int {
        // SAFETY: `NetSubmitListen`と同じ
        unsafe { submit_new(cx, host, port, false) }
    }

    /// `stream`から`buf`の空きへ読む操作を受け付け、tokenを返す。2つの参照は記録に移る。
    [spends] fn NetSubmitRead(cx, buf: obj, stream: obj) -> int {
        // SAFETY: `TaskCx`の約束。2つの語は`StreamSubmitRead`の引数と同じ形である
        unsafe { stream::body::StreamSubmitRead(cx, buf, stream) }
    }

    /// `stream`から1行を読む操作を受け付け、tokenを返す。ストリームの参照は記録に移る。
    [spends] fn NetSubmitReadLine(cx, stream: obj) -> int {
        // SAFETY: `NetSubmitRead`と同じ
        unsafe { stream::body::StreamSubmitReadLine(cx, stream) }
    }

    /// `buf`をすべて`stream`へ書く操作を受け付け、tokenを返す。2つの参照は記録に移る。
    [spends] fn NetSubmitWrite(cx, buf: obj, stream: obj) -> int {
        // SAFETY: `NetSubmitRead`と同じ
        unsafe { stream::body::StreamSubmitWrite(cx, buf, stream) }
    }

    /// 借りた`token`の終わった受けの記録から、受け付けに渡したリスナーを移し出す。
    [spends] fn NetOpListener(cx, token: int) -> obj {
        // SAFETY: `TaskCx`の約束
        unsafe { stream::body::StreamOpReader(cx, token) }
    }

    /// 借りた`token`の終わった記録から、受け付けに渡したストリームを移し出す。
    [spends] fn NetOpStream(cx, token: int) -> obj {
        // SAFETY: `TaskCx`の約束
        unsafe { stream::body::StreamOpReader(cx, token) }
    }

    /// 借りた`token`の終わった記録の結果の番号。
    [spends] fn NetOpOutcome(cx, token: int) -> int {
        // SAFETY: `TaskCx`の約束
        unsafe { stream::body::StreamOpOutcome(cx, token) }
    }

    /// 借りた`token`の記録が終わっているか。
    [spends] fn NetOpDone(cx, token: int) -> enum {
        let worker = caller(cx);
        let done = cx.core.shared().lock().op_done(token, worker)?;
        Ok(i64::from(done))
    }

    /// `token`の待ち受けの記録を消費し、作ったリスナーを返す。
    [spends] fn NetTakeListener(cx, token: int) -> obj {
        // SAFETY: `TaskCx`の約束
        unsafe { take_made(cx, token, Made::Listener) }
    }

    /// `token`の受けか接続の記録を消費し、作ったストリームを返す。
    [spends] fn NetTakeStream(cx, token: int) -> obj {
        // SAFETY: `TaskCx`の約束
        unsafe { take_made(cx, token, Made::Stream) }
    }

    /// `token`の読みか書きの記録を消費し、その`Bytes`を返す。
    [spends] fn NetTakeBytes(cx, token: int) -> obj {
        // SAFETY: `TaskCx`の約束
        unsafe { stream::body::StreamTakeBytes(cx, token) }
    }

    /// `token`の行の記録を消費し、行の文字列を返す。UTF-8でない行は種類`NotUtf8`のIOの失敗にする。
    [spends] fn NetTakeLine(cx, token: int) -> obj {
        // SAFETY: `TaskCx`の約束
        unsafe { stream::body::StreamTakeLine(cx, token) }
    }

    /// `token`の記録を消費して手放す。記録が誤りで終わっていれば、その種類のIOの失敗を起こす。
    [spends] fn NetFinish(cx, token: int) -> unit {
        // SAFETY: `TaskCx`の約束
        unsafe { stream::finish(cx, token) }
    }

    /// 借りたリスナーの待ち受けるポート。登録表に触れない。
    [plain] fn NetLocalPort(cx, listener: obj) -> int {
        // SAFETY: C1: `cx`はこのworkerのスレッドの`Ctx`である。C2: `listener`は生成したコードが貸すリスナーである
        Ok(unsafe { cells::local_port(cx, listener) }?)
    }

    /// 借りたストリームの相手の番地の新しい文字列。登録表に触れない。
    [plain] fn NetPeerAddr(cx, stream: obj) -> obj {
        // SAFETY: C1: `cx`はこのworkerのスレッドの`Ctx`である。C2: `stream`は生成したコードが貸すストリームである
        Ok(unsafe { cells::peer_addr(cx, stream) }?)
    }

    /// `stream`の書きの向きを閉じる操作を受け付け、tokenを返す。ストリームの参照は記録に移る。
    [spends] fn NetSubmitShutdownWrite(cx, stream: obj) -> int {
        // SAFETY: `TaskCx`の約束。`stream`は生成したコードが渡すストリームの参照である
        unsafe { submit_control(cx, None, stream) }
    }

    /// `on`のとおりにNagleのアルゴリズムを切り替える操作を受け付け、tokenを返す。ストリームの参照は記録に移る。
    [spends] fn NetSubmitSetNodelay(cx, on: enum, stream: obj) -> int {
        // SAFETY: `NetSubmitShutdownWrite`と同じ
        unsafe { submit_control(cx, Some(on != 0), stream) }
    }
}

#[cfg(all(test, not(miri)))]
mod tasks;

#[cfg(test)]
mod scripts;
