//! モジュールをまたぐ型検査 (docs/implementation/architecture.md の「`eml_types` の内部」)。Prelude の末尾に本体のある
//! 関数を足したプログラムで、診断が位置のあるファイルを指すことを確かめる。

use std::fmt::Write;

use eml_diagnostics::{Label, SourceFiles};

/// 線形性のテストで使うエフェクト。Prelude に足す。
const CHOICE: &str = "pub effect Choice where\n  multi choose : Unit -> Bool\n";

/// Prelude の末尾に `extra` を足したプログラムを検査し、診断を「番号 文言」と、ラベルごとの「ファイル "指す文字列" 文言」
/// の行にする。標準ライブラリの行番号は本物のファイルを変えるたびに動くので、位置は指す文字列で示す。
fn check_with_prelude(extra: &str, text: &str) -> String {
    check_with_std_extras(extra, "", text)
}

/// `check_with_prelude` に加えて `FileIn` の末尾にも `file_in_extra` を足す。`FileIn` は `FileIn` の中にあるので、
/// `FileIn` を使う関数は Prelude に足せず、`FileIn` に足す。
fn check_with_std_extras(prelude_extra: &str, file_in_extra: &str, text: &str) -> String {
    let prelude = format!("{}\n{prelude_extra}", eml_hir::PRELUDE_SOURCE);
    let file_in = format!(
        "{}\n{file_in_extra}",
        eml_test_support::std_module("FileIn.em").1
    );
    // 本物の `FileIn` は `String` と `Bytes` を import し、`String` は `List` を import する
    let checked = eml_test_support::check(eml_test_support::with_std(
        &[("Prelude.em", &prelude)],
        &[
            ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
            ("FileIn.em", &file_in),
            eml_test_support::std_module("String.em"),
            eml_test_support::std_module("Bytes.em"),
            eml_test_support::std_module("List.em"),
            eml_test_support::std_module("Char.em"),
            eml_test_support::std_module("Byte.em"),
            eml_test_support::std_module("Iter.em"),
            eml_test_support::std_module("Yield.em"),
        ],
        text,
    ));
    let files = checked.files();
    let mut out = String::new();
    for d in &checked.diagnostics {
        writeln!(out, "{} {}", d.code, d.message).unwrap();
        for label in std::iter::once(&d.primary).chain(&d.secondary) {
            writeln!(out, "  {}", shown(files, label)).unwrap();
        }
    }
    out
}

fn shown(files: &SourceFiles, label: &Label) -> String {
    let text = &files.text(label.file)[label.range];
    format!("{} {text:?} {}", files.path(label.file), label.message)
}

