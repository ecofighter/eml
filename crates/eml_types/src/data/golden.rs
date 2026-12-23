//! `data_kinds`の黄金の値。種つきで作る64組と手で書いた組の宣言の`params`、`lin`、`variance`をスナップショットに取り、
//! 宣言の順を並べ替えても同じ値になることを確かめる (docs/spec/types.mdの「Kind」)。`DataKind`はcrateの外に
//! 出さないので、結合テストでなくここに置く。
//!
//! 組は互いに参照しないので、すべての組を1つのプログラムに並べて1回で読む。組ごとに読むと標準ライブラリを読み直して
//! 普段の実行が1秒を超える。

use std::fmt::Write as _;

use super::data_kinds;

const SETS: usize = 64;
const PERMUTATIONS: u64 = 20;

/// splitmix64。乱数のcrateの版で黄金の値が変わらないように、ここに持つ。
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
    }
}

/// 組の形。鎖は1つの宣言の`Lin`や型引数の使われ方が、並びの順に逆らうか沿うかで1段ずつ伝わる。
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Descending,
    Ascending,
    Mutual,
    Variance,
}

/// 組の宣言の名前と型引数の数。
struct Set {
    names: Vec<String>,
    arity: Vec<usize>,
}

impl Set {
    /// 宣言`target`を、`vars`の型引数か`Int`に適用した型。
    fn apply(&self, rng: &mut Rng, target: usize, vars: usize) -> String {
        let mut text = self.names[target].clone();
        for _ in 0..self.arity[target] {
            write!(text, " {}", atom(rng, vars)).unwrap();
        }
        if self.arity[target] > 0 {
            text = format!("({text})");
        }
        text
    }

    /// 宣言`target`を関数型やタプルで包んだフィールドの型。包み方が、伝わる使われ方と向きを決める。
    fn wrapped(&self, rng: &mut Rng, target: usize, vars: usize) -> String {
        let inner = self.apply(rng, target, vars);
        match rng.below(6) {
            0 => format!("({inner} -> Int)"),
            1 => format!("(Int -> {inner})"),
            2 => format!("({inner}, {})", atom(rng, vars)),
            3 => format!("(({inner} -> Int) -> Int)"),
            _ => inner,
        }
    }

    /// 参照を含まないフィールドの型。
    fn leaf(&self, rng: &mut Rng, vars: usize) -> String {
        match rng.below(8) {
            0 => format!("({} -> Int)", atom(rng, vars)),
            1 => format!("(Int -> {})", atom(rng, vars)),
            2 => format!("(Int -> <Ask {}> Unit)", atom(rng, vars)),
            3 => format!("(once {} -> Int)", atom(rng, vars)),
            4 => format!("({}, {})", atom(rng, vars), atom(rng, vars)),
            _ => atom(rng, vars),
        }
    }
}

/// 型引数か`Int`。型引数が伝わらない組ばかりにならないよう、`Int`は少なくする。
fn atom(rng: &mut Rng, vars: usize) -> String {
    if vars == 0 || rng.below(8) == 0 {
        "Int".to_string()
    } else {
        format!("a{}", 1 + rng.below(vars))
    }
}

/// 1組の宣言を、書く順に返す。
fn set(rng: &mut Rng, number: usize) -> Vec<String> {
    let shape = [
        Shape::Descending,
        Shape::Ascending,
        Shape::Mutual,
        Shape::Variance,
    ][number % 4];
    let count = 2 + rng.below(5);
    let set = Set {
        names: (0..count).map(|k| format!("S{number}D{k}")).collect(),
        arity: (0..count)
            .map(|_| [0, 1, 1, 2, 2, 3][rng.below(6)])
            .collect(),
    };
    let mut decls: Vec<String> = (0..count)
        .map(|k| {
            let vars = set.arity[k];
            let mut fields = Vec::new();
            match shape {
                // 鎖の元は`k = 0`で、ほかは1つ前を指す
                Shape::Descending | Shape::Ascending if k > 0 => {
                    fields.push(set.wrapped(rng, k - 1, vars));
                }
                Shape::Descending | Shape::Ascending => {
                    for _ in 0..vars {
                        fields.push(set.leaf(rng, vars));
                    }
                    if rng.below(2) == 0 {
                        fields.push("(once Int -> Int)".to_string());
                    }
                }
                Shape::Mutual | Shape::Variance => {
                    fields.push(set.wrapped(rng, (k + 1) % count, vars));
                }
            }
            if shape == Shape::Mutual && rng.below(2) == 0 {
                let target = rng.below(count);
                fields.push(set.wrapped(rng, target, vars));
            }
            if shape == Shape::Variance {
                // 閉路の上の向きが合わさるよう、型引数を矢印の両側に置く
                fields.push(set.leaf(rng, vars));
            } else if rng.below(3) == 0 {
                fields.push(set.leaf(rng, vars));
            }
            let mut text = format!("data {}", set.names[k]);
            for i in 1..=vars {
                write!(text, " a{i}").unwrap();
            }
            write!(text, " =\n  | C{}", set.names[k]).unwrap();
            for field in fields {
                write!(text, " {field}").unwrap();
            }
            text.push('\n');
            text
        })
        .collect();
    if shape == Shape::Descending {
        decls.reverse();
    }
    decls
}

