//! モジュールごとのスコープ表 (docs/implementation/architecture.md の「`eml_hir` の内部」)。

use eml_extern::ExternType;
use eml_hir::NameRef::{self, Plain};
use eml_hir::{Assoc, DefMap, Fixity, Resolved, Silence, TypeItem, ValueItem};
use eml_test_support::{def_map, with_modules};

use crate::common::module_report;

fn qualified<'a>(qualifier: &'a str, name: &'a str) -> NameRef<'a> {
    NameRef::Qualified { qualifier, name }
}

/// 値が見つかれば、それを定義したモジュールの名前。
fn found_in(map: &DefMap, resolved: Resolved<ValueItem>) -> Option<&str> {
    let Resolved::Found(item) = resolved else {
        return None;
    };
    Some(map.module_name(item.module()))
}

#[test]
fn the_first_definition_of_a_name_wins_and_later_ones_are_duplicates() {
    // 不具合2: 操作の後の同じ名前の関数が、操作を上書きしていた
    let (map, diagnostics) = def_map("effect E where\n  get : Unit -> Int\n\nget : Int\nget = 1");
    assert_eq!(diagnostics, ["E1003 4:1 `get` is defined more than once"]);
    let resolver = map.resolver(map.entry().unwrap());
    assert!(matches!(
        resolver.value(Plain("get")),
        Resolved::Found(ValueItem::Operation(_))
    ));
    assert!(matches!(
        resolver.operation(Plain("get")),
        Resolved::Found(_)
    ));
}

#[test]
fn a_clause_finds_an_operation_defined_after_a_function_of_the_same_name() {
    let (map, diagnostics) = def_map("get : Int\nget = 1\n\neffect E where\n  get : Unit -> Int");
    assert_eq!(diagnostics, ["E1003 5:3 `get` is defined more than once"]);
    let resolver = map.resolver(map.entry().unwrap());
    assert!(matches!(
        resolver.value(Plain("get")),
        Resolved::Found(ValueItem::Function(_))
    ));
    assert!(matches!(
        resolver.operation(Plain("get")),
        Resolved::Found(_)
    ));
}

#[test]
fn parts_of_a_duplicate_declaration_are_unusable() {
    let (map, diagnostics) = def_map(
        "data T = | A\ndata T = | B\neffect E where\n  x : Unit -> Int\neffect E where\n  y : Unit -> Int",
    );
    assert_eq!(
        diagnostics,
        [
            "E1003 2:6 `T` is defined more than once",
            "E1003 5:8 `E` is defined more than once",
        ]
    );
    let resolver = map.resolver(map.entry().unwrap());
    assert_eq!(
        resolver.value(Plain("B")),
        Resolved::Silent(Silence::Unusable)
    );
    assert_eq!(
        resolver.constructor(Plain("B")),
        Resolved::Silent(Silence::Unusable)
    );
    assert_eq!(
        resolver.operation(Plain("y")),
        Resolved::Silent(Silence::Unusable)
    );
    assert!(matches!(
        resolver.value(Plain("x")),
        Resolved::Found(ValueItem::Operation(_))
    ));
}

#[test]
fn the_entry_sees_only_public_prelude_names() {
    let (map, _) = def_map("f : Int\nf = 1");
    let resolver = map.resolver(map.entry().unwrap());
    assert!(matches!(
        resolver.value(Plain("println")),
        Resolved::Found(_)
    ));
    // `negate` は `Num` の `pub` のメソッドなので、前置の `-` の脱糖と同じものを名前でも引ける
    assert_eq!(
        resolver.value(Plain("negate")),
        Resolved::Found(ValueItem::Method(map.lang().negate))
    );
    assert_eq!(resolver.value(Plain("io_failed")), Resolved::NotFound);
    assert_eq!(resolver.operation(Plain("io_failed")), Resolved::NotFound);
    assert_eq!(
        resolver.value(qualified("Prelude", "io_failed")),
        Resolved::NotFound
    );
}

