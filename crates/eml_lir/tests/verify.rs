//! LIR のテキストで書いた LIR で、verifier が正しいものを受け入れ、壊れたものを拒むことを確かめる (docs/spec/lir.md)。
//! 構造の規則 R1 から R8 と、前の形の IR から引き継いだ検査を1つずつ確かめる。

use eml_lir::text;
use eml_lir::{
    At, MaskItem, MaskRef, Prim, Program, Repr, Rhs, Stmt, StmtKind, StructId, verify,
    verify_flattened, verify_lowered, verify_scopes,
};
use eml_lir::{ScopeId, Source, SourceId, SourceKind, Span, VarId, verify_borrowed};

use crate::common::ENTRY;

/// 手で書く IR の配置の行。プログラムの先頭に置く。
const BOOL: &str = "layout core.Prelude.Bool { False, True }\n";
const OPTION: &str = "layout Option { None, Some(tobj) }\n";
const PAIR: &str = "layout (,) { (,)(tobj, tobj) }\n";
const BOX: &str = "layout Box { Box(tobj) }\n";

fn read(text: &str) -> Program {
    text::read(text).unwrap_or_else(|error| panic!("{error}"))
}

fn check(text: &str) -> Result<(), String> {
    verify(&read(text)).map_err(|error| error.to_string())
}

fn check_scopes(text: &str) -> Result<(), String> {
    verify_scopes(&read(text)).map_err(|error| error.to_string())
}

fn check_lowered(text: &str) -> Result<(), String> {
    verify_lowered(&read(text)).map_err(|error| error.to_string())
}

/// spec の「テキストの形」の例。RC の対象の変数がないので、どちらの段でも通る。
const SPEC_EXAMPLE: &str = "\
layout core.Prelude.Bool { False, True }
entry f
fn f(x.0: int) -> int {
  let c.1: enum = extern \"core.Prelude.Ord Int.<\"(x.0, 10)
  switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  jump b3(x.0)
b2:
  let t.2: int = extern \"core.Prelude.Num Int.+\"(x.0, 1) @\"main.em\":2:20
  jump b3(t.2)
b3(t.3: int):
  return t.3
}
";

/// `pick b s = let t = if b then "s" else s in t ++ s` の Perceus の後の形。`dup` が偽のとき、b2 は `s` を複製せずに
/// 渡すので、b3 へ入る2本の `jump` の所有がそろわない。
fn pick(dup: bool) -> String {
    let dup = if dup { "  dup s.1\n" } else { "" };
    format!(
        "{BOOL}entry pick
fn pick(b.0: enum, s.1: obj) -> obj {{
  switch b.0 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
  let s.2: obj = const \"s\"
  jump b3(s.2)
b2:
{dup}  jump b3(s.1)
b3(t.3: obj):
  let t.4: obj = extern core.Prelude.++(t.3, s.1)
  return t.4
}}
"
    )
}

/// `g s = s`。
const IDENTITY: &str = "fn g(s.0: obj) -> obj {\n  return s.0\n}\n";

/// `k n = n`。
const K: &str = "fn k(a.0: int) -> int {\n  return a.0\n}\n";

/// `d` を `switch` で分解し、`#1` の行き先 b2 の `body` が、`d` から借りたフィールド `x` を使う。`#0` の行き先は
/// 所有をすべて手放す。`c` は `apply` で呼ぶ値である。
fn borrowing_arm(body: &str) -> String {
    format!(
        "{OPTION}{BOX}entry g
{IDENTITY}{K}fn f(d.0: tobj, c.1: tobj) -> obj {{
  switch d.0 Option {{ #0 -> b1, #1(x.2: obj) -> b2 }}
b1:
  decref d.0
  decref c.1
  let e.3: obj = const \"e\"
  return e.3
b2:
{body}}}
"
    )
}

/// `p` を `unpack` で分解し、`body` が `p` から借りたフィールド `a` と `b` を使う。
fn unpacking(body: &str) -> String {
    format!(
        "{PAIR}{OPTION}{BOX}entry f\nfn f(p.0: obj) -> obj {{\n  unpack p.0 (,) #0(a.1: obj, b.2: tobj)\n{body}}}\n"
    )
}

/// `n` を使う合流のブロックの前で、片方の経路だけが呼び出しをする。
fn call_on_one_path() -> String {
    format!(
        "{BOOL}entry k
{K}fn f(n.0: int, c.1: enum) -> int {{
  switch c.1 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
  let t.2: int = call k(1)
  jump b3(t.2)
b2:
  jump b3(1)
b3(r.3: int):
  let u.4: int = extern \"core.Prelude.Num Int.+\"(n.0, r.3)
  return u.4
}}
"
    )
}

const ASK: &str = "effect Ask { ask(tobj) -> tobj }\n";

#[test]
fn the_spec_example_is_accepted() {
    assert_eq!(check_scopes(SPEC_EXAMPLE), Ok(()));
    assert_eq!(check(SPEC_EXAMPLE), Ok(()));
}

#[test]
fn a_duplicated_string_used_twice_is_accepted() {
    let text = "\
entry twice
fn twice(s.0: obj) -> obj {
  dup s.0
  let t.1: obj = extern core.Prelude.++(s.0, s.0)
  return t.1
}
";
    assert_eq!(check(text), Ok(()));
}

#[test]
fn a_tail_call_that_takes_every_owned_value_is_accepted() {
    let text =
        format!("entry g\n{IDENTITY}fn caller(s.0: obj) -> obj {{\n  tail call g(s.0)\n}}\n");
    assert_eq!(check(&text), Ok(()));
}

// R1

#[test]
fn an_edge_to_the_entry_block_is_rejected() {
    let text = "entry f\nfn f(x.0: int) -> int {\n  jump b1()\nb1:\n  jump b0(x.0)\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("an edge from b1 goes to the entry block in `f`".to_string())
    );
}

// R2

#[test]
fn an_edge_back_to_an_earlier_block_is_rejected() {
    let text = "entry f\nfn f() -> int {\n  jump b1()\nb1:\n  jump b2()\nb2:\n  jump b1()\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("an edge from b2 goes back to b1 in `f`".to_string())
    );
}

#[test]
fn an_edge_to_itself_is_rejected() {
    let text = "entry f\nfn f() -> int {\n  jump b1()\nb1:\n  jump b1()\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("an edge from b1 goes back to b1 in `f`".to_string())
    );
}

#[test]
fn an_edge_to_a_missing_block_is_rejected() {
    let mut program = read("entry f\nfn f() -> int {\n  jump b1()\nb1:\n  return 1\n}\n");
    program.functions[0].blocks.pop();
    assert_eq!(
        verify_scopes(&program).map_err(|error| error.to_string()),
        Err("an edge from b0 goes to b1, which does not exist in `f`".to_string())
    );
}

// R3

#[test]
fn a_switch_target_entered_by_a_jump_is_rejected() {
    let text = "\
entry f
fn f(x.0: int) -> int {
  switch x.0 { 1 -> b1, _ -> b2 }
b1:
  jump b2()
b2:
  return x.0
}
";
    assert_eq!(
        check_scopes(text),
        Err("b2 is the target of both a switch and a jump in `f`".to_string())
    );
}

#[test]
fn a_switch_target_with_parameters_is_rejected() {
    let text = "\
entry f
fn f(x.0: int) -> int {
  switch x.0 { 1 -> b1, _ -> b2 }
b1:
  return 1
b2(y.1: int):
  return y.1
}
";
    assert_eq!(
        check_scopes(text),
        Err("b2 is the target of a switch but takes parameters in `f`".to_string())
    );
}

#[test]
fn a_block_entered_by_two_switch_edges_is_rejected() {
    let text = "\
entry f
fn f(x.0: int) -> int {
  switch x.0 { 1 -> b1, _ -> b1 }
b1:
  return x.0
}
";
    assert_eq!(
        check_scopes(text),
        Err("b1 is the target of 2 switch edges in `f`".to_string())
    );
}

// R4

#[test]
fn a_block_without_an_edge_into_it_is_rejected() {
    let text = "entry f\nfn f() -> int {\n  return 1\nb1:\n  return 2\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("b1 has no edge into it in `f`".to_string())
    );
}

#[test]
fn a_jump_with_the_wrong_number_of_values_is_rejected() {
    let text = "entry f\nfn f() -> int {\n  jump b1(1, 2)\nb1(y.0: int):\n  return y.0\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("a jump to b1 passes 2 values, but b1 takes 1 in `f`".to_string())
    );
}

#[test]
fn a_merge_block_with_two_parameters_is_accepted() {
    // 合流のブロックは、RC の対象の引数をどちらも所有して始まり、`jump` は渡す値の所有を渡す
    let text = "\
entry two
fn two(s.0: obj) -> obj {
  let u.1: obj = const \"s\"
  jump b1(s.0, u.1)
b1(a.2: obj, b.3: obj):
  let c.4: obj = extern core.Prelude.++(a.2, b.3)
  return c.4
}
";
    assert_eq!(check(text), Ok(()));
}

// R5

#[test]
fn a_variable_defined_twice_is_rejected() {
    let text = "\
entry f
fn f() -> obj {
  let s.0: obj = const \"s\"
  let s.0: obj = const \"s\"
  return s.0
}
";
    assert_eq!(
        check(text),
        Err("`s.0` is defined twice in `f`".to_string())
    );
}

#[test]
fn a_variable_defined_in_two_blocks_is_rejected() {
    // 両方の経路で定義しても、合流のブロックでは使えない。値は引数で渡す
    let text = "\
entry f
fn f(x.0: int) -> int {
  switch x.0 { 1 -> b1, _ -> b2 }
b1:
  let t.1: int = extern \"core.Prelude.Num Int.+\"(x.0, 1)
  jump b3()
b2:
  let t.1: int = extern \"core.Prelude.Num Int.+\"(x.0, 2)
  jump b3()
b3:
  return t.1
}
";
    assert_eq!(
        check_scopes(text),
        Err("`t.1` is defined twice in `f`".to_string())
    );
}

#[test]
fn a_field_and_a_parameter_with_one_number_are_rejected() {
    let text = "\
layout Option { None, Some(tobj) }
entry f
fn f(d.0: tobj) -> unit {
  switch d.0 Option { #0 -> b1, #1(d.0: tobj) -> b2 }
b1:
  return ()
b2:
  return ()
}
";
    assert_eq!(
        check_scopes(text),
        Err("`d.0` is defined twice in `f`".to_string())
    );
}

// R6: 支配

#[test]
fn a_variable_used_outside_its_scope_is_rejected() {
    let text = "entry f\nfn f() -> obj {\n  return s.0\n}\n";
    assert_eq!(
        check(text),
        Err("`s.0` is used outside its scope in `f`".to_string())
    );
}

#[test]
fn a_variable_used_before_its_definition_is_rejected() {
    let text = "\
entry f
fn f(x.0: int) -> int {
  let a.1: int = extern \"core.Prelude.Num Int.+\"(b.2, 1)
  let b.2: int = extern \"core.Prelude.Num Int.+\"(x.0, 1)
  return a.1
}
";
    assert_eq!(
        check_scopes(text),
        Err("`b.2` is used outside its scope in `f`".to_string())
    );
}

#[test]
fn a_variable_used_in_its_own_definition_is_rejected() {
    let text = "entry f\nfn f() -> int {\n  let a.0: int = extern \"core.Prelude.Num Int.+\"(a.0, 1)\n  return a.0\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("`a.0` is used outside its scope in `f`".to_string())
    );
}

#[test]
fn a_variable_of_another_branch_is_rejected() {
    let text = "\
entry f
fn f(x.0: int) -> int {
  switch x.0 { 1 -> b1, _ -> b2 }
b1:
  let t.1: int = extern \"core.Prelude.Num Int.+\"(x.0, 1)
  jump b3(t.1)
b2:
  jump b3(t.1)
b3(r.2: int):
  return r.2
}
";
    assert_eq!(
        check_scopes(text),
        Err("`t.1` is used outside its scope in `f`".to_string())
    );
}

#[test]
fn a_merge_block_does_not_see_a_variable_defined_on_one_path() {
    let text = "\
entry f
fn f(x.0: int) -> int {
  switch x.0 { 1 -> b1, _ -> b2 }
b1:
  let t.1: int = extern \"core.Prelude.Num Int.+\"(x.0, 1)
  jump b3()
b2:
  jump b3()
b3:
  return t.1
}
";
    assert_eq!(
        check_scopes(text),
        Err("`t.1` is used outside its scope in `f`".to_string())
    );
}

#[test]
fn a_field_is_in_scope_only_in_its_arm() {
    let text = "\
layout Option { None, Some(tobj) }
entry f
fn f(d.0: tobj) -> obj {
  switch d.0 Option { #0 -> b1, #1(x.1: obj) -> b2 }
b1:
  return x.1
b2:
  return x.1
}
";
    assert_eq!(
        check_scopes(text),
        Err("`x.1` is used outside its scope in `f`".to_string())
    );
}

#[test]
fn a_field_is_in_scope_in_the_blocks_its_arm_dominates() {
    let text = "\
layout core.Prelude.Bool { False, True }
layout Option { None, Some(tobj) }
entry f
fn f(d.0: tobj, c.1: enum) -> obj {
  switch d.0 Option { #0 -> b1, #1(x.2: obj) -> b2 }
b1:
  decref d.0
  let e.3: obj = const \"e\"
  return e.3
b2:
  switch c.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
b3:
  jump b5()
b4:
  jump b5()
b5:
  release d.0 Option #1(x.2)
  return x.2
}
";
    assert_eq!(check(text), Ok(()));
}

// R6: 所有

#[test]
fn a_merge_block_is_accepted() {
    assert_eq!(check(&pick(true)), Ok(()));
}

#[test]
fn jumps_that_own_different_values_are_rejected() {
    assert_eq!(
        check(&pick(false)),
        Err("a jump to b3 owns [] but an earlier jump to it owns [s.1] in `pick`".to_string())
    );
}

#[test]
fn scopes_accept_a_merge_block_before_perceus() {
    assert_eq!(check_scopes(&pick(false)), Ok(()));
}

#[test]
fn a_value_owned_by_every_jump_is_owned_by_the_merge_block() {
    let released = "\
layout core.Prelude.Bool { False, True }
entry f
fn f(s.0: obj, c.1: enum) -> int {
  switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  jump b3(1)
b2:
  jump b3(2)
b3(n.2: int):
  decref s.0
  return n.2
}
";
    assert_eq!(check(released), Ok(()));
    let kept = released.replace("  decref s.0\n", "");
    assert_eq!(
        check(&kept),
        Err("`s.0` is still owned at the end of the function in `f`".to_string())
    );
}

// R6: 呼び出しの後

#[test]
fn scopes_keep_variables_in_scope_after_a_call() {
    let text = format!(
        "entry k
{K}fn f(n.0: int) -> int {{
  let t.1: int = call k(n.0)
  let t.2: int = extern \"core.Prelude.Num Int.+\"(n.0, t.1)
  return t.2
}}
"
    );
    assert_eq!(check_scopes(&text), Ok(()));
    assert_eq!(check_scopes(&call_on_one_path()), Ok(()));
}

// R7

#[test]
fn a_jump_with_a_variable_of_another_repr_is_rejected() {
    let text = "entry f\nfn f(x.0: int) -> obj {\n  jump b1(x.0)\nb1(s.1: obj):\n  return s.1\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("a jump to b1 passes `x.0` (int) to `s.1` (obj) in `f`".to_string())
    );
}

#[test]
fn a_jump_with_a_constant_that_does_not_fit_is_rejected() {
    let text = "entry f\nfn f() -> int {\n  jump b1(#1)\nb1(y.0: int):\n  return y.0\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("a jump to b1 passes #1 to `y.0` (int) in `f`".to_string())
    );
}

#[test]
fn constants_fit_the_reprs_of_their_values() {
    // タグは `enum` にも、即値を持てる `tobj` にも入る。関数の値は `tobj` の即値である
    let text = format!(
        "\
entry f
fn f() -> unit {{
  jump b1(3, #1, #0, &i, ())
b1(n.0: int, e.1: enum, t.2: tobj, g.3: tobj, u.4: unit):
  decref t.2
  decref g.3
  return u.4
}}
{UNIFORM}"
    );
    assert_eq!(check(&text), Ok(()));
}

#[test]
fn an_unpack_of_a_value_that_is_not_obj_is_rejected() {
    let text = "layout Box { Box(tobj) }\nentry f\nfn f(p.0: tobj) -> int {\n  unpack p.0 Box #0(a.1: int)\n  return a.1\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("`p.0` (tobj) is unpacked, but only obj can be in `f`".to_string())
    );
}

#[test]
fn an_unpack_without_fields_is_rejected() {
    let text = "layout Box { Box(tobj) }\nentry f\nfn f(p.0: obj) -> unit {\n  unpack p.0 Box #0()\n  return ()\n}\n";
    assert_eq!(
        check_scopes(text),
        Err(
            "an unpack of `p.0` as `Box` #0 has 0 fields, but the constructor has 1 in `f`"
                .to_string()
        )
    );
}

/// 場所の形の`unpack`の場所は、コンストラクタのフィールドの数と構造体の形のフィールドの数より小さく、束縛する
/// 変数のReprはその場所のReprに合う。コード生成はその場所の語を読むので、どのビルドでも確かめる
/// (docs/spec/lir.mdの「構造の規則」)。
#[test]
fn an_unpack_slot_is_in_range_and_has_the_repr_of_its_field() {
    let text = |head: &str, value: &str, stmt: &str| {
        format!("{head}entry f\nfn f(p.0: {value}) -> int {{\n  {stmt}\n  return 0\n}}\n")
    };
    let unpack = |head: &str, value: &str, stmt: &str| layout_error(&text(head, value, stmt));
    // 構造体の値は開く前の段にだけある
    let unpack_struct = |head: &str, value: &str, stmt: &str| {
        check_scopes(&text(head, value, stmt)).expect_err(stmt)
    };
    assert_eq!(
        unpack(PAIR_INT, "obj", "unpack p.0 Pair #0[2](a.1: tobj)"),
        "an unpack of `p.0` as `Pair` #0 binds slot 2, but the constructor has 2 fields"
    );
    assert_eq!(
        unpack(PAIR_INT, "obj", "unpack p.0 Pair #0[1](a.1: tobj)"),
        "field 1 of `Pair` #0 is `a.1` (tobj), but the layout has int"
    );
    assert_eq!(
        unpack_struct(PAIR_INT, "Pair{tobj}", "unpack p.0 Pair #0[1](a.1: int)"),
        "an unpack of `p.0` as `Pair` #0 binds slot 1, but the struct has 1 fields in `f`"
    );
    assert_eq!(
        unpack_struct(
            PAIR_INT,
            "Pair{tobj, int}",
            "unpack p.0 Pair #0[0](a.1: int)"
        ),
        "field 0 of `Pair` #0 is `a.1` (int), but the struct has tobj in `f`"
    );
}

#[test]
fn a_returned_variable_has_the_repr_of_the_function() {
    let text = "entry f\nfn f(s.0: obj) -> int {\n  return s.0\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("`s.0` (obj) is returned from a function that returns int in `f`".to_string())
    );
}

/// 互換でない `return` は、末尾の位置の呼び出しの後でも拒む。box の挿入は末尾の位置の呼び出しの結果も関数の `ret`
/// へ変換するためである (docs/spec/lir.md の「末尾の位置の呼び出し」)。
#[test]
fn an_incompatible_return_is_rejected_even_after_a_tail_position_call() {
    let g = "fn g(x.0: tobj) -> tobj {\n  return x.0\n}\n";
    let tail = format!(
        "entry g\n{g}fn f(c.0: tobj) -> int {{\n  let r.1: tobj = call g(c.0)\n  let s.2: obj = const \"unused\"\n  return r.1\n}}\n"
    );
    assert_eq!(
        check_scopes(&tail),
        Err("`r.1` (tobj) is returned from a function that returns int in `f`".to_string())
    );
    for text in [
        format!(
            "entry g\n{g}fn f(c.0: tobj, s.1: obj) -> int {{\n  let r.2: tobj = call g(c.0)\n  let u.3: unit = extern std.Prelude.println(s.1)\n  return r.2\n}}\n"
        ),
        format!("entry g\n{g}fn f(c.0: tobj) -> int {{\n  return c.0\n}}\n"),
    ] {
        let returned = if text.contains("r.2") { "r.2" } else { "c.0" };
        assert_eq!(
            check_scopes(&text),
            Err(format!(
                "`{returned}` (tobj) is returned from a function that returns int in `f`"
            ))
        );
    }
}

/// `obj` の値と `unit` の値と `()` を、`tobj` の引数に渡す。`decrefs` は、所有の段で受けた値を手放す文である。
fn compatible_jump(decrefs: &str) -> String {
    format!(
        "entry f
fn f(s.0: obj, u.1: unit) -> tobj {{
  jump b1(s.0, u.1, ())
b1(a.2: tobj, b.3: tobj, c.4: tobj):
{decrefs}  return a.2
}}
"
    )
}

#[test]
fn a_jump_passes_values_to_compatible_parameters() {
    // `obj` と `tobj`、`unit` と `tobj` は互換で、命令なしで行き来する (docs/spec/lir.md の「値の表現」)
    assert_eq!(check_scopes(&compatible_jump("")), Ok(()));
    assert_eq!(
        check(&compatible_jump("  decref b.3\n  decref c.4\n")),
        Ok(())
    );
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
    assert_eq!(check_scopes(text), Ok(()));
    assert_eq!(check(text), Ok(()));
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
        assert_eq!(rejected_at_both_levels(text), message);
    }
}

#[test]
fn the_uses_of_a_never_binder_are_compared_after_the_boxing_pass() {
    // boxの挿入より前は、互換の位置の使いを位置と比べない。変換が入った後の段では、ほかの変数と同じく比べる
    // (docs/spec/lir.mdの「`never` の操作」)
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
    assert_eq!(check_lowered(text), Ok(()));
    assert_eq!(
        rejected_at_both_levels(text),
        "`t.0` (int) is returned from a function that returns tobj in `f`"
    );
}

#[test]
fn the_result_of_a_call_is_compared_with_the_callee() {
    let text =
        format!("entry k\n{K}fn f() -> obj {{\n  let t.0: obj = call k(1)\n  return t.0\n}}\n");
    assert_eq!(
        rejected_at_both_levels(&text),
        "`t.0` (obj) is bound to `k`, which returns int in `f`"
    );
}

/// 所有を見る前に断る IR の誤り。どちらの段でも同じ誤りになる。
fn rejected_at_both_levels(text: &str) -> String {
    let error = check_scopes(text).expect_err(text);
    assert_eq!(check(text), Err(error.clone()));
    error
}

#[test]
fn an_extern_argument_of_another_repr_is_rejected() {
    let text = "entry f\nfn f(s.0: obj) -> int {\n  let t.1: int = extern \"core.Prelude.Num Int.+\"(s.0, 1)\n  return t.1\n}\n";
    assert_eq!(
        rejected_at_both_levels(text),
        "argument 0 of `core.Prelude.Num Int.+` is `s.0` (obj), but the extern takes int in `f`"
    );
}

#[test]
fn an_extern_argument_constant_that_does_not_fit_is_rejected() {
    let text = "entry f\nfn f(n.0: int) -> int {\n  let t.1: int = extern \"core.Prelude.Num Int.+\"(n.0, ())\n  return t.1\n}\n";
    assert_eq!(
        rejected_at_both_levels(text),
        "argument 1 of `core.Prelude.Num Int.+` is (), but the extern takes int in `f`"
    );
}

#[test]
fn an_extern_result_bound_to_another_repr_is_rejected() {
    let text = "entry f\nfn f(n.0: int) -> obj {\n  let t.1: obj = extern \"core.Prelude.Ord Int.<\"(n.0, 1)\n  return t.1\n}\n";
    assert_eq!(
        rejected_at_both_levels(text),
        "`t.1` (obj) is bound to `core.Prelude.Ord Int.<`, which returns enum in `f`"
    );
}

#[test]
fn an_extern_takes_constants_that_fit_its_row() {
    // 引数のないコンストラクタは `enum` の引数に収まる
    let text = "entry f\nfn f() -> enum {\n  let c.0: enum = extern \"core.Prelude.Eq Bool.==\"(#1, #0)\n  return c.0\n}\n";
    assert_eq!(check_scopes(text), Ok(()));
    assert_eq!(check(text), Ok(()));
}

// 境界の検査

/// 値として使う一様な関数。
const UNIFORM: &str = "\
fn i(u.0: unit) -> unit {
  return u.0
}
";

/// 引数が `params` で本体が `body` の `f` に、エフェクト `Ask` と `Fail` と一様な関数を添える。
fn calling(params: &str, body: &str) -> String {
    format!(
        "{ASK}effect Fail {{ never fail(tobj) -> never }}\nentry f\nfn f({params}) -> tobj {{\n{body}}}\n{UNIFORM}"
    )
}

/// `tobj` を2つ受けて手放す関数。
const TAKES_TOBJ: &str =
    "fn g(a.0: tobj, b.1: tobj) -> unit {\n  decref a.0\n  decref b.1\n  return ()\n}\n";

#[test]
fn the_arguments_of_a_direct_call_are_compatible_with_the_parameters() {
    let call = |args: &str| {
        format!(
            "\
entry f
fn f(s.0: obj, x.1: int, u.2: unit) -> unit {{
  let t.3: unit = call g({args})
  return t.3
}}
{TAKES_TOBJ}"
        )
    };
    // `obj` の変数、`unit` の変数、`()` は、命令なしで `tobj` の引数に渡せる
    assert_eq!(check(&call("s.0, u.2")), Ok(()));
    assert_eq!(check(&call("s.0, ()")), Ok(()));
    assert_eq!(
        rejected_at_both_levels(&call("x.1, ()")),
        "argument 0 of `g` is `x.1` (int), but the function takes tobj in `f`"
    );
    assert_eq!(
        rejected_at_both_levels(&call("s.0, 5")),
        "argument 1 of `g` is 5, but the function takes tobj in `f`"
    );
}

#[test]
fn the_result_of_a_call_is_bound_to_a_compatible_variable() {
    // `tobj` を返す関数の結果は、`obj` の変数でも `unit` の変数でも受けられる
    let text = "\
entry f
fn f() -> unit {
  let s.0: obj = call h()
  let u.1: unit = call h()
  decref s.0
  return u.1
}
fn h() -> tobj {
  return ()
}
";
    assert_eq!(check(text), Ok(()));
}

#[test]
fn the_arguments_of_a_closure_are_compatible_with_the_parameters() {
    let closure = |arg: &str| {
        format!(
            "\
entry f
fn f(s.0: obj, n.1: int) -> tobj {{
  let c.2: tobj = closure g({arg})
  return c.2
}}
fn g(a.0: tobj, b.1: tobj) -> tobj {{
  decref b.1
  return a.0
}}
"
        )
    };
    assert_eq!(check(&closure("s.0")), Ok(()));
    assert_eq!(
        rejected_at_both_levels(&closure("n.1")),
        "argument 0 of a closure of `g` is `n.1` (int), but the function takes tobj in `f`"
    );
}

#[test]
fn a_function_value_is_uniform_beyond_its_captures() {
    // `apply` は引数と結果を一様に渡すので、関数の値にする関数は捕獲より後ろの引数と結果が一様である。`&k` と `&h` は
    // そうでないので拒む (docs/spec/lir.md の「関数の ABI」)
    let value = |atom: &str| {
        format!(
            "\
entry f
fn f() -> tobj {{
  return {atom}
}}
{K}fn h(a.0: tobj) -> int {{
  let n.1: int = unbox a.0
  decref a.0
  return n.1
}}
{UNIFORM}"
        )
    };
    assert_eq!(check(&value("&i")), Ok(()));
    for name in ["k", "h"] {
        assert_eq!(
            check(&value(&format!("&{name}"))),
            Err(format!(
                "`{name}` is used as a value with 0 captures, but its later parameters and its result are not all uniform in `f`"
            ))
        );
    }
    // 関数の値は位置に収まるかを確かめる。`&i` は `int` の位置に収まらない
    assert_eq!(
        rejected_at_both_levels(&format!(
            "entry f\nfn f() -> int {{\n  return &i\n}}\n{UNIFORM}"
        )),
        "&i is returned from a function that returns int in `f`"
    );
    for body in [
        "  let d.0: tobj = con Option #1(&i)\n  return d.0\n",
        "  let c.0: tobj = closure g(&i)\n  return c.0\n",
        "  let c.0: tobj = closure g(())\n  let t.1: tobj = apply c.0(&i)\n  return t.1\n",
    ] {
        let text = format!(
            "{OPTION}entry f\nfn f() -> tobj {{\n{body}}}\nfn g(a.0: tobj, b.1: unit) -> tobj {{\n  return a.0\n}}\n{UNIFORM}"
        );
        assert_eq!(check(&text), Ok(()));
    }
}

#[test]
fn a_function_value_takes_a_parameter() {
    // 値の呼び出しは引数を1つ以上渡すので、引数のない関数は値にならない (docs/spec/lir.mdの「関数の ABI」)
    for body in [
        "  let t.0: tobj = apply &z(())\n  return t.0\n",
        "  let p.0: obj = par (,) #0(&z, &z)\n  return p.0\n",
        "  return &z\n",
    ] {
        let text = format!(
            "layout (,) {{ (,)(tobj, tobj) }}\nentry f\nfn f() -> tobj {{\n{body}}}\nfn z() -> tobj {{\n  return ()\n}}\n"
        );
        assert_eq!(
            rejected_at_both_levels(&text),
            "`z` is used as a value, but it takes no parameters in `f`"
        );
    }
}

#[test]
fn an_apply_passes_an_argument() {
    let text = |body: &str| format!("entry f\nfn f() -> tobj {{\n{body}}}\n{UNIFORM}");
    let bound = text("  let t.0: tobj = apply &i()\n  return t.0\n");
    let message = "an apply passes no arguments in `f`";
    assert_eq!(check_lowered(&bound), Err(message.to_string()));
    assert_eq!(rejected_at_both_levels(&bound), message);
    assert_eq!(
        rejected_at_both_levels(&text("  tail apply &i()\n")),
        "a tail apply passes no arguments in `f`"
    );
}

#[test]
fn a_const_a_closure_and_a_drop_bind_their_own_reprs() {
    // 束縛のReprは命令だけで決まるので、互換なReprも受けない (docs/spec/lir.mdの「値の表現」)
    for (body, message) in [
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
        assert_eq!(check_lowered(&text), Err(message.to_string()));
        assert_eq!(rejected_at_both_levels(&text), message);
    }
}

#[test]
fn a_closure_checks_its_argument_scopes() {
    // 捕獲の位置は一様でなくてよい。捕獲の引数の範囲は確かめる
    let closure = |g: &str, arg: &str| {
        format!(
            "\
entry f
fn f() -> tobj {{
  let c.0: tobj = closure g({arg})
  return c.0
}}
fn g(a.0: {g}, b.1: tobj) -> tobj {{
  return b.1
}}
"
        )
    };
    assert_eq!(check(&closure("int", "5")), Ok(()));
    assert_eq!(
        rejected_at_both_levels(&closure("tobj", "c.0")),
        "`c.0` is used outside its scope in `f`"
    );
}

