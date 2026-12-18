//! LIR のテキストの形 (docs/implementation/testing.md の「LIR のテキストの形」)。`parse` が読んだものを
//! `pretty` で表示すると元のテキストに戻ることと、構文の誤りの報告を確かめる。

use std::num::NonZeroU32;

use eml_lir::Lends;
use eml_lir::{At, Call, Program, Rhs, ScopeId, Stmt, StmtKind, Term, TermKind};
use eml_lir::{Atom, CasePattern, Ctor, FloatBits, FnIdx, LayoutId, MaskItem, OpRet, Prim, VarId};
use eml_lir::{BlockId, Loc, Mark, ParseError, Repr, Reuse, StructShape, verify};
use eml_lir::{Scope, Source, SourceId, SourceKind, Span};
use eml_lir::{parse, pretty, pretty_with_origins};

/// 読んで表示し直すと元に戻ることを確かめ、読んだプログラムを返す。
fn round_trip(text: &str) -> Program {
    let program = parse(text).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(pretty(&program), text);
    program
}

fn parse_error(text: &str) -> ParseError {
    match parse(text) {
        Ok(program) => panic!("expected an error, read:\n{}", pretty(&program)),
        Err(error) => error,
    }
}

fn v(n: u32) -> Atom {
    Atom::Var(VarId(n))
}

const SPEC_EXAMPLE: &str = "\
layout core.Prelude.Bool { False, True }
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

#[test]
fn positions_are_printed_only_on_request() {
    let program = parse(SPEC_EXAMPLE).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(pretty_with_origins(&program), SPEC_EXAMPLE);
    assert_eq!(
        pretty(&program),
        SPEC_EXAMPLE.replace(" @\"main.em\":2:20", "")
    );
    assert_eq!(program.files, ["main.em"]);
    let f = &program.functions[0];
    assert_eq!(f.params(), [VarId(0)]);
    assert_eq!(f.rets[0].0, Repr::Int);
    assert_eq!(f.blocks.len(), 4);
    assert_eq!(f.block(BlockId(3)).params, [VarId(3)]);
    assert_eq!(
        f.block(BlockId(2)).stmts[0],
        Stmt::new(
            At::at(
                Loc {
                    file: 0,
                    line: NonZeroU32::new(2).unwrap(),
                    column: 20,
                },
                ScopeId::ROOT,
            ),
            StmtKind::Let {
                var: VarId(2),
                rhs: Rhs::Extern {
                    ext: eml_extern::Extern::IntAdd.into(),
                    args: vec![v(0), Atom::Int(1)],
                },
            },
        )
    );
}

#[test]
fn paths_are_numbered_in_order_of_appearance() {
    let text = "\
fn f(x.0: int) -> int {
  let a.1: int = extern \"core.Prelude.Num Int.+\"(x.0, 1) @\"b.em\":1:1
  let b.2: int = extern \"core.Prelude.Num Int.+\"(a.1, 1) @\"a.em\":3:4
  let c.3: int = extern \"core.Prelude.Num Int.+\"(b.2, 1) @\"b.em\":5:6
  return c.3
}
";
    let program = parse(text).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(pretty_with_origins(&program), text);
    assert_eq!(program.files, ["b.em", "a.em"]);
}

#[test]
fn every_repr_round_trips() {
    let program = round_trip(
        "\
fn f(a.0: obj, b.1: tobj, c.2: int, d.3: enum, e.4: unit) -> unit {
  return e.4
}
",
    );
    let reprs: Vec<Repr> = program.functions[0]
        .vars
        .iter()
        .map(|var| var.repr)
        .collect();
    assert_eq!(
        reprs,
        [Repr::Obj, Repr::TObj, Repr::Int, Repr::Enum, Repr::Unit]
    );
    assert!(Repr::Obj.is_rc() && Repr::TObj.is_rc());
    assert!(!Repr::Int.is_rc() && !Repr::Enum.is_rc() && !Repr::Unit.is_rc());
}

/// 構造体の Repr は配置の名前と、フィールドごとの Repr と印で書く。同じ中身の形は1つの番号になる
/// (docs/spec/lir.md の「構造体の形」)。
#[test]
fn struct_text_round_trips() {
    let program = round_trip(
        "\
layout Vec3 { Vec3(float, float, float) }
layout (,) { (,)(tobj, tobj) }
fn f(a.0: Vec3{float, float, float}, p.1: (,){int, obj lin} lin) -> Vec3{float, float, float} {
  let b.2: Vec3{float, float, float} = con Vec3 #0(1.5, 2.5, 3.5)
  let q.3: (,){Vec3{float, float, float}, unit} = con (,) #0(b.2, ())
  unpack p.1 (,) #0(n.4: int, s.5: obj lin)
  return a.0
}
",
    );
    let vars = &program.functions[0].vars;
    let Repr::Struct(vec3) = vars[0].repr else {
        panic!("expected a struct, found {:?}", vars[0].repr);
    };
    assert_eq!(vars[2].repr, vars[0].repr);
    assert_eq!(program.functions[0].rets[0].0, vars[0].repr);
    assert_eq!(
        *program.structs.shape(vec3),
        StructShape {
            layout: LayoutId(0),
            fields: vec![(Repr::Float, Mark::Unr); 3],
        }
    );
    let Repr::Struct(pair) = vars[1].repr else {
        panic!("expected a struct, found {:?}", vars[1].repr);
    };
    assert_eq!(
        *program.structs.shape(pair),
        StructShape {
            layout: LayoutId(1),
            fields: vec![(Repr::Int, Mark::Unr), (Repr::Obj, Mark::Lin)],
        }
    );
    let Repr::Struct(nested) = vars[3].repr else {
        panic!("expected a struct, found {:?}", vars[3].repr);
    };
    assert_eq!(
        program.structs.shape(nested).fields,
        [(Repr::Struct(vec3), Mark::Unr), (Repr::Unit, Mark::Unr)]
    );
    assert_eq!(Repr::Struct(vec3).name(), "struct");
    assert!(Repr::Struct(vec3).needs_box() && !Repr::Struct(vec3).is_rc());
    // 構造体の配置は宣言した配置でなければならない
    assert_eq!(
        parse_error("fn f(a.0: Vec3{float}) -> unit {\n  return ()\n}\n"),
        ParseError {
            line: 1,
            message: "unknown layout `Vec3`".to_string(),
        }
    );
}

#[test]
fn a_let_round_trips() {
    let program = round_trip(
        "\
layout P { P(obj, int) }
fn f(x.0: obj) -> obj {
  let y.1: obj = con P #0(x.0, 2)
  return y.1
}
",
    );
    assert_eq!(
        program.functions[0].blocks[0].stmts,
        [Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(1),
                rhs: Rhs::Con {
                    ctor: Ctor {
                        layout: LayoutId(0),
                        tag: 0,
                    },
                    args: vec![v(0), Atom::Int(2)],
                    reuse: None,
                },
            }
        )]
    );
}

#[test]
fn an_unpack_round_trips() {
    let program = round_trip(
        "\
layout (,) { (,)(tobj, tobj) }
fn f(p.0: obj) -> int {
  unpack p.0 (,) #0(a.1: int, s.2: obj)
  decref s.2
  return a.1
}
",
    );
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Unpack {
                value: VarId(0),
                ctor: Ctor {
                    layout: LayoutId(0),
                    tag: 0,
                },
                fields: vec![VarId(1), VarId(2)],
            }
        )
    );
    // フィールドのない `Unpack` と表にない配置は verifier が拒む。テキストには書ける
    round_trip("fn f(p.0: obj) -> unit {\n  unpack p.0 #0 #3()\n  return ()\n}\n");
}

#[test]
fn a_dup_round_trips() {
    let program = round_trip(
        "\
fn f(s.0: obj) -> obj {
  dup s.0
  let t.1: obj = extern core.Prelude.++(s.0, s.0)
  return t.1
}
",
    );
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(At::NONE, StmtKind::Dup(VarId(0)))
    );
}

#[test]
fn a_decref_round_trips() {
    let program = round_trip("fn f(s.0: obj) -> unit {\n  decref s.0\n  return ()\n}\n");
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(At::NONE, StmtKind::Decref(VarId(0)))
    );
}

#[test]
fn a_release_round_trips() {
    let program = round_trip(
        "\
layout (,) { (,)(tobj, tobj) }
fn f(p.0: obj) -> obj {
  unpack p.0 (,) #0(a.1: obj, b.2: obj)
  release p.0 (,) #0(a.1, _)
  return a.1
}
",
    );
    let release = &program.functions[0].blocks[0].stmts[1];
    assert_eq!(
        *release,
        Stmt::new(
            At::NONE,
            StmtKind::Release {
                value: VarId(0),
                ctor: Ctor {
                    layout: LayoutId(0),
                    tag: 0,
                },
                fields: vec![Some(VarId(1)), None],
                token: None,
                unboxed: false,
            }
        )
    );
    // `dup` や `decref` と同じく、変数を定義せず、値の使いにも数えない
    assert!(release.kind.defs().next().is_none());
    let mut atoms = Vec::new();
    release.kind.for_each_atom(|atom| atoms.push(atom));
    assert!(atoms.is_empty());
}

#[test]
fn a_release_that_keeps_nothing_does_not_parse() {
    for fields in ["_, _", ""] {
        let error = parse_error(&format!(
            "fn f(p.0: obj) -> unit {{\n  release p.0 #0 #0({fields})\n  return ()\n}}\n"
        ));
        assert_eq!(error.line, 2);
        assert_eq!(error.message, "a release keeps no field; write `decref`");
    }
}

#[test]
fn a_release_names_variables_without_reprs() {
    let error = parse_error("fn f(p.0: obj) -> unit {\n  release p.0 #0 #0(1)\n  return ()\n}\n");
    assert_eq!(error.message, "expected a variable `name.N`, found `1`");
    let error =
        parse_error("fn f(p.0: obj) -> unit {\n  release p.0 #0 #0(a.1: obj)\n  return ()\n}\n");
    assert_eq!(error.message, "expected a variable `name.N`, found `a.1:`");
}

#[test]
fn a_return_round_trips() {
    let program = round_trip(
        "\
fn f() -> tobj {
  return &g
}
fn g(x.0: int) -> int {
  return -3
}
",
    );
    assert_eq!(
        program.functions[0].blocks[0].term,
        Term::new(At::NONE, TermKind::Return(Atom::Fn(FnIdx(1))))
    );
    assert_eq!(
        program.functions[1].blocks[0].term,
        Term::new(At::NONE, TermKind::Return(Atom::Int(-3)))
    );
}

