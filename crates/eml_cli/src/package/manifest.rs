//! `eml.toml`の読み手 (docs/spec/modules.mdの「manifest」)。TOMLの構文は`toml`のcrateが読み、日付と時刻を断る段と
//! スキーマの段はここで手で書く。スキーマの外のどのキーも誤りにするので、後でフィールドを足しても今のmanifestの
//! 意味は変わらない。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use eml_hir::{NameError, package_name};
use toml::{Table, Value};

use super::Error;
use super::paths::case_mismatch;

/// manifestのファイルの名前。
pub const MANIFEST: &str = "eml.toml";

/// 1つのmanifestの中身。スキーマと名前の規則を通ったものだけを作る。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// `package.name`。
    pub name: String,
    /// 書いた`lib.path`。書いていなければ`None`で、ライブラリのディレクトリは`src`である (`Manifest::library`)。
    /// 書いた値と既定を分けて持つのは、書いた値だけが、ディレクトリがあることと大文字と小文字の一致を求められるからである。
    pub lib_path: Option<String>,
    /// `[dependencies]`。キーの順に並ぶ。
    pub dependencies: BTreeMap<String, DepEntry>,
    /// `[dev-dependencies]`。キーの順に並ぶ。
    pub dev_dependencies: BTreeMap<String, DepEntry>,
}

/// 依存の1つの項目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepEntry {
    /// `path`。manifestに書いたままの文字列である。
    pub path: String,
    /// `package`。キーと違う名前のパッケージを指すときだけ書く。
    pub package: Option<String>,
    /// `unsafe`。書いていなければ偽である。どのmanifestでも読むが、許しを与えるのは根のmanifestの項目だけである
    /// (docs/spec/modules.mdの「manifest」)。
    pub unsafe_ok: bool,
}

impl Manifest {
    /// パッケージのディレクトリ`dir`の`eml.toml`を読む。`shown`は表示するパッケージのディレクトリで、`/`で終わるか
    /// 空である。誤りの文はmanifestを`shown`に`eml.toml`を継いだパスで示す。
    pub fn read(dir: &Path, shown: &str) -> Result<Manifest, Error> {
        let m = format!("{shown}{MANIFEST}");
        let bytes = fs::read(dir.join(MANIFEST))
            .map_err(|error| Error::new(format!("cannot read `{m}`: {error}")))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| Error::new(format!("cannot read `{m}`: not valid UTF-8")))?;
        let manifest = parse(&text).map_err(|message| Error::new(format!("`{m}`: {message}")))?;
        // 書いた`lib.path`だけを確かめる。既定の`src`がないのは、ライブラリのないパッケージである。大文字と小文字の
        // 違いを先に見るのは、大文字と小文字を区別するファイルシステムでも、ないディレクトリでなく違いとして示すためである
        if let Some(lib) = &manifest.lib_path {
            if let Some((written, actual)) = case_mismatch(dir, Path::new(lib)) {
                return Err(Error::case(
                    &format!("`{m}`: `lib.path`"),
                    &written,
                    &actual,
                ));
            }
            if !fs::metadata(dir.join(lib)).is_ok_and(|meta| meta.is_dir()) {
                return Err(Error::new(format!(
                    "`{m}`: `lib.path` names `{shown}{lib}/`, which is not a directory"
                )));
            }
        }
        Ok(manifest)
    }

    /// パッケージのディレクトリから見たライブラリのディレクトリ。書いた`lib.path`か、既定の`src`である。
    pub fn library(&self) -> &str {
        self.lib_path.as_deref().unwrap_or(DEFAULT_LIB)
    }
}

const DEFAULT_LIB: &str = "src";

