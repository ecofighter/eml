//! 読むevidenceの検査 (docs/spec/core-ir.mdの「読むevidenceの検査」)。断るのはパスの誤りだけなので、誤ったIRを、
//! テキストで書くか、`optimize`の出力を書き換えて作る。UIテストのプログラムを断らないことは、debugビルドのどのテストも
//! 確かめる。

use crate::common::programs::ui_programs;
use eml_core_ir::text::read;
use eml_core_ir::{Call, Pass, Program, Rhs, StmtKind, Written, optimize, verify_reads};
use eml_lir::MaskRef;

/// `translated`が`optimized`になったときの、検査の結果。
fn verify(translated: &str, optimized: &str) -> String {
    let program = |text: &str| {
        let text = format!("{TABLES}{text}");
        read(&text).unwrap_or_else(|error| panic!("{error}"))
    };
    let written = Written::of(&program(translated));
    match verify_reads(&program(optimized), &written) {
        Ok(()) => "ok".to_string(),
        Err(error) => error.to_string(),
    }
}

const TABLES: &str = "\
layout (,) { (,)(tobj, tobj) }
effect Ask { ask(unit) -> int }
effect Stop { never stop(unit) -> never }
mask #0 = [Ask]
mask #1 = [Stop]
mask #2 = [Ask@1]
entry main
";

/// `return`の節を呼ぶ複製`g{H}`は、handleが消えた後も、節の読むevidenceを読む。
#[test]
fn a_copy_that_calls_a_return_clause_reads_its_effect() {
    let text = |mark: &str| {
        format!(
            "\
fn main() -> int {{
  return 1
}}
yields fn g$return(x.0: int, p.1: unit) -> int {{
  let t.2: int = perform Ask.ask(())
  return t.2
}}
{mark}fn \"g{{H}}\"() -> int {{
  let t.0: int = call g$return(1, ())
  return t.0
}}
"
        )
    };
    let (marked, unmarked) = (text("yields "), text(""));
    assert_eq!(verify(&marked, &marked), "ok");
    insta::assert_snapshot!(verify(&marked, &unmarked), @"a function without the `yields` mark performs `Ask` in `g{H}`");
}

/// 本体のhandlerが答えるのは1つだけなので、`mask`の外側のhandlerを探す操作のevidenceは`main`に残らない。
#[test]
fn an_entry_reads_no_evidence() {
    let text = |mask: &str| {
        format!(
            "\
yields fn main() -> int {{
  let t.0: int = handle Ask(&body) {{ ask: &ask }} return &ret
  return t.0
}}
yields fn body(p.0: unit) -> int {{
  let t.1: int = {mask}call f()
  return t.1
}}
fn ask(p.0: unit, k.1: tobj lin, s.2: unit) -> int {{
  return 1
}}
fn ret(x.0: int, s.1: unit) -> int {{
  return x.0
}}
yields fn f() -> int {{
  let t.0: int = perform Ask.ask(())
  return t.0
}}
"
        )
    };
    let (plain, masked) = (text(""), text("mask #0 "));
    assert_eq!(verify(&plain, &plain), "ok");
    insta::assert_snapshot!(verify(&masked, &masked), @"a function that starts with no evidence reads `Ask` in `main`");
}

/// `par`の子は空の`evv`で動き始めるので、`par`を呼ぶ関数がhandlerの内側にあっても、evidenceを読めない。引数をまだ待つ
/// 関数の本体は、子の中では動かない。
#[test]
fn a_par_child_reads_no_evidence() {
    let text = |left: &str, right: &str| {
        format!(
            "\
fn main() -> int {{
  return 1
}}
yields fn asks(x.0: int, p.1: unit) -> tobj {{
  let t.2: tobj = perform Ask.ask(())
  return t.2
}}
yields fn waits(x.0: int, p.1: unit, y.2: int) -> tobj {{
  let t.3: tobj = perform Ask.ask(())
  return t.3
}}
fn quiet(x.0: int, p.1: unit) -> tobj {{
  return x.0
}}
fn both() -> obj {{
  let l.0: obj = closure {left}(1)
  let r.1: obj = closure {right}(1)
  let t.2: obj = par (,) #0(l.0, r.1)
  return t.2
}}
"
        )
    };
    let children = |left: &str, right: &str| {
        let text = text(left, right);
        verify(&text, &text)
    };
    let refused = "a function that starts with no evidence reads `Ask` in `asks`";
    assert_eq!(children("quiet", "quiet"), "ok");
    assert_eq!(children("asks", "quiet"), refused);
    assert_eq!(children("quiet", "asks"), refused);
    assert_eq!(children("waits", "waits"), "ok");
}

/// 同じ出どころの呼び出しは、translateが書いたもののどれかから、許した書き換えでできたものである。
#[test]
fn a_call_keeps_its_mask_and_its_mark() {
    let text = |call: &str| {
        format!(
            "\
fn main() -> int {{
  return 1
}}
yields fn f(c.0: tobj) -> int {{
  scope s0: function \"f\" @\"a.em\":1:1..3:1
  let t.1: int = {call} @\"a.em\":2:3
  return t.1 @\"a.em\":2:3
}}
fn quiet(p.0: unit) -> int {{
  scope s0: lambda \"main\" @\"a.em\":5:1..5:9
  return 1 @\"a.em\":5:1
}}
yields fn loud(p.0: unit) -> int {{
  scope s0: lambda \"main\" @\"a.em\":6:1..6:9
  let t.1: int = perform Ask.ask(()) @\"a.em\":6:1
  return t.1 @\"a.em\":6:1
}}
"
        )
    };
    let after = |before: &str, after: &str| verify(&text(before), &text(after));
    let lost = "a call lost or changed its `mask` or its `yields` mark in `f`";
    let asks = "mask #0 yields apply c.0(())";
    assert_eq!(after(asks, asks), "ok");
    assert_eq!(after(asks, "yields apply c.0(())"), lost);
    assert_eq!(after(asks, "mask #0 apply c.0(())"), lost);
    assert_eq!(after(asks, "mask #2 yields apply c.0(())"), lost);
    // 知られた関数の呼び出しになれば、yieldしない関数を呼ぶ所だけが`mask`を外せる
    assert_eq!(after(asks, "mask #0 call loud(())"), "ok");
    assert_eq!(after(asks, "call quiet(())"), "ok");
    assert_eq!(after(asks, "call loud(())"), lost);
    // `never`の操作は、yieldしない呼び出しの中でも起こる
    let stops = "mask #1 apply c.0(())";
    assert_eq!(after(stops, "mask #1 call quiet(())"), "ok");
    assert_eq!(after(stops, "call quiet(())"), lost);
}