#[test]
fn the_operands_of_uniform_calls_are_compatible_with_tobj() {
    for (params, body, message) in [
        (
            "c.0: tobj, n.1: int",
            "  let t.2: tobj = apply n.1(())\n  return t.2\n",
            "the callee of an apply is `n.1` (int), but an apply takes tobj",
        ),
        (
            "c.0: tobj, n.1: int",
            "  let t.2: tobj = apply c.0(n.1)\n  return t.2\n",
            "argument 0 of an apply is `n.1` (int), but an apply takes tobj",
        ),
        (
            "n.0: int",
            "  let t.1: tobj = clause Ask.ask(n.0)\n  return t.1\n",
            "argument 0 of a clause of `Ask.ask` is `n.0` (int), but the operation takes tobj",
        ),
        (
            "",
            "  let t.2: int = clause Fail.fail(1)\n  return ()\n",
            "argument 0 of a clause of `Fail.fail` is 1, but the operation takes tobj",
        ),
        (
            "n.0: int",
            "  let u.1: unit = prim yield_cont_set(n.0)\n  return u.1\n",
            "argument 0 of `prim yield_cont_set` is `n.0` (int), but the primitive takes tobj",
        ),
    ] {
        assert_eq!(
            rejected_at_both_levels(&calling(params, body)),
            format!("{message} in `f`")
        );
    }
}

#[test]
fn the_results_of_uniform_calls_are_bound_to_variables_compatible_with_tobj() {
    for (params, body, message) in [
        (
            "",
            "  let t.0: int = apply &i(())\n  return ()\n",
            "`t.0` (int) is bound to an apply, which returns tobj",
        ),
        (
            "",
            "  let t.0: int = clause Ask.ask(())\n  return ()\n",
            "`t.0` (int) is bound to a clause of `Ask.ask`, which returns tobj",
        ),
        (
            "",
            "  let w.0: int = prim evv_get()\n  return ()\n",
            "`w.0` (int) is bound to `prim evv_get`, which returns evv",
        ),
    ] {
        assert_eq!(
            rejected_at_both_levels(&calling(params, body)),
            format!("{message} in `f`")
        );
    }
}

/// 末尾呼び出しの結果の Repr は、呼び出し元の `ret` と互換である (docs/spec/lir.md の「末尾の位置の呼び出し」)。
#[test]
fn a_tail_call_result_is_compatible_with_the_ret() {
    let tail = |ret: &str, params: &str, call: &str| {
        format!("{ASK}entry f\nfn f({params}) -> {ret} {{\n  tail {call}\n}}\n{K}{UNIFORM}")
    };
    for (ret, params, call) in [
        ("tobj", "c.0: tobj", "apply c.0(())"),
        ("int", "", "call k(1)"),
        ("tobj", "", "clause Ask.ask(())"),
    ] {
        assert_eq!(check(&tail(ret, params, call)), Ok(()), "{call}");
    }
    for (ret, params, call, message) in [
        (
            "tobj",
            "",
            "call k(1)",
            "a tail call to `k` returns int, but this function returns tobj",
        ),
        (
            "int",
            "c.0: tobj",
            "apply c.0(())",
            "a tail apply returns tobj poly, but this function returns int",
        ),
        (
            "int",
            "",
            "clause Ask.ask(())",
            "a tail clause of `Ask.ask` returns tobj, but this function returns int",
        ),
    ] {
        assert_eq!(
            check(&tail(ret, params, call)),
            Err(format!("{message} in `f`")),
            "{call}"
        );
    }
}

// R8: データの配置

/// どちらの段でも同じ誤りになることを確かめ、文言から末尾の `` in `f` `` を除いて返す。
fn layout_error(text: &str) -> String {
    let error = rejected_at_both_levels(text);
    error
        .strip_suffix(" in `f`")
        .unwrap_or_else(|| panic!("{error}"))
        .to_string()
}

/// 終端が `switch` だけの関数 `f`。行き先 b1, b2, .. は、それぞれの番号を返す。`head` は先頭の配置の行である。
fn switching(head: &str, params: &str, switch: &str) -> String {
    let targets = switch.matches("-> b").count();
    let blocks: String = (1..=targets)
        .map(|block| format!("b{block}:\n  return {block}\n"))
        .collect();
    format!("{head}entry f\nfn f({params}) -> int {{\n  {switch}\n{blocks}}}\n")
}

#[test]
fn every_layout_reference_is_in_the_table() {
    let con =
        "entry f\nfn f(x.0: tobj) -> obj {\n  let d.1: obj = con #3 #0(x.0)\n  return d.1\n}\n";
    assert_eq!(layout_error(con), "a con refers to the unknown layout #3");
    let switch = switching("", "d.0: tobj", "switch d.0 #3 { #0 -> b1, _ -> b2 }");
    assert_eq!(
        layout_error(&switch),
        "a switch refers to the unknown layout #3"
    );
    let literals = switching("", "n.0: int", "switch n.0 #3 { 1 -> b1, _ -> b2 }");
    assert_eq!(
        layout_error(&literals),
        "a switch refers to the unknown layout #3"
    );
    let unpack = "entry f\nfn f(p.0: obj) -> int {\n  unpack p.0 #3 #0(x.1: tobj)\n  return 0\n}\n";
    assert_eq!(
        layout_error(unpack),
        "an unpack refers to the unknown layout #3"
    );
    let release = "\
layout Box { Box(tobj) }
entry f
fn f(p.0: obj) -> obj {
  unpack p.0 Box #0(x.1: obj)
  release p.0 #3 #0(x.1)
  return x.1
}
";
    assert_eq!(
        check(release),
        Err("a release refers to the unknown layout #3 in `f`".to_string())
    );
}

#[test]
fn only_a_switch_with_tag_cases_has_a_layout() {
    let tags = switching("", "c.0: enum", "switch c.0 { #0 -> b1, #1 -> b2 }");
    assert_eq!(layout_error(&tags), "a switch with tag cases has no layout");
    let message = "a switch without tag cases has the layout `core.Prelude.Bool`";
    let literals = switching(
        BOOL,
        "n.0: int",
        "switch n.0 core.Prelude.Bool { 1 -> b1, _ -> b2 }",
    );
    assert_eq!(layout_error(&literals), message);
    // `default` だけの `switch` は値を比べないので、配置を持たない
    let default = switching(
        BOOL,
        "c.0: enum",
        "switch c.0 core.Prelude.Bool { _ -> b1 }",
    );
    assert_eq!(layout_error(&default), message);
    let default = switching("", "c.0: enum", "switch c.0 { _ -> b1 }");
    assert_eq!(check_scopes(&default), Ok(()));
    assert_eq!(check(&default), Ok(()));
}

#[test]
fn tags_are_in_the_range_of_their_layout() {
    let con = format!(
        "{BOOL}entry f\nfn f(x.0: tobj) -> obj {{\n  let d.1: obj = con core.Prelude.Bool #2(x.0)\n  return d.1\n}}\n"
    );
    assert_eq!(
        layout_error(&con),
        "a con names #2, but `core.Prelude.Bool` has 2 constructors"
    );
    let case = switching(
        BOOL,
        "c.0: enum",
        "switch c.0 core.Prelude.Bool { #0 -> b1, #2 -> b2, _ -> b3 }",
    );
    assert_eq!(
        layout_error(&case),
        "a case names #2, but `core.Prelude.Bool` has 2 constructors"
    );
    let unpack = format!(
        "{BOX}entry f\nfn f(p.0: obj) -> int {{\n  unpack p.0 Box #1(x.1: tobj)\n  return 0\n}}\n"
    );
    assert_eq!(
        layout_error(&unpack),
        "an unpack names #1, but `Box` has 1 constructors"
    );
}

/// フィールドの Repr が `tobj` と `int` の配置。
const PAIR_INT: &str = "layout Pair { Pair(tobj, int) }\n";