#[test]
fn a_tail_call_round_trips() {
    let program = round_trip(
        "\
fn f(c.0: tobj) -> int {
  tail apply c.0(1)
}
",
    );
    assert_eq!(
        program.functions[0].blocks[0].term,
        Term::new(
            At::NONE,
            TermKind::TailCall(Call::Apply {
                callee: v(0),
                args: vec![Atom::Int(1)],
                yields: false,
                prompt: None,
            })
        )
    );
}

/// 縮約は EP の後に走るので、末尾呼び出しは `mask` を持たない。
#[test]
fn a_tail_call_takes_no_mask() {
    let error = parse_error(
        "effect State { get(tobj) -> tobj }\nfn f(c.0: tobj) -> int {\n  tail mask [State] apply c.0(1)\n}\n",
    );
    assert_eq!(error.to_string(), "line 3: expected a call, found `mask`");
}

#[test]
fn a_jump_round_trips() {
    let program = round_trip(
        "\
fn f(x.0: int, s.1: obj) -> obj {
  jump b1()
b1:
  jump b2(x.0, s.1, #1, ())
b2(y.2: int, t.3: obj, e.4: enum, u.5: unit):
  return t.3
}
",
    );
    let f = &program.functions[0];
    assert_eq!(
        f.blocks[0].term,
        Term::new(
            At::NONE,
            TermKind::Jump {
                target: BlockId(1),
                args: Vec::new(),
            }
        )
    );
    assert_eq!(
        f.blocks[1].term,
        Term::new(
            At::NONE,
            TermKind::Jump {
                target: BlockId(2),
                args: vec![v(0), v(1), Atom::Tag(1), Atom::Unit],
            }
        )
    );
    assert_eq!(f.blocks[2].params, [2, 3, 4, 5].map(VarId));
}

#[test]
fn a_switch_on_tags_round_trips() {
    let program = round_trip(
        "\
layout List { Nil, Cons(tobj, tobj) }
fn f(o.0: tobj) -> int {
  switch o.0 List { #0 -> b1, #1(x.1: int, r.2: tobj) -> b2 }
b1:
  return 0
b2:
  return x.1
}
",
    );
    let TermKind::Switch {
        scrutinee,
        layout,
        cases,
        default,
    } = &program.functions[0].blocks[0].term.kind
    else {
        panic!("expected a switch");
    };
    assert_eq!(*scrutinee, v(0));
    assert_eq!(*layout, Some(LayoutId(0)));
    assert_eq!(
        cases
            .iter()
            .map(|case| (case.pattern, case.fields.clone(), case.target))
            .collect::<Vec<_>>(),
        [
            (CasePattern::Tag(0), Vec::new(), BlockId(1)),
            (CasePattern::Tag(1), vec![VarId(1), VarId(2)], BlockId(2)),
        ]
    );
    assert_eq!(*default, None);
}

#[test]
fn a_switch_on_literals_round_trips() {
    let program = round_trip(
        "\
fn f(n.0: int, s.1: obj) -> int {
  switch n.0 { 1 -> b1, -2 -> b2, _ -> b3 }
b1:
  switch s.1 { \"a\" -> b4, \"b\" -> b4, _ -> b4 }
b2:
  return 2
b3:
  switch 3 {}
b4:
  return 4
}
",
    );
    assert_eq!(program.strings, ["a", "b"]);
    let f = &program.functions[0];
    let TermKind::Switch {
        layout,
        cases,
        default,
        ..
    } = &f.blocks[1].term.kind
    else {
        panic!("expected a switch");
    };
    assert_eq!(*layout, None);
    assert_eq!(cases[1].pattern, CasePattern::String(1));
    assert_eq!(*default, Some(BlockId(4)));
}

#[test]
fn a_closure_round_trips() {
    let program = round_trip(
        "\
fn f(x.0: int) -> tobj {
  let c.1: tobj = closure g(x.0)
  return c.1
}
fn g(x.0: int, y.1: int) -> int {
  return y.1
}
",
    );
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(1),
                rhs: Rhs::MakeClosure(FnIdx(1), vec![v(0)]),
            }
        )
    );
}

#[test]
fn a_function_name_with_a_hash_sign_is_quoted() {
    // バージョンの名前 (`f#3`) とハッシュの名前 (`f@#…`) は `#` を含む。`#` はタグの字なので、引用符で囲んで書く
    // (docs/spec/core-ir.md の「変換の規則」)
    let program = round_trip(
        "\
fn \"f#3\"(x.0: int) -> int {
  let y.1: int = call \"g@#0123456789abcdef\"(x.0)
  return y.1
}
fn \"g@#0123456789abcdef\"(x.0: int) -> int {
  return x.0
}
",
    );
    assert_eq!(program.functions[0].name, "f#3");
    assert_eq!(program.functions[1].name, "g@#0123456789abcdef");
}

#[test]
fn quoted_function_names_round_trip() {
    // 単相化の instance の名前は空白と括弧を含むので、引用符で囲んで書く (docs/implementation/testing.md の
    // 「LIR のテキストの形」)
    let program = round_trip(
        "\
fn \"id@[Int, String]\"(x.0: int) -> int {
  let c.1: tobj = closure \"id@[Int, String]\"(x.0)
  let r.2: tobj = apply c.1(&\"id@[Int, String]\")
  let y.3: int = call \"id@[Int, String]\"(x.0)
  tail call \"id@[Int, String]\"(y.3)
}
",
    );
    assert_eq!(program.functions[0].name, "id@[Int, String]");
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(1),
                rhs: Rhs::MakeClosure(FnIdx(0), vec![v(0)]),
            }
        )
    );
}

#[test]
fn an_extern_round_trips() {
    let program = round_trip(
        "\
fn f(s.0: obj) -> unit {
  let t.1: unit = extern std.Prelude.println(s.0)
  return t.1
}
",
    );
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(1),
                rhs: Rhs::Extern {
                    ext: eml_extern::Extern::Println.into(),
                    args: vec![v(0)],
                },
            }
        )
    );
    // 位置のない extern は、位置付きの表示でも位置を出さない
    assert_eq!(
        pretty_with_origins(&program),
        pretty(&program),
        "an extern without a position"
    );
}

#[test]
fn an_extern_with_a_quoted_name_round_trips() {
    // instance の extern の行の名前は空白を含むので、関数の名前と同じく引用符で囲んで書く
    // (docs/spec/core-ir.md の「メソッドの解決」)
    let program = round_trip(
        "\
fn f(a.0: int, b.1: int) -> enum {
  let t.2: enum = extern \"core.Prelude.Eq Int.==\"(a.0, b.1)
  return t.2
}
",
    );
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(2),
                rhs: Rhs::Extern {
                    ext: eml_extern::Extern::IntEq.into(),
                    args: vec![v(0), v(1)],
                },
            }
        )
    );
}

#[test]
fn a_const_round_trips() {
    let program = round_trip(
        "\
fn f() -> obj {
  let s.0: obj = const \"hi\"
  let t.1: obj = const \"hi\"
  return t.1
}
",
    );
    assert_eq!(program.strings, ["hi"]);
    assert_eq!(
        program.functions[0].blocks[0].stmts[1],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(1),
                rhs: Rhs::ConstString(0),
            }
        )
    );
}

#[test]
fn a_con_round_trips() {
    let program = round_trip(
        "\
layout T { A, B, C(int, enum, unit, tobj) }
fn f(x.0: int) -> obj {
  let p.1: obj = con T #2(x.0, #1, (), &f)
  return p.1
}
",
    );
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(1),
                rhs: Rhs::Con {
                    ctor: Ctor {
                        layout: LayoutId(0),
                        tag: 2,
                    },
                    args: vec![v(0), Atom::Tag(1), Atom::Unit, Atom::Fn(FnIdx(0))],
                    reuse: None,
                },
            }
        )
    );
}

#[test]
fn a_drop_round_trips() {
    let program = round_trip(
        "\
fn f(s.0: obj) -> unit {
  let u.1: unit = drop s.0
  return u.1
}
",
    );
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(1),
                rhs: Rhs::Drop(v(0)),
            }
        )
    );
}

#[test]
fn a_box_and_an_unbox_round_trip() {
    let program = round_trip(
        "\
fn f(n.0: int) -> int {
  let b.1: tobj = box n.0
  let c.2: tobj = box 5
  let m.3: int = unbox b.1
  return m.3
}
",
    );
    let stmts = &program.functions[0].blocks[0].stmts;
    assert_eq!(
        stmts[..],
        [
            Stmt::new(
                At::NONE,
                StmtKind::Let {
                    var: VarId(1),
                    rhs: Rhs::Box(v(0)),
                }
            ),
            Stmt::new(
                At::NONE,
                StmtKind::Let {
                    var: VarId(2),
                    rhs: Rhs::Box(Atom::Int(5)),
                }
            ),
            Stmt::new(
                At::NONE,
                StmtKind::Let {
                    var: VarId(3),
                    rhs: Rhs::Unbox(v(1)),
                }
            ),
        ]
    );
    // `unbox` は値を読むだけなので、使いには数えるが消費には数えない
    let mut atoms = Vec::new();
    stmts[2].kind.for_each_atom(|atom| atoms.push(atom));
    assert_eq!(atoms, [v(1)]);
    let callees = program.lends();
    let lends = Lends::new(&program.c_functions, &callees, &program.functions[0]);
    let mut consumed = Vec::new();
    stmts[2]
        .kind
        .for_each_consumed(&lends, |atom| consumed.push(atom));
    assert_eq!(consumed, []);
    let mut consumed = Vec::new();
    stmts[0]
        .kind
        .for_each_consumed(&lends, |atom| consumed.push(atom));
    assert_eq!(consumed, [v(0)]);
}

#[test]
fn an_internal_function_round_trips() {
    let program = round_trip(
        "\
fn f() -> tobj {
  return &f$lambda0
}
internal fn f$lambda0(x.0: tobj) -> tobj {
  return x.0
}
",
    );
    let internal: Vec<bool> = program
        .functions
        .iter()
        .map(|function| function.internal)
        .collect();
    assert_eq!(internal, [false, true]);
    let error = parse_error("internal f() -> int {\n  return 1\n}\n");
    assert_eq!(error.line, 1);
    assert_eq!(error.message, "expected `fn`, found `f`");
}

