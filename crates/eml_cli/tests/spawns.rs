//! どのcrateの`src/`でも、スレッドを作る所と、呼んだスレッドでSIGINTとSIGTERMを塞ぐ所と外す所の一覧。worker 0の
//! ほかのスレッドは本体の始めに2つを塞ぎ、worker 0は塞がない (docs/spec/scheduler.mdの「上限と割り込み」)。塞がずに
//! 作る所や呼んだスレッドの塞ぎを変える所が増えると、待っている読みに`EINTR`が届かなくなるので、それらの所を呼ぶ相手
//! ごとに数えて固定する。テストの項目 (`#[cfg(test)]`、`#[cfg(all(test, …))]`、`#[test]`の付いた項目) と、コメントと
//! リテラルの中は数えない。テストの項目はファイルのどこにあってもよい。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// 所の一覧。`command`は子のプロセスを作り、`backend`は`spawn_masked`で作るbackendの関数を呼ぶ。`eml_io`の`mask.rs`の
/// 2つは塞ぐスレッドを作る関数の中身である。`eml_io`の`threads.rs`の2つは、runのスレッドを始めるscopeの中身で、stdの
/// スレッドと、自分で写したスタックのスレッドを作る。塞ぐかは呼ぶ側が渡す。`eml_sched`の`sequence.rs`の1つは、runの
/// スレッドをそのscopeで始める。`eml_cli`の`lib.rs`の1つは、ネイティブのrunを呼ぶスレッドをそのscopeで塞がずに
/// 始める`on_the_run_thread`である。そのスレッドはREPLのworker 0なので塞がない。`Masked::new`は呼んだスレッドを
/// 塞ぐ。`eml_cli`の`main.rs`のCのライブラリのつなぎと、`lib.rs`のrunを呼ぶスレッドを待つ最初のスレッド、`eml_sched`の
/// `driver.rs`の分かれた席の呼ぶスレッドがそれである。`Unmasked::new`は、Hostが子を作る間、呼んだスレッドの塞ぎを外す。`eml_test_support`の
/// `hosts.rs`の1つは`CaptureHost`の呼び出しで、`eml_io`の`hosts.rs`の1つは`script_host`と`stdio_host`が
/// `with_around_spawn`に渡す関数の中身であり、渡す所も数える。`eml_heap`の`host.rs`の3つは、`Host::spawn`の呼び出しと、`StdHost`が子を作る所と、`StdHost::with_around_spawn`の定義である。`eml_test_support`の
/// `lib.rs`の1つは、テストがネイティブのrunを呼ぶスレッドを塞がずに始める`on_run_thread`である。分かれた席の
/// runでは、そのスレッドは`eml_sched`のrunの手順が自分で塞ぐ。`eml_prof`の`sys.rs`の
/// 1つはsamplerのスレッドを作る所で、呼んだスレッドで同期のシグナルのほかをすべて塞いでから作るので、samplerの
/// スレッドは最初から非同期のシグナルをすべて塞いでいる (docs/spec/scheduler.mdの「上限と割り込み」)。`eml_cli`の
/// `build/tool.rs`の2つは、`eml build`がリンカを子のプロセスとして作る所と、その出力を読むスレッドを作る所である。
/// `eml build`はシグナルのハンドラを入れず、塞ぎも変えないので、子もスレッドもOSの既定のままのシグナルを受ける
/// (docs/spec/build.mdの「コマンド」)。`eml_cli`の`front.rs`の1つは、`--front`がフロントエンドを子のプロセスとして
/// 作る所である。フロントエンドは呼んだスレッドから起こし、`front.rs`は`Masked`を持たず、フロントエンドは呼び手のマスクを受け継ぐ
/// (docs/spec/seam.mdの「`--front`」)。`eml_fuzz`の`main.rs`の2つは、並べて動かすプロセスごとの受け持ちのスレッドを作る所で、
/// `worker.rs`の2つは、emlのプログラムを動かす子のプロセスを作る所と、その出力を読むスレッドを作る所である。親のプロセスは
/// emlのプログラムを動かさず、シグナルのハンドラも入れないので、どれもOSの既定のままのシグナルを受ける
/// (docs/implementation/testing.mdの「生成したプログラムの比較」)。
const EXPECTED: &[(&str, &str, usize)] = &[
    ("eml_cli/src/build/tool.rs", "command.spawn", 1),
    (
        "eml_cli/src/build/tool.rs",
        "std::thread::Builder::new.spawn",
        1,
    ),
    ("eml_cli/src/front.rs", "command.spawn", 1),
    ("eml_cli/src/lib.rs", "Masked::new", 1),
    ("eml_cli/src/lib.rs", "threads.spawn", 1),
    ("eml_cli/src/main.rs", "Masked::new", 1),
    ("eml_fuzz/src/main.rs", "scope.spawn", 2),
    ("eml_fuzz/src/worker.rs", "Command::new.spawn", 1),
    ("eml_fuzz/src/worker.rs", "thread::spawn", 1),
    ("eml_io/src/driver/pool.rs", "backend.spawn", 1),
    ("eml_io/src/driver/resolve.rs", "backend.spawn", 1),
    ("eml_io/src/hosts.rs", "Unmasked::new", 1),
    ("eml_io/src/hosts.rs", "with_around_spawn", 2),
    ("eml_io/src/mask.rs", "builder.spawn", 1),
    ("eml_io/src/mask.rs", "builder.spawn_scoped", 1),
    ("eml_io/src/threads.rs", "builder.spawn_scoped", 1),
    ("eml_io/src/threads.rs", "own.spawn", 1),
    ("eml_prof/src/sys.rs", "thread::Builder::new.spawn", 1),
    ("eml_heap/src/host.rs", "command.spawn", 1),
    ("eml_heap/src/host.rs", "host.spawn", 1),
    ("eml_heap/src/host.rs", "with_around_spawn", 1),
    ("eml_sched/src/driver.rs", "Masked::new", 1),
    ("eml_sched/src/sequence.rs", "threads.spawn", 1),
    ("eml_test_support/src/hosts.rs", "command.spawn", 1),
    ("eml_test_support/src/hosts.rs", "Unmasked::new", 1),
    (
        "eml_test_support/src/lib.rs",
        "std::thread::Builder::new.spawn_scoped",
        1,
    ),
];

