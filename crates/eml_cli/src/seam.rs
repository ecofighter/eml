//! LIRのテキストの継ぎ目(docs/spec/seam.mdの「継ぎ目」)。要約値と、どの本文の外にもある見出しと、要求と足りない鍵の
//! 本文を書いて読むフレーム(docs/spec/seam.mdの「フレーム」)と、フロントエンドの側で要求に答える`answer`
//! (docs/spec/seam.mdの「応答」)と、バックエンドの側で足りない鍵の回を流す`exchange`(docs/spec/seam.mdの「回」)を
//! 持つ。本文を書いて読む部品は、見出しを扱わない。

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use eml_diagnostics::{has_errors, render};
use eml_extern::text::{quote, unquote};
use eml_hir::{
    Dependency, EntryPlace, Malformed, ModulePath, ModuleSource, Package, PackageId, Packages,
    ReadError, Request, Target, Unreadable, module_segment, package_name,
};

use crate::Session;

/// 継ぎ目の要約値。継ぎ目の文のFNV-1a-64を、小文字の16進16桁で書いたもの(docs/spec/seam.mdの「要約値」)。
/// 値は文字列リテラルで、テスト`seam::the_digest_is_the_hash_of_the_seam`が文から計算し直した値と比べる。
pub const DIGEST: &str = "546220cf4f020123";

/// 見出しの行の頭。
const HEAD: &str = "eml-lir ";

/// 見出しかフレームの断り(docs/spec/seam.mdの「継ぎ目」「フレーム」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    /// `eml-lir <16桁の16進>\n`の形ではない。
    Header,
    /// 形は合っているが、要約値が`DIGEST`と違う。
    Digest { found: String },
    /// 本文が文法か順の規則を外れる。`offset`は本文の頭から数えたバイトの位置である。
    At {
        offset: usize,
        expected: &'static str,
    },
    /// 要求のパッケージの表が、表の規則を破る。
    Packages(Malformed),
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::Header => write!(
                f,
                "the input does not start with an `eml-lir <digest>` line"
            ),
            FrameError::Digest { found } => write!(
                f,
                "the request's seam digest is {found}; this front end has {DIGEST}"
            ),
            FrameError::At { offset, expected } => {
                write!(f, "byte {offset} after the header: expected {expected}")
            }
            FrameError::Packages(error) => write!(f, "the request's package graph: {error}"),
        }
    }
}

impl std::error::Error for FrameError {}

/// 見出しの行。どの要求も、Fのどの標準出力も、これで始まる。
pub fn header() -> String {
    format!("{HEAD}{DIGEST}\n")
}

/// 先頭の見出しを確かめ、その後ろの本文を返す。見出しを確かめる場所はここだけである。
pub fn split_header(bytes: &[u8]) -> Result<&[u8], FrameError> {
    let rest = bytes
        .strip_prefix(HEAD.as_bytes())
        .ok_or(FrameError::Header)?;
    let (digest, body) = rest.split_at_checked(16).ok_or(FrameError::Header)?;
    let body = body.strip_prefix(b"\n").ok_or(FrameError::Header)?;
    if !digest
        .iter()
        .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(FrameError::Header);
    }
    if digest != DIGEST.as_bytes() {
        let found = String::from_utf8_lossy(digest).into_owned();
        return Err(FrameError::Digest { found });
    }
    Ok(body)
}

/// 要求の種類(docs/spec/seam.mdの「フレーム」)。`Library`の要求だけがライブラリの検査を対象にする。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Check,
    Lir,
    Library,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Check => "check",
            Kind::Lir => "lir",
            Kind::Library => "library",
        }
    }
}

/// ソースに問う鍵。(パッケージの番号、モジュールのパス)の順に並ぶ。`ModulePath`の順は
/// docs/spec/modules.mdの「モジュール」のモジュールのパスの順である。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key {
    pub package: PackageId,
    pub path: ModulePath,
}

/// 要求が運ぶ答えの表。値はソースの4種類の答えのどれかで、まだ答えていない鍵は表に入らない。
pub type Answers = BTreeMap<Key, Result<String, ReadError>>;

/// 読んだ要求の対象。`Target`を所有する形である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameTarget {
    Entry {
        path: String,
        library_file: Option<String>,
        test: bool,
        text: String,
    },
    /// モジュールのパスの厳しく増える順に並ぶ。
    Library(Vec<(ModulePath, String)>),
}

