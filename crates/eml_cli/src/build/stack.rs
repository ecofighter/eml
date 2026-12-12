// 最初のスレッドのスタックを決めるリンクの引数。`eml`自身のリンク (`crates/eml_cli/build.rs`が`include!`する) と、
// 組んだアプリのリンク (`plan.rs`) が同じこの2つを使うので、`eml run`とアプリの最初のスレッドのスタックは同じになる
// (docs/spec/build.mdの「リンクの引数」)。Linuxはリンクでスタックの大きさを決めない。

// ld64の`-stack_size`は16進の値を取る。0x4000000は64 MiBである
pub const MACOS: &str = "-Wl,-stack_size,0x4000000";
// 8 MiBを予約する
pub const WINDOWS: &str = "/STACK:8388608";
