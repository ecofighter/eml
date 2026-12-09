//! `Drop` がプロセスを止める道のテスト。テストのバイナリを子として起こし、子の中で driver を落とす。Miri はプロセスを
//! 起こせないので、Miri では流さない (docs/implementation/testing.md の「核の Miri」)。

use std::io;
use std::process::{Command, Stdio};

use eml_heap::{IoDriver, Op, RawBuf};

use super::super::HELD_ABORT;
use super::super::backend::{Cancel, Hold};
use super::fake::Reply;
use super::{buf, driver, listen, pending};

/// これがあればテストは子として driver を落とす。
const CHILD: &str = "EML_IO_ABORT_CHILD";

/// 子の中では `body` を流す。親では、同じテストだけを流す子を起こし、子が文言を書いて止まったことを確かめる。
fn in_child(path: &str, body: impl FnOnce()) {
    if std::env::var_os(CHILD).is_some() {
        body();
        return;
    }
    // libtest のテストの道は crate の名前を含まない
    let name = path.strip_prefix("eml_io::").expect("a path in eml_io");
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", name, "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // ほかのテストが作るパイプの端を受け継がないよう、`SPAWN_LOCK`の中で起動する。子が終わるまで持つのは、
    // 受け継いだ端の写しを、閉じたかを確かめるテストに見せないためである (fake.rsの`os_pipe`)
    let spawning = eml_heap::SPAWN_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let child = command.spawn().unwrap();
    let out = child.wait_with_output().unwrap();
    drop(spawning);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the child did not abort: {stderr}");
    assert!(stderr.contains(HELD_ABORT), "{stderr}");
}

/// OS が貸した buffer に書きうる読みを1つ出した driver。
fn holding(data: &mut [u8]) -> super::super::Driver<super::fake::Fake> {
    let mut driver = driver();
    let h = listen(&mut driver);
    driver.backend.script(1, [Reply::Pending(Hold::Memory)]);
    let buf: RawBuf = buf(data);
    pending(driver.submit(1, Op::Read { handle: h, buf }));
    driver
}

#[test]
#[cfg_attr(miri, ignore = "Miri はプロセスを起こせない")]
fn a_broken_driver_with_a_held_op_aborts_on_drop() {
    in_child(
        concat!(
            module_path!(),
            "::a_broken_driver_with_a_held_op_aborts_on_drop"
        ),
        || {
            let mut data = [0u8; 4];
            let mut driver = holding(&mut data);
            driver.backend.wait_error = Some(io::Error::other("the poller failed"));
            assert!(driver.wait(None).is_err());
            // 壊れた driver も落とすときに取り消しを出して終わりを読む。待ちが失敗し続けるので止まる
            driver.backend.cancels.push_back(Ok(Cancel::Pending));
            driver.backend.wait_error = Some(io::Error::other("the poller failed"));
            drop(driver);
        },
    );
}

#[test]
#[cfg_attr(miri, ignore = "Miri はプロセスを起こせない")]
fn a_held_op_past_the_limit_aborts_on_drop() {
    in_child(
        concat!(module_path!(), "::a_held_op_past_the_limit_aborts_on_drop"),
        || {
            let mut data = [0u8; 4];
            let mut driver = holding(&mut data);
            // 取り消しの終わりが届かないので、偽の時計が `HELD_LIMIT` を越える
            driver.backend.cancels.push_back(Ok(Cancel::Pending));
            drop(driver);
        },
    );
}

#[test]
#[cfg_attr(miri, ignore = "Miri はプロセスを起こせない")]
fn a_refused_cancel_with_no_end_aborts_on_drop() {
    in_child(
        concat!(
            module_path!(),
            "::a_refused_cancel_with_no_end_aborts_on_drop"
        ),
        || {
            let mut data = [0u8; 4];
            let mut driver = holding(&mut data);
            driver
                .backend
                .cancels
                .push_back(Err(io::Error::other("refused")));
            driver.cancel(1);
            // 断られた欄には落とすときにもう1度取り消しを出す。終わりの event は届かない
            driver.backend.cancels.push_back(Ok(Cancel::Pending));
            drop(driver);
        },
    );
}
