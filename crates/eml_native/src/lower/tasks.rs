//! エントリの呼び出しに下ろすタスクの行 (docs/spec/native.mdの「タスク」)。
use eml_extern::Extern;

/// 呼ぶ行として下ろすタスクの行。`Std.Atomic.new`と、ランタイムのエントリを持つ`Std.Async`の33の行と`Std.Chan`の
/// 6つの行である。どれもほかの呼ぶ行と同じく、引数を行の引数のReprで作り、`eml_x_<Variant>`を1回呼ぶ。預かる引数にも
/// 下ろしの規則はない。預かる印は型の検査だけが読み、消費する引数の参照はほかの消費する引数と同じく行へ移り、借りる引数は
/// 呼んだ側が持ったままである (docs/spec/declarations.mdの「`extern`」)。ここにないタスクの行は`rows::lowering`が
/// `None`で、`unsupported`が断る (docs/spec/native.mdの「断る形」)。`Par`の行はexternの文にならず、`Call::Par`として
/// 下ろす (docs/spec/native.mdの「`par`」)。
pub const TASK: &[Extern] = &[
    Extern::AtomicNew,
    Extern::AsyncStartRaw,
    Extern::AsyncRootStart,
    Extern::AsyncRootResult,
    Extern::AsyncFinishOk,
    Extern::AsyncFinishIo,
    Extern::AsyncFinishPanic,
    Extern::AsyncTaskCell,
    Extern::AsyncTakeResult,
    Extern::AsyncDetach,
    Extern::AsyncPark,
    Extern::AsyncReady,
    Extern::AsyncParkTime,
    Extern::AsyncParkDrain,
    Extern::AsyncParkSend,
    Extern::AsyncParkRecv,
    Extern::AsyncParkIo,
    Extern::AsyncParkIoUntil,
    Extern::AsyncOpReady,
    Extern::AsyncParkSignal,
    Extern::AsyncCancelRaw,
    Extern::AsyncStartInRaw,
    Extern::AsyncOpenScope,
    Extern::AsyncCloseScope,
    Extern::AsyncLeaveScope,
    Extern::AsyncCancelScopeRaw,
    Extern::AsyncFailScopeIo,
    Extern::AsyncFailScopePanic,
    Extern::AsyncCancelPoint,
    Extern::AsyncSpendBudget,
    Extern::AsyncShieldEnter,
    Extern::AsyncShieldLeave,
    Extern::AsyncClaimScope,
    Extern::AsyncCancelMembers,
    Extern::ChanNewRaw,
    Extern::ChanReserveSend,
    Extern::ChanPushRaw,
    Extern::ChanReserveRecv,
    Extern::ChanPopRaw,
    Extern::ChanCloseRaw,
];
