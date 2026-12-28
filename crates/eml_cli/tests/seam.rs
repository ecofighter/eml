//! 継ぎ目のテスト(docs/implementation/testing.mdの「継ぎ目のテスト」)。5つの組がある。
//!
//! - 全域性: LIRのテキストがどんなバイト列でも、`eml_lir::text::read`と`Trusted::new`はpanicせず、verifierを通った
//!   プログラムは下ろしでもpanicしない(docs/spec/lir.mdの「verifier」)。コンパイルしたプログラムのテキストを決まった
//!   演算子で変え、`read`、`Trusted::new`、`eml_aot::object`の順に流す。verifierを通ったプログラムのコードは必ず組める
//! - 要約値と見出し: `DIGEST`が継ぎ目の文のハッシュであること、どのサンプルのファイルも書き手の不動点であること、
//!   見出しを1か所で確かめること(docs/spec/seam.mdの「継ぎ目」「要約値」)
//! - フレーム: 要求と足りない鍵の応答が読み戻ること、読み手が正規でない形をどれも断ること
//!   (docs/spec/seam.mdの「フレーム」)
//! - 応答: `seam::answer`が手で書いた要求に決まったバイトで答えること、問われない答えが応答を変えないこと、断りが
//!   1行であること(docs/spec/seam.mdの「応答」)
//! - 回: `seam::exchange`が各鍵を1度だけ読み、回ごとに前の要求を広げること、フロントエンドの応答を確かめの順に断ること
//!   (docs/spec/seam.mdの「回」)

use std::fs;

use eml_cli::package::Key;
use eml_cli::seam::{
    Answers, FrameError, FrameTarget, Kind as RequestKind, RequestFrame, read_missing,
    read_request, write_missing, write_request,
};
use eml_hir::{
    Dependency, EntryPlace, Malformed, ModulePath, NameError, Package, PackageId, Packages,
    ReadError, Request, Target, Unreadable,
};

use crate::common::workspace;

/// 普段のテストで変えるプログラム。Cの表を持つもの、節とエフェクトを持つもの、浮動小数点数と文字列を返す`par`を持つもの。
pub const PROGRAMS: [&str; 3] = [
    "tests/ui/run/ffi/libm_sqrt.em",
    "tests/ui/run/effects/effect_parameters.em",
    "tests/ui/run/par/pair_of_values.em",
];

/// ワークスペースからの相対パス`file`のプログラムを、`eml run`と同じ探し方でコンパイルし、LIRのテキストにする。
pub fn compiled_text(file: &str) -> String {
    let path = workspace().join(file);
    let entry = eml_cli::package::for_entry(&path, None).unwrap_or_else(|error| panic!("{error}"));
    let text = fs::read_to_string(&path).unwrap();
    let session = eml_cli::Session::load(&entry.request(&text), &entry.source());
    let program = session
        .compile()
        .program
        .unwrap_or_else(|| panic!("{file}: the program has errors"))
        .unwrap_or_else(|error| panic!("{file}: {error}"));
    eml_lir::text::write(&program)
}

/// 変えたテキスト1つ。`what`は演算子と地点で、失敗の文に書く。
pub struct Mutation {
    pub what: String,
    pub text: String,
}

/// `text`を読み、受け入れたら`Trusted::new`に渡し、それも受け入れたらobjectを書く。panicと、verifierを通ったプログラムの
/// コードをCraneliftが組めないこと (`BuildError::Module`) が失敗で、ほかの誤りは捨てる。devのビルドのCraneliftはCLIFの型を
/// 確かめるので、位置と違う機械の型の値を下ろしたことは、後者にだけ現れる。
pub fn lower(text: &str) {
    let Ok(program) = eml_lir::text::read(text) else {
        return;
    };
    // SAFETY: 変えたプログラムはP1を満たすとは限らない。ここのプログラムはobjectに書くだけで、動かさない。`eml_aot`と
    // `eml_native`は`unsafe`を持たないので、未定義の動作に届かない(docs/spec/lir.mdの「エンジンの約束」)
    let Ok(trusted) = (unsafe { eml_lir::Trusted::new(program) }) else {
        return;
    };
    if let Err(eml_aot::BuildError::Module(error)) = eml_aot::object(&trusted) {
        panic!("the native code cannot be built: {error}");
    }
}

/// `text`の変異を、各演算子の`k`個の地点で1つずつ`lower`に流す。失敗は位置つきでテストを落とす。
pub fn mutate_and_lower(text: &str, k: usize) {
    for mutation in mutations(text, k) {
        lower(&mutation.text);
    }
}

/// `text`の変異。演算子ごとに、当てられる地点を頭から並べ、そこから等しい間隔で`k`個を選ぶ。
pub fn mutations(text: &str, k: usize) -> Vec<Mutation> {
    let bytes = text.as_bytes();
    let lines = lines(text);
    let tokens = tokens(text);
    let mut out = Vec::new();
    // 同じ2行を入れ替えたような、テキストを変えない変異は数えない
    let mut push = |what: String, bytes: Vec<u8>| {
        let mutated = String::from_utf8_lossy(&bytes).into_owned();
        if mutated != text {
            out.push(Mutation {
                what,
                text: mutated,
            })
        }
    };
    let line_of = |at: usize| text[..at].matches('\n').count() + 1;

    // バイト: 消す、重ねる、1ビットを反転する
    for (i, at) in spread(bytes.len(), k).into_iter().enumerate() {
        let line = line_of(at);
        let mut deleted = bytes.to_vec();
        deleted.remove(at);
        push(format!("delete the byte {at} (line {line})"), deleted);
        let mut doubled = bytes.to_vec();
        doubled.insert(at, bytes[at]);
        push(format!("double the byte {at} (line {line})"), doubled);
        let mut flipped = bytes.to_vec();
        flipped[at] ^= 1 << (i % 7);
        push(
            format!("flip bit {} of the byte {at} (line {line})", i % 7),
            flipped,
        );
    }

    // 行: 関数の中の隣り合う2行を入れ替える、隣り合う2つの宣言を入れ替える、1行を消す
    let body: Vec<usize> = (0..lines.len().saturating_sub(1))
        .filter(|&i| {
            lines[i].body && lines[i + 1].body && lines[i].function == lines[i + 1].function
        })
        .collect();
    for i in pick(&body, k) {
        let (a, b) = (&lines[i], &lines[i + 1]);
        let mut swapped = text[..a.start].to_string();
        swapped.push_str(&text[b.start..b.end]);
        swapped.push_str(&text[a.start..a.end]);
        swapped.push_str(&text[b.end..]);
        push(
            format!("swap the lines {} and {}", i + 1, i + 2),
            swapped.into_bytes(),
        );
    }
    let units = declarations(&lines);
    let pairs: Vec<usize> = (0..units.len().saturating_sub(1)).collect();
    for j in pick(&pairs, k) {
        let ((a0, a1), (b0, b1)) = (units[j], units[j + 1]);
        let mut swapped = text[..a0].to_string();
        swapped.push_str(&text[b0..b1]);
        swapped.push_str(&text[a0..a1]);
        swapped.push_str(&text[b1..]);
        push(
            format!(
                "swap the declarations at lines {} and {}",
                line_of(a0),
                line_of(b0)
            ),
            swapped.into_bytes(),
        );
    }
    let all: Vec<usize> = (0..lines.len()).collect();
    for i in pick(&all, k) {
        let mut deleted = text[..lines[i].start].to_string();
        deleted.push_str(&text[lines[i].end..]);
        push(format!("delete the line {}", i + 1), deleted.into_bytes());
    }

    // トークン: 同じ種類のほかのものか、大きな数に替える
    let functions: Vec<&str> = tokens
        .windows(2)
        .filter(|pair| &text[pair[0].start..pair[0].end] == "fn")
        .map(|pair| &text[pair[1].start..pair[1].end])
        .collect();
    for kind in [
        Kind::Var,
        Kind::Repr,
        Kind::Callee,
        Kind::Label,
        Kind::Number,
    ] {
        let sites: Vec<(usize, usize)> = tokens
            .iter()
            .enumerate()
            .filter_map(|(i, _)| site(text, &tokens, i, kind))
            .collect();
        let indices: Vec<usize> = (0..sites.len()).collect();
        for (n, at) in pick(&indices, k).into_iter().enumerate() {
            let (start, end) = sites[at];
            let old = &text[start..end];
            let new = replacement(kind, old, n, at, &sites, text, &functions);
            let mut replaced = text[..start].to_string();
            replaced.push_str(&new);
            replaced.push_str(&text[end..]);
            push(
                format!(
                    "replace {kind:?} `{old}` with `{new}` (line {})",
                    line_of(start)
                ),
                replaced.into_bytes(),
            );
        }
    }

    let splice = |(start, end): (usize, usize), new: &str| {
        format!("{}{new}{}", &text[..start], &text[end..]).into_bytes()
    };
    // 並び: 引数か仮引数の並びを空にする
    let lists = lists(text);
    for at in pick(&(0..lists.len()).collect::<Vec<_>>(), k) {
        let (start, end) = lists[at];
        push(
            format!(
                "empty the list `({})` (line {})",
                &text[start..end],
                line_of(start)
            ),
            splice(lists[at], ""),
        );
    }

    // オペランド: 使う変数を、別の種類の定数に替える
    let constants = [
        "()".to_string(),
        "1.5".to_string(),
        format!("&{}", value_target(text, &tokens, &functions)),
        "#0".to_string(),
    ];
    let operands: Vec<(usize, usize)> = tokens
        .iter()
        .map(|token| (token.start, token.end))
        .filter(|&(start, end)| is_var(&text[start..end]))
        .collect();
    for (n, at) in pick(&(0..operands.len()).collect::<Vec<_>>(), k)
        .into_iter()
        .enumerate()
    {
        let (start, end) = operands[at];
        let new = &constants[n % constants.len()];
        push(
            format!(
                "replace the operand `{}` with `{new}` (line {})",
                &text[start..end],
                line_of(start)
            ),
            splice(operands[at], new),
        );
    }
    out
}

