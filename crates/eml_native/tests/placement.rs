//! コード生成器とネイティブの実行系の置き場所の規則のテスト (docs/implementation/architecture.mdの「`eml_native`の内部」
//! 「`eml_runtime`の内部」)。JITのホストの規則は`eml_jit`の`tests/placement.rs`にある。テスト1つが規則1つをソースの
//! ファイルで確かめる。`eml_jit`の`src/trust.rs`と同じく、走査はまずコメントと文字列のリテラルを空白にするので、規則が
//! 見るのはコードだけである。Craneliftの設定の名前を探す規則は文字列も見て、
//! 全文を読むのは引用の規則だけである。
use std::path::{Path, PathBuf};

const NATIVE: &str = "docs/implementation/architecture.mdの「`eml_native`の内部」";
const NRT: &str = "docs/implementation/architecture.mdの「`eml_runtime`の内部」";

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

/// `eml_jit`の`src/trust.rs`の`blank_comments_and_strings`と同じである。`strings`が偽なら、文字列のリテラルは残す。
/// 生の文字列は扱わない。どのソースのファイルにも生の文字列がないことは、`eml_native`では
/// `the_sources_have_no_raw_strings`が、`eml_runtime`では自分の`trust.rs`が確かめる。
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

fn total(sources: &[Source], pattern: &str) -> usize {
    sources
        .iter()
        .map(|source| count(&source.code, pattern, false))
        .sum()
}

/// ほかのcrateの1つのファイルのコード。規則が探す形が、その形を持ってよい所で実際に見つかることを確かめる (陽性の対照)。
/// 探す名前が変わって、規則が何も探さなくなるのを防ぐためである。
fn code_of(name: &str, path: &str) -> String {
    squeeze(&blank(
        &std::fs::read_to_string(crate_dir(name).join(path)).unwrap(),
        true,
    ))
}

fn native() -> Vec<Source> {
    sources("eml_native")
}

fn nrt() -> Vec<Source> {
    sources("eml_runtime")
}

