//! 書き手は、蓄えた番号も表の順も読まずに、印刷しながら正規形の番号を振る(docs/spec/lir.mdの「正規形」)。番号と
//! 表の順を並べ替えたプログラムを書くと、同じテキストになる。

use eml_extern::{CFnId, CFunction, CHandleId, CHandleType, CParam, CRet, ExternRef};
use eml_lir::text::{read, write};
use eml_lir::{
    At, Atom, Block, Call, Case, CasePattern, Ctor, FnIdx, LayoutId, Loc, MaskRef, Masks, Prim,
    Program, Repr, Rhs, Scope, ScopeId, SourceId, Stmt, StmtKind, StructId, StructShape, Structs,
    Term, TermKind, VarId,
};

use crate::common::programs::ui_programs;

/// 番号と表の順を、決まった形で並べ替える。関数、配置、文字列、`mask`、ファイル、ソース、Cの関数とハンドルの型、変数は
/// 逆の順にする。構造体の形は内側を先に保ち、スコープは親を先に保つ。エフェクトの番号には意味があるので保つ。
fn permute(program: &Program) -> Program {
    let maps = Maps::new(program);
    let functions = program
        .functions
        .iter()
        .rev()
        .map(|function| {
            let vars = function.vars.len();
            let scopes = scope_order(&function.scopes);
            let at = |at: At| maps.at(at, &scopes);
            let var = |v: VarId| VarId((vars - 1 - v.0 as usize) as u32);
            let mut new_scopes = vec![None; function.scopes.len()];
            for (old, scope) in function.scopes.iter().enumerate() {
                new_scopes[scopes[old] as usize] = Some(Scope {
                    source: SourceId(flip(program.sources.len(), scope.source.0)),
                    parent: scope.parent.map(at),
                });
            }
            eml_lir::LirFn {
                vars: function
                    .vars
                    .iter()
                    .rev()
                    .map(|info| eml_lir::VarInfo {
                        repr: maps.repr(info.repr),
                        ..info.clone()
                    })
                    .collect(),
                rets: function
                    .rets
                    .iter()
                    .map(|&(repr, mark)| (maps.repr(repr), mark))
                    .collect(),
                blocks: function
                    .blocks
                    .iter()
                    .map(|block| Block {
                        params: block.params.iter().map(|&v| var(v)).collect(),
                        borrowed: block.borrowed.iter().map(|&v| var(v)).collect(),
                        stmts: block
                            .stmts
                            .iter()
                            .map(|stmt| Stmt::new(at(stmt.at), maps.stmt(&stmt.kind, &var)))
                            .collect(),
                        term: Term::new(at(block.term.at), maps.term(&block.term.kind, &var)),
                    })
                    .collect(),
                scopes: new_scopes.into_iter().map(Option::unwrap).collect(),
                ..function.clone()
            }
        })
        .collect();
    let mut effects = program.effects.clone();
    for effect in &mut effects {
        for op in &mut effect.operations {
            for param in &mut op.params {
                *param = maps.repr(*param);
            }
            if let eml_lir::OpRet::Repr(repr) = &mut op.ret {
                *repr = maps.repr(*repr);
            }
        }
    }
    let handle = |id: CHandleId| CHandleId(flip(program.c_handles.len(), id.0));
    Program {
        functions,
        entry: maps.function(program.entry),
        root: program.root.map(|root| maps.function(root)),
        strings: program.strings.iter().rev().cloned().collect(),
        layouts: program
            .layouts
            .iter()
            .rev()
            .map(|layout| {
                let mut layout = layout.clone();
                for ctor in &mut layout.constructors {
                    for field in &mut ctor.fields {
                        *field = maps.repr(*field);
                    }
                }
                layout
            })
            .collect(),
        structs: maps.structs.clone(),
        masks: maps.masks.clone(),
        effects,
        files: program.files.iter().rev().cloned().collect(),
        sources: program
            .sources
            .iter()
            .rev()
            .map(|source| {
                let mut source = source.clone();
                if let Some(span) = &mut source.span {
                    span.file = flip(program.files.len(), span.file);
                }
                source
            })
            .collect(),
        c_functions: program
            .c_functions
            .iter()
            .rev()
            .map(|function| {
                let params = function
                    .params
                    .iter()
                    .map(|&param| match param {
                        CParam::Handle(id) => CParam::Handle(handle(id)),
                        param => param,
                    })
                    .collect();
                let ret = match function.ret {
                    CRet::Handle(id) => CRet::Handle(handle(id)),
                    ret => ret,
                };
                CFunction::new(
                    function.name.clone(),
                    function.symbol.clone(),
                    function.links.clone(),
                    function.pure,
                    function.blocking,
                    params,
                    ret,
                )
            })
            .collect(),
        c_handles: program
            .c_handles
            .iter()
            .rev()
            .cloned()
            .collect::<Vec<CHandleType>>(),
    }
}

