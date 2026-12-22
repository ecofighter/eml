//! 一時ディレクトリ。`eml build`がobjectを置き、`--front`がフロントエンドの要求と出力の3つのファイルを置く
//! (docs/spec/build.mdの「コマンド」、docs/spec/seam.mdの「`--front`」)。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// ほかの利用者が読めないように作り、手放すときに中身ごと消す一時ディレクトリ。名前は`{prefix}-{pid}-{nanos}`で、
/// 同じ名前があれば`-{n}`を足す。
pub(crate) struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    /// 作れなければ、最後に作ろうとしたディレクトリとその誤りを返す。
    pub(crate) fn new(prefix: &str) -> Result<Scratch, (PathBuf, io::Error)> {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let mut counter = 0;
        loop {
            let name = match counter {
                0 => format!("{prefix}-{pid}-{nanos}"),
                _ => format!("{prefix}-{pid}-{nanos}-{counter}"),
            };
            let dir = base.join(name);
            match private_dir(&dir) {
                Ok(()) => return Ok(Scratch { dir }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists && counter < 100 => {
                    counter += 1;
                }
                Err(error) => return Err((dir, error)),
            }
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

// Unixでは持ち主だけが読み書きできる0700で作る。Windowsでは一時ディレクトリの既定のACLのままにする
#[cfg(unix)]
fn private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(dir)
}

#[cfg(not(unix))]
fn private_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir(dir)
}
