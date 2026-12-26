//! `dispatch`のパス(docs/spec/lir.mdの「`switch`の振り分け」)。広い`switch`を、腕の入口で手放す数が線形になる
//! 木に分けること、狭い`switch`を分けないこと、分けた木が元の`switch`と同じ行き先を選ぶことを、LIRのテキストで確かめる。

use eml_lir::text::{read, write};
use eml_lir::{Pass, TermKind, passes_until};

use crate::common::{function, passes_text};

/// `m`本の腕の`switch`。腕kは、腕ごとに`per`個ある文字列のうちk番目の組だけを`keep`に貸して返す。`per`が0なら
/// 腕kはkを返す。どの文字列も1本の腕でしか
/// 生きないので、Perceusは腕ごとに、ほかの腕の文字列をすべて手放す。`default`は何も使わない。
fn owned_arms(m: usize, per: usize) -> String {
    let mut text = String::from(
        "entry f\nfn keep(s.0: obj) -> int {\n  return 1\n}\nfn f(n.0: int) -> int {\n",
    );
    for i in 0..m * per {
        text.push_str(&format!("  let s.{}: obj = const \"a\"\n", i + 1));
    }
    let cases: Vec<String> = (0..m).map(|k| format!("{k} -> b{}", k + 1)).collect();
    text.push_str(&format!(
        "  switch n.0 {{ {}, _ -> b{} }} @\"main.em\":3:5\n",
        cases.join(", "),
        m + 1
    ));
    let mut next = m * per + 1;
    for k in 0..m {
        text.push_str(&format!("b{}:\n", k + 1));
        for j in 0..per {
            let var = next;
            next += 1;
            text.push_str(&format!(
                "  let r.{var}: int = call keep(s.{})\n",
                k * per + j + 1
            ));
        }
        if per == 0 {
            text.push_str(&format!("  return {k}\n"));
        } else {
            text.push_str(&format!("  return r.{}\n", next - 1));
        }
    }
    text.push_str(&format!("b{}:\n  return 0\n}}\n", m + 1));
    text
}

fn after(text: &str, last: Pass) -> String {
    let mut program = read(text).unwrap_or_else(|error| panic!("{error}"));
    passes_until(&mut program, last);
    write(&program)
}

/// 行き先が`FACTOR` + 1 = 9本以下の`switch`は、どの値が何本の腕で死んでも分けない。ここでは8本の腕で死ぬ値が
/// 腕ごとに100個ある。
#[test]
fn a_switch_of_nine_targets_is_never_split() {
    let text = owned_arms(8, 100);
    assert_eq!(after(&text, Pass::Dispatch), after(&text, Pass::Borrow));
}

/// 腕ごとに死ぬ値が少なければ、広い`switch`も分けない。
#[test]
fn a_wide_switch_whose_arms_drop_little_is_not_split() {
    let text = owned_arms(64, 0);
    assert_eq!(after(&text, Pass::Dispatch), after(&text, Pass::Borrow));
}

