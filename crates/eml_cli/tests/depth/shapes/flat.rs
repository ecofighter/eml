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

/// `var`を1つずつ持つ関数の列。`var`はそれぞれ自分のエフェクトの`handle`になるので、handlerへの特殊化はn個の
/// エフェクトのhandleを1回で特殊化する(docs/spec/core-ir.mdの「handler への特殊化」)。
pub fn var_fns(n: usize) -> Source {
    let mut text = String::new();
    for i in 0..n {
        writeln!(
            text,
            "f{i} : Int -> <Panic> Int\nf{i} x =\n  var a = x\n  a <- a + {i}\n  a\n"
        )
        .unwrap();
    }
    text.push_str("main : Unit -> <IO, Panic> Unit\nmain () =\n");
    for i in 0..n {
        writeln!(text, "  let _ = f{i} 0").unwrap();
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// `f{i} x = f{i-1} x`の鎖。融合は展開の深さの予算ごとに呼び出しを1つ残すので、どの関数のスコープの表も予算の
/// 深さで止まる(docs/spec/core-ir.mdの「融合が止まること」)。
pub fn call_chain(n: usize) -> Source {
    chain(n, "f0 : Int -> Int\nf0 x = x\n", "")
}

/// `n`個のフィールドのレコードを作る`mk`を、鎖の`n`個の関数がそれぞれ1回呼ぶ。フィールドの2つを射影するので、`mk`を
/// 展開すればレコードがそれぞれの関数に残り、コードが`n`の2乗になる(docs/spec/core-ir.mdの「インライン化」)。
pub fn wide_callee(n: usize) -> Source {
    let mut text = format!(
        "data R = | R {{ {} }}\n\nmk : Int -> R\nmk x = R {{ {} }}\n\n",
        joined(n, ", ", |k| format!("f{k} : Int")),
        joined(n, ", ", |k| format!("f{k} = x"))
    );
    writeln!(
        text,
        "get : R -> <Panic> Int\nget r = r.f0 + r.f{}\n\nu0 : Int -> <Panic> Int\nu0 x = get (mk x)\n",
        n - 1
    )
    .unwrap();
    for k in 1..n {
        writeln!(
            text,
            "u{k} : Int -> <Panic> Int\nu{k} x = u{} (get (mk x) + {k})\n",
            k - 1
        )
        .unwrap();
    }
    writeln!(
        text,
        "main : Unit -> <IO, Panic> Unit\nmain () = println (show (u{} 1))",
        n - 1
    )
    .unwrap();
    program(text)
}

/// `n`個の呼び出しを持ち、書き換えると`x`を返すだけになる`big`を、鎖の`n`個の関数がそれぞれ1回呼ぶ。`big`が消した文の
/// 変数とスコープを表に残すと、展開のたびにその表をたどり、手間が`n`の2乗になる(docs/spec/core-ir.mdの「融合」)。
pub fn shrunk_callee(n: usize) -> Source {
    let mut text =
        "idf : Int -> Int\nidf x = x\n\nbig : Int -> Int\nbig x =\n  let a0 = idf x\n".to_string();
    for k in 1..n {
        writeln!(text, "  let a{k} = idf a{}", k - 1).unwrap();
    }
    writeln!(
        text,
        "  a{}\n\nu0 : Int -> <Panic> Int\nu0 x = big x\n",
        n - 1
    )
    .unwrap();
    for k in 1..n {
        writeln!(
            text,
            "u{k} : Int -> <Panic> Int\nu{k} x = u{} (big x + {k})\n",
            k - 1
        )
        .unwrap();
    }
    writeln!(
        text,
        "main : Unit -> <IO, Panic> Unit\nmain () = println (show (u{} 1))",
        n - 1
    )
    .unwrap();
    program(text)
}

/// `n`文の節`head`が受ける操作を、鎖の`n`個の関数がそれぞれ1回起こす。節の本体を`perform`の地点ごとに写すと、コードが
/// `n`の2乗になる(docs/spec/core-ir.mdの「handler の節の形」)。
fn long_clause(n: usize, head: &str, last: &str) -> Source {
    let mut text =
        "effect E where\n  op : Int -> Int\n\nu0 : Int -> <E, Panic> Int\nu0 k = op k\n\n"
            .to_string();
    for k in 1..n {
        writeln!(
            text,
            "u{k} : Int -> <E, Panic> Int\nu{k} k = u{} (op k + {k})\n",
            k - 1
        )
        .unwrap();
    }
    write!(
        text,
        "main : Unit -> <IO, Panic> Unit\nmain () =\n  let r = handle u{} 1 with\n    | {head} ->\n      let y0 = x + 1\n",
        n - 1
    )
    .unwrap();
    for k in 1..n {
        writeln!(text, "      let y{k} = y{} + x", k - 1).unwrap();
    }
    writeln!(text, "      {last}\n  println (show r)").unwrap();
    program(text)
}

/// すぐに再開する大きい節。どの地点も1つの関数`<g>{r}`を呼ぶ。
pub fn shared_clause(n: usize) -> Source {
    long_clause(n, "fn op x", &format!("y{} % 7", n - 1))
}

/// `k`を末尾でなく呼ぶ大きい節。どの地点も節の関数そのものを呼ぶ。
pub fn shared_ctl_clause(n: usize) -> Source {
    long_clause(n, "ctl op x k", &format!("k (y{} % 7) + 1", n - 1))
}

/// `n`個のエフェクトのhandlerを関数ごとに1つずつ設ける鎖。どの節も1つ外側のエフェクトの操作を起こすので、鎖の底の
/// `perform`は、特殊化するたびに1つ外側のhandler宛てになる。どのhandlerの経路も、それより内側の関数すべてである。
pub fn handler_layers(n: usize) -> Source {
    let mut text = joined(n, "", |k| {
        format!("effect E{k} where\n  op{k} : Int -> Int\n\n")
    });
    for k in 0..n {
        let (label, outer, value) = match k {
            0 => (String::new(), String::new(), "x".to_string()),
            _ => (
                format!(", E{}", k - 1),
                format!("E{} | ", k - 1),
                format!("(op{} x)", k - 1),
            ),
        };
        writeln!(
            text,
            "run{k} : (Unit -> <E{k}{label} | e> Int) -> <{outer}e> Int\nrun{k} action =\n  handle action () with\n    | ctl op{k} x k -> k {value}\n"
        )
        .unwrap();
        let body = match k + 1 {
            next if next == n => format!("op{k} 1"),
            next => format!("run{next} g{next}"),
        };
        writeln!(text, "g{k} : Unit -> <E{k}> Int\ng{k} () = {body}\n").unwrap();
    }
    text.push_str("main : Unit -> <IO> Unit\nmain () = println (show (run0 g0))\n");
    program(text)
}

/// 鎖の`n`個の関数がそれぞれ自分の操作を1回起こす、`n`個の操作のエフェクトを、すぐに再開する節のhandlerと、`k`を末尾で
/// なく呼ぶ節のhandlerで受ける。経路の関数の複製ごとに節を数えると、手間が`n`の2乗になる。
pub fn handler_ops(n: usize) -> Source {
    let mut text = format!(
        "effect E where\n{}\nu0 : Int -> <E, Panic> Int\nu0 k = op0 k\n\n",
        joined(n, "", |k| format!("  op{k} : Int -> Int\n"))
    );
    for k in 1..n {
        writeln!(
            text,
            "u{k} : Int -> <E, Panic> Int\nu{k} k = u{} (op{k} k)\n",
            k - 1
        )
        .unwrap();
    }
    writeln!(
        text,
        "main : Unit -> <IO, Panic> Unit\nmain () =\n  let r = handle u{} 1 with\n{}  let s = handle u{} 1 with\n{}  println (show (r + s))",
        n - 1,
        joined(n, "", |k| format!("    | fn op{k} x -> x + {k}\n")),
        n - 1,
        joined(n, "", |k| format!("    | ctl op{k} x k -> k (x + {k}) + 1\n"))
    )
    .unwrap();
    program(text)
}

/// 既知の閉包と`n`個の整数を持つレコードを、`main`が`n`回渡す。レコードを引数に開くと、呼び出しごとにフィールドを
/// 並べるので、コードが`n`の2乗になる(docs/spec/core-ir.mdの「`con`の値の形についての特殊化」)。
pub fn known_record(n: usize) -> Source {
    let mut text = format!(
        "data R = | R {{ g : Int -> Int, {} }}\n\nloop : R -> Int -> <Panic> Int\nloop r k = if k == 0 then r.f0 else loop r (k - 1) + r.g k\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let r = R {{ g = fn x -> x, {} }}\n",
        joined(n, ", ", |k| format!("f{k} : Int")),
        joined(n, ", ", |k| format!("f{k} = {k}"))
    );
    for k in 0..n {
        writeln!(text, "  let x{k} = loop r {}", k % 5).unwrap();
    }
    writeln!(text, "  println (show (x0 + x{}))", n - 1).unwrap();
    program(text)
}

/// `n`個の変数を束縛する`main`の先頭。変数をどれも同じ値の別名にするのは、違う値にすると、`main`で同時に生きる
/// 分の、レジスタ割り当ての手間が混ざるためである。
fn captured(n: usize) -> String {
    let mut text = "base : Int -> <Panic> Int\nbase k = if k == 0 then 1 else base (k - 1) * 3 % 7\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let b = base 3\n".to_string();
    for k in 0..n {
        writeln!(text, "  let c{k} = b").unwrap();
    }
    text
}

/// `n`個の変数を捕まえるローカル関数を、`n`回呼ぶ。呼び出しごとに変数を並べると、コードが`n`の2乗になる
/// (docs/spec/core-ir.mdの「ローカル関数の持ち上げ」)。
pub fn local_captures(n: usize) -> Source {
    let mut text = captured(n);
    text.push_str("  let g x =\n    let y0 = x + c0\n");
    for k in 1..n {
        writeln!(text, "    let y{k} = y{} + c{k}", k - 1).unwrap();
    }
    writeln!(text, "    y{}", n - 1).unwrap();
    for k in 0..n {
        writeln!(text, "  let x{k} = g {}", k % 5).unwrap();
    }
    writeln!(text, "  println (show (x0 + x{}))", n - 1).unwrap();
    program(text)
}

/// 変数を1つずつ読む`n`個の関数が、互いを呼ぶ1つの組になる。どの関数も、組が捕まえる`n`個の変数を受ける。
pub fn group_captures(n: usize) -> Source {
    let mut text = captured(n);
    for k in 0..n {
        let head = if k == 0 { "let" } else { "and" };
        writeln!(
            text,
            "  {head} f{k} x = if x == 0 then c{k} else f{} (x - 1)",
            (k + 1) % n
        )
        .unwrap();
    }
    writeln!(text, "  println (show (f0 {}))", n + 3).unwrap();
    program(text)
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
/// 消したコードのスコープまで継ぐと、表が段ごとに2倍になる(docs/spec/core-ir.mdの「融合が止まること」)。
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

/// 括弧を`2n`個開いた中の文字列の穴で、括弧をさらに`2n`個開いて閉じる。外の括弧は次の行が閉じる。レイアウトの段はどの
/// 深さの括弧も積む。itemの位置に書くので、構文解析は行を読み飛ばし、入れ子の上限まで潜らない。`n`の4倍にするのは、
/// 積む物が小さく、`n`個ではRSSの増分が測りの揺れに埋もれるためである。
pub fn open_brackets(n: usize) -> Source {
    let open = "(".repeat(2 * n);
    let close = ")".repeat(2 * n);
    program(format!("= {open}\"\\{{{open}1{close}}}\"\n\n{MAIN_OK}"))
}

/// `n`個のフィールドを持つレコードから、ないフィールドを`n`回読む。どの誤りもフィールドの名前を並べる。
pub fn unknown_fields(n: usize) -> Source {
    let fields = joined(n, ", ", |k| format!("a{k} : Int"));
    let mut text = format!("data R = | R {{ {fields} }}\n\nf : R -> Int\nf r =\n");
    for k in 0..n {
        writeln!(text, "  let _ = r.z{k}").unwrap();
    }
    text.push_str("  0\n\n");
    text.push_str(MAIN_OK);
    program(text)
}

/// `n`個の操作を持つエフェクトの、節を1つだけ書いた`n`個のhandler。どの誤りも残りの操作の名前と節の例を並べる。
pub fn missing_clauses(n: usize) -> Source {
    let mut text = "effect E where\n".to_string();
    for k in 0..n {
        writeln!(text, "  op{k} : Unit -> Int").unwrap();
    }
    for k in 0..n {
        writeln!(
            text,
            "\nf{k} : (Unit -> <E> Int) -> Int\nf{k} g = handle g () with\n  | fn op{k} () -> 0"
        )
        .unwrap();
    }
    text.push('\n');
    text.push_str(MAIN_OK);
    program(text)
}

/// 上位クラスの鎖の`n`個のクラスが、どれも先頭のクラスも上位に持つ。長さの違う`n`個の循環ができる。
pub fn superclass_cycles(n: usize) -> Source {
    let mut text = String::new();
    for k in 0..n {
        let next = if k + 1 < n {
            format!("(C{} a, C0 a)", k + 1)
        } else {
            "C0 a".to_string()
        };
        writeln!(text, "class {next} => C{k} a where\n  m{k} : a -> Int\n").unwrap();
    }
    text.push_str(MAIN_OK);
    program(text)
}

/// `n`個の要素を持つリストのリテラルを`main`で使う。
pub fn list_literal(n: usize) -> Source {
    let elements: Vec<String> = (0..n).map(|i| i.to_string()).collect();
    program(format!(
        "import std.List\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let xs = [{}]\n  println (show (List.length xs))\n",
        elements.join(", ")
    ))
}

/// `n`個のリテラルの腕を持つ`match`。
pub fn match_arms(n: usize) -> Source {
    let mut text = "pick : Int -> Int\npick n =\n  match n with\n".to_string();
    for i in 0..n {
        writeln!(text, "    | {i} -> {}", i + 1).unwrap();
    }
    text.push_str("    | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (pick 99))\n");
    program(text)
}

/// 前の結果を次の呼び出しに渡す`let`を`n`個並べた`main`。
pub fn let_calls(n: usize) -> Source {
    let mut text = "f : Int -> <Panic> Int\nf x = x + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let x0 = f 0\n".to_string();
    for i in 1..n {
        writeln!(text, "  let x{i} = f x{}", i - 1).unwrap();
    }
    writeln!(text, "  println (show x{})", n - 1).unwrap();
    program(text)
}

/// `n`個のコンストラクタを持つ`data`と、その値を調べる`match`。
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
pub fn tuple_wide(n: usize) -> Source {
    let elements = vec!["x"; n].join(", ");
    program(format!(
        "import std.List\n\nf : Int -> <Panic> Int\nf x = if x < 0 then f (x + 1) else x\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let x = f 0\n  println (show (List.length [({elements})]))\n"
    ))
}

/// `n`個のコンストラクタを持つdata型。引数のない`n - 1`個の後に、最後のタグを持つ`Z Int Int`を置く。値は再帰を
/// 通して作る。定数の値だと最適化で配置が残らないためである。
pub fn constructors_limit(n: usize) -> Source {
    let mut text = "data T =\n".to_string();
    for i in 1..n {
        writeln!(text, "  | C{i}").unwrap();
    }
    text.push_str(
        "  | Z Int Int\n\nmake : Int -> <Panic> T\nmake n = if n > 0 then make (n - 1) else Z 1 2\n\nf : T -> <Panic> Int\nf t = match t with\n  | Z a b -> a + b\n  | _ -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f (make 3)))\n",
    );
    program(text)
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
fn data_links(n: usize, ascending: bool, body: fn(usize) -> String, use_top: bool) -> Source {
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
    ($($(#[$doc:meta])* $name:ident => ($ascending:expr, $body:expr, $use_top:expr),)*) => {
        $(
            $(#[$doc])*
            pub fn $name(n: usize) -> Source {
                data_links(n, $ascending, $body, $use_top)
            }
        )*
    };
}

data_chains! {
    /// フィールドが1つの`data`を昇る順に並べた鎖と、その先頭の型を署名に持つ関数。
    data_chain_one_asc_use => (true, one_field, true),
    /// `data_chain_one_asc_use`から、先頭の型を使う関数を除く。
    data_chain_one_asc_nouse => (true, one_field, false),
    /// フィールドが1つの`data`を`n + 1`個、降りる順に並べた鎖と、その先頭の型を署名に持つ関数。
    data_chain => (false, one_field, true),
    /// `data_chain`から、先頭の型を使う関数を除く。
    data_chain_one_desc_nouse => (false, one_field, false),
    /// 各段が前の段を2つのフィールドに持つ鎖。
    data_chain_two_use => (false, two_fields, true),
    /// `data_chain_two_use`から、先頭の型を使う関数を除く。
    data_chain_two_nouse => (false, two_fields, false),
    /// 各段が前の段をレコードのフィールドに持つ鎖。
    data_chain_record_use => (false, record_field, true),
    /// `data_chain_record_use`から、先頭の型を使う関数を除く。
    data_chain_record_nouse => (false, record_field, false),
}

/// `data`の鎖で、元の`W0`だけが`once`の関数を持つ形。`Lin`の印が鎖を1段ずつ伝わるので、`data_kinds`が不動点を
/// 求める順が量に出る。
fn kind_chain(n: usize, ascending: bool, mut text: String) -> Source {
    for i in 0..=n {
        let k = if ascending { i } else { n - i };
        let body = if k == 0 {
            "W0 (once Int -> Int)".to_string()
        } else {
            one_field(k)
        };
        writeln!(text, "data W{k} =\n  | {body}\n").unwrap();
    }
    text.push_str("main : Unit -> <IO> Unit\nmain () = println \"ok\"\n");
    program(text)
}

/// 使う側から降りる順に宣言する。
pub fn kind_desc(n: usize) -> Source {
    kind_chain(n, false, String::new())
}

/// 元から昇る順に宣言する。
pub fn kind_asc(n: usize) -> Source {
    kind_chain(n, true, String::new())
}

/// `kind_desc`の鎖の前に、鎖のすべての型をフィールドに持つ`data`を置く。鎖の値が1段ずつ決まる順で全体を解くと、
/// この`data`を段ごとに計算し直して量が2乗になる。
pub fn kind_wide_desc(n: usize) -> Source {
    let mut head = "data H =\n  | H".to_string();
    for k in 1..=n {
        write!(head, " W{k}").unwrap();
    }
    head.push_str("\n\n");
    kind_chain(n, false, head)
}

/// 閉包を持つ箱を受ける関数の鎖。`main`が既知の閉包を入れた箱を`f0`に渡すので、融合は`f{k}`の箱の鍵の複製を
/// 書き換える途中で`f{k+1}`の複製を作り、写しの入れ子が鎖の長さだけ深くなる。
pub fn fuse_chain(n: usize) -> Source {
    fuse_calls(n, |k| k)
}

/// `fuse_chain`の鎖で、どの`f{k}`も自分でなく`f0`を呼び直す形。複製は書き換えている一番外側の複製を参照し、
/// 参照の輪が鎖の全体に広がる。
pub fn fuse_backref(n: usize) -> Source {
    fuse_calls(n, |_| 0)
}

/// `f{k}`が次の`f{k+1}`と`f{back(k)}`を呼ぶ鎖。
fn fuse_calls(n: usize, back: fn(usize) -> usize) -> Source {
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

/// `let v{k} = Box v{k-1}`の列。`v{n}`の型は深さnの`Box`の入れ子で、束縛のたびに前の値の型を下に持つ。`bad`なら
/// 最後に`v{n}`を`Int`として読み、E2001にする。
fn box_lets(n: usize, bad: bool) -> Source {
    let mut text = "data Box a =\n  | Box a\n\nmain : Unit -> <IO> Unit\nmain () =\n  let v0 = 0\n"
        .to_string();
    for k in 1..=n {
        writeln!(text, "  let v{k} = Box v{}", k - 1).unwrap();
    }
    if bad {
        writeln!(text, "  let bad : Int = v{n}").unwrap();
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// `let v{k} = Box v{k-1}`を`n`個並べる。
pub fn box_chain(n: usize) -> Source {
    box_lets(n, false)
}

/// `box_chain`の最後の値を`Int`として読む。
pub fn box_chain_err(n: usize) -> Source {
    box_lets(n, true)
}

/// `let p{k} = (p{k-1}, p{k-1})`の列。`p{n}`の型は深さnで、各段が下の段を2回使う。値を読むたびにKindの上限を
/// 求めるので、上限を覚えなければ読みごとに型の全体を歩く。`bad`なら最後に`p{n}`を`Int`として読み、E2001にする。
fn pairs(n: usize, bad: bool) -> Source {
    let mut text = "main : Unit -> <IO> Unit\nmain () =\n  let p0 = 0\n".to_string();
    for k in 1..=n {
        writeln!(text, "  let p{k} = (p{}, p{})", k - 1, k - 1).unwrap();
    }
    if bad {
        writeln!(text, "  let x : Int = p{n}").unwrap();
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// `let p{k} = (p{k-1}, p{k-1})`を`n`個並べる。各段の型が前の段を2回使う。
pub fn pair_chain(n: usize) -> Source {
    pairs(n, false)
}

/// `pair_chain`の最後の値を`Int`として読む。
pub fn pair_chain_err(n: usize) -> Source {
    pairs(n, true)
}

/// REPLの入力の列。入力は空行で分ける。最初の入力は`let p{n} =`で、本体は`pairs`と同じ`let`の列なので、束ねた
/// 値の型は深さnである。REPLはその型を閉じた形にして宣言の型にし、後の入力はその形を組み立てて使う。`bad`なら、
/// 次の入力でその値に`1`を足す。
fn repl_pairs(n: usize, bad: bool) -> Source {
    let mut text = format!("let p{n} =\n  let p0 = 0\n");
    for k in 1..=n {
        writeln!(text, "  let p{k} = (p{}, p{})", k - 1, k - 1).unwrap();
    }
    writeln!(text, "  p{n}").unwrap();
    if bad {
        writeln!(text, "\np{n} + 1").unwrap();
    }
    program(text)
}

/// 深さ`n`の型の値を束ねるREPLの`let`の入力。
pub fn repl_deep_type(n: usize) -> Source {
    repl_pairs(n, false)
}

/// `repl_deep_type`の入力の後で、その値に`1`を足す入力。
pub fn repl_deep_type_err(n: usize) -> Source {
    repl_pairs(n, true)
}

/// `Box`の`let`の列の最後の値で、`instance D a => D (Box a)`を深さnで使う。値を束ねるたびに、前の値の型を下に
/// 持つ型のKindの上限を求める。`bad`なら底の値を`String`にし、`D String`のinstanceがないので制約が解けない。
fn instances(n: usize, bad: bool) -> Source {
    let mut text = "class D a where\n  d : a -> Int\n\ndata Box a =\n  | Box a\n\ninstance D Int where\n  d x = 0\n\ninstance D a => D (Box a) where\n  d (Box x) = d x\n\nmain : Unit -> <IO> Unit\nmain () =\n".to_string();
    text.push_str(if bad {
        "  let v0 = \"s\"\n"
    } else {
        "  let v0 = 0\n"
    });
    for k in 1..=n {
        writeln!(text, "  let v{k} = Box v{}", k - 1).unwrap();
    }
    writeln!(text, "  println (show (d v{n}))").unwrap();
    program(text)
}

/// `Box`の`let`を`n`個並べ、その最後の値で`instance D a => D (Box a)`を深さ`n`で使う。
pub fn instance_chain(n: usize) -> Source {
    instances(n, false)
}

/// `instance_chain`の鎖の底を、`D`のインスタンスを持たない`String`にする。
pub fn instance_chain_err(n: usize) -> Source {
    instances(n, true)
}

/// `p{n}`の型は深さnで、各段が下の段を2回使う。`ident p{n}`のinstanceは名前の表示の上限を超える型引数を持つので、
/// translateがその型のハッシュで名前を作る(docs/spec/core-ir.mdの「変換の規則」)。
pub fn instance_name(n: usize) -> Source {
    let mut text =
        "ident : a -> a\nident x = x\n\nrun : Unit -> Int\nrun () =\n  let p0 = 1\n".to_string();
    for k in 1..=n {
        writeln!(text, "  let p{k} = (p{}, p{})", k - 1, k - 1).unwrap();
    }
    writeln!(text, "  let q = ident p{n}\n  0\n").unwrap();
    text.push_str("main : Unit -> <IO> Unit\nmain () = println (show (run ()))\n");
    program(text)
}

/// `let f{k} = f{k-1} ident`の列を`run`の中に書き、最後に`f{n}`を適用する。`generic`なら`run : a -> a`の中で
/// 引数に適用し、そうでなければ`run : Unit -> Int`の中で`5`に適用する。`f{n}`の型は部分を共有する深さnの型である。
fn ident_lets(n: usize, generic: bool) -> Source {
    let (signature, last, call) = if generic {
        ("run : a -> a\nrun x =", "x", "run 5")
    } else {
        ("run : Unit -> Int\nrun () =", "5", "run ()")
    };
    let mut text = format!("ident : a -> a\nident x = x\n\n{signature}\n  let f0 = ident\n");
    for k in 1..=n {
        writeln!(text, "  let f{k} = f{} ident", k - 1).unwrap();
    }
    writeln!(text, "  f{n} {last}\n").unwrap();
    writeln!(
        text,
        "main : Unit -> <IO> Unit\nmain () = println (show ({call}))"
    )
    .unwrap();
    program(text)
}

/// `run : Unit -> Int`の中に`let f{k} = f{k-1} ident`を`n`個並べ、最後に`f{n} 5`を返す。
pub fn ident_chain(n: usize) -> Source {
    ident_lets(n, false)
}

/// `ident_chain`の列を`run : a -> a`の中に置き、最後を`f{n} x`にする。
pub fn ident_chain_generic(n: usize) -> Source {
    ident_lets(n, true)
}

/// ラムダの中の`let y{k} = y{k-1} ident`の列。`y{n}`の型は深さnの矢印である。`bad`なら最後に`y{n}`を`Int`として
/// 読み、E2001にする。
fn ident_lambda(n: usize, bad: bool) -> Source {
    let mut text = "ident : a -> a\nident x = x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let g = fn u ->\n    let y0 = ident\n".to_string();
    for k in 1..=n {
        writeln!(text, "    let y{k} = y{} ident", k - 1).unwrap();
    }
    if bad {
        writeln!(text, "    let bad : Int = y{n}").unwrap();
    }
    text.push_str("    u\n  println (show (g 1))\n");
    program(text)
}

/// ラムダの中に`let y{k} = y{k-1} ident`を`n`個並べる。
pub fn ident_chain_lambda(n: usize) -> Source {
    ident_lambda(n, false)
}

/// `ident_chain_lambda`の最後の値を`Int`として読む。
pub fn ident_chain_lambda_err(n: usize) -> Source {
    ident_lambda(n, true)
}

/// 1つのラムダの中のn個の呼び出し。呼び出しのたびに、ラムダのrowの束縛の鎖の先を引く。
pub fn calls_in_lambda(n: usize) -> Source {
    let mut text =
        "f : Int -> Int\nf x = x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let g = fn x ->\n"
            .to_string();
    for k in 0..n {
        writeln!(text, "    let y{k} = f x").unwrap();
    }
    text.push_str("    x\n  println (show (g 1))\n");
    program(text)
}

/// 1つのローカル関数を`n`回呼んでから、関数の値として`n`回渡す。渡すたびに関数のrowの末尾が束縛され、前の`n`個の
/// 呼び出しの包含が、新しい末尾へ移る。
pub fn calls_then_values(n: usize) -> Source {
    let mut text = "same : (Int -> <e> Int) -> (Int -> <e> Int) -> Unit\nsame x y = ()\n\nmain : Unit -> <IO> Unit\nmain () =\n  let f = fn x -> x\n"
        .to_string();
    for k in 0..n {
        writeln!(text, "  let _ = f {k}").unwrap();
    }
    for _ in 0..n {
        writeln!(text, "  let _ = same f (fn x -> x)").unwrap();
    }
    text.push_str("  println (show (f 1))\n");
    program(text)
}

/// ガードを持つ`n`個のワイルドカードの腕を1つの`match`に並べる。どの腕のガードも、入りのブロックで計算できる比べになる。
pub fn guarded_arms(n: usize) -> Source {
    let mut text = "f : Int -> Int\nf m =\n  match m with\n".to_string();
    for i in 0..n {
        writeln!(text, "    | k when k == {i} -> {i}").unwrap();
    }
    text.push_str("    | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f 5))\n");
    program(text)
}

/// 以下は文法の繰り返しを覆う形である(docs/implementation/testing.mdの「深さのコーパス」)。多くの形は幅の広い値や
/// 関数を`main`から使わないので、幅はLIRに届かず、前端の歩きだけを測る。
const MAIN_OK: &str = "main : Unit -> <IO> Unit\nmain () = println \"ok\"\n";

/// 関数`n`個のタプルを`2n`回読む。読みが要素を広げれば、読みの数と幅の積の大きさの型ができる。`bad`なら最後に
/// タプルを`Int`として読み、E2001にする。
fn wide_fn(n: usize, bad: bool) -> Source {
    let mut text = "f : Int -> Int\nf x = x\n\nmain : Unit -> <IO> Unit\nmain () =\n".to_string();
    writeln!(text, "  let t = ({})", joined(n, ", ", |_| "f".to_string())).unwrap();
    for _ in 0..2 * n {
        text.push_str("  let _ = t\n");
    }
    if bad {
        text.push_str("  let bad : Int = t\n");
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// 関数`n`個のタプルを`2n`回読む`let`の列。
pub fn wide_fn_reads(n: usize) -> Source {
    wide_fn(n, false)
}

/// `wide_fn_reads`の後で、タプルを`Int`として読む。
pub fn wide_fn_reads_err(n: usize) -> Source {
    wide_fn(n, true)
}

/// `n`個の引数のラムダの中で、引数のタプルを`2n`回読む。ラムダの型はn段の矢印なので、幅でなく深さの形である。
/// `bad`なら最後にタプルを`Int`として読み、E2001にする。
fn wide_open(n: usize, bad: bool) -> Source {
    let mut text = "main : Unit -> <IO> Unit\nmain () =\n".to_string();
    writeln!(
        text,
        "  let g = fn {} ->",
        joined(n, " ", |i| format!("x{i}"))
    )
    .unwrap();
    writeln!(
        text,
        "    let t = ({})",
        joined(n, ", ", |i| format!("x{i}"))
    )
    .unwrap();
    for _ in 0..2 * n {
        text.push_str("    let _ = t\n");
    }
    if bad {
        text.push_str("    let bad : Int = t\n");
    }
    text.push_str("    0\n  println \"ok\"\n");
    program(text)
}

/// `n`個の引数のラムダの中で、引数のタプルを`2n`回読む`let`の列。
pub fn wide_open_reads(n: usize) -> Source {
    wide_open(n, false)
}

/// `wide_open_reads`の後で、タプルを`Int`として読む。
pub fn wide_open_reads_err(n: usize) -> Source {
    wide_open(n, true)
}

/// 共有の仕方が違う2つのタプルの型のDAGを単一化する。階ごとにm = √(n/8)個の写しを持ち、深さは4mなので、`let`は
/// およそn個である。`a`は2つ目の要素で、`b`は3つ目の要素で隣の写しを使う。組の数はmの2乗に階の数を掛けたものに
/// なるが、類で合わせれば節点の数に比例する。`bad`なら`b`の底を`String`にする。
fn mixed_sharing_with(n: usize, bad: bool) -> Source {
    let m = (((n / 8) as f64).sqrt() as usize).max(1);
    let depth = 4 * m;
    let mut text =
        "same : a -> a -> Bool\nsame _ _ = True\n\nmain : Unit -> <IO> Unit\nmain () =\n"
            .to_string();
    let b_bottom = if bad { "\"s\"" } else { "1" };
    for c in 0..m {
        writeln!(text, "  let a0_{c} = 1\n  let b0_{c} = {b_bottom}").unwrap();
    }
    for i in 1..=depth {
        let below = i - 1;
        for c in 0..m {
            let next = (c + 1) % m;
            writeln!(
                text,
                "  let a{i}_{c} = (a{below}_{c}, a{below}_{next}, a{below}_{c})\n  \
                 let b{i}_{c} = (b{below}_{c}, b{below}_{c}, b{below}_{next})"
            )
            .unwrap();
        }
    }
    writeln!(text, "  let _ = same a{depth}_0 b{depth}_0").unwrap();
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// 共有の仕方が違う2つのタプルの型のDAGを、およそ`n`個の`let`で作って単一化する。
pub fn mixed_sharing(n: usize) -> Source {
    mixed_sharing_with(n, false)
}

/// `mixed_sharing`の一方の底を`String`にする。
pub fn mixed_sharing_err(n: usize) -> Source {
    mixed_sharing_with(n, true)
}

/// `let f{i} = f{i-1} ident`の列を2本作り、対応する値をn回`pick`に渡す。`f{k}`の型は深さn − kの鎖で、呼び出しの
/// 結果の型は`f{k}`の型そのものなので、呼び出しが型引数に入った矢印の背骨を歩くと2乗の時間がかかる。`bad`なら最後に
/// `f{n}`を`Int`として読む。
fn two_chains_call_with(n: usize, bad: bool) -> Source {
    let mut text = "ident : a -> a\nident x = x\n\npick : a -> a -> a\npick x _ = x\n\n\
                    main : Unit -> <IO> Unit\nmain () =\n"
        .to_string();
    for name in ["f", "g"] {
        writeln!(text, "  let {name}0 = ident").unwrap();
        for i in 1..=n {
            writeln!(text, "  let {name}{i} = {name}{} ident", i - 1).unwrap();
        }
    }
    for k in 0..n {
        writeln!(text, "  let h{k} = pick f{k} g{k}").unwrap();
    }
    if bad {
        writeln!(text, "  let bad : Int = f{n}").unwrap();
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// `let f{i} = f{i-1} ident`を`n`個並べた列を2本作り、対応する値を順に`pick`に渡す。
pub fn two_chains_call(n: usize) -> Source {
    two_chains_call_with(n, false)
}

/// `two_chains_call`の後で、`f{n}`を`Int`として読む。呼び出しの結果の型は長い矢印の鎖である。
pub fn two_chains_call_err(n: usize) -> Source {
    two_chains_call_with(n, true)
}

/// `two_chains_call`と同じ2本の列で、対応する値を`if`の2つの枝で合わせる。持ち越しのパスは、枝ごとに生きている
/// 値の集合を写さずに歩く(docs/implementation/architecture.mdの「`eml_types`の内部」)。
fn two_chains_if_with(n: usize, bad: bool) -> Source {
    let mut text = "ident : a -> a\nident x = x\n\npick : a -> a -> a\npick x _ = x\n\n\
                    main : Unit -> <IO> Unit\nmain () =\n  let c = True\n"
        .to_string();
    for name in ["f", "g"] {
        writeln!(text, "  let {name}0 = ident").unwrap();
        for i in 1..=n {
            writeln!(text, "  let {name}{i} = {name}{} ident", i - 1).unwrap();
        }
    }
    for k in 0..n {
        writeln!(text, "  let h{k} = if c then f{k} else g{k}").unwrap();
    }
    if bad {
        writeln!(text, "  let bad : Int = f{n}").unwrap();
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// `two_chains_call`と同じ2本の列で、対応する値を`n`個の`if`の2つの枝で合わせる。
pub fn two_chains_if(n: usize) -> Source {
    two_chains_if_with(n, false)
}

/// `two_chains_if`の後で、`f{n}`を`Int`として読む。
pub fn two_chains_if_err(n: usize) -> Source {
    two_chains_if_with(n, true)
}

/// 括弧の`n`個の`if`を引数に持つ`ident`のカリー化した適用。どの`if`の値も最後の`apply`まで生きる。守りの大きさでは
/// `apply`の引数が`MAX_LIST`を超える。
pub fn branch_args(n: usize) -> Source {
    program(format!(
        "ident : a -> a\nident x = x\n\nrun : Bool -> Int\nrun b =\n  ident{} 5\n\nmain : Unit -> <IO> Unit\nmain () = println (show (run True))\n",
        " (if b then ident else ident)".repeat(n)
    ))
}

/// `n`個の値を`let`のパターンで分解し、そのフィールドを`n`個の`if`で順に読む。`P`は再帰するので箱で、分解は
/// `unpack`になり、`if`はどれも合流するブロックを作る。verifierは道ごとに分かっている構築子をn個持ち、どの
/// 合流にも渡す。
pub fn unpack_lets(n: usize) -> Source {
    let mut text = String::from(
        "data P =\n  | P String U\n\ndata U =\n  | S P\n  | N\n\n\
         mk : Int -> <Panic> P\nmk n = if n == 0 then P \"a\" N else P \"b\" (S (mk (n - 1)))\n\n\
         main : Unit -> <IO, Panic> Unit\nmain () =\n",
    );
    for i in 0..n {
        writeln!(text, "  let (P s{i} _) = mk {}", i % 3).unwrap();
    }
    text.push_str("  let h = \"\"\n");
    for k in 0..n {
        writeln!(text, "  let h = if s{k} == h then s{k} else h").unwrap();
    }
    text.push_str("  println h\n");
    program(text)
}

/// `n`個の箱を作り、同じ大きさの`con`を1つ置いてから、`n`個の箱を分解してフィールドを順に表示する。reuseのパスは、
/// どの箱の`release`も、使う文を越えずに`con`の前へ上げられないかを調べる。
pub fn early_con(n: usize) -> Source {
    let mut text = String::from(
        "data P =\n  | P String U\n\ndata U =\n  | S P\n  | N\n\n\
         mk : Int -> <Panic> P\nmk n = if n == 0 then P \"a\" N else P \"b\" (S (mk (n - 1)))\n\n\
         keep : P -> <Panic> Int\nkeep p = match p with\n  | P _ N -> 1\n  | P _ (S q) -> keep q\n\n\
         main : Unit -> <IO, Panic> Unit\nmain () =\n",
    );
    for i in 0..n {
        writeln!(text, "  let p{i} = mk {}", i % 3).unwrap();
    }
    text.push_str("  let c = P \"x\" N\n");
    for i in 0..n {
        writeln!(text, "  let (P s{i} _) = p{i}").unwrap();
    }
    for i in 0..n {
        writeln!(text, "  println s{i}").unwrap();
    }
    text.push_str("  println (show (keep c))\n");
    program(text)
}

/// `n`個の値を`let`のパターンで分解してから`n`腕の`match`を置き、腕kはk番目の値の文字列で`P`を作る。分解した箱は
/// どれもtokenになり、腕kのk番目のtokenは書かない欄を持つ。文字列は`match`の後も生きる。
pub fn released_arms(n: usize) -> Source {
    let mut text = String::from(
        "data P =\n  | P String U\n\ndata U =\n  | S P\n  | N\n\n\
         mk : Int -> <Panic> P\nmk n = if n == 0 then P \"a\" N else P \"b\" (S (mk (n - 1)))\n\n\
         num : Int -> <Panic> Int\nnum n = if n == 0 then 0 else num (n - 1)\n\n\
         keep : P -> <Panic> Int\nkeep p = match p with\n  | P _ N -> 1\n  | P _ (S q) -> keep q\n\n\
         main : Unit -> <IO, Panic> Unit\nmain () =\n",
    );
    for i in 0..n {
        writeln!(text, "  let (P s{i} _) = mk {}", i % 3).unwrap();
    }
    text.push_str("  let r =\n    match num 3 with\n");
    for k in 0..n {
        writeln!(text, "      | {k} -> keep (P s{k} N)").unwrap();
    }
    text.push_str("      | _ -> 0\n  println (show r)\n");
    for i in 0..n {
        writeln!(text, "  println s{i}").unwrap();
    }
    program(text)
}

/// `released_arms`から`match`の後の表示を除いた形。文字列は腕kでだけ生きるので、どの腕のエントリもほかの腕の文字列を
/// 手放す。振り分けのパスが`match`の`switch`を木に分け、手放す命令の数を腕の数に比例させる。
pub fn owned_arms(n: usize) -> Source {
    let mut text = String::from(
        "data P =\n  | P String U\n\ndata U =\n  | S P\n  | N\n\n\
         mk : Int -> <Panic> P\nmk n = if n == 0 then P \"a\" N else P \"b\" (S (mk (n - 1)))\n\n\
         num : Int -> <Panic> Int\nnum n = if n == 0 then 0 else num (n - 1)\n\n\
         keep : P -> <Panic> Int\nkeep p = match p with\n  | P _ N -> 1\n  | P _ (S q) -> keep q\n\n\
         main : Unit -> <IO, Panic> Unit\nmain () =\n",
    );
    for i in 0..n {
        writeln!(text, "  let (P s{i} _) = mk {}", i % 3).unwrap();
    }
    text.push_str("  let r =\n    match num 3 with\n");
    for k in 0..n {
        writeln!(text, "      | {k} -> keep (P s{k} N)").unwrap();
    }
    text.push_str("      | _ -> 0\n  println (show r)\n");
    program(text)
}

/// 先に`match`の値と`n`個の値を作り、値を`let`のパターンで分解してから`n`腕の`match`を置き、どの文字列も`match`の
/// 後で表示する。分解と`match`の間に呼び出しがなく、腕は定数を返すだけなので、分解した値はどれも`match`の`switch`の
/// 前で1回解く(docs/spec/lir.mdの「所有を取る時点」)。
pub fn held_join(n: usize) -> Source {
    let mut text = String::from(
        "data P =\n  | P String U\n\ndata U =\n  | S P\n  | N\n\n\
         mk : Int -> <Panic> P\nmk n = if n == 0 then P \"a\" N else P \"b\" (S (mk (n - 1)))\n\n\
         num : Int -> <Panic> Int\nnum n = if n == 0 then 0 else num (n - 1)\n\n\
         main : Unit -> <IO, Panic> Unit\nmain () =\n  let t = num 3\n",
    );
    for i in 0..n {
        writeln!(text, "  let p{i} = mk {}", i % 3).unwrap();
    }
    for i in 0..n {
        writeln!(text, "  let (P s{i} _) = p{i}").unwrap();
    }
    text.push_str("  let r =\n    match t with\n");
    for k in 0..n {
        writeln!(text, "      | {k} -> {k}").unwrap();
    }
    text.push_str("      | _ -> 0\n  println (show r)\n");
    for i in 0..n {
        writeln!(text, "  println s{i}").unwrap();
    }
    program(text)
}

/// 先に`match`の値と`n`個の値を作り、値を`let`のパターンで分解してから`n`腕の`match`を置き、`match`の後でどの文字列の
/// 長さも足し、どの値も`keep`に渡す。値は合流の後でも生きているので、分解した文字列は借りたまま合流をまたぐ
/// (docs/spec/lir.mdの「所有を取る時点」)。
pub fn borrowed_join(n: usize) -> Source {
    let mut text = String::from(
        "import std.String\n\ndata P =\n  | P String U\n\ndata U =\n  | S P\n  | N\n\n\
         mk : Int -> <Panic> P\nmk n = if n == 0 then P \"a\" N else P \"b\" (S (mk (n - 1)))\n\n\
         num : Int -> <Panic> Int\nnum n = if n == 0 then 0 else num (n - 1)\n\n\
         keep : P -> <Panic> Int\nkeep p = match p with\n  | P _ N -> 1\n  | P _ (S q) -> keep q\n\n\
         main : Unit -> <IO, Panic> Unit\nmain () =\n  let t = num 3\n",
    );
    for i in 0..n {
        writeln!(text, "  let p{i} = mk {}", i % 3).unwrap();
    }
    for i in 0..n {
        writeln!(text, "  let (P s{i} _) = p{i}").unwrap();
    }
    text.push_str("  let r =\n    match t with\n");
    for k in 0..n {
        writeln!(text, "      | {k} -> {k}").unwrap();
    }
    text.push_str("      | _ -> 0\n  let c0 = r\n");
    for i in 0..n {
        writeln!(text, "  let c{} = c{i} + String.byte_length s{i}", i + 1).unwrap();
    }
    for i in 0..n {
        let acc = if i == 0 {
            format!("c{n}")
        } else {
            format!("e{i}")
        };
        writeln!(text, "  let e{} = {acc} + keep p{i}", i + 1).unwrap();
    }
    writeln!(text, "  println (show e{n})").unwrap();
    program(text)
}

/// 合わせて`n`個の要素を、`depth`個ずつ、入れ子にした`match`のパターンで分解する関数`f{j}`を並べる。1つのパターンは
/// 64個の要素を分解し、`l`段目の残りは`r{l}`である。`tails`が真なら、`depth / 16`個ごとの残りにも`as`で名前`t{i}`を
/// 付ける。最も内側の腕は`body(depth)`の行である。1つの関数の要素を2,048個までにするのは、入れ子の上限(E0013)と、
/// 1つのフィールドの上に並ぶ値の数の上限(docs/spec/lir.mdの「verifier」)のためである。
fn split_lists(
    n: usize,
    element: &str,
    value: &str,
    tails: bool,
    body: fn(usize) -> Vec<String>,
) -> Source {
    const DEPTH: usize = 2_048;
    let mut text = format!(
        "import std.String\n\n\
         len : List (List {element}) -> Int -> <Panic> Int\nlen xs a = match xs with\n  | [] -> a\n  | _ :: r -> len r (a + 1)\n\n\
         mk : Int -> List {element} -> <Panic> List {element}\nmk n xs = if n == 0 then xs else mk (n - 1) ({value} :: xs)\n\n"
    );
    let mut calls = String::new();
    for j in 0..n.div_ceil(DEPTH) {
        let depth = (n - j * DEPTH).min(DEPTH);
        let levels = depth / WIDTH;
        writeln!(
            text,
            "f{j} : Int -> List {element} -> <Panic> Int\nf{j} n r0 = if n > 0 then f{j} (n - 1) r0 else"
        )
        .unwrap();
        for l in 0..levels {
            let indent = "  ".repeat(l + 1);
            write!(text, "{indent}match r{l} with\n{indent} | ").unwrap();
            let mut names = Vec::new();
            for i in l * WIDTH..(l + 1) * WIDTH {
                if tails && i % WIDTH != 0 && i % (depth / 16) == 0 {
                    text.push('(');
                    names.push(i);
                }
                write!(text, "x{i} :: ").unwrap();
            }
            write!(text, "r{}", l + 1).unwrap();
            while let Some(i) = names.pop() {
                write!(text, " as t{i})").unwrap();
            }
            text.push_str(" ->\n");
        }
        for line in body(depth) {
            writeln!(text, "{}{line}", "  ".repeat(levels + 1)).unwrap();
        }
        for l in (0..levels).rev() {
            writeln!(text, "{} | _ -> 0", "  ".repeat(l + 1)).unwrap();
        }
        text.push('\n');
        writeln!(calls, "  println (show (f{j} 1 (mk {depth} [])))").unwrap();
    }
    write!(text, "main : Unit -> <IO, Panic> Unit\nmain () =\n{calls}").unwrap();
    program(text)
}

/// `split_lists`の1つのパターンが分解する要素の数。
const WIDTH: usize = 64;

/// 借りた引数のリストを深く分解し、最初と最後の要素を読む。引数は関数の中で所有されないので、verifierはどのフィールドの
/// 束縛でも、上の値をさかのぼらずに有効と分かる(docs/spec/lir.mdの「verifier」)。
pub fn borrowed_splits(n: usize) -> Source {
    split_lists(n, "Int", "n", false, |depth| {
        vec![format!("x0 + x{}", depth - 1)]
    })
}

/// リストを深く分解してから、`depth / 16`個ごとの残りを外側から順に消費し、その間に最も深い要素を合わせて`depth`回ほど
/// 読む。残りを1つ消費するたびに、最も深い要素の持ち主が1つ内側の残りへ移るので、verifierは覚えた持ち主を求め直す
/// (docs/spec/lir.mdの「verifier」)。
pub fn moving_owner_reads(n: usize) -> Source {
    split_lists(n, "String", "\"ab\"", true, |depth| {
        let mut lines = vec!["let k0 = [r0]".to_string(), "let s0 = 0".to_string()];
        for i in 1..depth {
            lines.push(format!(
                "let s{i} = s{} + String.byte_length x{}",
                i - 1,
                depth - 1
            ));
            if i % (depth / 16) == 0 {
                let k = i / (depth / 16);
                let tail = if i % WIDTH == 0 {
                    format!("r{}", i / WIDTH)
                } else {
                    format!("t{i}")
                };
                lines.push(format!("let k{k} = {tail} :: k{}", k - 1));
            }
        }
        lines.push(format!("len k15 s{}", depth - 1));
        lines
    })
}

/// `n`個の文字列を`let`で作り、`n`個の`if`で順に1つずつ呼び出しに貸す。`same`は本当の呼び出しなので、どの`if`も
/// 巻き戻しの地点を持つ。地点kは後の値と、そこまでに合わせた`h`を持つので、隣の地点の集合はどちらも他方を含まない。
pub fn lent_lets(n: usize) -> Source {
    let mut text = String::from(
        "name : Int -> <Panic> String\nname n = if n == 0 then \"a\" else name (n - 1)\n\n\
         same : Int -> String -> String -> <Panic> Bool\nsame n a b = if n == 0 then a == b else same (n - 1) a b\n\n\
         main : Unit -> <IO, Panic> Unit\nmain () =\n",
    );
    for i in 0..n {
        writeln!(text, "  let s{i} = name {}", i % 3).unwrap();
    }
    text.push_str("  let h = \"\"\n");
    for k in 0..n {
        writeln!(text, "  let h = if same {} s{k} h then s{k} else h", k % 3).unwrap();
    }
    text.push_str("  println h\n");
    program(text)
}

/// `n`個の局所変数と、腕ごとに違う1つを`multi`の操作をまたぐガードで読む`match`。後の腕の値は、前の腕のすべての
/// ガードをまたぐ。`run`は`main`から呼ばれないので、LIRに届かない。
pub fn guarded_lets(n: usize) -> Source {
    let mut text = String::from(
        "effect Choose where\n  multi choose : Unit -> Bool\n\nstep : a -> <Choose> a\nstep x = if choose () then x else x\n\n\
         run : Int -> <Choose, Panic> Int\nrun n =\n",
    );
    for k in 0..n {
        writeln!(text, "  let a{k} = n + {k}").unwrap();
    }
    text.push_str("  match n with\n");
    for k in 0..n {
        writeln!(text, "    | {k} when step (a{k} > 0) -> a{k}").unwrap();
    }
    text.push_str("    | _ -> 0\n\n");
    text.push_str(MAIN_OK);
    program(text)
}

/// `n`個の局所変数と、腕kがk番目の変数を読む`n`腕の`match`。どの腕も、ほかの腕が読む変数を読まない。`run`は`main`
/// から呼ばれないので、LIRに届かない。
pub fn arm_locals(n: usize) -> Source {
    let mut text = String::from("run : Int -> <Panic> Int\nrun n =\n");
    for k in 0..n {
        writeln!(text, "  let a{k} = n + {k}").unwrap();
    }
    text.push_str("  match n with\n");
    for k in 0..n {
        writeln!(text, "    | {k} -> a{k}").unwrap();
    }
    text.push_str("    | _ -> 0\n\n");
    text.push_str(MAIN_OK);
    program(text)
}

/// `n`個の局所変数と、偶数の腕kがk番目の変数を読み、奇数の腕が`panic`する`n`腕の`match`。変数の型は順に
/// `(String, Int)`、`Option String`、`String`で、どれもKindが定数の`Unr`である。`run`は`main`から呼ばれないので、
/// LIRに届かない。
pub fn diverging_arms(n: usize) -> Source {
    let mut text = String::from("run : Int -> <Panic> Int\nrun n =\n");
    for k in 0..n {
        match k % 3 {
            0 => writeln!(text, "  let a{k} = (\"a\", n + {k})").unwrap(),
            1 => writeln!(text, "  let a{k} = Some \"a\"").unwrap(),
            _ => writeln!(text, "  let a{k} = \"a\"").unwrap(),
        }
    }
    text.push_str("  match n with\n");
    for k in 0..n {
        let body = match (k % 2, k % 3) {
            (1, _) => "panic \"no\"".to_string(),
            (_, 0) => format!("(match a{k} with | (_, x) -> x)"),
            (_, 1) => format!("(match a{k} with | Some _ -> 1 | None -> 0)"),
            _ => format!("(if a{k} == \"\" then 0 else 1)"),
        };
        writeln!(text, "    | {k} -> {body}").unwrap();
    }
    text.push_str("    | _ -> 0\n\n");
    text.push_str(MAIN_OK);
    program(text)
}

/// 前の値を要素に持つタプルを`let`で`n`個作る列と、偶数の腕kがk番目の値をタプルのパターンで読み、奇数の腕が
/// `panic`する`n`腕の`match`。k番目の値の型は深さkの入れ子のタプルで、前の値の型を部分に共有する。
pub fn nested_lets(n: usize) -> Source {
    let mut text = String::from(
        "num : Int -> <Panic> Int\nnum n = if n == 0 then 0 else num (n - 1)\n\n\
         main : Unit -> <IO, Panic> Unit\nmain () =\n  let s0 = (\"a\", 0)\n",
    );
    for i in 1..n {
        writeln!(text, "  let s{i} = (s{}, {i})", i - 1).unwrap();
    }
    text.push_str("  let r =\n    match num 3 with\n");
    for k in 0..n {
        if k % 2 == 1 {
            writeln!(text, "      | {k} -> panic \"no\"").unwrap();
        } else {
            writeln!(
                text,
                "      | {k} -> match s{k} with\n        | (_, j) -> j"
            )
            .unwrap();
        }
    }
    text.push_str("      | _ -> 0\n  println (show r)\n");
    program(text)
}

/// 要素がどれも`multi`の操作をまたぐ呼び出しであるタプル。前の要素の値は、後のすべての要素の呼び出しをまたぐ。
/// `run`は`main`から呼ばれないので、幅はLIRに届かない。
pub fn tuple_calls(n: usize) -> Source {
    let types = joined(n, ", ", |_| "Int".to_string());
    let elements = joined(n, ", ", |i| format!("step {i}"));
    program(format!(
        "effect Choose where\n  multi choose : Unit -> Bool\n\nstep : a -> <Choose> a\nstep x = if choose () then x else x\n\n\
         run : Unit -> <Choose> ({types})\nrun () = ({elements})\n\n{MAIN_OK}"
    ))
}

/// 別々のエフェクトの`multi`の操作を行う関数の呼び出しで束縛した`n`個の`let`と、それをすべて読むタプル。どの値も
/// 後のすべての呼び出しをまたぐ。`run`は`main`から呼ばれないので、幅はLIRに届かない。
pub fn multi_lets(n: usize) -> Source {
    let mut text = String::new();
    for k in 0..n {
        writeln!(
            text,
            "effect E{k} where\n  multi op{k} : Unit -> Bool\n\ns{k} : a -> <E{k}> a\ns{k} x = if op{k} () then x else x\n"
        )
        .unwrap();
    }
    let row = joined(n, ", ", |k| format!("E{k}"));
    let types = joined(n, ", ", |_| "Int".to_string());
    writeln!(text, "run : Unit -> <{row}> ({types})\nrun () =").unwrap();
    for k in 0..n {
        writeln!(text, "  let v{k} = s{k} {k}").unwrap();
    }
    let values = joined(n, ", ", |k| format!("v{k}"));
    writeln!(text, "  ({values})\n").unwrap();
    text.push_str(MAIN_OK);
    program(text)
}

/// `n`個のエフェクトの宣言。
fn effect_decls(n: usize) -> String {
    joined(n, "", |k| {
        format!("effect E{k} where\n  op{k} : Unit -> Unit\n\n")
    })
}

/// `n`個のエフェクトを宣言し、`before`の宣言の後に、`n`個のエフェクトのrowを持つ`f`の本体として`uses`の行を順に書く。
/// `before`の`{row}`は、そのrowのラベルの並びになる。`f`は`main`から呼ばれないので、幅はLIRに届かない。
fn wide_row(n: usize, before: &str, uses: impl Fn(usize) -> String) -> Source {
    let row = joined(n, ", ", |k| format!("E{k}"));
    program(format!(
        "{}{}f : Unit -> <{row}> Unit\nf () =\n{}  ()\n\n{MAIN_OK}",
        effect_decls(n),
        before.replace("{row}", &row),
        joined(n, "", uses)
    ))
}

/// 幅の広いrowの下で、そのエフェクトの操作を1つずつ呼ぶ。
pub fn wide_row_calls(n: usize) -> Source {
    wide_row(n, "", |k| format!("  op{k} ()\n"))
}

/// 幅の広いrowの下で、エフェクトを1つ持つ閉じたrowの関数を1つずつ呼ぶ。
pub fn wide_row_fns(n: usize) -> Source {
    let callees = joined(n, "", |k| {
        format!("g{k} : Unit -> <E{k}> Unit\ng{k} () = op{k} ()\n\n")
    });
    wide_row(n, &callees, |k| format!("  g{k} ()\n"))
}

/// `wide_row_fns`で、呼ばれる関数のrowが変数で終わる。包含は本体の後で解く。
pub fn wide_row_poly(n: usize) -> Source {
    let callees = joined(n, "", |k| {
        format!("g{k} : Unit -> <E{k} | e> Unit\ng{k} () = op{k} ()\n\n")
    });
    wide_row(n, &callees, |k| format!("  g{k} ()\n"))
}

/// 幅の広いrowの下に、別のエフェクトの`handle`を`n`個並べる。本体のrowは、どれも外側のrowにラベルを1つ足したものである。
pub fn wide_row_handles(n: usize) -> Source {
    wide_row(n, "effect H where\n  h : Unit -> Unit\n\n", |_| {
        "  let _ = handle h () with\n    | fn h () -> ()\n".to_string()
    })
}

/// 1つおきのラベルのrowの関数`g`に、残りのラベルのrowの関数`w`を渡す。呼び出しごとに、2つの集合を足したrowが要る。
pub fn wide_row_join(n: usize) -> Source {
    let before = format!(
        "g : (Unit -> <e> Unit) -> <{} | e> Unit\ng h = h ()\n\nw : Unit -> <{}> Unit\nw () = ()\n\n",
        every_other(n, 0),
        every_other(n, 1)
    );
    wide_row(n, &before, |_| "  g w\n".to_string())
}

/// 1つおきのラベルと変数のrowを持つ関数の値を`n`回呼ぶ。どの呼び出しも、今のrowとの差を求める。
pub fn wide_row_half(n: usize) -> Source {
    let before = format!(
        "w : Unit -> <{} | e> Unit\nw () = ()\n\n",
        every_other(n, 0)
    );
    wide_row(n, &before, |k| {
        let bound = if k == 0 { "  let h = w\n" } else { "" };
        format!("{bound}  h ()\n")
    })
}

/// 幅の広いrowの関数`w`を、1つのrow変数を共有する`n`個のフィールドに入れ、1つずつ呼ぶ。同じ変数を`n`回単一化して読む。
pub fn wide_row_record(n: usize) -> Source {
    let before = format!(
        "data H <e> = | H {{ {} }}\n\n{WIDE_CALLEE}",
        joined(n, ", ", |k| format!("f{k} : Unit -> <e> Unit"))
    );
    let values = joined(n, ", ", |k| format!("f{k} = w"));
    wide_row(n, &before, |k| {
        let bound = if k == 0 {
            format!("  let r = H {{ {values} }}\n")
        } else {
            String::new()
        };
        format!("{bound}  r.f{k} ()\n")
    })
}

/// 幅の広いrowをメソッドの型に書いたクラスの、`n`個のinstance。`f`はどれも使わない。型引数を持つラベルを1つ混ぜ、そのラベルを
/// 探すためにrowの全体をinstanceごとに読む段があれば、2乗になるようにする。
pub fn wide_row_instances(n: usize) -> Source {
    let instances = joined(n, "", |k| {
        format!("data D{k} =\n  | D{k}\n\ninstance C D{k} where\n  m x = ()\n\n")
    });
    let before = format!(
        "effect P a where\n  p : Unit -> a\n\nclass C a where\n  m : a -> <{{row}}, P Int> Unit\n\n{instances}"
    );
    wide_row(n, &before, |_| String::new())
}

/// 幅の広いrowの関数を、純粋な関数から`n`回呼ぶ誤り。どの呼び出しも、足りないエフェクトの名前を書く。
pub fn wide_row_missing(n: usize) -> Source {
    let row = joined(n, ", ", |k| format!("E{k}"));
    program(format!(
        "{}{}f : Unit -> Unit\nf () =\n{}  ()\n\n{MAIN_OK}",
        effect_decls(n),
        WIDE_CALLEE.replace("{row}", &row),
        "  w ()\n".repeat(n)
    ))
}

/// 幅の広いrowをメソッドの型に書いたクラスのinstanceで、メソッドの本体が、rowにないエフェクトの操作を`n`回呼ぶ誤り。
/// どの呼び出しも、メソッドの型にそのエフェクトを許す矢印があるかを調べる。
pub fn wide_row_method(n: usize) -> Source {
    let row = joined(n, ", ", |k| format!("E{k}"));
    program(format!(
        "{}effect Z where\n  z : Unit -> Unit\n\nclass C a where\n  m : a -> <{row}> Unit\n\ndata D =\n  | D\n\ninstance C D where\n  m x =\n{}    ()\n\n{MAIN_OK}",
        effect_decls(n),
        "    z ()\n".repeat(n)
    ))
}

/// 幅の広いrowを型引数に持つ型を`n`段入れ子にした値。型はどの段でも違い、同じrowを持つ。その型で作るinstanceの名前は、
/// 型をすべてハッシュする。
pub fn wide_row_nested(n: usize) -> Source {
    let row = joined(n, ", ", |k| format!("E{k}"));
    let values = joined(n, "", |k| format!("  let t{} = H w t{k}\n", k + 1));
    program(format!(
        "{}data H <e> a = | H (Unit -> <e> Unit) a\n\n{}keep : a -> Unit\nkeep x = ()\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let t0 = ()\n{values}  keep t{n}\n  println \"ok\"\n",
        effect_decls(n),
        WIDE_CALLEE.replace("{row}", &row),
    ))
}

const WIDE_CALLEE: &str = "w : Unit -> <{row}> Unit\nw () = ()\n\n";

/// `first`番から1つおきの、`n`番までのラベルの並び。
fn every_other(n: usize, first: usize) -> String {
    let labels: Vec<String> = (first..n).step_by(2).map(|k| format!("E{k}")).collect();
    labels.join(", ")
}

/// `n`個のエフェクトのrowの下で、rowが変数だけの引数の関数を`n`回呼ぶ。どの呼び出しも、`n`個の項目の同じ`mask`を持つ。
/// `f`は呼ばれないので、`mask`はLIRに届かない。
pub fn wide_row_rigid(n: usize) -> Source {
    let mut text = rigid_calls(n);
    text.push_str(MAIN_OK);
    program(text)
}

/// `wide_row_rigid`の`f`を値として残し、引数の関数に`multi`の操作のエフェクトを持たせる。どの呼び出しもyieldしうるので、
/// `mask`の項目は最適化の後も残り、呼び出しごとの継続の関数がそれを使う。
pub fn wide_row_live(n: usize) -> Source {
    let row = joined(n, ", ", |k| format!("E{k}"));
    let ty = format!("(Unit -> <Y> Unit) -> Unit -> <{row}, Y> Unit");
    let mut text = "effect Y where\n  multi y : Unit -> Unit\n\n".to_string();
    text.push_str(&rigid_calls(n));
    writeln!(
        text,
        "keep : Int -> ({ty}) -> <Panic> ({ty})\nkeep n x = if n == 0 then x else keep (n - 1) x\n"
    )
    .unwrap();
    text.push_str(
        "main : Unit -> <IO, Panic> Unit\nmain () =\n  let g = keep 3 f\n  println \"ok\"\n",
    );
    program(text)
}

/// `n`個のエフェクトと、そのrowの下で引数の関数を`n`回呼ぶ`f`。
fn rigid_calls(n: usize) -> String {
    let mut text = effect_decls(n);
    let row = joined(n, ", ", |k| format!("E{k}"));
    writeln!(
        text,
        "f : (Unit -> <e> Unit) -> Unit -> <{row} | e> Unit\nf h () ="
    )
    .unwrap();
    text.push_str(&"  h ()\n".repeat(n));
    text.push_str("  ()\n\n");
    text
}

/// `let f{k} = f{k-1} ident`の列の後で`f0`を`Int`として読む。`f0`の型は部分を共有する深さnの型で、木として書けば
/// 長さがnの指数になる。E2001の文はその型を書く。
pub fn ident_chain_err(n: usize) -> Source {
    let mut text =
        "ident : a -> a\nident x = x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let f0 = ident\n"
            .to_string();
    for k in 1..=n {
        writeln!(text, "  let f{k} = f{} ident", k - 1).unwrap();
    }
    text.push_str("  let x : Int = f0\n  println \"ok\"\n");
    program(text)
}

fn joined(n: usize, separator: &str, element: impl Fn(usize) -> String) -> String {
    (0..n).map(element).collect::<Vec<_>>().join(separator)
}

/// `n`個のインスタンス。
pub fn many_instances(n: usize) -> Source {
    let mut text = "class D a where\n  d : a -> Int\n\n".to_string();
    for k in 0..n {
        writeln!(
            text,
            "data T{k} =\n  | T{k}\n\ninstance D T{k} where\n  d x = {k}\n"
        )
        .unwrap();
    }
    text.push_str(MAIN_OK);
    program(text)
}

/// トップレベルの束縛に書いた、`n`個の要素を持つリストのリテラル。
pub fn list_lit(n: usize) -> Source {
    let elements = joined(n, ", ", |i| i.to_string());
    program(format!("xs : List Int\nxs = [{elements}]\n\n{MAIN_OK}"))
}

/// `n`個のコンストラクタを持つ、使わない`data`。
pub fn ctors(n: usize) -> Source {
    let mut text = "data C =\n".to_string();
    for i in 0..n {
        writeln!(text, "  | K{i}").unwrap();
    }
    text.push('\n');
    text.push_str(MAIN_OK);
    program(text)
}

/// `main`の本体に`n`個の文を並べる。
fn statements(effects: &str, n: usize, statement: impl Fn(usize) -> String) -> Source {
    let mut text = format!("main : Unit -> <{effects}> Unit\nmain () =\n");
    for i in 0..n {
        writeln!(text, "  {}", statement(i)).unwrap();
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// `let`の文を`n`個並べる。
pub fn let_stmts(n: usize) -> Source {
    statements("IO", n, |k| format!("let x{k} = {k}"))
}

/// `println`の文を`n`個並べる。
pub fn print_stmts(n: usize) -> Source {
    statements("IO", n, |_| "println \"a\"".to_string())
}

/// `if`の文を`n`個並べる。
pub fn if_seq(n: usize) -> Source {
    statements("IO", n, |i| {
        format!("if {i} > 0 then println \"a\" else ()")
    })
}

/// 型の署名と定義の組を`n`個並べる。
pub fn decls(n: usize) -> Source {
    let mut text = String::new();
    for i in 0..n {
        writeln!(text, "f{i} : Int -> Int\nf{i} x = x\n").unwrap();
    }
    text.push_str(MAIN_OK);
    program(text)
}

/// `n`個のクラスと、その全部を文脈に持つ署名。
pub fn context(n: usize) -> Source {
    let mut text = String::new();
    for i in 0..n {
        writeln!(text, "class C{i} a\n").unwrap();
    }
    let constraints = joined(n, ", ", |i| format!("C{i} a"));
    writeln!(text, "f : ({constraints}) => a -> a\nf x = x\n").unwrap();
    text.push_str(MAIN_OK);
    program(text)
}

/// `n`個の穴を持つ文字列。
pub fn string_holes(n: usize) -> Source {
    let holes = "\\{show x}".repeat(n);
    program(format!("s : Int -> String\ns x = \"{holes}\"\n\n{MAIN_OK}"))
}

/// トップレベルの束縛に書いた、`n`要素のタプル。
pub fn tuple_lit(n: usize) -> Source {
    let types = joined(n, ", ", |_| "Int".to_string());
    let elements = joined(n, ", ", |i| i.to_string());
    program(format!("t : ({types})\nt = ({elements})\n\n{MAIN_OK}"))
}

/// `n`個の別のエフェクトを持つrow。
pub fn row_effects(n: usize) -> Source {
    let mut text = String::new();
    for i in 0..n {
        writeln!(text, "effect E{i} where\n  op{i} : Unit -> Unit\n").unwrap();
    }
    let row = joined(n, ", ", |i| format!("E{i}"));
    writeln!(text, "f : Unit -> <{row}> Unit\nf () = op0 ()\n").unwrap();
    text.push_str(MAIN_OK);
    program(text)
}

/// 同じエフェクトを型引数つきで`n`回並べるrow。
pub fn effect_args(n: usize) -> Source {
    let row = joined(n, ", ", |_| "E Int".to_string());
    program(format!(
        "effect E a where\n  op : a -> Unit\n\nf : Unit -> <{row}> Unit\nf () = op 0\n\n{MAIN_OK}"
    ))
}

/// `n`個のクラスを並べた`deriving`。
pub fn deriving_many(n: usize) -> Source {
    let classes = joined(n, ", ", |_| "Eq".to_string());
    program(format!(
        "data T =\n  | A\n  deriving ({classes})\n\n{MAIN_OK}"
    ))
}

/// `n`個の型引数を持つ型の別名。
pub fn type_params_alias(n: usize) -> Source {
    let params: String = (0..n).map(|i| format!(" a{i}")).collect();
    program(format!("type T{params} = Int\n\n{MAIN_OK}"))
}

/// `n`文字の名前。
pub fn long_ident(n: usize) -> Source {
    let name = "a".repeat(n);
    program(format!("{name} : Int\n{name} = 1\n\n{MAIN_OK}"))
}

/// `n`桁の整数のリテラル。値が`Int`に収まるように、桁は`0`で埋める。
pub fn long_number(n: usize) -> Source {
    let digits = "0".repeat(n);
    program(format!("x : Int\nx = {digits}\n\n{MAIN_OK}"))
}

/// `n`文字のコメント。
pub fn long_comment(n: usize) -> Source {
    let comment = "a".repeat(n);
    program(format!("-- {comment}\n{MAIN_OK}"))
}

/// `n`文字の文字列のリテラル。
pub fn long_string(n: usize) -> Source {
    let content = "a".repeat(n);
    program(format!("x : String\nx = \"{content}\"\n\n{MAIN_OK}"))
}

/// `n`個の演算子と、そのそれぞれのfixityの宣言。fixityは同じモジュールの演算子にしか宣言できない。
pub fn fixity_ops(n: usize) -> Source {
    // iを下の桁から4進で書く
    let operator = |mut i: usize| {
        let mut name = "^".to_string();
        loop {
            name.push(['+', '*', '%', '&'][i % 4]);
            i /= 4;
            if i == 0 {
                break;
            }
        }
        name.push('^');
        name
    };
    let mut text = String::new();
    for i in 0..n {
        let op = operator(i);
        writeln!(text, "({op}) : Int -> Int -> Int\na {op} b = a\n").unwrap();
    }
    for i in 0..n {
        writeln!(text, "infixl 6 {}", operator(i)).unwrap();
    }
    writeln!(
        text,
        "\nmain : Unit -> <IO> Unit\nmain () = println (show (1 {} 2))",
        operator(0)
    )
    .unwrap();
    program(text)
}

/// 属性`pure`を`n`回並べた`extern "C"`の宣言。
pub fn c_attrs(n: usize) -> Source {
    let attrs = "pure ".repeat(n);
    program(format!(
        "extern \"C\" {attrs}sin : Float -> Float\n\nmain : Unit -> <IO> Unit\nmain () = println \"\\{{sin 0.0}}\"\n"
    ))
}

/// `n`個の穴を持つコマンドのリテラル。
pub fn command_holes(n: usize) -> Source {
    let holes = " \\{x}".repeat(n);
    program(format!(
        "c : String -> Cmd\nc x = `echo{holes}`\n\n{MAIN_OK}"
    ))
}

/// 1つの`let … and …`の組で、どの関数も前の関数を呼ぶ形。閉包ごとに組の関数をすべて回ると、組の大きさの2乗になる。
pub fn and_group(n: usize) -> Source {
    let mut text = "main : Unit -> <IO> Unit\nmain () =\n  let g0 x = x\n".to_string();
    for i in 1..n {
        writeln!(text, "  and g{i} x = g{} x", i - 1).unwrap();
    }
    writeln!(text, "  println (show (g{} 1))", n - 1).unwrap();
    program(text)
}

/// `n`個のメソッドを持つクラスと、そのどれも定義するインスタンス。メンバーとメソッドを名前で引く。
pub fn class_methods(n: usize) -> Source {
    let mut text = "class C a where\n".to_string();
    for i in 0..n {
        writeln!(text, "  m{i} : a -> Int").unwrap();
    }
    text.push_str("\ninstance C Int where\n");
    for i in 0..n {
        writeln!(text, "  m{i} x = {i}").unwrap();
    }
    text.push('\n');
    text.push_str(MAIN_OK);
    program(text)
}

/// `n`個の操作を持つエフェクトと、そのどれにも節を持つhandler。操作と節を操作で引く。
pub fn effect_ops(n: usize) -> Source {
    let mut text = "effect E where\n".to_string();
    for i in 0..n {
        writeln!(text, "  op{i} : Unit -> Unit").unwrap();
    }
    text.push_str("\nrun : Unit -> Int\nrun () =\n  handle 1 with\n");
    for i in 0..n {
        writeln!(text, "    | fn op{i} () -> ()").unwrap();
    }
    text.push('\n');
    text.push_str(MAIN_OK);
    program(text)
}

/// 前のクラスを上位クラスに持つクラスの鎖。上位クラスの閉包を訪れた印で止める。
pub fn superclass_chain(n: usize) -> Source {
    let mut text = "class C0 a where\n  m0 : a -> Int\n\n".to_string();
    for k in 1..=n {
        writeln!(
            text,
            "class C{} a => C{k} a where\n  m{k} : a -> Int\n",
            k - 1
        )
        .unwrap();
    }
    text.push_str(MAIN_OK);
    program(text)
}

/// 使わない引数`u`のラムダの列。使わない変数ごとに、同じ名前の後の束縛のうち同じスコープのものを探す。
pub fn unused_namesakes(n: usize) -> Source {
    let mut text = "run : Unit -> Int\nrun () =\n".to_string();
    for k in 0..n {
        writeln!(text, "  let x{k} = {k}").unwrap();
    }
    for k in 0..n {
        writeln!(text, "  let g{k} = fn u -> 0").unwrap();
    }
    text.push_str("  0\n\n");
    text.push_str(MAIN_OK);
    program(text)
}

/// 開いた領域の列。
pub fn heap_sites(n: usize) -> Source {
    let mut text =
        "import std.Arena (Heap, NewArena (..), finish, ref, get)\n\nrun : Unit -> Int\nrun () =\n"
            .to_string();
    for i in 0..n {
        writeln!(
            text,
            "  let r{i} = (let New own = Arena.new () in finish own (fn rg -> get (ref rg {i})))"
        )
        .unwrap();
    }
    text.push_str("  0\n\n");
    text.push_str(MAIN_OK);
    program(text)
}

/// `heap_sites`と同じ形の本体で、領域の代わりにふつうの`data`を使う。差が、領域を1つ開く費用である。
pub fn plain_sites(n: usize) -> Source {
    let mut text = "\
data Own = Own Int
data NewOwn = New Own

make : Unit -> NewOwn
make () = New (Own 1)

finish : Own -> (Int -> <e> b) -> <e> b
finish (Own k) f = f k

ref : Int -> Int -> Own
ref a b = Own b

get : Own -> Int
get (Own k) = k

run : Unit -> Int
run () =
"
    .to_string();
    for i in 0..n {
        writeln!(
            text,
            "  let r{i} = (let New own = make () in finish own (fn rg -> get (ref rg {i})))"
        )
        .unwrap();
    }
    text.push_str("  0\n\n");
    text.push_str(MAIN_OK);
    program(text)
}

/// 1つの本体に並ぶ、互いに別の`let`のローカル関数。関数ごとに本体のすべての組を回ると、関数の数の2乗になる。
pub fn local_fns(n: usize) -> Source {
    let mut text = "main : Unit -> <IO> Unit\nmain () =\n".to_string();
    for i in 0..n {
        writeln!(text, "  let f{i} x = x").unwrap();
    }
    text.push_str("  println (show (f0 1))\n");
    program(text)
}

/// 1つの組のローカル関数が、どれも次の関数を呼び、最後の関数だけがエフェクトを起こして引数`c`を呼ぶ。包含を解く周ごとに
/// すべての包含をたどると、ラベルもrigidな末尾も1周に1つしか前へ進まず、関数の数の2乗になる
/// (docs/spec/types.mdの「呼び出しの包含を解く」)。
pub fn calls_ahead(n: usize) -> Source {
    let mut text = "effect Ask where\n  ask : Unit -> Unit\n\n".to_string();
    text.push_str("h : (Unit -> <e> Unit) -> <Ask | e> Unit\nh c =\n  let g0 x = g1 x\n");
    for i in 1..n {
        writeln!(text, "  and g{i} x = g{} x", i + 1).unwrap();
    }
    writeln!(text, "  and g{n} x =\n    ask ()\n    c x\n  g0 ()\n").unwrap();
    text.push_str(MAIN_OK);
    program(text)
}

/// どれも`k`を`multi`の操作の呼び出しの向こうへ持ち越す`fn`の節の列。持ち越した`k`ごとに、それを継続に持つ節を引く。
pub fn fn_clause_carry(n: usize) -> Source {
    let mut text = "effect E where\n".to_string();
    for i in 0..n {
        writeln!(text, "  op{i} : Unit -> Int").unwrap();
    }
    text.push_str("\neffect Choice where\n  multi choose : Unit -> Bool\n\n");
    text.push_str("run : Unit -> <Choice> Int\nrun () =\n  handle 1 with\n");
    for i in 0..n {
        writeln!(
            text,
            "    | fn op{i} () ->\n        let a = {i}\n        let b = choose ()\n        a"
        )
        .unwrap();
    }
    text.push('\n');
    text.push_str(MAIN_OK);
    program(text)
}

/// `n`個の名前を並べた`import`と、それを公開するモジュール。
pub fn import_names(n: usize) -> Source {
    let names = joined(n, ", ", |i| format!("f{i}"));
    let mut module = String::new();
    for i in 0..n {
        writeln!(module, "pub f{i} : Int -> Int\nf{i} x = x\n").unwrap();
    }
    vec![
        (
            "main.em".to_string(),
            format!("import M ({names})\n\n{MAIN_OK}"),
        ),
        ("M.em".to_string(), module),
    ]
}

/// 束ねの形の土台。`Box`と`same`を宣言し、`main`の中で引数`params`のラムダの本体に`body`の行を書く。
fn lambda_body(params: &str, body: &str) -> Source {
    let mut text = "data Box a = | Box a\n\nsame : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () =\n".to_string();
    writeln!(text, "  let h = fn {params} ->").unwrap();
    text.push_str(body);
    text.push_str("    0\n  println \"ok\"\n");
    program(text)
}

/// `x`を`Box`で`n`回包む`t1`から`t{n}`の`let`の行。
fn boxes(text: &mut String, name: &str, bottom: &str, n: usize) {
    writeln!(text, "    let {name}0 = Box {bottom}").unwrap();
    for k in 1..=n {
        writeln!(text, "    let {name}{k} = Box {name}{}", k - 1).unwrap();
    }
}

/// `x`の上の`Box`の鎖を`x`と単一化する。鎖が束ね手の探索の予算より深いと、束ねは先送りになり、本体の終わりの
/// 閉路のパスがE2005を報告する。
pub fn infinite_far(n: usize) -> Source {
    far_cycle(n, false)
}

/// `infinite_far`の後で、閉路の型の値を`Int`として読む。
pub fn infinite_far_err(n: usize) -> Source {
    far_cycle(n, true)
}

fn far_cycle(n: usize, bad: bool) -> Source {
    let mut body = String::new();
    boxes(&mut body, "t", "x", n);
    writeln!(body, "    let s = same z t{n}\n    let r = same x t{n}").unwrap();
    if bad {
        writeln!(body, "    let bad : Int = t{n}").unwrap();
    }
    lambda_body("z x", &body)
}

/// `n`個の変数の結び目。どの`x{k}`も、全員を持つ`t{n}`に束ねる。
pub fn infinite_knot(n: usize) -> Source {
    let params: Vec<String> = std::iter::once("z".to_string())
        .chain((1..=n).map(|k| format!("x{k}")))
        .collect();
    let mut body = "    let t0 = Box z\n".to_string();
    for k in 1..=n {
        writeln!(body, "    let t{k} = Box (t{}, x{k})", k - 1).unwrap();
    }
    writeln!(body, "    let s = same z t{n}").unwrap();
    for k in 1..=n {
        writeln!(body, "    let s{k} = same x{k} t{n}").unwrap();
    }
    lambda_body(&params.join(" "), &body)
}

/// ラムダの中の`Box`の鎖。どの`let`も前の値の型の上に節点を1つ足す。`bad`なら最後の値を`Int`として読み、E2001にする。
fn box_lambda(n: usize, bad: bool) -> Source {
    let mut body = String::new();
    boxes(&mut body, "v", "x", n);
    if bad {
        writeln!(body, "    let bad : Int = v{n}").unwrap();
    }
    lambda_body("x", &body)
}

/// ラムダの中に`Box`の`let`を`n`個並べる。
pub fn box_chain_lambda(n: usize) -> Source {
    box_lambda(n, false)
}

/// `box_chain_lambda`の最後の値を`Int`として読む。
pub fn box_chain_lambda_err(n: usize) -> Source {
    box_lambda(n, true)
}

/// `n`個の空のリストのそれぞれの要素を、同じ深い型`t{n}`に降りる順で束ねる。どの束ねも、前の束ねが歩いた
/// 共有の型を読む。`bottom`は鎖の底の式である。
fn shared_binds(params: &str, bottom: &str, n: usize, bad: bool) -> Source {
    let mut body = String::new();
    for k in 1..=n {
        writeln!(body, "    let u{k} = Nil").unwrap();
    }
    boxes(&mut body, "t", bottom, n);
    for k in (1..=n).rev() {
        writeln!(body, "    let s{k} = same u{k} (t{n} :: Nil)").unwrap();
    }
    if bad {
        writeln!(body, "    let bad : Int = t{n}").unwrap();
    }
    lambda_body(params, &body)
}

/// `n`個の空のリストのそれぞれの要素を、ラムダの引数の上の`n`段の`Box`の鎖の型に、降りる順で束ねる。
pub fn bind_shared(n: usize) -> Source {
    shared_binds("y", "y", n, false)
}

/// `bind_shared`の後で、鎖を`Int`として読む。
pub fn bind_shared_err(n: usize) -> Source {
    shared_binds("y", "y", n, true)
}

/// `bind_shared`の束ねを、6つの引数のタプルの上の鎖で行う。
pub fn bind_shared_wide(n: usize) -> Source {
    shared_binds("y1 y2 y3 y4 y5 y6", "(y1, y2, y3, y4, y5, y6)", n, false)
}

/// `bind_shared_wide`の後で、鎖を`Int`として読む。
pub fn bind_shared_wide_err(n: usize) -> Source {
    shared_binds("y1 y2 y3 y4 y5 y6", "(y1, y2, y3, y4, y5, y6)", n, true)
}

/// `n`個の外の空のリストのそれぞれの要素を、`finish`の中の深い型`t{n}`に束ねる。`t{n}`は領域のセルを持つので、
/// どの束ねも領域の定数を外へ出す。2つ目からの束ねは、最初の束ねが脱出を記録した節点で止まる。
pub fn escape_many(n: usize) -> Source {
    let mut text = "import std.Arena (NewArena (..), finish, ref)\n\ndata Box a = | Box a\n\nsame : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () =\n".to_string();
    for k in 1..=n {
        writeln!(text, "  let u{k} = Nil").unwrap();
    }
    text.push_str("  let r = (let New own = Arena.new () in finish own (fn rg ->\n");
    boxes(&mut text, "t", "(ref rg 1)", n);
    for k in 1..=n {
        writeln!(text, "    let s{k} = same u{k} (t{n} :: Nil)").unwrap();
    }
    text.push_str("    0))\n  println \"ok\"\n");
    program(text)
}

/// `1`と`"s"`の上の2本の`Box`の鎖の、同じ深さの値をn回`same`に渡す。どの呼び出しもE2001で、`k`番目の呼び出しの
/// 組は、前の呼び出しが衝突した組を囲む。
pub fn clash_chain(n: usize) -> Source {
    two_box_chains("1", "\"s\"", n)
}

/// `clash_chain`の一方の底を名前の誤りにする。どの呼び出しも`Error`越しに合う。
pub fn absorb_chain(n: usize) -> Source {
    two_box_chains("oops", "1", n)
}

fn two_box_chains(a: &str, b: &str, n: usize) -> Source {
    let mut text =
        "data Box a = | Box a\n\nsame : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () =\n"
            .to_string();
    for (name, bottom) in [("a", a), ("b", b)] {
        writeln!(text, "  let {name}0 = {bottom}").unwrap();
        for k in 1..=n {
            writeln!(text, "  let {name}{k} = Box {name}{}", k - 1).unwrap();
        }
    }
    for k in 1..=n {
        writeln!(text, "  let s{k} = same a{k} b{k}").unwrap();
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// n個の`finish`を順に置き、どれも16段の`Box`の鎖を通して領域のセルを自分の外の`u{k}`に漏らす。
pub fn escape_siblings(n: usize) -> Source {
    let mut text = "import std.Arena (NewArena (..), finish, ref)\n\ndata Box a = | Box a\n\nsame : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () =\n".to_string();
    for k in 1..=n {
        writeln!(text, "  let u{k} = Nil").unwrap();
    }
    for k in 1..=n {
        writeln!(
            text,
            "  let r{k} = (let New own = Arena.new () in finish own (fn rg ->"
        )
        .unwrap();
        text.push_str("    let t0 = ref rg 1\n");
        for level in 1..=16 {
            writeln!(text, "    let t{level} = Box t{}", level - 1).unwrap();
        }
        writeln!(text, "    let s = same u{k} (t16 :: Nil)\n    0))").unwrap();
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// 長さ`n`と`n + 1`の2つの閉路を先送りで作り、その2つを単一化する。
pub fn infinite_coprime(n: usize) -> Source {
    let mut body = String::new();
    boxes(&mut body, "a", "x", n - 1);
    writeln!(
        body,
        "    let p = same z a{}\n    let q = same x a{}",
        n - 1,
        n - 1
    )
    .unwrap();
    boxes(&mut body, "b", "y", n);
    writeln!(
        body,
        "    let r = same w b{n}\n    let s = same y b{n}\n    let c = same x y"
    )
    .unwrap();
    lambda_body("z w x y", &body)
}

/// `n`要素の空のリストのタプルを、`n`個の空のリストの要素に順に束ねる。どの束ねも、幅`n`のタプルを読む。`bad`なら
/// 最後にタプルを`Int`として読み、E2001にする。
fn tuple_binds(n: usize, bad: bool) -> Source {
    let mut text =
        "same : a -> a -> Int\nsame x y = 0\n\nmain : Unit -> <IO> Unit\nmain () =\n".to_string();
    writeln!(
        text,
        "  let t = ({})",
        joined(n, ", ", |_| "Nil".to_string())
    )
    .unwrap();
    for k in 0..n {
        writeln!(text, "  let u{k} = Nil").unwrap();
    }
    for k in 0..n {
        writeln!(text, "  let s{k} = same u{k} (t :: Nil)").unwrap();
    }
    if bad {
        text.push_str("  let bad : Int = t\n");
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// `n`要素の空のリストのタプルを、`n`個の空のリストの要素に順に束ねる。
pub fn wide_tuple_binds(n: usize) -> Source {
    tuple_binds(n, false)
}

/// `wide_tuple_binds`の後で、タプルを`Int`として読む。
pub fn wide_tuple_binds_err(n: usize) -> Source {
    tuple_binds(n, true)
}

/// `n`要素のタプルを1度束ね、`n`個の射影を順に使う。どの射影も幅`n`のタプルを読む。`functions`なら要素は関数で、
/// どの要素のKindも定数の`Unr`でないので、残りの要素の制約を定数の`Unr`として省けず、`discard_projected`が
/// 制約を出す道を通る。
fn projections(n: usize, functions: bool) -> Source {
    let mut text = "main : Unit -> <IO, Panic> Unit\nmain () =\n".to_string();
    if functions {
        writeln!(
            text,
            "  let t = ({})",
            joined(n, ", ", |k| format!("fn y -> y + {k}"))
        )
        .unwrap();
        text.push_str("  let x0 = t.0 0\n");
    } else {
        writeln!(text, "  let t = ({})", joined(n, ", ", |k| k.to_string())).unwrap();
        text.push_str("  let x0 = t.0\n");
    }
    for k in 1..n {
        if functions {
            writeln!(text, "  let x{k} = t.{k} x{}", k - 1).unwrap();
        } else {
            writeln!(text, "  let x{k} = x{} + t.{k}", k - 1).unwrap();
        }
    }
    writeln!(text, "  println (show x{})", n - 1).unwrap();
    program(text)
}

/// `n`要素の整数のタプルを1度束ね、その`n`個の射影を順に足す。
pub fn tuple_projections(n: usize) -> Source {
    projections(n, false)
}

/// `n`個の関数のタプルを1度束ね、その射影を順に呼ぶ。
pub fn tuple_projections_fn(n: usize) -> Source {
    projections(n, true)
}

/// `n`個のフィールドのレコードを1度作り、`n`個の射影を順に使う。どの射影も同じ値の型の節点を読む。`generic`なら
/// フィールドの型は型変数`a`で、射影する関数の本体ではどのフィールドのKindも定数の`Unr`でないので、捨てるフィールドの
/// 制約を省けず、`discard_projected`が制約を出す道を通る。
fn records(n: usize, generic: bool) -> Source {
    let (head, field) = if generic { ("R a", "a") } else { ("R", "Int") };
    let mut text = format!(
        "data {head} = | R {{ {} }}\n\n",
        joined(n, ", ", |k| format!("f{k} : {field}"))
    );
    let value = format!("R {{ {} }}", joined(n, ", ", |k| format!("f{k} = {k}")));
    if generic {
        text.push_str("total : R a -> (a -> a -> a) -> a\ntotal r g =\n  let x0 = r.f0\n");
        for k in 1..n {
            writeln!(text, "  let x{k} = g x{} r.f{k}", k - 1).unwrap();
        }
        writeln!(text, "  x{}\n", n - 1).unwrap();
        writeln!(
            text,
            "main : Unit -> <IO, Panic> Unit\nmain () =\n  println (show (total ({value}) (fn x y -> y)))"
        )
        .unwrap();
    } else {
        writeln!(
            text,
            "main : Unit -> <IO, Panic> Unit\nmain () =\n  let r = {value}\n  let x0 = r.f0"
        )
        .unwrap();
        for k in 1..n {
            writeln!(text, "  let x{k} = x{} + r.f{k}", k - 1).unwrap();
        }
        writeln!(text, "  println (show x{})", n - 1).unwrap();
    }
    program(text)
}

/// `n`個のフィールドのレコードを1度作り、その`n`個の射影を順に足す。
pub fn record_projections(n: usize) -> Source {
    records(n, false)
}

/// 型変数のフィールドのレコードを射影し、渡された関数で順に畳む。
pub fn record_projections_poly(n: usize) -> Source {
    records(n, true)
}

/// `n`個の型変数のフィールドのレコードを、汎用の関数`mk`で`n`個作り、それぞれを1回射影する。値ごとに型の節点が違う。
/// 射影する`run`は呼ばれず、幅はLIRに届かない。`generic`なら`run`が受け取った値で作るので、どのフィールドも型変数の型で、
/// 捨てれば`Unr`の制約が要る。
fn mk_records(n: usize, generic: bool) -> Source {
    let mut text = format!(
        "data R a = | R {{ {} }}\n\nmk : a -> R a\nmk x = R {{ {} }}\n\n",
        joined(n, ", ", |k| format!("f{k} : a")),
        joined(n, ", ", |k| format!("f{k} = x"))
    );
    if generic {
        text.push_str("pick : a -> a -> a\npick x y = y\n\n");
        text.push_str("run : a -> a\nrun x =\n  let x0 = (mk x).f0\n");
        for k in 1..n {
            writeln!(text, "  let x{k} = pick x{} (mk x).f{k}", k - 1).unwrap();
        }
    } else {
        text.push_str("run : Unit -> <Panic> Int\nrun () =\n  let x0 = (mk 0).f0\n");
        for k in 1..n {
            writeln!(text, "  let x{k} = x{} + (mk {k}).f{k}", k - 1).unwrap();
        }
    }
    writeln!(
        text,
        "  x{}\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\"",
        n - 1
    )
    .unwrap();
    program(text)
}

/// 型変数の`n`個のフィールドのレコードを、汎用の関数で`n`個作り、それぞれを1回射影する。射影ごとにすべてのフィールドの
/// 型を作ればnの2乗になる。
pub fn mk_projections(n: usize) -> Source {
    mk_records(n, false)
}

/// `mk_projections`のレコードを、型変数の型の値から作る。射影ごとに、捨てるフィールドの数だけ制約を出せばnの2乗になる。
pub fn mk_projections_poly(n: usize) -> Source {
    mk_records(n, true)
}

/// 型変数の`n`通りの組のタプルを、それぞれフィールドに持つレコードを`n`個作り、1回ずつ射影する。型変数はおよそ
/// log2(n)個なので、フィールドの型変数の組ごとに制約を出せばnの2乗になる。`run`は呼ばれない。
pub fn subset_projections(n: usize) -> Source {
    let params = (n + 1).next_power_of_two().trailing_zeros() as usize;
    let field = |k: usize| {
        let held = (0..params).filter(|p| (k + 1) >> p & 1 == 1);
        let held: Vec<String> = held.map(|p| format!("a{p}")).collect();
        match &held[..] {
            [only] => format!("f{k} : {only}"),
            _ => format!("f{k} : ({})", held.join(", ")),
        }
    };
    let vars = joined(params, " ", |p| format!("a{p}"));
    let arrows = joined(params, " -> ", |p| format!("a{p}"));
    let args = joined(params, " ", |p| format!("x{p}"));
    let mut text = format!(
        "data R {vars} = | R {{ {} }}\n\nmk : {arrows} -> R {vars}\nmk {args} = mk {args}\n\n\
         run : {arrows} -> Int\nrun {args} =\n",
        joined(n, ", ", field)
    );
    for k in 0..n {
        writeln!(text, "  let y{k} = (mk {args}).f{k}").unwrap();
    }
    writeln!(text, "  0\n\n{MAIN_OK}").unwrap();
    program(text)
}

/// `n`要素のタプルの型のフィールドを`n`回射影する。射影ごとにフィールドの型を作ればnの2乗になる。`run`は呼ばれない。
pub fn big_field_projections(n: usize) -> Source {
    let mut text = format!(
        "data Big a = | Big {{ big : ({}), x : Int }}\n\nrun : Big a -> Int\nrun o =\n",
        joined(n, ", ", |_| "a".to_string())
    );
    for k in 0..n {
        writeln!(text, "  let y{k} = o.big").unwrap();
    }
    writeln!(text, "  o.x\n\n{MAIN_OK}").unwrap();
    program(text)
}

/// `n`個のエフェクトを並べたrowの引数を持つレコードと、そのrowの矢印の`n`個のフィールド。ラベルをフィールドごとに写せば、
/// フィールドの型がnの2乗のラベルを持つ。
fn row_arg(n: usize, field: &str, run: impl FnOnce(&mut String, &str)) -> Source {
    let mut text = String::new();
    for k in 0..n {
        writeln!(text, "effect E{k} where\n  op{k} : Unit -> Unit\n").unwrap();
    }
    let fields = joined(n, ", ", |k| format!("f{k} : Unit -> <e> Int"));
    writeln!(text, "data H <e> = | H {{ {field}{fields} }}\n").unwrap();
    let value = format!("H <{}>", joined(n, ", ", |k| format!("E{k}")));
    run(&mut text, &value);
    writeln!(text, "\n{MAIN_OK}").unwrap();
    program(text)
}

/// `row_arg`のフィールドを1回ずつ射影する。`run`は呼ばれない。
pub fn row_arg_projections(n: usize) -> Source {
    row_arg(n, "", |text, value| {
        writeln!(text, "run : {value} -> Int\nrun r =").unwrap();
        for k in 0..n {
            writeln!(text, "  let x{k} = r.f{k}").unwrap();
        }
        writeln!(text, "  1").unwrap();
    })
}

/// `row_arg`の値を1回更新する。更新はすべてのフィールドの型を持つ。`run`は呼ばれない。
pub fn row_arg_update(n: usize) -> Source {
    row_arg(n, "v : Int, ", |text, value| {
        writeln!(text, "run : {value} -> {value}\nrun r = {{ r | v = 1 }}").unwrap();
    })
}

/// 呼び出しの包含を閉じる形の土台。`data`の宣言の後に`Store`を宣言し、`run`のラムダの本体に`body`の行を書く。
fn store_body(data: &str, body: &str) -> Source {
    let mut text = format!(
        "{data}effect Store s where\n  put : s -> Unit\n\nrun : Unit -> Int\nrun () =\n  let h = fn () ->\n"
    );
    text.push_str(body);
    text.push_str("    0\n  0\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\"\n");
    program(text)
}

/// `n`個のローカルのラムダ`f{k}`の行。
fn local_lambdas(body: &mut String, n: usize) {
    for k in 0..n {
        writeln!(body, "    let f{k} = fn u -> 0").unwrap();
    }
}

/// `n`個のローカルのラムダ`g{k}`のタプルを`put`した後で、別の`n`個のラムダを呼ぶ。今のrowのラベルの型引数は、
/// 開いたrow変数を`n`個持つ。
pub fn open_label_calls(n: usize) -> Source {
    let mut body = String::new();
    open_tuple(&mut body, n);
    body.push_str("    let _ = put t\n");
    local_lambdas(&mut body, n);
    for k in 0..n {
        writeln!(body, "    let _ = f{k} ()").unwrap();
    }
    store_body("", &body)
}

/// `n`個の開いたrowを持つ関数のタプル`t`の行。
fn open_tuple(body: &mut String, n: usize) {
    for k in 0..n {
        writeln!(body, "    let g{k} = fn u -> 0").unwrap();
    }
    writeln!(
        body,
        "    let t = ({})",
        joined(n, ", ", |k| format!("g{k}"))
    )
    .unwrap();
}

/// どれも1つの型を`put`してローカルのラムダを呼ぶ`n`個のラムダ。呼び出しの今のrowは、ラムダごとに別で、同じ
/// `n`個の開いたrow変数を持つ型のラベルを持つ。
pub fn open_label_lambdas(n: usize) -> Source {
    let mut body = String::new();
    open_tuple(&mut body, n);
    local_lambdas(&mut body, n);
    for k in 0..n {
        writeln!(
            body,
            "    let l{k} = fn u ->\n      let _ = put t\n      f{k} ()"
        )
        .unwrap();
    }
    store_body("", &body)
}

/// `Box`の鎖の深い型`v{n}`を`put`した後で、`n`個のローカルのラムダを呼ぶ。どの呼び出しの今のrowも、深い型の
/// ラベルを持つ。
pub fn deep_label_calls(n: usize) -> Source {
    let mut body = String::new();
    boxes(&mut body, "v", "0", n);
    writeln!(body, "    let _ = put v{n}").unwrap();
    local_lambdas(&mut body, n);
    for k in 0..n {
        writeln!(body, "    let _ = f{k} ()").unwrap();
    }
    store_body(BOX, &body)
}

/// `l{k}`が`Box`の鎖の`v{k+1}`を`put`してローカルのラムダ`f{k}`を呼ぶ`n`個のラムダ。どのラムダの今のrowも、
/// 同じ鎖の違う深さの型のラベルを持つ。
pub fn nested_label_lambdas(n: usize) -> Source {
    let mut body = String::new();
    boxes(&mut body, "v", "0", n);
    local_lambdas(&mut body, n);
    for k in 0..n {
        writeln!(
            body,
            "    let l{k} = fn u ->\n      let _ = put v{}\n      f{k} ()",
            k + 1
        )
        .unwrap();
    }
    store_body(BOX, &body)
}

const BOX: &str = "data Box a = | Box a\n\n";

/// `n`個の整数を葉にする、タプルの平衡木の式。大きな型を、入れ子の深さと幅を抑えて作る。
fn tuple_tree(n: usize) -> String {
    let mut nodes = vec!["1".to_string(); n];
    while nodes.len() > 1 {
        nodes = nodes
            .chunks(2)
            .map(|pair| match pair {
                [left, right] => format!("({left}, {right})"),
                _ => pair[0].clone(),
            })
            .collect();
    }
    nodes.pop().expect("a tree has a leaf")
}

/// 1つの大きな型の状態を持ち、`return`を省く`n`個のhandler。どのhandlerも、捨てる状態の型を診断のために書き出す。
/// 節は状態を`_`で受けるので、大きな型を持つ局所は`t`だけで、型のdumpは`n`に比例する。`linear`なら、線形な状態を
/// 持つhandlerを最後に1つ足し、それがE3004になる。
fn shared_state(n: usize, linear: bool) -> Source {
    let mut text = String::new();
    if linear {
        text.push_str("import std.MutArray\n\n");
    }
    text.push_str(
        "effect Ask where\n  ask : Unit -> Int\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n",
    );
    writeln!(text, "  let t = {}", tuple_tree(n)).unwrap();
    for _ in 0..n {
        text.push_str("  let _ = handle ask () from t with\n    | fn ask () _ -> (1, t)\n");
    }
    if linear {
        text.push_str("  let _ = handle ask () from (t, MutArray.make 1 0) with\n    | fn ask () s -> (1, s)\n");
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// `n`個の整数を葉にするタプルの平衡木を状態に持ち、`return`を省くhandlerを`n`個並べる。
pub fn handlers_shared_state(n: usize) -> Source {
    shared_state(n, false)
}

/// `handlers_shared_state`に、線形な状態を持つhandlerを1つ足す。
pub fn handlers_shared_state_err(n: usize) -> Source {
    shared_state(n, true)
}

/// `f{i}`が`f{i-1}`をhandleする`n`個の関数の鎖と、そのどれもhandleする`n`個のhandleを持つ`main`。`main`の`i`番目の
/// handleは、`f{i}`の中のhandleを特殊化した後でだけ特殊化できる。
pub fn handlers_unlock_chain(n: usize) -> Source {
    let mut text = String::from(
        "effect Ask where\n  ask : Unit -> Int\n\nf0 : Unit -> <Ask, Panic> Int\nf0 () = ask () + 1\n\n",
    );
    for i in 1..n {
        writeln!(
            text,
            "f{i} : Unit -> <Ask, Panic> Int\nf{i} () = (handle f{} () with\n    | fn ask () -> {i}) + ask ()\n",
            i - 1
        )
        .unwrap();
    }
    text.push_str("main : Unit -> <IO, Panic> Unit\nmain () =\n");
    for i in 0..n {
        writeln!(
            text,
            "  let _ = handle f{i} () with\n    | fn ask () -> {i}"
        )
        .unwrap();
    }
    text.push_str("  println \"ok\"\n");
    program(text)
}

/// `n`個の`ident`のカリー化した適用。optimizeの後のLIRは、`n − 10`個の引数を持つ`apply`を1つ持つ。
pub fn curry(n: usize) -> Source {
    program(format!(
        "ident : a -> a\nident x = x\n\nrun : Unit -> Int\nrun () =\n  {}5\n\nmain : Unit -> <IO> Unit\nmain () = println (show (run ()))\n",
        "ident ".repeat(n)
    ))
}

/// `n`個の型引数を持つ1つの`data`と、それを`n`個の引数のコンストラクタの適用で作る値。コンストラクタのKindの
/// スキームは、部分適用のjoinの変数を補助の変数として持つので、組の数は型引数の数に比例する
/// (docs/spec/types.mdの「推論」)。
pub fn type_params(n: usize) -> Source {
    let mut text = String::new();
    for i in 0..n {
        writeln!(text, "data T{i} =\n  | C{i}\n").unwrap();
    }
    let params: String = (0..n).map(|i| format!(" a{i}")).collect();
    let types: String = (0..n).map(|i| format!(" T{i}")).collect();
    let values: String = (0..n).map(|i| format!(" C{i}")).collect();
    writeln!(text, "data Big{params} =\n  | Big{params}\n").unwrap();
    writeln!(text, "mk : Big{types}\nmk = Big{values}\n").unwrap();
    text.push_str("main : Unit -> <IO> Unit\nmain () = println \"ok\"\n");
    program(text)
}

/// 呼び出しの引数を持つ値の土台。`g`は`IO`を起こすので、どの引数も呼び出しとして残る。
const CALLED_G: &str = "g : Int -> <IO> Int\ng x =\n  println \"a\"\n  x\n\n";

/// 引数がどれも呼び出しである`n`個のフィールドのコンストラクタの適用。値は`main`まで生きるので、幅はLIRに届く。
pub fn con_calls(n: usize) -> Source {
    let fields = " Int".repeat(n);
    let args: String = (0..n).map(|i| format!(" (g {i})")).collect();
    let rest = " _".repeat(n - 1);
    program(format!(
        "{CALLED_G}data D =\n  | C{fields}\n\nrun : Unit -> <IO> D\nrun () = C{args}\n\nmain : Unit -> <IO> Unit\nmain () =\n  match run () with\n    | C a{rest} -> println (show a)\n"
    ))
}

/// `con_calls`と同じものを、`n`個の欄のレコードとそのリテラルで書く。`main`はすべての欄を名指すパターンで`f0`を読む。
pub fn record_calls(n: usize) -> Source {
    let fields = joined(n, ", ", |k| format!("f{k} : Int"));
    let values = joined(n, ", ", |k| format!("f{k} = g {k}"));
    let names = joined(n, ", ", |k| format!("f{k}"));
    program(format!(
        "{CALLED_G}data R =\n  | R {{ {fields} }}\n\nrun : Unit -> <IO> R\nrun () = R {{ {values} }}\n\nmain : Unit -> <IO> Unit\nmain () =\n  match run () with\n    | R {{ {names} }} -> println (show f0)\n"
    ))
}

/// 互いを輪に呼ぶ`n`個の多相な関数。どの関数も次の関数を部分適用してから2回呼ぶので、1つのSCCの`n`個の宣言が
/// Kind変数の成分を共有し、どの宣言の残す制約もその成分の間だけを歩けば足りる(docs/spec/types.mdの「推論」)。
pub fn ring(n: usize) -> Source {
    let mut text = String::new();
    for i in 0..n {
        let next = (i + 1) % n;
        writeln!(
            text,
            "f{i} : a -> Int -> <Panic> Int\nf{i} x n =\n  if n < 1 then 0\n  else\n    let g = f{next} x\n    g (n - 1) + g (n - 2)\n"
        )
        .unwrap();
    }
    text.push_str(MAIN_OK);
    program(text)
}

/// `ring`の各関数が、部分適用した次の関数をコールバック`k`の呼び出しをまたいで持つ形。部分適用の型の下に`a`と`k`の
/// 型があるので、どのメンバーのスキームにも3つの持ち越しの組が残る(docs/spec/types.mdの「推論」)。
pub fn ring_carry(n: usize) -> Source {
    let mut text = String::new();
    for i in 0..n {
        let next = (i + 1) % n;
        writeln!(
            text,
            "f{i} : a -> (Int -> <e> Unit) -> Int -> <Panic | e> Int\nf{i} x k n =\n  if n < 1 then 0\n  else\n    let g = f{next} x k\n    let _ = k n\n    g (n - 1) + g (n - 2)\n"
        )
        .unwrap();
    }
    text.push_str(MAIN_OK);
    program(text)
}

/// 型が`b`の`n + 1`個の値を入れ子のタプルの鎖`y{i}`に積み、その最後を捕まえる`n`個のラムダが、それぞれ違うrow変数の
/// 呼び出しをまたいで鎖を持つ。持ち越しの値の側はどれも同じ鎖の下にあり、rowの側だけが違う。
pub fn ring_carry_diag(n: usize) -> Source {
    let rows = joined(n, ", ", |i| format!("(Unit -> <e{}> Unit)", i + 1));
    let gs = joined(n, ", ", |i| format!("g{}", i + 1));
    let mut text = format!(
        "keep : a -> Int\nkeep x = keep x\n\nf : (Unit -> b) -> ({rows}) -> Int\nf mkb gs =\n  let ({gs}) = gs\n"
    );
    for i in 0..=n {
        writeln!(text, "  let w{i} = mkb ()").unwrap();
    }
    text.push_str("  let y0 = w0\n");
    for i in 1..=n {
        writeln!(text, "  let y{i} = (y{}, w{i})", i - 1).unwrap();
    }
    for i in 1..=n {
        writeln!(
            text,
            "  let h{i} = fn u ->\n    g{i} ()\n    y{n}\n  let r{i} = keep h{i}"
        )
        .unwrap();
    }
    text.push_str("  0\n\n");
    text.push_str(MAIN_OK);
    program(text)
}

/// `n`段の閉包を包む関数の鎖`q{i}`と、その最後を呼ぶ`n`個の関数の輪。`q0`が輪の`f0`を呼ぶので、鎖も輪と同じSCCに
/// 入り、SCCのメンバーは`2n + 1`個になる。
pub fn q_members(n: usize) -> Source {
    let mut text = "wrap : (Int -> <Panic> Int) -> Int -> <Panic> Int\nwrap g = fn x -> g x\n\n\
                    q0 : Unit -> <Panic> (Int -> <Panic> Int)\nq0 () =\n  let k = f0 0\n  fn x -> x + k\n\n"
        .to_string();
    for i in 1..=n {
        writeln!(
            text,
            "q{i} : Unit -> <Panic> (Int -> <Panic> Int)\nq{i} () = wrap (q{} ())\n",
            i - 1
        )
        .unwrap();
    }
    for i in 0..n {
        let next = (i + 1) % n;
        writeln!(
            text,
            "f{i} : Int -> <Panic> Int\nf{i} n = if n == 0 then (q{n} ()) 0 else f{next} (n - 1)\n"
        )
        .unwrap();
    }
    text.push_str(MAIN_OK);
    program(text)
}

/// `n`個の型引数を持つ1つのエフェクト。
pub fn effect_params(n: usize) -> Source {
    let params: String = (0..n).map(|k| format!(" a{k}")).collect();
    program(format!(
        "effect E{params} where\n  op : Unit -> Unit\n\n{MAIN_OK}"
    ))
}

/// `n`個の型引数を持つ`data`と、そのすべてに`Int`を渡した型を引数に持つ関数。
pub fn type_args(n: usize) -> Source {
    let params: String = (0..n).map(|k| format!(" a{k}")).collect();
    let args = " Int".repeat(n);
    program(format!(
        "data Big{params} =\n  | Big\n\nf : Big{args} -> Int\nf b = 1\n\n{MAIN_OK}"
    ))
}

/// `n`個のフィールドを持つ1つのコンストラクタ。`construct`なら`main`がそれを適用する。
fn ctor(n: usize, construct: bool) -> Source {
    let fields = " Int".repeat(n);
    let main = if construct {
        format!(
            "main : Unit -> <IO> Unit\nmain () =\n  let c = C{}\n  println \"ok\"\n",
            " 1".repeat(n)
        )
    } else {
        MAIN_OK.to_string()
    };
    program(format!("data D =\n  | C{fields}\n\n{main}"))
}

/// `n`個のフィールドを持つ1つのコンストラクタ。
pub fn ctor_fields(n: usize) -> Source {
    ctor(n, false)
}

/// `ctor_fields`と、`main`の中のその適用。
pub fn construct(n: usize) -> Source {
    ctor(n, true)
}

/// `n`個のフィールドのレコードと、そのリテラルの値`r`。`tail`は後に足す宣言である。
fn record_value(n: usize, tail: &str) -> Source {
    let fields = joined(n, ", ", |k| format!("f{k} : Int"));
    let values = joined(n, ", ", |k| format!("f{k} = 0"));
    program(format!(
        "data R =\n  | R {{ {fields} }}\n\nr : R\nr = R {{ {values} }}\n\n{tail}{MAIN_OK}"
    ))
}

/// `n`個のフィールドのレコードと、そのリテラルの値。
pub fn record_lit(n: usize) -> Source {
    record_value(n, "")
}

/// `record_lit`と、すべてのフィールドを名指すパターン。
pub fn record_pat(n: usize) -> Source {
    let names = joined(n, ", ", |k| format!("f{k}"));
    record_value(
        n,
        &format!("g : R -> Int\ng x =\n  match x with\n    | R {{ {names} }} -> f0\n\n"),
    )
}

/// `record_lit`と、すべてのフィールドを書き換える更新。
pub fn record_update(n: usize) -> Source {
    let values = joined(n, ", ", |k| format!("f{k} = 0"));
    record_value(n, &format!("g : R -> R\ng x = {{ x | {values} }}\n\n"))
}

/// `main`の中の、`n`個の引数のラムダ。
pub fn lambda_params(n: usize) -> Source {
    let params = joined(n, " ", |k| format!("a{k}"));
    program(format!(
        "main : Unit -> <IO> Unit\nmain () =\n  let f = fn {params} -> a0\n  println \"ok\"\n"
    ))
}

/// `main`の中の、`n`個の引数の局所の関数。
pub fn local_params(n: usize) -> Source {
    let params = joined(n, " ", |k| format!("a{k}"));
    program(format!(
        "main : Unit -> <IO> Unit\nmain () =\n  let g {params} = a0\n  println \"ok\"\n"
    ))
}

/// ディレクトリの形の`main.em`。`imports`の後で`value`を書き出す。
fn printing(imports: &str, value: &str) -> (String, String) {
    (
        "main.em".to_string(),
        format!("{imports}\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show {value})\n"),
    )
}

/// `M{k}`が`M{k+1}`をimportする`n`個のモジュールの鎖。`cycle`なら、最後のモジュールをディレクトリ`D`に置いて`M0`を
/// importする。同じディレクトリの中の循環はエラーでないためである(docs/spec/modules.mdの「importの循環」)。
fn module_chain(n: usize, cycle: bool) -> Source {
    let mut files = vec![printing("import M0\n", "M0.v0")];
    for k in 0..n - 1 {
        let next = k + 1;
        let dir = if cycle && next == n - 1 { "D." } else { "" };
        files.push((
            format!("M{k}.em"),
            format!("import {dir}M{next}\n\npub v{k} : Int\nv{k} = M{next}.v{next}\n"),
        ));
    }
    let k = n - 1;
    let (path, import) = if cycle {
        (format!("D/M{k}.em"), "import M0\n\n")
    } else {
        (format!("M{k}.em"), "")
    };
    files.push((path, format!("{import}pub v{k} : Int\nv{k} = 0\n")));
    files
}

/// `M{k}`が`M{k+1}`をimportする`n`個のモジュールの鎖と、`M0`を使う`main`。
pub fn import_chain(n: usize) -> Source {
    module_chain(n, false)
}

/// `import_chain`の最後のモジュールが最初をimportする。同じディレクトリの中の循環はエラーでないので、最後のモジュー
/// ルをディレクトリ`D`に置く。
pub fn import_cycle(n: usize) -> Source {
    module_chain(n, true)
}

/// `main.em`が`n`個のモジュールをimportする。
pub fn imports_fan(n: usize) -> Source {
    let imports: String = (0..n).map(|k| format!("import M{k}\n")).collect();
    let mut files = vec![printing(&imports, "M0.v0")];
    files.extend((0..n).map(|k| (format!("M{k}.em"), format!("pub v{k} : Int\nv{k} = {k}\n"))));
    files
}

/// 根の`p0`から`p{n-1}`まで、次のパッケージにpathの依存を持つ`n`個のパッケージの鎖。依存はどれも根の下の兄弟の
/// ディレクトリで、モジュールのimportも鎖になる。
pub fn package_chain(n: usize) -> Source {
    let mut files = vec![
        printing("import p1.L1\n", "L1.v1"),
        (
            "eml.toml".to_string(),
            "[package]\nname = \"p0\"\n[dependencies]\np1 = { path = \"p1\" }\n".to_string(),
        ),
    ];
    for k in 1..n {
        let next = k + 1;
        let mut manifest = format!("[package]\nname = \"p{k}\"\n");
        let module = if next < n {
            writeln!(
                manifest,
                "[dependencies]\np{next} = {{ path = \"../p{next}\" }}"
            )
            .unwrap();
            format!("import p{next}.L{next}\n\npub v{k} : Int\nv{k} = L{next}.v{next}\n")
        } else {
            format!("pub v{k} : Int\nv{k} = 0\n")
        };
        files.push((format!("p{k}/eml.toml"), manifest));
        files.push((format!("p{k}/src/L{k}.em"), module));
    }
    files
}

/// `n`段のディレクトリの下のモジュール。
pub fn deep_dir(n: usize) -> Source {
    vec![
        printing(&format!("import {}M\n", "D.".repeat(n)), "M.v"),
        (
            format!("{}M.em", "D/".repeat(n)),
            "pub v : Int\nv = 0\n".to_string(),
        ),
    ]
}

/// 表の見出し、ドットの鍵、`levels`段のインラインの表を重ねたmanifest。インラインの表はどれも`inline`個の鍵の
/// ドットの鍵を持つ。
pub fn manifest_nest(header: usize, dotted: usize, levels: usize, inline: usize) -> Source {
    let key = |keys: usize| vec!["a"; keys].join(".");
    let manifest = format!(
        "[{}]\n{} = {}1{}\n",
        key(header),
        key(dotted),
        format!("{{{} = ", key(inline)).repeat(levels),
        "}".repeat(levels)
    );
    vec![
        ("main.em".to_string(), hello(0).remove(0).1),
        ("eml.toml".to_string(), manifest),
    ]
}

/// `manifest_nest`の全段を重ねた本文の前に、`toml`の再帰の番人が81段目を読み飛ばす行を置いたmanifest。
/// `toml`は読み飛ばしの後で後ろの深い木を組むので、番人のない解析を回す数えは、後ろの本文を見落とす。
pub fn manifest_bypass() -> Source {
    let mut files = manifest_nest(80, 80, 80, 80);
    files[1].1 = format!(
        "x = {}{{{{{}\n{}",
        "[".repeat(81),
        "]".repeat(81),
        files[1].1
    );
    files
}

/// `n`要素のタプルのパターンを1つ持つ`match`。網羅性の検査は特殊化でn個の列の行を作る。
pub fn tuple_pat(n: usize) -> Source {
    let types = joined(n, ", ", |_| "Int".to_string());
    let names = joined(n, ", ", |k| format!("a{k}"));
    program(format!(
        "f : ({types}) -> Int\nf t =\n  match t with\n    | ({names}) -> 1\n\n{MAIN_OK}"
    ))
}

/// `n`個のフィールドのコンストラクタのパターンを1つ持つ`match`。
pub fn con_pat(n: usize) -> Source {
    let fields = " Int".repeat(n);
    let names: String = (0..n).map(|k| format!(" a{k}")).collect();
    program(format!(
        "data B =\n  | B{fields}\n\nf : B -> Int\nf t =\n  match t with\n    | B{names} -> 1\n\n{MAIN_OK}"
    ))
}

/// `main`の中で、`n`個の`Some 1`のタプルを`Some _`のタプルと`_`の2つの腕で調べる。完全でない列が要素ごとに続くので、
/// 網羅性の検査の行列は要素の数だけ深くなる。
pub fn tuple_some(n: usize) -> Source {
    let values = joined(n, ", ", |_| "Some 1".to_string());
    let pats = joined(n, ", ", |_| "Some _".to_string());
    program(format!(
        "main : Unit -> <IO> Unit\nmain () =\n  let r = match ({values}) with\n    | ({pats}) -> 1\n    | _ -> 0\n  println (show r)\n"
    ))
}

/// `n`個のリテラルの選択肢を持つorパターンの腕と`_`の腕。
pub fn or_alts(n: usize) -> Source {
    let alternatives = joined(n, " | ", |k| k.to_string());
    program(format!(
        "f : Int -> Int\nf x =\n  match x with\n    | {alternatives} -> 1\n    | _ -> 0\n\n{MAIN_OK}"
    ))
}

/// `n`個のコンストラクタをすべて選択肢に持つorパターンの腕。
pub fn or_ctor(n: usize) -> Source {
    let constructors: String = (0..n).map(|k| format!("  | K{k}\n")).collect();
    let alternatives = joined(n, " | ", |k| format!("K{k}"));
    program(format!(
        "data C =\n{constructors}\nf : C -> Int\nf x =\n  match x with\n    | {alternatives} -> 1\n\n{MAIN_OK}"
    ))
}

/// 長さ`k mod 100 + 1`のリストのパターンを`::`で書いた`n`個の腕と`_`の腕。同じ長さの腕は前の腕が覆うので、
/// 届かない腕の警告(E4004)になる。
pub fn cons_arms(n: usize) -> Source {
    let mut text = "f : List Int -> Int\nf xs =\n  match xs with\n".to_string();
    for k in 0..n {
        let heads: String = (0..=k % 100).map(|i| format!("a{i} :: ")).collect();
        writeln!(text, "    | {heads}[] -> {k}").unwrap();
    }
    text.push_str("    | _ -> 0\n\n");
    text.push_str(MAIN_OK);
    program(text)
}

/// `S`の入れ子が`k mod depth`段の`n`個の腕と`_`の腕。同じ深さの腕は前の腕が覆うので、届かない腕の警告(E4004)になる。
fn nat_arms(n: usize, depth: usize) -> Source {
    let mut text = "data N =\n  | Z\n  | S N\n\nf : N -> Int\nf x =\n  match x with\n".to_string();
    for k in 0..n {
        let d = k % depth;
        writeln!(text, "    | {}Z{} -> {k}", "S (".repeat(d), ")".repeat(d)).unwrap();
    }
    text.push_str("    | _ -> 0\n\n");
    text.push_str(MAIN_OK);
    program(text)
}

/// 深さ8までの`S`の鎖のパターンを持つ`n`個の腕。
pub fn many_arms(n: usize) -> Source {
    nat_arms(n, 8)
}

/// `many_arms`と同じものを、深さ50までの鎖で書く。
pub fn many_arms_nested(n: usize) -> Source {
    nat_arms(n, 50)
}

/// `n`個の腕がそれぞれ違う文字列の定数を積んで、自分を末尾で呼ぶループ。ループの中のアドレスを周の間持ち続けると、
/// レジスタ割り当ての仕事が大きさの2乗を超えて伸びる (docs/spec/native.mdの「`eml_enter`」)。
pub fn loop_literals(n: usize) -> Source {
    let mut text = "step : Int -> List String -> Int -> <IO, Panic> Int\nstep n out acc =\n  if n == 0 then acc\n  else match acc with\n".to_string();
    for i in 0..n {
        writeln!(
            text,
            "    | {} -> step (n - 1) (\"word{i}\" :: out) (acc + {})",
            3 * i,
            i % 5 + 1
        )
        .unwrap();
    }
    text.push_str("    | _ -> step (n - 1) out (acc % 7)\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (step 100 [] 1))\n");
    program(text)
}

/// `n`要素の`Bool`のタプルの、最後の要素だけが`True`の等式。先頭からの列はどれも`_`だけなので既定の行列が`n`段続き、
/// 漏れの例`(_, …, _, False)`はその鎖を上りながら組む。
pub fn tuple_default(n: usize) -> Source {
    let types = joined(n, ", ", |_| "Bool".to_string());
    let pats = joined(n, ", ", |k| {
        (if k + 1 == n { "True" } else { "_" }).to_string()
    });
    program(format!("f : ({types}) -> Int\nf ({pats}) = 0\n\n{MAIN_OK}"))
}
