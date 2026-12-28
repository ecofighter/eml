//! extern の宣言と、`eml_extern` の表と標準ライブラリの照らし合わせ。

use eml_extern::{CInt, CLibrary, CLink, Extern, ExternEffect, ExternType, Os, Purity};
use eml_hir::{
    EffectKind, FunctionKind, MethodImpl, Program, RowRef, Signature, TypeDefKind, TypeRefKind,
};

use crate::common::{diagnostics, lower_text};

/// 標準ライブラリだけのプログラム。標準ライブラリは使うモジュールだけを読み込むので、エントリがすべてのモジュールを
/// import する。
fn std_program() -> Program {
    let imports: String = eml_hir::STD
        .iter()
        .filter_map(|(file, _)| file.strip_suffix(".em"))
        .filter(|&name| name != "Prelude")
        .map(|name| format!("import std.{}\n", name.replace('/', ".")))
        .collect();
    let lowered = eml_test_support::lower(eml_test_support::with_std(
        eml_hir::CORE,
        eml_hir::STD,
        &format!("{imports}\nmain : Unit -> <IO> Unit\nmain () = println \"x\""),
    ));
    assert!(
        lowered.diagnostics.is_empty(),
        "{}",
        eml_test_support::short_text(lowered.files(), &lowered.diagnostics)
    );
    lowered.into_stage().program
}

fn canonical(program: &Program, module: eml_hir::ModuleId, name: &str) -> String {
    format!("{}.{name}", program.modules[module].name)
}

/// instance の `extern` で結んだメソッドの行と、行の名前 (`core.Prelude.Eq Int.==`) とシグネチャ。シグネチャはクラスの
/// メソッドのもので、矢印の数と row は instance の頭によらない
/// (docs/spec/internal.mdの「`extern`」)。
fn instance_externs(program: &Program) -> Vec<(eml_extern::Extern, String, &Signature)> {
    let mut found = Vec::new();
    for (id, instance) in program.instances() {
        for &(method, implementation) in instance.methods() {
            let MethodImpl::Extern(e) = implementation else {
                continue;
            };
            let name = format!(
                "{} {}.{}",
                program[instance.class].name, program[instance.head].name, program[method].name
            );
            found.push((
                e,
                canonical(program, id.module, &name),
                &program[method].signature,
            ));
        }
    }
    found
}

#[test]
fn every_extern_type_is_declared_once_in_std() {
    let program = std_program();
    for &ty in ExternType::ALL {
        let found: Vec<_> = program
            .types()
            .filter(|(id, def)| canonical(&program, id.module, &def.name) == ty.row().name)
            .collect();
        assert_eq!(found.len(), 1, "{}", ty.row().name);
        let (id, def) = found[0];
        assert!(
            matches!(def.kind, TypeDefKind::Extern(Some(t)) if t == ty),
            "{}",
            ty.row().name
        );
        assert_eq!(program.extern_type(ty), id);
        assert_eq!(def.params.len(), ty.row().params, "{}", ty.row().name);
    }
}