/// `mask`の付いた呼び出しは、外れた項目を読まない関数だけを展開する。
#[test]
fn a_call_inlined_out_of_its_mask_reads_no_masked_effect() {
    let text = |mask: &str, performed: &str| {
        format!(
            "\
fn main() -> int {{
  return 1
}}
yields fn g(p.0: unit) -> int {{
  scope s0: lambda \"main\" @\"a.em\":5:1..5:9
  return 1 @\"a.em\":5:1
}}
yields fn f(c.0: tobj) -> int {{
  scope s0: function \"f\" @\"a.em\":1:1..3:1
  scope s1: lambda \"main\" @\"a.em\":5:1..5:9 <- @\"a.em\":2:3
  let t.1: int = {mask} yields apply c.0(()) @\"a.em\":2:3
  {performed}
  return t.1 @\"a.em\":2:3
}}
"
        )
    };
    let asked = "let t.2: int = perform Ask.ask(()) @\"a.em\":5:1 s1";
    let drawn = "let t.2: int = extern \"core.Prelude.Num Int.+\"(1, 2) @\"a.em\":5:1 s1";
    let inlined = |mask: &str, performed: &str| {
        let text = text(mask, performed);
        verify(&text, &text)
    };
    assert_eq!(inlined("mask #0", drawn), "ok");
    insta::assert_snapshot!(inlined("mask #0", asked), @"a call inlined out of its mask reads `Ask` in `f`");
    assert_eq!(inlined("mask #2", asked), "ok");
    insta::assert_snapshot!(inlined("mask #1", drawn), @"a call that masks `Stop` is inlined in `f`");
}

fn calls_mut(program: &mut Program) -> Vec<(&str, &mut Call, &mut Option<MaskRef>)> {
    let mut calls = Vec::new();
    for function in &mut program.functions {
        let name = &function.name;
        for stmt in function
            .blocks
            .iter_mut()
            .flat_map(|block| &mut block.stmts)
        {
            if let StmtKind::Let {
                var: _,
                rhs: Rhs::Call { call, mask },
            } = &mut stmt.kind
            {
                calls.push((name.as_str(), call, mask));
            }
        }
    }
    calls
}

/// `program`の`mask`、その項目、項目の数、`apply`の印を1つずつ壊したものと、壊した所。
fn mutants(program: &mut Program) -> Vec<(String, Program)> {
    let masks = program.masks.clone();
    let mut edits: Vec<(usize, String, Option<Vec<_>>)> = Vec::new();
    for (at, (name, call, mask)) in calls_mut(program).into_iter().enumerate() {
        let mut edit = |kind: &str, items| edits.push((at, format!("{name} #{at}: {kind}"), items));
        if matches!(call, Call::Apply { yields: true, .. }) {
            edit("the mark", None);
        }
        let items = mask.map_or(Vec::new(), |mask| masks[mask].to_vec());
        if !items.is_empty() {
            edit("the mask", Some(Vec::new()));
        }
        for item in 0..items.len() {
            if items.len() > 1 {
                let mut less = items.clone();
                less.remove(item);
                edit("an item", Some(less));
            }
            let mut more = items.clone();
            more[item].skip += 1;
            edit("a count", Some(more));
        }
    }
    let mutate = |(at, place, items): (usize, String, Option<Vec<_>>)| {
        let mut mutant = program.clone();
        let new = items.map(|items| (!items.is_empty()).then(|| mutant.masks.intern(items)));
        let (_, call, mask) = calls_mut(&mut mutant).swap_remove(at);
        match (new, call) {
            (Some(new), _) => *mask = new,
            (None, Call::Apply { yields, .. }) => *yields = false,
            (None, _) => unreachable!("only an `apply` has a mark"),
        }
        (place, mutant)
    };
    edits.into_iter().map(mutate).collect()
}

#[test]
fn mutants_are_refused() {
    let mut accepted = Vec::new();
    let mut count = 0;
    let programs = ui_programs().into_iter();
    for program in programs.filter(|program| program.name.contains("effects/mask")) {
        let modules = program.module_refs();
        let source = eml_test_support::with_modules(&program.entry, &modules);
        let mut core = eml_test_support::core_until(source, Pass::Translate);
        let written = Written::of(&core);
        optimize(&mut core);
        for (place, mutant) in mutants(&mut core) {
            count += 1;
            if verify_reads(&mutant, &written).is_ok() {
                accepted.push(format!("{}: {place}", program.name));
            }
        }
    }
    assert_eq!(accepted, Vec::<String>::new());
    // 最適化がこれらの`mask`をすべて消すようになれば、テストは何も確かめない
    assert!(count >= 200, "only {count} mutants");
}