#[test]
fn every_instruction_has_the_fields_of_its_constructor() {
    let con = format!(
        "{OPTION}entry f\nfn f(x.0: tobj) -> tobj {{\n  let d.1: tobj = con Option #1(x.0, x.0)\n  return d.1\n}}\n"
    );
    assert_eq!(
        layout_error(&con),
        "a con of `Option` #1 has 2 fields, but the constructor has 1"
    );
    let case = switching(
        OPTION,
        "d.0: tobj",
        "switch d.0 Option { #0 -> b1, #1 -> b2 }",
    );
    assert_eq!(
        layout_error(&case),
        "a case of `Option` #1 has 0 fields, but the constructor has 1"
    );
    let unpack = format!(
        "{PAIR_INT}entry f\nfn f(p.0: obj) -> int {{\n  unpack p.0 Pair #0(a.1: tobj)\n  return 0\n}}\n"
    );
    assert_eq!(
        layout_error(&unpack),
        "an unpack of `p.0` as `Pair` #0 has 1 fields, but the constructor has 2"
    );
    let release = "\
layout Option { None, Some(tobj) }
entry f
fn f(d.0: tobj) -> obj {
  switch d.0 Option { #0 -> b1, #1(x.1: obj) -> b2 }
b1:
  decref d.0
  let e.2: obj = const \"e\"
  return e.2
b2:
  release d.0 Option #1(x.1, _)
  return x.1
}
";
    assert_eq!(
        check(release),
        Err(
            "a release of `d.0` as `Option` #1 has 2 fields, but the constructor has 1 in `f`"
                .to_string()
        )
    );
}

#[test]
fn a_tag_switch_is_on_a_variable_with_the_repr_of_its_layout() {
    let repr = switching(
        BOOL,
        "c.0: int",
        "switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }",
    );
    assert_eq!(
        layout_error(&repr),
        "`c.0` (int) is switched on as `core.Prelude.Bool`, which is enum"
    );
    let constant = switching(OPTION, "", "switch #1 Option { #0 -> b1, _ -> b2 }");
    assert_eq!(
        layout_error(&constant),
        "a switch on `Option` has the constant #1 as its scrutinee"
    );
}

/// LIRのタグの`switch`は、`default`がなくても配置を覆わなくてよい。合うcaseのない値は内部の誤りで止まる。Core IRは
/// 覆うことを求める(`eml_core_ir`のtests/verify.rs)。
#[test]
fn a_tag_switch_without_a_default_need_not_cover_its_layout() {
    let text = switching(
        OPTION,
        "d.0: tobj",
        "switch d.0 Option { #1(x.1: obj) -> b1 }",
    );
    assert_eq!(check_lowered(&text), Ok(()));
    assert_eq!(check_scopes(&text), Ok(()));
}

#[test]
fn a_literal_switch_is_on_the_repr_of_its_literals() {
    let cases = [
        (
            "s.0: obj",
            "switch s.0 { 1 -> b1, _ -> b2 }",
            "`s.0` (obj) is switched on Int literals",
        ),
        (
            "n.0: int",
            "switch n.0 { \"a\" -> b1, _ -> b2 }",
            "`n.0` (int) is switched on String literals",
        ),
        (
            "",
            "switch () { 1 -> b1, _ -> b2 }",
            "() is switched on Int literals",
        ),
        // `float` には case のリテラルがないので、どのリテラルの `switch` にもならない
        (
            "x.0: float",
            "switch x.0 { 1 -> b1, _ -> b2 }",
            "`x.0` (float) is switched on Int literals",
        ),
        (
            "",
            "switch 1.5 { 1 -> b1, _ -> b2 }",
            "1.5 is switched on Int literals",
        ),
    ];
    for (params, switch, message) in cases {
        assert_eq!(layout_error(&switching("", params, switch)), message);
    }
}

#[test]
fn an_unpack_names_a_layout_with_one_constructor_with_fields() {
    let enumeration = "layout U { U }\nentry f\nfn f(p.0: obj) -> int {\n  unpack p.0 U #0(x.1: tobj)\n  return 0\n}\n";
    assert_eq!(
        layout_error(enumeration),
        "`p.0` (obj) is unpacked as `U`, which is enum"
    );
    let shape = "\
layout Shape { Dot(int), Box(int, int) }
entry f
fn f(s.0: obj) -> int {
  unpack s.0 Shape #0(n.1: int)
  return n.1
}
";
    assert_eq!(
        layout_error(shape),
        "an unpack of `s.0` names `Shape`, which has 2 constructors"
    );
}

#[test]
fn a_con_binds_the_repr_of_its_layout() {
    let text = format!(
        "{OPTION}entry f\nfn f(x.0: tobj) -> obj {{\n  let d.1: obj = con Option #1(x.0)\n  return d.1\n}}\n"
    );
    assert_eq!(
        layout_error(&text),
        "`d.1` (obj) is bound to a con of `Option`, which is tobj"
    );
}

#[test]
fn a_field_that_is_not_tobj_has_its_declared_repr() {
    let message = "field 1 of `Pair` #0 is `n.2` (obj), but the layout has int";
    let unpack = format!(
        "{PAIR_INT}entry f\nfn f(p.0: obj) -> int {{\n  unpack p.0 Pair #0(a.1: tobj, n.2: obj)\n  return 0\n}}\n"
    );
    assert_eq!(layout_error(&unpack), message);
    let case = switching(
        PAIR_INT,
        "p.0: obj",
        "switch p.0 Pair { #0(a.1: tobj, n.2: obj) -> b1 }",
    );
    assert_eq!(layout_error(&case), message);
    let con = format!(
        "{PAIR_INT}entry f\nfn f(x.0: tobj) -> obj {{\n  let p.1: obj = con Pair #0(x.0, ())\n  return p.1\n}}\n"
    );
    assert_eq!(
        layout_error(&con),
        "argument 1 of a con of `Pair` #0 is (), but the layout has int"
    );
}

#[test]
fn a_tobj_field_takes_an_obj_variable() {
    // `obj` の値は変換なしで `tobj` のフィールドに置け、`tobj` のフィールドは `obj` の変数に束縛できる
    let text = "\
layout Pair { Pair(tobj, int) }
entry f
fn f(s.0: obj) -> obj {
  let p.1: obj = con Pair #0(s.0, 1)
  unpack p.1 Pair #0(t.2: obj, n.3: int)
  return p.1
}
";
    assert_eq!(check_scopes(text), Ok(()));
    assert_eq!(check(text), Ok(()));
}

#[test]
fn a_tobj_field_takes_only_values_compatible_with_tobj() {
    // `tobj` のフィールドは互換の位置なので、`int` の変数と `Int` の定数は `box` してから置く
    let case = switching(
        OPTION,
        "d.0: tobj",
        "switch d.0 Option { #0 -> b1, #1(x.1: int) -> b2 }",
    );
    assert_eq!(
        layout_error(&case),
        "field 0 of `Option` #1 is `x.1` (int), but the layout has tobj"
    );
    let unpack = format!(
        "{BOX}entry f\nfn f(p.0: obj) -> int {{\n  unpack p.0 Box #0(n.1: int)\n  return n.1\n}}\n"
    );
    assert_eq!(
        layout_error(&unpack),
        "field 0 of `Box` #0 is `n.1` (int), but the layout has tobj"
    );
    let con = |arg: &str| {
        format!(
            "{OPTION}entry f\nfn f() -> tobj {{\n  let o.0: tobj = con Option #1({arg})\n  return o.0\n}}\n"
        )
    };
    assert_eq!(
        layout_error(&con("5")),
        "argument 0 of a con of `Option` #1 is 5, but the layout has tobj"
    );
    // `()` は互換の位置の `tobj` に収まる
    assert_eq!(check_scopes(&con("()")), Ok(()));
    assert_eq!(check(&con("()")), Ok(()));
}

// 借りたフィールド

#[test]
fn a_borrowed_field_cannot_be_consumed() {
    let borrowed = "`x.2` is used but is only borrowed from `d.0` in `f`";
    for body in [
        "  return x.2\n",
        "  let t.4: obj = call g(x.2)\n  return t.4\n",
        "  let t.4: obj = con Box #0(x.2)\n  return t.4\n",
        "  let t.4: obj = extern core.Prelude.++(x.2, x.2)\n  return t.4\n",
        "  let t.4: obj = apply c.1(x.2)\n  return t.4\n",
        "  let t.4: obj = apply x.2(())\n  return t.4\n",
    ] {
        assert_eq!(
            check(&borrowing_arm(body)),
            Err(borrowed.to_string()),
            "{body}"
        );
    }
    assert_eq!(
        check(&borrowing_arm("  decref x.2\n  return x.2\n")),
        Err("`x.2` is released but is only borrowed from `d.0` in `f`".to_string())
    );
}

#[test]
fn a_borrowed_field_cannot_be_passed_to_a_block() {
    let text = "\
layout Option { None, Some(tobj) }
entry f
fn f(d.0: tobj) -> obj {
  switch d.0 Option { #0 -> b1, #1(x.1: obj) -> b2 }
b1:
  decref d.0
  let e.2: obj = const \"e\"
  jump b3(e.2)
b2:
  jump b3(x.1)
b3(r.3: obj):
  return r.3
}
";
    assert_eq!(
        check(text),
        Err("`x.1` is used but is only borrowed from `d.0` in `f`".to_string())
    );
}

#[test]
fn a_field_cannot_be_read_after_its_owner_is_given_up() {
    let given_up = |field: &str, what: &str| {
        Err(format!(
            "`{field}` is {what} after its owner `p.0` was given up in `f`"
        ))
    };
    // `release` が残さなかったフィールド
    assert_eq!(
        check(&unpacking(
            "  release p.0 (,) #0(a.1, _)\n  dup b.2\n  decref b.2\n  return a.1\n"
        )),
        given_up("b.2", "duplicated")
    );
    assert_eq!(
        check(&unpacking(
            "  release p.0 (,) #0(a.1, _)\n  switch b.2 Option { #0 -> b1, #1(z.3: obj) -> b2 }\nb1:\n  return a.1\nb2:\n  return a.1\n"
        )),
        given_up("b.2", "switched on")
    );
    // `decref` と消費で手放した持ち主
    assert_eq!(
        check(&unpacking("  decref p.0\n  dup a.1\n  return a.1\n")),
        given_up("a.1", "duplicated")
    );
    assert_eq!(
        check(&unpacking(
            "  let t.3: obj = con Box #0(p.0)\n  dup a.1\n  decref t.3\n  return a.1\n"
        )),
        given_up("a.1", "duplicated")
    );
    assert_eq!(
        check(&unpacking(
            "  decref p.0\n  unpack a.1 Box #0(z.3: obj)\n  return z.3\n"
        )),
        given_up("a.1", "unpacked")
    );
}

/// 持ち主`p.1`から借りた`s.2`が合流をまたぎ、合流の後で読まれる。`b1`と`b2`は合流へ入る前に`left`と`right`を置く。
fn borrowed_across_a_join(left: &str, right: &str) -> String {
    format!(
        "\
layout Box {{ Box(obj) }}
entry f
fn f(t.0: int, p.1: obj) -> obj {{
  unpack p.1 Box #0(s.2: obj)
  switch t.0 {{ 0 -> b1, _ -> b2 }}
b1:
{left}  jump b3(1)
b2:
{right}  jump b3(2)
b3(n.3: int):
  let l.4: int = extern std.String.byte_length(s.2)
  dup s.2
  decref p.1
  return s.2
}}
"
    )
}

/// 借りた変数は、合流点のエントリの所有に持ち主が入っていれば、合流の後でも読める。どの辺も持ち主を所有して入る
/// ので、合流点の所有は辺の所有と同じである(docs/spec/lir.mdの「verifier」)。1つの辺だけが持ち主を解いて
/// フィールドを受け取ると、辺の所有が違うので拒む。どの辺も持ち主を手放せば、合流の後で読むことを拒む。
#[test]
fn a_borrowed_field_used_after_a_join_needs_its_owner_on_every_edge() {
    assert_eq!(check(&borrowed_across_a_join("", "")), Ok(()));
    assert_eq!(
        check(&borrowed_across_a_join("  release p.1 Box #0(s.2)\n", "")),
        Err("a jump to b3 owns [p.1] but an earlier jump to it owns [s.2] in `f`".to_string())
    );
    assert_eq!(
        check(&borrowed_across_a_join("  decref p.1\n", "  decref p.1\n")),
        Err(
            "`s.2` is lent to `std.String.byte_length` after its owner `p.1` was given up in `f`"
                .to_string()
        )
    );
}

/// `p.0`を解いて`a.1`を所有にした後の本体。`x.3`は`a.1`の、`y.4`は`b.2`のフィールドで、どれも`p.0`を所有している間に
/// 束縛した。
fn released_above(body: &str) -> String {
    format!(
        "\
layout Pair {{ Pair(obj, obj) }}
layout Box {{ Box(obj) }}
entry f
fn f(p.0: obj) -> obj {{
  unpack p.0 Pair #0(a.1: obj, b.2: obj)
  unpack a.1 Box #0(x.3: obj)
  unpack b.2 Box #0(y.4: obj)
  release p.0 Pair #0(a.1, _)
{body}}}
"
    )
}

/// 借りた変数を生かすのは、分解の道の上の、所有の数を持つ先祖のどれかである。束縛の時点の持ち主には限らない
/// (docs/spec/lir.mdの「verifier」)。
#[test]
fn a_field_stays_readable_while_any_value_above_it_is_owned() {
    assert_eq!(
        check(&released_above(
            "  let l.5: int = extern std.String.byte_length(x.3)\n  release a.1 Box #0(x.3)\n  return x.3\n"
        )),
        Ok(())
    );
    // 所有の数を持つ`a.1`は、道の上にない`y.4`を生かさない
    assert_eq!(
        check(&released_above(
            "  let l.5: int = extern std.String.byte_length(y.4)\n  return a.1\n"
        )),
        Err(
            "`y.4` is lent to `std.String.byte_length` after its owner `p.0` was given up in `f`"
                .to_string()
        )
    );
    // 先祖が所有の数を持っても、消費には自分の所有の数が要る
    assert_eq!(
        check(&released_above("  decref a.1\n  return x.3\n")),
        Err("`x.3` is used after it was moved in `f`".to_string())
    );
    assert_eq!(
        check(&released_above("  return x.3\n")),
        Err("`x.3` is used but is only borrowed from `a.1` in `f`".to_string())
    );
    // 先祖をすべて手放せば読めない。途中で読んでいても変わらない
    assert_eq!(
        check(&released_above(
            "  let l.5: int = extern std.String.byte_length(x.3)\n  decref a.1\n  dup x.3\n  return x.3\n"
        )),
        Err("`x.3` is duplicated after its owner `a.1` was given up in `f`".to_string())
    );
}

/// `a.1`を1つの腕だけが消費する。ほかの腕では、`x.3`は`a.1`から借りたまま読める。1つの腕で答えたことは、ほかの腕の
/// 答えを変えない。
#[test]
fn an_arm_that_gives_up_the_value_above_a_field_does_not_change_the_other_arms() {
    let arms = |read: &str| {
        released_above(&format!(
            "  let l.5: int = extern std.String.byte_length(x.3)\n  switch l.5 {{ 0 -> b1, _ -> b2 }}\nb1:\n  decref a.1\n{read}  let e.6: obj = const \"e\"\n  return e.6\nb2:\n  dup x.3\n  decref a.1\n  return x.3\n"
        ))
    };
    assert_eq!(check(&arms("")), Ok(()));
    assert_eq!(
        check(&arms(
            "  let m.7: int = extern std.String.byte_length(x.3)\n"
        )),
        Err(
            "`x.3` is lent to `std.String.byte_length` after its owner `a.1` was given up in `f`"
                .to_string()
        )
    );
}

/// 1つの腕は`a.1`を所有したまま`x.3`を読み、もう1つの腕は`a.1`を手放した後で`x.3`を読む。先にたどった腕で分かった
/// 持ち主は、後の腕の答えを変えない。どちらの順でも、手放した腕だけを断る。
#[test]
fn the_owner_found_in_one_arm_is_checked_again_in_the_other() {
    let arm = |label: u32, first: &str, second: &str| {
        let first = first.replace("m.V", &format!("m.{}", 6 + 2 * label));
        let second = second.replace("m.V", &format!("m.{}", 6 + 2 * label));
        let e = 7 + 2 * label;
        format!("b{label}:\n{first}{second}  let e.{e}: obj = const \"e\"\n  return e.{e}\n")
    };
    let read = "  let m.V: int = extern std.String.byte_length(x.3)\n";
    let drop = "  decref a.1\n";
    let arms = |one: String, two: String| {
        released_above(&format!(
            "  let l.5: int = extern std.String.byte_length(a.1)\n  switch l.5 {{ 0 -> b1, _ -> b2 }}\n{one}{two}"
        ))
    };
    let refused = Err(
        "`x.3` is lent to `std.String.byte_length` after its owner `a.1` was given up in `f`"
            .to_string(),
    );
    assert_eq!(check(&arms(arm(1, read, drop), arm(2, read, drop))), Ok(()));
    assert_eq!(
        check(&arms(arm(1, read, drop), arm(2, drop, read))),
        refused
    );
    assert_eq!(
        check(&arms(arm(1, drop, read), arm(2, read, drop))),
        Err(
            "`x.3` is lent to `std.String.byte_length` after its owner `p.0` was given up in `f`"
                .to_string()
        )
    );
}

/// 上の値の箱をtokenにして使い回すと、その中身が書き換わりうるので、名前を書いて残さなかったフィールドは読めない
/// (docs/spec/lir.mdの「verifier」)。
#[test]
fn a_field_is_not_readable_after_the_box_above_it_is_reused() {
    let reused = |before: &str| {
        released_above(&format!(
            "{before}  let r.5: token = release a.1 Box #0(_)\n  let e.6: obj = const \"e\"\n  let d.7: obj = con Box #0(e.6) reuse r.5\n  let l.8: int = extern std.String.byte_length(x.3)\n  return d.7\n"
        ))
    };
    assert_eq!(
        check(&reused("")),
        Err(
            "`x.3` is lent to `std.String.byte_length` after its owner `p.0` was given up in `f`"
                .to_string()
        )
    );
}

/// 上の値を1回余分に`dup`すれば、分解した値を消費する命令の後も、その値を通して読める。余分の参照がなければ、値を
/// 消費する呼び出しに、その下のフィールドを貸すこともできない。
#[test]
fn a_field_is_read_through_a_reference_that_outlives_the_split_value() {
    let text = |body: &str| {
        format!(
            "\
layout Pair {{ Pair(obj, obj) }}
layout Box {{ Box(tobj) }}
entry g
{LENDS_FIRST}fn f(p.0: obj) -> int {{
  unpack p.0 Pair #0(a.1: obj, b.2: obj)
  unpack a.1 Box #0(x.3: tobj)
{body}}}
"
        )
    };
    let lent = "`x.3` is lent to `g` after its owner `p.0` was given up in `f`";
    assert_eq!(
        check(&text("  let n.4: int = call g(x.3, p.0)\n  return n.4\n")),
        Err(lent.to_string())
    );
    assert_eq!(
        check(&text(
            "  dup a.1\n  let n.4: int = call g(x.3, p.0)\n  decref a.1\n  return n.4\n"
        )),
        Ok(())
    );
    assert_eq!(
        check(&text(
            "  dup a.1\n  decref p.0\n  let n.4: int = call g(x.3, a.1)\n  return n.4\n"
        )),
        Err(lent.to_string())
    );
}

/// 呼んだ側が支える値も、所有の数を持つ間に分解すれば、フィールドはその所有から借りる。所有を手放した後は読めない。
#[test]
fn a_field_of_a_dupped_borrowed_parameter_ends_with_the_reference() {
    let text = |body: &str| {
        format!(
            "{BOX}entry f\nfn f(borrowed b.0: obj) -> tobj {{\n  dup b.0\n  unpack b.0 Box #0(x.1: tobj)\n{body}}}\n"
        )
    };
    assert_eq!(
        check(&text("  dup x.1\n  decref b.0\n  return x.1\n")),
        Ok(())
    );
    assert_eq!(
        check(&text("  decref b.0\n  dup x.1\n  return x.1\n")),
        Err("`x.1` is duplicated after its owner `b.0` was given up in `f`".to_string())
    );
}

#[test]
fn a_field_consumed_after_its_owner_is_given_up_was_moved() {
    // 持ち主も手放した後に借りた変数を消費するか手放すと、移動の後の使用として報告する
    // (docs/spec/lir.md の「verifier」)
    assert_eq!(
        check(&unpacking("  decref p.0\n  return a.1\n")),
        Err("`a.1` is used after it was moved in `f`".to_string())
    );
    assert_eq!(
        check(&unpacking(
            "  release p.0 (,) #0(a.1, _)\n  decref b.2\n  return a.1\n"
        )),
        Err("`b.2` is released after it was moved in `f`".to_string())
    );
}

#[test]
fn a_release_keeps_only_the_fields_of_its_value() {
    let not_field = |field: &str, slot: usize, value: &str, layout: &str, tag: u32| {
        Err(format!(
            "`{field}` is not field {slot} of `{value}` as `{layout}` #{tag} in `f`"
        ))
    };
    // 孫は `xs` のフィールドではない
    let grandchild = "\
layout Box { Box(tobj) }
entry f
fn f(xs.0: obj) -> obj {
  unpack xs.0 Box #0(y.1: obj)
  unpack y.1 Box #0(z.2: obj)
  release xs.0 Box #0(z.2)
  return z.2
}
";
    assert_eq!(check(grandchild), not_field("z.2", 0, "xs.0", "Box", 0));
    // 2回目の `unpack` の位置 0 のフィールドを、位置 1 に書く
    assert_eq!(
        check(&unpacking(
            "  unpack p.0 (,) #0(c.3: obj, d.4: tobj)\n  release p.0 (,) #0(a.1, c.3)\n  return a.1\n"
        )),
        not_field("c.3", 1, "p.0", "(,)", 0)
    );
    // 範囲の外のタグと違う数は、出どころを見る前に配置で拒む
    assert_eq!(
        check(&unpacking("  release p.0 (,) #1(a.1, _)\n  return a.1\n")),
        Err("a release names #1, but `(,)` has 1 constructors in `f`".to_string())
    );
    assert_eq!(
        check(&unpacking("  release p.0 (,) #0(a.1)\n  return a.1\n")),
        Err(
            "a release of `p.0` as `(,)` #0 has 1 fields, but the constructor has 2 in `f`"
                .to_string()
        )
    );
    let other = "\
layout Box { Box(tobj) }
entry f
fn f(p.0: obj, q.1: obj) -> obj {
  unpack p.0 Box #0(a.2: obj)
  unpack q.1 Box #0(b.3: obj)
  release p.0 Box #0(b.3)
  decref q.1
  return b.3
}
";
    assert_eq!(check(other), not_field("b.3", 0, "p.0", "Box", 0));
    // 同じタグと位置でも、ほかの配置で分解したフィールドではない
    let layout = "\
layout Box { Box(tobj) }
layout Cell { Cell(tobj) }
entry f
fn f(p.0: obj) -> obj {
  unpack p.0 Box #0(a.1: obj)
  release p.0 Cell #0(a.1)
  return a.1
}
";
    assert_eq!(check(layout), not_field("a.1", 0, "p.0", "Cell", 0));
    // 同じ配置と位置でも、ほかのタグで分解したフィールドではない
    let tag = "\
layout Either { Left(tobj), Right(tobj) }
entry f
fn f(d.0: obj) -> obj {
  switch d.0 Either { #0(x.1: obj) -> b1, #1(y.2: obj) -> b2 }
b1:
  release d.0 Either #1(x.1)
  return x.1
b2:
  release d.0 Either #1(y.2)
  return y.2
}
";
    assert_eq!(check(tag), not_field("x.1", 0, "d.0", "Either", 1));
}

#[test]
fn a_release_cannot_keep_a_field_of_a_branch_that_does_not_dominate_it() {
    let text = "\
layout Option { None, Some(tobj) }
entry f
fn f(d.0: tobj) -> obj {
  switch d.0 Option { #0 -> b1, #1(x.1: obj) -> b2 }
b1:
  jump b3()
b2:
  jump b3()
b3:
  release d.0 Option #1(x.1)
  return x.1
}
";
    assert_eq!(
        check(text),
        Err("`x.1` is used outside its scope in `f`".to_string())
    );
}

#[test]
fn a_value_is_released_once() {
    assert_eq!(
        check(&unpacking(
            "  release p.0 (,) #0(a.1, _)\n  release p.0 (,) #0(a.1, _)\n  return a.1\n"
        )),
        Err("`p.0` is released after it was moved in `f`".to_string())
    );
}

#[test]
fn a_borrowed_value_cannot_be_released() {
    let text = "\
layout Box { Box(tobj) }
entry f
fn f(d.0: obj) -> obj {
  unpack d.0 Box #0(y.1: obj)
  unpack y.1 Box #0(z.2: obj)
  release y.1 Box #0(z.2)
  decref d.0
  return z.2
}
";
    assert_eq!(
        check(text),
        Err("`y.1` is released but is only borrowed from `d.0` in `f`".to_string())
    );
}

#[test]
fn a_nested_release_is_accepted() {
    let text = "\
layout (,) { (,)(tobj, tobj) }
layout Box { Box(tobj) }
entry f
fn f(xs.0: obj) -> obj {
  unpack xs.0 (,) #0(y.1: obj, w.2: obj)
  release xs.0 (,) #0(y.1, _)
  unpack y.1 Box #0(z.3: obj)
  release y.1 Box #0(z.3)
  return z.3
}
";
    assert_eq!(check(text), Ok(()));
}

#[test]
fn a_field_duplicated_before_its_owner_is_given_up_stays_owned() {
    assert_eq!(
        check(&unpacking("  dup a.1\n  decref p.0\n  return a.1\n")),
        Ok(())
    );
}

#[test]
fn a_borrowed_field_can_be_switched_on_while_its_owner_is_owned() {
    let text = "\
layout Box { Box(tobj) }
layout Option { None, Some(tobj) }
entry f
fn f(d.0: obj) -> obj {
  unpack d.0 Box #0(y.1: tobj)
  switch y.1 Option { #0 -> b1, #1(z.2: obj) -> b2 }
b1:
  decref d.0
  let e.3: obj = const \"e\"
  return e.3
b2:
  dup z.2
  decref d.0
  return z.2
}
";
    assert_eq!(check(text), Ok(()));
}

/// `p` を分解し、`body` が `p` から借りたフィールド `a` と `b` を使う。`g` は呼び出す関数である。
fn unpacking_around_a_call(body: &str) -> String {
    format!(
        "layout Pair {{ Pair(obj, obj) }}\nentry g\n{IDENTITY}fn f(p.0: obj) -> obj {{\n  unpack p.0 Pair #0(a.1: obj, b.2: obj)\n{body}}}\n"
    )
}

#[test]
fn a_borrowed_field_stays_valid_across_a_call_while_its_owner_is_owned() {
    // Perceus は、持ち主が呼び出しの後でも要るなら、フィールドを借りたまま呼び出しをまたがせる
    // (docs/spec/lir.md の「所有を取る時点」)
    assert_eq!(
        check(&unpacking_around_a_call(
            "  dup a.1\n  let r.3: obj = call g(a.1)\n  decref r.3\n  dup b.2\n  let q.4: obj = con Pair #0(p.0, b.2)\n  return q.4\n"
        )),
        Ok(())
    );
}

#[test]
fn a_field_cannot_be_read_after_a_call_consumed_its_owner() {
    assert_eq!(
        check(&unpacking_around_a_call(
            "  let r.3: obj = call g(p.0)\n  dup b.2\n  let q.4: obj = con Pair #0(r.3, b.2)\n  return q.4\n"
        )),
        Err("`b.2` is duplicated after its owner `p.0` was given up in `f`".to_string())
    );
}

#[test]
fn a_value_owned_twice_is_still_owned_after_a_release() {
    // `release` が手放すのは参照1つなので、`p` は所有されたままで、残さなかった `b` も有効である
    assert_eq!(
        check(&unpacking(
            "  dup p.0\n  release p.0 (,) #0(a.1, _)\n  dup b.2\n  decref p.0\n  decref b.2\n  return a.1\n"
        )),
        Ok(())
    );
}

// 所有の数え方

#[test]
fn a_use_after_a_move_is_rejected() {
    let text = "\
entry twice
fn twice(s.0: obj) -> obj {
  let t.1: obj = extern core.Prelude.++(s.0, s.0)
  return t.1
}
";
    assert_eq!(
        check(text),
        Err("`s.0` is used after it was moved in `twice`".to_string())
    );
}

#[test]
fn a_missing_decref_is_rejected() {
    let text = "entry ignore\nfn ignore(s.0: obj) -> int {\n  return 1\n}\n";
    assert_eq!(
        check(text),
        Err("`s.0` is still owned at the end of the function in `ignore`".to_string())
    );
}

#[test]
fn a_double_decref_is_rejected() {
    let text =
        "entry ignore\nfn ignore(s.0: obj) -> int {\n  decref s.0\n  decref s.0\n  return 1\n}\n";
    assert_eq!(
        check(text),
        Err("`s.0` is released after it was moved in `ignore`".to_string())
    );
}

#[test]
fn a_dup_of_a_variable_that_is_not_rc_is_rejected() {
    let text = "entry f\nfn f(n.0: int) -> int {\n  dup n.0\n  return n.0\n}\n";
    assert_eq!(
        check(text),
        Err("`n.0` is duplicated but is not reference counted in `f`".to_string())
    );
}

#[test]
fn drop_takes_the_ownership_of_its_value() {
    let once = "entry f\nfn f(s.0: obj) -> unit {\n  let t.1: unit = drop s.0\n  return t.1\n}\n";
    assert_eq!(check(once), Ok(()));
    let twice = "\
entry g
fn g(s.0: obj) -> unit {
  let t.1: unit = drop s.0
  let u.2: unit = drop s.0
  return u.2
}
";
    assert_eq!(
        check(twice),
        Err("`s.0` is used after it was moved in `g`".to_string())
    );
}

#[test]
fn scopes_accept_a_value_used_twice_without_dup() {
    // Perceus より前の IR には `dup` がないので、所有は数えない
    let text = "\
entry twice
fn twice(s.0: obj) -> obj {
  let t.1: obj = extern core.Prelude.++(s.0, s.0)
  return t.1
}
";
    assert_eq!(check_scopes(text), Ok(()));
}

#[test]
fn scopes_reject_a_dup() {
    let text = "\
entry twice
fn twice(s.0: obj) -> obj {
  dup s.0
  let t.1: obj = extern core.Prelude.++(s.0, s.0)
  return t.1
}
";
    assert_eq!(
        check_scopes(text),
        Err("`s.0` is duplicated before Perceus in `twice`".to_string())
    );
}

#[test]
fn scopes_reject_a_decref() {
    let text = "entry ignore\nfn ignore(s.0: obj) -> int {\n  decref s.0\n  return 1\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("`s.0` is released before Perceus in `ignore`".to_string())
    );
}

/// 組を分解し、`release` で先頭のフィールドだけを残す。
const RELEASE: &str = "\
layout (,) { (,)(tobj, tobj) }
entry f
fn f(p.0: obj) -> obj {
  unpack p.0 (,) #0(a.1: obj, b.2: obj)
  release p.0 (,) #0(a.1, _)
  return a.1
}
";

#[test]
fn scopes_reject_a_release() {
    assert_eq!(
        check_scopes(RELEASE),
        Err("`p.0` is released with its fields before Perceus in `f`".to_string())
    );
}

#[test]
fn an_effect_declared_twice_is_rejected() {
    // テキストの形では読めないので、読んだIRの表に同じ名前のエフェクトを足す
    let mut program = read(
        "effect core.Prelude.Panic { never panicked(obj) -> never }\nentry f\nfn f() -> unit {\n  return ()\n}\n",
    );
    let mut second = program.effects[0].clone();
    second.operations[0].params.push(eml_lir::Repr::Obj);
    program.effects.push(second);
    assert_eq!(
        verify(&program).map_err(|error| error.to_string()),
        Err(
            "the effect `core.Prelude.Panic` is declared twice in `core.Prelude.Panic`".to_string()
        )
    );
}

#[test]
fn a_release_that_keeps_no_field_is_rejected() {
    // テキストの形では書けないので、読んだ IR の項目を消す
    let mut program = read(RELEASE);
    let StmtKind::Release { fields, .. } = &mut program.functions[0].blocks[0].stmts[1].kind else {
        panic!("the second statement is the release");
    };
    fields[0] = None;
    assert_eq!(
        verify(&program).map_err(|error| error.to_string()),
        Err("a release of `p.0` keeps no field in `f`".to_string())
    );
}

#[test]
fn a_release_that_keeps_a_field_that_is_not_rc_is_rejected() {
    let text = "\
layout P { P(int, tobj) }
entry f
fn f(p.0: obj) -> int {
  unpack p.0 P #0(n.1: int, s.2: obj)
  release p.0 P #0(n.1, _)
  return n.1
}
";
    assert_eq!(
        check(text),
        Err("`n.1` is kept but is not reference counted in `f`".to_string())
    );
}

#[test]
fn a_constructor_value_without_fields_is_rejected() {
    let text = "layout Option { None, Some(tobj) }\nentry f\nfn f() -> tobj {\n  let d.0: tobj = con Option #1()\n  return d.0\n}\n";
    let message =
        "a constructor value without fields is written as a tag `#N`, not `con` in `f`".to_string();
    assert_eq!(check_scopes(text), Err(message.clone()));
    assert_eq!(check(text), Err(message));
}

#[test]
fn scopes_reject_a_variable_used_outside_its_scope() {
    let text = "entry f\nfn f() -> obj {\n  return s.0\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("`s.0` is used outside its scope in `f`".to_string())
    );
}

// switch

#[test]
fn a_switch_that_binds_fields_is_accepted() {
    let text = "\
layout Option { None, Some(tobj) }
entry f
fn f(d.0: tobj) -> obj {
  switch d.0 Option { #0 -> b1, #1(x.1: obj) -> b2 }
b1:
  decref d.0
  let e.2: obj = const \"e\"
  return e.2
b2:
  release d.0 Option #1(x.1)
  return x.1
}
";
    assert_eq!(check(text), Ok(()));
}

#[test]
fn a_switch_on_a_variable_that_is_not_rc_cannot_bind_fields() {
    let text = "\
layout Option { None, Some(tobj) }
entry f
fn f(d.0: enum) -> obj {
  switch d.0 Option { #0 -> b1, #1(x.1: obj) -> b2 }
b1:
  let e.2: obj = const \"e\"
  return e.2
b2:
  return x.1
}
";
    assert_eq!(
        check_scopes(text),
        Err(
            "`d.0` (enum) is not reference counted, but a switch binds its fields in `f`"
                .to_string()
        )
    );
}

#[test]
fn a_switch_on_a_constant_cannot_bind_fields() {
    // 定数の値はフィールドを持たないので、実行するとフィールドの数が合わずに止まる
    let text = "\
layout Option { None, Some(tobj) }
entry f
fn f() -> int {
  switch #1 Option { #1(x.0: obj) -> b1 }
b1:
  decref x.0
  return 1
}
";
    assert_eq!(
        check(text),
        Err("a switch on a constant binds fields in `f`".to_string())
    );
}

#[test]
fn a_switch_without_targets_is_rejected() {
    // 行き先のない `switch` は、所有している値を手放さないまま関数を終える
    let text = "entry f\nfn f(s.0: obj, b.1: enum) -> unit {\n  switch b.1 {}\n}\n";
    assert_eq!(
        check(text),
        Err("a switch has no targets in `f`".to_string())
    );
    assert_eq!(
        check_scopes(text),
        Err("a switch has no targets in `f`".to_string())
    );
}

#[test]
fn a_literal_switch_with_a_default_is_accepted() {
    let text = "\
entry main
fn main(n.0: int) -> int {
  switch n.0 { 1 -> b1, 2 -> b2, _ -> b3 }
b1:
  return 10
b2:
  return 20
b3:
  return 0
}
";
    assert_eq!(check(text), Ok(()));
}

/// LIRのリテラルの`switch`は`default`を持たなくてよい。Core IRは持つことを求める(`eml_core_ir`のtests/verify.rs)。
#[test]
fn a_literal_switch_without_a_default_is_accepted() {
    let text =
        "entry main\nfn main(n.0: int) -> int {\n  switch n.0 { 1 -> b1 }\nb1:\n  return 10\n}\n";
    assert_eq!(check_lowered(text), Ok(()));
    assert_eq!(check(text), Ok(()));
}

#[test]
fn a_switch_that_mixes_kinds_of_cases_is_rejected() {
    let text = "\
entry main
fn main(n.0: int) -> int {
  switch n.0 { #0 -> b1, 1 -> b2, _ -> b3 }
b1:
  return 10
b2:
  return 20
b3:
  return 0
}
";
    assert_eq!(
        check(text),
        Err("a switch mixes kinds of cases in `main`".to_string())
    );
}

#[test]
fn a_switch_with_two_cases_for_one_literal_is_rejected() {
    let text = "\
entry main
fn main(n.0: int) -> int {
  switch n.0 { 1 -> b1, 1 -> b2, _ -> b3 }
b1:
  return 10
b2:
  return 20
b3:
  return 0
}
";
    assert_eq!(
        check(text),
        Err("a switch has two cases for 1 in `main`".to_string())
    );
}

/// 複数のパターンのcase (docs/spec/lir.mdの「`switch`の振り分け」)。どの段も受け、パターンはcaseの間でも重ならず、
/// 種類がそろい、タグは配置の中にある。複数のパターンのcaseはフィールドを束縛しない。
#[test]
fn a_case_of_several_patterns_is_accepted_at_every_level() {
    let literals = switching(
        "",
        "n.0: int",
        "switch n.0 { 0 | 1 | -2 -> b1, 3 -> b2, _ -> b3 }",
    );
    let tags = switching(OPTION, "d.0: tobj", "switch d.0 Option { #0 | #1 -> b1 }");
    for text in [&literals, &tags] {
        assert_eq!(check_lowered(text), Ok(()), "{text}");
        assert_eq!(check_scopes(text), Ok(()), "{text}");
    }
}

#[test]
fn the_patterns_of_a_switch_are_checked_across_its_cases() {
    let cases = [
        (
            switching(
                "",
                "n.0: int",
                "switch n.0 { 0 | 1 -> b1, 1 -> b2, _ -> b3 }",
            ),
            "a switch has two cases for 1",
        ),
        (
            switching("", "n.0: int", "switch n.0 { 0 | 0 -> b1, _ -> b2 }"),
            "a switch has two cases for 0",
        ),
        (
            switching("", "n.0: int", "switch n.0 { 0 | #1 -> b1, _ -> b2 }"),
            "a switch mixes kinds of cases",
        ),
        (
            switching(OPTION, "d.0: tobj", "switch d.0 Option { #0 | #2 -> b1 }"),
            "a case names #2, but `Option` has 2 constructors",
        ),
        (
            switching(
                OPTION,
                "d.0: tobj",
                "switch d.0 Option { #0 | #1(x.1: tobj) -> b1 }",
            ),
            "a case with several patterns binds fields",
        ),
    ];
    for (text, error) in cases {
        assert_eq!(layout_error(&text), error, "{text}");
    }
}

/// 文字列のパターンも、どれも定数の表にある。
#[test]
fn every_string_pattern_of_a_case_is_in_the_table() {
    let text = switching(
        "",
        "s.0: obj",
        "switch s.0 { \"a\" | \"b\" -> b1, _ -> b2 }",
    );
    let mut program = read(&text);
    let eml_lir::TermKind::Switch { cases, .. } = &mut program.functions[0].blocks[0].term.kind
    else {
        panic!("a switch");
    };
    cases[0].patterns.push(eml_lir::CasePattern::String(7));
    assert_eq!(
        eml_lir::verify_lowered(&program).map_err(|error| error.to_string()),
        Err("a case refers to string constant 7, which does not exist in `f`".to_string())
    );
    cases_without_patterns(&mut program);
}

/// パターンのないcaseはテキストに書けないが、組み立てたIRでは断る。
fn cases_without_patterns(program: &mut eml_lir::Program) {
    let eml_lir::TermKind::Switch { cases, .. } = &mut program.functions[0].blocks[0].term.kind
    else {
        panic!("a switch");
    };
    cases[0].patterns.clear();
    assert_eq!(
        eml_lir::verify_lowered(program).map_err(|error| error.to_string()),
        Err("a case has no pattern in `f`".to_string())
    );
}

#[test]
fn a_literal_case_that_binds_fields_is_rejected() {
    let text = "\
entry main
fn main(n.0: int) -> int {
  switch n.0 { 1(x.1: int) -> b1, _ -> b2 }
b1:
  return x.1
b2:
  return 0
}
";
    assert_eq!(
        check(text),
        Err("a literal case binds fields in `main`".to_string())
    );
}

#[test]
fn a_string_case_without_its_constant_is_rejected() {
    let text = "\
entry main
fn main(s.0: obj) -> int {
  switch s.0 { \"a\" -> b1, _ -> b2 }
b1:
  return 1
b2:
  return 0
}
";
    let mut program = read(text);
    program.strings.clear();
    assert_eq!(
        verify(&program).map_err(|error| error.to_string()),
        Err("a case refers to string constant 0, which does not exist in `main`".to_string())
    );
}

#[test]
fn a_constant_without_its_string_is_rejected() {
    let mut program =
        read("entry f\nfn f() -> obj {\n  let s.0: obj = const \"a\"\n  return s.0\n}\n");
    program.strings.clear();
    assert_eq!(
        verify_scopes(&program).map_err(|error| error.to_string()),
        Err("a constant refers to string 0, which does not exist in `f`".to_string())
    );
}

// 呼び出し、クロージャ、extern

#[test]
fn a_direct_call_with_the_wrong_number_of_arguments_is_rejected() {
    let text =
        format!("entry k\n{K}fn f() -> int {{\n  let t.0: int = call k(1, 2)\n  return t.0\n}}\n");
    assert_eq!(
        check(&text),
        Err("a direct call to `k` passes 2 arguments, but it takes 1 in `f`".to_string())
    );
}

#[test]
fn a_closure_without_arguments_is_rejected() {
    let text =
        format!("entry f\nfn f() -> tobj {{\n  let c.0: tobj = closure k()\n  return c.0\n}}\n{K}");
    assert_eq!(
        check(&text),
        Err("a closure of `k` has no arguments; use `&k` in `f`".to_string())
    );
}

#[test]
fn a_closure_with_every_argument_is_rejected() {
    let text = format!(
        "entry f\nfn f() -> tobj {{\n  let c.0: tobj = closure k(1)\n  return c.0\n}}\n{K}"
    );
    assert_eq!(
        check(&text),
        Err("a closure of `k` has 1 arguments, but it must have fewer than 1 in `f`".to_string())
    );
}

#[test]
fn an_extern_with_the_wrong_number_of_arguments_is_rejected() {
    // テキストの形は引数をいくつでも読み、数は verifier が表の値と比べる
    let text = "entry f\nfn f(a.0: int) -> int {\n  let t.1: int = extern \"core.Prelude.Num Int.+\"(a.0)\n  return t.1\n}\n";
    assert_eq!(
        check(text),
        Err("`core.Prelude.Num Int.+` takes 2 arguments but is given 1 in `f`".to_string())
    );
}

// エントリの段

#[test]
fn the_lowered_level_rejects_tail_calls() {
    // 末尾呼び出しは縮約だけが作る。box の挿入は、末尾呼び出しのない入力の `let` と `return` から末尾の位置を見る
    for (text, message) in [
        (
            "entry f\nfn f(x.0: int) -> int {\n  tail call f(x.0)\n}\n",
            "a tail call is formed before contract in `f`",
        ),
        (
            "entry f\nfn f(c.0: tobj) -> tobj {\n  tail apply c.0(())\n}\n",
            "a tail apply is formed before contract in `f`",
        ),
    ] {
        assert_eq!(check_lowered(text), Err(message.to_string()));
        assert_eq!(check_scopes(text), Ok(()));
    }
}

#[test]
fn the_lowered_level_rejects_boxes_and_unboxes() {
    // `box` と `unbox` は box の挿入だけが入れる
    assert_eq!(
        check_lowered(&boxed_round_trip("")),
        Err("`n.0` is boxed before the boxing pass in `f`".to_string())
    );
    assert_eq!(
        check_lowered("entry f\nfn f() -> tobj {\n  let b.0: tobj = box 5\n  return b.0\n}\n"),
        Err("5 is boxed before the boxing pass in `f`".to_string())
    );
    assert_eq!(
        check_lowered(
            "entry f\nfn f(b.0: tobj) -> int {\n  let n.1: int = unbox b.0\n  return n.1\n}\n"
        ),
        Err("`b.0` is unboxed before the boxing pass in `f`".to_string())
    );
}

#[test]
fn the_lowered_level_rejects_what_perceus_inserts() {
    let dup = "entry twice\nfn twice(s.0: obj) -> obj {\n  dup s.0\n  let t.1: obj = extern core.Prelude.++(s.0, s.0)\n  return t.1\n}\n";
    assert_eq!(
        check_lowered(dup),
        Err("`s.0` is duplicated before Perceus in `twice`".to_string())
    );
}

#[test]
fn the_lowered_level_comes_before_boxing_and_contract() {
    assert_eq!(
        check_lowered("entry f\nfn f(x.0: int) -> int {\n  tail call f(x.0)\n}\n"),
        Err("a tail call is formed before contract in `f`".to_string())
    );
    assert_eq!(
        check_lowered("entry f\nfn f() -> tobj {\n  let b.0: tobj = box 1\n  return b.0\n}\n"),
        Err("1 is boxed before the boxing pass in `f`".to_string())
    );
}

// box と unbox

/// `n` と `c` と定数を `box` し、`unbox` で戻す。`decrefs` は、所有の段で `box` の変数を手放す文である。
fn boxed_round_trip(decrefs: &str) -> String {
    format!(
        "entry f
fn f(n.0: int, c.1: enum) -> int {{
  let b.2: tobj = box n.0
  let e.3: tobj = box c.1
  let k.4: tobj = box 5
  let m.5: int = unbox b.2
  let d.6: enum = unbox e.3
  let o.7: int = unbox k.4
{decrefs}  return m.5
}}
"
    )
}

#[test]
fn int_and_enum_values_and_int_constants_are_boxed_and_unboxed() {
    assert_eq!(check_scopes(&boxed_round_trip("")), Ok(()));
    assert_eq!(
        check(&boxed_round_trip(
            "  decref b.2\n  decref e.3\n  decref k.4\n"
        )),
        Ok(())
    );
    // `box` は所有した `tobj` を作る
    assert_eq!(
        check(&boxed_round_trip("")),
        Err("`b.2` is still owned at the end of the function in `f`".to_string())
    );
}

#[test]
fn only_boxed_scalar_values_and_int_and_float_constants_are_boxed() {
    for (operand, shown) in [
        ("u.0", "`u.0` (unit)"),
        ("p.1", "`p.1` (obj)"),
        ("t.2", "`t.2` (tobj)"),
        ("()", "()"),
        ("#1", "#1"),
        ("&f", "&f"),
    ] {
        let text = format!(
            "entry f\nfn f(u.0: unit, p.1: obj, t.2: tobj) -> tobj {{\n  let b.3: tobj = box {operand}\n  return b.3\n}}\n"
        );
        let expected = Err(format!(
            "{shown} is boxed, but only int, float and enum values and Int and Float constants can be in `f`"
        ));
        assert_eq!(check_scopes(&text), expected, "{operand}");
        assert_eq!(check(&text), expected, "{operand}");
    }
}

#[test]
fn a_box_is_bound_to_tobj() {
    for repr in ["int", "obj", "unit"] {
        let text = format!(
            "entry f\nfn f(n.0: int) -> {repr} {{\n  let b.1: {repr} = box n.0\n  return b.1\n}}\n"
        );
        assert_eq!(
            check_scopes(&text),
            Err(format!(
                "`b.1` ({repr}) is bound to a box, which is tobj in `f`"
            )),
            "{repr}"
        );
    }
}

#[test]
fn only_tobj_values_are_unboxed() {
    // `obj` はつねにヒープの物体を指すので、スカラーを入れた値にならない
    for (operand, shown) in [
        ("p.1", "`p.1` (obj)"),
        ("n.0", "`n.0` (int)"),
        ("5", "5"),
        ("()", "()"),
    ] {
        let text = format!(
            "entry f\nfn f(n.0: int, p.1: obj) -> int {{\n  let m.2: int = unbox {operand}\n  return m.2\n}}\n"
        );
        let expected = Err(format!("{shown} is unboxed, but only tobj can be in `f`"));
        assert_eq!(check_scopes(&text), expected, "{operand}");
        assert_eq!(check(&text), expected, "{operand}");
    }
}

#[test]
fn an_unbox_gives_a_boxed_scalar() {
    for repr in ["unit", "tobj", "obj"] {
        let text = format!(
            "entry f\nfn f(t.0: tobj) -> unit {{\n  let m.1: {repr} = unbox t.0\n  return ()\n}}\n"
        );
        assert_eq!(
            check_scopes(&text),
            Err(format!(
                "`m.1` ({repr}) is bound to an unbox, which gives int, float or enum in `f`"
            )),
            "{repr}"
        );
    }
}

#[test]
fn an_unbox_reads_its_value() {
    // 読むだけなので、`unbox` の後も値を所有している。借りたフィールドも、持ち主が所有している間は読める
    assert_eq!(
        check(
            "entry f\nfn f(t.0: tobj) -> int {\n  let n.1: int = unbox t.0\n  decref t.0\n  return n.1\n}\n"
        ),
        Ok(())
    );
    assert_eq!(
        check(&unpacking("  let n.3: int = unbox b.2\n  return p.0\n")),
        Ok(())
    );
    assert_eq!(
        check(
            "entry f\nfn f(t.0: tobj) -> int {\n  decref t.0\n  let n.1: int = unbox t.0\n  return n.1\n}\n"
        ),
        Err("`t.0` is unboxed after it was moved in `f`".to_string())
    );
    assert_eq!(
        check(&unpacking(
            "  decref p.0\n  let n.3: int = unbox b.2\n  let e.4: obj = const \"e\"\n  return e.4\n"
        )),
        Err("`b.2` is unboxed after its owner `p.0` was given up in `f`".to_string())
    );
}

#[test]
fn a_borrowed_prim_argument_is_read_at_the_ownership_level() {
    // 借りたフィールドを借用の引数に渡せ、所有の数を変えない。evidenceはフィールドにならないので、借用の引数を持つ
    // externで確かめる (docs/spec/lir.mdの「verifier」)
    let lent = "\
layout W { W(obj) }
entry g
fn g(w.0: obj) -> int {
  unpack w.0 W #0(s.1: obj)
  let n.2: int = extern std.String.byte_length(s.1)
  decref w.0
  return n.2
}
";
    assert_eq!(check(lent), Ok(()));
    // 持ち主を手放した後に借用の引数に渡すと拒む
    let after_owner = "\
layout W { W(obj) }
entry g
fn g(w.0: obj) -> int {
  unpack w.0 W #0(s.1: obj)
  decref w.0
  let n.2: int = extern std.String.byte_length(s.1)
  return n.2
}
";
    assert_eq!(
        check(after_owner),
        Err(
            "`s.1` is lent to `std.String.byte_length` after its owner `w.0` was given up in `g`"
                .to_string()
        )
    );
    // 所有の変数を基本操作の借用の引数に渡しても、所有は残る。手放さなければ漏れとして拒む
    let kept = format!(
        "{ENTRY}fn f(e.0: cev) -> unit {{
  let v.1: evv = prim ev_evv(e.0)
  let u.2: unit = prim evv_set(v.1)
  return u.2
}}
"
    );
    assert_eq!(
        check(&kept),
        Err("`e.0` is still owned at the end of the function in `f`".to_string())
    );
}

#[test]
fn a_variable_lent_and_consumed_by_one_instruction_needs_two_references() {
    // `std.Bytes.append_slice`は`src`を借りて`dst`を消費する。同じ変数を渡すには、参照が2つ要る
    // (docs/spec/lir.md の「extern の借用」)
    let without_dup = "\
entry f
fn f(b.0: obj) -> obj {
  let r.1: obj = extern std.Bytes.append_slice(0, 1, b.0, b.0)
  return r.1
}
";
    assert_eq!(
        check(without_dup),
        Err(
            "`b.0` is lent to `std.Bytes.append_slice` and consumed by the same instruction in `f`"
                .to_string()
        )
    );
    let with_dup = "\
entry f
fn f(b.0: obj) -> obj {
  dup b.0
  let r.1: obj = extern std.Bytes.append_slice(0, 1, b.0, b.0)
  decref b.0
  return r.1
}
";
    assert_eq!(check(with_dup), Ok(()));
}

// 大きさ

/// `n` 個の `switch` が続き、片方の枝が呼び出しをして合流する関数。所有の検査の段では、合流のブロックの数だけ、
/// エントリの所有を比べる。
fn chain_of_switches(n: u32) -> String {
    let mut text = format!(
        "{BOOL}entry k\n{K}fn f(s.0: obj, n.1: int, c.2: enum) -> obj {{\n  switch c.2 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}\n"
    );
    for i in 0..n {
        let (call, other, merge) = (3 * i + 1, 3 * i + 2, 3 * i + 3);
        text.push_str(&format!(
            "b{call}:\n  let t.{}: int = call k(n.1)\n  jump b{merge}()\nb{other}:\n  jump b{merge}()\nb{merge}:\n",
            i + 3
        ));
        if i + 1 < n {
            text.push_str(&format!(
                "  switch c.2 core.Prelude.Bool {{ #0 -> b{}, #1 -> b{} }}\n",
                merge + 1,
                merge + 2
            ));
        } else {
            text.push_str("  return s.0\n");
        }
    }
    text.push_str("}\n");
    text
}

#[test]
fn a_long_chain_of_switches_is_verified_in_linear_time() {
    // `lower` は debug ビルドで毎回 verify するので、ブロックの数に比例する時間で終わらなければならない。合流の
    // ブロックごとに所有を関数の先頭から数え直すと、2乗の時間がかかる
    let program = read(&chain_of_switches(20000));
    let start = std::time::Instant::now();
    assert_eq!(verify_scopes(&program), Ok(()));
    assert_eq!(verify(&program), Ok(()));
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "took {elapsed:?}"
    );
}

/// 借りたフィールドへの`switch`が`n`段続く関数`f{k}`。どの段のフィールドも、引数の`d`を持ち主にする。最も深い
/// フィールドは、`reads`個の引数を借りる関数`many`に`calls`回貸す。
fn borrowed_chain(k: u32, n: u32, reads: usize, calls: u32) -> String {
    let mut text =
        format!("fn f{k}(d.0: obj) -> int {{\n  switch d.0 Box {{ #0(y.1: obj) -> b1 }}\n");
    for i in 1..n {
        text.push_str(&format!(
            "b{i}:\n  switch y.{i} Box {{ #0(y.{}: obj) -> b{} }}\n",
            i + 1,
            i + 1
        ));
    }
    text.push_str(&format!("b{n}:\n"));
    let lent = vec![format!("y.{n}"); reads].join(", ");
    for i in 1..=calls {
        text.push_str(&format!("  let r.{}: int = call many({lent})\n", n + i));
    }
    text.push_str(&format!(
        "  dup y.{n}\n  decref d.0\n  decref y.{n}\n  return 1\n}}\n"
    ));
    text
}

#[test]
fn a_long_chain_of_switches_on_borrowed_fields_is_verified_in_linear_time() {
    // 借りた変数が有効かどうかは、変数と覚えた持ち主の所有を1回ずつ見れば決まる。どの読みも親を1段ずつたどると、
    // 深さと読みの数の積の時間がかかる。段の数は1つの鎖で上限(`MAX_ORIGIN_DEPTH`)までなので、鎖を4つ置き、最も深い
    // フィールドを多く読む
    const DEPTH: u32 = eml_lir::MAX_ORIGIN_DEPTH as u32;
    const READS: usize = eml_lir::MAX_PARAMS;
    let params: Vec<String> = (0..READS).map(|i| format!("borrowed a.{i}: obj")).collect();
    let mut text = format!(
        "{BOX}entry f0\nfn many({}) -> int {{\n  return 0\n}}\n",
        params.join(", ")
    );
    for k in 0..4 {
        text.push_str(&borrowed_chain(k, DEPTH, READS, 12));
    }
    let program = read(&text);
    let start = std::time::Instant::now();
    assert_eq!(verify(&program), Ok(()));
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "took {elapsed:?}"
    );
}

/// `c || c || ... || c` の形。`n` 個の `switch` が並び、真の辺はそれぞれ辺のブロックを通って1つの合流のブロックへ
/// 入る。i 番目の辺のブロックは支配木の深さ i + 1 にあるので、合流のブロックには深さの違う `n` 本の辺が入る。
fn or_chain(n: u32) -> String {
    let merge = 2 * n + 1;
    let mut text = format!("{BOOL}entry f\nfn f(c.0: enum) -> int {{\n");
    for i in 0..n {
        if i > 0 {
            text.push_str(&format!("b{}:\n", 2 * i));
        }
        let edge = 2 * i + 1;
        let next = if i + 1 < n { 2 * i + 2 } else { 2 * n };
        text.push_str(&format!(
            "  switch c.0 core.Prelude.Bool {{ #1 -> b{edge}, #0 -> b{next} }}\nb{edge}:\n  jump b{merge}(1)\n"
        ));
    }
    text.push_str(&format!(
        "b{}:\n  jump b{merge}(0)\nb{merge}(r.1: int):\n  return r.1\n}}\n",
        2 * n
    ));
    text
}

#[test]
fn many_deep_jumps_into_one_block_are_verified_in_near_linear_time() {
    // 合流のブロックの支配者を、入る辺ごとに支配木を1段ずつ登って求めると、深さの和だけ、つまり2乗の時間がかかる
    let program = read(&or_chain(100_000));
    let start = std::time::Instant::now();
    assert_eq!(verify_scopes(&program), Ok(()));
    assert_eq!(verify(&program), Ok(()));
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "took {elapsed:?}"
    );
}

// 基本操作と節の呼び出し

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
    assert_eq!(check_lowered(EVIDENCE_EXAMPLE), Ok(()));
    assert_eq!(check_scopes(EVIDENCE_EXAMPLE), Ok(()));
}

#[test]
fn the_lowered_level_checks_prims_and_clauses() {
    assert_eq!(check_lowered(EVIDENCE_EXAMPLE), Ok(()));
    assert_eq!(
        check_lowered(
            "entry f\nfn f() -> unit {\n  let u.0: unit = prim evv_set()\n  return u.0\n}\n"
        ),
        Err("`prim evv_set` takes 1 arguments but is given 0 in `f`".to_string())
    );
}

#[test]
fn the_boundaries_of_prims_and_clauses_are_compatible() {
    let errors: Vec<String> = [
        format!(
            "{STATE}{ENTRY}fn f(n.0: int, w.1: evv) -> unit {{\n  let e.2: ev lin = evidence State(n.0, w.1) [&get, &put]\n  let u.3: unit = drop e.2\n  return u.3\n}}\n{STATE_CLAUSES}"
        ),
        "entry f\nfn f() -> int {\n  let w.0: int = prim evv_get()\n  return w.0\n}\n".to_string(),
        format!(
            "{COUNTER}entry f\nfn f(n.0: tobj) -> unit {{\n  let u.1: unit = clause Counter.put(n.0)\n  return u.1\n}}\n"
        ),
        format!(
            "{STATE}entry f\nfn f() -> int {{\n  let t.0: int = clause State.get(())\n  return t.0\n}}\n"
        ),
    ]
    .iter()
    .map(|text| check_scopes(text).unwrap_err())
    .collect();
    assert_eq!(
        errors,
        [
            "the state of an evidence of `State` is `n.0` (int), but the evidence takes tobj in `f`",
            "`w.0` (int) is bound to `prim evv_get`, which returns evv in `f`",
            "argument 0 of a clause of `Counter.put` is `n.0` (tobj), but the operation takes int in `f`",
            "`t.0` (int) is bound to a clause of `State.get`, which returns tobj in `f`",
        ]
    );
}

#[test]
fn a_never_clause_has_no_result_to_compare() {
    let text = "\
effect Fail { never fail(tobj) -> never }
entry f
fn f() -> int {
  let t.2: int = clause Fail.fail(())
  return t.2
}
fn g() -> int {
  tail clause Fail.fail(())
}
";
    assert_eq!(check_scopes(text), Ok(()));
    assert_eq!(check(text), Ok(()));
}

#[test]
fn a_clause_function_has_the_reprs_of_its_operation() {
    let clause = |head: &str, ret: &str| {
        let body = match ret {
            "obj" => "  let d.9: obj = prim dummy()\n  return d.9\n",
            "int" => "  return 1\n",
            _ => "  return ()\n",
        };
        check_scopes(&format!(
            "{COUNTER}effect Fail {{ never fail(tobj) -> never }}\nentry f\nfn f() -> int {{\n  return 1\n}}\ninternal clause {head} -> {ret} {{\n{body}}}\n"
        ))
    };
    assert_eq!(
        clause("Counter.put fn g(m.0: tobj, e.1: cev, n.2: int)", "unit"),
        Ok(())
    );
    assert_eq!(clause("Fail.fail fn g(e.0: cev, x.1: tobj)", "obj"), Ok(()));
    assert_eq!(
        clause("Counter.put fn g(m.0: tobj, e.1: cev, n.2: tobj)", "unit"),
        Err("`g` is a clause of `Counter.put`, but its parameter 2 is tobj in `g`".to_string())
    );
    assert_eq!(
        clause("Counter.put fn g(m.0: int, e.1: cev, n.2: int)", "unit"),
        Err("`g` is a clause of `Counter.put`, but its parameter 0 is int in `g`".to_string())
    );
    assert_eq!(
        clause("Counter.put fn g(e.0: int, n.1: int)", "unit"),
        Err("`g` is a clause of `Counter.put`, but its parameter 0 is int in `g`".to_string())
    );
    assert_eq!(
        clause("Counter.get fn g(e.0: cev, u.1: unit)", "tobj"),
        Err("`g` is a clause of `Counter.get`, but it returns tobj in `g`".to_string())
    );
    assert_eq!(
        clause("Fail.fail fn g(e.0: cev, x.1: tobj)", "int"),
        Err("`g` is a clause of `Fail.fail`, but it returns int in `g`".to_string())
    );
    // 引数の数は境界の検査でないので、エントリの段でも確かめる
    assert_eq!(
        check_lowered(&format!(
            "{COUNTER}entry f\nfn f() -> int {{\n  return 1\n}}\ninternal clause Counter.put fn g(n.0: int) -> unit {{\n  return ()\n}}\n"
        )),
        Err("`g` is a clause of `Counter.put`, so it takes the evidence and 1 arguments after its captures, but it has 1 parameters in `g`".to_string())
    );
    assert_eq!(
        check_lowered(&format!(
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
        check_lowered(&format!(
            "{COUNTER}entry f\nfn f(c.0: tobj) -> tobj {{\n  let t.1: tobj = apply c.0(&g)\n  return t.1\n}}\n{PUT_CLAUSE}"
        )),
        used_as_value
    );
    assert_eq!(
        check_lowered(&format!(
            "{COUNTER}entry f\nfn f(m.0: tobj, c.1: tobj) -> tobj {{\n  let g.2: tobj = closure g(m.0)\n  let t.3: tobj = apply c.1(g.2)\n  return t.3\n}}\n{PUT_CLAUSE}"
        )),
        used_as_value
    );
    assert_eq!(
        check_lowered(&format!(
            "{COUNTER}entry f\nfn f() -> tobj {{\n  return &g\n}}\n{PUT_CLAUSE}"
        )),
        used_as_value
    );
    assert_eq!(
        check_lowered(&format!(
            "{COUNTER}{ENTRY}fn f(m.0: tobj, e.1: cev) -> unit {{\n  let u.2: unit = call g(m.0, e.1, 1)\n  return u.2\n}}\n{PUT_CLAUSE}"
        )),
        Err("`g` is a clause of `Counter.put`, but it is called directly in `f`".to_string())
    );
    // 捕獲のある節は、evidenceのエントリに`closure`で書く
    let put = format!(
        "{COUNTER}{ENTRY}fn f(m.0: tobj, w.1: evv) -> unit {{\n  let e.2: ev lin = evidence Counter((), w.1) [&h, closure g(m.0)]\n  let u.4: unit = drop e.2\n  return u.4\n}}\n{PUT_CLAUSE}internal clause Counter.get fn h(e.0: cev, u.1: unit) -> int {{\n  return 0\n}}\n"
    );
    assert_eq!(check_lowered(&put), Ok(()));
    assert_eq!(check_scopes(&put), Ok(()));
}

/// `State`の節の関数`get`と、捕獲を1つ持つ`put`、`Counter.put`の節`g`、節でない`h`。
/// Perceusの前の段の形である。
const EVIDENCE_ENTRIES: &str = "\
internal clause State.get fn get(e.0: cev, u.1: unit) -> tobj {
  return ()
}
internal clause State.put fn put(m.0: tobj, e.1: cev, x.2: tobj) -> unit {
  return ()
}
internal clause Counter.put fn g(e.0: cev, n.1: int) -> unit {
  return ()
}
fn h(e.0: cev, u.1: unit) -> tobj {
  return ()
}
";

/// evidenceは操作ごとに1つのエントリを操作の順に持ち、エントリiは`clause E.i`の印を持つ関数で、
/// その関数がとる数だけ捕まえる。捕獲は文脈のReprでない。境界の段では、束縛は`ev`、状態は`tobj`、外側のリストは`evv`で、
/// 捕獲は関数の引数に収まり`unr`に渡せる (docs/spec/lir.mdの「verifier」)。
#[test]
fn an_evidence_names_one_clause_function_per_operation() {
    let program = |params: &str, entries: &str| {
        format!(
            "{STATE}{COUNTER}{ENTRY}fn f({params}) -> unit {{\n  let e.9: ev lin = evidence State(s.0, w.1) [{entries}]\n  let u.10: unit = drop e.9\n  return u.10\n}}\n{EVIDENCE_ENTRIES}"
        )
    };
    let entries = |entries: &str| program("s.0: tobj, w.1: evv, a.2: tobj", entries);
    let exact = entries("&get, closure put(a.2)");
    assert_eq!(check_lowered(&exact), Ok(()));
    assert_eq!(check_scopes(&exact), Ok(()));
    let refused = [
        (
            entries("&get"),
            "an evidence of `State` has 1 entries, but the effect has 2 operations",
        ),
        (
            entries("&h, closure put(a.2)"),
            "entry 0 of an evidence of `State` is `h`, which is not a clause",
        ),
        (
            entries("&g, closure put(a.2)"),
            "entry 0 of an evidence of `State` is `g`, a clause of `Counter.put`",
        ),
        (
            entries("closure put(a.2), &get"),
            "entry 0 of an evidence of `State` is `put`, a clause of `State.put`",
        ),
        (
            entries("&get, &put"),
            "entry 1 of an evidence of `State` gives `put` 0 captures, but the clause captures 1",
        ),
        (
            entries("&get, closure put(a.2, a.2)"),
            "entry 1 of an evidence of `State` gives `put` 2 captures, but the clause captures 1",
        ),
        (
            entries("&get, closure put(w.1)"),
            "a closure of `put` captures `w.1` (evv), but only a retired evidence or a mask can be captured",
        ),
    ];
    for (text, message) in &refused {
        for check in [check_lowered, check_scopes] {
            assert_eq!(check(text), Err(format!("{message} in `f`")), "{text}");
        }
    }
    let bound = format!(
        "{STATE}{COUNTER}{ENTRY}fn f(s.0: tobj, w.1: evv, a.2: tobj) -> unit {{\n  let e.3: obj = evidence State(s.0, w.1) [&get, closure put(a.2)]\n  return ()\n}}\n{EVIDENCE_ENTRIES}"
    );
    assert_eq!(check_lowered(&bound), Ok(()));
    assert_eq!(
        check_scopes(&bound),
        Err("`e.3` (obj) is bound to an evidence of `State`, which is ev in `f`".to_string())
    );
    // 束縛、状態、外側のリスト、捕獲のReprと印は、境界の段で比べる
    let boundaries = [
        (
            program("s.0: tobj, w.1: tobj, a.2: tobj", "&get, closure put(a.2)"),
            "the outer list of an evidence of `State` is `w.1` (tobj), but the evidence takes evv",
        ),
        (
            program("s.0: int, w.1: evv, a.2: tobj", "&get, closure put(a.2)"),
            "the state of an evidence of `State` is `s.0` (int), but the evidence takes tobj",
        ),
        (
            program("s.0: tobj, w.1: evv, a.2: int", "&get, closure put(a.2)"),
            "capture 0 of entry 1 of an evidence of `State` is `a.2` (int), but the function takes tobj",
        ),
        (
            program(
                "s.0: tobj, w.1: evv, a.2: tobj lin",
                "&get, closure put(a.2)",
            ),
            "capture 0 of entry 1 of an evidence of `State` is `a.2` (lin), but the evidence takes unr",
        ),
    ];
    for (text, message) in &boundaries {
        assert_eq!(check_lowered(text), Ok(()), "{text}");
        assert_eq!(
            check_scopes(text),
            Err(format!("{message} in `f`")),
            "{text}"
        );
    }
}

/// 節の関数は操作のABIで呼ばれるので、evidenceのエントリだけがそれを名指す。`&g`と`closure g(..)`は、使われなくても
/// 書いた所で断る (docs/spec/lir.mdの「エントリの関数の印」)。
#[test]
fn a_clause_function_is_named_only_by_an_evidence() {
    let used_as_value = Err(
        "`get` is a clause of `State.get`, but it is used as a function value in `f`".to_string(),
    );
    let body = |body: &str| {
        format!(
            "{STATE}{COUNTER}{ENTRY}fn f(a.0: tobj, b.1: enum) -> tobj {{\n{body}}}\n{EVIDENCE_ENTRIES}"
        )
    };
    for text in [
        body("  let c.2: tobj = closure put(a.0)\n  return a.0\n"),
        body("  let c.2: tobj = closure get(a.0)\n  return a.0\n"),
        body("  jump b1(&get)\nb1(c.2: tobj):\n  return c.2\n"),
        body("  let t.2: tobj = apply a.0(&get)\n  return t.2\n"),
    ] {
        let expected = if text.contains("closure put") {
            Err(
                "`put` is a clause of `State.put`, but it is used as a function value in `f`"
                    .to_string(),
            )
        } else {
            used_as_value.clone()
        };
        assert_eq!(check_lowered(&text), expected, "{text}");
    }
    assert_eq!(
        check_lowered(&body("  let t.2: tobj = call get((), ())\n  return t.2\n")),
        Err("`get` is a clause of `State.get`, but it is called directly in `f`".to_string())
    );
}

#[test]
fn an_evidence_names_a_known_effect() {
    assert_eq!(
        check_lowered(&format!(
            "{ENTRY}fn f(w.0: evv) -> unit {{\n  let e.1: ev lin = evidence #2((), w.0) []\n  let u.2: unit = drop e.1\n  return u.2\n}}\n"
        )),
        Err("an evidence names effect 2, which is not in the effect table in `f`".to_string())
    );
}

/// `evv_mask` の項目の並びは、呼び出しの `mask` と同じく空でなく、表にあるエフェクトを昇順に並べる。テキストは空の
/// 並びを読まないので、読んだ後で空にする。
#[test]
fn an_evv_mask_names_known_effects_in_order() {
    let mask = |effects: &str| {
        format!(
            "{STATE}{COUNTER}mask #0 = [{effects}]\n{ENTRY}fn f(w.0: evv) -> unit {{\n  let m.1: evv = prim evv_mask(mask #0, w.0)\n  let u.2: unit = prim evv_set(m.1)\n  return u.2\n}}\n"
        )
    };
    assert_eq!(check_lowered(&mask("State*2, Counter")), Ok(()));
    assert_eq!(
        check_lowered(&mask("Counter, State")),
        Err(
            "the mask `[Counter, State]` is not in ascending effect order in `mask #0`".to_string()
        )
    );
    assert_eq!(
        check_lowered(&mask("State, #4")),
        Err(
            "the mask `[State, #4]` names effect 4, which is not in the effect table in `mask #0`"
                .to_string()
        )
    );
    let mut program = read(&mask("State"));
    let StmtKind::Let {
        var: _,
        rhs: Rhs::Prim(Prim::EvvMask, args),
    } = &mut program.functions[1].blocks[0].stmts[0].kind
    else {
        panic!("not an evv_mask");
    };
    let eml_lir::Atom::Mask(mask) = &mut args[0] else {
        panic!("not a mask");
    };
    *mask = program.masks.intern(Vec::new());
    assert_eq!(
        verify_lowered(&program).unwrap_err().message,
        "the mask `[]` masks no effect"
    );
}

/// 同じエフェクトの項目が2つあると、並びは真に昇順でない。
#[test]
fn an_evv_mask_names_each_effect_once() {
    assert_eq!(
        check_lowered(&format!(
            "{STATE}mask #0 = [State, State@1]\nentry f\nfn f(w.0: tobj) -> tobj {{\n  let m.1: evv = prim evv_mask(mask #0, w.0)\n  return m.1\n}}\n"
        )),
        Err(
            "the mask `[State, State@1]` is not in ascending effect order in `mask #0`".to_string()
        )
    );
}

/// 項目は 1 つ以上の handler を飛ばす。テキストは `*0` を読まないので、読んだ後で 0 にする。
#[test]
fn an_evv_mask_item_skips_some_handler() {
    let mut program = read(&format!(
        "{STATE}mask #0 = [State]\nentry f\nfn f(w.0: tobj) -> tobj {{\n  let m.1: evv = prim evv_mask(mask #0, w.0)\n  return m.1\n}}\n"
    ));
    let StmtKind::Let {
        var: _,
        rhs: Rhs::Prim(Prim::EvvMask, args),
    } = &mut program.functions[0].blocks[0].stmts[0].kind
    else {
        panic!("not an evv_mask");
    };
    let eml_lir::Atom::Mask(mask) = &mut args[0] else {
        panic!("not a mask");
    };
    let mut items = program.masks[*mask].to_vec();
    items[0].skip = 0;
    *mask = program.masks.intern(items);
    assert_eq!(
        verify_lowered(&program).unwrap_err().message,
        "the mask `[State*0]` has an item that skips no handler"
    );
}

/// 読み手は表にない`mask`の番号を作らないので、読んだ後で番号を変える。
#[test]
fn an_evv_mask_names_a_known_mask() {
    let mut program = read(&format!(
        "{STATE}mask #0 = [State]\nentry f\nfn f(w.0: tobj) -> tobj {{\n  let m.1: evv = prim evv_mask(mask #0, w.0)\n  return m.1\n}}\n"
    ));
    let StmtKind::Let {
        var: _,
        rhs: Rhs::Prim(Prim::EvvMask, args),
    } = &mut program.functions[0].blocks[0].stmts[0].kind
    else {
        panic!("not an evv_mask");
    };
    let eml_lir::Atom::Mask(mask) = &mut args[0] else {
        panic!("not a mask");
    };
    *mask = MaskRef(1);
    assert_eq!(
        verify_lowered(&program).unwrap_err().message,
        "unknown mask #1"
    );
}

/// 表にないエフェクトの操作の印は、操作の番号より先にエフェクトを報告する。
#[test]
fn a_clause_function_names_a_known_effect() {
    assert_eq!(
        check_lowered(&format!(
            "{COUNTER}entry f\nfn f() -> int {{\n  return 1\n}}\ninternal clause #3.#0 fn g(e.0: cev) -> unit {{\n  return ()\n}}\n"
        )),
        Err("`g` is a clause of effect 3, which is not in the effect table in `g`".to_string())
    );
}

#[test]
fn a_clause_call_names_an_operation_and_takes_its_arguments() {
    assert_eq!(
        check_lowered(&format!(
            "{COUNTER}entry f\nfn f() -> unit {{\n  let u.2: unit = clause Counter.#5(1)\n  return u.2\n}}\n"
        )),
        Err("a clause names operation 5 of `Counter`, which has 2 operations in `f`".to_string())
    );
    assert_eq!(
        check_lowered(&format!(
            "{COUNTER}entry f\nfn f() -> unit {{\n  let u.2: unit = clause Counter.put()\n  return u.2\n}}\n"
        )),
        Err(
            "a clause of `Counter.put` is given 0 arguments, but the operation takes 1 in `f`"
                .to_string()
        )
    );
}

/// `State`の2つの操作の、何もしない節の関数。
const STATE_CLAUSES: &str = "\
internal clause State.get fn get(e.0: cev, u.1: unit) -> tobj {
  decref e.0
  return ()
}
internal clause State.put fn put(e.0: cev, x.1: tobj) -> unit {
  decref e.0
  decref x.1
  return ()
}
";

#[test]
fn the_lowered_level_does_not_compare_boundaries() {
    // box の挿入の前なので、Repr の食い違いは box の挿入が変換で埋める
    let text = format!(
        "{COUNTER}entry f\nfn f(n.1: tobj) -> tobj {{\n  let u.3: unit = clause Counter.put(n.1)\n  return u.3\n}}\n"
    );
    assert_eq!(check_lowered(&text), Ok(()));
}

// `passes_until` は入力の検査をデバッグビルドだけでかける (docs/spec/lir.md の「パスの順番」)。release で流す
// テスト (`nix build`) では検査がないので、このテストも走らせない
#[cfg(debug_assertions)]
#[test]
#[should_panic(
    expected = "internal error: invalid LIR before boxing: `s.0` is duplicated before Perceus in `twice`"
)]
fn passes_until_checks_its_input() {
    let mut program = read(
        "entry twice\nfn twice(s.0: obj) -> obj {\n  dup s.0\n  let t.1: obj = extern core.Prelude.++(s.0, s.0)\n  return t.1\n}\n",
    );
    eml_lir::passes_until(&mut program, eml_lir::Pass::Perceus);
}

