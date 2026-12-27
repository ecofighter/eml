//! 持ち越し(docs/spec/effects.mdの「継続の多重度と持ち越し規則」)の黄金の値。種から決まるランダムな本体を検査し、
//! 持ち越しのパスが出す制約とE3006を`tests/golden/carries.txt`と比べる。持ち越しのパスの作りを変えても、報告が
//! 変わらないことを確かめるためである。`Table`の制約はクレートの外から読めないので、単体テストに置く。
//!
//! 制約の列そのものは比べない。同じ値と同じ多重度の境界の制約のうち、呼び出しの範囲が最も前のものだけを、出した順で
//! 比べる。報告に使われるのはこれで、ほかの制約は出す数も順も自由である。型の線形性の変数の番号も、`kind_bound`を
//! 呼ぶ順で決まるので、変数であることだけを書く。
//!
//! 同じ呼び出しを同じ多重度の境界でまたぐ値が2つ以上あれば、それらを出した順も書く(`order`の行)。`residual`は
//! 出どころの範囲が同じ持ち越しのうち先に出したものを残すので、値をまたいだ順は呼んだ側のE3006に現れる。
//!
//! 黄金のファイルは500個の本体を持ち、普段のテストは先頭の50個だけを調べる。取り直すには、`EML_UPDATE_GOLDEN=1`を
//! 付けて`--ignored`の双子を流す。生成器を変えるとすべての本体が変わるので、持ち越しの結果が変わっていないことを
//! 先に確かめてから取り直す。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

use eml_diagnostics::{Diagnostic, FileId, Label, SourceFiles, TextRange, TextSize};
use eml_hir::Program;

use crate::kind::{Bound, CarriedValue, KindReason, Provenance};
use crate::ty::{Linearity, Multiplicity};

const TOTAL: usize = 500;
const PREFIX: usize = 50;
/// 1つのプログラムにまとめる本体の数。Preludeの検査を本体ごとに繰り返さないためにまとめる。
const BATCH: usize = 50;
/// 式の入れ子の深さの上限。
const DEPTH: usize = 2;
/// 持ち越しの違反に共通の注記。黄金のファイルが大きくならないように、短い印で書く。
const RESUME_NOTE: &str = "a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again";

const DECLARATIONS: &str = "\
import std.FileIn (FileIn)
import std.MutArray

effect Choose where
  multi choose : Unit -> Bool

effect Pick where
  multi pick : Int -> Bool

effect Ask where
  ask : Unit -> Int

step : a -> <Choose> a
step x = if choose () then x else x

other : a -> <Pick> a
other x = if pick 0 then x else x

both : a -> <Choose, Pick> a
both x = if choose () && pick 1 then x else x

asks : a -> <Ask> a
asks x = if ask () == 0 then x else x

keep : a -> a
keep x = x

pass : a -> b -> b
pass _ y = y

pick2 : a -> a -> <Choose> (a, a)
pick2 x y = if choose () then (x, y) else (y, x)

stage : a -> <Choose> (b -> <Pick> (a, b))
stage x = if choose () then (fn y -> if pick 2 then (x, y) else (x, y)) else (fn y -> (x, y))

";

const EFFECTS: &str = "<Choose, Pick, Ask, IO, Panic | e>";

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

#[derive(Clone, PartialEq)]
enum Ty {
    Int,
    Bool,
    /// シグネチャの型変数`a`。線形性が決まらないので、持ち越しの制約は変数になる。
    Var,
    /// 線形な型。持ち越すとE3006になる。
    File,
    Pair(Box<Ty>, Box<Ty>),
    List(Box<Ty>),
}

impl Ty {
    fn random(rng: &mut Rng, depth: usize) -> Ty {
        match rng.below(if depth < 1 { 6 } else { 4 }) {
            0 => Ty::Int,
            1 => Ty::Bool,
            2 => Ty::Var,
            3 => Ty::File,
            4 => Ty::Pair(
                Box::new(Ty::random(rng, depth + 1)),
                Box::new(Ty::random(rng, depth + 1)),
            ),
            _ => Ty::List(Box::new(Ty::random(rng, depth + 1))),
        }
    }
}

/// 1つの関数の本体を作る状態。
struct Writer {
    rng: Rng,
    scope: Vec<(String, Ty)>,
    names: usize,
    /// 呼べる補助の関数。補助の関数の中では呼ばないので、どの宣言も再帰しない。
    aux: Option<String>,
}