#[test]
fn no_thread_locals() {
    for (crate_, sources, doc) in [
        ("eml_native", native(), NATIVE),
        ("eml_runtime", nrt(), NRT),
    ] {
        assert!(count(&code_of("eml_gui", "src/stub.rs"), "thread_local", false) > 0);
        let found = files_with(&sources, "thread_local", false);
        // `eml_runtime`の`gui.rs`のスロットは、メインのworkerのスレッドだけのものである (docs/spec/native.mdの「GUIのPark」)
        let allowed: &[&str] = if crate_ == "eml_runtime" {
            &["gui.rs"]
        } else {
            &[]
        };
        assert!(
            found == allowed,
            "{crate_} uses thread-locals in {found:?} ({doc})"
        );
    }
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
fn checked_mode_is_named_only_where_the_mode_is_chosen() {
    // crateごとに、テストでないコードで`Checked`を名指してよいファイル
    for (crate_, sources, allowed, doc) in [
        // モードを選ぶのはホストで、コード生成器は`Lowering.checked`だけを見る
        ("eml_native", native(), &[][..], NATIVE),
        // `gui.rs`の`Prop::Checked`はウィジェットの属性で、モードではない
        ("eml_runtime", nrt(), &["gui.rs", "mode.rs"][..], NRT),
    ] {
        assert!(count(&code_of("eml_heap", "src/mode.rs"), "Checked", true) > 0);
        let found: Vec<&str> = sources
            .iter()
            .filter(|source| count(&outside_tests(source), "Checked", true) > 0)
            .map(|source| source.path.as_str())
            .collect();
        assert_eq!(
            found, allowed,
            "{crate_} names Checked outside tests in {found:?} ({doc})"
        );
    }
}

#[test]
fn every_inline_access_has_its_audit() {
    // 規則: `mem.rs`の物体の補助は2つの一覧に分かれる。監査する補助 (`audited`) を名指す`lower/`のmoduleは、
    // `lower/audit.rs`を通してそれぞれの読み書きの前に監査を置く (docs/spec/native.mdの「検査モード」)。ガードした行の
    // 補助 (`guarded_helpers`) を名指すのは`lower/guarded.rs`だけで、監査を置かず、検査モードではエントリを呼ぶ腕だけを
    // 通る。両方の一覧にある補助 (`load_rc`など) は、ほかのmoduleも名指してよい。片方にだけある補助は、もう片方の
    // moduleが名指さない。セルの行の補助 (`cell_helpers`) も同じ形で、名指すのは`lower/rows.rs`だけである
    let guarded_helpers = ["length", "load_byte", "load_word", "load_rc", "store_word"];
    let cell_helpers = ["slot_load", "slot_store"];
    let audited = [
        "load_rc",
        "store_rc",
        "load_field",
        "store_field",
        "load_meta",
        "load_tag",
        "closure_code",
        "load_box",
        "is_big_int",
    ];
    let mut helpers: Vec<&str> = audited
        .iter()
        .chain(&guarded_helpers)
        .chain(&cell_helpers)
        .copied()
        .collect();
    helpers.sort_unstable();
    helpers.dedup();
    let guarded_only: Vec<&str> = guarded_helpers
        .iter()
        .copied()
        .filter(|helper| !audited.contains(helper))
        .collect();
    let sources = native();
    let named =
        |source: &Source, helper: &str| count(&source.code, &format!("mem::{helper}"), true) > 0;
    let names_audited = |source: &Source| audited.iter().any(|helper| named(source, helper));
    let accessing: Vec<&str> = sources
        .iter()
        .filter(|source| {
            source.path.starts_with("lower/")
                && source.path != "lower/guarded.rs"
                && names_audited(source)
        })
        .map(|source| source.path.as_str())
        .collect();
    assert_eq!(
        accessing,
        [
            "lower/apply.rs",
            "lower/data.rs",
            "lower/rc.rs",
            "lower/unwind.rs"
        ],
        "the modules of lower/ that access heap objects inline ({NATIVE})"
    );
    let unaudited: Vec<&str> = sources
        .iter()
        .filter(|source| accessing.contains(&source.path.as_str()))
        .filter(|source| {
            ["audit::", "self.audit(", "self.count("]
                .iter()
                .all(|call| count(&source.code, call, false) == 0)
        })
        .map(|source| source.path.as_str())
        .collect();
    assert!(
        unaudited.is_empty(),
        "{unaudited:?} access heap objects inline without an audit ({NATIVE})"
    );
    let audit = sources
        .iter()
        .find(|source| source.path == "lower/audit.rs")
        .expect("lower/audit.rs exists");
    assert!(
        !helpers.iter().any(|helper| named(audit, helper)),
        "lower/audit.rs emits audits and no inline access ({NATIVE})"
    );
    // `lower/guarded.rs`が名指す物体の補助は、ちょうどガードした行の補助である
    let guarded = sources
        .iter()
        .find(|source| source.path == "lower/guarded.rs")
        .expect("lower/guarded.rs exists");
    let used: Vec<&str> = helpers
        .iter()
        .copied()
        .filter(|helper| named(guarded, helper))
        .collect();
    let mut expected = guarded_helpers.to_vec();
    expected.sort_unstable();
    assert_eq!(
        used, expected,
        "lower/guarded.rs names only its own mem.rs helpers ({NATIVE})"
    );
    let others: Vec<&str> = sources
        .iter()
        .filter(|source| source.path.starts_with("lower/") && source.path != "lower/guarded.rs")
        .filter(|source| guarded_only.iter().any(|helper| named(source, helper)))
        .map(|source| source.path.as_str())
        .collect();
    assert!(
        others.is_empty(),
        "{others:?} name the helpers of guarded rows ({NATIVE})"
    );
    // 検査モードはガードした行を呼ぶ腕で下ろし、インラインの読み書きに着かない
    assert!(
        fn_body(&guarded.code, "guarded_row").starts_with(
            "{if self.imports.checked{self.called_row(block,position,var,ext,args);return;}"
        ),
        "guarded_row starts with the checked mode's call arm ({NATIVE})"
    );
    assert!(
        ["audit::", "self.audit(", "self.count("]
            .iter()
            .all(|call| count(&guarded.code, call, false) == 0),
        "lower/guarded.rs emits no audit ({NATIVE})"
    );
    // `lower/rows.rs`が名指す物体の補助は、ちょうどセルの行の補助である。ほかのmoduleはそれを名指さない。検査モードは
    // セルの行を呼ぶ腕で下ろし、インラインの読み書きに着かない (docs/spec/native.mdの「行の下ろし方」)
    let rows = sources
        .iter()
        .find(|source| source.path == "lower/rows.rs")
        .expect("lower/rows.rs exists");
    let used: Vec<&str> = helpers
        .iter()
        .copied()
        .filter(|helper| named(rows, helper))
        .collect();
    assert_eq!(
        used, cell_helpers,
        "lower/rows.rs names only the mem.rs helpers of cell rows ({NATIVE})"
    );
    let others: Vec<&str> = sources
        .iter()
        .filter(|source| source.path != "lower/rows.rs")
        .filter(|source| cell_helpers.iter().any(|helper| named(source, helper)))
        .map(|source| source.path.as_str())
        .collect();
    assert!(
        others.is_empty(),
        "{others:?} name the helpers of cell rows ({NATIVE})"
    );
    assert!(
        fn_body(&rows.code, "cell_row").starts_with(
            "{if self.imports.checked{self.called_row(block,position,var,ext,args);return;}"
        ),
        "cell_row starts with the checked mode's call arm ({NATIVE})"
    );
    assert!(
        ["audit::", "self.audit(", "self.count("]
            .iter()
            .all(|call| count(&rows.code, call, false) == 0),
        "lower/rows.rs emits no audit ({NATIVE})"
    );
}

/// `mem.rs`と`lower/`の`MemFlagsData`は、`MemFlagsData::trusted()`か、`bitcast`の`MemFlagsData::new()`だけである。
/// `trusted`に印を足すのは、止める語のロードの`volatile`だけである。`readonly`や`can_move`の付いたロードは、Craneliftが
/// 前のロードの値に置き換えたり、動かしたりできるので、見張りの外れた添字や、解放した物体を読みうる
/// (docs/spec/native.mdの「行の下ろし方」)。綴りを数える見張りで、別名を通した印は見つけない。
/// 振る舞いは、写されていない番地を読むテスト (`eml_jit`の`tests/guarded.rs`) が確かめる。
#[test]
fn mem_flags_are_trusted() {
    let sources = native();
    let scanned: Vec<&Source> = sources
        .iter()
        .filter(|source| source.path == "mem.rs" || source.path.starts_with("lower/"))
        .collect();
    for source in &scanned {
        // `with_readonly`や`set_can_move`のように、印の名前を含む語も数える
        for flag in ["readonly", "can_move"] {
            assert_eq!(
                count(&source.code, flag, false),
                0,
                "{} names {flag} ({NATIVE})",
                source.path
            );
        }
        assert_eq!(
            count(&source.code, "volatile", false),
            usize::from(source.path == "mem.rs"),
            "{} marks only the load of the stop word volatile ({NATIVE})",
            source.path
        );
    }
    let mem = scanned
        .iter()
        .find(|source| source.path == "mem.rs")
        .expect("mem.rs exists");
    assert!(count(&mem.code, "MemFlagsData::trusted()", false) > 0);
    assert_eq!(
        count(
            fn_body(&mem.code, "stop_bits"),
            "MemFlagsData::trusted().with_volatile(true)",
            false
        ),
        1,
        "stop_bits marks its load of the stop word volatile ({NATIVE})"
    );
    let mut exempt = Vec::new();
    for source in &scanned {
        let code = &source.code;
        let mut n = 0;
        for (at, _) in code.match_indices("MemFlagsData::") {
            let rest = &code[at..];
            if rest.starts_with("MemFlagsData::trusted()") {
                continue;
            }
            assert!(
                rest.starts_with("MemFlagsData::new()")
                    && (code[..at].ends_with("bitcast(types::I64,")
                        || code[..at].ends_with("bitcast(types::F64,")),
                "{} uses MemFlagsData other than trusted() ({NATIVE})",
                source.path
            );
            n += 1;
        }
        if n > 0 {
            exempt.push((source.path.as_str(), n));
        }
    }
    assert_eq!(
        exempt,
        [("lower/audit.rs", 1), ("lower/c.rs", 2)],
        "the bitcasts that name MemFlagsData::new() ({NATIVE})"
    );
}

#[test]
fn the_slow_count_entries_are_named_only_by_step_slow() {
    // 記号は文字列で書くので、文字列も見る
    let sources = native();
    let found: Vec<(&str, &str, usize)> = ["eml_rt_dup_slow", "eml_rt_decref_slow"]
        .into_iter()
        .flat_map(|symbol| {
            sources.iter().map(move |source| {
                (
                    source.path.as_str(),
                    symbol,
                    count(&source.code_and_strings, symbol, true),
                )
            })
        })
        .filter(|&(_, _, n)| n > 0)
        .collect();
    assert_eq!(
        found,
        [
            ("lower/rc.rs", "eml_rt_dup_slow", 1),
            ("lower/rc.rs", "eml_rt_decref_slow", 1)
        ],
        "the slow count entries are named once each, by Step::slow in lower/rc.rs ({NATIVE})"
    );
}

#[test]
fn ctx_offsets_are_defined_only_in_eml_heap() {
    // `CTX_X:`か`CTX_X =`の形の定義を探す。`CTX_X::`、`CTX_X ==`、`CTX_X =>`は使う所なので数えない
    let defines = |code: &str| {
        code.match_indices("CTX_").any(|(at, _)| {
            let name_end = code[at + 4..]
                .find(|c: char| !(c.is_ascii_uppercase() || c == '_'))
                .map_or(code.len(), |n| at + 4 + n);
            let rest = &code[name_end..];
            name_end > at + 4
                && ((rest.starts_with(':') && !rest.starts_with("::"))
                    || (rest.starts_with('=')
                        && !rest.starts_with("==")
                        && !rest.starts_with("=>")))
        })
    };
    assert!(defines(&code_of("eml_heap", "src/heap/ctx.rs")));
    for (crate_, sources, doc) in [
        ("eml_native", native(), NATIVE),
        ("eml_runtime", nrt(), NRT),
    ] {
        let found: Vec<&str> = sources
            .iter()
            .filter(|source| defines(&source.code))
            .map(|source| source.path.as_str())
            .collect();
        assert!(
            found.is_empty(),
            "{crate_} defines a CTX_ offset in {found:?} ({doc})"
        );
    }
}

#[test]
fn entries_are_imported_only_in_abi() {
    let sources = native();
    assert_eq!(
        (
            total(&sources, "Linkage::Import"),
            files_with(&sources, "Linkage::Import", false)
        ),
        (2, vec!["abi.rs".to_string()]),
        "Linkage::Import appears twice, in abi.rs: the imported functions and the ABI mark ({NATIVE})"
    );
}

#[test]
fn the_tail_convention_is_named_only_in_abi() {
    let sources = native();
    assert_eq!(
        (
            total(&sources, "CallConv::Tail"),
            files_with(&sources, "CallConv::Tail", false)
        ),
        (1, vec!["abi.rs".to_string()]),
        "CallConv::Tail appears once, in abi.rs ({NATIVE})"
    );
}

/// `code`の中の`call(`の呼び出しごとの、括弧の中の引数の文。
fn call_arguments<'a>(code: &'a str, call: &str) -> Vec<&'a str> {
    code.match_indices(call)
        .map(|(at, _)| {
            let open = at + call.len();
            let mut depth = 1;
            let close = code[open..]
                .char_indices()
                .find_map(|(k, c)| {
                    depth += i32::from(c == '(') - i32::from(c == ')');
                    (depth == 0).then_some(open + k)
                })
                .expect("the parentheses of a call close");
            &code[open..close]
        })
        .collect()
}

