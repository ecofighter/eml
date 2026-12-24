//! 網羅性と到達可能性の検査 (docs/spec/exhaustiveness.md) の黄金の値。種から決まるランダムなパターンの行列を
//! 検査し、届かない腕と選択肢、漏れの例を`golden/exhaustive_matrices.txt`と比べる。検査の内部の表し方を変えても
//! 結果が1バイトも変わらないことを確かめるためである。
//!
//! 黄金のファイルは2,000個の行列を持ち、普段のテストは先頭の200個だけを調べる。取り直すには、
//! `EML_UPDATE_GOLDEN=1`を付けて`--ignored`の双子を流す。生成器を変えるとすべての行列が変わるので、検査の結果が
//! 変わっていないことを先に確かめてから取り直す。

use std::fmt::Write as _;
use std::path::PathBuf;

use eml_test_support::check;

const TOTAL: usize = 2000;
const PREFIX: usize = 200;
/// 1つのプログラムにまとめる行列の数。Preludeの検査を行列ごとに繰り返さないためにまとめる。
const BATCH: usize = 200;
/// パターンの入れ子の深さの上限。
const DEPTH: usize = 4;
const GUARD_NOTE: &str = "an arm with a guard does not count toward covering a value";

const DECLARATIONS: &str = "\
infixr 5 :+

data Color = | Red | Green | Blue | Cyan | Magenta

data Shape =
  | Dot
  | Line Int Bool
  | Rect { low : Bool, high : Option Bool }

data Tree =
  | Leaf
  | Node Tree Color Tree

data Seq =
  | Stop
  | Int :+ Seq

";

/// SplitMix64。依存を増やさず、どの環境でも同じ列を得るために持つ。
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

enum Ty {
    Int,
    Bool,
    Color,
    Shape,
    Tree,
    Seq,
    Option(Box<Ty>),
    List(Box<Ty>),
    Tuple(Vec<Ty>),
}

impl Ty {
    fn random(rng: &mut Rng, depth: usize) -> Ty {
        let kinds = if depth < 2 { 9 } else { 6 };
        match rng.below(kinds) {
            0 => Ty::Int,
            1 => Ty::Bool,
            2 => Ty::Color,
            3 => Ty::Shape,
            4 => Ty::Tree,
            5 => Ty::Seq,
            6 => Ty::Option(Box::new(Ty::random(rng, depth + 1))),
            7 => Ty::List(Box::new(Ty::random(rng, depth + 1))),
            _ => {
                let len = 2 + rng.below(2);
                Ty::Tuple((0..len).map(|_| Ty::random(rng, depth + 1)).collect())
            }
        }
    }

    fn show(&self) -> String {
        match self {
            Ty::Int => "Int".to_string(),
            Ty::Bool => "Bool".to_string(),
            Ty::Color => "Color".to_string(),
            Ty::Shape => "Shape".to_string(),
            Ty::Tree => "Tree".to_string(),
            Ty::Seq => "Seq".to_string(),
            Ty::Option(inner) => format!("(Option {})", inner.show()),
            Ty::List(inner) => format!("(List {})", inner.show()),
            Ty::Tuple(elements) => {
                let elements: Vec<String> = elements.iter().map(Ty::show).collect();
                format!("({})", elements.join(", "))
            }
        }
    }
}

/// 1つの行列のパターンを作る状態。
struct Shapes {
    rng: Rng,
    /// `_`か変数を置く百分率。列が多いほど高くして、腕が互いに重なるようにする。
    wild: usize,
    /// orパターンを置く百分率。
    or: usize,
    /// 変数の名前を行の中で重ねないための番号。
    variables: usize,
    /// 外側のorパターンの数。orパターンの中では、選択肢ごとに束縛が食い違わないよう、変数も`as`も置かない。
    or_depth: usize,
}

impl Shapes {
    fn variable(&mut self) -> String {
        self.variables += 1;
        format!("v{}", self.variables)
    }

    /// `ty`の型のパターン。引数の位置にそのまま置けるよう、複合の形はすべて括弧で囲む。
    fn pattern(&mut self, ty: &Ty, depth: usize) -> String {
        let pattern = if self.rng.chance(self.wild) {
            if self.or_depth == 0 && self.rng.chance(25) {
                self.variable()
            } else {
                "_".to_string()
            }
        } else if self.rng.chance(self.or) {
            self.or_pattern(ty, depth)
        } else {
            self.constructor(ty, depth)
        };
        let pattern = self.annotate(pattern, ty);
        if self.or_depth == 0 && self.rng.chance(5) {
            format!("({pattern} as {})", self.variable())
        } else {
            pattern
        }
    }

    fn annotate(&mut self, pattern: String, ty: &Ty) -> String {
        if self.rng.chance(8) {
            format!("({pattern} : {})", ty.show())
        } else {
            pattern
        }
    }

