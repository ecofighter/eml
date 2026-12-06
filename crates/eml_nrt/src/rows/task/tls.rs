//! `Std.Tls`の行のうち、プールの仕事の3つの行 (docs/spec/native.mdの「タスク」)。どの行の振る舞いも、VMの`Async`の
//! 命令の腕と同じである (docs/spec/scheduler.mdの「プールの仕事」)。仕事は入力をすべて値で持ち、結果を値で返すので、プールの
//! スレッドはヒープに触れない。接続が信頼する根は、runのdriverの種類から選ぶ。ほかの`Std.Tls`の行は普通のexternの行で
//! ある。
#![allow(unsafe_code)]

use std::any::Any;
use std::panic::{self, AssertUnwindSafe};

use eml_extern::Extern;
use eml_rows::tls::{self, Roots, TlsConn};
use eml_rt::Op;
use eml_sched::cells::{self, CANCELLED, IO_CANCELLED, JobSource, Raise, WOKE};
use eml_sched::error::RunFault;

use super::stream::caller;
use super::{Aside, TaskCx, io_kind};

/// `Std.Tls`の仕事の出どころ。取り出しの行の判別子である。
const TLS_JOB: JobSource = JobSource::Std(Extern::TlsTakeConn as u32);

/// 2つの受け付けの行の仕事が返す値。`Err`を返すのは`submit_client`の仕事だけで、接続の設定の誤りである。
type Answer = Result<TlsConn, String>;

/// 仕事`job`を記録のhostのdriverのプールに出し、tokenを返す。受け付けは取り消しの地点で、投げるなら仕事を走らせずに
/// 落とす (docs/spec/scheduler.mdの「プールの仕事」)。
///
/// # Safety
/// `TaskCx`の約束。
unsafe fn submit<M: eml_rt::Mode>(
    cx: &mut TaskCx<'_, M>,
    job: impl FnOnce() -> Answer + Send + 'static,
) -> Result<i64, Aside> {
    let me = cx.cell()?;
    let worker = caller(cx);
    let op = Op::Job(Box::new(move || answer(job)));
    // SAFETY: driverの借用と`Here`は`cells`の関数にだけ渡す (SM-7)。予算はエントリが先に使った
    let mut driver = unsafe { cx.core.own_driver() }?;
    // SAFETY: 上と同じ
    let here = unsafe { cx.core.here() };
    // SAFETY: C1: `ctx`はこのworkerのスレッドの`Ctx`で、`here`はこのworkerの核のもので、`worker`はヒープの今のworker
    // である。仕事はヒープの語を持たない。C3: 登録表はこのrunのもので、`me`は動いているタスクのセルである。C4: driverは
    // このworkerの核がrunの時計から作ったものか、runに渡されて`Machine::with_driver`の約束を受けたもので、ヒープと
    // driverの寿命はrunの手順が守る
    Ok(unsafe {
        cells::submit_job(
            cx.core.shared(),
            &here,
            cx.ctx,
            driver.as_deref_mut(),
            worker,
            0,
            me,
            TLS_JOB,
            op,
        )
    }?)
}

/// プールのスレッドで仕事を走らせ、結果を箱に入れる。箱はいつも`Result<Answer, String>`を持ち、中身は値か、捕まえた
/// panicの文言である。外のcrateのコード (rustls、OSの検証器) はpanicしうるが、panicはプロセスを終わらせずに、この
/// 操作だけを失敗させる。
fn answer(job: impl FnOnce() -> Answer) -> Box<dyn Any + Send> {
    let result: Result<Answer, String> =
        panic::catch_unwind(AssertUnwindSafe(job)).map_err(|payload| panic_message(&*payload));
    Box::new(result)
}

/// 捕まえたpanicの文言。文を持つのは`&str`と`String`の中身だけである。
fn panic_message(payload: &(dyn Any + Send)) -> String {
    let text = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    match text {
        Some(text) => format!("a job panicked: {text}"),
        None => "a job panicked".into(),
    }
}

