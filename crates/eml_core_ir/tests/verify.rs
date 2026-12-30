//! Core IR のテキストで書いた IR で、verifier が正しいものを受け入れ、壊れたものを拒むことを確かめる (docs/spec/core-ir.md)。
//! 構造の規則 R1 から R8 と、前の形の IR から引き継いだ検査を1つずつ確かめる。

use eml_core_ir::text;
use eml_core_ir::{Program, Rhs, StmtKind, verify_evidence, verify_translated};
use eml_lir::{At, MaskItem, MaskRef, Prim, ScopeId};

fn read(text: &str) -> Program {
    text::read(text).unwrap_or_else(|error| panic!("{error}"))
}

fn check_translated(text: &str) -> Result<(), String> {
    verify_translated(&read(text)).map_err(|error| error.to_string())
}

fn check_evidence(text: &str) -> Result<(), String> {
    verify_evidence(&read(text)).map_err(|error| error.to_string())
}

/// `k n = n`。
const K: &str = "fn k(a.0: int) -> int {\n  return a.0\n}\n";

const ASK: &str = "effect Ask { ask(tobj) -> tobj }\n";

/// `handle ask 1 with | ctl ask x k -> k x`を持ち上げたtranslateの出力の形。`effects`は先頭のエフェクトの行。
/// boxの挿入の前なので、捕まえる`Int`とhandleの結果は`int`のままである。
fn handler_program(effects: &str) -> String {
    format!(
        "{effects}entry main
fn main() -> int {{
  let c.0: tobj = closure main$handle0(1)
  let c.1: tobj = closure main$handle0$ask(2)
  let r.2: int = handle Ask(c.0) {{ ask: c.1 }} return &main$handle0$return
  return r.2
}}
fn main$handle0(n.0: int, p.1: unit) -> tobj {{
  let t.2: tobj = perform Ask.ask(n.0)
  return t.2
}}
fn main$handle0$ask(m.0: int, x.1: tobj, k.2: tobj, s.3: unit) -> tobj {{
  let t.4: tobj = yields apply k.2(x.1, s.3)
  return t.4
}}
fn main$handle0$return(x.0: tobj, s.1: unit) -> tobj {{
  return x.0
}}
"
    )
}

// R7

/// `obj` の値と `unit` の値と `()` を、`tobj` の引数に渡す。
fn compatible_jump() -> &'static str {
    "entry f
fn f(s.0: obj, u.1: unit) -> tobj {
  jump b1(s.0, u.1, ())
b1(a.2: tobj, b.3: tobj, c.4: tobj):
  return a.2
}
"
}

#[test]
fn a_jump_passes_values_to_compatible_parameters() {
    // `obj` と `tobj`、`unit` と `tobj` は互換で、命令なしで行き来する (docs/spec/lir.md の「値の表現」)
    assert_eq!(check_translated(compatible_jump()), Ok(()));
}

#[test]
fn a_returned_value_is_compatible_with_the_function() {
    let text = "\
entry f
fn f() -> tobj {
  return ()
}
fn g(s.0: obj) -> tobj {
  return s.0
}
fn h(t.0: tobj) -> obj {
  return t.0
}
fn i(u.0: unit) -> tobj {
  return u.0
}
";
    assert_eq!(check_translated(text), Ok(()));
}

#[test]
fn a_returned_value_that_is_not_compatible_is_rejected() {
    // `Int` の定数は `tobj` に収まらない。`unit` は `tobj` と互換でも、`obj` とは互換でない
    for (text, message) in [
        (
            "entry f\nfn f() -> tobj {\n  return 5\n}\n",
            "5 is returned from a function that returns tobj in `f`",
        ),
        (
            "entry f\nfn f() -> obj {\n  return ()\n}\n",
            "() is returned from a function that returns obj in `f`",
        ),
        (
            "entry f\nfn f(u.0: unit) -> obj {\n  return u.0\n}\n",
            "`u.0` (unit) is returned from a function that returns obj in `f`",
        ),
    ] {
        assert_eq!(check_translated(text), Err(message.to_string()));
    }
}

#[test]
fn the_uses_of_a_never_binder_are_not_compared() {
    // `never` の操作の `clause` の束縛の使いには制御が届かないので、互換の位置 (`return` の値、`jump` の実引数、
    // 直接の呼び出しの引数、`closure` の引数、`apply` のオペランド、`tobj` のフィールド) で位置と比べない。縮約は、
    // `f` の形をそのまま `tail clause` にする
    let text = "\
layout Option { None, Some(tobj) }
effect Fail { never fail(tobj) -> never }
entry f
fn f() -> tobj {
  let t.2: int = clause Fail.fail(())
  return t.2
}
fn g() -> tobj {
  let t.2: int = clause Fail.fail(())
  jump b1(t.2)
b1(a.3: tobj):
  return a.3
}
fn h() -> tobj {
  let t.2: int = clause Fail.fail(())
  let r.3: tobj = call k(t.2)
  return r.3
}
fn k(x.0: tobj) -> tobj {
  return x.0
}
fn m() -> tobj {
  let t.2: int = clause Fail.fail(())
  let c.3: tobj = closure n(t.2)
  return c.3
}
fn n(a.0: tobj, b.1: unit) -> tobj {
  return a.0
}
fn p() -> tobj {
  let t.2: int = clause Fail.fail(())
  let r.3: tobj = apply &k(t.2)
  return r.3
}
fn q() -> tobj {
  let t.2: int = clause Fail.fail(())
  let d.3: tobj = con Option #1(t.2)
  return d.3
}
";
    assert_eq!(check_evidence(text), Ok(()));
    // translate の出力の `never` の `perform` の束縛も、`return` と `jump` で位置と比べない
    let translated = "\
effect Fail { never fail(tobj) -> never }
entry f
fn f(s.0: obj) -> tobj {
  let t.1: int = perform never Fail.fail(s.0)
  return t.1
}
fn g(s.0: obj) -> tobj {
  let t.1: int = perform never Fail.fail(s.0)
  jump b1(t.1)
b1(a.2: tobj):
  return a.2
}
";
    assert_eq!(check_translated(translated), Ok(()));
}

#[test]
fn an_apply_without_arguments_and_a_binding_of_another_repr_are_rejected() {
    // LIRのverifierと同じ部品が確かめる (docs/spec/lir.mdの「verifier」)
    for (body, message) in [
        (
            "  let t.0: tobj = apply &h()\n  return t.0\n",
            "an apply passes no arguments in `f`",
        ),
        (
            "  let q.0: tobj = const \"x\"\n  return q.0\n",
            "`q.0` (tobj) is bound to a const, which gives obj in `f`",
        ),
        (
            "  let q.0: obj = closure h(1)\n  return q.0\n",
            "`q.0` (obj) is bound to a closure of `h`, which gives tobj in `f`",
        ),
        (
            "  let q.0: tobj = drop 3\n  return q.0\n",
            "`q.0` (tobj) is bound to a drop, which gives unit in `f`",
        ),
    ] {
        let text = format!(
            "entry f\nfn f() -> tobj {{\n{body}}}\nfn h(c.0: int, x.1: tobj) -> tobj {{\n  return x.1\n}}\n"
        );
        assert_eq!(check_translated(&text), Err(message.to_string()));
        assert_eq!(check_evidence(&text), Err(message.to_string()));
    }
}

