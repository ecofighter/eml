//! 平らな形の生成器。大きさ`n`に比例して長くなるが、構文解析の入れ子の数えには掛からない
//! (docs/implementation/testing.mdの「深さのコーパス」)。

use std::fmt::Write as _;

use super::{Source, program};

/// 大きさによらない土台。`n`は読まない。
pub fn hello(_: usize) -> Source {
    program("main : Unit -> <IO> Unit\nmain () = println \"hello\"\n".to_string())
}

/// どの関数も`main`が呼ぶので、下ろしとLIRのパスが全部を歩く。関数を呼び合う列は`call_chain`である。
pub fn top_functions(n: usize) -> Source {
    let mut text = String::new();
    for i in 0..n {
        writeln!(text, "f{i} : Int -> <Panic> Int\nf{i} x = x + {i}\n").unwrap();
    }
    text.push_str("main : Unit -> <IO, Panic> Unit\nmain () =\n");
    for i in 0..n {
        writeln!(text, "  let _ = f{i} 0").unwrap();
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// `f{i} x = f{i-1} x`の鎖。融合は展開の深さの予算ごとに呼び出しを1つ残すので、どの関数のスコープの表も予算の
/// 深さで止まる (docs/spec/core-ir.mdの「融合が止まること」)。
pub fn call_chain(n: usize) -> Source {
    chain(n, "f0 : Int -> Int\nf0 x = x\n", "")
}

/// `call_chain`の鎖で、`f0`が自分を呼ぶ形。`f0`は展開されないので、呼び出しがLIRまで残る。
pub fn call_chain_rec(n: usize) -> Source {
    chain(
        n,
        "f0 : Int -> <Panic> Int\nf0 x = if x <= 0 then x else f0 (x - 1)\n",
        " <Panic>",
    )
}

/// `f{i}`が`f{i-1}`を2回呼び、1つ目の結果を使わない鎖。融合は両方を展開してから使われない1つ目を消すので、展開が
/// 消したコードのスコープまで継ぐと、表が段ごとに2倍になる (docs/spec/core-ir.mdの「融合が止まること」)。
pub fn dup_chain(n: usize) -> Source {
    let mut text = "f0 : Int -> Int\nf0 x = x\n\n".to_string();
    for k in 1..n {
        writeln!(
            text,
            "f{k} : Int -> Int\nf{k} x =\n  let a = f{} x\n  f{} x\n",
            k - 1,
            k - 1
        )
        .unwrap();
    }
    writeln!(
        text,
        "main : Unit -> <IO, Panic> Unit\nmain () = println (show (f{} 3))",
        n - 1
    )
    .unwrap();
    program(text)
}

/// `first`の`f0`に続けて`f1`から`f{n-1}`を並べ、`main`が`f{n-1}`を呼ぶ鎖。`effects`は矢印の後ろの行である。
fn chain(n: usize, first: &str, effects: &str) -> Source {
    let mut text = format!("{first}\n");
    for k in 1..n {
        writeln!(text, "f{k} : Int ->{effects} Int\nf{k} x = f{} x\n", k - 1).unwrap();
    }
    writeln!(
        text,
        "main : Unit -> <IO, Panic> Unit\nmain () = println (show (f{} 3))",
        n - 1
    )
    .unwrap();
    program(text)
}

/// 1つの文字のリテラルに`n`個のエスケープを並べる。1つのトークンの字句解析が、長さに比例して深くならないことを見る。
pub fn long_char_escapes(n: usize) -> Source {
    program(format!(
        "x : Char\nx = '{}'\n\nmain : Unit -> <IO> Unit\nmain () = println \"hello\"\n",
        "\\n".repeat(n)
    ))
}

/// 整数のリテラルに`n`個の接尾辞`u8`を並べる。字句解析は接尾辞の数だけ深くならない。
pub fn long_u8_suffix(n: usize) -> Source {
    program(format!(
        "x : Int\nx = 1{}\n\nmain : Unit -> <IO> Unit\nmain () = println \"hello\"\n",
        "u8".repeat(n)
    ))
}

pub fn list_literal(n: usize) -> Source {
    let elements: Vec<String> = (0..n).map(|i| i.to_string()).collect();
    program(format!(
        "import std.List\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let xs = [{}]\n  println (show (List.length xs))\n",
        elements.join(", ")
    ))
}

pub fn match_arms(n: usize) -> Source {
    let mut text = "pick : Int -> Int\npick n =\n  match n with\n".to_string();
    for i in 0..n {
        writeln!(text, "    | {i} -> {}", i + 1).unwrap();
    }
    text.push_str("    | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (pick 99))\n");
    program(text)
}

pub fn let_calls(n: usize) -> Source {
    let mut text = "f : Int -> <Panic> Int\nf x = x + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let x0 = f 0\n".to_string();
    for i in 1..n {
        writeln!(text, "  let x{i} = f x{}", i - 1).unwrap();
    }
    writeln!(text, "  println (show x{})", n - 1).unwrap();
    program(text)
}

pub fn constructors(n: usize) -> Source {
    let mut text = "data C =\n".to_string();
    for i in 0..n {
        writeln!(text, "  | K{i}").unwrap();
    }
    text.push_str(
        "\npick : C -> Int\npick c =\n  match c with\n    | K0 -> 1\n    | _ -> 2\n\nmain : Unit -> <IO> Unit\nmain () = println (show (pick K0))\n",
    );
    program(text)
}

/// エフェクトの宣言を`n`個並べる。`Panic`と`IO`を含めて65,535個までがネイティブの上限である。
pub fn effects(n: usize) -> Source {
    let mut text = String::new();
    for i in 0..n {
        writeln!(text, "effect E{i} where\n  op{i} : Unit -> Unit\n").unwrap();
    }
    text.push_str("main : Unit -> <IO> Unit\nmain () = println \"ok\"\n");
    program(text)
}

/// `n`要素のタプル。リストの要素にするので、どのパスでも消えず、LIRの`n`欄のコンストラクタになる。
pub fn tuple_wide_limit(n: usize) -> Source {
    let elements = vec!["x"; n].join(", ");
    program(format!(
        "import std.List\n\nf : Int -> <Panic> Int\nf x = if x < 0 then f (x + 1) else x\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let x = f 0\n  println (show (List.length [({elements})]))\n"
    ))
}

/// `n`個の値を捕まえるラムダ。ラムダを関数の値のまま使うので、LIRのその関数は、捕まえた値と自分の引数の`n + 1`個を
/// 引数に持つ。
pub fn capture_params(n: usize) -> Source {
    let mut text = "import std.List\n\nf : Int -> <Panic> Int\nf x = if x < 0 then f (x + 1) else x\n\nmake : Unit -> <Panic> (Int -> <Panic> Int)\nmake () =\n  let k = f 0\n".to_string();
    for i in 0..n {
        writeln!(text, "  let x{i} = k + {i}").unwrap();
    }
    let captured: Vec<String> = (0..n).map(|i| format!("x{i}")).collect();
    writeln!(
        text,
        "  fn (y : Int) -> y + List.length [{}]\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let g = make ()\n  println (show (g 1))",
        captured.join(", ")
    )
    .unwrap();
    program(text)
}

/// `data`の鎖の形。各宣言は1つ前の宣言をフィールドに持つ。`body`は`W{k}`の本体を書き、`use_top`は鎖の先頭の型を
/// 署名に持つ関数を足す。宣言の関係をたどる歩きが、鎖の長さだけ深くならないことを見る。
fn data_chain(n: usize, ascending: bool, body: fn(usize) -> String, use_top: bool) -> Source {
    let mut text = String::new();
    for i in 0..=n {
        let k = if ascending { i } else { n - i };
        let body = if k == 0 {
            "W0 Int".to_string()
        } else {
            body(k)
        };
        writeln!(text, "data W{k} =\n  | {body}\n").unwrap();
    }
    if use_top {
        writeln!(text, "g : W{n} -> W{n}\ng x = x\n").unwrap();
    }
    text.push_str("main : Unit -> <IO> Unit\nmain () = println \"ok\"\n");
    program(text)
}

fn one_field(k: usize) -> String {
    format!("W{k} W{}", k - 1)
}

fn two_fields(k: usize) -> String {
    format!("W{k} W{} W{}", k - 1, k - 1)
}

fn record_field(k: usize) -> String {
    format!("W{k} {{ prev : W{} }}", k - 1)
}

macro_rules! data_chains {
    ($($name:ident => ($ascending:expr, $body:expr, $use_top:expr),)*) => {
        $(
            pub fn $name(n: usize) -> Source {
                data_chain(n, $ascending, $body, $use_top)
            }
        )*
    };
}

data_chains! {
    data_chain_one_asc_use => (true, one_field, true),
    data_chain_one_asc_nouse => (true, one_field, false),
    data_chain_one_desc_use => (false, one_field, true),
    data_chain_one_desc_nouse => (false, one_field, false),
    data_chain_two_use => (false, two_fields, true),
    data_chain_two_nouse => (false, two_fields, false),
    data_chain_record_use => (false, record_field, true),
    data_chain_record_nouse => (false, record_field, false),
}

/// 閉包を持つ箱を受ける関数の鎖。`main`が既知の閉包を入れた箱を`f0`に渡すので、融合は`f{k}`の箱の鍵の複製を
/// 書き換える途中で`f{k+1}`の複製を作り、写しの入れ子が鎖の長さだけ深くなる。
pub fn fuse_chain(n: usize) -> Source {
    box_chain(n, |k| k)
}

/// `fuse_chain`の鎖で、どの`f{k}`も自分でなく`f0`を呼び直す形。複製は書き換えている一番外側の複製を参照し、
/// 参照の輪が鎖の全体に広がる。
pub fn fuse_backref(n: usize) -> Source {
    box_chain(n, |_| 0)
}

/// `f{k}`が次の`f{k+1}`と`f{back(k)}`を呼ぶ鎖。
fn box_chain(n: usize, back: fn(usize) -> usize) -> Source {
    let mut text =
        "data Box =\n  | Box (Int -> <Panic> Int) Int Int Int Int Int Int Int\n\n".to_string();
    for k in 0..n {
        writeln!(
            text,
            "f{k} : Box -> Int -> <Panic> Int\nf{k} b n = if n == 0 then f{} b 1 else f{} b (n - 1)\n",
            k + 1,
            back(k)
        )
        .unwrap();
    }
    writeln!(
        text,
        "f{n} : Box -> Int -> <Panic> Int\nf{n} b n =\n  match b with\n    | Box h _ _ _ _ _ _ _ -> h n\n"
    )
    .unwrap();
    text.push_str(
        "main : Unit -> <IO, Panic> Unit\nmain () = println (show (f0 (Box (fn x -> x + 1) 0 0 0 0 0 0 0) 3))\n",
    );
    program(text)
}