/// 読んだ要求。種類が`Library`なのは、対象が`FrameTarget::Library`のときだけである。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestFrame {
    pub kind: Kind,
    pub packages: Packages,
    pub target: FrameTarget,
    pub answers: Answers,
}

impl RequestFrame {
    /// 読み込みの段への要求を組んで`f`に渡す。
    pub fn with_request<R>(&self, f: impl FnOnce(&Request<'_>) -> R) -> R {
        let packages = Cow::Borrowed(&self.packages);
        match &self.target {
            FrameTarget::Entry {
                path,
                library_file,
                test,
                text,
            } => f(&Request {
                packages,
                target: Target::Entry {
                    path,
                    text,
                    place: EntryPlace {
                        library_file: library_file.as_deref(),
                        test: *test,
                    },
                },
            }),
            FrameTarget::Library(modules) => {
                let modules: Vec<(ModulePath, &str)> = modules
                    .iter()
                    .map(|(path, text)| (path.clone(), text.as_str()))
                    .collect();
                f(&Request {
                    packages,
                    target: Target::Library(&modules),
                })
            }
        }
    }
}

/// 要求の本文を書く(docs/spec/seam.mdの「フレーム」)。ライブラリのモジュールはパスの順に並べ直して書く。
///
/// # Panics
///
/// `kind`が`Library`であることと、対象が`Target::Library`であることが一致しないとき。
pub fn write_request(kind: Kind, request: &Request<'_>, answers: &Answers) -> String {
    assert_eq!(
        kind == Kind::Library,
        matches!(request.target, Target::Library(_)),
        "a library request has a library target and no other request has one"
    );
    let mut out = String::new();
    out.push_str(kind.word());
    out.push('\n');
    let (list, dev) = request.packages.parts();
    for (index, package) in list.iter().enumerate() {
        let bit = if package.unsafe_ok { "unsafe" } else { "safe" };
        let name = package.name.as_deref().unwrap_or("");
        out.push_str(&format!(
            "package {} {} {bit}\n",
            quote(name),
            quote(&package.shown)
        ));
        write_dependencies(&mut out, "dep", &package.deps);
        if index == 0 {
            write_dependencies(&mut out, "dev", &dev);
        }
    }
    match request.target {
        Target::Entry { path, text, place } => {
            let word = if place.test { "test" } else { "entry" };
            out.push_str(&format!(
                "{word} {} {} {}\n",
                quote(path),
                quote(place.library_file.unwrap_or("")),
                quote(text)
            ));
        }
        Target::Library(modules) => {
            let mut modules: Vec<&(ModulePath, &str)> = modules.iter().collect();
            modules.sort_by(|a, b| a.0.cmp(&b.0));
            for (path, text) in modules {
                out.push_str(&format!(
                    "module {} {}\n",
                    quote(&path.dotted()),
                    quote(text)
                ));
            }
        }
    }
    for (key, answer) in answers {
        let n = key.package.index();
        let path = quote(&key.path.dotted());
        match answer {
            Ok(text) => out.push_str(&format!("found {n} {path} {}\n", quote(text))),
            Err(ReadError::NotFound) => out.push_str(&format!("notfound {n} {path}\n")),
            Err(ReadError::CaseMismatch { actual }) => {
                out.push_str(&format!("case {n} {path} {}\n", quote(actual)))
            }
            Err(ReadError::Unreadable(why)) => {
                let why = match why {
                    Unreadable::NotUtf8 => "notutf8",
                    Unreadable::NotAFile => "notafile",
                    Unreadable::Denied => "denied",
                    Unreadable::Other => "other",
                };
                out.push_str(&format!("unreadable {n} {path} {why}\n"))
            }
        }
    }
    out
}

fn write_dependencies(out: &mut String, word: &str, deps: &[Dependency]) {
    for dependency in deps {
        out.push_str(&format!(
            "{word} {} {}\n",
            quote(&dependency.key),
            dependency.package.index()
        ));
    }
}

/// 要求の本文を読む(docs/spec/seam.mdの「フレーム」)。文法と順の規則を外れるものは、どれも`FrameError`で断る。
/// パッケージの表は`Packages::new`で作り、許しのビットは要求が運ぶものを写す。
pub fn read_request(body: &[u8]) -> Result<RequestFrame, FrameError> {
    let mut reader = Reader::new(body)?;
    let kind = reader.one_of(
        "a request kind (`check`, `lir` or `library`)",
        &[
            ("check", Kind::Check),
            ("lir", Kind::Lir),
            ("library", Kind::Library),
        ],
    )?;
    reader.end()?;

    let mut list = Vec::new();
    let mut dev = Vec::new();
    // 各パッケージの記録の位置と、各依存の番号の欄の位置。番号の振り方を確かめるときに、断る位置に使う
    let mut package_at = Vec::new();
    let mut edges_at: Vec<Vec<usize>> = Vec::new();
    while reader.next_word() == Some("package") || list.is_empty() {
        package_at.push(reader.at);
        reader.keyword("package", "a `package` record")?;
        let at = reader.at + 1;
        let name = reader.string()?;
        // 空の名前は名無しの根で、根でないものは`Packages::new`が`Unnamed`で断る
        if !name.is_empty() && package_name(&name).is_err() {
            return Err(FrameError::At {
                offset: at,
                expected: "a package name",
            });
        }
        let at = reader.at + 1;
        let shown = reader.string()?;
        if !(shown.is_empty() || shown.ends_with('/')) {
            return Err(FrameError::At {
                offset: at,
                expected: "a directory that is empty or ends with `/`",
            });
        }
        let unsafe_ok =
            reader.one_of("`safe` or `unsafe`", &[("safe", false), ("unsafe", true)])?;
        reader.end()?;
        let (deps, mut at) = read_dependencies(&mut reader, "dep")?;
        if list.is_empty() {
            let (root_dev, dev_at) = read_dependencies(&mut reader, "dev")?;
            dev = root_dev;
            at.extend(dev_at);
        }
        edges_at.push(at);
        list.push(Package {
            name: (!name.is_empty()).then_some(name),
            shown,
            deps,
            unsafe_ok,
        });
    }
    let target = if kind == Kind::Library {
        let mut modules: Vec<(ModulePath, String)> = Vec::new();
        while reader.next_word() == Some("module") {
            reader.keyword("module", "a `module` record")?;
            let at = reader.at + 1;
            let path = reader.module_path()?;
            if modules.last().is_some_and(|(last, _)| *last >= path) {
                return Err(FrameError::At {
                    offset: at,
                    expected: "a module path after the previous module's",
                });
            }
            let text = reader.string()?;
            reader.end()?;
            modules.push((path, text));
        }
        FrameTarget::Library(modules)
    } else {
        let test = reader.one_of(
            "an `entry` or `test` record",
            &[("entry", false), ("test", true)],
        )?;
        let path = reader.string()?;
        let library_file = reader.string()?;
        let text = reader.string()?;
        reader.end()?;
        FrameTarget::Entry {
            path,
            library_file: (!library_file.is_empty()).then_some(library_file),
            test,
            text,
        }
    };
    // 表の規則を確かめるのは、パッケージの記録の後に来る記録の順を確かめ終えてからにする。`dev`が`dep`より前にある
    // ような記録の順の破れを、表の規則の破れでなく、その記録の位置で断るためである
    numbered(&list, &dev, &package_at, &edges_at)?;
    let packages = Packages::new(list, dev).map_err(FrameError::Packages)?;

    let mut answers = Answers::new();
    while !reader.done() {
        let word = reader.one_of(
            "an answer record",
            &[
                ("found", "found"),
                ("notfound", "notfound"),
                ("case", "case"),
                ("unreadable", "unreadable"),
            ],
        )?;
        let at = reader.at + 1;
        let package = reader.number()?;
        if package as usize >= packages.names().len() {
            return Err(FrameError::At {
                offset: at,
                expected: "a package of the graph",
            });
        }
        let path = reader.module_path()?;
        let key = Key {
            package: PackageId::new(package as usize),
            path,
        };
        if answers
            .last_key_value()
            .is_some_and(|(last, _)| *last >= key)
        {
            return Err(FrameError::At {
                offset: at,
                expected: "an answer key after the previous answer's",
            });
        }
        let answer = match word {
            "found" => Ok(reader.string()?),
            "notfound" => Err(ReadError::NotFound),
            "case" => Err(ReadError::CaseMismatch {
                actual: reader.string()?,
            }),
            _ => Err(ReadError::Unreadable(reader.one_of(
                "an unreadable kind",
                &[
                    ("notutf8", Unreadable::NotUtf8),
                    ("notafile", Unreadable::NotAFile),
                    ("denied", Unreadable::Denied),
                    ("other", Unreadable::Other),
                ],
            )?)),
        };
        reader.end()?;
        answers.insert(key, answer);
    }
    Ok(RequestFrame {
        kind,
        packages,
        target,
        answers,
    })
}

/// `word`の依存の記録と、各記録の番号の欄の位置。
fn read_dependencies(
    reader: &mut Reader<'_>,
    word: &str,
) -> Result<(Vec<Dependency>, Vec<usize>), FrameError> {
    let mut deps = Vec::new();
    let mut at = Vec::new();
    while reader.next_word() == Some(word) {
        reader.keyword(word, "a dependency record")?;
        let key_at = reader.at + 1;
        let key = reader.string()?;
        if package_name(&key).is_err() {
            return Err(FrameError::At {
                offset: key_at,
                expected: "a dependency key",
            });
        }
        at.push(reader.at + 1);
        let package = reader.number()?;
        reader.end()?;
        deps.push(Dependency {
            key,
            package: PackageId::new(package as usize),
        });
    }
    Ok((deps, at))
}

/// パッケージの番号が、根を0にした幅優先の順(docs/spec/modules.mdの「パッケージ」)に振ってあり、どのパッケージにも
/// 根から届くこと。依存の記録をパッケージの番号の順に、根では`dep`に続けて`dev`をたどり、初めて届いたパッケージが
/// 次の番号を持つことを確かめる。番号が届いていないパッケージを指せば、その依存の番号の欄で断る。
fn numbered(
    list: &[Package],
    dev: &[Dependency],
    package_at: &[usize],
    edges_at: &[Vec<usize>],
) -> Result<(), FrameError> {
    let mut next = 1;
    for (index, package) in list.iter().enumerate() {
        if index >= next {
            return Err(FrameError::At {
                offset: package_at[index],
                expected: "a package that an earlier package depends on",
            });
        }
        let root_dev: &[Dependency] = if index == 0 { dev } else { &[] };
        for (dependency, &at) in package.deps.iter().chain(root_dev).zip(&edges_at[index]) {
            let target = dependency.package.index();
            if target >= list.len() {
                return Err(FrameError::At {
                    offset: at,
                    expected: "a package of the graph",
                });
            }
            if target > next {
                return Err(FrameError::At {
                    offset: at,
                    expected: "the next package number in breadth-first order",
                });
            }
            if target == next {
                next += 1;
            }
        }
    }
    Ok(())
}

/// 足りない鍵の応答の本文を書く(docs/spec/seam.mdの「フレーム」)。鍵は問うた順に並べる。
///
/// # Panics
///
/// `keys`が空のとき。足りない鍵の応答は鍵を1つ以上持つ。
pub fn write_missing(keys: &[Key]) -> String {
    assert!(!keys.is_empty(), "a missing-keys body has a key");
    let mut out = String::from("missing\n");
    for key in keys {
        out.push_str(&format!(
            "key {} {}\n",
            key.package.index(),
            quote(&key.path.dotted())
        ));
    }
    out
}

/// 足りない鍵の応答の本文を読み、鍵を書かれた順に返す(docs/spec/seam.mdの「フレーム」)。鍵がグラフのパッケージを
/// 名指すかと、繰り返しがないかは、グラフを持つ呼び手が確かめる。
pub fn read_missing(body: &[u8]) -> Result<Vec<Key>, FrameError> {
    let mut reader = Reader::new(body)?;
    reader.keyword("missing", "a `missing` record")?;
    reader.end()?;
    let mut keys = Vec::new();
    while keys.is_empty() || !reader.done() {
        reader.keyword("key", "a `key` record")?;
        let package = reader.number()?;
        let path = reader.module_path()?;
        reader.end()?;
        keys.push(Key {
            package: PackageId::new(package as usize),
            path,
        });
    }
    Ok(keys)
}

/// フロントエンドのプロセスの出力。`eml lir`の標準出力、標準エラー、終わり方である(docs/spec/seam.mdの「応答」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub ended: Ended,
}