fn flip(len: usize, index: u32) -> u32 {
    (len - 1 - index as usize) as u32
}

/// スコープの新しい番号。根は`s0`のままで、ほかは深さの順に、同じ深さでは番号の逆の順に並べる。親は子より浅いので、
/// 親の番号は子より小さいままである。
fn scope_order(scopes: &[Scope]) -> Vec<u32> {
    let depth = |mut index: usize| {
        let mut depth = 0;
        while let Some(parent) = scopes[index].parent {
            index = parent.scope.0 as usize;
            depth += 1;
        }
        depth
    };
    let mut order: Vec<usize> = (1..scopes.len()).collect();
    order.sort_by_key(|&index| (depth(index), std::cmp::Reverse(index)));
    let mut numbers = vec![0; scopes.len()];
    for (new, old) in order.into_iter().enumerate() {
        numbers[old] = new as u32 + 1;
    }
    numbers
}

/// プログラム全体の表の付け替え。
struct Maps {
    functions: usize,
    layouts: usize,
    strings: usize,
    files: usize,
    c_functions: usize,
    /// 古い構造体の番号ごとの新しい番号。
    struct_ids: Vec<StructId>,
    structs: Structs,
    masks: Masks,
}

impl Maps {
    fn new(program: &Program) -> Maps {
        let shapes = program.structs.shapes();
        let mut maps = Maps {
            functions: program.functions.len(),
            layouts: program.layouts.len(),
            strings: program.strings.len(),
            files: program.files.len(),
            c_functions: program.c_functions.len(),
            struct_ids: Vec::new(),
            structs: Structs::default(),
            masks: Masks::default(),
        };
        let mut ids = vec![None; shapes.len()];
        for id in (0..shapes.len()).rev() {
            maps.intern(shapes, &mut ids, id);
        }
        let masks: Vec<_> = program.masks.iter().collect();
        for items in masks.into_iter().rev() {
            maps.masks.intern(items.to_vec());
        }
        maps.struct_ids = ids.into_iter().map(Option::unwrap).collect();
        maps
    }

    /// 形を内側から先に作り直す。番号の大きい形から始めるので、元とは違う順になる。
    fn intern(
        &mut self,
        shapes: &[StructShape],
        ids: &mut [Option<StructId>],
        id: usize,
    ) -> StructId {
        if let Some(new) = ids[id] {
            return new;
        }
        let fields = shapes[id]
            .fields
            .iter()
            .map(|&(repr, mark)| match repr {
                Repr::Struct(inner) => (
                    Repr::Struct(self.intern(shapes, ids, inner.0 as usize)),
                    mark,
                ),
                repr => (repr, mark),
            })
            .collect();
        let new = self.structs.intern(StructShape {
            layout: self.layout(shapes[id].layout),
            fields,
        });
        ids[id] = Some(new);
        new
    }

    fn function(&self, id: FnIdx) -> FnIdx {
        FnIdx(flip(self.functions, id.0))
    }