#[test]
fn fixities_belong_to_the_definition_a_name_resolves_to() {
    let (map, diagnostics) = def_map(
        "(+) : Int -> Int -> Int\na + b = a\ninfixr 2 <+>\n(<+>) : Int -> Int -> Int\na <+> b = a\ninfixl 1 ++",
    );
    assert_eq!(
        diagnostics,
        ["E1022 6:10 `++` is not defined in this module"]
    );
    let resolver = map.resolver(map.entry().unwrap());
    let fixity = |precedence, assoc| Some(Fixity { precedence, assoc });
    // ユーザーの `+` は Prelude の `+` を隠すので、Prelude の `infixl 6` は効かない
    assert_eq!(resolver.fixity(Plain("+")), fixity(9, Assoc::Left));
    assert_eq!(resolver.fixity(Plain("<+>")), fixity(2, Assoc::Right));
    assert_eq!(resolver.fixity(Plain("*")), fixity(7, Assoc::Left));
}

#[test]
fn prelude_fixities_follow_the_standard_table() {
    // docs/spec/declarations.md の標準の演算子の表。エントリのモジュールから、Prelude の `pub` の fixity として引く
    let table: &[(&[&str], u8, Assoc)] = &[
        (&["<|"], 0, Assoc::Right),
        (&["|>"], 1, Assoc::Left),
        (&["||"], 2, Assoc::Right),
        (&["&&"], 3, Assoc::Right),
        (&["==", "!=", "<", "<=", ">", ">="], 4, Assoc::None),
        (&["++"], 5, Assoc::Right),
        (&["+", "-"], 6, Assoc::Left),
        (&["*", "/", "%"], 7, Assoc::Left),
        (&[">>", "<<"], 9, Assoc::Right),
    ];
    let (map, diagnostics) = def_map("");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let resolver = map.resolver(map.entry().unwrap());
    for (ops, precedence, assoc) in table {
        for op in *ops {
            assert_eq!(
                resolver.fixity(Plain(op)),
                Some(Fixity {
                    precedence: *precedence,
                    assoc: *assoc
                }),
                "{op}"
            );
        }
    }
    // `::` は Prelude のリストのコンストラクタで、`infixr 5` である
    assert_eq!(
        resolver.fixity(Plain("::")),
        Some(Fixity {
            precedence: 5,
            assoc: Assoc::Right
        })
    );
}

#[test]
fn entry_definitions_shadow_prelude_names() {
    let (map, diagnostics) = def_map("not : Bool -> Bool\nnot b = b");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let resolver = map.resolver(map.entry().unwrap());
    let Resolved::Found(ValueItem::Function(user)) = resolver.value(Plain("not")) else {
        panic!("`not` is a function");
    };
    assert_eq!(user.module, map.entry().unwrap());
    assert_eq!(resolver.value(Plain("nope")), Resolved::NotFound);
}

#[test]
fn types_and_effects_share_the_type_namespace() {
    let (map, _) = def_map("");
    let resolver = map.resolver(map.entry().unwrap());
    assert_eq!(
        resolver.type_item(Plain("Int")),
        Resolved::Found(TypeItem::Type(map.externs().ty(ExternType::Int).unwrap()))
    );
    assert_eq!(
        resolver.type_item(Plain("IO")),
        Resolved::Found(TypeItem::Effect(map.externs().io))
    );
    assert_eq!(resolver.type_item(Plain("Console")), Resolved::NotFound);
}

