//! ネイティブのコードが呼ぶ実行系。エントリ、エントリのstub、致命的な誤りの道 (docs/spec/native.md の「エントリ」) と、
//! 実行の駆動 (docs/spec/native.md の「実行の始めと終わり」) を持つ。
#![deny(unsafe_code)]

pub mod abi;
mod arch;
mod c;
mod census;
mod closures;
pub mod constants;
mod effects;
mod enter;
mod entries;
mod exec;
mod gate;
pub mod gui;
mod heap;
pub mod image;
mod limits;
pub mod loads;
pub mod mode;
mod par;
pub mod process;
pub mod rows;
pub mod run;
mod services;
pub mod session;
mod stack;
pub mod tls;
mod trace;
#[cfg(test)]
mod trust;
pub mod worker;

pub use arch::{JmpBuf, SUPPORTED};
#[doc(hidden)]
pub use eml_heap as __rt;
// `IoDriver`は`run::run`の公開のシグネチャの型である。JITのホストはこれを通して名指し、`eml_heap`に依存しない
pub use eml_heap::{HostRef, IoDriver};
pub use eml_sched::config::{CompileMode, Finished, RunConfig, RunStats, Seat};
pub use eml_sched::error::{RunFault, RuntimeError};
pub use enter::{
    FATAL_FAULT, FATAL_PANICKED, FATAL_RECORDED, Fatal, Raise, Thunk, detached, eml_enter,
    eml_fatal,
};
pub use entries::{Class, Entry, Kind};
pub use services::{eml_rt_failed, eml_rt_safepoint};

// 関数の値のエントリ (docs/spec/native.md の「関数の値」)
pub use closures::eml_rt_pap;
// 生成したコードがフレームに置く`par`の記録の大きさ (docs/spec/native.mdの「`par`」)
pub use par::PAR_RECORD_BYTES;

/// 生成したコードが呼べるすべてのエントリ。
pub fn entries<M: eml_heap::Mode>() -> impl Iterator<Item = &'static Entry> {
    [
        enter::ENTRIES::<M>(),
        services::SERVICES::<M>(),
        heap::HEAP::<M>(),
        rows::sync::SYNC_ENTRIES::<M>(),
        rows::ROWS::<M>(),
        rows::task::atomic::ATOMIC_ENTRIES::<M>(),
        rows::region::REGION_ENTRIES::<M>(),
        rows::task::async_::ASYNC_ENTRIES::<M>(),
        rows::task::chan::CHAN_ENTRIES::<M>(),
        rows::task::stream::STREAM_ENTRIES::<M>(),
        rows::task::exec::EXEC_ENTRIES::<M>(),
        rows::task::net::NET_ENTRIES::<M>(),
        rows::task::tls::TLS_ENTRIES::<M>(),
        rows::task::gui::GUI_ENTRIES::<M>(),
        effects::EFFECTS::<M>(),
        closures::CLOSURES::<M>(),
        c::C::<M>(),
        par::PAR::<M>(),
    ]
    .into_iter()
    .flat_map(|table| table.iter())
}
