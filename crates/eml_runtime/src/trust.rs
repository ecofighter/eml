//! `unsafe`の一覧のテスト (docs/implementation/testing.mdの「`eml_runtime`の検証」)。`unsafe`を書いてよいファイルをここで
//! 固定する。走査は`eml_jit`の`trust.rs`と同じである。

/// 調べるファイル。`src/`のこのmodule以外をすべて載せる (`every_source_file_is_listed`が確かめる)。
const FILES: &[(&str, &str)] = &[
    ("lib.rs", include_str!("lib.rs")),
    ("abi.rs", include_str!("abi.rs")),
    ("enter.rs", include_str!("enter.rs")),
    ("entries.rs", include_str!("entries.rs")),
    ("image.rs", include_str!("image.rs")),
    ("worker.rs", include_str!("worker.rs")),
    ("run.rs", include_str!("run.rs")),
    ("loads.rs", include_str!("loads.rs")),
    ("session.rs", include_str!("session.rs")),
    ("exec.rs", include_str!("exec.rs")),
    ("mode.rs", include_str!("mode.rs")),
    ("census.rs", include_str!("census.rs")),
    ("constants.rs", include_str!("constants.rs")),
    ("services.rs", include_str!("services.rs")),
    ("stack.rs", include_str!("stack.rs")),
    ("trace.rs", include_str!("trace.rs")),
    ("limits.rs", include_str!("limits.rs")),
    ("limits/tests.rs", include_str!("limits/tests.rs")),
    ("heap.rs", include_str!("heap.rs")),
    ("effects.rs", include_str!("effects.rs")),
    ("rows.rs", include_str!("rows.rs")),
    ("rows/concat.rs", include_str!("rows/concat.rs")),
    ("rows/handle.rs", include_str!("rows/handle.rs")),
    ("rows/sync.rs", include_str!("rows/sync.rs")),
    ("rows/region.rs", include_str!("rows/region.rs")),
    ("rows/region/tests.rs", include_str!("rows/region/tests.rs")),
    ("gui.rs", include_str!("gui.rs")),
    ("tls.rs", include_str!("tls.rs")),
    ("rows/blocking.rs", include_str!("rows/blocking.rs")),
    (
        "rows/blocking/fixtures.rs",
        include_str!("rows/blocking/fixtures.rs"),
    ),
    (
        "rows/blocking/tasks.rs",
        include_str!("rows/blocking/tasks.rs"),
    ),
    (
        "rows/blocking/scripts.rs",
        include_str!("rows/blocking/scripts.rs"),
    ),
    ("rows/task/mod.rs", include_str!("rows/task/mod.rs")),
    ("rows/task/atomic.rs", include_str!("rows/task/atomic.rs")),
    ("rows/task/async_.rs", include_str!("rows/task/async_.rs")),
    (
        "rows/task/async_/tasks.rs",
        include_str!("rows/task/async_/tasks.rs"),
    ),
    (
        "rows/task/async_/scripts.rs",
        include_str!("rows/task/async_/scripts.rs"),
    ),
    ("rows/task/chan.rs", include_str!("rows/task/chan.rs")),
    (
        "rows/task/chan/tasks.rs",
        include_str!("rows/task/chan/tasks.rs"),
    ),
    (
        "rows/task/chan/scripts.rs",
        include_str!("rows/task/chan/scripts.rs"),
    ),
    ("rows/task/stream.rs", include_str!("rows/task/stream.rs")),
    (
        "rows/task/stream/tasks.rs",
        include_str!("rows/task/stream/tasks.rs"),
    ),
    (
        "rows/task/stream/scripts.rs",
        include_str!("rows/task/stream/scripts.rs"),
    ),
    ("rows/task/exec.rs", include_str!("rows/task/exec.rs")),
    (
        "rows/task/exec/tasks.rs",
        include_str!("rows/task/exec/tasks.rs"),
    ),
    ("rows/task/net.rs", include_str!("rows/task/net.rs")),
    (
        "rows/task/net/tasks.rs",
        include_str!("rows/task/net/tasks.rs"),
    ),
    (
        "rows/task/net/scripts.rs",
        include_str!("rows/task/net/scripts.rs"),
    ),
    ("rows/task/tls.rs", include_str!("rows/task/tls.rs")),
    (
        "rows/task/tls/tasks.rs",
        include_str!("rows/task/tls/tasks.rs"),
    ),
    (
        "rows/task/tls/scripts.rs",
        include_str!("rows/task/tls/scripts.rs"),
    ),
    ("rows/task/gui.rs", include_str!("rows/task/gui.rs")),
    (
        "rows/task/gui/tasks.rs",
        include_str!("rows/task/gui/tasks.rs"),
    ),
    (
        "rows/task/gui/scripts.rs",
        include_str!("rows/task/gui/scripts.rs"),
    ),
    ("gate.rs", include_str!("gate.rs")),
    ("closures.rs", include_str!("closures.rs")),
    ("c.rs", include_str!("c.rs")),
    ("par.rs", include_str!("par.rs")),
    ("process.rs", include_str!("process.rs")),
    ("arch/mod.rs", include_str!("arch/mod.rs")),
    ("arch/aarch64.rs", include_str!("arch/aarch64.rs")),
    ("arch/x86_64_sysv.rs", include_str!("arch/x86_64_sysv.rs")),
    ("arch/x86_64_win64.rs", include_str!("arch/x86_64_win64.rs")),
    ("arch/unsupported.rs", include_str!("arch/unsupported.rs")),
];