#[test]
fn a_direct_call_round_trips() {
    let program = round_trip(
        "\
fn f(x.0: int) -> int {
  let y.1: int = call f(x.0)
  tail call f(y.1)
}
",
    );
    assert_eq!(
        program.functions[0].blocks[0].term,
        Term::new(
            At::NONE,
            TermKind::TailCall(Call::Direct(FnIdx(0), vec![v(1)]))
        )
    );
}

#[test]
fn an_apply_round_trips() {
    let program = round_trip(
        "\
fn f(c.0: tobj) -> int {
  let t.1: int = apply c.0(1, 2)
  tail apply ()(t.1)
}
",
    );
    let f = &program.functions[0];
    assert_eq!(
        f.blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(1),
                rhs: Rhs::Call(Call::Apply {
                    callee: v(0),
                    args: vec![Atom::Int(1), Atom::Int(2)],
                    yields: false,
                    prompt: None,
                }),
            }
        )
    );
    assert_eq!(
        f.blocks[0].term,
        Term::new(
            At::NONE,
            TermKind::TailCall(Call::Apply {
                callee: Atom::Unit,
                args: vec![v(1)],
                yields: false,
                prompt: None,
            })
        )
    );
}

/// エントリのブロックを除いて、ブロックは書いた順に `b1`、`b2`、… と番号が付く。
#[test]
fn labels_follow_the_order_of_the_blocks() {
    let error = parse_error("fn f() -> int {\n  jump b2()\nb2:\n  return 1\n}\n");
    assert_eq!(error.line, 3);
    assert_eq!(error.message, "expected the label `b1`, found `b2:`");

    let error = parse_error(
        "fn f() -> int {\n  jump b1()\nb1:\n  return 1\nb1(x.0: int):\n  return x.0\n}\n",
    );
    assert_eq!(error.line, 5);
    assert_eq!(error.message, "expected the label `b2`, found `b1`");
}

#[test]
fn a_jump_to_an_unknown_block_is_an_error() {
    let error = parse_error("fn f() -> int {\n  jump b1()\nb1:\n  jump b5(1)\n}\n");
    assert_eq!(error.line, 4);
    assert_eq!(error.message, "unknown block `b5`");
}

/// parser は構文だけを検査する。後ろ向きの辺、エントリへ向かう辺、引数の数の誤り、見えない変数の使用、フィールドの数の
/// 違う case は verifier に報告させるため、読めなければならない。
#[test]
fn ill_formed_blocks_parse() {
    round_trip(
        "\
fn f(x.0: int) -> int {
  switch x.0 { 1 -> b1, _ -> b2 }
b1:
  jump b0(x.0, y.5)
b2(z.1: int):
  jump b1(z.1)
}
",
    );
}

#[test]
fn a_right_hand_side_needs_a_keyword() {
    let error = parse_error("fn f(x.0: int) -> int {\n  let y.1: int = x.0\n  return y.1\n}\n");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "expected a right-hand side, found `x.0`");
}

#[test]
fn a_binder_needs_a_repr() {
    let error = parse_error("fn f(x.0) -> int {\n  return x.0\n}\n");
    assert_eq!(error.line, 1);
    assert_eq!(error.message, "expected `name.N:`, found `x.0`");

    let error = parse_error("fn f(x.0: boxed) -> int {\n  return x.0\n}\n");
    assert_eq!(
        error.message,
        "expected a repr (obj, tobj, ev, cev, rev, evv, int, float, enum or unit), found `boxed`"
    );

    let error = parse_error("fn f(x.0: int) {\n  return x.0\n}\n");
    assert_eq!(error.message, "expected `->`, found `{`");
}

#[test]
fn names_may_end_with_digits() {
    let program = round_trip("fn f(x10.3: int, $0.0: int) -> int {\n  return x10.3\n}\n");
    let vars = &program.functions[0].vars;
    assert_eq!(vars[3].name, "x10");
    assert_eq!(vars[0].name, "$0");
}

#[test]
fn string_escapes_round_trip() {
    // `{:?}` は表示できる文字 (絵文字) をそのまま書き、表示できない文字 (DEL) を `\u{…}` で書く
    round_trip(
        "fn f() -> obj {\n  let s.0: obj = const \"a\\\"b\\\\c\\nd\u{1f600}\\u{7f}\"\n  return s.0\n}\n",
    );
}

#[test]
fn an_operation_needs_its_reprs() {
    let program =
        parse("effect E { a/b(int, tobj) -> unit }\nfn f() -> int {\n  return 1\n}\n").unwrap();
    let operation = &program.effects[0].operations[0];
    assert_eq!(operation.name, "a/b");
    assert_eq!(operation.params, [Repr::Int, Repr::TObj]);
    assert_eq!(operation.ret, OpRet::Repr(Repr::Unit));

    let error = parse_error("effect E { ask }\n");
    assert_eq!(error.line, 1);
    assert_eq!(error.message, "expected `(`, found `}`");

    let error = parse_error("effect E { ask -> tobj }\n");
    assert_eq!(error.message, "expected `(`, found `->`");

    let error = parse_error("effect E { ask(unit) }\n");
    assert_eq!(error.message, "expected `->`, found `}`");

    let error = parse_error("effect E { ask(x) -> tobj }\n");
    assert_eq!(
        error.message,
        "expected a repr (obj, tobj, ev, cev, rev, evv, int, float, enum or unit), found `x`"
    );
}

#[test]
fn an_unknown_function_is_an_error_with_its_line() {
    let error = parse_error("fn f() -> int {\n  tail call g(1)\n}\n");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "unknown function `g`");
}

#[test]
fn a_function_value_round_trips_even_before_its_definition() {
    round_trip(
        "\
fn f() -> int {
  let c.0: tobj = closure g()
  tail apply &g(1)
}
fn g(x.0: int) -> int {
  return x.0
}
",
    );
}

#[test]
fn a_function_value_of_an_unknown_function_is_an_error_with_its_line() {
    let error = parse_error("fn f() -> tobj {\n  return &g\n}\n");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "unknown function `g`");
}

#[test]
fn a_variable_number_beyond_the_limit_is_an_error_with_its_line() {
    let error = parse_error("fn f() -> int {\n  return x.4000000000\n}\n");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "variable number 4000000000 is too large");
}

#[test]
fn a_variable_number_beyond_u32_is_too_large() {
    let error = parse_error("fn f(x.4294967296: int) -> int {\n  return 1\n}\n");
    assert_eq!(error.line, 1);
    assert_eq!(error.message, "variable number 4294967296 is too large");
}

/// 表示し直すと元のテキストに戻らない整数の書き方は読まない。
#[test]
fn integers_are_written_as_they_print() {
    for (text, word) in [
        ("fn f() -> int {\n  return 007\n}\n", "007"),
        ("fn f() -> int {\n  return -0\n}\n", "-0"),
        (
            "fn f(n.0: int) -> int {\n  switch n.0 { 01 -> b1, _ -> b2 }\nb1:\n  return 1\nb2:\n  return 0\n}\n",
            "01",
        ),
    ] {
        let error = parse_error(text);
        assert_eq!(error.line, 2, "{text}");
        assert_eq!(
            error.message,
            format!("`{word}` is not written as an integer prints (no leading 0, no `-0`)")
        );
    }
    round_trip("fn f() -> int {\n  return -10\n}\n");
}

/// `float` の定数は Rust の `{:?}` の形で書く。`inf`、`-inf`、`NaN` と、数字か `-` と数字で始まる整数でない語が定数
/// である。`x.0` は名前が数字で始まらないので、変数のままである。
#[test]
fn float_constants_round_trip() {
    let program = round_trip(
        "\
layout F { F(float, float, float, float, float, float, float) }
fn f(x.0: float) -> obj {
  let y.1: obj = con F #0(1.5, -0.0, 1e16, inf, -inf, NaN, x.0)
  return y.1
}
",
    );
    let StmtKind::Let {
        rhs: Rhs::Con { args, .. },
        ..
    } = &program.functions[0].blocks[0].stmts[0].kind
    else {
        panic!("expected a con");
    };
    let bits = |x: f64| Atom::Float(FloatBits(x.to_bits()));
    assert_eq!(
        args[..],
        [
            bits(1.5),
            bits(-0.0),
            bits(1e16),
            bits(f64::INFINITY),
            bits(f64::NEG_INFINITY),
            bits(f64::NAN),
            v(0),
        ]
    );
    assert_eq!(program.functions[0].vars[0].repr, Repr::Float);
    assert!(!Repr::Float.is_rc() && Repr::Float.needs_box());
}

/// 数字か `-` と数字で始まり、整数でも表示と同じ形の浮動小数でもない語は、浮動小数の書き方の誤りにする。
#[test]
fn floats_are_written_as_they_print() {
    for word in ["1.50", "-1.50", "1e+16", "1.0e16", "1E16", "1.", "2x"] {
        let error = parse_error(&format!("fn f() -> float {{\n  return {word}\n}}\n"));
        assert_eq!(error.line, 2, "{word}");
        assert_eq!(
            error.message,
            format!("`{word}` is not a float constant in Rust `{{:?}}` form"),
        );
    }
}

#[test]
fn malformed_declarations_names_and_strings_are_errors_with_their_lines() {
    let cases = [
        (
            "effect A { a(tobj) -> tobj }\neffect A { b(tobj) -> tobj }\nfn f() -> int {\n  return 1\n}\n",
            2,
            "effect `A` is declared twice",
        ),
        (
            "effect A { a(tobj) -> tobj,\n  a(tobj, tobj) -> tobj }\nfn f() -> int {\n  return 1\n}\n",
            2,
            "operation `a` is declared twice",
        ),
        (
            "fn f() -> int {\n  return 1\n}\nfn f() -> int {\n  return 2\n}\n",
            4,
            "function `f` is defined twice",
        ),
        (
            "fn f() -> int {\n  let x.0: int = extern core.Prelude.nope(1)\n  return x.0\n}\n",
            2,
            "unknown extern `core.Prelude.nope`",
        ),
        (
            "fn f() -> obj {\n  let s.0: obj = const \"abc\n  return s.0\n}\n",
            2,
            "a string is not closed",
        ),
        (
            "fn f() -> obj {\n  let s.0: obj = const \"\\u{110000}\"\n  return s.0\n}\n",
            2,
            "a `\\u{…}` escape is not a character",
        ),
    ];
    for (text, line, message) in cases {
        let error = parse_error(text);
        assert_eq!(
            (error.line, error.message.as_str()),
            (line, message),
            "{text}"
        );
    }
}

