//! 読み込みの段 (docs/implementation/architecture.md の「`eml_hir` の内部」)。

use std::borrow::Cow;
use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use eml_diagnostics::sort_diagnostics;
use eml_hir::{
    Builtin, DefMap, Dependency, EntryPlace, ImportTarget, Loaded, Malformed, MemoryPackages,
    MemorySource, ModuleId, ModuleOrigin, ModulePath, ModuleSource, NameError, NameRef, Package,
    PackageId, Packages, Program, ReadError, Request, Resolved, Target, ValueItem,
};
use eml_test_support::{ENTRY_PATH, full, full_with_paths, std_module};

/// 読み込みの段を流し、診断を `パス 行:列 番号 メッセージ` の行にする。依存先のファイルを指す診断を読み分けるため。
fn load_at(entry_path: &str, entry: &str, modules: &[(&str, &str)]) -> (Loaded, Vec<String>) {
    let (loaded, mut diagnostics) = eml_hir::load(
        &eml_hir::Request::file(entry_path, entry),
        &MemorySource(modules),
    );
    sort_diagnostics(&mut diagnostics);
    let lines = diagnostics
        .iter()
        .map(|d| {
            let file = d.primary.file;
            format!(
                "{} {} {} {}",
                loaded.files.path(file),
                loaded.files.line_col(file, d.primary.range.start()),
                d.code,
                d.message
            )
        })
        .collect();
    (loaded, lines)
}

fn load(entry: &str, modules: &[(&str, &str)]) -> (Loaded, Vec<String>) {
    load_at(ENTRY_PATH, entry, modules)
}

fn names(loaded: &Loaded) -> Vec<&str> {
    loaded
        .modules
        .iter()
        .map(|module| module.name.as_str())
        .collect()
}

fn paths(loaded: &Loaded) -> Vec<&str> {
    loaded
        .modules
        .iter()
        .map(|module| loaded.files.path(module.tree.file))
        .collect()
}

/// `index` 番のモジュールの import が指すモジュールの番号。壊れた import は `None`。
fn targets(loaded: &Loaded, index: usize) -> Vec<Option<u32>> {
    loaded.modules[index]
        .targets
        .iter()
        .map(|target| match target {
            ImportTarget::Module(id) => Some(u32::from(id.into_raw())),
            ImportTarget::Broken => None,
        })
        .collect()
}

#[test]
fn modules_are_numbered_in_breadth_first_order() {
    let (loaded, diagnostics) = load_at(
        "app/main.em",
        "import B\nimport A.C",
        &[
            ("B.em", "import D"),
            ("A/C.em", "import D\nimport B"),
            ("D.em", ""),
        ],
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        names(&loaded),
        ["core.Prelude", "std.Prelude", "Main", "B", "A.C", "D"]
    );
    // 表示のパスは、エントリの表示のパスのディレクトリに根からの相対パスをつないだもの
    assert_eq!(
        paths(&loaded),
        [
            "<core>/Prelude.em",
            "<std>/Prelude.em",
            "app/main.em",
            "app/B.em",
            "app/A/C.em",
            "app/D.em"
        ]
    );
    assert_eq!(loaded.files.path(loaded.prelude), "<core>/Prelude.em");
    assert_eq!(loaded.files.path(loaded.entry.unwrap()), "app/main.em");
    assert_eq!(targets(&loaded, 0), Vec::<Option<u32>>::new());
    assert_eq!(targets(&loaded, 2), [Some(3), Some(4)]);
    assert_eq!(targets(&loaded, 3), [Some(5)]);
    assert_eq!(targets(&loaded, 4), [Some(5), Some(3)]);
}

#[test]
fn an_entry_without_a_directory_uses_the_root_relative_path() {
    let (loaded, diagnostics) = load("import Report.Csv", &[("Report/Csv.em", "")]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        names(&loaded),
        ["core.Prelude", "std.Prelude", "Main", "Report.Csv"]
    );
    assert_eq!(&paths(&loaded)[2..], ["test.em", "Report/Csv.em"]);
}

