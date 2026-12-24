//! 読み込みの要求と、モジュールのソース (docs/spec/modules.mdの「モジュール」)。読み込みの段はディレクトリを見ず、
//! (パッケージ、パス) の鍵でソースに問い合わせるだけである。答えは本文か種類だけを持ち、E1026の文は読み込みの段が書く。

use std::borrow::Cow;

use eml_diagnostics::SourceFiles;
use eml_extern::text::quote;
use eml_syntax::SyntaxKind;
use rustc_hash::FxHashSet;

use crate::item_tree::ModulePath;
use crate::program::{Builtin, ModuleOrigin};

/// 要求の中のパッケージの番号。`Packages`の添字である。組み込みのパッケージ (`core`と`std`) は番号を持たない。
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

/// 1回の読み込みのパッケージの表。添字が`PackageId`で、`core`と`std`は入らない。`Packages::new`が表の規則を確かめた
/// ものだけがある (docs/spec/modules.mdの「パッケージ」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packages {
    names: PackageNames,
    /// 各パッケージの表示のライブラリのディレクトリ。`/`で終わるか空である。
    shown: Vec<String>,
    /// 各パッケージに根が`unsafe`の許しを与えたか。読むのは`holds`と`parts`だけである。
    unsafe_ok: Vec<bool>,
}

impl Packages {
    /// `list`は添字が`PackageId`のパッケージで、`dev`は根のテストだけの依存である。表の規則を満たさなければ、最初に
    /// 見つけた破れを返す (docs/spec/modules.mdの「パッケージ」)。
    pub fn new(list: Vec<Package>, dev: Vec<Dependency>) -> Result<Packages, Malformed> {
        check(&list, &dev)?;
        let mut names = Vec::with_capacity(list.len());
        let mut deps = Vec::with_capacity(list.len());
        let mut shown = Vec::with_capacity(list.len());
        let mut unsafe_ok = Vec::with_capacity(list.len());
        for package in list {
            names.push(package.name);
            deps.push(package.deps);
            shown.push(package.shown);
            unsafe_ok.push(package.unsafe_ok);
        }
        Ok(Packages {
            names: PackageNames { names, deps, dev },
            shown,
            unsafe_ok,
        })
    }

    /// 依存のない名無しの根だけの表。`shown`は根のライブラリの表示のディレクトリで、`/`で終わるか空である。
    /// `new`を通すので、どの表も`new`の規則を満たし、継ぎ目の要求の書き手と読み手が逆になる
    /// (docs/spec/seam.mdの「フレーム」)。
    ///
    /// # Panics
    ///
    /// `shown`が`/`で終わらず空でもないとき。
    pub fn single(shown: impl Into<String>) -> Packages {
        let root = Package {
            name: None,
            shown: shown.into(),
            deps: Vec::new(),
            unsafe_ok: false,
        };
        Packages::new(vec![root], Vec::new())
            .unwrap_or_else(|error| panic!("a single-file table: {error}"))
    }

    /// `new`に渡す部品に戻したもの。`Packages::new(list, dev)`は`self`に等しい表を返す。継ぎ目の要求の書き手が、
    /// 表示のディレクトリと許しのビットを含めて表を書き出すのに使う(docs/spec/seam.mdの「フレーム」)。
    pub fn parts(&self) -> (Vec<Package>, Vec<Dependency>) {
        let PackageNames { names, deps, dev } = &self.names;
        let list = names
            .iter()
            .zip(deps)
            .zip(&self.shown)
            .zip(&self.unsafe_ok)
            .map(|(((name, deps), shown), &unsafe_ok)| Package {
                name: name.clone(),
                shown: shown.clone(),
                deps: deps.clone(),
                unsafe_ok,
            })
            .collect();
        (list, dev.clone())
    }

    /// 許しのビットを除いた写し。読み込みの段より後の段は、これだけを持つ。
    pub fn names(&self) -> &PackageNames {
        &self.names
    }

    pub(crate) fn shown(&self, package: PackageId) -> &str {
        &self.shown[package.index()]
    }
}

