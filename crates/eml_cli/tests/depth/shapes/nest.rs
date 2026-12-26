//! 構文解析が数える所ごとの入れ子の生成器。`n`は書いた入れ子の数で、通る最も大きな`n`は所ごとに違う。1つの段で
//! 2つ以上数える構文があるためである (docs/spec/grammar.mdの「文法上の補足」)。

use std::fmt::Write as _;

use super::{Source, program};

/// `main`の本体の先頭に`let`の文を1つ置く。文の後ろで結果を使わないので、警告は出てもよい。
fn in_main(binding: &str) -> Source {
    program(format!(
        "main : Unit -> <IO, Panic> Unit\nmain () =\n  let x = {binding}\n  println \"ok\"\n"
    ))
}

fn nested(open: &str, core: &str, close: &str, n: usize) -> String {
    format!("{}{core}{}", open.repeat(n), close.repeat(n))
}

/// 括弧の入れ子。
pub fn parens(n: usize) -> Source {
    in_main(&nested("(", "1", ")", n))
}

/// 演算子の列。
pub fn operators(n: usize) -> Source {
    in_main(&format!("1{}", " + 1".repeat(n)))
}

/// `let`の本体を`n`段のブロックにする。
pub fn blocks(n: usize) -> Source {
    let mut text = "main : Unit -> <IO> Unit\nmain () =\n".to_string();
    for i in 0..n {
        writeln!(text, "{}let a{i} =", "  ".repeat(i + 1)).unwrap();
    }
    writeln!(text, "{}1", "  ".repeat(n + 1)).unwrap();
    for i in (1..n).rev() {
        writeln!(text, "{}a{i}", "  ".repeat(i + 1)).unwrap();
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

fn list_type(n: usize) -> String {
    nested("List (", "Int", ")", n)
}

/// 書いた型の入れ子。値は空のリストなので、型だけが深い。
pub fn types(n: usize) -> Source {
    program(format!(
        "x : {}\nx = []\n\nmain : Unit -> <IO> Unit\nmain () =\n  let y = x\n  println \"ok\"\n",
        list_type(n)
    ))
}

/// 値の入れ子。型は推論が同じ深さに作る。
pub fn lists(n: usize) -> Source {
    in_main(&nested("[", "1", "]", n))
}

/// 型とリストの入れ子を重ねる。上限の入れ子のうち、スタックを最も多く使う。
pub fn types_and_lists(n: usize) -> Source {
    program(format!(
        "x : {}\nx = {}\n\nmain : Unit -> <IO> Unit\nmain () =\n  let y = x\n  println \"ok\"\n",
        list_type(n),
        nested("[", "1", "]", n)
    ))
}

/// コンストラクタのパターンの入れ子。括弧だけの入れ子は、HIRの木が深くならない。
pub fn patterns(n: usize) -> Source {
    program(format!(
        "main : Unit -> <IO> Unit\nmain () =\n  let x = match None with\n    | {} -> 1\n    | _ -> 0\n  println (show x)\n",
        nested("Some (", "y", ")", n)
    ))
}

/// 文字列の穴の中の文字列。
pub fn string_holes(n: usize) -> Source {
    in_main(&nested("\"\\{", "\"1\"", "}\"", n))
}

/// 矢印の型の連なり。
pub fn arrows(n: usize) -> Source {
    let params: String = (0..n).map(|i| format!(" a{i}")).collect();
    program(format!(
        "f : {}Int\nf{params} = 0\n\nmain : Unit -> <IO> Unit\nmain () =\n  let y = f\n  println \"ok\"\n",
        "Int -> ".repeat(n)
    ))
}

/// `if`の入れ子。
pub fn ifs(n: usize) -> Source {
    in_main(&nested("if True then ", "1", " else 0", n))
}

/// `match`の入れ子。
pub fn matches(n: usize) -> Source {
    in_main(&nested("match 0 with | _ -> ", "1", "", n))
}

/// ラムダの入れ子。
pub fn lambdas(n: usize) -> Source {
    let heads: String = (0..n).map(|i| format!("fn a{i} -> ")).collect();
    in_main(&format!("{heads}1"))
}

/// `use`の列。1つの`use`は、残りの文を本体に持つラムダと呼び出しになるので、書いた数だけ入れ子が深くなる。
pub fn uses(n: usize) -> Source {
    let mut text =
        "cont : (Int -> <e> Int) -> <e> Int\ncont k = k 1\n\ng : Unit -> Int\ng () =\n".to_string();
    for i in 0..n {
        writeln!(text, "  use a{i} <- cont").unwrap();
    }
    text.push_str("  1\n\nmain : Unit -> <IO> Unit\nmain () = println (show (g ()))\n");
    program(text)
}

/// `var`の文の列。1つの`var`は残りの文を本体に持つ`handle`になるので、`use`と同じく書いた数だけ深くなる。
pub fn var_block(n: usize) -> Source {
    let mut text = "g : Unit -> Int\ng () =\n  var a0 = 0\n".to_string();
    for i in 1..n {
        writeln!(text, "  var a{i} = a{}", i - 1).unwrap();
    }
    writeln!(text, "  a{}", n - 1).unwrap();
    text.push_str("\nmain : Unit -> <IO> Unit\nmain () = println (show (g ()))\n");
    program(text)
}

/// `var`と`use`の文を交互に並べる。2種類の入れ子が重なっても、数えは1つの列である。
pub fn var_use_mix(n: usize) -> Source {
    let mut text =
        "cont : (Int -> <e> Int) -> <e> Int\ncont k = k 1\n\ng : Unit -> Int\ng () =\n".to_string();
    let mut last = "0".to_string();
    for i in 0..n {
        if i % 2 == 0 {
            writeln!(text, "  var a{i} = {last}").unwrap();
        } else {
            writeln!(text, "  use a{i} <- cont").unwrap();
        }
        last = format!("a{i}");
    }
    writeln!(text, "  {last}").unwrap();
    text.push_str("\nmain : Unit -> <IO> Unit\nmain () = println (show (g ()))\n");
    program(text)
}