/// 32本の腕と`default`の`switch`は、根で半分に分かれる。左の半分の17個のパターンは1つのcaseにまとまり、右の半分は
/// 元の`default`を持つ。どちらの子もそれ以上分けない。節点は元のブロックのすぐ後に前順で並び、分けた`switch`の
/// 出どころを持つ。
#[test]
fn a_wide_switch_splits_into_a_tree_whose_rightmost_leaf_has_the_default() {
    let shown = after(&owned_arms(32, 1), Pass::Dispatch);
    let f = function(&shown, "f");
    let heads: Vec<&str> = f
        .lines()
        .filter(|line| line.contains("switch") || line.starts_with('b') && line.len() <= 4)
        .take(5)
        .collect();
    insta::assert_snapshot!(heads.join("\n"), @r#"
      switch n.0 { 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 -> b1, _ -> b2 } @"main.em":3:5
    b1:
      switch n.0 { 0 -> b3, 1 -> b4, 2 -> b5, 3 -> b6, 4 -> b7, 5 -> b8, 6 -> b9, 7 -> b10, 8 -> b11, 9 -> b12, 10 -> b13, 11 -> b14, 12 -> b15, 13 -> b16, 14 -> b17, 15 -> b18, 16 -> b19 } @"main.em":3:5
    b2:
      switch n.0 { 17 -> b20, 18 -> b21, 19 -> b22, 20 -> b23, 21 -> b24, 22 -> b25, 23 -> b26, 24 -> b27, 25 -> b28, 26 -> b29, 27 -> b30, 28 -> b31, 29 -> b32, 30 -> b33, 31 -> b34, _ -> b35 } @"main.em":3:5
    "#);
    // 読み直すと同じテキストになり、借用の段のverifierを通る
    passes_text(&owned_arms(32, 1), Pass::Dispatch);
}

/// 分けた木の節点のブロックは文を持たないので、Perceusが節点のエントリに置く`decref`は、終端の`switch`の出どころを
/// 受ける(docs/spec/lir.mdの「出どころ」)。
#[test]
fn the_drops_at_a_node_take_the_origin_of_its_switch() {
    let shown = after(&owned_arms(32, 1), Pass::Perceus);
    let f = function(&shown, "f");
    let node = f.split("\nb1:\n").nth(1).expect("the node b1");
    let first = node.lines().next().expect("a statement");
    assert_eq!(first, "  decref s.18 @\"main.em\":3:5", "{f}");
}

/// 腕の入口の`decref`の数。分けないと腕ごとにほかの腕の値をすべて手放すので、m(m − 1)個になる。
fn decrefs(shown: &str) -> usize {
    shown
        .lines()
        .filter(|line| line.trim_start().starts_with("decref "))
        .count()
}

/// 4,096本の腕でも、手放す命令は腕の数の16倍と、段ごとの腕の数の和で抑えられる。分けなければ1,600万個を越える
/// (docs/spec/lir.mdの「`switch`の振り分け」)。
#[test]
fn the_drops_of_a_wide_switch_grow_linearly_with_its_arms() {
    const M: usize = 4096;
    let text = owned_arms(M, 1);
    let start = std::time::Instant::now();
    let shown = after(&text, Pass::Reuse);
    let elapsed = start.elapsed();
    let count = decrefs(&shown);
    assert!(count < 32 * M, "{count} decrefs for {M} arms");
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "{M} arms took {elapsed:?}"
    );
}

/// どの腕でも生きている値は、手放さないので見積もりに数えない。腕ごとに自分の文字列だけを使う64本の腕は、合流の後で
/// 使う2,048個の文字列がまたいでも分かれ、手放す命令は腕の数に比例する(docs/spec/lir.mdの「`switch`の振り分け」)。
#[test]
fn values_live_into_every_target_do_not_hold_back_the_split() {
    const M: usize = 64;
    const ACROSS: usize = 2048;
    let mut text = String::from(
        "entry f\nfn keep(s.0: obj) -> int {\n  return 1\n}\nfn f(n.0: int) -> int {\n",
    );
    for i in 1..=M + ACROSS {
        text.push_str(&format!("  let s.{i}: obj = const \"a\"\n"));
    }
    let cases: Vec<String> = (0..M).map(|k| format!("{k} -> b{}", k + 1)).collect();
    text.push_str(&format!(
        "  switch n.0 {{ {}, _ -> b{} }}\n",
        cases.join(", "),
        M + 1
    ));
    let mut next = M + ACROSS + 1;
    for k in 1..=M {
        text.push_str(&format!(
            "b{k}:\n  let r.{next}: int = call keep(s.{k})\n  jump b{}(r.{next})\n",
            M + 2
        ));
        next += 1;
    }
    text.push_str(&format!(
        "b{}:\n  jump b{}(0)\nb{}(j.{next}: int):\n",
        M + 1,
        M + 2,
        M + 2
    ));
    let joined = next;
    for i in 1..=ACROSS {
        text.push_str(&format!(
            "  let r.{}: int = call keep(s.{})\n",
            joined + i,
            M + i
        ));
    }
    text.push_str(&format!("  return j.{joined}\n}}\n"));
    let count = decrefs(&after(&text, Pass::Perceus)) - ACROSS;
    assert!(count < 24 * M, "{count} decrefs for {M} arms");
}

