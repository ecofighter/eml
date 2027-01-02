//! 領域の決め方が文の順によらないこと (docs/spec/types.mdの「推論」)。待たずに含める呼び出しと、待つ呼び出しと、型を等しく
//! するだけの呼び出しを1つの本体に混ぜ、すべての順に並べ替える。

use eml_test_support::{check, run};

const HEAD: &str = "\
import std.Arena (NewArena (..), Ref, Heap, finish, ref, get)

lazy : List (Ref x Int) -> Ref y Int -> Unit -> <Heap x, Heap y> Int
lazy cells r () = get r

same : List (Ref h Int) -> Ref h Int -> Int
same cells r = 1

runWith : (Unit -> <Heap x | e> Int) -> List (Ref x Int) -> <Heap x | e> Int
runWith f cells = f ()

quiet : List (Ref x Int) -> (Unit -> <Heap x | e> Int) -> <e> Int
quiet cells f = 7

hold : (Unit -> <e> Int) -> (Unit -> <e> Int)
hold f = f

eq : a -> a -> Int
eq x y = 2

closed : (Unit -> <Heap x> Int) -> List (Ref x Int) -> <Heap x> Int
closed f cells = f ()

effect Want a where
  want : Unit -> a

asks : Ref h Int -> Unit -> <Heap h, Want (List (Ref h Int))> Int
asks r () = match want () with
  | [] -> get r
  | s :: _ -> get s

mute : (Unit -> <Heap x, Want (List (Ref x Int)) | e> Int) -> (Unit -> <e> Int)
mute f = fn () -> 3
";

/// 並べ替える本体。`fixed`は先頭に置く文、`moved`は並べ替える文である。
struct Case {
    row: &'static str,
    fixed: &'static [&'static str],
    moved: &'static [&'static str],
    result: &'static str,
}

fn orders<T: Copy>(items: &[T]) -> Vec<Vec<T>> {
    if items.is_empty() {
        return vec![Vec::new()];
    }
    (0..items.len())
        .flat_map(|first| {
            let mut rest = items.to_vec();
            let head = rest.remove(first);
            orders(&rest).into_iter().map(move |mut order| {
                order.insert(0, head);
                order
            })
        })
        .collect()
}

/// すべての順の関数を1つに並べたプログラムと、順の数。
fn program(case: &Case) -> (String, usize) {
    let orders = orders(case.moved);
    let mut text = HEAD.to_string();
    let mut main = "\nmain : Unit -> <IO, Panic> Unit\nmain () =\n".to_string();
    for (at, order) in orders.iter().enumerate() {
        let lines: String = (case.fixed.iter().chain(order))
            .map(|line| format!("  let {line}\n"))
            .collect();
        text += &format!(
            "\nuse{at} : Ref h Int -> Ref g Int -> <{}> Int\nuse{at} r s =\n{lines}  {}\n",
            case.row, case.result
        );
        main += &format!(
            "  let New a = Arena.new ()\n  println (show (finish a (fn rg -> use{at} (ref rg 1) (ref rg 2))))\n"
        );
    }
    (text + &main, orders.len())
}