#[test]
fn every_extern_function_is_declared_once_in_std() {
    // どの行も、std の extern の関数か instance の `extern` のちょうど1つから指される
    // (docs/spec/internal.mdの「`extern`」)
    let program = std_program();
    let instance_externs = instance_externs(&program);
    for &e in Extern::ALL {
        let row = e.row();
        let functions: Vec<_> = program
            .functions()
            .filter(|(_, function)| function.kind == FunctionKind::Extern(Some(e)))
            .collect();
        let methods: Vec<_> = instance_externs
            .iter()
            .filter(|(bound, _, _)| *bound == e)
            .collect();
        assert_eq!(functions.len() + methods.len(), 1, "{}", row.name);
        let module = functions.first().map(|(id, _)| id.module);
        let signature = if let [(id, function)] = functions[..] {
            assert_eq!(
                canonical(&program, id.module, &function.name),
                row.name,
                "{}",
                row.name
            );
            assert!(function.equation_ranges.is_empty(), "{}", row.name);
            assert!(program.body(id).is_none(), "{}", row.name);
            assert_eq!(program.arity(id), Some(row.params.len()), "{}", row.name);
            function.signature.as_ref().expect("a signature")
        } else {
            let (_, name, signature) = methods[0];
            assert_eq!(name, row.name);
            signature
        };
        assert_eq!(signature.arity(), row.params.len(), "{}", row.name);
        // `Panics`と`Effectful`の行だけが、最後の外側の矢印にexternのエフェクトを書く。`Stateful`の行は、そこに
        // 同じモジュールの抽象エフェクトだけを書き、番地の型を読む行はちょうど1つ、ほかの行は何も書かない
        // (docs/spec/lir.mdの「縮約」)。ほかの矢印のrowはどれも空である。
        // ただし、instanceの`extern`で結んだ`Pure`の行は、クラスのメソッドの型が書く`Panic`を持ってよい
        // (`Num Float`の`+`は`Panic`を起こさないが、`Num`の`+`の型は`<Panic>`を持つ)。預かる引数の型の
        // 中の矢印は、閉じたrowを書いてよい。処理系は
        // 預かった閉包や継続を呼ばないからである (docs/spec/internal.mdの「`extern`」)
        let method_bound = functions.is_empty();
        assert_eq!(row.held.len(), row.params.len(), "{}", row.name);
        let held_arrows = held_arrows(signature, row.held);
        // 子と仕事の底が`Panic`を運ぶ`std.Par.par`と`std.Async.fork_job`だけが、コールバックに`Panic`を書いてよい
        // (docs/spec/internal.mdの「`extern`」)
        let callbacks = if matches!(e, Extern::Par | Extern::AsyncForkJob) {
            callback_arrows(signature, row.held)
        } else {
            Vec::new()
        };
        let last = last_outer_arrow(signature);
        for (id, ty) in signature.types.iter() {
            let TypeRefKind::Fn { row: effects, .. } = &ty.kind else {
                continue;
            };
            if row.purity == Purity::Stateful && Some(id) == last {
                let labels: &[eml_hir::EffectId] = match effects {
                    RowRef::Omitted => &[],
                    RowRef::Closed { labels, .. } => &labels.effects,
                    RowRef::Open { .. } | RowRef::Error => {
                        panic!("{} has an open row on its last arrow", row.name)
                    }
                };
                for &label in labels {
                    let def = &program[label];
                    assert_eq!(def.kind, EffectKind::Defined, "{}", row.name);
                    assert!(def.abstract_ops, "{}", row.name);
                    assert_eq!(Some(label.module), module, "{}", row.name);
                }
                let expected = usize::from(e.reads_address());
                assert_eq!(labels.len(), expected, "{}", row.name);
            } else if row.purity != Purity::Pure && Some(id) == last {
                let RowRef::Closed {
                    labels: effects, ..
                } = effects
                else {
                    panic!("{} has no closed row on its last arrow", row.name);
                };
                assert!(
                    !effects.effects.is_empty(),
                    "{} performs no effect",
                    row.name
                );
                for &effect in effects.effects.iter() {
                    assert!(
                        matches!(program[effect].kind, EffectKind::Extern(Some(_))),
                        "{} performs an effect that is not extern",
                        row.name
                    );
                }
            } else if row.purity == Purity::Pure && method_bound && Some(id) == last {
                let only_panic = match effects {
                    RowRef::Omitted => true,
                    RowRef::Closed { labels, .. } => labels.effects.iter().all(|&effect| {
                        program[effect].kind == EffectKind::Extern(Some(ExternEffect::Panic))
                    }),
                    RowRef::Open { .. } | RowRef::Error => false,
                };
                assert!(only_panic, "{} has an effect besides Panic", row.name);
            } else if callbacks.contains(&id) && !held_arrows.contains(&id) {
                let only_panic = match effects {
                    RowRef::Omitted => true,
                    RowRef::Closed { labels, .. } => labels.effects.iter().all(|&effect| {
                        program[effect].kind == EffectKind::Extern(Some(ExternEffect::Panic))
                    }),
                    RowRef::Open { .. } | RowRef::Error => false,
                };
                assert!(
                    only_panic,
                    "{} has an effect besides Panic on a callback",
                    row.name
                );
            } else {
                // 預かる矢印の閉じたrowには`std.Heap.Heap`を書かない。別のworkerかタスクで走る閉包が`Heap`を持たない
                // ようにするためである (docs/spec/internal.mdの「`extern`」)
                let allowed = |&effect: &eml_hir::EffectId| {
                    let def = &program[effect];
                    canonical(&program, effect.module, &def.name) != "std.Heap.Heap"
                };
                let empty = match effects {
                    RowRef::Omitted => true,
                    RowRef::Closed { labels, .. } => {
                        labels.effects.is_empty()
                            || held_arrows.contains(&id) && labels.effects.iter().all(allowed)
                    }
                    RowRef::Open { .. } | RowRef::Error => false,
                };
                assert!(empty, "{} has an effect on an inner arrow", row.name);
            }
        }
    }
}