    fn layout(&self, id: LayoutId) -> LayoutId {
        LayoutId(flip(self.layouts, id.0))
    }

    fn ctor(&self, ctor: Ctor) -> Ctor {
        Ctor {
            layout: self.layout(ctor.layout),
            tag: ctor.tag,
        }
    }

    fn repr(&self, repr: Repr) -> Repr {
        match repr {
            Repr::Struct(id) => Repr::Struct(self.struct_ids[id.0 as usize]),
            repr => repr,
        }
    }

    fn at(&self, at: At, scopes: &[u32]) -> At {
        At {
            loc: at.loc.map(|loc| Loc {
                file: flip(self.files, loc.file),
                ..loc
            }),
            scope: ScopeId(scopes[at.scope.0 as usize]),
        }
    }

    fn atom(&self, atom: Atom, var: &impl Fn(VarId) -> VarId) -> Atom {
        match atom {
            Atom::Var(v) => Atom::Var(var(v)),
            Atom::Fn(target) => Atom::Fn(self.function(target)),
            atom => atom,
        }
    }

    fn atoms(&self, atoms: &[Atom], var: &impl Fn(VarId) -> VarId) -> Vec<Atom> {
        atoms.iter().map(|&atom| self.atom(atom, var)).collect()
    }

    fn ext(&self, ext: ExternRef) -> ExternRef {
        let c = |id: CFnId| CFnId(flip(self.c_functions, id.0));
        match ext {
            ExternRef::Std(ext) => ExternRef::Std(ext),
            ExternRef::C(id) => ExternRef::C(c(id)),
            ExternRef::CSubmit(id) => ExternRef::CSubmit(c(id)),
            ExternRef::CTake(id) => ExternRef::CTake(c(id)),
        }
    }

    fn call(&self, call: &Call, var: &impl Fn(VarId) -> VarId) -> Call {
        match call {
            Call::Direct(target, args) => {
                Call::Direct(self.function(*target), self.atoms(args, var))
            }
            Call::Apply {
                callee,
                args,
                yields,
                prompt,
            } => Call::Apply {
                callee: self.atom(*callee, var),
                args: self.atoms(args, var),
                yields: *yields,
                prompt: prompt.map(var),
            },
            Call::Clause { effect, op, args } => Call::Clause {
                effect: *effect,
                op: *op,
                args: self.atoms(args, var),
            },
            Call::Par { left, right, pair } => Call::Par {
                left: self.atom(*left, var),
                right: self.atom(*right, var),
                pair: self.ctor(*pair),
            },
        }
    }

    fn rhs(&self, rhs: &Rhs, var: &impl Fn(VarId) -> VarId) -> Rhs {
        match rhs {
            Rhs::Call(call) => Rhs::Call(self.call(call, var)),
            Rhs::MakeClosure(target, args) => {
                Rhs::MakeClosure(self.function(*target), self.atoms(args, var))
            }
            Rhs::Extern { ext, args } => Rhs::Extern {
                ext: self.ext(*ext),
                args: self.atoms(args, var),
            },
            Rhs::ConstString(index) => Rhs::ConstString(flip(self.strings, *index)),
            Rhs::Con { ctor, args, reuse } => Rhs::Con {
                ctor: self.ctor(*ctor),
                args: self.atoms(args, var),
                reuse: reuse.as_ref().map(|reuse| eml_lir::Reuse {
                    token: var(reuse.token),
                    ..reuse.clone()
                }),
            },
            Rhs::Drop(atom) => Rhs::Drop(self.atom(*atom, var)),
            Rhs::Box(atom) => Rhs::Box(self.atom(*atom, var)),
            Rhs::Unbox(atom) => Rhs::Unbox(self.atom(*atom, var)),
            Rhs::Prim(Prim::EvvMask(mask), args) => {
                let mask = flip(self.masks.iter().count(), mask.0);
                Rhs::Prim(Prim::EvvMask(MaskRef(mask)), self.atoms(args, var))
            }
            Rhs::Prim(prim, args) => Rhs::Prim(prim.clone(), self.atoms(args, var)),
            Rhs::Evidence {
                effect,
                state,
                outer,
                entries,
            } => Rhs::Evidence {
                effect: *effect,
                state: self.atom(*state, var),
                outer: self.atom(*outer, var),
                entries: entries
                    .iter()
                    .map(|(target, captures)| (self.function(*target), self.atoms(captures, var)))
                    .collect(),
            },
        }
    }

