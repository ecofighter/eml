//! `eml_vm`の`io`のテストのうち、ネイティブのコードで書き直したもの。`Std.Exec`のテストの子と、子のpipeを別のworkerの
//! タスクが使うテストである。`Exec`のテストはテストのバイナリを`--exact io::child_main`で起こし直すので、このファイルの
//! 名前とテストのパスは元と同じである。テストは元と同じ名前と期待する値を持つ
//! (docs/implementation/testing.mdの「`eml_native` の検証」)。JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]
use std::sync::Arc;

use eml_cabi::Linked;
use eml_nrt::{Finished, RunConfig};
use eml_sched::config::Sched;
use eml_sched::driver::Clock;
use eml_sched::{Control, Limits};
use eml_test_support::execute_native;

use crate::common::native::Shared;

/// これがあればテストのバイナリは`Std.Exec`のテストの子として`child_main`の動きをする。中身はその動きの名前である。
const EXEC_CHILD: &str = "EML_VM_EXEC_CHILD";

/// `Std.Exec`のテストの子。テストのバイナリをこのテストだけで起こし直して使う。変数がなければすぐ戻る。libtestは
/// 子の標準出力に自分の行も書くので、親は子の書いた行だけを探す。
#[test]
fn child_main() {
    use std::io::{Read, Write};

    let Some(mode) = std::env::var_os(EXEC_CHILD) else {
        return;
    };
    match mode.to_str() {
        Some("count") => {
            let mut input = Vec::new();
            std::io::stdin().read_to_end(&mut input).unwrap();
            println!("child read {}", input.len());
            std::io::stdout().flush().unwrap();
            std::process::exit(0);
        }
        Some("exit7") => std::process::exit(7),
        // 親がkillするまで眠る。親がkillしそこねても、いつかは終わる
        Some("hold") => {
            std::thread::sleep(std::time::Duration::from_secs(10));
            std::process::exit(0);
        }
        _ => panic!("unknown child mode {mode:?}"),
    }
}

/// `src`の後ろに、`Std.Exec`のテストの子を動き`mode`で起動する`Cmd`を返す関数`child`を置く。`src`は`Proc`を
/// importする。
fn with_exec_child(src: &str) -> String {
    let exe = std::env::current_exe().unwrap();
    let exe = exe.to_str().unwrap();
    format!(
        "{src}\
child : String -> Cmd
child mode = Proc.env \"{EXEC_CHILD}\" mode `\\{{exe ()}} --exact io::child_main --nocapture --test-threads=1`
exe : Unit -> String
exe () = r#\"{exe}\"#
"
    )
}

/// 子を起こす`src`を、本物の時計の検査モードで、workerを`workers`個まで持ち、方針`sched`で流す。Hostは本物の環境を
/// 受け継ぐ`StdHost`である。標準出力とrunの結果を返す。
fn run_exec(src: &str, workers: usize, sched: Sched) -> (String, Finished) {
    let control = Arc::new(Control::new(Limits {
        workers,
        ..Limits::default()
    }));
    let out = Shared::default();
    let host = eml_rt::StdHost::new(
        Box::new(out.clone()),
        Box::new(std::io::sink()),
        std::env::temp_dir(),
        eml_rt::Buffering::Block,
    );
    let config = RunConfig::default()
        .with_clock(Clock::Real)
        .with_debug_heap(true)
        .with_sched(sched)
        .with_control(control);
    let finished = execute_native(
        &eml_test_support::lir(&with_exec_child(src)),
        &Linked::default(),
        &config,
        eml_rt::HostRef::new(Arc::new(host)),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    (out.contents(), finished)
}

/// worker 0が起動した子のpipeの端を、ほかのworkerに置いたタスクが使う。端は縛らずに子が持ち、最初に操作を出した
/// workerのdriverが取り込む (docs/spec/vm.mdの「時計と driver」)。
#[test]
fn a_child_pipe_is_adopted_by_another_worker() {
    let src = "\
import Async (Async)
import Async
import Exec
import Proc
import Stream
import String
writer : Stream.Writer -> Unit -> <IO, Async> Unit
writer w () =
  let w = Stream.write \"hello\\n\" w
  Stream.close_writer w
reader : Stream.Reader -> Unit -> <IO, Async> String
reader r () =
  let (text, r) = Stream.read_all r
  Stream.close r
  text
main : Unit -> <IO, Panic, Async> Unit
main () =
  let c = Exec.spawn (child \"count\")
  let (w, c) = Exec.stdin c
  let (r, c) = Exec.stdout c
  let t = Async.start (writer w)
  let u = Async.start (reader r)
  Async.await t
  let text = Async.await u
  println \"read 6: \\{show (String.contains \"child read 6\" text)}\"
  println \"exit \\{show (Exec.wait c)}\"
";
    let (out, finished) = run_exec(src, 4, Sched::Sequential);
    assert_eq!(out, "read 6: True\nexit 0\n");
    assert!(finished.placed_tasks >= 2, "{finished:?}");
}