impl Writer {
    fn fresh(&mut self, prefix: &str) -> String {
        self.names += 1;
        format!("{prefix}{}", self.names)
    }

    fn atom(&mut self, ty: &Ty) -> String {
        let candidates: Vec<String> = self
            .scope
            .iter()
            .filter(|(_, t)| t == ty)
            .map(|(name, _)| name.clone())
            .collect();
        if !candidates.is_empty() && self.rng.chance(85) {
            return candidates[self.rng.below(candidates.len())].clone();
        }
        match ty {
            Ty::Int => self.rng.below(3).to_string(),
            Ty::Bool => ["True", "False"][self.rng.below(2)].to_string(),
            Ty::Var => "x".to_string(),
            Ty::File => "(FileIn.open \"f\")".to_string(),
            Ty::Pair(a, b) => format!("({}, {})", self.atom(a), self.atom(b)),
            Ty::List(element) => format!("[{}]", self.atom(element)),
        }
    }

    /// 型`ty`の1行の式。引数の位置にそのまま置けるよう、複合の形は括弧で囲む。
    fn expr(&mut self, ty: &Ty, depth: usize) -> String {
        if depth >= DEPTH || self.rng.chance(30) {
            return self.atom(ty);
        }
        let next = depth + 1;
        match self.rng.below(12) {
            0 | 1 => {
                let function = self.function();
                format!("({function} {})", self.expr(ty, next))
            }
            // カリー化した適用の鎖。矢印ごとに違うrowを持つ
            2 => {
                let count = 2 + self.rng.below(2);
                let chain: Vec<String> = (0..count).map(|_| self.function()).collect();
                format!("({} {})", chain.join(" "), self.expr(ty, next))
            }
            3 => match self.aux.clone() {
                Some(aux) => format!("({aux} {} g)", self.expr(ty, next)),
                None => self.atom(ty),
            },
            4 => {
                let condition = self.expr(&Ty::Bool, next);
                let then = self.expr(ty, next);
                let other = if self.rng.chance(25) {
                    self.panic(next)
                } else {
                    self.expr(ty, next)
                };
                format!("(if {condition} then {then} else {other})")
            }
            5 => {
                let (scrutinee_ty, scrutinee) = self.scrutinee(next);
                let mut arms = String::new();
                for first in [true, false] {
                    let (pattern, bound) = self.pattern(&scrutinee_ty, first);
                    let scope = self.scope.len();
                    self.scope.extend(bound);
                    let guard = self.expr(&Ty::Bool, next);
                    let body = self.expr(ty, next);
                    self.scope.truncate(scope);
                    write!(arms, "| {pattern} when {guard} -> {body} ").unwrap();
                }
                let last = self.expr(ty, next);
                format!("(match {scrutinee} with {arms}| _ -> {last})")
            }
            6 => {
                if self.rng.chance(50) {
                    format!("((fn u -> {}) ())", self.expr(ty, next))
                } else {
                    format!("(keep (fn u -> {}) ())", self.expr(ty, next))
                }
            }
            7 | 8 => match ty {
                Ty::Int => match self.rng.below(3) {
                    0 => "(ask ())".to_string(),
                    _ => format!(
                        "({} + {})",
                        self.expr(&Ty::Int, next),
                        self.expr(&Ty::Int, next)
                    ),
                },
                Ty::Bool => match self.rng.below(3) {
                    0 => "(choose ())".to_string(),
                    1 => format!("(pick {})", self.expr(&Ty::Int, next)),
                    _ => format!(
                        "({} == {})",
                        self.expr(&Ty::Int, next),
                        self.expr(&Ty::Int, next)
                    ),
                },
                Ty::Pair(a, b) => {
                    if a == b && self.rng.chance(50) {
                        format!("(pick2 {} {})", self.expr(a, next), self.expr(a, next))
                    } else {
                        format!("(stage {} {})", self.expr(a, next), self.expr(b, next))
                    }
                }
                _ => format!("(step (asks {}))", self.expr(ty, next)),
            },
            _ => match ty {
                Ty::Pair(a, b) => format!("({}, {})", self.expr(a, next), self.expr(b, next)),
                Ty::List(element) => {
                    let count = 2 + self.rng.below(2);
                    let items: Vec<String> = (0..count).map(|_| self.expr(element, next)).collect();
                    format!("[{}]", items.join(", "))
                }
                _ => format!("(both {})", self.expr(ty, next)),
            },
        }
    }