/// 預かる引数の型の中の矢印。処理系は預かった閉包を呼ばず、名前で呼ぶ std のエントリが後で呼ぶので、その row はエントリの
/// 型が決める (docs/spec/internal.mdの「`extern`」)。
fn held_arrows(signature: &Signature, held: &[bool]) -> Vec<eml_hir::TypeRefId> {
    fn arrows_in(signature: &Signature, ty: eml_hir::TypeRefId, out: &mut Vec<eml_hir::TypeRefId>) {
        match &signature.types[ty].kind {
            TypeRefKind::Fn { param, ret, .. } => {
                out.push(ty);
                arrows_in(signature, *param, out);
                arrows_in(signature, *ret, out);
            }
            TypeRefKind::Con(_, args, _) => args.iter().for_each(|&a| arrows_in(signature, a, out)),
            TypeRefKind::Tuple(elements) => {
                elements.iter().for_each(|&a| arrows_in(signature, a, out))
            }
            TypeRefKind::Var(_) | TypeRefKind::Error => {}
        }
    }
    let mut out = Vec::new();
    let mut spine = signature.ty;
    for &held in held {
        let TypeRefKind::Fn { param, ret, .. } = &signature.types[spine].kind else {
            break;
        };
        if held {
            arrows_in(signature, *param, &mut out);
        }
        spine = *ret;
    }
    out
}

/// 預からない引数の矢印の型そのもの。
fn callback_arrows(signature: &Signature, held: &[bool]) -> Vec<eml_hir::TypeRefId> {
    let mut out = Vec::new();
    let mut spine = signature.ty;
    for &held in held {
        let TypeRefKind::Fn { param, ret, .. } = &signature.types[spine].kind else {
            break;
        };
        if !held && matches!(signature.types[*param].kind, TypeRefKind::Fn { .. }) {
            out.push(*param);
        }
        spine = *ret;
    }
    out
}

/// シグネチャの型を右へたどった最後の矢印。
fn last_outer_arrow(signature: &Signature) -> Option<eml_hir::TypeRefId> {
    let mut last = None;
    let mut id = signature.ty;
    while let TypeRefKind::Fn { ret, .. } = &signature.types[id].kind {
        last = Some(id);
        id = *ret;
    }
    last
}

#[test]
fn every_extern_effect_is_declared_once_in_std() {
    let program = std_program();
    for &e in ExternEffect::ALL {
        let row = e.row();
        let found: Vec<_> = program
            .effects()
            .filter(|(id, def)| canonical(&program, id.module, &def.name) == row.name)
            .collect();
        assert_eq!(found.len(), 1, "{}", row.name);
        let (id, def) = found[0];
        assert_eq!(def.kind, EffectKind::Extern(Some(e)), "{}", row.name);
        assert!(def.generics.type_vars().is_empty(), "{}", row.name);
        let indexed = match e {
            ExternEffect::Io => program.io(),
            ExternEffect::Panic => program.panic(),
        };
        assert_eq!(indexed, id, "{}", row.name);
    }
}

/// `core`の境界の、externの表で確かめられる部分。名前が`core.`で始まる関数の行は`Pure`か`Panics`で書き込まず、`core`で
/// 宣言するexternのエフェクトは`Panic`だけである (docs/spec/stdlib.mdの「`core`の境界」)。
#[test]
fn core_rows_reach_nothing_outside() {
    for &e in Extern::ALL {
        let row = e.row();
        if !row.name.starts_with("core.") {
            continue;
        }
        assert!(
            matches!(row.purity, Purity::Pure | Purity::Panics),
            "{}",
            row.name
        );
        assert!(!row.writes, "{}", row.name);
    }
    let effects: Vec<&str> = ExternEffect::ALL
        .iter()
        .map(|e| e.row().name)
        .filter(|name| name.starts_with("core."))
        .collect();
    assert_eq!(effects, ["core.Prelude.Panic"]);
}

/// `std.Async` の `Async` の操作はランタイムとの ABI なので、抽象エフェクトとして外から隠す
/// (docs/spec/effects.md の「抽象エフェクト」)。extern のエフェクトはいつも隠すので `abstract` を持たず、普通の
/// `pub effect` は操作を公開する。
#[test]
fn the_async_effect_is_abstract() {
    let program = std_program();
    let effect = |name: &str| {
        let found: Vec<_> = program
            .effects()
            .filter(|(id, def)| canonical(&program, id.module, &def.name) == name)
            .map(|(_, def)| def)
            .collect();
        assert_eq!(found.len(), 1, "{name}");
        found[0]
    };
    let async_ = effect("std.Async.Async");
    assert_eq!(async_.kind, EffectKind::Defined);
    assert!(async_.abstract_ops);
    for name in ["std.Prelude.IO", "core.Prelude.Panic"] {
        assert!(
            matches!(effect(name).kind, EffectKind::Extern(Some(_))),
            "{name}"
        );
        assert!(!effect(name).abstract_ops, "{name}");
    }
    let state = effect("std.State.State");
    assert_eq!(state.kind, EffectKind::Defined);
    assert!(!state.abstract_ops);
}