/// 空でない引数か仮引数の並びの、括弧の中の範囲。
fn lists(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut open = Vec::new();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'(' => open.push(i + 1),
            b')' => {
                // 組の構築子の名前`(,)`は並びではない
                if let Some(start) = open.pop()
                    && bytes[start..i].iter().any(|&b| b != b',')
                {
                    out.push((start, i));
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// 関数の値の定数が指す関数。値になれるのは引数を持つ関数だけなので、エントリでない引数のない関数が
/// あればそれを選び、verifierがそれを断るかを見る (docs/spec/lir.mdの「関数の ABI」)。
fn value_target<'a>(text: &'a str, tokens: &[Token], functions: &[&'a str]) -> &'a str {
    let word = |token: &Token| &text[token.start..token.end];
    let entry = tokens
        .windows(2)
        .find(|pair| word(&pair[0]) == "entry")
        .map(|pair| word(&pair[1]));
    tokens
        .windows(2)
        .filter(|pair| word(&pair[0]) == "fn" && text[pair[1].end..].starts_with("()"))
        .map(|pair| word(&pair[1]))
        .find(|name| Some(*name) != entry)
        .unwrap_or(functions[0])
}

/// `n`個の地点から等しい間隔で選んだ`k`個の添字。地点が`k`個に満たなければすべてである。
fn spread(n: usize, k: usize) -> Vec<usize> {
    let m = k.min(n);
    (0..m).map(|i| (2 * i + 1) * n / (2 * m)).collect()
}

fn pick(items: &[usize], k: usize) -> Vec<usize> {
    spread(items.len(), k)
        .into_iter()
        .map(|i| items[i])
        .collect()
}

/// 1行。`start..end`は終わりのLFを含む。`body`は関数の見出しと閉じ括弧の間の行で、`function`はその関数の番号である。
struct Line {
    start: usize,
    end: usize,
    body: bool,
    function: usize,
}

fn lines(text: &str) -> Vec<Line> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut function = 0;
    let mut inside = false;
    for line in text.split_inclusive('\n') {
        let end = start + line.len();
        let content = line.trim_end_matches('\n');
        let header = !inside && content.ends_with('{') && is_function_header(content);
        let close = inside && content == "}";
        if header {
            inside = true;
            function += 1;
        }
        out.push(Line {
            start,
            end,
            body: inside && !header && !close,
            function,
        });
        if close {
            inside = false;
        }
        start = end;
    }
    out
}

fn is_function_header(line: &str) -> bool {
    line.split(' ').any(|word| word == "fn")
}

/// 宣言のバイトの範囲。表の行は1行ずつ、関数は見出しから閉じ括弧までである。
fn declarations(lines: &[Line]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let start = lines[i].start;
        let mut j = i;
        while j + 1 < lines.len() && lines[j + 1].body {
            j += 1;
        }
        // 関数の見出しの後の本文の行と、閉じ括弧の行を含める
        if j > i {
            j += 1;
        }
        let j = j.min(lines.len() - 1);
        out.push((start, lines[j].end));
        i = j + 1;
    }
    out
}

/// 語か文字列の範囲。文字列は引用符を含む。
#[derive(Clone, Copy)]
struct Token {
    start: usize,
    end: usize,
}

fn tokens(text: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                i += if bytes[i] == b'\\' { 2 } else { 1 };
            }
            i = (i + 1).min(bytes.len());
            out.push(Token { start, end: i });
        } else if is_delimiter(c) {
            i += 1;
        } else {
            let start = i;
            while i < bytes.len() && !is_delimiter(bytes[i]) && bytes[i] != b'"' {
                i += 1;
            }
            out.push(Token { start, end: i });
        }
    }
    out
}

fn is_delimiter(c: u8) -> bool {
    matches!(
        c,
        b' ' | b'\n' | b'(' | b')' | b'{' | b'}' | b'[' | b']' | b','
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Var,
    Repr,
    Callee,
    Label,
    Number,
}

const REPRS: [&str; 11] = [
    "obj", "tobj", "int", "float", "enum", "unit", "token", "ev", "cev", "rev", "evv",
];

/// トークン`i`の中で`kind`の種類に当たる範囲。
fn site(text: &str, tokens: &[Token], i: usize, kind: Kind) -> Option<(usize, usize)> {
    let Token { start, end } = tokens[i];
    let word = &text[start..end];
    if word.starts_with('"') {
        let after_call = i > 0
            && matches!(
                &text[tokens[i - 1].start..tokens[i - 1].end],
                "call" | "closure" | "&"
            );
        return (kind == Kind::Callee && after_call).then_some((start, end));
    }
    // 束縛の`:`と、reuseの`=`は語の一部に読まれる
    let lead = usize::from(word.starts_with('=') || word.starts_with('&'));
    let trail = usize::from(word.ends_with(':') && word.len() > 1);
    let (s, e) = (start + lead, end - trail);
    let core = &text[s..e];
    match kind {
        Kind::Var => is_var(core).then_some((s, e)),
        Kind::Repr => REPRS.contains(&core).then_some((s, e)),
        Kind::Label => (core.len() > 1
            && core.starts_with('b')
            && core[1..].bytes().all(|b| b.is_ascii_digit()))
        .then_some((s, e)),
        Kind::Callee => {
            let after_call = i > 0
                && matches!(
                    &text[tokens[i - 1].start..tokens[i - 1].end],
                    "call" | "closure"
                );
            (word.starts_with('&') && !core.is_empty() || after_call).then_some((s, e))
        }
        Kind::Number => {
            if let Some(digits) = core.strip_prefix('#') {
                (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
                    .then_some((s + 1, e))
            } else if is_var(core) {
                let dot = core.rfind('.').unwrap();
                Some((s + dot + 1, e))
            } else {
                None
            }
        }
    }
}

fn is_var(word: &str) -> bool {
    let Some(dot) = word.rfind('.') else {
        return false;
    };
    let (name, number) = (&word[..dot], &word[dot + 1..]);
    !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$' | b'\'' | b'.'))
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit())
}

