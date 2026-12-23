//! 平らな形の生成器。大きさ`n`に比例して長くなるが、構文解析の入れ子の数えには掛からない
//! (docs/implementation/testing.mdの「深さのコーパス」)。

use std::fmt::Write as _;

use super::{Source, program};

/// 大きさによらない土台。`n`は読まない。
pub fn hello(_: usize) -> Source {
    program("main : Unit -> <IO> Unit\nmain () = println \"hello\"\n".to_string())
}

/// どの関数も`main`が呼ぶので、下ろしとLIRのパスが全部を歩く。関数を呼び合う列にしないのは、最適化が列を
/// まとめて1つの関数にし、長さの2乗の量を使うためである。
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