/// `std.Heap`の`Heap`は抽象エフェクトで、externのエフェクトではない。ほかのモジュールはそのhandlerを書けず、
/// externの矢印にも書けない (docs/spec/stdlib.mdの「`std.Heap`」)。
#[test]
fn heap_is_not_an_extern_effect() {
    let program = std_program();
    let (_, heap) = program
        .effects()
        .find(|(id, def)| canonical(&program, id.module, &def.name) == "std.Heap.Heap")
        .expect("`std.Heap.Heap` is declared");
    assert_eq!(heap.kind, EffectKind::Defined);
    assert!(heap.abstract_ops);
    assert!(
        ExternEffect::ALL
            .iter()
            .all(|e| !e.row().name.starts_with("std.Heap."))
    );
}

/// `std.Heap`が公開するのは、型`Ref`、操作を隠したエフェクト`Heap`、値`get`、`set`、`swap`と、instance
/// `Eq (Ref h a)`である。`Region`、`region_new`、`region_alloc`は非公開で、操作`alloc`は起こせない
/// (docs/spec/stdlib.mdの「`std.Heap`」)。
#[test]
fn std_heap_exports() {
    let program = |body: &str| {
        format!("import std.Heap\n\n{body}\n\nmain : Unit -> <IO> Unit\nmain () = println \"x\"\n")
    };
    let public = program(
        "read : Heap.Ref h Int -> <Heap.Heap h> Int\nread r = Heap.get r\n\n\
         write : Heap.Ref h Int -> <Heap.Heap h> Unit\nwrite r = Heap.set r 1\n\n\
         exchange : Heap.Ref h Int -> <Heap.Heap h> Int\nexchange r = Heap.swap r 2",
    );
    assert_eq!(diagnostics(&public), Vec::<String>::new());
    for (body, code) in [
        ("f : Unit -> Unit\nf u = Heap.region_new u", "E1001"),
        ("f : Unit -> Unit\nf u = Heap.region_alloc u", "E1001"),
        ("f : Int -> Unit\nf x = Heap.alloc x", "E1058"),
        ("f : Heap.Region -> Unit\nf r = ()", "E1002"),
    ] {
        let found = diagnostics(&program(body));
        assert!(
            found.len() == 1 && found[0].contains(code),
            "{body}: {found:?}"
        );
    }
    let std = std_program();
    // 公開の値は、ただ1つのrank-1の関数`run_heap`と`new`と3つのexternである。`run_heap`は適用の頭でだけ使え、ほかの
    // 出現は型検査がE2025にする (docs/spec/types.mdの「`run_heap`の適用」)
    let mut functions: Vec<&str> = std
        .functions()
        .filter(|(id, _)| std.modules[id.module].name == "std.Heap")
        .map(|(_, function)| function.name.as_str())
        .collect();
    functions.sort_unstable();
    let visible: Vec<&str> = functions
        .into_iter()
        .filter(|name| {
            diagnostics(&program(&format!(
                "f : Unit -> Unit\nf u =\n  let _ = Heap.{name}\n  u"
            )))
            .is_empty()
        })
        .collect();
    assert_eq!(visible, ["get", "new", "run_heap", "set", "swap"]);
    let eq: Vec<String> = instance_externs(&std)
        .into_iter()
        .filter(|(_, name, _)| name.starts_with("std.Heap."))
        .map(|(_, name, _)| name)
        .collect();
    assert_eq!(eq, ["std.Heap.Eq Ref.=="]);
}

#[test]
fn every_extern_declaration_in_std_names_a_row() {
    let program = std_program();
    for (id, function) in program.functions() {
        if let FunctionKind::Extern(e) = function.kind {
            let e = e.unwrap_or_else(|| panic!("`{}` has no row", function.name));
            assert_eq!(e.row().name, canonical(&program, id.module, &function.name));
        }
    }
    for (id, def) in program.types() {
        if let TypeDefKind::Extern(t) = def.kind {
            let t = t.unwrap_or_else(|| panic!("`{}` has no row", def.name));
            assert_eq!(t.row().name, canonical(&program, id.module, &def.name));
        }
    }
    for (id, def) in program.effects() {
        if let EffectKind::Extern(e) = def.kind {
            let e = e.unwrap_or_else(|| panic!("`{}` has no row", def.name));
            assert_eq!(e.row().name, canonical(&program, id.module, &def.name));
        }
    }
    for (e, name, _) in instance_externs(&program) {
        assert_eq!(e.row().name, name);
    }
    let negate = &program[program.lang.negate];
    assert_eq!(negate.name, "negate");
    assert_eq!(program[negate.class].name, "Num");
}

