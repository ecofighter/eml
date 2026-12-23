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