#[test]
fn every_thread_but_worker_0_is_masked() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(&root).unwrap() {
        let krate = entry.unwrap().file_name().into_string().unwrap();
        if !root.join(&krate).join("src").is_dir() {
            continue;
        }
        let mut files = Vec::new();
        collect(&root, &format!("{krate}/src"), &mut files);
        for file in files {
            let text = without_tests(&code(&fs::read_to_string(root.join(&file)).unwrap()));
            for key in spawns(&text).into_iter().chain(masks(&text)) {
                *found.entry((file.clone(), key)).or_insert(0) += 1;
            }
        }
    }
    let expected: BTreeMap<(String, String), usize> = EXPECTED
        .iter()
        .map(|&(file, key, n)| ((file.to_string(), key.to_string()), n))
        .collect();
    assert_eq!(found, expected);
}

/// `dir` (`root`からの`/`区切りのパス)の下の`.rs`を集める。テストのディレクトリと`tests.rs`は数えない。
fn collect(root: &Path, dir: &str, files: &mut Vec<String>) {
    for entry in fs::read_dir(root.join(dir)).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        let path = format!("{dir}/{name}");
        if entry.file_type().unwrap().is_dir() {
            if name != "tests" {
                collect(root, &path, files);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" {
            files.push(path);
        }
    }
}

/// コメントと、文字列と文字のリテラルの中身を空白にしたテキスト。改行は残すので、行は元のテキストと同じである。
/// コメントの中に呼び出しの名前を書いても数えず、リテラルの中の括弧も数えない。
fn code(text: &str) -> String {
    let s: Vec<char> = text.chars().collect();
    let mut out: Vec<char> = Vec::with_capacity(s.len());
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        let next = s.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < s.len() && s[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            // ブロックのコメントは入れ子になる
            let mut depth = 0;
            while i < s.len() {
                if s[i] == '/' && s.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.extend([' ', ' ']);
                    i += 2;
                } else if s[i] == '*' && s.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.extend([' ', ' ']);
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    out.push(blank(s[i]));
                    i += 1;
                }
            }
        } else if let Some(hashes) = raw_string_start(&s, i) {
            // `r"…"`、`r#"…"#`、`br"…"`。終わりは`"`と同じ数の`#`である
            let open = s[i..].iter().position(|&c| c == '"').unwrap() + 1;
            out.extend(s[i..i + open].iter());
            i += open;
            while i < s.len()
                && !(s[i] == '"' && (0..hashes).all(|k| s.get(i + 1 + k) == Some(&'#')))
            {
                out.push(blank(s[i]));
                i += 1;
            }
            let close = (s.len() - i).min(hashes + 1);
            out.extend(s[i..i + close].iter());
            i += close;
        } else if c == '"' {
            out.push(c);
            i += 1;
            while i < s.len() && s[i] != '"' {
                if s[i] == '\\' {
                    out.push(' ');
                    i += 1;
                }
                if i < s.len() {
                    out.push(blank(s[i]));
                    i += 1;
                }
            }
            if i < s.len() {
                out.push('"');
                i += 1;
            }
        } else if c == '\'' && char_literal_end(&s, i).is_some() {
            let end = char_literal_end(&s, i).unwrap();
            out.push('\'');
            out.extend((i + 1..end).map(|_| ' '));
            i = end;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out.into_iter().collect()
}

/// `s[i]`から生の文字列が始まるなら、その`#`の数。前が識別子の文字なら、名前の一部である。
fn raw_string_start(s: &[char], i: usize) -> Option<usize> {
    if i > 0 && (s[i - 1].is_alphanumeric() || s[i - 1] == '_') {
        return None;
    }
    let mut j = i;
    if s.get(j) == Some(&'b') {
        j += 1;
    }
    if s.get(j) != Some(&'r') {
        return None;
    }
    j += 1;
    let mut hashes = 0;
    while s.get(j) == Some(&'#') {
        hashes += 1;
        j += 1;
    }
    (s.get(j) == Some(&'"')).then_some(hashes)
}