/// プロセスの終わり方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// 終了コードで終わった。
    Code(i32),
    /// SIGINTで止まったか、Windowsで`0xC000013A`で終わった。
    Interrupted,
    /// SIGTERMで止まった。
    Terminated,
    /// ほかのシグナルで止まった。
    Killed,
}

/// 要求のバイトに答える。`eml lir`の中身で、出力は要求のバイトだけで決まり、環境もファイルも読まない
/// (docs/spec/seam.mdの「応答」)。断った要求には、空の標準出力と`error: {FrameError}`の1行を返し、2で終える。
pub fn answer(request: &[u8]) -> Reply {
    match split_header(request).and_then(read_request) {
        Ok(frame) => answer_frame(&frame),
        Err(error) => Reply {
            stdout: Vec::new(),
            stderr: format!("error: {error}\n").into_bytes(),
            ended: Ended::Code(2),
        },
    }
}

fn answer_frame(frame: &RequestFrame) -> Reply {
    let source = AnswerSource {
        answers: &frame.answers,
        missing: RefCell::new(Vec::new()),
    };
    let session = frame.with_request(|request| Session::load(request, &source));
    let mut stdout = header();
    let missing = source.missing.into_inner();
    // 足りない鍵の回は見つけるところだけを行い、型検査より後の段階を流さない。仮の答えで出た診断は捨てる
    // (docs/spec/seam.mdの「応答」)
    if !missing.is_empty() {
        stdout.push_str(&write_missing(&missing));
        return Reply {
            stdout: stdout.into_bytes(),
            stderr: Vec::new(),
            ended: Ended::Code(0),
        };
    }
    let diagnostics = match frame.kind {
        Kind::Check | Kind::Library => session.check().diagnostics,
        Kind::Lir => {
            // フロントエンドはLIRをテキストにするだけで`Trusted`を作らないので、安全な`lower`を使う
            let compiled = session.compile_with(eml_core_ir::lower);
            if let Some(program) = &compiled.program {
                stdout.push_str(&eml_lir::text::write(program));
            }
            compiled.diagnostics
        }
    };
    Reply {
        stdout: stdout.into_bytes(),
        stderr: render(&diagnostics, session.files()).into_bytes(),
        ended: Ended::Code(if has_errors(&diagnostics) { 1 } else { 0 }),
    }
}