/// 引数の文の、括弧の外の`,`で分けた引数の数。rustfmtが行を折ったときの終わりの`,`は数えない。
fn argument_count(arguments: &str) -> usize {
    let mut depth = 0;
    let mut count = 1;
    for c in arguments.trim_end_matches(',').chars() {
        match c {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth -= 1,
            ',' if depth == 0 => count += 1,
            _ => {}
        }
    }
    count
}

/// moduleが定義する関数の記号は名前から`names::symbol`だけが作り、データの物は組んだアプリの根`eml_app`のほかは記号を
/// 持たない。リンケージは名前の種類で
/// `Symbols::declare`が決める (docs/spec/native.mdの「記号の名前」)。importでない`declare_function`は、どの呼び方でも
/// `lower/names.rs`の`Symbols::declare`にだけあって`names::symbol`の記号を渡し、`Symbols::declare`と`declare_lazily`の
/// 呼び出しはリンケージを渡さない。
#[test]
fn module_functions_take_names_symbol() {
    let mut defined = Vec::new();
    let mut imports = Vec::new();
    let mut linkages = Vec::new();
    let mut app = 0;
    for source in native() {
        let code = outside_tests(&source);
        // メソッドの形も`Module::declare_function(module, ..)`の形も数える
        for arguments in call_arguments(&code, "declare_function(") {
            match arguments.contains("Linkage::Import") {
                true => imports.push(source.path.clone()),
                false => defined.push((source.path.clone(), arguments.to_string())),
            }
        }
        for call in [".declare(", ".declare_lazily("] {
            for arguments in call_arguments(&code, call) {
                assert!(
                    !arguments.contains("Linkage") && argument_count(arguments) == 3,
                    "{} passes more than a module, a name and a signature to {call}: {arguments} ({NATIVE})",
                    source.path
                );
            }
        }
        for linkage in [
            "Linkage::Hidden",
            "Linkage::Local",
            "Linkage::Export",
            "Linkage::Preemptible",
        ] {
            if count(&code, linkage, false) > 0 {
                linkages.push((source.path.clone(), linkage));
            }
        }
        // 記号を持つデータの物は、importのABIの印と、`names::Symbols::app`が宣言する組んだアプリの根だけである
        for arguments in call_arguments(&code, "declare_data(") {
            if arguments.contains("Linkage::Import") {
                imports.push(source.path.clone());
                continue;
            }
            assert_eq!(
                (source.path.as_str(), arguments),
                ("lower/names.rs", "APP,Linkage::Hidden,false,false"),
                "{} declares data with a symbol: module data has no symbol but the imported ABI mark and the app's root ({NATIVE})",
                source.path
            );
            app += 1;
        }
        assert_eq!(
            count(&code, "declare_anonymous_function", true),
            0,
            "{} calls declare_anonymous_function: every module function has a symbol ({NATIVE})",
            source.path
        );
    }
    imports.dedup();
    assert_eq!(imports, ["abi.rs"], "imports are declared only in abi.rs");
    assert_eq!(
        app, 1,
        "the app's root is declared once, by names::Symbols::app ({NATIVE})"
    );
    assert_eq!(
        defined,
        [(
            "lower/names.rs".to_string(),
            "&symbol(name),linkage,signature".to_string()
        )],
        "a module-defined function is declared only by names::Symbols::declare, with names::symbol ({NATIVE})"
    );
    assert_eq!(
        linkages,
        [
            ("lower/names.rs".to_string(), "Linkage::Hidden"),
            ("lower/names.rs".to_string(), "Linkage::Local"),
        ],
        "only names::Symbols::declare chooses a linkage ({NATIVE})"
    );
    assert_eq!(
        files_with(&native(), "declare_anonymous_data", false),
        ["lower/names.rs"],
        "data objects are declared only by names::Symbols::data ({NATIVE})"
    );
}