#[test]
fn the_entry_is_entry_main_wherever_it_is_written() {
    let program =
        parse("fn f() -> unit {\n  return ()\n}\nfn entry$main() -> unit {\n  tail call f()\n}\n")
            .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(program.entry, FnIdx(1));
}

/// どの呼び出しもキーワードで始まるので、キーワードと同じ名前の関数も `call` で呼べる。
#[test]
fn a_function_named_like_a_keyword_is_called_with_call() {
    let text = "\
fn apply(x.0: int) -> int {
  return x.0
}
fn mask(x.0: int) -> int {
  return x.0
}
fn f() -> int {
  let t.0: int = call apply(1)
  tail call mask(t.0)
}
";
    let program = round_trip(text);
    assert_eq!(
        program.functions[2].blocks[0].term,
        Term::new(
            At::NONE,
            TermKind::TailCall(Call::Direct(FnIdx(1), vec![v(0)]))
        )
    );
}

#[test]
fn one_variable_number_with_two_names_is_an_error() {
    let error = parse_error("fn f(x.0: int) -> int {\n  return y.0\n}\n");
    assert_eq!(error.line, 2);
    assert_eq!(
        error.message,
        "variable 0 is written both as `x.0` and `y.0`"
    );
}

#[test]
fn one_variable_bound_with_two_reprs_is_an_error() {
    let error =
        parse_error("fn f(x.0: obj) -> int {\n  let x.0: int = con #0 #0(1)\n  return x.0\n}\n");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "`x.0` is bound both as `obj` and `int`");
}

#[test]
fn one_variable_bound_with_two_marks_is_an_error() {
    let error =
        parse_error("fn f(x.0: obj lin) -> obj {\n  let x.0: obj = const \"a\"\n  return x.0\n}\n");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "`x.0` is bound with two different marks");
}

#[test]
fn variable_numbers_that_do_not_appear_are_filled() {
    let program = round_trip("fn f(x.0: int, y.3: obj) -> int {\n  return x.0\n}\n");
    let vars = &program.functions[0].vars;
    assert_eq!(vars.len(), 4);
    for filler in &vars[1..3] {
        assert_eq!((filler.name.as_str(), filler.repr), ("", Repr::Unit));
    }
    assert_eq!((vars[3].name.as_str(), vars[3].repr), ("y", Repr::Obj));
}

#[test]
fn an_unclosed_brace_is_an_error_at_the_end() {
    let error = parse_error("fn f() -> int {\n  return 1\n");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "expected `}`, found the end of the text");
}

#[test]
fn a_block_without_a_terminator_is_an_error() {
    let error = parse_error("fn f() -> int {\n  let x.0: obj = const \"a\"\n}\n");
    assert_eq!(error.line, 3);
    assert_eq!(
        error.message,
        "expected a statement; a block ends with return, tail, jump or switch, found `}`"
    );

    let error = parse_error(
        "fn f() -> int {\n  jump b1()\nb1:\n  let x.0: obj = const \"a\"\nb2:\n  return 1\n}\n",
    );
    assert_eq!(error.line, 5);
    assert_eq!(error.message, "expected a statement, found `b2:`");
}

#[test]
fn lir_successors_and_atoms_come_in_a_fixed_order() {
    let program = parse(
        "\
fn f(o.0: tobj, i.1: int, b.2: tobj, a.3: tobj, r.4: tobj) -> int {
  let t.5: int = call g(i.1)
  unpack o.0 #0 #0(x.6: int)
  switch t.5 { 1 -> b2, 2 -> b1, _ -> b3 }
b1:
  jump b3(x.6, 7)
b2:
  tail apply b.2(x.6)
b3:
  return 0
}
fn g(i.0: int) -> int {
  return i.0
}
",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let f = &program.functions[0];

    let successors: Vec<BlockId> = f.blocks[0].term.kind.successors().collect();
    assert_eq!(successors, [2, 1, 3].map(BlockId));
    let successors: Vec<BlockId> = f.blocks[1].term.kind.successors().collect();
    assert_eq!(successors, [BlockId(3)]);
    assert_eq!(f.blocks[2].term.kind.successors().count(), 0);

    let mut atoms = Vec::new();
    f.blocks[0].stmts[1]
        .kind
        .for_each_atom(|atom| atoms.push(atom));
    assert_eq!(atoms, [v(0)]);
    let mut atoms = Vec::new();
    f.blocks[1].term.kind.for_each_atom(|atom| atoms.push(atom));
    assert_eq!(atoms, [v(6), Atom::Int(7)]);
    let mut atoms = Vec::new();
    f.blocks[2].term.kind.for_each_atom(|atom| atoms.push(atom));
    assert_eq!(atoms, [v(2), v(6)]);

    assert_eq!(
        f.blocks[0].stmts[0].kind.defs().collect::<Vec<_>>(),
        [VarId(5)]
    );
    assert_eq!(
        f.blocks[0].stmts[1].kind.defs().collect::<Vec<_>>(),
        [VarId(6)]
    );

    let mut term = f.blocks[0].term.clone();
    term.kind.for_each_successor_mut(|target| target.0 += 10);
    let successors: Vec<BlockId> = term.kind.successors().collect();
    assert_eq!(successors, [12, 11, 13].map(BlockId));
}

/// 2万の条件を持つ IR を、debug ビルドで表示し、読み、表示し直す。どれもプログラムの大きさに比例して再帰しないこと
/// を確かめる (docs/spec/core-ir.md)。
#[test]
fn twenty_thousand_conditions_round_trip() {
    const CONDITIONS: u32 = 20_000;
    let mut text = String::from(
        "layout core.Prelude.Bool { False, True }\nfn entry$main(b.0: enum) -> unit {\n",
    );
    for n in 0..CONDITIONS {
        let base = 3 * n;
        if n > 0 {
            text.push_str(&format!("b{base}:\n"));
        }
        text.push_str(&format!(
            "  switch b.0 core.Prelude.Bool {{ #0 -> b{}, #1 -> b{} }}\nb{}:\n  jump b{}()\nb{}:\n  jump b{}()\n",
            base + 1,
            base + 2,
            base + 1,
            base + 3,
            base + 2,
            base + 3
        ));
    }
    text.push_str(&format!("b{}:\n  return ()\n}}\n", 3 * CONDITIONS));
    let program = round_trip(&text);
    assert_eq!(
        program.functions[0].blocks.len(),
        3 * CONDITIONS as usize + 1
    );
}

#[test]
fn layouts_round_trip() {
    let program = round_trip(
        "\
layout core.Prelude.Bool { False, True }
layout Pair { Pair(tobj, int) }
layout (,) { (,)(tobj, tobj) }
layout (,,) { (,,)(tobj, tobj, tobj) }
layout Void {}
effect Ask { ask(tobj) -> tobj }
fn f(p.0: obj, t.1: obj, b.2: enum) -> int {
  unpack p.0 Pair #0(x.3: tobj, n.4: int)
  unpack t.1 (,,) #0(a.5: tobj, b.6: tobj, c.7: tobj)
  let q.8: obj = con (,) #0(x.3, n.4)
  switch b.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  return n.4
b2:
  return 0
}
",
    );
    assert_eq!(program.layouts.len(), 5);
    assert_eq!(program.layouts[1].name, "Pair");
    assert_eq!(
        program.layouts[1].constructors[0].fields,
        [Repr::TObj, Repr::Int]
    );
    assert_eq!(program.layouts[1].repr(), Repr::Obj);
    assert_eq!(program.layouts[0].repr(), Repr::Enum);
    assert_eq!(program.layouts[4].repr(), Repr::Enum);
    assert!(program.layouts[4].constructors.is_empty());
}

/// 表にない配置は `#N` で書き、そのまま読み戻せる。誤りを含む IR を verifier に渡すためである。
#[test]
fn layouts_outside_the_table_round_trip() {
    let program = round_trip(
        "\
layout core.Prelude.Bool { False, True }
fn f(p.0: obj, b.1: tobj) -> tobj {
  unpack p.0 #1 #0(x.2: tobj)
  release p.0 #2 #0(x.2)
  let d.3: obj = con #3 #1(x.2)
  switch b.1 #4 { #0 -> b1, _ -> b2 }
b1:
  return d.3
b2:
  return #1
}
",
    );
    let block = &program.functions[0].blocks[0];
    let layouts: Vec<LayoutId> = block
        .stmts
        .iter()
        .map(|stmt| match &stmt.kind {
            StmtKind::Unpack { ctor, .. } | StmtKind::Release { ctor, .. } => ctor.layout,
            StmtKind::Let {
                rhs: Rhs::Con { ctor, .. },
                ..
            } => ctor.layout,
            _ => panic!("expected an unpack, a release or a con"),
        })
        .collect();
    assert_eq!(layouts, [1, 2, 3].map(LayoutId));
    let TermKind::Switch { layout, .. } = &block.term.kind else {
        panic!("expected a switch");
    };
    assert_eq!(*layout, Some(LayoutId(4)));
}

/// 表にある配置も、エフェクトや操作の番号と同じく `#N` で書ける。表示すると名前に戻る。
#[test]
fn a_layout_number_in_the_table_reads_as_that_layout() {
    let program = parse(
        "layout Option { None, Some(tobj) }\nfn f(x.0: tobj) -> tobj {\n  let d.1: tobj = con #0 #1(x.0)\n  return d.1\n}\n",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(1),
                rhs: Rhs::Con {
                    ctor: Ctor {
                        layout: LayoutId(0),
                        tag: 1,
                    },
                    args: vec![v(0)],
                    reuse: None,
                },
            }
        )
    );
    assert_eq!(
        pretty(&program),
        "layout Option { None, Some(tobj) }\nfn f(x.0: tobj) -> tobj {\n  let d.1: tobj = con Option #1(x.0)\n  return d.1\n}\n"
    );
}