#[test]
fn the_names_of_the_rows_read_back() {
    for &ty in ExternType::ALL {
        assert_eq!(ExternType::from_name(ty.row().name), Some(ty));
    }
    for &e in Extern::ALL {
        assert_eq!(Extern::from_name(e.row().name), Some(e));
    }
    for &e in ExternEffect::ALL {
        assert_eq!(ExternEffect::from_name(e.row().name), Some(e));
    }
    assert_eq!(Extern::from_name("core.Prelude.not"), None);
    assert_eq!(ExternEffect::from_name("core.Prelude.Int"), None);
}

#[test]
fn an_extern_in_a_user_module_is_reported_once_per_declaration() {
    // 使った位置には重ねない。宣言は extern として読むので、E1005、E1025 も出ない
    let text = "extern f : Int -> Int\n\ng : Int -> Int\ng x = f x\n\nextern data T\n\nh : T -> T\nh x = x\n\nextern effect E\n\nk : Unit -> <E> Unit\nk () = ()";
    assert_eq!(
        diagnostics(text),
        [
            "E1033 1:1 `extern` is only allowed in the standard library",
            "E1033 6:1 `extern` is only allowed in the standard library",
            "E1033 11:1 `extern` is only allowed in the standard library",
        ]
    );
}

#[test]
fn equations_after_a_user_extern_signature_are_ignored() {
    let text = "extern f : Int -> Int\nf x = x";
    assert_eq!(
        diagnostics(text),
        ["E1033 1:1 `extern` is only allowed in the standard library"]
    );
    let lowered = eml_test_support::lower(text);
    let (id, function) = lowered
        .program
        .functions()
        .find(|(_, function)| function.name == "f")
        .expect("f");
    assert_eq!(function.kind, FunctionKind::Extern(None));
    assert!(lowered.program.body(id).is_none());
}

#[test]
fn the_extern_keyword_is_labelled_after_pub() {
    assert_eq!(
        diagnostics("pub extern data T"),
        ["E1033 1:5 `extern` is only allowed in the standard library"]
    );
}

#[test]
fn a_user_extern_type_has_no_parameters_and_no_row() {
    let lowered = eml_test_support::lower("extern data T");
    let (_, def) = lowered
        .program
        .types()
        .find(|(_, def)| def.name == "T")
        .expect("T");
    assert!(matches!(def.kind, TypeDefKind::Extern(None)));
    assert!(def.generics.type_vars().is_empty());
}

#[test]
fn a_signature_without_equation_is_missing_one_in_std_too() {
    // extern でないシグネチャの E1005 と、`=` のない extern でない `data` の E1025 は、標準ライブラリにもかける
    let prelude = format!(
        "{}\nhelper : Int -> Int\ndata Empty\n",
        eml_hir::PRELUDE_SOURCE
    );
    let lowered = eml_test_support::lower(eml_test_support::with_std(
        &[("Prelude.em", &prelude)],
        &[eml_hir::STD[0], eml_hir::STD[1]],
        "",
    ));
    let codes: Vec<String> = lowered
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(codes, ["E1005", "E1025"]);
}

#[test]
fn a_user_extern_effect_has_no_operations_and_no_row() {
    let lowered = eml_test_support::lower("extern effect E");
    let (_, def) = lowered
        .program
        .effects()
        .find(|(_, def)| def.name == "E")
        .expect("E");
    assert_eq!(def.kind, EffectKind::Extern(None));
    assert!(def.operations.is_empty());
}

#[test]
fn a_distant_equation_of_a_user_extern_signature_is_ignored() {
    let text = "extern f : Int -> Int\n\ng : Int -> Int\ng x = x\n\nf x = x";
    assert_eq!(
        diagnostics(text),
        ["E1033 1:1 `extern` is only allowed in the standard library"]
    );
}

#[test]
fn parameters_written_on_a_user_extern_type_count_at_use_sites() {
    let text = "extern data T a\n\nf : T Int -> T Int\nf x = x";
    assert_eq!(
        diagnostics(text),
        ["E1033 1:1 `extern` is only allowed in the standard library",]
    );
    // 型引数は書いたとおりに持つ。def_map が数える型引数の数と、型検査が見る `generics` をそろえるため
    let lowered = eml_test_support::lower(text);
    let (_, def) = lowered
        .program
        .types()
        .find(|(_, def)| def.name == "T")
        .expect("T");
    assert_eq!(def.generics.type_vars().len(), 1);
}

