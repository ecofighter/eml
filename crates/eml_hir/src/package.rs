//! 読み込みの要求と、モジュールのソース (docs/spec/modules.mdの「モジュール」)。読み込みの段はディレクトリを見ず、
//! (パッケージ、パス) の鍵でソースに問い合わせるだけである。答えは本文か種類だけを持ち、E1026の文は読み込みの段が書く。

use std::borrow::Cow;

use crate::item_tree::ModulePath;

/// 要求の中のパッケージの番号。`Packages::list`の添字である。組み込みのパッケージ (`core`と`std`) は番号を持たない。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PackageId(u32);

impl PackageId {
    /// 根のパッケージ。エントリかREPLのセッションのパッケージである。
    pub const ROOT: PackageId = PackageId(0);

    pub fn new(index: usize) -> PackageId {
        PackageId(u32::try_from(index).expect("fewer than 2^32 packages"))
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// 1回の読み込みのパッケージの表。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packages {
    /// 添字が`PackageId`である。`core`と`std`は入らない。
    pub list: Vec<Package>,
    /// 根のテストだけの依存。
    pub dev: Vec<Dependency>,
}

impl Packages {
    /// 依存のない名無しの根だけの表。`shown`は根のライブラリの表示のディレクトリで、`/`で終わるか空である。
    pub fn single(shown: impl Into<String>) -> Packages {
        Packages {
            list: vec![Package {
                name: None,
                shown: shown.into(),
                deps: Vec::new(),
            }],
            dev: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// `None`は名無しの根である。
    pub name: Option<String>,
    /// 表示するライブラリのディレクトリ。`/`で終わるか空である。モジュールの表示のパスは、これにモジュールのファイルの
    /// パスをつないだものである。
    pub shown: String,
    /// キーの順に並ぶ。
    pub deps: Vec<Dependency>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub key: String,
    pub package: PackageId,
}

/// エントリの置き場所。既定は、ライブラリの外のテストでないエントリである。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EntryPlace<'a> {
    /// エントリが根のライブラリの中にあるときの、ライブラリのディレクトリからのエントリのパス。根のこのパスに届く
    /// importはE1030である。
    pub library_file: Option<&'a str>,
    /// テストのエントリか。
    pub test: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum Target<'a> {
    Entry {
        /// エントリの表示のパス。
        path: &'a str,
        text: &'a str,
        place: EntryPlace<'a>,
    },
    /// 根のライブラリの検査。一覧したモジュールのパスと本文の組で、順は問わない。読み込みの段がモジュールのパスの順に
    /// 並べて番号を振り、エントリは持たない (docs/spec/modules.mdの「ライブラリの検査」)。
    Library(&'a [(ModulePath, &'a str)]),
}

/// 読み込みの段への要求。
#[derive(Debug, Clone)]
pub struct Request<'a> {
    pub packages: Cow<'a, Packages>,
    pub target: Target<'a>,
}

impl<'a> Request<'a> {
    /// 1つのファイルの形。根は名無しで、ライブラリはエントリのファイルのディレクトリである
    /// (docs/spec/modules.mdの「モジュール」)。
    pub fn file(path: &'a str, text: &'a str) -> Request<'a> {
        let (dir, file) = split_path(path);
        Request {
            packages: Cow::Owned(Packages::single(dir)),
            target: Target::Entry {
                path,
                text,
                place: EntryPlace {
                    library_file: Some(file),
                    test: false,
                },
            },
        }
    }
}

/// 表示のパスを、ディレクトリ (最後の`/`まで。なければ空) とファイル名に分ける。1つのファイルの形で、根のライブラリの
/// ディレクトリとエントリの置き場所を決める。
pub fn split_path(path: &str) -> (&str, &str) {
    path.split_at(path.rfind('/').map_or(0, |slash| slash + 1))
}

/// (パッケージ、パス) の鍵でモジュールの本文を読む。IOは実装だけが持つ。
pub trait ModuleSource {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError>;
}

/// ソースの答えのうち、本文でないもの。文は持たない。E1026の文は読み込みの段が種類から書くので、出力がOSの文に
/// 依らない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    NotFound,
    /// 大文字と小文字だけが違う名前がある。`actual`は、最初に違うセグメントのディスクの上の名前である。
    CaseMismatch {
        actual: String,
    },
    Unreadable(Unreadable),
}

/// 読めない理由の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    NotUtf8,
    /// パスの最後が普通のファイルでない。
    NotAFile,
    Denied,
    Other,
}

/// 読み込みの段がソースに問い合わせた1つの鍵と、その答えの種類。本文は持たない (読めたモジュールの本文は
/// `Loaded::read_modules`が出す)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lookup {
    pub package: PackageId,
    pub path: ModulePath,
    /// 読めたら`Ok`である。
    pub answer: Result<(), ReadError>,
}

/// メモリの上の (ライブラリのディレクトリからのパス, 本文) の並び。根のパッケージだけに答える。テストと、ほかの
/// ファイルを読まない入力が、ファイルシステムの代わりに渡す。CLIと同じ読み込みの段を通すためである。
pub struct MemorySource<'a>(pub &'a [(&'a str, &'a str)]);

impl ModuleSource for MemorySource<'_> {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        if package != PackageId::ROOT {
            return Err(ReadError::NotFound);
        }
        let wanted = path.file_path();
        self.0
            .iter()
            .find(|(file, _)| *file == wanted)
            .map(|(_, text)| text.to_string())
            .ok_or(ReadError::NotFound)
    }
}

/// メモリの上の (パッケージ, ライブラリのディレクトリからのパス, 本文) の並び。いくつものパッケージを読むテストが渡す。
pub struct MemoryPackages<'a>(pub &'a [(PackageId, &'a str, &'a str)]);

impl ModuleSource for MemoryPackages<'_> {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        let wanted = path.file_path();
        self.0
            .iter()
            .find(|(own, file, _)| *own == package && *file == wanted)
            .map(|(_, _, text)| text.to_string())
            .ok_or(ReadError::NotFound)
    }
}