/// パッケージの表から、名前、依存、根のテストだけの依存だけを写したもの。`unsafe`の許しのビットを持たないので、
/// これを持つ段は許しを引けない。作れるのは`Packages::names`だけである。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageNames {
    names: Vec<Option<String>>,
    deps: Vec<Vec<Dependency>>,
    dev: Vec<Dependency>,
}

impl PackageNames {
    /// パッケージの数。
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// 表はいつも根を持つので、いつも偽である。
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// パッケージの名前。名無しの根は`None`である。
    pub fn name(&self, package: PackageId) -> Option<&str> {
        self.names[package.index()].as_deref()
    }

    /// パッケージの依存。キーの順に並ぶ。
    pub fn deps(&self, package: PackageId) -> &[Dependency] {
        &self.deps[package.index()]
    }

    /// 根のテストだけの依存。キーの順に並ぶ。
    pub fn dev(&self) -> &[Dependency] {
        &self.dev
    }
}

/// パッケージの表の規則の破れ。規則ごとに1つの種類がある (docs/spec/modules.mdの「パッケージ」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Malformed {
    /// 表に根がない。
    Empty,
    /// キー`key`が、表にないパッケージ`package`を指す。
    OutOfTable { key: String, package: PackageId },
    /// 根のほかのパッケージ`package`が名前を持たない。
    Unnamed(PackageId),
    /// パッケージの名前`name`がパッケージの名前の形でない。
    InvalidName { name: String, error: NameError },
    /// 2つのパッケージが名前`name`を持つ。
    SharedName(String),
    /// キー`key`がパッケージの名前の形でない。
    InvalidKey { key: String, error: NameError },
    /// キー`key`が、前のキーより後に並ばないか、根の依存とテストだけの依存の両方にある。
    KeyOrder { key: String },
    /// 1つのモジュールに見えるキー`key`が、別の見えるキーと同じパッケージ`package`に届く。
    SharedPackage { key: String, package: PackageId },
    /// 根が`unsafe`の許しのビットを持つ。
    RootUnsafe,
    /// パッケージ`package`の表示のディレクトリ`shown`が、空でも`/`で終わってもいない。
    Shown { package: PackageId, shown: String },
    /// キー`key`が初めて届くパッケージ`package`が、根を0にした幅優先の順の次の番号`next`でない。
    Numbering {
        key: String,
        package: PackageId,
        next: PackageId,
    },
    /// パッケージ`package`に、根からどの依存もたどり着かない。
    Unreachable(PackageId),
    /// パッケージ`package`が、普通の依存の辺をたどって自分に戻る。自分自身への依存もこれである。
    Cycle(PackageId),
}

/// `Packages::new`はどんな文字列も受け取るので、名前、キー、ディレクトリは`quote`で書く。`quote`はLF、CRを含む
/// U+0000〜U+001FとU+007Fを逃がすので、そうした文字を持つ名前でも文は1行になる(docs/spec/lir.mdの「字句」)。
impl std::fmt::Display for Malformed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Malformed::Empty => write!(f, "the table has no root package"),
            Malformed::OutOfTable { key, package } => write!(
                f,
                "the key {} names package {}, which is not in the table",
                quote(key),
                package.index()
            ),
            Malformed::Unnamed(package) => {
                write!(
                    f,
                    "package {} is not the root and has no name",
                    package.index()
                )
            }
            Malformed::InvalidName { name, error } => {
                write!(f, "the package name {} {error}", quote(name))
            }
            Malformed::SharedName(name) => {
                write!(f, "two packages have the name {}", quote(name))
            }
            Malformed::InvalidKey { key, error } => write!(f, "the key {} {error}", quote(key)),
            Malformed::KeyOrder { key } => write!(
                f,
                "the key {} is out of order or is both a dependency and a test-only dependency",
                quote(key)
            ),
            Malformed::SharedPackage { key, package } => write!(
                f,
                "the key {} reaches package {}, which another key of the same module reaches",
                quote(key),
                package.index()
            ),
            Malformed::RootUnsafe => write!(f, "the root package has the `unsafe` permission bit"),
            Malformed::Shown { package, shown } => write!(
                f,
                "package {} has the directory {}, which is neither empty nor ends with `/`",
                package.index(),
                quote(shown)
            ),
            Malformed::Numbering { key, package, next } => write!(
                f,
                "the key {} first reaches package {}, but breadth-first numbering gives it {}",
                quote(key),
                package.index(),
                next.index()
            ),
            Malformed::Unreachable(package) => write!(
                f,
                "package {} is not reached from the root",
                package.index()
            ),
            Malformed::Cycle(package) => write!(
                f,
                "package {} depends on itself through its dependencies",
                package.index()
            ),
        }
    }
}