#[test]
fn a_user_extern_function_in_a_clause_adds_nothing_to_e1033() {
    let text = "extern effect E\n\nextern f : Int -> <E> Int\n\ng : Unit -> Int\ng () = handle 1 with\n  | ctl f x k -> k 1";
    assert_eq!(
        diagnostics(text),
        [
            "E1033 1:1 `extern` is only allowed in the standard library",
            "E1033 3:1 `extern` is only allowed in the standard library",
        ]
    );
}

#[test]
fn the_hir_dump_shows_user_externs_with_the_keyword() {
    let text = "extern data T\nextern effect E\nextern f : T -> <E> T";
    insta::assert_snapshot!(lower_text(text), @"
    extern data T
    extern effect E
    extern f : T -> <E> T
    ---
    E1033 1:1 `extern` is only allowed in the standard library
    E1033 2:1 `extern` is only allowed in the standard library
    E1033 3:1 `extern` is only allowed in the standard library
    ");
}

fn c_decl<'a>(program: &'a Program, name: &str) -> &'a eml_hir::CDecl {
    let (_, function) = program
        .functions()
        .find(|(_, function)| function.name == name)
        .unwrap_or_else(|| panic!("{name}"));
    let FunctionKind::C(id) = function.kind else {
        panic!("`{name}` is not a C function: {:?}", function.kind);
    };
    program.c_decl(id)
}

fn type_kind<'a>(program: &'a Program, name: &str) -> &'a TypeDefKind {
    let (_, def) = program
        .types()
        .find(|(_, def)| def.name == name)
        .unwrap_or_else(|| panic!("{name}"));
    &def.kind
}

#[test]
fn an_extern_c_function_in_a_user_module_is_not_e1033() {
    let text = "extern \"C\" pure cos : Float -> Float\n\nextern \"C\" data File\n\nmain : Unit -> <IO> Unit\nmain () = println \"\\{cos 0.0}\"";
    assert_eq!(diagnostics(text), Vec::<String>::new());
    let lowered = eml_test_support::lower(text);
    let (id, function) = lowered
        .program
        .functions()
        .find(|(_, function)| function.name == "cos")
        .expect("cos");
    assert!(matches!(function.kind, FunctionKind::C(_)));
    assert!(!function.kind.has_equations());
    assert!(lowered.program.body(id).is_none());
    assert_eq!(lowered.program.arity(id), Some(1));
    // instance の `extern "C"` のメンバーは、パーサの E0011 だけで、E1033 も E1036 も重ねない
    let member =
        "class C a where\n  c : a -> Int\n\ninstance C Int where\n  extern \"C\" c : Int -> Int";
    assert_eq!(
        diagnostics(member),
        ["E0011 5:10 an instance member cannot be `extern \"C\"`"]
    );
}

#[test]
fn the_default_symbol_is_the_declared_name() {
    let lowered = eml_test_support::lower(
        "extern \"C\" cos : Float -> <IO> Float\nextern \"C\" symbol \"sin\" my_sin : Float -> <IO> Float",
    );
    assert_eq!(c_decl(&lowered.program, "cos").symbol, "cos");
    assert_eq!(c_decl(&lowered.program, "my_sin").symbol, "sin");
}

#[test]
fn attributes_are_recorded() {
    let text = "extern \"C\" pure a : Float -> Float\nextern \"C\" blocking b : Float -> <IO> Float\nextern \"C\" c : Float -> <IO> Float";
    let lowered = eml_test_support::lower(text);
    // `blocking` は、型の検査が診断を出す語の位置を持つ
    let flags = |name| {
        let decl = c_decl(&lowered.program, name);
        (decl.pure, decl.blocking.map(|range| &text[range]))
    };
    assert_eq!(flags("a"), (true, None));
    assert_eq!(flags("b"), (false, Some("blocking")));
    assert_eq!(flags("c"), (false, None));
}