task_rows! {
    pub(crate) const TLS_ENTRIES, TLS_MARKS;

    /// サーバーの名前`host`と、信頼するCAのPEM`pem`で、クライアントの接続を作る仕事を出し、tokenを返す。2つの文字列は
    /// 借りるので、写して手放さない。仕事はプールのスレッドで走るので、根はここでrunのdriverの種類から選ぶ
    /// (docs/spec/stdlib.mdの「`Std.Tls`」)。
    [spends] fn TlsSubmitClient(cx, host: obj, pem: obj) -> int {
        // SAFETY: C2: 2つの語は生成したコードが貸す文字列で、写す間生きている
        let (host, pem) = unsafe {
            (
                (*cx.ctx.heap().string(host).map_err(RunFault::from)?).to_owned(),
                (*cx.ctx.heap().string(pem).map_err(RunFault::from)?).to_owned(),
            )
        };
        let roots = Roots::of(cx.drivers);
        // SAFETY: `TaskCx`の約束
        unsafe { submit(cx, move || tls::client_conn(roots, &host, pem.as_bytes())) }
    }

    /// 借りたバイト列`bytes`を接続`conn`に押し込む仕事を出し、tokenを返す。`conn`は消費するので、中身を取り出して箱を
    /// 手放してから出す。記録はヒープの語を持たない。バイト列は借りるので、手放さずに写す。
    [spends] fn TlsSubmitPush(cx, bytes: obj, conn: obj) -> int {
        // SAFETY: C2: `conn`は生成したコードが渡す`Std.Tls.Conn`のただ1つの参照で、`bytes`は生成したコードが貸す
        // `Bytes`である。中身を取り出した箱は、この参照を手放して落とす
        let (c, b) = unsafe {
            let c = cx.ctx.heap().foreign_take::<TlsConn>(conn).map_err(RunFault::from)?;
            cx.ctx.heap_mut().decref(conn).map_err(RunFault::from)?;
            (c, (*cx.ctx.heap().bytes(bytes).map_err(RunFault::from)?).to_vec())
        };
        // SAFETY: `TaskCx`の約束
        unsafe { submit(cx, move || Ok(tls::push_conn(c, b))) }
    }

    /// `token`のプールの仕事の記録を消費し、起こし`wake`で結果を分ける。作った接続は新しい`Std.Tls.Conn`にして返す。
    /// 取り消されたタスクは、値を受ける束縛がないので、ここで値を落として取り消しの失敗を起こす。
    [spends] fn TlsTakeConn(cx, token: int, wake: enum) -> obj {
        let worker = caller(cx);
        // SAFETY: C1は`TaskCx`の約束による。C3: 登録表はこのrunのものである
        let taken = unsafe { cells::take_job(cx.core.shared(), cx.ctx, token, worker) }?;
        if taken.from != TLS_JOB {
            return Err(Aside::internal("an op is taken by another function"));
        }
        let cancelled = match wake {
            WOKE => false,
            CANCELLED => true,
            _ => return Err(Aside::internal("an op is taken with another wake")),
        };
        let outcome = taken.answer::<Result<Answer, String>>()?;
        if cancelled {
            drop(outcome);
            return Err(Aside::Raise(Raise::Io {
                kind: IO_CANCELLED,
                message: "task was cancelled".into(),
            }));
        }
        let raise = match outcome {
            Ok(Ok(Ok(c))) => {
                // SAFETY: 確保するだけで、`Ctx`の持つ語には触れない。`Conn`は`Lin`である
                return Ok(unsafe { cx.ctx.heap_mut() }.alloc_foreign(c, true));
            }
            Ok(Ok(Err(message))) => Raise::Io {
                kind: tls::SETUP_KIND,
                message,
            },
            Ok(Err(panicked)) => {
                let e = std::io::Error::other(panicked);
                Raise::Io {
                    kind: io_kind(&e),
                    message: format!("cannot run TLS: {e}"),
                }
            }
            Err(e) => Raise::Io {
                kind: io_kind(&e),
                message: format!("cannot run TLS: {e}"),
            },
        };
        Err(Aside::Raise(raise))
    }
}

#[cfg(all(test, not(miri)))]
mod tasks;

#[cfg(test)]
mod scripts;