    /// 戻らない呼び出し。引数の中の呼び出しは、この経路で手放す線形な値をまたぐ(docs/spec/linearity.mdの
    /// 「暗黙の後始末」)。
    fn panic(&mut self, depth: usize) -> String {
        let function = self.function();
        format!("panic (show ({function} {}))", self.expr(&Ty::Int, depth))
    }

    /// 照合する値。線形な値や型変数の値を照合すると、ガードの呼び出しがその値をまたぐ。
    fn scrutinee(&mut self, depth: usize) -> (Ty, String) {
        let ty = Ty::random(&mut self.rng, 1);
        let shown = self.expr(&ty, depth);
        (ty, shown)
    }

    /// ガードを持つ腕のパターンと、それが束縛する変数。`Int`の1つ目の腕はリテラルにする。
    fn pattern(&mut self, ty: &Ty, first: bool) -> (String, Option<(String, Ty)>) {
        if *ty == Ty::Int && first {
            return ("0".to_string(), None);
        }
        let name = self.fresh("m");
        (name.clone(), Some((name, ty.clone())))
    }

    fn function(&mut self) -> String {
        ["step", "other", "both", "asks", "keep"][self.rng.below(5)].to_string()
    }

    /// `indent`の字下げで、文をいくつか書いてから型`ty`の末尾の式を書く。文が束縛した名前は、ブロックの外へ出さない。
    fn block(&mut self, out: &mut String, indent: usize, ty: &Ty, level: usize) {
        let scope = self.scope.len();
        let count = if level == 0 {
            2 + self.rng.below(2)
        } else {
            1 + self.rng.below(2)
        };
        for _ in 0..count {
            self.statement(out, indent, level);
        }
        let tail = self.expr(ty, 0);
        line(out, indent, &tail);
        self.scope.truncate(scope);
    }

    fn statement(&mut self, out: &mut String, indent: usize, level: usize) {
        let ty = Ty::random(&mut self.rng, 0);
        let kinds = if level < 1 { 18 } else { 8 };
        let kind = match self.rng.below(kinds) {
            // 入れ子の文は、ブロックを持たない形だけにする
            6 if level >= 1 => 12,
            7 if level >= 1 => 13,
            kind => kind,
        };
        match kind {
            0 | 1 => {
                let value = self.expr(&ty, 0);
                let name = self.fresh("v");
                line(out, indent, &format!("let {name} = {value}"));
                self.scope.push((name, ty));
            }
            2 => {
                let argument = self.expr(&Ty::Int, 0);
                if self.rng.chance(50) {
                    line(out, indent, &format!("g {argument}"));
                } else {
                    let condition = self.expr(&Ty::Bool, 0);
                    line(
                        out,
                        indent,
                        &format!("if {condition} then g {argument} else ()"),
                    );
                }
            }
            3 => {
                let value = self.expr(&Ty::File, 0);
                line(out, indent, &format!("FileIn.close {value}"));
            }
            4 => {
                // 部分適用を束縛し、後で残りを渡す
                let first = self.expr(&ty, 0);
                let function = self.fresh("h");
                line(out, indent, &format!("let {function} = stage {first}"));
                let other = Ty::random(&mut self.rng, 1);
                if self.rng.chance(60) {
                    self.statement(out, indent, level + 1);
                }
                let second = self.expr(&other, 0);
                let name = self.fresh("v");
                line(out, indent, &format!("let {name} = {function} {second}"));
                self.scope
                    .push((name, Ty::Pair(Box::new(ty), Box::new(other))));
            }
            5 => self.match_statement(out, indent, ty, level),
            6 => {
                let function = self.fresh("h");
                line(out, indent, &format!("let {function} = fn u ->"));
                self.block(out, indent + 2, &ty, level + 1);
                if self.rng.chance(50) {
                    self.statement(out, indent, level + 1);
                }
                let name = self.fresh("v");
                line(out, indent, &format!("let {name} = {function} ()"));
                self.scope.push((name, ty));
            }
            7 | 8 => self.handle_statement(out, indent, ty, level),
            9 => self.var_statement(out, indent, ty, level),
            12 => self.if_without_else(out, indent, level),
            13 => self.panic_branch(out, indent),
            14 | 15 => self.local_function(out, indent, ty, level),
            16 => self.recursive_functions(out, indent, ty, level),
            17 => self.panic_block(out, indent, ty, level),
            _ => {
                let value = self.expr(&ty, 0);
                let name = self.fresh("v");
                line(out, indent, &format!("let {name} = {value}"));
                self.scope.push((name, ty));
            }
        }
    }