#[test]
fn widths_are_recorded_with_their_types() {
    let lowered = eml_test_support::lower(
        "extern \"C\" f : Int as int -> Int as size_t -> Int -> <IO> Int as int64_t",
    );
    let program = &lowered.program;
    let decl = c_decl(program, "f");
    let ints: Vec<CInt> = decl.widths.iter().map(|width| width.int).collect();
    assert_eq!(ints, [CInt::I32, CInt::SizeT, CInt::I64]);
    let (_, function) = program
        .functions()
        .find(|(_, function)| function.name == "f")
        .expect("f");
    let signature = function.signature.as_ref().expect("a signature");
    let int = program.extern_type(ExternType::Int);
    for width in &decl.widths {
        // 幅は型の横に持ち、型の注釈は普通の `Int` のままである
        assert!(matches!(
            &signature.types[width.ty].kind,
            TypeRefKind::Con(id, args, _) if *id == int && args.is_empty()
        ));
    }
    // 3つ目の引数の `Int` には幅を書いていない
    let mut spine = signature.ty;
    let mut positions = Vec::new();
    while let TypeRefKind::Fn { param, ret, .. } = &signature.types[spine].kind {
        positions.push(*param);
        spine = *ret;
    }
    positions.push(spine);
    let widened: Vec<bool> = positions
        .iter()
        .map(|&ty| decl.widths.iter().any(|width| width.ty == ty))
        .collect();
    assert_eq!(widened, [true, true, false, true]);
}

#[test]
fn an_extern_c_data_is_a_handle_with_its_drop() {
    let text = "extern \"C\" data File drop \"fclose\"\nextern \"C\" data Plain";
    assert_eq!(diagnostics(text), Vec::<String>::new());
    let lowered = eml_test_support::lower(text);
    assert!(matches!(
        type_kind(&lowered.program, "File"),
        TypeDefKind::CHandle { dtor: Some(dtor) } if dtor == "fclose"
    ));
    assert!(matches!(
        type_kind(&lowered.program, "Plain"),
        TypeDefKind::CHandle { dtor: None }
    ));
}

#[test]
fn link_items_are_kept_in_source_order() {
    let text = "link on linux \"libm.so.6\"\n\nextern \"C\" pure cos : Float -> Float\n\nlink on macos framework \"Accelerate\"\nlink on windows \"msvcrt\"\nlink on linux \"./lib/libfoo.so\"";
    assert_eq!(diagnostics(text), Vec::<String>::new());
    let lowered = eml_test_support::lower(text);
    let program = &lowered.program;
    let named = |os, name: &str| CLink {
        os,
        library: CLibrary::Named(name.to_string()),
    };
    assert_eq!(
        program.links(program.entry.unwrap()),
        [
            named(Os::Linux, "libm.so.6"),
            CLink {
                os: Os::Macos,
                library: CLibrary::Framework("Accelerate".to_string()),
            },
            named(Os::Windows, "msvcrt"),
            named(Os::Linux, "./lib/libfoo.so"),
        ]
    );
}

#[test]
fn an_unknown_abi_is_e1059_and_still_a_c_function() {
    // C の関数として読むので、後ろの等式は本体にならず、E1059 になる
    let text = "extern \"Rust\" f : Int -> <IO> Int\nf x = x\nextern \"C++\" data T";
    assert_eq!(
        diagnostics(text),
        [
            "E1059 1:8 the ABI `Rust` is not supported",
            "E1059 2:1 `f` is an `extern \"C\"` function and cannot have equations",
            "E1059 3:8 the ABI `C++` is not supported",
        ]
    );
    let lowered = eml_test_support::lower(text);
    assert_eq!(c_decl(&lowered.program, "f").symbol, "f");
    assert!(matches!(
        type_kind(&lowered.program, "T"),
        TypeDefKind::CHandle { dtor: None }
    ));
}

#[test]
fn an_empty_c_name_is_e1059() {
    let text = "extern \"C\" symbol \"\" f : Int -> <IO> Int\nextern \"C\" data T drop \"\"";
    assert_eq!(
        diagnostics(text),
        [
            "E1059 1:19 a C name cannot be empty",
            "E1059 2:24 a C name cannot be empty",
        ]
    );
    // 空の名前は書かなかったものとして読む
    let lowered = eml_test_support::lower(text);
    assert_eq!(c_decl(&lowered.program, "f").symbol, "f");
    assert!(matches!(
        type_kind(&lowered.program, "T"),
        TypeDefKind::CHandle { dtor: None }
    ));
}

