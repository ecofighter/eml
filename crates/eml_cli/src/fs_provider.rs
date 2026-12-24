use std::cell::RefCell;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use eml_hir::{ModulePath, ModuleSource, PackageId, ReadError, Unreadable};
use rustc_hash::{FxHashMap, FxHashSet};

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
        self.snapshot().read(package, path)
    }

    fn snapshot(&self) -> Box<dyn ModuleSource + '_> {
        Box::new(FsSnapshot {
            provider: self,
            listings: Listings::default(),
        })
    }
}

/// 1回の要求の写し。同じディレクトリを読むたびに一覧し直すと、1つのディレクトリのn個のモジュールの読み込みが
/// nの2乗になる。
struct FsSnapshot<'a> {
    provider: &'a FsProvider,
    listings: Listings,
}

impl ModuleSource for FsSnapshot<'_> {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        let Some(Some(library)) = self.provider.libraries.get(package.index()) else {
            return Err(ReadError::NotFound);
        };
        let mut file = library.clone();
        for name in path.file_path().split('/') {
            match self.listings.of(&file).map_err(io_error)?.find(name) {
                Found::Exact => {}
                Found::DifferentlyCased(actual) => {
                    return Err(ReadError::CaseMismatch {
                        actual: actual.to_string(),
                    });
                }
                Found::Missing => return Err(ReadError::NotFound),
            }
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

/// ディレクトリの一覧の覚え書き。1回の要求か、1回のパッケージの見つけ出しの間だけ持つ。
#[derive(Default)]
pub(crate) struct Listings(RefCell<FxHashMap<PathBuf, Rc<Listing>>>);

impl Listings {
    /// `dir`の一覧。一覧できなかったディレクトリは覚えず、次も読む。
    pub(crate) fn of(&self, dir: &Path) -> io::Result<Rc<Listing>> {
        if let Some(listing) = self.0.borrow().get(dir) {
            return Ok(listing.clone());
        }
        let listing = Rc::new(Listing::read(dir)?);
        self.0
            .borrow_mut()
            .insert(dir.to_path_buf(), listing.clone());
        Ok(listing)
    }
}

/// 1つのディレクトリの名前。
pub(crate) struct Listing {
    names: FxHashSet<OsString>,
    /// 小文字にした名前から、その形になる名前のうちバイトの順で最も小さいもの。
    lowered: FxHashMap<String, String>,
}

/// 名前を一覧に引いた結果。
pub(crate) enum Found<'a> {
    Exact,
    /// 大文字と小文字だけが違う名前がある。
    DifferentlyCased(&'a str),
    Missing,
}

impl Listing {
    fn read(dir: &Path) -> io::Result<Listing> {
        let mut names = FxHashSet::default();
        let mut lowered = FxHashMap::<String, String>::default();
        for entry in fs::read_dir(dir)? {
            let name = entry?.file_name();
            if let Some(text) = name.to_str() {
                let smallest = lowered
                    .entry(text.to_lowercase())
                    .or_insert_with(|| text.to_string());
                if text < smallest.as_str() {
                    text.clone_into(smallest);
                }
            }
            names.insert(name);
        }
        Ok(Listing { names, lowered })
    }

    /// ディスクの上の名前と1文字ずつ比べる。macOSのように大文字小文字を区別しないファイルシステムで、
    /// `import Report.Csv`が`report/Csv.em`に当たらないようにするため (docs/spec/modules.mdの「モジュール」)。
    /// ちょうど一致する名前を、大文字小文字だけが違う名前より先に取る。違う名前だけがあれば、ないと言うより実際の
    /// 名前を示すほうが直しやすいので、区別して返す。
    pub(crate) fn find(&self, name: &str) -> Found<'_> {
        if self.names.contains(OsStr::new(name)) {
            return Found::Exact;
        }
        match self.lowered.get(&name.to_lowercase()) {
            Some(actual) => Found::DifferentlyCased(actual),
            None => Found::Missing,
        }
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