    /// 選択肢には、コンストラクタのほかに`_`と入れ子のorパターンを置く。変数の選択肢は、ほかの選択肢にも`as`で
    /// 同じ名前を付けて、束縛をそろえる。
    fn or_pattern(&mut self, ty: &Ty, depth: usize) -> String {
        let shared = (self.or_depth == 0 && self.rng.chance(20)).then(|| self.variable());
        self.or_depth += 1;
        let count = 2 + self.rng.below(2);
        let mut alternatives: Vec<String> = (0..count)
            .map(|_| {
                if self.rng.chance(15) {
                    return "_".to_string();
                }
                let alternative = if self.or_depth < 3 && self.rng.chance(20) {
                    self.or_pattern(ty, depth)
                } else {
                    self.constructor(ty, depth)
                };
                self.annotate(alternative, ty)
            })
            .collect();
        self.or_depth -= 1;
        if let Some(name) = shared {
            let plain = self.rng.below(count);
            for (at, alternative) in alternatives.iter_mut().enumerate() {
                *alternative = if at == plain {
                    name.clone()
                } else {
                    format!("({alternative} as {name})")
                };
            }
        }
        format!("({})", alternatives.join(" | "))
    }

    fn constructor(&mut self, ty: &Ty, depth: usize) -> String {
        // 深さの上限では、引数を持たない形か`_`だけを置く
        let leaf = depth >= DEPTH;
        let next = depth + 1;
        match ty {
            Ty::Int => ["0", "1", "2", "(-1)"][self.rng.below(4)].to_string(),
            Ty::Bool => ["True", "False"][self.rng.below(2)].to_string(),
            Ty::Color => ["Red", "Green", "Blue", "Cyan", "Magenta"][self.rng.below(5)].to_string(),
            Ty::Shape => match self.rng.below(if leaf { 1 } else { 3 }) {
                0 => "Dot".to_string(),
                1 => format!(
                    "(Line {} {})",
                    self.pattern(&Ty::Int, next),
                    self.pattern(&Ty::Bool, next)
                ),
                _ => {
                    let low = self.pattern(&Ty::Bool, next);
                    let high = self.pattern(&Ty::Option(Box::new(Ty::Bool)), next);
                    match self.rng.below(3) {
                        0 => format!("(Rect {{ low = {low} }})"),
                        1 => format!("(Rect {{ high = {high} }})"),
                        _ => format!("(Rect {{ low = {low}, high = {high} }})"),
                    }
                }
            },
            Ty::Tree => match self.rng.below(if leaf { 1 } else { 3 }) {
                0 => "Leaf".to_string(),
                _ => format!(
                    "(Node {} {} {})",
                    self.pattern(&Ty::Tree, next),
                    self.pattern(&Ty::Color, next),
                    self.pattern(&Ty::Tree, next)
                ),
            },
            Ty::Seq => match self.rng.below(if leaf { 1 } else { 3 }) {
                0 => "Stop".to_string(),
                _ => format!(
                    "({} :+ {})",
                    self.pattern(&Ty::Int, next),
                    self.pattern(&Ty::Seq, next)
                ),
            },
            Ty::Option(inner) => match self.rng.below(if leaf { 1 } else { 3 }) {
                0 => "None".to_string(),
                _ => format!("(Some {})", self.pattern(inner, next)),
            },
            Ty::List(inner) => match self.rng.below(if leaf { 1 } else { 4 }) {
                0 => "[]".to_string(),
                1 => {
                    let len = 1 + self.rng.below(2);
                    let items: Vec<String> = (0..len).map(|_| self.pattern(inner, next)).collect();
                    format!("[{}]", items.join(", "))
                }
                _ => format!(
                    "({} :: {})",
                    self.pattern(inner, next),
                    self.pattern(ty, next)
                ),
            },
            Ty::Tuple(elements) => {
                if leaf {
                    return "_".to_string();
                }
                let elements: Vec<String> = elements
                    .iter()
                    .map(|element| self.pattern(element, next))
                    .collect();
                format!("({})", elements.join(", "))
            }
        }
    }
}