#[test]
fn malformed_layouts_are_errors_with_their_lines() {
    let error = parse_error(
        "layout Option { None }\nlayout Option { None }\nfn f() -> unit {\n  return ()\n}\n",
    );
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "layout `Option` is declared twice");

    let error =
        parse_error("layout Option { None(), Some(tobj) }\nfn f() -> unit {\n  return ()\n}\n");
    assert_eq!(error.line, 1);
    assert_eq!(error.message, "an empty field list");

    let error = parse_error("layout Option { Some(tob) }\nfn f() -> unit {\n  return ()\n}\n");
    assert_eq!(error.line, 1);
    assert_eq!(
        error.message,
        "expected a repr (obj, tobj, ev, cev, rev, evv, int, float, enum or unit), found `tob`"
    );

    // 参照の `#0` は表の番号と読むので、この名前の配置は名前で引けない
    let error = parse_error("layout #0 { A(tobj) }\nfn f() -> unit {\n  return ()\n}\n");
    assert_eq!(error.line, 1);
    assert_eq!(error.message, "a layout name cannot be `#N`");

    // 配置の行はエフェクトの行より前に書く
    let error = parse_error(
        "effect Ask { ask(tobj) -> tobj }\nlayout Option { None }\nfn f() -> unit {\n  return ()\n}\n",
    );
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "expected `fn`, found `layout`");
}

/// 組の配置の名前は形を決める。コンストラクタは配置と同じ名前の1つで、フィールドはカンマの数より1つ多い `tobj` である。
#[test]
fn a_tuple_layout_has_the_shape_of_its_name() {
    for constructors in [
        "(,)(tobj, int)",
        "(,)(tobj, tobj, tobj)",
        "Pair(tobj, tobj)",
        "(,)(tobj, tobj), (,)(tobj, tobj)",
        "",
    ] {
        let error = parse_error(&format!(
            "layout (,) {{ {constructors} }}\nfn f() -> unit {{\n  return ()\n}}\n"
        ));
        assert_eq!(error.line, 1);
        assert_eq!(
            error.message,
            "the tuple layout `(,)` must have one constructor `(,)` with 2 tobj fields"
        );
    }
    let error = parse_error("layout (,,) { (,,)(tobj, tobj) }\nfn f() -> unit {\n  return ()\n}\n");
    assert_eq!(
        error.message,
        "the tuple layout `(,,)` must have one constructor `(,,)` with 3 tobj fields"
    );
}

#[test]
fn an_instruction_names_a_layout() {
    let error = parse_error(
        "layout Option { None, Some(tobj) }\nfn f(x.0: tobj) -> tobj {\n  let d.1: tobj = con Optoin #1(x.0)\n  return d.1\n}\n",
    );
    assert_eq!(error.line, 3);
    assert_eq!(error.message, "unknown layout `Optoin`");

    let error =
        parse_error("fn f(x.0: tobj) -> obj {\n  let d.1: obj = con (x.0)\n  return d.1\n}\n");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "expected a layout, found `(`");

    // 配置のない古い形 `con #1(..)` は、`#1` を表にない配置と読み、タグがないことを報告する
    let error =
        parse_error("fn f(x.0: tobj) -> obj {\n  let d.1: obj = con #1(x.0)\n  return d.1\n}\n");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "expected a tag `#N`, found `(`");
}

#[test]
fn operation_reprs_round_trip() {
    round_trip(
        "effect Counter { get(unit) -> int, put(int) -> unit }\neffect Fail { never fail(tobj) -> never }\neffect Done {}\nfn f() -> int {\n  return 1\n}\n",
    );
}

#[test]
fn a_never_operation_returns_never() {
    assert_eq!(
        parse_error("effect Fail { never fail(tobj) -> tobj }\n").to_string(),
        "line 1: a `never` operation returns `never`"
    );
    assert_eq!(
        parse_error("effect Ask { ask(unit) -> never }\n").to_string(),
        "line 1: only a `never` operation returns `never`"
    );
}

#[test]
fn prims_and_clauses_round_trip() {
    let program = round_trip(
        "effect State { get(unit) -> tobj, put(tobj) -> unit }\nyields fn f(s.0: tobj) -> tobj {\n  let w.1: evv = prim evv_get()\n  let e.2: ev lin = evidence State(s.0, w.1) [&g, &p]\n  let m.4: evv = prim evv_mask[State*2](w.1)\n  let r.6: tobj = clause State.get(())\n  return r.6\n}\ninternal yields clause State.get fn g(e.0: cev, u.1: unit) -> tobj {\n  let s.2: tobj = prim ev_take_state(e.0)\n  return s.2\n}\ninternal clause State.put fn p(e.0: cev, x.1: tobj) -> unit {\n  return ()\n}\n",
    );
    let f = &program.functions[0];
    assert_eq!(f.clause, None);
    assert_eq!(
        f.blocks[0].stmts[1],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(2),
                rhs: Rhs::Evidence {
                    effect: 0,
                    state: v(0),
                    outer: v(1),
                    entries: vec![(FnIdx(1), Vec::new()), (FnIdx(2), Vec::new())],
                },
            }
        )
    );
    assert_eq!(
        f.blocks[0].stmts[2],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(4),
                rhs: Rhs::Prim(
                    Prim::EvvMask(vec![MaskItem {
                        effect: 0,
                        keep: 0,
                        skip: 2
                    }]),
                    vec![v(1)]
                ),
            }
        )
    );
    assert_eq!(
        f.blocks[0].stmts[3],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(6),
                rhs: Rhs::Call(Call::Clause {
                    effect: 0,
                    op: 0,
                    args: vec![Atom::Unit],
                }),
            }
        )
    );
    let g = &program.functions[1];
    assert!(g.internal && g.yields);
    assert_eq!(g.clause, Some((0, 0)));
}

/// 節の呼び出しは操作を名前で書き、操作の引数だけを持つ。evidenceとエントリは実行が`evv`から読む
/// (docs/spec/lir.mdの「節の呼び出し」)。
#[test]
fn a_clause_names_its_operation_and_arguments() {
    let program = round_trip(
        "effect State { get(unit) -> tobj, put(tobj) -> unit }\nfn f(s.0: tobj) -> tobj {\n  let u.1: unit = clause State.put(s.0)\n  tail clause State.get(())\n}\n",
    );
    let f = &program.functions[0];
    assert_eq!(
        f.blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(1),
                rhs: Rhs::Call(Call::Clause {
                    effect: 0,
                    op: 1,
                    args: vec![v(0)],
                }),
            }
        )
    );
    assert_eq!(
        f.blocks[0].term,
        Term::new(
            At::NONE,
            TermKind::TailCall(Call::Clause {
                effect: 0,
                op: 0,
                args: vec![Atom::Unit],
            })
        )
    );
    let error = parse_error(
        "effect State { get(unit) -> tobj }\nfn f(c.0: tobj) -> tobj {\n  tail clause State.get c.0(())\n}\n",
    );
    assert_eq!(error.line, 3);
}

/// evidenceはエントリとともに1つの命令で作る。捕獲のないエントリは`&g`、ほかは`closure g(..)`と書く
/// (docs/spec/lir.mdの「evidence」)。
#[test]
fn an_evidence_round_trips() {
    let program = round_trip(
        "effect State { get(unit) -> tobj, put(tobj) -> unit }\nfn f(s.0: tobj, w.1: evv, a.2: tobj) -> unit {\n  let e.3: ev lin = evidence State(s.0, w.1) [closure g(a.2, ()), &p]\n  let u.4: unit = drop e.3\n  return u.4\n}\ninternal clause State.get fn g(a.0: tobj, b.1: tobj, e.2: cev, u.3: unit) -> tobj {\n  return ()\n}\ninternal clause State.put fn p(e.0: cev, x.1: tobj) -> unit {\n  return ()\n}\n",
    );
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(3),
                rhs: Rhs::Evidence {
                    effect: 0,
                    state: v(0),
                    outer: v(1),
                    entries: vec![(FnIdx(1), vec![v(2), Atom::Unit]), (FnIdx(2), Vec::new())],
                },
            }
        )
    );
    // 表にないエフェクトは`#N`で書き、エントリの数と関数はverifierが確かめる
    round_trip(
        "effect State { get(unit) -> tobj }\nfn f(w.0: evv) -> unit {\n  let e.1: ev lin = evidence #3((), w.0) []\n  let u.2: unit = drop e.1\n  return u.2\n}\n",
    );
    let entry = |entries: &str| {
        parse_error(&format!(
            "effect State {{ get(unit) -> tobj }}\nfn f(w.0: evv) -> unit {{\n  let e.1: ev lin = evidence State((), w.0) [{entries}]\n  return ()\n}}\n"
        ))
        .to_string()
    };
    assert_eq!(entry("w.0"), "line 3: an entry is `&g` or `closure g(..)`");
    assert_eq!(entry("&h"), "line 3: unknown function `h`");
}

#[test]
fn every_prim_round_trips() {
    round_trip(
        "effect State { get(unit) -> tobj, put(tobj) -> unit }\nfn f(w.0: tobj, e.1: obj, s.2: tobj, c.3: tobj) -> unit {\n  let v.20: evv = prim evv_get()\n  let x.21: evv = prim evv_mask[State, #4](w.0)\n  let z.23: tobj = prim ev_take_state(e.1)\n  let a.4: unit = prim evv_set(w.0)\n  let b.5: evv = prim evv_enter(w.0, e.1)\n  let d.6: ev lin = prim ev_renew(e.1, s.2)\n  let h.8: evv = prim ev_evv(e.1)\n  let i.9: unit = prim ev_set_state(e.1, s.2)\n  let j.10: int = prim yielding()\n  let k.11: int = prim yield_status(e.1)\n  let l.12: unit = prim yield_to(e.1, c.3, s.2)\n  let m.13: unit = prim yield_abort(e.1, c.3)\n  let n.14: tobj = prim yield_cont_take()\n  let o.15: unit = prim yield_cont_set(n.14)\n  let p.16: tobj = prim yield_finish()\n  let q.17: obj = prim dummy()\n  tail clause State.put(s.2)\n}\n",
    );
}

#[test]
fn a_prim_has_the_immediates_of_its_kind() {
    let prim = |rhs: &str| {
        parse_error(&format!(
            "effect State {{ get(unit) -> tobj }}\nfn f(w.0: tobj) -> tobj {{\n  let x.1: tobj = prim {rhs}\n  return x.1\n}}\n"
        ))
        .to_string()
    };
    assert_eq!(
        prim("evv_get[State]()"),
        "line 3: `evv_get` takes no immediate"
    );
    assert_eq!(
        prim("root_get()"),
        "line 3: `root_get` needs an immediate `[Root]`"
    );
    assert_eq!(
        prim("root_get[1, 2]()"),
        "line 3: `root_get` takes one root"
    );
    assert_eq!(
        prim("root_get[State]()"),
        "line 3: expected a root number, found `State`"
    );
    assert_eq!(
        prim("evv_mask(w.0)"),
        "line 3: `evv_mask` needs an immediate `[Effect, ..]`"
    );
    assert_eq!(prim("ev_frob()"), "line 3: unknown primitive `ev_frob`");
}

