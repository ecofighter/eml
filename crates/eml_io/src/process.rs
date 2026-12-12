//! Cの`main`から始まるプロセスの状態。Rustの実行時の始まりがしてemlが頼ることを、組んだアプリの始まりで代わりに行う
//! (docs/spec/native.mdの「アプリの始まり」)。`unsafe`の呼び出しは`adopt`のunixの定義の中だけに置く。

#![allow(unsafe_code)]

/// 閉じた標準の記述子0、1、2に`/dev/null`を開き、SIGPIPEを無視にする。Rustの`main`の前に実行時がするのと同じで、
/// 何度呼んでもよい。Windowsでは何もしない。
#[cfg(unix)]
pub fn adopt() {
    for fd in 0..=2 {
        // SAFETY: `F_GETFD`は記述子の表を読むだけである
        let closed = unsafe { libc::fcntl(fd, libc::F_GETFD) } == -1
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::EBADF);
        // 開いた記述子は閉じた番号のうち最も小さいものになるので、0から順に埋める。開けなければ番号は閉じたままで、
        // 後で開くファイルがその番号を取る。記憶の安全には関わらないので、プロセスは止めない
        // (docs/spec/native.mdの「アプリの始まり」)
        if closed {
            // SAFETY: パスはNULで終わる文字列のリテラルで、`open`はそれを読むだけである
            unsafe { libc::open(c"/dev/null".as_ptr(), libc::O_RDWR) };
        }
    }
    // Cの`main`の下ではSIGPIPEは既定の動作のままで、閉じたpipeへの書きがプロセスを終わらせる
    // (docs/spec/object-model.mdの「子のプロセス」)
    // SAFETY: 無視の動作はハンドラを持たず、どのスレッドから入れてもよい
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
}

/// 標準の記述子とSIGPIPEはOSごとのもので、Windowsにはこの2つがない。
#[cfg(not(unix))]
pub fn adopt() {}

#[cfg(all(test, unix))]
mod tests {
    use super::adopt;

    #[test]
    fn adopt_leaves_sigpipe_ignored_and_the_standard_descriptors_open() {
        adopt();
        adopt();
        // SAFETY: `sigaction`は整数とポインタだけの構造体なので、零で埋めてよい。新しい動作を渡さず、今の動作を読むだけである
        let mut old: libc::sigaction = unsafe { std::mem::zeroed() };
        assert_eq!(
            unsafe { libc::sigaction(libc::SIGPIPE, std::ptr::null(), &mut old) },
            0
        );
        assert_eq!(old.sa_sigaction, libc::SIG_IGN);
        for fd in 0..=2 {
            // SAFETY: `F_GETFD`は記述子の表を読むだけである
            assert_ne!(unsafe { libc::fcntl(fd, libc::F_GETFD) }, -1);
        }
    }
}