/// 調べないファイル。このmoduleだけである。
const SKIPPED: &[&str] = &["trust.rs"];

/// `unsafe`を持ち、先頭に`#![allow(unsafe_code)]`を置くファイル。
const UNSAFE_FILES: &[&str] = &[
    "abi.rs",
    "enter.rs",
    "entries.rs",
    "image.rs",
    "worker.rs",
    "run.rs",
    "loads.rs",
    "process.rs",
    "session.rs",
    "exec.rs",
    "census.rs",
    "constants.rs",
    "services.rs",
    "stack.rs",
    "trace.rs",
    "limits/tests.rs",
    "heap.rs",
    "effects.rs",
    "rows.rs",
    "rows/concat.rs",
    "rows/handle.rs",
    "rows/sync.rs",
    "rows/region.rs",
    "rows/region/tests.rs",
    "gui.rs",
    "tls.rs",
    "rows/blocking.rs",
    "rows/blocking/fixtures.rs",
    "rows/blocking/tasks.rs",
    "rows/blocking/scripts.rs",
    "rows/task/mod.rs",
    "rows/task/atomic.rs",
    "rows/task/async_.rs",
    "rows/task/async_/tasks.rs",
    "rows/task/async_/scripts.rs",
    "rows/task/chan.rs",
    "rows/task/chan/tasks.rs",
    "rows/task/chan/scripts.rs",
    "rows/task/stream.rs",
    "rows/task/stream/tasks.rs",
    "rows/task/stream/scripts.rs",
    "rows/task/exec.rs",
    "rows/task/exec/tasks.rs",
    "rows/task/net.rs",
    "rows/task/net/tasks.rs",
    "rows/task/net/scripts.rs",
    "rows/task/tls.rs",
    "rows/task/tls/tasks.rs",
    "rows/task/tls/scripts.rs",
    "rows/task/gui.rs",
    "rows/task/gui/tasks.rs",
    "rows/task/gui/scripts.rs",
    "gate.rs",
    "closures.rs",
    "c.rs",
    "par.rs",
    "arch/aarch64.rs",
    "arch/x86_64_sysv.rs",
    "arch/x86_64_win64.rs",
    "arch/unsupported.rs",
];

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// コメント、文字列、文字のリテラルを空白に置き換える。位置を保つので、後の探し方がずれない。生の文字列
/// (`r"`、`r#"`) は扱わない。どのファイルにもないことは`the_scanner_skips_comments_and_strings`が確かめる。
fn blank_comments_and_strings(text: &str) -> Vec<char> {
    let s: Vec<char> = text.chars().collect();
    let mut out = s.clone();
    let mut i = 0;
    let blank = |out: &mut Vec<char>, from: usize, to: usize| {
        for c in &mut out[from..to] {
            if *c != '\n' {
                *c = ' ';
            }
        }
    };
    while i < s.len() {
        if s[i] == '/' && s.get(i + 1) == Some(&'/') {
            let end = (i..s.len()).find(|&j| s[j] == '\n').unwrap_or(s.len());
            blank(&mut out, i, end);
            i = end;
        } else if s[i] == '/' && s.get(i + 1) == Some(&'*') {
            let end = (i + 2..s.len() - 1)
                .find(|&j| s[j] == '*' && s[j + 1] == '/')
                .map_or(s.len(), |j| j + 2);
            blank(&mut out, i, end);
            i = end;
        } else if s[i] == '"' {
            let mut j = i + 1;
            while j < s.len() && s[j] != '"' {
                j += if s[j] == '\\' { 2 } else { 1 };
            }
            blank(&mut out, i, (j + 1).min(s.len()));
            i = j + 1;
        } else if s[i] == '\'' && s.get(i + 2) == Some(&'\'') {
            blank(&mut out, i, i + 3);
            i += 3;
        } else if s[i] == '\'' && s.get(i + 1) == Some(&'\\') {
            let end = (i + 2..s.len())
                .find(|&j| s[j] == '\'')
                .unwrap_or(s.len() - 1);
            blank(&mut out, i, end + 1);
            i = end + 1;
        } else {
            i += 1;
        }
    }
    out
}

fn prepare(text: &str) -> String {
    blank_comments_and_strings(text).into_iter().collect()
}