/// 空の項目の並びは、表示と同じ形に戻らないので読まない。
#[test]
fn an_evv_mask_masks_some_effect() {
    let error = parse_error(
        "effect State { get(unit) -> tobj }\nfn f(w.0: tobj) -> tobj {\n  let x.1: evv = prim evv_mask[](w.0)\n  return x.1\n}\n",
    );
    assert_eq!(error.to_string(), "line 3: `evv_mask` masks no effect");
}

/// 表にないエフェクトの操作は名前で引けないので、番号で書く。
#[test]
fn an_operation_of_an_unknown_effect_is_written_by_number() {
    let error = parse_error(
        "effect State { get(unit) -> tobj }\nfn f(c.1: tobj) -> unit {\n  let u.2: unit = clause #3.get(c.1)\n  return u.2\n}\n",
    );
    assert_eq!(
        error.to_string(),
        "line 3: an operation of the unknown effect #3 is written `#N`"
    );
    round_trip(
        "effect State { get(unit) -> tobj }\nfn f(c.1: tobj) -> unit {\n  let u.2: unit = clause #3.#0(c.1)\n  return u.2\n}\n",
    );
}

#[test]
fn effect_instructions_are_not_lir() {
    for (text, line, message) in [
        (
            "effect Ask { ask(tobj) -> tobj }\nfn f() -> tobj {\n  let t.0: tobj = perform Ask.ask(())\n  return t.0\n}\n",
            3,
            "expected a right-hand side, found `perform`",
        ),
        (
            "fn f(k.0: tobj) -> tobj {\n  let t.1: tobj = resume k.0((), ())\n  return t.1\n}\n",
            2,
            "expected a right-hand side, found `resume`",
        ),
        (
            "effect Ask { ask(tobj) -> tobj }\nfn f(c.0: tobj) -> tobj {\n  let t.1: tobj = mask [Ask] apply c.0(())\n  return t.1\n}\n",
            3,
            "expected a right-hand side, found `mask`",
        ),
        (
            "effect Ask { ask(tobj) -> tobj }\nfn f(b.0: tobj, c.1: tobj, r.2: tobj) -> tobj {\n  let t.3: tobj = handle Ask((), b.0) { ask: c.1 } return r.2\n  return t.3\n}\n",
            3,
            "expected a right-hand side, found `handle`",
        ),
    ] {
        let error = parse_error(text);
        assert_eq!(
            (error.line, error.message.as_str()),
            (line, message),
            "{text}"
        );
    }
}

const MARKED: &str = "\
layout (,) { (,)(tobj, tobj) }
layout O { A, B(tobj) }
fn f(x.0: obj lin, p.1: obj, y.2: tobj poly) -> tobj poly {
  let a.3: tobj lin = apply y.2(x.0)
  unpack p.1 (,) #0(l.4: tobj lin, r.5: tobj poly)
  switch p.1 O { #0 -> b1, #1(f.6: tobj lin) -> b2 }
b1:
  jump b3(a.3)
b2:
  jump b3(f.6)
b3(j.7: tobj poly):
  return j.7
}
";

#[test]
fn marks_round_trip_through_the_text_form() {
    let program = round_trip(MARKED);
    let f = &program.functions[0];
    assert_eq!(f.rets[0].1, Mark::Poly);
    let marks: Vec<Mark> = f.vars.iter().map(|var| var.mark).collect();
    assert_eq!(
        marks,
        [
            Mark::Lin,
            Mark::Unr,
            Mark::Poly,
            Mark::Lin,
            Mark::Lin,
            Mark::Poly,
            Mark::Lin,
            Mark::Poly
        ]
    );
}

#[test]
fn a_written_unr_mark_is_an_error() {
    let error = parse_error("fn f(x.0: tobj unr) -> tobj {\n  return x.0\n}\n");
    assert!(error.message.contains("unr"), "{error}");
    let error = parse_error("fn f(x.0: tobj) -> tobj unr {\n  return x.0\n}\n");
    assert!(error.message.contains("unr"), "{error}");
}

#[test]
fn marks_default_to_unr_when_omitted() {
    let program = round_trip(SPEC_EXAMPLE.replace(" @\"main.em\":2:20", "").as_str());
    assert!(program.functions.iter().all(|f| f.rets[0].1 == Mark::Unr));
    assert!(
        program
            .functions
            .iter()
            .flat_map(|f| &f.vars)
            .all(|var| var.mark == Mark::Unr)
    );
    verify(&program).unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn marks_have_a_join_a_compatibility_and_an_order() {
    use Mark::{Lin, Poly, Unr};
    assert_eq!(Unr.join(Poly), Poly);
    assert_eq!(Poly.join(Lin), Lin);
    assert_eq!(Unr.join(Unr), Unr);
    assert!(!Mark::passes_to(Lin, Unr) && Mark::passes_to(Unr, Lin));
    assert!(Mark::passes_to(Poly, Lin) && Mark::passes_to(Lin, Poly));
    assert!(Mark::passes_to(Poly, Unr) && Mark::passes_to(Unr, Poly) && Mark::passes_to(Lin, Lin));
    assert!(Lin.at_least(Poly) && Poly.at_least(Unr) && !Unr.at_least(Poly));
}

/// 根の基本操作は、根の番号を即値に書く (docs/spec/lir.md の「基本操作」)。
#[test]
fn root_primitives_round_trip() {
    round_trip(
        "fn f(x.0: tobj) -> tobj {\n  let u.1: unit = prim root_set[0](x.0)\n  let y.2: tobj = prim root_get[4294967295]()\n  return y.2\n}\n",
    );
}

#[test]
fn a_root_primitive_takes_one_root_number() {
    let prim = |rhs: &str| {
        parse_error(&format!(
            "fn f(x.0: tobj) -> tobj {{\n  let y.1: tobj = prim {rhs}\n  return y.1\n}}\n"
        ))
        .to_string()
    };
    assert_eq!(
        prim("root_get()"),
        "line 2: `root_get` needs an immediate `[Root]`"
    );
    assert_eq!(
        prim("root_get[0, 1]()"),
        "line 2: `root_get` takes one root"
    );
    assert_eq!(
        prim("root_set[x](x.0)"),
        "line 2: expected a root number, found `x`"
    );
}

#[test]
fn a_mask_item_reads_back() {
    let program = round_trip(
        "effect A { a(unit) -> tobj }\neffect B { b(unit) -> tobj }\neffect C { c(unit) -> tobj }\neffect D { d(unit) -> tobj }\nfn f(w.0: tobj) -> tobj {\n  let m.1: evv = prim evv_mask[A, B@1, C*2, D@1*2](w.0)\n  return m.1\n}\n",
    );
    let item = |effect, keep, skip| MaskItem { effect, keep, skip };
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(1),
                rhs: Rhs::Prim(
                    Prim::EvvMask(vec![
                        item(0, 0, 1),
                        item(1, 1, 1),
                        item(2, 0, 2),
                        item(3, 1, 2)
                    ]),
                    vec![v(0)]
                ),
            }
        )
    );
}

#[test]
fn a_mask_item_may_name_an_effect_missing_from_the_table() {
    round_trip(
        "effect Log#3 { l(unit) -> tobj }\nfn f(w.0: tobj) -> tobj {\n  let m.1: evv = prim evv_mask[#3@1, Log#3@1](w.0)\n  return m.1\n}\n",
    );
}

#[test]
fn a_mask_item_in_its_longer_form_is_an_error() {
    let item = |item: &str| {
        parse_error(&format!(
            "effect A {{ a(unit) -> tobj }}\nfn f(w.0: tobj) -> tobj {{\n  let x.1: evv = prim evv_mask[{item}](w.0)\n  return x.1\n}}\n"
        ))
        .to_string()
    };
    assert_eq!(item("A@0"), "line 3: write `A` for `A@0`");
    assert_eq!(item("A*1"), "line 3: write `A` for `A*1`");
    assert_eq!(item("A@1*1"), "line 3: write `A@1` for `A@1*1`");
}

#[test]
fn a_mask_item_that_skips_nothing_is_an_error() {
    let error = parse_error(
        "effect A { a(unit) -> tobj }\nfn f(w.0: tobj) -> tobj {\n  let x.1: evv = prim evv_mask[A*0](w.0)\n  return x.1\n}\n",
    );
    assert_eq!(error.to_string(), "line 3: `A*0` skips no handler");
}

#[test]
fn prompt_marker_round_trips() {
    let program = round_trip(
        "fn f(b.1: tobj, ev.2: obj) -> obj {\n  let x.3: tobj poly = yields apply b.1(()) prompt ev.2\n  return ev.2\n}\n",
    );
    let StmtKind::Let {
        rhs: Rhs::Call(call),
        ..
    } = &program.functions[0].blocks[0].stmts[0].kind
    else {
        panic!("expected a call");
    };
    assert_eq!(call.prompt(), Some(VarId(2)));
    let mut atoms = Vec::new();
    call.for_each_atom(|atom| atoms.push(atom));
    assert_eq!(atoms, vec![v(1), Atom::Unit]);
}

