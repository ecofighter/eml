//! 結合テストの入力 (translate の出力の形) からは作れないものを確かめる。handle と perform の変換が使う補助の関数と、
//! その変換が付ける `Annotations` と、節の呼び出しの地点である。

use crate::text::{read, write};
use crate::{Program, Rhs, StmtKind, TermKind, verify_evidence};
use eml_lir::{BlockId, FnIdx, MaskItem, Prim};
use rustc_hash::{FxHashMap, FxHashSet};

use super::split::{Annotations, split};
use super::{Helpers, Trio};

fn program(text: &str) -> Program {
    read(text).unwrap_or_else(|error| panic!("{error}\n{text}"))
}

/// 出どころを消したプログラム。書き手は出どころをいつも書くので、出どころを見ないテストはこれを書く。`src/`の
/// テストは`eml_test_support`を使えない(docs/implementation/testing.md)。
fn erase_origins(program: &Program) -> Program {
    let mut program = program.clone();
    for function in &mut program.functions {
        for block in &mut function.blocks {
            for stmt in &mut block.stmts {
                stmt.at = eml_lir::At::NONE;
            }
            block.term.at = eml_lir::At::NONE;
        }
        let generated = eml_lir::Source::generated(&function.name);
        let index = match program
            .sources
            .iter()
            .position(|source| *source == generated)
        {
            Some(index) => index,
            None => {
                program.sources.push(generated);
                program.sources.len() - 1
            }
        };
        function.scopes = vec![eml_lir::Scope {
            source: eml_lir::SourceId(index as u32),
            parent: None,
        }];
    }
    program
}

fn shown(program: &Program) -> String {
    let shown = write(&erase_origins(program));
    if let Err(error) = verify_evidence(program) {
        panic!("the output must verify: {error}\n{shown}");
    }
    shown
}

fn split_named(program: &mut Program, name: &str, annotations: &Annotations) {
    let index = program
        .functions
        .iter()
        .position(|function| function.name == name)
        .unwrap_or_else(|| panic!("no `{name}`"));
    split(
        program,
        FnIdx(index as u32),
        annotations,
        &mut Helpers::default(),
    );
}

