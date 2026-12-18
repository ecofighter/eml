//! 期待値の表の形と入力。`std` だけを使う。表は `eml_heap` の検査モードの結果から作る
//! (docs/implementation/testing.md の「期待値の表」)。

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arg {
    Int(i64),
    /// 浮動小数のビット列。表には Rust の `{:?}` で書き、読み戻すと同じビット列になる値だけを使う
    Float(u64),
    Bool(bool),
    /// 定数の文字列
    Const(String),
    /// 一意な文字列
    Unique(String),
    /// `dup` して渡す共有した文字列。残った参照は結果を読んだ後で手放す
    Shared(String),
    /// 一意なバイト列
    Bytes(Vec<u8>),
    /// `dup` して渡す共有したバイト列。残った参照は結果を読んだ後で手放す
    SharedBytes(Vec<u8>),
    /// `file_root` からの相対パス
    Rel(String),
    /// 同じ名前を `file_root` につないだ絶対パス
    Abs(String),
    /// 整数を要素に持つ配列。`lin` は `MutArray` の `lin` ビットで、`shared` なら `dup` して渡し、残った参照は結果を
    /// 読んだ後で手放す
    Array {
        elements: Vec<i64>,
        lin: bool,
        shared: bool,
    },
    /// 生の要素の配列。要素は 64 ビットの語で、`float` なら浮動小数のビット列、そうでなければ整数である。`lin` と
    /// `shared` は `Array` と同じ
    Unboxed {
        elements: Vec<u64>,
        float: bool,
        lin: bool,
        shared: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// `()` を返す extern の結果
    Unit,
    Int(i64),
    /// 浮動小数の結果 (`float_outcome`)。Rust の `{:?}` で書く。正の quiet NaN (`f64::NAN`) でない NaN は、`{:?}` が
    /// `NaN` と書いて区別しないので、ビット列を添えて書く。表の NaN はどれも `NaN` なので、そろえ忘れると表と合わない
    Float(String),
    Bool(bool),
    Order(&'static str),
    Str(String),
    /// バイト列の結果
    Bytes(Vec<u8>),
    /// `println` が書いた出力
    Out(String),
    /// 位置を除いた誤りの文言
    Err(String),
    /// 整数を要素に持つ配列と、その `lin` ビット
    Array {
        elements: Vec<i64>,
        lin: bool,
    },
    /// 生の要素の配列と、その `lin` ビット。`float` なら要素を浮動小数として書く
    Unboxed {
        elements: Vec<u64>,
        float: bool,
        lin: bool,
    },
    /// `HASHED_OVER` バイトより長い文字列の結果 (`Str` か `Out`) のバイト数と FNV-1a の値。1 MiB の中身をそのまま
    /// 書くと、表が読めない大きさになる
    Hashed {
        len: usize,
        hash: u64,
    },
}

/// これより長い文字列の結果は、長さと FNV-1a の値で比べる
pub const HASHED_OVER: usize = 4096;

/// 長い文字列の結果を `Hashed` にする。表と比べる前に、両方の側が結果をこれに通す
pub fn digest(outcome: Outcome) -> Outcome {
    match outcome {
        Outcome::Str(s) | Outcome::Out(s) if s.len() > HASHED_OVER => Outcome::Hashed {
            len: s.len(),
            hash: fnv1a(s.as_bytes()),
        },
        other => other,
    }
}

/// 64 ビットの FNV-1a
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    pub name: String,
    pub args: Vec<Arg>,
    pub outcome: Outcome,
}

pub const TABLE: &str = include_str!("expected.txt");

/// 整数の端の値。0、±1、±2、`MIN`、`MIN+1`、`MAX`、`MAX-1`、±2³¹、±2⁶²
pub const EDGES: [i64; 13] = [
    0,
    1,
    -1,
    2,
    -2,
    i64::MIN,
    i64::MIN + 1,
    i64::MAX,
    i64::MAX - 1,
    1 << 31,
    -(1 << 31),
    1 << 62,
    -(1 << 62),
];

/// 文字列の端の値。複数バイトの文字、制御文字、エスケープする文字、C1 の制御文字、互いに前置きになる組を含む
pub const STRINGS: [&str; 17] = [
    "",
    "a",
    "ab",
    "b",
    "é",
    "日本",
    "😀",
    "a\u{0}",
    "\u{7f}",
    "\u{80}",
    "\u{85}",
    "\u{9f}",
    "\u{2028}",
    "\"q\"",
    "back\\slash",
    "tab\tnl\n",
    "\u{1}\u{1f}",
];

/// 整数を2つ取る行
pub const INT_BINARY: [&str; 12] = [
    "core.Prelude.Num Int.+",
    "core.Prelude.Num Int.-",
    "core.Prelude.Num Int.*",
    "core.Prelude.Div Int./",
    "core.Prelude.Div Int.%",
    "core.Prelude.Eq Int.==",
    "core.Prelude.Eq Int.!=",
    "core.Prelude.Ord Int.compare",
    "core.Prelude.Ord Int.<",
    "core.Prelude.Ord Int.<=",
    "core.Prelude.Ord Int.>",
    "core.Prelude.Ord Int.>=",
];

/// 文字の端の値。Unicode のスカラー値の両端、サロゲートの前後、ASCII と BMP と補助面の境
pub const CHAR_EDGES: [i64; 12] = [
    0x0, 0x41, 0x61, 0x7f, 0x80, 0xe9, 0xd7ff, 0xe000, 0xffff, 0x1_0000, 0x1_f600, 0x10_ffff,
];

/// `Show Char` の引数。エスケープする文字、その隣、UTF-8 の長さの境目
pub const CHAR_SHOW: [i64; 22] = [
    0x0, 0x1, 0x9, 0xa, 0xd, 0x1f, 0x20, 0x22, 0x27, 0x5c, 0x7b, 0x7e, 0x7f, 0x80, 0xe9, 0x7ff,
    0x800, 0xd7ff, 0xe000, 0xffff, 0x1_0000, 0x10_ffff,
];

/// `Char.of_int` の引数。スカラー値の両端、サロゲートの前後、範囲の外
pub const CHAR_OF_INT: [i64; 10] = [
    -1,
    0,
    0xd7ff,
    0xd800,
    0xdfff,
    0xe000,
    0x10_ffff,
    0x11_0000,
    i64::MIN,
    i64::MAX,
];

/// `Byte.of_int` と `Byte.wrap` の引数。範囲の両端、その外、`Int` の両端
pub const BYTE_CONVERT: [i64; 11] = [-1, 0, 1, 127, 128, 255, 256, 300, -256, i64::MIN, i64::MAX];

/// 文字を2つ取る行
pub const CHAR_BINARY: [&str; 7] = [
    "core.Prelude.Eq Char.==",
    "core.Prelude.Eq Char.!=",
    "core.Prelude.Ord Char.compare",
    "core.Prelude.Ord Char.<",
    "core.Prelude.Ord Char.<=",
    "core.Prelude.Ord Char.>",
    "core.Prelude.Ord Char.>=",
];

/// バイトの端の値。0..=255 の両端、ASCII と非 ASCII の境、符号付き 8 ビットの境
pub const BYTE_EDGES: [i64; 11] = [0, 1, 10, 34, 65, 97, 127, 128, 200, 254, 255];

/// バイトの算術の行。`Div` の 2 つは `Int` の行と同じ関数に振り分ける
pub const BYTE_ARITH: [&str; 5] = [
    "core.Prelude.Num Byte.+",
    "core.Prelude.Num Byte.-",
    "core.Prelude.Num Byte.*",
    "core.Prelude.Div Byte./",
    "core.Prelude.Div Byte.%",
];

/// バイトを2つ取る行
pub const BYTE_BINARY: [&str; 7] = [
    "core.Prelude.Eq Byte.==",
    "core.Prelude.Eq Byte.!=",
    "core.Prelude.Ord Byte.compare",
    "core.Prelude.Ord Byte.<",
    "core.Prelude.Ord Byte.<=",
    "core.Prelude.Ord Byte.>",
    "core.Prelude.Ord Byte.>=",
];

/// シフトの量。語の幅 8 と 64 の前後、符号の反転が起こる `i64::MIN`
pub const SHIFT_AMOUNTS: [i64; 17] = [
    i64::MIN,
    -65,
    -64,
    -63,
    -9,
    -8,
    -7,
    -1,
    0,
    1,
    7,
    8,
    9,
    63,
    64,
    65,
    i64::MAX,
];

/// `Int` のビット演算の被演算子
pub const BITS_INT: [i64; 8] = [i64::MIN, -5, -1, 0, 1, 0x81, 255, i64::MAX];

/// `Byte` のビット演算の被演算子。0..=255 に収まる値だけを取る
pub const BITS_BYTE: [i64; 4] = [0, 1, 0x81, 255];

/// ビット演算の行。2 つ目の組は被演算子を 2 つ取り、シフトは量を取る
pub const BITS_BINARY: [&str; 6] = [
    "core.Prelude.Bits Int.&&&",
    "core.Prelude.Bits Int.|||",
    "core.Prelude.Bits Int.^^^",
    "core.Prelude.Bits Byte.&&&",
    "core.Prelude.Bits Byte.|||",
    "core.Prelude.Bits Byte.^^^",
];

/// 浮動小数の端の値。±0、±1、小数、`MAX`、`MIN`、最小の正規化数と非正規化数、±無限大、NaN
pub const FLOAT_EDGES: [f64; 14] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    0.1,
    1.5,
    -7.5,
    f64::MAX,
    f64::MIN,
    f64::MIN_POSITIVE,
    5e-324,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
];

