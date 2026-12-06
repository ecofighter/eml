//! タスクの行のエントリ (docs/spec/native.mdの「タスク」)。VMはタスクの行を`Async`の命令で動かすので、
//! `eml_rows`の一覧`extern_rows!`はその本体を持たない。ネイティブのエントリは、ここの`task_rows!`で書く。
#![allow(unsafe_code)]

use eml_rt::{Ctx, Fault, Mode, Raised};
use eml_sched::cells::{CellFault, CellRef, Raise};
use eml_sched::core::WorkerCore;
use eml_sched::driver::DriverKind;
use eml_sched::error::RunFault;
use eml_sched::policy::Standard;

use crate::enter::Fatal;
use crate::worker::{self, Current, Running};

/// タスクの行の本体が受け取るもの。項を動かすworkerの核と`Ctx`と、動いている項の冷たい状態である。
///
/// 本体は`unsafe fn`で、呼ぶ側は次を約束する。`ctx`は呼ぶworkerのスレッド自身の`Ctx`で、`core`はそのworkerの核、
/// `cur`はループが開いた今の項について`NativeExec::enter`が書いた`Current`である。`ctx`のヒープの今のworkerは
/// その項のIDである。引数の語は、生成したコードがその行の仮引数のReprで渡すもので、`eml_sched::cells`のC2を
/// 項のIDの下で守る。行が借りると書かない限り、呼び出しがその参照を取る (docs/spec/lir.mdの「extern の借用」)。
pub(crate) struct TaskCx<'a, M: Mode> {
    pub(crate) core: &'a mut WorkerCore<Standard>,
    pub(crate) ctx: &'a mut Ctx<M>,
    pub(crate) cur: &'a mut Current,
    /// 印`[spends]`の行で、エントリが本体の前に呼んだ`WorkerCore::spend`の答え。ほかの行では偽である。stdが譲りに
    /// 変える答えを持つ行は、この答えが真のときにも同じ答えを返す (docs/spec/native.mdの「タスク」)。
    pub(crate) spent: bool,
    /// runのdriverの出どころ。`ExecSpawnRaw`は、VMと同じく、テストのdriverではdriverに触れる前に断る
    /// (docs/spec/stdlib.mdの「`Std.Exec`」)。
    pub(crate) drivers: DriverKind,
}

impl<M: Mode> TaskCx<'_, M> {
    /// 動いているタスクのセル。タスクの項の外で呼ぶと内部の誤りである。VMと同じく、根の項と仕事の項は`Async`の
    /// 操作をしない (docs/spec/tasks.mdの「`Async` のタスク」)。
    pub(crate) fn cell(&self) -> Result<CellRef, Aside> {
        match self.cur.kind {
            Running::Task(cell) => Ok(cell),
            Running::Root(_) | Running::Job(_) => {
                Err(Aside::internal("an Async operation runs outside a task"))
            }
        }
    }
}

/// driverの誤りの種類を`IOErrorKind`のタグにする。VMの腕と同じく、最初の5つの種類のうちI/Oの4つだけを出す
/// (docs/spec/stdlib.mdの「`Std.Net`」)。
pub(crate) fn io_kind(e: &std::io::Error) -> i64 {
    use eml_rt::externs::{IO_NOT_AVAILABLE, IO_NOT_FOUND, IO_OTHER, IO_PERMISSION_DENIED};
    match e.kind() {
        std::io::ErrorKind::NotFound => IO_NOT_FOUND,
        std::io::ErrorKind::PermissionDenied => IO_PERMISSION_DENIED,
        std::io::ErrorKind::Unsupported => IO_NOT_AVAILABLE,
        _ => IO_OTHER,
    }
}

/// 本体が値を返さないで終わる理由。`Fault`はrunの誤りか、生成したコードに渡すfaultで、`Raise`はタスクの失敗を
/// 今のタスクで起こし直すものである。
pub(crate) enum Aside {
    Fault(RunFault),
    Raise(Raise),
}

impl Aside {
    pub(crate) fn internal(what: &'static str) -> Aside {
        Aside::Fault(RunFault::Internal(what))
    }
}