/// `s[i]`の`'`が文字のリテラルを始めるなら、閉じる`'`の後の位置。lifetimeなら`None`である。
fn char_literal_end(s: &[char], i: usize) -> Option<usize> {
    match s.get(i + 1)? {
        '\\' => {
            // 逃がした文字の後の最初の`'`で閉じる。`'\''`の中の`'`で閉じないように、1文字飛ばして探す
            let close = s.get(i + 3..)?.iter().position(|&c| c == '\'')?;
            Some(i + 3 + close + 1)
        }
        _ => (s.get(i + 2) == Some(&'\'')).then_some(i + 3),
    }
}

/// `code`のテキストから、`#[cfg(test)]`か`#[cfg(all(test, …))]`か`#[test]`の付いた項目を空白にしたもの。項目は属性の後の、
/// 深さ0の`;`か、最初の深さ0の`{`に対応する`}`までである。テストの項目はファイルのどこにあってもよい。
fn without_tests(text: &str) -> String {
    let mut s: Vec<char> = text.chars().collect();
    let marks: [Vec<char>; 3] =
        ["#[cfg(test)]", "#[cfg(all(test", "#[test]"].map(|m| m.chars().collect());
    let mut i = 0;
    while i < s.len() {
        if !marks.iter().any(|m| s[i..].starts_with(m)) {
            i += 1;
            continue;
        }
        let start = i;
        let mut depth = 0i32;
        let mut end = s.len();
        let mut j = i;
        while j < s.len() {
            match s[j] {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                ';' if depth == 0 => {
                    end = j + 1;
                    break;
                }
                '{' if depth == 0 => {
                    end = matching_brace(&s, j);
                    break;
                }
                _ => {}
            }
            j += 1;
        }
        for c in &mut s[start..end] {
            if *c != '\n' {
                *c = ' ';
            }
        }
        i = end;
    }
    s.into_iter().collect()
}

/// `s[open]`の`{`に対応する`}`の後の位置。
fn matching_brace(s: &[char], open: usize) -> usize {
    let mut depth = 0;
    for (k, &c) in s.iter().enumerate().skip(open) {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return k + 1;
                }
            }
            _ => {}
        }
    }
    s.len()
}

/// スレッドかプロセスを作る呼び出しの、`相手.spawn`、`相手.spawn_scoped`、`thread::spawn`の形の名前。相手は、`.`で
/// 繋がった鎖をさかのぼって最初に出会う、括弧の付かない名前 (変数かフィールド) である。途中のメソッドの呼び出しは
/// 引数ごと飛ばすので、`builder.stack_size(n).spawn_scoped(`も、改行してから`.spawn_scoped(`と書いた呼び出しも
/// `builder`で数える。鎖が`Builder::new()`のような呼び出しから始まるなら、相手はそのパスである。
fn spawns(text: &str) -> Vec<String> {
    let s = text.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let skip_space = |mut i: usize| {
        while i > 0 && s[i - 1].is_ascii_whitespace() {
            i -= 1;
        }
        i
    };
    let mut keys = Vec::new();
    for method in ["spawn", "spawn_scoped"] {
        let call = format!("{method}(");
        for (at, _) in text.match_indices(&call) {
            if at > 0 && word(s[at - 1]) {
                continue;
            }
            if text[..at].ends_with("thread::") && method == "spawn" {
                keys.push("thread::spawn".to_string());
                continue;
            }
            let mut i = skip_space(at);
            let mut key = None;
            while key.is_none() && i > 0 && s[i - 1] == b'.' {
                i = skip_space(i - 1);
                let called = i > 0 && s[i - 1] == b')';
                if called {
                    let mut depth = 0;
                    while i > 0 {
                        i -= 1;
                        match s[i] {
                            b')' => depth += 1,
                            b'(' => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                let end = i;
                // `a::b::c`のパスなら全体を名前とする
                while i > 0 && (word(s[i - 1]) || text[..i].ends_with("::")) {
                    i -= if word(s[i - 1]) { 1 } else { 2 };
                }
                if i == end {
                    break;
                }
                let head = !text[..skip_space(i)].ends_with('.');
                if !called || head {
                    key = Some(&text[i..end]);
                }
                i = skip_space(i);
            }
            if let Some(key) = key {
                keys.push(format!("{key}.{method}"));
            }
        }
    }
    keys
}

/// `Masked::new`と`Unmasked::new`と`with_around_spawn`の呼び出しの名前。前が識別子の文字なら、ほかの名前の一部
/// なので数えない。
fn masks(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for name in ["Masked::new", "Unmasked::new", "with_around_spawn"] {
        let call = format!("{name}(");
        for (at, _) in text.match_indices(&call) {
            let before = text[..at].chars().next_back();
            if !before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                keys.push(name.to_string());
            }
        }
    }
    keys
}
