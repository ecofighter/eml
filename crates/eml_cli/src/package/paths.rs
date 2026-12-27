//! パスの扱い (docs/spec/modules.mdの「パスの扱い」)。場所は字句で決め、同一性だけを`fs::canonicalize`で決める。
//! 表示するパスは書いたパスから字句で作り、正規のパスも絶対パスも出さない。

use std::fs;
use std::path::{Component, Path, PathBuf};

use eml_hir::module_segment;

use super::{Error, MANIFEST};
use crate::fs_provider::{Found, Listings};

/// パスを字句の上で正規化する。`.`を落とし、普通の要素の後の`..`をその要素と一緒に落とす。根の後の`..`は落とし、
/// 相対パスの先頭の`..`は残す。シンボリックリンクは解かない。
pub(super) fn normalize(path: &Path) -> PathBuf {
    let mut parts: Vec<Component<'_>> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match parts.last() {
                Some(Component::Normal(_)) => {
                    parts.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                Some(Component::ParentDir) | None => parts.push(component),
                Some(Component::CurDir) => unreachable!("`.` is never kept"),
            },
            _ => parts.push(component),
        }
    }
    parts.iter().collect()
}

/// 作業ディレクトリに対して絶対にし、字句の上で正規化したパス。
pub(super) fn absolute(path: &Path) -> Result<PathBuf, Error> {
    std::path::absolute(path)
        .map(|path| normalize(&path))
        .map_err(|error| {
            Error::new(format!(
                "cannot read the working directory for `{}`: {error}",
                path.display()
            ))
        })
}

/// 表示するディレクトリ。字句の上で正規化した`path`を`/`で継ぎ、`/`で終える。空のパスは空である。
pub(super) fn shown_dir(path: &Path) -> String {
    let text = slashes(&normalize(path));
    if text.is_empty() || text.ends_with('/') {
        text
    } else {
        format!("{text}/")
    }
}

/// パスを`/`で区切った文字列にする。Windowsの`\`も`/`にする。
pub(super) fn slashes(path: &Path) -> String {
    let text = path.display().to_string();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    }
}

/// 表示するディレクトリ`dir` (`/`で終わるか空) から`levels`段だけ上の表示のディレクトリ。末尾の普通の要素を落とし、
/// 落とせる要素がなければ`..`を足す。
pub(super) fn shown_ancestor(dir: &str, levels: usize) -> String {
    let mut parts: Vec<&str> = dir.split('/').filter(|part| !part.is_empty()).collect();
    let rooted = dir.starts_with('/');
    for _ in 0..levels {
        match parts.last() {
            Some(&last) if last != ".." => {
                parts.pop();
            }
            _ => parts.push(".."),
        }
    }
    let joined = parts.join("/");
    match (rooted, joined.is_empty()) {
        (true, true) => "/".to_string(),
        (true, false) => format!("/{joined}/"),
        (false, true) => String::new(),
        (false, false) => format!("{joined}/"),
    }
}

/// 表示するディレクトリ`dir`に、manifestに書いたパス`written`を字句で継ぐ。絶対パスはそのまま使う。
pub(super) fn shown_join(dir: &str, written: &str) -> String {
    if Path::new(written).is_absolute() {
        shown_dir(Path::new(written))
    } else {
        shown_dir(&Path::new(dir).join(written))
    }
}

/// `base`から`written`の書いた要素を1つずつたどり、ディスクの上の名前と大文字と小文字まで合うかを確かめる。合わない
/// 最初の要素の (書いた名前、ディスクの上の名前) を返す。一覧できないディレクトリとない名前は確かめず、ほかの誤り
/// (読めない、ない) に任せる。`..`は字句の上で1段上る。
pub(super) fn case_mismatch(
    listings: &Listings,
    base: &Path,
    written: &Path,
) -> Option<(String, String)> {
    let mut dir = normalize(base);
    for component in written.components() {
        match component {
            Component::Normal(name) => {
                let name = name.to_str()?;
                if let Ok(listing) = listings.of(&dir)
                    && let Found::DifferentlyCased(actual) = listing.find(name)
                {
                    return Some((name.to_string(), actual.to_string()));
                }
                dir.push(name);
            }
            Component::ParentDir => {
                dir.pop();
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => dir.push(component),
        }
    }
    None
}

/// `dir`がmanifestを持つか。`dir/eml.toml`が普通のファイルで、`dir`の一覧にちょうど`eml.toml`の名前があるときである。
/// 一覧できなければ、当たりのままにする (docs/spec/modules.mdの「manifestの探し方」)。
pub(super) fn has_manifest(listings: &Listings, dir: &Path) -> bool {
    if !fs::metadata(dir.join(MANIFEST)).is_ok_and(|meta| meta.is_file()) {
        return false;
    }
    listings.of(dir).map_or(true, |listing| {
        matches!(listing.find(MANIFEST), Found::Exact)
    })
}

/// ライブラリのディレクトリからの相対パス (`/`区切り) がモジュールのファイルなら、そのモジュールのパスのセグメント。
/// どのセグメントもモジュールの名前で、`.em`で終わるものである。
pub(super) fn module_file(relative: &str) -> Option<Vec<String>> {
    let stem = relative.strip_suffix(".em")?;
    let segments: Vec<String> = stem.split('/').map(str::to_string).collect();
    segments
        .iter()
        .all(|segment| module_segment(segment))
        .then_some(segments)
}
