//! `eml.toml`の読み手 (docs/spec/modules.mdの「manifest」)。TOMLの構文は`toml`のcrateが読み、日付と時刻を断る段と
//! スキーマの段はここで手で書く。スキーマの外のどのキーも誤りにするので、後でフィールドを足しても今のmanifestの
//! 意味は変わらない。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use eml_hir::{NameError, package_name};
use toml::{Table, Value};
use toml_parser::lexer::TokenKind;

use super::Error;
use super::paths::case_mismatch;
use crate::fs_provider::Listings;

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
        Manifest::read_listed(&Listings::default(), dir, shown)
    }

    /// `read`で、ディレクトリの一覧を呼ぶ側の覚え書き`listings`から引く。
    pub(super) fn read_listed(
        listings: &Listings,
        dir: &Path,
        shown: &str,
    ) -> Result<Manifest, Error> {
        let m = format!("{shown}{MANIFEST}");
        let bytes = fs::read(dir.join(MANIFEST))
            .map_err(|error| Error::new(format!("cannot read `{m}`: {error}")))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| Error::new(format!("cannot read `{m}`: not valid UTF-8")))?;
        let manifest = parse(&text).map_err(|message| Error::new(format!("`{m}`: {message}")))?;
        // 書いた`lib.path`だけを確かめる。既定の`src`がないのは、ライブラリのないパッケージである。大文字と小文字の
        // 違いを先に見るのは、大文字と小文字を区別するファイルシステムでも、ないディレクトリでなく違いとして示すためである
        if let Some(lib) = &manifest.lib_path {
            if let Some((written, actual)) = case_mismatch(listings, dir, Path::new(lib)) {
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
    // 深さは`toml`が読む前に確かめる。`toml`の読み込みと値の後始末は、深さに比例して再帰する
    if nesting(text) > MANIFEST_DEPTH {
        return Err(format!(
            "the manifest nests deeper than {MANIFEST_DEPTH} levels"
        ));
    }
    let table = text
        .parse::<Table>()
        .map_err(|error| error.to_string().trim_end().to_string())?;
    if let Some(key) = datetime_in(&table) {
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

/// manifestの表の木の深さの上限。`toml`は別に、鍵の列とインラインの入れ子をそれぞれ80までに抑えるが、重なると
/// 木は深さ6,560になる (docs/spec/modules.mdの「manifest」)。
const MANIFEST_DEPTH: usize = 128;

/// `toml`が`text`から組む表の木の深さを上から抑える値を、字句の並びだけから数える。`MANIFEST_DEPTH`を超える値は
/// `MANIFEST_DEPTH + 1`にする。
///
/// 数えは`K × (4 + B)`である。`K`は本文で最長の鍵の列の要素の数 (ドットがなければ1)、`B`は同時に開いている
/// 括弧の最大の数で、`[`と`{`が開き、直近の開き括弧と対になる閉じ括弧だけが閉じる。`toml`の構文解析は使わない。
/// 解析の誤りからの回復は、再帰の上限に当たったかどうかでも読み方が変わり、それをまねた数えは少なく数えうる
/// からである。
///
/// 上限になる理由。根から値までの道は、見出し、根の表か見出しの表に書いた鍵の列、入れ子の入れ物の順に降りる。
///
/// - どの鍵の列も要素は`K`以下である。鍵の列は、ドット、鍵になる字句、空白の続きからだけできる
/// - 見出しとドットの鍵は、表の配列を通ると1要素で2段 (配列とその最後の表) 降りるので、合わせて`4K`段以下である
/// - 道の上の入れ物は、どれも中身を持つので、`toml`が`[`か`{`を読んで開いたもので、次の入れ物を開くときに、
///   どれもここでも開いている。したがって道の上の入れ物は`B`個以下である
/// - 入れ物1つが足す段は、配列なら1、インラインの表ならその中の鍵の列の`K`以下である。インラインの表の中の鍵の列は
///   配列を通れない
///
/// これは`toml` 1.2と`toml_parser` 1.1の次の事実に依るので、`toml`を上げるときは確かめ直す。
///
/// - 配列とインラインの表を、`toml`はここの数えより遅くは閉じない。自分の閉じ括弧だけで閉じ、再帰の上限で
///   読み飛ばすとき (`ignore_to_value_close`) も、対の釣り合いが取れた最初の閉じ括弧で止まる。対にならない
///   閉じ括弧は、誤りか、中身のない入れ物になる
/// - 閉じの出来事は飲み込まれない。出来事を読み飛ばすのは区切りの後の鍵の読み手 (`on_key`) だけで、解析器は
///   どの区切りの後にも鍵の出来事を出す (本文に鍵がなければ空の鍵)
/// - 見出しとドットの鍵が、1要素で2段を超えて降りることはない。インラインの表と表の配列でない配列には
///   入れない
fn nesting(text: &str) -> usize {
    // 開いている括弧の、対になる閉じ括弧
    let mut open: Vec<TokenKind> = Vec::new();
    let mut most_open = 0;
    let mut longest: usize = 1;
    let mut segments = 1;
    for token in toml_parser::Source::new(text).lex() {
        let kind = token.kind();
        match kind {
            TokenKind::Dot => {
                segments += 1;
                longest = longest.max(segments);
                continue;
            }
            TokenKind::Atom
            | TokenKind::LiteralString
            | TokenKind::BasicString
            | TokenKind::MlLiteralString
            | TokenKind::MlBasicString
            | TokenKind::Whitespace => continue,
            _ => segments = 1,
        }
        match kind {
            TokenKind::LeftSquareBracket => open.push(TokenKind::RightSquareBracket),
            TokenKind::LeftCurlyBracket => open.push(TokenKind::RightCurlyBracket),
            TokenKind::RightSquareBracket | TokenKind::RightCurlyBracket
                if open.last() == Some(&kind) =>
            {
                open.pop();
            }
            _ => {}
        }
        most_open = most_open.max(open.len());
    }
    longest
        .saturating_mul(4 + most_open)
        .min(MANIFEST_DEPTH + 1)
}

/// 木の全体をキーの順に歩き、最初の日付か時刻の値のキーのパスを返す。日付と時刻はスキーマのどこにも現れないが、
/// 後で意味を足せるよう、知らないフィールドの誤りより先に断る。
fn datetime_in(table: &Table) -> Option<String> {
    // 作業のスタックには逆の順に積んで、キーと添字の順に取り出す
    let mut open: Vec<(&Value, String)> = table
        .iter()
        .rev()
        .map(|(key, value)| (value, join("", key)))
        .collect();
    while let Some((value, path)) = open.pop() {
        match value {
            Value::Datetime(_) => return Some(path),
            Value::Table(table) => open.extend(
                table
                    .iter()
                    .rev()
                    .map(|(key, value)| (value, join(&path, key))),
            ),
            Value::Array(items) => open.extend(
                items
                    .iter()
                    .enumerate()
                    .rev()
                    .map(|(i, item)| (item, format!("{path}[{i}]"))),
            ),
            Value::String(_) | Value::Integer(_) | Value::Float(_) | Value::Boolean(_) => {}
        }
    }
    None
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

#[cfg(test)]
mod tests {
    use toml::de::{DeTable, DeValue};

    use super::*;

    /// 期待する数えは`K × (4 + B)`である。
    #[test]
    fn nesting_counts_dotted_keys_and_brackets() {
        for (text, expected) in [
            ("a = 1", 4),
            ("a.b.c = 1", 12),
            ("[a.b]", 10),
            ("[[a.b]]\nc = 1", 12),
            ("a = [[[1]]]", 7),
            ("a = {b = {c = 1}}", 6),
            ("a = [{b.c = 1}]", 12),
            ("a = [[1], [{x = 1}]]", 7),
            // 最長の鍵の列と、開いている括弧の最大の数は、別々の場所のものでも掛ける
            ("a = {b = {c.d = 1}, e = {}}", 12),
            // 合わない閉じ括弧では、開き括弧は閉じない
            ("a = [}, {]", 6),
            // 文字列とコメントの中は数えない
            ("a = \"[[.{{\" # [[{.{", 4),
        ] {
            assert_eq!(nesting(text), expected, "{text:?}");
        }
        // 閉じた見出しと前の行は、数えに積もらない
        let flat: String = (0..100)
            .map(|i| format!("[d{i}]\nv = {{ path = \"a.b\" }}\n"))
            .collect();
        assert_eq!(nesting(&flat), 5);
    }

    #[test]
    fn nesting_stops_counting_past_the_limit() {
        let deep = format!("a = {}1{}", "[".repeat(100_000), "]".repeat(100_000));
        assert_eq!(nesting(&deep), MANIFEST_DEPTH + 1);
    }

    #[test]
    fn an_unclosed_header_is_a_syntax_error() {
        let lines: String = (0..40)
            .map(|i| format!("d{i} = {{ path = \"d{i}\" }}\n"))
            .collect();
        let message = parse(&format!("[dependencies\n{lines}")).unwrap_err();
        assert!(message.contains("unclosed table"), "{message}");
    }

    /// `toml`の再帰の番人が81段目を読み飛ばすと、後ろの本文は番人のない解析と違う形に読まれる。数えは解析の
    /// 回復に依らないので、後ろの深い木も数える。
    #[test]
    fn nesting_does_not_depend_on_the_error_recovery_of_toml() {
        let run = || {
            let key = vec!["a"; 80].join(".");
            let text = format!(
                "x = {}{{{{{}\n[{key}]\n{key} = {}1{}\n",
                "[".repeat(81),
                "]".repeat(81),
                format!("{{{key} = ").repeat(80),
                "}".repeat(80)
            );
            parse(&text)
        };
        let result = std::thread::Builder::new()
            .stack_size(512 << 10)
            .spawn(run)
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(
            result.unwrap_err(),
            "the manifest nests deeper than 128 levels"
        );
    }

    /// 根の表から値までの辺の数の最大。
    fn tree_depth(table: &DeTable<'_>) -> usize {
        let mut open: Vec<(&DeValue<'_>, usize)> =
            table.values().map(|v| (v.get_ref(), 1)).collect();
        let mut deepest = 0;
        while let Some((value, depth)) = open.pop() {
            deepest = deepest.max(depth);
            match value {
                DeValue::Table(table) => {
                    open.extend(table.values().map(|v| (v.get_ref(), depth + 1)));
                }
                DeValue::Array(items) => {
                    open.extend(items.iter().map(|v| (v.get_ref(), depth + 1)));
                }
                _ => {}
            }
        }
        deepest
    }

    /// 誤りのある本文も含めて、数えが上限の中なら、`toml`が組む木はその数え以下の深さである。
    #[test]
    fn the_count_bounds_the_tree_toml_builds() {
        // 種を固定したxorshiftで本文を作る
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut below = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        const PIECES: &[&str] = &[
            "[",
            "]",
            "{",
            "}",
            "[[",
            "]]",
            ".",
            "=",
            ",",
            "\n",
            " ",
            "a",
            "b",
            "1",
            "\"s.[\"",
            "#",
            "'",
            "\"",
            "\"\"\"",
            "\n[a.b]\n",
            "\n[[a]]\n",
            "\n[[a.b]]\n",
            "a.b.c",
            " = ",
            "x = ",
            "{a = ",
            "{a.b = ",
            "[{",
            "}]",
            ", a = ",
        ];
        let checked = std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(move || {
                let mut checked = 0;
                let mut deep = 0;
                for case in 0..4_000 {
                    let mut text = String::new();
                    for _ in 0..1 + below(40) {
                        let piece = PIECES[below(PIECES.len())];
                        // ときどき同じ片を重ねて、`toml`の上限の80を超える入れ子も作る
                        let repeats = match below(40) {
                            0 => 75 + below(12),
                            1..=4 => 1 + below(8),
                            _ => 1,
                        };
                        text.push_str(&piece.repeat(repeats));
                    }
                    let count = nesting(&text);
                    if count > MANIFEST_DEPTH {
                        continue;
                    }
                    let (table, _) = DeTable::parse_recoverable(&text);
                    let depth = tree_depth(table.get_ref());
                    assert!(depth <= count, "case {case}: {depth} > {count}: {text:?}");
                    checked += 1;
                    deep += usize::from(depth >= 4);
                }
                (checked, deep)
            })
            .unwrap()
            .join()
            .unwrap();
        assert!(checked.0 > 2_000 && checked.1 > 100, "{checked:?}");
    }

    /// `toml`自身の上限は、解析の前の数えが断らない形で当たる。上げ下げされたら、深さの上限を見直す。
    #[test]
    fn toml_refuses_more_than_80_inline_levels_or_keys() {
        let inline = |n: usize| format!("a = {}1{}", "{b = ".repeat(n), "}".repeat(n));
        let dotted = |n: usize| format!("{} = 1", vec!["a"; n].join("."));
        let header = |n: usize| format!("[{}]", vec!["a"; n].join("."));
        for text in [inline(80), dotted(80), header(80)] {
            assert!(text.parse::<Table>().is_ok(), "{text}");
        }
        for text in [inline(81), dotted(81), header(81)] {
            assert!(text.parse::<Table>().is_err(), "{text}");
        }
    }
}