/// `Int` への変換の端の値。ちょうど中間の値と、`Int` の範囲の両端の内と外
pub const FLOAT_TO_INT: [f64; 12] = [
    2.5,
    3.5,
    -0.5,
    0.5,
    -2.7,
    2.1,
    // 2^63 より小さい最大の値、2^63、-2^63、-2^63 より大きい側の外の値
    9223372036854774784.0,
    9223372036854775808.0,
    -9223372036854775808.0,
    -9223372036854777856.0,
    1e19,
    -1e19,
];

/// `sin`、`cos`、`exp`、`log` の入力。C の規格 (Annex F) が結果を決めている値に限る。ほかの値の結果は超越数で、
/// libm によって最後の桁が変わりうるためである。`log` は `1.0` (結果は `0.0`) も使う
pub const MATH_EDGES: [f64; 5] = [0.0, -0.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN];

/// `pow` の底と指数。どの組も結果がちょうど表せる (`pow 2.0 10.0` は `1024.0`) か、Annex F が決めている
pub const POW_BASES: [f64; 8] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    2.0,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
];

pub const POW_EXPONENTS: [f64; 9] = [
    0.0,
    -0.0,
    1.0,
    2.0,
    10.0,
    -1.0,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
];

/// 正しく丸めた最短の桁が往復できない 2 の冪の指数。Python の `repr` は、ここで `{:.*e}` と違う桁を選ぶ
pub const POW2_EXPONENTS: [i32; 46] = [
    -1017, -1007, -957, -921, -808, -791, -788, -778, -705, -695, -662, -652, -549, -509, -496,
    -489, -383, -366, -296, -140, -97, -77, -44, -24, 89, 122, 132, 172, 182, 275, 305, 345, 378,
    398, 405, 481, 534, 544, 554, 574, 594, 710, 803, 863, 896, 976,
];

/// `Float.parse` の入力。空白、符号、`inf` と `nan` の綴り、`_`、読めない形を含む
pub const FLOAT_TEXTS: [&str; 23] = [
    "1.5",
    " 1.5 ",
    "-inf",
    "+Infinity",
    "nan",
    "NaN",
    "-nan",
    "1e5",
    "1E-5",
    ".5",
    "5.",
    "1_0",
    "abc",
    "",
    " ",
    "0x10",
    "1e400",
    "-0.0",
    "\u{2003}2\u{a0}",
    "1.7976931348623157e+308",
    "5e-324",
    "1e",
    "--1",
];

/// 浮動小数を2つ取る行
pub const FLOAT_BINARY: [&str; 12] = [
    "core.Prelude.Num Float.+",
    "core.Prelude.Num Float.-",
    "core.Prelude.Num Float.*",
    "core.Prelude.Div Float./",
    "core.Prelude.Div Float.%",
    "core.Prelude.Eq Float.==",
    "core.Prelude.Eq Float.!=",
    "core.Prelude.Ord Float.compare",
    "core.Prelude.Ord Float.<",
    "core.Prelude.Ord Float.<=",
    "core.Prelude.Ord Float.>",
    "core.Prelude.Ord Float.>=",
];