/// `n`番目に選んだ地点`sites[at]`の`old`に替える語。同じ種類のほかの語と、大きな数を交互に使う。
fn replacement(
    kind: Kind,
    old: &str,
    n: usize,
    at: usize,
    sites: &[(usize, usize)],
    text: &str,
    functions: &[&str],
) -> String {
    // 近くの語のほうが同じ関数の中にあり、読み手を通ってverifierまで届きやすいので、前の地点から探す
    let other = || {
        let word = |&(s, e): &(usize, usize)| &text[s..e];
        sites[..at]
            .iter()
            .rev()
            .map(word)
            .chain(sites[at..].iter().map(word))
            .find(|word| *word != old)
            .unwrap_or(old)
            .to_string()
    };
    match kind {
        Kind::Var => other(),
        // 構造体のreprは配置を`#N`でも書けるので、表の外の配置の構造体にも替える
        Kind::Repr => match n % 2 {
            0 => {
                let at = REPRS.iter().position(|r| *r == old).unwrap();
                REPRS[(at + 1 + n) % REPRS.len()].to_string()
            }
            _ => format!("#4294967295{{{old}}}"),
        },
        Kind::Callee => match n % 2 {
            0 => functions
                .iter()
                .find(|name| **name != old)
                .map_or_else(other, |name| name.to_string()),
            _ => "nowhere$fn".to_string(),
        },
        Kind::Label => match n % 2 {
            0 => format!("b{}", old[1..].parse::<u64>().unwrap() + 1),
            _ => "b4294967295".to_string(),
        },
        Kind::Number => match n % 3 {
            0 => (old.parse::<u128>().unwrap() + 1).to_string(),
            1 => "4294967295".to_string(),
            _ => "18446744073709551616".to_string(),
        },
    }
}

/// 3つのプログラムの変異でpanicしない。1つのプログラムがおよそ50の変異を流す(docs/implementation/testing.mdの
/// 「継ぎ目のテスト」)。
#[test]
fn no_text_panics() {
    for program in PROGRAMS {
        mutate_and_lower(&compiled_text(program), 4);
    }
}

/// 継ぎ目のサンプルのディレクトリ(docs/spec/seam.mdの「要約値」)。
fn sample_dir() -> std::path::PathBuf {
    workspace().join("crates/eml_cli/tests/seam/sample")
}

/// サンプルのファイルを、名前のバイトの順に(名前、中身)で返す。
fn samples() -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = fs::read_dir(sample_dir())
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            (name, fs::read(entry.path()).unwrap())
        })
        .collect();
    files.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    files
}

/// FNV-1a-64。ABIの識別子と同じ関数だが、`eml_runtime`はこれを公開しない。
fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// 要約値は、継ぎ目の文(版、externの行、サンプルのファイル)のハッシュである。違えば貼る値を書いて落ちる。
#[test]
fn the_digest_is_the_hash_of_the_seam() {
    let mut sentence = format!("lir {}\n", eml_lir::LIR_VERSION).into_bytes();
    sentence.extend_from_slice(eml_extern::text::rows().as_bytes());
    for (name, bytes) in samples() {
        sentence.extend_from_slice(name.as_bytes());
        sentence.push(b'\n');
        sentence.extend_from_slice(&bytes);
    }
    let digest = format!("{:016x}", fnv1a64(&sentence));
    assert_eq!(
        eml_cli::seam::DIGEST,
        digest,
        "the seam changed: paste \"{digest}\" into `DIGEST` in crates/eml_cli/src/seam.rs"
    );
}

