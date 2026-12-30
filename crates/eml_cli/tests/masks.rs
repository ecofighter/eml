//! 特殊化で消えるhandlerと`mask`の組。関数の値を呼ぶ関数を、同じエフェクトを重ねたhandlerの下で動かし、操作が届いた
//! handlerの番号を、rowの意味から決まる番号と比べる。同じプログラムを`optimize`を飛ばしても流し、出力を比べる
//! (docs/spec/core-ir.mdの「`mask`の項目の除去」)。

use std::fmt::Write;

use eml_core_ir::{Pass, optimize};
use eml_test_support::core_until;

use crate::common::core_output;

/// S、Tは再開する操作だけ、Nは`never`の操作だけ、Mは両方を持つ。
const HEAD: &str = "\
effect S where
  s : Unit -> Unit

effect T where
  t : Unit -> Unit

effect N where
  never n : Unit -> a

effect M where
  never m : Unit -> a
  ask : Unit -> Unit

";

/// エフェクト`label`のhandlerの節。届いたら`id`を印字する。
fn clauses(label: char, id: usize, control: bool) -> String {
    let resuming = |name: &str| {
        if control {
            format!("    | ctl {name} () k ->\n        println \"{id}\"\n        k ()\n")
        } else {
            format!("    | fn {name} () -> println \"{id}\"\n")
        }
    };
    let never = |name: &str| format!("    | ctl {name} () -> println \"{id}\"\n");
    match label {
        'S' => resuming("s"),
        'T' => resuming("t"),
        'N' => never("n"),
        'M' => never("m") + &resuming("ask"),
        _ => unreachable!("an effect of `HEAD`"),
    }
}

fn row(labels: &str) -> String {
    if labels.is_empty() {
        return "<e>".to_string();
    }
    let labels: Vec<String> = labels.chars().map(String::from).collect();
    format!("<{} | e>", labels.join(", "))
}

/// どの組も1つのプログラムにまとめ、そのソースと、組ごとの行を返す。
fn program() -> (String, String) {
    let mut functions = String::new();
    let mut main = String::from("main : Unit -> <IO, Panic> Unit\nmain () =\n");
    let mut expected = String::new();
    let mut case = 0;
    // 呼び出しの`mask`が残すラベルと飛ばすラベル
    for (index, (kept, skipped)) in [
        ("", "S"),
        ("", "SS"),
        ("S", "S"),
        ("S", "TS"),
        ("N", "N"),
        ("", "M"),
        ("M", "MS"),
        ("", "TM"),
    ]
    .into_iter()
    .enumerate()
    {
        let own = format!("{kept}{skipped}");
        write!(
            functions,
            "g{index} : (Unit -> {inner} Unit) -> {outer} Unit
g{index} p = p ()

deep{index} : (Unit -> {inner} Unit) -> {outer} Unit
deep{index} p =
  g{index} p
  g{index} (fn () -> p ())

",
            inner = row(kept),
            outer = row(&own),
        )
        .unwrap();
        for (name, times, outside) in [("g", 1, ""), ("deep", 2, "S")] {
            let labels: Vec<char> = own.chars().chain(outside.chars()).collect();
            let visible: Vec<usize> = (0..kept.len()).chain(own.len()..labels.len()).collect();
            // 関数の値が行う操作と、それが届くhandler。同じエフェクトなら、見える最も内側のhandlerに届く
            let mut calls: Vec<(&str, Option<usize>)> = vec![("()", None)];
            for (label, operations) in [
                ('S', &["s ()"][..]),
                ('M', &["ask ()", "m ()"]),
                ('N', &["n ()"]),
            ] {
                if let Some(&at) = visible.iter().find(|&&at| labels[at] == label) {
                    calls.extend(operations.iter().map(|&operation| (operation, Some(at))));
                }
            }
            for (operation, target) in calls {
                // 節の2つの形は、組の番号で替える
                let control = case % 2 == 1;
                let mut call = format!("{name}{index} (fn () -> {operation})");
                for (id, &label) in labels.iter().enumerate() {
                    write!(
                        main,
                        "  let r{case}x{id} = fn () -> handle {call} with\n{}",
                        clauses(label, id, control)
                    )
                    .unwrap();
                    call = format!("r{case}x{id} ()");
                }
                write!(main, "  {call}\n  println \"case {case}\"\n").unwrap();
                if let Some(id) = target {
                    // 中断は残りの呼び出しを捨てる
                    let aborts = matches!(operation, "m ()" | "n ()");
                    let reached = if aborts { 1 } else { times };
                    expected.push_str(&format!("{id}\n").repeat(reached));
                }
                writeln!(expected, "case {case}").unwrap();
                case += 1;
            }
        }
    }
    (format!("{HEAD}{functions}{main}"), expected)
}

#[test]
fn an_operation_reaches_the_handler_its_row_names() {
    let (text, expected) = program();
    let translated = core_until(&text, Pass::Translate);
    let mut optimized = translated.clone();
    optimize(&mut optimized);
    assert_eq!(core_output(translated), expected, "without optimize");
    assert_eq!(core_output(optimized), expected, "with optimize");
}