impl From<RunFault> for Aside {
    fn from(fault: RunFault) -> Aside {
        Aside::Fault(fault)
    }
}

impl From<CellFault> for Aside {
    fn from(fault: CellFault) -> Aside {
        Aside::Fault(fault.into())
    }
}

impl From<Fault> for Aside {
    fn from(fault: Fault) -> Aside {
        Aside::Fault(fault.into())
    }
}

/// 本体が`Err`で返したときのエントリの始末 (docs/spec/native.mdの「タスク」)。失敗する行 (`faults`) では、
/// externのfaultを`ctx`に置き、IOの失敗は`Fault::Raised`として置き、panicはメッセージの文字列を作って置く。
/// どれも生成したコードが呼び出しの後で見つけて上げる。ほかの誤りはworkerの構造体に記録し、致命的な誤りの道へ進む。
///
/// # Safety
/// `worker::record`と`worker::park_panic`の約束のうち、`ctx.runtime()`についてのものを守る。`ctx`は失敗を置いていない。
pub(crate) unsafe fn aside<M: Mode>(
    ctx: &mut Ctx<M>,
    aside: Aside,
    faults: bool,
) -> Result<(), Fatal> {
    match aside {
        Aside::Fault(RunFault::Extern(fault)) if faults => {
            let previous = ctx.set_fault(fault);
            debug_assert!(previous.is_none(), "a fault was already parked");
            Ok(())
        }
        Aside::Raise(Raise::Io { kind, message }) if faults => {
            let previous = ctx.set_fault(Fault::Raised(Box::new(Raised {
                kind,
                message: message.into_boxed_str(),
            })));
            debug_assert!(previous.is_none(), "a fault was already parked");
            Ok(())
        }
        Aside::Raise(Raise::Panic(message)) if faults => {
            // 失敗したタスクの文言はセルがRustの文字列で持っていたので、今のworkerで新しい文字列を作る
            // (docs/spec/tasks.mdの「`Async` のタスク」)
            let message = ctx.fresh_string(&message);
            // SAFETY: 呼ぶ側の約束。文字列は今このヒープに作り、その参照をworkerの構造体へ渡す
            unsafe { worker::park_panic(ctx, message) };
            Ok(())
        }
        // SAFETY: 呼ぶ側の約束
        Aside::Fault(fault) => Err(unsafe { worker::record(ctx, fault, None) }),
        Aside::Raise(_) => Err(
            // SAFETY: 呼ぶ側の約束
            unsafe {
                worker::record(
                    ctx,
                    RunFault::Internal("a row that cannot fail raises"),
                    None,
                )
            },
        ),
    }
}

/// 本体の結果のRustの型。`unit`の行の本体は`()`を返し、ほかの行はエントリと同じ型を返す。
macro_rules! body_ty {
    (unit) => {
        ()
    };
    ($t:tt) => {
        $crate::__ty!($t)
    };
}

