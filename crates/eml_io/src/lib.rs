//! `eml_heap::IoDriver`の実装 (docs/spec/io.mdの「時計とdriver」)。本物の時計で待ち、OSのI/Oを行う`RealDriver`と、
//! 仮想の時計と仮想のネットワークで決定的に進む`TestDriver`を持つ。driverは実行系の`Clock`が選ぶ。`RealDriver`は、
//! OSを呼ばない核とOSごとのbackendからなる (docs/implementation/architecture.mdの「`eml_io`の内部」)。
//! シグナルのハンドラが鳴らす自己パイプ`Doorbell`と、そのハンドラ (`interrupt`)、物理メモリの大きさ (`physical_memory`) と、組んだアプリの始まりでプロセスの状態を整える`process::adopt`も持つ。

#![deny(unsafe_code)]

mod clock;
mod doorbell;
mod driver;
mod flag;
mod hosts;
pub mod interrupt;
mod mask;
mod memory;
pub mod process;
mod real;
mod sys;
mod test;
mod threads;
#[cfg(test)]
mod trust;

pub use clock::{Clock, Made, Timebase};
pub use doorbell::Doorbell;
pub use hosts::{script_host, stdio_host};
pub use mask::{Masked, Unmasked, spawn_masked, spawn_scoped_masked};
pub use memory::physical_memory;
pub use real::RealDriver;
pub use test::TestDriver;
pub use threads::{Thread, Threads, scope as thread_scope};
