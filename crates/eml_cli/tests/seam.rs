//! 継ぎ目のテスト (docs/implementation/testing.mdの「継ぎ目のテスト」)。LIRのテキストがどんなバイト列でも、
//! `eml_lir::text::read`と`Trusted::new`はpanicせず、verifierを通ったプログラムは下ろしでもpanicしない
//! (docs/spec/lir.mdの「verifier」)。
//! コンパイルしたプログラムのテキストを決まった演算子で変え、`read`、`Trusted::new`、`eml_aot::object`の順に流す。

use std::fs;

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
        .unwrap_or_else(|| panic!("{file}: the program has errors"));
    eml_lir::text::write(&program)
}

/// 変えたテキスト1つ。`what`は演算子と地点で、失敗の文に書く。
pub struct Mutation {
    pub what: String,
    pub text: String,
}

/// `text`を読み、受け入れたら`Trusted::new`に渡し、それも受け入れたらobjectを書く。どの段の誤りも捨てる。panicだけが
/// 失敗である。
pub fn lower(text: &str) {
    let Ok(program) = eml_lir::text::read(text) else {
        return;
    };
    // SAFETY: 変えたプログラムはP1を満たすとは限らない。ここのプログラムはobjectに書くだけで、動かさない。`eml_aot`と
    // `eml_native`は`unsafe`を持たないので、未定義の動作に届かない (docs/spec/lir.mdの「エンジンの約束」)
    let Ok(trusted) = (unsafe { eml_lir::Trusted::new(program) }) else {
        return;
    };
    let _ = eml_aot::object(&trusted);
}

/// `text`の変異を、各演算子の`k`個の地点で1つずつ`lower`に流す。panicは位置つきでテストを落とす。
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
    out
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

/// 3つのプログラムの変異でpanicしない。1つのプログラムがおよそ40の変異を流す (docs/implementation/testing.mdの
/// 「継ぎ目のテスト」)。
#[test]
fn no_text_panics() {
    for program in PROGRAMS {
        mutate_and_lower(&compiled_text(program), 4);
    }
}

/// 継ぎ目のサンプルのディレクトリ (docs/spec/seam.mdの「要約値」)。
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
        if name.ends_with(".lir") {
            let program = eml_lir::text::read(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
            let written = eml_lir::text::write(&program);
            assert!(
                written == text,
                "{name}: not canonical; the writer prints:\n{written}"
            );
        } else {
            panic!("{name}: unknown kind of sample");
        }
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