/// 要求の答えの表を引くソース。表にない鍵は問われた順に覚え、仮に`NotFound`と答える。読み込みの段は各鍵を1度だけ
/// 問う(docs/spec/modules.mdの「モジュール」)ので、覚えた鍵は繰り返さない。
struct AnswerSource<'a> {
    answers: &'a Answers,
    missing: RefCell<Vec<Key>>,
}

impl ModuleSource for AnswerSource<'_> {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        let key = Key {
            package,
            path: path.clone(),
        };
        match self.answers.get(&key) {
            Some(answer) => answer.clone(),
            None => {
                self.missing.borrow_mut().push(key);
                Err(ReadError::NotFound)
            }
        }
    }
}

/// Sが答える鍵の数の上限(docs/spec/seam.mdの「回」)。どの回も鍵を1つ以上足すので、回の数は`MAX_KEYS + 1`以下である。
pub const MAX_KEYS: usize = 65_536;

/// Fの標準出力と標準エラーの、それぞれのバイト数の上限(docs/spec/seam.mdの「回」)。
pub const MAX_OUTPUT: u64 = 1 << 30;

/// 回の結果。誤りの旗と診断はFの最後の応答のもので、`lir`は見出しを除いた本文である。`read`は答えた鍵を
/// (パッケージの番号、モジュールのパス)の順に並べたもの(docs/spec/seam.mdの「回」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exchanged {
    pub errors: bool,
    pub diagnostics: String,
    pub lir: Option<String>,
    pub read: Vec<Key>,
}

