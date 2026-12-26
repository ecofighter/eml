//! Core IRのテキストの形(docs/spec/core-ir.mdの「テキストの形」)。`read`が読んだものを`write`で書くと元の
//! テキストに戻ることと、読みの誤りの報告を確かめる。

use eml_core_ir::text::{read, write};
use eml_core_ir::{Call, Program, Rhs, Stmt, StmtKind};
use eml_lir::{At, Atom, BlockId, Mark, MaskItem, MaskRef, ReadError, Repr, ScopeId, VarId};

/// 読んで表示し直すと元に戻ることを確かめ、読んだプログラムを返す。
fn round_trip(text: &str) -> Program {
    let program = read(text).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(write(&eml_test_support::erase_core_origins(&program)), text);
    program
}

fn parse_error(text: &str) -> ReadError {
    match read(text) {
        Ok(program) => panic!(
            "expected an error, read:\n{}",
            write(&eml_test_support::erase_core_origins(&program))
        ),
        Err(error) => error,
    }
}

fn v(n: u32) -> Atom {
    Atom::Var(VarId(n))
}

#[test]
fn a_handle_round_trips() {
    let program = round_trip(
        "\
effect Ask { ask(tobj) -> tobj, never stop(tobj) -> never }
effect Done {}
entry h
fn h(s.0: int, b.1: tobj, a.2: tobj, x.3: tobj, r.4: tobj) -> int {
  let t.5: int = handle Ask(s.0, b.1) { ask: a.2, stop: x.3 } return r.4
  let t.6: int = handle Done((), b.1) {} return r.4
  return t.6
}
",
    );
    let f = &program.functions[0];
    assert_eq!(
        f.blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(5),
                rhs: Rhs::Call {
                    call: Call::Handle {
                        effect: 0,
                        init: v(0),
                        body: v(1),
                        clauses: vec![v(2), v(3)],
                        ret: v(4),
                    },
                    mask: None,
                },
            },
        )
    );
}

/// 構造体の Repr は LIR と同じく、配置の名前と、フィールドごとの Repr と印で書く
/// (docs/spec/lir.md の「構造体の形」)。
#[test]
fn struct_text_round_trips() {
    let program = round_trip(
        "\
layout Vec3 { Vec3(float, float, float) }
entry f
fn f(a.0: Vec3{float, float, float}, x.1: float) -> Vec3{float, float, float} {
  unpack a.0 Vec3 #0(p.2: float, q.3: float, r.4: float)
  let b.5: Vec3{float, float, float} = con Vec3 #0(x.1, q.3, r.4)
  return b.5
}
",
    );
    let vars = &program.functions[0].vars;
    let Repr::Struct(vec3) = vars[0].repr else {
        panic!("expected a struct, found {:?}", vars[0].repr);
    };
    assert_eq!(vars[5].repr, vars[0].repr);
    assert_eq!(
        program.structs.shape(vec3).fields,
        [(Repr::Float, Mark::Unr); 3]
    );
}

#[test]
fn a_perform_round_trips() {
    let program = round_trip(
        "\
effect Ask { ask(tobj) -> tobj, never stop(tobj) -> never }
entry f
fn f(x.0: int) -> int {
  let t.1: int = perform Ask.ask(x.0)
  let t.2: int = perform never Ask.stop(t.1)
  return t.2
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
                rhs: Rhs::Call {
                    call: Call::Perform {
                        effect: 0,
                        op: 0,
                        resumable: true,
                        args: vec![v(0)],
                    },
                    mask: None,
                },
            },
        )
    );
    // `never` はテキストに書いたとおりに読む。エフェクトの表と合うかは verifier が確かめる
    assert_eq!(
        f.blocks[0].stmts[1],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(2),
                rhs: Rhs::Call {
                    call: Call::Perform {
                        effect: 0,
                        op: 1,
                        resumable: false,
                        args: vec![v(1)],
                    },
                    mask: None,
                },
            },
        )
    );
    round_trip(
        "effect Ask { ask(tobj) -> tobj }\nentry f\nfn f() -> int {\n  let t.0: int = perform never Ask.ask(1)\n  return t.0\n}\n",
    );
}

