//! コード生成器と実行系が共有するABIの走査のテスト (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
//! コード生成器のソースを読み、`eml_runtime::abi::text()`がそれの名指す項目をすべて持つことを確かめる。

/// `crates/`の下のファイルの中身。
fn crate_file(path: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// `crates/<dir>`の下のRustのファイルすべての、名前と中身。
fn crate_sources(dir: &str) -> Vec<(String, String)> {
    fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .expect("the source directory reads")
            .map(|entry| entry.expect("a directory entry reads").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = std::fs::read_to_string(&path).expect("a source file reads");
                out.push((path.display().to_string(), text));
            }
        }
    }
    let mut out = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(dir),
        &mut out,
    );
    out
}

/// 行ごとに`//`から後を落とす。
fn without_comments(text: &str) -> String {
    text.lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 最上位の`,`で分ける。
fn split_top(list: &str) -> Vec<&str> {
    let (mut depth, mut from, mut out) = (0, 0, Vec::new());
    for (i, c) in list.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&list[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(&list[from..]);
    out.into_iter()
        .filter(|item| !item.trim().is_empty())
        .collect()
}

/// `use`の木の、葉のパス。前の`::`は落とす。`as`の別名はそのまま残すので、呼ぶ側が見分けられる。
fn use_leaves(tree: &str, out: &mut Vec<String>) {
    let tree = tree.trim().trim_start_matches("::");
    match tree.find('{') {
        Some(open) => {
            let prefix = &tree[..open];
            let inner = &tree[open + 1..tree.rfind('}').expect("a use tree closes its brace")];
            for item in split_top(inner) {
                use_leaves(&format!("{}{}", prefix.trim(), item.trim()), out);
            }
        }
        None => out.push(tree.split_whitespace().collect::<Vec<_>>().join(" ")),
    }
}

/// 項目の頭に書いた`<keyword>`か。前が行の始め、`pub`、`pub(..)`の`)`、`;`、`{`、`}`なら頭とみる。
fn at_item_head(text: &str, at: usize) -> bool {
    let before = text[..at].trim_end_matches([' ', '\t']);
    before.is_empty()
        || before.ends_with(['\n', ';', '{', '}', ')'])
        || (before.ends_with("pub") && !before[..before.len() - 3].ends_with(is_ident))
}

/// `use`の文と`extern crate`の文。範囲と木 (`extern crate`は`crate`の後ろ) と、`extern crate`かどうか。`pub use`も含む。
fn use_items(text: &str) -> Vec<(usize, usize, String, bool)> {
    let mut out = Vec::new();
    for (keyword, external) in [("use ", false), ("extern crate ", true)] {
        for (start, _) in text.match_indices(keyword) {
            if text[..start].ends_with(is_ident) || !at_item_head(text, start) {
                continue;
            }
            let end = start + text[start..].find(';').expect("a use item ends");
            let tree = text[start + keyword.len()..end].trim().to_string();
            out.push((start, end, tree, external));
        }
    }
    out.sort_by_key(|item| item.0);
    out
}

/// `text`が識別子`name`を含むか。
fn mentions(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        !text[..at].ends_with(is_ident) && !text[at + name.len()..].starts_with(is_ident)
    })
}

/// `text`の`use <root>::…;`の葉のパス。`pub use`、`::<root>::`、`{…}`で始まる木も含む。
fn imports(text: &str, root: &str) -> Vec<String> {
    let text = without_comments(text);
    let needle = format!("{root}::");
    let mut out = Vec::new();
    for (_, _, tree, external) in use_items(&text) {
        if external {
            continue;
        }
        let mut leaves = Vec::new();
        use_leaves(&tree, &mut leaves);
        out.extend(leaves.into_iter().filter(|leaf| leaf.starts_with(&needle)));
    }
    out
}