#[test]
fn plain_names_resolve_own_then_imported_then_prelude() {
    let modules = [(
        "A.em",
        "pub x : Int\nx = 1\n\npub show : Int -> String\nshow n = \"a\"\n\npub y : Int\ny = 2",
    )];
    let (map, diagnostics) = def_map(with_modules(
        "import A (x, show, y)\n\ny : Int\ny = 3",
        &modules,
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let resolver = map.resolver(map.entry().unwrap());
    assert_eq!(found_in(&map, resolver.value(Plain("x"))), Some("A"));
    // 並びの名前は Prelude の名前を、自分の定義は並びの名前を、どちらも診断なしで隠す
    assert_eq!(found_in(&map, resolver.value(Plain("show"))), Some("A"));
    assert_eq!(found_in(&map, resolver.value(Plain("y"))), Some("Main"));
    assert_eq!(
        found_in(&map, resolver.value(Plain("not"))),
        Some("core.Prelude")
    );
}

#[test]
fn qualified_names_look_only_in_the_qualifier_modules() {
    let modules = [("A.em", "pub x : Int\nx = 1")];
    let (map, _) = def_map(with_modules(
        "import A\nimport A as B\n\nnot : Bool -> Bool\nnot b = b",
        &modules,
    ));
    let resolver = map.resolver(map.entry().unwrap());
    assert_eq!(
        found_in(&map, resolver.value(qualified("A", "x"))),
        Some("A")
    );
    assert_eq!(
        found_in(&map, resolver.value(qualified("B", "x"))),
        Some("A")
    );
    // 並びのない import は修飾子だけを作る
    assert_eq!(resolver.value(Plain("x")), Resolved::NotFound);
    assert_eq!(resolver.value(qualified("A", "nope")), Resolved::NotFound);
    // 修飾した名前は修飾子のモジュールだけを引き、Prelude の名前に落ちない
    assert_eq!(resolver.value(qualified("A", "not")), Resolved::NotFound);
    // `Prelude` は暗黙の修飾子で、自分の定義で隠した名前も引ける。`pub` でない名前は定義がないものとして扱う
    assert_eq!(
        found_in(&map, resolver.value(qualified("Prelude", "not"))),
        Some("core.Prelude")
    );
    assert_eq!(found_in(&map, resolver.value(Plain("not"))), Some("Main"));
    assert_eq!(
        resolver.value(qualified("Prelude", "show_rest")),
        Resolved::NotFound
    );
    assert_eq!(
        resolver.value(qualified("C", "x")),
        Resolved::UnknownQualifier
    );
    assert_eq!(
        resolver.value(qualified("Report.A", "x")),
        Resolved::UnknownQualifier
    );
    assert_eq!(resolver.qualifier_modules("B"), ["A"]);
    assert_eq!(
        resolver.qualifier_modules("Prelude"),
        ["core.Prelude", "std.Prelude"]
    );
    assert!(resolver.qualifier_modules("C").is_empty());
}

#[test]
fn merged_qualifiers_and_imported_names_count_distinct_definitions() {
    let modules = [
        ("A.em", "pub x : Int\nx = 1\n\npub z : Int\nz = 1"),
        ("B.em", "pub y : Int\ny = 2\n\npub z : Int\nz = 2"),
    ];
    let entry = "import A as Q\nimport B as Q\nimport A (x, z)\nimport B (z)\nimport A as R (x)\n\nf : Int\nf = 1";
    let (map, diagnostics) = def_map(with_modules(entry, &modules));
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let resolver = map.resolver(map.entry().unwrap());
    assert_eq!(
        found_in(&map, resolver.value(qualified("Q", "x"))),
        Some("A")
    );
    assert_eq!(
        found_in(&map, resolver.value(qualified("Q", "y"))),
        Some("B")
    );
    // 同じ定義を2つの import が出しても曖昧にしない
    assert_eq!(found_in(&map, resolver.value(Plain("x"))), Some("A"));
    let Resolved::Ambiguous(imports) = resolver.value(qualified("Q", "z")) else {
        panic!("`Q.z` is ambiguous");
    };
    assert_eq!(imports.len(), 2);
    let Resolved::Ambiguous(imports) = resolver.value(Plain("z")) else {
        panic!("`z` is ambiguous");
    };
    assert_eq!(imports.len(), 2);
    assert!(imports[0].1.start() < imports[1].1.start());
    assert_eq!(resolver.qualifier_modules("Q"), ["A", "B"]);
}

#[test]
fn kind_filtered_positions_count_only_their_kind() {
    let modules = [
        ("A.em", "pub get : Unit -> Int\nget () = 1"),
        (
            "B.em",
            "pub effect E where\n  get : Unit -> Int\n\npub data T = | Mk Int",
        ),
    ];
    let (map, diagnostics) = def_map(with_modules(
        "import A (get)\nimport B (E(..), T(..))\n\nf : Int\nf = 1",
        &modules,
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let resolver = map.resolver(map.entry().unwrap());
    assert!(matches!(
        resolver.value(Plain("get")),
        Resolved::Ambiguous(_)
    ));
    // handler の節の先頭は操作だけを見るので、関数の `get` と競合しない
    assert!(matches!(
        resolver.operation(Plain("get")),
        Resolved::Found(_)
    ));
    assert!(matches!(
        resolver.constructor(Plain("Mk")),
        Resolved::Found(_)
    ));
    assert!(matches!(
        resolver.type_item(Plain("E")),
        Resolved::Found(TypeItem::Effect(_))
    ));
    assert!(matches!(
        resolver.type_item(Plain("T")),
        Resolved::Found(TypeItem::Type(_))
    ));
}

#[test]
fn an_uppercase_name_without_dots_imports_only_the_type() {
    let modules = [(
        "B.em",
        "pub data T = | Mk Int\n\npub effect E where\n  get : Unit -> Int",
    )];
    let (map, _) = def_map(with_modules("import B (T, E)\n\nf : Int\nf = 1", &modules));
    let resolver = map.resolver(map.entry().unwrap());
    assert!(matches!(resolver.type_item(Plain("T")), Resolved::Found(_)));
    assert_eq!(resolver.constructor(Plain("Mk")), Resolved::NotFound);
    assert_eq!(resolver.operation(Plain("get")), Resolved::NotFound);
}

#[test]
fn import_lists_report_missing_and_private_names_once() {
    let modules = [(
        "A.em",
        "pub x : Int\nx = 1\n\nsecret : Int\nsecret = 2\n\ndata Hidden = | H\n\npub data Shown = | S",
    )];
    let (map, diagnostics) = def_map(with_modules(
        "import A (x, nope, secret, Nope, Hidden(..), Shown, S)\n\nf : Int\nf = 1",
        &modules,
    ));
    assert_eq!(
        diagnostics,
        [
            "E1001 1:14 cannot find value `nope` in module `A`",
            "E1029 1:20 `secret` is not public",
            "E1002 1:28 cannot find type or effect `Nope` in module `A`",
            "E1029 1:34 `Hidden` is not public",
            "E1002 1:53 cannot find type or effect `S` in module `A`",
        ]
    );
    let resolver = map.resolver(map.entry().unwrap());
    assert_eq!(found_in(&map, resolver.value(Plain("x"))), Some("A"));
    // 並びで報告した名前は、本体で使っても診断を重ねない
    assert_eq!(
        resolver.value(Plain("nope")),
        Resolved::Silent(Silence::Broken)
    );
    assert_eq!(
        resolver.value(Plain("secret")),
        Resolved::Silent(Silence::Broken)
    );
    assert_eq!(
        resolver.type_item(Plain("Nope")),
        Resolved::Silent(Silence::Broken)
    );
    assert_eq!(
        resolver.type_item(Plain("Hidden")),
        Resolved::Silent(Silence::Broken)
    );
    assert_eq!(
        resolver.constructor(Plain("H")),
        Resolved::Silent(Silence::Broken)
    );
    assert!(matches!(
        resolver.type_item(Plain("Shown")),
        Resolved::Found(TypeItem::Type(_))
    ));
    // `Shown` だけでは、コンストラクタを取り込まない
    assert_eq!(resolver.constructor(Plain("S")), Resolved::NotFound);
}

#[test]
fn broken_imports_answer_unknown_without_diagnostics() {
    let modules = [("A.em", "pub x : Int\nx = 1")];
    let (map, _) = def_map(with_modules(
        "import Missing (show)\nimport Missing as M\nimport A as M\n\nf : Int\nf = 1",
        &modules,
    ));
    let resolver = map.resolver(map.entry().unwrap());
    // 壊れた import の並びの名前も、Prelude の名前を隠す
    assert_eq!(
        resolver.value(Plain("show")),
        Resolved::Silent(Silence::Broken)
    );
    // 合流した修飾子は、壊れていないモジュールの定義がちょうど1つ見つかれば、それを使う
    assert_eq!(
        found_in(&map, resolver.value(qualified("M", "x"))),
        Some("A")
    );
    assert_eq!(
        resolver.value(qualified("M", "y")),
        Resolved::Silent(Silence::Broken)
    );
    assert_eq!(resolver.qualifier_modules("M"), ["A"]);
}

#[test]
fn unusable_operators_take_the_default_fixity() {
    // 重複した宣言の部品は E1003 で報告済みなので、組み直しは既定の fixity で続ける。壊れた import の演算子とは違い、
    // 列を誤りにしない
    let (map, _) = def_map("data T = | A\ndata T = | Int :+ Int");
    let resolver = map.resolver(map.entry().unwrap());
    let resolved = resolver.value(Plain(":+"));
    assert_eq!(resolved, Resolved::Silent(Silence::Unusable));
    assert_eq!(resolver.fixity_of(&resolved), Some(Fixity::DEFAULT));
}

#[test]
fn imported_operators_carry_public_fixities() {
    let modules = [
        (
            "A.em",
            "pub infixr 2 <+>\npub (<+>) : Int -> Int -> Int\na <+> b = a\n\ninfixr 3 <^>\npub (<^>) : Int -> Int -> Int\na <^> b = a\n\npub (<%>) : Int -> Int -> Int\na <%> b = a",
        ),
        ("B.em", "pub (<%>) : Int -> Int -> Int\na <%> b = a"),
    ];
    let entry = "import A ((<+>), (<^>), (<%>))\nimport B ((<%>))\nimport Missing ((<*>))\n\nf : Int\nf = 1";
    let (map, _) = def_map(with_modules(entry, &modules));
    let resolver = map.resolver(map.entry().unwrap());
    assert_eq!(
        resolver.fixity(Plain("<+>")),
        Some(Fixity {
            precedence: 2,
            assoc: Assoc::Right
        })
    );
    // `pub` でない fixity の宣言は、別のモジュールでは効かない
    assert_eq!(resolver.fixity(Plain("<^>")), Some(Fixity::DEFAULT));
    // 曖昧な演算子と壊れた import から来た演算子は、fixity が決まらない
    assert_eq!(resolver.fixity(Plain("<%>")), None);
    assert_eq!(resolver.fixity(Plain("<*>")), None);
}

#[test]
fn an_import_qualified_as_prelude_does_not_merge_with_the_implicit_qualifier() {
    // 修飾子が `Prelude` になる import は E1030 で、暗黙の修飾子 `Prelude` と合流させない (docs/spec/modules.md の「Prelude」)
    let modules = [("A.em", "pub x : Int\nx = 1")];
    let (map, _) = def_map(with_modules(
        "import Prelude\nimport Util.Prelude\nimport A as Prelude\n\nnot : Bool -> Bool\nnot b = b",
        &modules,
    ));
    let resolver = map.resolver(map.entry().unwrap());
    assert_eq!(
        found_in(&map, resolver.value(qualified("Prelude", "not"))),
        Some("core.Prelude")
    );
    assert_eq!(
        resolver.value(qualified("Prelude", "nope")),
        Resolved::NotFound
    );
    assert_eq!(
        resolver.value(qualified("Prelude", "x")),
        Resolved::NotFound
    );
    assert_eq!(
        resolver.qualifier_modules("Prelude"),
        ["core.Prelude", "std.Prelude"]
    );
}

/// 2つのPrelude以外の型、エフェクト、コンストラクタを `種類 モジュール.名前 -> 表示名` の行にする。
fn shown_names(lowered: &eml_test_support::Lowered) -> Vec<String> {
    let program = &lowered.program;
    let outside = |module| module != program.prelude && module != program.std_prelude;
    let names = &program.names.view(None);
    let module = |id: eml_hir::ModuleId| program.modules[id].name.clone();
    let mut out = Vec::new();
    for (id, def) in program.types().filter(|(id, _)| outside(id.module)) {
        out.push(format!(
            "type {}.{} -> {}",
            module(id.module),
            def.name,
            names.ty(id)
        ));
    }
    for (id, def) in program.effects().filter(|(id, _)| outside(id.module)) {
        out.push(format!(
            "effect {}.{} -> {}",
            module(id.module),
            def.name,
            names.effect(id)
        ));
    }
    for (id, def) in program.constructors().filter(|(id, _)| outside(id.module)) {
        out.push(format!(
            "constructor {}.{} -> {}",
            module(id.module),
            def.name,
            names.constructor(id)
        ));
    }
    out
}

#[test]
fn names_defined_by_two_modules_are_qualified() {
    let entry = "import Report\n\ndata Bool = | Yes\n\ndata Cont = | C\n\neffect Log where\n  log : String -> Unit\n\neffect Row where\n  row : Unit -> Unit";
    let report = "pub data Row = | Row Int\n\npub effect Log where\n  note : String -> Unit\n\npub data Answer = | Yes | No";
    let lowered = eml_test_support::lower(eml_test_support::with_modules(
        entry,
        &[("Report.em", report)],
    ));
    assert_eq!(
        eml_test_support::short(lowered.files(), &lowered.diagnostics),
        Vec::<String>::new()
    );
    // 型とエフェクトは合わせて数え、コンストラクタは別に数える。継続は普通の関数型なので、`Cont` はユーザーの定義だけである
    assert_eq!(
        shown_names(&lowered),
        [
            "type Main.Bool -> Main.Bool",
            "type Main.Cont -> Cont",
            "type Report.Row -> Report.Row",
            "type Report.Answer -> Answer",
            "effect Main.Log -> Main.Log",
            "effect Main.Row -> Main.Row",
            "effect Report.Log -> Report.Log",
            "constructor Main.Yes -> Main.Yes",
            "constructor Main.C -> C",
            "constructor Report.Row -> Row",
            "constructor Report.Yes -> Report.Yes",
            "constructor Report.No -> No",
        ]
    );
    let program = &lowered.program;
    let names = &program.names.view(None);
    assert_eq!(names.ty(program.lang.bool), "core.Prelude.Bool");
    assert_eq!(names.ty(program.extern_type(ExternType::Int)), "Int");
    assert_eq!(names.effect(program.io()), "IO");
    assert_eq!(names.constructor(program.lang.true_ctor), "True");
    assert_eq!(names.unit(), "Unit");
}

#[test]
fn a_duplicate_in_one_module_counts_once() {
    let lowered = eml_test_support::lower("data T = | A\n\ndata T = | B");
    assert_eq!(
        shown_names(&lowered),
        [
            "type Main.T -> T",
            "type Main.T -> T",
            "constructor Main.A -> A",
            "constructor Main.B -> B",
        ]
    );
}

#[test]
fn a_user_unit_qualifies_the_empty_tuple() {
    let lowered = eml_test_support::lower("data Unit = | U");
    assert_eq!(
        shown_names(&lowered),
        ["type Main.Unit -> Main.Unit", "constructor Main.U -> U"]
    );
    assert_eq!(lowered.program.names.view(None).unit(), "core.Prelude.Unit");
}

#[test]
fn a_std_name_defined_by_a_user_module_is_qualified_by_the_canonical_name() {
    // 標準ライブラリの `pub` でない `Secret` は、利用者が書けないので衝突に数えず、自分だけを修飾する
    let fs = format!(
        "{}\npub data Tag = | A\n\npub data Only = | O\n\ndata Secret = | Z",
        eml_hir::STD[1].1
    );
    // 本物の `Fs` は `FileIn` と `FileOut` を import し、どちらも `String` と `Bytes` を、`String` は `List` を import する
    let std = [
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        ("Fs.em", &fs),
        eml_test_support::std_module("FileIn.em"),
        eml_test_support::std_module("FileOut.em"),
        eml_test_support::std_module("String.em"),
        eml_test_support::std_module("Bytes.em"),
        eml_test_support::std_module("List.em"),
        eml_test_support::std_module("Char.em"),
        eml_test_support::std_module("Byte.em"),
        eml_test_support::std_module("Iter.em"),
        eml_test_support::std_module("Yield.em"),
    ];
    // 標準ライブラリの `Fs` は、使うときだけ読み込む
    let lowered = eml_test_support::lower(eml_test_support::with_std(
        eml_hir::CORE,
        &std,
        "import std.Fs\n\ndata Tag = | B\n\ndata Secret = | S",
    ));
    assert_eq!(
        eml_test_support::short(lowered.files(), &lowered.diagnostics),
        Vec::<String>::new()
    );
    assert_eq!(
        shown_names(&lowered),
        [
            "type Main.Tag -> Main.Tag",
            "type Main.Secret -> Secret",
            "type std.Fs.Tag -> std.Fs.Tag",
            "type std.Fs.Only -> Only",
            "type std.Fs.Secret -> std.Fs.Secret",
            "type std.FileIn.FileIn -> FileIn",
            "type std.FileOut.FileOut -> FileOut",
            "type std.Iter.Iter -> Iter",
            "effect std.Yield.Yield -> Yield",
            "constructor Main.B -> B",
            "constructor Main.S -> S",
            "constructor std.Fs.A -> A",
            "constructor std.Fs.O -> O",
            "constructor std.Fs.Z -> Z",
            "constructor std.Iter.Iter -> Iter",
        ]
    );
}

/// `M0`が`M1`を、`M1`が`M2`をimportする、`length`個のモジュールの鎖。`back`なら最後のモジュールが`X.Back`
/// をimportし、`X.Back`が`M0`をimportして、鎖がトップレベルとディレクトリ`X`にまたがる1つの循環になる。
struct Chain {
    length: usize,
    back: bool,
}

impl eml_hir::ModuleSource for Chain {
    fn read(
        &self,
        _: eml_hir::PackageId,
        path: &eml_hir::ModulePath,
    ) -> Result<String, eml_hir::ReadError> {
        if path.dotted() == "X.Back" {
            return Ok("import M0\n".to_string());
        }
        let index: usize = path.dotted()[1..].parse().expect("a module of the chain");
        Ok(if index + 1 < self.length {
            format!("import M{}\n", index + 1)
        } else if self.back {
            "import X.Back\n".to_string()
        } else {
            String::new()
        })
    }
}

#[test]
fn a_long_import_chain_does_not_overflow_the_stack() {
    // 循環の検査を再帰で深さ優先にたどると、鎖の長さだけスタックを使う
    let chain = Chain {
        length: 100_000,
        back: false,
    };
    let (loaded, diagnostics) =
        eml_hir::load(&eml_hir::Request::file("test.em", "import M0\n"), &chain);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let (_, diagnostics) = eml_hir::def_map(&loaded);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

#[test]
fn a_long_import_cycle_across_directories_is_reported_in_linear_time() {
    // 成分を求めること、循環の道を探すこと、報告を組むことは、どれも1回たどるだけである。どれかがモジュールの数の
    // 2乗になると、この鎖で1秒を超える
    let chain = Chain {
        length: 30_000,
        back: true,
    };
    let (loaded, diagnostics) =
        eml_hir::load(&eml_hir::Request::file("test.em", "import M0\n"), &chain);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let (_, diagnostics) = eml_hir::def_map(&loaded);
    let codes: Vec<String> = diagnostics.iter().map(|d| d.code.to_string()).collect();
    assert_eq!(codes, ["E1027"]);
}

#[test]
fn row_arguments_of_an_imported_type_are_checked() {
    let modules = [("M.em", "pub data Iter <e> a =\n  | Done")];
    let qualified =
        "import M\n\nf : M.Iter <IO> Int -> Int\nf x = 0\n\ng : M.Iter e Int -> Int\ng x = 0";
    insta::assert_snapshot!(module_report(qualified, &modules), @"
    E1048 test.em 6:12 `M.Iter` takes a row here
      test.em 6:12 this is a type
      M.em 1:16 declared as a row parameter here
      help: write it as a row: `<e>`
    ");
    let imported =
        "import M (Iter)\n\nf : Iter <IO> Int -> Int\nf x = 0\n\ng : Iter e Int -> Int\ng x = 0";
    insta::assert_snapshot!(module_report(imported, &modules), @"
    E1048 test.em 6:10 `Iter` takes a row here
      test.em 6:10 this is a type
      M.em 1:16 declared as a row parameter here
      help: write it as a row: `<e>`
    ");
}