#[test]
fn token_instructions_round_trip() {
    let program = round_trip(
        "\
layout Tree { Leaf, Node(int, tobj, obj, tobj, tobj) }
layout P { P(obj, obj) }
fn f(x.0: tobj, y.1: obj) -> tobj {
  switch x.0 Tree { #0 -> b1, #1(c.2: int, l.3: tobj, k.4: obj, v.5: tobj, r.6: tobj) -> b2 }
b1:
  decref y.1
  return x.0
b2:
  let t.7: token = release x.0 Tree #1(_, l.3, k.4, _, r.6)
  unpack y.1 P #0(a.8: obj, b.9: obj)
  let u.10: token = release y.1 P #0(_, _)
  let d.11: tobj = con Tree #1(5, l.3, k.4, r.6, r.6) reuse t.7
  let e.12: tobj = con Tree #1(=c.2, d.11, =k.4, d.11, =r.6) reuse t.7 in place
  drop_token u.10
  return e.12
}
",
    );
    let stmts = &program.functions[0].blocks[2].stmts;
    assert_eq!(
        stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Release {
                value: VarId(0),
                ctor: Ctor {
                    layout: LayoutId(0),
                    tag: 1,
                },
                fields: vec![None, Some(VarId(3)), Some(VarId(4)), None, Some(VarId(6))],
                token: Some(VarId(7)),
                unboxed: false,
            }
        )
    );
    // 生存解析は、定義を`defs`から知る。tokenがここに出ないと、tokenの変数が生存の
    // 集合に入らない
    assert_eq!(stmts[0].kind.defs().collect::<Vec<_>>(), [VarId(7)]);
    assert_eq!(program.functions[0].repr(VarId(7)), Repr::Token);
    assert_eq!(program.functions[0].mark(VarId(7)), Mark::Unr);
    let StmtKind::Let {
        rhs: Rhs::Con { reuse, .. },
        ..
    } = &stmts[3].kind
    else {
        panic!("expected a con");
    };
    assert_eq!(
        *reuse,
        Some(Reuse {
            token: VarId(7),
            in_place: false,
            skip: vec![false; 5],
        })
    );
    let StmtKind::Let {
        rhs: Rhs::Con { reuse, .. },
        ..
    } = &stmts[4].kind
    else {
        panic!("expected a con");
    };
    assert_eq!(
        *reuse,
        Some(Reuse {
            token: VarId(7),
            in_place: true,
            skip: vec![true, false, true, false, true],
        })
    );
    assert_eq!(
        stmts[5],
        Stmt::new(At::NONE, StmtKind::DropToken(VarId(10)))
    );
    assert!(stmts[5].kind.defs().next().is_none());
}

#[test]
fn a_release_without_kept_fields_needs_a_token() {
    let error =
        parse_error("fn f(p.0: obj) -> unit {\n  release p.0 #0 #0(_, _)\n  return ()\n}\n");
    assert_eq!(error.message, "a release keeps no field; write `decref`");
    let program = round_trip(
        "\
layout P { P(obj, obj) }
fn f(p.0: obj) -> unit {
  let r.1: token = release p.0 P #0(_, _)
  drop_token r.1
  return ()
}
",
    );
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Release {
                value: VarId(0),
                ctor: Ctor {
                    layout: LayoutId(0),
                    tag: 0,
                },
                fields: vec![None, None],
                token: Some(VarId(1)),
                unboxed: false,
            }
        )
    );
}

/// `split` は Core IR と同じ形で書く (docs/spec/lir.md の「関数の ABI」)。
#[test]
fn splits_and_sites_round_trip() {
    let program = round_trip(
        "\
fn f(c.0: tobj, x.1: int) -> tobj {
  let t.2: tobj = apply c.0(#1, x.1)
  tail apply t.2(x.1, ())
}
internal yields uniform from 0 fn b(p.0: unit) -> tobj {
  return ()
}
internal uniform from 1 fn g(x.0: tobj, k.1: tobj, s.2: unit) -> tobj {
  return x.0
}
internal uniform from 0 fn r(x.0: tobj, s.1: unit) -> tobj {
  return x.0
}
internal uniform from 1 fn a(m.0: tobj, s.1: unit) -> tobj {
  return m.0
}
internal yields uniform from 1 fn f$k0(a.0: int, x.1: tobj) -> tobj {
  return x.1
}
",
    );
    let splits: Vec<Option<u32>> = program.functions.iter().map(|f| f.split).collect();
    assert_eq!(splits, [None, Some(0), Some(1), Some(0), Some(1), Some(1)]);
}

/// 開くパスが作る複数の値の形 (複数の値の結果、`let`、`return`、構造体の `unbox`、`release unboxed`) は、表示した
/// とおりに読み戻せる。葉の変数の名前は元の名前に葉の番号を付けたもの (`p.0`) である
/// (docs/spec/lir.md の「開く」)。
#[test]
fn multi_value_forms_read_back() {
    let program = round_trip(
        "\
layout P { P(tobj, float) }
fn g(x.0: float) -> (obj lin, float) {
  let d.1: obj lin = prim dummy()
  return (d.1, x.0)
}
fn f(w.0: tobj, x.1: float) -> (obj lin, float) {
  let (p.0.2: tobj, _) = unbox w.0 P
  let p.0.3: float = unbox p.0.2
  release unboxed w.0 P #0(p.0.2, _)
  let (a.4: obj lin, b.5: float) = call g(p.0.3)
  return (a.4, b.5)
}
",
    );
    let f = &program.functions[1];
    assert_eq!(f.rets, [(Repr::Obj, Mark::Lin), (Repr::Float, Mark::Unr)]);
    assert_eq!(f.vars[2].name, "p.0");
    assert_eq!(
        f.blocks[0].stmts[0].kind.defs().collect::<Vec<_>>(),
        [VarId(2)]
    );
    assert_eq!(
        f.blocks[0].stmts[3].kind.defs().collect::<Vec<_>>(),
        [VarId(4), VarId(5)]
    );
    // 書き方を1つにするため、値が1つの結果と `return` と呼び出しの束縛は括弧で書かない
    for (text, message) in [
        (
            "fn f(x.0: int) -> (int) {\n  return x.0\n}\n",
            "a function with one result writes it without parentheses",
        ),
        (
            "fn f(x.0: int) -> int {\n  return (x.0)\n}\n",
            "one value is returned without parentheses",
        ),
        (
            "fn g() -> int {\n  return 1\n}\nfn f() -> int {\n  let (x.0: int) = call g()\n  return x.0\n}\n",
            "one value is bound without parentheses",
        ),
        (
            "fn g() -> (int, int) {\n  return (1, 2)\n}\nfn f() -> int {\n  let (x.0: int, _) = call g()\n  return x.0\n}\n",
            "a call binds every value; only an unbox skips one",
        ),
    ] {
        assert_eq!(parse_error(text).message, message);
    }
}

#[test]
fn par_round_trips() {
    let text = "layout (,) { (,)(tobj, tobj) }\nfn f(a.0: tobj, b.1: tobj) -> obj {\n  let t.2: obj = par (,) #0(a.0, b.1) @\"main.em\":3:5\n  return t.2\n}\n";
    let program = parse(text).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(pretty_with_origins(&program), text);
    round_trip(&text.replace(" @\"main.em\":3:5", ""));
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::at(
                Loc {
                    file: 0,
                    line: NonZeroU32::new(3).unwrap(),
                    column: 5,
                },
                ScopeId::ROOT,
            ),
            StmtKind::Let {
                var: VarId(2),
                rhs: Rhs::Call(Call::Par {
                    left: v(0),
                    right: v(1),
                    pair: Ctor {
                        layout: LayoutId(0),
                        tag: 0,
                    },
                }),
            },
        )
    );
}

#[test]
fn a_par_has_two_children() {
    let error = parse_error(
        "layout (,) { (,)(tobj, tobj) }\nfn f(a.0: tobj) -> obj {\n  let t.1: obj = par (,) #0(a.0)\n  return t.1\n}\n",
    );
    assert_eq!(error.to_string(), "line 3: expected `,`, found `)`");
}

const C_TABLES: &str = "\
chandle \"Main.Solver\" drop \"solver_free\" link [linux \"openblas\", macos framework \"Accelerate\"]
chandle \"Main.Plain\" link []
cfn \"Main.dgemm\" symbol \"cblas_dgemm\" pure link [linux \"openblas\"] (i32, f64, array, mut_array, i32) -> void
cfn \"Main.open\" symbol \"solver_new\" blocking link [windows \"solver\"] (i64, size_t, text, handle \"Main.Plain\", unit) -> handle \"Main.Solver\"
cfn \"Main.half\" symbol \"half\" pure blocking link [] (f64) -> f64
fn f(x.0: float) -> float {
  let y.1: float = extern Main.half(x.0)
  return y.1
}
";

#[test]
fn c_tables_read_back() {
    use eml_extern::{
        CFnId, CHandleId, CHandleType, CInt, CLibrary, CLink, CParam, CRet, ExternRef, Os,
    };
    let program = round_trip(C_TABLES);
    assert_eq!(
        program.c_handles,
        [
            CHandleType {
                name: "Main.Solver".to_string(),
                dtor: Some("solver_free".to_string()),
                links: vec![
                    CLink {
                        os: Os::Linux,
                        library: CLibrary::Named("openblas".to_string()),
                    },
                    CLink {
                        os: Os::Macos,
                        library: CLibrary::Framework("Accelerate".to_string()),
                    },
                ],
            },
            CHandleType {
                name: "Main.Plain".to_string(),
                dtor: None,
                links: Vec::new(),
            },
        ]
    );
    let open = &program.c_functions[1];
    assert_eq!(open.symbol, "solver_new");
    assert!(!open.pure && open.blocking);
    assert_eq!(
        open.params,
        [
            CParam::Int(CInt::I64),
            CParam::Int(CInt::SizeT),
            CParam::Text,
            CParam::Handle(CHandleId(1)),
            CParam::NoArg,
        ]
    );
    assert_eq!(open.ret, CRet::Handle(CHandleId(0)));
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(1),
                rhs: Rhs::Extern {
                    ext: ExternRef::C(CFnId(2)),
                    args: vec![v(0)],
                },
            }
        )
    );
}

const BLOCKING_CALLS: &str = "\
cfn \"Main.count\" symbol \"count\" blocking link [] (text, i64) -> i64
cfn \"Main.sync\" symbol \"sync\" link [] (i64) -> i64
fn f(s.0: obj, w.1: enum) -> int {
  let op.2: int = extern submit Main.count(s.0, 3)
  let t.3: int = extern take Main.count(op.2, w.1, s.0)
  return t.3
}
";

/// `blocking` の C の関数の受け付けと取り出しは、名前の前の語 `submit` と `take` で書き、読み戻すと同じ行を指す。
/// `blocking` でない C の関数には書けない。
#[test]
fn c_tables_with_blocking_calls_read_back() {
    use eml_extern::{CFnId, ExternRef};
    let program = round_trip(BLOCKING_CALLS);
    let exts: Vec<ExternRef> = program.functions[0].blocks[0]
        .stmts
        .iter()
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::Let {
                rhs: Rhs::Extern { ext, .. },
                ..
            } => Some(*ext),
            _ => None,
        })
        .collect();
    assert_eq!(
        exts,
        [ExternRef::CSubmit(CFnId(0)), ExternRef::CTake(CFnId(0))]
    );
    let error = parse_error(&BLOCKING_CALLS.replace("submit Main.count", "submit Main.sync"));
    assert_eq!(
        error.to_string(),
        "line 4: `Main.sync` is not a `blocking` C function"
    );
}