/// `use`の文と`extern crate`の文を空白にした`text`。
fn without_uses(text: &str) -> String {
    let mut out = text.to_string().into_bytes();
    for (start, end, _, _) in use_items(text) {
        for byte in &mut out[start..end] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn is_screaming(name: &str) -> bool {
    name.chars().any(|c| c.is_ascii_uppercase())
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn is_type(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase()) && !is_screaming(name)
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `text`の中の`<prefix><識別子>`の識別子。
fn names_after(text: &str, prefix: &str) -> Vec<String> {
    paths_after(text, prefix)
        .into_iter()
        .filter_map(|path| path.split("::").next().map(str::to_string))
        .filter(|name| !name.is_empty())
        .collect()
}

/// `text`の中の`<prefix>`に続くパス`a::b::c`。`::<`や`::{`の前で止まる。`prefix`の前が識別子の文字なら数えない。
/// 前が`::`なら数えるので、`::eml_runtime::`や`std::mem::size_of::<`も読む。
fn paths_after(text: &str, prefix: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (at, _) in text.match_indices(prefix) {
        if text[..at].ends_with(is_ident) {
            continue;
        }
        let rest = &text[at + prefix.len()..];
        let mut path = String::new();
        let mut chars = rest.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            if is_ident(c) {
                path.push(c);
            } else if rest[i..].starts_with("::")
                && rest[i + 2..].starts_with(|c: char| is_ident(c) && !c.is_ascii_digit())
            {
                path.push_str("::");
                chars.next();
            } else {
                break;
            }
        }
        if !path.is_empty() {
            out.push(path);
        }
    }
    out
}

/// 型の書き方`text`が名指す型の名前。パスは最後の名前を取り、総称の引数、組、配列、ポインタの中も見る。小文字で
/// 始まる名前 (`u8`、`const`) は数えない。
fn type_names(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if is_ident(c) {
            word.push(c);
            continue;
        }
        let qualifies = c == ':' && chars.peek() == Some(&':');
        if qualifies {
            chars.next();
        } else if word.starts_with(|c: char| c.is_ascii_uppercase()) {
            out.push(word.clone());
        }
        word.clear();
    }
    if word.starts_with(|c: char| c.is_ascii_uppercase()) {
        out.push(word);
    }
    out
}

/// `text`の`at`から、深さ0の`close`か`,`の手前まで。`(`と`<`と`[`で深くなる。
fn argument(text: &str, close: char) -> &str {
    let mut depth = 0i32;
    for (i, c) in text.char_indices() {
        match c {
            '(' | '<' | '[' => depth += 1,
            ')' | '>' | ']' if depth > 0 => depth -= 1,
            c if depth == 0 && (c == close || c == ',') => return &text[..i],
            _ => {}
        }
    }
    text
}

/// コンパイラの側が値を作り、ライブラリの側が読む関数。完全なパスと、`text()`に要る行の頭。
const ENCODERS: &[(&str, &str)] = &[
    ("eml_runtime::image::at_word", "encode at_word("),
    ("eml_runtime::image::sig_word", "encode sig_word("),
    ("eml_runtime::image::mask_bytes", "encode mask_bytes("),
    ("eml_runtime::image::c_param_class", "encode c_param_class("),
    ("eml_runtime::image::c_ret_class", "encode c_ret_class("),
    ("eml_extern::CInt::code", "encode CInt::code("),
];

/// `eml_native`が名指してよい、値を作らない`eml_runtime`の関数と、その理由。完全なパスで書く。
const HOST_FUNCTIONS: &[(&str, &str)] = &[
    (
        "eml_runtime::entries",
        "the JIT host walks the entry table in its own process; generated code names entries by symbol, and each symbol has an `entry` line",
    ),
    (
        "eml_runtime::run::run",
        "the run driver, called by the JIT host in its own process; the object never names it",
    ),
];

/// `eml_extern`と`eml_cabi`の公開の関数のうち、整数を返すが符号ではないものと、その理由。完全なパスで書く。
const NOT_ENCODERS: &[(&str, &str)] = &[(
    "eml_extern::RuntimeEntry::arity",
    "the length of `params`, which each `extern entry` line carries",
)];

/// `eml_native`が名指してよい、`text()`の行を持たない大文字の名前と、その理由。
const EXCLUDED_CONSTANTS: &[(&str, &str)] = &[(
    "SUPPORTED",
    "a host fact (does this target run native code); it is true on every target a library is built for",
)];

/// 配置の行を求めない型と、その理由。中の総称の引数は求める。
const STD_TYPES: &[(&str, &str)] = &[
    (
        "Option",
        "a std type; its layout is the compiler's, and its arguments are still read",
    ),
    (
        "Vec",
        "a std type; its layout is the compiler's, and its arguments are still read",
    ),
    (
        "Box",
        "a std type; its layout is the compiler's, and its arguments are still read",
    ),
];

/// `eml_extern`と`eml_cabi`の公開の関数のうち、整数か整数の`Option`を返すものの完全なパス。コンパイラの側が
/// コードかデータに書く値を作る関数は整数を返すので、ここから符号を漏れなく選べる。型の中の関数は`<crate>::<型>::<名前>`、
/// 外の関数は`<crate>::<名前>`とする。字下げのない`impl`の行が型を決める。
fn integer_functions() -> Vec<String> {
    const INTEGERS: &[&str] = &[
        "u8", "u16", "u32", "u64", "usize", "i8", "i16", "i32", "i64", "isize",
    ];
    let mut out = Vec::new();
    for krate in ["eml_extern", "eml_cabi"] {
        for (file, source) in crate_sources(&format!("{krate}/src")) {
            if file.contains("/tests") {
                continue;
            }
            let mut owner: Option<String> = None;
            for line in without_comments(&source).lines() {
                if let Some(rest) = line.strip_prefix("impl") {
                    let head = rest.split('{').next().unwrap_or("");
                    let ty = head.rsplit(" for ").next().unwrap_or(head);
                    owner = type_names(ty).into_iter().next();
                    continue;
                }
                if line.starts_with(|c: char| !c.is_whitespace()) && !line.starts_with('}') {
                    owner = None;
                }
                let trimmed = line.trim_start();
                let Some(rest) = trimmed
                    .strip_prefix("pub fn ")
                    .or_else(|| trimmed.strip_prefix("pub const fn "))
                else {
                    continue;
                };
                let name: String = rest.chars().take_while(|&c| is_ident(c)).collect();
                let ret = rest
                    .split("->")
                    .nth(1)
                    .map(|ret| {
                        ret.split('{')
                            .next()
                            .unwrap_or("")
                            .split(" where")
                            .next()
                            .unwrap_or("")
                            .trim()
                    })
                    .unwrap_or("");
                let ret = ret
                    .strip_prefix("Option<")
                    .and_then(|ret| ret.strip_suffix('>'))
                    .unwrap_or(ret);
                if INTEGERS.contains(&ret) {
                    let indented = line.starts_with(char::is_whitespace);
                    out.push(match (&owner, indented) {
                        (Some(owner), true) => format!("{krate}::{owner}::{name}"),
                        _ => format!("{krate}::{name}"),
                    });
                }
            }
        }
    }
    out
}

/// ABIの識別子の文が、生成したコードの頼る事実をすべて名指すか (docs/spec/native.mdの「ABIの識別子」)。名指すものは
/// 次から機械的に集める。
/// (a) `mem.rs`が`eml_heap`から取り込む名前と、取り込んだ型やmoduleの項目。
/// (b) `eml_native`が`eml_runtime`のどのmoduleからでも取り込むか名指す、大文字の定数、型に付いた定数 (`DoorRow::ABSENT`、
/// `Kind::I64`)、関数。関数は完全なパスで`ENCODERS`か`HOST_FUNCTIONS`に載っていなければならない。`eml_runtime::`で
/// 始まらない木の`use`と`extern crate`(crateの別名を含む)、glob、moduleの取り込み、`as`の別名は断る。どれも名前を隠し、
/// 走査が見落とすためである。`abi`のmoduleの名前は識別子そのものなので除く。
/// (c) `eml_runtime/src/image.rs`の公開の定数すべてと、`eml_extern`と`eml_cabi`の整数を返す公開の関数すべて。関数は
/// `ENCODERS`か`NOT_ENCODERS`に載っていなければならない。
/// (d) `eml_native`が`offset_of!`、`size_of::<`、`align_of::<`、`Layout::new::<`に渡す型 (パスで書いた呼び出しも、
/// 総称の引数の中も見る) と、`image.rs`の`#[repr(C)]`と`#[repr(C, ..)]`の型。`size_of_val`は型を書かないので断る。
#[test]
fn the_text_names_every_shared_item() {
    let text = eml_runtime::abi::text();
    let has = |line: &str| text.lines().any(|l| l.starts_with(line));
    let mut missing = Vec::new();
    let mut refused = Vec::new();

    // (a)
    let mem = without_comments(&crate_file("eml_native/src/mem.rs"));
    let heap = imports(&mem, "eml_heap");
    assert!(heap.len() > 4, "{heap:?}");
    for path in &heap {
        let name = path.rsplit("::").next().expect("a path has a last name");
        if is_screaming(name) {
            if !has(&format!("heap {name}=")) && !has(&format!("ctx {name}=")) {
                missing.push(format!("heap {name}"));
            }
        } else {
            for member in names_after(&mem, &format!("{name}::")) {
                let line = format!("heap {name}::{member}");
                let named = text.lines().any(|l| {
                    l.strip_prefix(&line)
                        .is_some_and(|rest| rest.starts_with(['=', '(', '.']))
                });
                if !named {
                    missing.push(line);
                }
            }
        }
    }

    // (b)
    let sources = crate_sources("eml_native/src");
    let mut constants = Vec::new();
    let mut members = Vec::new();
    let mut functions = Vec::new();
    for (file, source) in &sources {
        let code = without_comments(source);
        let body = without_uses(&code);
        let mut paths: Vec<(String, bool)> = Vec::new();
        for (_, _, tree, external) in use_items(&code) {
            if !mentions(&tree, "eml_runtime") {
                continue;
            }
            if external {
                refused.push(format!("{file}: `extern crate {tree}`"));
                continue;
            }
            let mut leaves = Vec::new();
            use_leaves(&tree, &mut leaves);
            for leaf in leaves {
                if leaf.starts_with("eml_runtime::") {
                    paths.push((leaf, true));
                } else if mentions(&leaf, "eml_runtime") {
                    refused.push(format!("{file}: `use {leaf}`"));
                }
            }
        }
        paths.extend(
            paths_after(&body, "eml_runtime::")
                .into_iter()
                .map(|path| (format!("eml_runtime::{path}"), false)),
        );
        let mut types = Vec::new();
        for (path, imported) in paths {
            if path.contains(" as ") {
                refused.push(format!("{file}: alias `{path}`"));
                continue;
            }
            let mut segments: Vec<&str> = path.split("::").skip(1).collect();
            if segments.last() == Some(&"self") {
                segments.pop();
            }
            let Some(&last) = segments.last() else {
                refused.push(format!("{file}: `{path}`"));
                continue;
            };
            let owner = &segments[..segments.len() - 1];
            if last == "*" {
                refused.push(format!("{file}: glob `{path}`"));
            } else if segments.first() == Some(&"abi") {
                // 識別子そのもの
            } else if let Some(ty) = owner.iter().rev().find(|s| is_type(s)) {
                // 型の項目。大文字なら型に付いた定数か変種で、行を求める。小文字の関数は型の配置が(d)の対象である
                if is_screaming(last) {
                    members.push(format!("{ty}::{last}"));
                }
            } else if is_screaming(last) {
                if !EXCLUDED_CONSTANTS.iter().any(|(name, _)| *name == last) {
                    constants.push(last.to_string());
                }
            } else if is_type(last) {
                types.push(last.to_string());
            } else if imported && !paths_after(&body, &format!("{last}::")).is_empty() {
                refused.push(format!("{file}: module import `{path}`"));
            } else {
                functions.push((
                    file.clone(),
                    format!("eml_runtime::{}", segments.join("::")),
                ));
            }
        }
        for ty in types {
            for name in names_after(&body, &format!("{ty}::")) {
                if is_screaming(&name) {
                    members.push(format!("{ty}::{name}"));
                }
            }
        }
    }
    assert!(constants.len() > 4, "{constants:?}");
    for name in &members {
        if !has(&format!("const {name}=")) {
            missing.push(format!("const {name}"));
        }
    }
    for (file, path) in &functions {
        let encoder = ENCODERS.iter().any(|(encoder, _)| encoder == path);
        if !encoder && !HOST_FUNCTIONS.iter().any(|(host, _)| host == path) {
            refused.push(format!(
                "{file}: function `{path}` is neither in ENCODERS nor in HOST_FUNCTIONS"
            ));
        }
    }

    // (c)
    let image = crate_file("eml_runtime/src/image.rs");
    for line in image.lines() {
        if let Some(rest) = line.strip_prefix("pub const ") {
            let name: String = rest.chars().take_while(|&c| is_ident(c)).collect();
            if is_screaming(&name) {
                constants.push(name);
            }
        }
    }
    for name in &constants {
        if !has(&format!("const {name}=")) {
            missing.push(format!("const {name}"));
        }
    }
    let integers = integer_functions();
    assert!(
        integers.iter().any(|path| path == "eml_extern::CInt::code"),
        "{integers:?}"
    );
    for path in &integers {
        let encoder = ENCODERS.iter().any(|(encoder, _)| encoder == path);
        if !encoder && !NOT_ENCODERS.iter().any(|(other, _)| other == path) {
            refused.push(format!(
                "`{path}` returns an integer and is neither in ENCODERS nor in NOT_ENCODERS"
            ));
        }
    }
    for (path, _) in NOT_ENCODERS {
        assert!(integers.iter().any(|p| p == path), "{path} is stale");
    }
    for (path, line) in ENCODERS {
        if !has(line) {
            missing.push(format!("{line} ({path})"));
        }
    }

    // (d)
    let mut types = Vec::new();
    for (file, source) in &sources {
        let code = without_comments(source);
        for (prefix, close) in [
            ("offset_of!(", ')'),
            ("size_of::<", '>'),
            ("align_of::<", '>'),
            ("Layout::new::<", '>'),
        ] {
            for (at, _) in code.match_indices(prefix) {
                if code[..at].ends_with(is_ident) {
                    continue;
                }
                let arg = argument(&code[at + prefix.len()..], close);
                if !arg.contains(is_ident) {
                    refused.push(format!(
                        "{file}: a type the scan cannot read: `{prefix}{arg}`"
                    ));
                }
                types.extend(type_names(arg));
            }
        }
        if mentions(&code, "size_of_val") {
            refused.push(format!("{file}: `size_of_val` writes no type"));
        }
    }
    types.retain(|name| !STD_TYPES.iter().any(|(std, _)| std == name));
    let lines: Vec<&str> = image.lines().map(str::trim).collect();
    for (i, line) in lines.iter().enumerate() {
        let Some(rest) = line.strip_prefix("#[repr(C)]").or_else(|| {
            line.strip_prefix("#[repr(C,")
                .map(|r| r.split_once(")]").map_or(r, |(_, after)| after))
        }) else {
            continue;
        };
        let item = if rest.contains("struct ") {
            rest.trim()
        } else {
            lines[i + 1..]
                .iter()
                .find(|line| !line.starts_with("#["))
                .expect("an item follows its attribute")
        };
        let name = item
            .strip_prefix("pub struct ")
            .expect("a repr(C) item of image.rs is a public struct");
        types.push(name.chars().take_while(|&c| is_ident(c)).collect());
    }
    assert!(types.len() > 10, "{types:?}");
    for name in &types {
        if !has(&format!("layout {name}=")) {
            missing.push(format!("layout {name}"));
        }
    }

    refused.sort();
    refused.dedup();
    missing.sort();
    missing.dedup();
    assert!(
        refused.is_empty() && missing.is_empty(),
        "the scan cannot read {refused:?}; the ABI text of crates/eml_runtime/src/abi.rs has no line for {missing:?}"
    );
}