/// コードの源の位置は、出どころの点の番号である。番号を決めて置くのは`lower/origin.rs`だけなので、ほかの所はbuilderの
/// 位置を変えない (docs/spec/native.mdの「出どころの表」)。
#[test]
fn only_origin_sets_source_locations() {
    assert_eq!(
        files_with(&native(), "set_srcloc", false),
        ["lower/origin.rs"],
        "only lower/origin.rs calls set_srcloc ({NATIVE})"
    );
}

#[test]
fn the_code_generator_names_no_jit() {
    // コード生成器はホストの渡す`Module`に下ろすだけで、JITのmoduleを持つのは`eml_jit`である。探す名前が変わって
    // 何も探さなくならないように、どの名前も`eml_jit`では見つかることを確かめる
    let native = native();
    assert!(!native.is_empty(), "no source of eml_native is scanned");
    let jit = sources("eml_jit");
    for name in [
        "JITModule",
        "JITBuilder",
        "cranelift_jit",
        "cranelift_native",
    ] {
        let found = files_with(&native, name, false);
        assert!(found.is_empty(), "{name} is named in {found:?} ({NATIVE})");
        assert!(
            !files_with(&jit, name, false).is_empty(),
            "{name} is not named in eml_jit"
        );
    }
}

#[test]
fn only_mem_names_eml_heap() {
    assert_eq!(
        files_with(&native(), "eml_heap", true),
        ["mem.rs"],
        "only mem.rs names eml_heap ({NATIVE})"
    );
}