/// どの値でも、木は元の`switch`と同じ行き先を選ぶ。合うcaseのない値は右端の葉の元の`default`へ進む。
#[test]
fn the_tree_decides_what_the_switch_decided() {
    let mut original = read(&owned_arms(40, 1)).unwrap();
    passes_until(&mut original, Pass::Borrow);
    let mut program = read(&owned_arms(40, 1)).unwrap();
    passes_until(&mut program, Pass::Dispatch);
    let before = &original.functions[1];
    let after = &program.functions[1];
    assert!(
        after.blocks.len() > before.blocks.len(),
        "the switch is split"
    );
    // 元の行き先のブロックは、文の同じブロックである
    let target = |function: &eml_lir::LirFn, value: i64| {
        let mut block = 0usize;
        loop {
            let TermKind::Switch { cases, default, .. } = &function.blocks[block].term.kind else {
                return block;
            };
            let next = cases
                .iter()
                .find(|case| case.patterns.contains(&eml_lir::CasePattern::Int(value)))
                .map(|case| case.target)
                .or(*default)
                .expect("a value reaches a target");
            block = next.0 as usize;
            if !function.blocks[block].stmts.is_empty()
                || !matches!(function.blocks[block].term.kind, TermKind::Switch { .. })
            {
                return block;
            }
        }
    };
    for value in -2..44 {
        let (a, b) = (target(before, value), target(after, value));
        assert_eq!(
            write_block(before, a),
            write_block(after, b),
            "the value {value}"
        );
    }
}

/// ブロックの文と終端の種類。番号の振り直しを見ないで比べる。
fn write_block(function: &eml_lir::LirFn, block: usize) -> String {
    let block = &function.blocks[block];
    format!(
        "{:?} {:?}",
        block.stmts.len(),
        std::mem::discriminant(&block.term.kind)
    ) + &block
        .stmts
        .iter()
        .map(|stmt| format!("{:?}", stmt.kind))
        .collect::<String>()
}

/// 見積もりは、腕で使わないscrutineeも、腕の入口で手放す値に数える(docs/spec/lir.mdの「`switch`の振り分け」)。
/// 17本の腕がそれぞれ1つの文字列を使うタグの`switch`は、scrutineeを数えると手放す数の和が289で、閾値の
/// 8·(18 + 17) = 280を超えて分かれる。数えなければ、和は272で閾値は8·(17 + 17) = 272なので、分かれない。
#[test]
fn the_estimate_counts_the_scrutinee() {
    let m = 17;
    let constructors: Vec<String> = (0..m).map(|k| format!("K{k}")).collect();
    let mut text = format!(
        "layout T {{ {}, Z(int) }}\nentry f\nfn keep(s.0: obj) -> int {{\n  return 1\n}}\n\
         fn make(n.0: int) -> tobj {{\n  let z.1: tobj = con T #{m}(n.0)\n  return z.1\n}}\n\
         fn f(n.0: int) -> int {{\n  let c.{}: tobj = call make(n.0)\n",
        constructors.join(", "),
        2 * m + 1
    );
    for i in 1..=m {
        text.push_str(&format!("  let s.{i}: obj = const \"a\"\n"));
    }
    let cases: Vec<String> = (0..m).map(|k| format!("#{k} -> b{}", k + 1)).collect();
    text.push_str(&format!(
        "  switch c.{} T {{ {} }}\n",
        2 * m + 1,
        cases.join(", ")
    ));
    for k in 0..m {
        text.push_str(&format!(
            "b{}:\n  let r.{}: int = call keep(s.{})\n  return r.{}\n",
            k + 1,
            m + 1 + k,
            k + 1,
            m + 1 + k
        ));
    }
    text.push_str("}\n");
    assert_ne!(after(&text, Pass::Dispatch), after(&text, Pass::Borrow));
}