#[test]
fn an_unknown_c_handle_type_is_a_parse_error() {
    let error = parse_error(
        "cfn \"M.open\" symbol \"open\" link [] (i64) -> handle \"M.Missing\"\nfn f(x.0: int) -> int {\n  return x.0\n}\n",
    );
    assert_eq!(
        error.to_string(),
        "line 1: unknown C handle type \"M.Missing\""
    );
}

#[test]
fn borrowed_parameters_round_trip() {
    let program = round_trip(
        "\
fn skip(borrowed s.0: obj, i.1: int) -> int {
  switch i.1 { 0 -> b1, _ -> b2 }
b1:
  jump b3(s.0, i.1)
b2:
  jump b3(s.0, 0)
b3(borrowed u.2: obj, j.3: int):
  return j.3
}
",
    );
    let f = &program.functions[0];
    assert_eq!(f.block(BlockId(0)).borrowed, [VarId(0)]);
    assert_eq!(f.block(BlockId(1)).borrowed, []);
    assert_eq!(f.block(BlockId(3)).borrowed, [VarId(2)]);
    assert_eq!(f.lends(), [true, false]);
}

#[test]
fn a_borrowed_without_a_binder_is_an_error() {
    let error = parse_error("fn f(borrowed) -> int {\n  return 0\n}\n");
    assert_eq!(error.line, 1);
}

/// `root`の行は始めの関数を名前で指す。エントリは名前で決まるので書かない (docs/spec/lir.mdの「LIR の命令」)。
/// 行がなければ`root`はない。
#[test]
fn a_root_round_trips() {
    let program = round_trip(
        "\
layout core.Prelude.Bool { False, True }
root root$main
fn root$main() -> obj {
  let s.0: obj = const \"t\"
  return s.0
}
fn entry$main(t.0: obj) -> unit {
  decref t.0
  return ()
}
",
    );
    assert_eq!(program.root, Some(FnIdx(0)));
    assert_eq!(program.entry, FnIdx(1));
    let program = round_trip("fn f() -> unit {\n  return ()\n}\n");
    assert_eq!(program.root, None);
    let error = parse_error("root g\nfn f() -> unit {\n  return ()\n}\n");
    assert_eq!(error.line, 1);
    assert_eq!(error.message, "unknown function `g`");
}

/// ガードの根のスコープの行は`guard`と書き、読み直すと同じ表示に戻る (docs/spec/lir.mdの「出どころ」)。
#[test]
fn a_guard_scope_round_trips() {
    let text = "\
fn f() -> int {
  scope s0: guard \"Main.f\" @\"main.em\":2:3..2:9
  scope s1: lambda \"Main.f\" <- @\"main.em\":2:5
  return 1 @s1
}
";
    let program = parse(text).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(pretty_with_origins(&program), text);
    let root = &program.functions[0].scopes[0];
    assert_eq!(
        program.sources[root.source.0 as usize].kind,
        SourceKind::Guard
    );
}

/// 出どころの表示は、スコープの行を種類ごとに、後置きの出どころを文と終端の形ごとに書き、読み直すと同じ表示に戻る。
/// 既定の表示は出どころを書かない (docs/spec/lir.mdの「出どころ」)。
#[test]
fn origins_round_trip() {
    let text = "\
layout Option { None, Some(tobj) }
fn g(a.0: int) -> int {
  return a.0
}
fn f(x.0: int, o.1: tobj) -> int {
  scope s0: function \"Main.f\" @\"main.em\":1:1..9:20
  scope s1: std local \"go\" \"Main.f\" @\"lib/Std.em\":2:3..4:5 <- @\"main.em\":3:4
  scope s2: lambda \"Main.f\" <- @s1
  scope s3: handle \"Main.f\" <- @\"lib/Std.em\":3:1 s1
  scope s4: std clause \"State.get\" \"Main.f\" <- @s0
  scope s5: return \"Main.f\" <- @\"main.em\":6:2
  scope s6: generated \"f$k0\" <- @s5
  let a.2: int = extern \"core.Prelude.Num Int.+\"(x.0, 1) @\"main.em\":3:4
  let b.3: int = call g(a.2) @s2
  dup o.1 @\"lib/Std.em\":2:4 s1
  unpack o.1 Option #1(v.4: tobj) @s3
  switch o.1 Option { #0 -> b1, #1(w.5: tobj) -> b2 } @\"lib/Std.em\":3:2 s1
b1:
  jump b3(b.3) @s4
b2:
  tail call g(b.3) @\"main.em\":5:6
b3(r.6: int):
  return r.6 @\"lib/Std.em\":4:1 s1
}
fn h(x.0: int) -> (int, int) {
  return (x.0, x.0) @\"main.em\":9:1
}
";
    let program = parse(text).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(pretty_with_origins(&program), text);
    let shown = pretty(&program);
    assert!(!shown.contains("scope") && !shown.contains('@'), "{shown}");
    let f = &program.functions[1];
    let kinds: Vec<&SourceKind> = f
        .scopes
        .iter()
        .map(|scope| &program.sources[scope.source.0 as usize].kind)
        .collect();
    assert_eq!(
        kinds,
        [
            &SourceKind::Function,
            &SourceKind::Local("go".to_string()),
            &SourceKind::Lambda,
            &SourceKind::Handle,
            &SourceKind::Clause("State.get".to_string()),
            &SourceKind::Return,
            &SourceKind::Generated,
        ]
    );
    // `std` の印と範囲はソースに、展開された地点はスコープに入る
    let local = &program.sources[f.scopes[1].source.0 as usize];
    assert!(local.std && local.name == "Main.f");
    assert_eq!(
        local.span,
        Some(Span {
            file: 1,
            start: (2, 3),
            end: (4, 5),
        })
    );
    assert_eq!(
        f.scopes[3].parent,
        Some(At::at(
            Loc {
                file: 1,
                line: NonZeroU32::new(3).unwrap(),
                column: 1,
            },
            ScopeId(1),
        ))
    );
    assert_eq!(f.scopes[2].parent, Some(At::unplaced(ScopeId(1))));
    assert_eq!(f.blocks[0].stmts[1].at, At::unplaced(ScopeId(2)));
    assert_eq!(f.blocks[1].term.at, At::unplaced(ScopeId(4)));
    assert_eq!(f.blocks[2].term.at.loc.map(|loc| loc.line.get()), Some(5));
    assert_eq!(program.files, ["main.em", "lib/Std.em"]);
    // 根の出どころだけを持つ文は後置きを書かない。`@s0` は読めるが、表示は何も書かない
    let rooted =
        parse("fn f() -> unit {\n  return () @s0\n}\n").unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(rooted.functions[0].blocks[0].term.at, At::NONE);
    assert_eq!(
        pretty_with_origins(&rooted),
        "fn f() -> unit {\n  return ()\n}\n"
    );
}

/// スコープの行のない関数は、関数と同じ名前の `generated` のソースだけを持つ表を受け、その表はスコープの行を書かない。
/// その表を行で書いたものも同じに読む (docs/spec/lir.mdの「出どころ」)。
#[test]
fn a_function_without_scope_lines_prints_none() {
    let text = "fn f() -> unit {\n  return ()\n}\nfn g() -> unit {\n  return ()\n}\n";
    let program = parse(text).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(pretty_with_origins(&program), text);
    assert_eq!(
        program.sources,
        [Source::generated("f"), Source::generated("g")]
    );
    assert_eq!(
        program.functions[1].scopes,
        [Scope {
            source: SourceId(1),
            parent: None,
        }]
    );
    let written = parse("fn f() -> unit {\n  scope s0: generated \"f\"\n  return ()\n}\n")
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        pretty_with_origins(&written),
        "fn f() -> unit {\n  return ()\n}\n"
    );
    // 名前の違う `generated` のソースは既定の表でないので、行を書く
    let renamed = "fn f$owned() -> unit {\n  scope s0: generated \"f\"\n  return ()\n}\n";
    let program = parse(renamed).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(pretty_with_origins(&program), renamed);
    for (text, message) in [
        (
            "fn f() -> unit {\n  scope s1: function \"f\"\n  return ()\n}\n",
            "expected `s0:`, found `s1:`",
        ),
        (
            "fn f() -> unit {\n  scope s0: method \"f\"\n  return ()\n}\n",
            "unknown source kind `method`",
        ),
        (
            "fn f() -> unit {\n  scope s0: function \"f\"\n  scope s1: lambda \"f\" <-\n  return ()\n}\n",
            "expected an origin after `<-`, found `return`",
        ),
    ] {
        assert_eq!(parse_error(text).message, message, "{text}");
    }
}

/// `extern` と `par` の後の `@"path":line:column` は、その文の根のスコープの位置として読み、出どころの表示で同じ
/// テキストに戻る (docs/spec/lir.mdの「出どころ」)。
#[test]
fn todays_position_trailers_read_back() {
    let text = "\
layout (,) { (,)(tobj, tobj) }
fn f(a.0: tobj, b.1: tobj, s.2: obj) -> obj {
  let t.3: obj = par (,) #0(a.0, b.1) @\"main.em\":3:5
  let u.4: unit = extern std.Prelude.println(s.2) @\"lib/Util.em\":7:1
  let v.5: unit = extern std.Prelude.println(s.2)
  return t.3
}
";
    let program = parse(text).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(pretty_with_origins(&program), text);
    let ats: Vec<At> = program.functions[0].ats().collect();
    let at = |file, line, column| {
        At::at(
            Loc {
                file,
                line: NonZeroU32::new(line).unwrap(),
                column,
            },
            ScopeId::ROOT,
        )
    };
    assert_eq!(ats, [at(0, 3, 5), at(1, 7, 1), At::NONE, At::NONE]);
    assert_eq!(program.files, ["main.em", "lib/Util.em"]);
}

/// 行は1から数えるので、0行目の位置は読まない。
#[test]
fn a_position_on_line_zero_is_rejected() {
    let text = "\
fn f(s.0: obj) -> unit {
  let u.1: unit = extern std.Prelude.println(s.0) @\"main.em\":0:1
  return u.1
}
";
    let error = parse(text).expect_err("line 0 is not a position");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "expected `:line:column`, found `:0:1`");
}