#[test]
fn eml_native_has_no_edge_to_the_shared_runtime() {
    let nrt_manifest =
        std::fs::read_to_string(crate_dir("eml_runtime").join("Cargo.toml")).unwrap();
    assert!(
        nrt_manifest.contains("eml_sched"),
        "eml_runtime's Cargo.toml lacks eml_sched"
    );
    // dev-dependencies は検査の道具なので、読むのは `[dependencies]` の節だけにする
    let manifest = std::fs::read_to_string(crate_dir("eml_native").join("Cargo.toml")).unwrap();
    let dependencies: String = manifest
        .lines()
        .skip_while(|line| line.trim_end() != "[dependencies]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!dependencies.is_empty());
    for name in ["eml_sched", "eml_io"] {
        assert!(
            !dependencies.contains(name),
            "[dependencies] names {name} ({NATIVE})"
        );
    }
    let found = files_with(&native(), "eml_sched", true);
    assert!(
        found.is_empty(),
        "eml_sched is named in {found:?} ({NATIVE})"
    );
}

#[test]
fn memory_is_touched_only_in_mem_thunk_and_bridge() {
    // Craneliftの命令のうち、メモリを読み書きするものの名前の頭。狭い幅の形 (`uload8`、`istore16`など)、アトミック、
    // スタックの枠への読み書きを含む。`FunctionBuilder`のメモリの補助 (`emit_small_memset`、`call_memcpy`など) も
    // メモリを読み書きするので、同じく数える
    let accesses = [
        "ins().load",
        "ins().store",
        "ins().uload",
        "ins().sload",
        "ins().istore",
        "ins().atomic_",
        "ins().stack_load",
        "ins().stack_store",
        "ins().dynamic_stack_",
        "emit_small_mem",
        "call_mem",
    ];
    let sources = native();
    let mut found = Vec::new();
    for access in accesses {
        found.extend(files_with(&sources, access, false));
    }
    assert!(found.iter().any(|path| path == "mem.rs"));
    // thunkと橋渡しが読み書きするのは、渡された引数の列だけである
    found.retain(|path| !["bridge.rs", "mem.rs", "thunk.rs"].contains(&path.as_str()));
    assert!(
        found.is_empty(),
        "memory is loaded or stored in {found:?} ({NATIVE})"
    );
}

/// 関数`name`の本体。`fn name(`の後の最初の`{`から、対応する`}`までである。
fn fn_body<'a>(code: &'a str, name: &str) -> &'a str {
    let head = format!("fn {name}(");
    let start = code.find(&head).unwrap_or_else(|| panic!("no fn {name}"));
    let open = start + code[start..].find('{').expect("the fn has a body");
    let mut depth = 0;
    let close = code[open..]
        .char_indices()
        .find_map(|(k, c)| {
            depth += i32::from(c == '{') - i32::from(c == '}');
            (depth == 0).then_some(open + k + 1)
        })
        .expect("the braces of the body close");
    &code[open..close]
}

/// 生成したコードが`ctx`の時計に書く所は、入口とループの頭の安全点が分け合う1つだけである。時計にストアするのは`mem::tick`だけで、
/// それを呼ぶのは`lower/safepoint.rs`だけである (docs/spec/native.mdの「時計」)。時計のロードの所は数えない。
#[test]
fn the_clock_has_one_store_site() {
    let sources = native();
    let mem = &sources
        .iter()
        .find(|source| source.path == "mem.rs")
        .expect("no mem.rs")
        .code;
    let tick = fn_body(mem, "tick");
    assert_eq!(
        count(tick, "ins().store(", false),
        1,
        "mem::tick stores the clock once ({NATIVE})"
    );
    // ストアの命令を出す所は`heap_stores_have_five_sites`が数える。ここでは、時計の位置にストアする補助が`tick`だけである
    // ことを、ストアの命令の行き先で確かめる
    let clock_stores: Vec<&str> = sources
        .iter()
        .flat_map(|source| {
            source
                .code
                .match_indices("ins().store(")
                .filter(|&(at, _)| {
                    source.code[at..]
                        .split(';')
                        .next()
                        .is_some_and(|s| s.contains("CTX_CLOCK"))
                })
                .map(|_| source.path.as_str())
        })
        .collect();
    assert_eq!(
        clock_stores,
        ["mem.rs"],
        "only mem::tick stores to the clock ({NATIVE})"
    );
    let n: usize = sources
        .iter()
        .map(|source| count(&source.code, "tick", true))
        .sum();
    assert_eq!(
        (n, files_with(&sources, "tick", true)),
        (
            2,
            vec!["lower/safepoint.rs".to_string(), "mem.rs".to_string()]
        ),
        "tick is named only by its definition and its one call ({NATIVE})"
    );
}

/// 生成したコードが`ctx`の時計を読む所は、入口とループの頭の安全点の数えと、`blocking`でない利用者のCの関数を呼ぶ前の確かめの
/// 2つだけである。時計を読むのは`mem::tick`と`mem::clock_due`だけで、`clock_due`を呼ぶのは`lower/c.rs`だけである
/// (docs/spec/native.mdの「時計」)。
#[test]
fn the_clock_is_read_at_two_sites() {
    let sources = native();
    let clock_loads: Vec<&str> = sources
        .iter()
        .flat_map(|source| {
            source
                .code
                .match_indices("ins().load(")
                .filter(|&(at, _)| {
                    source.code[at..]
                        // 末尾の式で終わる関数の後ろを読まないよう、`}`でも切る
                        .split([';', '}'])
                        .next()
                        .is_some_and(|s| s.contains("CTX_CLOCK"))
                })
                .map(|_| source.path.as_str())
        })
        .collect();
    assert_eq!(
        clock_loads,
        ["mem.rs", "mem.rs"],
        "only mem::tick and mem::clock_due load the clock ({NATIVE})"
    );
    let mem = &sources
        .iter()
        .find(|source| source.path == "mem.rs")
        .expect("no mem.rs")
        .code;
    for helper in ["tick", "clock_due"] {
        assert_eq!(
            count(fn_body(mem, helper), "ins().load(", false),
            1,
            "mem::{helper} loads the clock once ({NATIVE})"
        );
    }
    assert_eq!(
        count(fn_body(mem, "clock_due"), "ins().store(", false),
        0,
        "mem::clock_due does not store the clock ({NATIVE})"
    );
    let n: usize = sources
        .iter()
        .map(|source| count(&source.code, "clock_due", true))
        .sum();
    assert_eq!(
        (n, files_with(&sources, "clock_due", true)),
        (2, vec!["lower/c.rs".to_string(), "mem.rs".to_string()]),
        "clock_due is named only by its definition and its one call ({NATIVE})"
    );
}