impl std::error::Error for Malformed {}

/// パッケージの名前かキーとして書けない理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    /// 1つの`LIDENT`で`[a-z][a-z0-9_]*`の形でない。キーワードもここに入る。
    Invalid,
    /// 組み込みのパッケージのために取ってある名前 (`core`、`std`、`alloc`) である。
    Reserved,
}

impl std::fmt::Display for NameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NameError::Invalid => write!(f, "is not one lowercase identifier"),
            NameError::Reserved => write!(f, "is reserved for a built-in package"),
        }
    }
}

/// `text`がパッケージの名前かキーとして書けるか。字句解析で1つの`LIDENT`になり、`[a-z][a-z0-9_]*`の形で、
/// 予約した名前でないものである。字句解析を通すのは、キーワードを外し、importに書けるものだけを通すためである
/// (docs/spec/modules.mdの「パッケージ」)。
pub fn package_name(text: &str) -> Result<(), NameError> {
    let shape = text
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    if !shape {
        return Err(NameError::Invalid);
    }
    let mut files = SourceFiles::new();
    let file = files.add(String::new(), text);
    let (tokens, errors) = eml_syntax::lex(file, files.text(file));
    let lident = errors.is_empty()
        && matches!(tokens.as_slice(), [token] if token.kind == SyntaxKind::LIDENT);
    if !lident {
        return Err(NameError::Invalid);
    }
    if RESERVED.contains(&text) {
        return Err(NameError::Reserved);
    }
    Ok(())
}

/// `text`がモジュールのパスのセグメント、つまり1つの`UIDENT` (`[A-Z][A-Za-z0-9_']*`) か。ライブラリのファイルの
/// 一覧と`Target::Library`のパスの検査が、同じ規則を使う (docs/spec/lexical.mdの「識別子」)。
pub fn module_segment(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes.next().is_some_and(|first| first.is_ascii_uppercase())
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'\'')
}

/// パッケージの名前とキーに使えない名前。
const RESERVED: [&str; 3] = ["core", "std", "alloc"];