#[test]
fn helpers_have_their_final_form() {
    // `prompt$` は `resume$` と `rewind$` を参照するので、まとめて作られる。同じ項目の `mask$` は1つである
    let mut program = program(
        "effect State { get(unit) -> tobj }\nentry main\nfn main() -> unit {\n  return ()\n}\n",
    );
    let mut helpers = Helpers::default();
    let id = helpers.id(&mut program);
    let prompt = helpers.prompt(&mut program);
    let state = mask(&mut helpers, &mut program, item(0, 0, 1));
    assert_eq!(helpers.id(&mut program), id);
    assert_eq!(helpers.prompt(&mut program), prompt);
    assert_eq!(mask(&mut helpers, &mut program, item(0, 0, 1)), state);
    insta::assert_snapshot!(shown(&program), @r#"
    effect State { get(unit) -> tobj }
    entry main
    yields fn id$(x.0: tobj poly) -> tobj poly {
      return x.0
    }
    fn main() -> unit {
      return ()
    }
    yields fn "mask$[State]"(k.0: tobj poly, v.1: tobj poly) -> tobj poly {
      mask #0 = [State]
      let w.2: evv = prim evv_get()
      let m.3: evv = prim evv_mask[#0](w.2)
      let u.4: unit = prim evv_set(m.3)
      let r.5: tobj poly = yields apply k.0(v.1)
      let y.6: int = prim yielding()
      switch y.6 { 0 -> b2, _ -> b1 }
    b1:
      let u.7: unit = drop r.5
      let k.8: tobj poly = prim yield_cont_take()
      let k.9: tobj poly = closure "mask$[State]"(k.8)
      let u.10: unit = prim yield_cont_set(k.9)
      let d.11: obj poly = prim dummy()
      return d.11
    b2:
      let u.12: unit = prim evv_set(w.2)
      return r.5
    }
    yields fn prompt$(ev.0: ev lin, ret.1: tobj poly, x.2: tobj poly) -> tobj poly {
      let w.3: evv = prim ev_take_evv(ev.0)
      let u.4: unit = prim evv_set(w.3)
      let s.5: int = prim yield_status(ev.0)
      switch s.5 { 0 -> b1, 1 -> b2, 2 -> b3, _ -> b4 }
    b1:
      let st.6: tobj poly = prim ev_last_state(ev.0)
      let u.7: unit = drop ev.0
      let r.8: tobj poly = yields apply ret.1(x.2, st.6)
      return r.8
    b2:
      let u.9: unit = drop x.2
      let k.10: tobj poly = prim yield_cont_take()
      let c.11: tobj poly = prim yield_finish()
      let st.12: tobj poly = prim ev_last_state(ev.0)
      let h.13: rev = prim ev_retire(ev.0)
      let k.14: tobj poly = closure resume$(h.13, ret.1, k.10)
      let r.15: tobj poly = yields apply c.11(k.14, st.12)
      return r.15
    b3:
      let u.16: unit = drop ret.1
      let u.17: unit = drop x.2
      let c.18: tobj poly = prim yield_finish()
      let st.19: tobj poly = prim ev_last_state(ev.0)
      let u.20: unit = drop ev.0
      let r.21: tobj poly = yields apply c.18(st.19)
      return r.21
    b4:
      let u.22: unit = drop x.2
      let st.23: tobj poly = prim ev_last_state(ev.0)
      let k.24: tobj poly = prim yield_cont_take()
      let h.25: rev = prim ev_retire(ev.0)
      let k.26: tobj poly = closure rewind$(h.25, ret.1, st.23, k.24)
      let u.27: unit = prim yield_cont_set(k.26)
      let d.28: obj poly = prim dummy()
      return d.28
    }
    yields fn resume$(h.0: rev, ret.1: tobj poly, k.2: tobj poly, v.3: tobj poly, s.4: tobj poly) -> tobj poly {
      let e.5: ev lin = prim ev_renew(h.0, s.4)
      let w.6: evv = prim evv_get()
      let w.7: evv = prim evv_enter(w.6, e.5)
      let u.8: unit = prim evv_set(w.7)
      let x.9: tobj poly = yields apply k.2(v.3) prompt e.5
      let r.10: tobj poly = call prompt$(e.5, ret.1, x.9)
      return r.10
    }
    yields fn rewind$(h.0: rev, ret.1: tobj poly, s.2: tobj poly, k.3: tobj poly, v.4: tobj poly) -> tobj poly {
      let r.5: tobj poly = call resume$(h.0, ret.1, k.3, v.4, s.2)
      return r.5
    }
    "#);
}

/// `prompt$`、`resume$`、`rewind$`のうち最初に求めたものが、3つの関数の番号とソースの表の並びを決める。テキストは
/// 関数を名前の順に書くので、番号の順は別に確かめる。テキストはどれから求めても同じになる。
fn assert_trio(first: Trio, order: [&str; 3]) {
    let mut program = program(
        "effect State { get(unit) -> tobj }\nentry main\nfn main() -> unit {\n  return ()\n}\n",
    );
    assert_eq!(Helpers::default().trio(&mut program, first), FnIdx(1));
    let names: Vec<&str> = program.functions[1..]
        .iter()
        .map(|function| function.name.as_str())
        .collect();
    assert_eq!(names, order);
    assert_eq!(
        program.sources[program.sources.len() - order.len()..],
        order.map(eml_lir::Source::generated)
    );
    if let Err(error) = verify_evidence(&program) {
        panic!("the output must verify: {error}");
    }
    insta::allow_duplicates! {
        insta::assert_snapshot!(write(&program), @"
        effect State { get(unit) -> tobj }
        entry main
        fn main() -> unit {
          return ()
        }
        yields fn prompt$(ev.0: ev lin, ret.1: tobj poly, x.2: tobj poly) -> tobj poly {
          let w.3: evv = prim ev_take_evv(ev.0)
          let u.4: unit = prim evv_set(w.3)
          let s.5: int = prim yield_status(ev.0)
          switch s.5 { 0 -> b1, 1 -> b2, 2 -> b3, _ -> b4 }
        b1:
          let st.6: tobj poly = prim ev_last_state(ev.0)
          let u.7: unit = drop ev.0
          let r.8: tobj poly = yields apply ret.1(x.2, st.6)
          return r.8
        b2:
          let u.9: unit = drop x.2
          let k.10: tobj poly = prim yield_cont_take()
          let c.11: tobj poly = prim yield_finish()
          let st.12: tobj poly = prim ev_last_state(ev.0)
          let h.13: rev = prim ev_retire(ev.0)
          let k.14: tobj poly = closure resume$(h.13, ret.1, k.10)
          let r.15: tobj poly = yields apply c.11(k.14, st.12)
          return r.15
        b3:
          let u.16: unit = drop ret.1
          let u.17: unit = drop x.2
          let c.18: tobj poly = prim yield_finish()
          let st.19: tobj poly = prim ev_last_state(ev.0)
          let u.20: unit = drop ev.0
          let r.21: tobj poly = yields apply c.18(st.19)
          return r.21
        b4:
          let u.22: unit = drop x.2
          let st.23: tobj poly = prim ev_last_state(ev.0)
          let k.24: tobj poly = prim yield_cont_take()
          let h.25: rev = prim ev_retire(ev.0)
          let k.26: tobj poly = closure rewind$(h.25, ret.1, st.23, k.24)
          let u.27: unit = prim yield_cont_set(k.26)
          let d.28: obj poly = prim dummy()
          return d.28
        }
        yields fn resume$(h.0: rev, ret.1: tobj poly, k.2: tobj poly, v.3: tobj poly, s.4: tobj poly) -> tobj poly {
          let e.5: ev lin = prim ev_renew(h.0, s.4)
          let w.6: evv = prim evv_get()
          let w.7: evv = prim evv_enter(w.6, e.5)
          let u.8: unit = prim evv_set(w.7)
          let x.9: tobj poly = yields apply k.2(v.3) prompt e.5
          let r.10: tobj poly = call prompt$(e.5, ret.1, x.9)
          return r.10
        }
        yields fn rewind$(h.0: rev, ret.1: tobj poly, s.2: tobj poly, k.3: tobj poly, v.4: tobj poly) -> tobj poly {
          let r.5: tobj poly = call resume$(h.0, ret.1, k.3, v.4, s.2)
          return r.5
        }
        ");
    }
}

#[test]
fn prompt_requested_first_numbers_the_trio_as_prompt_resume_rewind() {
    assert_trio(Trio::Prompt, ["prompt$", "resume$", "rewind$"]);
}

#[test]
fn resume_requested_first_numbers_the_trio_as_resume_prompt_rewind() {
    assert_trio(Trio::Resume, ["resume$", "prompt$", "rewind$"]);
}

#[test]
fn rewind_requested_first_numbers_the_trio_as_rewind_resume_prompt() {
    assert_trio(Trio::Rewind, ["rewind$", "resume$", "prompt$"]);
}

fn item(effect: u32, keep: u32, skip: u32) -> MaskItem {
    MaskItem { effect, keep, skip }
}

/// 項目1つの`mask`の補助の関数。
fn mask(helpers: &mut Helpers, program: &mut Program, item: MaskItem) -> FnIdx {
    let mask = program.masks.intern(vec![item]);
    helpers.mask(program, mask)
}

#[test]
fn a_mask_with_kept_handlers_is_named_by_its_items() {
    let mut program = program(
        "effect State { get(unit) -> tobj }\neffect Yield { y(unit) -> tobj }\nentry main\nfn main() -> unit {\n  return ()\n}\n",
    );
    let mut helpers = Helpers::default();
    let kept = mask(&mut helpers, &mut program, item(1, 1, 1));
    assert_eq!(program.function(kept).name, "mask$[Yield@1]");
    assert!(
        shown(&program).contains("mask #0 = [Yield@1]"),
        "{}",
        shown(&program)
    );
}

#[test]
fn a_mask_names_its_items() {
    let mut program = program(
        "effect State { get(unit) -> tobj }\nentry main\nfn main() -> unit {\n  return ()\n}\n",
    );
    let mut helpers = Helpers::default();
    let once = mask(&mut helpers, &mut program, item(0, 0, 1));
    let twice = mask(&mut helpers, &mut program, item(0, 0, 2));
    assert_ne!(once, twice);
    assert_eq!(program.function(twice).name, "mask$[State*2]");
}

#[test]
fn a_masked_point_wraps_the_continuation_and_resumes_after_restoring_the_evv() {
    // `call p()` は `yields` でない相手への呼び出しだが、`mask` の呼び出しなので地点になる。遅い道は κ を
    // `mask$[State]` で包み、続きは `evv_set(w.2)` の後から始まるので `w.2` を捕まえない。handle の本体の
    // `yields apply` は地点にしない
    let mut program = program(
        "\
effect State { get(unit) -> tobj }
entry p
fn p() -> int {
  return 2
}
yields fn f(a.0: int, h.1: tobj) -> int {
  mask #0 = [State]
  let w.2: tobj = prim evv_get()
  let m.3: tobj = prim evv_mask[#0](w.2)
  let u.4: unit = prim evv_set(m.3)
  let x.5: int = call p()
  let u.6: unit = prim evv_set(w.2)
  let r.7: tobj = yields apply h.1(())
  let s.8: int = extern \"core.Prelude.Num Int.+\"(x.5, a.0)
  return s.8
}
",
    );
    let at = (BlockId(0), 3);
    let mask = program.masks.intern(vec![item(0, 0, 1)]);
    let annotations = Annotations {
        not_yield_points: FxHashSet::from_iter([(BlockId(0), 5)]),
        masked: FxHashMap::from_iter([(at, mask)]),
        forced: FxHashSet::from_iter([at]),
    };
    split_named(&mut program, "f", &annotations);
    insta::assert_snapshot!(shown(&program), @r#"
    effect State { get(unit) -> tobj }
    entry p
    yields fn compose$(k.0: tobj poly, c.1: tobj poly, x.2: tobj poly) -> tobj poly {
      let r.3: tobj poly = yields apply k.0(x.2)
      let y.4: int = prim yielding()
      switch y.4 { 0 -> b2, _ -> b1 }
    b1:
      let u.5: unit = drop r.3
      let k.6: tobj poly = prim yield_cont_take()
      let k.7: tobj poly = closure compose$(k.6, c.1)
      let u.8: unit = prim yield_cont_set(k.7)
      let d.9: obj poly = prim dummy()
      return d.9
    b2:
      let t.10: tobj poly = yields apply c.1(r.3)
      return t.10
    }
    yields fn f(a.0: int, h.1: tobj) -> int {
      mask #0 = [State]
      let w.2: tobj = prim evv_get()
      let m.3: tobj = prim evv_mask[#0](w.2)
      let u.4: unit = prim evv_set(m.3)
      let x.5: int = call p()
      let y.6: int = prim yielding()
      switch y.6 { 0 -> b2, _ -> b1 }
    b1:
      let k.7: tobj poly = prim yield_cont_take()
      let k.8: tobj poly = closure "mask$[State]"(k.7)
      let c.9: tobj = closure f$k0(a.0, h.1)
      let k.10: tobj poly = closure compose$(k.8, c.9)
      let u.11: unit = prim yield_cont_set(k.10)
      return 0
    b2:
      let u.12: unit = prim evv_set(w.2)
      let r.13: tobj = yields apply h.1(())
      let s.14: int = extern "core.Prelude.Num Int.+"(x.5, a.0)
      return s.14
    }
    internal yields uniform from 2 fn f$k0(a.0: int, h.1: tobj, x.2: int) -> int {
      let r.3: tobj = yields apply h.1(())
      let s.4: int = extern "core.Prelude.Num Int.+"(x.2, a.0)
      return s.4
    }
    yields fn "mask$[State]"(k.0: tobj poly, v.1: tobj poly) -> tobj poly {
      mask #0 = [State]
      let w.2: evv = prim evv_get()
      let m.3: evv = prim evv_mask[#0](w.2)
      let u.4: unit = prim evv_set(m.3)
      let r.5: tobj poly = yields apply k.0(v.1)
      let y.6: int = prim yielding()
      switch y.6 { 0 -> b2, _ -> b1 }
    b1:
      let u.7: unit = drop r.5
      let k.8: tobj poly = prim yield_cont_take()
      let k.9: tobj poly = closure "mask$[State]"(k.8)
      let u.10: unit = prim yield_cont_set(k.9)
      let d.11: obj poly = prim dummy()
      return d.11
    b2:
      let u.12: unit = prim evv_set(w.2)
      return r.5
    }
    fn p() -> int {
      return 2
    }
    "#);
}

#[test]
fn a_clause_call_is_a_yield_point_unless_it_is_in_tail_position() {
    let mut program = program(
        "\
effect State { get(unit) -> tobj }
entry f
yields fn f() -> tobj {
  let v.2: tobj = clause State.get(())
  let w.3: tobj = clause State.get(())
  return w.3
}
",
    );
    split_named(&mut program, "f", &Annotations::default());
    insta::assert_snapshot!(shown(&program), @"
    effect State { get(unit) -> tobj }
    entry f
    yields fn compose$(k.0: tobj poly, c.1: tobj poly, x.2: tobj poly) -> tobj poly {
      let r.3: tobj poly = yields apply k.0(x.2)
      let y.4: int = prim yielding()
      switch y.4 { 0 -> b2, _ -> b1 }
    b1:
      let u.5: unit = drop r.3
      let k.6: tobj poly = prim yield_cont_take()
      let k.7: tobj poly = closure compose$(k.6, c.1)
      let u.8: unit = prim yield_cont_set(k.7)
      let d.9: obj poly = prim dummy()
      return d.9
    b2:
      let t.10: tobj poly = yields apply c.1(r.3)
      return t.10
    }
    yields fn f() -> tobj {
      let v.0: tobj = clause State.get(())
      let y.1: int = prim yielding()
      switch y.1 { 0 -> b2, _ -> b1 }
    b1:
      let k.2: tobj poly = prim yield_cont_take()
      let k.3: tobj poly = closure compose$(k.2, &f$k0)
      let u.4: unit = prim yield_cont_set(k.3)
      let d.5: obj poly = prim dummy()
      return d.5
    b2:
      let w.6: tobj = clause State.get(())
      return w.6
    }
    internal yields uniform from 0 fn f$k0(v.0: tobj) -> tobj {
      let w.1: tobj = clause State.get(())
      return w.1
    }
    ");
}

/// `shown` の関数 `name` の、ラベル `label` のブロックの文の行。エントリのブロックのラベルは `b0` とする。
fn block_lines<'a>(shown: &'a str, name: &str, label: &str) -> Vec<&'a str> {
    let header = [format!("fn {name}("), format!("fn {name:?}(")];
    let mut lines = shown
        .lines()
        .skip_while(|line| !header.iter().any(|header| line.contains(header.as_str())))
        .skip(1)
        .take_while(|line| *line != "}");
    let mut current = "b0";
    let mut found = Vec::new();
    for line in &mut lines {
        if let Some(next) = line.strip_suffix(':') {
            current = next;
        } else if current == label {
            found.push(line.trim());
        }
    }
    assert!(!found.is_empty(), "no block `{label}` in `{name}`\n{shown}");
    found
}

fn drops(lines: &[&str]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|line| line.split(" = drop ").nth(1).map(str::to_string))
        .collect()
}

#[test]
fn a_slow_path_drops_a_non_unr_yield_result() {
    // 遅い道の yield の結果はいつもダミーである。`unr` でない RC の結果は、EP が遅い道の先頭で drop する。Perceus に
    // `decref` を置かせないためである (docs/spec/core-ir.md の「EP の明示の `drop`」)。
    // `unr` の結果と RC でない結果には何も置かない
    let mut program = program(
        "\
effect Src { take(unit) -> tobj lin }
effect Ask { ask(unit) -> int }
effect Get { get(unit) -> tobj }
entry keep
fn keep(v.0: tobj lin, n.1: int, w.2: tobj) -> tobj lin {
  return v.0
}
yields fn f() -> tobj lin {
  let v.4: tobj lin = clause Src.take(())
  let n.5: int = clause Ask.ask(())
  let w.6: tobj = clause Get.get(())
  let r.7: tobj lin = call keep(v.4, n.5, w.6)
  return r.7
}
",
    );
    split_named(&mut program, "f", &Annotations::default());
    let shown = shown(&program);
    let slow = block_lines(&shown, "f", "b1");
    assert_eq!(drops(&slow), ["v.0"], "{shown}");
    assert!(slow[0].ends_with("= drop v.0"), "{shown}");
    for label in ["b3", "b5"] {
        assert!(
            drops(&block_lines(&shown, "f", label)).is_empty(),
            "{shown}"
        );
    }
}

#[test]
fn prompt_drops_x_on_its_yield_paths_and_ret_on_abort() {
    // 状態 1、2、3 の道の `x` はいつもダミーで、状態 2 (中断) の道では `return` の節のクロージャ `ret` も使われない。
    // どれも`poly`なので、Perceusの`decref`でなくEPのdropで道の先頭で手放す。`lin`の`ev`は、状態0と2の道で
    // 状態を読んだ後にdropし、ほかの道では退かせる (docs/spec/core-ir.mdの「EP の明示の `drop`」)
    let mut program = program(
        "effect State { get(unit) -> tobj }\nentry main\nfn main() -> unit {\n  return ()\n}\n",
    );
    Helpers::default().prompt(&mut program);
    let shown = write(&erase_origins(&program));
    assert_eq!(
        drops(&block_lines(&shown, "prompt$", "b1")),
        ["ev.0"],
        "{shown}"
    );
    for (label, expected) in [
        ("b2", &["x.2"][..]),
        ("b3", &["ret.1", "x.2"][..]),
        ("b4", &["x.2"][..]),
    ] {
        let lines = block_lines(&shown, "prompt$", label);
        assert_eq!(
            drops(&lines[..expected.len()]),
            expected,
            "{label}\n{shown}"
        );
    }
    // 中断は κ を持たないので、中断の道が捨てるのは`ret`と`x`と`ev`だけである
    // (docs/spec/core-ir.md の「handle と `prompt$`」)
    assert_eq!(
        drops(&block_lines(&shown, "prompt$", "b3")),
        ["ret.1", "x.2", "ev.0"],
        "{shown}"
    );
}

#[test]
fn prompt_calls_nothing_before_yield_finish() {
    // ネイティブのコードは呼び出しの後で`abort`のバイトだけを確かめるので、yieldと中断の道では、`prompt$`は
    // `yield_finish`がyieldの状態を消すまで、呼び出しもexternの行も`yield_to`も`yield_abort`も走らせない。着地から
    // `prompt$`の呼び出しまでの呼ぶ側と同じ規則である (docs/spec/core-ir.mdの「handle と `prompt$`」)
    let mut program = program(
        "effect State { get(unit) -> tobj }\nentry main\nfn main() -> unit {\n  return ()\n}\n",
    );
    Helpers::default().prompt(&mut program);
    let prompt = program
        .functions
        .iter()
        .find(|function| function.name == eml_lir::EP_PROMPT)
        .expect("`prompt$` is made");
    let crate::TermKind::Switch { cases, .. } = &prompt.blocks[0].term.kind else {
        panic!("`prompt$` switches on the status")
    };
    for status in [1, 2] {
        let case = cases
            .iter()
            .find(|case| case.patterns == [eml_lir::CasePattern::Int(status)])
            .unwrap_or_else(|| panic!("`prompt$` has no case {status}"));
        let stmts = &prompt.blocks[case.target.0 as usize].stmts;
        let finish = stmts
            .iter()
            .position(|stmt| {
                matches!(
                    &stmt.kind,
                    crate::StmtKind::Let {
                        rhs: crate::Rhs::Prim(eml_lir::Prim::YieldFinish, _),
                        ..
                    }
                )
            })
            .unwrap_or_else(|| panic!("case {status} has no `yield_finish`"));
        assert!(
            !stmts[..finish].iter().any(|stmt| matches!(
                &stmt.kind,
                crate::StmtKind::Let {
                    rhs: crate::Rhs::Call { .. }
                        | crate::Rhs::Extern { .. }
                        | crate::Rhs::Prim(eml_lir::Prim::YieldTo | eml_lir::Prim::YieldAbort, _),
                    ..
                }
            )),
            "case {status} calls, runs an extern row or yields before `yield_finish`\n{}",
            write(&erase_origins(&program))
        );
    }
}

#[test]
fn compose_and_mask_drop_r_on_their_slow_paths() {
    // 遅い道の `r` は κ が yield したときのダミーである
    let mut program = program(
        "effect State { get(unit) -> tobj }\nentry main\nfn main() -> unit {\n  return ()\n}\n",
    );
    let mut helpers = Helpers::default();
    helpers.compose(&mut program);
    mask(&mut helpers, &mut program, item(0, 0, 1));
    let shown = write(&erase_origins(&program));
    for name in ["compose$", "mask$[State]"] {
        let slow = block_lines(&shown, name, "b1");
        assert_eq!(
            drops(&slow[..1]),
            [if name == "compose$" { "r.3" } else { "r.5" }],
            "{shown}"
        );
        assert_eq!(drops(&slow).len(), 1, "{shown}");
        assert!(
            drops(&block_lines(&shown, name, "b2")).is_empty(),
            "{shown}"
        );
    }
}

/// EPはdocs/spec/core-ir.mdの「EP が作る補助の関数」の不変条件を守る。yieldの地点で生きている文脈の変数はない。プログラムは
/// 文脈の変数を束縛するすべての形 (handleの所、`mask`の包み、underの形のエントリ、再開するエントリ、`never`のエントリ、補助
/// の関数) を持ち、EPの出力のどのyieldの地点でも、遅い道の入口で生きている変数は文脈のReprを持たない。
/// 継続は遅い道で作るので、そこで生きている変数が継続の区間に持ち越すものである。速い道は`mask`の包みが`w0`を使うので見ない。
#[test]
fn no_context_variable_is_live_at_a_yield_point() {
    let mut program = program(
        "\
layout (,) { (,)(tobj, tobj) }
effect Ask { ask(tobj) -> tobj }
effect Log { log(tobj) -> tobj }
effect Fail { never fail(tobj) -> never }
entry g
fn g(x.0: tobj) -> tobj {
  return x.0
}
yields fn main() -> tobj {
  mask #0 = [Ask]
  let r.0: tobj = handle Ask((), &body) { ask: &ask } return &ret
  let r.1: tobj = handle Log((), &body) { log: &log } return &ret
  let r.2: tobj = handle Fail((), &body) { fail: &fail } return &ret
  let r.3: tobj = mask #0 call body(())
  let r.4: tobj = call g(r.3)
  let p.5: obj = par (,) #0(r.3, r.4)
  return p.5
}
yields fn body(u.0: unit) -> tobj {
  let t.1: tobj = perform Ask.ask(())
  let t.2: tobj = perform Log.log(t.1)
  let t.3: tobj = perform never Fail.fail(t.2)
  return t.3
}
fn ask(x.0: tobj, k.1: tobj, s.2: unit) -> tobj {
  let t.3: tobj = call g(x.0)
  let t.4: tobj = resume k.1(t.3, s.2)
  return t.4
}
yields fn log(x.0: tobj, k.1: tobj, s.2: unit) -> tobj {
  let t.3: tobj = resume k.1(x.0, s.2)
  let t.4: tobj = call g(t.3)
  return t.4
}
fn fail(x.0: tobj, s.1: unit) -> tobj {
  return x.0
}
fn ret(x.0: tobj, s.1: unit) -> tobj {
  return x.0
}
",
    );
    super::evidence(&mut program);
    let shown = shown(&program);
    let mut points = 0;
    for function in &program.functions {
        let live_in = crate::liveness::live_in(function);
        for block in &function.blocks {
            let [.., call, check] = &block.stmts[..] else {
                continue;
            };
            let point = matches!(
                &call.kind,
                StmtKind::Let {
                    rhs: Rhs::Call { .. },
                    ..
                }
            ) && matches!(
                &check.kind,
                StmtKind::Let {
                    rhs: Rhs::Prim(Prim::Yielding, _),
                    ..
                }
            );
            let TermKind::Switch {
                default: Some(slow),
                ..
            } = &block.term.kind
            else {
                continue;
            };
            if !point {
                continue;
            }
            points += 1;
            for &var in &live_in[slow.0 as usize] {
                assert!(
                    !function.repr(var).is_context(),
                    "`{}.{}` is live at a yield point of `{}`\n{shown}",
                    function.vars[var.0 as usize].name,
                    var.0,
                    function.name
                );
            }
        }
    }
    // `body`、`log$entry`、`main`、`compose$`、`mask$[Ask]`のyieldの地点
    assert!(points >= 5, "{points}\n{shown}");
}