/// 生成したコードがヒープの物体へ書く所は5つである。インラインの`dup`と`decref`の数のストア (`lower/rc.rs`)、
/// 割り当てた直後の`con`とクロージャの欄のストア (`alloc_con`)、reuseした`con`の欄のストア (`lower/data.rs`)、
/// 速いコードのガードした`Set`の行の要素のストア (`lower/guarded.rs`)、速いコードのセルの行のslotのストア
/// (`lower/rows.rs`) である (docs/spec/native.mdの「検査モード」)。ストアの命令の数と、それを出す補助を呼ぶ所の数を
/// 両方固定するので、6つ目の所を足すとこのテストが落ちる。
#[test]
fn heap_stores_have_five_sites() {
    let sources = native();
    let code = |path: &str| {
        &sources
            .iter()
            .find(|source| source.path == path)
            .unwrap_or_else(|| panic!("no {path}"))
            .code
    };
    // `spill`の`stack_store`はスタックの枠に書くので、ここでは数えない。アトミックな命令は下で別に数える
    let stores = ["ins().store(", "ins().istore"];
    let found: Vec<(&str, usize)> = sources
        .iter()
        .map(|source| {
            let n = stores
                .iter()
                .map(|store| count(&source.code, store, false))
                .sum();
            (source.path.as_str(), n)
        })
        .filter(|&(_, n)| n > 0)
        .collect();
    // `mem.rs`の5つのうち1つは時計のストアで、ヒープの物体には書かない。それは`the_clock_has_one_store_site`が数える
    assert_eq!(
        found,
        [("mem.rs", 5), ("thunk.rs", 1)],
        "store instructions are emitted in {found:?} ({NATIVE})"
    );
    // アトミックな命令が書くのは`std.Atomic`の数の表の欄で、ヒープの物体ではない。出すのは`mem.rs`の3つの補助だけで、
    // どれも`lower/rows.rs`の1か所から呼ぶ (docs/spec/native.mdの「行の下ろし方」)
    let atomics: Vec<(&str, usize)> = sources
        .iter()
        .map(|source| {
            (
                source.path.as_str(),
                count(&source.code, "ins().atomic_", false),
            )
        })
        .filter(|&(_, n)| n > 0)
        .collect();
    assert_eq!(
        atomics,
        [("mem.rs", 3)],
        "atomic instructions are emitted in {atomics:?} ({NATIVE})"
    );
    for (helper, instruction) in [
        ("counter_add", "ins().atomic_rmw("),
        ("counter_load", "ins().atomic_load("),
        ("counter_store", "ins().atomic_store("),
    ] {
        assert_eq!(
            count(fn_body(code("mem.rs"), helper), instruction, false),
            1,
            "mem::{helper} emits {instruction} ({NATIVE})"
        );
        let n: usize = sources
            .iter()
            .map(|source| count(&source.code, helper, true))
            .sum();
        assert_eq!(
            (n, files_with(&sources, helper, true)),
            (2, vec!["lower/rows.rs".to_string(), "mem.rs".to_string()]),
            "{helper} is named only by its definition and its one call ({NATIVE})"
        );
    }
    for helper in ["store_field", "store_rc", "store_word", "slot_store"] {
        assert_eq!(
            count(fn_body(code("mem.rs"), helper), "ins().store(", false),
            1,
            "mem::{helper} emits one store ({NATIVE})"
        );
    }
    // thunkが書くのは、エントリのstubが渡した引数の列`argv`で、ヒープの物体ではない
    assert_eq!(
        count(code("thunk.rs"), "ins().store(flags,value,argv,", false),
        1,
        "thunk.rs stores only into argv ({NATIVE})"
    );
    let calls: Vec<(&str, usize, Vec<String>)> = [
        "mem::store_rc(",
        "mem::store_field(",
        "mem::store_word(",
        "mem::slot_store(",
    ]
    .into_iter()
    .map(|call| {
        (
            call,
            total(&sources, call),
            files_with(&sources, call, false),
        )
    })
    .collect();
    assert_eq!(
        calls,
        [
            ("mem::store_rc(", 1, vec!["lower/rc.rs".to_string()]),
            ("mem::store_field(", 1, vec!["lower/data.rs".to_string()]),
            ("mem::store_word(", 1, vec!["lower/guarded.rs".to_string()]),
            ("mem::slot_store(", 1, vec!["lower/rows.rs".to_string()])
        ],
        "the heap store helpers are called once each ({NATIVE})"
    );
    // 名前を語として数えるので、`mem.rs`に足した補助が`mem::`なしで呼ぶ所も、ほかのファイルが`use`で取り込んで
    // 呼ぶ所も数に入る。どの補助も、名前が現れるのは定義と上の呼び出しの2回だけである
    for (helper, caller) in [
        ("store_rc", "lower/rc.rs"),
        ("store_field", "lower/data.rs"),
        ("store_word", "lower/guarded.rs"),
        ("slot_store", "lower/rows.rs"),
    ] {
        let n: usize = sources
            .iter()
            .map(|source| count(&source.code, helper, true))
            .sum();
        assert_eq!(
            (n, files_with(&sources, helper, true)),
            (2, vec![caller.to_string(), "mem.rs".to_string()]),
            "{helper} is named only by its definition and its one call ({NATIVE})"
        );
    }
    // `lower/data.rs`の`store`は、監査の後に`mem::store_field`を呼ぶ補助である。割り当てた`con`とreuseした`con`の
    // 2つの所が呼ぶ
    assert_eq!(
        count(
            fn_body(code("lower/data.rs"), "store"),
            "mem::store_field(",
            false
        ),
        1
    );
    assert_eq!(
        (
            total(&sources, "self.store("),
            files_with(&sources, "self.store(", false)
        ),
        (2, vec!["lower/data.rs".to_string()]),
        "the field store is reached from two sites, in lower/data.rs ({NATIVE})"
    );
    assert_eq!(
        count(
            fn_body(code("lower/data.rs"), "alloc_con"),
            "self.store(",
            false
        ),
        1,
        "one of the two field store sites is alloc_con ({NATIVE})"
    );
}