/// `Packages::new`の規則を順に確かめる。
fn check(list: &[Package], dev: &[Dependency]) -> Result<(), Malformed> {
    if list.is_empty() {
        return Err(Malformed::Empty);
    }
    let all = list.iter().flat_map(|package| &package.deps).chain(dev);
    for dependency in all.clone() {
        if dependency.package.index() >= list.len() {
            return Err(Malformed::OutOfTable {
                key: dependency.key.clone(),
                package: dependency.package,
            });
        }
    }
    for (index, package) in list.iter().enumerate().skip(1) {
        if package.name.is_none() {
            return Err(Malformed::Unnamed(PackageId::new(index)));
        }
    }
    let mut seen = FxHashSet::default();
    for name in list.iter().filter_map(|package| package.name.as_deref()) {
        package_name(name).map_err(|error| Malformed::InvalidName {
            name: name.to_string(),
            error,
        })?;
        if !seen.insert(name) {
            return Err(Malformed::SharedName(name.to_string()));
        }
    }
    for dependency in all {
        package_name(&dependency.key).map_err(|error| Malformed::InvalidKey {
            key: dependency.key.clone(),
            error,
        })?;
    }
    let ordered = |deps: &[Dependency]| -> Result<(), Malformed> {
        match deps.windows(2).find(|pair| pair[0].key >= pair[1].key) {
            Some(pair) => Err(Malformed::KeyOrder {
                key: pair[1].key.clone(),
            }),
            None => Ok(()),
        }
    };
    for package in list {
        ordered(&package.deps)?;
    }
    ordered(dev)?;
    if let Some(dependency) = dev
        .iter()
        .find(|dependency| list[0].deps.iter().any(|own| own.key == dependency.key))
    {
        return Err(Malformed::KeyOrder {
            key: dependency.key.clone(),
        });
    }
    for (index, package) in list.iter().enumerate() {
        let root_dev: &[Dependency] = if index == 0 { dev } else { &[] };
        let mut reached = FxHashSet::default();
        for dependency in package.deps.iter().chain(root_dev) {
            if !reached.insert(dependency.package) {
                return Err(Malformed::SharedPackage {
                    key: dependency.key.clone(),
                    package: dependency.package,
                });
            }
        }
    }
    if list[0].unsafe_ok {
        return Err(Malformed::RootUnsafe);
    }
    if let Some((index, package)) = list
        .iter()
        .enumerate()
        .find(|(_, package)| !(package.shown.is_empty() || package.shown.ends_with('/')))
    {
        return Err(Malformed::Shown {
            package: PackageId::new(index),
            shown: package.shown.clone(),
        });
    }
    numbered(list, dev)?;
    acyclic(list)
}

/// 番号は根を0にした幅優先の順に振り、どのパッケージにも根から届く。依存をパッケージの番号の順に、根では普通の依存に
/// 続けてテストだけの依存をたどり、初めて届いたパッケージが次の番号を持つ(docs/spec/modules.mdの「パッケージ」)。
fn numbered(list: &[Package], dev: &[Dependency]) -> Result<(), Malformed> {
    let mut next = 1;
    for (index, package) in list.iter().enumerate() {
        if index >= next {
            return Err(Malformed::Unreachable(PackageId::new(index)));
        }
        let root_dev: &[Dependency] = if index == 0 { dev } else { &[] };
        for dependency in package.deps.iter().chain(root_dev) {
            let target = dependency.package.index();
            if target > next {
                return Err(Malformed::Numbering {
                    key: dependency.key.clone(),
                    package: dependency.package,
                    next: PackageId::new(next),
                });
            }
            if target == next {
                next += 1;
            }
        }
    }
    Ok(())
}

/// 普通の依存の辺は循環を持たない。テストだけの依存の辺は数えない(docs/spec/modules.mdの「パッケージ」)。表は
/// 信頼しない要求からも来るので、再帰しない。入る辺のないパッケージを外していき、残れば循環がある。
fn acyclic(list: &[Package]) -> Result<(), Malformed> {
    let mut entering = vec![0usize; list.len()];
    let mut from: Vec<Vec<usize>> = vec![Vec::new(); list.len()];
    for (index, package) in list.iter().enumerate() {
        for dependency in &package.deps {
            entering[dependency.package.index()] += 1;
            from[dependency.package.index()].push(index);
        }
    }
    let mut ready: Vec<usize> = (0..list.len()).filter(|&i| entering[i] == 0).collect();
    while let Some(index) = ready.pop() {
        for dependency in &list[index].deps {
            let target = dependency.package.index();
            entering[target] -= 1;
            if entering[target] == 0 {
                ready.push(target);
            }
        }
    }
    let Some(mut at) = entering.iter().position(|&count| count > 0) else {
        return Ok(());
    };
    // 残ったパッケージはどれも、残ったパッケージからの入る辺を持つ。その辺を表の大きさの回数だけ逆にたどると、
    // 循環の上のパッケージに着く
    for _ in 0..list.len() {
        match from[at].iter().find(|&&source| entering[source] > 0) {
            Some(&source) => at = source,
            None => break,
        }
    }
    Err(Malformed::Cycle(PackageId::new(at)))
}

