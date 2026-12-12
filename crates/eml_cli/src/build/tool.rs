//! リンカを探して動かし、objectを置く一時ディレクトリを作る。OSで分かれる`cfg`は`eml build`の部品の中でこのファイルだけに
//! ある。

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eml_clink::Os;

use super::{Error, Target};

/// 起動するリンカ。`program`はあるファイルで、起動するときに探し直さない。`env`はリンカに足す環境変数である。
#[derive(Debug)]
pub struct SystemLinker {
    pub program: PathBuf,
    pub env: Vec<(OsString, OsString)>,
}

impl SystemLinker {
    /// `target`のリンカを決める (docs/spec/build.mdの「リンカ」)。`chosen`は`--linker`の値である。Unixでは
    /// `chosen`か`cc`を`PATH`で探す。Windowsでは`chosen`か、Visual Studioの`link.exe`か、`PATH`の`lld-link`である。
    /// Windowsでは、Visual Studioのツールが見つかれば、どのリンカにもその環境変数 (`LIB`、`PATH`、`INCLUDE`) を渡す。
    pub fn find(target: Target, chosen: Option<&Path>) -> Result<SystemLinker, Error> {
        let path = std::env::var_os("PATH");
        let search = |name: &Path| resolve(name, path.as_deref());
        let windows = target.os() == Os::Windows;
        let (msvc, env) = match windows.then(msvc).flatten() {
            Some((program, env)) => (Some(program).filter(|program| program.is_file()), env),
            None => (None, Vec::new()),
        };
        let program = match chosen {
            Some(name) => search(name).ok_or_else(|| Error::NoLinker {
                name: Some(name.to_path_buf()),
            }),
            None if windows => msvc
                .or_else(|| search(Path::new("lld-link")))
                .ok_or(Error::NoLinker { name: None }),
            None => search(Path::new("cc")).ok_or_else(|| Error::NoLinker {
                name: Some(PathBuf::from("cc")),
            }),
        }?;
        Ok(SystemLinker { program, env })
    }

    /// リンカを`args`で動かす。リンカの標準出力と標準エラーは1つのパイプで受け、別のスレッドが出た順にemlの
    /// 標準エラーへ書く。出力に`eml_abi_`があれば、失敗の誤りにABIの違いの注を付ける (docs/spec/build.mdの
    /// 「リンカ」「誤りと終了コード」)。
    pub fn run(&self, args: &[OsString]) -> Result<(), Error> {
        let program = self.program.clone();
        let cannot_run = |error| Error::RunLinker {
            program: program.clone(),
            error,
        };
        let (reader, writer) = io::pipe().map_err(cannot_run)?;
        let mut command = Command::new(&self.program);
        command
            .args(args)
            .envs(self.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::null())
            .stdout(writer.try_clone().map_err(cannot_run)?)
            .stderr(writer);
        let mut child = command.spawn().map_err(cannot_run)?;
        // `command`がパイプの書く側を持ったままだと、リンカが終わっても読む側が終わりを受け取らない
        drop(command);
        let (sender, seen) = mpsc::channel();
        // 読むのは別のスレッドで、待つのはこのスレッドである。リンカが残した子が書く側を持ち続けても、
        // リンカが終わった後は長く待たない
        let reading = std::thread::Builder::new().spawn(move || {
            let _ = sender.send(copy_to_stderr(reader));
        });
        if let Err(error) = reading {
            let _ = child.kill();
            let _ = child.wait();
            return Err(cannot_run(error));
        }
        let status = child.wait().map_err(cannot_run)?;
        // 成功しても、リンカの警告を書き終えるまで少し待つ
        let abi = seen.recv_timeout(OUTPUT_GRACE).unwrap_or(false);
        if status.success() {
            return Ok(());
        }
        Err(Error::LinkerFailed {
            program,
            code: status.code(),
            abi,
        })
    }
}

/// リンカが終わった後に、その出力の終わりを待つ時間。
const OUTPUT_GRACE: Duration = Duration::from_secs(1);

const ABI_MARK: &[u8] = b"eml_abi_";

