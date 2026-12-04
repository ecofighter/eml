//! タスクの行のエントリ (docs/spec/native.mdの「行の下ろし方」)。VMはタスクの行を`Async`の命令で動かすので、
//! `eml_rows`の一覧`extern_rows!`はその本体を持たない。ネイティブのエントリはここに書く。

pub(crate) mod atomic;