/// どのサンプルのファイルも、書き手の不動点である。文法、正規形、`quote`の変更のうち目に見えるものがここで落ちる。
#[test]
fn every_sample_file_is_a_fixpoint() {
    let files = samples();
    assert!(!files.is_empty());
    for (name, bytes) in files {
        let text = String::from_utf8(bytes).unwrap_or_else(|_| panic!("{name}: not UTF-8"));
        let written = if name.ends_with(".lir") {
            let program = eml_lir::text::read(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
            eml_lir::text::write(&program)
        } else if name.ends_with(".request") {
            let frame = read_request(text.as_bytes()).unwrap_or_else(|e| panic!("{name}: {e}"));
            frame.with_request(|request| write_request(frame.kind, request, &frame.answers))
        } else if name.ends_with(".missing") {
            let keys = read_missing(text.as_bytes()).unwrap_or_else(|e| panic!("{name}: {e}"));
            write_missing(&keys)
        } else {
            panic!("{name}: a sample file ends with `.lir`, `.request` or `.missing`");
        };
        assert!(
            written == text,
            "{name}: not canonical; the writer prints:\n{written}"
        );
    }
}

/// サンプルは、文法の語のうち表から来るものも覆う。どの基本操作の名前も、`extern submit`も`extern take`も、どれかの
/// `.lir`のファイルに現れる。名前を変えるか足せばサンプルが変わり、要約値が変わる(docs/spec/seam.mdの「要約値」)。
#[test]
fn the_samples_cover_every_primitive_and_extern_form() {
    let lir: String = samples()
        .into_iter()
        .filter(|(name, _)| name.ends_with(".lir"))
        .map(|(_, bytes)| String::from_utf8(bytes).unwrap())
        .collect();
    let mut words: Vec<String> = eml_lir::Prim::KINDS
        .iter()
        .map(|kind| {
            let immediate = match kind.immediates() {
                eml_lir::Immediates::None => "(",
                _ => "[",
            };
            format!("prim {}{immediate}", kind.name())
        })
        .collect();
    words.extend(["extern submit ".to_string(), "extern take ".to_string()]);
    for word in words {
        assert!(lir.contains(&word), "no sample `.lir` file has `{word}`");
    }
}

/// 見出しは本文の外にあり、`split_header`が1か所で確かめる。形が違えば`Header`、形が合って要約値が違えば`Digest`。
#[test]
fn the_header_is_checked_first() {
    use eml_cli::seam::{DIGEST, FrameError, header, split_header};

    assert_eq!(header(), format!("eml-lir {DIGEST}\n"));
    let framed = [header().as_bytes(), b"body\n"].concat();
    assert_eq!(split_header(&framed), Ok(&b"body\n"[..]));
    assert_eq!(split_header(header().as_bytes()), Ok(&b""[..]));

    for bad in [
        &b""[..],
        b"eml-lir",
        b"eml-lir \n",
        b"eml-lir 0123\n",
        b"lir 0123456789abcdef\nrest",
        b"eml-lir 0123456789abcdeF\nrest",
        b"eml-lir 0123456789abcdef rest",
        b"eml-lir 0123456789abcdef0\n",
        b"eml-lir  0123456789abcdef\n",
        b"\xffeml-lir 0123456789abcdef\n",
    ] {
        assert_eq!(split_header(bad), Err(FrameError::Header), "{bad:?}");
    }

    let other = if DIGEST == "0123456789abcdef" {
        "fedcba9876543210"
    } else {
        "0123456789abcdef"
    };
    let wrong = format!("eml-lir {other}\nbody");
    assert_eq!(
        split_header(wrong.as_bytes()),
        Err(FrameError::Digest {
            found: other.to_string()
        })
    );
}

fn key(package: usize, path: &str) -> Key {
    Key {
        package: PackageId::new(package),
        path: ModulePath(path.split('.').map(str::to_string).collect()),
    }
}

/// 根と、`unsafe`の許しを持つ依存と、テストだけの依存の3つのパッケージの表。
fn graph() -> Packages {
    let dependency = |key: &str, package: usize| Dependency {
        key: key.to_string(),
        package: PackageId::new(package),
    };
    Packages::new(
        vec![
            Package {
                name: None,
                shown: "app/".to_string(),
                deps: vec![dependency("net", 1)],
                unsafe_ok: false,
            },
            Package {
                name: Some("net".to_string()),
                shown: "../net/src/".to_string(),
                deps: Vec::new(),
                unsafe_ok: true,
            },
            Package {
                name: Some("spec".to_string()),
                shown: "../spec/".to_string(),
                deps: Vec::new(),
                unsafe_ok: false,
            },
        ],
        vec![dependency("spec", 2)],
    )
    .unwrap()
}

/// 要求を書いて読み戻す。読み戻した要求は元と同じ部品を持ち、書き直せば同じバイトになる。
fn round_trip(
    kind: RequestKind,
    request: &Request<'_>,
    answers: &Answers,
) -> (String, RequestFrame) {
    let body = write_request(kind, request, answers);
    let frame = read_request(body.as_bytes()).unwrap_or_else(|e| panic!("{e}\n{body}"));
    assert_eq!(frame.kind, kind);
    assert_eq!(frame.packages, *request.packages);
    assert_eq!(&frame.answers, answers);
    let again = frame.with_request(|read| write_request(frame.kind, read, &frame.answers));
    assert_eq!(again, body);
    (body, frame)
}

/// 要求と足りない鍵の本文は、docs/spec/seam.mdの「フレーム」の文法で書かれ、同じ中身に読み戻る。
#[test]
fn frames_read_back() {
    // 1つのファイルの形の最初の回(docs/spec/seam.mdの「フレーム」の例)
    let text = "import Util\nmain = println (Util.greet \"eml\")";
    let request = Request::file("run/x.em", text);
    let (body, frame) = round_trip(RequestKind::Lir, &request, &Answers::new());
    assert_eq!(
        body,
        "lir\npackage \"\" \"run/\" safe\nentry \"run/x.em\" \"x.em\" \"import Util\\nmain = println (Util.greet \\\"eml\\\")\"\n"
    );
    assert_eq!(
        frame.target,
        FrameTarget::Entry {
            path: "run/x.em".to_string(),
            library_file: Some("x.em".to_string()),
            test: false,
            text: text.to_string(),
        }
    );
    let keys = [key(0, "Util")];
    let missing = write_missing(&keys);
    assert_eq!(missing, "missing\nkey 0 \"Util\"\n");
    assert_eq!(read_missing(missing.as_bytes()), Ok(keys.to_vec()));

    // 2回目は答えを足す
    let answers = Answers::from([(
        key(0, "Util"),
        Ok("greet s = \"hello \" ++ s ++ \"!\"".to_string()),
    )]);
    let (body, _) = round_trip(RequestKind::Lir, &request, &answers);
    assert!(body.ends_with("found 0 \"Util\" \"greet s = \\\"hello \\\" ++ s ++ \\\"!\\\"\"\n"));

    // グラフ、テストのエントリ、ライブラリの外のエントリ、4種類の答え
    let packages = graph();
    let request = Request {
        packages: std::borrow::Cow::Borrowed(&packages),
        target: Target::Entry {
            path: "tests/t.em",
            text: "main = ()",
            place: EntryPlace {
                library_file: None,
                test: true,
            },
        },
    };
    let answers = Answers::from([
        (key(0, "A"), Ok("x = 1\r\t\u{7f}é".to_string())),
        (key(0, "A.B"), Err(ReadError::NotFound)),
        (
            key(0, "AB"),
            Err(ReadError::Unreadable(Unreadable::NotUtf8)),
        ),
        (
            key(1, "Net"),
            Err(ReadError::CaseMismatch {
                actual: "net".to_string(),
            }),
        ),
        (
            key(1, "Net.Tcp"),
            Err(ReadError::Unreadable(Unreadable::NotAFile)),
        ),
        (
            key(2, "Spec"),
            Err(ReadError::Unreadable(Unreadable::Denied)),
        ),
        (
            key(2, "Spec'"),
            Err(ReadError::Unreadable(Unreadable::Other)),
        ),
    ]);
    let (body, frame) = round_trip(RequestKind::Check, &request, &answers);
    assert_eq!(
        body,
        "check
package \"\" \"app/\" safe
dep \"net\" 1
dev \"spec\" 2
package \"net\" \"../net/src/\" unsafe
package \"spec\" \"../spec/\" safe
test \"tests/t.em\" \"\" \"main = ()\"
found 0 \"A\" \"x = 1\\r\\t\\u{7f}é\"
notfound 0 \"A.B\"
unreadable 0 \"AB\" notutf8
case 1 \"Net\" \"net\"
unreadable 1 \"Net.Tcp\" notafile
unreadable 2 \"Spec\" denied
unreadable 2 \"Spec'\" other
"
    );
    assert!(matches!(
        frame.target,
        FrameTarget::Entry {
            library_file: None,
            test: true,
            ..
        }
    ));

    // ライブラリの検査は、モジュールをパスの順に並べ直して書く
    let modules = [
        (ModulePath(vec!["B".to_string()]), "b = 2"),
        (ModulePath(vec!["A".to_string(), "C".to_string()]), "c = 3"),
        (ModulePath(vec!["A".to_string()]), "a = 1"),
    ];
    let request = Request {
        packages: std::borrow::Cow::Owned(Packages::single("lib/")),
        target: Target::Library(&modules),
    };
    let (body, frame) = round_trip(RequestKind::Library, &request, &Answers::new());
    assert_eq!(
        body,
        "library\npackage \"\" \"lib/\" safe\nmodule \"A\" \"a = 1\"\nmodule \"A.C\" \"c = 3\"\nmodule \"B\" \"b = 2\"\n"
    );
    let FrameTarget::Library(read) = frame.target else {
        panic!("not a library target")
    };
    assert_eq!(read.len(), 3);

    let keys = [key(0, "Util"), key(1, "Net.Tcp"), key(0, "A")];
    let missing = write_missing(&keys);
    assert_eq!(read_missing(missing.as_bytes()), Ok(keys.to_vec()));
}

/// 断る例: 何の例か、本文、読み手の結果。
type Case<B, T> = (&'static str, B, Result<T, FrameError>);

/// 読み手は、書き手が書かないバイトをどれも断る。どのフレームのバイトも中身の関数になる
/// (docs/spec/seam.mdの「フレーム」)。
#[test]
fn the_reader_rejects_each_non_canonical_form() {
    use eml_cli::seam::split_header;

    let at = |offset: usize, expected: &'static str| Err(FrameError::At { offset, expected });
    let entry = "entry \"x.em\" \"x.em\" \"main = ()\"\n";
    let root = "package \"\" \"\" safe\n";
    let request = |rest: &str| format!("lir\n{root}{entry}{rest}");
    assert!(read_request(request("").as_bytes()).is_ok());

    // 見出しがないか違う
    let body = request("");
    assert_eq!(split_header(body.as_bytes()), Err(FrameError::Header));
    let other = format!("eml-lir 0000000000000000\n{body}");
    assert!(matches!(
        split_header(other.as_bytes()),
        Err(FrameError::Digest { .. })
    ));

    let cases: Vec<Case<String, RequestFrame>> = vec![
        (
            "an empty body",
            String::new(),
            at(0, "a request kind (`check`, `lir` or `library`)"),
        ),
        (
            "an unknown word",
            format!("run\n{root}{entry}"),
            at(0, "a request kind (`check`, `lir` or `library`)"),
        ),
        (
            "a leading zero",
            request("notfound 00 \"A\"\n"),
            at(64, "a number without leading zeros"),
        ),
        (
            "a number past 2^32−1",
            request("notfound 4294967296 \"A\"\n"),
            at(64, "a number at most 4294967295"),
        ),
        (
            "two spaces",
            request("notfound  0 \"A\"\n"),
            at(64, "a number"),
        ),
        (
            "a space before the end",
            request("notfound 0 \"A\" \n"),
            at(69, "the end of the record"),
        ),
        (
            "a carriage return",
            format!("lir\r\n{root}{entry}"),
            at(3, "the end of the record"),
        ),
        (
            "a string quote does not write",
            request("found 0 \"A\" \"\\'\"\n"),
            at(67, "a quoted string"),
        ),
        (
            "a raw control character",
            request("found 0 \"A\" \"\t\"\n"),
            at(67, "a quoted string"),
        ),
        (
            "an escape of a plain character",
            request("found 0 \"A\" \"\\u{41}\"\n"),
            at(67, "a quoted string"),
        ),
        (
            "an unquoted field",
            request("notfound 0 A\n"),
            at(66, "a quoted string"),
        ),
        (
            "an unknown answer",
            request("lost 0 \"A\"\n"),
            at(55, "an answer record"),
        ),
        (
            "an unknown unreadable kind",
            request("unreadable 0 \"A\" gone\n"),
            at(72, "an unreadable kind"),
        ),
        (
            "a target before the packages",
            format!("lir\n{entry}{root}"),
            at(4, "a `package` record"),
        ),
        (
            "a package after the target",
            request(root),
            at(55, "an answer record"),
        ),
        (
            "a module in a lir request",
            request("module \"A\" \"\"\n"),
            at(55, "an answer record"),
        ),
        (
            "an entry in a library request",
            format!("library\n{root}{entry}"),
            at(27, "an answer record"),
        ),
        (
            "dev after another package",
            format!("lir\n{root}package \"a\" \"\" safe\ndev \"a\" 1\n{entry}"),
            at(43, "an `entry` or `test` record"),
        ),
        (
            "dev before dep",
            format!(
                "lir\npackage \"\" \"\" safe\ndev \"b\" 2\ndep \"a\" 1\npackage \"a\" \"\" safe\npackage \"b\" \"\" safe\n{entry}"
            ),
            at(33, "an `entry` or `test` record"),
        ),
        (
            "dependencies out of key order",
            format!(
                "lir\npackage \"\" \"\" safe\ndep \"b\" 1\ndep \"a\" 2\npackage \"b\" \"\" safe\npackage \"a\" \"\" safe\n{entry}"
            ),
            Err(FrameError::Packages(Malformed::KeyOrder {
                key: "a".to_string(),
            })),
        ),
        (
            "a malformed graph",
            format!("lir\npackage \"\" \"\" unsafe\n{entry}"),
            Err(FrameError::Packages(Malformed::RootUnsafe)),
        ),
        (
            "a dependency outside the graph",
            format!("lir\n{root}dep \"a\" 1\n{entry}"),
            Err(FrameError::Packages(Malformed::OutOfTable {
                key: "a".to_string(),
                package: PackageId::new(1),
            })),
        ),
        (
            "a line feed in a package name",
            format!("lir\n{root}dep \"a\" 1\npackage \"a\\nb\" \"\" safe\n{entry}"),
            Err(FrameError::Packages(Malformed::InvalidName {
                name: "a\nb".to_string(),
                error: NameError::Invalid,
            })),
        ),
        (
            "a line feed in a dependency key",
            format!("lir\n{root}dep \"a\\nb\" 1\npackage \"a\" \"\" safe\n{entry}"),
            Err(FrameError::Packages(Malformed::InvalidKey {
                key: "a\nb".to_string(),
                error: NameError::Invalid,
            })),
        ),
        (
            "a directory without its slash",
            format!("lir\npackage \"\" \"app\" safe\n{entry}"),
            Err(FrameError::Packages(Malformed::Shown {
                package: PackageId::new(0),
                shown: "app".to_string(),
            })),
        ),
        (
            "packages not numbered breadth-first",
            format!(
                "lir\n{root}dep \"a\" 2\ndep \"b\" 1\npackage \"b\" \"\" safe\npackage \"a\" \"\" safe\n{entry}"
            ),
            Err(FrameError::Packages(Malformed::Numbering {
                key: "a".to_string(),
                package: PackageId::new(2),
                next: PackageId::new(1),
            })),
        ),
        (
            "an unreachable package",
            format!("lir\n{root}package \"a\" \"\" safe\n{entry}"),
            Err(FrameError::Packages(Malformed::Unreachable(
                PackageId::new(1),
            ))),
        ),
        (
            "a dependency cycle",
            format!("lir\n{root}dep \"a\" 1\npackage \"a\" \"\" safe\ndep \"a\" 1\n{entry}"),
            Err(FrameError::Packages(Malformed::Cycle(PackageId::new(1)))),
        ),
        (
            "modules out of order",
            format!("library\n{root}module \"B\" \"\"\nmodule \"A\" \"\"\n"),
            at(48, "a module path after the previous module's"),
        ),
        (
            "a repeated module",
            format!("library\n{root}module \"A\" \"\"\nmodule \"A\" \"\"\n"),
            at(48, "a module path after the previous module's"),
        ),
        (
            "a path that is not a module path",
            request("notfound 0 \"A..B\"\n"),
            at(66, "a module path"),
        ),
        (
            "answers out of order",
            request("notfound 0 \"B\"\nnotfound 0 \"A\"\n"),
            at(79, "an answer key after the previous answer's"),
        ),
        (
            "a repeated answer",
            request("notfound 0 \"A\"\nnotfound 0 \"A\"\n"),
            at(79, "an answer key after the previous answer's"),
        ),
        (
            "an answer outside the graph",
            request("notfound 1 \"A\"\n"),
            at(64, "a package of the graph"),
        ),
        (
            "bytes after the last record",
            request("notfound 0 \"A\"\nx"),
            at(70, "an answer record"),
        ),
        (
            "a last record without its end",
            request("notfound 0 \"A\""),
            at(69, "the end of the record"),
        ),
    ];
    for (what, body, expected) in cases {
        assert_eq!(read_request(body.as_bytes()), expected, "{what}:\n{body}");
    }
    let not_utf8 = [
        b"lir\n".as_slice(),
        root.as_bytes(),
        b"entry \"x.em\" \"\" \"\xff\"\n",
    ]
    .concat();
    assert_eq!(read_request(&not_utf8), at(40, "UTF-8"));

    let missing_cases: Vec<Case<&[u8], Vec<Key>>> = vec![
        (
            "no key",
            b"missing\n",
            Err(FrameError::At {
                offset: 8,
                expected: "a `key` record",
            }),
        ),
        (
            "an unknown word",
            b"absent\nkey 0 \"A\"\n",
            Err(FrameError::At {
                offset: 0,
                expected: "a `missing` record",
            }),
        ),
        (
            "a leading zero",
            b"missing\nkey 01 \"A\"\n",
            Err(FrameError::At {
                offset: 12,
                expected: "a number without leading zeros",
            }),
        ),
        (
            "bytes after the last record",
            b"missing\nkey 0 \"A\"\n\n",
            Err(FrameError::At {
                offset: 18,
                expected: "a `key` record",
            }),
        ),
        (
            "a path that is not a module path",
            b"missing\nkey 0 \"a\"\n",
            Err(FrameError::At {
                offset: 14,
                expected: "a module path",
            }),
        ),
    ];
    for (what, body, expected) in missing_cases {
        assert_eq!(read_missing(body), expected, "{what}");
    }
}

/// 直接の読み込みが問うたどの鍵にも`source`から答えた、最後の回の要求のバイト(見出しつき)。問うた鍵は直接の読み込みの
/// `lookups`の鍵に等しいので、回を流さずに組める(docs/spec/seam.mdの「応答」)。
pub fn final_request(
    kind: RequestKind,
    request: &Request<'_>,
    source: &dyn eml_hir::ModuleSource,
) -> Vec<u8> {
    let session = eml_cli::Session::load(request, source);
    let answers: Answers = session
        .lookups()
        .map(|(package, path, _)| {
            let key = Key {
                package,
                path: path.clone(),
            };
            (key, source.read(package, path))
        })
        .collect();
    let mut bytes = eml_cli::seam::header().into_bytes();
    bytes.extend_from_slice(write_request(kind, request, &answers).as_bytes());
    bytes
}

/// ワークスペースからの相対パス`file`のプログラムを、`eml run`と同じ探し方で読む`lir`の要求の最後の回。
pub fn final_lir_request(file: &str) -> Vec<u8> {
    let path = workspace().join(file);
    let entry = eml_cli::package::for_entry(&path, None).unwrap_or_else(|error| panic!("{error}"));
    let text = fs::read_to_string(&path).unwrap();
    final_request(RequestKind::Lir, &entry.request(&text), &entry.source())
}

/// 見出しを前に付けた本文。
fn framed(body: &str) -> Vec<u8> {
    [eml_cli::seam::header().as_bytes(), body.as_bytes()].concat()
}

/// `answer`が返す出力のバイト。`answer`は`Over`を作らない。
fn bytes(captured: eml_cli::seam::Captured) -> Vec<u8> {
    match captured {
        eml_cli::seam::Captured::Bytes(bytes) => bytes,
        eml_cli::seam::Captured::Over => panic!("`answer` returned `Over`"),
    }
}

/// 手で書いた要求と、`eml lir`の応答(docs/spec/seam.mdの「応答」)。ファイルは見出しのない本文を持ち、テストが
/// 見出しを前に付ける。要約値が変わるたびにファイルを取り直さないためである。
mod golden {
    use std::fs;

    use eml_cli::seam::{Ended, answer, header};

    use super::{bytes, framed};
    use crate::common::workspace;

    /// `golden/{name}.request`への応答が、`.stdout`(見出しの後)、`.stderr`、終了コード`code`に等しい。
    fn golden(name: &str, code: i32) {
        let dir = workspace().join("crates/eml_cli/tests/seam/golden");
        let read = |extension: &str| {
            fs::read_to_string(dir.join(format!("{name}.{extension}")))
                .unwrap_or_else(|error| panic!("{name}.{extension}: {error}"))
        };
        let reply = answer(&framed(&read("request")));
        let stdout = String::from_utf8(bytes(reply.stdout)).unwrap();
        let body = stdout
            .strip_prefix(&header())
            .unwrap_or_else(|| panic!("{name}: the reply has no header:\n{stdout}"));
        let stderr = String::from_utf8(bytes(reply.stderr)).unwrap();
        assert!(
            body == read("stdout"),
            "{name}: the standard output differs:\n{body}"
        );
        assert!(
            stderr == read("stderr"),
            "{name}: the standard error differs:\n{stderr}"
        );
        assert_eq!(reply.ended, Ended::Code(code), "{name}");
    }

    #[test]
    fn one_file() {
        golden("one_file", 0);
    }

    /// 1回目は足りない鍵だけを返し、答えを足した2回目がLIRを返す。
    #[test]
    fn two_rounds() {
        golden("two_rounds.1", 0);
        golden("two_rounds.2", 0);
    }

    #[test]
    fn case() {
        golden("case", 1);
    }

    #[test]
    fn unreadable() {
        golden("unreadable", 1);
    }

    /// `check`の要求は、誤りがあってもなくてもLIRを書かない。
    #[test]
    fn notfound() {
        golden("notfound", 1);
    }

    #[test]
    fn library() {
        golden("library", 0);
    }
}

/// 問われない鍵の答えを足しても、応答のバイトは変わらない。足りない鍵の回でも、最後の回でも同じである。
#[test]
fn an_unused_answer_changes_no_byte() {
    let dir = workspace().join("crates/eml_cli/tests/seam/golden");
    let unused = "found 0 \"Zzz\" \"z : Int\\nz = 1\"\n";
    for name in ["two_rounds.1", "two_rounds.2"] {
        let body = fs::read_to_string(dir.join(format!("{name}.request"))).unwrap();
        let more = format!("{body}{unused}");
        assert!(read_request(more.as_bytes()).is_ok(), "{name}");
        let plain = eml_cli::seam::answer(&framed(&body));
        let added = eml_cli::seam::answer(&framed(&more));
        assert_eq!(plain, added, "{name}");
    }
}

/// 断った要求には、標準出力を空にし、標準エラーに`error: {FrameError}`の1行を書き、2で終える。
#[test]
fn a_refused_request_prints_one_line() {
    use eml_cli::seam::{DIGEST, Ended, answer};

    let other = if DIGEST == "0123456789abcdef" {
        "fedcba9876543210"
    } else {
        "0123456789abcdef"
    };
    let bad_graph = "check\npackage \"\" \"a/\" unsafe\nentry \"a/x.em\" \"\" \"main = 1\"\n";
    // 制御文字を持つキーも、文に生のまま出ずに1行で断る
    let control = "check\npackage \"\" \"a/\" safe\ndep \"a\\nb\\r\" 1\npackage \"b\" \"\" safe\nentry \"a/x.em\" \"\" \"main = 1\"\n";
    assert!(matches!(
        read_request(bad_graph.as_bytes()),
        Err(FrameError::Packages(_))
    ));
    let cases: [(Vec<u8>, String); 5] = [
        (Vec::new(), FrameError::Header.to_string()),
        (
            format!("eml-lir {other}\nlir\n").into_bytes(),
            format!("the request's seam digest is {other}; this front end has {DIGEST}"),
        ),
        (
            framed("lir\n"),
            FrameError::At {
                offset: 4,
                expected: "a `package` record",
            }
            .to_string(),
        ),
        (
            framed(bad_graph),
            read_request(bad_graph.as_bytes()).unwrap_err().to_string(),
        ),
        (
            framed(control),
            read_request(control.as_bytes()).unwrap_err().to_string(),
        ),
    ];
    for (request, error) in cases {
        let reply = answer(&request);
        assert_eq!(reply.ended, Ended::Code(2), "{error}");
        assert!(bytes(reply.stdout).is_empty(), "{error}");
        let stderr = String::from_utf8(bytes(reply.stderr)).unwrap();
        assert_eq!(stderr, format!("error: {error}\n"));
        assert!(
            !stderr.trim_end_matches('\n').contains(char::is_control),
            "{stderr:?}"
        );
    }
}

/// 各鍵に答えた回数を数えるソース。
struct Counting<'a> {
    inner: &'a dyn eml_hir::ModuleSource,
    reads: std::cell::RefCell<Vec<Key>>,
}

impl eml_hir::ModuleSource for Counting<'_> {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        self.reads.borrow_mut().push(Key {
            package,
            path: path.clone(),
        });
        self.inner.read(package, path)
    }
}