/// 生成した組が作らない形。宣言の順にも意味がある。
const WRITTEN: &[&str] = &[
    // `PX`が読む`PY`は、変位が先に決まり、`params`は`PW`の後で決まる
    "data PX a =\n  | PX (PY a)\n",
    "data PY a =\n  | PY (Int -> <Ask a> Unit) (PW a)\n",
    "data PW a =\n  | PW a\n",
    // 閉路の中で、`CY`の`params`だけが後から変わる
    "data CX a =\n  | CX (CY a)\n",
    "data CY a =\n  | CY (Int -> <Ask a> Unit) (CZ a)\n",
    "data CZ a =\n  | CZ (CX a)\n  | CZEnd a\n",
    // ほかの型の引数の中の`data`。`lin`と変位がそこから決まる
    "data NP =\n  | NP (NBox NQ)\n",
    "data NV a =\n  | NV (NBox (NSink a))\n",
    "data NBox a =\n  | NBox a\n",
    "data NQ =\n  | NQ (once Int -> Int)\n",
    "data NSink a =\n  | NSink (a -> Unit)\n",
    // rowのラベルの引数の中の`data`
    "data LR a =\n  | LR (Int -> <Ask (LSink a)> Unit)\n",
    "data LSink a =\n  | LSink (a -> Unit)\n",
];

fn declarations() -> Vec<String> {
    let mut rng = Rng(0x3a11);
    (0..SETS)
        .flat_map(|number| set(&mut rng, number))
        .chain(WRITTEN.iter().map(|decl| decl.to_string()))
        .collect()
}

/// 宣言の名前の順に、1つの宣言を1行にする。名前で並べるので、宣言の順によらない。
fn kinds_of(decls: &[String]) -> String {
    let mut text = "effect Ask a where\n  ask : Unit -> a\n".to_string();
    for decl in decls {
        text.push('\n');
        text.push_str(decl);
    }
    let (loaded, load) = eml_hir::load(
        &eml_hir::Request::file("test.em", text.as_str()),
        &eml_hir::MemorySource(&[]),
    );
    let (def_map, names) = eml_hir::def_map(&loaded);
    let (program, lowering) = eml_hir::lower(&def_map, &loaded.modules);
    // 生成器が読めないプログラムを書くと、比べる値が空や`Error`の型のものになる
    assert!(
        load.is_empty() && names.is_empty() && lowering.is_empty(),
        "{load:?}\n{names:?}\n{lowering:?}"
    );
    let kinds = data_kinds(&program);
    let mut lines: Vec<String> = program
        .types()
        .filter(|(id, _)| id.module == program.entry.unwrap())
        .map(|(id, def)| {
            let kind = &kinds[id];
            let params: Vec<u8> = kind.params.iter().map(|&p| u8::from(p)).collect();
            format!(
                "{} params={params:?} lin={} variance={:?}",
                def.name, kind.lin, kind.variance
            )
        })
        .collect();
    assert_eq!(lines.len(), decls.len());
    lines.sort();
    lines.join("\n")
}

#[test]
fn data_kinds_match_the_golden_values() {
    insta::assert_snapshot!(kinds_of(&declarations()));
}

#[test]
fn the_declaration_order_does_not_change_data_kinds() {
    let decls = declarations();
    let expected = kinds_of(&decls);
    for seed in 0..PERMUTATIONS {
        let mut permuted = decls.clone();
        Rng(seed).shuffle(&mut permuted);
        assert_eq!(kinds_of(&permuted), expected, "seed {seed}");
    }
}
