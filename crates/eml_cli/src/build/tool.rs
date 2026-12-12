//! リンカのプログラムを実行するファイルに決める。OSで分かれる`cfg`は`eml build`の部品の中でこのファイルだけにある。

use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};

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