#[test]
fn every_order_of_the_statements_runs_alike() {
    let cases = [
        (
            Case {
                row: "Heap h, Heap g, Panic",
                fixed: &["cells = []", "k = lazy cells r"],
                moved: &["n = runWith k cells", "u = same cells s", "m = k ()"],
                result: "n + u + m",
            },
            "3",
        ),
        (
            Case {
                row: "Heap h, Heap g, Panic",
                fixed: &[
                    "cells = []",
                    "k = lazy cells r",
                    "j = hold (fn () -> get s + k ())",
                ],
                moved: &[
                    "n = runWith j cells",
                    "u = same cells s",
                    "m = eq j k",
                    "w = j ()",
                ],
                result: "n + u + m + w",
            },
            "9",
        ),
        (
            Case {
                row: "Heap h, Panic",
                fixed: &["cells = []", "k = lazy cells r"],
                moved: &["n = quiet cells k", "u = same cells r", "m = k ()"],
                result: "n + u + m",
            },
            "9",
        ),
        (
            Case {
                row: "Heap h, Panic",
                fixed: &["cells = []", "k = lazy cells r", "j = hold (fn () -> k ())"],
                moved: &[
                    "n = quiet cells j",
                    "u = same cells r",
                    "m = eq j k",
                    "w = runWith k cells",
                ],
                result: "n + u + m + w",
            },
            "11",
        ),
        (
            Case {
                row: "Panic",
                fixed: &["cells = []", "k = lazy cells r", "j = hold (fn () -> k ())"],
                moved: &["n = quiet cells j", "u = same cells r", "m = eq j k"],
                result: "n + u + m",
            },
            "10",
        ),
        // `quiet`の`x`を名指す値はないので空の領域で、`k`の領域は`e`に入る
        (
            Case {
                row: "Heap h, Heap g, Panic",
                fixed: &["cells = []", "k = lazy cells r"],
                moved: &["n = runWith k cells", "u = quiet cells k", "m = k ()"],
                result: "n + u + m",
            },
            "9",
        ),
        // `mute`の`x`を決める`Want`は、`f`のrow変数を通って、本体の終わりに届く
        (
            Case {
                row: "Panic",
                fixed: &["apply = fn f -> mute (fn () -> f ()) ()"],
                moved: &[
                    "n = apply (asks r)",
                    "u = apply (fn () -> asks r ())",
                    "m = eq apply apply",
                ],
                result: "n + u + m",
            },
            "8",
        ),
    ];
    for (case, output) in cases {
        let (text, orders) = program(&case);
        let (out, result) = run(&text);
        assert_eq!(result, Ok(()));
        assert_eq!(out.lines().collect::<Vec<_>>(), vec![output; orders]);
    }
}

/// `x`が名指す領域のほかに引数が使う領域は、エフェクトのないrowに入らない。`x`を名指す値がなければ、`x`は空の
/// 領域で、伸びないrowに足りない領域を呼び出しで断る。
#[test]
fn every_order_of_the_statements_is_refused_alike() {
    let outside = Case {
        row: "Panic",
        fixed: &[
            "cells = []",
            "k = lazy cells r",
            "j = hold (fn () -> get s + k ())",
        ],
        moved: &["n = quiet cells j", "u = same cells r", "m = eq j k"],
        result: "n + u + m",
    };
    let undecided = Case {
        row: "Heap h, Heap g, Panic",
        fixed: &["cells = []", "k = lazy cells r"],
        moved: &["n = runWith k cells", "u = closed k cells", "m = k ()"],
        result: "n + u + m",
    };
    for (case, code) in [(outside, "E2002"), (undecided, "E2027")] {
        let (text, orders) = program(&case);
        let checked = check(&text);
        let codes: Vec<String> = (checked.diagnostics.iter())
            .map(|diagnostic| diagnostic.code.to_string())
            .collect();
        assert_eq!(codes, vec![code; orders]);
    }
}

/// 領域かrow変数が、`Arena`を開く前の値の型にあっても、文の順もラベルの順も答えを変えない。
#[test]
fn a_region_stays_in_its_scope_in_every_order() {
    const SCOPED: &str = "\
pick : List (Ref x Int) -> Ref y Int -> (Unit -> <Heap x, Heap y, Panic> Int) -> <Heap x, Heap y, Panic> Int
pick cells _ f = f ()

pickTurned : List (Ref x Int) -> Ref y Int -> (Unit -> <Heap y, Heap x, Panic> Int) -> <Heap y, Heap x, Panic> Int
pickTurned cells _ f = f ()

data Box <e> = Box (Unit -> <e> Int)

boxed : Ref x Int -> (Unit -> <Heap x, Panic | e> Int) -> Box <Panic | e>
boxed _ f = Box (fn () -> 1)

beside : Box <e> -> Ref y Int -> (Unit -> <Heap y | e> Int) -> <Heap y | e> Int
beside box _ f = f ()
";
    let moved = [
        "a = pick cells s (fn () -> get s)",
        "b = pickTurned [r] s (fn () -> get s + get r)",
        "c = beside box s (fn () -> get s + 1)",
        "d = same cells r",
    ];
    for count in [3, 4] {
        let orders = orders(&moved[..count]);
        let mut text = format!("{HEAD}\n{SCOPED}");
        let mut main = "\nmain : Unit -> <IO, Panic> Unit\nmain () =\n".to_string();
        for (at, order) in orders.iter().enumerate() {
            let lines: String = (order.iter())
                .map(|line| format!("    let {line}\n"))
                .collect();
            text += &format!(
                "\nuse{at} : Ref h Int -> <Heap h, Panic> Int\nuse{at} r =\n  let cells = []\n  let box = boxed r (fn () -> get r)\n  let New own = Arena.new ()\n  finish own (fn rg ->\n    let s = ref rg 2\n{lines}    a + b + c)\n"
            );
            main += &format!(
                "  let New a = Arena.new ()\n  println (show (finish a (fn rg -> use{at} (ref rg 5))))\n"
            );
        }
        let (out, result) = run(&(text + &main));
        assert_eq!(result, Ok(()));
        assert_eq!(out.lines().collect::<Vec<_>>(), vec!["12"; orders.len()]);
    }
}