// 印: V1、V2、作る所の検査 (docs/spec/lir.md の「Kind の印の検査」)

/// `FileIn` を受けて閉じる関数と、`FileIn` を返す関数。
const TAKES_LIN: &str = "fn g(h.0: obj lin) -> unit {\n  let u.1: unit = extern std.FileIn.close(h.0)\n  return u.1\n}\n";
const GIVES_LIN: &str = "fn h(s.0: obj) -> obj lin {\n  let f.1: obj lin = extern std.FileIn.open(s.0)\n  return f.1\n}\n";

/// `FileIn` を受けて返す操作と、`unr` の値を受けて返す操作。
const LIN_OPS: &str = "effect L { take(tobj lin) -> tobj lin, ask(unit) -> tobj }\n";

#[test]
fn v1_rejects_a_dup_or_decref_of_a_lin_or_poly_variable() {
    for mark in ["lin", "poly"] {
        let dup = format!(
            "entry f\nfn f(s.0: obj {mark}) -> obj {mark} {{\n  dup s.0\n  decref s.0\n  return s.0\n}}\n"
        );
        assert_eq!(
            check(&dup),
            Err(format!(
                "`s.0` ({mark}) is duplicated, but only unr can be in `f`"
            ))
        );
        let decref =
            format!("entry f\nfn f(s.0: obj {mark}) -> unit {{\n  decref s.0\n  return ()\n}}\n");
        assert_eq!(
            check(&decref),
            Err(format!(
                "`s.0` ({mark}) is released, but only unr can be in `f`"
            ))
        );
    }
    // `release` は分解した持ち主を手放す命令で、`lin` の値にも置く
    let release = "\
layout (,) { (,)(tobj, tobj) }
entry f
fn f(p.0: obj lin) -> tobj lin {
  unpack p.0 (,) #0(a.1: tobj lin, b.2: tobj)
  release p.0 (,) #0(a.1, _)
  return a.1
}
";
    assert_eq!(check(release), Ok(()));
}

const TAKES_UNR: &str = "fn g(h.0: obj) -> unit {\n  return ()\n}\n";
const GIVES_UNR: &str = "fn h(s.0: obj) -> obj {\n  return s.0\n}\n";

#[test]
fn v2_rejects_passing_lin_to_unr_at_each_boundary() {
    for (text, message) in [
        (
            "entry f\nfn f(s.0: obj lin) -> obj {\n  jump b1(s.0)\nb1(t.1: obj):\n  return t.1\n}\n"
                .to_string(),
            "a jump to b1 passes `s.0` (lin) to `t.1` (unr)",
        ),
        (
            "entry f\nfn f(s.0: obj lin) -> obj {\n  return s.0\n}\n".to_string(),
            "`s.0` (lin) is returned from a function that returns unr",
        ),
        (
            format!("entry f\nfn f(s.0: obj lin) -> unit {{\n  let u.1: unit = call g(s.0)\n  return u.1\n}}\n{TAKES_UNR}"),
            "argument 0 of `g` is `s.0` (lin), but the function takes unr",
        ),
        (
            format!("entry f\nfn f(s.0: obj) -> obj {{\n  let t.1: obj = call h(s.0)\n  return t.1\n}}\n{GIVES_LIN}"),
            "`t.1` (unr) is bound to `h`, which returns lin",
        ),
        (
            format!("entry f\nfn f(s.0: obj) -> obj {{\n  tail call h(s.0)\n}}\n{GIVES_LIN}"),
            "a tail call to `h` returns lin, but this function returns unr",
        ),
        (
            "entry f\nfn f(s.0: obj lin) -> tobj {\n  let c.1: tobj = closure k(s.0)\n  return c.1\n}\nfn k(a.0: obj, b.1: tobj) -> tobj {\n  return a.0\n}\n"
                .to_string(),
            "argument 0 of a closure of `k` is `s.0` (lin), but the function takes unr",
        ),
        (
            "entry f\nfn f(s.0: obj lin) -> unit {\n  let u.1: unit = extern std.FileIn.open(s.0)\n  return u.1\n}\n"
                .to_string(),
            "argument 0 of `std.FileIn.open` is `s.0` (lin), but the extern takes unr",
        ),
        (
            "entry f\nfn f(s.0: obj) -> obj {\n  let h.1: obj = extern std.FileIn.open(s.0)\n  return h.1\n}\n"
                .to_string(),
            "`h.1` (unr) is bound to `std.FileIn.open`, which returns lin",
        ),
        (
            format!("{ENTRY}fn f(w.0: evv lin) -> unit {{\n  let u.1: unit = prim evv_set(w.0)\n  return u.1\n}}\n"),
            "argument 0 of `prim evv_set` is `w.0` (lin), but the primitive takes unr",
        ),
        (
            format!("{LIN_OPS}entry f\nfn f(x.0: tobj lin) -> tobj {{\n  let t.1: tobj = clause L.take(x.0)\n  return t.1\n}}\n"),
            "`t.1` (unr) is bound to a clause of `L.take`, which returns lin",
        ),
        (
            format!("{LIN_OPS}entry f\nfn f(x.0: tobj lin) -> tobj {{\n  tail clause L.take(x.0)\n}}\n"),
            "a tail clause of `L.take` returns lin, but this function returns unr",
        ),
    ] {
        assert_eq!(rejected_at_both_levels(&text), format!("{message} in `f`"));
    }
    // `clause` の印の付いた関数は、操作の表の印で呼ばれる
    let text = format!(
        "{LIN_OPS}{ENTRY}internal clause L.take fn g(e.0: cev, x.1: tobj) -> tobj lin {{\n  return #0\n}}\n"
    );
    assert_eq!(
        rejected_at_both_levels(&text),
        "parameter 1 of `g`, a clause of `L.take`, is `x.1` (unr), but the operation takes lin in `g`"
    );
    // 結果は操作の結果の印へ渡る
    let text = format!(
        "{LIN_OPS}{ENTRY}internal clause L.ask fn g(e.0: cev, x.1: unit) -> tobj lin {{\n  return #0\n}}\n"
    );
    assert_eq!(
        rejected_at_both_levels(&text),
        "`g`, a clause of `L.ask`, returns lin, but the operation returns unr in `g`"
    );
}

#[test]
fn v2_lets_unr_pass_to_lin_at_each_boundary() {
    for text in [
        "entry f\nfn f(s.0: obj) -> obj lin {\n  jump b1(s.0)\nb1(t.1: obj lin):\n  return t.1\n}\n".to_string(),
        "entry f\nfn f(s.0: obj) -> obj lin {\n  return s.0\n}\n".to_string(),
        format!("entry f\nfn f(s.0: obj) -> unit {{\n  let u.1: unit = call g(s.0)\n  return u.1\n}}\n{TAKES_LIN}"),
        format!("entry f\nfn f(s.0: obj) -> obj lin {{\n  let t.1: obj lin = call h(s.0)\n  return t.1\n}}\n{GIVES_UNR}"),
        format!("entry f\nfn f(s.0: obj) -> obj lin {{\n  tail call h(s.0)\n}}\n{GIVES_UNR}"),
        "entry f\nfn f(s.0: obj) -> tobj lin {\n  let c.1: tobj lin = closure k(s.0)\n  return c.1\n}\nfn k(a.0: obj lin, b.1: unit) -> tobj lin {\n  return a.0\n}\n".to_string(),
        "entry f\nfn f(s.0: obj) -> unit {\n  let u.1: unit = extern std.FileIn.close(s.0)\n  return u.1\n}\n".to_string(),
        "entry f\nfn f() -> unit {\n  let w.0: evv lin = prim evv_get()\n  let u.1: unit = drop w.0\n  return u.1\n}\n".to_string(),
        format!("{LIN_OPS}entry f\nfn f(x.2: tobj) -> tobj lin {{\n  let t.3: tobj lin = clause L.take(x.2)\n  return t.3\n}}\n"),
    ] {
        assert_eq!(check_scopes(&text), Ok(()), "{text}");
        assert_eq!(check(&text), Ok(()), "{text}");
    }
    // `clause` の印の付いた関数の evidence の引数は、`unr` の送り手から `lin` の受け手へ渡せる
    let text = format!(
        "{LIN_OPS}{ENTRY}internal clause L.take fn g(e.0: cev lin, x.1: tobj lin) -> tobj lin {{\n  return x.1\n}}\n"
    );
    assert_eq!(check_scopes(&text), Ok(()), "{text}");
}