/// 継ぎ目の誤り。回がFの応答を断る理由である(docs/spec/seam.mdの「回」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeamError {
    /// FがSIGINTかSIGTERMで止まった。`terminated`はSIGTERMのとき真である。
    Interrupted { terminated: bool },
    /// Fが0と1以外のコードで終わったか、ほかのシグナルで止まった。`code`が`None`ならシグナルである。`stderr`は
    /// Fの標準エラーのバイトで、Sはこれを写してから自分の行を書く。
    Failed { code: Option<i32>, stderr: Vec<u8> },
    /// 標準出力か標準エラーが`MAX_OUTPUT`を超えた。
    OutputTooLarge,
    /// 応答の要約値が`DIGEST`と違う。
    Digest { found: String },
    /// 応答の標準出力が見出しかフレームの文法を外れる。`offset`は標準出力の頭から数えたバイトの位置である。
    Malformed {
        offset: usize,
        expected: &'static str,
    },
    /// 足りない鍵の応答が、グラフにないパッケージを名指した。
    UnknownPackage(u32),
    /// 足りない鍵の応答が、答えた鍵か、同じ応答の中で前に問うた鍵を問うた。
    AskedTwice(Key),
    /// 答えた鍵が`MAX_KEYS`を超える。
    TooManyKeys,
    /// 足りない鍵の応答が、診断を持つか、1で終わった。
    MissingWithDiagnostics,
    /// `check`か`library`の要求への応答がLIRを持つ。
    LirForKind(Kind),
    /// 1で終わった応答がLIRを持つ。
    LirWithErrors,
    /// `lir`の要求への0で終わった最後の応答が、LIRを持たない。
    NoLir,
    /// 標準エラーがUTF-8でない。
    DiagnosticsNotUtf8,
}