/// importの連なりが3段のプログラム。`main`が`X.A`を、`X.A`が`Y.B`を、`Y.B`が`X.C`をimportするので、4回の回が要る。
const CHAIN: &str = "tests/ui/run/modules/directories_without_cycle/main.em";

/// `exchange`は各鍵をソースから1度だけ読み、読んだ鍵は直接の読み込みが問うた鍵に等しい(docs/spec/seam.mdの「回」)。
#[test]
fn exchange_reads_each_key_once() {
    use eml_cli::seam::{answer, exchange};

    let path = workspace().join(CHAIN);
    let entry = eml_cli::package::for_entry(&path, None).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let request = entry.request(&text);
    let source = entry.source();
    let counting = Counting {
        inner: &source,
        reads: Default::default(),
    };
    let mut rounds = 0;
    let exchanged = exchange(RequestKind::Lir, &request, &counting, |bytes| {
        rounds += 1;
        Ok(answer(bytes))
    })
    .unwrap();
    assert_eq!(rounds, 4);
    let mut reads = counting.reads.into_inner();
    let count = reads.len();
    reads.sort();
    reads.dedup();
    assert_eq!(reads.len(), count, "a key was read twice");
    assert_eq!(exchanged.read, reads);
    let direct = eml_cli::Session::load(&request, &source);
    let mut asked: Vec<Key> = direct
        .lookups()
        .map(|(package, path, _)| Key {
            package,
            path: path.clone(),
        })
        .collect();
    asked.sort();
    assert_eq!(exchanged.read, asked);
}