/// ファイルを見ない検査を、docs/spec/modules.mdの「manifest」の順に行う。誤りの文は`{m}: `の前置きを持たない。
fn parse(text: &str) -> Result<Manifest, String> {
    let table = text
        .parse::<Table>()
        .map_err(|error| error.to_string().trim_end().to_string())?;
    if let Some(key) = datetime_in(&table, "") {
        return Err(format!(
            "`{key}` is a date or time, which a manifest cannot hold"
        ));
    }
    let manifest = schema(&table)?;
    names(&manifest)?;
    for key in manifest
        .dependencies
        .keys()
        .chain(manifest.dev_dependencies.keys())
    {
        if *key == manifest.name {
            return Err(format!(
                "the dependency key `{key}` is this package's own name"
            ));
        }
    }
    for key in manifest.dependencies.keys() {
        if manifest.dev_dependencies.contains_key(key) {
            return Err(format!(
                "`{key}` is both in `[dependencies]` and in `[dev-dependencies]`"
            ));
        }
    }
    if manifest
        .lib_path
        .as_deref()
        .is_some_and(|lib| !library_path(lib))
    {
        return Err("`lib.path` must be one or more directory names joined by `/`, without `.` or `..`, outside `tests`, `examples` and `benches`".to_string());
    }
    for (section, entries) in sections(&manifest) {
        for (key, entry) in entries {
            if entry.path.contains('\\') {
                return Err(format!(
                    "`{section}.{key}.path` must use `/` between directory names"
                ));
            }
        }
    }
    Ok(manifest)
}

fn sections(manifest: &Manifest) -> [(&'static str, &BTreeMap<String, DepEntry>); 2] {
    [
        ("dependencies", &manifest.dependencies),
        ("dev-dependencies", &manifest.dev_dependencies),
    ]
}

/// 木の全体をキーの順に歩き、最初の日付か時刻の値のキーのパスを返す。日付と時刻はスキーマのどこにも現れないが、
/// 後で意味を足せるよう、知らないフィールドの誤りより先に断る。
fn datetime_in(table: &Table, parent: &str) -> Option<String> {
    table
        .iter()
        .find_map(|(key, value)| datetime_at(value, join(parent, key)))
}

fn datetime_at(value: &Value, path: String) -> Option<String> {
    match value {
        Value::Datetime(_) => Some(path),
        Value::Table(table) => datetime_in(table, &path),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .find_map(|(i, item)| datetime_at(item, format!("{path}[{i}]"))),
        Value::String(_) | Value::Integer(_) | Value::Float(_) | Value::Boolean(_) => None,
    }
}

/// スキーマの歩き。各表のキーを順に見て、知らないキーと型の違いを最初に見つけたところで断り、表を見終えてから
/// 欠けたフィールドを断る。
fn schema(top: &Table) -> Result<Manifest, String> {
    let mut name = None;
    let mut lib_path = None;
    let mut dependencies = BTreeMap::new();
    let mut dev_dependencies = BTreeMap::new();
    for (key, value) in top {
        let path = join("", key);
        match key.as_str() {
            "package" => name = Some(package(as_table(value, &path)?, &path)?),
            "lib" => lib_path = lib(as_table(value, &path)?, &path)?,
            "dependencies" => dependencies = entries(as_table(value, &path)?, &path)?,
            "dev-dependencies" => dev_dependencies = entries(as_table(value, &path)?, &path)?,
            _ => return Err(unknown(&path)),
        }
    }
    let name = name.ok_or_else(|| missing("package"))?;
    Ok(Manifest {
        name,
        lib_path,
        dependencies,
        dev_dependencies,
    })
}

fn package(table: &Table, parent: &str) -> Result<String, String> {
    let mut name = None;
    for (key, value) in table {
        let path = join(parent, key);
        match key.as_str() {
            "name" => name = Some(as_string(value, &path)?),
            _ => return Err(unknown(&path)),
        }
    }
    name.ok_or_else(|| missing(&join(parent, "name")))
}

fn lib(table: &Table, parent: &str) -> Result<Option<String>, String> {
    let mut lib_path = None;
    for (key, value) in table {
        let path = join(parent, key);
        match key.as_str() {
            "path" => lib_path = Some(as_string(value, &path)?),
            _ => return Err(unknown(&path)),
        }
    }
    Ok(lib_path)
}

fn entries(table: &Table, parent: &str) -> Result<BTreeMap<String, DepEntry>, String> {
    let mut entries = BTreeMap::new();
    for (key, value) in table {
        let path = join(parent, key);
        entries.insert(key.clone(), entry(as_table(value, &path)?, &path)?);
    }
    Ok(entries)
}

fn entry(table: &Table, parent: &str) -> Result<DepEntry, String> {
    let mut path_field = None;
    let mut package = None;
    let mut unsafe_ok = false;
    for (key, value) in table {
        let path = join(parent, key);
        match key.as_str() {
            "path" => path_field = Some(as_string(value, &path)?),
            "package" => package = Some(as_string(value, &path)?),
            "unsafe" => {
                unsafe_ok = value
                    .as_bool()
                    .ok_or_else(|| format!("`{path}` must be a boolean"))?;
            }
            _ => return Err(unknown(&path)),
        }
    }
    let path = path_field.ok_or_else(|| missing(&join(parent, "path")))?;
    Ok(DepEntry {
        path,
        package,
        unsafe_ok,
    })
}

fn as_table<'a>(value: &'a Value, path: &str) -> Result<&'a Table, String> {
    value
        .as_table()
        .ok_or_else(|| format!("`{path}` must be a table"))
}