impl fmt::Display for SeamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SeamError::Interrupted { terminated: false } => write!(f, "interrupted"),
            SeamError::Interrupted { terminated: true } => write!(f, "terminated"),
            SeamError::Failed {
                code: Some(code), ..
            } => write!(f, "failed (exit code {code})"),
            SeamError::Failed { code: None, .. } => write!(f, "failed (killed)"),
            SeamError::OutputTooLarge => write!(f, "an output exceeds {MAX_OUTPUT} bytes"),
            SeamError::Digest { found } => {
                write!(f, "its seam digest is {found}; this eml has {DIGEST}")
            }
            SeamError::Malformed { offset, expected } => {
                write!(f, "malformed response: byte {offset}: expected {expected}")
            }
            SeamError::UnknownPackage(n) => {
                write!(f, "asked for package {n}, which is not in the graph")
            }
            SeamError::AskedTwice(key) => write!(
                f,
                "asked for {} of package {} twice",
                quote(&key.path.dotted()),
                key.package.index()
            ),
            SeamError::TooManyKeys => write!(f, "asked for more than {MAX_KEYS} modules"),
            SeamError::MissingWithDiagnostics => {
                write!(f, "a missing-keys response has diagnostics")
            }
            SeamError::LirForKind(kind) => write!(f, "a {} request got LIR", kind.word()),
            SeamError::LirWithErrors => write!(f, "an answer with errors has LIR"),
            SeamError::NoLir => write!(f, "an answer without errors to a lir request has no LIR"),
            SeamError::DiagnosticsNotUtf8 => write!(f, "the diagnostics are not UTF-8"),
        }
    }
}

impl std::error::Error for SeamError {}

/// 足りない鍵の回を流す(docs/spec/seam.mdの「回」)。回ごとに、答えの表を持つ要求を見出しつきで`front`に渡し、
/// 応答を1〜5の順に確かめる。足りない鍵の応答なら、各鍵に`source`から1度だけ答えて繰り返し、最後の応答なら
/// その中身を返す。`front`の誤りはそのまま返す。テキストを返すだけで`Trusted`を作らないので、安全である。
///
/// # Panics
///
/// `kind`が`Library`であることと、対象が`Target::Library`であることが一致しないとき(`write_request`と同じ)。
pub fn exchange(
    kind: Kind,
    request: &Request<'_>,
    source: &dyn ModuleSource,
    mut front: impl FnMut(&[u8]) -> Result<Reply, SeamError>,
) -> Result<Exchanged, SeamError> {
    let packages = request.packages.names().len();
    let mut answers = Answers::new();
    loop {
        let mut bytes = header();
        bytes.push_str(&write_request(kind, request, &answers));
        let reply = front(bytes.as_bytes())?;
        match checked(kind, reply)? {
            Response::Missing(keys) => {
                // 応答のどの鍵も確かめてから読む。断る応答のためにソースを読まない
                let mut asked = BTreeSet::new();
                for key in keys {
                    let n = key.package.index();
                    if n >= packages {
                        return Err(SeamError::UnknownPackage(n as u32));
                    }
                    if answers.contains_key(&key) || asked.contains(&key) {
                        return Err(SeamError::AskedTwice(key));
                    }
                    if answers.len() + asked.len() >= MAX_KEYS {
                        return Err(SeamError::TooManyKeys);
                    }
                    asked.insert(key);
                }
                for key in asked {
                    let answer = source.read(key.package, &key.path);
                    answers.insert(key, answer);
                }
            }
            Response::Last {
                errors,
                diagnostics,
                lir,
            } => {
                return Ok(Exchanged {
                    errors,
                    diagnostics,
                    lir,
                    read: answers.into_keys().collect(),
                });
            }
        }
    }
}

