use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use eml_hir::{ModulePath, ModuleSource, PackageId, ReadError, Unreadable};

/// 各パッケージのライブラリのディレクトリからモジュールのファイルを読む。IOを持つのはこの実装だけで、読み込みの段は
/// 同じ答えを受ければ同じ結果を返す。
pub struct FsProvider {
    /// 添字が`PackageId`である。`None`はライブラリのないパッケージである。
    libraries: Vec<Option<PathBuf>>,
}

impl FsProvider {
    /// 名無しの根1つのソース。`root`は根のライブラリのディレクトリである。
    pub fn new(root: impl Into<PathBuf>) -> FsProvider {
        let root = root.into();
        // `Path::parent`は`main.em`に空のパスを返し、空のパスは`read_dir`で読めない
        let root = if root.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            root
        };
        FsProvider {
            libraries: vec![Some(root)],
        }
    }

    /// `package`のモジュール`path`のファイル。ライブラリのないパッケージにはない。
    pub(crate) fn file(&self, package: PackageId, path: &ModulePath) -> Option<PathBuf> {
        let library = self.libraries.get(package.index())?.as_ref()?;
        Some(library.join(path.file_path()))
    }

    /// パッケージのグラフのソース。`libraries`は添字が`PackageId`の、各パッケージのライブラリのディレクトリである。
    pub(crate) fn with_libraries(libraries: Vec<Option<PathBuf>>) -> FsProvider {
        FsProvider { libraries }
    }
}

impl ModuleSource for FsProvider {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        let Some(Some(library)) = self.libraries.get(package.index()) else {
            return Err(ReadError::NotFound);
        };
        let mut file = library.clone();
        for name in path.file_path().split('/') {
            find_entry(&file, name)?;
            file.push(name);
        }
        let metadata = fs::metadata(&file).map_err(io_error)?;
        if !metadata.is_file() {
            return Err(ReadError::Unreadable(Unreadable::NotAFile));
        }
        let bytes = fs::read(&file).map_err(io_error)?;
        String::from_utf8(bytes).map_err(|_| ReadError::Unreadable(Unreadable::NotUtf8))
    }
}

/// OSの誤りを答えの種類にする。誤りの細部は、読み込みの段の出力がOSで変わらないよう、ここで捨てる。
fn io_error(error: io::Error) -> ReadError {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => ReadError::NotFound,
        io::ErrorKind::PermissionDenied => ReadError::Unreadable(Unreadable::Denied),
        io::ErrorKind::IsADirectory => ReadError::Unreadable(Unreadable::NotAFile),
        _ => ReadError::Unreadable(Unreadable::Other),
    }
}

/// ディレクトリの一覧の名前と1文字ずつ比べる。macOSのように大文字小文字を区別しないファイルシステムで、
/// `import Report.Csv`が`report/Csv.em`に当たらないようにするため (docs/spec/modules.mdの「モジュール」)。
/// ちょうど一致する名前を、大文字小文字だけが違う名前より先に取る。違う名前だけがあれば、ないと言うより実際の名前を
/// 示すほうが直しやすいので、`CaseMismatch`として返す。
fn find_entry(dir: &Path, name: &str) -> Result<(), ReadError> {
    let entries = fs::read_dir(dir).map_err(io_error)?;
    let lowered = name.to_lowercase();
    let mut differently_cased = None;
    for entry in entries {
        let actual = entry.map_err(io_error)?.file_name();
        if actual == name {
            return Ok(());
        }
        if let Some(actual) = actual
            .to_str()
            .filter(|actual| actual.to_lowercase() == lowered)
        {
            differently_cased = Some(actual.to_string());
        }
    }
    match differently_cased {
        Some(actual) => Err(ReadError::CaseMismatch { actual }),
        None => Err(ReadError::NotFound),
    }
}