    /// `else`のない`if`。直前に束縛した値を`then`の枝だけで使うので、その値は枝の中の使いだけで生きている。
    fn if_without_else(&mut self, out: &mut String, indent: usize, level: usize) {
        let ty = [Ty::Var, Ty::File][self.rng.below(2)].clone();
        let value = self.expr(&ty, 1);
        let held = self.fresh("w");
        line(out, indent, &format!("let {held} = {value}"));
        let condition = self.expr(&Ty::Bool, 1);
        let used = if ty == Ty::File {
            format!("FileIn.close {held}")
        } else {
            format!("g (pass {held} 0)")
        };
        if level < 1 && self.rng.chance(50) {
            line(out, indent, &format!("if {condition} then"));
            let scope = self.scope.len();
            self.statement(out, indent + 2, level + 1);
            line(out, indent + 2, &used);
            self.scope.truncate(scope);
        } else {
            line(out, indent, &format!("if {condition} then {used}"));
        }
    }

    /// 片方の枝が戻らない呼び出しで終わり、直前に開いたファイルをもう片方の枝だけで閉じる。条件は呼び出しを
    /// 持たないので、そのファイルが最初にまたぐのは戻らない呼び出しの引数の中である。
    fn panic_branch(&mut self, out: &mut String, indent: usize) {
        let file = self.fresh("z");
        line(out, indent, &format!("let {file} = FileIn.open \"z\""));
        let panic = self.panic(1);
        line(
            out,
            indent,
            &format!("if True then FileIn.close {file} else {panic}"),
        );
    }

    /// 値を返す枝と、文をいくつか書いてから戻らない呼び出しで終わる枝。
    fn panic_block(&mut self, out: &mut String, indent: usize, ty: Ty, level: usize) {
        let name = self.fresh("v");
        line(out, indent, &format!("let {name} ="));
        let condition = self.expr(&Ty::Bool, 1);
        line(out, indent + 2, &format!("if {condition} then"));
        self.block(out, indent + 4, &ty, level + 1);
        line(out, indent + 2, "else");
        let scope = self.scope.len();
        self.statement(out, indent + 4, level + 1);
        let panic = self.panic(0);
        line(out, indent + 4, &panic);
        self.scope.truncate(scope);
        self.scope.push((name, ty));
    }

    /// 再帰しないローカル関数。外の値を捕まえる。
    fn local_function(&mut self, out: &mut String, indent: usize, ty: Ty, level: usize) {
        let function = self.fresh("l");
        let parameter_ty = Ty::random(&mut self.rng, 1);
        let parameter = self.fresh("p");
        line(out, indent, &format!("let {function} {parameter} ="));
        let scope = self.scope.len();
        self.scope.push((parameter, parameter_ty.clone()));
        self.block(out, indent + 4, &ty, level + 1);
        self.scope.truncate(scope);
        if self.rng.chance(40) {
            self.statement(out, indent, level + 1);
        }
        let argument = self.expr(&parameter_ty, 1);
        let name = self.fresh("v");
        line(out, indent, &format!("let {name} = {function} {argument}"));
        self.scope.push((name, ty));
    }

    /// 自分を参照するローカル関数と、互いを呼ぶ組。組の型は`Unr`に限られるので、捕まえるのは型変数の値`x`である。
    ///
    /// 宣言は再帰しないままで、宣言のSCCはどれもメンバーが1つで自分への辺がない。ローカル関数の組はSCCにならない。
    /// `scc::components`はトップレベルの項目への参照だけを辺にし、組の関数は単相のまま囲む宣言の本体の中で検査して、
    /// 組ごとにKindを解くことはないためである。再帰するSCCの持ち越しの残し方は、この黄金の値にかからない。
    fn recursive_functions(&mut self, out: &mut String, indent: usize, ty: Ty, level: usize) {
        let function = self.fresh("l");
        let parameter_ty = Ty::random(&mut self.rng, 1);
        let parameter = self.fresh("p");
        let mutual = self.rng.chance(50);
        let callee = if mutual {
            self.fresh("l")
        } else {
            function.clone()
        };
        line(out, indent, &format!("let {function} {parameter} ="));
        let scope = self.scope.len();
        self.scope.push((parameter.clone(), parameter_ty.clone()));
        let condition = self.expr(&Ty::Bool, 1);
        line(
            out,
            indent + 4,
            &format!("if {condition} then {callee} {parameter} else"),
        );
        self.block(out, indent + 6, &ty, level + 1);
        self.scope.truncate(scope);
        if mutual {
            let parameter = self.fresh("p");
            line(
                out,
                indent,
                &format!("and {callee} {parameter} = {function} (pass x {parameter})"),
            );
        }
        let argument = self.expr(&parameter_ty, 1);
        let name = self.fresh("v");
        line(out, indent, &format!("let {name} = {function} {argument}"));
        self.scope.push((name, ty));
    }