#[test]
fn v2_lets_poly_meet_unr_and_lin_and_constants_meet_any_mark() {
    let text = format!(
        "\
{OPTION}{LIN_OPS}effect Fail {{ never fail(tobj) -> never }}
entry f
fn f(s.0: obj, h.1: obj lin) -> tobj lin {{
  jump b1(s.0, h.1)
b1(p.4: obj poly, q.5: obj poly):
  let u.6: unit = call g(q.5)
  let m.8: tobj lin = clause L.take(#0)
  let v.9: tobj lin = clause L.take(())
  let w.10: tobj lin = clause L.take(&i)
  let r.11: tobj poly = call k(p.4)
  return r.11
}}
fn k(a.0: obj) -> tobj lin {{
  let u.2: unit = drop a.0
  let t.1: tobj = clause Fail.fail(())
  return t.1
}}
{TAKES_LIN}{UNIFORM}"
    );
    assert_eq!(check_scopes(&text), Ok(()));
    // 定数は `lin` の受け手に渡せる。`Option (List FileIn)` の `None` を `lin` の引数に渡す形である
    let constants = format!(
        "{OPTION}entry f\nfn f() -> tobj lin {{\n  jump b1(#0, 1, ())\nb1(a.0: tobj lin, b.1: int lin, c.2: unit lin):\n  return a.0\n}}\n"
    );
    assert_eq!(check(&constants), Ok(()));
}

#[test]
fn the_build_check_rejects_a_con_or_closure_below_the_join_of_its_arguments() {
    let con = |bound: &str| {
        format!(
            "{PAIR}entry f\nfn f(h.0: obj lin, x.1: tobj poly) -> obj lin {{\n  let p.2: obj{bound} = con (,) #0(h.0, x.1)\n  return p.2\n}}\n"
        )
    };
    assert_eq!(check_scopes(&con(" lin")), Ok(()));
    for bound in ["", " poly"] {
        let mark = bound.trim();
        let mark = if mark.is_empty() { "unr" } else { mark };
        assert_eq!(
            check_lowered(&con(bound)),
            Err(format!(
                "`p.2` ({mark}) is bound to a con of `(,)` #0, whose arguments join to lin in `f`"
            ))
        );
    }
    // 定数は `unr` として結ぶ
    let constants = format!(
        "{OPTION}entry f\nfn f() -> tobj {{\n  let o.0: tobj = con Option #1(#0)\n  return o.0\n}}\n"
    );
    assert_eq!(check(&constants), Ok(()));
    let closure = |bound: &str| {
        format!(
            "entry f\nfn f(x.0: tobj poly) -> tobj poly {{\n  let c.1: tobj{bound} = closure k(x.0)\n  return c.1\n}}\nfn k(a.0: tobj poly, b.1: tobj) -> tobj poly {{\n  return a.0\n}}\n"
        )
    };
    assert_eq!(check_scopes(&closure(" poly")), Ok(()));
    assert_eq!(check_scopes(&closure(" lin")), Ok(()));
    assert_eq!(
        check_lowered(&closure("")),
        Err(
            "`c.1` (unr) is bound to a closure of `k`, whose captures join to poly in `f`"
                .to_string()
        )
    );
}

#[test]
fn v2_runs_only_on_jump_and_return_at_the_lowered_level() {
    // box の挿入の前は、境界の段と同じく呼び出しの引数を比べない
    let call = format!(
        "entry f\nfn f(s.0: obj) -> unit {{\n  let u.1: unit = call g(s.0)\n  return u.1\n}}\n{TAKES_LIN}"
    );
    assert_eq!(check_lowered(&call), Ok(()));
    let extern_arg = "entry f\nfn f(s.0: obj) -> unit {\n  let u.1: unit = extern std.FileIn.close(s.0)\n  return u.1\n}\n";
    assert_eq!(check_lowered(extern_arg), Ok(()));
    assert_eq!(
        check_lowered(
            "entry f\nfn f(s.0: obj lin) -> obj {\n  jump b1(s.0)\nb1(t.1: obj):\n  return t.1\n}\n"
        ),
        Err("a jump to b1 passes `s.0` (lin) to `t.1` (unr) in `f`".to_string())
    );
    assert_eq!(
        check_lowered("entry f\nfn f(s.0: obj lin) -> obj {\n  return s.0\n}\n"),
        Err("`s.0` (lin) is returned from a function that returns unr in `f`".to_string())
    );
}

/// 根の基本操作は表の行のとおりに `tobj` を出し入れする。`root_set` は値を消費し、`root_get` の結果は持ち主が手放す。
#[test]
fn root_primitives_move_tobj_values() {
    let text = "entry f\nfn f(x.0: tobj) -> unit {\n  let u.1: unit = prim root_set[0](x.0)\n  let y.2: tobj = prim root_get[0]()\n  decref y.2\n  return u.1\n}\n";
    assert_eq!(check(text), Ok(()));
    assert_eq!(
        rejected_at_both_levels(
            "entry f\nfn f(n.0: int) -> unit {\n  let u.1: unit = prim root_set[0](n.0)\n  return u.1\n}\n"
        ),
        "argument 0 of `prim root_set[0]` is `n.0` (int), but the primitive takes tobj in `f`"
    );
    assert_eq!(
        rejected_at_both_levels(
            "entry f\nfn f() -> unit {\n  let n.0: int = prim root_get[0]()\n  return ()\n}\n"
        ),
        "`n.0` (int) is bound to `prim root_get[0]`, which returns tobj in `f`"
    );
}

// 着地の印 `prompt v`

/// いちばん小さい`prompt$`。印の変数と、印の付いた`apply`の結果を受け取る。verifierは`apply`の直後にその呼び出しを
/// 求める (docs/spec/lir.mdの「着地の印」)。
const PROMPT: &str = "yields fn prompt$state(ev.0: ev lin, x.1: tobj poly) -> tobj poly {\n  let u.2: unit = drop ev.0\n  return x.1\n}\n";

/// `Land`と、そのエントリの関数。着地の印のevidenceを`evidence`で作るテストが、エントリに使う。
const LAND: &str = "\
effect Land { land(unit) -> tobj }
entry entry$main
fn entry$main() -> unit {
  return ()
}
internal clause Land.land fn land$entry(e.0: cev, u.1: unit) -> tobj {
  decref e.0
  return ()
}
";

/// Perceusの前の段の`LAND`。エントリの関数は`decref`を書かない。
fn land_before_perceus() -> String {
    LAND.replace("  decref e.0\n", "")
}

/// 印`ev.2`をエントリとともに`evidence`で作り、`body`を続ける関数`f`。`land`は`LAND`か
/// `land_before_perceus()`。
fn made(land: &str, body: &str, ret: &str) -> String {
    format!(
        "{land}fn f(b.0: tobj, w.1: evv) -> {ret} {{
  let ev.2: ev lin = evidence Land((), w.1) [&land$entry]
{body}}}
"
    )
}

#[test]
fn prompt_marker_is_accepted() {
    let text = format!(
        "{LAND}fn f(b.0: tobj, w.1: evv) -> tobj {{
  let ev.2: ev lin = evidence Land((), w.1) [&land$entry]
  let x.3: tobj = yields apply b.0(()) prompt ev.2
  let r.4: tobj = call prompt$state(ev.2, x.3)
  return r.4
}}
{PROMPT}"
    );
    assert_eq!(check(&text), Ok(()));
}

#[test]
fn prompt_marker_in_tail_position_is_rejected() {
    let text = made(
        &land_before_perceus(),
        "  tail yields apply b.0(()) prompt ev.2\n",
        "tobj",
    );
    assert_eq!(
        check_scopes(&text),
        Err(
            "a tail apply has a prompt marker, but a tail call leaves no frame to land on in `f`"
                .to_string()
        )
    );
}

#[test]
fn prompt_marker_on_a_dead_variable_is_rejected() {
    let text = made(
        &land_before_perceus(),
        "  let x.3: tobj = yields apply b.0(()) prompt ev.2\n  return ()\n",
        "unit",
    );
    assert_eq!(
        check_scopes(&text),
        Err(
            "`ev.2` is the prompt marker of an apply, but it is not used after the call in `f`"
                .to_string()
        )
    );
}

#[test]
fn prompt_marker_on_a_non_ev_variable_is_rejected() {
    let text = "entry f\nfn f(b.0: tobj, ev.1: tobj) -> tobj {\n  let x.2: tobj = yields apply b.0(()) prompt ev.1\n  decref x.2\n  return ev.1\n}\n";
    assert_eq!(
        check_scopes(text),
        Err("`ev.1` is the prompt marker of an apply, but it is tobj, not ev in `f`".to_string())
    );
}

#[test]
fn prompt_marker_on_an_unowned_variable_is_rejected() {
    let text = made(
        LAND,
        "  let u.3: unit = drop ev.2\n  let x.4: tobj = yields apply b.0(()) prompt ev.2\n  let r.5: tobj = call prompt$state(ev.2, x.4)\n  return r.5\n",
        "tobj",
    ) + PROMPT;
    assert_eq!(
        check(&text),
        Err(
            "`ev.2` is the prompt marker of an apply, but it is not owned after the call in `f`"
                .to_string()
        )
    );
}

#[test]
fn prompt_marker_used_only_in_a_sibling_branch_is_rejected() {
    let text = format!(
        "{BOOL}{}fn f(b.0: tobj, w.1: evv, c.2: enum, e.3: obj) -> obj {{
  let ev.4: ev lin = evidence Land((), w.1) [&land$entry]
  switch c.2 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
  let x.5: tobj = yields apply b.0(()) prompt ev.4
  return e.3
b2:
  let u.6: unit = drop ev.4
  return e.3
}}
",
        land_before_perceus()
    );
    assert_eq!(
        check_scopes(&text),
        Err(
            "`ev.4` is the prompt marker of an apply, but it is not used after the call in `f`"
                .to_string()
        )
    );
}

#[test]
fn prompt_marker_passed_only_to_a_jump_is_refused() {
    // 呼び出しの後で印を`jump`だけが使うなら、`apply`の後に`prompt$`の呼び出しが続かないので、verifierが拒む
    let text = format!(
        "{}fn f(b.0: tobj, w.1: evv) -> tobj {{
  let ev.2: ev lin = evidence Land((), w.1) [&land$entry]
  let x.3: tobj = yields apply b.0(()) prompt ev.2
  jump b1(ev.2)
b1(p.4: ev lin):
  let u.5: unit = drop p.4
  return x.3
}}
",
        land_before_perceus()
    );
    assert_eq!(
        check_scopes(&text),
        Err(
            "the apply with the prompt marker `ev.2` is not followed by `prompt$` in `f`"
                .to_string()
        )
    );
}

/// evidence passingの出力の形で書いた`Panic`の`try_panic`と`prompt$`と、何もしない関数`g`。
const TRY_PANIC: &str = "\
effect core.Prelude.Panic { never panicked(obj) -> never }
entry main
fn main() -> unit {
  let c.0: tobj = box 42
  let r.1: tobj = call try_panic(&boom, c.0)
  decref r.1
  return ()
}
fn boom(p.0: unit) -> tobj {
  let m.1: obj = const \"boom\"
  let r.2: tobj = extern core.Prelude.panic(m.1)
  return r.2
}
fn try_panic(f.0: tobj, c.1: tobj) -> tobj {
  let w.2: evv = prim evv_get()
  dup w.2
  let ev.3: ev lin = evidence core.Prelude.Panic(c.1, w.2) [&panicked$entry]
  let w.5: evv = prim evv_enter(w.2, ev.3)
  let u.6: unit = prim evv_set(w.5)
  let x.7: tobj poly = yields apply f.0(()) prompt ev.3
  tail call prompt$state(ev.3, &return$, x.7)
}
clause core.Prelude.Panic.panicked fn panicked$entry(e.0: cev, m.1: obj) -> obj poly {
  decref m.1
  let u.2: unit = prim yield_abort(e.0, &panicked$clause)
  let d.3: obj poly = prim dummy()
  return d.3
}
fn panicked$clause(c.0: tobj) -> tobj {
  return c.0
}
yields fn prompt$state(ev.0: ev lin, ret.1: tobj poly, x.2: tobj poly) -> tobj poly {
  let w.3: evv = prim ev_take_evv(ev.0)
  let u.4: unit = prim evv_set(w.3)
  let s.5: int = prim yield_status(ev.0)
  switch s.5 { 0 -> b1, 1 -> b2, 2 -> b3, _ -> b4 }
b1:
  let st.6: tobj poly = prim ev_last_state(ev.0)
  let u.7: unit = drop ev.0
  tail yields apply ret.1(x.2, st.6)
b2:
  let u.8: unit = drop x.2
  let k.9: tobj poly = prim yield_cont_take()
  let c.10: tobj poly = prim yield_finish()
  let st.11: tobj poly = prim ev_last_state(ev.0)
  let h.13: rev = prim ev_retire(ev.0)
  let k.12: tobj poly = closure resume$state(h.13, ret.1, k.9)
  tail yields apply c.10(k.12, st.11)
b3:
  let u.14: unit = drop ret.1
  let u.15: unit = drop x.2
  let c.16: tobj poly = prim yield_finish()
  let st.17: tobj poly = prim ev_last_state(ev.0)
  let u.18: unit = drop ev.0
  tail yields apply c.16(st.17)
b4:
  let u.19: unit = drop x.2
  let st.20: tobj poly = prim ev_last_state(ev.0)
  let k.21: tobj poly = prim yield_cont_take()
  let h.25: rev = prim ev_retire(ev.0)
  let k.22: tobj poly = closure rewind$state(h.25, ret.1, st.20, k.21)
  let u.23: unit = prim yield_cont_set(k.22)
  let d.24: obj poly = prim dummy()
  return d.24
}
yields fn resume$state(h.0: rev, ret.1: tobj poly, k.2: tobj poly, v.3: tobj poly, s.4: tobj poly) -> tobj poly {
  let e.5: ev lin = prim ev_renew(h.0, s.4)
  decref h.0
  let w.6: evv = prim evv_get()
  let w.7: evv = prim evv_enter(w.6, e.5)
  let u.8: unit = prim evv_set(w.7)
  let x.9: tobj poly = yields apply k.2(v.3) prompt e.5
  tail call prompt$state(e.5, ret.1, x.9)
}
yields fn rewind$state(h.0: rev, ret.1: tobj poly, s.2: tobj poly, k.3: tobj poly, v.4: tobj poly) -> tobj poly {
  tail call resume$state(h.0, ret.1, k.3, v.4, s.2)
}
fn return$(r.0: tobj, s.1: unit) -> tobj {
  return r.0
}
fn g() -> unit {
  return ()
}
";

/// `TRY_PANIC`の印の付いた`apply`と`prompt$`の間に`stmt`を入れる。
fn between_landing_and_prompt(stmt: &str) -> String {
    let apply = "  let x.7: tobj poly = yields apply f.0(()) prompt ev.3\n";
    assert!(TRY_PANIC.contains(apply));
    TRY_PANIC.replace(apply, &format!("{apply}  {stmt}\n"))
}

#[test]
fn a_prompted_apply_followed_by_prompt_is_accepted() {
    assert_eq!(check(TRY_PANIC), Ok(()));
}

#[test]
fn a_call_between_a_prompted_apply_and_prompt_is_refused() {
    let text = between_landing_and_prompt("let z.9: unit = call g()");
    let refused =
        "the apply with the prompt marker `ev.3` is not followed by `prompt$` in `try_panic`";
    assert_eq!(check(&text), Err(refused.to_string()));
    // 複数の値の`let`で束縛した印の付いた`apply`も同じく確かめる。テキストの形は値が1つの`let`を括弧で書けないので、
    // 読んだプログラムの文を置き換える
    let mut program = read(&text);
    let function = program
        .functions
        .iter_mut()
        .find(|function| function.name == "try_panic")
        .expect("`try_panic` is in the program");
    let stmt = function.blocks[0]
        .stmts
        .iter_mut()
        .find(|stmt| matches!(&stmt.kind, StmtKind::Let { rhs: Rhs::Call(call), .. } if call.prompt().is_some()))
        .expect("`try_panic` has a marked apply");
    let StmtKind::Let {
        var,
        rhs: Rhs::Call(call),
    } = stmt.kind.clone()
    else {
        unreachable!()
    };
    stmt.kind = StmtKind::LetMany {
        vars: vec![var],
        call,
    };
    assert_eq!(
        verify(&program).map_err(|error| error.to_string()),
        Err(refused.to_string())
    );
}

#[test]
fn an_extern_row_between_a_prompted_apply_and_prompt_is_refused() {
    let text = between_landing_and_prompt("let z.9: int = extern \"core.Prelude.Num Int.+\"(1, 2)");
    assert_eq!(
        check(&text),
        Err(
            "the apply with the prompt marker `ev.3` is not followed by `prompt$` in `try_panic`"
                .to_string()
        )
    );
}

// yieldの確認までの間

/// yieldしうる`g`を呼ぶ`yields`の関数`f`。`body`は`g`の呼び出しの結果`n.1`の後に続く文で、`f`は`int`を返す
/// (docs/spec/lir.mdの「yieldの確認までの間」)。
fn yield_point(body: &str) -> String {
    format!(
        "entry g\nyields fn g() -> int {{\n  return 1\n}}\nyields fn f(e.8: cev, c.9: tobj poly, s.10: tobj poly) -> int {{\n  let n.1: int = call g()\n{body}}}\n"
    )
}

/// `before`を挟んで`prim yielding()`を確かめ、`slow`で遅い経路を終える`body`。
fn tested(before: &str, slow: &str) -> String {
    format!(
        "{before}  let y.3: int = prim yielding()\n  switch y.3 {{ 0 -> b1, _ -> b2 }}\nb1:\n  return n.1\nb2:\n{slow}"
    )
}

#[test]
fn yield_point_followed_by_its_test_is_accepted() {
    let before = "  decref e.8\n  let u.6: unit = drop c.9\n  let u.7: unit = drop s.10\n  let b.2: tobj = box n.1\n  let m.4: int = unbox b.2\n  decref b.2\n  let q.5: enum = extern \"core.Prelude.Eq Int.==\"(m.4, 1)\n";
    assert_eq!(
        check(&yield_point(&tested(before, "  return n.1\n"))),
        Ok(())
    );
    let without_test = "yields fn h() -> tobj {\n  let n.0: int = call g()\n  let b.1: tobj = box n.0\n  return b.1\n}\n";
    let text = format!("entry g\nyields fn g() -> int {{\n  return 1\n}}\n{without_test}");
    assert_eq!(check(&text), Ok(()));
}

#[test]
fn yield_point_followed_by_a_faulting_row_is_refused() {
    let before = "  let z.2: int = extern \"core.Prelude.Num Int.+\"(n.1, 1)\n";
    assert_eq!(
        check(&yield_point(&tested(before, "  return n.1\n"))),
        Err("`g` may yield, but an unwind point or `prim yield_to`, or a row that reads an address follows it before `prim yielding()` in `f`".to_string())
    );
}

#[test]
fn yield_point_followed_by_a_call_is_refused() {
    let before = "  let z.2: int = call g()\n";
    assert_eq!(
        check(&yield_point(&tested(before, "  return n.1\n"))),
        Err("`g` may yield, but an unwind point or `prim yield_to`, or a row that reads an address follows it before `prim yielding()` in `f`".to_string())
    );
}

#[test]
fn yield_point_followed_by_yield_to_is_refused() {
    let before = "  let u.2: unit = prim yield_to(e.8, c.9, s.10)\n";
    assert_eq!(
        check(&yield_point(&tested(before, "  return n.1\n"))),
        Err("`g` may yield, but an unwind point or `prim yield_to`, or a row that reads an address follows it before `prim yielding()` in `f`".to_string())
    );
}

#[test]
fn yield_point_whose_block_ends_without_a_test_is_refused() {
    let refused =
        "`g` may yield, but its block ends with neither `prim yielding()` nor `return` in `f`";
    assert_eq!(
        check(&yield_point("  jump b1()\nb1:\n  return n.1\n")),
        Err(refused.to_string())
    );
    assert_eq!(
        check(&yield_point("  tail call g()\n")),
        Err(refused.to_string())
    );
}

#[test]
fn yield_point_whose_test_is_not_switched_on_is_refused() {
    let refused = "the `prim yielding()` after `g` is not the last statement of a block that ends with a `switch` on it with the case `0` and a default in `f`";
    let after = "  let y.3: int = prim yielding()\n  let k.4: int = prim yielding()\n  switch y.3 { 0 -> b1, _ -> b2 }\nb1:\n  return n.1\nb2:\n  return n.1\n";
    assert_eq!(check(&yield_point(after)), Err(refused.to_string()));
    let other = "  let y.3: int = prim yielding()\n  switch n.1 { 0 -> b1, _ -> b2 }\nb1:\n  return n.1\nb2:\n  return n.1\n";
    assert_eq!(check(&yield_point(other)), Err(refused.to_string()));
}

#[test]
fn yield_point_whose_slow_path_runs_a_row_is_refused() {
    let refused = "the slow path after `g` runs an unwind point or `prim yield_to`, or a row that reads an address, or does not return in `f`";
    let row = "  let z.2: int = extern \"core.Prelude.Num Int.+\"(n.1, 1)\n  return z.2\n";
    assert_eq!(
        check(&yield_point(&tested("", row))),
        Err(refused.to_string())
    );
    let jump = "  jump b3()\nb3:\n  return n.1\n";
    assert_eq!(
        check(&yield_point(&tested("", jump))),
        Err(refused.to_string())
    );
}

/// 番地を読む行 (`std.Atomic`の`add`、`load`、`store`) は、巻き戻しの地点と同じく窓の3つの位置に置けない。窓の中では
/// `Counter`の語がダミーの`0`でありうるので、速いコードがそれを番地として読むことになるためである
/// (docs/spec/lir.mdの「yieldの確認までの間」)。今のその行は失敗しうる行でもあるので、両方の腕が断る。確認の後の
/// 速い経路では受け入れる。
#[test]
fn a_row_that_reads_an_address_is_refused_in_the_window() {
    let load = "  let a.2: int = extern std.Atomic.load(n.1)\n";
    // 呼び出しと確認の間
    assert_eq!(
        check(&yield_point(&tested(load, "  return n.1\n"))),
        Err("`g` may yield, but an unwind point or `prim yield_to`, or a row that reads an address follows it before `prim yielding()` in `f`".to_string())
    );
    // 確認のない呼び出しの後
    let without_test = "yields fn h() -> int {\n  let n.0: int = call g()\n  let a.1: int = extern std.Atomic.add(1, n.0)\n  return a.1\n}\n";
    assert_eq!(
        check(&format!("entry g\nyields fn g() -> int {{\n  return 1\n}}\n{without_test}")),
        Err("`g` may yield, but an unwind point or `prim yield_to`, or a row that reads an address follows it before `prim yielding()` in `h`".to_string())
    );
    // 遅い経路
    let store = "  let u.2: unit = extern std.Atomic.store(5, n.1)\n  return n.1\n";
    assert_eq!(
        check(&yield_point(&tested("", store))),
        Err("the slow path after `g` runs an unwind point or `prim yield_to`, or a row that reads an address, or does not return in `f`".to_string())
    );
    // 確認の後の速い経路
    let before = "  decref e.8\n  let u.6: unit = drop c.9\n  let u.7: unit = drop s.10\n";
    let fast = format!(
        "{before}  let y.3: int = prim yielding()\n  switch y.3 {{ 0 -> b1, _ -> b2 }}\nb1:\n  let a.4: int = extern std.Atomic.load(n.1)\n  return a.4\nb2:\n  return n.1\n"
    );
    assert_eq!(check(&yield_point(&fast)), Ok(()));
}

/// `std.Arena`の`get`と`set`も番地を読む行で、窓の3つの位置に置けない。どちらも失敗しない行なので、断るのは番地を読む
/// 行の腕だけである。その腕を外すと、このテストが落ちる (docs/spec/lir.mdの「yieldの確認までの間」)。
#[test]
fn a_heap_row_is_refused_in_the_window() {
    let get = "  let a.2: tobj = extern std.Arena.get(n.1)\n  decref a.2\n";
    let set = "  let u.2: unit = extern std.Arena.set(n.1, ())\n";
    for row in [get, set] {
        // 呼び出しと確認の間
        assert_eq!(
            check(&yield_point(&tested(row, "  return n.1\n"))),
            Err("`g` may yield, but an unwind point or `prim yield_to`, or a row that reads an address follows it before `prim yielding()` in `f`".to_string()),
            "{row}"
        );
        // 遅い経路
        assert_eq!(
            check(&yield_point(&tested("", &format!("{row}  return n.1\n")))),
            Err("the slow path after `g` runs an unwind point or `prim yield_to`, or a row that reads an address, or does not return in `f`".to_string()),
            "{row}"
        );
        // 確認の後の速い経路
        let before = "  decref e.8\n  let u.6: unit = drop c.9\n  let u.7: unit = drop s.10\n";
        let fast = format!(
            "{before}  let y.3: int = prim yielding()\n  switch y.3 {{ 0 -> b1, _ -> b2 }}\nb1:\n{row}  return n.1\nb2:\n  return n.1\n"
        );
        assert_eq!(check(&yield_point(&fast)), Ok(()), "{row}");
    }
    // 確認のない呼び出しの後
    let without_test = "yields fn h() -> tobj {\n  let n.0: int = call g()\n  let a.1: tobj = extern std.Arena.get(n.0)\n  return a.1\n}\n";
    assert_eq!(
        check(&format!("entry g\nyields fn g() -> int {{\n  return 1\n}}\n{without_test}")),
        Err("`g` may yield, but an unwind point or `prim yield_to`, or a row that reads an address follows it before `prim yielding()` in `h`".to_string())
    );
}

#[test]
fn yield_point_is_found_for_apply_clause_and_multi_value_let() {
    let row = "  let z.5: int = extern \"core.Prelude.Num Int.+\"(1, 2)\n";
    let refused = |what: &str| {
        Err(format!(
            "{what} may yield, but an unwind point or `prim yield_to`, or a row that reads an address follows it before `prim yielding()` in `f`"
        ))
    };
    let apply = format!(
        "entry f\nyields fn f(b.0: tobj) -> int {{\n  let x.1: tobj = yields apply b.0(())\n{row}  decref x.1\n  return z.5\n}}\n"
    );
    assert_eq!(check(&apply), refused("an apply"));
    let clause = format!(
        "{ASK}entry f\nyields fn f(b.0: tobj) -> int {{\n  let x.1: tobj = clause Ask.ask(b.0)\n{row}  decref x.1\n  return z.5\n}}\n"
    );
    assert_eq!(check(&clause), refused("a clause of `Ask.ask`"));
    let mut program = read(&yield_point(&tested(row, "  return n.1\n")));
    let stmt = &mut program.functions[1].blocks[0].stmts[0];
    let StmtKind::Let {
        var,
        rhs: Rhs::Call(call),
    } = stmt.kind.clone()
    else {
        unreachable!()
    };
    stmt.kind = StmtKind::LetMany {
        vars: vec![var],
        call,
    };
    assert_eq!(
        verify(&program).map_err(|error| error.to_string()),
        refused("`g`")
    );
}

#[test]
fn yield_point_exemptions_are_accepted() {
    let row = "  let z.5: int = extern \"core.Prelude.Num Int.+\"(1, 2)\n  return z.5\n";
    let plain = format!(
        "entry g\nyields fn g() -> int {{\n  return 1\n}}\nfn f() -> int {{\n  let n.1: int = call g()\n{row}}}\n"
    );
    assert_eq!(check(&plain), Ok(()));
    let parent = par(
        "a.0: tobj, b.1: tobj",
        "let t.2: obj = par (,) #0(a.0, b.1)",
        "  let z.5: int = extern \"core.Prelude.Num Int.+\"(1, 2)\n  return t.2\n",
    )
    .replace("fn f(", "yields fn f(");
    assert_eq!(check(&parent), Ok(()));
    assert_eq!(check(TRY_PANIC), Ok(()));
}

#[test]
fn yield_point_is_checked_at_every_level() {
    let program = |before: &str| {
        format!(
            "entry g\nyields fn g() -> int {{\n  return 1\n}}\nyields fn f() -> int {{\n  let n.1: int = call g()\n{before}  let y.3: int = prim yielding()\n  switch y.3 {{ 0 -> b1, _ -> b2 }}\nb1:\n  return n.1\nb2:\n  return n.1\n}}\n"
        )
    };
    let accepted = program("");
    let refused = program("  let z.2: int = extern \"core.Prelude.Num Int.+\"(n.1, 1)\n");
    let message = "`g` may yield, but an unwind point or `prim yield_to`, or a row that reads an address follows it before `prim yielding()` in `f`";
    type Level = fn(&str) -> Result<(), String>;
    let levels: [Level; 5] = [
        check,
        check_scopes,
        check_lowered,
        |text| verify_flattened(&read(text)).map_err(|error| error.to_string()),
        |text| verify_borrowed(&read(text)).map_err(|error| error.to_string()),
    ];
    for level in levels {
        assert_eq!(level(&accepted), Ok(()));
        assert_eq!(level(&refused), Err(message.to_string()));
    }
}

#[test]
fn yield_point_switch_must_have_exactly_the_case_zero_and_a_default() {
    let refused = "the `prim yielding()` after `g` is not the last statement of a block that ends with a `switch` on it with the case `0` and a default in `f`";
    let extra = "  let y.3: int = prim yielding()\n  switch y.3 { 0 -> b1, 1 -> b2, _ -> b3 }\nb1:\n  return n.1\nb2:\n  return n.1\nb3:\n  return n.1\n";
    assert_eq!(check(&yield_point(extra)), Err(refused.to_string()));
    let no_default = "  let y.3: int = prim yielding()\n  switch y.3 { 0 -> b1, 1 -> b2 }\nb1:\n  return n.1\nb2:\n  return n.1\n";
    assert_eq!(check(&yield_point(no_default)), Err(refused.to_string()));
}

// 着地が入る関数

/// `TRY_PANIC`の`prompt$`の`from`を`to`に替える。
fn prompt_changed(from: &str, to: &str) -> String {
    assert!(TRY_PANIC.contains(from));
    TRY_PANIC.replace(from, to)
}

/// 印の`apply`の後に、引数`params`と本体`body`の`prompt$`を呼ぶ関数`f`。`f`は`params`を受け、そのまま
/// `prompt$`に渡す (`args`)。
fn landing_on(params: &str, args: &str, body: &str) -> String {
    // 変数の番号は関数ごとに最初に現れた順に振る。`params`の変数の分だけ後ろへずれる
    let ev = 2 + params.matches(':').count();
    let (x, r) = (ev + 1, ev + 2);
    format!(
        "{LAND}fn f(b.0: tobj, w.1: evv{params}) -> tobj {{
  let ev.{ev}: ev lin = evidence Land((), w.1) [&land$entry]
  let x.{x}: tobj = yields apply b.0(()) prompt ev.{ev}
  let r.{r}: tobj = call prompt$state(ev.{ev}, x.{x}{args})
  return r.{r}
}}
yields fn prompt$state(ev.0: ev lin, x.1: tobj poly{params}) -> tobj poly {{
{body}}}
fn g() -> unit {{
  return ()
}}
"
    )
}