// パイプの終わりまで読んでemlの標準エラーに書き、`eml_abi_`が現れたかを返す。読んだものは持たず、塊の境をまたぐ
// 印を見つけるのに要る末尾だけを残す
fn copy_to_stderr(mut reader: io::PipeReader) -> bool {
    let mut found = false;
    let mut window = Vec::with_capacity(8192 + ABI_MARK.len());
    let mut buffer = [0; 8192];
    let mut stderr = io::stderr();
    loop {
        let n = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let _ = stderr.write_all(&buffer[..n]);
        window.extend_from_slice(&buffer[..n]);
        found |= window.windows(ABI_MARK.len()).any(|part| part == ABI_MARK);
        let keep = window.len().min(ABI_MARK.len() - 1);
        window.drain(..window.len() - keep);
    }
    found
}

// Visual Studioの`link.exe`と、それを動かすのに要る環境変数。見つからなければ`None`である
#[cfg(windows)]
fn msvc() -> Option<(PathBuf, Vec<(OsString, OsString)>)> {
    let tool = find_msvc_tools::find_tool("x86_64-pc-windows-msvc", "link.exe")?;
    let env = tool.env().into_iter().cloned().collect();
    Some((tool.path().to_path_buf(), env))
}

#[cfg(not(windows))]
fn msvc() -> Option<(PathBuf, Vec<(OsString, OsString)>)> {
    None
}

/// objectを置く一時ディレクトリ。ほかの利用者が読めないように作り、手放すときに中身ごと消す
/// (docs/spec/build.mdの「コマンド」)。
pub(crate) struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    /// 作れなければ、最後に作ろうとしたディレクトリを`Error::Write`で返す。
    pub(crate) fn new() -> Result<Scratch, Error> {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let mut counter = 0;
        loop {
            let name = match counter {
                0 => format!("eml-build-{pid}-{nanos}"),
                _ => format!("eml-build-{pid}-{nanos}-{counter}"),
            };
            let dir = base.join(name);
            match private_dir(&dir) {
                Ok(()) => return Ok(Scratch { dir }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists && counter < 100 => {
                    counter += 1;
                }
                Err(error) => return Err(Error::Write { path: dir, error }),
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

#[cfg(unix)]
fn private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(dir)
}

#[cfg(not(unix))]
fn private_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir(dir)
}

/// `name`を、起動するファイルに決める (docs/spec/build.mdの「リンカ」)。パスの区切りかドライブの接頭辞を含む
/// `name`はそのファイルで、なければ`None`である。ほかの`name`は、`path` (`PATH`の値) の空でないディレクトリを
/// 順に探し、最初に見つかった普通のファイルにする。Unixでは実行の許可があるファイルだけを数え、Windowsでは
/// `name`の次に`name.exe`を試す。起動するときに探し直さないので、返したファイルがそのまま起動するプログラムになる。
pub fn resolve(name: &Path, path: Option<&OsStr>) -> Option<PathBuf> {
    if is_path(name) {
        return name.is_file().then(|| name.to_path_buf());
    }
    let path = path?;
    std::env::split_paths(path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .flat_map(|dir| candidates(name).map(move |file| dir.join(file)))
        .find(|file| runnable(file))
}

// Windowsの`C:link.exe`は区切りを持たないが、ドライブCの作業ディレクトリから見たパスである。`PATH`のディレクトリに
// つなぐとディレクトリが置き換わるので、探す名前にしない
fn is_path(name: &Path) -> bool {
    let separator = name
        .as_os_str()
        .to_string_lossy()
        .chars()
        .any(std::path::is_separator);
    let prefix = matches!(name.components().next(), Some(Component::Prefix(_)));
    separator || prefix
}

fn candidates(name: &Path) -> impl Iterator<Item = OsString> {
    let plain = name.as_os_str().to_owned();
    let suffix = std::env::consts::EXE_SUFFIX;
    let mut exe = plain.clone();
    exe.push(suffix);
    std::iter::once(plain).chain((!suffix.is_empty()).then_some(exe))
}

#[cfg(unix)]
fn runnable(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn runnable(file: &Path) -> bool {
    file.is_file()
}

#[cfg(test)]
mod tests {
    use super::is_path;
    use std::path::Path;

    #[test]
    fn a_name_with_a_separator_or_a_drive_is_a_path() {
        assert!(!is_path(Path::new("cc")));
        assert!(is_path(Path::new("./cc")));
        assert!(is_path(Path::new("/usr/bin/cc")));
        // Unixでは`:`も`\`も名前の文字である
        assert_eq!(is_path(Path::new("C:link.exe")), cfg!(windows));
        assert_eq!(is_path(Path::new(r"bin\link.exe")), cfg!(windows));
    }
}