/// 確かめを通った応答の中身。
enum Response {
    Missing(Vec<Key>),
    Last {
        errors: bool,
        diagnostics: String,
        lir: Option<String>,
    },
}

/// 応答を、docs/spec/seam.mdの「回」の1〜4の順に確かめる。5の鍵の確認は、グラフと答えの表を持つ呼び手が行う。
fn checked(kind: Kind, reply: Reply) -> Result<Response, SeamError> {
    let code = match reply.ended {
        Ended::Interrupted => return Err(SeamError::Interrupted { terminated: false }),
        Ended::Terminated => return Err(SeamError::Interrupted { terminated: true }),
        Ended::Code(code @ (0 | 1)) => code,
        Ended::Code(code) => return Err(failed(Some(code), &reply.stderr)),
        Ended::Killed => return Err(failed(None, &reply.stderr)),
    };
    if too_large(&reply.stdout) || too_large(&reply.stderr) {
        return Err(SeamError::OutputTooLarge);
    }
    let head = header().len();
    let body = split_header(&reply.stdout).map_err(|error| match error {
        FrameError::Digest { found } => SeamError::Digest { found },
        _ => SeamError::Malformed {
            offset: 0,
            expected: "an `eml-lir <digest>` line",
        },
    })?;
    let malformed = |error: FrameError| match error {
        FrameError::At { offset, expected } => SeamError::Malformed {
            offset: head + offset,
            expected,
        },
        // `read_missing`が返すのは`At`だけである
        _ => SeamError::Malformed {
            offset: head,
            expected: "a `missing` record",
        },
    };
    // LIRのテキストは配置、エフェクト、`chandle`、`cfn`、`entry`のどれかの行で始まり、`missing`で始まらない
    // (docs/spec/lir.mdの「テキストの形」)ので、頭の語で応答を分けられる
    if body.starts_with(b"missing") {
        if code != 0 || !reply.stderr.is_empty() {
            return Err(SeamError::MissingWithDiagnostics);
        }
        return read_missing(body).map(Response::Missing).map_err(malformed);
    }
    let diagnostics = String::from_utf8(reply.stderr).map_err(|_| SeamError::DiagnosticsNotUtf8)?;
    let errors = code == 1;
    if body.is_empty() {
        if kind == Kind::Lir && !errors {
            return Err(SeamError::NoLir);
        }
        return Ok(Response::Last {
            errors,
            diagnostics,
            lir: None,
        });
    }
    if kind != Kind::Lir {
        return Err(SeamError::LirForKind(kind));
    }
    if errors {
        return Err(SeamError::LirWithErrors);
    }
    match std::str::from_utf8(body) {
        Ok(text) => Ok(Response::Last {
            errors,
            diagnostics,
            lir: Some(text.to_string()),
        }),
        Err(error) => Err(SeamError::Malformed {
            offset: head + error.valid_up_to(),
            expected: "UTF-8",
        }),
    }
}

/// `Failed`の誤り。写す標準エラーが上限を超えていれば、写さずに上限の誤りにする。
fn failed(code: Option<i32>, stderr: &[u8]) -> SeamError {
    if too_large(stderr) {
        return SeamError::OutputTooLarge;
    }
    SeamError::Failed {
        code,
        stderr: stderr.to_vec(),
    }
}

fn too_large(bytes: &[u8]) -> bool {
    bytes.len() as u64 > MAX_OUTPUT
}