#[test]
fn ctx_and_heap_are_not_named() {
    let sources = native();
    let mut found = Vec::new();
    for name in ["eml_heap::Ctx", "eml_heap::Heap", "Ctx<"] {
        found.extend(files_with(&sources, name, false));
    }
    assert!(!files_with(&nrt(), "Ctx<", false).is_empty());
    assert!(
        found.is_empty(),
        "Ctx or Heap is named in {found:?} ({NATIVE})"
    );
}

#[test]
fn code_cites_only_spec_and_implementation() {
    // 接頭辞を実行時につなぐのは、このファイルに書いた接頭辞そのものを引用と数えないためである
    let docs = ["docs", ""].join("/");
    let mut cited = 0;
    let mut found = Vec::new();
    for name in ["eml_native", "eml_runtime", "eml_sched", "eml_clink"] {
        let mut paths = Vec::new();
        walk(&crate_dir(name), &mut paths);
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
    }
    assert!(cited > 0);
    assert!(
        found.is_empty(),
        "{found:?} cite docs outside spec and implementation ({NATIVE})"
    );
}

#[test]
fn eml_fatal_is_called_only_by_the_entry_macro_and_enter() {
    let mut found = files_with(&nrt(), "eml_fatal(", false);
    assert!(found.iter().any(|path| path == "entries.rs"));
    found.retain(|path| !["entries.rs", "enter.rs"].contains(&path.as_str()));
    assert!(found.is_empty(), "eml_fatal is called in {found:?} ({NRT})");
}

#[test]
fn the_stack_limit_is_set_once() {
    let sources = nrt();
    assert_eq!(
        (
            total(&sources, "set_stack_limit("),
            files_with(&sources, "set_stack_limit(", false)
        ),
        (1, vec!["limits.rs".to_string()]),
        "set_stack_limit is called once, in limits.rs ({NRT})"
    );
}

/// 安全点が上限で起こす失敗の種類のタグは、`eml_lir::IO_RESOURCE_LIMIT`と同じ値である。`eml_runtime`は
/// `eml_lir`に依存しないので、`limits.rs`の定義の行をここで結ぶ。`limits::tests::stands::a_task_over_real_raises`は、
/// 起こした失敗のタグが9であることを確かめる (docs/spec/native.mdの「タスクの上限」)。
#[test]
fn the_limit_raise_kind_is_io_resource_limit() {
    let text = std::fs::read_to_string(crate_dir("eml_runtime").join("src/limits.rs")).unwrap();
    let line = format!(
        "pub(crate) const IO_RESOURCE_LIMIT: i64 = {};",
        eml_lir::IO_RESOURCE_LIMIT
    );
    assert_eq!(
        (
            text.matches(line.as_str()).count(),
            eml_lir::IO_RESOURCE_LIMIT
        ),
        (1, 9),
        "limits.rs defines {line}"
    );
}

/// `eml_runtime`の1つのファイルのテストでないコード。
fn nrt_outside_tests(path: &str) -> String {
    let sources = nrt();
    let source = sources
        .iter()
        .find(|source| source.path == path)
        .unwrap_or_else(|| panic!("eml_runtime has no {path}"));
    outside_tests(source)
}

/// `Exec`を実装するファイルは、workerの持ち主への参照を作らない。持ち主にはrunのcallbackが受け取った生のポインタの
/// 欄の場所を通してだけ届くので、エントリをまたぐ参照がないことを文字の検索で確かめられる (docs/spec/native.mdの
/// 「`eml_enter`」)。
#[test]
fn the_exec_file_takes_no_reference_to_the_owner() {
    let code = nrt_outside_tests("exec.rs");
    assert!(count(&code, "&raw mut(*this).", false) > 0);
    // 別の名前に写したポインタは走査から逃れるので、`this`を写すことも断る
    let found: Vec<&str> = [
        "&mut*this",
        "&*this",
        "&mut*(this)",
        "&*(this)",
        "&mut*{this}",
        "&*{this}",
        "&mut(*this))",
        "&(*this))",
        "this.as_mut(",
        "this.as_ref(",
        "as_mut(",
        "as_ref(",
        "=this;",
        "=this,",
        "=this as",
    ]
    .into_iter()
    .filter(|pattern| count(&code, pattern, false) > 0)
    .collect();
    assert!(
        found.is_empty(),
        "exec.rs takes a reference to the owner: {found:?} ({NRT})"
    );
}

/// `enter`は`eml_enter`をまたいで参照を持たない。`eml_enter`を呼ぶまでの`enter`のコードに`&`がなければ、またぐ参照も
/// ない (docs/spec/native.mdの「`eml_enter`」)。
#[test]
fn enter_holds_no_reference_across_eml_enter() {
    let code = nrt_outside_tests("exec.rs");
    let start = code
        .find("unsafe fn enter(")
        .unwrap_or_else(|| panic!("exec.rs has no enter ({NRT})"));
    let call = start
        + code[start..]
            .find("eml_enter(")
            .unwrap_or_else(|| panic!("enter calls no eml_enter ({NRT})"));
    assert!(
        !code[start..call].contains('&'),
        "enter makes a reference before eml_enter: {} ({NRT})",
        &code[start..call]
    );
}

/// `eml_enter`を呼ぶのは、テストでないコードでは`exec.rs`の1か所だけである (docs/spec/native.mdの「`eml_enter`」)。
#[test]
fn eml_enter_has_one_caller() {
    let calls: Vec<(String, usize)> = nrt()
        .iter()
        .map(|source| {
            let code = outside_tests(source);
            let calls = count(&code, "eml_enter(", false) - count(&code, "fn eml_enter(", false);
            (source.path.clone(), calls)
        })
        .filter(|&(_, calls)| calls > 0)
        .collect();
    assert_eq!(
        calls,
        [("exec.rs".to_string(), 1)],
        "eml_enter is called once, in exec.rs ({NRT})"
    );
}