fn crossing_before_finish(function: &str) -> Result<(), String> {
    Err(format!(
        "`prompt$` is entered at the apply with the prompt marker `ev.3`, but it runs an unwind point or `prim yield_to`, or a row that reads an address before `prim yield_finish` in `{function}`"
    ))
}

#[test]
fn a_landing_enters_a_function_that_finishes_first() {
    assert_eq!(check(TRY_PANIC), Ok(()));
    // 状態を読まずに`yield_finish`を走らせれば、その後は呼び出しも走らせてよい
    let finishes = "  let c.2: tobj poly = prim yield_finish()\n  let u.3: unit = call g()\n  let u.4: unit = drop c.2\n  let u.5: unit = drop ev.0\n  return x.1\n";
    assert_eq!(check(&landing_on("", "", finishes)), Ok(()));
    let returns = "  let u.5: unit = drop ev.0\n  return x.1\n";
    assert_eq!(check(&landing_on("", "", returns)), Ok(()));
    // 状態`0`の行き先は再開の道で、yieldも中断も飛んでいないので、規則に関わらない
    let ret = "  let st.6: tobj poly = prim ev_last_state(ev.0)\n";
    let on_zero = prompt_changed(ret, &format!("  let z.30: unit = call g()\n{ret}"));
    assert_eq!(check(&on_zero), Ok(()));
}

#[test]
fn a_landing_enters_a_function_that_returns_in_flight_only_when_it_is_marked_yields() {
    let call = "  tail call prompt$state(ev.3, &return$, x.7)\n";
    assert!(TRY_PANIC.contains(call));
    let probe = TRY_PANIC
        .replace("fn try_panic", "yields fn try_panic")
        .replace(
            call,
            "  let r.8: tobj poly = call prompt$state(ev.3, &return$, x.7)
  let m.9: obj = const \"boom\"
  let z.10: tobj = extern core.Prelude.panic(m.9)
  decref z.10
  return r.8
",
        );
    // 印があれば、`prompt$`の呼び出しはyieldしうる呼び出しで、窓の規則がその後の行を拒む
    assert_eq!(
        check(&probe),
        Err("`prompt$state` may yield, but an unwind point or `prim yield_to`, or a row that reads an address follows it before `prim yielding()` in `try_panic`".to_string())
    );
    let unmarked = probe.replace("yields fn prompt$", "fn prompt$");
    assert_eq!(
        check(&unmarked),
        Err("`prompt$` is entered at the apply with the prompt marker `ev.3`, but a path of it returns without `prim yield_finish`, and it is not marked `yields` in `try_panic`".to_string())
    );
    // どの道も`yield_finish`を走らせる相手は、yieldを飛ばしたまま戻らないので、印が要らない
    let finishes = "  let c.2: tobj poly = prim yield_finish()\n  let u.3: unit = drop c.2\n  let u.4: unit = drop ev.0\n  return x.1\n";
    let finishing = landing_on("", "", finishes).replace("yields fn prompt$", "fn prompt$");
    assert_eq!(check(&finishing), Ok(()));
}

#[test]
fn a_landing_enters_a_call_before_the_status_is_refused() {
    let status = "  let s.5: int = prim yield_status(ev.0)\n";
    let text = prompt_changed(status, &format!("  let z.30: unit = call g()\n{status}"));
    assert_eq!(check(&text), crossing_before_finish("try_panic"));
}

#[test]
fn a_landing_enters_a_row_before_yield_finish_is_refused() {
    let drop = "  let u.8: unit = drop x.2\n";
    let text = prompt_changed(
        drop,
        &format!("{drop}  let z.30: int = extern \"core.Prelude.Num Int.+\"(1, 2)\n"),
    );
    assert_eq!(check(&text), crossing_before_finish("try_panic"));
}

/// 番地を読む行は着地から`yield_finish`までの間に置けない (docs/spec/lir.mdの「着地の印」)。今のその行は失敗しうる行でも
/// あるので、巻き戻しの地点の腕と番地を読む行の腕の両方がこれを断る。失敗しない別の行は断らない。
#[test]
fn a_landing_enters_a_row_that_reads_an_address_before_yield_finish_is_refused() {
    let drop = "  let u.8: unit = drop x.2\n";
    let text = prompt_changed(
        drop,
        &format!("{drop}  let z.30: int = extern std.Atomic.load(7)\n"),
    );
    assert_eq!(check(&text), crossing_before_finish("try_panic"));
    // 失敗しない`std.Arena.get`は、番地を読む行の腕だけが断る
    let get = prompt_changed(
        drop,
        &format!("{drop}  let z.30: tobj = extern std.Arena.get(7)\n  decref z.30\n"),
    );
    assert_eq!(check(&get), crossing_before_finish("try_panic"));
    let other = prompt_changed(
        drop,
        &format!("{drop}  let z.30: enum = extern \"core.Prelude.Eq Int.==\"(1, 2)\n"),
    );
    assert_eq!(check(&other), Ok(()));
}

#[test]
fn a_landing_enters_yield_to_on_the_default_path_is_refused() {
    let body = "  let s.5: int = prim yield_status(ev.0)
  switch s.5 { 0 -> b1, _ -> b2 }
b1:
  decref e.2
  decref c.3
  decref k.4
  let u.6: unit = drop ev.0
  return x.1
b2:
  let u.7: unit = prim yield_to(e.2, c.3, k.4)
  let u.8: unit = drop ev.0
  return x.1
";
    let text = landing_on(", e.2: cev, c.3: tobj, k.4: tobj", ", e.2, c.3, k.4", body);
    assert_eq!(
        check(&text),
        Err("`prompt$` is entered at the apply with the prompt marker `ev.5`, but it runs an unwind point or `prim yield_to`, or a row that reads an address before `prim yield_finish` in `f`".to_string())
    );
}

#[test]
fn a_landing_enters_a_path_that_neither_finishes_nor_returns_is_refused() {
    let body = "  let s.2: int = prim yield_status(ev.0)
  switch s.2 { 0 -> b1, _ -> b2 }
b1:
  let u.3: unit = drop ev.0
  return x.1
b2:
  let u.4: unit = drop ev.0
  jump b3()
b3:
  return x.1
";
    let open = Err("`prompt$` is entered at the apply with the prompt marker `ev.2`, but a path of it neither runs `prim yield_finish` nor returns in `f`".to_string());
    assert_eq!(check(&landing_on("", "", body)), open);
    // 状態の読み出しがエントリのブロックの最後の文でなければ、エントリのブロック自身が終えなければならない
    let not_last = "  let s.2: int = prim yield_status(ev.0)
  let u.3: unit = drop ev.0
  switch s.2 { 0 -> b1, _ -> b2 }
b1:
  return x.1
b2:
  return x.1
";
    assert_eq!(check(&landing_on("", "", not_last)), open);
}

#[test]
fn a_landing_enters_a_bad_function_at_every_level() {
    let bad = "  let s.2: int = prim yield_status(ev.0)
  switch s.2 { 0 -> b1, _ -> b2 }
b1:
  let u.3: unit = drop ev.0
  return x.1
b2:
  let u.4: unit = call g()
  let u.5: unit = drop ev.0
  return x.1
";
    let message = "`prompt$` is entered at the apply with the prompt marker `ev.2`, but it runs an unwind point or `prim yield_to`, or a row that reads an address before `prim yield_finish` in `f`";
    let before_perceus = |body: &str| landing_on("", "", body).replace("  decref e.0\n", "");
    let good = bad.replace("  let u.4: unit = call g()\n", "");
    type Level = fn(&str) -> Result<(), String>;
    let levels: [Level; 4] = [
        check_scopes,
        check_lowered,
        |text| verify_flattened(&read(text)).map_err(|error| error.to_string()),
        |text| verify_borrowed(&read(text)).map_err(|error| error.to_string()),
    ];
    for level in levels {
        assert_eq!(level(&before_perceus(&good)), Ok(()));
        assert_eq!(level(&before_perceus(bad)), Err(message.to_string()));
    }
}

#[test]
fn a_landing_enters_a_status_of_another_evidence_is_refused() {
    // 2つ目の引数の状態を読むのはただの読み出しなので、エントリのブロックが自分で終えなければならず、その`switch`を拒む
    let body = "  let s.3: int = prim yield_status(d.2)
  switch s.3 { 0 -> b1, _ -> b2 }
b1:
  let u.4: unit = drop d.2
  let u.5: unit = drop ev.0
  return x.1
b2:
  let u.6: unit = drop d.2
  let u.7: unit = drop ev.0
  return x.1
";
    assert_eq!(
        check(&landing_on(", d.2: ev lin", ", d.2", body)),
        Err("`prompt$` is entered at the apply with the prompt marker `ev.3`, but a path of it neither runs `prim yield_finish` nor returns in `f`".to_string())
    );
    // 最初の引数の状態なら、同じ本体を受ける
    let first = body.replace("yield_status(d.2)", "yield_status(ev.0)");
    assert_eq!(check(&landing_on(", d.2: ev lin", ", d.2", &first)), Ok(()));
}

const P2: &str = "layout P { P(obj, obj) }\n";

/// `x`を分解してtoken `r`にし、`c`で分かれた行き先のb1とb2で、それぞれ`left`と`right`が使う
/// (docs/spec/lir.mdの「verifier」)。
fn token_paths(left: &str, right: &str) -> String {
    format!(
        "{BOOL}{P2}entry f
fn f(x.0: obj, c.1: enum) -> obj {{
  unpack x.0 P #0(a.2: obj, b.3: obj)
  let r.4: token = release x.0 P #0(a.2, b.3)
  switch c.1 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
{left}b2:
{right}}}
"
    )
}

const REBUILT: &str = "  let d.5: obj = con P #0(=a.2, b.3) reuse r.4 in place\n  return d.5\n";
const DROPPED: &str = "  drop_token r.4\n  let d.6: obj = con P #0(a.2, b.3)\n  return d.6\n";

#[test]
fn a_token_used_on_every_path_verifies() {
    assert_eq!(check(&token_paths(REBUILT, DROPPED)), Ok(()));
}

#[test]
fn token_instructions_are_rejected_before_perceus() {
    let text = token_paths(REBUILT, DROPPED);
    assert_eq!(
        check_scopes(&text),
        Err("`x.0` is released with its fields before Perceus in `f`".to_string())
    );
    assert_eq!(
        check_lowered(&text),
        Err("`x.0` is released with its fields before Perceus in `f`".to_string())
    );
}

#[test]
fn a_token_used_twice_is_rejected() {
    let left = "  let d.5: obj = con P #0(a.2, b.3) reuse r.4\n  drop_token r.4\n  return d.5\n";
    assert_eq!(
        check(&token_paths(left, DROPPED)),
        Err("the token `r.4` is used twice in `f`".to_string())
    );
}

#[test]
fn a_token_unused_on_a_path_is_rejected() {
    let right = "  let d.6: obj = con P #0(a.2, b.3)\n  return d.6\n";
    assert_eq!(
        check(&token_paths(REBUILT, right)),
        Err("the token `r.4` is still live at a return in `f`".to_string())
    );
}

#[test]
fn a_token_passed_to_a_call_is_rejected() {
    let right = "  let z.6: obj = call g(r.4)\n  drop_token r.4\n  decref z.6\n  let d.7: obj = con P #0(a.2, b.3)\n  return d.7\n";
    let text = format!("{}{IDENTITY}", token_paths(REBUILT, right));
    assert_eq!(
        check(&text),
        Err("the token `r.4` is used as a value in `f`".to_string())
    );
}

#[test]
fn a_token_passed_to_a_jump_is_rejected() {
    let text = format!(
        "{P2}entry f
fn f(x.0: obj) -> obj {{
  unpack x.0 P #0(a.1: obj, b.2: obj)
  let r.3: token = release x.0 P #0(a.1, b.2)
  jump b1(r.3)
b1(t.4: obj):
  let d.5: obj = con P #0(a.1, b.2)
  return d.5
}}
"
    );
    assert_eq!(
        check(&text),
        Err("the token `r.3` is used as a value in `f`".to_string())
    );
}

#[test]
fn a_token_live_at_a_jump_is_rejected() {
    let text = format!(
        "{P2}entry f
fn f(x.0: obj) -> obj {{
  unpack x.0 P #0(a.1: obj, b.2: obj)
  let r.3: token = release x.0 P #0(a.1, b.2)
  jump b1()
b1:
  let d.4: obj = con P #0(a.1, b.2) reuse r.3
  return d.4
}}
"
    );
    assert_eq!(
        check(&text),
        Err("the token `r.3` is still live at a jump to b1 in `f`".to_string())
    );
}

#[test]
fn a_token_live_at_a_tail_call_is_rejected() {
    let right = "  decref b.3\n  tail call g(a.2)\n";
    let text = format!("{}{IDENTITY}", token_paths(REBUILT, right));
    assert_eq!(
        check(&text),
        Err("the token `r.4` is still live at a tail call in `f`".to_string())
    );
}

/// 経路に残るtokenが2つあれば、番号の小さい方を名指す。
#[test]
fn the_first_live_token_is_named() {
    let text = format!(
        "{P2}entry f
fn f(x.0: obj, y.1: obj) -> obj {{
  unpack x.0 P #0(a.2: obj, b.3: obj)
  let r.4: token = release x.0 P #0(a.2, b.3)
  unpack y.1 P #0(c.5: obj, e.6: obj)
  let s.7: token = release y.1 P #0(c.5, e.6)
  decref c.5
  decref e.6
  let d.8: obj = con P #0(a.2, b.3) reuse s.7
  return d.8
}}
"
    );
    assert_eq!(
        check(&text),
        Err("the token `r.4` is still live at a return in `f`".to_string())
    );
    let kept = text.replace("reuse s.7", "reuse r.4");
    assert_eq!(
        check(&kept),
        Err("the token `s.7` is still live at a return in `f`".to_string())
    );
}

/// 片方の行き先でだけtokenを使い、両方が同じブロックへ合流する。
#[test]
fn a_token_left_on_one_branch_is_rejected_at_its_jump() {
    let left = "  let d.5: obj = con P #0(a.2, b.3) reuse r.4\n  jump b3(d.5)\n";
    let right =
        "  let d.6: obj = con P #0(a.2, b.3)\n  jump b3(d.6)\nb3(e.7: obj):\n  return e.7\n";
    assert_eq!(
        check(&token_paths(left, right)),
        Err("the token `r.4` is still live at a jump to b3 in `f`".to_string())
    );
}

#[test]
fn a_returned_token_is_rejected() {
    let right = "  decref a.2\n  decref b.3\n  return r.4\n";
    assert_eq!(
        check(&token_paths(REBUILT, right)),
        Err("the token `r.4` is used as a value in `f`".to_string())
    );
}

#[test]
fn a_captured_token_is_rejected() {
    let right = "  let k.6: tobj = closure h(r.4)\n  drop_token r.4\n  decref k.6\n  let d.7: obj = con P #0(a.2, b.3)\n  return d.7\n";
    let h = "fn h(s.0: obj, t.1: obj) -> obj {\n  decref t.1\n  return s.0\n}\n";
    let text = format!("{}{h}", token_paths(REBUILT, right));
    assert_eq!(
        check(&text),
        Err("the token `r.4` is used as a value in `f`".to_string())
    );
}

/// `x` を token にし、`g` の呼び出しをまたいで `con` が使う。`yields` は呼ぶ側と呼ばれる側の両方の印である。
fn token_across_call(yields: &str) -> String {
    format!(
        "{P2}entry g\n{yields}fn g(s.0: obj) -> obj {{
  return s.0
}}
{yields}fn f(x.0: obj) -> obj {{
  unpack x.0 P #0(a.1: obj, b.2: obj)
  let r.3: token = release x.0 P #0(a.1, b.2)
  let z.4: obj = call g(a.1)
  let d.5: obj = con P #0(z.4, b.2) reuse r.3
  return d.5
}}
"
    )
}

#[test]
fn a_token_live_across_a_yielding_call_is_rejected() {
    assert_eq!(
        check(&token_across_call("yields ")),
        Err("the token `r.3` is live after `g`, which may yield in `f`".to_string())
    );
}

#[test]
fn a_token_may_cross_a_non_yielding_call() {
    assert_eq!(check(&token_across_call("")), Ok(()));
}

#[test]
fn a_con_of_another_size_is_rejected() {
    let left = "  let d.5: obj = con Q #0(a.2, b.3, 1) reuse r.4\n  return d.5\n";
    let text = format!(
        "layout Q {{ Q(obj, obj, int) }}\n{}",
        token_paths(left, DROPPED)
    );
    assert_eq!(
        check(&text),
        Err("a con of `Q` #0 has 3 words, but the token `r.4` holds 2 words in `f`".to_string())
    );
}

#[test]
fn in_place_needs_the_same_constructor() {
    let left = "  let d.5: obj = con Q #0(a.2, b.3) reuse r.4 in place\n  return d.5\n";
    let text = format!("layout Q {{ Q(obj, obj) }}\n{}", token_paths(left, DROPPED));
    assert_eq!(
        check(&text),
        Err(
            "a con of `Q` #0 rebuilds the token `r.4` in place, but the token comes from `P` #0 in `f`"
                .to_string()
        )
    );
}

#[test]
fn in_place_needs_the_lin_condition() {
    let text = format!(
        "{P2}entry f
fn f(x.0: obj lin) -> obj {{
  unpack x.0 P #0(a.1: obj, b.2: obj)
  let r.3: token = release x.0 P #0(a.1, b.2)
  let d.4: obj poly = con P #0(b.2, a.1) reuse r.3 in place
  return d.4
}}
"
    );
    assert_eq!(
        check(&text),
        Err(
            "a con of `P` #0 rebuilds the token `r.3` in place, but `x.0` is lin and `d.4` is poly in `f`"
                .to_string()
        )
    );
}

/// `unit`の変数は定数`()`で、`tobj`のフィールドの語ではない。書かなければ箱に元の語が残り、新しい箱が数えていない参照を
/// 持つ (docs/spec/lir.mdの「値の表現」)。
#[test]
fn a_skip_of_a_unit_variable_over_a_tobj_field_is_rejected() {
    let text = "\
layout V { V(tobj, tobj) }
entry f
fn f(x.0: obj) -> obj {
  unpack x.0 V #0(u.1: unit, m.2: tobj)
  let r.3: token = release x.0 V #0(_, m.2)
  let d.4: obj = con V #0(=u.1, =m.2) reuse r.3 in place
  return d.4
}
";
    assert_eq!(
        check(text),
        Err(
            "argument 0 of a con of `V` #0 is skipped, but `u.1` is not at the same position in the box of the token `r.3` in `f`"
                .to_string()
        )
    );
    assert_eq!(check(&text.replace("(=u.1, =m.2)", "(u.1, =m.2)")), Ok(()));
}

#[test]
fn a_skip_at_another_position_is_rejected() {
    let left = "  let d.5: obj = con P #0(=b.3, a.2) reuse r.4 in place\n  return d.5\n";
    assert_eq!(
        check(&token_paths(left, DROPPED)),
        Err(
            "argument 0 of a con of `P` #0 is skipped, but `b.3` is not at the same position in the box of the token `r.4` in `f`"
                .to_string()
        )
    );
}

/// 名前のない `release` は、その道で `x` の構築子が分かっていなければならない。違う構築子で手放すと、fast mode は
/// 子を違う形で手放し、記憶がおかしくなる (docs/spec/lir.md の「verifier」)。
#[test]
fn a_token_release_of_an_unknown_constructor_is_rejected() {
    let text = format!(
        "{P2}entry f
fn f(x.0: obj, y.1: obj) -> obj {{
  dup y.1
  let r.2: token = release x.0 P #0(_, _)
  let d.3: obj = con P #0(y.1, y.1) reuse r.2
  return d.3
}}
"
    );
    assert_eq!(
        check(&text),
        Err(
            "`x.0` is released as `P` #0, but its constructor is not known on this path in `f`"
                .to_string()
        )
    );
}

/// `x` を、`c` で分かれた行き先の b1 と b2 で `left` と `right` が分解し、合流する b3 で token にする。
fn token_after_join(left: &str, right: &str) -> String {
    format!(
        "{BOOL}{P2}entry f
fn f(x.0: obj, y.1: obj, c.2: enum) -> obj {{
  switch c.2 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
{left}  jump b3()
b2:
{right}  jump b3()
b3:
  dup y.1
  let r.7: token = release x.0 P #0(_, _)
  let d.8: obj = con P #0(y.1, y.1) reuse r.7
  return d.8
}}
"
    )
}

#[test]
fn a_token_release_known_through_a_join_verifies() {
    let left = "  unpack x.0 P #0(a.3: obj, b.4: obj)\n";
    let right = "  unpack x.0 P #0(a.5: obj, b.6: obj)\n";
    assert_eq!(check(&token_after_join(left, right)), Ok(()));
}

/// 合流するブロックで分かっている構築子は、入るすべての道で分かっているものだけである。
#[test]
fn a_token_release_known_on_one_incoming_path_is_rejected() {
    let left = "  unpack x.0 P #0(a.3: obj, b.4: obj)\n";
    assert_eq!(
        check(&token_after_join(left, "")),
        Err(
            "`x.0` is released as `P` #0, but its constructor is not known on this path in `f`"
                .to_string()
        )
    );
}

