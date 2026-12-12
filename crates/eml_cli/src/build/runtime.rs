//! 実行系のライブラリを探して確かめる (docs/spec/build.mdの「実行系のディレクトリ」「manifest」)。

use std::ffi::OsStr;
use std::io;
use std::path::{Component, Path, PathBuf};

use super::{Error, Target, Variant};

/// 実行系のディレクトリ。`env` (`EML_RUNTIME_DIR`の値) が空でなければその値で、なければ`exe`のディレクトリから
/// 見た`../lib/eml/runtime`である。`exe`はemlの実行ファイルで、シンボリックリンクを解いた場所 (`canonicalize`の
/// 結果) を渡す。Windowsの`\\?\`の付いたパスは、ここで普通のパスにする (`plain`)。`eml build`の規則はこの関数が
/// すべてなので、テストも同じ関数で実行系のディレクトリを求める。
pub fn runtime_dir(exe: &Path, env: Option<&OsStr>) -> PathBuf {
    match env {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => {
            let exe = plain(exe);
            let bin = exe.parent().unwrap_or(Path::new(""));
            bin.join("..").join("lib").join("eml").join("runtime")
        }
    }
}

/// 確かめた実行系のライブラリ。
#[derive(Debug)]
pub struct Runtime {
    /// 変種のディレクトリ。
    pub dir: PathBuf,
    pub manifest: Manifest,
    /// アーカイブの絶対パス。相対のパスがリンカのオプションに読まれないように、絶対にする。
    pub archive: PathBuf,
}

impl Runtime {
    /// このemlの実行系のディレクトリから、`variant`のライブラリを開く。
    pub fn locate(variant: Variant) -> Result<Runtime, Error> {
        let exe = std::env::current_exe()
            .and_then(std::fs::canonicalize)
            .map_err(Error::CurrentExe)?;
        let env = std::env::var_os("EML_RUNTIME_DIR");
        Runtime::open(&runtime_dir(&exe, env.as_deref()), variant)
    }

    /// 実行系のディレクトリ`dir`から`variant`のライブラリを開き、manifestをこのemlと比べる。比べる順は`format`、
    /// `target`、`variant`、`abi`である。
    pub fn open(dir: &Path, variant: Variant) -> Result<Runtime, Error> {
        let missing = || Error::NoRuntime {
            variant,
            dir: dir.to_path_buf(),
        };
        let variant_dir = dir.join(variant.name());
        let path = variant_dir.join("manifest");
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(missing()),
            Err(error) => return Err(Error::Read { path, error }),
        };
        let manifest = Manifest::parse(&bytes).map_err(|line| Error::Malformed {
            path: path.clone(),
            line,
        })?;
        let host = Target::HOST.ok_or(Error::Unsupported)?;
        let expected = [
            ("format", "1"),
            ("target", host.triple()),
            ("variant", variant.name()),
            ("abi", eml_runtime::abi::ID),
        ];
        let found = [
            &manifest.format,
            &manifest.target,
            &manifest.variant,
            &manifest.abi,
        ];
        for ((key, expected), found) in expected.into_iter().zip(found) {
            if found != expected {
                return Err(Error::Mismatch {
                    dir: variant_dir,
                    key,
                    found: found.clone(),
                    expected: expected.to_owned(),
                });
            }
        }
        let archive =
            std::path::absolute(variant_dir.join(&manifest.archive)).map_err(|error| {
                Error::Read {
                    path: variant_dir.join(&manifest.archive),
                    error,
                }
            })?;
        if !archive.is_file() {
            return Err(missing());
        }
        Ok(Runtime {
            dir: variant_dir,
            manifest,
            archive,
        })
    }
}

/// 実行系のライブラリのmanifest。UTF-8で、どの行も`キー 値`をLFで終える。`format`、`target`、`variant`、`abi`、
/// `archive`の5行がこの順に1回ずつ並び、その後に0行以上の`link`の行が続く。
#[derive(Debug, PartialEq, Eq)]
pub struct Manifest {
    pub format: String,
    pub target: String,
    pub variant: String,
    pub abi: String,
    /// manifestのディレクトリから見た相対のパス。
    pub archive: String,
    /// リンクの引数。1行が1つの引数で、並びがリンクの順である。
    pub links: Vec<String>,
}

const HEADER: [&str; 5] = ["format", "target", "variant", "abi", "archive"];