/// ふつうのエフェクトのラベルは領域を名指す。同じエフェクトのラベルが2つあれば、初めのラベル、つまり内側のhandlerと対になり、
/// 合わなければ断る。どれも文の順によらない。
#[test]
fn an_ordinary_label_names_a_region_in_every_order() {
    const ASK: &str = "\
effect Ask a where
  ask : Unit -> a

viaAsk : (Unit -> <Ask (Ref x Int), Heap x> Int) -> <Ask (Ref x Int), Heap x> Int
viaAsk f = f ()

one : Option (Ref x Int) -> (Unit -> <Ask (Ref x Int), Heap x> Int) -> <Ask (Ref x Int), Heap x> Int
one _ f = f ()
";
    let cases: [(&[&str], Result<&str, &str>); 6] = [
        (&["n = viaAsk (fn () -> get r)"], Ok("7")),
        (&["n = viaAsk (fn () -> get (ask ()))"], Ok("7")),
        (&["n = one None (fn () -> get r)"], Ok("7")),
        (&["n = one None (fn () -> get s)"], Err("E2002")),
        (&["n = one (Some s) (fn () -> get s)"], Err("E2001")),
        (&["k = hold (fn () -> get (ask ()))", "n = k ()"], Ok("7")),
    ];
    for (probe, expected) in cases {
        let mut moved = vec![
            "v = get (ask ())",
            "u = same [r] (ask ())",
            "w = quiet [s] (fn () -> get s)",
        ];
        let last = probe[probe.len() - 1];
        moved.push(last);
        let fixed = &probe[..probe.len() - 1];
        let orders = orders(&moved);
        let mut text = format!("{HEAD}\n{ASK}");
        let mut main = "\nmain : Unit -> <IO, Panic> Unit\nmain () =\n".to_string();
        for (at, order) in orders.iter().enumerate() {
            let lines: String = (fixed.iter().chain(order))
                .map(|line| format!("  let {line}\n"))
                .collect();
            text += &format!(
                "\nuse{at} : Ref h Int -> Ref g Int -> <Ask (Ref h Int), Ask (Ref g Int), Heap h, Heap g, Panic> Int\nuse{at} r s =\n{lines}  v + u + n + w - 3\n\ntop{at} : Ref h Int -> Ref g Int -> <Heap h, Heap g, Panic> Int\ntop{at} r s = handle (handle use{at} r s with\n  | fn ask () -> r) with\n  | fn ask () -> s\n"
            );
            main += &format!(
                "  let New a = Arena.new ()\n  println (show (finish a (fn rg -> top{at} (ref rg 1) (ref rg 2))))\n"
            );
        }
        text += &main;
        match expected {
            Ok(output) => {
                let (out, result) = run(&text);
                assert_eq!(result, Ok(()), "{probe:?}");
                assert_eq!(out.lines().collect::<Vec<_>>(), vec![output; orders.len()]);
            }
            Err(code) => {
                let codes: Vec<String> = (check(&text).diagnostics.iter())
                    .map(|diagnostic| diagnostic.code.to_string())
                    .collect();
                assert_eq!(codes, vec![code; orders.len()], "{probe:?}");
            }
        }
    }
}
