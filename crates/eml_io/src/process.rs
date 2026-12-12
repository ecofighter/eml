//! Cの`main`から始まるプロセスの状態。Rustの実行時の始まりがしてemlが頼ることを、組んだアプリの始まりで代わりに行う
//! (docs/spec/native.mdの「アプリの始まり」)。テストの外の`unsafe`の呼び出しは、`adopt`のunixの定義の中だけに置く。

#![allow(unsafe_code)]

use std::io;

/// SIGPIPEを無視にし、閉じた標準の記述子0、1、2に`/dev/null`を開く。Rustの`main`の前に実行時がするのと同じで、
/// 何度呼んでもよい。閉じた記述子をその番号の`/dev/null`で埋められなければ、誤りを返す。そのまま続けると、後で
/// 開くファイルやpipeが標準の番号を取り、標準出力に書いたものがそこへ行くためである。Windowsでは何もしない。
#[cfg(unix)]
pub fn adopt() -> io::Result<()> {
    // Cの`main`の下ではSIGPIPEは既定の動作のままで、閉じたpipeへの書きがプロセスを終わらせる
    // (docs/spec/object-model.mdの「子のプロセス」)
    // SAFETY: 無視の動作はハンドラを持たず、どのスレッドから入れてもよい
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    for fd in 0..=2 {
        // SAFETY: `F_GETFD`は記述子の表を読むだけである
        let closed = unsafe { libc::fcntl(fd, libc::F_GETFD) } == -1
            && io::Error::last_os_error().raw_os_error() == Some(libc::EBADF);
        if !closed {
            continue;
        }
        // 開いた記述子は閉じた番号のうち最も小さいものになるので、0から順に埋め、最初の失敗で止める。ほかの
        // スレッドが先にその番号を取ったときも、違う番号を受け取るので失敗にする
        // SAFETY: パスはNULで終わる文字列のリテラルで、`open`はそれを読むだけである
        let opened = unsafe { libc::open(c"/dev/null".as_ptr(), libc::O_RDWR) };
        if opened == -1 {
            let error = io::Error::last_os_error();
            return Err(io::Error::new(
                error.kind(),
                format!("cannot open /dev/null as the standard descriptor {fd}: {error}"),
            ));
        }
        if opened != fd {
            // SAFETY: `opened`はこの関数が開いた記述子で、ほかの誰も持たない
            unsafe { libc::close(opened) };
            return Err(io::Error::other(format!(
                "cannot open /dev/null as the standard descriptor {fd}: it opened as {opened}"
            )));
        }
    }
    Ok(())
}

/// 標準の記述子とSIGPIPEはOSごとのもので、Windowsにはこの2つがない。
#[cfg(not(unix))]
pub fn adopt() -> io::Result<()> {
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use std::process::{Command, Stdio};

    use super::adopt;

    /// これがあればテストは子として本体を流す。
    const CHILD: &str = "EML_IO_ADOPT_CHILD";

    /// 子の中では`body`を流す。親では、同じテストだけを流す子を起こし、子が成功したことを確かめる。`adopt`が変える
    /// 記述子とシグナルの動作はプロセス全体のものなので、テストのプロセスでは変えない。
    fn in_child(path: &str, body: impl FnOnce()) {
        if std::env::var_os(CHILD).is_some() {
            body();
            return;
        }
        // libtestのテストの道はcrateの名前を含まない
        let name = path.strip_prefix("eml_io::").expect("a path in eml_io");
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", name, "--nocapture", "--test-threads=1"])
            .env(CHILD, "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // ほかのテストが作るパイプの端を受け継がないよう、`SPAWN_LOCK`の中で起動する
        // (driver/tests/abort.rsの`in_child`と同じ)
        let spawning = eml_heap::SPAWN_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let child = command.spawn().unwrap();
        let out = child.wait_with_output().unwrap();
        drop(spawning);
        assert!(
            out.status.success(),
            "the child failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn set_sigpipe(action: libc::sighandler_t) {
        // SAFETY: 既定の動作と無視の動作はハンドラを持たない
        unsafe { libc::signal(libc::SIGPIPE, action) };
    }

    fn sigpipe() -> libc::sighandler_t {
        // SAFETY: `sigaction`は整数とポインタだけの構造体なので、零で埋めてよい。新しい動作を渡さず、今の動作を読むだけである
        let mut old: libc::sigaction = unsafe { std::mem::zeroed() };
        assert_eq!(
            unsafe { libc::sigaction(libc::SIGPIPE, std::ptr::null(), &mut old) },
            0
        );
        old.sa_sigaction
    }

    fn is_open(fd: libc::c_int) -> bool {
        // SAFETY: `F_GETFD`は記述子の表を読むだけである
        unsafe { libc::fcntl(fd, libc::F_GETFD) != -1 }
    }

    /// `fd`が開いているファイルが`/dev/null`か。
    fn is_dev_null(fd: libc::c_int) -> bool {
        // SAFETY: `stat`は整数だけの構造体なので、零で埋めてよい。`fstat`と`stat`は渡した構造体に書くだけである
        let (mut opened, mut null): (libc::stat, libc::stat) =
            unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
        unsafe {
            assert_eq!(libc::fstat(fd, &mut opened), 0);
            assert_eq!(libc::stat(c"/dev/null".as_ptr(), &mut null), 0);
        }
        (opened.st_dev, opened.st_ino) == (null.st_dev, null.st_ino)
    }

    fn close(fd: libc::c_int) {
        // SAFETY: 子のテストの本体だけが呼び、閉じた後でその番号の記述子を使う値はない
        assert_eq!(unsafe { libc::close(fd) }, 0);
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri はプロセスを起こせない")]
    fn adopt_fills_a_closed_descriptor_and_ignores_sigpipe() {
        in_child(
            concat!(
                module_path!(),
                "::adopt_fills_a_closed_descriptor_and_ignores_sigpipe"
            ),
            || {
                // Cの`main`の下と同じ状態にする
                set_sigpipe(libc::SIG_DFL);
                close(0);
                adopt().unwrap();
                assert_eq!(sigpipe(), libc::SIG_IGN);
                assert!(is_open(0) && is_dev_null(0));
                // 2回目は何も変えない
                adopt().unwrap();
                assert!(is_dev_null(0));
            },
        );
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri はプロセスを起こせない")]
    fn adopt_refuses_when_it_cannot_fill_a_descriptor() {
        in_child(
            concat!(
                module_path!(),
                "::adopt_refuses_when_it_cannot_fill_a_descriptor"
            ),
            || {
                // 開ける記述子の数を0にして、`/dev/null`を開けなくする
                // SAFETY: `rlimit`は整数だけの構造体で、`getrlimit`と`setrlimit`はそれを読み書きするだけである
                let mut limit: libc::rlimit = unsafe { std::mem::zeroed() };
                assert_eq!(
                    unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) },
                    0
                );
                let saved = limit;
                close(0);
                limit.rlim_cur = 0;
                assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) }, 0);
                let result = adopt();
                assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &saved) }, 0);
                let error = result.unwrap_err();
                assert!(
                    error
                        .to_string()
                        .starts_with("cannot open /dev/null as the standard descriptor 0: "),
                    "{error}"
                );
                // 埋められなかった番号は閉じたままで、ほかの番号を開いたまま残さない
                assert!(!is_open(0));
                assert_eq!(sigpipe(), libc::SIG_IGN);
            },
        );
    }
}