impl Manifest {
    /// manifestを読む。形が違えば、最初に違う行の番号 (1から数える) を返す。行が足りなければ、足りない最初の行の
    /// 番号である。値の意味は確かめない。
    pub fn parse(bytes: &[u8]) -> Result<Manifest, usize> {
        let mut lines = Vec::new();
        let mut rest = bytes;
        while !rest.is_empty() {
            let number = lines.len() + 1;
            let end = rest.iter().position(|&b| b == b'\n').ok_or(number)?;
            let line = std::str::from_utf8(&rest[..end]).map_err(|_| number)?;
            let (key, value) = line.split_once(' ').ok_or(number)?;
            // 値はそのままリンカの引数1つになる。前後の空白や制御文字 (CRLFのCRを含む) を残すと、見つからない
            // ファイルの名前としてリンカに渡るので、形の誤りにする
            let edge = |c: Option<char>| c.is_none_or(char::is_whitespace);
            if edge(value.chars().next())
                || edge(value.chars().next_back())
                || value.chars().any(char::is_control)
            {
                return Err(number);
            }
            lines.push((key, value));
            rest = &rest[end + 1..];
        }
        let header = |index: usize| match lines.get(index) {
            Some(&(key, value)) if key == HEADER[index] => Ok(value.to_owned()),
            _ => Err(index + 1),
        };
        let (format, target, variant, abi, archive) =
            (header(0)?, header(1)?, header(2)?, header(3)?, header(4)?);
        // アーカイブのパスは、manifestのディレクトリから見た相対のパスである。根やドライブを持つパスは、ディレクトリに
        // つなぐとディレクトリを置き換えるので断る。`..`は断らない (docs/spec/build.mdの「manifest」)。
        // ファイルの名前はELFのリンクで`-Wl,--exclude-libs,{名前}`になり、`-Wl,`は`,`で、`--exclude-libs`は`,`と
        // `:`で区切るので、この2つの文字も断る
        let rooted = Path::new(&archive)
            .components()
            .any(|part| matches!(part, Component::Prefix(_) | Component::RootDir));
        if rooted || archive.contains([',', ':']) {
            return Err(HEADER.len());
        }
        let mut links = Vec::new();
        for (index, &(key, value)) in lines.iter().enumerate().skip(HEADER.len()) {
            if key != "link" {
                return Err(index + 1);
            }
            links.push(value.to_owned());
        }
        Ok(Manifest {
            format,
            target,
            variant,
            abi,
            archive,
            links,
        })
    }
}

/// Windowsの`canonicalize`が返す`\\?\`の付いたパス (verbatim) を、同じ場所を指す普通のパスにする。リンカと
/// 誤りの表示に、そのまま渡せる形にするためである。普通のパスにすると意味の変わるパスと、それ以外のパスは、
/// そのまま返す。文字列だけを見るので、どのOSでも同じに動く。
pub(crate) fn plain(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    // `root`は普通のパスの根の部分、`body`はその後ろである
    let (root, body) = if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        // `\\server\share\`までを根にする
        let mut split = rest.splitn(3, '\\');
        match (split.next(), split.next(), split.next()) {
            (Some(server), Some(share), body) if !server.is_empty() && !share.is_empty() => {
                (format!(r"\\{server}\{share}\"), body.unwrap_or(""))
            }
            _ => return path.to_path_buf(),
        }
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || &bytes[1..3] != br":\" {
            return path.to_path_buf();
        }
        (rest[..3].to_owned(), &rest[3..])
    } else {
        return path.to_path_buf();
    };
    // 普通のパスはMAX_PATHを超えられず、`/`を区切りに読み、`..`をたどり、各部分の末尾の`.`と空白を落とし、装置の
    // 名前を装置として読む。どれかに当たるパスはverbatimのまま残す
    let reserved = |part: &str| {
        let stem = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end()
            .to_ascii_uppercase();
        matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit())
    };
    let ordinary = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && !part.ends_with(['.', ' '])
            && !reserved(part)
    };
    let plain = format!("{root}{body}");
    if plain.len() >= 260
        || body.contains('/')
        || !(body.is_empty() || body.split('\\').all(ordinary))
    {
        return path.to_path_buf();
    }
    PathBuf::from(plain)
}

#[cfg(test)]
mod tests {
    use super::plain;
    use std::path::{Path, PathBuf};

    #[test]
    fn plain_strips_a_representable_verbatim_prefix() {
        let check =
            |from: &str, to: &str| assert_eq!(plain(Path::new(from)), PathBuf::from(to), "{from}");
        check(r"\\?\C:\eml\bin\eml.exe", r"C:\eml\bin\eml.exe");
        check(r"\\?\UNC\server\share\eml.exe", r"\\server\share\eml.exe");
        check(r"\\?\C:\", r"C:\");
        // そのまま返すもの
        for kept in [
            r"C:\eml\bin\eml.exe",
            "/usr/bin/eml",
            r"\\?\Volume{0}\eml.exe",
            r"\\?\C:\a/b\eml.exe",
            r"\\?\C:\dir.\eml.exe",
            r"\\?\C:\dir \eml.exe",
            r"\\?\C:\NUL\eml.exe",
            r"\\?\C:\com1.txt",
            r"\\?\C:\a\..\eml.exe",
            r"\\?\C:\a\\eml.exe",
        ] {
            check(kept, kept);
        }
        let long = format!(r"\\?\C:\{}", "a".repeat(300));
        check(&long, &long);
    }
}