/// 入る道が違う構築子を知っていれば、合流するブロックではどちらも分かっていない。
#[test]
fn a_token_release_known_as_different_constructors_is_rejected() {
    let text = "layout Q { Q(obj, obj), R(obj, obj) }
entry f
fn f(x.0: obj, y.1: obj) -> obj {
  switch x.0 Q { #0(a.3: obj, b.4: obj) -> b1, #1(a.5: obj, b.6: obj) -> b2 }
b1:
  jump b3()
b2:
  jump b3()
b3:
  dup y.1
  let r.7: token = release x.0 Q #0(_, _)
  let d.8: obj = con Q #0(y.1, y.1) reuse r.7
  return d.8
}
";
    assert_eq!(
        check(text),
        Err(
            "`x.0` is released as `Q` #0, but its constructor is not known on this path in `f`"
                .to_string()
        )
    );
}

/// タグの行き先は、scrutineeの構築子を知った状態で始まる。行き先でtokenだけを返す`release`は通る。
#[test]
fn a_token_release_in_a_tag_case_is_accepted() {
    let text = "layout Q { Q(obj, obj), R(obj, obj) }
entry f
fn f(x.0: obj, y.1: obj) -> obj {
  switch x.0 Q { #0(a.3: obj, b.4: obj) -> b1, #1(a.5: obj, b.6: obj) -> b2 }
b1:
  dup y.1
  let r.7: token = release x.0 Q #0(_, _)
  let d.8: obj = con Q #1(y.1, y.1) reuse r.7
  return d.8
b2:
  decref y.1
  return x.0
}
";
    assert_eq!(check(text), Ok(()));
}

/// エントリの段でも、`tobj` でない行の位置には同じ Repr だけが渡せる。`core.Prelude.++` の引数は `obj` である。
#[test]
fn an_int_argument_for_an_obj_extern_parameter_is_rejected_at_the_entry_level() {
    let text = "entry f
fn f(n.0: int, s.1: obj) -> obj {
  let t.2: obj = extern core.Prelude.++(n.0, s.1)
  return t.2
}
";
    assert_eq!(
        check_lowered(text),
        Err(
            "argument 0 of `core.Prelude.++` is `n.0` (int), but the extern takes obj in `f`"
                .to_string()
        )
    );
}

/// 一様な位置の始まりは、関数の引数の数を超えない。
#[test]
fn a_split_is_not_past_the_end_of_the_parameters() {
    assert_eq!(
        check_lowered(
            "entry r\ninternal uniform from 2 fn r(x.0: tobj) -> tobj {\n  return x.0\n}\n"
        ),
        Err("uniform from 2 is past the end of the 1 parameters in `r`".to_string())
    );
}

// 構造体

const VEC3: &str = "layout Vec3 { Vec3(float, float, float) }\n";

/// エントリの段と box の挿入の後の段は構造体の変数を受ける。印だけが違う形どうしは互換である
/// (docs/spec/lir.md の「verifier」)。
#[test]
fn the_lowered_and_scopes_stages_accept_structs() {
    let text = format!(
        "{PAIR}{VEC3}entry f
fn f(v.0: Vec3{{float, float, float}}, s.1: obj) -> (,){{Vec3{{float, float, float}}, obj poly}} {{
  unpack v.0 Vec3 #0(x.2: float, y.3: float, z.4: float)
  let w.5: Vec3{{float, float, float}} = con Vec3 #0(z.4, y.3, x.2)
  let p.6: (,){{Vec3{{float, float, float}}, obj}} = con (,) #0(w.5, s.1)
  let q.7: (,){{Vec3{{float, float, float}}, obj poly}} = call g(p.6)
  return q.7
}}
fn g(p.0: (,){{Vec3{{float, float, float}}, obj poly}}) -> (,){{Vec3{{float, float, float}}, obj}} {{
  jump b1(p.0)
b1(q.1: (,){{Vec3{{float, float, float}}, obj}}):
  return q.1
}}
"
    );
    assert_eq!(check_lowered(&text), Ok(()));
    assert_eq!(check_scopes(&text), Ok(()));
    // 骨組みの違う形は互換でない
    let float = text.replace(
        "b1(q.1: (,){Vec3{float, float, float}, obj}):",
        "b1(q.1: (,){Vec3{float, float, float}, tobj}):",
    );
    assert_eq!(
        check_lowered(&float),
        Err(
            "a jump to b1 passes `p.0` ((,){Vec3{float, float, float}, obj poly}) to `q.1` ((,){Vec3{float, float, float}, tobj}) in `g`"
                .to_string()
        )
    );
}

/// 構造体の`unpack`のフィールドの印は、葉ごとに、形の葉の印と値の印の小さいほう以上である。入れ子の構造体では、フィールドの
/// 変数の形の葉を比べる(docs/spec/lir.mdの「Kind の印の検査」)。
#[test]
fn a_struct_unpack_field_keeps_the_mark_of_the_shape() {
    let text = |value: &str, field: &str| {
        format!(
            "{PAIR}entry f
fn f(p.0: (,){{obj poly, int}}{value}) -> int {{
  unpack p.0 (,) #0(a.1: obj{field}, b.2: int)
  return b.2
}}
"
        )
    };
    assert_eq!(check_lowered(&text(" poly", " poly")), Ok(()));
    assert_eq!(check_lowered(&text(" poly", " lin")), Ok(()));
    assert_eq!(check_lowered(&text("", "")), Ok(()));
    assert_eq!(
        check_lowered(&text(" poly", "")),
        Err("field 0 of `(,)` #0 is `a.1` (unr), but the struct has poly in `f`".to_string())
    );
    // フィールドの変数の印`poly`はフィールドの印に等しいが、内側の葉は`unr`で、値の葉は`poly`である
    let nested = |leaf: &str| {
        format!(
            "{PAIR}entry f
fn f(p.0: (,){{(,){{obj poly, int}} poly, int}} poly) -> int {{
  unpack p.0 (,) #0(q.1: (,){{obj{leaf}, int}} poly, b.2: int)
  return b.2
}}
"
        )
    };
    assert_eq!(check_lowered(&nested(" poly")), Ok(()));
    assert_eq!(
        check_lowered(&nested("")),
        Err("field 0 of `(,)` #0 is `q.1` (unr), but the struct has poly in `f`".to_string())
    );
}

/// 構造体の箱は配置の`con`と同じ形のヒープの物体なので、`box`の束縛は`obj`か、束縛の位置で箱を受ける`tobj`である。
/// `unbox`は`obj`からも`tobj`からも構造体を取り出す(docs/spec/lir.mdの「値の表現」)。
#[test]
fn a_struct_box_is_obj() {
    let text = |boxed: &str, from: &str| {
        format!(
            "{VEC3}entry f
fn f(v.0: Vec3{{float, float, float}}, t.1: {from}) -> Vec3{{float, float, float}} {{
  let b.2: {boxed} = box v.0
  let u.3: Vec3{{float, float, float}} = unbox t.1
  return u.3
}}
"
        )
    };
    assert_eq!(check_scopes(&text("obj", "obj")), Ok(()));
    assert_eq!(check_scopes(&text("obj", "tobj")), Ok(()));
    assert_eq!(check_scopes(&text("tobj", "obj")), Ok(()));
    assert_eq!(
        check_scopes(&text("int", "obj")),
        Err("`b.2` (int) is bound to a box of a struct, which is obj in `f`".to_string())
    );
}

fn check_flattened(text: &str) -> Result<(), String> {
    verify_flattened(&read(text)).map_err(|error| error.to_string())
}

/// 開いた後の段では、変数にも関数の結果にも構造体は残らない。Perceus の後の段も開いた後である
/// (docs/spec/lir.md の「verifier」)。
#[test]
fn a_struct_after_flatten_is_rejected() {
    let param = format!(
        "{VEC3}entry f
fn f(v.0: Vec3{{float, float, float}}) -> float {{
  unpack v.0 Vec3 #0(x.1: float, y.2: float, z.3: float)
  return x.1
}}
"
    );
    assert_eq!(check_scopes(&param), Ok(()));
    let error = Err(
        "`v.0` is Vec3{float, float, float}, but no struct remains after flatten in `f`"
            .to_string(),
    );
    assert_eq!(check_flattened(&param), error);
    assert_eq!(check(&param), error);
    let ret = format!(
        "{VEC3}entry f
fn f(x.0: float) -> Vec3{{float, float, float}} {{
  let v.1: Vec3{{float, float, float}} = con Vec3 #0(x.0, x.0, x.0)
  return v.1
}}
"
    );
    assert_eq!(check_scopes(&ret), Ok(()));
    assert_eq!(
        check_flattened(&ret),
        Err(
            "the function returns Vec3{float, float, float}, but no struct remains after flatten in `f`"
                .to_string()
        )
    );
}

/// 複数の値の `return` は、関数の結果の並びと長さが同じである。複数の値の命令は開いた後の段だけに現れる
/// (docs/spec/lir.md の「verifier」)。
#[test]
fn a_return_list_of_the_wrong_length_is_rejected() {
    let text = |returned: &str| {
        format!(
            "entry g
fn g(x.0: float) -> (float, float) {{
  return (x.0, x.0)
}}
fn f(x.0: float) -> (float, float) {{
  let (a.1: float, b.2: float) = call g(x.0)
  let c.3: float = extern \"core.Prelude.Num Float.+\"(a.1, b.2)
  return {returned}
}}
"
        )
    };
    assert_eq!(check_flattened(&text("(c.3, a.1)")), Ok(()));
    assert_eq!(
        check_flattened(&text("(c.3, a.1, b.2)")),
        Err("a return gives 3 values, but the function returns (float, float) in `f`".to_string())
    );
    assert_eq!(
        check_flattened(&text("c.3")),
        Err("a return gives 1 values, but the function returns (float, float) in `f`".to_string())
    );
    // 開くパスより前の段は、複数の値を返す関数を拒む
    assert_eq!(
        check_scopes(&text("(c.3, a.1)")),
        Err("the function returns (float, float) before flatten in `g`".to_string())
    );
}

/// 構造体の`unbox`の箱を手放す`release`だけが`unboxed`の印を持ち、その箱の`release`はいつも印を持つ。コード生成は
/// 印の付いた`release`を、ダミーを受けても何もしない別の形にする
/// (docs/spec/lir.mdの「ダミーの値」)。
#[test]
fn only_the_box_of_a_struct_unbox_is_released_unboxed() {
    let text = |unbox: &str, release: &str| {
        format!(
            "layout P {{ P(obj, obj) }}
entry f
fn f(w.0: obj) -> obj {{
  {unbox}
  {release} w.0 P #0(a.1, _)
  return a.1
}}
"
        )
    };
    let unbox = "let (a.1: obj, _) = unbox w.0 P";
    let unpack = "unpack w.0 P #0(a.1: obj, b.2: obj)";
    assert_eq!(check(&text(unbox, "release unboxed")), Ok(()));
    assert_eq!(
        check(&text(unbox, "release")),
        Err(
            "`w.0` is unboxed as a struct, but its release is not marked unboxed in `f`"
                .to_string()
        )
    );
    assert_eq!(
        check(&text(unpack, "release unboxed")),
        Err("`w.0` is released as unboxed, but it is not unboxed as a struct in `f`".to_string())
    );
}

// `par`

/// `a` と `b` を子にする `par` の結果を返す `f`。`call` は `par` の文で、`after` はその後の文である。
fn par(params: &str, call: &str, after: &str) -> String {
    format!("{PAIR}{BOX}entry f\nfn f({params}) -> obj {{\n  {call}\n{after}}}\n")
}

#[test]
fn a_par_binds_its_pair_as_obj() {
    let text = par(
        "a.0: tobj, b.1: tobj",
        "let t.2: obj = par (,) #0(a.0, b.1)",
        "  return t.2\n",
    );
    assert_eq!(check_lowered(&text), Ok(()));
    assert_eq!(check_scopes(&text), Ok(()));
    assert_eq!(check(&text), Ok(()));
}

#[test]
fn a_par_is_never_a_tail_call() {
    let text = par("a.0: tobj, b.1: tobj", "tail par (,) #0(a.0, b.1)", "");
    assert_eq!(
        rejected_at_both_levels(&text),
        "a par is a tail call, but the join needs the parent's frame in `f`"
    );
    assert_eq!(
        check_lowered(&text),
        Err("a tail par is formed before contract in `f`".to_string())
    );
}

/// `Program::forks`は、プログラムが`par`を持つかである。ネイティブのコードは、持つプログラムにだけ`job`の`Door`を
/// 作る (docs/spec/native.mdの「`Image`」)。
#[test]
fn a_program_forks_when_it_holds_a_par() {
    let forking = par(
        "a.0: tobj, b.1: tobj",
        "let t.2: obj = par (,) #0(a.0, b.1)",
        "  return t.2\n",
    );
    assert!(read(&forking).forks());
    assert!(!read(SPEC_EXAMPLE).forks());
}

/// `par`の値は組の1つなので、`let (..)`で束ねない。テキストの形は値の1つの`let (..)`を書けないので、`let`の文を
/// 書き換えて作る。ネイティブのコードの下ろし方は`let`の`par`だけを受ける。
#[test]
fn a_par_is_never_bound_by_a_let_of_many() {
    let text = par(
        "a.0: tobj, b.1: tobj",
        "let t.2: obj = par (,) #0(a.0, b.1)",
        "  return t.2\n",
    );
    let mut program = read(&text);
    let stmts = &mut program.functions.last_mut().unwrap().blocks[0].stmts;
    let StmtKind::Let {
        var,
        rhs: Rhs::Call(call),
    } = stmts.remove(0).kind
    else {
        panic!("the first statement is the par");
    };
    stmts.insert(
        0,
        Stmt::new(
            At::NONE,
            StmtKind::LetMany {
                vars: vec![var],
                call,
            },
        ),
    );
    let expected = "a par is bound by a let of many values, but it has one value in `f`";
    assert_eq!(
        verify_flattened(&program).map_err(|error| error.to_string()),
        Err(expected.to_string())
    );
    assert_eq!(
        verify(&program).map_err(|error| error.to_string()),
        Err(expected.to_string())
    );
}

#[test]
fn the_pair_of_a_par_has_two_tobj_fields() {
    let text = par(
        "a.0: tobj, b.1: tobj",
        "let t.2: obj = par Box #0(a.0, b.1)",
        "  return t.2\n",
    );
    let message = "the pair of a par is `Box` #0, which does not have two tobj fields in `f`";
    assert_eq!(rejected_at_both_levels(&text), message);
    assert_eq!(check_lowered(&text), Err(message.to_string()));
}

#[test]
fn the_children_of_a_par_are_uniform() {
    let text = par(
        "n.0: int, b.1: tobj",
        "let t.2: obj = par (,) #0(n.0, b.1)",
        "  return t.2\n",
    );
    assert_eq!(
        rejected_at_both_levels(&text),
        "argument 0 of a par is `n.0` (int), but a par takes tobj in `f`"
    );
    // エントリの段は境界を比べない
    assert_eq!(check_lowered(&text), Ok(()));
    let result = format!(
        "{PAIR}entry f\nfn f(a.0: tobj, b.1: tobj) -> int {{\n  let t.2: int = par (,) #0(a.0, b.1)\n  return t.2\n}}\n"
    );
    assert_eq!(
        rejected_at_both_levels(&result),
        "`t.2` (int) is bound to a par, which returns obj in `f`"
    );
}

/// `par` の子は `apply` の呼ぶ値と同じく `poly` の受け手で、`lin` の閉包も渡せる。`par` は子を消費するので、
/// 後でまた使う `lin` の閉包は、複製すれば V1 が、複製しなければ所有の検査が断る。結果の印は `poly` なので、`lin`
/// の変数にも束ねられる (docs/spec/lir.md の「Kind の印の検査」)。
#[test]
fn a_lin_child_of_a_par_is_consumed_once() {
    let once = format!(
        "{PAIR}entry f\nfn f(c.0: tobj lin, b.1: tobj) -> obj lin {{\n  let t.2: obj lin = par (,) #0(c.0, b.1)\n  return t.2\n}}\n"
    );
    assert_eq!(check(&once), Ok(()));
    let again = |dup: &str| {
        format!(
            "{PAIR}entry f\nfn f(c.0: tobj lin, b.1: tobj) -> tobj lin {{\n{dup}  let t.2: obj = par (,) #0(c.0, b.1)\n  decref t.2\n  return c.0\n}}\n"
        )
    };
    assert_eq!(
        check(&again("  dup c.0\n")),
        Err("`c.0` (lin) is duplicated, but only unr can be in `f`".to_string())
    );
    assert_eq!(
        check(&again("")),
        Err("`c.0` is used after it was moved in `f`".to_string())
    );
}

#[test]
fn a_c_call_with_the_wrong_arity_is_rejected() {
    let text = "\
cfn \"M.half\" symbol \"half\" pure link [] (f64) -> f64
entry f
fn f(x.0: float) -> float {
  let h.1: float = extern M.half(x.0, x.0)
  return h.1
}
";
    assert_eq!(
        check(text),
        Err("`M.half` takes 1 arguments but is given 2 in `f`".to_string())
    );
}

#[test]
fn a_borrowed_parameter_is_rejected_before_the_borrow_pass() {
    let entry = "entry f\nfn f(borrowed s.0: obj) -> int {\n  return 0\n}\n";
    let merge = "\
entry f
fn f(s.0: obj) -> int {
  jump b1(s.0)
b1(borrowed t.1: obj):
  return 0
}
";
    for (text, name) in [(entry, "s.0"), (merge, "t.1")] {
        let message = format!("`{name}` is borrowed before the borrow pass");
        for result in [
            check_scopes(text),
            check_lowered(text),
            verify_flattened(&read(text)).map_err(|error| error.to_string()),
        ] {
            let error = result.expect_err("the mark is rejected before the borrow pass");
            assert!(error.contains(&message), "{error}");
        }
    }
}

fn check_borrowed(text: &str) -> Result<(), String> {
    verify_borrowed(&read(text)).map_err(|error| error.to_string())
}

/// 貸された引数をさらに貸すだけの、読むだけの関数と、値を持ち続けて呼び出しの後で手放す呼び出し元。
const READER: &str = "\
entry len
fn len(borrowed s.0: obj) -> int {
  let n.1: int = extern std.String.byte_length(s.0)
  return n.1
}
fn f(s.0: obj) -> int {
  let n.1: int = call len(s.0)
  decref s.0
  return n.1
}
";

#[test]
fn borrowed_parameters_are_accepted_from_the_borrow_pass_on() {
    let unused = "entry f\nfn f(borrowed s.0: obj) -> int {\n  return 0\n}\n";
    assert_eq!(check_borrowed(unused), Ok(()));
    assert_eq!(check(unused), Ok(()));
    assert_eq!(check(READER), Ok(()));
}

#[test]
fn a_borrowed_parameter_is_reference_counted() {
    let text = "entry f\nfn f(x.0: obj, borrowed n.1: int) -> int {\n  return n.1\n}\n";
    let message = "`n.1` (int) is a borrowed parameter, but only obj, tobj, ev, cev, rev and evv can be in `f`";
    assert_eq!(check_borrowed(text), Err(message.to_string()));
    assert_eq!(check(text), Err(message.to_string()));
}

#[test]
fn a_borrowed_parameter_is_unr() {
    assert_eq!(
        check_borrowed("entry g\nfn g(borrowed h.0: obj lin) -> int {\n  return 0\n}\n"),
        Err("`h.0` (lin) is a borrowed parameter, but only unr can be in `g`".to_string())
    );
}

#[test]
fn the_borrowed_parameters_are_a_subsequence_of_the_parameters() {
    let mut program = read("entry f\nfn f(s.0: obj, t.1: obj) -> int {\n  return 0\n}\n");
    program.functions[0].blocks[0].borrowed = vec![VarId(1), VarId(0)];
    assert_eq!(
        verify_borrowed(&program).map_err(|error| error.to_string()),
        Err(
            "the borrowed parameters of b0 are not a subsequence of its parameters in `f`"
                .to_string()
        )
    );
}

#[test]
fn a_pinned_function_has_no_borrowed_parameter() {
    let lambda = "entry main$lambda3\nuniform from 0 fn main$lambda3(borrowed s.0: tobj) -> tobj {\n  return s.0\n}\n";
    assert_eq!(
        check_borrowed(lambda),
        Err(
            "`s.0` of `main$lambda3` is borrowed, but the function is not called directly in `main$lambda3`"
                .to_string()
        )
    );
    let copy = "entry f$owned\nfn f$owned(borrowed s.0: obj) -> int {\n  return 0\n}\n";
    assert_eq!(
        check_borrowed(copy),
        Err(
            "`s.0` of `f$owned` is borrowed, but the function is not called directly in `f$owned`"
                .to_string()
        )
    );
}

#[test]
fn a_function_with_a_borrowed_parameter_is_not_a_value() {
    let callee = "fn f(borrowed s.0: tobj, t.1: tobj) -> tobj {\n  return s.0\n}\n";
    let message = "`f` is used as a value, but its parameter `s.0` is borrowed in `g`";
    let reference = format!("entry f\n{callee}fn g(x.0: tobj) -> tobj {{\n  return &f\n}}\n");
    assert_eq!(check_borrowed(&reference), Err(message.to_string()));
    let closure = format!(
        "entry f\n{callee}fn g(x.0: tobj) -> tobj {{\n  let c.1: tobj = closure f(x.0)\n  return c.1\n}}\n"
    );
    assert_eq!(check_borrowed(&closure), Err(message.to_string()));
}

/// 引数が貸された合流のブロックへの2つの辺。`entry`が真なら、`s.0`はエントリで貸されている。
fn merge_of(entry: bool) -> String {
    let mark = if entry { "borrowed " } else { "" };
    format!(
        "entry f
fn f({mark}s.0: obj, c.1: int) -> int {{
  switch c.1 {{ 0 -> b1, _ -> b2 }}
b1:
  jump b3(s.0)
b2:
  jump b3(s.0)
b3(borrowed u.2: obj):
  let n.3: int = extern std.String.byte_length(u.2)
  return n.3
}}
"
    )
}

#[test]
fn a_jump_into_a_borrowed_parameter_passes_a_value_borrowed_from_the_caller() {
    assert_eq!(check(&merge_of(true)), Ok(()));
    let message = "`s.0` is passed to the borrowed parameter `u.2` of b3, but it is not borrowed from the caller in `f`";
    assert_eq!(check_borrowed(&merge_of(false)), Err(message.to_string()));
    assert_eq!(check(&merge_of(false)), Err(message.to_string()));
}

#[test]
fn a_tail_call_lends_only_a_value_borrowed_from_the_caller() {
    let callee = "fn g(borrowed s.0: obj) -> int {\n  return 0\n}\n";
    let borrowed =
        format!("entry g\n{callee}fn f(borrowed s.0: obj) -> int {{\n  tail call g(s.0)\n}}\n");
    assert_eq!(check(&borrowed), Ok(()));
    let owned = format!("entry g\n{callee}fn f(s.0: obj) -> int {{\n  tail call g(s.0)\n}}\n");
    assert_eq!(
        check_borrowed(&owned),
        Err(
            "`s.0` is lent to `g` by a tail call, but it is not borrowed from the caller in `f`"
                .to_string()
        )
    );
}

#[test]
fn a_value_borrowed_from_the_caller_is_consumed_only_after_a_dup() {
    let used = "entry f\nfn f(borrowed s.0: obj) -> obj {\n  return s.0\n}\n";
    assert_eq!(
        check(used),
        Err("`s.0` is used but is only borrowed from the caller in `f`".to_string())
    );
    let released = "entry f\nfn f(borrowed s.0: obj) -> int {\n  decref s.0\n  return 0\n}\n";
    assert_eq!(
        check(released),
        Err("`s.0` is released but is only borrowed from the caller in `f`".to_string())
    );
    let dupped = "entry f\nfn f(borrowed s.0: obj) -> obj {\n  dup s.0\n  return s.0\n}\n";
    assert_eq!(check(dupped), Ok(()));
    // 貸された引数のフィールドも、呼んだ側が支える
    let field = |body: &str| {
        format!(
            "{BOX}entry f\nfn f(borrowed b.0: obj) -> tobj {{\n  unpack b.0 Box #0(x.1: tobj)\n{body}}}\n"
        )
    };
    assert_eq!(
        check(&field("  return x.1\n")),
        Err("`x.1` is used but is only borrowed from the caller in `f`".to_string())
    );
    assert_eq!(check(&field("  dup x.1\n  return x.1\n")), Ok(()));
}

/// `g`は最初の引数を借り、2番目の引数を消費する。
const LENDS_FIRST: &str =
    "fn g(borrowed a.0: tobj, b.1: obj) -> int {\n  decref b.1\n  return 0\n}\n";

#[test]
fn a_variable_lent_and_consumed_by_one_call_needs_two_references() {
    let text = |body: &str| format!("entry g\n{LENDS_FIRST}fn f(s.0: obj) -> int {{\n{body}}}\n");
    assert_eq!(
        check(&text("  let n.1: int = call g(s.0, s.0)\n  return n.1\n")),
        Err("`s.0` is lent to `g` and consumed by the same instruction in `f`".to_string())
    );
    assert_eq!(
        check(&text(
            "  dup s.0\n  let n.1: int = call g(s.0, s.0)\n  decref s.0\n  return n.1\n"
        )),
        Ok(())
    );
}

/// `f`は`d.0`のフィールド`x.1`を`g`に貸し、同じ呼び出しで`d.0`の参照を`g`に渡す。
fn lent_field(before: &str, after: &str) -> String {
    format!(
        "{PAIR}entry g
{LENDS_FIRST}fn f(d.0: obj) -> int {{
  unpack d.0 (,) #0(x.1: tobj, y.2: tobj)
{before}  let n.3: int = call g(x.1, d.0)
{after}  return n.3
}}
"
    )
}

#[test]
fn a_lent_field_is_valid_after_the_consumptions_of_the_same_call() {
    // `g`は`x.1`を読む前に`d.0`を解放しうるので、フィールドには自分の参照か、持ち主の余分な参照が要る
    assert_eq!(
        check(&lent_field("", "")),
        Err("`x.1` is lent to `g` after its owner `d.0` was given up in `f`".to_string())
    );
    assert_eq!(check(&lent_field("  dup x.1\n", "  decref x.1\n")), Ok(()));
    assert_eq!(check(&lent_field("  dup d.0\n", "  decref d.0\n")), Ok(()));
}

#[test]
fn a_field_of_a_borrowed_parameter_and_a_constant_may_be_lent_on() {
    // 貸された引数のフィールドも呼んだ側から借りた変数で、変数でない値は所有を持たないので、どちらも貸せる
    let jump = format!(
        "{BOX}entry f
fn f(borrowed b.0: obj, c.1: int) -> int {{
  unpack b.0 Box #0(x.2: tobj)
  switch c.1 {{ 0 -> b1, _ -> b2 }}
b1:
  jump b3(x.2)
b2:
  jump b3(())
b3(borrowed u.3: tobj):
  return 0
}}
"
    );
    assert_eq!(check(&jump), Ok(()));
    let callee = "fn g(borrowed s.0: tobj) -> int {\n  return 0\n}\n";
    let field = format!(
        "{BOX}entry g\n{callee}fn f(borrowed b.0: obj) -> int {{\n  unpack b.0 Box #0(x.1: tobj)\n  tail call g(x.1)\n}}\n"
    );
    assert_eq!(check(&field), Ok(()));
    let constant = format!("entry g\n{callee}fn f() -> int {{\n  tail call g(())\n}}\n");
    assert_eq!(check(&constant), Ok(()));
}

#[test]
fn a_field_of_a_borrowed_merge_parameter_is_backed_by_the_caller() {
    let merge = |body: &str| {
        format!(
            "{BOX}entry f
fn f(borrowed s.0: obj, c.1: int) -> tobj {{
  switch c.1 {{ 0 -> b1, _ -> b2 }}
b1:
  jump b3(s.0)
b2:
  jump b3(s.0)
b3(borrowed u.2: obj):
  unpack u.2 Box #0(x.3: tobj)
{body}}}
"
        )
    };
    assert_eq!(
        check(&merge("  return x.3\n")),
        Err("`x.3` is used but is only borrowed from the caller in `f`".to_string())
    );
    assert_eq!(check(&merge("  dup x.3\n  return x.3\n")), Ok(()));
}

#[test]
fn a_jump_reports_a_lent_field_whose_owner_was_given_up() {
    // `dup`した引数から分解したフィールドは、その引数を持ち主にする。持ち主を手放した後に貸すと拒む
    let text = format!(
        "{BOX}entry f
fn f(borrowed s.0: obj) -> int {{
  dup s.0
  unpack s.0 Box #0(x.1: tobj)
  decref s.0
  jump b1(x.1)
b1(borrowed u.2: tobj):
  return 0
}}
"
    );
    assert_eq!(
        check(&text),
        Err("`x.1` is passed to b1 after its owner `s.0` was given up in `f`".to_string())
    );
}

// 文脈のRepr (docs/spec/lir.mdの「値の表現」と「verifier」)

/// 文脈のReprの変数は、引数か、そのReprを返す行の基本操作が束縛する。呼び出し、戻らない束縛、複数の値の`let`、フィール
/// ドはどれも束縛せず、ランタイムは文脈の引数を持つ関数に入らない。
#[test]
fn an_evidence_is_bound_only_by_what_makes_one() {
    let made = &format!(
        "{ENTRY}fn f(h.0: rev, s.1: tobj poly) -> tobj poly {{
  let e.2: ev lin = prim ev_renew(h.0, s.1)
  let w.3: evv = prim ev_take_evv(e.2)
  let u.4: unit = prim evv_set(w.3)
  let t.5: tobj poly = prim ev_last_state(e.2)
  let u.6: unit = drop e.2
  return t.5
}}
"
    );
    assert_eq!(check_lowered(made), Ok(()));
    let called = "entry f
fn f() -> unit {
  let e.0: ev lin = call g()
  let u.1: unit = drop e.0
  return ()
}
fn g() -> obj {
  let d.0: obj = prim dummy()
  return d.0
}
";
    assert_eq!(
        check_lowered(called),
        Err("`e.0` is ev, but it is not bound by a primitive that returns ev in `f`".to_string())
    );
    let other_role = made.replace("let e.2: ev lin", "let e.2: cev");
    assert_eq!(
        check_lowered(&other_role),
        Err("`e.2` is cev, but it is not bound by a primitive that returns cev in `f`".to_string())
    );
    let never = "effect Fail { never fail(unit) -> never }
entry f
fn f() -> unit {
  let w.0: evv = clause Fail.fail(())
  let u.1: unit = prim evv_set(w.0)
  return ()
}
";
    assert_eq!(
        check_lowered(never),
        Err("`w.0` is evv, but it is not bound by a primitive that returns evv in `f`".to_string())
    );
    let many = "entry f
fn f() -> int {
  let (n.0: int, w.1: evv) = call g()
  let u.2: unit = prim evv_set(w.1)
  return n.0
}
fn g() -> (int, obj) {
  let d.0: obj = prim dummy()
  return (1, d.0)
}
";
    assert_eq!(
        check_flattened(many),
        Err("`w.1` is evv, but it is not bound by a primitive that returns evv in `f`".to_string())
    );
    let entered = "entry entry$main
fn entry$main(w.0: evv) -> unit {
  let u.1: unit = prim evv_set(w.0)
  return ()
}
";
    assert_eq!(
        check_lowered(entered),
        Err(
            "`entry$main` is entered by the run time, but its parameter 0 is evv in `entry$main`"
                .to_string()
        )
    );
}

/// 戻らない束縛は、使う所に制御が届かないので、どの値の位置にも渡せる。ただし文脈の位置には渡せない。ランタイムはそこで
/// evidenceを確かめずに読むためである。
#[test]
fn a_never_binding_does_not_pass_as_an_evidence() {
    let base = "effect Fail { never fail(unit) -> never }
entry f
fn f() -> int {
  let x.0: obj = clause Fail.fail(())
  POSITION
}
";
    let value = base.replace(
        "POSITION",
        "let n.1: int = extern std.String.byte_length(x.0)\n  return n.1",
    );
    assert_eq!(check_scopes(&value), Ok(()));
    let evidence = base.replace(
        "POSITION",
        "let n.1: int = prim yield_status(x.0)\n  return n.1",
    );
    assert_eq!(
        check_scopes(&evidence),
        Err(
            "argument 0 of `prim yield_status` is `x.0` (obj), but the primitive takes ev in `f`"
                .to_string()
        )
    );
    let list = base.replace("POSITION", "let u.1: unit = prim evv_set(x.0)\n  return 0");
    assert_eq!(
        check_scopes(&list),
        Err(
            "argument 0 of `prim evv_set` is `x.0` (obj), but the primitive takes evv in `f`"
                .to_string()
        )
    );
}

/// 文脈のReprは自分とだけ互換なので、evidenceは値の位置 (`apply`、フィールド、結果) に渡らない。配置、操作、関数の結果
/// も文脈のReprを持たない。
#[test]
fn an_evidence_does_not_pass_as_a_value() {
    let apply = format!(
        "{ENTRY}fn f(c.0: tobj, e.1: cev) -> tobj poly {{
  let r.2: tobj poly = apply c.0(e.1)
  return r.2
}}
"
    );
    assert_eq!(
        check_scopes(&apply),
        Err("argument 0 of an apply is `e.1` (cev), but an apply takes tobj in `f`".to_string())
    );
    let field = format!(
        "{BOX}{ENTRY}fn f(h.0: rev) -> obj {{
  let b.1: obj = con Box #0(h.0)
  return b.1
}}
"
    );
    assert_eq!(
        check_scopes(&field),
        Err(
            "argument 0 of a con of `Box` #0 is `h.0` (rev), but the layout has tobj in `f`"
                .to_string()
        )
    );
    let returned = format!("{ENTRY}fn f(w.0: evv) -> tobj {{\n  return w.0\n}}\n");
    assert_eq!(
        check_scopes(&returned),
        Err("`w.0` (evv) is returned from a function that returns tobj in `f`".to_string())
    );
    let layout = "layout Holder { Holder(ev) }\nentry f\nfn f() -> unit {\n  return ()\n}\n";
    assert_eq!(
        check_lowered(layout),
        Err("the layout `Holder` has a field of ev in `Holder`".to_string())
    );
    let operation =
        "effect Pass { pass(evv) -> unit }\nentry f\nfn f() -> unit {\n  return ()\n}\n";
    assert_eq!(
        check_lowered(operation),
        Err("the operation `Pass.pass` takes evv in `Pass`".to_string())
    );
    let result = "entry f\nfn f(h.0: rev) -> rev {\n  return h.0\n}\n";
    assert_eq!(
        check_lowered(result),
        Err("the function returns rev in `f`".to_string())
    );
}

/// 持ち主の`ev`は線形である。共有されず、どの道でも1回だけ消費され、着地の印が持てる唯一のReprで、`prompt$`が受けるもの
/// である。
#[test]
fn the_owner_of_an_evidence_is_linear() {
    let owner = |body: &str| {
        format!(
            "{LAND}fn f(b.0: tobj, w.1: evv) -> tobj poly {{
  let ev.2: ev lin = evidence Land((), w.1) [&land$entry]
  let x.4: tobj poly = yields apply b.0(()) prompt ev.2
{body}}}
{PROMPT}"
        )
    };
    let once = owner("  let r.5: tobj poly = call prompt$state(ev.2, x.4)\n  return r.5\n");
    assert_eq!(check(&once), Ok(()));
    let shared = owner(
        "  dup ev.2\n  let r.5: tobj poly = call prompt$state(ev.2, x.4)\n  let u.6: unit = drop ev.2\n  return r.5\n",
    );
    assert_eq!(
        check(&shared),
        Err("`ev.2` (lin) is duplicated, but only unr can be in `f`".to_string())
    );
    let twice = owner(
        "  let r.5: tobj poly = call prompt$state(ev.2, x.4)\n  let r.6: tobj poly = call prompt$state(ev.2, r.5)\n  return r.6\n",
    );
    assert_eq!(
        check(&twice),
        Err("`ev.2` is used after it was moved in `f`".to_string())
    );
    let clause_marker = format!(
        "{ENTRY}fn f(b.0: tobj, e.1: cev) -> tobj poly {{
  let x.2: tobj poly = yields apply b.0(()) prompt e.1
  let r.3: tobj poly = call prompt$state(e.1, x.2)
  return r.3
}}
{PROMPT}"
    );
    assert_eq!(
        check(&clause_marker),
        Err("`e.1` is the prompt marker of an apply, but it is cev, not ev in `f`".to_string())
    );
    let clause_owner = format!(
        "{ENTRY}fn f(e.0: cev, x.1: tobj poly) -> tobj poly {{
  let r.2: tobj poly = call prompt$state(e.0, x.1)
  return r.2
}}
{PROMPT}"
    );
    assert_eq!(
        check(&clause_owner),
        Err(
            "argument 0 of `prompt$state` is `e.0` (cev), but the function takes ev in `f`"
                .to_string()
        )
    );
    let unr = format!(
        "{ENTRY}fn f(ev.0: ev, x.1: tobj poly) -> tobj poly {{
  let r.2: tobj poly = call prompt$state(ev.0, x.1)
  return r.2
}}
{PROMPT}"
    );
    assert_eq!(
        check(&unr),
        Err("`ev.0` is ev, but its mark is unr, not lin in `f`".to_string())
    );
}

/// クロージャは`resume$`が新しくする退いたevidenceを捕獲できるが、実行中のevidence、節、リストは捕獲で
/// きない (docs/spec/core-ir.mdの「EP が作る補助の関数」)。
#[test]
fn a_closure_captures_only_a_retired_evidence() {
    let capture = |repr: &str| {
        format!(
            "{ENTRY}fn k(h.0: {repr}, x.1: tobj) -> tobj {{
  return x.1
}}
fn f(h.0: {repr}) -> tobj {{
  let c.1: tobj = closure k(h.0)
  return c.1
}}
"
        )
    };
    assert_eq!(check_scopes(&capture("rev")), Ok(()));
    for (repr, name) in [("ev lin", "ev"), ("cev", "cev"), ("evv", "evv")] {
        assert_eq!(
            check_scopes(&capture(repr)),
            Err(format!(
                "a closure of `k` captures `h.0` ({name}), but only a retired evidence or a mask can be captured in `f`"
            )),
            "{repr}"
        );
    }
}

/// 始めの関数`start`を`root`に書いたプログラム。エントリは`entry$main`である。
fn rooted(start: &str, entry: &str) -> String {
    format!("entry entry$main\nroot start\n{start}{entry}")
}

const START: &str = "fn start() -> obj {\n  let s.0: obj = const \"t\"\n  return s.0\n}\n";
const TAKES_THE_TASK: &str = "fn entry$main(t.0: obj) -> unit {\n  decref t.0\n  return ()\n}\n";

/// `root`が名前を指す始めの関数は引数を取らず、`obj`を1つ返す。エンジンはそれを引数なしで呼び、結果をエントリに渡す
/// ためである (docs/spec/lir.mdの「verifier」)。
#[test]
fn a_root_takes_no_parameter_and_returns_one_obj() {
    assert_eq!(check(&rooted(START, TAKES_THE_TASK)), Ok(()));
    let keeps_the_task = "fn entry$main(t.0: obj) -> unit {\n  return ()\n}\n";
    assert_eq!(check_lowered(&rooted(START, keeps_the_task)), Ok(()));
    let takes_one = "fn start(n.0: int) -> obj {\n  let s.1: obj = const \"t\"\n  return s.1\n}\n";
    assert_eq!(
        check(&rooted(takes_one, TAKES_THE_TASK)),
        Err("the start function takes parameters in `start`".to_string())
    );
    assert_eq!(
        check_lowered(&rooted(takes_one, TAKES_THE_TASK)),
        Err("the start function takes parameters in `start`".to_string())
    );
    for ret in ["int", "tobj"] {
        let start = format!("fn start() -> {ret} {{\n  return 1\n}}\n");
        assert_eq!(
            check_lowered(&rooted(&start, TAKES_THE_TASK)),
            Err("the start function does not return one `obj` in `start`".to_string()),
            "{ret}"
        );
    }
}

/// `root`を持つプログラムのエントリは、始めの関数の結果を受ける`obj`の引数をちょうど1つ取る (docs/spec/lir.mdの
/// 「verifier」)。
#[test]
fn an_entry_with_a_root_takes_one_obj() {
    for entry in [
        "fn entry$main() -> unit {\n  return ()\n}\n",
        "fn entry$main(t.0: int) -> unit {\n  return ()\n}\n",
        "fn entry$main(t.0: obj, u.1: obj) -> unit {\n  decref t.0\n  decref u.1\n  return ()\n}\n",
    ] {
        assert_eq!(
            check(&rooted(START, entry)),
            Err("the entry function does not take one `obj` from the start function in `entry$main`"
                .to_string()),
            "{entry}"
        );
    }
}

/// `root`を持つプログラムのエントリは、受けた`Task`の参照を持つ。貸された引数なら、エンジンが渡した1つの参照を
/// 手放す者がいない (docs/spec/lir.mdの「verifier」)。
#[test]
fn an_entry_with_a_root_is_not_borrowed() {
    let borrows = "fn entry$main(borrowed t.0: obj) -> unit {\n  return ()\n}\n";
    for checked in [
        check(&rooted(START, borrows)),
        check_borrowed(&rooted(START, borrows)),
    ] {
        assert_eq!(
            checked,
            Err(
                "the entry function borrows the result of the start function in `entry$main`"
                    .to_string()
            )
        );
    }
}

