//! タスクの行のエントリ (docs/spec/native.mdの「タスク」)。タスクの行はスケジューラに触れるので、`rows/sync.rs`の
//! 一覧には置かず、下のmoduleごとの一覧に`rows!`で書く。ここには、その本体が受け取る`TaskCx`と、エントリが`Err`を始末する
//! `aside`を置く。
#![allow(unsafe_code)]

use eml_heap::{Ctx, Fault, Mode, Raised, Word};
use eml_sched::cells::{CellFault, CellRef, Raise};
use eml_sched::core::WorkerCore;
use eml_sched::driver::DriverKind;
use eml_sched::error::{CodeAt, RunFault};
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
    /// runのdriverの出どころ。`ExecSpawnRaw`は、テストのdriverではdriverに触れる前に断る
    /// (docs/spec/stdlib.mdの「`std.Exec`」)。
    pub(crate) drivers: DriverKind,
    /// このworkerの`Worker.marked`。forkの行が`worker::mark_roots`に渡す (docs/spec/object-model.mdの「セッションの根」)。
    pub(crate) marked: &'a mut usize,
}

impl<M: Mode> TaskCx<'_, M> {
    /// 動いているタスクのセル。タスクの項の外で呼ぶと内部の誤りである。根の項と仕事の項は`Async`の
    /// 操作をしない (docs/spec/tasks.mdの「`Async`のタスク」)。
    pub(crate) fn cell(&self) -> Result<CellRef, Aside> {
        match self.cur.kind {
            Running::Task(cell) => Ok(cell),
            Running::Root(_) | Running::Job(_) => {
                Err(Aside::internal("an Async operation runs outside a task"))
            }
        }
    }
}

/// driverの誤りの種類を`IOErrorKind`のタグにする。最初の5つの種類のうちI/Oの4つだけを出す
/// (docs/spec/stdlib.mdの「`std.Net`」)。
pub(crate) fn io_kind(e: &std::io::Error) -> i64 {
    use eml_heap::externs::{IO_NOT_AVAILABLE, IO_NOT_FOUND, IO_OTHER, IO_PERMISSION_DENIED};
    match e.kind() {
        std::io::ErrorKind::NotFound => IO_NOT_FOUND,
        std::io::ErrorKind::PermissionDenied => IO_PERMISSION_DENIED,
        std::io::ErrorKind::Unsupported => IO_NOT_AVAILABLE,
        _ => IO_OTHER,
    }
}

/// 本体が値を返さないで終わる理由。`Fault`はrunの誤りか、生成したコードに渡すfaultで、`Raise`はタスクの失敗を
/// 今のタスクで起こし直すものである。`Carried`は仕事の底が運んだpanicで、メッセージの語の参照を1つ持ち、
/// 最初に上げた位置とともに今の項で上げ直す (docs/spec/native.mdの「タスク」)。本体は`TaskCx`でworkerの構造体の
/// 欄を借りているので、語を置くのはその借用が終わった後の`aside`である。
pub(crate) enum Aside {
    Fault(RunFault),
    Raise(Raise),
    Carried { message: Word, at: Option<CodeAt> },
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
/// externのfaultを`ctx`に置き、IOの失敗は`Fault::Raised`として置き、panicはメッセージの文字列を作って置く。運んだ
/// panicは、その語を位置とともに置く。どれも生成したコードが呼び出しの後で見つけて上げる。ほかの誤りはworkerの
/// 構造体に記録し、致命的な誤りの道へ進む。
///
/// # Safety
/// `worker::record`と`worker::park_panic`の約束のうち、`ctx.runtime()`についてのものを守る。`ctx`は失敗を置いていない。
/// `Aside::Carried`のメッセージは、この`ctx`のヒープの生きている文字列で、その参照は`aside`へ移る。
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
        Aside::Carried { message, at } if faults => {
            // SAFETY: 呼ぶ側の約束。語の参照はworkerの構造体へ移る
            unsafe { worker::park_carried(ctx, message, at, None) };
            Ok(())
        }
        // SAFETY: 呼ぶ側の約束
        Aside::Fault(fault) => Err(unsafe { worker::record(ctx, fault, None) }),
        // 失敗しない行の運んだpanicの語は手放さない。runはここで終わり、語はそのヒープとともに消える
        Aside::Raise(_) | Aside::Carried { .. } => Err(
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

    /// 予算を使う行は、エントリを持つタスクの行のうち、`std.Atomic`の4つの行と、登録表のセルにもchannelにも触れない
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
        // タスクの行は、行の一覧の展開とは別に、行の名前で決める。`job_cell`と`chan_cell`は番号の語を写すだけの同期の行である
        // (docs/spec/tasks.mdの「`Async`のタスク」)
        const MODULES: [&str; 6] = [
            "std.Async.",
            "std.Chan.",
            "std.Atomic.",
            "std.Net.",
            "std.Stream.",
            "std.Exec.",
        ];
        const NAMED: [Extern; 8] = [
            Extern::TlsSubmitClient,
            Extern::TlsSubmitPush,
            Extern::TlsTakeConn,
            Extern::GuiWantRaw,
            Extern::GuiOpenUiRaw,
            Extern::GuiPokeRaw,
            Extern::GuiAbandonRaw,
            Extern::GuiIsGuiTaskRaw,
        ];
        let is_task_row = |row: Extern| {
            let name = row.row().name;
            NAMED.contains(&row)
                || (MODULES.iter().any(|module| name.starts_with(module))
                    && !matches!(row, Extern::AsyncJobCell | Extern::ChanToCell))
        };
        let entries: Vec<&str> = crate::entries::<crate::mode::Fast>()
            .map(|e| e.symbol)
            .collect();
        let mut expected: Vec<(Extern, bool)> = Extern::ALL
            .iter()
            .filter(|&&row| {
                is_task_row(row) && entries.contains(&format!("eml_x_{row:?}").as_str())
            })
            .map(|&row| {
                let atomic = row.row().name.starts_with("std.Atomic.");
                (row, !atomic && !NO_REGISTRY.contains(&row))
            })
            .collect();
        expected.sort_by_key(|&(row, _)| row as usize);
        assert_eq!(marks, expected);
        assert_eq!(marks.iter().filter(|&&(_, spends)| spends).count(), 83);
    }
}