#[test]
fn a_linear_misuse_in_a_std_module_points_into_that_module() {
    let file_in_extra = "pub held : Unit -> <Choice, IO> Unit\nheld () =\n  let f = open \"a.txt\"\n  let b = choose ()\n  close f\n";
    insta::assert_snapshot!(check_with_std_extras(CHOICE, file_in_extra, "import std.FileIn"), @r#"
    E3006 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      <std>/FileIn.em "choose ()" this call may perform `choose`, a `multi` operation
      <std>/FileIn.em "f" `f` is bound here
      <core>/Prelude.em "choose" `choose` is declared `multi` here
    "#);
}

#[test]
fn a_carry_over_through_a_prelude_function_points_into_the_prelude() {
    let extra = format!(
        "{CHOICE}\npub keep : a -> (Unit -> <e> Unit) -> <e> a\nkeep x action =\n  action ()\n  x\n"
    );
    let text = "import std.FileIn\nchooser : Unit -> <Choice> Unit\nchooser () =\n  let b = choose ()\n  ()\n\nkept : Unit -> <Choice, IO> Unit\nkept () =\n  let f = FileIn.open \"a.txt\"\n  let g = keep f chooser\n  FileIn.close g";
    insta::assert_snapshot!(check_with_prelude(&extra, text), @r#"
    E3006 `keep` keeps a linear value alive across a call that may resume more than once
      test.em "keep" `keep` is used here
      <core>/Prelude.em "action ()" `x` is kept alive across this call
    "#);
}

#[test]
fn linear_misuses_in_a_std_module_point_into_that_module() {
    let file_in_extra = "pub twice : FileIn -> <IO> Unit\ntwice f =\n  close f\n  close f\n\npub dropped : FileIn -> <IO> Unit\ndropped f = ()\n\npub discarded : FileIn -> <IO> Unit\ndiscarded _ = ()\n";
    let shown = check_with_std_extras("", file_in_extra, "import std.FileIn");
    // どの診断も、すべてのラベルが FileIn の中を指す
    for line in shown.lines().filter(|line| line.starts_with("  ")) {
        assert!(line.starts_with("  <std>/FileIn.em "), "{shown}");
    }
    for code in ["E3002", "E3003", "E3004"] {
        assert!(shown.contains(code), "{code}\n{shown}");
    }
}

#[test]
fn a_carry_over_through_a_composition_points_into_the_prelude() {
    // `>>` の本体は `g` を持ったまま `f` を呼ぶので、線形な `g` を `multi` の `f` と合成すると E3006 になる
    let text = "import std.FileIn\nchooser : Unit -> <Choice> Unit\nchooser () =\n  let b = choose ()\n  ()\n\ncomposed : Unit -> <Choice, IO> Unit\ncomposed () =\n  let h = FileIn.open \"a.txt\"\n  let k = chooser >> (fn u -> FileIn.close h)\n  k ()";
    let shown = check_with_prelude(CHOICE, text);
    assert!(shown.starts_with("E3006 "), "{shown}");
    assert!(shown.contains("  test.em \">>\" "), "{shown}");
    assert!(shown.contains("  <core>/Prelude.em "), "{shown}");
}

/// エントリと依存先のモジュールを検査し、推論結果と診断を並べる。
fn check_modules(entry: &str, modules: &[(&str, &str)]) -> String {
    let checked = eml_test_support::check(eml_test_support::with_modules(entry, modules));
    eml_test_support::with_diagnostics(
        checked.user_types(),
        &eml_test_support::full(checked.files(), &checked.diagnostics),
    )
}

#[test]
fn the_dump_shows_every_module_but_the_prelude() {
    let entry = "import Report\n\nmain : Unit -> <IO> Unit\nmain () = println (Report.render (Report.parse \"x\"))";
    let report = "pub data Row = | Row Int\n\npub parse : String -> Row\nparse s = Row 1\n\npub render : Row -> String\nrender r = match r with\n  | Row n -> show n";
    insta::assert_snapshot!(check_modules(entry, &[("Report.em", report)]), @"
    -- Main
    main : Unit -> <IO> Unit
    -- Report
    parse : String -> Row
      s@4:7 : String
    render : Row -> String
      r@7:8 : Row
      n@8:9 : Int
    ");
}

#[test]
fn types_of_the_same_name_are_qualified_with_their_module() {
    let entry =
        "import Report\n\ndata Row = | Row Int\n\nconvert : Report.Row -> Row\nconvert r = r";
    insta::assert_snapshot!(check_modules(entry, &[("Report.em", "pub data Row = | Row Int")]), @"
    -- Main
    convert : Report.Row -> Main.Row
      r@6:9 : Report.Row
    -- Report
    ---
    E2001 6:13 mismatched types
      6:13 expected `Main.Row`, found `Report.Row`
      5:11 expected because of the signature of `convert`
    ");
}

#[test]
fn a_user_unit_is_told_apart_from_the_builtin_one() {
    // 要素のないタプルは Prelude の `Unit` の表示名で書く。継続は普通の関数型で表示するので、ユーザーの `Cont` は修飾しない
    let text = "data Unit = | U\n\ndata Cont = | C\n\neffect Ask where\n  ask : Int -> Int\n\nf : Cont -> Unit\nf c = ()\n\ng : Int -> Int\ng n =\n  handle ask n with\n    | ctl ask x k -> k x";
    insta::assert_snapshot!(crate::common::check_text(text), @"
    -- Main
    ask : Int -> <Ask> Int
    f : Cont -> Main.Unit
      c@9:3 : Cont
    g : Int -> Int
      n@12:3 : Int
      $r@13:3 : Int
      x@14:15 : Int
      k@14:17 : once Int -> Int
    ---
    E2001 9:7 mismatched types
      9:7 expected `Main.Unit`, found `core.Prelude.Unit`
      8:5 expected because of the signature of `f`
    ");
}

#[test]
fn notes_name_builtin_types_by_their_display_names() {
    // E2004、E2006 と型の不一致の注記も、Prelude の型を表示名で書く。ユーザーが `Bool` と `Unit` を定義すると、
    // Prelude のほうは `core.Prelude.Bool` と `core.Prelude.Unit` になる
    let text = "data Bool = | Yes | No\n\ndata Unit = | U\n\nmain : Unit -> <IO> Prelude.Unit\nmain u = ()\n\ncondition : Bool -> Int\ncondition b = if b then 1 else 0\n\ncompare : Bool -> Prelude.Bool\ncompare b = b == b\n\nwithout_else : Prelude.Bool -> Prelude.Unit\nwithout_else b = if b then 1\n\nstatement : Int -> Int\nstatement n =\n  n\n  n\n\nunit_pattern : Int -> Int\nunit_pattern () = 1";
    let checked = eml_test_support::check(text);
    insta::assert_snapshot!(eml_test_support::full(checked.files(), &checked.diagnostics), @"
    E2004 5:8 `main` must have type `core.Prelude.Unit -> <IO, Panic> core.Prelude.Unit`, with either label optional
      5:8 found `Main.Unit -> <IO> core.Prelude.Unit`
    E2001 9:18 mismatched types
      9:18 expected `core.Prelude.Bool`, found `Main.Bool`
      note: the condition of `if` must have type `core.Prelude.Bool`
    E2006 12:15 no instance of `Eq` for `Main.Bool`
      12:15 `==` requires `Eq Main.Bool`
    E2001 15:28 mismatched types
      15:28 expected `core.Prelude.Unit`, found `Int`
      note: an `if` without `else` must have type `core.Prelude.Unit`
    E2001 19:3 mismatched types
      19:3 expected `core.Prelude.Unit`, found `Int`
      note: a statement that is not the last one in a block must have type `core.Prelude.Unit`
    E2001 23:14 mismatched types
      23:14 expected `Int`, found `core.Prelude.Unit`
      note: the pattern `()` matches only `core.Prelude.Unit`
    ");
}

/// 2つのモジュールで同じ種類の構文が同じバイトの範囲にあっても、それぞれのモジュールの構文木から引く。
#[test]
fn each_module_reads_its_own_syntax() {
    // 2行目のシグネチャは、どちらのファイルでもバイト 9 から 27 にある
    let entry = "import A\npub h : Int -> <Panic> Int\nh x = x + 1\n";
    let module = "-- 34567\npub k : a   ->   a\nk x = x\n";
    let checked =
        eml_test_support::check(eml_test_support::with_modules(entry, &[("A.em", module)]));
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
}

#[test]
fn try_io_wraps_an_io_action() {
    let checked = eml_test_support::check(
        "import std.Fs\nf : Unit -> <IO> Result IOError String\nf () = try_io (fn () -> Fs.read_text \"x\")",
    );
    assert_eq!(
        eml_test_support::short_text(checked.files(), &checked.diagnostics),
        ""
    );
}

/// 根が依存`a`と`b`を持ち、どちらも`Base.Vec`に`data Vec`を持つ表。
fn two_vec_packages() -> eml_hir::Packages {
    let dependency = |key: &str, index| eml_hir::Dependency {
        key: key.to_string(),
        package: eml_hir::PackageId::new(index),
    };
    let package = |name: &str| eml_hir::Package {
        name: Some(name.to_string()),
        shown: format!("{name}/"),
        deps: Vec::new(),
        unsafe_ok: false,
    };
    eml_hir::Packages::new(
        vec![
            eml_hir::Package {
                name: None,
                shown: String::new(),
                deps: vec![dependency("a", 1), dependency("b", 2)],
                unsafe_ok: false,
            },
            package("a"),
            package("b"),
        ],
        Vec::new(),
    )
    .unwrap()
}

/// 表示の修飾子は、診断の主のラベルを持つモジュールから定義元を綴ったものである。根からは`a.Base.Vec`と
/// `b.Base.Vec`で、`a`の中からは自分のパッケージのパス`Base.Vec`である。ダンプは場所によらず正式な名前で書く。
#[test]
fn a_qualifier_is_spelled_from_the_module_of_the_diagnostic() {
    let a_vec = "pub data Vec = | V Int\n\npub bad : Vec -> Int\nbad v = v\n";
    let b_vec = "pub data Vec = | W Int\n";
    let entry = "import a.Base.Vec as A\nimport b.Base.Vec as B\n\nf : A.Vec -> Int\nf _ = 1\n\ng : Int\ng = f (B.W 1)\n";
    let packages = two_vec_packages();
    let files = [
        (eml_hir::PackageId::new(1), "Base/Vec.em", a_vec),
        (eml_hir::PackageId::new(2), "Base/Vec.em", b_vec),
    ];
    let checked =
        eml_test_support::check(eml_test_support::with_packages(entry, &packages, &files));
    insta::assert_snapshot!(eml_test_support::with_diagnostics(
        checked.user_types(),
        &eml_test_support::full_with_paths(checked.files(), &checked.diagnostics),
    ), @"
    -- Main
    f : a.Base.Vec.Vec -> Int
    g : Int
    -- a.Base.Vec
    bad : a.Base.Vec.Vec -> Int
      v@4:5 : a.Base.Vec.Vec
    -- b.Base.Vec
    ---
    E2001 test.em 8:8 mismatched types
      test.em 8:8 expected `a.Base.Vec.Vec`, found `b.Base.Vec.Vec`
      test.em 8:5 argument 1 of `f`
    E2001 a/Base/Vec.em 4:9 mismatched types
      a/Base/Vec.em 4:9 expected `Int`, found `Base.Vec.Vec`
      a/Base/Vec.em 3:11 expected because of the signature of `bad`
    ");
}

/// 足りないエフェクトは、importの修飾子を付けた綴りでhelpの例とfixに書く。importしていないモジュールのエフェクトで、
/// 表示名が修飾した名前なら、書ける綴りがないのでfixを付けず、書く例も挙げない
/// (docs/implementation/diagnostics.mdのE2002)。
#[test]
fn a_missing_effect_is_added_as_the_import_spells_it() {
    let log = "pub effect Log where\n  log : String -> Unit\n";
    let twice = "import Log (Log, log)\n\npub twice : Unit -> <Log> Unit\ntwice () = log \"x\"\n";
    let own = "effect Log where\n  note : Unit -> Unit\n\nf : Unit -> Int\nf () =\n";
    let packages = two_vec_packages();
    let package = eml_hir::PackageId::new(1);
    let files = [(package, "Log.em", log), (package, "Twice.em", twice)];
    let report = |entry: &str| {
        let checked =
            eml_test_support::check(eml_test_support::with_packages(entry, &packages, &files));
        format!(
            "{}---\n{}",
            eml_test_support::full(checked.files(), &checked.diagnostics),
            eml_test_support::fixes(checked.files(), &checked.diagnostics),
        )
    };
    let entry = format!("import a.Log as L\n\n{own}  L.log \"x\"\n  1\n");
    insta::assert_snapshot!(report(&entry), @r#"
    E2002 8:3 `log` performs `a.Log.Log`, which the signature of `f` does not allow
      8:3 this call performs `a.Log.Log`
      6:5 the row of this signature does not include it
      help: add `L.Log` to the row of the signature of `f`, as in `-> <L.Log> ...`
    ---
    E2002 8:3 add `L.Log` to the signature of `f`
      6:13..6:13 "<L.Log> "
    "#);
    let entry = format!("import a.Twice as T\n\n{own}  T.twice ()\n  1\n");
    insta::assert_snapshot!(report(&entry), @"
    E2002 8:3 `twice` performs `a.Log.Log`, which the signature of `f` does not allow
      8:3 this call performs `a.Log.Log`
      6:5 the row of this signature does not include it
      help: add `a.Log.Log` to the row of the signature of `f`
    ---
    ");
}

/// 診断がinstanceのメソッドを名指すときは、クラスと頭の型を場所から綴る。`a`の中では`Base.Vec.Vec`、根からは
/// パッケージの名前と違うキー`k`で`k.Base.Vec.Vec`である。根も`Vec`を定義するので、どちらも修飾する
/// (docs/spec/modules.mdの「標準ライブラリ」)。
#[test]
fn an_instance_method_is_named_from_the_place() {
    let a_vec = "pub data Vec = | V Int\n\ninstance Show Vec where\n  show _ = 1\n";
    let entry = "import k.Base.Vec as V\n\ndata Vec = | R\n\nclass Size t where\n  size : t -> Int\n\ninstance Size V.Vec where\n  size _ = \"x\"\n";
    let packages = eml_hir::Packages::new(
        vec![
            eml_hir::Package {
                name: None,
                shown: String::new(),
                deps: vec![eml_hir::Dependency {
                    key: "k".to_string(),
                    package: eml_hir::PackageId::new(1),
                }],
                unsafe_ok: false,
            },
            eml_hir::Package {
                name: Some("a".to_string()),
                shown: "a/".to_string(),
                deps: Vec::new(),
                unsafe_ok: false,
            },
        ],
        Vec::new(),
    )
    .unwrap();
    let files = [(eml_hir::PackageId::new(1), "Base/Vec.em", a_vec)];
    let checked =
        eml_test_support::check(eml_test_support::with_packages(entry, &packages, &files));
    insta::assert_snapshot!(
        eml_test_support::full_with_paths(checked.files(), &checked.diagnostics),
        @"
    E2001 test.em 9:12 mismatched types
      test.em 9:12 expected `Int`, found `String`
      test.em 9:3 expected because of the signature of `Size k.Base.Vec.Vec.size`
    E2001 a/Base/Vec.em 4:12 mismatched types
      a/Base/Vec.em 4:12 expected `String`, found `Int`
      a/Base/Vec.em 4:3 expected because of the signature of `Show Base.Vec.Vec.show`
    "
    );
}

/// E2021はE1058と同じく、定義元のモジュールを場所から綴る。根からは、パッケージの名前`a`と違うキー`k`で`k.Lib`である
/// (docs/spec/modules.mdの「名前の解決」)。
#[test]
fn an_abstract_field_names_its_module_from_the_place() {
    let lib = "pub abstract data Config = | Config { name : String }\n\npub config : String -> Config\nconfig n = Config { name = n }\n";
    let entry =
        "import k.Lib\n\nf : Unit -> String\nf () =\n  let c = Lib.config \"a\"\n  c.name\n";
    let packages = eml_hir::Packages::new(
        vec![
            eml_hir::Package {
                name: None,
                shown: String::new(),
                deps: vec![eml_hir::Dependency {
                    key: "k".to_string(),
                    package: eml_hir::PackageId::new(1),
                }],
                unsafe_ok: false,
            },
            eml_hir::Package {
                name: Some("a".to_string()),
                shown: "a/".to_string(),
                deps: Vec::new(),
                unsafe_ok: false,
            },
        ],
        Vec::new(),
    )
    .unwrap();
    let files = [(eml_hir::PackageId::new(1), "Lib.em", lib)];
    let checked =
        eml_test_support::check(eml_test_support::with_packages(entry, &packages, &files));
    insta::assert_snapshot!(
        eml_test_support::full_with_paths(checked.files(), &checked.diagnostics),
        @"
    E2021 test.em 6:5 field `name` of the abstract type `Config` is not visible outside `k.Lib`
      test.em 6:5 hidden by `abstract`
    "
    );
}