#[test]
fn a_reserved_or_malformed_c_name_is_e1061() {
    // 書いた名前が規則に反すれば、書かなかったものとして読み、宣言した名前を記号にする。書かなかった記号は宣言した
    // 名前で、それも同じ規則で確かめる
    let text = "\
extern \"C\" symbol \"main\" f : Int -> <IO> Int
extern \"C\" data T drop \"eml_x_free\"
extern \"C\" symbol \"foo@VER\" g : Int -> <IO> Int
extern \"C\" main : Int -> <IO> Int
extern \"C\" symbol \"fixture_add\" h : Int -> <IO> Int";
    assert_eq!(
        diagnostics(text),
        [
            "E1061 1:19 the C name `main` is reserved for the eml runtime",
            "E1061 2:24 the C name `eml_x_free` is reserved for the eml runtime",
            "E1061 3:19 `foo@VER` is not a C symbol name",
            "E1061 4:12 the C name `main` is reserved for the eml runtime",
        ]
    );
    let lowered = eml_test_support::lower(text);
    assert_eq!(c_decl(&lowered.program, "f").symbol, "f");
    assert_eq!(c_decl(&lowered.program, "g").symbol, "g");
    assert_eq!(c_decl(&lowered.program, "h").symbol, "fixture_add");
    assert!(matches!(
        type_kind(&lowered.program, "T"),
        TypeDefKind::CHandle { dtor: None }
    ));
}

#[test]
fn an_internal_name_of_the_runtime_library_is_e1061() {
    // 実行系のライブラリが定義する内部の名前は、組んだアプリでその定義に結び付くので、`eml run`でも断る
    let text = "\
extern \"C\" symbol \"aws_lc_0_47_0_EVP_sha256\" f : Int -> <IO> Int
extern \"C\" data T drop \"anon.1.llvm.2\"
extern \"C\" rust_link_cplusplus : Int -> <IO> Int";
    assert_eq!(
        diagnostics(text),
        [
            "E1061 1:19 the C name `aws_lc_0_47_0_EVP_sha256` is reserved for the eml runtime",
            "E1061 2:24 the C name `anon.1.llvm.2` is reserved for the eml runtime",
            "E1061 3:12 the C name `rust_link_cplusplus` is reserved for the eml runtime",
        ]
    );
    let lowered = eml_test_support::lower(text);
    for diagnostic in &lowered.diagnostics {
        assert_eq!(
            diagnostic.help,
            [
                "the internal names of the toolchain and of the code the runtime library bundles are reserved"
            ]
        );
    }
    assert_eq!(c_decl(&lowered.program, "f").symbol, "f");
}

#[test]
fn an_unknown_c_type_name_is_e1059() {
    let text = "extern \"C\" f : Int as long -> <IO> Int as int";
    assert_eq!(
        diagnostics(text),
        ["E1059 1:23 `long` is not a C integer type"]
    );
    let lowered = eml_test_support::lower(text);
    let ints: Vec<CInt> = c_decl(&lowered.program, "f")
        .widths
        .iter()
        .map(|width| width.int)
        .collect();
    assert_eq!(ints, [CInt::I32]);
}

#[test]
fn an_unknown_os_is_e1060() {
    let text = "link on plan9 \"libx\"\nlink on linux \"liby.so\"\nlink on linux \"\"";
    assert_eq!(
        diagnostics(text),
        [
            "E1060 1:9 `plan9` is not an operating system",
            "E1060 3:15 a library name cannot be empty",
        ]
    );
    let lowered = eml_test_support::lower(text);
    let program = &lowered.program;
    assert_eq!(
        program.links(program.entry.unwrap()),
        [CLink {
            os: Os::Linux,
            library: CLibrary::Named("liby.so".to_string()),
        }]
    );
}

#[test]
fn a_framework_outside_macos_is_e1060() {
    let text = "link on linux framework \"Accelerate\"\nlink on windows framework \"Accelerate\"";
    assert_eq!(
        diagnostics(text),
        [
            "E1060 1:15 `framework` is only for `macos`",
            "E1060 2:17 `framework` is only for `macos`",
        ]
    );
    let lowered = eml_test_support::lower(text);
    let program = &lowered.program;
    assert!(program.links(program.entry.unwrap()).is_empty());
}

#[test]
fn the_hir_dump_shows_extern_c_declarations() {
    let text = "link on linux \"libm.so.6\"\nlink on macos framework \"Accelerate\"\n\nextern \"C\" data File drop \"fclose\"\nextern \"C\" data Plain\nextern \"C\" pure symbol \"cos\" cosine : Float -> Float\nextern \"C\" blocking wait : Int as int -> <IO> Int as size_t\nextern \"C\" close : File -> <IO> (Unit, File)";
    insta::assert_snapshot!(lower_text(text), @r#"
    link on linux "libm.so.6"
    link on macos framework "Accelerate"
    extern "C" data File drop "fclose"
    extern "C" data Plain
    extern "C" pure symbol "cos" cosine : Float -> Float
    extern "C" blocking symbol "wait" wait : Int as int32_t -> <IO> Int as size_t
    extern "C" symbol "close" close : File -> <IO> (Unit, File)
    "#);
}