/// 識別子`unsafe`が現れるか。`unsafe_code`のような長い識別子は数えない。
fn has_unsafe(text: &str) -> bool {
    let s: Vec<char> = prepare(text).chars().collect();
    let word: Vec<char> = "unsafe".chars().collect();
    s.windows(word.len()).enumerate().any(|(i, w)| {
        w == word.as_slice()
            && (i == 0 || !is_ident(s[i - 1]))
            && !s.get(i + word.len()).is_some_and(|&c| is_ident(c))
    })
}

/// 先頭の項目が`#![allow(unsafe_code)]`か。先頭のコメントは読み飛ばす。
fn starts_with_allow(text: &str) -> bool {
    prepare(text)
        .trim_start()
        .starts_with("#![allow(unsafe_code)]")
}

/// `allow(unsafe_code)`が現れる回数。空白を詰めて数える。
fn allow_count(text: &str) -> usize {
    let squeezed: String = prepare(text)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    squeezed.matches("allow(unsafe_code)").count()
}

#[test]
fn unsafe_stays_in_the_listed_files() {
    let with_unsafe: Vec<&str> = FILES
        .iter()
        .filter(|(_, text)| has_unsafe(text))
        .map(|(file, _)| *file)
        .collect();
    let with_allow: Vec<&str> = FILES
        .iter()
        .filter(|(_, text)| starts_with_allow(text))
        .map(|(file, _)| *file)
        .collect();
    let mut listed = UNSAFE_FILES.to_vec();
    listed.sort();
    let mut with_unsafe = with_unsafe;
    with_unsafe.sort();
    let mut with_allow = with_allow;
    with_allow.sort();
    assert_eq!(with_unsafe, listed, "unsafe appears outside the list");
    assert_eq!(
        with_allow, listed,
        "allow(unsafe_code) differs from the list"
    );
    for (file, text) in FILES {
        let expected = usize::from(UNSAFE_FILES.contains(file));
        assert_eq!(allow_count(text), expected, "{file}: allow(unsafe_code)");
    }
    let lib = FILES.iter().find(|(f, _)| *f == "lib.rs").unwrap().1;
    assert!(
        prepare(lib).contains("#![deny(unsafe_code)]"),
        "lib.rs lacks deny(unsafe_code)"
    );
}

#[test]
fn every_source_file_is_listed() {
    fn walk(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, root, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    walk(&root, &root, &mut files);
    files.sort();
    let mut listed: Vec<String> = FILES
        .iter()
        .map(|(f, _)| f.to_string())
        .chain(SKIPPED.iter().map(|f| f.to_string()))
        .collect();
    listed.sort();
    assert_eq!(files, listed);
}

#[test]
fn the_scanner_skips_comments_and_strings() {
    for text in [
        "// unsafe\n",
        "/* unsafe */\n",
        "const S: &str = \"unsafe\";\n",
        "const C: char = '\"'; // unsafe\n",
        "fn f<'a>(x: &'a str) {}\n",
        "#![deny(unsafe_code)]\n",
        "const S: &str = \"a \\\" unsafe\";\n",
    ] {
        assert!(!has_unsafe(text), "{text:?}");
    }
    assert!(has_unsafe("fn f() { unsafe { g() } }\n"));
    assert!(has_unsafe("const C: char = '\"'; unsafe fn f() {}\n"));
    assert!(has_unsafe("fn f<'a>() { unsafe { g() } }\n"));
    assert!(!starts_with_allow("// c\n#![deny(unsafe_code)]\n"));
    assert!(starts_with_allow("//! doc\n#![allow(unsafe_code)]\n"));
    assert_eq!(
        allow_count("// allow(unsafe_code)\n\"allow(unsafe_code)\""),
        0
    );
    assert!(has_raw_string("let s = r\"x\";"));
    assert!(has_raw_string("f(br#\"x\"#)"));
    assert!(!has_raw_string("let s = \"driver\";"));
    assert!(!has_raw_string("let r#type = 1;"));
    assert!(!has_raw_string("f(b\"ab\\r\"))"));
    // 生の文字列は扱わないので、どのファイルにもあってはならない
    for (file, text) in FILES {
        assert!(!has_raw_string(text), "{file} has a raw string");
    }
}

/// `r"`、`r#"` (と`b`の付いた形) を探す。`r#type`のような生の識別子は数えない。`"driver"`のように識別子の文字の後の`r"`は数えない。
fn has_raw_string(text: &str) -> bool {
    let s = text.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    (0..s.len()).any(|i| {
        let hashes = s[i + 1..].iter().take_while(|&&c| c == b'#').count();
        let opens = s[i] == b'r' && s.get(i + 1 + hashes) == Some(&b'"');
        // 文字列の中の`\r"`は、バックスラッシュのエスケープの`r`で、生の文字列の始まりではない
        let escaped = i > 0 && s[i - 1] == b'\\';
        let start = if i > 0 && s[i - 1] == b'b' { i - 1 } else { i };
        opens && !escaped && (start == 0 || !ident(s[start - 1]))
    })
}