/// 次の回の要求は、前の要求に、前の応答が問うた鍵の答えだけを足したものである。前の要求のどの記録も、同じバイトの
/// まま同じ順に残る(docs/spec/seam.mdの「回」)。
#[test]
fn each_round_extends_the_last_request() {
    use eml_cli::seam::{answer, exchange, split_header};

    let path = workspace().join(CHAIN);
    let entry = eml_cli::package::for_entry(&path, None).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let mut rounds: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    exchange(
        RequestKind::Lir,
        &entry.request(&text),
        &entry.source(),
        |bytes| {
            let reply = answer(bytes);
            rounds.push((bytes.to_vec(), crate::seam::bytes(reply.stdout.clone())));
            Ok(reply)
        },
    )
    .unwrap();
    assert_eq!(rounds.len(), 4);
    for pair in rounds.windows(2) {
        let [(last, reply), (next, _)] = pair else {
            unreachable!()
        };
        let last_frame = read_request(split_header(last).unwrap()).unwrap();
        let next_frame = read_request(split_header(next).unwrap()).unwrap();
        assert_eq!(last_frame.kind, next_frame.kind);
        assert_eq!(last_frame.packages, next_frame.packages);
        assert_eq!(last_frame.target, next_frame.target);
        let asked = read_missing(split_header(reply).unwrap()).unwrap();
        let mut added: Vec<Key> = next_frame
            .answers
            .keys()
            .filter(|key| !last_frame.answers.contains_key(key))
            .cloned()
            .collect();
        let mut asked_sorted = asked.clone();
        asked_sorted.sort();
        added.sort();
        assert_eq!(added, asked_sorted);
        for (key, answer) in &last_frame.answers {
            assert_eq!(next_frame.answers.get(key), Some(answer));
        }
        // 前の要求の行は、次の要求の中に同じ順で残る
        let next_text = String::from_utf8(next.clone()).unwrap();
        let mut lines = next_text.lines();
        for line in String::from_utf8(last.clone()).unwrap().lines() {
            assert!(lines.any(|other| other == line), "{line} is not kept");
        }
    }
}