#[test]
fn a_module_imported_twice_is_loaded_once() {
    let (loaded, diagnostics) = load("import A\nimport A as X", &[("A.em", "")]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(names(&loaded), ["core.Prelude", "std.Prelude", "Main", "A"]);
    assert_eq!(targets(&loaded, 2), [Some(3), Some(3)]);
}

#[test]
fn a_cycle_loads_each_module_once() {
    // 循環の報告 (E1027) は `def_map` が行う。読み込みの段は止まればよい
    let (loaded, diagnostics) = load("import A", &[("A.em", "import B"), ("B.em", "import A")]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        names(&loaded),
        ["core.Prelude", "std.Prelude", "Main", "A", "B"]
    );
    assert_eq!(targets(&loaded, 4), [Some(3)]);
}

#[test]
fn a_missing_module_is_reported_at_its_path() {
    let (loaded, mut diagnostics) = eml_hir::load(
        &eml_hir::Request::file("app/main.em", "import Report.Csv\nimport M"),
        &MemorySource(&[]),
    );
    sort_diagnostics(&mut diagnostics);
    insta::assert_snapshot!(full(&loaded.files, &diagnostics), @r"
    E1026 1:8 cannot find module `Report.Csv`
      1:8 there is no file `app/Report/Csv.em`
    E1026 2:8 cannot find module `M`
      2:8 there is no file `app/M.em`
    ");
    assert_eq!(names(&loaded), ["core.Prelude", "std.Prelude", "Main"]);
    assert_eq!(targets(&loaded, 2), [None, None]);
}

/// どのモジュールも読めない読み方。
struct Unreadable;

impl ModuleSource for Unreadable {
    fn read(&self, _: PackageId, _: &ModulePath) -> Result<String, ReadError> {
        Err(ReadError::Unreadable(eml_hir::Unreadable::NotUtf8))
    }
}

#[test]
fn an_unreadable_module_reports_the_reason() {
    let (loaded, diagnostics) =
        eml_hir::load(&eml_hir::Request::file(ENTRY_PATH, "import A"), &Unreadable);
    assert_eq!(
        full(&loaded.files, &diagnostics),
        "E1026 1:8 cannot read module `A`: the file is not valid UTF-8\n  1:8 `A.em` cannot be read\n"
    );
    assert_eq!(targets(&loaded, 2), [None]);
}

/// `A`は権限で、`B`はほかの誤りで読めない読み方。
struct Failing;

impl ModuleSource for Failing {
    fn read(&self, _: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        Err(ReadError::Unreadable(match path.dotted().as_str() {
            "A" => eml_hir::Unreadable::Denied,
            _ => eml_hir::Unreadable::Other,
        }))
    }
}

#[test]
fn each_unreadable_kind_has_its_reason() {
    // 答えは文を持たないので、読み込みの段が種類ごとの文を書く (docs/spec/modules.mdの「モジュール」)
    let (loaded, mut diagnostics) = eml_hir::load(
        &eml_hir::Request::file(ENTRY_PATH, "import A\nimport B"),
        &Failing,
    );
    sort_diagnostics(&mut diagnostics);
    insta::assert_snapshot!(full(&loaded.files, &diagnostics), @"
    E1026 1:8 cannot read module `A`: permission denied
      1:8 `A.em` cannot be read
    E1026 2:8 cannot read module `B`: the file system reported an error
      2:8 `B.em` cannot be read
    ");
}

#[test]
fn reserved_modules_and_the_entry_cannot_be_imported() {
    // 根に同じ名前のファイルがあっても読まない
    let text = "import Prelude\nimport Prelude as P\nimport Util.Prelude\nimport A as Prelude\nimport Main\nimport Server\nimport std.Prelude\nimport std.Prelude as P";
    let modules = [
        ("Prelude.em", ""),
        ("Util/Prelude.em", ""),
        ("A.em", ""),
        ("Main.em", ""),
        ("Server.em", ""),
    ];
    let (loaded, mut diagnostics) = eml_hir::load(
        &eml_hir::Request::file("app/Server.em", text),
        &MemorySource(&modules),
    );
    sort_diagnostics(&mut diagnostics);
    insta::assert_snapshot!(full(&loaded.files, &diagnostics), @r"
    E1030 1:1 the module `Prelude` is reserved
      1:1 the Prelude is imported implicitly
    E1030 2:1 the module `Prelude` is reserved
      2:1 the Prelude is imported implicitly
    E1030 3:1 the qualifier `Prelude` is reserved
      3:1 `Prelude` always qualifies the names of the Prelude
      help: choose another qualifier with `as`
    E1030 4:1 the qualifier `Prelude` is reserved
      4:1 `Prelude` always qualifies the names of the Prelude
      help: choose another qualifier with `as`
    E1030 5:1 the module `Main` is reserved
      5:1 `Main` is the name of the entry module
    E1030 6:1 the entry module cannot be imported
      6:1 `app/Server.em` is the entry file
    E1030 7:1 the module `std.Prelude` is reserved
      7:1 the Prelude is imported implicitly
    E1030 8:1 the module `std.Prelude` is reserved
      8:1 the Prelude is imported implicitly
    ");
    assert_eq!(names(&loaded), ["core.Prelude", "std.Prelude", "Main"]);
    assert_eq!(targets(&loaded, 2), [None; 8]);
}

#[test]
fn a_dependency_cannot_import_the_entry() {
    let (loaded, diagnostics) = load_at("app/Server.em", "import A", &[("A.em", "import Server")]);
    assert_eq!(
        diagnostics,
        ["app/A.em 1:1 E1030 the entry module cannot be imported"]
    );
    assert_eq!(targets(&loaded, 3), [None]);
}

#[test]
fn diagnostics_of_a_dependency_point_into_its_file() {
    let (loaded, diagnostics) = load("import A", &[("A.em", "import Missing\nh = 3")]);
    assert_eq!(
        diagnostics,
        [
            "A.em 1:8 E1026 cannot find module `Missing`",
            "A.em 2:1 E1004 `h` has no type signature",
        ]
    );
    assert_eq!(targets(&loaded, 3), [None]);
}

#[test]
fn an_import_after_a_declaration_is_still_loaded() {
    // 報告するのはパーサの E0011 だけで、ほかの import と同じく読み込む
    let (loaded, diagnostics) = load("f : Int\nf = 1\nimport A", &[("A.em", "")]);
    assert_eq!(
        diagnostics,
        ["test.em 3:1 E0011 imports must come before declarations"]
    );
    assert_eq!(names(&loaded), ["core.Prelude", "std.Prelude", "Main", "A"]);
}

#[test]
fn a_missing_module_imported_after_a_declaration_is_reported() {
    // 宣言の後の import も読みに行くので、見つからなければ E0011 に E1026 が続く
    let (loaded, diagnostics) = load("f : Int\nf = 1\nimport Missing", &[]);
    assert_eq!(
        diagnostics,
        [
            "test.em 3:1 E0011 imports must come before declarations",
            "test.em 3:8 E1026 cannot find module `Missing`",
        ]
    );
    assert_eq!(targets(&loaded, 2), [None]);
}

#[test]
fn an_import_with_a_malformed_path_reads_no_module() {
    // パスの後ろ (別名と並びを含む) に構文の誤りがある import は壊れた import で、どのファイルも読まない。報告するのは
    // 構文の誤りだけである (docs/implementation/architecture.md の「名前解決の回復」)
    let present: &[(&str, &str)] = &[("Report.em", "pub x : Int\nx = 1")];
    for (entry, modules) in [
        ("import Report.\n", &[][..]),
        ("import Report.\n", present),
        ("import Report.csv\n", present),
        ("import Report as\n", present),
        ("import Report as 1\n", present),
        ("import Report (x, 1)\n", present),
        ("import Report (x y)\n", present),
        ("import Report (x\n", present),
    ] {
        let (loaded, diagnostics) = load(entry, modules);
        assert_eq!(
            names(&loaded),
            ["core.Prelude", "std.Prelude", "Main"],
            "{entry}"
        );
        assert_eq!(targets(&loaded, 2), [None], "{entry}");
        assert_eq!(diagnostics.len(), 1, "{entry}: {diagnostics:?}");
        assert!(
            diagnostics[0].contains(" E0011 "),
            "{entry}: {diagnostics:?}"
        );
    }
}

#[test]
fn an_infix_constructor_in_an_import_list_still_loads_the_module() {
    // `(:+)` は E0011 だが、その名前だけを落とす誤りなので、import そのものは壊れない
    // (docs/implementation/architecture.md の「名前解決の回復」)
    let present: &[(&str, &str)] = &[("Report.em", "pub x : Int\nx = 1")];
    let (loaded, diagnostics) = load("import Report ((:+), x)\n", present);
    assert_eq!(
        names(&loaded),
        ["core.Prelude", "std.Prelude", "Main", "Report"]
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(diagnostics[0].contains(" E0011 "), "{diagnostics:?}");
}

/// 本物の `Fs` に関数を足したもの。`Fs` が標準ライブラリのモジュールとして振る舞うことを、本物の宣言を保ったまま確かめる。
static FAKE_FS: LazyLock<String> = LazyLock::new(|| {
    format!(
        "{}\npub greet : Unit -> String\ngreet () = \"hi\"\n\nhidden : Unit -> String\nhidden () = \"no\"\n",
        eml_hir::STD[1].1
    )
});

fn fake_std() -> Vec<(&'static str, &'static str)> {
    let [
        file_in,
        file_out,
        string,
        bytes,
        list,
        char,
        byte,
        iter,
        yield_,
    ] = fs_imports();
    vec![
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        ("Fs.em", FAKE_FS.as_str()),
        file_in,
        file_out,
        string,
        bytes,
        list,
        char,
        byte,
        iter,
        yield_,
    ]
}

/// 本物の `Fs` が読む標準ライブラリのモジュール。`Fs` は `FileIn` と `FileOut` を import し、`FileIn` と `FileOut` は
/// `String` と `Bytes` を、`String` は `List`、`Char`、`Iter`、`Yield` を、`Char` は `Byte` を、`Iter` は `List` と `Yield`
/// を import するので、本物の `Fs` を使う偽の木にはこの9つも要る。
fn fs_imports() -> [(&'static str, &'static str); 9] {
    [
        std_module("FileIn.em"),
        std_module("FileOut.em"),
        std_module("String.em"),
        std_module("Bytes.em"),
        std_module("List.em"),
        std_module("Char.em"),
        std_module("Byte.em"),
        std_module("Iter.em"),
        std_module("Yield.em"),
    ]
}

/// 読んだパスを記録する読み方。読まないはずのユーザーのファイルを読んでいないことを確かめるため。
struct Recording<'a> {
    inner: MemorySource<'a>,
    read: RefCell<Vec<String>>,
}

impl<'a> Recording<'a> {
    fn new(modules: &'a [(&'a str, &'a str)]) -> Recording<'a> {
        Recording {
            inner: MemorySource(modules),
            read: RefCell::new(Vec::new()),
        }
    }

    fn read_paths(&self) -> Vec<String> {
        self.read.borrow().clone()
    }
}

impl ModuleSource for Recording<'_> {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        self.read.borrow_mut().push(path.file_path());
        self.inner.read(package, path)
    }
}

struct LoweredStd {
    loaded: Loaded,
    map: DefMap,
    program: Program,
    /// `load_at` と同じ形の行。
    diagnostics: Vec<String>,
}

/// 標準ライブラリを差し替えて読み込み、`def_map` と `lower` まで流す。
fn lower_std(std: &[(&str, &str)], entry: &str, source: &dyn ModuleSource) -> LoweredStd {
    let (loaded, mut diagnostics) = eml_hir::load_with_std(
        eml_hir::CORE,
        std,
        &eml_hir::Request::file(ENTRY_PATH, entry),
        source,
    );
    let (map, stage) = eml_hir::def_map(&loaded);
    diagnostics.extend(stage);
    let (program, stage) = eml_hir::lower(&map, &loaded.modules);
    diagnostics.extend(stage);
    sort_diagnostics(&mut diagnostics);
    let diagnostics = diagnostics
        .iter()
        .map(|d| {
            let file = d.primary.file;
            format!(
                "{} {} {} {}",
                loaded.files.path(file),
                loaded.files.line_col(file, d.primary.range.start()),
                d.code,
                d.message
            )
        })
        .collect();
    LoweredStd {
        loaded,
        map,
        program,
        diagnostics,
    }
}

impl LoweredStd {
    fn module(&self, name: &str) -> ModuleId {
        self.program
            .modules
            .iter()
            .find(|(_, module)| module.name == name)
            .map(|(id, _)| id)
            .expect("a loaded module")
    }

    /// `module` の中で `qualifier.name` を引いた関数を定義したモジュールの名前。
    fn qualified_in(&self, module: &str, qualifier: &str, name: &str) -> Option<&str> {
        let Resolved::Found(ValueItem::Function(id)) = self
            .map
            .resolver(self.module(module))
            .value(NameRef::Qualified { qualifier, name })
        else {
            return None;
        };
        Some(self.map.module_name(id.module))
    }
}

fn origins(loaded: &Loaded) -> Vec<ModuleOrigin> {
    loaded.modules.iter().map(|module| module.origin).collect()
}

#[test]
fn std_modules_are_numbered_in_the_order_they_are_found() {
    // import を幅優先でたどった順で、標準ライブラリとユーザーのモジュールが混ざる (docs/spec/modules.md の「標準ライブラリ」)
    let (loaded, diagnostics) = eml_hir::load_with_std(
        eml_hir::CORE,
        &fake_std(),
        &eml_hir::Request::file(
            ENTRY_PATH,
            "import Util
import std.Fs

f : Unit -> String
f () = Fs.greet ()",
        ),
        &MemorySource(&[("Util.em", "import std.List")]),
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        names(&loaded),
        [
            "core.Prelude",
            "std.Prelude",
            "Main",
            "Util",
            "std.Fs",
            "std.List",
            "std.FileIn",
            "std.FileOut",
            "std.String",
            "std.Bytes",
            "std.Byte",
            "std.Char",
            "std.Iter",
            "std.Yield"
        ]
    );
    assert_eq!(
        paths(&loaded),
        [
            "<core>/Prelude.em",
            "<std>/Prelude.em",
            "test.em",
            "Util.em",
            "<std>/Fs.em",
            "<std>/List.em",
            "<std>/FileIn.em",
            "<std>/FileOut.em",
            "<std>/String.em",
            "<std>/Bytes.em",
            "<std>/Byte.em",
            "<std>/Char.em",
            "<std>/Iter.em",
            "<std>/Yield.em"
        ]
    );
    assert_eq!(
        origins(&loaded),
        [
            ModuleOrigin::Builtin(Builtin::Core),
            ModuleOrigin::Builtin(Builtin::Std),
            ModuleOrigin::Package(PackageId::ROOT),
            ModuleOrigin::Package(PackageId::ROOT),
            ModuleOrigin::Builtin(Builtin::Std),
            ModuleOrigin::Builtin(Builtin::Std),
            ModuleOrigin::Builtin(Builtin::Std),
            ModuleOrigin::Builtin(Builtin::Std),
            ModuleOrigin::Builtin(Builtin::Std),
            ModuleOrigin::Builtin(Builtin::Std),
            ModuleOrigin::Builtin(Builtin::Std),
            ModuleOrigin::Builtin(Builtin::Std),
            ModuleOrigin::Builtin(Builtin::Std),
            ModuleOrigin::Builtin(Builtin::Std)
        ]
    );
    assert_eq!(targets(&loaded, 2), [Some(3), Some(4)]);
}

/// 修飾子の位置を確かめるための標準ライブラリ。`Shapes` は Prelude と `Fs` のほかに足すモジュールである。
const SHAPES: &str = "pub data Shape = | Circle Int\n\npub data P = | P { n : Int }\n\npub effect Ask where\n  ask : Unit -> Int\n\npub class Size a where\n  size : a -> Int\n\npub x : Int\nx = 1\n";

#[test]
fn a_qualifier_alone_does_not_load_the_std_module() {
    // 読み込みは import だけをたどり、構文木の修飾子を見ない (docs/spec/modules.md の「標準ライブラリ」)
    let std = [
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        ("Fs.em", eml_hir::STD[1].1),
        ("Shapes.em", SHAPES),
    ];
    for entry in [
        "y : Int\ny = Shapes.x",
        "y : Shapes.Shape -> Int\ny _ = 1",
        "y : Int -> Int\ny n = match Shapes.Circle n with\n  | Shapes.Circle m -> m",
        "y : Unit -> <Shapes.Ask> Int\ny () = 1",
        "y : Shapes.Size a => a -> Int\ny _ = 1",
        "y : String\ny = \"\\{Shapes.x}\"",
        "y : Int\ny = (Shapes.P { n = 1 }).n",
        "y : Unit -> Int\ny () = handle 1 with\n  | ctl Shapes.ask () k -> k 1",
    ] {
        let (loaded, _) = eml_hir::load_with_std(
            eml_hir::CORE,
            &std,
            &eml_hir::Request::file(ENTRY_PATH, entry),
            &MemorySource(&[]),
        );
        assert_eq!(
            names(&loaded),
            ["core.Prelude", "std.Prelude", "Main"],
            "{entry}"
        );
    }
    for entry in [
        "import std.Shapes\n\ny : Int\ny = Shapes.x",
        "import std.Shapes as S",
    ] {
        let (loaded, _) = eml_hir::load_with_std(
            eml_hir::CORE,
            &std,
            &eml_hir::Request::file(ENTRY_PATH, entry),
            &MemorySource(&[]),
        );
        assert_eq!(
            names(&loaded),
            ["core.Prelude", "std.Prelude", "Main", "std.Shapes"],
            "{entry}"
        );
    }
}

#[test]
fn a_qualifier_reads_neither_the_std_nor_the_user_root() {
    let user = [("Fs.em", "pub greet : Unit -> String\ngreet () = \"user\"")];
    let source = Recording::new(&user);
    let (loaded, diagnostics) = eml_hir::load_with_std(
        eml_hir::CORE,
        &fake_std(),
        &eml_hir::Request::file(ENTRY_PATH, "f : Unit -> String\nf () = Fs.greet ()"),
        &source,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(names(&loaded), ["core.Prelude", "std.Prelude", "Main"]);
    assert_eq!(source.read_paths(), Vec::<String>::new());
}

#[test]
fn a_std_module_without_an_import_is_an_unknown_qualifier_with_an_import_fix() {
    // fix は shebang と先頭の注釈の後ろ、最初の item の前に import を挿入する。同じ修飾子の診断はどれも同じ fix を持つ
    // (docs/spec/modules.md の「名前の解決」)
    let entry = "#!/usr/bin/env eml\n-- head\n\nf : Unit -> Int\nf () = String.byte_length \"a\"\n\ng : Int\ng = String.byte_length \"b\"";
    let lowered = eml_test_support::lower(eml_test_support::with_modules(entry, &[]));
    insta::assert_snapshot!(full(lowered.files(), &lowered.diagnostics), @"
    E1031 5:8 unknown module qualifier `String`
      5:8 no import gives this qualifier
      help: add `import std.String` to use the standard module `std.String`
    E1031 8:5 unknown module qualifier `String`
      8:5 no import gives this qualifier
      help: add `import std.String` to use the standard module `std.String`
    ");
    insta::assert_snapshot!(eml_test_support::fixes(lowered.files(), &lowered.diagnostics), @r#"
    E1031 5:8 add `import std.String`
      4:1..4:1 "import std.String\n"
    E1031 8:5 add `import std.String`
      4:1..4:1 "import std.String\n"
    "#);
}

#[test]
fn a_bare_import_reads_only_the_user_module_of_the_same_name() {
    let entry = "import Fs\n\nf : Unit -> String\nf () = Fs.greet ()";
    let user = [("Fs.em", "pub greet : Unit -> String\ngreet () = \"user\"")];
    let lowered = lower_std(&fake_std(), entry, &MemorySource(&user));
    assert_eq!(lowered.diagnostics, Vec::<String>::new());
    // パッケージのセグメントのないimportは自分のパッケージだけを探すので、同じパスの標準ライブラリのモジュールを読まない
    // (docs/spec/modules.mdの「import」)
    assert_eq!(
        names(&lowered.loaded),
        ["core.Prelude", "std.Prelude", "Main", "Fs"]
    );
    assert_eq!(lowered.qualified_in("Main", "Fs", "greet"), Some("Fs"));
    // ユーザーのモジュールに名前がなくても、標準ライブラリへは進まない
    let lowered = lower_std(&fake_std(), entry, &MemorySource(&[("Fs.em", "")]));
    assert_eq!(
        lowered.diagnostics,
        ["test.em 4:8 E1001 cannot find value `greet` in module `Fs`"]
    );
}

#[test]
fn an_unimported_module_is_neither_the_user_nor_the_std_one() {
    // 名前解決はファイルを見ないので、根にユーザーの `Fs.em` があっても、help は標準ライブラリの import を示す
    let user = [("Fs.em", "pub greet : Unit -> String\ngreet () = \"user\"")];
    let source = Recording::new(&user);
    let lowered = lower_std(
        &fake_std(),
        "f : Unit -> String\nf () = Fs.greet ()",
        &source,
    );
    assert_eq!(
        lowered.diagnostics,
        ["test.em 2:8 E1031 unknown module qualifier `Fs`"]
    );
    assert_eq!(lowered.qualified_in("Main", "Fs", "greet"), None);
    assert_eq!(
        names(&lowered.loaded),
        ["core.Prelude", "std.Prelude", "Main"]
    );
    assert_eq!(source.read_paths(), Vec::<String>::new());
}

#[test]
fn a_qualifier_means_what_each_module_imports() {
    // エントリの`import Fs`はユーザーの`Fs.em`を指すが、`B`の`import std.Fs`は標準ライブラリを指す
    let modules = [
        ("Fs.em", "pub greet : Unit -> String\ngreet () = \"user\""),
        (
            "B.em",
            "import std.Fs\n\npub g : Unit -> String\ng () = Fs.greet ()",
        ),
    ];
    let lowered = lower_std(&fake_std(), "import Fs\nimport B", &MemorySource(&modules));
    assert_eq!(lowered.diagnostics, Vec::<String>::new());
    assert_eq!(
        names(&lowered.loaded),
        [
            "core.Prelude",
            "std.Prelude",
            "Main",
            "Fs",
            "B",
            "std.Fs",
            "std.FileIn",
            "std.FileOut",
            "std.String",
            "std.Bytes",
            "std.List",
            "std.Byte",
            "std.Char",
            "std.Iter",
            "std.Yield"
        ]
    );
    assert_eq!(lowered.qualified_in("Main", "Fs", "greet"), Some("Fs"));
    assert_eq!(lowered.qualified_in("B", "Fs", "greet"), Some("std.Fs"));
}

#[test]
fn a_missing_user_module_named_like_a_std_one_suggests_the_std_import() {
    // 自分のパッケージにないモジュールは標準ライブラリに代替せず、E1026の助けとfixがパッケージのセグメントを足す
    // (docs/spec/modules.mdの「import」)
    let source = Recording::new(&[]);
    let (loaded, mut diagnostics) = eml_hir::load_with_std(
        eml_hir::CORE,
        &fake_std(),
        &eml_hir::Request::file(
            ENTRY_PATH,
            "import Fs\nimport Nope\nimport Std\nimport std.Fs as F",
        ),
        &source,
    );
    sort_diagnostics(&mut diagnostics);
    insta::assert_snapshot!(full(&loaded.files, &diagnostics), @"
    E1026 1:8 cannot find module `Fs`
      1:8 there is no file `Fs.em`
      help: the standard library's module is `std.Fs`; write `import std.Fs`
    E1026 2:8 cannot find module `Nope`
      2:8 there is no file `Nope.em`
    E1026 3:8 cannot find module `Std`
      3:8 there is no file `Std.em`
    ");
    insta::assert_snapshot!(eml_test_support::fixes(&loaded.files, &diagnostics), @r#"
    E1026 1:8 write `import std.Fs`
      1:8..1:10 "std.Fs"
    "#);
    assert_eq!(targets(&loaded, 2), [None, None, None, Some(3)]);
    assert_eq!(source.read_paths(), ["Fs.em", "Nope.em", "Std.em"]);
}

#[test]
fn std_is_a_package_and_not_a_reserved_module() {
    // `Std`は予約したモジュールでなく、`Std`で始まるパスも自分のパッケージのモジュールを指す。`std`の下のPreludeは予約した
    // モジュールである (docs/spec/modules.mdの「標準ライブラリ」)
    let user = [("Std/Nope.em", ""), ("Util.em", "pub f : Int\nf = 1")];
    let source = Recording::new(&user);
    let (loaded, mut diagnostics) = eml_hir::load_with_std(
        eml_hir::CORE,
        &fake_std(),
        &eml_hir::Request::file(
            ENTRY_PATH,
            "import Std\nimport std.Nope\nimport std.Prelude\nimport Std.Nope\nimport Util as Std\n\ng : Int\ng = Std.f",
        ),
        &source,
    );
    sort_diagnostics(&mut diagnostics);
    insta::assert_snapshot!(full(&loaded.files, &diagnostics), @"
    E1026 1:8 cannot find module `Std`
      1:8 there is no file `Std.em`
    E1026 2:8 cannot find module `std.Nope`
      2:8 there is no file `<std>/Nope.em`
    E1030 3:1 the module `std.Prelude` is reserved
      3:1 the Prelude is imported implicitly
    ");
    assert_eq!(targets(&loaded, 2), [None, None, None, Some(3), Some(4)]);
    assert_eq!(source.read_paths(), ["Std.em", "Std/Nope.em", "Util.em"]);
}

#[test]
fn private_names_of_a_std_module_are_undefined() {
    // 今の Prelude の規則を、標準ライブラリのモジュールすべてに広げる (E1029 にしない)
    let lowered = lower_std(
        &fake_std(),
        "import std.Fs\n\nf : Unit -> String\nf () = Fs.hidden ()",
        &MemorySource(&[]),
    );
    assert_eq!(
        lowered.diagnostics,
        ["test.em 4:8 E1001 cannot find value `hidden` in module `std.Fs`"]
    );
    let lowered = lower_std(&fake_std(), "import std.Fs (hidden)", &MemorySource(&[]));
    assert_eq!(
        lowered.diagnostics,
        ["test.em 1:16 E1001 cannot find value `hidden` in module `std.Fs`"]
    );
}

/// 本物の `Fs` の先頭 (注釈と import) の後ろに `head` を挟んだもの。`head` の import を宣言より前に置いたまま、
/// `read_text` などの宣言を残すため。`head` の1行目は `Fs.em` の `FS_HEAD_LINES + 1` 行目になる。
fn fs_with(head: &str) -> String {
    let fs = eml_hir::STD[1].1;
    let lines: Vec<&str> = fs.split_inclusive('\n').collect();
    assert!(
        lines[..FS_HEAD_LINES]
            .iter()
            .all(|line| line.starts_with("--")
                || line.starts_with("import ")
                || line.trim().is_empty())
            && !lines[FS_HEAD_LINES].starts_with("import "),
        "the head of the real Fs changed"
    );
    format!(
        "{}{head}{}",
        lines[..FS_HEAD_LINES].concat(),
        lines[FS_HEAD_LINES..].concat()
    )
}

/// 本物の `Fs` の先頭の注釈、import、空の行の数。
const FS_HEAD_LINES: usize = 6;

#[test]
fn a_std_module_reaches_another_only_through_an_import() {
    let [
        file_in,
        file_out,
        string,
        bytes,
        list,
        char,
        byte,
        iter,
        yield_,
    ] = fs_imports();
    let other = "pub x : Int\nx = 1\n";
    let without = [
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        ("Fs.em", &fs_with("pub f : Unit -> Int\nf () = Other.x\n")),
        ("Other.em", other),
        file_in,
        file_out,
        string,
        bytes,
        list,
        char,
        byte,
        iter,
        yield_,
    ];
    // エントリが `Fs` を使わないと、標準ライブラリの `Fs` を読まない
    let lowered = lower_std(&without, "import std.Fs", &MemorySource(&[]));
    assert_eq!(
        lowered.diagnostics,
        ["<std>/Fs.em 8:8 E1031 unknown module qualifier `Other`"]
    );
    let with = [
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        (
            "Fs.em",
            &fs_with("import Other\n\npub f : Unit -> Int\nf () = Other.x\n"),
        ),
        ("Other.em", other),
        file_in,
        file_out,
        string,
        bytes,
        list,
        char,
        byte,
        iter,
        yield_,
    ];
    // 標準ライブラリのモジュールの import は、ユーザーの根を読まない
    let source = Recording::new(&[("Other.em", "")]);
    let lowered = lower_std(&with, "import std.Fs", &source);
    assert_eq!(lowered.diagnostics, Vec::<String>::new());
    assert_eq!(
        names(&lowered.loaded),
        [
            "core.Prelude",
            "std.Prelude",
            "Main",
            "std.Fs",
            "std.FileIn",
            "std.FileOut",
            "std.Other",
            "std.String",
            "std.Bytes",
            "std.List",
            "std.Byte",
            "std.Char",
            "std.Iter",
            "std.Yield"
        ]
    );
    assert_eq!(targets(&lowered.loaded, 3), [Some(4), Some(5), Some(6)]);
    assert_eq!(source.read_paths(), Vec::<String>::new());
}

#[test]
fn a_std_module_cannot_import_the_prelude() {
    let [
        file_in,
        file_out,
        string,
        bytes,
        list,
        char,
        byte,
        iter,
        yield_,
    ] = fs_imports();
    // 標準ライブラリのモジュールも Prelude を暗黙に取り込むので、書いた `import Prelude` は誤りである
    let std = [
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        (
            "Fs.em",
            &fs_with("import Prelude\nimport core.Prelude as P\n"),
        ),
        file_in,
        file_out,
        string,
        bytes,
        list,
        char,
        byte,
        iter,
        yield_,
    ];
    let (loaded, mut diagnostics) = eml_hir::load_with_std(
        eml_hir::CORE,
        &std,
        &eml_hir::Request::file(ENTRY_PATH, "import std.Fs"),
        &MemorySource(&[]),
    );
    sort_diagnostics(&mut diagnostics);
    insta::assert_snapshot!(full(&loaded.files, &diagnostics), @"
    E1030 7:1 the module `Prelude` is reserved
      7:1 the Prelude is imported implicitly
    E1030 8:1 the module `core.Prelude` is reserved
      8:1 the Prelude is imported implicitly
    ");
    assert_eq!(targets(&loaded, 3), [Some(4), Some(5), None, None]);
}

#[test]
fn a_std_import_never_reads_the_user_root() {
    // `import std.X`は埋め込んだ`std`だけを探し、ユーザーの根の`std/`も`X.em`も読まない (docs/spec/modules.mdの
    // 「import」)
    let user = [
        ("std/Prelude.em", "broken ="),
        ("std/Fs.em", "broken ="),
        ("Fs.em", "broken ="),
    ];
    let source = Recording::new(&user);
    let (loaded, diagnostics) = eml_hir::load_with_std(
        eml_hir::CORE,
        &fake_std(),
        &eml_hir::Request::file(ENTRY_PATH, "import std.Fs\nimport std.Fs as F"),
        &source,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        names(&loaded),
        [
            "core.Prelude",
            "std.Prelude",
            "Main",
            "std.Fs",
            "std.FileIn",
            "std.FileOut",
            "std.String",
            "std.Bytes",
            "std.List",
            "std.Byte",
            "std.Char",
            "std.Iter",
            "std.Yield"
        ]
    );
    assert_eq!(loaded.files.text(loaded.prelude), eml_hir::PRELUDE_SOURCE);
    assert_eq!(source.read_paths(), Vec::<String>::new());
}

#[test]
fn the_embedded_std_matches_the_std_directory() {
    assert_eq!(embedded(eml_hir::STD), on_disk("../../std"));
    assert_eq!(eml_hir::STD[0], ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE));
}

#[test]
fn the_embedded_core_matches_the_core_directory() {
    assert_eq!(embedded(eml_hir::CORE), on_disk("../../core"));
    assert_eq!(eml_hir::CORE[0], ("Prelude.em", eml_hir::PRELUDE_SOURCE));
}

/// 2つのPreludeは、どの名前空間でも公開の名前を共有しない。どのモジュールも両方を暗黙にimportし、素の名前を2つの
/// Preludeから続けて引くので、共有すると素の名前が2つの定義を指す (docs/spec/modules.mdの「Prelude」)。
#[test]
fn the_preludes_share_no_public_name() {
    let (loaded, diagnostics) = load("", &[]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let [core, std] = [0, 1].map(|index| public_names(&loaded.modules[index].tree));
    assert!(!core.is_empty() && !std.is_empty());
    let shared: Vec<_> = core.intersection(&std).collect();
    assert!(shared.is_empty(), "{shared:?}");
}

/// モジュールの公開の名前を、`(名前空間, 名前)`の組で集める。型、エフェクト、クラスは型の名前空間に、関数、
/// コンストラクタ、操作、メソッドは値の名前空間に置く (docs/spec/modules.mdの「名前空間」)。
fn public_names(tree: &eml_hir::ItemTree) -> std::collections::BTreeSet<(&'static str, String)> {
    let mut names = std::collections::BTreeSet::new();
    for function in tree.functions.iter().filter(|function| function.public) {
        names.insert(("value", function.name.clone()));
    }
    for data in tree.data.iter().filter(|data| data.public) {
        names.insert(("type", data.name.clone()));
        if !data.abstract_ctors {
            for constructor in &data.constructors {
                names.insert(("value", constructor.name.clone()));
            }
        }
    }
    for effect in tree.effects.iter().filter(|effect| effect.public) {
        names.insert(("type", effect.name.clone()));
        if effect.extern_keyword.is_none() && !effect.abstract_ops {
            for operation in &effect.operations {
                names.insert(("value", operation.name.clone()));
            }
        }
    }
    for class in tree.classes.iter().filter(|class| class.public) {
        names.insert(("type", class.name.clone()));
        for method in &class.methods {
            names.insert(("value", method.name.clone()));
        }
    }
    names
}

/// 埋め込んだ並びを、名前の順の`(パス, 本文)`にする。
fn embedded(tree: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut embedded: Vec<(String, String)> = tree
        .iter()
        .map(|(name, text)| (name.to_string(), text.to_string()))
        .collect();
    embedded.sort();
    embedded
}

/// リポジトリの根からの`dir`の下のファイルを、名前の順の`(パス, 本文)`にする。
fn on_disk(dir: &str) -> Vec<(String, String)> {
    let mut on_disk = Vec::new();
    std_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(dir),
        "",
        &mut on_disk,
    );
    on_disk.sort();
    on_disk
}

/// `dir` の下のファイルを、`dir`からの `/` で区切ったパスと本文の組にして集める。埋め込んだ並びのパスと同じ形である。
fn std_files(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = format!("{prefix}{}", path.file_name().unwrap().to_string_lossy());
        if path.is_dir() {
            std_files(&path, &format!("{name}/"), out);
        } else {
            out.push((name, fs::read_to_string(&path).unwrap()));
        }
    }
}

#[test]
fn standard_modules_follow_the_rule_of_import_cycles() {
    // 標準ライブラリのモジュールもユーザーのモジュールと同じ規則に従う。`std.P`と`std.Q`はどちらも`std`の根にあるので
    // 循環してよく、`std.Format`と子の`std.Format.Json`は別のディレクトリにあるのでE1027になる。診断はstdの中の綴りで
    // モジュールを書く (docs/spec/modules.mdの「import の循環」)
    let std = [
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        ("P.em", "import Q\n\npub p : Int\np = Q.q"),
        ("Q.em", "import P\n\npub q : Int\nq = 1"),
        ("Format.em", "import Format.Json\n\npub f : Int\nf = 1"),
        ("Format/Json.em", "import Format\n\npub j : Int\nj = 1"),
    ];
    let lowered = lower_std(&std, "import std.P\n", &MemorySource(&[]));
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let lowered = lower_std(&std, "import std.Format\n", &MemorySource(&[]));
    assert_eq!(
        lowered.diagnostics,
        [
            "<std>/Format.em 1:1 E1027 importing `Format.Json` makes an import cycle across directories"
        ]
    );
}

/// `load_with_std`を流し、診断を並べて`full_with_paths`の形にする。
fn load_packages(
    core: &[(&str, &str)],
    std: &[(&str, &str)],
    entry: &str,
    source: &dyn ModuleSource,
) -> (Loaded, Vec<eml_diagnostics::Diagnostic>, String) {
    let (loaded, mut diagnostics) = eml_hir::load_with_std(
        core,
        std,
        &eml_hir::Request::file(ENTRY_PATH, entry),
        source,
    );
    sort_diagnostics(&mut diagnostics);
    let report = full_with_paths(&loaded.files, &diagnostics);
    (loaded, diagnostics, report)
}

#[test]
fn a_package_segment_names_a_builtin_package() {
    let source = Recording::new(&[("std/Fs.em", "broken ="), ("Fs.em", "broken =")]);
    let (loaded, diagnostics, _) =
        load_packages(eml_hir::CORE, &fake_std(), "import std.Fs as F", &source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(names(&loaded)[3], "std.Fs");
    assert_eq!(targets(&loaded, 2), [Some(3)]);
    // パッケージのセグメントで決まるので、利用者の根は読まない
    assert_eq!(source.read_paths(), Vec::<String>::new());
}

#[test]
fn an_unknown_package_is_reported_at_its_segment() {
    let source = Recording::new(&[("foo/Bar.em", "")]);
    let (loaded, _, report) = load_packages(
        eml_hir::CORE,
        eml_hir::STD,
        "import foo.Bar\nimport alloc.Vec as V",
        &source,
    );
    insta::assert_snapshot!(report, @"
    E1064 test.em 1:8 cannot find package `foo`
      test.em 1:8 this package has no dependency `foo`
    E1064 test.em 2:8 cannot find package `alloc`
      test.em 2:8 this package has no dependency `alloc`
    ");
    assert_eq!(targets(&loaded, 2), [None, None]);
    assert_eq!(source.read_paths(), Vec::<String>::new());
}

#[test]
fn a_builtin_package_does_not_name_itself() {
    // パッケージの中では自分の名前はキーでない。helpは前置きを外したimportを示し、fixは`std.`だけを消す
    let std = [
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        ("A.em", "import std.B as C\n"),
        ("B.em", ""),
    ];
    let (loaded, diagnostics, report) =
        load_packages(eml_hir::CORE, &std, "import std.A", &MemorySource(&[]));
    insta::assert_snapshot!(report, @"
    E1064 <std>/A.em 1:8 cannot find package `std`
      <std>/A.em 1:8 this package has no dependency `std`
      help: `std` is this package; import its modules without the prefix: `import B`
    ");
    let fix = diagnostics[0].fix.as_ref().expect("a fix");
    let [edit] = fix.edits.as_slice() else {
        panic!("one edit")
    };
    let mut fixed = loaded.files.text(edit.file).to_string();
    fixed.replace_range(
        std::ops::Range::<usize>::from(edit.range),
        &edit.replacement,
    );
    assert_eq!(
        (fix.title.as_str(), fixed.as_str()),
        ("remove the prefix `std.`", "import B as C\n")
    );
    assert_eq!(targets(&loaded, 3), [None]);
}

#[test]
fn a_core_module_reaches_nothing_outside_core() {
    // `core`は依存を持たず、`std`もキーでない (docs/spec/stdlib.mdの「`core`の境界」)。前置きのないimportは
    // `core`の木だけを探す
    let core = [
        ("Prelude.em", eml_hir::PRELUDE_SOURCE),
        (
            "A.em",
            "import std.List\nimport core.B\nimport List\nimport B\n",
        ),
        ("B.em", ""),
    ];
    let (loaded, _, report) =
        load_packages(&core, eml_hir::STD, "import core.A", &MemorySource(&[]));
    insta::assert_snapshot!(report, @"
    E1064 <core>/A.em 1:8 cannot find package `std`
      <core>/A.em 1:8 this package has no dependency `std`
    E1064 <core>/A.em 2:8 cannot find package `core`
      <core>/A.em 2:8 this package has no dependency `core`
      help: `core` is this package; import its modules without the prefix: `import B`
    E1026 <core>/A.em 3:8 cannot find module `List`
      <core>/A.em 3:8 there is no file `<core>/List.em`
    ");
    assert_eq!(targets(&loaded, 3), [None, None, None, Some(4)]);
}

#[test]
fn a_package_import_follows_the_reserved_and_missing_rules() {
    let (loaded, _, report) = load_packages(
        eml_hir::CORE,
        eml_hir::STD,
        "import core.Prelude\nimport std.Prelude as P\nimport std.Main\nimport core.Nope\nimport std.Nope.Deep",
        &MemorySource(&[]),
    );
    insta::assert_snapshot!(report, @"
    E1030 test.em 1:1 the module `core.Prelude` is reserved
      test.em 1:1 the Prelude is imported implicitly
    E1030 test.em 2:1 the module `std.Prelude` is reserved
      test.em 2:1 the Prelude is imported implicitly
    E1030 test.em 3:1 the module `std.Main` is reserved
      test.em 3:1 `Main` is the name of the entry module
    E1026 test.em 4:8 cannot find module `core.Nope`
      test.em 4:8 there is no file `<core>/Nope.em`
    E1026 test.em 5:8 cannot find module `std.Nope.Deep`
      test.em 5:8 there is no file `<std>/Nope/Deep.em`
    ");
    assert_eq!(targets(&loaded, 2), [None; 5]);
}

#[test]
fn a_std_module_sees_the_core_package() {
    // `std`のモジュールには`core`が見えるので、`import core.X`は`core`の木を探し、ないモジュールはE1026になる
    let core = [("Prelude.em", eml_hir::PRELUDE_SOURCE), ("B.em", "")];
    let std = [
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        ("A.em", "import core.B\nimport core.Nope\n"),
    ];
    let (loaded, _, report) = load_packages(&core, &std, "import std.A", &MemorySource(&[]));
    insta::assert_snapshot!(report, @"
    E1026 <std>/A.em 2:8 cannot find module `core.Nope`
      <std>/A.em 2:8 there is no file `<core>/Nope.em`
    ");
    assert_eq!(names(&loaded)[3..], ["std.A", "core.B"]);
    assert_eq!(targets(&loaded, 3), [Some(4), None]);
}

#[test]
fn a_spaced_package_prefix_gets_no_fix() {
    // `.`の前の空白はE0010で、`std.`だけを消す範囲が決まらない
    let std = [
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        ("A.em", "import std .B\n"),
    ];
    let (_, diagnostics, _) =
        load_packages(eml_hir::CORE, &std, "import std.A", &MemorySource(&[]));
    let codes: Vec<String> = diagnostics.iter().map(|d| d.code.to_string()).collect();
    assert_eq!(codes, ["E1064", "E0010"]);
    assert!(diagnostics[0].help.len() == 1 && diagnostics[0].fix.is_none());
}

/// 問い合わせた鍵を順に記録する読み方。1つの鍵を何度問い合わせたかを数えるため。
struct Counting<'a> {
    inner: MemorySource<'a>,
    asked: RefCell<Vec<(PackageId, String)>>,
}

impl ModuleSource for Counting<'_> {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        self.asked.borrow_mut().push((package, path.dotted()));
        self.inner.read(package, path)
    }
}

#[test]
fn each_key_is_asked_once() {
    // 2つの入力が、ないモジュールとあるモジュールを1つずつimportする。失敗も覚えるので、どちらの鍵も1度だけ問い合わせる
    let source = Counting {
        inner: MemorySource(&[("C.em", "")]),
        asked: RefCell::new(Vec::new()),
    };
    let inputs = [
        eml_hir::SessionInput {
            number: 1,
            text: "import Missing\nimport C",
            form: eml_hir::InputForm::Typed,
        },
        eml_hir::SessionInput {
            number: 2,
            text: "import Missing as M\nimport C as D",
            form: eml_hir::InputForm::Typed,
        },
    ];
    let (loaded, mut diagnostics) = eml_hir::load_session(
        eml_hir::CORE,
        eml_hir::STD,
        &Packages::single(""),
        &inputs,
        EntryPlace::default(),
        &source,
    );
    sort_diagnostics(&mut diagnostics);
    assert_eq!(
        source.asked.into_inner(),
        [
            (PackageId::ROOT, "Missing".to_string()),
            (PackageId::ROOT, "C".to_string())
        ]
    );
    insta::assert_snapshot!(full_with_paths(&loaded.files, &diagnostics), @"
    E1026 <input 1> 1:8 cannot find module `Missing`
      <input 1> 1:8 there is no file `Missing.em`
    E1026 <input 2> 1:8 cannot find module `Missing`
      <input 2> 1:8 there is no file `Missing.em`
    ");
    let lookups: Vec<_> = loaded
        .lookups
        .iter()
        .map(|lookup| (lookup.package, lookup.path.dotted(), lookup.answer.clone()))
        .collect();
    assert_eq!(
        lookups,
        [
            (
                PackageId::ROOT,
                "Missing".to_string(),
                Err(ReadError::NotFound)
            ),
            (PackageId::ROOT, "C".to_string(), Ok(()))
        ]
    );
}

/// 根でないパッケージへの問い合わせでpanicする読み方。
struct RootOnly<'a>(MemoryPackages<'a>);

impl ModuleSource for RootOnly<'_> {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        assert_eq!(package, PackageId::ROOT, "asked `{}`", path.dotted());
        self.0.read(package, path)
    }
}

#[test]
fn builtins_never_reach_the_source() {
    // 組み込みのパッケージは要求の表になく、そのモジュールは埋め込んだ木から読む
    let packages = Packages::single("");
    let request = Request {
        packages: Cow::Borrowed(&packages),
        target: Target::Entry {
            path: ENTRY_PATH,
            text: "import std.Fs\n\nf : Unit -> <IO> Option String\nf () = Some (Fs.read_text \"a\")",
            place: EntryPlace::default(),
        },
    };
    let (loaded, mut diagnostics) = eml_hir::load(&request, &RootOnly(MemoryPackages(&[])));
    let (map, stage) = eml_hir::def_map(&loaded);
    diagnostics.extend(stage);
    let (_, stage) = eml_hir::lower(&map, &loaded.modules);
    diagnostics.extend(stage);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(loaded.lookups.is_empty(), "{:?}", loaded.lookups);
    assert_eq!(names(&loaded)[2..4], ["Main", "std.Fs"]);
}

/// 名無しの根のライブラリ`lib/`の検査を読み、`def_map`と`lower`まで流す。診断は並べる。
fn load_library(
    modules: &[(&str, &str)],
    source: &dyn ModuleSource,
) -> (Loaded, DefMap, Program, Vec<eml_diagnostics::Diagnostic>) {
    let modules: Vec<(ModulePath, &str)> = modules
        .iter()
        .map(|&(path, text)| {
            (
                ModulePath(path.split('.').map(str::to_string).collect()),
                text,
            )
        })
        .collect();
    let packages = Packages::single("lib/");
    let request = Request {
        packages: Cow::Borrowed(&packages),
        target: Target::Library(&modules),
    };
    let (loaded, mut diagnostics) = eml_hir::load(&request, source);
    let (map, stage) = eml_hir::def_map(&loaded);
    diagnostics.extend(stage);
    let (program, stage) = eml_hir::lower(&map, &loaded.modules);
    diagnostics.extend(stage);
    sort_diagnostics(&mut diagnostics);
    (loaded, map, program, diagnostics)
}

#[test]
fn a_library_load_numbers_modules_by_path() {
    // 一覧の順に依らず、モジュールのパスの順に2から番号を振り、その後にimportで見つけたものが続く。一覧したモジュールは
    // 先に登録するので、ライブラリの中のimportはソースに問い合わせない
    let source = Counting {
        inner: MemorySource(&[("Extra.em", "")]),
        asked: RefCell::new(Vec::new()),
    };
    let (loaded, _, _, diagnostics) = load_library(
        &[
            ("AB", "import std.Fs"),
            ("A.B", ""),
            ("A", "import AB\nimport Extra\nimport A.B"),
        ],
        &source,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    // `std.Fs`が読むモジュールがその後に続く
    assert_eq!(
        names(&loaded)[..7],
        [
            "core.Prelude",
            "std.Prelude",
            "A",
            "A.B",
            "AB",
            "Extra",
            "std.Fs"
        ]
    );
    assert_eq!(
        paths(&loaded)[2..6],
        ["lib/A.em", "lib/A/B.em", "lib/AB.em", "lib/Extra.em"]
    );
    assert_eq!(targets(&loaded, 2), [Some(4), Some(5), Some(3)]);
    assert_eq!(
        source.asked.into_inner(),
        [(PackageId::ROOT, "Extra".to_string())]
    );
    // 要求が渡したモジュールはソースから読んだものでない
    let read: Vec<_> = loaded
        .read_modules()
        .map(|(package, path, _)| (package, path.dotted()))
        .collect();
    assert_eq!(read, [(PackageId::ROOT, "Extra".to_string())]);
    // セグメントはバイトで比べ、真の前置きを先にする
    let path = |segments: &[&str]| ModulePath(segments.iter().map(|s| s.to_string()).collect());
    assert!(path(&["A", "X"]) < path(&["A'", "X"]));
    assert!(path(&["A'", "X"]) < path(&["AB"]));
}

#[test]
fn a_library_load_has_no_entry_and_no_main() {
    // エントリがないので、`main`を持つモジュールがあってもそれを実行の始まりとして探さない
    let (loaded, map, program, diagnostics) = load_library(
        &[("App", "main : Unit -> Unit\nmain () = ()")],
        &MemorySource(&[]),
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(loaded.entry, None);
    assert_eq!(map.entry(), None);
    assert_eq!(program.entry, None);
    assert_eq!(program.main(), None);
    assert_eq!(program.input(), None);
}

#[test]
fn a_library_file_named_main_or_prelude_is_reported() {
    // どのimportも届かない名前でも、ファイルは読んで検査する
    let (loaded, _, _, diagnostics) = load_library(
        &[
            ("Prelude", "f : Unit -> Unit\nf () = nope"),
            ("Main", "g : Unit -> Unit\ng () = nada"),
        ],
        &MemorySource(&[]),
    );
    assert_eq!(names(&loaded)[2..], ["Main", "Prelude"]);
    let reserved: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.code == eml_hir::codes::RESERVED_MODULE)
        .map(|d| (loaded.files.path(d.primary.file), d.primary.range))
        .collect();
    let empty = eml_diagnostics::TextRange::empty(0.into());
    assert_eq!(
        reserved,
        [("lib/Main.em", empty), ("lib/Prelude.em", empty)]
    );
    insta::assert_snapshot!(full_with_paths(&loaded.files, &diagnostics), @"
    E1030 lib/Main.em 1:1 the module `Main` is reserved
      lib/Main.em 1:1 no import can reach a module with this name; rename the file
    E1001 lib/Main.em 2:8 cannot find value `nada`
      lib/Main.em 2:8 not found in this scope
    E1030 lib/Prelude.em 1:1 the module `Prelude` is reserved
      lib/Prelude.em 1:1 no import can reach a module with this name; rename the file
    E1001 lib/Prelude.em 2:8 cannot find value `nope`
      lib/Prelude.em 2:8 not found in this scope
    ");
}

/// 依存の表の項目。
fn dependency(key: &str, package: usize) -> Dependency {
    Dependency {
        key: key.to_string(),
        package: PackageId::new(package),
    }
}

/// 名前`name`のパッケージ。根のほかのパッケージはどれも名前を持つ。
fn package(name: Option<&str>, shown: &str, deps: Vec<Dependency>, unsafe_ok: bool) -> Package {
    Package {
        name: name.map(str::to_string),
        shown: shown.to_string(),
        deps,
        unsafe_ok,
    }
}

/// `packages`の根のエントリ`test.em`を`MemoryPackages`で読み、`def_map`と`lower`まで流す。診断は並べる。
fn load_graph(
    packages: &Packages,
    entry: &str,
    test: bool,
    files: &[(PackageId, &str, &str)],
) -> (Loaded, Program, Vec<eml_diagnostics::Diagnostic>) {
    let request = Request {
        packages: Cow::Borrowed(packages),
        target: Target::Entry {
            path: ENTRY_PATH,
            text: entry,
            place: EntryPlace {
                library_file: None,
                test,
            },
        },
    };
    let (loaded, mut diagnostics) = eml_hir::load(&request, &MemoryPackages(files));
    let (map, stage) = eml_hir::def_map(&loaded);
    diagnostics.extend(stage);
    let (program, stage) = eml_hir::lower(&map, &loaded.modules);
    diagnostics.extend(stage);
    sort_diagnostics(&mut diagnostics);
    (loaded, program, diagnostics)
}

/// 診断を、ファイルの表示のパスを除いた`番号 行:列 メッセージ / ラベル`の行にする。同じモジュールを別のパッケージで
/// 読んだ結果を比べるため。
fn without_paths(loaded: &Loaded, diagnostics: &[eml_diagnostics::Diagnostic]) -> Vec<String> {
    diagnostics
        .iter()
        .map(|d| {
            let file = d.primary.file;
            format!(
                "{} {} {} / {}",
                d.code,
                loaded.files.line_col(file, d.primary.range.start()),
                d.message,
                d.primary.message
            )
        })
        .collect()
}

/// `data`、`link`、関数の順に層1のitemを持ち、ほかに名前の誤りを1つ持つモジュール。
const FFI: &str = "extern \"C\" data Handle\n\nlink on linux \"libm.so.6\"\n\npub extern \"C\" pure fabs : Float -> Float\n\ng : Unit -> Unit\ng () = nope\n";

#[test]
fn unsafe_permission_refuses_the_first_c_item_of_a_dependency() {
    // 許しのない依存では、ソースの順で最初の層1のitemにだけE1065が出て、itemはいつもどおり読む
    let packages = Packages::new(
        vec![
            package(None, "", vec![dependency("dep", 1)], false),
            package(Some("dep"), "dep/", Vec::new(), false),
        ],
        Vec::new(),
    )
    .unwrap();
    let (loaded, _, diagnostics) = load_graph(
        &packages,
        "import dep.Ffi",
        false,
        &[(PackageId::new(1), "Ffi.em", FFI)],
    );
    insta::assert_snapshot!(full_with_paths(&loaded.files, &diagnostics), @r#"
    E1065 dep/Ffi.em 1:1 the package `dep` does not have the `unsafe` permission
      dep/Ffi.em 1:1 `extern "C"` needs the `unsafe` permission
      help: the root package grants it with `unsafe = true` on its dependency `dep`
    E1001 dep/Ffi.em 8:8 cannot find value `nope`
      dep/Ffi.em 8:8 not found in this scope
    "#);
    let refused: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.code == eml_hir::codes::UNSAFE_NOT_PERMITTED)
        .map(|d| {
            loaded.files.text(d.primary.file)[std::ops::Range::<usize>::from(d.primary.range)]
                .to_string()
        })
        .collect();
    assert_eq!(refused, ["extern \"C\""]);
    // ほかの診断は、同じモジュールを根のモジュールにしたときと同じである
    let (root, root_diagnostics) = eml_hir::load(
        &Request::file(ENTRY_PATH, "import Ffi"),
        &MemorySource(&[("Ffi.em", FFI)]),
    );
    let (map, stage) = eml_hir::def_map(&root);
    let mut root_diagnostics = [root_diagnostics, stage].concat();
    let (_, stage) = eml_hir::lower(&map, &root.modules);
    root_diagnostics.extend(stage);
    sort_diagnostics(&mut root_diagnostics);
    let others: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.code != eml_hir::codes::UNSAFE_NOT_PERMITTED)
        .cloned()
        .collect();
    assert_eq!(
        without_paths(&loaded, &others),
        without_paths(&root, &root_diagnostics)
    );
    assert!(!others.is_empty());
}

#[test]
fn unsafe_permission_labels_a_link_item_by_its_kind() {
    // 最初の層1のitemが`link`なら、ラベルは`link`で、範囲はitemの全体である
    let packages = Packages::new(
        vec![
            package(None, "", vec![dependency("dep", 1)], false),
            package(Some("dep"), "dep/", Vec::new(), false),
        ],
        Vec::new(),
    )
    .unwrap();
    let (loaded, _, diagnostics) = load_graph(
        &packages,
        "import dep.Ffi",
        false,
        &[(
            PackageId::new(1),
            "Ffi.em",
            "link on linux \"libm.so.6\"\n\npub extern \"C\" pure fabs : Float -> Float\n",
        )],
    );
    insta::assert_snapshot!(full_with_paths(&loaded.files, &diagnostics), @"
    E1065 dep/Ffi.em 1:1 the package `dep` does not have the `unsafe` permission
      dep/Ffi.em 1:1 `link` needs the `unsafe` permission
      help: the root package grants it with `unsafe = true` on its dependency `dep`
    ");
    let range = std::ops::Range::<usize>::from(diagnostics[0].primary.range);
    assert_eq!(
        &loaded.files.text(diagnostics[0].primary.file)[range],
        "link on linux \"libm.so.6\""
    );
}

#[test]
fn unsafe_permission_is_not_transitive() {
    // 許しは根が名指したパッケージだけに届き、その依存には及ばない。根はCを名指さないので、助けはもう1つの形である
    let packages = Packages::new(
        vec![
            package(None, "", vec![dependency("b", 1)], false),
            package(Some("b"), "b/", vec![dependency("c", 2)], true),
            package(Some("c"), "c/", Vec::new(), false),
        ],
        Vec::new(),
    )
    .unwrap();
    let (loaded, _, diagnostics) = load_graph(
        &packages,
        "import b.M",
        false,
        &[
            (
                PackageId::new(1),
                "M.em",
                "import c.N\n\npub extern \"C\" pure fabs : Float -> Float\n",
            ),
            (
                PackageId::new(2),
                "N.em",
                "pub extern \"C\" pure fmin : Float -> Float -> Float\n",
            ),
        ],
    );
    insta::assert_snapshot!(full_with_paths(&loaded.files, &diagnostics), @r#"
    E1065 c/N.em 1:5 the package `c` does not have the `unsafe` permission
      c/N.em 1:5 `extern "C"` needs the `unsafe` permission
      help: the root package grants it by listing `c` among its dependencies with `unsafe = true`
    "#);
    assert_eq!(names(&loaded)[2..], ["Main", "b.M", "c.N"]);
}

#[test]
fn unsafe_permission_reaches_a_test_entry_through_a_dev_dependency() {
    // テストだけの依存は、テストのエントリにだけ見える。許しは根の`dev`の項目でも与えられる
    let files = [(
        PackageId::new(1),
        "Gen.em",
        "pub extern \"C\" pure fabs : Float -> Float\n",
    )];
    for unsafe_ok in [true, false] {
        let packages = Packages::new(
            vec![
                package(None, "", Vec::new(), false),
                package(Some("helper"), "helper/", Vec::new(), unsafe_ok),
            ],
            vec![dependency("h", 1)],
        )
        .unwrap();
        let (loaded, _, diagnostics) = load_graph(&packages, "import h.Gen", true, &files);
        let report = full_with_paths(&loaded.files, &diagnostics);
        if unsafe_ok {
            assert_eq!(report, "");
        } else {
            insta::assert_snapshot!(report, @r#"
            E1065 helper/Gen.em 1:5 the package `helper` does not have the `unsafe` permission
              helper/Gen.em 1:5 `extern "C"` needs the `unsafe` permission
              help: the root package grants it with `unsafe = true` on its dependency `h`
            "#);
        }
    }
}

#[test]
fn unsafe_permission_belongs_to_the_root_library_not_to_its_helper() {
    // テストの補助は根のパッケージに依存してよいが、根の許しを持たない。根のライブラリのモジュールは許しを持つ
    let packages = Packages::new(
        vec![
            package(Some("app"), "src/", Vec::new(), false),
            package(
                Some("testing"),
                "testing/src/",
                vec![dependency("app", 0)],
                false,
            ),
        ],
        vec![dependency("testing", 1)],
    )
    .unwrap();
    let c_function = "pub extern \"C\" pure fabs : Float -> Float\n";
    let (loaded, _, diagnostics) = load_graph(
        &packages,
        "import testing.Gen\nimport Lib",
        true,
        &[
            (PackageId::ROOT, "Lib.em", c_function),
            (
                PackageId::new(1),
                "Gen.em",
                "import app.Lib\n\npub extern \"C\" pure fmin : Float -> Float -> Float\n",
            ),
        ],
    );
    insta::assert_snapshot!(full_with_paths(&loaded.files, &diagnostics), @r#"
    E1065 testing/src/Gen.em 3:5 the package `testing` does not have the `unsafe` permission
      testing/src/Gen.em 3:5 `extern "C"` needs the `unsafe` permission
      help: the root package grants it with `unsafe = true` on its dependency `testing`
    "#);
    assert_eq!(names(&loaded)[2..], ["Main", "testing.Gen", "app.Lib"]);
}

#[test]
fn unsafe_permission_is_never_held_by_core() {
    // `core`は層1のitemを書けない。根が許しを与える道はないので、助けはない
    let core_prelude = format!(
        "{}\nextern \"C\" pure labs : Int -> Int\n",
        eml_hir::PRELUDE_SOURCE
    );
    let core = [("Prelude.em", core_prelude.as_str())];
    let (loaded, diagnostics, _) = load_packages(
        &core,
        eml_hir::STD,
        "main : Unit -> Unit\nmain () = ()",
        &MemorySource(&[]),
    );
    let refused: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.code == eml_hir::codes::UNSAFE_NOT_PERMITTED)
        .cloned()
        .collect();
    insta::assert_snapshot!(full_with_paths(&loaded.files, &refused), @r#"
    E1065 <core>/Prelude.em 361:1 the package `core` does not have the `unsafe` permission
      <core>/Prelude.em 361:1 `extern "C"` needs the `unsafe` permission
    "#);
}

#[test]
fn unsafe_permission_changes_nothing_but_the_diagnostic() {
    // 層1のitemのない依存では、許しのあるなしでHIRが同じである
    let dump = |unsafe_ok: bool| {
        let packages = Packages::new(
            vec![
                package(None, "", vec![dependency("dep", 1)], false),
                package(Some("dep"), "dep/", Vec::new(), unsafe_ok),
            ],
            Vec::new(),
        )
        .unwrap();
        let (_, program, diagnostics) = load_graph(
            &packages,
            "import dep.Base.Vec\n\nmain : Unit -> Int\nmain () = Vec.len (Vec.Vec 3)",
            false,
            &[(
                PackageId::new(1),
                "Base/Vec.em",
                "pub data Vec =\n  | Vec Int\n\npub len : Vec -> Int\nlen (Vec n) = n\n",
            )],
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        eml_hir::pretty(&program)
    };
    let held = dump(true);
    assert!(held.contains("dep.Base.Vec"), "{held}");
    assert_eq!(held, dump(false));
}

/// 根と、許しのない依存`dep`の表。
fn ungranted_dep() -> Packages {
    Packages::new(
        vec![
            package(None, "lib/", vec![dependency("dep", 1)], false),
            package(Some("dep"), "dep/", Vec::new(), false),
        ],
        Vec::new(),
    )
    .unwrap()
}

/// 層1のitemを1つだけ持つ`dep`のモジュール。
const DEP_FFI: &str = "pub extern \"C\" pure fabs : Float -> Float\n";

#[test]
fn unsafe_permission_is_checked_for_a_session_input() {
    // セッションの入力が届く依存も、エントリと同じく許しを確かめる
    let packages = ungranted_dep();
    let inputs = [eml_hir::SessionInput {
        number: 1,
        text: "import dep.Ffi",
        form: eml_hir::InputForm::Typed,
    }];
    let (loaded, mut diagnostics) = eml_hir::load_session(
        eml_hir::CORE,
        eml_hir::STD,
        &packages,
        &inputs,
        EntryPlace::default(),
        &MemoryPackages(&[(PackageId::new(1), "Ffi.em", DEP_FFI)]),
    );
    sort_diagnostics(&mut diagnostics);
    insta::assert_snapshot!(full_with_paths(&loaded.files, &diagnostics), @r#"
    E1065 dep/Ffi.em 1:5 the package `dep` does not have the `unsafe` permission
      dep/Ffi.em 1:5 `extern "C"` needs the `unsafe` permission
      help: the root package grants it with `unsafe = true` on its dependency `dep`
    "#);
}

#[test]
fn unsafe_permission_is_checked_for_a_library_check() {
    // ライブラリの検査では、根のモジュールは許しを持ち、閉包で届いた依存はビットのとおりである
    let packages = ungranted_dep();
    let modules = [(
        ModulePath(vec!["A".to_string()]),
        "import dep.Ffi\n\npub extern \"C\" pure fmin : Float -> Float -> Float\n",
    )];
    let request = Request {
        packages: Cow::Borrowed(&packages),
        target: Target::Library(&modules),
    };
    let (loaded, mut diagnostics) = eml_hir::load(
        &request,
        &MemoryPackages(&[(PackageId::new(1), "Ffi.em", DEP_FFI)]),
    );
    sort_diagnostics(&mut diagnostics);
    insta::assert_snapshot!(full_with_paths(&loaded.files, &diagnostics), @r#"
    E1065 dep/Ffi.em 1:5 the package `dep` does not have the `unsafe` permission
      dep/Ffi.em 1:5 `extern "C"` needs the `unsafe` permission
      help: the root package grants it with `unsafe = true` on its dependency `dep`
    "#);
}

#[test]
fn unsafe_permission_counts_the_malformed_c_forms() {
    // E0018とE1059の形もCの宣言として数えるので、許しのない依存ではその最初にE1065が出る
    let packages = ungranted_dep();
    let (loaded, _, diagnostics) = load_graph(
        &packages,
        "import dep.Ffi",
        false,
        &[(
            PackageId::new(1),
            "Ffi.em",
            "pub extern pure f : Float -> Float\n\npub extern \"Rust\" g : Float -> Float\n",
        )],
    );
    insta::assert_snapshot!(full_with_paths(&loaded.files, &diagnostics), @r#"
    E1065 dep/Ffi.em 1:5 the package `dep` does not have the `unsafe` permission
      dep/Ffi.em 1:5 `extern "C"` needs the `unsafe` permission
      help: the root package grants it with `unsafe = true` on its dependency `dep`
    E0018 dep/Ffi.em 1:12 attributes need `extern "C"`
      dep/Ffi.em 1:12 write `extern "C"` before the attributes
    E1059 dep/Ffi.em 3:12 the ABI `Rust` is not supported
      dep/Ffi.em 3:12 only `"C"` is supported
      help: write `extern "C"`
    "#);
}

#[test]
fn an_unknown_package_names_the_key_of_a_visible_package() {
    // 助け(2): 見えるキーが名前`k`のパッケージに届くなら、そのキーで書いたimportを示し、fixが`k`を置き換える
    let packages = Packages::new(
        vec![
            package(None, "", vec![dependency("cc", 1)], false),
            package(Some("compiler"), "compiler/", Vec::new(), false),
        ],
        Vec::new(),
    )
    .unwrap();
    let (loaded, _, diagnostics) = load_graph(
        &packages,
        "import compiler.Base as B",
        false,
        &[(PackageId::new(1), "Base.em", "")],
    );
    insta::assert_snapshot!(full_with_paths(&loaded.files, &diagnostics), @"
    E1064 test.em 1:8 cannot find package `compiler`
      test.em 1:8 this package has no dependency `compiler`
      help: this package names the package `compiler` as `cc`; write `import cc.Base`
    ");
    insta::assert_snapshot!(eml_test_support::fixes(&loaded.files, &diagnostics), @r#"
    E1064 1:8 write `cc`
      1:8..1:16 "cc"
    "#);
}

#[test]
fn an_unknown_package_names_a_test_only_dependency_in_the_root_package() {
    // 助け(3)は根のパッケージの場所だけに出る。依存のモジュールでは、見えないパッケージの名前として助け(4)になる
    let packages = Packages::new(
        vec![
            package(None, "", vec![dependency("dep", 1)], false),
            package(Some("dep"), "dep/", Vec::new(), false),
            package(Some("helper"), "helper/", Vec::new(), false),
        ],
        vec![dependency("helper", 2)],
    )
    .unwrap();
    let (loaded, _, diagnostics) = load_graph(
        &packages,
        "import Lib\nimport dep.M",
        false,
        &[
            (PackageId::ROOT, "Lib.em", "import helper.Gen\n"),
            (PackageId::new(1), "M.em", "import helper.Gen\n"),
            (PackageId::new(2), "Gen.em", ""),
        ],
    );
    insta::assert_snapshot!(full_with_paths(&loaded.files, &diagnostics), @"
    E1064 Lib.em 1:8 cannot find package `helper`
      Lib.em 1:8 this package has no dependency `helper`
      help: `helper` is a test-only dependency of this package, which this module cannot import
    E1064 dep/M.em 1:8 cannot find package `helper`
      dep/M.em 1:8 this package has no dependency `helper`
      help: the package `helper` is not a dependency of this package; add it to this package's dependencies
    ");
}

#[test]
fn an_unknown_package_names_a_package_that_is_not_a_dependency() {
    // 助け(4): 要求の表にある見えないパッケージの名前。根が依存に持つだけでは、依存のモジュールには見えない
    let packages = Packages::new(
        vec![
            package(
                None,
                "",
                vec![dependency("a", 1), dependency("b", 2)],
                false,
            ),
            package(Some("a"), "a/", Vec::new(), false),
            package(Some("b"), "b/", Vec::new(), false),
        ],
        Vec::new(),
    )
    .unwrap();
    let (loaded, _, diagnostics) = load_graph(
        &packages,
        "import a.M\nimport b.N",
        false,
        &[
            (PackageId::new(1), "M.em", "import b.N\n"),
            (PackageId::new(2), "N.em", ""),
        ],
    );
    insta::assert_snapshot!(full_with_paths(&loaded.files, &diagnostics), @"
    E1064 a/M.em 1:8 cannot find package `b`
      a/M.em 1:8 this package has no dependency `b`
      help: the package `b` is not a dependency of this package; add it to this package's dependencies
    ");
}

/// 根のほかのパッケージ`name`。依存も許しもない。
fn leaf(name: &str) -> Package {
    package(Some(name), "", Vec::new(), false)
}

/// 規則ごとに、それだけを破る表が断られる (docs/spec/modules.mdの「パッケージ」)。
#[test]
fn a_malformed_package_table_is_refused() {
    let root = |deps| package(None, "", deps, false);
    let refused = |list: Vec<Package>, dev: Vec<Dependency>| Packages::new(list, dev).unwrap_err();
    let key = |key: &str| key.to_string();
    // 根がない
    assert_eq!(refused(Vec::new(), Vec::new()), Malformed::Empty);
    // 表にないパッケージを指すキー
    assert_eq!(
        refused(vec![root(vec![dependency("a", 1)])], Vec::new()),
        Malformed::OutOfTable {
            key: key("a"),
            package: PackageId::new(1),
        }
    );
    assert_eq!(
        refused(vec![root(Vec::new())], vec![dependency("t", 2)]),
        Malformed::OutOfTable {
            key: key("t"),
            package: PackageId::new(2),
        }
    );
    // 名無しの依存先
    assert_eq!(
        refused(
            vec![root(Vec::new()), package(None, "", Vec::new(), false)],
            Vec::new()
        ),
        Malformed::Unnamed(PackageId::new(1))
    );
    // 名前の形
    for (name, error) in [
        ("Dep", NameError::Invalid),
        ("a.b", NameError::Invalid),
        ("data", NameError::Invalid),
        ("std", NameError::Reserved),
    ] {
        assert_eq!(
            refused(vec![root(Vec::new()), leaf(name)], Vec::new()),
            Malformed::InvalidName {
                name: key(name),
                error,
            },
            "{name}"
        );
    }
    // 重なる名前
    assert_eq!(
        refused(vec![root(Vec::new()), leaf("dep"), leaf("dep")], Vec::new()),
        Malformed::SharedName(key("dep"))
    );
    // キーの形
    for (name, error) in [("core", NameError::Reserved), ("K", NameError::Invalid)] {
        assert_eq!(
            refused(
                vec![root(vec![dependency(name, 1)]), leaf("dep")],
                Vec::new()
            ),
            Malformed::InvalidKey {
                key: key(name),
                error,
            },
            "{name}"
        );
    }
    // キーの順と、根の依存とテストだけの依存の両方にあるキー
    let order = |deps: Vec<Dependency>, dev: Vec<Dependency>| {
        refused(vec![root(deps), leaf("one"), leaf("two")], dev)
    };
    let out_of_order = Malformed::KeyOrder { key: key("a") };
    assert_eq!(
        order(vec![dependency("b", 1), dependency("a", 2)], Vec::new()),
        out_of_order
    );
    assert_eq!(
        order(vec![dependency("a", 1), dependency("a", 2)], Vec::new()),
        out_of_order
    );
    assert_eq!(
        order(Vec::new(), vec![dependency("b", 1), dependency("a", 2)]),
        out_of_order
    );
    assert_eq!(
        order(vec![dependency("a", 1)], vec![dependency("a", 2)]),
        out_of_order
    );
    // 1つのモジュールに見える2つのキーが同じパッケージに届く
    let shared = Malformed::SharedPackage {
        key: key("b"),
        package: PackageId::new(1),
    };
    assert_eq!(
        order(vec![dependency("a", 1), dependency("b", 1)], Vec::new()),
        shared
    );
    assert_eq!(
        order(vec![dependency("a", 1)], vec![dependency("b", 1)]),
        shared
    );
    // 根の許しのビット
    assert_eq!(
        refused(vec![package(None, "", Vec::new(), true)], Vec::new()),
        Malformed::RootUnsafe
    );
}

/// 表の形の規則: 表示のディレクトリ、根を0にした幅優先の番号、根から届くこと、普通の依存の辺に循環がないこと
/// (docs/spec/modules.mdの「パッケージ」)。どれもグラフを読むCLIが作らない表で、継ぎ目の要求からは来うる。
#[test]
fn a_table_the_graph_does_not_make_is_refused() {
    let root = |deps| package(None, "", deps, false);
    let refused = |list: Vec<Package>, dev: Vec<Dependency>| Packages::new(list, dev).unwrap_err();
    let with = |name: &str, deps| package(Some(name), "", deps, false);
    let shown = refused(vec![package(None, "app", Vec::new(), false)], Vec::new());
    assert_eq!(
        shown,
        Malformed::Shown {
            package: PackageId::new(0),
            shown: "app".to_string(),
        }
    );
    let numbering = refused(
        vec![
            root(vec![dependency("a", 2), dependency("b", 1)]),
            leaf("b"),
            leaf("a"),
        ],
        Vec::new(),
    );
    assert_eq!(
        numbering,
        Malformed::Numbering {
            key: "a".to_string(),
            package: PackageId::new(2),
            next: PackageId::new(1),
        }
    );
    let unreachable = refused(vec![root(Vec::new()), leaf("a")], Vec::new());
    assert_eq!(unreachable, Malformed::Unreachable(PackageId::new(1)));
    let cycle = refused(
        vec![
            root(vec![dependency("a", 1)]),
            with("a", vec![dependency("b", 2)]),
            with("b", vec![dependency("a", 1)]),
        ],
        Vec::new(),
    );
    assert_eq!(cycle, Malformed::Cycle(PackageId::new(2)));
    assert_eq!(
        refused(
            vec![
                root(vec![dependency("a", 1)]),
                with("a", vec![dependency("a", 1)])
            ],
            Vec::new()
        ),
        Malformed::Cycle(PackageId::new(1))
    );
    // テストの補助は根に依存してよい。テストだけの依存の辺は循環に数えない
    assert!(
        Packages::new(
            vec![root(Vec::new()), with("t", vec![dependency("app", 0)])],
            vec![dependency("t", 1)],
        )
        .is_ok()
    );
    let messages: Vec<String> = [shown, numbering, unreachable, cycle]
        .iter()
        .map(ToString::to_string)
        .collect();
    insta::assert_snapshot!(messages.join("\n"), @r#"
    package 0 has the directory "app", which is neither empty nor ends with `/`
    the key "a" first reaches package 2, but breadth-first numbering gives it 1
    package 1 is not reached from the root
    package 2 depends on itself through its dependencies
    "#);
}

/// 名無しの依存先は、根のパスと同じ正式な名前をモジュールに与えるので、表を作れない。
#[test]
fn an_unnamed_dependency_is_refused() {
    let error = Packages::new(
        vec![
            package(None, "", vec![dependency("k", 1)], false),
            package(None, "dep/", Vec::new(), false),
        ],
        Vec::new(),
    )
    .unwrap_err();
    assert_eq!(error, Malformed::Unnamed(PackageId::new(1)));
    insta::assert_snapshot!(error, @"package 1 is not the root and has no name");
}

/// 2つのパッケージが1つの名前を持つと、同じパスのモジュールが1つの正式な名前を持つので、表を作れない。
#[test]
fn packages_with_one_name_are_refused() {
    let error = Packages::new(
        vec![
            package(
                None,
                "",
                vec![dependency("a", 1), dependency("b", 2)],
                false,
            ),
            package(Some("dep"), "a/", Vec::new(), false),
            package(Some("dep"), "b/", Vec::new(), false),
        ],
        Vec::new(),
    )
    .unwrap_err();
    assert_eq!(error, Malformed::SharedName("dep".to_string()));
    insta::assert_snapshot!(error, @r#"two packages have the name "dep""#);
}

/// ライブラリのパスは空でなく、どのセグメントもモジュールの名前で、同じパスは2回ない。そうでなければどのビルドでも
/// panicする。形の正しいパスどうしは同じ正式な名前にならない (docs/spec/modules.mdの「モジュール」)。
#[test]
fn malformed_library_paths_panic() {
    let packages = Packages::single("lib/");
    let path = |segments: &[&str]| ModulePath(segments.iter().map(|s| s.to_string()).collect());
    let shape = "every library path is a non-empty sequence of module names";
    let cases = [
        (vec![path(&[])], shape),
        (vec![path(&["A.B"])], shape),
        (
            vec![path(&["A"]), path(&["A"])],
            "a library lists each module once",
        ),
    ];
    for (paths, message) in cases {
        let modules: Vec<(ModulePath, &str)> = paths.iter().map(|p| (p.clone(), "")).collect();
        let request = Request {
            packages: Cow::Borrowed(&packages),
            target: Target::Library(&modules),
        };
        let panic = std::panic::catch_unwind(|| eml_hir::load(&request, &MemorySource(&[])))
            .expect_err("a malformed library list panics");
        assert_eq!(
            panic.downcast_ref::<&str>().copied(),
            Some(message),
            "{paths:?}"
        );
    }
}

/// パッケージの名前とキーは、字句解析で1つの`LIDENT`になり、予約した名前でないものである。
#[test]
fn package_name_follows_the_lexer() {
    for text in ["a", "a_1", "json5"] {
        assert_eq!(eml_hir::package_name(text), Ok(()), "{text}");
    }
    for text in [
        "A", "a.b", "1a", "", "_a", "a'", "aB", "data", "let", "import",
    ] {
        assert_eq!(
            eml_hir::package_name(text),
            Err(NameError::Invalid),
            "{text}"
        );
    }
    for text in ["core", "std", "alloc"] {
        assert_eq!(
            eml_hir::package_name(text),
            Err(NameError::Reserved),
            "{text}"
        );
    }
}