/// `index`番目の行列を、関数`f{index}`の宣言にする。行列の半分は等式、残りは`match`で書く。
fn matrix(index: usize) -> String {
    let mut rng = Rng(0x5eed ^ (index as u64).wrapping_mul(0x2545_f491_4f6c_dd1d));
    let width = 1 + rng.below(8);
    let types: Vec<Ty> = (0..width).map(|_| Ty::random(&mut rng, 0)).collect();
    let count = 1 + rng.below(8);
    let equations = rng.chance(50);
    let guards = if rng.chance(40) { 30 } else { 0 };
    let mut shapes = Shapes {
        rng,
        wild: 15 + width * 7,
        // 幅が広いと、行ごとの選択肢の積が大きくなりすぎる
        or: if width <= 3 { 20 } else { 6 },
        variables: 0,
        or_depth: 0,
    };

    let mut out = String::new();
    let parameters: String = types.iter().map(|ty| ty.show() + " -> ").collect();
    writeln!(out, "f{index} : {parameters}Int").unwrap();
    let names: Vec<String> = (0..width).map(|column| format!("x{column}")).collect();
    if !equations {
        let scrutinee = match names.as_slice() {
            [name] => name.clone(),
            names => format!("({})", names.join(", ")),
        };
        writeln!(out, "f{index} {} = match {scrutinee} with", names.join(" ")).unwrap();
    }
    for _ in 0..count {
        shapes.variables = 0;
        // 腕の全体を`_`とのorパターンにする形は`match`でしか書けない。ガードと組にした`_ | A when c`も作る
        let whole_or = !equations && shapes.rng.chance(8);
        shapes.or_depth = usize::from(whole_or);
        let row: Vec<String> = types.iter().map(|ty| shapes.pattern(ty, 1)).collect();
        shapes.or_depth = 0;
        let guarded = shapes.rng.chance(if whole_or { 50 } else { guards });
        let guard = if guarded { " when True" } else { "" };
        if equations {
            writeln!(out, "f{index} {}{guard} = 0", row.join(" ")).unwrap();
        } else {
            let mut pattern = match row.as_slice() {
                [pattern] => pattern.clone(),
                row => format!("({})", row.join(", ")),
            };
            if whole_or {
                pattern = if shapes.rng.chance(50) {
                    format!("_ | {pattern}")
                } else {
                    format!("{pattern} | _")
                };
            }
            writeln!(out, "  | {pattern}{guard} -> 0").unwrap();
        }
    }
    out.push('\n');
    out
}

/// `from`から`to`の手前までの行列を1つのプログラムにして検査し、行列ごとの結果を並べる。行番号は行列の先頭からの
/// 数なので、まとめ方によらない。
fn render_batch(from: usize, to: usize) -> String {
    let mut text = DECLARATIONS.to_string();
    let mut starts = Vec::new();
    for index in from..to {
        starts.push(text.matches('\n').count() + 1);
        text.push_str(&matrix(index));
    }
    let checked = check(text.as_str());
    let mut results = vec![String::new(); to - from];
    for diagnostic in &checked.diagnostics {
        let position = checked
            .files()
            .line_col(diagnostic.primary.file, diagnostic.primary.range.start())
            .to_string();
        let (line, column) = position.split_once(':').expect("a `line:column` position");
        let line: usize = line.parse().unwrap();
        let at = starts.partition_point(|&start| start <= line);
        assert!(
            at > 0 && diagnostic.code.to_string().starts_with("E4"),
            "the generator made an ill-formed program: {} {position} {}\n{}",
            diagnostic.code,
            diagnostic.message,
            at.checked_sub(1)
                .map_or_else(|| DECLARATIONS.to_string(), |at| matrix(from + at))
        );
        let result = &mut results[at - 1];
        write!(
            result,
            "{} +{}:{column}",
            diagnostic.code,
            line - starts[at - 1]
        )
        .unwrap();
        if diagnostic.notes.is_empty() {
            write!(result, " {}", diagnostic.message).unwrap();
        }
        for note in &diagnostic.notes {
            if note == GUARD_NOTE {
                result.push_str(" [guard]");
            } else {
                write!(result, " {note}").unwrap();
            }
        }
        result.push('\n');
    }
    results
        .iter()
        .enumerate()
        .map(|(at, result)| format!("## {}\n{result}", from + at))
        .collect()
}

fn render(count: usize) -> String {
    (0..count)
        .step_by(BATCH)
        .map(|from| render_batch(from, count.min(from + BATCH)))
        .collect()
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/exhaustive_matrices.txt")
}

fn golden() -> String {
    // 改行の変換を受けた作業ツリーでも比べられるようにする
    std::fs::read_to_string(golden_path())
        .expect("the golden file")
        .replace("\r\n", "\n")
}

/// 違うときに最初に食い違う行列だけを、そのソースと一緒に示す。ファイル全体を出すと読めない。
fn assert_same(actual: &str, expected: &str) {
    let mut actual_blocks = actual.split("## ").skip(1);
    let mut expected_blocks = expected.split("## ").skip(1);
    for index in 0.. {
        let (actual, expected) = (actual_blocks.next(), expected_blocks.next());
        if actual.is_none() && expected.is_none() {
            return;
        }
        assert!(
            actual == expected,
            "matrix {index} differs from the golden file\n--- source\n{}--- expected\n{}--- actual\n{}",
            matrix(index),
            expected.unwrap_or("(none)\n"),
            actual.unwrap_or("(none)\n"),
        );
    }
}

#[test]
fn a_prefix_of_the_random_matrices_matches_the_golden_values() {
    let golden = golden();
    let end = golden
        .find(&format!("## {PREFIX}\n"))
        .expect("the golden file holds more matrices than the prefix");
    assert_same(&render(PREFIX), &golden[..end]);
}

#[test]
#[ignore = "full differential set"]
fn all_random_matrices_match_the_golden_values() {
    let actual = render(TOTAL);
    if std::env::var("EML_UPDATE_GOLDEN").as_deref() == Ok("1") {
        std::fs::create_dir_all(golden_path().parent().unwrap()).unwrap();
        std::fs::write(golden_path(), &actual).unwrap();
        return;
    }
    assert_same(&actual, &golden());
}