    fn stmt(&self, kind: &StmtKind, var: &impl Fn(VarId) -> VarId) -> StmtKind {
        let vars = |vars: &[VarId]| vars.iter().map(|&v| var(v)).collect();
        let fields = |fields: &[Option<VarId>]| fields.iter().map(|field| field.map(var)).collect();
        match kind {
            StmtKind::Let { var: bound, rhs } => StmtKind::Let {
                var: var(*bound),
                rhs: self.rhs(rhs, var),
            },
            StmtKind::LetMany { vars: bound, call } => StmtKind::LetMany {
                vars: vars(bound),
                call: self.call(call, var),
            },
            StmtKind::Unpack {
                value,
                ctor,
                fields: bound,
            } => {
                let mut fields = bound.clone();
                for field in fields.vars_mut() {
                    *field = var(*field);
                }
                StmtKind::Unpack {
                    value: var(*value),
                    ctor: self.ctor(*ctor),
                    fields,
                }
            }
            StmtKind::UnboxStruct {
                value,
                ctor,
                fields: bound,
            } => StmtKind::UnboxStruct {
                value: var(*value),
                ctor: self.ctor(*ctor),
                fields: fields(bound),
            },
            StmtKind::Dup(v) => StmtKind::Dup(var(*v)),
            StmtKind::Decref(v) => StmtKind::Decref(var(*v)),
            StmtKind::Release {
                value,
                ctor,
                fields: kept,
                token,
                unboxed,
            } => StmtKind::Release {
                value: var(*value),
                ctor: self.ctor(*ctor),
                fields: fields(kept),
                token: token.map(var),
                unboxed: *unboxed,
            },
            StmtKind::DropToken(v) => StmtKind::DropToken(var(*v)),
        }
    }

    fn term(&self, kind: &TermKind, var: &impl Fn(VarId) -> VarId) -> TermKind {
        match kind {
            TermKind::Return(atom) => TermKind::Return(self.atom(*atom, var)),
            TermKind::ReturnMany(atoms) => TermKind::ReturnMany(self.atoms(atoms, var)),
            TermKind::TailCall(call) => TermKind::TailCall(self.call(call, var)),
            TermKind::Jump { target, args } => TermKind::Jump {
                target: *target,
                args: self.atoms(args, var),
            },
            TermKind::Switch {
                scrutinee,
                layout,
                cases,
                default,
            } => TermKind::Switch {
                scrutinee: self.atom(*scrutinee, var),
                layout: layout.map(|layout| self.layout(layout)),
                cases: cases
                    .iter()
                    .map(|case| Case {
                        patterns: case
                            .patterns
                            .iter()
                            .map(|&pattern| match pattern {
                                CasePattern::String(index) => {
                                    CasePattern::String(flip(self.strings, index))
                                }
                                pattern => pattern,
                            })
                            .collect(),
                        fields: case.fields.iter().map(|&v| var(v)).collect(),
                        target: case.target,
                    })
                    .collect(),
                default: *default,
            },
        }
    }
}