/// 文字列を2つ取る行
pub const STRING_BINARY: [&str; 4] = [
    "core.Prelude.Eq String.==",
    "core.Prelude.Eq String.!=",
    "core.Prelude.Ord String.compare",
    "core.Prelude.++",
];

/// バイト列の端の値。空、1バイト、互いに前置きになる組、UTF-8 でない並び、複数バイトの文字、繰り返し
pub const BYTES: [&[u8]; 9] = [
    &[],
    &[0],
    &[97],
    &[97, 98],
    &[98],
    &[255, 0, 128],
    &[230, 151, 165, 230, 156, 172],
    &[97, 98, 97, 98],
    &[0, 0],
];

const SEED: u64 = 0x9E37_79B9_7F4A_7C15;
const RANDOM_INTS: usize = 50;
const RANDOM_STRINGS: usize = 30;

/// 種を固定した xorshift64。表を作り直しても同じ入力が並ぶ
pub(super) struct Rng(u64);

impl Rng {
    pub(super) fn new() -> Rng {
        Rng(SEED)
    }
    pub(super) fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    /// 一様な 64 ビットではほとんどの和と積が桁あふれするので、ずらす幅も乱数にして小さい値も混ぜる
    fn int(&mut self) -> i64 {
        let x = self.next() as i64;
        x >> (self.next() % 64)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn random_ints(n: usize) -> Vec<i64> {
    let mut rng = Rng::new();
    (0..n).map(|_| rng.int()).collect()
}

/// ビット列が一様な浮動小数。NaN は表に書くと中身が変わるので除く
fn random_floats(n: usize) -> Vec<f64> {
    let mut rng = Rng::new();
    let mut floats = Vec::new();
    while floats.len() < n {
        let x = f64::from_bits(rng.next());
        if !x.is_nan() {
            floats.push(x);
        }
    }
    floats
}

fn random_strings() -> Vec<String> {
    let mut rng = Rng::new();
    (0..RANDOM_STRINGS)
        .map(|_| {
            let parts = 1 + rng.below(8);
            (0..parts)
                .map(|_| STRINGS[rng.below(STRINGS.len())])
                .collect()
        })
        .collect()
}

/// 表を読む。形の誤りは、どの行かを添えて panic する
pub fn cases() -> Vec<Case> {
    TABLE
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'))
        .map(|(i, l)| parse_line(l).unwrap_or_else(|e| panic!("expected.txt:{}: {e}", i + 1)))
        .collect()
}

fn parse_line(text: &str) -> Result<Case, String> {
    let fields: Vec<&str> = text.split('\t').collect();
    let (outcome, rest) = fields.split_last().ok_or("an empty line")?;
    let (name, args) = rest.split_first().ok_or("no extern name")?;
    let outcome = outcome
        .strip_prefix("=> ")
        .ok_or("the last field does not start with `=> `")?;
    Ok(Case {
        name: name.to_string(),
        args: args
            .iter()
            .map(|a| parse_arg(a))
            .collect::<Result<_, _>>()?,
        outcome: parse_outcome(outcome)?,
    })
}

fn parse_arg(text: &str) -> Result<Arg, String> {
    let (kind, value) = text
        .split_once(':')
        .ok_or_else(|| format!("an argument without a kind: {text}"))?;
    Ok(match kind {
        "i" => Arg::Int(parse_int(value)?),
        "x" => Arg::Float(parse_float(value)?.to_bits()),
        "b" => Arg::Bool(parse_bool(value)?),
        "s" => Arg::Const(quoted(value)?),
        "u" => Arg::Unique(quoted(value)?),
        "d" => Arg::Shared(quoted(value)?),
        "y" => Arg::Bytes(parse_bytes(value)?),
        "Y" => Arg::SharedBytes(parse_bytes(value)?),
        "f" => Arg::Rel(quoted(value)?),
        "a" => Arg::Abs(quoted(value)?),
        "A" | "D" | "M" => Arg::Array {
            elements: parse_ints(value)?,
            lin: kind == "M",
            shared: kind == "D",
        },
        "U" | "UD" | "UM" | "UF" | "UFD" | "UFM" => {
            let float = kind.starts_with("UF");
            Arg::Unboxed {
                elements: parse_words(value, float)?,
                float,
                lin: kind.ends_with('M'),
                shared: kind.ends_with('D'),
            }
        }
        _ => return Err(format!("an unknown argument kind: {text}")),
    })
}

fn parse_outcome(text: &str) -> Result<Outcome, String> {
    let (kind, value) = text
        .split_once(':')
        .ok_or_else(|| format!("a result without a kind: {text}"))?;
    Ok(match kind {
        "unit" if value == "()" => Outcome::Unit,
        "i" => Outcome::Int(parse_int(value)?),
        "x" => Outcome::Float(float_outcome(parse_float(value)?)),
        "b" => Outcome::Bool(parse_bool(value)?),
        "o" => Outcome::Order(match value {
            "LT" => "LT",
            "EQ" => "EQ",
            "GT" => "GT",
            _ => return Err(format!("an unknown ordering: {value}")),
        }),
        "s" => Outcome::Str(quoted(value)?),
        "y" => Outcome::Bytes(parse_bytes(value)?),
        "out" => Outcome::Out(quoted(value)?),
        "err" => Outcome::Err(quoted(value)?),
        "A" | "M" => Outcome::Array {
            elements: parse_ints(value)?,
            lin: kind == "M",
        },
        "U" | "UM" | "UF" | "UFM" => {
            let float = kind.starts_with("UF");
            Outcome::Unboxed {
                elements: parse_words(value, float)?,
                float,
                lin: kind.ends_with('M'),
            }
        }
        "h" => {
            let (len, hash) = value
                .split_once(':')
                .ok_or_else(|| format!("a hashed result without a hash: {text}"))?;
            Outcome::Hashed {
                len: len.parse().map_err(|_| format!("not a length: {len}"))?,
                hash: u64::from_str_radix(hash, 16).map_err(|_| format!("not a hash: {hash}"))?,
            }
        }
        _ => return Err(format!("an unknown result kind: {text}")),
    })
}

fn parse_int(text: &str) -> Result<i64, String> {
    text.parse().map_err(|_| format!("not an integer: {text}"))
}

/// `[1,2,3]` の形の整数の並び
fn parse_ints(text: &str) -> Result<Vec<i64>, String> {
    let inner = text
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .ok_or_else(|| format!("not a bracketed list: {text}"))?;
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    inner.split(',').map(parse_int).collect()
}

/// 生の要素の配列の要素の並び。`float` なら Rust の `{:?}` で書いた浮動小数、そうでなければ整数である
fn parse_words(text: &str, float: bool) -> Result<Vec<u64>, String> {
    if !float {
        return Ok(parse_ints(text)?.into_iter().map(|v| v as u64).collect());
    }
    let inner = text
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .ok_or_else(|| format!("not a bracketed list: {text}"))?;
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    inner
        .split(',')
        .map(|x| parse_float(x).map(f64::to_bits))
        .collect()
}

fn words_text(elements: &[u64], float: bool) -> String {
    let parts: Vec<String> = elements
        .iter()
        .map(|&e| {
            if float {
                format!("{:?}", f64::from_bits(e))
            } else {
                (e as i64).to_string()
            }
        })
        .collect();
    format!("[{}]", parts.join(","))
}

/// 生の要素の配列の種類の文字。`U` に、Float なら `F` を、`lin` なら `M` を、共有なら `D` を足す
fn unboxed_kind(float: bool, lin: bool, shared: bool) -> String {
    let suffix = match (lin, shared) {
        (true, _) => "M",
        (false, true) => "D",
        (false, false) => "",
    };
    format!("U{}{suffix}", if float { "F" } else { "" })
}

fn bytes_text(bytes: &[u8]) -> String {
    ints_text(&bytes.iter().map(|&b| b as i64).collect::<Vec<_>>())
}

/// `[1,2,3]` の形のバイトの並び
fn parse_bytes(text: &str) -> Result<Vec<u8>, String> {
    parse_ints(text)?
        .into_iter()
        .map(|b| u8::try_from(b).map_err(|_| format!("not a byte: {b}")))
        .collect()
}

fn ints_text(elements: &[i64]) -> String {
    let parts: Vec<String> = elements.iter().map(|e| e.to_string()).collect();
    format!("[{}]", parts.join(","))
}

/// 浮動小数の結果の書き方。`f64::NAN` でない NaN は `NaN(0x…)` と書き、表の `NaN` と合わないようにする
pub fn float_outcome(x: f64) -> String {
    if x.is_nan() && x.to_bits() != f64::NAN.to_bits() {
        format!("NaN({:#018x})", x.to_bits())
    } else {
        format!("{x:?}")
    }
}

/// Rust の `{:?}` で書いた浮動小数。書き戻して同じ文字列になるものだけを受ける
fn parse_float(text: &str) -> Result<f64, String> {
    text.parse::<f64>()
        .ok()
        .filter(|x| format!("{x:?}") == text)
        .ok_or_else(|| format!("not a float written by `{{:?}}`: {text}"))
}

fn parse_bool(text: &str) -> Result<bool, String> {
    match text {
        "True" => Ok(true),
        "False" => Ok(false),
        _ => Err(format!("not a Bool: {text}")),
    }
}

fn quoted(text: &str) -> Result<String, String> {
    if text.len() < 2 || !text.starts_with('"') || !text.ends_with('"') {
        return Err(format!("not a quoted string: {text}"));
    }
    Ok(unquote(text))
}

/// 1つの場合を表の1行に書く (表を作るときに使う)
pub fn line(case: &Case) -> String {
    let mut fields = vec![case.name.clone()];
    fields.extend(case.args.iter().map(|a| match a {
        Arg::Int(v) => format!("i:{v}"),
        Arg::Float(bits) => format!("x:{:?}", f64::from_bits(*bits)),
        Arg::Bool(b) => format!("b:{}", bool_name(*b)),
        Arg::Const(s) => format!("s:{s:?}"),
        Arg::Unique(s) => format!("u:{s:?}"),
        Arg::Shared(s) => format!("d:{s:?}"),
        Arg::Bytes(b) => format!("y:{}", bytes_text(b)),
        Arg::SharedBytes(b) => format!("Y:{}", bytes_text(b)),
        Arg::Rel(s) => format!("f:{s:?}"),
        Arg::Abs(s) => format!("a:{s:?}"),
        Arg::Array {
            elements,
            lin,
            shared,
        } => {
            let kind = match (lin, shared) {
                (true, _) => "M",
                (false, true) => "D",
                (false, false) => "A",
            };
            format!("{kind}:{}", ints_text(elements))
        }
        Arg::Unboxed {
            elements,
            float,
            lin,
            shared,
        } => format!(
            "{}:{}",
            unboxed_kind(*float, *lin, *shared),
            words_text(elements, *float)
        ),
    }));
    let outcome = match &digest(case.outcome.clone()) {
        Outcome::Unit => "unit:()".to_string(),
        Outcome::Int(v) => format!("i:{v}"),
        Outcome::Float(x) => format!("x:{x}"),
        Outcome::Bool(b) => format!("b:{}", bool_name(*b)),
        Outcome::Order(o) => format!("o:{o}"),
        Outcome::Str(s) => format!("s:{s:?}"),
        Outcome::Bytes(b) => format!("y:{}", bytes_text(b)),
        Outcome::Out(s) => format!("out:{s:?}"),
        Outcome::Err(s) => format!("err:{s:?}"),
        Outcome::Hashed { len, hash } => format!("h:{len}:{hash:016x}"),
        Outcome::Array { elements, lin } => {
            format!("{}:{}", if *lin { "M" } else { "A" }, ints_text(elements))
        }
        Outcome::Unboxed {
            elements,
            float,
            lin,
        } => format!(
            "{}:{}",
            unboxed_kind(*float, *lin, false),
            words_text(elements, *float)
        ),
    };
    fields.push(format!("=> {outcome}"));
    fields.join("\t")
}

fn bool_name(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

/// Rust の `{:?}` で書いた文字列を戻す。`\"`、`\\`、`\'`、`\n`、`\t`、`\r`、`\0`、`\u{…}` を読む
pub fn unquote(text: &str) -> String {
    let inner = &text[1..text.len() - 1];
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('u') => {
                assert_eq!(chars.next(), Some('{'), "`\\u` needs `{{` in {text}");
                let hex: String = chars.by_ref().take_while(|&c| c != '}').collect();
                let code = u32::from_str_radix(&hex, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .unwrap_or_else(|| panic!("a bad `\\u{{{hex}}}` in {text}"));
                out.push(code);
            }
            other => panic!("an unknown escape `\\{other:?}` in {text}"),
        }
    }
    out
}

/// 表を作るための入力。結果の欄は `externs.rs` の書き手が埋める
pub fn inputs() -> Vec<(String, Vec<Arg>)> {
    let mut inputs = Vec::new();
    let mut push = |name: &str, args: Vec<Arg>| inputs.push((name.to_string(), args));
    let ints = random_ints(2 * RANDOM_INTS);
    for name in INT_BINARY {
        for a in EDGES {
            for b in EDGES {
                push(name, vec![Arg::Int(a), Arg::Int(b)]);
            }
        }
        for pair in ints.chunks(2) {
            push(name, vec![Arg::Int(pair[0]), Arg::Int(pair[1])]);
        }
    }
    for a in CHAR_OF_INT {
        push("std.Char.of_int", vec![Arg::Int(a)]);
    }
    for a in CHAR_EDGES {
        push("std.Char.to_int", vec![Arg::Int(a)]);
    }
    for a in BYTE_EDGES {
        push("std.Char.of_byte", vec![Arg::Int(a)]);
    }
    for name in ["std.Byte.of_int", "std.Byte.wrap"] {
        for a in BYTE_CONVERT {
            push(name, vec![Arg::Int(a)]);
        }
    }
    for a in BYTE_EDGES {
        push("std.Byte.to_int", vec![Arg::Int(a)]);
    }
    for name in [
        "core.Prelude.Show Char.show",
        "core.Prelude.Show Char.display",
    ] {
        for a in CHAR_SHOW {
            push(name, vec![Arg::Int(a)]);
        }
    }
    for name in CHAR_BINARY {
        for a in CHAR_EDGES {
            for b in CHAR_EDGES {
                push(name, vec![Arg::Int(a), Arg::Int(b)]);
            }
        }
    }
    for a in BYTE_EDGES {
        push("core.Prelude.Show Byte.display", vec![Arg::Int(a)]);
    }
    for name in BYTE_BINARY {
        for a in BYTE_EDGES {
            for b in BYTE_EDGES {
                push(name, vec![Arg::Int(a), Arg::Int(b)]);
            }
        }
    }
    for name in BYTE_ARITH {
        for a in BYTE_EDGES.into_iter().chain(EDGES) {
            for b in BYTE_EDGES.into_iter().chain(EDGES) {
                push(name, vec![Arg::Int(a), Arg::Int(b)]);
            }
        }
    }
    for a in BYTE_EDGES.into_iter().chain(EDGES) {
        push("core.Prelude.Num Byte.negate", vec![Arg::Int(a)]);
    }
    for name in BITS_BINARY {
        let operands: &[i64] = if name.contains("Byte") {
            &BITS_BYTE
        } else {
            &BITS_INT
        };
        for &a in operands {
            for &b in operands {
                push(name, vec![Arg::Int(a), Arg::Int(b)]);
            }
        }
    }
    for (name, operands) in [
        ("core.Prelude.Bits Int.complement", &BITS_INT[..]),
        ("core.Prelude.Bits Byte.complement", &BITS_BYTE[..]),
    ] {
        for &a in operands {
            push(name, vec![Arg::Int(a)]);
        }
    }
    for (name, operands) in [
        ("core.Prelude.Bits Int.<<<", &BITS_INT[..]),
        ("core.Prelude.Bits Int.>>>", &BITS_INT[..]),
        ("core.Prelude.Bits Byte.<<<", &BITS_BYTE[..]),
        ("core.Prelude.Bits Byte.>>>", &BITS_BYTE[..]),
    ] {
        for &a in operands {
            for n in SHIFT_AMOUNTS {
                push(name, vec![Arg::Int(a), Arg::Int(n)]);
            }
        }
    }
    for name in ["core.Prelude.Num Int.negate", "core.Prelude.Show Int.show"] {
        for a in EDGES.into_iter().chain(random_ints(RANDOM_INTS)) {
            push(name, vec![Arg::Int(a)]);
        }
    }
    let floats = random_floats(2 * RANDOM_INTS);
    let float = |x: f64| Arg::Float(x.to_bits());
    for name in FLOAT_BINARY {
        for a in FLOAT_EDGES {
            for b in FLOAT_EDGES {
                push(name, vec![float(a), float(b)]);
            }
        }
        for pair in floats.chunks(2) {
            push(name, vec![float(pair[0]), float(pair[1])]);
        }
    }
    for a in FLOAT_EDGES.into_iter().chain(random_floats(RANDOM_INTS)) {
        push("core.Prelude.Num Float.negate", vec![float(a)]);
    }
    for name in ["core.Prelude.Show Float.show", "core.Prelude.shows_minus"] {
        for a in FLOAT_EDGES.into_iter().chain(random_floats(RANDOM_INTS)) {
            push(name, vec![float(a)]);
        }
    }
    for k in POW2_EXPONENTS {
        push("core.Prelude.Show Float.show", vec![float(2f64.powi(k))]);
    }
    for a in EDGES.into_iter().chain(random_ints(RANDOM_INTS)) {
        push("std.Float.of_int", vec![Arg::Int(a)]);
    }
    for name in [
        "std.Float.truncate",
        "std.Float.floor",
        "std.Float.ceil",
        "std.Float.round",
    ] {
        for a in FLOAT_EDGES
            .into_iter()
            .chain(FLOAT_TO_INT)
            .chain(random_floats(RANDOM_INTS))
        {
            push(name, vec![float(a)]);
        }
    }
    for name in ["std.Float.sqrt", "std.Float.abs"] {
        for a in FLOAT_EDGES.into_iter().chain(random_floats(RANDOM_INTS)) {
            push(name, vec![float(a)]);
        }
    }
    for name in [
        "std.Float.sin",
        "std.Float.cos",
        "std.Float.exp",
        "std.Float.log",
    ] {
        for a in MATH_EDGES {
            push(name, vec![float(a)]);
        }
    }
    push("std.Float.log", vec![float(1.0)]);
    for a in POW_BASES {
        for b in POW_EXPONENTS {
            push("std.Float.pow", vec![float(a), float(b)]);
        }
    }
    push("std.Float.infinity_value", vec![]);
    push("std.Float.nan_value", vec![]);
    for n in [-1, 0, 2, 17, 100, 101] {
        for a in FLOAT_EDGES {
            push("std.Float.to_fixed", vec![Arg::Int(n), float(a)]);
        }
    }
    for (n, a) in [
        (0, 2.5),
        (0, 3.5),
        (0, -0.5),
        (2, 1.005),
        (9, 1.0 / 3.0),
        (20, 0.1),
    ] {
        push("std.Float.to_fixed", vec![Arg::Int(n), float(a)]);
    }
    for name in ["std.Float.can_parse", "std.Float.parse_raw"] {
        for text in FLOAT_TEXTS {
            push(name, vec![Arg::Const(text.to_string())]);
        }
    }
    push("std.Float.parse_raw", vec![Arg::Unique("2.5".into())]);
    push("std.Float.parse_raw", vec![Arg::Shared("2.5".into())]);
    for name in ["core.Prelude.Eq Bool.==", "core.Prelude.Eq Bool.!="] {
        for a in [false, true] {
            for b in [false, true] {
                push(name, vec![Arg::Bool(a), Arg::Bool(b)]);
            }
        }
    }
    let c = |s: &str| Arg::Const(s.to_string());
    for name in STRING_BINARY {
        for a in STRINGS {
            for b in STRINGS {
                push(name, vec![c(a), c(b)]);
            }
        }
    }
    // `++` の左が一意か、共有か、不死か
    push("core.Prelude.++", vec![Arg::Unique("ab".into()), c("cd")]);
    push("core.Prelude.++", vec![Arg::Shared("ab".into()), c("cd")]);
    push("core.Prelude.++", vec![c("ab"), Arg::Unique("cd".into())]);
    let strings: Vec<String> = STRINGS
        .iter()
        .map(|s| s.to_string())
        .chain(random_strings())
        .collect();
    for name in ["core.Prelude.Show String.show", "std.Prelude.println"] {
        for s in &strings {
            push(name, vec![c(s)]);
        }
    }
    // 文字列の核 (`byte_length`、`byte_at`、`char_at`、`slice`、`push`、`find_from`)。位置は端と、その外側の 1 つ
    // ずつである。`char_at` は文字の途中の位置も渡すため、すべての位置を渡す
    for s in &strings {
        push("std.String.byte_length", vec![c(s)]);
    }
    for s in STRINGS {
        let len = s.len() as i64;
        for i in [-1, 0, 1, len - 1, len, i64::MAX, i64::MIN] {
            push("std.String.byte_at", vec![Arg::Int(i), c(s)]);
        }
        for i in (-1..=len).chain([i64::MAX, i64::MIN]) {
            push("std.String.char_at", vec![Arg::Int(i), c(s)]);
        }
        for ch in [0x61, 0xe9, 0x65e5, 0x1_f600] {
            push("std.String.push", vec![Arg::Int(ch), c(s)]);
        }
        for (start, end) in [
            (0, 0),
            (0, len),
            (0, 1),
            (1, 2),
            (1, len),
            (len, len),
            (-1, 1),
            (2, 1),
            (0, len + 1),
            (i64::MIN, i64::MAX),
        ] {
            push(
                "std.String.slice",
                vec![Arg::Int(start), Arg::Int(end), c(s)],
            );
        }
        for n in (-1..=len + 1).chain([i64::MIN, i64::MAX]) {
            push("std.String.truncate", vec![Arg::Int(n), c(s)]);
        }
        for needle in ["", "a", "b", "ab", "日", "😀", "\u{0}", "\\", "日本語"] {
            for from in [-1, 0, 1, len, len + 1] {
                push(
                    "std.String.find_from",
                    vec![c(needle), Arg::Int(from), c(s)],
                );
            }
        }
    }
    // UTF-8 の長さの境目の文字を、一意な文字列に足す。共有した文字列は写してから足す
    for ch in [0x0, 0x7f, 0x80, 0x7ff, 0x800, 0xffff, 0x1_0000, 0x10_ffff] {
        push(
            "std.String.push",
            vec![Arg::Int(ch), Arg::Unique("ab".into())],
        );
    }
    push(
        "std.String.push",
        vec![Arg::Int(0x63), Arg::Shared("ab".into())],
    );
    // 一意な文字列はその場で切り詰め、共有した文字列は写す。境目でない位置でも受け取った参照を手放す
    for n in [0, 1, 2, 4, 5, 6, 7, 8] {
        push(
            "std.String.truncate",
            vec![Arg::Int(n), Arg::Unique("a日b\r\n".into())],
        );
    }
    push(
        "std.String.truncate",
        vec![Arg::Int(1), Arg::Shared("ab".into())],
    );
    // 一意な文字列と共有した文字列も、ほかの引数と同じく手放す
    push(
        "std.String.slice",
        vec![Arg::Int(0), Arg::Int(1), Arg::Unique("ab".into())],
    );
    push(
        "std.String.slice",
        vec![Arg::Int(0), Arg::Int(1), Arg::Shared("ab".into())],
    );
    push(
        "std.String.find_from",
        vec![
            Arg::Unique("b".into()),
            Arg::Int(0),
            Arg::Shared("ab".into()),
        ],
    );
    // バイト列。`String` の核と同じ位置と、`append_slice` の範囲を使う。一意なものと `dup` で共有したものを渡す
    let by = |b: &[u8]| Arg::Bytes(b.to_vec());
    for b in BYTES {
        push("std.Bytes.length", vec![by(b)]);
    }
    push("std.Bytes.empty", vec![]);
    for name in [
        "core.Prelude.Eq Bytes.==",
        "core.Prelude.Eq Bytes.!=",
        "core.Prelude.Ord Bytes.compare",
    ] {
        for a in BYTES {
            for b in BYTES {
                push(name, vec![by(a), by(b)]);
            }
        }
    }
    push(
        "core.Prelude.Eq Bytes.==",
        vec![by(&[97, 98]), Arg::SharedBytes(vec![97, 98])],
    );
    for a in BYTES {
        for b in BYTES {
            push("std.Bytes.append", vec![by(a), by(b)]);
        }
    }
    // `append` の左が共有しているか、右が共有しているか
    push(
        "std.Bytes.append",
        vec![Arg::SharedBytes(vec![97, 98]), by(&[99])],
    );
    push(
        "std.Bytes.append",
        vec![by(&[97, 98]), Arg::SharedBytes(vec![99])],
    );
    for b in BYTES {
        let len = b.len() as i64;
        for (start, end) in [
            (0, 0),
            (0, len),
            (0, 1),
            (1, 2),
            (1, len),
            (len, len),
            (-1, 1),
            (2, 1),
            (0, len + 1),
            (i64::MIN, i64::MAX),
        ] {
            push(
                "std.Bytes.slice",
                vec![Arg::Int(start), Arg::Int(end), by(b)],
            );
            push(
                "std.Bytes.append_slice",
                vec![Arg::Int(start), Arg::Int(end), by(b), by(&[120])],
            );
        }
        for n in [-1, 0, 1, len - 1, len, len + 1, i64::MIN, i64::MAX] {
            push("std.Bytes.truncate", vec![Arg::Int(n), by(b)]);
        }
        for needle in BYTES {
            for from in [-1, 0, 1, len, len + 1] {
                push(
                    "std.Bytes.find_from",
                    vec![by(needle), Arg::Int(from), by(b)],
                );
            }
        }
    }
    // 共有したバイト列も、ほかの引数と同じく手放す。共有した `dst` と `truncate` の対象は写す
    push(
        "std.Bytes.slice",
        vec![Arg::Int(0), Arg::Int(1), Arg::SharedBytes(vec![97, 98])],
    );
    push(
        "std.Bytes.append_slice",
        vec![
            Arg::Int(0),
            Arg::Int(2),
            by(&[97, 98]),
            Arg::SharedBytes(vec![120]),
        ],
    );
    push(
        "std.Bytes.truncate",
        vec![Arg::Int(1), Arg::SharedBytes(vec![97, 98])],
    );
    push(
        "std.Bytes.find_from",
        vec![by(&[98]), Arg::Int(0), Arg::SharedBytes(vec![97, 98])],
    );
    // `Byte` の語は 0 から 255 の `Int` で渡す。位置は両端の外と `i64` の端を含める
    for n in [-1, 0, 1, 3, i64::MAX] {
        for byte in [0, 255] {
            push("std.Bytes.make", vec![Arg::Int(n), Arg::Int(byte)]);
        }
    }
    for n in [-1, 0, 1, 65_536, i64::MAX] {
        push("std.Bytes.with_capacity", vec![Arg::Int(n)]);
    }
    for b in BYTES {
        let len = b.len() as i64;
        push("core.Prelude.bytes_length", vec![by(b)]);
        let mut positions = vec![-1, 0, len - 1, len, i64::MIN, i64::MAX];
        positions.sort_unstable();
        positions.dedup();
        for i in positions {
            push("std.Bytes.get", vec![Arg::Int(i), by(b)]);
            push("core.Prelude.bytes_get", vec![Arg::Int(i), by(b)]);
            push("std.Bytes.set", vec![Arg::Int(i), Arg::Int(200), by(b)]);
        }
        for byte in [0, 255] {
            push("std.Bytes.push", vec![Arg::Int(byte), by(b)]);
        }
        for byte in [0, 97, 255] {
            for from in [-1, 0, 1, len, len + 1] {
                push(
                    "std.Bytes.find_byte_from",
                    vec![Arg::Int(byte), Arg::Int(from), by(b)],
                );
            }
        }
    }
    // 共有したバイト列は、`set` と `push` が写してから書き換える
    push(
        "std.Bytes.get",
        vec![Arg::Int(1), Arg::SharedBytes(vec![97, 98])],
    );
    push(
        "std.Bytes.set",
        vec![Arg::Int(1), Arg::Int(99), Arg::SharedBytes(vec![97, 98])],
    );
    push(
        "std.Bytes.push",
        vec![Arg::Int(99), Arg::SharedBytes(vec![97, 98])],
    );
    push(
        "std.Bytes.find_byte_from",
        vec![Arg::Int(98), Arg::Int(0), Arg::SharedBytes(vec![97, 98])],
    );
    for s in &strings {
        push("std.Bytes.of_string", vec![Arg::Unique(s.clone())]);
    }
    push("std.Bytes.of_string", vec![Arg::Shared("ab".into())]);
    push("std.Bytes.of_string", vec![c("ab")]);
    // 妥当でない並びは位置つきの誤りになり、共有したバイト列も手放す
    for b in BYTES {
        push("std.String.decode", vec![by(b)]);
    }
    push("std.String.decode", vec![Arg::SharedBytes(vec![97, 98])]);
    push("std.String.decode", vec![Arg::SharedBytes(vec![97, 255])]);
    let rel = |s: &str| vec![Arg::Rel(s.to_string())];
    for path in [
        "plain.txt",
        "empty.txt",
        "bad.bin",
        "big.txt",
        "dir",
        "locked.txt",
        "missing.txt",
        "a\u{0}b",
    ] {
        push("std.FileIn.read_all", rel(path));
    }
    push("std.FileIn.read_all", vec![Arg::Abs("plain.txt".into())]);
    push("std.FileIn.read_all2", rel("plain.txt"));
    for path in [
        "plain.txt",
        "crlf.txt",
        "empty.txt",
        "bad.bin",
        "big.txt",
        "dir",
        "missing.txt",
    ] {
        push("std.FileIn.read_line_raw", rel(path));
    }
    for path in ["plain.txt", "crlf.txt", "empty.txt"] {
        push("std.FileIn.read_line_raw2", rel(path));
    }
    // 書くファイル。表の用意したファイルは書き換えず、場合ごとに作るか切り詰めて書き、読み戻す。`append` は2回足す。
    // 開けないパスは `create` で確かめる
    for text in ["", "日本"] {
        for name in ["std.FileOut.write", "std.FileOut.write_line"] {
            push(
                name,
                vec![Arg::Rel("out.txt".into()), Arg::Const(text.into())],
            );
        }
    }
    push(
        "std.FileOut.write_bytes",
        vec![Arg::Rel("out.bin".into()), Arg::Bytes(vec![97, 0xff])],
    );
    push(
        "std.FileOut.append",
        vec![Arg::Rel("log.txt".into()), Arg::Const("ab".into())],
    );
    for path in ["dir", "locked.txt", "missing/x.txt", "a\u{0}b"] {
        push("std.FileOut.create", rel(path));
    }
    // 配列。長さは負、0、1、3 で、添字は端と、その外側の 1 つずつと、`Int` の両端である。共有された配列の `set` と
    // `thaw` は写す
    let array = |elements: &[i64], lin: bool, shared: bool| Arg::Array {
        elements: elements.to_vec(),
        lin,
        shared,
    };
    for name in ["std.Array.make", "std.MutArray.make"] {
        for n in [-1, 0, 1, 3] {
            push(name, vec![Arg::Int(n), Arg::Int(7)]);
        }
    }
    push("std.MutArray.empty", vec![]);
    let xs = [10, 20, 30];
    for elements in [&[][..], &[5], &xs] {
        push("std.Array.length", vec![array(elements, false, false)]);
        push("std.MutArray.length", vec![array(elements, true, false)]);
    }
    for i in [-1, 0, 2, 3, i64::MIN, i64::MAX] {
        push("std.Array.get", vec![array(&xs, false, false), Arg::Int(i)]);
        push(
            "std.MutArray.read",
            vec![array(&xs, true, false), Arg::Int(i)],
        );
    }
    push("std.Array.get", vec![array(&xs, false, true), Arg::Int(1)]);
    for i in [-1, 0, 2, 3] {
        for (lin, shared) in [(false, false), (false, true)] {
            push(
                "std.Array.set",
                vec![array(&xs, lin, shared), Arg::Int(i), Arg::Int(9)],
            );
        }
        push(
            "std.MutArray.write",
            vec![array(&xs, true, false), Arg::Int(i), Arg::Int(9)],
        );
    }
    for elements in [&[][..], &xs] {
        push("std.Array.thaw", vec![array(elements, false, false)]);
        push("std.Array.thaw", vec![array(elements, false, true)]);
        push("std.MutArray.freeze", vec![array(elements, true, false)]);
    }
    // 生の要素の配列。行は `Float` と `Int` の instance ごとにあり、どちらも同じ操作を通る。長さと添字は配列と同じで、
    // 長さには確保の前に止まる `Int` の最大を、`set` と `write` の添字には `Int` の両端も足す。共有された配列の `set` と `thaw` は写す。共有された配列の `fill` と
    // `freeze` は、検査モードが断り速いモードが写すので、表に入れない
    let unboxed = |elements: &[u64], float: bool, lin: bool, shared: bool| Arg::Unboxed {
        elements: elements.to_vec(),
        float,
        lin,
        shared,
    };
    let int_words = [10, 20, 30];
    let float_words = [1.5f64, -0.0, 2.25].map(f64::to_bits);
    for (ty, float, x, y, words) in [
        ("Int", false, Arg::Int(7), Arg::Int(-9), int_words),
        (
            "Float",
            true,
            Arg::Float(2.5f64.to_bits()),
            Arg::Float((-9.75f64).to_bits()),
            float_words,
        ),
    ] {
        let make = format!("std.UnboxedArray.Unboxed {ty}.make");
        let mut_make = format!("std.MutUnboxedArray.MutUnboxed {ty}.make");
        let get = format!("std.UnboxedArray.Unboxed {ty}.get");
        let read = format!("std.MutUnboxedArray.MutUnboxed {ty}.read");
        let set = format!("std.UnboxedArray.Unboxed {ty}.set");
        let write = format!("std.MutUnboxedArray.MutUnboxed {ty}.write");
        let fill = format!("std.MutUnboxedArray.MutUnboxed {ty}.fill");
        for n in [-1, 0, 1, 3, i64::MAX] {
            push(&make, vec![Arg::Int(n), x.clone()]);
            push(&mut_make, vec![Arg::Int(n), x.clone()]);
        }
        for i in [-1, 0, 2, 3, i64::MIN, i64::MAX] {
            push(
                &get,
                vec![unboxed(&words, float, false, false), Arg::Int(i)],
            );
            push(
                &read,
                vec![unboxed(&words, float, true, false), Arg::Int(i)],
            );
        }
        push(&get, vec![unboxed(&words, float, false, true), Arg::Int(1)]);
        for i in [-1, 0, 2, 3, i64::MIN, i64::MAX] {
            for shared in [false, true] {
                push(
                    &set,
                    vec![
                        unboxed(&words, float, false, shared),
                        Arg::Int(i),
                        y.clone(),
                    ],
                );
            }
            push(
                &write,
                vec![unboxed(&words, float, true, false), Arg::Int(i), y.clone()],
            );
        }
        for elements in [&[][..], &words] {
            push(
                &fill,
                vec![unboxed(elements, float, true, false), y.clone()],
            );
        }
    }
    push("std.MutUnboxedArray.empty", vec![]);
    for elements in [&[][..], &[5], &int_words] {
        push(
            "std.UnboxedArray.length",
            vec![unboxed(elements, false, false, false)],
        );
        push(
            "std.MutUnboxedArray.length",
            vec![unboxed(elements, false, true, false)],
        );
    }
    for (elements, float) in [(&[][..], false), (&int_words, false), (&float_words, true)] {
        for shared in [false, true] {
            push(
                "std.UnboxedArray.thaw",
                vec![unboxed(elements, float, false, shared)],
            );
        }
        push(
            "std.MutUnboxedArray.freeze",
            vec![unboxed(elements, float, true, false)],
        );
    }
    // `var` の配列の変数の添字の検査。長さは 0、1、3 と `Int` の最大で、添字は端と、その外側の 1 つずつと、`Int` の
    // 両端である
    for len in [0, 1, 3, i64::MAX] {
        let mut indexes = vec![i64::MIN, -1, 0, len - 1, len, i64::MAX];
        indexes.sort_unstable();
        indexes.dedup();
        for i in indexes {
            push("core.Prelude.check_index", vec![Arg::Int(i), Arg::Int(len)]);
        }
    }
    inputs
}

/// 表のファイルを置く一時ディレクトリ。落とすときに消すので、場合が失敗して panic しても残らない
pub struct Scratch(PathBuf);

impl Scratch {
    /// 一時ディレクトリの下に、`name` とプロセスの番号で名付けた空のディレクトリを作る
    pub fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// ファイルを用意する。読めない `locked.txt` を用意できなかったら false を返す。root で動いているときと、unix でない OS のときがそうである
pub fn fixtures(root: &Path) -> bool {
    std::fs::write(root.join("plain.txt"), "line 1\nline 2\n").unwrap();
    std::fs::write(root.join("crlf.txt"), "a\r\nb").unwrap();
    std::fs::write(root.join("empty.txt"), "").unwrap();
    std::fs::write(root.join("bad.bin"), [b'a', 0xff, 0xfe]).unwrap();
    // 1 MiB にして、64 KiB ずつの読みの区切りを何度もまたがせる
    std::fs::write(root.join("big.txt"), "abcdefg\n".repeat(131_072)).unwrap();
    std::fs::create_dir_all(root.join("dir")).unwrap();
    locked(&root.join("locked.txt"))
}

#[cfg(unix)]
fn locked(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, "secret").unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
    // root は mode 000 のファイルも読めるので、読めたら読めないファイルの場合にならない
    std::fs::read(path).is_err()
}

#[cfg(not(unix))]
fn locked(_: &Path) -> bool {
    false
}