/// フレームの本文を記録ごとに読む。記録は`word (" " field)* "\n"`で、欄は数、語、`quote`した文字列のどれかである。
/// 割り当てるのは読んだ文字列だけなので、読み手の使う記憶は読んだバイトに比例する。
struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(body: &'a [u8]) -> Result<Reader<'a>, FrameError> {
        match std::str::from_utf8(body) {
            Ok(text) => Ok(Reader { text, at: 0 }),
            Err(error) => Err(FrameError::At {
                offset: error.valid_up_to(),
                expected: "UTF-8",
            }),
        }
    }

    fn done(&self) -> bool {
        self.at == self.text.len()
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn refuse(&self, expected: &'static str) -> FrameError {
        FrameError::At {
            offset: self.at,
            expected,
        }
    }

    /// 今の位置の語`[a-z][a-z0-9]*`。読み進めない。
    fn next_word(&self) -> Option<&'a str> {
        let rest = self.rest();
        if !rest.starts_with(|c: char| c.is_ascii_lowercase()) {
            return None;
        }
        let end = rest
            .bytes()
            .position(|b| !(b.is_ascii_lowercase() || b.is_ascii_digit()))
            .unwrap_or(rest.len());
        Some(&rest[..end])
    }

    /// 欄の前の空白1つ。記録の頭では何も読まない。
    fn separator(&mut self) -> Result<(), FrameError> {
        let head = self.at == 0 || self.text.as_bytes()[self.at - 1] == b'\n';
        if head {
            return Ok(());
        }
        if self.rest().as_bytes().first() != Some(&b' ') {
            return Err(self.refuse("one space"));
        }
        self.at += 1;
        Ok(())
    }

    /// `options`のどれかの語。ほかの語は、その語の頭を位置にして断る。
    fn one_of<T: Copy>(
        &mut self,
        expected: &'static str,
        options: &[(&str, T)],
    ) -> Result<T, FrameError> {
        self.separator()?;
        let word = self.next_word().ok_or_else(|| self.refuse(expected))?;
        let value = options
            .iter()
            .find(|(own, _)| *own == word)
            .ok_or_else(|| self.refuse(expected))?
            .1;
        self.at += word.len();
        Ok(value)
    }

    /// 決まった語`word`で始まる記録。
    fn keyword(&mut self, word: &str, expected: &'static str) -> Result<(), FrameError> {
        if self.next_word() != Some(word) {
            return Err(self.refuse(expected));
        }
        self.at += word.len();
        Ok(())
    }

    /// 数`"0" | [1-9][0-9]*`で、2^32−1以下のもの。
    fn number(&mut self) -> Result<u32, FrameError> {
        self.separator()?;
        let rest = self.rest();
        let end = rest
            .bytes()
            .position(|b| !b.is_ascii_digit())
            .unwrap_or(rest.len());
        let digits = &rest[..end];
        if digits.is_empty() {
            return Err(self.refuse("a number"));
        }
        if digits.len() > 1 && digits.starts_with('0') {
            return Err(self.refuse("a number without leading zeros"));
        }
        let value = digits
            .parse::<u32>()
            .map_err(|_| self.refuse("a number at most 4294967295"))?;
        self.at += end;
        Ok(value)
    }

    /// `quote`が書く綴りの文字列。
    fn string(&mut self) -> Result<String, FrameError> {
        self.separator()?;
        self.quoted()
    }

    fn quoted(&mut self) -> Result<String, FrameError> {
        let (value, used) = unquote(self.rest()).ok_or_else(|| self.refuse("a quoted string"))?;
        self.at += used;
        Ok(value)
    }

    /// 点でつないだモジュールのパスの文字列。どのセグメントもモジュールの名前なので、パスと文字列は1対1である。
    fn module_path(&mut self) -> Result<ModulePath, FrameError> {
        self.separator()?;
        let at = self.at;
        let dotted = self.quoted()?;
        let segments: Vec<String> = dotted.split('.').map(str::to_string).collect();
        if !segments.iter().all(|segment| module_segment(segment)) {
            return Err(FrameError::At {
                offset: at,
                expected: "a module path",
            });
        }
        Ok(ModulePath(segments))
    }

    /// 記録の終わりのLF。
    fn end(&mut self) -> Result<(), FrameError> {
        if self.rest().as_bytes().first() != Some(&b'\n') {
            return Err(self.refuse("the end of the record"));
        }
        self.at += 1;
        Ok(())
    }
}