fn as_string(value: &Value, path: &str) -> Result<String, String> {
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("`{path}` must be a string"))
}

fn unknown(path: &str) -> String {
    format!("unknown field `{path}`")
}

fn missing(path: &str) -> String {
    format!("missing field `{path}`")
}

/// キーのパスに1つのキーを継ぐ。TOMLの裸のキーに書けないキーは、引用符で囲んで示す。
fn join(parent: &str, key: &str) -> String {
    let bare = !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    let key = if bare {
        key.to_string()
    } else {
        let mut quoted = String::from("\"");
        for c in key.chars() {
            match c {
                '"' => quoted.push_str("\\\""),
                '\\' => quoted.push_str("\\\\"),
                c if c.is_control() => quoted.push_str(&format!("\\u{:04X}", c as u32)),
                c => quoted.push(c),
            }
        }
        quoted.push('"');
        quoted
    };
    if parent.is_empty() {
        key
    } else {
        format!("{parent}.{key}")
    }
}

/// パッケージの名前と依存のキーを、読み込みの段と同じ述語で確かめる (docs/spec/modules.mdの「パッケージ」)。形の
/// 誤りを予約した名前より先に、どちらも名前、`[dependencies]`、`[dev-dependencies]`の順に探す。
fn names(manifest: &Manifest) -> Result<(), String> {
    let names = || {
        std::iter::once(("package name", &manifest.name)).chain(
            manifest
                .dependencies
                .keys()
                .chain(manifest.dev_dependencies.keys())
                .map(|key| ("dependency key", key)),
        )
    };
    for (what, name) in names() {
        if package_name(name) == Err(NameError::Invalid) {
            return Err(format!(
                "`{name}` is not a valid {what}: it matches `[a-z][a-z0-9_]*` and is not a keyword"
            ));
        }
    }
    for (what, name) in names() {
        if package_name(name) == Err(NameError::Reserved) {
            let always = match name.as_str() {
                "core" | "std" => "; `core` and `std` are always available",
                _ => "",
            };
            return Err(format!("the {what} `{name}` is reserved{always}"));
        }
    }
    Ok(())
}

/// `lib.path`の形: `/`で継いだ1つ以上の普通の要素で、`tests`、`examples`、`benches`の下にない。判定はOSに依らない。
/// 先頭の`/`は空の要素になるので絶対パスを断り、`\`と`:`はどのOSでも断るので、Windowsのドライブの前置き (`C:`) と
/// 区切りもどこでも誤りになる。
fn library_path(text: &str) -> bool {
    let segments_ok = text
        .split('/')
        .all(|segment| !segment.is_empty() && segment != "." && segment != "..");
    let first = text.split('/').next();
    segments_ok
        && !text.contains(['\\', ':'])
        && !matches!(first, Some("tests" | "examples" | "benches"))
}
