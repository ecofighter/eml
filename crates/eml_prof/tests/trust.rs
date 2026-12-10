//! `unsafe`の置き場所、atomicの順序、シグナルの文脈で動く道のlintを、ソースを読んで固定する
//! (docs/implementation/architecture.mdの「`eml_prof`の内部」)。走査はまずコメントと文字列のリテラルを空白にし、位置を
//! 保つ。`crates/eml_sched/tests/scan.rs`と同じ形だが、crateをまたいで補助を分け合わないので、ここに小さく写す。
use std::path::{Path, PathBuf};

/// `unsafe`、`asm!`、`extern`の関数を書いてよいファイル。
const UNSAFE_FILES: &[&str] = &["sys.rs"];

/// シグナルの文脈で動く道が持つlint。panicに届く書き方、確かめない算術、添え字をコンパイルの誤りにする。
const DENY: &str = "deny(clippy::arithmetic_side_effects,clippy::indexing_slicing,clippy::unwrap_used,clippy::expect_used,clippy::panic)";

/// moduleのすべてがシグナルの文脈の道に入るファイル。
const DENY_FILES: &[&str] = &["ring.rs", "walk.rs"];

/// 自分のファイルの残りはそうでないが、シグナルの文脈の道に入る関数。`(ファイル, 名前)`である。
const DENY_FNS: &[(&str, &str)] = &[
    ("sys.rs", "get"),
    ("sys.rs", "eml_prof_on_sigprof"),
    ("sys.rs", "registers"),
    ("table.rs", "lookup"),
    ("table.rs", "lo"),
    ("table.rs", "live"),
    ("table.rs", "asked"),
];

/// シグナルの文脈の道に入る`impl`。空白を除いた`impl`の頭である。
const DENY_IMPLS: &[(&str, &str)] = &[("sys.rs", "implLive{"), ("sys.rs", "implWordsforLive{")];

/// 関数の頭で、属性と`fn`の間に書いてよい語。文字列を空白にするので、`extern "C"`は`extern`になる。
const QUALIFIERS: &[&str] = &["pub(crate)", "unsafe", "extern"];

struct Source {
    /// crateの`src/`からの道。
    path: String,
    /// コメントと文字列のリテラルを空白にした文。
    blanked: String,
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// `src/`の下のすべての`.rs`のファイルを、道の順に返す。走査器は生の文字列を読まないので、それを持つファイルは断る。
fn sources() -> Vec<Source> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut paths = Vec::new();
    walk(&root, &mut paths);
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path).unwrap();
            let blanked = blank(&text);
            let path = path
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            for raw in ["r\"", "r#\""] {
                for (at, _) in blanked.match_indices(raw) {
                    assert!(
                        blanked[..at].chars().next_back().is_some_and(is_ident),
                        "{path} has a raw string, which the scanner does not read"
                    );
                }
            }
            Source { path, blanked }
        })
        .collect()
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// コメント、文字列のリテラル、文字のリテラルを空白にし、改行は残す。
fn blank(text: &str) -> String {
    let s: Vec<char> = text.chars().collect();
    let mut out = s.clone();
    let clear = |out: &mut Vec<char>, from: usize, to: usize| {
        for c in &mut out[from..to.min(s.len())] {
            if *c != '\n' {
                *c = ' ';
            }
        }
    };
    let mut i = 0;
    while i < s.len() {
        if s[i] == '/' && s.get(i + 1) == Some(&'/') {
            let end = (i..s.len()).find(|&j| s[j] == '\n').unwrap_or(s.len());
            clear(&mut out, i, end);
            i = end;
        } else if s[i] == '/' && s.get(i + 1) == Some(&'*') {
            let end = (i + 2..s.len().saturating_sub(1))
                .find(|&j| s[j] == '*' && s[j + 1] == '/')
                .map_or(s.len(), |j| j + 2);
            clear(&mut out, i, end);
            i = end;
        } else if s[i] == '"' {
            let mut j = i + 1;
            while j < s.len() && s[j] != '"' {
                j += if s[j] == '\\' { 2 } else { 1 };
            }
            clear(&mut out, i, j + 1);
            i = j + 1;
        } else if s[i] == '\'' && s.get(i + 2) == Some(&'\'') {
            clear(&mut out, i, i + 3);
            i += 3;
        } else if s[i] == '\'' && s.get(i + 1) == Some(&'\\') {
            let end = (i + 2..s.len())
                .find(|&j| s[j] == '\'')
                .unwrap_or(s.len() - 1);
            clear(&mut out, i, end + 1);
            i = end + 1;
        } else {
            i += 1;
        }
    }
    out.into_iter().collect()
}