#[test]
fn the_marks_of_an_operation_round_trip() {
    let program = round_trip(
        "\
effect Ask { ask(unit) -> tobj poly, put(tobj poly) -> unit, never fail(tobj poly) -> never, open(unit) -> obj lin }
entry f
fn f() -> int {
  return 0
}
",
    );
    let operations = &program.effects[0].operations;
    assert_eq!(operations[0].ret_mark, Mark::Poly);
    assert_eq!(operations[1].param_marks, [Mark::Poly]);
    assert_eq!(operations[3].ret_mark, Mark::Lin);
}

#[test]
fn an_operation_mark_of_unr_is_an_error() {
    let error = parse_error("effect Ask { ask(unit) -> tobj unr }\n");
    assert!(error.message.contains("unr"), "{error}");
}

#[test]
fn the_effect_table_of_a_translated_program_writes_the_marks() {
    let text = write(&eml_test_support::erase_core_origins(
        &eml_test_support::core_until(
            "import std.FileIn\n\neffect Ask a where\n  ask : Unit -> a\n  put : a -> Unit\n  open : Unit -> FileIn.FileIn\n\nmain : Unit -> <IO> Unit\nmain () = println \"x\"\n",
            eml_core_ir::Pass::Translate,
        ),
    ));
    assert!(text.contains("ask(unit) -> tobj poly"), "{text}");
    assert!(text.contains("put(tobj poly) -> unit"), "{text}");
    assert!(text.contains("open(unit) -> obj lin"), "{text}");
}

#[test]
fn a_resume_round_trips() {
    let program = round_trip(
        "\
effect State { get(tobj) -> tobj, put(tobj) -> tobj }
entry f
fn f(k.0: tobj, s.1: int) -> int {
  mask #0 = [State]
  let t.2: int = mask #0 resume k.0(1, s.1)
  let t.3: int = resume ()(t.2, ())
  return t.3
}
",
    );
    let f = &program.functions[0];
    assert_eq!(
        f.blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(2),
                rhs: Rhs::Call {
                    call: Call::Resume {
                        k: v(0),
                        arg: Atom::Int(1),
                        state: v(1),
                    },
                    mask: Some(MaskRef(0)),
                },
            },
        )
    );
}

#[test]
fn a_mask_reads_back() {
    round_trip(
        "\
effect Main.State { get(tobj) -> tobj, put(tobj) -> tobj }
entry entry$main
fn entry$main(c.0: tobj) -> tobj {
  mask #0 = [Main.State*2]
  mask #1 = [Main.State]
  let t.1: tobj = mask #0 apply c.0(())
  let t.2: tobj = mask #1 apply t.1(())
  return t.2
}
",
    );
    round_trip(
        "\
effect Main.State { get(tobj) -> tobj, put(tobj) -> tobj }
entry f
fn f(c.0: tobj, k.1: tobj) -> int {
  mask #0 = [#3]
  mask #1 = [Main.State]
  let t.2: int = mask #0 call f(c.0, k.1)
  let t.3: int = mask #1 resume k.1(t.2, ())
  let t.4: int = mask #1 call f(c.0, t.3)
  return t.4
}
",
    );
}

#[test]
fn an_effect_of_a_nested_module_round_trips() {
    round_trip(
        "\
effect A.B.E { op() -> tobj }
entry f
fn f() -> int {
  let t.0: int = perform A.B.E.op()
  return t.0
}
",
    );
}

#[test]
fn the_return_after_the_return_clause_is_the_terminator() {
    round_trip(
        "\
effect Ask { ask(tobj) -> tobj }
entry h
fn h(b.0: tobj, a.1: tobj, r.2: tobj) -> int {
  let t.3: int = handle Ask((), b.0) { ask: a.1 } return r.2
  return t.3
}
",
    );
}