// 境界の検査

#[test]
fn the_translated_level_allows_a_function_value_that_is_not_uniform() {
    // translate は `if c then double else inc` を `jump b3(&double)` にする。一様にするのは box の挿入である
    let text =
        format!("entry f\nfn f() -> tobj {{\n  jump b1(&k)\nb1(h.0: tobj):\n  return h.0\n}}\n{K}");
    assert_eq!(check_translated(&text), Ok(()));
}

#[test]
fn the_translated_level_allows_a_dropped_or_switched_function_value_that_is_not_uniform() {
    // 値を呼び出しに渡さない `drop` と case のない `switch` でも、`&k` は関数の値である
    for body in [
        "  let u.0: unit = drop &k\n  return u.0\n",
        "  switch &k { _ -> b1 }\nb1:\n  return ()\n",
    ] {
        let text = format!("entry f\nfn f() -> unit {{\n{body}}}\n{K}");
        assert_eq!(check_translated(&text), Ok(()));
    }
}

// 借りたフィールド

#[test]
fn what_perceus_gives_a_target_that_uses_its_scrutinee_is_accepted() {
    // `label` はフィールドのない行き先と、フィールドを使う行き先の両方で、scrutinee を後でも使う。`rest` は
    // `| Nil -> xs` の形で、フィールドのない行き先が scrutinee をそのまま返す
    let text = "\
data Option a =
  | None
  | Some a

data List a =
  | Nil
  | Cons a (List a)

show : Option String -> String
show o = match o with
  | Some s -> s
  | None -> \"none\"

label : Option String -> String
label o =
  let first = match o with
    | Some s -> s ++ show o
    | None -> show o
  first ++ show o

rest : List Int -> List Int
rest xs = match xs with
  | Nil -> xs
  | Cons _ t -> t

size : List Int -> <Panic> Int
size xs = match xs with
  | Nil -> 0
  | Cons _ t -> 1 + size t

main : Unit -> <IO, Panic> Unit
main () =
  println (label (Some \"a\"))
  println (Prelude.show (size (rest (Cons 1 Nil))))
";
    assert_eq!(eml_lir::verify(&eml_test_support::lir(text)), Ok(()));
}

// switch

#[test]
fn a_switch_with_two_defaults_does_not_parse() {
    let text = "\
entry main
fn main(n.0: int) -> int {
  switch n.0 { 1 -> b1, _ -> b2, _ -> b3 }
b1:
  return 10
b2:
  return 0
b3:
  return 1
}
";
    let error = text::read(text).unwrap_err().to_string();
    assert!(error.contains("two defaults"), "{error}");
}

/// Core IRのcaseはパターンを1つだけ持つ。複数のパターンのcaseはLIRの`dispatch`のパスだけが作る
/// (docs/spec/lir.mdの「`switch`の振り分け」)。
#[test]
fn a_case_of_several_patterns_is_not_core_ir() {
    let text = "\
entry main
fn main(n.0: int) -> int {
  switch n.0 { 1 | 2 -> b1, _ -> b2 }
b1:
  return 10
b2:
  return 0
}
";
    let error = text::read(text).unwrap_err().to_string();
    assert!(
        error.contains("Core IR has no case of several patterns"),
        "{error}"
    );
    let mut program = read(&text.replace("1 | 2", "1"));
    let eml_core_ir::TermKind::Switch { cases, .. } = &mut program.functions[0].blocks[0].term.kind
    else {
        panic!("a switch");
    };
    cases[0].patterns.push(eml_lir::CasePattern::Int(2));
    let error = Err("a case of Core IR has 2 patterns in `main`".to_string());
    assert_eq!(
        verify_translated(&program).map_err(|e| e.to_string()),
        error
    );
    assert_eq!(verify_evidence(&program).map_err(|e| e.to_string()), error);
}

/// Core IRのリテラルの`switch`は`default`を持つ。LIRは持たない`switch`も受け入れ、合うcaseのない値を内部の誤りにする
/// (`eml_lir`のtests/verify.rs)。
#[test]
fn a_literal_switch_without_a_default_is_rejected() {
    let text =
        "entry main\nfn main(n.0: int) -> int {\n  switch n.0 { 1 -> b1 }\nb1:\n  return 10\n}\n";
    let error = Err("a switch on literals has no default in `main`".to_string());
    assert_eq!(check_translated(text), error);
    assert_eq!(check_evidence(text), error);
}

/// Core IRの`default`のないタグの`switch`は、どのコンストラクタにもcaseを持つ。
#[test]
fn a_tag_switch_without_a_default_has_a_case_for_every_constructor() {
    let text = "\
layout Option { None, Some(tobj) }
entry f
fn f(d.0: tobj) -> int {
  switch d.0 Option { #1(x.1: tobj) -> b1 }
b1:
  return 1
}
";
    let error = Err("a switch on `Option` has no default and no case for #0 in `f`".to_string());
    assert_eq!(check_translated(text), error);
    assert_eq!(check_evidence(text), error);
}

// エフェクト
//
// `handle`、`perform`、`mask`はtranslateの出力にだけ現れる。EPがそれを消すので、この規則は変換の段で
// 確かめる

#[test]
fn a_handler_has_a_clause_for_each_operation() {
    assert_eq!(check_translated(&handler_program(ASK)), Ok(()));
    assert_eq!(
        check_translated(&handler_program(
            "effect Ask { ask(tobj) -> tobj, tell(tobj) -> tobj }\n"
        )),
        Err(
            "a handler of `Ask` has clauses for 1 operations, but the effect has 2 in `main`"
                .to_string()
        )
    );
}

#[test]
fn a_clause_receives_the_arguments_k_and_the_state_after_its_captures() {
    let text = "\
effect Ask { ask(tobj) -> tobj }
entry f
fn f() -> int {
  let t.0: int = handle Ask(&body) { ask: &clause } return &ret
  return t.0
}
fn body(u.0: unit) -> int {
  return 1
}
fn clause(x.0: int, k.1: tobj) -> int {
  let t.2: int = yields apply k.1(x.0)
  return t.2
}
fn ret(x.0: int, s.1: unit) -> int {
  return x.0
}
";
    assert_eq!(
        check_translated(text),
        Err("the clause for `ask` needs 3 parameters after its captures (1 for the arguments, `k`, and the state), but it has 2 in `f`".to_string())
    );
}

#[test]
fn a_clause_of_a_never_operation_receives_the_arguments_and_the_state() {
    let text = "\
effect Fail { never fail(tobj) -> never }
entry f
fn f(n.0: tobj) -> int {
  let c.1: tobj = closure clause(n.0)
  let t.2: int = handle Fail(&body) { fail: c.1 } return &ret
  return t.2
}
fn body(u.0: unit) -> int {
  return 1
}
fn clause(n.0: tobj, x.1: tobj, k.2: tobj, s.3: unit) -> tobj {
  return n.0
}
fn ret(x.0: int, s.1: unit) -> int {
  return x.0
}
";
    assert_eq!(
        check_translated(text),
        Err("the clause for `fail` needs 2 parameters after its captures (1 for the arguments and the state), but it has 3 in `f`".to_string())
    );
}

#[test]
fn a_return_clause_receives_the_value_and_the_state_after_its_captures() {
    let text = "\
effect Ask { ask(tobj) -> tobj }
entry f
fn f(n.0: tobj) -> int {
  let c.1: tobj = closure ret(n.0)
  let t.2: int = handle Ask(&body) { ask: &clause } return c.1
  return t.2
}
fn body(u.0: unit) -> int {
  return 1
}
fn clause(x.0: int, k.1: tobj, s.2: unit) -> int {
  let t.3: int = yields apply k.1(x.0, s.2)
  return t.3
}
fn ret(n.0: tobj, x.1: tobj) -> tobj {
  return x.1
}
";
    assert_eq!(
        check_translated(text),
        Err("the `return` clause needs 2 parameters after its captures (the value and the state), but it has 1 in `f`".to_string())
    );
}

#[test]
fn a_clause_outside_its_scope_is_rejected_before_its_parameters_are_counted() {
    // `c.1` は b1 だけで定義され、`handle` のある b3 を支配しない。引数の数も合わないが、先に範囲の誤りを報告する
    let text = "\
layout core.Prelude.Bool { False, True }
effect Ask { ask(tobj) -> tobj }
entry f
fn f(k.0: enum) -> int {
  switch k.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  let c.1: tobj = closure g(())
  jump b3()
b2:
  jump b3()
b3:
  let t.2: int = handle Ask(&body) { ask: c.1 } return &ret
  return t.2
}
fn g(y.0: unit, x.1: tobj) -> tobj {
  return x.1
}
fn body(u.0: unit) -> int {
  return 1
}
fn ret(x.0: int, s.1: unit) -> int {
  return x.0
}
";
    assert_eq!(
        check_translated(text),
        Err("`c.1` is used outside its scope in `f`".to_string())
    );
}

#[test]
fn perform_names_an_operation_of_its_effect() {
    let text = format!(
        "{ASK}entry f\nfn f() -> tobj {{\n  let t.0: tobj = perform Ask.#1()\n  return t.0\n}}\n"
    );
    assert_eq!(
        check_translated(&text),
        Err("`perform` names operation 1 of `Ask`, which has 1 operations in `f`".to_string())
    );
}

#[test]
fn a_perform_must_agree_with_the_effect_on_resuming() {
    let resumes = "effect Fail { never fail(tobj) -> never }\nentry f\nfn f() -> tobj {\n  let t.0: tobj = perform Fail.fail(())\n  return t.0\n}\n";
    assert_eq!(
        check_translated(resumes),
        Err("`Fail.fail` never resumes, but this perform resumes in `f`".to_string())
    );
    let never = "effect Ask { ask(tobj) -> tobj }\nentry f\nfn f() -> tobj {\n  let t.0: tobj = perform never Ask.ask(1)\n  return t.0\n}\n";
    assert_eq!(
        check_translated(never),
        Err("`Ask.ask` resumes, but this perform never resumes in `f`".to_string())
    );
}

/// テキストは `handle` と `perform` の前の `mask` を読まないので、読んだ後で `mask` を付ける。
#[test]
fn a_mask_on_handle_or_perform_is_rejected() {
    let texts = [
        "effect Ask { ask(tobj) -> tobj }\nentry f\nfn f(b.0: tobj, c.1: tobj, r.2: tobj) -> tobj {\n  let t.3: tobj = handle Ask(b.0) { ask: c.1 } return r.2\n  return t.3\n}\n",
        "effect Ask { ask(tobj) -> tobj }\nentry f\nfn f() -> tobj {\n  let t.0: tobj = perform Ask.ask(1)\n  return t.0\n}\n",
    ];
    let errors: Vec<String> = texts
        .into_iter()
        .map(|text| {
            let mut program = read(text);
            let StmtKind::Let {
                var: _,
                rhs: Rhs::Call { mask, .. },
            } = &mut program.functions[0].blocks[0].stmts[0].kind
            else {
                panic!("not a call");
            };
            *mask = Some(program.masks.intern(vec![MaskItem {
                effect: 0,
                keep: 0,
                skip: 1,
            }]));
            verify_translated(&program).unwrap_err().message
        })
        .collect();
    assert_eq!(errors, ["a mask on handle", "a mask on perform"]);
}

/// テキストは `clause` の前の `mask` を読まないので、読んだ後で `mask` を付ける。`mask` の形は変換の段だけが確かめ、
/// 後の段は `mask` が残ったこと自体を拒む。
#[test]
fn a_mask_on_a_clause_is_rejected() {
    let mut program = read(&format!(
        "{COUNTER}entry f\nfn f() -> int {{\n  let t.2: int = clause Counter.get(())\n  return t.2\n}}\n"
    ));
    let StmtKind::Let {
        var: _,
        rhs: Rhs::Call { mask, .. },
    } = &mut program.functions[0].blocks[0].stmts[0].kind
    else {
        panic!("not a call");
    };
    *mask = Some(program.masks.intern(vec![MaskItem {
        effect: 0,
        keep: 0,
        skip: 1,
    }]));
    assert_eq!(
        verify_translated(&program).unwrap_err().message,
        "a mask on clause"
    );
    assert_eq!(
        verify_evidence(&program).unwrap_err().message,
        "a mask remains after the evidence pass"
    );
}

#[test]
fn a_mask_must_name_known_effects_in_order() {
    let unknown = "\
effect Main.State { get(tobj) -> tobj, put(tobj) -> tobj }
mask #0 = [#5]
entry entry$main
fn entry$main(c.0: tobj) -> tobj {
  let t.1: tobj = mask #0 apply c.0(())
  return t.1
}
";
    let unordered = "\
effect Main.A { a(tobj) -> tobj }
effect Main.B { b(tobj) -> tobj }
mask #0 = [Main.B, Main.A]
entry entry$main
fn entry$main(c.0: tobj) -> tobj {
  let t.1: tobj = mask #0 apply c.0(())
  return t.1
}
";
    assert_eq!(
        check_translated(unknown),
        Err(
            "the mask `[#5]` names effect 5, which is not in the effect table in `mask #0`"
                .to_string()
        )
    );
    assert_eq!(
        check_translated(unordered),
        Err(
            "the mask `[Main.B, Main.A]` is not in ascending effect order in `mask #0`".to_string()
        )
    );
}

#[test]
fn a_mask_names_each_effect_once() {
    let text = "\
effect Main.A { a(tobj) -> tobj }
mask #0 = [Main.A, Main.A@1]
entry entry$main
fn entry$main(c.0: tobj) -> tobj {
  let t.1: tobj = mask #0 apply c.0(())
  return t.1
}
";
    assert_eq!(
        check_translated(text),
        Err(
            "the mask `[Main.A, Main.A@1]` is not in ascending effect order in `mask #0`"
                .to_string()
        )
    );
}

#[test]
fn a_mask_item_skips_some_handler() {
    let text = "\
effect Main.A { a(tobj) -> tobj }
mask #0 = [Main.A]
entry entry$main
fn entry$main(c.0: tobj) -> tobj {
  let t.1: tobj = mask #0 apply c.0(())
  return t.1
}
";
    let mut program = read(text);
    let StmtKind::Let {
        var: _,
        rhs: Rhs::Call { mask, .. },
    } = &mut program.functions[0].blocks[0].stmts[0].kind
    else {
        panic!("not a call");
    };
    let mut items = program.masks[mask.expect("the call has a mask")].to_vec();
    items[0].skip = 0;
    *mask = Some(program.masks.intern(items));
    assert_eq!(
        verify_translated(&program).unwrap_err().message,
        "the mask `[Main.A*0]` has an item that skips no handler"
    );
}

/// 読み手は表にない`mask`の番号を作らないので、読んだ後で番号を変える。
#[test]
fn a_call_names_a_known_mask() {
    let text = "\
effect Main.A { a(tobj) -> tobj }
mask #0 = [Main.A]
entry entry$main
fn entry$main(c.0: tobj) -> tobj {
  let t.1: tobj = mask #0 apply c.0(())
  return t.1
}
";
    let mut program = read(text);
    let StmtKind::Let {
        var: _,
        rhs: Rhs::Call { mask, .. },
    } = &mut program.functions[0].blocks[0].stmts[0].kind
    else {
        panic!("not a call");
    };
    *mask = Some(MaskRef(1));
    assert_eq!(
        verify_translated(&program).unwrap_err().message,
        "unknown mask #1"
    );
}

#[test]
fn a_mask_may_skip_one_effect_twice() {
    let text = "\
effect Main.A { a(tobj) -> tobj }
effect Main.B { b(tobj) -> tobj }
mask #0 = [Main.A*2, Main.B]
mask #1 = [Main.B]
entry entry$main
fn entry$main(c.0: tobj) -> tobj {
  let t.1: tobj = mask #0 apply c.0(())
  let t.2: tobj = mask #1 apply t.1(())
  return t.2
}
";
    assert_eq!(check_translated(text), Ok(()));
}

// 大きさ

#[test]
fn a_long_run_of_if_statements_is_verified_in_linear_time() {
    // 文の `if` が続くと、`switch` と合流するブロックが文の数だけ連なる。`lower` はデバッグビルドで毎回 verify するので、
    // 文の数に比例する時間で終わらなければならない。条件は引数にする。`if True` は translate がその場で枝を選び、
    // `switch` を出さないためである
    // IO の extern の呼び出しは yield の地点なので (docs/spec/core-ir.md の「IO の extern」)、`println` ごとに
    // yield の確認と遅い道が足される。文の数を 10000 にとどめ、並列に走るほかのテストで遅くなっても上限との間に余裕を残す。
    // 2乗の verifier なら 10000 でも上限を大きく超える。時間の比 (2N と N) で確かめる形は、2回の計測がどちらも負荷で揺れるので採らない
    const COUNT: usize = 10000;
    let mut text = String::from("step : Bool -> <IO> Unit\nstep b =\n  let s = \"keep\"\n");
    text.push_str(&"  if b then println \"x\"\n".repeat(COUNT));
    text.push_str("  println s\n\nmain : Unit -> <IO> Unit\nmain () = step True");
    let start = std::time::Instant::now();
    let program = eml_test_support::lir(&text);
    assert_eq!(eml_lir::verify(&program), Ok(()));
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "took {elapsed:?}"
    );
    let step = program
        .functions
        .iter()
        .find(|function| function.name == "step")
        .expect("step");
    assert_eq!(crate::common::if_switches(step), COUNT);
}

// evidence の段と、基本操作と節の呼び出し

const STATE: &str = "effect State { get(unit) -> tobj, put(tobj) -> unit }\n";
const COUNTER: &str = "effect Counter { get(unit) -> int, put(int) -> unit }\n";

/// handle の場所でエントリの表を作り、`State.get` を節の呼び出しで呼ぶ形。
const EVIDENCE_EXAMPLE: &str = "\
effect State { get(unit) -> tobj, put(tobj) -> unit }
mask #0 = [State*2]
entry f
yields fn f(s.0: tobj) -> tobj {
  let w.1: evv = prim evv_get()
  let e.2: ev lin = evidence State(s.0, w.1) [&g, &p]
  let m.4: evv = prim evv_mask(mask #0, w.1)
  let r.6: tobj = clause State.get(())
  return r.6
}
internal yields clause State.get fn g(e.0: cev, u.1: unit) -> tobj {
  let s.2: tobj = prim ev_take_state(e.0)
  return s.2
}
internal clause State.put fn p(e.0: cev, x.1: tobj) -> unit {
  return ()
}
";

/// `Counter.put` の印を持ち、捕獲を1つ持つ節の関数。
const PUT_CLAUSE: &str =
    "internal clause Counter.put fn g(m.0: tobj, e.1: cev, n.2: int) -> unit {\n  return ()\n}\n";

#[test]
fn prims_and_clauses_are_accepted_after_the_evidence_pass() {
    assert_eq!(check_evidence(EVIDENCE_EXAMPLE), Ok(()));
}

/// EP の後の段が拒むエフェクトの命令と、その文言。
fn effect_instructions() -> [(String, &'static str); 3] {
    [
        (
            format!(
                "{ASK}entry f\nfn f() -> tobj {{\n  let t.0: tobj = perform Ask.ask(())\n  return t.0\n}}\n"
            ),
            "a perform remains after the evidence pass in `f`",
        ),
        (
            format!(
                "{ASK}entry f\nfn f(b.0: tobj, c.1: tobj, r.2: tobj) -> tobj {{\n  let t.3: tobj = handle Ask(b.0) {{ ask: c.1 }} return r.2\n  return t.3\n}}\n"
            ),
            "a handler remains after the evidence pass in `f`",
        ),
        (
            format!(
                "{ASK}mask #0 = [Ask]\nentry f\nfn f(c.0: tobj) -> tobj {{\n  let t.1: tobj = mask #0 apply c.0(())\n  return t.1\n}}\n"
            ),
            "a mask remains after the evidence pass in `f`",
        ),
    ]
}

#[test]
fn the_evidence_level_rejects_effect_instructions() {
    for (text, message) in effect_instructions() {
        assert_eq!(check_evidence(&text), Err(message.to_string()));
    }
}

#[test]
fn the_translated_level_rejects_prims_and_clauses() {
    assert_eq!(
        check_translated(
            "entry f\nfn f() -> tobj {\n  let w.0: evv = prim evv_get()\n  return w.0\n}\n"
        ),
        Err("`prim evv_get` is used before the evidence pass in `f`".to_string())
    );
    assert_eq!(
        check_translated(&format!(
            "{COUNTER}entry f\nfn f() -> int {{\n  let t.2: int = clause Counter.get(())\n  return t.2\n}}\n"
        )),
        Err("a clause call is used before the evidence pass in `f`".to_string())
    );
    assert_eq!(
        check_translated(&format!(
            "{COUNTER}entry f\nfn f() -> int {{\n  return 1\n}}\ninternal clause Counter.get fn g(e.0: cev, u.1: unit) -> int {{\n  return 1\n}}\n"
        )),
        Err("a clause of `Counter.get` is defined before the evidence pass in `g`".to_string())
    );
}

/// 根の基本操作は translate が作るので、evidence passing の前の段でも受け入れる (docs/spec/lir.md の「基本操作」)。
#[test]
fn the_translated_level_accepts_root_prims() {
    let text = "entry f\nfn f(x.0: tobj) -> tobj {\n  let u.1: unit = prim root_set[0](x.0)\n  let y.2: tobj = prim root_get[0]()\n  return y.2\n}\n";
    assert_eq!(check_translated(text), Ok(()));
    assert_eq!(check_evidence(text), Ok(()));
}

#[test]
fn a_prim_takes_its_arguments() {
    assert_eq!(
        check_evidence(
            "entry f\nfn f() -> unit {\n  let u.0: unit = prim evv_set()\n  return u.0\n}\n"
        ),
        Err("`prim evv_set` takes 1 arguments but is given 0 in `f`".to_string())
    );
}

#[test]
fn an_evidence_names_a_known_effect() {
    assert_eq!(
        check_evidence(
            "entry f\nfn f(w.0: tobj) -> unit {\n  let e.1: ev lin = evidence #2((), w.0) []\n  let u.2: unit = drop e.1\n  return u.2\n}\n"
        ),
        Err("an evidence names effect 2, which is not in the effect table in `f`".to_string())
    );
}

/// `evv_mask` の項目の並びは、呼び出しの `mask` と同じく空でなく、表にあるエフェクトを昇順に並べる。テキストは空の
/// 並びを読まないので、読んだ後で空にする。
#[test]
fn an_evv_mask_names_known_effects_in_order() {
    let mask = |effects: &str| {
        format!(
            "{STATE}{COUNTER}mask #0 = [{effects}]\nentry f\nfn f() -> unit {{\n  let w.0: evv = prim evv_get()\n  let m.1: evv = prim evv_mask(mask #0, w.0)\n  let u.2: unit = prim evv_set(m.1)\n  return u.2\n}}\n"
        )
    };
    assert_eq!(check_evidence(&mask("State*2, Counter")), Ok(()));
    assert_eq!(
        check_evidence(&mask("Counter, State")),
        Err(
            "the mask `[Counter, State]` is not in ascending effect order in `mask #0`".to_string()
        )
    );
    assert_eq!(
        check_evidence(&mask("State, #4")),
        Err(
            "the mask `[State, #4]` names effect 4, which is not in the effect table in `mask #0`"
                .to_string()
        )
    );
    let mut program = read(&mask("State"));
    let StmtKind::Let {
        var: _,
        rhs: Rhs::Prim(Prim::EvvMask, args),
    } = &mut program.functions[0].blocks[0].stmts[1].kind
    else {
        panic!("not an evv_mask");
    };
    args[0] = eml_lir::Atom::Mask(program.masks.intern(Vec::new()));
    assert_eq!(
        verify_evidence(&program).unwrap_err().message,
        "the mask `[]` masks no effect"
    );
}

/// EPの段は、定数`mask #N`の番号を、`evv_mask`の引数でも捕獲でも表と比べる。テキストは表にない番号を読まないので、
/// 読んだ後で番号を変える。
#[test]
fn a_mask_constant_names_a_known_mask() {
    let text = format!(
        "{STATE}mask #0 = [State]\nentry f\nfn f() -> tobj {{\n  let w.0: evv = prim evv_get()\n  let m.1: evv = prim evv_mask(mask #0, w.0)\n  let c.2: tobj = closure keeps(mask #0)\n  return c.2\n}}\nfn keeps(m.0: mask, x.1: tobj) -> tobj {{\n  return x.1\n}}\n"
    );
    assert_eq!(check_evidence(&text), Ok(()));
    for at in [1, 2] {
        let mut program = read(&text);
        let StmtKind::Let {
            var: _,
            rhs: Rhs::Prim(_, args) | Rhs::MakeClosure(_, args),
        } = &mut program.functions[0].blocks[0].stmts[at].kind
        else {
            panic!("no arguments");
        };
        args[0] = eml_lir::Atom::Mask(eml_lir::MaskRef(1));
        assert_eq!(
            verify_evidence(&program).unwrap_err().message,
            "unknown mask #1"
        );
    }
}

/// 表にないエフェクトの操作の印は、操作の番号より先にエフェクトを報告する。
#[test]
fn a_clause_function_names_a_known_effect() {
    assert_eq!(
        check_evidence(&format!(
            "{COUNTER}entry f\nfn f() -> int {{\n  return 1\n}}\ninternal clause #3.#0 fn g(e.0: cev) -> unit {{\n  return ()\n}}\n"
        )),
        Err("`g` is a clause of effect 3, which is not in the effect table in `g`".to_string())
    );
}

#[test]
fn a_clause_call_names_an_operation_and_takes_its_arguments() {
    assert_eq!(
        check_evidence(&format!(
            "{COUNTER}entry f\nfn f() -> unit {{\n  let u.2: unit = clause Counter.#5(1)\n  return u.2\n}}\n"
        )),
        Err("a clause names operation 5 of `Counter`, which has 2 operations in `f`".to_string())
    );
    assert_eq!(
        check_evidence(&format!(
            "{COUNTER}entry f\nfn f() -> unit {{\n  let u.2: unit = clause Counter.put()\n  return u.2\n}}\n"
        )),
        Err(
            "a clause of `Counter.put` is given 0 arguments, but the operation takes 1 in `f`"
                .to_string()
        )
    );
}

#[test]
fn the_evidence_level_does_not_compare_boundaries() {
    // box の挿入の前なので、Repr の食い違いは box の挿入が変換で埋める
    let text = format!(
        "{COUNTER}entry f\nfn f(n.1: tobj) -> tobj {{\n  let u.3: unit = clause Counter.put(n.1)\n  return u.3\n}}\n"
    );
    assert_eq!(check_evidence(&text), Ok(()));
}

#[test]
fn a_clause_function_has_the_reprs_of_its_operation() {
    // 引数の数は境界の検査でないので、evidence の段でも確かめる
    assert_eq!(
        check_evidence(&format!(
            "{COUNTER}entry f\nfn f() -> int {{\n  return 1\n}}\ninternal clause Counter.put fn g(n.0: int) -> unit {{\n  return ()\n}}\n"
        )),
        Err("`g` is a clause of `Counter.put`, so it takes the evidence and 1 arguments after its captures, but it has 1 parameters in `g`".to_string())
    );
    assert_eq!(
        check_evidence(&format!(
            "{COUNTER}entry f\nfn f() -> int {{\n  return 1\n}}\ninternal clause Counter.#4 fn g(e.0: cev) -> unit {{\n  return ()\n}}\n"
        )),
        Err(
            "`g` is a clause of operation 4 of `Counter`, which has 2 operations in `g`"
                .to_string()
        )
    );
}

#[test]
fn a_clause_function_is_only_put_into_a_handler_table() {
    let used_as_value = Err(
        "`g` is a clause of `Counter.put`, but it is used as a function value in `f`".to_string(),
    );
    assert_eq!(
        check_evidence(&format!(
            "{COUNTER}entry f\nfn f(c.0: tobj) -> tobj {{\n  let t.1: tobj = apply c.0(&g)\n  return t.1\n}}\n{PUT_CLAUSE}"
        )),
        used_as_value
    );
    assert_eq!(
        check_evidence(&format!(
            "{COUNTER}entry f\nfn f(m.0: tobj, c.1: tobj) -> tobj {{\n  let g.2: tobj = closure g(m.0)\n  let t.3: tobj = apply c.1(g.2)\n  return t.3\n}}\n{PUT_CLAUSE}"
        )),
        used_as_value
    );
    assert_eq!(
        check_evidence(&format!(
            "{COUNTER}entry f\nfn f() -> tobj {{\n  return &g\n}}\n{PUT_CLAUSE}"
        )),
        used_as_value
    );
    assert_eq!(
        check_evidence(&format!(
            "{COUNTER}entry f\nfn f(m.0: tobj, e.1: obj) -> unit {{\n  let u.2: unit = call g(m.0, e.1, 1)\n  return u.2\n}}\n{PUT_CLAUSE}"
        )),
        Err("`g` is a clause of `Counter.put`, but it is called directly in `f`".to_string())
    );
    // 捕獲のある節は、evidenceのエントリに`closure`で書く
    let put = format!(
        "{COUNTER}entry f\nfn f(m.0: tobj, w.1: tobj) -> unit {{\n  let e.2: ev lin = evidence Counter((), w.1) [&h, closure g(m.0)]\n  let u.4: unit = drop e.2\n  return u.4\n}}\n{PUT_CLAUSE}internal clause Counter.get fn h(e.0: cev, u.1: unit) -> int {{\n  return 0\n}}\n"
    );
    assert_eq!(check_evidence(&put), Ok(()));
}

// 印 (docs/spec/lir.md の「Kind の印の検査」)

#[test]
fn v2_runs_only_on_jump_and_return_at_the_core_ir_levels() {
    let both = |text: &str| {
        let translated = check_translated(text);
        assert_eq!(check_evidence(text), translated, "{text}");
        translated
    };
    // 呼び出しの引数、extern の引数と結果は、box の挿入の後の LIR の段で比べる
    let calls = "\
entry f
fn f(s.0: obj) -> unit {
  let h.1: obj = extern std.FileIn.open(s.0)
  let u.2: unit = call g(h.1)
  return u.2
}
fn g(h.0: obj lin) -> unit {
  let u.1: unit = extern std.FileIn.close(h.0)
  return u.1
}
";
    assert_eq!(both(calls), Ok(()));
    assert_eq!(
        both(
            "entry f\nfn f(s.0: obj lin) -> obj {\n  jump b1(s.0)\nb1(t.1: obj):\n  return t.1\n}\n"
        ),
        Err("a jump to b1 passes `s.0` (lin) to `t.1` (unr) in `f`".to_string())
    );
    assert_eq!(
        both("entry f\nfn f(s.0: obj lin) -> obj {\n  return s.0\n}\n"),
        Err("`s.0` (lin) is returned from a function that returns unr in `f`".to_string())
    );
    // `poly` はどちらとも、定数はどの印とも合う
    assert_eq!(
        both(
            "entry f\nfn f(s.0: obj lin) -> tobj lin {\n  jump b1(s.0, ())\nb1(t.1: tobj poly, u.2: unit lin):\n  return t.1\n}\n"
        ),
        Ok(())
    );
}

#[test]
fn the_build_check_runs_at_the_core_ir_levels() {
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry f
fn f(h.0: obj lin) -> obj {
  let p.1: obj = con (,) #0(h.0, ())
  return p.1
}
";
    let message = Err(
        "`p.1` (unr) is bound to a con of `(,)` #0, whose arguments join to lin in `f`".to_string(),
    );
    assert_eq!(check_translated(text), message);
    assert_eq!(check_evidence(text), message);
    let closure = "\
entry f
fn f(h.0: obj lin) -> tobj {
  let c.1: tobj = closure g(h.0)
  return c.1
}
fn g(h.0: obj lin, u.1: unit) -> tobj lin {
  return h.0
}
";
    assert_eq!(
        check_translated(closure),
        Err(
            "`c.1` (unr) is bound to a closure of `g`, whose captures join to lin in `f`"
                .to_string()
        )
    );
}

/// 分解した値より大きい印の変数は、caseでも`unpack`でも束縛できない (docs/spec/lir.mdの「Kind の印の検査」の
/// 分解する所の検査)。
#[test]
fn a_variable_taken_out_of_a_value_has_at_most_its_mark() {
    let case = |mark: &str| {
        format!(
            "\
layout L {{ N, C(tobj, tobj) }}
entry f
fn f(r.0: tobj{mark}) -> int {{
  switch r.0 L {{ #0 -> b1, #1(y.1: tobj poly, ys.2: tobj) -> b2 }}
b1:
  return 0
b2:
  return 1
}}
"
        )
    };
    let unpack = |mark: &str| {
        format!(
            "\
layout (,) {{ (,)(tobj, tobj) }}
entry f
fn f(r.0: obj{mark}) -> int {{
  unpack r.0 (,) #0(y.1: tobj poly, z.2: tobj)
  return 0
}}
"
        )
    };
    let message = Err("`y.1` (poly) is taken out of `r.0` (unr) in `f`".to_string());
    for text in [case(""), unpack("")] {
        assert_eq!(check_translated(&text), message);
        assert_eq!(check_evidence(&text), message);
    }
    for text in [case(" poly"), unpack(" poly"), case(" lin")] {
        assert_eq!(check_translated(&text), Ok(()));
    }
}

// 着地の印 `prompt v`

fn marked(body: &str, ev: &str, ret: &str) -> String {
    format!("entry f\nfn f(b.0: tobj, {ev}) -> {ret} {{\n{body}}}\n")
}

#[test]
fn prompt_marker_is_accepted_after_the_evidence_pass() {
    let text = format!(
        "{LAND}entry f
fn f(b.0: tobj) -> tobj {{
  let w.1: evv = prim evv_get()
  let ev.2: ev lin = evidence Land((), w.1) [&land$entry]
  let x.3: tobj = yields apply b.0(()) prompt ev.2
  let u.4: unit = drop ev.2
  return x.3
}}
{LAND_ENTRY}"
    );
    assert_eq!(check_evidence(&text), Ok(()));
}

/// 着地の印のevidenceを`evidence`で作るテストの`Land`と、そのエントリの関数。印はフレーム自身の`ev`でなければならない
/// (docs/spec/lir.mdの「verifier」)。
const LAND: &str = "effect Land { land(unit) -> tobj }\n";
const LAND_ENTRY: &str =
    "internal clause Land.land fn land$entry(e.0: cev, u.1: unit) -> tobj {\n  return ()\n}\n";

/// 印`ev.2`をエントリとともに`evidence`で作り、`body`を続ける関数`f`。
fn made(body: &str, ret: &str) -> String {
    format!(
        "{LAND}entry f
fn f(b.0: tobj) -> {ret} {{
  let w.1: evv = prim evv_get()
  let ev.2: ev lin = evidence Land((), w.1) [&land$entry]
{body}}}
{LAND_ENTRY}"
    )
}

#[test]
fn prompt_marker_is_rejected_before_the_evidence_pass() {
    let text = marked(
        "  let x.2: tobj = yields apply b.0(()) prompt ev.1\n  return ev.1\n",
        "ev.1: obj",
        "obj",
    );
    assert_eq!(
        check_translated(&text),
        Err("a prompt marker appears before the evidence pass in `f`".to_string())
    );
}

#[test]
fn prompt_marker_in_tail_position_is_rejected() {
    let text = made(
        "  let x.3: tobj = yields apply b.0(()) prompt ev.2\n  return x.3\n",
        "tobj",
    );
    assert_eq!(
        check_evidence(&text),
        Err("an apply with the prompt marker `ev.2` is in a tail position, which leaves no frame to land on in `f`".to_string())
    );
}

#[test]
fn prompt_marker_on_a_dead_variable_is_rejected() {
    let text = made(
        "  let x.3: tobj = yields apply b.0(()) prompt ev.2\n  return ()\n",
        "unit",
    );
    assert_eq!(
        check_evidence(&text),
        Err(
            "`ev.2` is the prompt marker of an apply, but it is not used after the call in `f`"
                .to_string()
        )
    );
}

#[test]
fn prompt_marker_on_a_non_ev_variable_is_rejected() {
    let text = marked(
        "  let x.2: tobj = yields apply b.0(()) prompt ev.1\n  return ev.1\n",
        "ev.1: tobj",
        "tobj",
    );
    assert_eq!(
        check_evidence(&text),
        Err("`ev.1` is the prompt marker of an apply, but it is tobj, not ev in `f`".to_string())
    );
}

#[test]
fn prompt_marker_used_only_in_a_sibling_branch_is_rejected() {
    let text = format!(
        "layout core.Prelude.Bool {{ False, True }}\n{LAND}entry f\nfn f(b.0: tobj, c.1: enum, e.2: obj) -> obj {{
  let w.3: evv = prim evv_get()
  let ev.4: ev lin = evidence Land((), w.3) [&land$entry]
  switch c.1 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
  let x.5: tobj = yields apply b.0(()) prompt ev.4
  return e.2
b2:
  let u.6: unit = drop ev.4
  return e.2
}}
{LAND_ENTRY}"
    );
    assert_eq!(
        check_evidence(&text),
        Err(
            "`ev.4` is the prompt marker of an apply, but it is not used after the call in `f`"
                .to_string()
        )
    );
}

#[test]
fn prompt_marker_passed_only_to_a_jump_is_accepted() {
    let text = format!(
        "{LAND}entry f
fn f(b.0: tobj) -> tobj {{
  let w.1: evv = prim evv_get()
  let ev.2: ev lin = evidence Land((), w.1) [&land$entry]
  let x.3: tobj = yields apply b.0(()) prompt ev.2
  jump b1(ev.2)
b1(p.4: ev lin):
  let u.5: unit = drop p.4
  return x.3
}}
{LAND_ENTRY}"
    );
    assert_eq!(check_evidence(&text), Ok(()));
}

/// 一様な位置の始まりは、関数の引数の数を超えない。
#[test]
fn a_split_is_not_past_the_end_of_the_parameters() {
    assert_eq!(
        check_translated(
            "entry g\ninternal uniform from 2 fn g(s.0: unit) -> tobj {\n  return ()\n}\n"
        ),
        Err("uniform from 2 is past the end of the 1 parameters in `g`".to_string())
    );
}

// 構造体

const VEC3: &str = "layout Vec3 { Vec3(float, float, float) }\n";

/// 構造体の値を分けるのは `unpack` だけで、タグの `switch` の scrutinee にならない
/// (docs/spec/lir.md の「構造の規則」)。
#[test]
fn a_struct_is_never_a_switch_scrutinee() {
    let rejected = format!(
        "{VEC3}entry f
fn f(v.0: Vec3{{float, float, float}}) -> unit {{
  switch v.0 {{ _ -> b1 }}
b1:
  return ()
}}
"
    );
    assert_eq!(
        check_translated(&rejected),
        Err(
            "`v.0` (Vec3{float, float, float}) is switched on, but a struct is split by an unpack in `f`"
                .to_string()
        )
    );
    let tagged = format!(
        "{VEC3}entry f
fn f(v.0: Vec3{{float, float, float}}) -> unit {{
  switch v.0 Vec3 {{ #0(x.1: float, y.2: float, z.3: float) -> b1 }}
b1:
  return ()
}}
"
    );
    assert_eq!(
        check_translated(&tagged),
        Err(
            "`v.0` (Vec3{float, float, float}) is switched on, but a struct is split by an unpack in `f`"
                .to_string()
        )
    );
    let unpacked = format!(
        "{VEC3}entry f
fn f(v.0: Vec3{{float, float, float}}) -> float {{
  unpack v.0 Vec3 #0(x.1: float, y.2: float, z.3: float)
  return y.2
}}
"
    );
    assert_eq!(check_translated(&unpacked), Ok(()));
    assert_eq!(check_evidence(&unpacked), Ok(()));
    // フィールドの Repr は配置でなく形のものである
    let wrong_field = unpacked
        .replace("y.2: float", "y.2: int")
        .replace("return y.2", "return x.1");
    assert_eq!(
        check_translated(&wrong_field),
        Err("field 1 of `Vec3` #0 is `y.2` (int), but the struct has float in `f`".to_string())
    );
}

/// 構造体の `con` の引数は、配置の宣言した Repr でなく形のフィールドの Repr と、正確な位置として比べる
/// (docs/spec/lir.md の「構造の規則」)。
#[test]
fn a_struct_con_is_checked_against_its_shape() {
    let pair = |n: &str, s: &str| {
        format!(
            "layout (,) {{ (,)(tobj, tobj) }}
{VEC3}entry f
fn f(n.0: {n}, s.1: {s}) -> (,){{int, obj}} {{
  let p.2: (,){{int, obj}} = con (,) #0(n.0, s.1)
  return p.2
}}
"
        )
    };
    assert_eq!(check_translated(&pair("int", "obj")), Ok(()));
    assert_eq!(
        check_translated(&pair("float", "obj")),
        Err(
            "argument 0 of a con of `(,)` #0 is `n.0` (float), but the struct has int in `f`"
                .to_string()
        )
    );
    // 形の `obj` は正確な位置なので、`tobj` の値を受けない
    assert_eq!(
        check_translated(&pair("int", "tobj")),
        Err(
            "argument 1 of a con of `(,)` #0 is `s.1` (tobj), but the struct has obj in `f`"
                .to_string()
        )
    );
    let other_layout =
        pair("int", "obj").replace("con (,) #0(n.0, s.1)", "con Vec3 #0(1.5, 2.5, 3.5)");
    assert_eq!(
        check_translated(&other_layout),
        Err(
            "`p.2` ((,){int, obj}) is bound to a con of `Vec3`, but its struct has the layout `(,)` in `f`"
                .to_string()
        )
    );
    // 引数の印の結びは、構造体の変数の印以下である (作る所の検査)
    let lin = "layout (,) { (,)(tobj, tobj) }
entry f
fn f(n.0: int, s.1: obj lin) -> (,){int, obj lin} {
  let p.2: (,){int, obj lin} = con (,) #0(n.0, s.1)
  return p.2
}
";
    assert_eq!(
        check_translated(lin),
        Err(
            "`p.2` (unr) is bound to a con of `(,)` #0, whose arguments join to lin in `f`"
                .to_string()
        )
    );
    assert_eq!(
        check_translated(
            &lin.replace("-> (,){int, obj lin} {", "-> (,){int, obj lin} lin {")
                .replace(
                    "let p.2: (,){int, obj lin} =",
                    "let p.2: (,){int, obj lin} lin ="
                )
        ),
        Ok(())
    );
}

/// `par` はどちらの段でも受け、`mask` は変換の段でだけ持てる。組の構築子の検査は LIR と同じ部品である
/// (docs/spec/core-ir.md の「verifier」)。
#[test]
fn a_par_is_checked_at_both_stages() {
    let text = |mask: &str, pair: &str| {
        let line = if mask.is_empty() {
            ""
        } else {
            "mask #0 = [Ask]\n"
        };
        format!(
            "layout (,) {{ (,)(tobj, tobj) }}\nlayout Box {{ Box(tobj) }}\n{ASK}{line}entry f\nfn f(a.0: tobj, b.1: tobj) -> obj {{\n  let t.2: obj = {mask}par {pair}(a.0, b.1)\n  return t.2\n}}\n"
        )
    };
    assert_eq!(check_translated(&text("mask #0 ", "(,) #0")), Ok(()));
    assert_eq!(check_evidence(&text("", "(,) #0")), Ok(()));
    assert_eq!(
        check_evidence(&text("mask #0 ", "(,) #0")),
        Err("a mask remains after the evidence pass in `f`".to_string())
    );
    let message = "the pair of a par is `Box` #0, which does not have two tobj fields in `f`";
    assert_eq!(
        check_translated(&text("", "Box #0")),
        Err(message.to_string())
    );
    assert_eq!(
        check_evidence(&text("", "Box #0")),
        Err(message.to_string())
    );
}

/// `std.Par.par`の行は型検査に結ぶだけで、translateは呼び出しを`par`にする。externの命令としてはどの段でも断る
/// (docs/spec/core-ir.md の「verifier」)。
#[test]
fn par_is_not_an_extern_instruction() {
    let text = "entry f\nfn f(a.0: tobj, b.1: tobj) -> obj {\n  let t.2: obj = extern std.Par.par(a.0, b.1)\n  return t.2\n}\n";
    let message = "`std.Par.par` is not an extern instruction in `f`";
    assert_eq!(check_translated(text), Err(message.to_string()));
    assert_eq!(check_evidence(text), Err(message.to_string()));
}

/// 出どころを持つ正しい関数。`s1`は範囲の中で展開されたラムダで、文はそれぞれのスコープの範囲に入る。
const PLACED: &str = "\
entry f
fn f() -> int {
  scope s0: function \"Main.f\" @\"main.em\":1:1..5:9
  scope s1: lambda \"Main.f\" @\"main.em\":2:1..3:9 <- @\"main.em\":2:1
  scope s2: generated \"Main.f$go\" <- @s1
  let x.0: int = extern \"core.Prelude.Num Int.+\"(1, 2) @\"main.em\":2:5 s1
  let y.1: int = extern \"core.Prelude.Num Int.+\"(x.0, 2) @\"other.em\":40:1 s2
  return y.1 @\"main.em\":4:1
}
";

fn placed(from: &str, to: &str) -> String {
    assert!(PLACED.contains(from), "{from}");
    PLACED.replace(from, to)
}

/// 出どころの誤りは、translateの後とevidence passingの後のどちらのverifierも同じに拒む。
fn refused_at_both(text: &str, message: &str) {
    let expected = Err(format!("{message} in `f`"));
    assert_eq!(check_translated(text), expected);
    assert_eq!(check_evidence(text), expected);
}

/// Core IRのverifierも、LIRと同じ規則で出どころを確かめる。範囲を持たないソースのスコープの位置は、どこに
/// あってもよい(docs/spec/lir.mdの「出どころ」)。
#[test]
fn origins_in_range_are_accepted() {
    assert_eq!(check_translated(PLACED), Ok(()));
    assert_eq!(check_evidence(PLACED), Ok(()));
}

/// 文と終端のスコープは表にあり、根は親を持たず、ほかのスコープは自分より前のスコープを親に持つ。
#[test]
fn origins_name_scopes_in_order() {
    refused_at_both(
        &placed("@\"main.em\":4:1\n", "@s3\n"),
        "an origin names the scope s3, which is not in the table",
    );
    // 読み手は前の行でない親を断るので、根の親と後ろ向きの親はメモリの上で作る
    let refused = |scope: usize, parent: ScopeId, message: &str| {
        let mut program = read(PLACED);
        program.functions[0].scopes[scope].parent = Some(At::unplaced(parent));
        let expected = Err(format!("{message} in `f`"));
        assert_eq!(
            verify_translated(&program).map_err(|error| error.to_string()),
            expected
        );
        assert_eq!(
            verify_evidence(&program).map_err(|error| error.to_string()),
            expected
        );
    };
    refused(0, ScopeId::ROOT, "the root scope s0 has a parent");
    refused(
        2,
        ScopeId(2),
        "scope s2 has the parent scope s2, which is not before it",
    );
}

/// 範囲を持つソースのスコープの位置は、その範囲に入る。スコープの親の位置は、親のスコープのソースの範囲に入る。
#[test]
fn origins_lie_in_their_sources() {
    refused_at_both(
        &placed("@\"main.em\":2:5 s1", "@\"main.em\":3:10 s1"),
        "the position 3:10 in scope s1 is outside its source",
    );
    refused_at_both(
        &placed("3:9 <- @\"main.em\":2:1", "3:9 <- @\"main.em\":6:1"),
        "the parent of scope s1: the position 6:1 in scope s0 is outside its source",
    );
}