    fn match_statement(&mut self, out: &mut String, indent: usize, ty: Ty, level: usize) {
        let name = self.fresh("v");
        line(out, indent, &format!("let {name} ="));
        let (scrutinee_ty, scrutinee) = self.scrutinee(0);
        line(out, indent + 2, &format!("match {scrutinee} with"));
        let (pattern, bound) = self.pattern(&scrutinee_ty, true);
        let scope = self.scope.len();
        self.scope.extend(bound);
        let guard = self.expr(&Ty::Bool, 0);
        let first = self.expr(&ty, 0);
        line(
            out,
            indent + 4,
            &format!("| {pattern} when {guard} -> {first}"),
        );
        self.scope.truncate(scope);
        let (pattern, bound) = self.pattern(&scrutinee_ty, false);
        self.scope.extend(bound);
        let guard = self.expr(&Ty::Bool, 0);
        line(out, indent + 4, &format!("| {pattern} when {guard} ->"));
        self.block(out, indent + 8, &ty, level + 1);
        self.scope.truncate(scope);
        let last = self.expr(&ty, 0);
        line(out, indent + 4, &format!("| _ -> {last}"));
        self.scope.push((name, ty));
    }

    /// 節の形を変えて、隠れた継続、handlerの状態、`return`の節の捕まえる値をそれぞれ作る。
    fn handle_statement(&mut self, out: &mut String, indent: usize, ty: Ty, level: usize) {
        // 本体だけが使う値を直前に束縛し、間に呼び出しを置く。その値は本体に捕まえられることだけで生きている
        let mut ty = ty;
        let mut held = None;
        if self.rng.chance(30) {
            ty = [Ty::Var, Ty::File][self.rng.below(2)].clone();
            let value = self.expr(&ty, 1);
            let name = self.fresh("w");
            line(out, indent, &format!("let {name} = {value}"));
            let between = self.fresh("c");
            line(out, indent, &format!("let {between} = (choose ())"));
            held = Some(name);
        }
        let name = self.fresh("v");
        line(out, indent, &format!("let {name} ="));
        let shape = self.rng.below(4);
        let operation = if shape == 1 { "both" } else { "asks" };
        let argument = match held {
            Some(held) => held,
            None => self.expr(&ty, 1),
        };
        let inner = format!("({operation} {argument})");
        let state = Ty::random(&mut self.rng, 1);
        if shape == 3 {
            let init = self.expr(&state, 0);
            line(out, indent + 2, &format!("handle {inner} from {init} with"));
        } else {
            line(out, indent + 2, &format!("handle {inner} with"));
        }
        let scope = self.scope.len();
        match shape {
            0 => {
                let resume = self.fresh("k");
                line(out, indent + 4, &format!("| ctl ask () {resume} ->"));
                self.statement(out, indent + 8, level + 1);
                let value = self.expr(&Ty::Int, 0);
                line(out, indent + 8, &format!("{resume} {value}"));
            }
            1 => {
                let resume = self.fresh("k");
                line(out, indent + 4, &format!("| ctl choose () {resume} ->"));
                self.statement(out, indent + 8, level + 1);
                line(out, indent + 8, &format!("{resume} True"));
            }
            2 => {
                line(out, indent + 4, "| fn ask () ->");
                self.block(out, indent + 8, &Ty::Int, level + 1);
            }
            _ => {
                let held = self.fresh("s");
                line(out, indent + 4, &format!("| fn ask () {held} ->"));
                self.scope.push((held.clone(), state));
                self.statement(out, indent + 8, level + 1);
                line(out, indent + 8, &format!("(1, {held})"));
            }
        }
        self.scope.truncate(scope);
        let result = self.fresh("r");
        self.scope.push((result.clone(), ty.clone()));
        let returned = self.expr(&ty, 1);
        let state = if shape == 3 { " _" } else { "" };
        line(
            out,
            indent + 4,
            &format!("| return {result}{state} -> {returned}"),
        );
        self.scope.truncate(scope);
        self.scope.push((name, ty));
    }