/// 直接の呼び出しも末尾呼び出しも関数の値も、プログラムのエントリの関数 (`eml_lir::entry_function`) を名指さない。
/// 実行系はエントリの関数に根の項としてだけ入るので、ネイティブのコードはその入口で失敗を起こさない (docs/spec/lir.mdの
/// 「verifier」)。このプログラムのエントリでない`entry$other`も、名前で決まるので同じである。
#[test]
fn no_call_names_the_entry_function() {
    let program = |body: &str| {
        format!(
            "{ENTRY}fn entry$other(a.0: tobj) -> tobj {{
  return a.0
}}
fn g(a.0: tobj) -> tobj {{
  return a.0
}}
fn f(a.0: tobj) -> tobj {{
{body}}}
"
        )
    };
    let calls_g = "  let r.1: tobj = call g(a.0)\n  return r.1\n";
    assert_eq!(check(&program(calls_g)), Ok(()));
    let named = |entry: &str| {
        Err(format!(
            "`{entry}` is an entry function, but it is named in `f`"
        ))
    };
    for (body, entry) in [
        (
            "  let r.1: tobj = call entry$other(a.0)\n  return r.1\n",
            "entry$other",
        ),
        (
            "  let u.1: unit = call entry$main()\n  return a.0\n",
            "entry$main",
        ),
        ("  tail call entry$other(a.0)\n", "entry$other"),
        ("  decref a.0\n  return &entry$other\n", "entry$other"),
        (
            "  let c.1: tobj = closure entry$other(a.0)\n  return c.1\n",
            "entry$other",
        ),
    ] {
        assert_eq!(check_scopes(&program(body)), named(entry), "{body}");
    }
    assert_eq!(
        check(&program("  tail call entry$other(a.0)\n")),
        named("entry$other")
    );
}

/// エントリの関数は、translateが作る名前`entry$<名前>`と`entry$input$N`の関数だけである。パスがその名前から作る関数
/// (継続の`$k0`など) はエントリの関数でなく、名指してよい (docs/spec/lir.mdの「verifier」)。
#[test]
fn a_name_derived_from_the_entry_is_not_the_entry_function() {
    for name in [
        "entry$main",
        "entry$alt",
        "entry$Csv.main",
        "entry$input$3",
        "entry$input",
    ] {
        assert!(eml_lir::entry_function(name), "{name}");
    }
    for name in [
        "main",
        "entry$",
        "id$",
        "root$main",
        "entry$main$k0",
        "entry$go$j1",
        "entry$main$owned",
        "entry$input$3$k0",
        "entry$input$",
        "entry$input$x",
    ] {
        assert!(!eml_lir::entry_function(name), "{name}");
    }
    let text = format!(
        "{ENTRY}fn entry$main$k0(a.0: tobj, b.1: tobj) -> tobj {{
  decref b.1
  return a.0
}}
fn f(a.0: tobj) -> tobj {{
  let c.1: tobj = closure entry$main$k0(a.0)
  return c.1
}}
fn g(a.0: tobj, b.1: tobj) -> tobj {{
  tail call entry$main$k0(a.0, b.1)
}}
"
    );
    assert_eq!(check(&text), Ok(()));
}

/// 出どころを持つ正しい関数。`s1` は範囲の中で展開されたラムダで、文はそれぞれのスコープの範囲に入る。
const PLACED: &str = "\
entry entry$main
fn entry$main() -> unit {
  scope s0: function \"Main.main\" @\"main.em\":1:1..5:9
  scope s1: lambda \"Main.main\" @\"main.em\":2:1..3:9 <- @\"main.em\":2:1
  scope s2: generated \"Main.main$go\" <- @s1
  let x.0: int = extern \"core.Prelude.Num Int.+\"(1, 2) @\"main.em\":2:5 s1
  let y.1: int = extern \"core.Prelude.Num Int.+\"(x.0, 2) @\"other.em\":40:1 s2
  return () @\"main.em\":4:1
}
";

fn placed(from: &str, to: &str) -> String {
    assert!(PLACED.contains(from), "{from}");
    PLACED.replace(from, to)
}

fn refused(message: &str) -> Result<(), String> {
    Err(format!("{message} in `entry$main`"))
}

/// どの段の verifier も出どころを確かめる。範囲を持たないソースのスコープの位置は、どこにあってもよい
/// (docs/spec/lir.mdの「出どころ」)。
#[test]
fn origins_in_range_are_accepted() {
    assert_eq!(check(PLACED), Ok(()));
    assert_eq!(check_scopes(PLACED), Ok(()));
    assert_eq!(check_lowered(PLACED), Ok(()));
}

/// 文と終端のスコープは表にあり、根は親を持たず、ほかのスコープは自分より前のスコープを親に持つ。表は空でない。
#[test]
fn origins_name_scopes_in_order() {
    let wrong = placed("@\"main.em\":4:1\n", "@s3\n");
    assert_eq!(
        check_lowered(&wrong),
        refused("an origin names the scope s3, which is not in the table")
    );
    let wrong = placed(" <- @s1\n", "\n");
    assert_eq!(check(&wrong), refused("scope s2 has no parent"));
    // 読み手は前の行でない親を断るので、根の親と後ろ向きの親はメモリの上で作る
    let error = |program: &Program| verify(program).map_err(|error| error.to_string());
    let mut program = read(PLACED);
    program.functions[0].scopes[0].parent = Some(At::unplaced(ScopeId::ROOT));
    assert_eq!(error(&program), refused("the root scope s0 has a parent"));
    let mut program = read(PLACED);
    program.functions[0].scopes[2].parent = Some(At::unplaced(ScopeId(2)));
    assert_eq!(
        error(&program),
        refused("scope s2 has the parent scope s2, which is not before it")
    );
    let mut program = read(PLACED);
    program.functions[0].scopes.clear();
    assert_eq!(
        verify(&program).map_err(|error| error.to_string()),
        refused("the function has no scope")
    );
}

/// スコープのソース、ソースの範囲のパス、位置のパスは表にある。どのスコープも指さないソースの範囲も確かめる。
#[test]
fn origins_name_sources_and_files_in_the_tables() {
    let error = |program: &Program| verify_scopes(program).map_err(|error| error.to_string());
    let mut program = read(PLACED);
    program.functions[0].scopes[1].source = SourceId(9);
    assert_eq!(
        error(&program),
        refused("scope s1 names the source #9, which is not in the table")
    );
    let mut program = read(PLACED);
    let source = program.functions[0].scopes[1].source;
    if let Some(span) = &mut program.sources[source.0 as usize].span {
        span.file = 7;
    }
    assert_eq!(
        error(&program).unwrap_err(),
        "the source `Main.main` names the file #7, which is not in the table in `Main.main`"
    );
    let mut program = read(PLACED);
    program.sources.push(Source {
        name: "unused".to_string(),
        kind: SourceKind::Lambda,
        std: false,
        span: Some(Span {
            file: 3,
            start: (1, 1),
            end: (1, 2),
        }),
    });
    assert_eq!(
        error(&program).unwrap_err(),
        "the source `unused` names the file #3, which is not in the table in `unused`"
    );
    let mut program = read(PLACED);
    if let Some(loc) = &mut program.functions[0].blocks[0].term.at.loc {
        loc.file = 5;
    }
    assert_eq!(
        error(&program),
        refused("a position names the file #5, which is not in the table")
    );
}

/// 範囲を持つソースのスコープの位置は、その範囲に入る。スコープの親の位置は、親のスコープのソースの範囲に入る。
#[test]
fn origins_lie_in_their_sources() {
    let wrong = placed("@\"main.em\":2:5 s1", "@\"main.em\":3:10 s1");
    assert_eq!(
        check(&wrong),
        refused("the position 3:10 in scope s1 is outside its source")
    );
    let wrong = placed("@\"main.em\":2:5 s1", "@\"other.em\":2:5 s1");
    assert_eq!(
        check(&wrong),
        refused("the position 2:5 in scope s1 is outside its source")
    );
    let wrong = placed("@\"main.em\":4:1\n", "@\"main.em\":5:10\n");
    assert_eq!(
        check(&wrong),
        refused("the position 5:10 in scope s0 is outside its source")
    );
    let wrong = placed("3:9 <- @\"main.em\":2:1", "3:9 <- @\"main.em\":6:1");
    assert_eq!(
        check(&wrong),
        refused("the parent of scope s1: the position 6:1 in scope s0 is outside its source")
    );
}

/// `read`は構造体の形の配置を表の外の`#N`でも受ける。文脈のreprの葉を持つその形を、verifierは配置の表を引かずに
/// 断る(docs/spec/lir.mdの「verifier」)。
#[test]
fn a_struct_shape_of_an_unknown_layout_with_a_context_leaf_is_rejected() {
    assert_eq!(
        check("entry f\nfn f(x.0: #9{ev}) -> unit {\n  return ()\n}\n"),
        Err("the struct shape of `#9` has a leaf of ev in `#9`".to_string())
    );
}

/// 宣言する7つの並びのそれぞれで、その並びの上限より`over`だけ長いものだけを持つプログラムと、上限を超えたときの
/// 誤りの文。
fn long_lists(over: usize) -> Vec<(String, String)> {
    let params = eml_lir::MAX_PARAMS + over;
    let results = eml_lir::MAX_RESULTS + over;
    let n = eml_lir::MAX_LIST + over;
    let ints = |prefix: &str, n: usize| -> String {
        (0..n)
            .map(|i| format!("{prefix}.{i}: int"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let many = |item: &str, n: usize| vec![item; n].join(", ");
    let main = "entry f\nfn f() -> int {\n  return 0\n}\n";
    vec![
        (
            format!(
                "{main}fn g({}) -> int {{\n  return 0\n}}\n",
                ints("x", params)
            ),
            format!("`g` has {params} parameters, but a function has at most 8000 in `g`"),
        ),
        (
            format!(
                "{main}fn g() -> ({}) {{\n  return ({})\n}}\n",
                many("int", results),
                many("0", results)
            ),
            format!("`g` has {results} results, but a function has at most 6 in `g`"),
        ),
        (
            format!(
                "entry f\nfn f() -> int {{\n  jump b1({})\nb1({}):\n  return 0\n}}\n",
                many("0", n),
                ints("x", n)
            ),
            format!("b1 has {n} parameters, but a block has at most 32768 in `f`"),
        ),
        (
            format!("layout W {{ W({}) }}\n{main}", many("tobj", n)),
            format!("`W` #0 has {n} fields, but a constructor has at most 32768 in `W`"),
        ),
        (
            format!(
                "{main}fn h(f.0: tobj) -> tobj {{\n  let r.1: tobj = apply f.0({})\n  return r.1\n}}\n",
                many("()", n)
            ),
            format!("an apply has {n} arguments, but an apply has at most 32768 in `h`"),
        ),
        (
            format!("effect E {{ op({}) -> int }}\n{main}", many("int", params)),
            format!("`E.op` has {params} parameters, but an operation has at most 8000 in `E`"),
        ),
        (
            format!(
                "cfn \"M.f\" symbol \"c_f\" link [] ({}) -> i64\n{main}",
                many("i64", n)
            ),
            format!("`M.f` has {n} parameters, but a C function has at most 32768 in `M.f`"),
        ),
    ]
}

/// 関数と操作の引数は`MAX_PARAMS`個まで、関数の結果は`MAX_RESULTS`個まで、ブロックの引数、コンストラクタの
/// フィールド、`apply`の引数、`cfn`の引数は`MAX_LIST`個まで受け、1つ多ければ断る(docs/spec/lir.mdの「verifier」)。
#[test]
fn declared_lists_are_bounded() {
    assert_eq!(eml_lir::MAX_PARAMS, 8_000);
    assert_eq!(eml_lir::MAX_RESULTS, 6);
    assert_eq!(eml_lir::MAX_LIST, 32_768);
    for (text, _) in long_lists(0) {
        let program = read(&text);
        assert_eq!(verify(&program).map_err(|error| error.to_string()), Ok(()));
    }
    for (text, message) in long_lists(1) {
        let program = read(&text);
        assert_eq!(
            verify_lowered(&program).map_err(|error| error.to_string()),
            Err(message.clone())
        );
        assert_eq!(
            verify(&program).map_err(|error| error.to_string()),
            Err(message)
        );
    }
}

/// 配置のコンストラクタは`MAX_CONSTRUCTORS`個まで受け、1つ多ければ断る。引数のないコンストラクタも数える
/// (docs/spec/lir.mdの「verifier」)。
#[test]
fn declared_constructors_are_bounded() {
    assert_eq!(eml_lir::MAX_CONSTRUCTORS, 65_536);
    let layout = |n: usize| {
        let names: Vec<String> = (0..n).map(|i| format!("C{i}")).collect();
        read(&format!(
            "layout T {{ {} }}\nentry f\nfn f() -> int {{\n  return 0\n}}\n",
            names.join(", ")
        ))
    };
    let program = layout(eml_lir::MAX_CONSTRUCTORS);
    assert_eq!(verify(&program).map_err(|error| error.to_string()), Ok(()));
    let program = layout(eml_lir::MAX_CONSTRUCTORS + 1);
    let message = "`T` has 65537 constructors, but a layout has at most 65536".to_string();
    assert_eq!(
        eml_lir::limits(&program).map_err(|error| error.to_string()),
        Err(format!(
            "the program exceeds a limit of the LIR: {message} in `T`"
        ))
    );
    assert_eq!(
        verify(&program).map_err(|error| error.to_string()),
        Err(format!("{message} in `T`"))
    );
}

/// フィールドの上に並ぶ値は`MAX_ORIGIN_DEPTH`個まで受け、1つ多ければ断る(docs/spec/lir.mdの「verifier」)。
#[test]
fn the_values_above_a_field_are_bounded() {
    assert_eq!(eml_lir::MAX_ORIGIN_DEPTH, 16_384);
    let chain = |depth: usize| {
        let mut text =
            "layout Box { Box(obj) }\nentry f\nfn f(borrowed x.0: obj) -> int {\n".to_string();
        for i in 1..=depth {
            text.push_str(&format!("  unpack x.{} Box #0(x.{i}: obj)\n", i - 1));
        }
        text.push_str("  return 0\n}\n");
        read(&text)
    };
    let program = chain(eml_lir::MAX_ORIGIN_DEPTH);
    assert_eq!(verify(&program).map_err(|error| error.to_string()), Ok(()));
    let program = chain(eml_lir::MAX_ORIGIN_DEPTH + 1);
    let message =
        "`x.16385` has 16385 values above it, but a field has at most 16384 in `f`".to_string();
    assert_eq!(
        eml_lir::limits(&program).map_err(|error| error.to_string()),
        Err(format!("the program exceeds a limit of the LIR: {message}"))
    );
    assert_eq!(
        verify(&program).map_err(|error| error.to_string()),
        Err(message)
    );
}

/// `mask`を取る関数と、`mask`を一様な引数より後に取る関数。`g`は試す関数である。
fn mask_program(g: &str) -> String {
    format!(
        "\
layout L {{ L(tobj) }}
effect E {{ op(int) -> int }}
mask #0 = [E]
entry f
{g}fn takes(m.0: mask, w.1: evv) -> unit {{
  let r.2: evv = prim evv_mask(m.0, w.1)
  decref w.1
  let u.3: unit = prim evv_set(r.2)
  return u.3
}}
uniform from 1 fn keeps(m.0: mask, x.1: tobj) -> tobj {{
  return x.1
}}
fn late(x.0: tobj, m.1: mask) -> tobj {{
  return x.0
}}
fn f() -> unit {{
  return ()
}}
"
    )
}

/// `mask`の語は、表の行を指す定数だけから生まれ、関数の引数、ブロックの引数、捕獲だけを通る。ほかの出どころを許すと、
/// `evv_mask`が確かめずに読む番地を作れる (docs/spec/lir.mdの「値の表現」)。
#[test]
fn a_mask_comes_only_from_its_constant() {
    let body = |params: &str, lines: &str| {
        check(&mask_program(&format!(
            "fn g({params}) -> unit {{\n{lines}  return ()\n}}\n"
        )))
    };
    let jump = |value: &str| {
        check(&mask_program(&format!(
            "fn g(w.1: evv) -> unit {{\n  jump b1({value})\nb1(m.2: mask):\n  tail call takes(m.2, w.1)\n}}\n"
        )))
    };
    assert_eq!(jump("mask #0"), Ok(()));
    for (params, line) in [
        ("w.0: evv", "let r.1: unit = call takes(mask #0, w.0)"),
        ("", "let c.0: tobj = closure keeps(mask #0)\n  decref c.0"),
    ] {
        assert_eq!(body(params, &format!("  {line}\n")), Ok(()), "{line}");
    }
    for rhs in [
        "unbox x.0",
        "box 1",
        "extern \"core.Prelude.Num Int.+\"(1, 2)",
        "call f()",
        "apply x.0(1)",
        "closure keeps(mask #0)",
        "clause E.op(1)",
        "con L #0(x.0)",
        "drop x.0",
        "prim dummy()",
        "prim evv_get()",
        "prim yield_cont_take()",
        "const \"a\"",
    ] {
        assert_eq!(
            body("x.0: tobj", &format!("  let m.1: mask = {rhs}\n")),
            Err(
                "`m.1` is mask, but it is not bound by a primitive that returns mask in `g`".into()
            ),
            "{rhs}"
        );
    }
    for (params, line, message) in [
        (
            "w.0: evv",
            "let r.1: evv = prim evv_mask(7, w.0)",
            "argument 0 of `prim evv_mask` is 7, but the primitive takes mask",
        ),
        (
            "w.0: evv, v.1: evv",
            "let r.2: evv = prim evv_mask(v.1, w.0)",
            "argument 0 of `prim evv_mask` is `v.1` (evv), but the primitive takes mask",
        ),
        (
            "w.0: evv",
            "let r.1: unit = call takes(&f, w.0)",
            "argument 0 of `takes` is &f, but the function takes mask",
        ),
        (
            "w.0: evv, x.1: tobj",
            "let r.2: unit = call takes(x.1, w.0)",
            "argument 0 of `takes` is `x.1` (tobj), but the function takes mask",
        ),
        (
            "",
            "let d.0: obj = con L #0(&takes)\n  decref d.0",
            "`takes` is used as a value with 0 captures, but its later parameters and its result are not all uniform",
        ),
        (
            "x.0: tobj",
            "let c.1: tobj = closure late(x.0)\n  decref c.1",
            "`late` is used as a value with 1 captures, but its later parameters and its result are not all uniform",
        ),
        (
            "",
            "let c.0: tobj = closure keeps(7)",
            "argument 0 of a closure of `keeps` is 7, but the function takes mask",
        ),
        (
            "m.0: mask",
            "let r.1: tobj = apply m.0(1)",
            "the callee of an apply is `m.0` (mask), but an apply takes tobj",
        ),
        (
            "m.0: mask, c.1: tobj",
            "let r.2: tobj = apply c.1(m.0)",
            "argument 0 of an apply is `m.0` (mask), but an apply takes tobj",
        ),
        (
            "m.0: mask",
            "let d.1: obj = con L #0(m.0)",
            "argument 0 of a con of `L` #0 is `m.0` (mask), but the layout has tobj",
        ),
        (
            "m.0: mask",
            "let b.1: tobj = box m.0",
            "`m.0` (mask) is boxed, but only int, float and enum values and Int and Float constants can be",
        ),
        (
            "m.0: mask",
            "dup m.0",
            "`m.0` is duplicated but is not reference counted",
        ),
        (
            "m.0: mask",
            "decref m.0",
            "`m.0` is released but is not reference counted",
        ),
    ] {
        assert_eq!(
            body(params, &format!("  {line}\n")),
            Err(format!("{message} in `g`")),
            "{line}"
        );
    }
    assert_eq!(
        jump("7"),
        Err("a jump to b1 passes 7 to `m.1` (mask) in `g`".into())
    );
    for (g, message) in [
        (
            "fn g(m.0: mask) -> mask {\n  return m.0\n}\n",
            "the function returns mask",
        ),
        (
            "fn g(m.0: mask) -> tobj {\n  return m.0\n}\n",
            "`m.0` (mask) is returned from a function that returns tobj",
        ),
        (
            "fn g(x.0: obj) -> unit {\n  switch x.0 L { #0(m.1: mask) -> b1 }\nb1:\n  return ()\n}\n",
            "field 0 of `L` #0 is `m.1` (mask), but the layout has tobj",
        ),
        (
            "fn g(x.0: obj) -> unit {\n  unpack x.0 L #0(m.1: mask)\n  return ()\n}\n",
            "field 0 of `L` #0 is `m.1` (mask), but the layout has tobj",
        ),
        (
            "fn g() -> unit {\n  let (n.0: int, m.1: mask) = call two()\n  return ()\n}\nfn two() -> (int, tobj) {\n  return (1, ())\n}\n",
            "`m.1` is mask, but it is not bound by a primitive that returns mask",
        ),
    ] {
        assert_eq!(check(&mask_program(g)), Err(format!("{message} in `g`")));
    }
    // boxの挿入より前の段は、戻らない束縛をどの値の位置にも通すが、`mask`の位置には通さない
    let never = |repr: &str| {
        check_lowered(&format!(
            "effect Fail {{ never fail(unit) -> never }}\nentry f\nfn f() -> unit {{\n  let x.0: obj = clause Fail.fail(())\n  jump b1(x.0)\nb1(m.1: {repr}):\n  return ()\n}}\n"
        ))
    };
    assert_eq!(never("int"), Ok(()));
    assert_eq!(
        never("mask"),
        Err("a jump to b1 passes `x.0` (obj) to `m.1` (mask) in `f`".into())
    );
}

/// 配置と操作は`mask`を持たず、`mask`の表の項目は、どの関数も使わなくても確かめる (docs/spec/lir.mdの「verifier」)。
#[test]
fn a_mask_is_in_no_declaration_and_every_table_entry_is_checked() {
    let whole = |head: &str| {
        check(&format!(
            "{head}entry f\nfn f() -> unit {{\n  return ()\n}}\n"
        ))
    };
    let table = |items: &str| {
        whole(&format!(
            "effect E {{ op(int) -> int }}\neffect F {{ op(int) -> int }}\nmask #0 = [{items}]\n"
        ))
    };
    assert_eq!(table("E, F@1*2"), Ok(()));
    for (result, message) in [
        (
            whole("layout L { L(mask) }\n"),
            "the layout `L` has a field of mask in `L`",
        ),
        (
            check("layout S { S(tobj) }\nentry f\nfn f(x.0: S{mask}) -> unit {\n  return ()\n}\n"),
            "the struct shape of `S` has a leaf of mask in `S`",
        ),
        (
            whole("effect G { op(mask) -> int }\n"),
            "the operation `G.op` takes mask in `G`",
        ),
        (
            whole("effect G { op(int) -> mask }\n"),
            "the operation `G.op` returns mask in `G`",
        ),
        (
            table("#7"),
            "the mask `[#7]` names effect 7, which is not in the effect table in `mask #0`",
        ),
        (
            table("F, E"),
            "the mask `[F, E]` is not in ascending effect order in `mask #0`",
        ),
        (
            table("E, E@1"),
            "the mask `[E, E@1]` is not in ascending effect order in `mask #0`",
        ),
    ] {
        assert_eq!(result, Err(message.into()));
    }
    // 次の2つはテキストに書けないので、読んだ後に表へ入れる
    let interned = |items: Vec<MaskItem>| {
        let mut program =
            read("effect E { op(int) -> int }\nentry f\nfn f() -> unit {\n  return ()\n}\n");
        program.masks.intern(items);
        verify(&program).map_err(|error| error.to_string())
    };
    let item = |skip| MaskItem {
        effect: 0,
        keep: 0,
        skip,
    };
    assert_eq!(interned(vec![item(1)]), Ok(()));
    assert_eq!(
        interned(Vec::new()),
        Err("the mask `[]` masks no effect in `mask #0`".into())
    );
    assert_eq!(
        interned(vec![item(0)]),
        Err("the mask `[E*0]` has an item that skips no handler in `mask #0`".into())
    );
}

/// 節の関数は、捕獲にも、evidenceの位置にも、操作の引数の位置にも`mask`を取らない。実行系は節に一様な捕獲と操作の引数を
/// 渡すので、`mask`の引数は番地でない語を受ける (docs/spec/lir.mdの「エントリの関数の印」)。
#[test]
fn a_clause_parameter_is_not_a_mask() {
    let clause = |params: &str, body: &str| {
        check(&format!(
            "{COUNTER}{ENTRY}internal clause Counter.put fn g({params}) -> unit {{\n{body}  return ()\n}}\n"
        ))
    };
    assert_eq!(
        clause(
            "c.0: tobj, e.1: cev, n.2: int",
            "  decref c.0\n  decref e.1\n"
        ),
        Ok(())
    );
    for (params, body, index) in [
        ("m.0: mask, e.1: cev, n.2: int", "  decref e.1\n", 0),
        ("e.0: cev, m.1: mask", "  decref e.0\n", 1),
        ("m.0: mask, n.1: int", "", 0),
    ] {
        assert_eq!(
            clause(params, body),
            Err(format!(
                "`g` is a clause of `Counter.put`, but its parameter {index} is mask in `g`"
            )),
            "{params}"
        );
    }
}

/// 実行系が入る関数は`mask`を取らない。実行系は引数に値の語だけを渡す (docs/spec/lir.mdの「verifier」)。
#[test]
fn an_entered_function_takes_no_mask() {
    let entered = |name: &str, param: &str| {
        let entry = if name == "entry$main" { "" } else { ENTRY };
        let head = if entry.is_empty() {
            "entry entry$main\n"
        } else {
            ""
        };
        check(&format!(
            "{head}{entry}fn {name}({param}) -> unit {{\n  return ()\n}}\n"
        ))
    };
    let names = eml_extern::RuntimeEntry::ALL
        .iter()
        .map(|entry| entry.name());
    for name in names.chain(["entry$main"]) {
        assert_eq!(entered(name, "n.0: int"), Ok(()), "{name}");
        assert_eq!(
            entered(name, "m.0: mask"),
            Err(format!(
                "`{name}` is entered by the run time, but its parameter 0 is mask in `{name}`"
            ))
        );
    }
    // ほかの関数は`mask`を取れる
    assert_eq!(entered("g", "m.0: mask"), Ok(()));
}

/// 数えない変数には手放す参照がないので、呼んだ側から借りていなくても貸せる。`jump`でも末尾呼び出しでも同じである
/// (docs/spec/lir.mdの「借用の推論」)。
#[test]
fn an_uncounted_variable_is_lent_without_being_borrowed() {
    let jump = |arg: &str, param: &str| {
        format!(
            "entry f\nfn f(x.0: {arg}) -> int {{\n  jump b1(x.0)\nb1(borrowed y.1: {param}):\n  return 0\n}}\n"
        )
    };
    let tail = |arg: &str, param: &str| {
        format!(
            "entry f\nfn f(x.0: {arg}) -> int {{\n  tail call g(x.0)\n}}\nfn g(borrowed y.0: {param}) -> int {{\n  return 0\n}}\n"
        )
    };
    assert_eq!(check_borrowed(&jump("unit", "tobj")), Ok(()));
    assert_eq!(check_borrowed(&tail("unit", "tobj")), Ok(()));
    for counted in ["obj", "tobj"] {
        assert_eq!(
            check_borrowed(&jump(counted, "tobj")),
            Err("`x.0` is passed to the borrowed parameter `y.1` of b1, but it is not borrowed from the caller in `f`".to_string())
        );
        assert_eq!(
            check_borrowed(&tail(counted, "tobj")),
            Err("`x.0` is lent to `g` by a tail call, but it is not borrowed from the caller in `f`".to_string())
        );
    }
}

/// 数えない値を、数える位置に変換なしで渡せる組は`unit`から`tobj`だけである。`unit`の語は即値の`()`なので、RCの命令は
/// 何もしない。数えない変数を貸せる規則はこの組だけを前提にする (docs/spec/lir.mdの「借用の推論」)。
#[test]
fn only_unit_is_compatible_with_a_counted_repr_without_a_count() {
    let reprs = [
        Repr::Obj,
        Repr::TObj,
        Repr::Int,
        Repr::Float,
        Repr::Enum,
        Repr::Unit,
        Repr::Ev,
        Repr::Cev,
        Repr::Rev,
        Repr::Evv,
        Repr::Mask,
        Repr::Token,
        Repr::Struct(StructId(0)),
    ];
    for repr in reprs {
        // 新しいReprを足したら、ここがコンパイルを止める。上の並びにも足す
        match repr {
            Repr::Obj
            | Repr::TObj
            | Repr::Int
            | Repr::Float
            | Repr::Enum
            | Repr::Unit
            | Repr::Ev
            | Repr::Cev
            | Repr::Rev
            | Repr::Evv
            | Repr::Mask
            | Repr::Token
            | Repr::Struct(_) => {}
        }
    }
    let mixed: Vec<(Repr, Repr)> = reprs
        .iter()
        .flat_map(|&from| reprs.map(|to| (from, to)))
        .filter(|(from, to)| from.compatible(*to) && !from.is_rc() && to.is_rc())
        .collect();
    assert_eq!(mixed, [(Repr::Unit, Repr::TObj)]);
}

/// 領域を開き、本体のセルに触ってから、持ち主を手放す。`consumed`は本体の前に、`released`は本体の後に置く文である。
fn region(consumed: &str, released: &str) -> String {
    format!(
        "\
effect std.Arena.Heap {{}}
entry f
fn f(s.0: obj) -> obj {{
  let t.1: obj lin = extern std.Arena.arenaNew(())
  let t.2: int = extern std.Arena.arenaOpen(t.1)
{consumed}  let t.3: int = extern std.Arena.ref(t.2, s.0)
  let t.4: obj = extern std.Arena.get(t.3)
{released}  return t.4
}}
"
    )
}

/// 領域の持ち主の`drop`は、本体の後の`arenaAfter`より前に動かせない。`Region`の語も`Ref`も数えない値なので、
/// verifierは`arenaOpen`と`drop`の間に持ち主の使用を見ない。行を除いた同じ誤りは受け入れるので、`drop`を上へ動かす
/// パスの誤りを止めるのは、この行だけである (docs/spec/lir.mdの「verifier」)。
#[test]
fn a_region_owner_cannot_be_released_before_the_row_after_its_body() {
    const AFTER: &str = "  let t.5: obj lin = extern std.Arena.arenaAfter(t.1)\n";
    let drop = |var: &str| format!("  let t.6: unit = drop {var}\n");
    let refused = |consumed: &str, released: &str| check(&region(consumed, released)).unwrap_err();
    let after = format!("{AFTER}{}", drop("t.5"));
    assert_eq!(check(&region("", &after)), Ok(()));
    assert_eq!(check(&region("", &drop("t.1"))), Ok(()));
    insta::assert_snapshot!(refused(&drop("t.5"), AFTER), @"`t.4` is used outside its scope in `f`");
    insta::assert_snapshot!(refused(&drop("t.1"), AFTER), @"`t.1` is used after it was moved in `f`");
    assert_eq!(check(&region(&drop("t.1"), "")), Ok(()));
}