#[test]
fn a_handle_without_a_return_clause_is_an_error() {
    let error = parse_error(
        "effect Ask { ask(tobj) -> tobj }\nentry h\nfn h(b.0: tobj, a.1: tobj) -> int {\n  let t.2: int = handle Ask((), b.0) { ask: a.1 }\n  return t.2\n}\n",
    );
    assert_eq!(error.line, 4);
    assert_eq!(
        error.message,
        "expected `return` after the clauses of `handle`"
    );
}

#[test]
fn malformed_declarations_names_and_strings_are_errors_with_their_lines() {
    let cases = [
        (
            "entry f\nfn f() -> int {\n  let t.0: int = perform B.b(1)\n  return t.0\n}\n",
            3,
            "unknown effect `B`",
        ),
        (
            "effect A { a(tobj) -> tobj, b(tobj) -> tobj }\nentry f\nfn f(x.0: tobj, y.1: tobj, r.2: tobj) -> int {\n  let t.3: int = handle A((), x.0) { b: y.1, a: y.1 } return r.2\n  return t.3\n}\n",
            4,
            "the clause for `b` is out of order; clauses follow the operations of `A`",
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
fn an_operation_number_outside_the_effect_round_trips() {
    round_trip(
        "\
effect Ask { ask() -> tobj }
entry f
fn f(b.0: tobj, a.1: tobj, c.2: tobj, r.3: tobj) -> int {
  let t.4: int = perform never Ask.#3()
  let t.5: int = handle Ask((), b.0) { ask: a.1, #1: c.2 } return r.3
  return t.5
}
",
    );
}

#[test]
fn a_mask_on_handle_perform_or_a_non_call_is_an_error() {
    let error = parse_error(
        "effect Ask { ask(tobj) -> tobj }\nentry f\nfn f(b.0: tobj, a.1: tobj, r.2: tobj) -> int {\n  mask #0 = [Ask]\n  let t.3: int = mask #0 handle Ask((), b.0) { ask: a.1 } return r.2\n  return t.3\n}\n",
    );
    assert_eq!(error.line, 5);
    assert_eq!(
        error.message,
        "a mask is only on call, apply, resume and par"
    );

    let error = parse_error(
        "effect Ask { ask(tobj) -> tobj }\nentry f\nfn f() -> int {\n  mask #0 = [Ask]\n  let t.0: int = mask #0 perform Ask.ask(1)\n  return t.0\n}\n",
    );
    assert_eq!(error.line, 5);
    assert_eq!(
        error.message,
        "a mask is only on call, apply, resume and par"
    );

    let error = parse_error(
        "effect Ask { ask(tobj) -> tobj }\nentry f\nfn f() -> obj {\n  mask #0 = [Ask]\n  let s.0: obj = mask #0 const \"a\"\n  return s.0\n}\n",
    );
    assert_eq!(error.line, 5);
    assert_eq!(
        error.message,
        "a mask is only on call, apply, resume and par"
    );
}

/// `pretty` は空の `mask` を書かないので、読み直した表示が元と変わる形は読まない。
#[test]
fn an_empty_mask_is_an_error() {
    let error = parse_error(
        "entry g\nfn g(x.0: int) -> int {\n  mask #0 = []\n  let y.1: int = mask #0 call g(1)\n  return y.1\n}\n",
    );
    assert_eq!(error.line, 3);
    assert_eq!(error.message, "an empty mask");
}

#[test]
fn tag_block_variable_and_operation_numbers_are_plain_digits() {
    let error = parse_error("entry f\nfn f() -> int {\n  return #+1\n}\n");
    assert_eq!(error.line, 3);
    assert_eq!(error.message, "expected a variable `name.N`, found `#+1`");

    let error =
        parse_error("entry f\nfn f() -> obj {\n  let x.0: obj = con #0 #+1(2)\n  return x.0\n}\n");
    assert_eq!(error.line, 3);
    assert_eq!(error.message, "expected a tag `#N`, found `#+1`");

    let error = parse_error("entry f\nfn f() -> int {\n  jump b+0()\n}\n");
    assert_eq!(error.line, 3);
    assert_eq!(error.message, "expected a block `bN`, found `b+0`");

    let error = parse_error(
        "effect Ask { ask() -> tobj }\nentry f\nfn f() -> int {\n  let t.0: int = perform Ask.#+0()\n  return t.0\n}\n",
    );
    assert_eq!(error.line, 4);
    assert_eq!(error.message, "`Ask` has no operation `#+0`");

    // 先頭の 0 を許すと、表示し直したときに元のテキストに戻らない
    let error = parse_error("entry f\nfn f(x.01: int) -> int {\n  return x.01\n}\n");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "expected a variable `name.N`, found `x.01`");

    let error = parse_error("entry f\nfn f() -> int {\n  jump b01()\nb1:\n  return 1\n}\n");
    assert_eq!(error.message, "expected a block `bN`, found `b01`");
}

#[test]
fn successors_and_atoms_come_in_a_fixed_order() {
    let program = read(
        "\
effect Ask { ask(tobj) -> tobj }
entry f
fn f(o.0: tobj, i.1: int, b.2: tobj, a.3: tobj, r.4: tobj) -> int {
  let t.5: int = handle Ask(i.1, b.2) { ask: a.3 } return r.4
  unpack o.0 #0 #0(x.6: int)
  switch t.5 { 1 -> b2, 2 -> b1, _ -> b3 }
b1:
  jump b3(x.6, 7)
b2:
  let t.7: int = apply b.2(x.6)
  return t.7
b3:
  return 0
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
    f.blocks[0].stmts[0]
        .kind
        .for_each_atom(|atom| atoms.push(atom));
    assert_eq!(atoms, [1, 2, 3, 4].map(v));
    let mut atoms = Vec::new();
    f.blocks[0].stmts[1]
        .kind
        .for_each_atom(|atom| atoms.push(atom));
    assert_eq!(atoms, [v(0)]);
    let mut atoms = Vec::new();
    f.blocks[1].term.kind.for_each_atom(|atom| atoms.push(atom));
    assert_eq!(atoms, [v(6), Atom::Int(7)]);
    let mut atoms = Vec::new();
    f.blocks[2].stmts[0]
        .kind
        .for_each_atom(|atom| atoms.push(atom));
    assert_eq!(atoms, [v(2), v(6)]);

    assert_eq!(f.blocks[0].stmts[0].kind.defs(), [VarId(5)]);
    assert_eq!(f.blocks[0].stmts[1].kind.defs(), [VarId(6)]);

    let mut term = f.blocks[0].term.kind.clone();
    term.for_each_successor_mut(|target| target.0 += 10);
    let successors: Vec<BlockId> = term.successors().collect();
    assert_eq!(successors, [12, 11, 13].map(BlockId));
}

#[test]
fn yields_marks_round_trip() {
    round_trip(
        "entry f\nyields fn f(c.0: tobj) -> tobj {\n  let t.1: tobj = yields apply c.0(())\n  return t.1\n}\n",
    );
    round_trip(
        "effect Ask { ask(unit) -> tobj }\nentry g\ninternal yields fn g(c.0: tobj) -> tobj {\n  mask #0 = [Ask]\n  let t.1: tobj = mask #0 yields apply c.0(())\n  return t.1\n}\n",
    );
}

/// `yields` の印は `apply` にだけ付く。`mask` の後でも同じである。
#[test]
fn a_yields_mark_on_anything_but_apply_is_an_error() {
    let error = parse_error(
        "entry f\nfn f() -> int {\n  let t.0: int = yields call f()\n  return t.0\n}\n",
    );
    assert_eq!(error.line, 3);
    assert_eq!(
        error.message,
        "expected `apply` after `yields`, found `call`"
    );

    let error = parse_error(
        "effect Ask { ask(unit) -> tobj }\nentry f\nfn f(k.0: tobj) -> int {\n  mask #0 = [Ask]\n  let t.1: int = mask #0 yields resume k.0(1, ())\n  return t.1\n}\n",
    );
    assert_eq!(error.line, 5);
    assert_eq!(
        error.message,
        "expected `apply` after `yields`, found `resume`"
    );
}

#[test]
fn a_clause_call_takes_no_mask() {
    assert_eq!(
        parse_error(
            "effect State { get(unit) -> tobj }\nentry f\nfn f() -> tobj {\n  mask #0 = [State]\n  let t.2: tobj = mask #0 clause State.get(())\n  return t.2\n}\n"
        )
        .to_string(),
        "line 5: a mask is only on call, apply, resume and par"
    );
}

#[test]
fn lir_instructions_are_not_core_ir() {
    for (text, line, message) in [
        (
            "entry f\nfn f(x.0: int) -> int {\n  tail call f(x.0)\n}\n",
            3,
            "expected a statement, found `tail`",
        ),
        (
            "entry f\nfn f(s.0: obj) -> obj {\n  dup s.0\n  return s.0\n}\n",
            3,
            "expected a statement, found `dup`",
        ),
        (
            "entry f\nfn f(n.0: int) -> tobj {\n  let b.1: tobj = box n.0\n  return b.1\n}\n",
            3,
            "expected a right-hand side, found `box`",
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

#[test]
fn a_block_without_a_terminator_names_the_core_ir_terminators() {
    let error = parse_error("entry f\nfn f() -> int {\n");
    assert_eq!(
        error.message,
        "expected a statement; a block ends with return, jump or switch, found the end of the text"
    );
}

#[test]
fn every_core_ir_instruction_round_trips() {
    round_trip(
        "\
layout Option { None, Some(tobj) }
effect State { get(unit) -> tobj, put(tobj) -> unit }
effect Fail { never fail(tobj) -> never }
entry f
yields fn f(s.0: tobj, o.1: tobj, c.2: tobj, k.3: tobj) -> tobj {
  mask #0 = [State*2]
  mask #1 = [State]
  let w.4: tobj = prim evv_get()
  let e.5: obj = evidence State(s.0, w.4) [&g, closure g(o.1)]
  let m.6: tobj = prim evv_mask[#0](w.4)
  let r.7: tobj = clause State.get(())
  let t.8: tobj = mask #1 yields apply c.2(r.7)
  let p.9: tobj = perform State.get(())
  let q.10: tobj = perform never Fail.fail(p.9)
  let v.11: tobj = resume k.3(q.10, ())
  let h.12: tobj = handle State(s.0, c.2) { get: c.2, put: c.2 } return c.2
  let n.13: tobj = con Option #1(h.12)
  let x.14: tobj = closure g(n.13)
  let d.15: unit = drop x.14
  let z.16: obj = const \"z\"
  let l.17: unit = extern std.Prelude.println(z.16)
  let c.18: tobj = call g(e.5, ())
  switch o.1 Option { #0 -> b1, #1(y.19: tobj) -> b2 }
b1:
  jump b3(m.6)
b2:
  unpack y.19 Option #1(i.20: tobj)
  jump b3(i.20)
b3(j.21: tobj):
  return j.21
}
internal yields clause State.get fn g(e.0: obj, u.1: unit) -> tobj {
  let s.2: tobj = prim ev_take_state(e.0)
  return s.2
}
",
    );
}

#[test]
fn marks_round_trip_through_the_text_form() {
    let program = round_trip(
        "\
entry f
fn f(x.0: tobj lin, y.1: tobj poly) -> tobj poly {
  let a.2: tobj lin = apply y.1(x.0)
  jump b1(a.2)
b1(j.3: tobj poly):
  return j.3
}
",
    );
    let f = &program.functions[0];
    assert_eq!(f.ret_mark, eml_lir::Mark::Poly);
    assert_eq!(f.vars[0].mark, eml_lir::Mark::Lin);
    assert!(read("entry f\nfn f(x.0: tobj unr) -> tobj {\n  return x.0\n}\n").is_err());
}

#[test]
fn field_marks_round_trip_through_the_text_form() {
    let program = round_trip(
        "\
layout Option { None, Some(tobj) }
entry f
fn f(o.0: tobj lin) -> tobj poly {
  switch o.0 Option { #0 -> b1, #1(y.1: tobj lin) -> b2 }
b1:
  return ()
b2:
  unpack y.1 Option #1(i.2: tobj poly)
  return i.2
}
",
    );
    let f = &program.functions[0];
    assert_eq!(f.vars[1].mark, eml_lir::Mark::Lin);
    assert_eq!(f.vars[2].mark, eml_lir::Mark::Poly);
}

#[test]
fn a_mask_with_two_items_reads_back() {
    let program = round_trip(
        "\
effect State { get(unit) -> tobj }
effect Yield { y(unit) -> tobj }
entry f
fn f(c.0: tobj) -> tobj {
  mask #0 = [State, Yield@1]
  let t.1: tobj = mask #0 yields apply c.0(())
  return t.1
}
",
    );
    let StmtKind::Let {
        var: _,
        rhs: Rhs::Call { mask, .. },
    } = &program.functions[0].blocks[0].stmts[0].kind
    else {
        panic!("not a call");
    };
    let item = |effect, keep| MaskItem {
        effect,
        keep,
        skip: 1,
    };
    let mask = mask.expect("the call has a mask");
    assert_eq!(program.masks[mask], [item(0, 0), item(1, 1)]);
}

/// 同じ`mask`の呼び出しは、別の関数にあっても同じ番号を持つ。テキストの番号は関数ごとに`#0`から振る。
#[test]
fn calls_share_a_mask() {
    let program = round_trip(
        "\
effect State { get(tobj) -> tobj }
entry f
fn f(c.0: tobj) -> tobj {
  mask #0 = [State*2]
  mask #1 = [State]
  let t.1: tobj = mask #0 apply c.0(())
  let u.2: tobj = mask #1 call g(c.0)
  let v.3: tobj = mask #0 apply c.0(())
  return v.3
}
fn g(c.0: tobj) -> tobj {
  mask #0 = [State]
  let t.1: tobj = mask #0 apply c.0(())
  return t.1
}
",
    );
    let masks = |function: usize| -> Vec<Option<MaskRef>> {
        let stmts = program.functions[function].blocks[0].stmts.iter();
        stmts
            .map(|stmt| match &stmt.kind {
                StmtKind::Let {
                    rhs: Rhs::Call { mask, .. },
                    ..
                } => *mask,
                _ => panic!("not a call"),
            })
            .collect()
    };
    let (f, g) = (masks(0), masks(1));
    assert_eq!(f[0], f[2]);
    assert_ne!(f[0], f[1]);
    assert_eq!(f[1], g[0]);
    assert_eq!(program.masks.iter().count(), 2);
}

#[test]
fn prompt_marker_round_trips() {
    let program = round_trip(
        "entry f\nfn f(b.0: tobj, ev.1: obj) -> obj {\n  let x.2: tobj poly = yields apply b.0(()) prompt ev.1\n  return ev.1\n}\n",
    );
    let StmtKind::Let {
        rhs: Rhs::Call { call, .. },
        ..
    } = &program.functions[0].blocks[0].stmts[0].kind
    else {
        panic!("expected a call");
    };
    assert_eq!(call.prompt(), Some(VarId(1)));
    let mut atoms = Vec::new();
    call.for_each_atom(|atom| atoms.push(atom));
    assert_eq!(atoms, vec![v(0), Atom::Unit]);
}

/// 一様な位置の始まりは `fn` の前に `uniform from N` で書き、型どおりの関数は何も書かない
/// (docs/spec/lir.md の「関数の ABI」)。
#[test]
fn splits_and_sites_round_trip() {
    let program = round_trip(
        "\
entry f
internal uniform from 1 fn a(m.0: tobj, s.1: unit) -> tobj {
  return m.0
}
internal yields uniform from 0 fn b(p.0: unit) -> tobj {
  return ()
}
fn f(c.0: tobj, x.1: int) -> tobj {
  let t.2: tobj = apply c.0(#1, x.1)
  let t.3: tobj = apply t.2(x.1, ())
  return t.3
}
internal yields uniform from 1 fn f$k0(a.0: int, x.1: tobj) -> tobj {
  return x.1
}
internal uniform from 1 fn g(x.0: tobj, k.1: tobj, s.2: unit) -> tobj {
  return x.0
}
internal uniform from 0 fn r(x.0: tobj, s.1: unit) -> tobj {
  return x.0
}
",
    );
    let splits: Vec<Option<u32>> = program.functions.iter().map(|f| f.split).collect();
    assert_eq!(splits, [Some(1), Some(0), None, Some(1), Some(1), Some(0)]);
}

#[test]
fn a_masked_par_round_trips() {
    let text = "\
layout (,) { (,)(tobj, tobj) }
effect Main.State { get(unit) -> tobj }
entry f
fn f(a.0: tobj, b.1: tobj) -> obj {
  mask #0 = [Main.State]
  let t.2: obj = mask #0 par (,) #0(a.0, b.1) @\"main.em\":4:7
  return t.2
}
";
    let program = read(text).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(eml_core_ir::text::write(&program), text);
    round_trip(&text.replace(" @\"main.em\":4:7", ""));
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::at(
                eml_lir::Loc {
                    file: 0,
                    line: std::num::NonZeroU32::new(4).unwrap(),
                    column: 7,
                },
                ScopeId::ROOT,
            ),
            StmtKind::Let {
                var: VarId(2),
                rhs: Rhs::Call {
                    call: Call::Par {
                        left: v(0),
                        right: v(1),
                        pair: eml_lir::Ctor {
                            layout: eml_lir::LayoutId(0),
                            tag: 0,
                        },
                    },
                    mask: Some(MaskRef(0)),
                },
            },
        )
    );
}

/// Core IR の表示も、`blocking` の呼び出しの受け付けと取り出しを LIR と同じ語で書いて読み戻す。
#[test]
fn c_tables_with_blocking_calls_read_back() {
    use eml_extern::{CFnId, ExternRef};
    let program = round_trip(
        "\
cfn \"Main.count\" symbol \"count\" blocking link [] (text, i64) -> i64
entry f
fn f(s.0: obj, w.1: enum) -> int {
  let op.2: int = extern submit Main.count(s.0, 3)
  let t.3: int = extern take Main.count(op.2, w.1, s.0)
  return t.3
}
",
    );
    let stmts = &program.functions[0].blocks[0].stmts;
    assert_eq!(
        stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(2),
                rhs: Rhs::Extern {
                    ext: ExternRef::CSubmit(CFnId(0)),
                    args: vec![v(0), Atom::Int(3)],
                },
            },
        )
    );
    assert_eq!(
        stmts[1],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(3),
                rhs: Rhs::Extern {
                    ext: ExternRef::CTake(CFnId(0)),
                    args: vec![v(2), v(1), v(0)],
                },
            },
        )
    );
}

#[test]
fn c_tables_read_back_in_core_ir() {
    use eml_extern::{CFnId, ExternRef};
    // 読み手は書いた順の表を保ち、書き手は参照する行だけを書く
    let program = read(
        "\
chandle \"Main.Solver\" drop \"solver_free\" link [linux \"openblas\", macos framework \"Accelerate\"]
cfn \"Main.dgemm\" symbol \"cblas_dgemm\" pure link [linux \"openblas\"] (i32, f64, array, mut_array, i32) -> void
cfn \"Main.open\" symbol \"solver_new\" blocking link [] (size_t, text, unit) -> handle \"Main.Solver\"
entry f
fn f(x.0: int, s.1: obj) -> obj {
  let h.2: obj lin = extern Main.open(x.0, s.1, ())
  return h.2
}
",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    round_trip(&write(&program));
    assert_eq!(program.c_handles.len(), 1);
    assert_eq!(program.c_functions.len(), 2);
    assert_eq!(
        program.functions[0].blocks[0].stmts[0],
        Stmt::new(
            At::NONE,
            StmtKind::Let {
                var: VarId(2),
                rhs: Rhs::Extern {
                    ext: ExternRef::C(CFnId(1)),
                    args: vec![v(0), v(1), Atom::Unit],
                },
            },
        )
    );
}

#[test]
fn borrowed_parameters_are_an_error() {
    let function = parse_error("entry f\nfn f(borrowed s.0: obj) -> int {\n  return 0\n}\n");
    assert_eq!(function.line, 2);
    assert!(function.message.contains("borrowed"), "{function}");
    let label = parse_error(
        "\
entry f
fn f(x.0: obj) -> int {
  jump b1(x.0)
b1(borrowed y.1: obj):
  return 0
}
",
    );
    assert_eq!(label.line, 4);
    assert!(label.message.contains("borrowed"), "{label}");
}

/// `root`の行は始めの関数を名前で指す。エントリは名前で決まるので書かない (docs/spec/lir.mdの「LIR の命令」)。
/// 行がなければ`root`はない。
#[test]
fn a_root_round_trips() {
    let program = round_trip(
        "\
entry entry$main
root start
fn entry$main(t.0: obj lin) -> obj lin {
  return t.0
}
fn start() -> obj lin {
  let s.0: obj lin = const \"t\"
  return s.0
}
",
    );
    assert_eq!(program.root, Some(eml_lir::FnIdx(1)));
    assert_eq!(program.entry, eml_lir::FnIdx(0));
    let program = round_trip("entry f\nfn f() -> unit {\n  return ()\n}\n");
    assert_eq!(program.root, None);
}

/// 文と終端の出どころと、関数のスコープの表を書いて読み戻す。出どころを消したプログラムはどちらも書かない。
/// 書き方はLIRと同じである(docs/spec/lir.mdの「テキストの形」)。
#[test]
fn origins_round_trip() {
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry g
fn f(x.0: int, a.1: tobj, b.2: tobj) -> int {
  scope s0: function \"Main.f\" @\"main.em\":1:1..9:20
  scope s1: std local \"go\" \"Main.f\" @\"lib/Std.em\":2:3..4:5 <- @\"main.em\":3:4
  scope s2: lambda \"Main.f\" <- @s1
  let t.3: int = extern \"core.Prelude.Num Int.+\"(x.0, 1) @\"main.em\":3:4
  let t.4: int = call g(t.3) @s2
  let t.5: obj = par (,) #0(a.1, b.2) @\"lib/Std.em\":2:4 s1
  switch t.4 { 0 -> b1, _ -> b2 } @\"main.em\":5:1
b1:
  jump b2() @s2
b2:
  return t.4 @\"lib/Std.em\":4:1 s1
}
fn g(a.0: int) -> int {
  return a.0
}
";
    let program = read(text).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(write(&program), text);
    let shown = write(&eml_test_support::erase_core_origins(&program));
    assert!(!shown.contains("scope") && !shown.contains('@'), "{shown}");
    let f = &program.functions[0];
    assert_eq!(f.scopes.len(), 3);
    let main = |line, column| eml_lir::Loc {
        file: 0,
        line: std::num::NonZeroU32::new(line).unwrap(),
        column,
    };
    let ats: Vec<At> = f.ats().collect();
    assert_eq!(ats[0], At::at(main(3, 4), ScopeId::ROOT));
    assert_eq!(ats[1], At::unplaced(ScopeId(2)));
    assert_eq!(ats[2].scope, ScopeId(1));
    assert_eq!(ats[3], At::at(main(5, 1), ScopeId::ROOT));
    // 位置は、`extern`と`par`の命令でなく、それを束縛する文が持つ
    assert!(matches!(
        &f.blocks[0].stmts[2].kind,
        StmtKind::Let {
            rhs: Rhs::Call {
                call: Call::Par { .. },
                ..
            },
            ..
        }
    ));
    // 表を書かない関数は既定の表を持ち、出どころのない終端は何も書かない
    let g = &program.functions[1];
    assert_eq!(g.scopes.len(), 1);
    assert_eq!(g.blocks[0].term.at, At::NONE);
}