    /// 配列の変数は線形な状態を持つので、範囲の中の呼び出しをまたぐ。
    fn var_statement(&mut self, out: &mut String, indent: usize, ty: Ty, level: usize) {
        let name = self.fresh("v");
        line(out, indent, &format!("let {name} ="));
        let cell = self.fresh("c");
        let array = self.rng.chance(50);
        if array {
            line(out, indent + 2, &format!("var {cell} = MutArray.make 2 0"));
        } else {
            let init = self.expr(&Ty::Int, 0);
            line(out, indent + 2, &format!("var {cell} = {init}"));
        }
        let scope = self.scope.len();
        self.statement(out, indent + 2, level + 1);
        let value = self.expr(&Ty::Int, 0);
        if array {
            line(out, indent + 2, &format!("{cell}[0] <- {value}"));
        } else {
            line(out, indent + 2, &format!("{cell} <- {value}"));
        }
        let tail = self.expr(&ty, 0);
        line(out, indent + 2, &tail);
        self.scope.truncate(scope);
        self.scope.push((name, ty));
    }
}

fn line(out: &mut String, indent: usize, text: &str) {
    writeln!(out, "{:indent$}{text}", "").unwrap();
}

/// `index`番目の本体。補助の関数`aux{index}`と、それを呼べる`run{index}`の2つの宣言にする。
fn case(index: usize) -> String {
    let mut writer = Writer {
        rng: Rng(0xca44 ^ (index as u64).wrapping_mul(0x2545_f491_4f6c_dd1d)),
        scope: vec![
            ("n".to_string(), Ty::Int),
            ("b".to_string(), Ty::Bool),
            ("x".to_string(), Ty::Var),
        ],
        names: 0,
        aux: None,
    };
    let aux = format!("aux{index}");
    let mut out = String::new();
    writeln!(out, "{aux} : a -> (Int -> <e> Unit) -> {EFFECTS} a").unwrap();
    writeln!(out, "{aux} x g =").unwrap();
    writer.scope = vec![("x".to_string(), Ty::Var)];
    writer.block(&mut out, 2, &Ty::Var, 0);
    out.push('\n');

    writer.aux = Some(aux);
    writer.scope = vec![
        ("x".to_string(), Ty::Var),
        ("f".to_string(), Ty::File),
        ("n".to_string(), Ty::Int),
        ("b".to_string(), Ty::Bool),
    ];
    let result = [Ty::Int, Ty::Bool, Ty::Var, Ty::File][writer.rng.below(4)].clone();
    let shown = match result {
        Ty::Int => "Int",
        Ty::Bool => "Bool",
        Ty::Var => "a",
        _ => "FileIn",
    };
    writeln!(
        out,
        "run{index} : a -> (Int -> <e> Unit) -> FileIn -> Int -> Bool -> {EFFECTS} {shown}"
    )
    .unwrap();
    writeln!(out, "run{index} x g f n b =").unwrap();
    writer.block(&mut out, 2, &result, 0);
    out.push('\n');
    out
}

/// 本体の先頭の行からの位置。宣言の位置は前の行にあるので、そのまま書く。
fn position(files: &SourceFiles, file: FileId, start: usize, range: TextRange) -> String {
    let at = |offset| {
        let at = files.line_col(file, offset);
        let line = at.line as usize;
        if line >= start {
            format!("+{}:{}", line - start, at.column)
        } else {
            format!("{line}:{}", at.column)
        }
    };
    format!("{}-{}", at(range.start()), at(range.end()))
}