/// 閉包のフロントエンドで、`exchange`が応答を断る誤りを1つずつ確かめる(docs/spec/seam.mdの「回」)。
mod exchange_refuses {
    use std::cell::Cell;

    use eml_cli::package::Key;
    use eml_cli::seam::{
        Captured, DIGEST, Ended, Exchanged, Kind, MAX_KEYS, Reply, SeamError, exchange, header,
    };
    use eml_hir::{ModulePath, ModuleSource, PackageId, ReadError, Request};

    /// どの鍵にも空のモジュールを答えるソース。
    struct Empty;

    impl ModuleSource for Empty {
        fn read(&self, _: PackageId, _: &ModulePath) -> Result<String, ReadError> {
            Ok(String::new())
        }
    }

    fn reply(stdout: impl Into<Vec<u8>>, stderr: impl Into<Vec<u8>>, ended: Ended) -> Reply {
        Reply {
            stdout: Captured::Bytes(stdout.into()),
            stderr: Captured::Bytes(stderr.into()),
            ended,
        }
    }

    /// 見出しの後に`body`を書いた標準出力。
    fn out(body: &str) -> Vec<u8> {
        format!("{}{body}", header()).into_bytes()
    }

    /// `kind`の要求に、回ごとに`replies`の次の応答を返すフロントエンドで`exchange`を流す。
    fn run(kind: Kind, replies: Vec<Reply>) -> Result<Exchanged, SeamError> {
        let request = Request::file("x.em", "main = 1");
        let mut replies = replies.into_iter();
        exchange(kind, &request, &Empty, |_| {
            Ok(replies.next().expect("no more rounds"))
        })
    }

    /// 断る誤りと、その文。
    fn refused(kind: Kind, replies: Vec<Reply>, text: &str) -> SeamError {
        let error = run(kind, replies).unwrap_err();
        assert_eq!(error.to_string(), text);
        error
    }

    #[test]
    fn interrupted() {
        let error = refused(
            Kind::Lir,
            vec![reply("", "", Ended::Interrupted)],
            "interrupted",
        );
        assert_eq!(error, SeamError::Interrupted { terminated: false });
        let error = refused(
            Kind::Lir,
            vec![reply("", "", Ended::Terminated)],
            "terminated",
        );
        assert_eq!(error, SeamError::Interrupted { terminated: true });
    }

    /// 0と1でないコードとほかのシグナルは`Failed`で、フロントエンドの標準エラーを持つ。確かめの1は出力の形より先にある。
    #[test]
    fn failed() {
        let error = refused(
            Kind::Check,
            vec![reply("junk", "boom\n", Ended::Code(3))],
            "failed (exit code 3)",
        );
        assert_eq!(
            error,
            SeamError::Failed {
                code: Some(3),
                stderr: b"boom\n".to_vec()
            }
        );
        let error = refused(
            Kind::Check,
            vec![reply("", "", Ended::Killed)],
            "failed (killed)",
        );
        assert_eq!(
            error,
            SeamError::Failed {
                code: None,
                stderr: Vec::new()
            }
        );
    }