/// `Packages::new`に渡す1つのパッケージ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// `None`は名無しの根である。
    pub name: Option<String>,
    /// 表示するライブラリのディレクトリ。`/`で終わるか空である。モジュールの表示のパスは、これにモジュールのファイルの
    /// パスをつないだものである。
    pub shown: String,
    /// キーの順に並ぶ。
    pub deps: Vec<Dependency>,
    /// 根のパッケージが`unsafe`の許しを与えたか。根ではいつも`false`である。根、組み込みのパッケージ、セッションの
    /// 許しは読み込みの段が自分で決め、この値はそれらを表さない (`holds`)。
    pub unsafe_ok: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub key: String,
    pub package: PackageId,
}

/// 出どころが`origin`のモジュールが`unsafe`の許しを持つか。持つのは`std`、根のパッケージ、セッションと、根が許しを
/// 与えたパッケージで、`core`は持たない (docs/spec/unsafe.mdの「`unsafe`の許し」)。
pub fn holds(origin: ModuleOrigin, packages: &Packages) -> bool {
    match origin {
        ModuleOrigin::Builtin(Builtin::Std) | ModuleOrigin::Session(_) => true,
        ModuleOrigin::Builtin(Builtin::Core) => false,
        ModuleOrigin::Package(package) => {
            package == PackageId::ROOT || packages.unsafe_ok[package.index()]
        }
    }
}

/// 名前`name`のパッケージのモジュールの正式な名前。名前のあるパッケージは`name.Path`で、名無しの根はパスだけである。
/// キーにも、どのパッケージが根かにも依らない (docs/spec/modules.mdの「パッケージ」)。
pub(crate) fn module_name(
    packages: &PackageNames,
    package: PackageId,
    path: &ModulePath,
) -> String {
    match packages.name(package) {
        Some(name) => format!("{name}.{}", path.dotted()),
        None => path.dotted(),
    }
}

/// キーが届くパッケージ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    Builtin(Builtin),
    Package(PackageId),
}

impl Reach {
    /// 出どころが`origin`のモジュールのパッケージ。セッションの入力は根のパッケージにある。
    pub(crate) fn own(origin: ModuleOrigin) -> Reach {
        match origin {
            ModuleOrigin::Builtin(builtin) => Reach::Builtin(builtin),
            ModuleOrigin::Package(package) => Reach::Package(package),
            ModuleOrigin::Session(_) => Reach::Package(PackageId::ROOT),
        }
    }
}

/// キーを引き、名前を綴るモジュール。importするモジュールか、診断の場所のモジュールである。
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place<'a> {
    pub(crate) packages: &'a PackageNames,
    pub(crate) origin: ModuleOrigin,
    /// テストのエントリかそのセッションの入力で、根のテストだけの依存が見える。
    pub(crate) dev: bool,
}