/// 呼び出しの範囲と多重度の境界ごとの、制約を出した順の番号と値。
type Orders<'a> = BTreeMap<((TextSize, TextSize), &'a str), Vec<(usize, &'a str)>>;

/// 値と多重度の境界の組。並びは値の表示、線形性、境界の順である。
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Group {
    value: String,
    lin: &'static str,
    mult: String,
}

/// 組の中の1つの制約。`index`は持ち越しのパスが出した順の番号である。
struct Candidate {
    index: usize,
    range: TextRange,
    shown: String,
}

/// 関数`name`の持ち越しを、値と多重度の境界ごとに、呼び出しの範囲が最も前の制約だけにして書く。
fn carries_of(
    program: &Program,
    files: &SourceFiles,
    carries: &[crate::kind::Carry],
    start: usize,
    name: &str,
    out: &mut String,
) {
    let mut groups: BTreeMap<Group, Vec<Candidate>> = BTreeMap::new();
    let Some(Provenance::At(origin)) = carries.first().map(|carry| &carry.origin) else {
        return;
    };
    let file = origin.span.file;
    for (index, carry) in carries.iter().enumerate() {
        let Provenance::At(origin) = &carry.origin else {
            panic!("a reliable body gives every carry an origin");
        };
        let KindReason::CarriedAcross { value, multi, call } = &origin.reason else {
            panic!("the carry pass gives `CarriedAcross`");
        };
        let at = |range| position(files, file, start, range);
        let value = match value {
            CarriedValue::Local { name, binding } => format!("local {name} {}", at(*binding)),
            CarriedValue::Temporary(range) => format!("temporary {}", at(*range)),
            CarriedValue::ReturnCapture {
                name,
                binding,
                clause,
            } => format!("return {name} {} {}", at(*binding), at(*clause)),
            CarriedValue::HandlerState { init } => format!("state {}", at(*init)),
            CarriedValue::FnClauseContinuation { clause } => format!("$k {}", at(*clause)),
            CarriedValue::VarState { name, decl } => format!("var {name} {}", at(*decl)),
        };
        let lin = match carry.lin {
            Bound::Const(Linearity::Lin) => "lin",
            Bound::Const(Linearity::Unr) => "unr",
            Bound::Var(_) => "var",
        };
        let mult = match carry.mult {
            Bound::Const(Multiplicity::Multi) => "multi".to_string(),
            Bound::Const(other) => format!("{other:?}"),
            Bound::Var(var) => format!("row{}", var.index()),
        };
        let multi = multi.map_or("-", |op| program[op].name.as_str());
        groups
            .entry(Group { value, lin, mult })
            .or_default()
            .push(Candidate {
                index,
                range: origin.span.range,
                shown: format!("{} {call:?} {multi}", at(origin.span.range)),
            });
    }
    // 呼び出しの範囲と多重度の境界ごとに、残した制約を出した順の番号と値を集める
    let mut orders: Orders<'_> = BTreeMap::new();
    for (group, candidates) in &groups {
        let first = candidates
            .iter()
            .map(|kept| (kept.range.start(), kept.range.end()))
            .min()
            .unwrap();
        let mut kept = Vec::new();
        for candidate in candidates {
            if (candidate.range.start(), candidate.range.end()) == first {
                orders
                    .entry((first, &group.mult))
                    .or_default()
                    .push((candidate.index, &group.value));
                kept.push(candidate.shown.as_str());
            }
        }
        writeln!(
            out,
            "carry {name} {} {} {}: {}",
            group.value,
            group.lin,
            group.mult,
            kept.join(", ")
        )
        .unwrap();
    }
    for (((start_of_call, end_of_call), mult), mut values) in orders {
        values.sort_unstable();
        let mut seen = BTreeSet::new();
        values.retain(|&(_, value)| seen.insert(value));
        if values.len() < 2 {
            continue;
        }
        let range = TextRange::new(start_of_call, end_of_call);
        let values: Vec<&str> = values.into_iter().map(|(_, value)| value).collect();
        writeln!(
            out,
            "order {name} {} {mult}: {}",
            position(files, file, start, range),
            values.join(", ")
        )
        .unwrap();
    }
}

fn diagnostic_text(files: &SourceFiles, start: usize, diagnostic: &Diagnostic) -> String {
    let label = |label: &Label| {
        format!(
            "  {} {}\n",
            position(files, label.file, start, label.range),
            label.message
        )
    };
    let mut out = format!("{} {}\n", diagnostic.code, diagnostic.message);
    out.push_str(&label(&diagnostic.primary));
    for secondary in &diagnostic.secondary {
        out.push_str(&label(secondary));
    }
    for note in &diagnostic.notes {
        if note == RESUME_NOTE {
            out.push_str("  [resume]\n");
        } else {
            writeln!(out, "  note: {note}").unwrap();
        }
    }
    for help in &diagnostic.help {
        writeln!(out, "  help: {help}").unwrap();
    }
    out
}

/// `from`から`to`の手前までの本体を1つのプログラムにして検査し、本体ごとの結果を並べる。位置は本体の先頭の行からの
/// 数なので、まとめ方によらない。
fn render_batch(from: usize, to: usize) -> String {
    let mut text = DECLARATIONS.to_string();
    let mut starts = Vec::new();
    for index in from..to {
        starts.push(text.matches('\n').count() + 1);
        text.push_str(&case(index));
    }
    let (program, files) = crate::test_program_with_files(&text);
    let context = crate::context::Context::new(&program);
    let signatures = crate::check::signatures(&program, &context);
    let mut types = crate::TypeStore::new(&program, context.data_kinds.clone());
    let mut results = vec![String::new(); to - from];
    for index in from..to {
        for name in [format!("aux{index}"), format!("run{index}")] {
            let id = program
                .functions()
                .find(|(_, function)| function.name == name)
                .map(|(id, _)| id)
                .unwrap();
            let (mut body, diagnostics) =
                crate::check::check_body(&program, &files, &context, &signatures, id, &mut types)
                    .unwrap();
            // 使用回数の誤り(E3xxx)はランダムな本体では避けられない。型の誤りがあると持ち越しの出どころがなくなる
            assert!(
                body.reliable
                    && diagnostics
                        .iter()
                        .all(|d| d.code.to_string().starts_with("E3")),
                "the generator made an ill-formed program: {name} {:?}\n{}",
                diagnostics,
                case(index)
            );
            carries_of(
                &program,
                &files,
                &body.take_problem().carries,
                starts[index - from],
                if name.starts_with("aux") {
                    "aux"
                } else {
                    "run"
                },
                &mut results[index - from],
            );
        }
    }
    let (_, diagnostics) = crate::check(&program, &files);
    for diagnostic in &diagnostics {
        let line = files
            .line_col(diagnostic.primary.file, diagnostic.primary.range.start())
            .line as usize;
        let at = starts.partition_point(|&start| start <= line);
        assert!(
            at > 0 && diagnostic.code.to_string().starts_with("E3"),
            "the generator made an ill-formed program: {} {} at line {line}",
            diagnostic.code,
            diagnostic.message
        );
        if diagnostic.code.to_string() == "E3006" {
            let shown = diagnostic_text(&files, starts[at - 1], diagnostic);
            results[at - 1].push_str(&shown);
        }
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
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/carries.txt")
}

fn golden() -> String {
    // 改行の変換を受けた作業ツリーでも比べられるようにする
    std::fs::read_to_string(golden_path())
        .expect("the golden file")
        .replace("\r\n", "\n")
}

/// 違うときに最初に食い違う本体だけを、そのソースと食い違う行と一緒に示す。ファイル全体を出すと読めない。
fn assert_same(actual: &str, expected: &str) {
    let mut actual_blocks = actual.split("## ").skip(1);
    let mut expected_blocks = expected.split("## ").skip(1);
    for index in 0.. {
        match (actual_blocks.next(), expected_blocks.next()) {
            (None, None) => return,
            (actual, expected) if actual == expected => {}
            (actual, expected) => {
                let actual = actual.unwrap_or("");
                let expected = expected.unwrap_or("");
                let at = actual
                    .lines()
                    .zip(expected.lines())
                    .take_while(|(a, e)| a == e)
                    .count();
                panic!(
                    "case {index} differs\n{}\nexpected: {}\nactual:   {}",
                    case(index),
                    expected.lines().nth(at).unwrap_or("<no line>"),
                    actual.lines().nth(at).unwrap_or("<no line>"),
                );
            }
        }
    }
}

#[test]
fn random_bodies_keep_their_carries() {
    let golden = golden();
    let end = golden
        .find(&format!("## {PREFIX}\n"))
        .expect("the golden file holds more than the prefix");
    assert_same(&render(PREFIX), &golden[..end]);
}

#[test]
#[ignore = "full differential set"]
fn all_random_bodies_keep_their_carries() {
    if std::env::var_os("EML_UPDATE_GOLDEN").is_some_and(|value| value == "1") {
        std::fs::write(golden_path(), render(TOTAL)).unwrap();
        return;
    }
    assert_same(&render(TOTAL), &golden());
}