/// タスクの行の一覧の展開 (docs/spec/native.mdの「タスク」)。行は`extern_rows!`の行と同じく
/// `fn Variant(cx, a: kind, ..) -> kind { body }`と書き、頭に印を1つまで付ける。印`[spends]`の行は予算を使い、
/// 印`[plain]`の行は`Ctx`だけを受け取る。展開は、行ごとにmodule `body`の本体`unsafe fn Variant(cx, ..) ->
/// Result<_, Aside>`と、それを呼ぶ`shim`のエントリ`eml_x_Variant`とその記述子の行を作る。一覧の頭の2つ目の名前では、
/// 行ごとに予算を使うかを並べた印の表を作る。本体の`cx`は、`[plain]`の行では`&mut Ctx<M>`、ほかの行では
/// `&mut TaskCx<M>`である。エントリは、`[plain]`でない行では`ctx.runtime`の後ろのworkerから`TaskCx`を作る。
/// `[spends]`の行では本体の前に`WorkerCore::spend`を1回呼び、その答えを`TaskCx::spent`に置く。印は行にあるので、
/// 速いコードも検査のコードも同じ行で予算を使う (docs/spec/scheduler.mdの「操作の予算」)。
macro_rules! task_rows {
    (@cx plain $M:ident) => {
        &mut $crate::__rt::Ctx<$M>
    };
    (@cx $($mark:ident)? ; $M:ident) => {
        &mut $crate::rows::task::TaskCx<'_, $M>
    };
    (@cx $mark:ident $M:ident) => {
        task_rows!(@cx $mark ; $M)
    };
    (@cx $M:ident) => {
        task_rows!(@cx ; $M)
    };
    (@answer plain $ctx:ident $name:ident ($($p:ident),*)) => {
        // SAFETY: 本体は`ctx`だけを読み、workerの構造体を読まない。生成したコードは、行の仮引数のReprで語を渡す
        // (docs/spec/lir.mdの「extern の借用」)
        unsafe { body::$name($ctx $(, $p)*) }
    };
    (@answer $($mark:ident)? ; $ctx:ident $name:ident ($($p:ident),*)) => {{
        // SAFETY: 行のエントリは、`ctx.runtime()`が生きている`Worker`を指し、呼び出しの間ほかの誰もそれに触れない
        // ときだけ呼ぶ (docs/spec/native.mdの「実行の始めと終わり」)
        let (worker, ctx) = unsafe { $crate::worker::split($ctx) };
        // 印`[spends]`の行は、driverを借りる前に予算を使う。`ExecSpawnRaw`は登録表に触れないので印を持たず、予算を
        // 使わずにpipeのためにdriverを借りる (docs/spec/native.mdの「タスク」)
        let spent = task_rows!(@spend $($mark)? worker);
        let mut cx = $crate::rows::task::TaskCx {
            core: &mut worker.core,
            ctx,
            cur: &mut worker.cur,
            spent,
            drivers: worker.drivers,
        };
        // SAFETY: 行のエントリを呼ぶのは`NativeExec::enter`が入ったコードだけなので、`cx`はこのworkerの核と`Ctx`と、
        // ループが開いた項の`Current`である。生成したコードは、行の仮引数のReprで語を渡す
        // (docs/spec/lir.mdの「extern の借用」)
        unsafe { body::$name(&mut cx $(, $p)*) }
    }};
    (@answer $mark:ident $ctx:ident $name:ident ($($p:ident),*)) => {
        task_rows!(@answer $mark ; $ctx $name ($($p),*))
    };
    (@answer $ctx:ident $name:ident ($($p:ident),*)) => {
        task_rows!(@answer ; $ctx $name ($($p),*))
    };
    (@spend spends $worker:ident) => {
        $worker.core.spend()
    };
    (@spend $worker:ident) => {
        false
    };
    (@spends spends) => {
        true
    };
    (@spends $($mark:ident)?) => {
        false
    };
    (
        $vis:vis const $table:ident, $marks:ident;
        $(
            $(#[$m:meta])*
            $([$mark:ident])? fn $name:ident($cx:ident $(, $p:ident : $t:tt)* $(,)?) -> $r:tt $body:block
        )*
    ) => {
        /// 行の本体。エントリと、Miriで流す行の筋書きが呼ぶ。
        #[allow(non_snake_case)]
        pub(crate) mod body {
            #[allow(unused_imports)]
            use super::*;

            $(
                $(#[$m])*
                ///
                /// # Safety
                /// `TaskCx`の文書の約束を守る。`[plain]`の行では、そのうち`ctx`についての約束を守る。
                #[allow(unused_variables)]
                pub(crate) unsafe fn $name<M: $crate::__rt::Mode>(
                    $cx: task_rows!(@cx $($mark)? M)
                    $(, $p: $crate::__ty!($t))*
                ) -> ::std::result::Result<body_ty!($r), $crate::rows::task::Aside> $body
            )*
        }

        /// 行と、その行が予算を使うか。一覧の印から作る。読むのはテストだけである。
        #[cfg(test)]
        $vis const $marks: &[(::eml_extern::Extern, bool)] = &[
            $((::eml_extern::Extern::$name, task_rows!(@spends $($mark)?)),)*
        ];

        $crate::entries! {
            $vis const $table = "eml_x_";

            $(
                #[allow(non_snake_case)]
                $vis shim[Row] fn $name(ctx $(, $p: $t)*) -> $r {
                    let answer = task_rows!(@answer $($mark)? ctx $name ($($p),*));
                    match answer {
                        Ok(value) => Ok(entry_value!($r, value)),
                        Err(aside) => {
                            // SAFETY: 行のエントリは、`ctx.runtime()`が生きている`Worker`を指し、呼び出しの間ほかの誰も
                            // それに触れないときだけ呼ぶ (docs/spec/native.mdの「実行の始めと終わり」)。
                            // 生成したコードは、失敗を置いたまま行を呼ばない
                            unsafe {
                                $crate::rows::task::aside(
                                    ctx,
                                    aside,
                                    const { ::eml_extern::Extern::$name.row().faults },
                                )
                            }
                            .map(|()| placeholder!($r))
                        }
                    }
                }
            )*
        }
    };
}

pub(crate) mod async_;
pub(crate) mod atomic;
pub(crate) mod chan;
pub(crate) mod exec;
pub(crate) mod gui;
pub(crate) mod net;
pub(crate) mod stream;
pub(crate) mod tls;

#[cfg(test)]
mod tests {
    use eml_extern::Extern;

    /// 予算を使う行は、エントリを持つタスクの行のうち、`Std.Atomic`の4つの行と、登録表のセルにもchannelにも触れない
    /// 14の行を除いたものである。行の一覧の印の表は、エントリを持つタスクの行をどれも1回ずつ持ち、この規則のとおりに
    /// 印を付ける (docs/spec/native.mdの「タスク」)。
    #[test]
    fn the_spending_marks_are_runtime_mds_list() {
        // 終わり方を`Current`に預けるだけの3つの行と、借りたハンドルを読むだけの行と、子とストリームとリスナーの物体
        // だけを読み書きする8つの行と、登録表に触れずに子を起こす`ExecSpawnRaw`と、メインのスレッドのGUIの枠だけを読む
        // `GuiIsGuiTaskRaw`
        const NO_REGISTRY: [Extern; 14] = [
            Extern::AsyncFinishOk,
            Extern::AsyncFinishIo,
            Extern::AsyncFinishPanic,
            Extern::AsyncTaskCell,
            Extern::StreamSource,
            Extern::ExecSpawnRaw,
            Extern::ExecStdin,
            Extern::ExecStdout,
            Extern::ExecStderr,
            Extern::ExecStageCount,
            Extern::ExecReap,
            Extern::NetLocalPort,
            Extern::NetPeerAddr,
            Extern::GuiIsGuiTaskRaw,
        ];
        let mut marks: Vec<(Extern, bool)> = [
            super::atomic::ATOMIC_MARKS,
            super::async_::ASYNC_MARKS,
            super::chan::CHAN_MARKS,
            super::stream::STREAM_MARKS,
            super::exec::EXEC_MARKS,
            super::net::NET_MARKS,
            super::tls::TLS_MARKS,
            super::gui::GUI_MARKS,
        ]
        .into_iter()
        .flatten()
        .copied()
        .collect();
        marks.sort_by_key(|&(row, _)| row as usize);
        let entries: Vec<&str> = crate::entries::<crate::mode::Fast>()
            .map(|e| e.symbol)
            .collect();
        let mut expected: Vec<(Extern, bool)> = Extern::ALL
            .iter()
            .filter(|row| row.is_async() && entries.contains(&format!("eml_x_{row:?}").as_str()))
            .map(|&row| {
                let atomic = row.row().name.starts_with("Std.Atomic.");
                (row, !atomic && !NO_REGISTRY.contains(&row))
            })
            .collect();
        expected.sort_by_key(|&(row, _)| row as usize);
        assert_eq!(marks, expected);
        assert_eq!(marks.iter().filter(|&&(_, spends)| spends).count(), 83);
    }
}