/// `code`に語`word`が、識別子の文字に挟まれずに現れる回数。
fn words(code: &str, word: &str) -> usize {
    code.match_indices(word)
        .filter(|&(at, _)| {
            let before = code[..at].chars().next_back().is_some_and(is_ident);
            let after = code[at + word.len()..].chars().next().is_some_and(is_ident);
            !before && !after
        })
        .count()
}

/// 空白をすべて除き、rustfmtが折った並びの末尾の`,`も除いた文。
fn squeezed(code: &str) -> String {
    let mut out: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    while out.contains(",)") {
        out = out.replace(",)", ")");
    }
    out
}

#[test]
fn the_files_with_unsafe_are_listed() {
    let found: Vec<String> = sources()
        .into_iter()
        .filter(|source| {
            words(&source.blanked, "unsafe") > 0
                || words(&source.blanked, "extern") > 0
                || source.blanked.contains("asm!")
        })
        .map(|source| source.path)
        .collect();
    assert_eq!(found, UNSAFE_FILES);
    let lib = sources()
        .into_iter()
        .find(|source| source.path == "lib.rs")
        .unwrap();
    assert!(squeezed(&lib.blanked).contains("#![deny(unsafe_code)]"));
}

/// atomicの読み書きはどれも`SeqCst`である。弱い順序を前提にした論証はどこにもない。
#[test]
fn the_orderings_are_seqcst() {
    let mut seqcst = 0;
    for source in sources() {
        for weak in ["Relaxed", "Acquire", "Release", "AcqRel"] {
            assert_eq!(
                words(&source.blanked, weak),
                0,
                "{} names {weak}",
                source.path
            );
        }
        seqcst += words(&source.blanked, "SeqCst");
    }
    assert!(seqcst > 0);
}

#[test]
fn the_handler_path_denies_panics() {
    let sources = sources();
    let squeezed_of = |file: &str| {
        let source = sources
            .iter()
            .find(|source| source.path == file)
            .unwrap_or_else(|| panic!("no {file}"));
        squeezed(&source.blanked)
    };
    for file in DENY_FILES {
        assert!(
            squeezed_of(file).starts_with(&format!("#![{DENY}]")),
            "{file} does not begin with #![{DENY}]"
        );
    }
    for (file, name) in DENY_FNS {
        let code = squeezed_of(file);
        let at = code
            .find(&format!("fn{name}("))
            .unwrap_or_else(|| panic!("{file} has no fn {name}"));
        let mut attributes = &code[..at];
        while let Some(rest) = QUALIFIERS
            .iter()
            .find_map(|qualifier| attributes.strip_suffix(qualifier))
        {
            attributes = rest;
        }
        assert!(
            attributes.ends_with(&format!("#[{DENY}]")),
            "{file}: fn {name} does not carry #[{DENY}]"
        );
    }
    for (file, head) in DENY_IMPLS {
        let code = squeezed_of(file);
        let at = code
            .find(head)
            .unwrap_or_else(|| panic!("{file} has no {head}"));
        assert!(
            code[..at].ends_with(&format!("#[{DENY}]")),
            "{file}: {head} does not carry #[{DENY}]"
        );
    }
}