/// 表と番号をひととおり持つ、手で書いたプログラム。
const PROGRAM: &str = "\
layout (,) { (,)(tobj, tobj) }
layout M.Pair { Pair(tobj, int) }
layout M.Vec { Vec(float, float) }
effect E {}
chandle \"M.Handle\" link []
cfn \"M.close\" symbol \"close\" link [] (handle \"M.Handle\") -> void
cfn \"M.open\" symbol \"open\" link [] (text) -> handle \"M.Handle\"
entry main
fn helper(a.0: int, b.1: M.Pair{M.Vec{float, float}, int}) -> int {
  scope s0: function \"helper\" @\"b.em\":1:1..9:1
  scope s1: lambda \"helper\" @\"b.em\":2:1..3:1 <- @\"b.em\":2:1
  scope s2: local \"go\" \"helper\" @\"a.em\":1:1..2:1 <- @\"b.em\":2:3 s1
  let s.2: obj = const \"x\" @\"a.em\":1:2 s2
  switch s.2 { \"y\" -> b1, _ -> b2 } @\"b.em\":4:1
b1:
  return a.0 @\"b.em\":2:2 s1
b2:
  let t.3: int = extern M.open(s.2)
  let u.4: unit = extern M.close(t.3)
  return 1
}
fn main() -> unit {
  let p.0: obj = con (,) #0(1, 2)
  let q.1: int = call helper(3, p.0)
  let c.2: obj = closure helper(q.1)
  unpack p.0 (,) #0[1](y.3: tobj)
  return ()
}
fn masked(w.0: evv) -> evv {
  mask #0 = [E*2]
  mask #1 = [E]
  let m.1: evv = prim evv_mask[#0](w.0)
  let n.2: evv = prim evv_mask[#1](m.1)
  let o.3: evv = prim evv_mask[#0](n.2)
  return o.3
}
";

/// 変数、関数、配置、文字列、構造体、`mask`、ファイル、ソース、スコープ、Cの表を並べ替えても、書いたテキストは変わらない。
#[test]
fn write_ignores_numbering() {
    let program = read(PROGRAM).unwrap_or_else(|error| panic!("{error}"));
    let permuted = permute(&program);
    assert_ne!(permuted, program, "the permutation must change the program");
    assert_eq!(write(&permuted), write(&program));
    let programs = ui_programs();
    let step = programs.len().div_ceil(20);
    for program in programs.iter().step_by(step) {
        let lir = eml_test_support::lir_until(
            eml_test_support::with_modules(&program.entry, &program.module_refs()),
            eml_lir::Pass::Reuse,
        );
        assert_eq!(write(&permute(&lir)), write(&lir), "{}", program.name);
    }
}

/// 番号を振り直したプログラムを正規形にすると、正規形のテキストを読んだプログラムに戻る。もう一度かけても変わらない。
#[test]
fn canonical_is_idempotent() {
    let program = read(PROGRAM).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(write(&program), PROGRAM, "the fixture is canonical");
    let mut once = permute(&program);
    eml_lir::canonical(&mut once);
    assert_eq!(once, program);
    let mut twice = once.clone();
    eml_lir::canonical(&mut twice);
    assert_eq!(twice, once);
    let programs = ui_programs();
    let step = programs.len().div_ceil(20);
    for program in programs.iter().step_by(step) {
        let once: Program = (*eml_test_support::lir(eml_test_support::with_modules(
            &program.entry,
            &program.module_refs(),
        )))
        .clone();
        let mut twice = once.clone();
        eml_lir::canonical(&mut twice);
        assert!(twice == once, "{}", program.name);
    }
}

/// テキストが参照しない表の項目と変数は落とす。エフェクトは参照しなくても残す。テキストは変わらない。
#[test]
fn canonical_drops_what_the_text_does_not_reach() {
    let text = "\
layout M.Unused { Unused(M.Vec{float, float}) }
layout M.Vec { Vec(float, float) }
effect Unused {}
chandle \"M.Handle\" link []
chandle \"M.Unused\" link []
cfn \"M.close\" symbol \"close\" link [] (handle \"M.Handle\") -> void
cfn \"M.unused\" symbol \"unused\" link [] (handle \"M.Unused\") -> void
entry main
fn main(h.0: int) -> unit {
  scope s0: function \"main\" @\"a.em\":1:1..9:1
  scope s1: lambda \"unused\" @\"b.em\":2:1..3:1 <- @\"b.em\":2:1
  let u.1: unit = extern M.close(h.0) @\"a.em\":2:1
  return ()
}
";
    let mut program = read(text).unwrap_or_else(|error| panic!("{error}"));
    let main = &mut program.functions[0];
    assert_eq!(
        main.scopes.len(),
        2,
        "the reader keeps the unreferenced scope"
    );
    main.vars
        .push(eml_lir::VarInfo::new("dead", Repr::Int, eml_lir::Mark::Unr));
    program.strings.push("unused".to_string());
    program.files.push("c.em".to_string());
    program.masks.intern(Vec::new());
    program.structs.intern(StructShape {
        layout: LayoutId(1),
        fields: vec![(Repr::Int, eml_lir::Mark::Unr)],
    });
    let before = write(&program);
    eml_lir::canonical(&mut program);
    let names = |names: Vec<&str>| names.join(" ");
    assert_eq!(
        names(
            program
                .layouts
                .iter()
                .map(|layout| layout.name.as_str())
                .collect()
        ),
        ""
    );
    assert_eq!(
        names(
            program
                .effects
                .iter()
                .map(|effect| effect.name.as_str())
                .collect()
        ),
        "Unused"
    );
    assert_eq!(
        names(
            program
                .c_handles
                .iter()
                .map(|handle| handle.name.as_str())
                .collect()
        ),
        "M.Handle"
    );
    assert_eq!(
        names(
            program
                .c_functions
                .iter()
                .map(|function| function.name.as_str())
                .collect()
        ),
        "M.close"
    );
    assert_eq!(program.functions[0].scopes.len(), 1);
    assert_eq!(program.functions[0].vars.len(), 2);
    assert!(program.strings.is_empty());
    assert_eq!(program.files, ["a.em"]);
    assert_eq!(program.sources.len(), 1);
    assert!(program.structs.shapes().is_empty());
    assert_eq!(program.masks.iter().count(), 0);
    assert_eq!(write(&program), before);
}

/// 構造体の形は、テキストに最初に現れた順に番号を得る。入れ子の形は外の形より先で、同じ形は1つの番号になる。
#[test]
fn struct_shapes_are_numbered_inner_first_and_deduplicated() {
    let text = "\
layout P { P(float, float) }
layout Q { Q(tobj, int) }
layout R { R(int) }
entry main
fn main(a.0: Q{P{float, float}, int}, b.1: R{int}, c.2: P{float, float}) -> unit {
  return ()
}
";
    let program = read(text).unwrap_or_else(|error| panic!("{error}"));
    let mut permuted = permute(&program);
    let shape = |layout: u32, fields: Vec<Repr>| StructShape {
        layout: LayoutId(layout),
        fields: fields
            .into_iter()
            .map(|repr| (repr, eml_lir::Mark::Unr))
            .collect(),
    };
    // 番号の逆の順にしたので、どの形も前と違う番号にある。参照しない形も足す
    permuted.structs.intern(shape(0, vec![Repr::Unit]));
    assert_ne!(permuted.structs.shapes(), program.structs.shapes());
    eml_lir::canonical(&mut permuted);
    // 配置は名前の順にP、Q、Rである
    assert_eq!(
        permuted.structs.shapes(),
        [
            shape(0, vec![Repr::Float, Repr::Float]),
            shape(1, vec![Repr::Struct(StructId(0)), Repr::Int]),
            shape(2, vec![Repr::Int]),
        ]
    );
    let reprs: Vec<Repr> = permuted.functions[0]
        .vars
        .iter()
        .map(|info| info.repr)
        .collect();
    assert_eq!(
        reprs,
        [
            Repr::Struct(StructId(1)),
            Repr::Struct(StructId(2)),
            Repr::Struct(StructId(0))
        ]
    );
    assert_eq!(permuted, program);
}

/// スコープは、出どころが最初に参照した順に番号を得る。番号のない祖先には、外側から先に振る。参照しないスコープは
/// 落とす。
#[test]
fn scopes_are_numbered_by_first_reference_ancestors_first() {
    let text = "\
entry main
fn main() -> unit {
  scope s0: function \"main\" @\"m.em\":1:1..9:1
  scope s1: lambda \"b\" @\"m.em\":2:1..3:1 <- @\"m.em\":2:1
  scope s2: lambda \"c\" @\"m.em\":2:2..2:9 <- @\"m.em\":2:2 s1
  scope s3: lambda \"a\" @\"m.em\":4:1..5:1 <- @\"m.em\":4:1
  scope s4: lambda \"unused\" @\"m.em\":6:1..6:2 <- @\"m.em\":6:1
  let x.0: obj = const \"x\" @\"m.em\":2:3 s2
  return () @\"m.em\":4:2 s3
}
";
    let mut program = read(text).unwrap_or_else(|error| panic!("{error}"));
    // 書いた番号を並べ替える。新しい番号は0、4、3、1、2である
    renumber_scopes(&mut program.functions[0], &[0, 4, 3, 1, 2]);
    eml_lir::canonical(&mut program);
    let main = &program.functions[0];
    let scopes: Vec<(&str, Option<u32>)> = main
        .scopes
        .iter()
        .map(|scope| {
            (
                program.sources[scope.source.0 as usize].name.as_str(),
                scope.parent.map(|parent| parent.scope.0),
            )
        })
        .collect();
    assert_eq!(
        scopes,
        [
            ("main", None),
            ("b", Some(0)),
            ("c", Some(1)),
            ("a", Some(0))
        ]
    );
    assert_eq!(main.blocks[0].stmts[0].at.scope, ScopeId(2));
    assert_eq!(main.blocks[0].term.at.scope, ScopeId(3));
}

/// スコープの番号を`numbers`の新しい番号に付け替える。表の順も新しい番号の順にする。
fn renumber_scopes(function: &mut eml_lir::LirFn, numbers: &[u32]) {
    let at = |at: At| At {
        scope: ScopeId(numbers[at.scope.0 as usize]),
        ..at
    };
    let mut scopes = vec![None; function.scopes.len()];
    for (old, scope) in function.scopes.iter().enumerate() {
        scopes[numbers[old] as usize] = Some(Scope {
            source: scope.source,
            parent: scope.parent.map(at),
        });
    }
    function.scopes = scopes.into_iter().map(Option::unwrap).collect();
    for block in &mut function.blocks {
        for stmt in &mut block.stmts {
            stmt.at = at(stmt.at);
        }
        block.term.at = at(block.term.at);
    }
}

/// 変数は、関数のテキストに最初に現れた順に番号を得て、名前を保つ。同じ名前の変数は番号で区別し、`p.0`のような
/// 接尾は名前の一部である。現れない変数は落とす。
#[test]
fn variables_keep_their_names_and_take_first_appearance_numbers() {
    let text = "\
entry main
fn main(p.0.0: int, x.1: int) -> int {
  let x.2: obj = const \"s\"
  let y.3: int = call main(x.1, p.0.0)
  return y.3
}
";
    let program = read(text).unwrap_or_else(|error| panic!("{error}"));
    let mut permuted = permute(&program);
    permuted.functions[0]
        .vars
        .push(eml_lir::VarInfo::new("dead", Repr::Int, eml_lir::Mark::Unr));
    eml_lir::canonical(&mut permuted);
    let main = &permuted.functions[0];
    let vars: Vec<(&str, Repr)> = main
        .vars
        .iter()
        .map(|info| (info.name.as_str(), info.repr))
        .collect();
    assert_eq!(
        vars,
        [
            ("p.0", Repr::Int),
            ("x", Repr::Int),
            ("x", Repr::Obj),
            ("y", Repr::Int)
        ]
    );
    assert_eq!(main.params(), [VarId(0), VarId(1)]);
    assert_eq!(permuted, program);
}
