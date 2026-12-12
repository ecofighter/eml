//! JITのホストの置き場所の規則のテスト (docs/implementation/architecture.mdの「`eml_jit`の内部」)。コード生成器と
//! 実行系の規則は`eml_native`の`tests/placement.rs`にある。走査は`eml_native`のものと同じで、まずコメントと文字列の
//! リテラルを空白にするので、規則が見るのはコードだけである。Craneliftの設定の名前を探す規則は文字列も見る。
use std::path::{Path, PathBuf};

const JIT: &str = "docs/implementation/architecture.mdの「`eml_jit`の内部」";

struct Source {
    /// crateの`src/`からの道。区切りは`/`である。
    path: String,
    /// コメントと文字列のリテラルを空白にした文。
    code: String,
    /// コメントだけを空白にした文。Craneliftの設定の名前のように、文字列で書く名前を探すのに使う。
    code_and_strings: String,
}

fn crate_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/")
        .join(name)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn sources(name: &str) -> Vec<Source> {
    let root = crate_dir(name).join("src");
    let mut paths = Vec::new();
    walk(&root, &mut paths);
    paths.sort();
    paths
        .into_iter()
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .map(|path| {
            let text = std::fs::read_to_string(&path).unwrap();
            Source {
                path: path
                    .strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
                code: squeeze(&blank(&text, true)),
                code_and_strings: squeeze(&blank(&text, false)),
            }
        })
        .collect()
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `src/trust.rs`の`blank_comments_and_strings`と同じである。`strings`が偽なら、文字列のリテラルは残す。生の文字列は
/// 扱わない。どのソースのファイルにも生の文字列がないことは、`src/trust.rs`が確かめる。
fn blank(text: &str, strings: bool) -> String {
    let s: Vec<char> = text.chars().collect();
    let mut out = s.clone();
    let mut i = 0;
    let clear = |out: &mut Vec<char>, from: usize, to: usize| {
        for c in &mut out[from..to] {
            if *c != '\n' {
                *c = ' ';
            }
        }
    };
    while i < s.len() {
        if s[i] == '/' && s.get(i + 1) == Some(&'/') {
            let end = (i..s.len()).find(|&j| s[j] == '\n').unwrap_or(s.len());
            clear(&mut out, i, end);
            i = end;
        } else if s[i] == '/' && s.get(i + 1) == Some(&'*') {
            let end = (i + 2..s.len() - 1)
                .find(|&j| s[j] == '*' && s[j + 1] == '/')
                .map_or(s.len(), |j| j + 2);
            clear(&mut out, i, end);
            i = end;
        } else if s[i] == '"' {
            let mut j = i + 1;
            while j < s.len() && s[j] != '"' {
                j += if s[j] == '\\' { 2 } else { 1 };
            }
            if strings {
                clear(&mut out, i, (j + 1).min(s.len()));
            }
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

/// 識別子の文字でない文字の隣の空白を除く。だから`ins().load`のような形は、rustfmtが行を折った所でも合う。
fn squeeze(code: &str) -> String {
    let s: Vec<char> = code.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < s.len() {
        if s[i].is_whitespace() {
            let end = (i..s.len())
                .find(|&j| !s[j].is_whitespace())
                .unwrap_or(s.len());
            let between_idents = out.chars().last().is_some_and(is_ident)
                && s.get(end).is_some_and(|&c| is_ident(c));
            if between_idents {
                out.push(' ');
            }
            i = end;
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    out
}

/// `pattern`が`code`に現れる回数。`word`なら、前後が識別子の文字でない所だけを数える (`grep -w`)。
fn count(code: &str, pattern: &str, word: bool) -> usize {
    code.match_indices(pattern)
        .filter(|&(at, _)| {
            !word
                || (!code[..at].chars().next_back().is_some_and(is_ident)
                    && !code[at + pattern.len()..]
                        .chars()
                        .next()
                        .is_some_and(is_ident))
        })
        .count()
}

/// `pattern`をコードに持つファイル。
fn files_with(sources: &[Source], pattern: &str, word: bool) -> Vec<String> {
    sources
        .iter()
        .filter(|source| count(&source.code, pattern, word) > 0)
        .map(|source| source.path.clone())
        .collect()
}

fn jit() -> Vec<Source> {
    sources("eml_jit")
}

/// `#[cfg(test)]`の項目 (属性の付いた`mod`、`fn`、`use`など) を除いた、テストでないコード。属性のすぐ後の`;`か、対応する
/// `{}`までを除くので、ファイルの途中にあるテストのmodule (`lib.rs`の`mod trust;`) の後ろも走査する。
fn outside_tests(source: &Source) -> String {
    let code = &source.code;
    let mut out = String::new();
    let mut at = 0;
    while let Some(found) = ["#[cfg(test)]", "#[cfg(all(test"]
        .iter()
        .filter_map(|attribute| code[at..].find(attribute).map(|n| at + n))
        .min()
    {
        out.push_str(&code[at..found]);
        let rest = &code[found..];
        let end = match rest.find([';', '{']) {
            Some(n) if rest.as_bytes()[n] == b';' => n + 1,
            Some(n) => {
                let mut depth = 0;
                rest[n..]
                    .char_indices()
                    .find_map(|(k, c)| {
                        depth += i32::from(c == '{') - i32::from(c == '}');
                        (depth == 0).then_some(n + k + 1)
                    })
                    .expect("the braces of a test item close")
            }
            None => rest.len(),
        };
        at = found + end;
    }
    out.push_str(&code[at..]);
    out
}

#[test]
fn no_thread_locals() {
    let found = files_with(&jit(), "thread_local", false);
    assert!(
        found.is_empty(),
        "eml_jit uses thread-locals in {found:?} ({JIT})"
    );
}

/// モードを選ぶのはマシンの`RunConfig`の1つの印で、`Checked`を名指すのは`jit.rs`だけである。
#[test]
fn checked_mode_is_named_only_in_the_machine() {
    let found: Vec<String> = jit()
        .iter()
        .filter(|source| count(&outside_tests(source), "Checked", true) > 0)
        .map(|source| source.path.clone())
        .collect();
    assert_eq!(found, ["jit.rs"], "Checked is named outside tests ({JIT})");
}

/// ホストは関数もデータの物も自分では宣言しない。宣言は`eml_native`の`names::Symbols`を通し、リンケージもそこが決める
/// (docs/spec/native.mdの「記号の名前」)。テストは`Linkage`を名指さないので、ファイル全体を見る。
#[test]
fn the_host_declares_only_through_symbols() {
    for name in [
        "declare_function(",
        "declare_data(",
        "declare_anonymous_function",
        "declare_anonymous_data",
        "Linkage::",
    ] {
        let found = files_with(&jit(), name, false);
        assert!(found.is_empty(), "{name} appears in {found:?} ({JIT})");
    }
}

#[test]
fn jit_module_is_named_only_in_the_machine_and_the_bridge_table() {
    // マシンのmoduleは`jit.rs`が、橋渡しの表のmoduleは`bridges.rs`が持つ
    assert_eq!(
        files_with(&jit(), "JITModule", false),
        ["bridges.rs", "jit.rs"],
        "JITModule is named only in bridges.rs and jit.rs ({JIT})"
    );
}

#[test]
fn ctx_and_heap_are_not_named() {
    let sources = jit();
    let mut found = Vec::new();
    for name in ["eml_heap", "Ctx<", "Heap<"] {
        found.extend(files_with(&sources, name, false));
    }
    assert!(
        found.is_empty(),
        "Ctx, Heap or eml_heap is named in {found:?} ({JIT})"
    );
}

/// コードを作るのは`eml_native`である。ホストは命令を書かず、フラグも組まない。設定の名前は文字列で書くので、文字列も
/// 見る。
#[test]
fn the_host_generates_no_code() {
    let sources = jit();
    for name in [
        ".ins().",
        "FunctionBuilder",
        "settings::builder",
        "preserve_frame_pointers",
        "set_srcloc",
        "CallConv::Tail",
    ] {
        let found: Vec<&str> = sources
            .iter()
            .filter(|source| count(&source.code_and_strings, name, false) > 0)
            .map(|source| source.path.as_str())
            .collect();
        assert!(found.is_empty(), "{name} appears in {found:?} ({JIT})");
    }
}

#[test]
fn code_cites_only_spec_and_implementation() {
    // 接頭辞を実行時につなぐのは、このファイルに書いた接頭辞そのものを引用と数えないためである
    let docs = ["docs", ""].join("/");
    let mut cited = 0;
    let mut found = Vec::new();
    let mut paths = Vec::new();
    walk(&crate_dir("eml_jit"), &mut paths);
    for path in paths {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (at, _) in text.match_indices(docs.as_str()) {
            let rest = &text[at + docs.len()..];
            if rest.starts_with("spec/") || rest.starts_with("implementation/") {
                cited += 1;
            } else {
                found.push(path.clone());
            }
        }
    }
    assert!(cited > 0);
    assert!(
        found.is_empty(),
        "{found:?} cite docs outside spec and implementation ({JIT})"
    );
}