    /// どちらかの出力が上限を超える。`Failed`の標準エラーも、写す前に上限で断る。終わり方を先に確かめるので、
    /// 割り込みと`Failed`の標準出力は上限で断らない。
    #[test]
    fn output_too_large() {
        let text = "an output exceeds 1073741824 bytes";
        let over = |stdout: Captured, stderr: Captured, ended| Reply {
            stdout,
            stderr,
            ended,
        };
        let empty = || Captured::Bytes(Vec::new());
        let header = || Captured::Bytes(out(""));
        let error = refused(
            Kind::Lir,
            vec![over(Captured::Over, empty(), Ended::Code(0))],
            text,
        );
        assert_eq!(error, SeamError::OutputTooLarge);
        refused(
            Kind::Lir,
            vec![over(header(), Captured::Over, Ended::Code(1))],
            text,
        );
        refused(
            Kind::Lir,
            vec![over(empty(), Captured::Over, Ended::Code(3))],
            text,
        );
        refused(
            Kind::Lir,
            vec![over(Captured::Over, empty(), Ended::Killed)],
            "failed (killed)",
        );
        refused(
            Kind::Lir,
            vec![over(Captured::Over, Captured::Over, Ended::Interrupted)],
            "interrupted",
        );
    }

    #[test]
    fn digest() {
        let other = if DIGEST == "0123456789abcdef" {
            "fedcba9876543210"
        } else {
            "0123456789abcdef"
        };
        let error = refused(
            Kind::Check,
            vec![reply(format!("eml-lir {other}\n"), "", Ended::Code(0))],
            &format!("its seam digest is {other}; this eml has {DIGEST}"),
        );
        assert_eq!(
            error,
            SeamError::Digest {
                found: other.to_string()
            }
        );
    }

    /// 見出しのない標準出力、文法を外れる足りない鍵の応答、UTF-8でないLIR。位置は標準出力の頭から数える。
    #[test]
    fn malformed() {
        let head = header().len();
        refused(
            Kind::Check,
            vec![reply("", "", Ended::Code(0))],
            "malformed response: byte 0: expected an `eml-lir <digest>` line",
        );
        refused(
            Kind::Lir,
            vec![reply(out("missing\nkey 0 A\n"), "", Ended::Code(0))],
            &format!(
                "malformed response: byte {}: expected a quoted string",
                head + 14
            ),
        );
        refused(
            Kind::Lir,
            vec![reply(
                [out("entry f"), vec![0xff]].concat(),
                "",
                Ended::Code(0),
            )],
            &format!("malformed response: byte {}: expected UTF-8", head + 7),
        );
    }

    #[test]
    fn unknown_package() {
        let error = refused(
            Kind::Lir,
            vec![reply(out("missing\nkey 1 \"A\"\n"), "", Ended::Code(0))],
            "asked for package 1, which is not in the graph",
        );
        assert_eq!(error, SeamError::UnknownPackage(1));
    }

    /// 同じ応答の中の繰り返しと、前の回で答えた鍵。
    #[test]
    fn asked_twice() {
        let text = "asked for \"A.B\" of package 0 twice";
        let twice = reply(
            out("missing\nkey 0 \"A.B\"\nkey 0 \"A.B\"\n"),
            "",
            Ended::Code(0),
        );
        let error = refused(Kind::Lir, vec![twice], text);
        assert_eq!(
            error,
            SeamError::AskedTwice(Key {
                package: PackageId::new(0),
                path: ModulePath(vec!["A".to_string(), "B".to_string()]),
            })
        );
        let again = || reply(out("missing\nkey 0 \"A.B\"\n"), "", Ended::Code(0));
        refused(Kind::Lir, vec![again(), again()], text);
    }

    /// 答えた鍵が`MAX_KEYS`を超える応答は、ソースを1度も読まずに断る。
    #[test]
    fn too_many_keys() {
        let mut body = String::from("missing\n");
        for n in 0..=MAX_KEYS {
            body.push_str(&format!("key 0 \"M{n}\"\n"));
        }
        let error = refused(
            Kind::Lir,
            vec![reply(out(&body), "", Ended::Code(0))],
            "asked for more than 65536 modules",
        );
        assert_eq!(error, SeamError::TooManyKeys);
    }

    /// 足りない鍵の応答は、標準エラーが空で0で終わる。
    #[test]
    fn missing_with_diagnostics() {
        let text = "a missing-keys response has diagnostics";
        let missing = out("missing\nkey 0 \"A\"\n");
        let error = refused(
            Kind::Lir,
            vec![reply(missing.clone(), "warning\n", Ended::Code(0))],
            text,
        );
        assert_eq!(error, SeamError::MissingWithDiagnostics);
        refused(Kind::Lir, vec![reply(missing, "", Ended::Code(1))], text);
    }

    #[test]
    fn lir_for_kind() {
        let error = refused(
            Kind::Check,
            vec![reply(out("entry f\n"), "", Ended::Code(0))],
            "a check request got LIR",
        );
        assert_eq!(error, SeamError::LirForKind(Kind::Check));
    }

    #[test]
    fn lir_with_errors() {
        let error = refused(
            Kind::Lir,
            vec![reply(out("entry f\n"), "error\n", Ended::Code(1))],
            "an answer with errors has LIR",
        );
        assert_eq!(error, SeamError::LirWithErrors);
    }

    #[test]
    fn no_lir() {
        let error = refused(
            Kind::Lir,
            vec![reply(out(""), "", Ended::Code(0))],
            "an answer without errors to a lir request has no LIR",
        );
        assert_eq!(error, SeamError::NoLir);
    }

    #[test]
    fn diagnostics_not_utf8() {
        let error = refused(
            Kind::Lir,
            vec![reply(out(""), vec![0xff], Ended::Code(1))],
            "the diagnostics are not UTF-8",
        );
        assert_eq!(error, SeamError::DiagnosticsNotUtf8);
    }

    /// フロントエンドの閉包の誤りは、そのまま返る。誤りの後に回を繰り返さない。
    #[test]
    fn the_front_ends_error_is_returned() {
        let request = Request::file("x.em", "main = 1");
        let calls = Cell::new(0);
        let error = exchange(Kind::Check, &request, &Empty, |_| {
            calls.set(calls.get() + 1);
            Err(SeamError::OutputTooLarge)
        })
        .unwrap_err();
        assert_eq!(error, SeamError::OutputTooLarge);
        assert_eq!(calls.get(), 1);
    }

    /// 受け入れる最後の応答の3つの形。`check`の誤りのない空の本文、誤りのある空の本文、`lir`の本文。
    #[test]
    fn last_answers_are_accepted() {
        let accepted = run(Kind::Check, vec![reply(out(""), "", Ended::Code(0))]).unwrap();
        assert_eq!(
            accepted,
            Exchanged {
                errors: false,
                diagnostics: String::new(),
                lir: None,
                read: Vec::new()
            }
        );
        let accepted = run(Kind::Lir, vec![reply(out(""), "error\n", Ended::Code(1))]).unwrap();
        assert!(accepted.errors);
        assert_eq!(accepted.diagnostics, "error\n");
        let missing = reply(out("missing\nkey 0 \"A\"\n"), "", Ended::Code(0));
        let accepted = run(
            Kind::Lir,
            vec![missing, reply(out("entry f\n"), "", Ended::Code(0))],
        )
        .unwrap();
        assert_eq!(accepted.lir.as_deref(), Some("entry f\n"));
        assert_eq!(accepted.read.len(), 1);
    }
}