/// `ctx.runtime`を置くのは`exec.rs`の1か所、下ろすのも`exec.rs`の1か所だけである (docs/spec/native.mdの「`eml_enter`」)。
#[test]
fn set_runtime_has_one_setter_and_one_clearing_site() {
    let sources = nrt();
    let sites: Vec<(String, usize)> = sources
        .iter()
        .map(|source| {
            (
                source.path.clone(),
                count(&outside_tests(source), "set_runtime(", false),
            )
        })
        .filter(|&(_, n)| n > 0)
        .collect();
    assert_eq!(
        sites,
        [("exec.rs".to_string(), 2)],
        "set_runtime is called twice, in exec.rs ({NRT})"
    );
    let code = nrt_outside_tests("exec.rs");
    assert_eq!(
        count(&code, "set_runtime(std::ptr::null_mut())", false),
        1,
        "one of the two set_runtime calls clears it ({NRT})"
    );
}

/// `eml_runtime`のrunはスレッドを始めず、ENDを下ろさない。どちらも`eml_sched`のrunの手順のものである (docs/spec/native.mdの
/// 「実行の始めと終わり」)。テストのmoduleはスレッドを始めてよい。
#[test]
fn the_run_path_starts_no_thread() {
    let patterns = [
        "thread::Builder",
        "thread::scope",
        "thread::spawn",
        "clear_end",
    ];
    assert!(count(&code_of("eml_sched", "src/sequence.rs"), "clear_end", false) > 0);
    let sources = nrt();
    // `stack.rs`のテストは自分の大きさのスレッドを始める。走査はそれを見て、テストのmoduleとして除く
    let stack = sources.iter().find(|source| source.path == "stack.rs");
    assert!(stack.is_some_and(|source| count(&source.code, "thread::Builder", false) > 0));
    let found: Vec<(String, &str)> = sources
        .iter()
        .flat_map(|source| {
            let code = outside_tests(source);
            patterns
                .iter()
                .filter(move |pattern| count(&code, pattern, false) > 0)
                .map(move |&pattern| (source.path.clone(), pattern))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        found.is_empty(),
        "eml_runtime starts a thread: {found:?} ({NRT})"
    );
}

#[test]
fn frame_pointers_are_set_only_in_abi() {
    // 設定の名前は文字列で書くので、文字列も見る
    let sources = native();
    let found: Vec<(&str, usize)> = sources
        .iter()
        .map(|source| {
            let n = count(&source.code_and_strings, "preserve_frame_pointers", false);
            (source.path.as_str(), n)
        })
        .filter(|&(_, n)| n > 0)
        .collect();
    assert_eq!(
        found,
        [("abi.rs", 1)],
        "preserve_frame_pointers is set once, in abi.rs ({NATIVE})"
    );
}

#[test]
fn flags_are_built_only_in_abi() {
    assert_eq!(
        files_with(&native(), "settings::builder", false),
        ["abi.rs"],
        "settings::builder appears only in abi.rs ({NATIVE})"
    );
}

#[test]
fn indirect_calls_are_only_in_apply_thunk_and_bridge() {
    assert_eq!(
        files_with(&native(), "call_indirect", false),
        ["bridge.rs", "lower/apply.rs", "thunk.rs"],
        "call_indirect appears only in bridge.rs, lower/apply.rs and thunk.rs ({NATIVE})"
    );
}

#[test]
fn the_scanner_sees_only_code() {
    let text =
        "// JITModule\nlet s = \"Ctx<\";\nb\n    .ins()\n    .load(x);\nuse eml_heap::layout;\n";
    let code = squeeze(&blank(text, true));
    assert_eq!(count(&code, "JITModule", false), 0);
    assert_eq!(count(&code, "Ctx<", false), 0);
    assert_eq!(count(&squeeze(&blank(text, false)), "Ctx<", false), 1);
    assert_eq!(count(&code, "ins().load", false), 1);
    assert_eq!(count(&code, "eml_heap", true), 1);
    assert_eq!(count("eml_heap_x eml_heapx", "eml_heap", true), 0);
}

/// `r"`、`r#"` (と`b`の付いた形) を探す。`r#type`のような生の識別子は数えない。`"driver"`のように識別子の文字の後の`r"`は
/// 数えない。`eml_jit`の`src/trust.rs`の`has_raw_string`と同じである。
fn has_raw_string(text: &str) -> bool {
    let s = text.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    (0..s.len()).any(|i| {
        let hashes = s[i + 1..].iter().take_while(|&&c| c == b'#').count();
        let opens = s[i] == b'r' && s.get(i + 1 + hashes) == Some(&b'"');
        let start = if i > 0 && s[i - 1] == b'b' { i - 1 } else { i };
        opens && (start == 0 || !ident(s[start - 1]))
    })
}

/// 走査は生の文字列を扱わないので、`eml_native`のどのソースにもあってはならない。`unsafe`の一覧を持たない`eml_native`
/// では、ここが確かめる。
#[test]
fn the_sources_have_no_raw_strings() {
    assert!(has_raw_string("let s = r\"x\";"));
    assert!(has_raw_string("f(br#\"x\"#)"));
    assert!(!has_raw_string("let s = \"driver\";"));
    assert!(!has_raw_string("let r#type = 1;"));
    let root = crate_dir("eml_native").join("src");
    let mut paths = Vec::new();
    walk(&root, &mut paths);
    assert!(paths.len() > 10);
    for path in paths {
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !has_raw_string(&text),
            "{} has a raw string",
            path.display()
        );
    }
}