impl<'a> Place<'a> {
    /// `entry`はエントリかセッションの入力のときに真で、`test`は要求のエントリがテストのエントリのときに真である。
    pub(crate) fn new(
        packages: &'a PackageNames,
        origin: ModuleOrigin,
        entry: bool,
        test: bool,
    ) -> Place<'a> {
        Place {
            packages,
            origin,
            dev: entry && test,
        }
    }

    /// 見えるキーと、それが届くパッケージ。自分のパッケージの依存、テストだけの依存 (`dev`のとき)、`core`、`std`の
    /// 順である。`core`は`core`のほかに、`std`は組み込みのパッケージのほかに見える (docs/spec/modules.mdの「import」)。
    pub(crate) fn keys(self) -> impl Iterator<Item = (&'a str, Reach)> {
        let deps: &'a [Dependency] = match Reach::own(self.origin) {
            Reach::Package(package) => self.packages.deps(package),
            Reach::Builtin(_) => &[],
        };
        let dev: &'a [Dependency] = if self.dev { self.packages.dev() } else { &[] };
        let builtins: &'static [Builtin] = match self.origin {
            ModuleOrigin::Builtin(Builtin::Core) => &[],
            ModuleOrigin::Builtin(Builtin::Std) => &[Builtin::Core],
            ModuleOrigin::Package(_) | ModuleOrigin::Session(_) => &[Builtin::Core, Builtin::Std],
        };
        deps.iter()
            .chain(dev)
            .map(|dependency| (dependency.key.as_str(), Reach::Package(dependency.package)))
            .chain(
                builtins
                    .iter()
                    .map(|&builtin| (builtin.name(), Reach::Builtin(builtin))),
            )
    }

    /// 見えるキー`key`が届くパッケージ。
    pub(crate) fn resolve(self, key: &str) -> Option<Reach> {
        self.keys()
            .find(|&(own, _)| own == key)
            .map(|(_, reach)| reach)
    }

    /// パッケージの名前。組み込みのパッケージはその名前で、名無しの根は`None`である。
    pub(crate) fn name(self, reach: Reach) -> Option<&'a str> {
        match reach {
            Reach::Builtin(builtin) => Some(builtin.name()),
            Reach::Package(package) => self.packages.name(package),
        }
    }

    /// 正式な名前が`name`、パッケージの中のパスが`path`、出どころが`origin`のモジュールを、この場所から綴った名前。
    /// エントリとセッションの入力 (`path`が`None`) は正式な名前で、同じパッケージのモジュールはパス、見えるキー`k`で
    /// 届くパッケージのモジュールは`k.`とパス、ほかは正式な名前である (docs/spec/modules.mdの「名前の解決」)。
    pub(crate) fn spell<'n>(
        self,
        name: &'n str,
        path: Option<&'n str>,
        origin: ModuleOrigin,
    ) -> Cow<'n, str> {
        let Some(path) = path else {
            return Cow::Borrowed(name);
        };
        let reach = Reach::own(origin);
        if reach == Reach::own(self.origin) {
            return Cow::Borrowed(path);
        }
        match self.keys().find(|&(_, own)| own == reach) {
            Some((key, _)) => Cow::Owned(format!("{key}.{path}")),
            None => Cow::Borrowed(name),
        }
    }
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
    ///
    /// # Panics
    ///
    /// パスが空のとき、パスのセグメントがモジュールの名前 (1つの`UIDENT`) でないとき、同じパスが2回あるとき、読み込みの
    /// 段はpanicする。形の正しいパスどうしは同じ正式な名前にならない (docs/spec/modules.mdの「モジュール」)。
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
        let (packages, place) = single_file(path);
        Request {
            packages: Cow::Owned(packages),
            target: Target::Entry { path, text, place },
        }
    }
}

/// 表示のパスが`path`のエントリの、1つのファイルの形の表と置き場所。根は名無しで、ライブラリはパスの最後の`/`までの
/// ディレクトリ (なければ空) で、エントリはそのライブラリの中のファイルである (docs/spec/modules.mdの「モジュール」)。
pub fn single_file(path: &str) -> (Packages, EntryPlace<'_>) {
    let (dir, file) = path.split_at(path.rfind('/').map_or(0, |slash| slash + 1));
    (
        Packages::single(dir),
        EntryPlace {
            library_file: Some(file),
            test: false,
        },
    )
}

/// (パッケージ、パス) の鍵でモジュールの本文を読む。IOは実装だけが持つ。
pub trait ModuleSource {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError>;

    /// 1回の読み込みの要求が読むソース。ディレクトリの一覧のように、要求の間は変わらないとみなして覚えられるものを持つ
    /// 実装が差し替える (docs/implementation/architecture.mdの「CLI と lib API」)。既定は自分自身である。
    fn snapshot(&self) -> Box<dyn ModuleSource + '_> {
        Box::new(self)
    }
}

impl<T: ModuleSource + ?Sized> ModuleSource for &T {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        (**self).read(package, path)
    }

    fn snapshot(&self) -> Box<dyn ModuleSource + '_> {
        (**self).snapshot()
    }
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
